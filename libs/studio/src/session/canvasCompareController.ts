// Universal Studio Canvas Before/After Compare controller (`Hold \` or Top Bar Compare Pill).
// Wraps Tinkertank `canvasCompare.machine` and swaps the live StageHost (or local branch cursor)
// cleanly between Before and Live without mutating history, undo stacks, or server state.

import type { StageHost } from '@dotwork/stage-protocol';
import { selectActiveBranch } from '../app/selectors.ts';
import {
  createCanvasCompareContext,
  type CanvasCompareContextHandle,
  type CcUiView,
} from '../machines/contexts/canvasCompare.gen.ts';
import { canvasComparePure } from '../machines/contexts/canvasCompare.pure.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import type { DotworkSessionClient } from './client.ts';
import type {
  CompiledPayloadHydrator,
  CompiledPcPayloadResult,
} from './compiledPayload.ts';

export interface CanvasCompareController {
  readonly ctx: CanvasCompareContextHandle;
  getSnapshot(): CcUiView;
  isComparing(): boolean;
  startHold(): boolean;
  endHold(): void;
  toggle(): boolean;
  dismiss(): void;
  syncAvailability(): void;
  subscribe(listener: () => void): () => void;
  dispose(): void;
}

export interface CanvasCompareControllerDeps {
  readonly studio: StudioRuntime;
  readonly payloadHydrator: CompiledPayloadHydrator;
  readonly getSessionClient: () => DotworkSessionClient | null;
  readonly getHost: () => StageHost | null;
  readonly getActivePcPath: () => string | null;
  readonly isHistoryReelActive: () => boolean;
}

type RestoreMode =
  | {
      readonly kind: 'payload';
      readonly host: StageHost;
      readonly pcPath: string | null;
      readonly compiled: CompiledPcPayloadResult;
      readonly contextKey: string;
    }
  | {
      readonly kind: 'liveRecompile';
      readonly host: StageHost;
      readonly pcPath: string;
      readonly compiledCurrent: CompiledPcPayloadResult | null;
      readonly contextKey: string;
    }
  | {
      readonly kind: 'branchCursor';
      readonly branchId: string;
      readonly savedCursor: number;
      readonly contextKey: string;
    };

function applyCompiledToHost(
  host: StageHost,
  compiled: CompiledPcPayloadResult,
  pcPath: string | null,
): void {
  if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
    host.send({
      kind: 'updateMountedArtifacts',
      artifacts: compiled.mountedArtifacts,
    });
  }
  const payload =
    pcPath &&
    compiled.payload &&
    typeof compiled.payload === 'object' &&
    !Array.isArray(compiled.payload)
      ? { ...(compiled.payload as Record<string, unknown>), pcPath }
      : compiled.payload;
  host.send({ kind: 'applyPayload', payload });
}

export function createCanvasCompareController(
  deps: CanvasCompareControllerDeps,
): CanvasCompareController {
  const { studio, payloadHydrator } = deps;
  const ctx = createCanvasCompareContext({
    pure: canvasComparePure,
    group: studio.group,
    enforceProperties: true,
  });

  const serverBeatCache = new Map<string, CompiledPcPayloadResult>();
  let restoreMode: RestoreMode | null = null;
  let activeContextKey: string | null = null;
  let reqGen = 0;
  let disposed = false;
  let lastCanCompare: boolean | null = null;
  let lastBeforeLabel: string | null = null;

  const currentContext = () => {
    const st = studio.getState();
    const pcPath = deps.getActivePcPath() ?? st.session.activePcPath ?? null;
    const projectId = st.workspace.openProjectId ?? '';
    const contextKey = `${projectId}::${pcPath ?? ''}`;
    return { st, pcPath, contextKey };
  };

  const computeAvailability = (): {
    canCompare: boolean;
    beforeLabel: string;
    contextKey: string;
    previewMode: boolean;
    historyReelActive: boolean;
  } => {
    const { st, pcPath, contextKey } = currentContext();
    const previewMode = Boolean(st.workspace.previewMode);
    const historyReelActive = deps.isHistoryReelActive();
    if (previewMode || historyReelActive) {
      return {
        canCompare: false,
        beforeLabel: 'Previous edit',
        contextKey,
        previewMode,
        historyReelActive,
      };
    }

    const pair = payloadHydrator.getComparePair(pcPath);
    const sessionHistory = st.stage.sessionHistory;
    const hasServerSessionHistory =
      Boolean(deps.getSessionClient()) &&
      (sessionHistory.length > 1 ||
        (sessionHistory.length === 1 && st.stage.sessionHistoryCursor > 0));
    const activeBranch = selectActiveBranch(st);
    const hasLocalBranchHistory = sessionHistory.length === 0 && activeBranch.cursor > 0;

    let beforeLabel = 'Previous edit';
    if (sessionHistory.length > 1) {
      const prevEntry = sessionHistory[sessionHistory.length - 2];
      beforeLabel = prevEntry?.label?.trim() || 'Previous edit';
    } else if (sessionHistory.length === 1 && st.stage.sessionHistoryCursor > 0) {
      beforeLabel = 'Original';
    } else if (hasLocalBranchHistory) {
      beforeLabel =
        activeBranch.cursor === 1
          ? 'Original'
          : activeBranch.history[activeBranch.cursor - 2]?.label?.trim() ||
            `Step ${activeBranch.cursor - 1}`;
    } else if (st.session.recentEdits.length > 0) {
      const recent = st.session.recentEdits[0]!;
      beforeLabel = recent.target ? `Before ${recent.target}` : 'Before last edit';
    }

    return {
      canCompare: Boolean(pair) || hasServerSessionHistory || hasLocalBranchHistory,
      beforeLabel,
      contextKey,
      previewMode,
      historyReelActive,
    };
  };

  const enterCompare = () => {
    reqGen += 1;
    const myGen = reqGen;
    const { st, pcPath, contextKey } = currentContext();
    const host = deps.getHost();
    const client = deps.getSessionClient();
    const avail = computeAvailability();
    activeContextKey = contextKey;

    // 1. 0ms In-Memory Compiled Payload Cache (instant swap for HTML/DOM/custom `.pc` targets)
    const pair = payloadHydrator.getComparePair(pcPath);
    if (pair && host) {
      restoreMode = {
        kind: 'payload',
        host,
        pcPath,
        compiled: pair.current,
        contextKey,
      };
      applyCompiledToHost(host, pair.before, pcPath);
      ctx.in.compareLoaded({ beforeLabel: avail.beforeLabel });
      return;
    }

    // 2. Server History DAG Fallback (read-only compile of parent beat, cached by beatId + pcPath)
    const hasServerSessionHistory =
      st.stage.sessionHistory.length > 1 ||
      (st.stage.sessionHistory.length === 1 && st.stage.sessionHistoryCursor > 0);
    if (client && host && pcPath && hasServerSessionHistory) {
      const cachedCurrent = payloadHydrator.getCurrent(pcPath);
      void (async () => {
        try {
          const dag = await client.getHistoryBeats();
          if (disposed || myGen !== reqGen || deps.getHost() !== host) return;
          const liveBeat = dag.beats.find((b) => b.id === dag.liveBeatId);
          const parentId = liveBeat?.parentId ?? liveBeat?.mergeParents?.[0] ?? null;
          const beforeBeat =
            (parentId ? dag.beats.find((b) => b.id === parentId) : null) ??
            (dag.beats.length >= 2 ? dag.beats[dag.beats.length - 2] : null);
          if (!beforeBeat) {
            ctx.in.compareFailed({ error: 'No previous revision available to compare.' });
            return;
          }

          const cacheKey = `${beforeBeat.id}::${pcPath}`;
          let beforeCompiled = serverBeatCache.get(cacheKey);
          if (!beforeCompiled) {
            const compiled = await client.compileHistoryBeat(beforeBeat.id, pcPath);
            if (disposed || myGen !== reqGen || deps.getHost() !== host) return;
            beforeCompiled = {
              payload: compiled.payload,
              mountedArtifacts: compiled.mountedArtifacts,
            };
            serverBeatCache.set(cacheKey, beforeCompiled);
          }

          restoreMode = {
            kind: 'liveRecompile',
            host,
            pcPath,
            compiledCurrent: cachedCurrent,
            contextKey,
          };
          applyCompiledToHost(host, beforeCompiled, pcPath);
          ctx.in.compareLoaded({
            beforeLabel: beforeBeat.label?.trim() || avail.beforeLabel,
          });
        } catch (err) {
          if (disposed || myGen !== reqGen) return;
          const msg = err instanceof Error ? err.message : String(err);
          ctx.in.compareFailed({ error: msg });
        }
      })();
      return;
    }

    // 3. Pure Local Branch Cursor Fallback (Brushwork, Skin, offline projects without server sessionHistory)
    const activeBranch = selectActiveBranch(st);
    if (st.stage.sessionHistory.length === 0 && activeBranch.cursor > 0) {
      const savedCursor = activeBranch.cursor;
      restoreMode = {
        kind: 'branchCursor',
        branchId: activeBranch.id,
        savedCursor,
        contextKey,
      };
      studio.actions.scrubHistory(savedCursor - 1);
      ctx.in.compareLoaded({ beforeLabel: avail.beforeLabel });
      return;
    }

    ctx.in.compareFailed({ error: 'Nothing to compare yet.' });
  };

  const exitCompare = () => {
    reqGen += 1;
    const myGen = reqGen;
    const mode = restoreMode;
    restoreMode = null;
    const { contextKey } = currentContext();
    activeContextKey = null;

    if (!mode) return;

    if (mode.kind === 'payload') {
      if (deps.getHost() === mode.host && contextKey === mode.contextKey) {
        applyCompiledToHost(mode.host, mode.compiled, mode.pcPath);
      }
      return;
    }

    if (mode.kind === 'liveRecompile') {
      if (deps.getHost() !== mode.host || contextKey !== mode.contextKey) return;
      if (mode.compiledCurrent) {
        applyCompiledToHost(mode.host, mode.compiledCurrent, mode.pcPath);
        return;
      }
      const client = deps.getSessionClient();
      if (!client) return;
      void client
        .compilePcFile(mode.pcPath)
        .then((compiled) => {
          if (disposed || myGen !== reqGen || !compiled) return;
          if (deps.getHost() !== mode.host || currentContext().contextKey !== mode.contextKey) {
            return;
          }
          applyCompiledToHost(mode.host, compiled, mode.pcPath);
        })
        .catch(() => {});
      return;
    }

    if (mode.kind === 'branchCursor') {
      const branch = selectActiveBranch(studio.getState());
      if (branch.id === mode.branchId && contextKey === mode.contextKey) {
        studio.actions.scrubHistory(mode.savedCursor);
      }
    }
  };

  const unsubBus = studio.bus.subscribe((fact) => {
    if (fact === 'canvasCompare/ccCompareEntered') {
      enterCompare();
    } else if (fact === 'canvasCompare/ccCompareExited') {
      exitCompare();
    }
  });

  const syncAvailability = () => {
    if (disposed) return;
    const avail = computeAvailability();
    if (
      ctx.views.ui().comparing &&
      activeContextKey !== null &&
      avail.contextKey !== activeContextKey
    ) {
      ctx.in.dismissed();
    }
    if (avail.canCompare !== lastCanCompare || avail.beforeLabel !== lastBeforeLabel) {
      lastCanCompare = avail.canCompare;
      lastBeforeLabel = avail.beforeLabel;
      ctx.in.availabilitySynced({
        canCompare: avail.canCompare,
        beforeLabel: avail.beforeLabel,
      });
    }
  };

  // Seed initial availability
  syncAvailability();

  return {
    ctx,
    getSnapshot: () => ctx.views.ui(),
    isComparing: () => ctx.views.ui().comparing,
    startHold() {
      syncAvailability();
      if (!ctx.views.ui().canCompare) return false;
      ctx.in.holdStarted();
      return ctx.views.ui().comparing;
    },
    endHold() {
      ctx.in.holdEnded();
    },
    toggle() {
      syncAvailability();
      if (!ctx.views.ui().comparing && !ctx.views.ui().canCompare) return false;
      ctx.in.toggleClicked();
      return true;
    },
    dismiss() {
      if (ctx.views.ui().comparing) {
        ctx.in.dismissed();
      }
    },
    syncAvailability,
    subscribe(listener) {
      return ctx.subscribeView('ui', listener);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      reqGen += 1;
      restoreMode = null;
      serverBeatCache.clear();
      unsubBus();
      ctx.dispose();
    },
  };
}
