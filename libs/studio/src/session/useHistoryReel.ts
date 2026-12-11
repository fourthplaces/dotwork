import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { renderHtmlComponentPreviewSvg, type HtmlCssOutput } from '@dotwork/html-host';
import type { CompiledMountArtifact, RendererCommand, StageHost } from '@dotwork/stage-protocol';
import {
  buildDraftPickForState,
  computeStepDelayMs,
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
  activeTakes: ActiveHistoryTakeSummary[];
  timelineBeats: HistoryBeat[];
  beatMagnitudes: number[];
  galleryCards: RenderedImpactGalleryCard[];
  isActiveRef: React.RefObject<boolean>;
}

const DEFAULT_STRATEGY: GraftStrategy = { kind: 'detach', preserveHeadProps: true };

const INITIAL_STATE: HistoryReelState = {
  active: false,
  loading: false,
  canvasPath: null,
  beats: [],
  refs: {},
  activeRef: 'main',
  liveBeatId: null,
  timelineBeatIds: [],
  tape: null,
  playheadIndex: 0,
  playing: false,
  playbackSpeed: 1,
  blinkCommitted: false,
  elementScope: null,
  changedVirtIds: [],
  liveUpdatesBehind: 0,
  prepareStrategy: DEFAULT_STRATEGY,
  prepared: null,
  preparing: false,
  applying: false,
  error: null,
};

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
  const onElementScopeActivatedRef = useRef(deps.onElementScopeActivated);
  onElementScopeActivatedRef.current = deps.onElementScopeActivated;
  const [state, setState] = useState<HistoryReelState>(INITIAL_STATE);
  const [activeTakes, setActiveTakes] = useState<ActiveHistoryTakeSummary[]>([]);
  const stateRef = useRef<HistoryReelState>(INITIAL_STATE);
  stateRef.current = state;

  const isActiveRef = useRef<boolean>(false);
  isActiveRef.current = state.active;

  const opGenRef = useRef<number>(0);
  const renderedTapeIndexRef = useRef<number | null>(null);
  const prepareFullGraphRef = useRef<boolean>(false);
  // Client-local compiled payload cache for non-HTML targets (Brushwork, Skin, Custom engines)
  // so scrubbing back-and-forth across historical beats is 0ms instant after first load!
  const beatPayloadCacheRef = useRef<
    Map<string, { payload: unknown; mountedArtifacts?: Record<string, CompiledMountArtifact> }>
  >(new Map());

  // Seed active Takes badge on session mount so pre-existing AI Takes appear immediately in Top Bar.
  useEffect(() => {
    const client = deps.sessionClient;
    if (!client) {
      setActiveTakes([]);
      return;
    }
    let cancelled = false;
    void client
      .getHistoryBeats()
      .then((dag) => {
        if (cancelled) return;
        const byId = new Map(dag.beats.map((b) => [b.id, b]));
        const takes: ActiveHistoryTakeSummary[] = Object.entries(dag.refs)
          .filter(([name]) => name !== 'main')
          .map(([refName, beatId]) => {
            const b = byId.get(beatId);
            return { refName, beatId, label: b?.label, author: b?.author };
          });
        setActiveTakes(takes);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [deps.sessionClient]);

  const applyUniversalBeatPayload = useCallback(
    async (beatId: string, canvasPath: string | null, gen: number) => {
      const client = deps.sessionClient;
      const host = deps.getHost();
      if (!client || !host) return;
      const cacheKey = `${beatId}::${canvasPath ?? ''}`;
      const cached = beatPayloadCacheRef.current.get(cacheKey);
      if (cached) {
        if (cached.mountedArtifacts && Object.keys(cached.mountedArtifacts).length > 0) {
          host.send({ kind: 'updateMountedArtifacts', artifacts: cached.mountedArtifacts });
        }
        host.send({ kind: 'applyPayload', payload: cached.payload });
        return;
      }
      try {
        const compiled = await client.compileHistoryBeat(beatId, canvasPath);
        if (opGenRef.current !== gen || deps.getHost() !== host) return;
        const taggedPayload =
          compiled.payload && typeof compiled.payload === 'object' && !Array.isArray(compiled.payload)
            ? { ...(compiled.payload as Record<string, unknown>), historyBeatId: beatId }
            : compiled.payload;
        beatPayloadCacheRef.current.set(cacheKey, {
          payload: taggedPayload,
          mountedArtifacts: compiled.mountedArtifacts,
        });
        if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
          host.send({ kind: 'updateMountedArtifacts', artifacts: compiled.mountedArtifacts });
        }
        host.send({ kind: 'applyPayload', payload: taggedPayload });
      } catch (err) {
        if (opGenRef.current !== gen) return;
        setState((prev) => ({
          ...prev,
          error: err instanceof Error ? err.message : String(err),
        }));
      }
    },
    [deps],
  );

  const sendToHost = useCallback(
    (commands: readonly RendererCommand[]) => {
      const host = deps.getHost();
      if (!host) return;
      for (const cmd of commands) {
        host.send(cmd);
      }
    },
    [deps],
  );

  const hydrateLiveCommitted = useCallback(
    async (canvasPath: string | null) => {
      const client = deps.sessionClient;
      const host = deps.getHost();
      if (!client || !host || !canvasPath) return;
      try {
        const compiled = await client.compilePcFile(canvasPath);
        if (compiled && deps.getHost() === host) {
          host.send({ kind: 'applyPayload', payload: compiled.payload });
        }
      } catch {
        // Non-fatal: host keeps last payload if compile fails
      }
    },
    [deps],
  );

  const loadTapeForRef = useCallback(
    async (opts: {
      canvasPath: string | null;
      refName: string;
      beats: HistoryBeat[];
      refs: Record<string, string>;
      liveBeatId: string;
      gen: number;
    }) => {
      const client = deps.sessionClient;
      if (!client) return;
      const tipId = opts.refs[opts.refName] ?? opts.liveBeatId;
      const lineage = resolveRefLineage(opts.beats, tipId);
      const beatIds = lineage.length > 0 ? lineage : opts.beats.map((b) => b.id);
      const startIndex = Math.max(0, beatIds.length - 1);

      let tape: PatchTapeWindow | null = null;
      if (opts.canvasPath && beatIds.length > 0) {
        try {
          const built = await client.getHistoryPatchTape(opts.canvasPath, beatIds);
          // Only treat as an HTML PatchTape when at least one step or initialOutput actually lowered HTML
          // (Brushwork, Skin, and Custom engine canvases fall through cleanly to `compileHistoryBeat`!).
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
      if (opGenRef.current !== opts.gen) return;

      const tipBeatId = beatIds[startIndex] ?? null;
      if (tape && tipBeatId && tipBeatId !== opts.liveBeatId) {
        if (tape.initialOutput) {
          deps.getHost()?.send({ kind: 'applyPayload', payload: tape.initialOutput });
        }
        const stepped = stepTapeTo(0, startIndex, tape);
        sendToHost(stepped.commands);
      } else if (!tape && tipBeatId && tipBeatId !== opts.liveBeatId) {
        await applyUniversalBeatPayload(tipBeatId, opts.canvasPath, opts.gen);
        if (opGenRef.current !== opts.gen) return;
      }
      renderedTapeIndexRef.current = tape ? startIndex : null;

      setState((prev) => ({
        ...prev,
        active: true,
        loading: false,
        canvasPath: opts.canvasPath,
        beats: opts.beats,
        refs: opts.refs,
        activeRef: opts.refName,
        liveBeatId: opts.liveBeatId,
        timelineBeatIds: beatIds,
        tape,
        playheadIndex: startIndex,
        playing: false,
        blinkCommitted: false,
        elementScope: null,
        changedVirtIds: [],
        liveUpdatesBehind: 0,
        prepared: null,
        error: null,
      }));
    },
    [deps, sendToHost],
  );

  const applyElementPreviewAt = useCallback(
    async (
      beatId: string,
      scope: { file: string; elementId: string; rectKey?: string },
      canvasPath: string | null,
      expectedGen?: number,
    ) => {
      const client = deps.sessionClient;
      if (!client) return;
      const gen = expectedGen ?? ++opGenRef.current;
      try {
        const preview = await client.getHistoryElementPreview(
          beatId,
          scope.file,
          scope.elementId,
          canvasPath ?? undefined,
        );
        if (opGenRef.current !== gen) return;
        const host = deps.getHost();
        if (preview.mode === 'nativeCrop') {
          host?.send({
            kind: 'applyPayload',
            payload: {
              historyElementCrop: {
                baseBeatId: preview.baseBeatId ?? stateRef.current.liveBeatId ?? beatId,
                pastBeatId: beatId,
                elementId: scope.elementId,
                file: scope.file,
                rectKey: scope.rectKey,
              },
            },
          });
        } else {
          if (preview.mountedArtifacts && Object.keys(preview.mountedArtifacts).length > 0) {
            host?.send({ kind: 'updateMountedArtifacts', artifacts: preview.mountedArtifacts });
          }
          host?.send({ kind: 'applyPayload', payload: preview.output });
        }
        renderedTapeIndexRef.current = null;
      } catch (err) {
        if (opGenRef.current !== gen) return;
        setState((prev) => ({
          ...prev,
          error: err instanceof Error ? err.message : String(err),
        }));
      }
    },
    [deps],
  );

  const enterHistoryMode = useCallback(
    async (opts?: {
      canvasPath?: string | null;
      refName?: string;
      elementTarget?: { file: string; elementId: string; rectKey?: string; label: string } | null;
    }) => {
      const client = deps.sessionClient;
      if (!client) {
        deps.onNotice?.('error', 'History Mode requires an active Studio session.');
        return;
      }
      const gen = ++opGenRef.current;
      const canvasPath = opts?.canvasPath ?? deps.getActiveCanvasPath();
      const targetRef = opts?.refName ?? 'main';

      setState((prev) => ({
        ...prev,
        active: true,
        loading: true,
        playing: false,
        blinkCommitted: false,
        prepared: null,
        error: null,
      }));

      try {
        const dag = await client.getHistoryBeats();
        if (opGenRef.current !== gen) return;
        const resolvedRef = dag.refs[targetRef] ? targetRef : 'main';
        await loadTapeForRef({
          canvasPath,
          refName: resolvedRef,
          beats: dag.beats,
          refs: dag.refs,
          liveBeatId: dag.liveBeatId,
          gen,
        });
        if (opGenRef.current !== gen) return;
        if (opts?.elementTarget) {
          const target = opts.elementTarget;
          try {
            const beatIds = await client.getHistoryElementBeats(
              target.file,
              target.elementId,
              resolvedRef,
            );
            if (opGenRef.current !== gen) return;
            if (beatIds.length > 0) {
              const startIdx = beatIds.length - 1;
              setState((prev) => ({
                ...prev,
                loading: false,
                elementScope: { ...target, beatIds },
                timelineBeatIds: beatIds,
                playheadIndex: startIdx,
                blinkCommitted: false,
                changedVirtIds: [],
              }));
              onElementScopeActivatedRef.current?.(target);
              await applyElementPreviewAt(beatIds[startIdx]!, target, canvasPath, gen);
            }
          } catch {
            // Non-fatal: fall back cleanly to full-screen History Mode if element has no beats
          }
        }
      } catch (err) {
        if (opGenRef.current !== gen) return;
        const msg = err instanceof Error ? err.message : String(err);
        setState((prev) => ({ ...prev, loading: false, error: msg }));
      }
    },
    [applyElementPreviewAt, deps, loadTapeForRef],
  );

  const exitHistoryMode = useCallback(async () => {
    const cur = stateRef.current;
    ++opGenRef.current;
    setState(INITIAL_STATE);

    if (!cur.active) return;

    const liveIdx =
      cur.tape && cur.liveBeatId ? cur.tape.beatIds.indexOf(cur.liveBeatId) : -1;
    const renderedIdx = renderedTapeIndexRef.current;
    if (
      cur.tape &&
      !cur.elementScope &&
      cur.activeRef === 'main' &&
      cur.liveUpdatesBehind === 0 &&
      !cur.blinkCommitted &&
      liveIdx >= 0 &&
      renderedIdx !== null
    ) {
      const stepped = stepTapeTo(renderedIdx, liveIdx, cur.tape);
      sendToHost(stepped.commands);
      if (stepped.scriptsChanged) {
        sendToHost([
          {
            kind: 'applyPayload',
            payload: {
              __dwScriptContext: true,
              historyBeatId: undefined,
              scriptHashes: stepped.scriptHashes ?? {},
            },
          },
        ]);
      }
      renderedTapeIndexRef.current = null;
      return;
    }

    renderedTapeIndexRef.current = null;
    await hydrateLiveCommitted(cur.canvasPath ?? deps.getActiveCanvasPath());
  }, [deps, hydrateLiveCommitted, sendToHost]);

  const seekToIndex = useCallback(
    (rawIndex: number) => {
      const cur = stateRef.current;
      if (!cur.active || cur.timelineBeatIds.length === 0) return;
      const targetIdx = Math.max(0, Math.min(cur.timelineBeatIds.length - 1, rawIndex));
      const targetBeatId = cur.timelineBeatIds[targetIdx]!;

      if (cur.elementScope) {
        setState((prev) => ({
          ...prev,
          playheadIndex: targetIdx,
          blinkCommitted: false,
          prepared: null,
          error: null,
        }));
        void applyElementPreviewAt(targetBeatId, cur.elementScope, cur.canvasPath);
        return;
      }

      if (cur.tape) {
        const currentRendered = renderedTapeIndexRef.current;
        if (currentRendered === null) {
          if (cur.tape.initialOutput) {
            sendToHost([{ kind: 'applyPayload', payload: cur.tape.initialOutput }]);
          }
          const stepped = stepTapeTo(0, targetIdx, cur.tape);
          sendToHost(stepped.commands);
          const hashes = stepped.scriptHashes ?? resolveTapeScriptHashesAt(targetIdx, cur.tape);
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
          setState((prev) => ({
            ...prev,
            playheadIndex: targetIdx,
            blinkCommitted: false,
            changedVirtIds: stepped.changedVirtIds,
            prepared: null,
            error: null,
          }));
          return;
        } else {
          const stepped = stepTapeTo(currentRendered, targetIdx, cur.tape);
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
          setState((prev) => ({
            ...prev,
            playheadIndex: targetIdx,
            blinkCommitted: false,
            changedVirtIds: stepped.changedVirtIds,
            prepared: null,
            error: null,
          }));
          return;
        }
      }

      setState((prev) => ({
        ...prev,
        playheadIndex: targetIdx,
        blinkCommitted: false,
        prepared: null,
        error: null,
      }));
      // Universal multi-engine path (Brushwork, Skin, Custom engines): compile & cache beat payload!
      const gen = ++opGenRef.current;
      void applyUniversalBeatPayload(targetBeatId, cur.canvasPath, gen);
    },
    [applyElementPreviewAt, applyUniversalBeatPayload, sendToHost],
  );

  const togglePlay = useCallback(() => {
    const cur = stateRef.current;
    if (!cur.active || cur.timelineBeatIds.length <= 1) return;
    if (cur.playing) {
      setState((prev) => ({ ...prev, playing: false }));
      return;
    }
    const atEnd = cur.playheadIndex >= cur.timelineBeatIds.length - 1;
    if (atEnd) {
      seekToIndex(0);
    }
    setState((prev) => ({ ...prev, playing: true, blinkCommitted: false }));
  }, [seekToIndex]);

  useEffect(() => {
    if (!state.active || !state.playing) return;
    const lastIdx = state.timelineBeatIds.length - 1;
    if (state.playheadIndex >= lastIdx) {
      setState((prev) => ({ ...prev, playing: false }));
      return;
    }
    const nextStep = state.tape?.steps[state.playheadIndex];
    const delayMs = computeStepDelayMs(nextStep, state.playbackSpeed);
    const timer = setTimeout(() => {
      const latest = stateRef.current;
      if (!latest.active || !latest.playing) return;
      const nextIdx = latest.playheadIndex + 1;
      if (nextIdx >= latest.timelineBeatIds.length) {
        setState((prev) => ({ ...prev, playing: false }));
        return;
      }
      seekToIndex(nextIdx);
      if (nextIdx >= latest.timelineBeatIds.length - 1) {
        setState((prev) => ({ ...prev, playing: false }));
      }
    }, delayMs);
    return () => clearTimeout(timer);
  }, [
    state.active,
    state.playing,
    state.playheadIndex,
    state.playbackSpeed,
    state.tape,
    state.timelineBeatIds.length,
    seekToIndex,
  ]);

  const setPlaybackSpeed = useCallback((speed: HistoryPlaybackSpeed) => {
    setState((prev) => ({ ...prev, playbackSpeed: speed }));
  }, []);

  const toggleBlinkCommitted = useCallback(() => {
    const cur = stateRef.current;
    if (!cur.active) return;
    const nextBlink = !cur.blinkCommitted;
    setState((prev) => ({ ...prev, blinkCommitted: nextBlink, playing: false }));

    if (nextBlink) {
      const liveIdx =
        cur.tape && cur.liveBeatId ? cur.tape.beatIds.indexOf(cur.liveBeatId) : -1;
      const renderedIdx = renderedTapeIndexRef.current;
      if (
        cur.tape &&
        !cur.elementScope &&
        cur.activeRef === 'main' &&
        cur.liveUpdatesBehind === 0 &&
        liveIdx >= 0 &&
        renderedIdx !== null
      ) {
        const stepped = stepTapeTo(renderedIdx, liveIdx, cur.tape);
        sendToHost(stepped.commands);
        renderedTapeIndexRef.current = liveIdx;
      } else {
        renderedTapeIndexRef.current = null;
        void hydrateLiveCommitted(cur.canvasPath);
      }
    } else {
      seekToIndex(cur.playheadIndex);
    }
  }, [hydrateLiveCommitted, seekToIndex, sendToHost]);

  const selectTakeRef = useCallback(
    async (refName: string) => {
      const cur = stateRef.current;
      if (!cur.active) return;
      const gen = ++opGenRef.current;
      setState((prev) => ({ ...prev, loading: true, playing: false, prepared: null }));
      await loadTapeForRef({
        canvasPath: cur.canvasPath,
        refName,
        beats: cur.beats,
        refs: cur.refs,
        liveBeatId: cur.liveBeatId ?? '',
        gen,
      });
    },
    [loadTapeForRef],
  );

  const enterElementTimeMachine = useCallback(
    async (target: { file: string; elementId: string; rectKey?: string; label: string }) => {
      const client = deps.sessionClient;
      if (!client) return;
      const cur = stateRef.current;
      const gen = ++opGenRef.current;
      setState((prev) => ({ ...prev, loading: true, playing: false, prepared: null, error: null }));
      try {
        const beatIds = await client.getHistoryElementBeats(
          target.file,
          target.elementId,
          cur.activeRef,
        );
        if (opGenRef.current !== gen) return;
        if (beatIds.length === 0) {
          setState((prev) => ({
            ...prev,
            loading: false,
            error: `No historical revisions found for "${target.label}".`,
          }));
          return;
        }
        const startIdx = beatIds.length - 1;
        setState((prev) => ({
          ...prev,
          loading: false,
          elementScope: { ...target, beatIds },
          timelineBeatIds: beatIds,
          playheadIndex: startIdx,
          blinkCommitted: false,
          changedVirtIds: [],
        }));
        onElementScopeActivatedRef.current?.(target);
        await applyElementPreviewAt(beatIds[startIdx]!, target, cur.canvasPath, gen);
      } catch (err) {
        if (opGenRef.current !== gen) return;
        setState((prev) => ({
          ...prev,
          loading: false,
          error: err instanceof Error ? err.message : String(err),
        }));
      }
    },
    [applyElementPreviewAt, deps.sessionClient],
  );

  const clearElementTimeMachine = useCallback(async () => {
    const cur = stateRef.current;
    if (!cur.active || !cur.elementScope) return;
    const gen = ++opGenRef.current;
    setState((prev) => ({ ...prev, loading: true, elementScope: null, prepared: null }));
    await hydrateLiveCommitted(cur.canvasPath);
    if (opGenRef.current !== gen) return;
    await loadTapeForRef({
      canvasPath: cur.canvasPath,
      refName: cur.activeRef,
      beats: cur.beats,
      refs: cur.refs,
      liveBeatId: cur.liveBeatId ?? '',
      gen,
    });
  }, [hydrateLiveCommitted, loadTapeForRef]);

  const toggleBookmark = useCallback(
    async (beatIdOverride?: string) => {
      const client = deps.sessionClient;
      const cur = stateRef.current;
      const targetId = beatIdOverride ?? cur.timelineBeatIds[cur.playheadIndex] ?? null;
      if (!client || !targetId) return;
      const existing = cur.beats.find((b) => b.id === targetId);
      const nextBookmarked = !existing?.bookmarked;
      try {
        await client.bookmarkHistoryBeat(targetId, nextBookmarked);
        setState((prev) => ({
          ...prev,
          beats: prev.beats.map((b) =>
            b.id === targetId ? { ...b, bookmarked: nextBookmarked } : b,
          ),
        }));
      } catch (err) {
        deps.onNotice?.('error', err instanceof Error ? err.message : String(err));
      }
    },
    [deps],
  );

  const runPrepare = useCallback(
    async (strategy: GraftStrategy, fullGraph: boolean) => {
      const client = deps.sessionClient;
      const cur = stateRef.current;
      const beatId = cur.timelineBeatIds[cur.playheadIndex] ?? null;
      if (!client || !beatId) return;
      const gen = ++opGenRef.current;
      prepareFullGraphRef.current = fullGraph;
      setState((prev) => ({
        ...prev,
        playing: false,
        preparing: true,
        prepareStrategy: strategy,
        error: null,
      }));
      try {
        const pick = buildDraftPickForState({
          beatId,
          canvasPath: cur.canvasPath,
          elementScope: cur.elementScope,
          strategy,
          fullGraph,
        });
        const prepared = await client.prepareHistoryCommit({
          picks: [pick],
          includeGallery: true,
        });
        if (opGenRef.current !== gen) return;
        setState((prev) => ({
          ...prev,
          preparing: false,
          prepared,
        }));
      } catch (err) {
        if (opGenRef.current !== gen) return;
        setState((prev) => ({
          ...prev,
          preparing: false,
          error: err instanceof Error ? err.message : String(err),
        }));
      }
    },
    [deps.sessionClient],
  );

  const prepareCommit = useCallback(
    async (opts?: { strategy?: GraftStrategy; fullGraph?: boolean }) => {
      const cur = stateRef.current;
      const strategy = opts?.strategy ?? cur.prepareStrategy;
      const fullGraph = opts?.fullGraph ?? true;
      await runPrepare(strategy, fullGraph);
    },
    [runPrepare],
  );

  const setPrepareStrategy = useCallback(
    async (strategy: GraftStrategy) => {
      await runPrepare(strategy, prepareFullGraphRef.current);
    },
    [runPrepare],
  );

  const dismissPrepared = useCallback(() => {
    setState((prev) => ({ ...prev, prepared: null, preparing: false }));
  }, []);

  const applyPrepared = useCallback(
    async (allowWarnings = false) => {
      const client = deps.sessionClient;
      const cur = stateRef.current;
      const beatId = cur.prepared?.beatId ?? cur.timelineBeatIds[cur.playheadIndex] ?? null;
      if (!client || !beatId) return;
      setState((prev) => ({ ...prev, applying: true, error: null }));
      try {
        const pick = buildDraftPickForState({
          beatId,
          canvasPath: cur.canvasPath,
          elementScope: cur.elementScope,
          strategy: cur.prepareStrategy,
          fullGraph: prepareFullGraphRef.current,
        });
        const beatLabel = cur.beats.find((b) => b.id === beatId)?.label ?? beatId;
        const label = cur.elementScope
          ? `Restore ${cur.elementScope.label} (${cur.prepareStrategy.kind}) from ${beatLabel}`
          : `Restore from ${beatLabel}`;
        const result = await client.applyHistoryCommit({
          picks: [pick],
          author: 'designer',
          label,
          allowWarnings,
        });
        deps.onSnapshotApplied?.(result.snapshot);
        ++opGenRef.current;
        renderedTapeIndexRef.current = null;
        setState(INITIAL_STATE);
        await hydrateLiveCommitted(cur.canvasPath);
        deps.onNotice?.('info', `${label} · 1× Undo`);
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        setState((prev) => ({ ...prev, applying: false, error: msg }));
      }
    },
    [deps, hydrateLiveCommitted],
  );

  const refreshLiveBeats = useCallback(async () => {
    const cur = stateRef.current;
    if (!cur.active) return;
    await enterHistoryMode({ canvasPath: cur.canvasPath, refName: cur.activeRef });
  }, [enterHistoryMode]);

  const addBeatNote = useCallback(
    async (
      text: string,
      opts?: { beatId?: string; sourceId?: string | null; path?: string | null },
    ) => {
      const client = deps.sessionClient;
      const cur = stateRef.current;
      const targetId = opts?.beatId ?? cur.timelineBeatIds[cur.playheadIndex] ?? null;
      if (!client || !targetId || !text.trim()) return;
      try {
        await client.addHistoryBeatNote(targetId, text.trim(), {
          sourceId: opts?.sourceId ?? null,
          path: opts?.path ?? cur.canvasPath ?? null,
        });
      } catch {
        // Non-fatal: Room pin still persists the comment
      }
    },
    [deps.sessionClient],
  );

  const syncActiveTakes = useCallback(
    (takes: ActiveHistoryTakeSummary[], refs: Record<string, string>) => {
      setActiveTakes(takes);
      setState((prev) => (prev.active ? { ...prev, refs } : prev));
    },
    [],
  );

  const notifyLiveUpdated = useCallback(() => {
    if (!stateRef.current.active) return;
    setState((prev) =>
      prev.active ? { ...prev, liveUpdatesBehind: prev.liveUpdatesBehind + 1 } : prev,
    );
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

  const createTake = useCallback(
    async (refName: string, fromBeatId?: string) => {
      const client = deps.sessionClient;
      if (!client) return;
      try {
        const created = await client.createHistoryTake(refName, fromBeatId);
        const byId = new Map(stateRef.current.beats.map((b) => [b.id, b]));
        const nextTakes: ActiveHistoryTakeSummary[] = Object.entries(created.refs)
          .filter(([name]) => name !== 'main')
          .map(([r, beatId]) => {
            const b = byId.get(beatId);
            return { refName: r, beatId, label: b?.label, author: b?.author };
          });
        setActiveTakes(nextTakes);
        setState((prev) => ({ ...prev, refs: created.refs, activeRef: created.refName }));
        deps.onNotice?.('info', `Created take "${created.refName}".`);
      } catch (err) {
        deps.onNotice?.('error', err instanceof Error ? err.message : 'Failed to create take.');
      }
    },
    [deps],
  );

  const deleteTake = useCallback(
    async (refName: string) => {
      const client = deps.sessionClient;
      if (!client || refName === 'main') return;
      try {
        const res = await client.deleteHistoryTake(refName);
        const byId = new Map(stateRef.current.beats.map((b) => [b.id, b]));
        const nextTakes: ActiveHistoryTakeSummary[] = Object.entries(res.refs)
          .filter(([name]) => name !== 'main')
          .map(([r, beatId]) => {
            const b = byId.get(beatId);
            return { refName: r, beatId, label: b?.label, author: b?.author };
          });
        setActiveTakes(nextTakes);
        setState((prev) => ({
          ...prev,
          refs: res.refs,
          activeRef: prev.activeRef === refName ? 'main' : prev.activeRef,
        }));
        deps.onNotice?.('info', `Deleted take "${refName}".`);
      } catch (err) {
        deps.onNotice?.('error', err instanceof Error ? err.message : 'Failed to delete take.');
      }
    },
    [deps],
  );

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
