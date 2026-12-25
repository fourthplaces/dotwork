// Universal Side-by-Side Live Variations ("Try 3 Directions") controller.
// Wraps Tinkertank `variationsGallery.machine` (with `open.starting -> open.running`
// and state-scoped `after 450ms` polling) and bridges BOTH the Universal Exploration Engine
// (`POST /explorations/start`, live HTML/Brushwork/SchemaAgent candidates, checkpoints,
// favorites, atomic 1-click Undo promote) AND staged AI `VariationProposal` sets into
// one unified 2-4 tile side-by-side gallery coordinated via `CanvasPreviewLease`.

import { renderHtmlComponentPreviewSvg, type HtmlCssOutput } from '@dotwork/html-host';
import type {
  CompiledMountArtifact,
  EngineOffer,
  ExplorationCandidate,
  StageHost,
} from '@dotwork/stage-protocol';
import { selectActiveProject, selectNodeDisplayLabel } from '../app/selectors.ts';
import {
  buildVariationTilesFromExploration,
  buildVariationTilesFromStaging,
  extractExplorationImageArtifactUrl,
  parsePlayableThemePreviewSvg,
  resolveExplorationTargetId,
  type ExplorationSnapshotLike,
  type VariationTileModel,
} from '../domains/variations/variationsCatalog.ts';
import {
  createVariationsGalleryContext,
  type VariationsGalleryContextHandle,
  type VgTileInput,
  type VgUiView,
} from '../machines/contexts/variationsGallery.gen.ts';
import { variationsGalleryPure } from '../machines/contexts/variationsGallery.pure.ts';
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
import type { StagingSet, StudioRecentEdit, StudioSessionSnapshot } from './types.ts';

export interface VariationsGalleryController {
  readonly ctx: VariationsGalleryContextHandle;
  getSnapshot(): VgUiView;
  isOpen(): boolean;
  isPreviewingCanvas(): boolean;
  open(opts?: { autoRoll?: boolean }): boolean;
  close(): void;
  toggle(): boolean;
  syncFromStaging(): void;
  resetForProjectSwitch(): void;
  subscribe(listener: () => void): () => void;
  dispose(): void;
}

export interface VariationsGalleryControllerDeps {
  readonly studio: StudioRuntime;
  readonly payloadHydrator: CompiledPayloadHydrator;
  readonly previewLease?: CanvasPreviewLease;
  readonly getSessionClient: () => DotworkSessionClient | null;
  readonly getHost: () => StageHost | null;
  readonly getActivePcPath: () => string | null;
  readonly onSnapshotApplied?: (snap: StudioSessionSnapshot) => void;
  readonly onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  readonly onPreviewVariation: (variationId: string | null) => Promise<void> | void;
  readonly onKeepVariation: (
    variationId: string,
    label: string,
  ) => Promise<StudioSessionSnapshot | void> | void;
  readonly onDismissVariations: () => Promise<void> | void;
}

function toMachineTileInput(tile: VariationTileModel): VgTileInput {
  return {
    id: tile.id,
    slot: tile.slot,
    origin: tile.origin,
    status: tile.status,
    label: tile.label,
    subtitle: tile.subtitle,
    previewUrl: tile.previewUrl,
    hasPreviewImage: tile.hasPreviewImage,
    previewing: tile.previewing,
    favorited: tile.favorited,
    canRetry: tile.canRetry,
    canDismiss: tile.canDismiss,
    errorText: tile.errorText,
    checkpointARef: tile.checkpointA?.ref ?? '',
    checkpointALabel: tile.checkpointA?.label ?? '',
    checkpointBRef: tile.checkpointB?.ref ?? '',
    checkpointBLabel: tile.checkpointB?.label ?? '',
  };
}

function applyPayloadToHost(
  host: StageHost,
  compiled: { payload: unknown; mountedArtifacts?: Record<string, CompiledMountArtifact> },
  pcPath?: string | null,
): void {
  if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
    host.send({ kind: 'updateMountedArtifacts', artifacts: compiled.mountedArtifacts });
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

function renderHtmlPreviewFromPayload(payload: unknown): string | null {
  if (!payload || typeof payload !== 'object') return null;
  const out = payload as HtmlCssOutput;
  if (!Array.isArray(out.components) || out.components.length === 0) return null;
  const compName = out.components[0]?.name;
  if (!compName) return null;
  try {
    return renderHtmlComponentPreviewSvg(out, compName, { width: 320, height: 200 });
  } catch {
    return null;
  }
}

async function toSafeImageDataUrl(svgDataUrl: string, width = 640, height = 400): Promise<string> {
  if (
    !svgDataUrl.startsWith('data:image/svg+xml') ||
    typeof document === 'undefined' ||
    typeof Image === 'undefined'
  ) {
    return svgDataUrl;
  }
  return new Promise<string>((resolve) => {
    const img = new Image();
    img.onload = () => {
      try {
        const canvas = document.createElement('canvas');
        canvas.width = width;
        canvas.height = height;
        const ctx2d = canvas.getContext('2d');
        if (!ctx2d) {
          resolve(svgDataUrl);
          return;
        }
        ctx2d.drawImage(img, 0, 0, width, height);
        resolve(canvas.toDataURL('image/png'));
      } catch {
        resolve(svgDataUrl);
      }
    };
    img.onerror = () => resolve(svgDataUrl);
    img.src = svgDataUrl;
  });
}

export function createVariationsGalleryController(
  deps: VariationsGalleryControllerDeps,
): VariationsGalleryController {
  const { studio, payloadHydrator } = deps;
  const previewLease = deps.previewLease ?? createCanvasPreviewLease();
  const ctx = createVariationsGalleryContext({
    pure: variationsGalleryPure,
    group: studio.group,
    enforceProperties: true,
  });

  let mode: 'exploration' | 'staging' = 'exploration';
  let activeProjectId: string | null = studio.getState().workspace.openProjectId ?? null;
  let activeExplorationId: string | null = null;
  let activeRunId: string | null = null;
  let cachedOffers: EngineOffer[] | null = null;
  let latestSnapshot: ExplorationSnapshotLike | null = null;
  let currentTiles: VariationTileModel[] = [];
  let lastSyncedStaging: StagingSet | null = null;
  let previewingTileId: string | null = null;
  let activeLeaseToken: number | null = null;
  let stashedLive: {
    host: StageHost;
    projectId: string;
    pcPath: string | null;
    compiled: CompiledPcPayloadResult | null;
  } | null = null;
  const resolvedPreviewUrls = new Map<string, string>();
  const compiledPayloads = new Map<
    string,
    { payload: unknown; mountedArtifacts?: Record<string, CompiledMountArtifact> }
  >();
  const previewPending = new Set<string>();
  let reqGen = 0;
  let previewGen = 0;
  let pollInFlight = false;
  let disposed = false;

  const restoreLivePreview = () => {
    previewGen += 1;
    previewingTileId = null;
    const saved = stashedLive;
    stashedLive = null;
    const leaseToken = activeLeaseToken;
    activeLeaseToken = null;
    const releaseRes =
      leaseToken !== null
        ? previewLease.release('variations', leaseToken)
        : previewLease.release('variations');

    if (!saved || deps.getHost() !== saved.host) return;
    const latestClean =
      !releaseRes.wasLiveDirty && !payloadHydrator.isCurrentStale(saved.pcPath)
        ? (payloadHydrator.getCurrent(saved.pcPath, saved.projectId) ?? saved.compiled)
        : null;
    if (latestClean) {
      applyPayloadToHost(saved.host, latestClean, saved.pcPath);
      return;
    }
    const client = deps.getSessionClient();
    if (!client || !saved.pcPath) return;
    const myPreviewGen = previewGen;
    const hydratorGen = payloadHydrator.nextGen();
    void client
      .compilePcFile(saved.pcPath)
      .then((compiled) => {
        if (
          disposed ||
          myPreviewGen !== previewGen ||
          !compiled ||
          !payloadHydrator.isCurrent(hydratorGen) ||
          deps.getHost() !== saved.host
        ) {
          return;
        }
        payloadHydrator.apply({
          compiled,
          pcPath: saved.pcPath!,
          projectId: saved.projectId,
          host: saved.host,
          state: studio.getState(),
          studio,
          attachPcPathToPayload: true,
        });
      })
      .catch(() => {});
  };

  const resetExplorationState = () => {
    restoreLivePreview();
    reqGen += 1;
    activeExplorationId = null;
    activeRunId = null;
    cachedOffers = null;
    latestSnapshot = null;
    currentTiles = [];
    lastSyncedStaging = null;
    resolvedPreviewUrls.clear();
    compiledPayloads.clear();
    previewPending.clear();
  };

  const pushExplorationTiles = (snap: ExplorationSnapshotLike) => {
    const client = deps.getSessionClient();
    const { tiles, allSettled } = buildVariationTilesFromExploration(snap, {
      previewingId: previewingTileId,
      resolvedPreviewUrls,
      artifactUrl: (digest) => (client ? client.explorationArtifactUrl(digest) : ''),
    });
    currentTiles = tiles;
    const readyCount = tiles.filter((t) => t.status === 'ready').length;
    const statusText = allSettled
      ? `${readyCount} of ${tiles.length} ${tiles.length === 1 ? 'direction' : 'directions'} ready`
      : `Synthesizing directions (${readyCount}/${tiles.length} ready)…`;
    ctx.in.tilesSynced({
      tiles: tiles.map(toMachineTileInput),
      allSettled,
      statusText,
    });
  };

  const resolveCandidatePreviews = (snap: ExplorationSnapshotLike) => {
    const client = deps.getSessionClient();
    if (!client) return;
    const candidatesById = snap.candidates ?? {};
    for (const revs of Object.values(candidatesById)) {
      const candidate: ExplorationCandidate | undefined = revs[revs.length - 1];
      if (!candidate) continue;
      const tileId = `${candidate.id}@${candidate.revision}`;
      if (resolvedPreviewUrls.has(tileId) || previewPending.has(tileId)) continue;

      // 1. Direct poster / study image artifact (Brushwork, image-backed, custom engines)
      const directImg = extractExplorationImageArtifactUrl(candidate, (d) =>
        client.explorationArtifactUrl(d),
      );
      if (directImg) {
        resolvedPreviewUrls.set(tileId, directImg);
        continue;
      }

      // 2. Async live vector compilation (server auto-selects the candidate's actual `.pc` entry)
      //    OR client-side Paperclip theme preview fallback
      previewPending.add(tileId);
      const myGen = reqGen;
      void (async () => {
        try {
          if (candidate.draftTakeRef) {
            const compiled = await client
              .compileHistoryBeat(candidate.draftTakeRef)
              .catch(() => null);
            if (!disposed && myGen === reqGen && compiled && !compiled.missingInBeat) {
              compiledPayloads.set(tileId, compiled);
              const svgUrl = renderHtmlPreviewFromPayload(compiled.payload);
              if (svgUrl) {
                const pngUrl = await toSafeImageDataUrl(svgUrl);
                if (!disposed && myGen === reqGen) {
                  resolvedPreviewUrls.set(tileId, pngUrl);
                  if (latestSnapshot && ctx.views.ui().open && !ctx.views.ui().promoting) {
                    pushExplorationTiles(latestSnapshot);
                  }
                }
                return;
              }
            }
          }
          const playableArt = candidate.artifacts.find(
            (a) => a.role === 'playable' && a.mediaType.includes('json'),
          );
          if (playableArt) {
            const bytes = await client
              .fetchExplorationArtifactBytes(playableArt.digest)
              .catch(() => null);
            if (!disposed && myGen === reqGen && bytes) {
              const jsonText = new TextDecoder().decode(bytes);
              const fallbackSvg = parsePlayableThemePreviewSvg(jsonText, candidate.label);
              if (fallbackSvg) {
                const pngUrl = await toSafeImageDataUrl(fallbackSvg);
                if (!disposed && myGen === reqGen) {
                  resolvedPreviewUrls.set(tileId, pngUrl);
                  if (latestSnapshot && ctx.views.ui().open && !ctx.views.ui().promoting) {
                    pushExplorationTiles(latestSnapshot);
                  }
                }
              }
            }
          }
        } finally {
          previewPending.delete(tileId);
        }
      })();
    }
  };

  const pollExploration = async () => {
    const client = deps.getSessionClient();
    if (!client || !activeExplorationId || pollInFlight || disposed) return;
    pollInFlight = true;
    const myGen = reqGen;
    try {
      const raw = await client.getExploration(activeExplorationId);
      if (disposed || myGen !== reqGen || !ctx.views.ui().open || ctx.views.ui().promoting) return;
      const snap = raw as unknown as ExplorationSnapshotLike;
      latestSnapshot = snap;
      resolveCandidatePreviews(snap);
      pushExplorationTiles(snap);
    } catch (err) {
      if (disposed || myGen !== reqGen) return;
      ctx.in.rollFailed({ error: err instanceof Error ? err.message : String(err) });
    } finally {
      pollInFlight = false;
    }
  };

  const startRoll = async (opts: {
    instruction: string;
    count: number;
    baseTileId: string;
    lockCheckpoint: string;
  }) => {
    const client = deps.getSessionClient();
    if (!client) {
      ctx.in.rollFailed({
        error: 'Exploring live directions requires an active Studio session.',
      });
      return;
    }
    restoreLivePreview();
    reqGen += 1;
    const myGen = reqGen;
    mode = 'exploration';
    lastSyncedStaging = null;

    try {
      const st = studio.getState();
      activeProjectId = st.workspace.openProjectId ?? null;
      const project = selectActiveProject(st);
      if (!cachedOffers) {
        const desc = await client.describeExplorations().catch(() => null);
        if (disposed || myGen !== reqGen) return;
        cachedOffers = desc?.engines ?? null;
      }
      const targetId = resolveExplorationTargetId(
        project?.targetId ?? st.session.pcTree?.target ?? null,
        cachedOffers,
      );
      const baseTile = opts.baseTileId
        ? currentTiles.find((t) => t.id === opts.baseTileId && t.origin === 'exploration') ?? null
        : null;
      const selId = st.selection.entityId;
      const selLabel = selId ? (selectNodeDisplayLabel(st, selId) ?? selId) : undefined;

      const ack = await client.startExploration({
        ...(baseTile && activeExplorationId ? { explorationId: activeExplorationId } : {}),
        targetId,
        instruction: opts.instruction || undefined,
        count: Math.max(2, Math.min(4, opts.count || 3)),
        intent: baseTile ? 'continue' : 'generate',
        ...(baseTile
          ? {
              base: {
                candidateId: baseTile.candidateId,
                revision: baseTile.candidateRevision,
              },
            }
          : {}),
        steering: {
          ...(opts.lockCheckpoint ? { lockCheckpoint: opts.lockCheckpoint } : {}),
          ...(selId ? { selection: { nodeId: selId, label: selLabel } } : {}),
        },
      });
      if (disposed || myGen !== reqGen || !ctx.views.ui().open) return;
      activeExplorationId = ack.explorationId;
      activeRunId = ack.runId;
      // Transition `open.starting -> open.running`, which synchronously triggers `on_enter emit pub vgPollTicked`
      ctx.in.rollStarted();
    } catch (err) {
      if (disposed || myGen !== reqGen) return;
      ctx.in.rollFailed({ error: err instanceof Error ? err.message : String(err) });
    }
  };

  const toggleTilePreview = async (tileId: string) => {
    const tile = currentTiles.find((t) => t.id === tileId);
    if (!tile) return;

    if (tile.origin === 'staging') {
      const isActive = studio.getState().session.staging.previewingId === tile.id;
      try {
        await deps.onPreviewVariation(isActive ? null : tile.id);
      } catch (err) {
        studio.contexts.studioShell.in.noticeShown({
          kind: 'error',
          text: err instanceof Error ? err.message : String(err),
        });
      }
      return;
    }

    // Exploration live canvas preview (non-destructive swap coordinated via CanvasPreviewLease)
    if (previewingTileId === tile.id) {
      restoreLivePreview();
      if (latestSnapshot && ctx.views.ui().open) pushExplorationTiles(latestSnapshot);
      return;
    }

    const host = deps.getHost();
    const client = deps.getSessionClient();
    const st = studio.getState();
    const projectId = st.workspace.openProjectId ?? '';
    const activePcPath = deps.getActivePcPath() ?? st.session.activePcPath ?? null;
    if (!host) return;

    previewGen += 1;
    const myPreviewGen = previewGen;
    const myReqGen = reqGen;

    let compiled = compiledPayloads.get(tile.id);
    if (!compiled && client && tile.draftTakeRef) {
      // Omit hardcoded path so server compiles the beat's actual `.pc` entry (html/brushwork/schema_agent)
      const fetched = await client
        .compileHistoryBeat(tile.draftTakeRef)
        .catch(() => null);
      if (
        disposed ||
        myPreviewGen !== previewGen ||
        myReqGen !== reqGen ||
        !ctx.views.ui().open ||
        deps.getHost() !== host
      ) {
        return;
      }
      if (fetched && !fetched.missingInBeat) {
        compiled = fetched;
        compiledPayloads.set(tile.id, fetched);
      }
    }

    if (
      disposed ||
      myPreviewGen !== previewGen ||
      myReqGen !== reqGen ||
      !ctx.views.ui().open ||
      deps.getHost() !== host
    ) {
      return;
    }

    if (!compiled) {
      studio.contexts.studioShell.in.noticeShown({
        kind: 'info',
        text: `Live canvas preview is unavailable for "${tile.label}".`,
      });
      return;
    }

    if (!stashedLive) {
      const cur = payloadHydrator.getCurrent(activePcPath, projectId);
      stashedLive = { host, projectId, pcPath: activePcPath, compiled: cur };
    }
    if (activeLeaseToken === null) {
      activeLeaseToken = previewLease.acquire('variations');
    }
    previewingTileId = tile.id;
    applyPayloadToHost(host, compiled);
    if (latestSnapshot && ctx.views.ui().open) pushExplorationTiles(latestSnapshot);
  };

  const toggleFavorite = async (tileId: string) => {
    const tile = currentTiles.find((t) => t.id === tileId);
    const client = deps.getSessionClient();
    if (
      !tile ||
      tile.origin !== 'exploration' ||
      !tile.candidateId ||
      !client ||
      !activeExplorationId
    ) {
      return;
    }
    const myGen = reqGen;
    const myExplorationId = activeExplorationId;
    try {
      const favorites = await client.favoriteExplorationCandidate(
        myExplorationId,
        tile.candidateId,
        !tile.favorited,
      );
      if (
        disposed ||
        myGen !== reqGen ||
        activeExplorationId !== myExplorationId ||
        !latestSnapshot
      ) {
        return;
      }
      latestSnapshot = { ...latestSnapshot, favorites };
      if (ctx.views.ui().open && !ctx.views.ui().promoting) {
        pushExplorationTiles(latestSnapshot);
      }
    } catch {
      /* non-fatal */
    }
  };

  const keepTile = async (tileId: string) => {
    const tile = currentTiles.find((t) => t.id === tileId);
    if (!tile) {
      ctx.in.promotionSettled({ ok: false, error: 'Selected direction is no longer available.' });
      return;
    }

    if (tile.origin === 'staging') {
      try {
        const snap = await deps.onKeepVariation(tile.id, tile.label);
        if (disposed) return;
        if (snap) deps.onSnapshotApplied?.(snap);
        deps.onRecordRecentEdit({ kind: 'keep', target: tile.label });
        ctx.in.promotionSettled({ ok: true, error: '' });
      } catch (err) {
        if (disposed) return;
        ctx.in.promotionSettled({
          ok: false,
          error: err instanceof Error ? err.message : String(err),
        });
      }
      return;
    }

    const client = deps.getSessionClient();
    if (!client || !activeExplorationId) {
      ctx.in.promotionSettled({ ok: false, error: 'Active session is required to apply direction.' });
      return;
    }

    const myGen = reqGen;
    const myExplorationId = activeExplorationId;
    try {
      await client.promoteExplorationCandidate({
        explorationId: myExplorationId,
        candidateId: tile.candidateId,
        candidateRevision: tile.candidateRevision,
        label: `Keep ${tile.label}`,
      });
      if (disposed || myGen !== reqGen) return;
      // Clear preview stash ONLY after server acceptance so failed promotes always recover live view
      previewGen += 1;
      stashedLive = null;
      previewingTileId = null;
      if (activeLeaseToken !== null) {
        previewLease.release('variations', activeLeaseToken);
        activeLeaseToken = null;
      } else {
        previewLease.release('variations');
      }
      deps.onRecordRecentEdit({ kind: 'keep', target: tile.label });
      const snap = await client.getSnapshot().catch(() => null);
      if (!disposed && snap) deps.onSnapshotApplied?.(snap);
      studio.contexts.studioShell.in.noticeShown({
        kind: 'info',
        text: `Applied "${tile.label}" · 1× Undo`,
      });
      ctx.in.promotionSettled({ ok: true, error: '' });
    } catch (err) {
      if (disposed) return;
      // Restore live canvas cleanly on failed Keep so rejected preview never stays stranded
      restoreLivePreview();
      if (latestSnapshot) {
        // Keep currentTiles metadata consistent without escaping open.error via tilesSynced
        const refreshed = buildVariationTilesFromExploration(latestSnapshot, {
          previewingId: null,
          resolvedPreviewUrls,
          artifactUrl: (digest) => (client ? client.explorationArtifactUrl(digest) : ''),
        });
        currentTiles = refreshed.tiles;
      }
      ctx.in.promotionSettled({
        ok: false,
        error: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const retrySlot = async (slot: number) => {
    const client = deps.getSessionClient();
    if (!client || !activeExplorationId || !activeRunId) {
      await startRoll({
        instruction: ctx.views.ui().instruction,
        count: ctx.views.ui().count2 ? 2 : ctx.views.ui().count4 ? 4 : 3,
        baseTileId: '',
        lockCheckpoint: '',
      });
      return;
    }
    const myGen = reqGen;
    try {
      await client.retryExplorationSlot(activeExplorationId, activeRunId, slot);
      if (disposed || myGen !== reqGen || !ctx.views.ui().open) return;
      ctx.in.rollStarted();
    } catch (err) {
      if (disposed || myGen !== reqGen) return;
      ctx.in.rollFailed({ error: err instanceof Error ? err.message : String(err) });
    }
  };

  const unsubBus = studio.bus.subscribe((fact, payload) => {
    if (fact === 'variationsGallery/vgRollRequested') {
      void startRoll({
        instruction: String(payload.emitInstruction ?? ''),
        count: Number(payload.emitCount ?? 3),
        baseTileId: String(payload.emitBaseTileId ?? ''),
        lockCheckpoint: String(payload.emitLockCheckpoint ?? ''),
      });
    } else if (fact === 'variationsGallery/vgPollTicked') {
      void pollExploration();
    } else if (fact === 'variationsGallery/vgPreviewToggled') {
      void toggleTilePreview(String(payload.emitTileId ?? ''));
    } else if (fact === 'variationsGallery/vgFavoriteToggled') {
      void toggleFavorite(String(payload.emitTileId ?? ''));
    } else if (fact === 'variationsGallery/vgKeepRequested') {
      void keepTile(String(payload.emitTileId ?? ''));
    } else if (fact === 'variationsGallery/vgRetryRequested') {
      void retrySlot(Number(payload.emitSlot ?? 0));
    } else if (fact === 'variationsGallery/vgTileDismissed') {
      const id = String(payload.emitTileId ?? '');
      const st = studio.getState();
      const curStaging = st.session.staging;
      const prop = curStaging.proposals.find((p) => p.id === id);
      if (prop) {
        deps.onRecordRecentEdit({ kind: 'dismiss', target: prop.label });
        const remaining = curStaging.proposals.filter((p) => p.id !== id);
        const nextPreview = curStaging.previewingId === id ? null : curStaging.previewingId;
        if (remaining.length === 0) void Promise.resolve(deps.onDismissVariations()).catch(() => {});
        else if (curStaging.previewingId === id) {
          void Promise.resolve(deps.onPreviewVariation(null)).catch(() => {});
        }
        studio.contexts.session.in.stagingUpdated({
          staging: { proposals: remaining, previewingId: nextPreview },
        });
      }
    } else if (fact === 'variationsGallery/vgDismissAllRequested') {
      restoreLivePreview();
      if (mode === 'staging') {
        lastSyncedStaging = null;
        void Promise.resolve(deps.onDismissVariations()).catch(() => {});
      } else {
        const client = deps.getSessionClient();
        if (client && activeExplorationId) {
          void client.cancelExploration(activeExplorationId, activeRunId ?? undefined).catch(() => {});
        }
        resetExplorationState();
      }
    } else if (fact === 'variationsGallery/vgClosed') {
      reqGen += 1;
      lastSyncedStaging = null;
      restoreLivePreview();
    }
  });

  const syncFromStaging = () => {
    if (disposed || !ctx.views.ui().open || mode !== 'staging' || ctx.views.ui().promoting) {
      return;
    }
    const staging = studio.getState().session.staging;
    // Converge on unchanged staging snapshot so binder sync never enters an infinite loop (P0-01)
    if (staging === lastSyncedStaging) return;
    lastSyncedStaging = staging;
    const stagingTiles = buildVariationTilesFromStaging(staging);
    currentTiles = stagingTiles;
    ctx.in.tilesSynced({
      tiles: stagingTiles.map(toMachineTileInput),
      allSettled: true,
      statusText:
        stagingTiles.length > 0
          ? `${stagingTiles.length} staged ${stagingTiles.length === 1 ? 'direction' : 'directions'}`
          : 'No staged directions',
    });
  };

  const open = (opts?: { autoRoll?: boolean }): boolean => {
    const st = studio.getState();
    const openProjId = st.workspace.openProjectId ?? null;
    if (openProjId !== activeProjectId) {
      resetExplorationState();
      activeProjectId = openProjId;
    }

    const project = selectActiveProject(st);
    const targetBadge = project?.engineBadge || project?.targetId || st.session.pcTree?.target || 'Studio';
    const stagingTiles = buildVariationTilesFromStaging(st.session.staging);
    const canRoll = Boolean(deps.getSessionClient());

    let initialTiles: VariationTileModel[] = [];
    if (stagingTiles.length > 0) {
      mode = 'staging';
      currentTiles = stagingTiles;
      lastSyncedStaging = st.session.staging;
      initialTiles = stagingTiles;
    } else if (latestSnapshot && currentTiles.length > 0) {
      mode = 'exploration';
      lastSyncedStaging = null;
      initialTiles = currentTiles;
    } else {
      mode = 'exploration';
      lastSyncedStaging = null;
      initialTiles = [];
    }

    const shouldAutoRoll =
      opts?.autoRoll !== false && initialTiles.length === 0 && canRoll;

    if (ctx.views.ui().open) {
      ctx.in.closed();
    }
    ctx.in.opened({
      targetBadge,
      canRoll,
      tiles: initialTiles.map(toMachineTileInput),
      autoRoll: shouldAutoRoll,
    });
    return ctx.views.ui().open;
  };

  const close = () => {
    if (ctx.views.ui().open) {
      ctx.in.closed();
    }
  };

  return {
    ctx,
    getSnapshot: () => ctx.views.ui(),
    isOpen: () => ctx.views.ui().open,
    isPreviewingCanvas: () => previewingTileId !== null || activeLeaseToken !== null,
    open,
    close,
    toggle() {
      if (ctx.views.ui().open) {
        close();
        return true;
      }
      return open();
    },
    syncFromStaging,
    resetForProjectSwitch() {
      if (ctx.views.ui().open) {
        ctx.in.closed();
      }
      resetExplorationState();
      activeProjectId = studio.getState().workspace.openProjectId ?? null;
    },
    subscribe(listener) {
      return ctx.subscribeView('ui', listener);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      resetExplorationState();
      unsubBus();
      ctx.dispose();
    },
  };
}
