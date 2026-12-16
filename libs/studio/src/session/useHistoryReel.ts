import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { renderHtmlComponentPreviewSvg, type HtmlCssOutput } from '@dotwork/html-host';
import type { CompiledMountArtifact, RendererCommand, StageHost } from '@dotwork/stage-protocol';
import {
  buildDraftPickForState,
  deriveBeatMagnitudes,
  resolveRefLineage,
  resolveTapeScriptHashesAt,
  stepTapeTo,
} from '../domains/history/tapePlayer.ts';
import type {
  GraftStrategy,
  HistoryBeat,
  HistoryPlaybackSpeed,
  HistoryReelState,
  PatchTapeWindow,
  PreparedImpactGalleryCard,
} from '../domains/history/types.ts';
import {
  createHistoryReelContext,
  type HistoryReelContextHandle,
} from '../machines/contexts/historyReel.gen.ts';
import { historyReelIo, type HistoryReelPort } from '../machines/contexts/historyReel.io.ts';
import { historyReelPure } from '../machines/contexts/historyReel.pure.ts';
import { createMachineReactHooks } from '../machines/react.ts';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import type { DotworkSessionClient } from './client.ts';
import type { StudioSessionSnapshot } from './types.ts';

export interface RenderedImpactGalleryCard extends PreparedImpactGalleryCard {
  beforeImageUrl: string | null;
  afterImageUrl: string | null;
}

export interface ActiveHistoryTakeSummary {
  refName: string;
  beatId: string;
  label?: string;
  author?: string;
}

export interface HistoryReelActions {
  enterHistoryMode: (opts?: {
    canvasPath?: string | null;
    refName?: string;
    elementTarget?: { file: string; elementId: string; rectKey?: string; label: string } | null;
  }) => Promise<void>;
  exitHistoryMode: () => Promise<void>;
  seekToIndex: (index: number) => void;
  togglePlay: () => void;
  setPlaybackSpeed: (speed: HistoryPlaybackSpeed) => void;
  toggleBlinkCommitted: () => void;
  selectTakeRef: (refName: string) => Promise<void>;
  createTake: (refName: string, fromBeatId?: string) => Promise<void>;
  deleteTake: (refName: string) => Promise<void>;
  enterElementTimeMachine: (target: {
    file: string;
    elementId: string;
    rectKey?: string;
    label: string;
  }) => Promise<void>;
  clearElementTimeMachine: () => Promise<void>;
  toggleBookmark: (beatId?: string) => Promise<void>;
  addBeatNote: (
    text: string,
    opts?: { beatId?: string; sourceId?: string | null; path?: string | null },
  ) => Promise<void>;
  prepareCommit: (opts?: { strategy?: GraftStrategy; fullGraph?: boolean }) => Promise<void>;
  setPrepareStrategy: (strategy: GraftStrategy) => Promise<void>;
  dismissPrepared: () => void;
  applyPrepared: (allowWarnings?: boolean) => Promise<void>;
  refreshLiveBeats: () => Promise<void>;
  notifyLiveUpdated: () => void;
  syncActiveTakes: (takes: ActiveHistoryTakeSummary[], refs: Record<string, string>) => void;
}

export interface UseHistoryReelResult {
  state: HistoryReelState;
  actions: HistoryReelActions;
  activeBeat: HistoryBeat | null;
  activeTakes: readonly ActiveHistoryTakeSummary[];
  timelineBeats: HistoryBeat[];
  beatMagnitudes: number[];
  galleryCards: RenderedImpactGalleryCard[];
  isActiveRef: React.RefObject<boolean>;
}

const DEFAULT_STRATEGY: GraftStrategy = { kind: 'detach', preserveHeadProps: true };
const machineHooks = createMachineReactHooks(useSyncExternalStore, { useRef });

function toSpeedToken(speed: HistoryPlaybackSpeed): '0.5' | '1' | '2' | '5' | '10' {
  if (speed === 0.5) return '0.5';
  if (speed === 2) return '2';
  if (speed === 5) return '5';
  if (speed === 10) return '10';
  return '1';
}

function currentDocVariants(): string[] {
  if (typeof document === 'undefined') return [];
  const raw = document.documentElement.getAttribute('data-pc-variant') ?? '';
  return raw.split(/\s+/).filter(Boolean);
}

function renderCardPreview(output: HtmlCssOutput | null, componentName: string): string | null {
  if (!output) return null;
  try {
    return renderHtmlComponentPreviewSvg(output, componentName, {
      width: 224,
      height: 112,
      docVariants: currentDocVariants(),
    });
  } catch {
    return null;
  }
}

export function useHistoryReel(deps: {
  group?: MachineGroup;
  sessionClient: DotworkSessionClient | null;
  getHost: () => StageHost | null;
  getActiveCanvasPath: () => string | null;
  onSnapshotApplied?: (snapshot: StudioSessionSnapshot) => void;
  onNotice?: (kind: 'info' | 'error', text: string) => void;
  onElementScopeActivated?: (target: {
    file: string;
    elementId: string;
    rectKey?: string;
    label: string;
  }) => void;
}): UseHistoryReelResult {
  const depsRef = useRef(deps);
  depsRef.current = deps;

  const renderedTapeIndexRef = useRef<number | null>(null);
  const beatPayloadCacheRef = useRef<
    Map<string, { payload: unknown; mountedArtifacts?: Record<string, CompiledMountArtifact> }>
  >(new Map());

  const sendToHost = useCallback((commands: readonly RendererCommand[]) => {
    const host = depsRef.current.getHost();
    if (!host) return;
    for (const cmd of commands) host.send(cmd);
  }, []);

  const hydrateLiveCommitted = useCallback(async (canvasPath: string | null, signal?: AbortSignal) => {
    const client = depsRef.current.sessionClient;
    const host = depsRef.current.getHost();
    if (!client || !host || !canvasPath || signal?.aborted) return;
    try {
      const compiled = await client.compilePcFile(canvasPath);
      if (signal?.aborted) return;
      if (compiled && depsRef.current.getHost() === host) {
        host.send({ kind: 'applyPayload', payload: compiled.payload });
      }
    } catch {
      // Non-fatal: host keeps last payload if compile fails
    }
  }, []);

  const ctxRef = useRef<{
    ctx: HistoryReelContextHandle;
    group: MachineGroup;
    ownedGroup: MachineGroup | null;
  } | null>(null);
  const makeContext = (
    sharedGroup?: MachineGroup,
  ): { ctx: HistoryReelContextHandle; group: MachineGroup; ownedGroup: MachineGroup | null } => {
    const ownedGroup = sharedGroup ? null : createMachineGroup();
    const group = sharedGroup ?? ownedGroup!;
    const historyPort: HistoryReelPort = {
      async loadReel(opts, signal) {
        const client = depsRef.current.sessionClient;
        if (!client) {
          throw new Error('History Mode requires an active Studio session.');
        }
        const dag = await client.getHistoryBeats();
        if (signal.aborted) throw new Error('aborted');
        const resolvedRef = dag.refs[opts.activeRef] ? opts.activeRef : 'main';
        const tipId = dag.refs[resolvedRef] ?? dag.liveBeatId;
        const lineage = resolveRefLineage(dag.beats, tipId);
        let beatIds = lineage.length > 0 ? lineage : dag.beats.map((b) => b.id);
        let elementScope = opts.elementScope;
        let tape: PatchTapeWindow | null = null;

        if (elementScope) {
          const elBeats = await client.getHistoryElementBeats(
            elementScope.file,
            elementScope.elementId,
            resolvedRef,
          );
          if (signal.aborted) throw new Error('aborted');
          if (elBeats.length > 0) {
            beatIds = elBeats;
            elementScope = { ...elementScope, beatIds: elBeats };
            depsRef.current.onElementScopeActivated?.(elementScope);
          } else {
            elementScope = null;
          }
        }

        if (!elementScope && opts.canvasPath && beatIds.length > 0) {
          try {
            const built = await client.getHistoryPatchTape(opts.canvasPath, beatIds);
            const hasHtmlPayload =
              Boolean(built.initialOutput) ||
              built.steps.some(
                (s) =>
                  (s.kind === 'incremental' && (s.fwd.length > 0 || s.rev.length > 0)) ||
                  (s.kind === 'snapshot' && Boolean(s.toOutput || s.fromOutput)),
              );
            tape = hasHtmlPayload ? built : null;
          } catch {
            tape = null;
          }
        }
        if (signal.aborted) throw new Error('aborted');

        renderedTapeIndexRef.current = null;
        const startIndex = Math.max(0, beatIds.length - 1);
        return {
          canvasPath: opts.canvasPath,
          beats: dag.beats,
          refs: dag.refs,
          activeRef: resolvedRef,
          liveBeatId: dag.liveBeatId,
          timelineBeatIds: beatIds,
          tape,
          playheadIndex: startIndex,
          elementScope,
        };
      },

      async renderPlayhead(opts, signal) {
        const client = depsRef.current.sessionClient;
        const host = depsRef.current.getHost();
        if (!host || signal.aborted) return [];

        if (opts.blinkCommitted) {
          const liveIdx =
            opts.tape && opts.liveBeatId ? opts.tape.beatIds.indexOf(opts.liveBeatId) : -1;
          const renderedIdx = renderedTapeIndexRef.current;
          if (
            opts.tape &&
            !opts.elementScope &&
            opts.activeRef === 'main' &&
            opts.liveUpdatesBehind === 0 &&
            liveIdx >= 0 &&
            renderedIdx !== null
          ) {
            const stepped = stepTapeTo(renderedIdx, liveIdx, opts.tape);
            sendToHost(stepped.commands);
            renderedTapeIndexRef.current = liveIdx;
          } else {
            renderedTapeIndexRef.current = null;
            await hydrateLiveCommitted(opts.canvasPath, signal);
          }
          return [];
        }

        const targetIdx = opts.playheadIndex;
        const targetBeatId = opts.timelineBeatIds[targetIdx] ?? null;
        if (!targetBeatId) return [];

        if (opts.elementScope) {
          if (!client) return [];
          const preview = await client.getHistoryElementPreview(
            targetBeatId,
            opts.elementScope.file,
            opts.elementScope.elementId,
            opts.canvasPath ?? undefined,
          );
          if (signal.aborted || depsRef.current.getHost() !== host) return [];
          if (preview.mode === 'nativeCrop') {
            host.send({
              kind: 'applyPayload',
              payload: {
                historyElementCrop: {
                  baseBeatId: preview.baseBeatId ?? opts.liveBeatId ?? targetBeatId,
                  pastBeatId: targetBeatId,
                  elementId: opts.elementScope.elementId,
                  file: opts.elementScope.file,
                  rectKey: opts.elementScope.rectKey,
                },
              },
            });
          } else {
            if (preview.mountedArtifacts && Object.keys(preview.mountedArtifacts).length > 0) {
              host.send({ kind: 'updateMountedArtifacts', artifacts: preview.mountedArtifacts });
            }
            host.send({ kind: 'applyPayload', payload: preview.output });
          }
          renderedTapeIndexRef.current = null;
          return [];
        }

        if (opts.tape) {
          const currentRendered = renderedTapeIndexRef.current;
          if (currentRendered === null) {
            if (opts.tape.initialOutput) {
              sendToHost([{ kind: 'applyPayload', payload: opts.tape.initialOutput }]);
            }
            const stepped = stepTapeTo(0, targetIdx, opts.tape);
            sendToHost(stepped.commands);
            const hashes = stepped.scriptHashes ?? resolveTapeScriptHashesAt(targetIdx, opts.tape);
            if (Object.keys(hashes).length > 0) {
              sendToHost([
                {
                  kind: 'applyPayload',
                  payload: {
                    __dwScriptContext: true,
                    historyBeatId: targetBeatId,
                    scriptHashes: hashes,
                  },
                },
              ]);
            }
            renderedTapeIndexRef.current = targetIdx;
            return stepped.changedVirtIds;
          }
          const stepped = stepTapeTo(currentRendered, targetIdx, opts.tape);
          sendToHost(stepped.commands);
          if (stepped.scriptsChanged) {
            sendToHost([
              {
                kind: 'applyPayload',
                payload: {
                  __dwScriptContext: true,
                  historyBeatId: targetBeatId,
                  scriptHashes: stepped.scriptHashes ?? {},
                },
              },
            ]);
          }
          renderedTapeIndexRef.current = targetIdx;
          return stepped.changedVirtIds;
        }

        if (!client || targetBeatId === opts.liveBeatId) return [];
        const cacheKey = `${targetBeatId}::${opts.canvasPath ?? ''}`;
        const cached = beatPayloadCacheRef.current.get(cacheKey);
        if (cached) {
          if (cached.mountedArtifacts && Object.keys(cached.mountedArtifacts).length > 0) {
            host.send({ kind: 'updateMountedArtifacts', artifacts: cached.mountedArtifacts });
          }
          host.send({ kind: 'applyPayload', payload: cached.payload });
          return [];
        }
        const compiled = await client.compileHistoryBeat(targetBeatId, opts.canvasPath);
        if (signal.aborted || depsRef.current.getHost() !== host) return [];
        const taggedPayload =
          compiled.payload &&
          typeof compiled.payload === 'object' &&
          !Array.isArray(compiled.payload)
            ? { ...(compiled.payload as Record<string, unknown>), historyBeatId: targetBeatId }
            : compiled.payload;
        beatPayloadCacheRef.current.set(cacheKey, {
          payload: taggedPayload,
          mountedArtifacts: compiled.mountedArtifacts,
        });
        if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
          host.send({ kind: 'updateMountedArtifacts', artifacts: compiled.mountedArtifacts });
        }
        host.send({ kind: 'applyPayload', payload: taggedPayload });
        renderedTapeIndexRef.current = null;
        return [];
      },

      async hydrateLive(canvasPath, signal) {
        renderedTapeIndexRef.current = null;
        await hydrateLiveCommitted(canvasPath ?? depsRef.current.getActiveCanvasPath(), signal);
      },

      async prepareCommit(opts, signal) {
        const client = depsRef.current.sessionClient;
        const beatId = opts.timelineBeatIds[opts.playheadIndex] ?? null;
        if (!client || !beatId) throw new Error('No beat selected to prepare.');
        const pick = buildDraftPickForState({
          beatId,
          canvasPath: opts.canvasPath,
          elementScope: opts.elementScope,
          strategy: opts.strategy ?? DEFAULT_STRATEGY,
          fullGraph: opts.fullGraph,
        });
        const prepared = await client.prepareHistoryCommit({
          picks: [pick],
          includeGallery: true,
        });
        if (signal.aborted) throw new Error('aborted');
        return prepared;
      },

      async applyPrepared(opts, signal) {
        const client = depsRef.current.sessionClient;
        const beatId = opts.prepared?.beatId ?? opts.timelineBeatIds[opts.playheadIndex] ?? null;
        if (!client || !beatId) throw new Error('No prepared commit to apply.');
        const strategy = opts.strategy ?? DEFAULT_STRATEGY;
        const pick = buildDraftPickForState({
          beatId,
          canvasPath: opts.canvasPath,
          elementScope: opts.elementScope,
          strategy,
          fullGraph: opts.fullGraph,
        });
        const beatLabel = opts.beats.find((b) => b.id === beatId)?.label ?? beatId;
        const label = opts.elementScope
          ? `Restore ${opts.elementScope.label} (${strategy.kind}) from ${beatLabel}`
          : `Restore from ${beatLabel}`;
        const result = await client.applyHistoryCommit({
          picks: [pick],
          author: 'designer',
          label,
          allowWarnings: opts.allowWarnings,
        });
        // `active.applying` blocks exit/ref-switch during disk write so hydration always runs cleanly.
        depsRef.current.onSnapshotApplied?.(result.snapshot);
        renderedTapeIndexRef.current = null;
        await hydrateLiveCommitted(opts.canvasPath, signal);
        depsRef.current.onNotice?.('info', `${label} · 1× Undo`);
      },

      async bookmarkBeat(beatId, bookmarked, signal) {
        const client = depsRef.current.sessionClient;
        if (!client || signal.aborted) return;
        await client.bookmarkHistoryBeat(beatId, bookmarked);
      },

      async addBeatNote(req, signal) {
        const client = depsRef.current.sessionClient;
        if (!client || signal.aborted) return;
        await client.addHistoryBeatNote(req.beatId, req.text, {
          sourceId: req.sourceId,
          path: req.path,
        });
      },

      async createTake(refName, fromBeatId, signal) {
        const client = depsRef.current.sessionClient;
        if (!client || signal.aborted) throw new Error('No active session.');
        const created = await client.createHistoryTake(refName, fromBeatId);
        if (!signal.aborted) {
          depsRef.current.onNotice?.('info', `Created take "${created.refName}".`);
        }
        return { refName: created.refName, refs: created.refs };
      },

      async deleteTake(refName, signal) {
        const client = depsRef.current.sessionClient;
        if (!client || signal.aborted) throw new Error('No active session.');
        const res = await client.deleteHistoryTake(refName);
        if (!signal.aborted) {
          depsRef.current.onNotice?.('info', `Deleted take "${refName}".`);
        }
        return { refs: res.refs };
      },

      async seedTakes(signal) {
        const client = depsRef.current.sessionClient;
        if (!client || signal.aborted) return { takes: [], refs: {} };
        const dag = await client.getHistoryBeats();
        const byId = new Map(dag.beats.map((b) => [b.id, b]));
        const takes: ActiveHistoryTakeSummary[] = Object.entries(dag.refs)
          .filter(([name]) => name !== 'main')
          .map(([refName, beatId]) => {
            const b = byId.get(beatId);
            return { refName, beatId, label: b?.label, author: b?.author };
          });
        return { takes, refs: dag.refs };
      },
    };

    const ctx = createHistoryReelContext({
      pure: historyReelPure,
      io: historyReelIo,
      ports: { historyPort },
      group,
      onEvent(ev) {
        if (ev.type === 'bookmarkBeat.fail' || ev.type === 'createTake.fail' || ev.type === 'deleteTake.fail') {
          depsRef.current.onNotice?.('error', ev.msg);
        }
      },
    });
    return { ctx, group, ownedGroup };
  };

  if (
    !ctxRef.current ||
    (deps.group && ctxRef.current.group !== deps.group) ||
    ctxRef.current.ctx.inspect().disposed
  ) {
    ctxRef.current = makeContext(deps.group);
  }
  const [, bumpCtxVersion] = useState(0);
  useEffect(() => {
    if (
      !ctxRef.current ||
      (deps.group && ctxRef.current.group !== deps.group) ||
      ctxRef.current.ctx.inspect().disposed
    ) {
      ctxRef.current = makeContext(deps.group);
      bumpCtxVersion((v) => v + 1);
    }
    const active = ctxRef.current!;
    return () => {
      active.ctx.dispose();
      active.ownedGroup?.dispose();
    };
  }, [deps.group]);

  const ctx = ctxRef.current.ctx;
  const state = machineHooks.useMachineView(ctx, 'state');
  const activeTakes = machineHooks.useMachineView(ctx, 'activeTakes');

  const isActiveRef = useRef<boolean>(false);
  isActiveRef.current = state.active;

  // Seed active Takes badge on session mount via `historyReel.machine` (`seedTakes` latest-fenced effect).
  useEffect(() => {
    if (!deps.sessionClient) {
      ctx.in.activeTakesSynced({ takes: [], refs: {} });
      return;
    }
    ctx.in.seedTakesRequested();
  }, [deps.sessionClient, ctx]);

  const enterHistoryMode = useCallback(
    async (opts?: {
      canvasPath?: string | null;
      refName?: string;
      elementTarget?: { file: string; elementId: string; rectKey?: string; label: string } | null;
    }) => {
      if (!depsRef.current.sessionClient) {
        depsRef.current.onNotice?.('error', 'History Mode requires an active Studio session.');
        return;
      }
      const canvasPath = opts?.canvasPath ?? depsRef.current.getActiveCanvasPath();
      const elementScope = opts?.elementTarget
        ? { ...opts.elementTarget, beatIds: [] }
        : null;
      ctxRef.current?.ctx.in.enterRequested({
        canvasPath,
        refName: opts?.refName ?? 'main',
        elementScope,
      });
    },
    [],
  );

  const exitHistoryMode = useCallback(async () => {
    ctxRef.current?.ctx.in.exitRequested();
  }, []);

  const seekToIndex = useCallback((rawIndex: number) => {
    ctxRef.current?.ctx.in.seeked({ index: Math.max(0, Math.floor(rawIndex)) });
  }, []);

  const togglePlay = useCallback(() => {
    ctxRef.current?.ctx.in.playToggled();
  }, []);

  const setPlaybackSpeed = useCallback((speed: HistoryPlaybackSpeed) => {
    ctxRef.current?.ctx.in.speedSet({ speed: toSpeedToken(speed) });
  }, []);

  const toggleBlinkCommitted = useCallback(() => {
    ctxRef.current?.ctx.in.blinkToggled();
  }, []);

  const selectTakeRef = useCallback(async (refName: string) => {
    ctxRef.current?.ctx.in.refSelected({ refName });
  }, []);

  const enterElementTimeMachine = useCallback(
    async (target: { file: string; elementId: string; rectKey?: string; label: string }) => {
      ctxRef.current?.ctx.in.elementScopeSet({ scope: { ...target, beatIds: [] } });
    },
    [],
  );

  const clearElementTimeMachine = useCallback(async () => {
    const cur = ctxRef.current?.ctx.views.state();
    if (!cur?.active || !cur.elementScope) return;
    ctxRef.current?.ctx.in.elementScopeSet({ scope: null });
  }, []);

  const toggleBookmark = useCallback(async (beatIdOverride?: string) => {
    ctxRef.current?.ctx.in.bookmarkRequested({ beatId: beatIdOverride ?? null });
  }, []);

  const prepareCommit = useCallback(
    async (opts?: { strategy?: GraftStrategy; fullGraph?: boolean }) => {
      ctxRef.current?.ctx.in.prepareRequested({
        strategy: opts?.strategy ?? null,
        fullGraph: opts?.fullGraph ?? true,
      });
    },
    [],
  );

  const setPrepareStrategy = useCallback(async (strategy: GraftStrategy) => {
    ctxRef.current?.ctx.in.prepareStrategySet({ strategy });
  }, []);

  const dismissPrepared = useCallback(() => {
    ctxRef.current?.ctx.in.preparedDismissed();
  }, []);

  const applyPrepared = useCallback(async (allowWarnings = false) => {
    ctxRef.current?.ctx.in.applyRequested({ allowWarnings });
  }, []);

  const refreshLiveBeats = useCallback(async () => {
    const cur = ctxRef.current?.ctx.views.state();
    if (!cur?.active) return;
    ctxRef.current?.ctx.in.enterRequested({
      canvasPath: cur.canvasPath,
      refName: cur.activeRef,
      elementScope: cur.elementScope,
    });
  }, []);

  const addBeatNote = useCallback(
    async (
      text: string,
      opts?: { beatId?: string; sourceId?: string | null; path?: string | null },
    ) => {
      ctxRef.current?.ctx.in.beatNoteRequested({
        text,
        beatId: opts?.beatId ?? null,
        sourceId: opts?.sourceId ?? null,
        path: opts?.path ?? null,
      });
    },
    [],
  );

  const syncActiveTakes = useCallback(
    (takes: ActiveHistoryTakeSummary[], refs: Record<string, string>) => {
      ctxRef.current?.ctx.in.activeTakesSynced({ takes, refs });
    },
    [],
  );

  const notifyLiveUpdated = useCallback(() => {
    ctxRef.current?.ctx.in.liveUpdated();
  }, []);

  const createTake = useCallback(async (refName: string, fromBeatId?: string) => {
    ctxRef.current?.ctx.in.takeCreateRequested({ refName, fromBeatId: fromBeatId ?? null });
  }, []);

  const deleteTake = useCallback(async (refName: string) => {
    ctxRef.current?.ctx.in.takeDeleteRequested({ refName });
  }, []);

  const beatById = useMemo(() => {
    const map = new Map<string, HistoryBeat>();
    for (const b of state.beats) map.set(b.id, b);
    return map;
  }, [state.beats]);

  const timelineBeats = useMemo(
    () =>
      state.timelineBeatIds
        .map((id) => beatById.get(id))
        .filter((b): b is HistoryBeat => Boolean(b)),
    [beatById, state.timelineBeatIds],
  );

  const activeBeat = useMemo(() => {
    const id = state.timelineBeatIds[state.playheadIndex];
    return id ? (beatById.get(id) ?? null) : null;
  }, [beatById, state.playheadIndex, state.timelineBeatIds]);

  const beatMagnitudes = useMemo(
    () => deriveBeatMagnitudes(state.timelineBeatIds, state.tape),
    [state.tape, state.timelineBeatIds],
  );

  const galleryCards = useMemo<RenderedImpactGalleryCard[]>(() => {
    if (!state.prepared?.impactGallery?.length) return [];
    const client = deps.sessionClient;
    return state.prepared.impactGallery.map((card) => ({
      ...card,
      beforeImageUrl:
        renderCardPreview(card.beforeOutput, card.componentName) ??
        (card.beforeSnapSha256 && client ? client.historyBlobUrl(card.beforeSnapSha256) : null),
      afterImageUrl:
        renderCardPreview(card.afterOutput, card.componentName) ??
        (card.afterSnapSha256 && client ? client.historyBlobUrl(card.afterSnapSha256) : null),
    }));
  }, [deps.sessionClient, state.prepared]);

  const actions = useMemo<HistoryReelActions>(
    () => ({
      enterHistoryMode,
      exitHistoryMode,
      seekToIndex,
      togglePlay,
      setPlaybackSpeed,
      toggleBlinkCommitted,
      selectTakeRef,
      createTake,
      deleteTake,
      enterElementTimeMachine,
      clearElementTimeMachine,
      toggleBookmark,
      addBeatNote,
      prepareCommit,
      setPrepareStrategy,
      dismissPrepared,
      applyPrepared,
      refreshLiveBeats,
      notifyLiveUpdated,
      syncActiveTakes,
    }),
    [
      enterHistoryMode,
      exitHistoryMode,
      seekToIndex,
      togglePlay,
      setPlaybackSpeed,
      toggleBlinkCommitted,
      selectTakeRef,
      createTake,
      deleteTake,
      enterElementTimeMachine,
      clearElementTimeMachine,
      toggleBookmark,
      addBeatNote,
      prepareCommit,
      setPrepareStrategy,
      dismissPrepared,
      applyPrepared,
      refreshLiveBeats,
      notifyLiveUpdated,
      syncActiveTakes,
    ],
  );

  return {
    state,
    actions,
    activeBeat,
    activeTakes,
    timelineBeats,
    beatMagnitudes,
    galleryCards,
    isActiveRef,
  };
}
