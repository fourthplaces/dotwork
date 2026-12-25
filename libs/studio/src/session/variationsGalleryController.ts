// Universal Side-by-Side Live Variations ("Try 3 Directions") controller.
// Wraps Tinkertank `variationsGallery.machine` (with state-scoped `after 450ms` polling)
// and bridges BOTH the Universal Exploration Engine (`POST /explorations/start`, live
// HTML/Brushwork/SchemaAgent candidates, checkpoints, favorites, atomic 1-click Undo promote)
// AND staged AI `VariationProposal` sets into one unified 2-4 tile side-by-side gallery.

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
import type { DotworkSessionClient } from './client.ts';
import type {
  CompiledPayloadHydrator,
  CompiledPcPayloadResult,
} from './compiledPayload.ts';
import type { StudioRecentEdit, StudioSessionSnapshot } from './types.ts';

export interface VariationsGalleryController {
  readonly ctx: VariationsGalleryContextHandle;
  getSnapshot(): VgUiView;
  isOpen(): boolean;
  open(opts?: { autoRoll?: boolean }): boolean;
  close(): void;
  toggle(): boolean;
  syncFromStaging(): void;
  subscribe(listener: () => void): () => void;
  dispose(): void;
}

export interface VariationsGalleryControllerDeps {
  readonly studio: StudioRuntime;
  readonly payloadHydrator: CompiledPayloadHydrator;
  readonly getSessionClient: () => DotworkSessionClient | null;
  readonly getHost: () => StageHost | null;
  readonly getActivePcPath: () => string | null;
  readonly onSnapshotApplied?: (snap: StudioSessionSnapshot) => void;
  readonly onRecordRecentEdit: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  readonly onPreviewVariation: (variationId: string | null) => void;
  readonly onKeepVariation: (variationId: string, label: string) => void;
  readonly onDismissVariations: () => void;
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
): void {
  if (compiled.mountedArtifacts && Object.keys(compiled.mountedArtifacts).length > 0) {
    host.send({ kind: 'updateMountedArtifacts', artifacts: compiled.mountedArtifacts });
  }
  host.send({ kind: 'applyPayload', payload: compiled.payload });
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
  const ctx = createVariationsGalleryContext({
    pure: variationsGalleryPure,
    group: studio.group,
    enforceProperties: true,
  });

  let mode: 'exploration' | 'staging' = 'exploration';
  let activeExplorationId: string | null = null;
  let activeRunId: string | null = null;
  let cachedOffers: EngineOffer[] | null = null;
  let latestSnapshot: ExplorationSnapshotLike | null = null;
  let currentTiles: VariationTileModel[] = [];
  let previewingTileId: string | null = null;
  let stashedLive: {
    host: StageHost;
    pcPath: string | null;
    compiled: CompiledPcPayloadResult;
  } | null = null;
  const resolvedPreviewUrls = new Map<string, string>();
  const compiledPayloads = new Map<
    string,
    { payload: unknown; mountedArtifacts?: Record<string, CompiledMountArtifact> }
  >();
  const previewPending = new Set<string>();
  let beatCompileSupportsRefs = true;
  let reqGen = 0;
  let pollInFlight = false;
  let disposed = false;

  const restoreLivePreview = () => {
    previewingTileId = null;
    const saved = stashedLive;
    stashedLive = null;
    if (saved && deps.getHost() === saved.host) {
      applyPayloadToHost(saved.host, saved.compiled);
    }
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
      ? `${readyCount} of ${tiles.length} directions ready`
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

      // 2. Async live vector SVG compilation (from `draftTakeRef`) OR client-side Paperclip theme preview
      previewPending.add(tileId);
      const myGen = reqGen;
      void (async () => {
        try {
          if (candidate.draftTakeRef && beatCompileSupportsRefs) {
            const compiled = await client
              .compileHistoryBeat(candidate.draftTakeRef, 'screen.pc')
              .catch(() => {
                beatCompileSupportsRefs = false;
                return null;
              });
            if (!disposed && myGen === reqGen && compiled) {
              compiledPayloads.set(tileId, compiled);
              const svgUrl = renderHtmlPreviewFromPayload(compiled.payload);
              if (svgUrl) {
                const pngUrl = await toSafeImageDataUrl(svgUrl);
                if (!disposed && myGen === reqGen) {
                  resolvedPreviewUrls.set(tileId, pngUrl);
                  if (latestSnapshot) pushExplorationTiles(latestSnapshot);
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
                  if (latestSnapshot) pushExplorationTiles(latestSnapshot);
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
      if (disposed || myGen !== reqGen || !ctx.views.ui().open) return;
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

    try {
      const st = studio.getState();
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
      if (disposed || myGen !== reqGen) return;
      activeExplorationId = ack.explorationId;
      activeRunId = ack.runId;
      await pollExploration();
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
      deps.onPreviewVariation(isActive ? null : tile.id);
      return;
    }

    // Exploration live canvas preview (non-destructive swap)
    if (previewingTileId === tile.id) {
      restoreLivePreview();
      if (latestSnapshot) pushExplorationTiles(latestSnapshot);
      return;
    }

    const host = deps.getHost();
    const client = deps.getSessionClient();
    const activePcPath = deps.getActivePcPath() ?? studio.getState().session.activePcPath ?? null;
    if (!host) return;

    let compiled = compiledPayloads.get(tile.id);
    if (!compiled && client && tile.draftTakeRef) {
      const fetched = await client
        .compileHistoryBeat(tile.draftTakeRef, 'screen.pc')
        .catch(() => null);
      if (fetched) {
        compiled = fetched;
        compiledPayloads.set(tile.id, fetched);
      }
    }

    previewingTileId = tile.id;
    if (compiled) {
      if (!stashedLive) {
        const cur = payloadHydrator.getCurrent(activePcPath);
        if (cur) stashedLive = { host, pcPath: activePcPath, compiled: cur };
      }
      applyPayloadToHost(host, compiled);
    }
    if (latestSnapshot) pushExplorationTiles(latestSnapshot);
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
    try {
      const favorites = await client.favoriteExplorationCandidate(
        activeExplorationId,
        tile.candidateId,
        !tile.favorited,
      );
      if (latestSnapshot) {
        latestSnapshot = { ...latestSnapshot, favorites };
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
      deps.onKeepVariation(tile.id, tile.label);
      ctx.in.promotionSettled({ ok: true, error: '' });
      return;
    }

    const client = deps.getSessionClient();
    if (!client || !activeExplorationId) {
      ctx.in.promotionSettled({ ok: false, error: 'Active session is required to apply direction.' });
      return;
    }

    try {
      stashedLive = null;
      previewingTileId = null;
      await client.promoteExplorationCandidate({
        explorationId: activeExplorationId,
        candidateId: tile.candidateId,
        candidateRevision: tile.candidateRevision,
        label: `Keep ${tile.label}`,
      });
      deps.onRecordRecentEdit({ kind: 'keep', target: tile.label });
      const snap = await client.getSnapshot().catch(() => null);
      if (snap) deps.onSnapshotApplied?.(snap);
      studio.contexts.studioShell.in.noticeShown({
        kind: 'info',
        text: `Applied "${tile.label}" · 1× Undo`,
      });
      ctx.in.promotionSettled({ ok: true, error: '' });
    } catch (err) {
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
    try {
      await client.retryExplorationSlot(activeExplorationId, activeRunId, slot);
      await pollExploration();
    } catch (err) {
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
        if (remaining.length === 0) deps.onDismissVariations();
        else if (curStaging.previewingId === id) deps.onPreviewVariation(null);
        studio.contexts.session.in.stagingUpdated({
          staging: { proposals: remaining, previewingId: nextPreview },
        });
      }
    } else if (fact === 'variationsGallery/vgDismissAllRequested') {
      restoreLivePreview();
      if (mode === 'staging') {
        deps.onDismissVariations();
      } else {
        const client = deps.getSessionClient();
        if (client && activeExplorationId) {
          void client.cancelExploration(activeExplorationId, activeRunId ?? undefined).catch(() => {});
        }
        activeExplorationId = null;
        activeRunId = null;
        latestSnapshot = null;
        currentTiles = [];
      }
    } else if (fact === 'variationsGallery/vgClosed') {
      reqGen += 1;
      restoreLivePreview();
    }
  });

  const syncFromStaging = () => {
    if (disposed || !ctx.views.ui().open || mode !== 'staging') return;
    const stagingTiles = buildVariationTilesFromStaging(studio.getState().session.staging);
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
    const project = selectActiveProject(st);
    const targetBadge = project?.engineBadge || project?.targetId || st.session.pcTree?.target || 'Studio';
    const stagingTiles = buildVariationTilesFromStaging(st.session.staging);
    const canRoll = Boolean(deps.getSessionClient());

    let initialTiles: VariationTileModel[] = [];
    if (stagingTiles.length > 0) {
      mode = 'staging';
      initialTiles = stagingTiles;
    } else if (latestSnapshot && currentTiles.length > 0) {
      mode = 'exploration';
      initialTiles = currentTiles;
    } else {
      mode = 'exploration';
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
    subscribe(listener) {
      return ctx.subscribeView('ui', listener);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      reqGen += 1;
      restoreLivePreview();
      resolvedPreviewUrls.clear();
      compiledPayloads.clear();
      unsubBus();
      ctx.dispose();
    },
  };
}
