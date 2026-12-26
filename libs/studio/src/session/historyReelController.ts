// Pure zero-React History Reel controller wrapping Tinkertank `historyReel.machine`.

import { renderHtmlComponentPreviewSvg, type HtmlCssOutput } from '@dotwork/html-host';
import type {
  CompiledMountArtifact,
  RenderEngineRegistry,
  RendererCommand,
  StageHost,
} from '@dotwork/stage-protocol';
import { selectActiveProject } from '../app/selectors.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import type { CanvasPreviewRestoreResult } from './canvasPreviewLease.ts';
import type { CompiledPayloadHydrator } from './compiledPayload.ts';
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

export interface HistoryReelSnapshot {
  state: HistoryReelState;
  activeBeat: HistoryBeat | null;
  activeTakes: readonly ActiveHistoryTakeSummary[];
  timelineBeats: HistoryBeat[];
  beatMagnitudes: number[];
  galleryCards: RenderedImpactGalleryCard[];
}

export interface HistoryReelController {
  readonly ctx: HistoryReelContextHandle;
  readonly actions: HistoryReelActions;
  getSnapshot(): HistoryReelSnapshot;
  isActive(): boolean;
  /** Exit History Mode (if active) and await authoritative live canvas restoration. */
  dismissAndWaitForLive(): Promise<CanvasPreviewRestoreResult>;
  /** Await any in-flight live hydration from a recent History Mode exit. */
  waitForLiveHydration(): Promise<CanvasPreviewRestoreResult>;
  subscribe(listener: () => void): () => void;
  setSessionClient(client: DotworkSessionClient | null): void;
  dispose(): void;
}

const DEFAULT_STRATEGY: GraftStrategy = { kind: 'detach', preserveHeadProps: true };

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

export function createHistoryReelController(deps: {
  group?: MachineGroup;
  studio?: StudioRuntime;
  payloadHydrator?: CompiledPayloadHydrator;
  engineRegistry?: RenderEngineRegistry;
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
}): HistoryReelController {
  let sessionClient = deps.sessionClient;
  let renderedTapeIndex: number | null = null;
  let inFlightExitHydrate: Promise<CanvasPreviewRestoreResult> | null = null;
  let lastHydrateError: string | null = null;
  let exitResolvers: Array<(res: CanvasPreviewRestoreResult) => void> = [];
  const beatPayloadCache = new Map<
    string,
    { payload: unknown; mountedArtifacts?: Record<string, CompiledMountArtifact> }
  >();

  const flushExitResolvers = (res: CanvasPreviewRestoreResult) => {
    if (exitResolvers.length === 0) return;
    const pending = exitResolvers;
    exitResolvers = [];
    for (const resolve of pending) resolve(res);
  };

  const sendToHost = (commands: readonly RendererCommand[]) => {
    const host = deps.getHost();
    if (!host) return;
    for (const cmd of commands) host.send(cmd);
  };

  const hydrateLiveCommitted = async (
    canvasPath: string | null,
    signal?: AbortSignal,
  ): Promise<CanvasPreviewRestoreResult> => {
    const client = sessionClient;
    const host = deps.getHost();
    if (signal?.aborted) {
      return { ok: false, error: 'History live restoration was aborted.' };
    }
    if (!client || !host || !canvasPath) {
      return { ok: true };
    }
    const hydrator = deps.payloadHydrator;
    const hydratorGen = hydrator ? hydrator.nextGen() : null;
    const run = (async (): Promise<CanvasPreviewRestoreResult> => {
      try {
        // Bypass stale in-flight HTTP compile dedupe so exiting History ALWAYS reads fresh live state
        const compiled = await client.compilePcFile(canvasPath, { bypassInFlight: true });
        if (signal?.aborted) {
          return { ok: false, error: 'History live restoration was aborted.' };
        }
        if (deps.getHost() !== host) {
          return { ok: true };
        }
        if (hydrator && deps.studio && hydratorGen !== null) {
          if (!hydrator.isCurrent(hydratorGen)) {
            const latestOk = await hydrator.awaitLatest();
            if (!latestOk) {
              return {
                ok: false,
                error: 'Failed to restore live canvas from History: superseding live compile failed.',
              };
            }
            return { ok: true };
          }
          if (!compiled) {
            return {
              ok: false,
              error: 'Failed to restore live canvas from History: server returned no payload.',
            };
          }
          const st = deps.studio.getState();
          const project = selectActiveProject(st);
          const targetId = project?.targetId ?? st.session.pcTree?.target ?? null;
          const plugin =
            targetId && deps.engineRegistry ? (deps.engineRegistry.get(targetId) ?? null) : null;
          hydrator.apply({
            compiled,
            pcPath: canvasPath,
            projectId: st.workspace.openProjectId ?? '',
            plugin,
            host,
            state: st,
            studio: deps.studio,
            attachPcPathToPayload: true,
          });
        } else {
          if (!compiled) {
            return {
              ok: false,
              error: 'Failed to restore live canvas from History: server returned no payload.',
            };
          }
          if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
            host.send({ kind: 'updateMountedArtifacts', artifacts: compiled.mountedArtifacts });
          }
          const payload =
            compiled.payload &&
            typeof compiled.payload === 'object' &&
            !Array.isArray(compiled.payload)
              ? { ...(compiled.payload as Record<string, unknown>), pcPath: canvasPath }
              : compiled.payload;
          host.send({ kind: 'applyPayload', payload });
        }
        return { ok: true };
      } catch (err) {
        const msg = `Failed to restore live canvas from History: ${err instanceof Error ? err.message : String(err)}`;
        return { ok: false, error: msg };
      }
    })();
    if (hydrator && hydratorGen !== null) {
      hydrator.trackPending(
        hydratorGen,
        run.then((r) => r.ok),
      );
    }
    return run;
  };

  const ownedGroup = deps.group ? null : createMachineGroup();
  const group = deps.group ?? ownedGroup!;

  const historyPort: HistoryReelPort = {
    async loadReel(opts, signal) {
      const client = sessionClient;
      if (!client) throw new Error('History Mode requires an active Studio session.');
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
          deps.onElementScopeActivated?.(elementScope);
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

      renderedTapeIndex = null;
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
      const client = sessionClient;
      const host = deps.getHost();
      if (!host || signal.aborted) return [];

      if (opts.blinkCommitted) {
        const liveIdx =
          opts.tape && opts.liveBeatId ? opts.tape.beatIds.indexOf(opts.liveBeatId) : -1;
        if (
          opts.tape &&
          !opts.elementScope &&
          opts.activeRef === 'main' &&
          opts.liveUpdatesBehind === 0 &&
          liveIdx >= 0 &&
          renderedTapeIndex !== null
        ) {
          const stepped = stepTapeTo(renderedTapeIndex, liveIdx, opts.tape);
          sendToHost(stepped.commands);
          renderedTapeIndex = liveIdx;
        } else {
          renderedTapeIndex = null;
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
        if (signal.aborted || deps.getHost() !== host) return [];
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
        renderedTapeIndex = null;
        return [];
      }

      if (opts.tape) {
        if (renderedTapeIndex === null) {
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
          renderedTapeIndex = targetIdx;
          return stepped.changedVirtIds;
        }
        const stepped = stepTapeTo(renderedTapeIndex, targetIdx, opts.tape);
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
        renderedTapeIndex = targetIdx;
        return stepped.changedVirtIds;
      }

      if (!client || targetBeatId === opts.liveBeatId) return [];
      const cacheKey = `${targetBeatId}::${opts.canvasPath ?? ''}`;
      const cached = beatPayloadCache.get(cacheKey);
      if (cached) {
        if (cached.mountedArtifacts && Object.keys(cached.mountedArtifacts).length > 0) {
          host.send({ kind: 'updateMountedArtifacts', artifacts: cached.mountedArtifacts });
        }
        host.send({ kind: 'applyPayload', payload: cached.payload });
        return [];
      }
      const compiled = await client.compileHistoryBeat(targetBeatId, opts.canvasPath);
      if (signal.aborted || deps.getHost() !== host) return [];
      const taggedPayload =
        compiled.payload &&
        typeof compiled.payload === 'object' &&
        !Array.isArray(compiled.payload)
          ? { ...(compiled.payload as Record<string, unknown>), historyBeatId: targetBeatId }
          : compiled.payload;
      beatPayloadCache.set(cacheKey, {
        payload: taggedPayload,
        mountedArtifacts: compiled.mountedArtifacts,
      });
      if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
        host.send({ kind: 'updateMountedArtifacts', artifacts: compiled.mountedArtifacts });
      }
      host.send({ kind: 'applyPayload', payload: taggedPayload });
      renderedTapeIndex = null;
      return [];
    },

    async hydrateLive(canvasPath, signal) {
      renderedTapeIndex = null;
      const promise = hydrateLiveCommitted(canvasPath ?? deps.getActiveCanvasPath(), signal);
      inFlightExitHydrate = promise;
      const res = await promise;
      if (inFlightExitHydrate === promise) {
        inFlightExitHydrate = null;
      }
      lastHydrateError = res.ok ? null : res.error;
      flushExitResolvers(res);
      if (!res.ok) {
        throw new Error(res.error);
      }
    },

    async prepareCommit(opts, signal) {
      const client = sessionClient;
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
      const client = sessionClient;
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
      deps.onSnapshotApplied?.(result.snapshot);
      renderedTapeIndex = null;
      await hydrateLiveCommitted(opts.canvasPath, signal);
      deps.onNotice?.('info', `${label} · 1× Undo`);
    },

    async bookmarkBeat(beatId, bookmarked, signal) {
      const client = sessionClient;
      if (!client || signal.aborted) return;
      await client.bookmarkHistoryBeat(beatId, bookmarked);
    },

    async addBeatNote(req, signal) {
      const client = sessionClient;
      if (!client || signal.aborted) return;
      await client.addHistoryBeatNote(req.beatId, req.text, {
        sourceId: req.sourceId,
        path: req.path,
      });
    },

    async createTake(refName, fromBeatId, signal) {
      const client = sessionClient;
      if (!client || signal.aborted) throw new Error('No active session.');
      const created = await client.createHistoryTake(refName, fromBeatId);
      if (!signal.aborted) {
        deps.onNotice?.('info', `Created take "${created.refName}".`);
      }
      return { refName: created.refName, refs: created.refs };
    },

    async deleteTake(refName, signal) {
      const client = sessionClient;
      if (!client || signal.aborted) throw new Error('No active session.');
      const res = await client.deleteHistoryTake(refName);
      if (!signal.aborted) {
        deps.onNotice?.('info', `Deleted take "${refName}".`);
      }
      return { refs: res.refs };
    },

    async seedTakes(signal) {
      const client = sessionClient;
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
      if (
        ev.type === 'bookmarkBeat.fail' ||
        ev.type === 'createTake.fail' ||
        ev.type === 'deleteTake.fail'
      ) {
        deps.onNotice?.('error', ev.msg);
      }
    },
  });

  // Memoize expensive derived arrays by reference equality on machine views
  let lastStateRef: HistoryReelState | null = null;
  let lastTakesRef: readonly ActiveHistoryTakeSummary[] | null = null;
  let cachedSnap: HistoryReelSnapshot | null = null;

  const getSnapshot = (): HistoryReelSnapshot => {
    const state = ctx.views.state();
    const activeTakes = ctx.views.activeTakes();
    if (cachedSnap && state === lastStateRef && activeTakes === lastTakesRef) {
      return cachedSnap;
    }
    const beatById = new Map<string, HistoryBeat>();
    for (const b of state.beats) beatById.set(b.id, b);
    const timelineBeats = state.timelineBeatIds
      .map((id) => beatById.get(id))
      .filter((b): b is HistoryBeat => Boolean(b));
    const activeId = state.timelineBeatIds[state.playheadIndex];
    const activeBeat = activeId ? (beatById.get(activeId) ?? null) : null;
    const beatMagnitudes = deriveBeatMagnitudes(state.timelineBeatIds, state.tape);
    const galleryCards: RenderedImpactGalleryCard[] = state.prepared?.impactGallery?.length
      ? state.prepared.impactGallery.map((card) => ({
          ...card,
          beforeImageUrl:
            renderCardPreview(card.beforeOutput, card.componentName) ??
            (card.beforeSnapSha256 && sessionClient
              ? sessionClient.historyBlobUrl(card.beforeSnapSha256)
              : null),
          afterImageUrl:
            renderCardPreview(card.afterOutput, card.componentName) ??
            (card.afterSnapSha256 && sessionClient
              ? sessionClient.historyBlobUrl(card.afterSnapSha256)
              : null),
        }))
      : [];
    lastStateRef = state;
    lastTakesRef = activeTakes;
    cachedSnap = {
      state,
      activeBeat,
      activeTakes,
      timelineBeats,
      beatMagnitudes,
      galleryCards,
    };
    return cachedSnap;
  };

  if (sessionClient) {
    ctx.in.seedTakesRequested();
  } else {
    ctx.in.activeTakesSynced({ takes: [], refs: {} });
  }

  const waitForLiveHydration = async (): Promise<CanvasPreviewRestoreResult> => {
    if (inFlightExitHydrate) {
      return inFlightExitHydrate;
    }
    if (lastHydrateError !== null) {
      const retry = hydrateLiveCommitted(deps.getActiveCanvasPath());
      inFlightExitHydrate = retry;
      const res = await retry;
      if (inFlightExitHydrate === retry) inFlightExitHydrate = null;
      lastHydrateError = res.ok ? null : res.error;
      return res;
    }
    return { ok: true };
  };

  const dismissAndWaitForLive = async (): Promise<CanvasPreviewRestoreResult> => {
    if (!ctx.views.state().active) {
      return waitForLiveHydration();
    }
    const done = new Promise<CanvasPreviewRestoreResult>((resolve) => {
      exitResolvers.push(resolve);
    });
    ctx.in.exitRequested();
    // If the state transition did not launch `hydrateLive` synchronously (already inactive), settle now
    if (!ctx.views.state().active && !inFlightExitHydrate && exitResolvers.length > 0) {
      const res = await waitForLiveHydration();
      flushExitResolvers(res);
      return res;
    }
    return done;
  };

  const actions: HistoryReelActions = {
    async enterHistoryMode(opts) {
      if (!sessionClient) {
        deps.onNotice?.('error', 'History Mode requires an active Studio session.');
        return;
      }
      lastHydrateError = null;
      flushExitResolvers({
        ok: false,
        error: 'History Mode was re-entered before live restore completed.',
      });
      const canvasPath = opts?.canvasPath ?? deps.getActiveCanvasPath();
      const elementScope = opts?.elementTarget ? { ...opts.elementTarget, beatIds: [] } : null;
      ctx.in.enterRequested({
        canvasPath,
        refName: opts?.refName ?? 'main',
        elementScope,
      });
    },
    async exitHistoryMode() {
      await dismissAndWaitForLive();
    },
    seekToIndex(rawIndex) {
      ctx.in.seeked({ index: Math.max(0, Math.floor(rawIndex)) });
    },
    togglePlay() {
      ctx.in.playToggled();
    },
    setPlaybackSpeed(speed) {
      ctx.in.speedSet({ speed: toSpeedToken(speed) });
    },
    toggleBlinkCommitted() {
      ctx.in.blinkToggled();
    },
    async selectTakeRef(refName) {
      ctx.in.refSelected({ refName });
    },
    async createTake(refName, fromBeatId) {
      ctx.in.takeCreateRequested({ refName, fromBeatId: fromBeatId ?? null });
    },
    async deleteTake(refName) {
      ctx.in.takeDeleteRequested({ refName });
    },
    async enterElementTimeMachine(target) {
      ctx.in.elementScopeSet({ scope: { ...target, beatIds: [] } });
    },
    async clearElementTimeMachine() {
      const cur = ctx.views.state();
      if (!cur.active || !cur.elementScope) return;
      ctx.in.elementScopeSet({ scope: null });
    },
    async toggleBookmark(beatIdOverride) {
      ctx.in.bookmarkRequested({ beatId: beatIdOverride ?? null });
    },
    async addBeatNote(text, opts) {
      ctx.in.beatNoteRequested({
        text,
        beatId: opts?.beatId ?? null,
        sourceId: opts?.sourceId ?? null,
        path: opts?.path ?? null,
      });
    },
    async prepareCommit(opts) {
      ctx.in.prepareRequested({
        strategy: opts?.strategy ?? null,
        fullGraph: opts?.fullGraph ?? true,
      });
    },
    async setPrepareStrategy(strategy) {
      ctx.in.prepareStrategySet({ strategy });
    },
    dismissPrepared() {
      ctx.in.preparedDismissed();
    },
    async applyPrepared(allowWarnings = false) {
      ctx.in.applyRequested({ allowWarnings });
    },
    async refreshLiveBeats() {
      const cur = ctx.views.state();
      if (!cur.active) return;
      ctx.in.enterRequested({
        canvasPath: cur.canvasPath,
        refName: cur.activeRef,
        elementScope: cur.elementScope,
      });
    },
    notifyLiveUpdated() {
      ctx.in.liveUpdated();
    },
    syncActiveTakes(takes, refs) {
      ctx.in.activeTakesSynced({ takes, refs });
    },
  };

  return {
    ctx,
    actions,
    getSnapshot,
    isActive: () => ctx.views.state().active,
    dismissAndWaitForLive,
    waitForLiveHydration,
    subscribe(listener) {
      const u1 = ctx.subscribeView('state', listener);
      const u2 = ctx.subscribeView('activeTakes', listener);
      return () => {
        u1();
        u2();
      };
    },
    setSessionClient(next) {
      if (next === sessionClient) return;
      sessionClient = next;
      cachedSnap = null;
      if (sessionClient) {
        ctx.in.seedTakesRequested();
      } else {
        ctx.in.activeTakesSynced({ takes: [], refs: {} });
      }
    },
    dispose() {
      flushExitResolvers({ ok: false, error: 'History controller disposed before live restore finished.' });
      ctx.dispose();
      ownedGroup?.dispose();
    },
  };
}
