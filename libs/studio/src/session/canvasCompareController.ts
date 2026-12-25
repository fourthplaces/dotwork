// Universal Studio Canvas Before/After Compare controller (`Hold \` or Top Bar Compare Pill).
// Wraps Tinkertank `canvasCompare.machine` and delegates exclusive ownership, preemption,
// live-dirty carry-over, and authoritative live restoration to `CanvasPreviewCoordinator`.

import type { RenderEngineRegistry, StageHost } from '@dotwork/stage-protocol';
import {
  selectActiveBranch,
  selectBookAndStyleAtCursor,
} from '../app/selectors.ts';
import {
  createCanvasCompareContext,
  type CanvasCompareContextHandle,
  type CcUiView,
} from '../machines/contexts/canvasCompare.gen.ts';
import { canvasComparePure } from '../machines/contexts/canvasCompare.pure.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import {
  createCanvasPreviewLease,
  type CanvasPreviewLease,
} from './canvasPreviewLease.ts';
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
  readonly previewLease?: CanvasPreviewLease;
  readonly engineRegistry?: RenderEngineRegistry;
  readonly getSessionClient: () => DotworkSessionClient | null;
  readonly getHost: () => StageHost | null;
  readonly getActivePcPath: () => string | null;
  readonly isHistoryReelActive: () => boolean;
}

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
  const previewLease =
    deps.previewLease ??
    createCanvasPreviewLease({
      studio,
      payloadHydrator,
      engineRegistry: deps.engineRegistry,
      getSessionClient: deps.getSessionClient,
      getHost: deps.getHost,
      getActivePcPath: deps.getActivePcPath,
      isHistoryReelActive: deps.isHistoryReelActive,
    });
  const ctx = createCanvasCompareContext({
    pure: canvasComparePure,
    group: studio.group,
    enforceProperties: true,
  });

  const serverBeatCache = new Map<string, CompiledPcPayloadResult>();
  let activeContextKey: string | null = null;
  let activeLeaseToken: number | null = null;
  let reqGen = 0;
  let disposed = false;
  let lastCanCompare: boolean | null = null;
  let lastBeforeLabel: string | null = null;

  const currentContext = () => {
    const st = studio.getState();
    const pcPath = deps.getActivePcPath() ?? st.session.activePcPath ?? null;
    const projectId = st.workspace.openProjectId ?? '';
    const contextKey = `${projectId}::${pcPath ?? ''}`;
    return { st, pcPath, projectId, contextKey };
  };

  const computeAvailability = (): {
    canCompare: boolean;
    beforeLabel: string;
    contextKey: string;
    previewMode: boolean;
    historyReelActive: boolean;
  } => {
    const { st, pcPath, projectId, contextKey } = currentContext();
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

    const pair = payloadHydrator.getComparePair(pcPath, projectId);
    const sessionHistory = st.stage.sessionHistory;
    const hasServerSessionHistory =
      Boolean(deps.getSessionClient()) &&
      (sessionHistory.length > 1 ||
        (sessionHistory.length === 1 && st.stage.sessionHistoryCursor > 0));
    const activeBranch = selectActiveBranch(st);
    const hasLocalBranchHistory =
      sessionHistory.length === 0 && activeBranch.cursor > 0 && Boolean(st.stage.baseBook);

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

  const onPreempted = () => {
    reqGen += 1;
    activeLeaseToken = null;
    activeContextKey = null;
    if (!disposed && ctx.views.ui().comparing) {
      ctx.in.dismissed();
    }
  };

  const enterCompare = () => {
    reqGen += 1;
    const myGen = reqGen;
    const { st, pcPath, projectId, contextKey } = currentContext();
    const host = deps.getHost();
    const client = deps.getSessionClient();
    const avail = computeAvailability();
    activeContextKey = contextKey;

    // 1. 0ms In-Memory Compiled Payload Cache (only when cache is clean — zero bypassed patches)
    const pair = payloadHydrator.getComparePair(pcPath, projectId);
    if (pair && host) {
      const leaseToken = previewLease.acquire('compare', {
        onPreempt: onPreempted,
        restoreCtx: {
          host,
          projectId,
          pcPath,
          contextKey,
          compiledFallback: pair.current,
        },
      });
      activeLeaseToken = leaseToken;
      applyCompiledToHost(host, pair.before, pcPath);
      ctx.in.compareLoaded({ beforeLabel: avail.beforeLabel });
      return;
    }

    // 2. Server History DAG (capture restoreCtx upfront BEFORE any await so early release drains dirty live updates!)
    const hasServerSessionHistory =
      st.stage.sessionHistory.length > 1 ||
      (st.stage.sessionHistory.length === 1 && st.stage.sessionHistoryCursor > 0);
    if (client && host && pcPath && hasServerSessionHistory) {
      const cachedCurrent = payloadHydrator.getCurrent(pcPath, projectId);
      const leaseToken = previewLease.acquire('compare', {
        onPreempt: onPreempted,
        restoreCtx: {
          host,
          projectId,
          pcPath,
          contextKey,
          compiledFallback: cachedCurrent,
        },
      });
      activeLeaseToken = leaseToken;
      void (async () => {
        try {
          const dag = await client.getHistoryBeats();
          if (
            disposed ||
            myGen !== reqGen ||
            !previewLease.isCurrent('compare', leaseToken) ||
            deps.getHost() !== host
          ) {
            return;
          }
          const liveBeat = dag.beats.find((b) => b.id === dag.liveBeatId);
          const parentId = liveBeat?.parentId ?? liveBeat?.mergeParents?.[0] ?? null;
          const beforeBeat =
            (parentId ? dag.beats.find((b) => b.id === parentId) : null) ??
            (dag.beats.length >= 2 ? dag.beats[dag.beats.length - 2] : null);
          if (!beforeBeat) {
            activeLeaseToken = null;
            previewLease.release('compare', leaseToken);
            ctx.in.compareFailed({ error: 'No previous revision available to compare.' });
            return;
          }

          const cacheKey = `${projectId}::${beforeBeat.id}::${pcPath}`;
          let beforeCompiled = serverBeatCache.get(cacheKey);
          if (!beforeCompiled) {
            const compiled = await client.compileHistoryBeat(beforeBeat.id, pcPath);
            if (
              disposed ||
              myGen !== reqGen ||
              !previewLease.isCurrent('compare', leaseToken) ||
              deps.getHost() !== host
            ) {
              return;
            }
            if (compiled.missingInBeat) {
              activeLeaseToken = null;
              previewLease.release('compare', leaseToken);
              ctx.in.compareFailed({ error: 'Previous revision does not contain this file.' });
              return;
            }
            beforeCompiled = {
              payload: compiled.payload,
              mountedArtifacts: compiled.mountedArtifacts,
            };
            if (serverBeatCache.size >= 48) {
              const oldest = serverBeatCache.keys().next().value;
              if (oldest !== undefined) serverBeatCache.delete(oldest);
            }
            serverBeatCache.set(cacheKey, beforeCompiled);
          }

          applyCompiledToHost(host, beforeCompiled, pcPath);
          ctx.in.compareLoaded({
            beforeLabel: beforeBeat.label?.trim() || avail.beforeLabel,
          });
        } catch (err) {
          if (disposed || myGen !== reqGen) return;
          activeLeaseToken = null;
          previewLease.release('compare', leaseToken);
          const msg = err instanceof Error ? err.message : String(err);
          ctx.in.compareFailed({ error: msg });
        }
      })();
      return;
    }

    // 3. Read-Only Offline Local Book Projection (NEVER mutates branch.cursor or undo history!)
    const activeBranch = selectActiveBranch(st);
    if (st.stage.sessionHistory.length === 0 && activeBranch.cursor > 0 && host && st.stage.baseBook) {
      const beforeProj = selectBookAndStyleAtCursor(st, activeBranch.cursor - 1);
      if (beforeProj.document) {
        const leaseToken = previewLease.acquire('compare', {
          onPreempt: onPreempted,
          restoreCtx: {
            host,
            projectId,
            pcPath: null,
            contextKey,
            offlineBook: true,
          },
        });
        activeLeaseToken = leaseToken;
        host.send({
          kind: 'setDocument',
          document: beforeProj.document,
          sceneIndex: beforeProj.sceneIndex,
          style: beforeProj.style,
        });
        ctx.in.compareLoaded({ beforeLabel: avail.beforeLabel });
        return;
      }
    }

    ctx.in.compareFailed({ error: 'Nothing to compare yet.' });
  };

  const exitCompare = () => {
    reqGen += 1;
    const leaseToken = activeLeaseToken;
    activeLeaseToken = null;
    activeContextKey = null;
    // Only the active lease owner restores; preempted tokens are silently ignored (`R2-P1-01`)
    if (leaseToken !== null) {
      previewLease.release('compare', leaseToken);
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
      if (ctx.views.ui().comparing || activeLeaseToken !== null) {
        exitCompare();
      }
      disposed = true;
      reqGen += 1;
      serverBeatCache.clear();
      unsubBus();
      ctx.dispose();
    },
  };
}
