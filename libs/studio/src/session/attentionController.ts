// Platform-agnostic Studio AttentionController: orchestrates `PresencePointer`,
// `#hash` / `dotwork://` URIs, `FollowArbiter`, `computeSmartFraming`, cancellable camera
// glide, visibility-aware ("Cmd-Tab") beacon expiry, Layers/Inspector pulses, and `<- Back` restore.
// Zero `window` / `document` / DOM / rAF / BroadcastChannel dependencies — all host glue lives in
// `SurfaceAttentionAdapter` (`webAttentionAdapter.ts` on Web/Desktop, SwiftUI adapter on Apple).

import { normalizedBoxToStage, type Box, type StageHost } from '@dotwork/stage-protocol';
import type { DotworkState } from '../app/state.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import { selectInspectorSections } from '../app/selectors.ts';
import type {
  ActiveBeaconState,
  AttentionStop,
  PresencePointer,
  ViewRestoreSnapshot,
} from './attentionTypes.ts';
import { parseAttentionFromUrl, parseAttentionParams } from './attentionUri.ts';
import {
  createFollowArbiterMemory,
  evaluateFollowActivity,
} from './followArbiter.ts';
import {
  isDomSurfaceProject,
  peerNameColor,
  resolvePeerSelectionBoxes,
  resolveTargetSelectionBox,
} from './peerSelection.ts';
import {
  computeSafeViewportRect,
  computeSmartFraming,
  type ViewportTransform,
} from './smartFraming.ts';
import {
  createWebAttentionAdapter,
  type SurfaceAttentionAdapter,
} from './webAttentionAdapter.ts';

export interface AttentionControllerDeps {
  getState: () => DotworkState;
  studio: StudioRuntime;
  getHost: () => StageHost | null;
  getMySessionId: () => string | null;
  getMyPrincipalId: () => string | null;
  /** Optional stable `windowId` for this Studio viewport (`?window=<id>` or tab-minted on load). */
  getMyWindowId?: () => string | null;
  /** True when `getMyWindowId()` came from an explicit `?window=<id>` host/agent binding. */
  isMyWindowBound?: () => boolean;
  getSessionWorkspaceId: () => string | null;
  getDraggingControls: () => ReadonlySet<string>;
  selectPcPage: (
    path: string,
    focusComponent?: string,
    focusNodeId?: string,
    opts?: { preserveFollow?: boolean },
  ) => void;
  /** Optional platform adapter override (defaults to `createWebAttentionAdapter`). */
  adapter?: SurfaceAttentionAdapter;
}

export interface StudioAttentionHandle {
  applyStops: (
    stops: AttentionStop[],
    author: { id: string; name: string; color?: string },
    options?: {
      stopIndex?: number;
      recordBack?: boolean;
      forceCenter?: boolean;
      ttlMs?: number;
      pointerId?: string;
    },
  ) => void;
  stepTour: (delta: number) => void;
  cycleInstance: (delta: number) => void;
  restoreBack: () => void;
  dismissBeacon: () => void;
  setBeaconHover: (hovering: boolean) => void;
  acceptNudge: () => void;
  dismissNudge: () => void;
  mutePeer: (peerId: string) => void;
  handleUrlNavigation: (url: string) => boolean;
  onCollaboratorsChanged: () => void;
  onRectsCaptured: () => void;
  syncFollowedPeerCamera: () => void;
  cancelGlide: () => void;
  dispose: () => void;
}

const DEFAULT_SEEN_FADE_MS = 5_500;
const GLIDE_DURATION_MS = 260;
const FOLLOW_GLIDE_DURATION_MS = 420;
const FRAME_HEADER_STRIP_HEIGHT = 28;

function normalizePath(p?: string | null): string | null {
  if (!p) return null;
  const c = p.trim().replace(/^\/+/, '').replace(/^pc\//, '');
  return c.length > 0 ? c : null;
}

function stopFile(stop: AttentionStop): string | null {
  const t = stop.target;
  return 'file' in t ? normalizePath(t.file) : null;
}

function stopSummaryLabel(stop: AttentionStop): string {
  if (stop.caption) return stop.caption;
  const t = stop.target;
  switch (t.kind) {
    case 'node':
    case 'layer':
    case 'control':
      return t.id;
    case 'region':
      return 'Highlighted area';
    case 'file':
      return t.file;
  }
}

export function createStudioAttentionController(
  deps: AttentionControllerDeps,
): StudioAttentionHandle {
  const adapter =
    deps.adapter ?? createWebAttentionAdapter({ workspaceId: deps.getSessionWorkspaceId() });
  const followMem = createFollowArbiterMemory();
  const seenPointerIds = new Set<string>();
  const lastImplicitFocusByPeer = new Map<string, string>();
  let pointerDown = false;
  let beaconHovered = false;
  let cancelActiveGlide: (() => void) | null = null;
  let fadeTimer: ReturnType<typeof setTimeout> | null = null;
  let dwellTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingCrossFile: {
    file: string;
    stops: AttentionStop[];
    stopIndex: number;
    author: { id: string; name: string; color: string };
    ttlMs: number;
    pointerId: string;
    expiresAtMs: number;
  } | null = null;
  let lastBackPushAtMs = 0;
  let disposed = false;

  const isUserBusy = (): boolean =>
    pointerDown || deps.getDraggingControls().size > 0 || adapter.isTextInputFocused();

  const cancelGlide = () => {
    if (cancelActiveGlide) {
      cancelActiveGlide();
      cancelActiveGlide = null;
    }
  };

  const clearFadeTimer = () => {
    if (fadeTimer !== null) {
      clearTimeout(fadeTimer);
      fadeTimer = null;
    }
  };

  const glideToTransform = (target: ViewportTransform, durationMs = GLIDE_DURATION_MS) => {
    cancelGlide();
    const cur = deps.getState().canvas.transform;
    if (
      adapter.prefersReducedMotion() ||
      (Math.abs(cur.x - target.x) < 2 &&
        Math.abs(cur.y - target.y) < 2 &&
        Math.abs(cur.z - target.z) < 0.01)
    ) {
      deps.studio.actions.setTransform(target);
      return;
    }
    cancelActiveGlide = adapter.animateTransform(cur, target, durationMs, (transform) => {
      if (!disposed) {
        deps.studio.actions.setTransform(transform);
      }
    });
  };

  let lastFollowGlideKey: string | null = null;

  const computeFollowedPeerTargetTransform = (
    st: DotworkState,
  ): { key: string; transform: ViewportTransform } | null => {
    const fm = st.session.followMode;
    const followId =
      fm.kind === 'peer'
        ? fm.paused
          ? null
          : fm.peerId
        : fm.kind === 'auto'
          ? fm.paused
            ? null
            : fm.activePeerId
          : st.session.followingPeerId;
    if (!followId) return null;
    const peer = st.session.collaborators.find((p) => p.id === followId);
    if (!peer) return null;

    const proj = st.workspace.projects.find((p) => p.id === st.workspace.openProjectId);
    const resolved = resolvePeerSelectionBoxes({
      collaborators: st.session.collaborators,
      rects: st.stage.rects,
      pcInterface: st.stage.pcInterface,
      entities: st.stage.entities,
      isSurfaceEngine: isDomSurfaceProject(proj),
      stageSize: st.canvas.size,
    }).find((p) => p.peerId === followId);

    const peerTargetId =
      peer.focus?.selectedEntityId ??
      peer.focus?.selectedLayerId ??
      peer.activity?.targetScope ??
      null;
    const activeDoc = normalizePath(st.session.activePcPath);
    const matchedPending = st.session.pendingArtboards.find((p) => {
      const pDoc = normalizePath(p.file);
      if (activeDoc && pDoc && pDoc !== activeDoc) return false;
      if (peerTargetId && (p.name === peerTargetId || p.id === peerTargetId)) return true;
      return p.phase === 'loading' && p.agentName === peer.name;
    });

    const targetBox: Box | null = matchedPending
      ? {
          x: matchedPending.frame[0],
          y: matchedPending.frame[1] - FRAME_HEADER_STRIP_HEIGHT,
          width: matchedPending.frame[2],
          height: matchedPending.frame[3] + FRAME_HEADER_STRIP_HEIGHT,
        }
      : resolved
        ? {
            x: resolved.box.x,
            y: resolved.box.y - FRAME_HEADER_STRIP_HEIGHT,
            width: resolved.box.width,
            height: resolved.box.height + FRAME_HEADER_STRIP_HEIGHT,
          }
        : null;

    if (targetBox && targetBox.width > 0 && targetBox.height > 0) {
      const safe = computeSafeViewportRect(st.canvas.size, {
        leftOpen: st.workspace.leftPanelOpen,
        rightOpen: st.workspace.rightPanelOpen,
        leftWidth: st.workspace.leftPanelWidth,
        rightWidth: st.workspace.rightPanelWidth,
      });
      const fitZ = Math.min(
        1,
        (safe.width * 0.86) / targetBox.width,
        (safe.height * 0.84) / targetBox.height,
      );
      const z = Math.max(0.1, Math.min(8, Number(fitZ.toFixed(3))));
      const cx = targetBox.x + targetBox.width / 2;
      const cy = targetBox.y + targetBox.height / 2;
      const transform: ViewportTransform = {
        x: Math.round(safe.centerX - cx * z),
        y: Math.round(safe.centerY - cy * z),
        z,
      };
      const key = `${followId}|${Math.round(targetBox.x)}|${Math.round(targetBox.y)}|${Math.round(targetBox.width)}|${Math.round(targetBox.height)}|${Math.round(safe.width)}|${Math.round(safe.height)}`;
      return { key, transform };
    }

    const vp = peer.focus?.viewport;
    if (
      vp &&
      typeof vp.x === 'number' &&
      typeof vp.y === 'number' &&
      typeof vp.zoom === 'number' &&
      Number.isFinite(vp.x) &&
      Number.isFinite(vp.y) &&
      Number.isFinite(vp.zoom) &&
      vp.zoom > 0
    ) {
      const peerW = Math.max(240, vp.width || 1000);
      const peerH = Math.max(200, vp.height || 700);
      const worldCenterX = (peerW / 2 - vp.x) / vp.zoom;
      const worldCenterY = (peerH / 2 - vp.y) / vp.zoom;
      const myW = Math.max(240, st.canvas.size.width || 1000);
      const myH = Math.max(200, st.canvas.size.height || 700);
      const z = Math.max(0.1, Math.min(8, vp.zoom));
      const transform: ViewportTransform = {
        x: Math.round(myW / 2 - worldCenterX * z),
        y: Math.round(myH / 2 - worldCenterY * z),
        z,
      };
      const key = `${followId}|vp|${transform.x}|${transform.y}|${z.toFixed(3)}`;
      return { key, transform };
    }
    return null;
  };

  const syncFollowedPeerCamera = () => {
    const st = deps.getState();
    const next = computeFollowedPeerTargetTransform(st);
    if (!next) {
      lastFollowGlideKey = null;
      return;
    }
    if (next.key === lastFollowGlideKey) return;
    lastFollowGlideKey = next.key;
    glideToTransform(next.transform, FOLLOW_GLIDE_DURATION_MS);
  };

  const pushBackSnapshot = () => {
    const now = Date.now();
    // Deduplicate rapid tour-stepping so `<- Back` returns to the user's pre-tour working spot.
    if (now - lastBackPushAtMs < 1500) return;
    lastBackPushAtMs = now;
    const s = deps.getState();
    const snapshot: ViewRestoreSnapshot = {
      id: `back-${now}`,
      label: s.session.activePcPath || s.stage.canvases[0]?.title || 'previous view',
      activePcPath: s.session.activePcPath,
      transform: { ...s.canvas.transform },
      selectedEntityId: s.selection.entityId,
      leftPanelOpen: s.workspace.leftPanelOpen,
      rightPanelOpen: s.workspace.rightPanelOpen,
      rightPanelTab: s.workspace.rightPanelTab,
      previewPlayback: {
        playing: s.stage.playing,
        sceneIndex: s.stage.sceneIndex,
        timeSeconds:
          s.stage.timelineTimeSeconds ?? s.stage.playtest?.timeline?.currentTimeSeconds ?? null,
        docVariants: [...s.stage.activeDocVariants],
        activeCueId: s.stage.playtest?.cues.find((c) => c.active)?.id ?? null,
      },
    };
    deps.studio.contexts.session.in.backSnapshotPushed({ snapshot });
  };

  const armBeaconWithVisibility = (beacon: ActiveBeaconState) => {
    clearFadeTimer();
    const seen = adapter.isWindowVisibleAndFocused();
    const next: ActiveBeaconState = {
      ...beacon,
      visibilityPhase: seen ? 'visible' : 'armed_unseen',
      seenAtMs: seen ? Date.now() : null,
    };
    deps.studio.contexts.session.in.attentionBeaconSet({ beacon: next });
    // Tours stay open until the user clicks Done/Esc; single beacons fade calmly once seen (and unhovered).
    if (seen && next.stops.length <= 1 && !beaconHovered) {
      fadeTimer = setTimeout(() => {
        if (beaconHovered) return;
        const cur = deps.getState().session.activeBeacon;
        if (cur && cur.id === next.id) {
          deps.studio.contexts.session.in.attentionBeaconSet({ beacon: null });
        }
      }, next.ttlMs);
    }
  };

  const resolveCanonicalLayerId = (st: DotworkState, rawId: string): string => {
    const trimmed = rawId.trim();
    if (!trimmed) return rawId;
    const lower = trimmed.toLowerCase();
    const rtExact = (st.stage.runtimeLayers ?? []).find((l) => l.id === trimmed);
    if (rtExact) return rtExact.id;
    const rtByName = (st.stage.runtimeLayers ?? []).find(
      (l) => l.name.trim().toLowerCase() === lower,
    );
    if (rtByName) return rtByName.id;
    const walkPc = (
      nodes: readonly import('./types.ts').PcLayerNode[] | undefined,
    ): string | null => {
      if (!nodes) return null;
      for (const n of nodes) {
        const canonical = n.virtId || n.sourceId || null;
        if (canonical && (n.virtId === trimmed || n.sourceId === trimmed)) return canonical;
        if (canonical && n.label && n.label.trim().toLowerCase() === lower) {
          return canonical;
        }
        const childHit = walkPc(n.children);
        if (childHit) return childHit;
      }
      return null;
    };
    const pcHit = walkPc(st.session.pcTree?.nodes);
    return pcHit ?? trimmed;
  };

  const revealControlRow = (controlId: string, color: string) => {
    const st = deps.getState();
    if (!st.workspace.rightPanelOpen) {
      deps.studio.contexts.studioShell.in.panelToggled({ side: 'right' });
    }
    const bare = controlId.includes('.') ? controlId.split('.').pop() ?? controlId : controlId;
    const sections = selectInspectorSections(st);
    let resolvedId = controlId;
    let targetTab: 'design' | 'properties' = controlId.startsWith('pc.prop:')
      ? 'properties'
      : 'design';
    for (const sec of sections) {
      const hit = sec.controls.find(
        (c) =>
          c.id === controlId ||
          c.id.toLowerCase() === controlId.toLowerCase() ||
          c.id.endsWith(`.${bare}`) ||
          c.label.toLowerCase() === controlId.toLowerCase(),
      );
      if (hit) {
        resolvedId = hit.id;
        if (sec.tab === 'properties') targetTab = 'properties';
        break;
      }
    }
    if (st.workspace.rightPanelTab !== targetTab) {
      deps.studio.contexts.studioShell.in.rightTabSelected({ tab: targetTab });
    }
    adapter.pulseControlRow(
      resolvedId === controlId ? [controlId] : [resolvedId, controlId],
      color,
    );
  };

  const revealLayerRow = (layerId: string, color: string) => {
    const st = deps.getState();
    if (!st.workspace.leftPanelOpen) {
      deps.studio.contexts.studioShell.in.panelToggled({ side: 'left' });
    }
    const canonicalId = resolveCanonicalLayerId(st, layerId);
    adapter.pulseLayerRow(canonicalId, color);
    return canonicalId;
  };

  const applyPreviewHint = (stop: AttentionStop) => {
    const pv = stop.preview;
    const host = deps.getHost();
    if (!pv || !host) return;
    if (pv.scene && host.authoring?.setControl) {
      host.authoring.setControl('render.scene', pv.scene);
    }
    if (pv.variant) {
      if (host.authoring?.setControl) {
        host.authoring.setControl('docVariants', pv.variant);
      } else {
        host.send({ kind: 'setControl', controlId: 'docVariants', value: pv.variant });
      }
    }
    if (pv.cue) {
      host.send({ kind: 'fireCue', cueId: pv.cue });
    }
    if (typeof pv.t === 'number' && Number.isFinite(pv.t) && pv.t >= 0) {
      host.send({ kind: 'setPlaying', playing: false });
      host.send({ kind: 'seek', timeSeconds: pv.t });
    }
  };

  const resolveAndPresentStop = (
    stops: AttentionStop[],
    stopIndex: number,
    author: { id: string; name: string; color: string },
    opts: { recordBack: boolean; forceCenter: boolean; ttlMs: number; pointerId: string },
  ) => {
    const clampedIdx = Math.max(0, Math.min(stops.length - 1, stopIndex));
    const stop = stops[clampedIdx];
    if (!stop) return;

    const st = deps.getState();
    const wantedFile = stopFile(stop);
    const activeFile = normalizePath(st.session.activePcPath);

    if (opts.recordBack) {
      pushBackSnapshot();
    }

    // Cross-file switch: navigate to the file and finish once rects arrive (`1800ms` guard).
    if (wantedFile && activeFile && wantedFile !== activeFile) {
      pendingCrossFile = {
        file: wantedFile,
        stops,
        stopIndex: clampedIdx,
        author,
        ttlMs: opts.ttlMs,
        pointerId: opts.pointerId,
        expiresAtMs: Date.now() + 1800,
      };
      deps.selectPcPage(wantedFile, undefined, undefined, { preserveFollow: true });
      return;
    }

    applyPreviewHint(stop);

    const proj = st.workspace.projects.find((p) => p.id === st.workspace.openProjectId);
    const isSurface = isDomSurfaceProject(proj);
    const stageSize = st.canvas.size;
    let resolvedBox: Box | null = null;
    let resolvedPoint: [number, number] | null = null;
    let resolvedLabel = stopSummaryLabel(stop);
    let hiddenGhost = false;
    let instanceIndex = 0;
    let instanceCount = 1;
    let selectEntityId: string | null = null;

    const t = stop.target;
    if (t.kind === 'node') {
      const hit = resolveTargetSelectionBox({
        rawTarget: t.id,
        rects: st.stage.rects,
        instanceRects: st.stage.instanceRects,
        instanceIndex: t.instance,
        pcInterface: st.stage.pcInterface,
        entities: st.stage.entities,
        isSurfaceEngine: isSurface,
        stageSize,
      });
      if (hit) {
        resolvedBox = hit.box;
        resolvedLabel = stop.caption || hit.label;
        instanceIndex = hit.instanceIndex ?? 0;
        instanceCount = hit.instanceCount ?? 1;
        selectEntityId = hit.entityId;
      } else {
        const hiddenLayer = (st.stage.runtimeLayers ?? []).find(
          (l) =>
            (l.id === t.id || l.name.toLowerCase() === t.id.toLowerCase()) && l.hidden,
        );
        if (hiddenLayer?.normRect) {
          resolvedBox = normalizedBoxToStage(hiddenLayer.normRect, stageSize);
          resolvedLabel = stop.caption || `Layer "${hiddenLayer.name}" is hidden`;
          hiddenGhost = true;
        }
      }
      if (stop.select && selectEntityId) {
        deps.studio.actions.focusTarget({ targetId: selectEntityId, select: true });
      }
    } else if (t.kind === 'region') {
      const space = t.space === 'world' ? 'world' : 'norm';
      if (t.rect.length >= 4) {
        if (space === 'world') {
          resolvedBox = {
            x: t.rect[0] ?? 0,
            y: t.rect[1] ?? 0,
            width: Math.max(4, t.rect[2] ?? 40),
            height: Math.max(4, t.rect[3] ?? 40),
          };
        } else {
          const scaled = normalizedBoxToStage(
            {
              x: t.rect[0] ?? 0,
              y: t.rect[1] ?? 0,
              width: Math.max(0.004, t.rect[2] ?? 0.05),
              height: Math.max(0.004, t.rect[3] ?? 0.05),
            },
            stageSize,
          );
          resolvedBox = {
            x: scaled.x,
            y: scaled.y,
            width: Math.max(4, scaled.width),
            height: Math.max(4, scaled.height),
          };
        }
      } else if (t.rect.length >= 2) {
        const rx = t.rect[0] ?? 0.5;
        const ry = t.rect[1] ?? 0.5;
        const px = space === 'world' ? rx : rx * stageSize.width;
        const py = space === 'world' ? ry : ry * stageSize.height;
        resolvedPoint = [px, py];
        resolvedBox = { x: px - 24, y: py - 24, width: 48, height: 48 };
      }
    } else if (t.kind === 'layer') {
      const canonicalLayerId = revealLayerRow(t.id, author.color);
      const hit = resolveTargetSelectionBox({
        rawTarget: canonicalLayerId,
        rects: st.stage.rects,
        instanceRects: st.stage.instanceRects,
        pcInterface: st.stage.pcInterface,
        entities: st.stage.entities,
        isSurfaceEngine: isSurface,
        stageSize,
      });
      if (hit) resolvedBox = hit.box;
    } else if (t.kind === 'control') {
      if (t.nodeId) {
        const hit = resolveTargetSelectionBox({
          rawTarget: t.nodeId,
          rects: st.stage.rects,
          instanceRects: st.stage.instanceRects,
          pcInterface: st.stage.pcInterface,
          entities: st.stage.entities,
          isSurfaceEngine: isSurface,
          stageSize,
        });
        if (hit) {
          resolvedBox = hit.box;
          if (hit.entityId && st.selection.entityId !== hit.entityId) {
            deps.studio.actions.selectEntity(hit.entityId);
          }
        }
      }
      revealControlRow(t.id, author.color);
    }

    if (resolvedBox) {
      const framing = computeSmartFraming({
        box: resolvedBox,
        viewportSize: st.canvas.size,
        currentTransform: st.canvas.transform,
        panels: {
          leftOpen: st.workspace.leftPanelOpen,
          rightOpen: st.workspace.rightPanelOpen,
          leftWidth: st.workspace.leftPanelWidth,
          rightWidth: st.workspace.rightPanelWidth,
        },
        forceCenter: opts.forceCenter,
      });
      if (framing.shouldMove) {
        glideToTransform(framing.targetTransform);
      }
    }

    const seenNow = adapter.isWindowVisibleAndFocused();
    armBeaconWithVisibility({
      id: `${opts.pointerId}:${clampedIdx}:${instanceIndex}`,
      authorId: author.id,
      authorName: author.name,
      authorColor: author.color,
      stop,
      stops,
      stopIndex: clampedIdx,
      visibilityPhase: seenNow ? 'visible' : 'armed_unseen',
      seenAtMs: seenNow ? Date.now() : null,
      ttlMs: opts.ttlMs,
      box: resolvedPoint ? null : resolvedBox,
      point: resolvedPoint,
      document: activeFile,
      label: resolvedLabel,
      hiddenGhost,
      instanceIndex,
      instanceCount,
    });
  };

  const applyStops: StudioAttentionHandle['applyStops'] = (stops, author, options) => {
    if (stops.length === 0) return;
    const color = author.color ?? peerNameColor(author.name, author.id).stroke;
    resolveAndPresentStop(stops, options?.stopIndex ?? 0, { ...author, color }, {
      recordBack: options?.recordBack ?? true,
      forceCenter: options?.forceCenter ?? false,
      ttlMs: options?.ttlMs ?? DEFAULT_SEEN_FADE_MS,
      pointerId: options?.pointerId ?? `local-${Date.now()}`,
    });
  };

  /** Unified FollowArbiter runner shared by explicit `PresencePointer` and implicit edit/selection focus. */
  const runFollowArbiter = (params: {
    peerId: string;
    peerName: string;
    color: string;
    document: string | null;
    stops: AttentionStop[];
    pointerId: string;
  }): boolean => {
    const firstStop = params.stops[0];
    if (!firstStop) return false;
    const st = deps.getState();
    const nowMs = Date.now();
    const decision = evaluateFollowActivity({
      mode: st.session.followMode,
      memory: followMem,
      sample: { peerId: params.peerId, document: params.document, stop: firstStop, atMs: nowMs },
      currentDocument: st.session.activePcPath,
      isUserBusy: isUserBusy(),
      nowMs,
    });

    if (decision.kind === 'follow_stop') {
      deps.studio.contexts.session.in.followModeUpdated({ mode: decision.nextMode });
      applyStops(params.stops, { id: params.peerId, name: params.peerName, color: params.color }, {
        pointerId: params.pointerId,
        recordBack: true,
      });
      return true;
    }
    if (decision.kind === 'open_tour') {
      deps.studio.contexts.session.in.followModeUpdated({ mode: decision.nextMode });
      applyStops(decision.stops, { id: params.peerId, name: params.peerName, color: params.color }, {
        pointerId: params.pointerId,
        recordBack: true,
      });
      return true;
    }
    if (decision.kind === 'wait_dwell') {
      deps.studio.contexts.session.in.followModeUpdated({ mode: decision.nextMode });
      if (dwellTimer) clearTimeout(dwellTimer);
      dwellTimer = setTimeout(() => {
        if (disposed) return;
        const cur = deps.getState();
        const recheck = evaluateFollowActivity({
          mode: cur.session.followMode,
          memory: followMem,
          sample: {
            peerId: params.peerId,
            document: params.document,
            stop: firstStop,
            atMs: Date.now(),
          },
          currentDocument: cur.session.activePcPath,
          isUserBusy: isUserBusy(),
          nowMs: Date.now(),
        });
        if (recheck.kind === 'follow_stop') {
          applyStops([recheck.stop], { id: params.peerId, name: params.peerName, color: params.color }, {
            pointerId: params.pointerId,
            recordBack: true,
          });
        }
      }, decision.dwellRemainingMs + 25);
      return true;
    }
    return false;
  };

  const handlePresencePointer = (
    peerId: string,
    peerName: string,
    pointer: PresencePointer,
    peerWindowId: string | null = null,
  ) => {
    if (seenPointerIds.has(pointer.id)) return;
    seenPointerIds.add(pointer.id);
    if (seenPointerIds.size > 200) {
      const first = seenPointerIds.values().next().value;
      if (first) seenPointerIds.delete(first);
    }

    const st = deps.getState();
    const mySid = deps.getMySessionId();
    const myPid = deps.getMyPrincipalId();
    const myWindowId = deps.getMyWindowId?.() ?? null;
    const myWindowBound = Boolean(deps.isMyWindowBound?.() && myWindowId);
    const color = peerNameColor(peerName, peerId).stroke;
    const firstStop = pointer.stops[0];
    if (!firstStop) return;

    // Universal 3-line routing rule (identical across Web, Desktop, Mac & iPad):
    const isDirectedAtMe =
      pointer.intent === 'show' &&
      (pointer.targetSessionId
        ? pointer.targetSessionId === mySid
        : Boolean(
            pointer.targetPrincipalId &&
              pointer.targetPrincipalId === myPid &&
              (!myWindowBound || !peerWindowId || peerWindowId === myWindowId),
          ));

    const isMuted = st.session.mutedSteeringPeers.includes(peerId);

    if (isDirectedAtMe && !isMuted) {
      if (isUserBusy()) {
        deps.studio.contexts.session.in.attentionNudgeSet({
          nudge: {
            id: pointer.id,
            peerId,
            authorName: peerName,
            authorColor: color,
            stop: firstStop,
            stops: pointer.stops,
            reason: 'user_busy',
            createdAtMs: Date.now(),
          },
        });
      } else {
        applyStops(pointer.stops, { id: peerId, name: peerName, color }, {
          pointerId: pointer.id,
          recordBack: true,
        });
      }
      return;
    }

    // Window-paired Auto-Follow scoping: when this window is explicitly bound via `?window=<id>`,
    // Auto-Follow follows ONLY its paired peer (never letting another agent's ambient pointer drag
    // this window). Explicit manual `followMode.kind === 'peer'` still follows whichever peer the user picked.
    const blockedByPairedWindow =
      myWindowBound &&
      st.session.followMode.kind === 'auto' &&
      peerWindowId !== myWindowId;

    if (
      !blockedByPairedWindow &&
      runFollowArbiter({
        peerId,
        peerName,
        color,
        document: stopFile(firstStop),
        stops: pointer.stops,
        pointerId: pointer.id,
      })
    ) {
      return;
    }

    // Don't spam cross-window nudges from an agent explicitly bound to a DIFFERENT window!
    if (myWindowBound && peerWindowId && peerWindowId !== myWindowId) {
      return;
    }

    // Auto-Follow is OFF: surface a quiet non-intrusive nudge pill (never yank camera!).
    deps.studio.contexts.session.in.attentionNudgeSet({
      nudge: {
        id: pointer.id,
        peerId,
        authorName: peerName,
        authorColor: color,
        stop: firstStop,
        stops: pointer.stops,
        reason:
          stopFile(firstStop) && stopFile(firstStop) !== normalizePath(st.session.activePcPath)
            ? 'cross_file'
            : 'auto_follow_off',
        createdAtMs: Date.now(),
      },
    });
  };

  const handleUrlNavigation = (url: string): boolean => {
    const parsed = parseAttentionFromUrl(url);
    if (!parsed) return false;
    applyStops(
      [parsed.stop],
      { id: 'link', name: parsed.by || 'Link' },
      { recordBack: true, pointerId: `url-${parsed.nonce || Date.now()}` },
    );
    return true;
  };

  const applyRawHash = (rawHash: string, source: 'url-hash' | 'handoff') => {
    const parsed = parseAttentionParams(rawHash);
    if (!parsed) return;
    applyStops(
      [parsed.stop],
      { id: source, name: parsed.by || 'Link' },
      { recordBack: true, pointerId: `${source}-${parsed.nonce || Date.now()}` },
    );
  };

  const handle: StudioAttentionHandle = {
    applyStops,
    stepTour(delta) {
      const cur = deps.getState().session.activeBeacon;
      if (!cur || cur.stops.length <= 1) return;
      const nextIdx = (cur.stopIndex + delta + cur.stops.length) % cur.stops.length;
      resolveAndPresentStop(
        cur.stops,
        nextIdx,
        { id: cur.authorId, name: cur.authorName, color: cur.authorColor },
        { recordBack: false, forceCenter: true, ttlMs: cur.ttlMs, pointerId: cur.id.split(':')[0] ?? 'tour' },
      );
    },
    cycleInstance(delta) {
      const cur = deps.getState().session.activeBeacon;
      if (!cur || cur.instanceCount <= 1 || cur.stop.target.kind !== 'node') return;
      const nextInst = (cur.instanceIndex + delta + cur.instanceCount) % cur.instanceCount;
      const updatedStop: AttentionStop = {
        ...cur.stop,
        target: { ...cur.stop.target, instance: nextInst },
      };
      const nextStops = cur.stops.map((s, i) => (i === cur.stopIndex ? updatedStop : s));
      resolveAndPresentStop(
        nextStops,
        cur.stopIndex,
        { id: cur.authorId, name: cur.authorName, color: cur.authorColor },
        { recordBack: false, forceCenter: true, ttlMs: cur.ttlMs, pointerId: cur.id.split(':')[0] ?? 'inst' },
      );
    },
    restoreBack() {
      const st = deps.getState();
      const snap = st.session.backStack[st.session.backStack.length - 1];
      if (!snap) return;
      lastBackPushAtMs = 0;
      deps.studio.group.batch(() => {
        deps.studio.contexts.session.in.backSnapshotPopped();
        deps.studio.contexts.session.in.attentionBeaconSet({ beacon: null });
      });
      const curPath = normalizePath(st.session.activePcPath);
      const snapPath = normalizePath(snap.activePcPath);
      if (snapPath && snapPath !== curPath) {
        deps.selectPcPage(snapPath, undefined, undefined, { preserveFollow: true });
      }
      if (st.workspace.leftPanelOpen !== snap.leftPanelOpen) {
        deps.studio.contexts.studioShell.in.panelToggled({ side: 'left' });
      }
      if (st.workspace.rightPanelTab !== snap.rightPanelTab) {
        deps.studio.contexts.studioShell.in.rightTabSelected({ tab: snap.rightPanelTab });
      }
      if (deps.getState().workspace.rightPanelOpen !== snap.rightPanelOpen) {
        deps.studio.contexts.studioShell.in.panelToggled({ side: 'right' });
      }
      if (st.selection.entityId !== snap.selectedEntityId) {
        deps.studio.actions.selectEntity(snap.selectedEntityId);
      }
      if (snap.previewPlayback) {
        const host = deps.getHost();
        if (st.stage.sceneIndex !== snap.previewPlayback.sceneIndex) {
          deps.studio.actions.tapScene(snap.previewPlayback.sceneIndex);
        }
        if (snap.previewPlayback.docVariants && host) {
          const restoredVariants = snap.previewPlayback.docVariants.join(' ');
          if (host.authoring?.setControl) {
            host.authoring.setControl('docVariants', restoredVariants);
          } else {
            host.send({ kind: 'setControl', controlId: 'docVariants', value: restoredVariants });
          }
        }
        if (snap.previewPlayback.activeCueId && host) {
          host.send({ kind: 'fireCue', cueId: snap.previewPlayback.activeCueId });
        }
        if (
          typeof snap.previewPlayback.timeSeconds === 'number' &&
          Number.isFinite(snap.previewPlayback.timeSeconds) &&
          host
        ) {
          host.send({ kind: 'seek', timeSeconds: snap.previewPlayback.timeSeconds });
        }
        host?.send({ kind: 'setPlaying', playing: snap.previewPlayback.playing });
      }
      glideToTransform(snap.transform);
    },
    dismissBeacon() {
      beaconHovered = false;
      clearFadeTimer();
      deps.studio.contexts.session.in.attentionBeaconSet({ beacon: null });
    },
    setBeaconHover(hovering) {
      beaconHovered = hovering;
      if (hovering) {
        clearFadeTimer();
      } else {
        const cur = deps.getState().session.activeBeacon;
        if (cur && cur.visibilityPhase === 'visible' && cur.stops.length <= 1) {
          fadeTimer = setTimeout(() => {
            if (beaconHovered) return;
            const latest = deps.getState().session.activeBeacon;
            if (latest && latest.id === cur.id) {
              deps.studio.contexts.session.in.attentionBeaconSet({ beacon: null });
            }
          }, Math.min(cur.ttlMs, 2500));
        }
      }
    },
    acceptNudge() {
      const nudge = deps.getState().session.attentionNudge;
      if (!nudge) return;
      deps.studio.contexts.session.in.attentionNudgeSet({ nudge: null });
      applyStops(
        nudge.stops,
        { id: nudge.peerId, name: nudge.authorName, color: nudge.authorColor },
        { recordBack: true, forceCenter: true, pointerId: nudge.id },
      );
    },
    dismissNudge() {
      deps.studio.contexts.session.in.attentionNudgeSet({ nudge: null });
    },
    mutePeer(peerId) {
      deps.studio.group.batch(() => {
        deps.studio.contexts.session.in.steeringPeerMuted({ peerId });
        deps.studio.contexts.session.in.attentionNudgeSet({ nudge: null });
      });
    },
    handleUrlNavigation,
    onCollaboratorsChanged() {
      const st = deps.getState();
      const mySid = deps.getMySessionId();
      const myWindowId = deps.getMyWindowId?.() ?? null;
      const myWindowBound = Boolean(deps.isMyWindowBound?.() && myWindowId);
      const followActive = st.session.followMode.kind !== 'off' && !st.session.followMode.paused;
      for (const peer of st.session.collaborators) {
        if (mySid && peer.id === mySid) continue;
        if (peer.pointer && peer.pointer.stops.length > 0) {
          handlePresencePointer(peer.id, peer.name, peer.pointer, peer.windowId ?? null);
          continue;
        }
        // Unify Auto-Follow across implicit edit/selection presence (not just explicit `presence.point`).
        const doc = normalizePath(peer.focus?.activePcPath);
        const targetId =
          peer.focus?.selectedEntityId ??
          peer.focus?.selectedLayerId ??
          peer.activity?.targetScope ??
          null;
        const sig = `${doc ?? ''}|${targetId ?? ''}`;
        const prevSig = lastImplicitFocusByPeer.get(peer.id);
        if (sig === '|' || sig === prevSig) continue;
        lastImplicitFocusByPeer.set(peer.id, sig);
        if (!followActive || st.session.followMode.kind !== 'auto') continue;
        if (myWindowBound && peer.windowId !== myWindowId) continue;
        const implicitStop: AttentionStop = targetId
          ? {
              target: { kind: 'node', ...(doc ? { file: doc } : {}), id: targetId },
              ...(peer.activity?.label ? { caption: peer.activity.label } : {}),
            }
          : {
              target: { kind: 'file', file: doc! },
              ...(peer.activity?.label ? { caption: peer.activity.label } : {}),
            };
        runFollowArbiter({
          peerId: peer.id,
          peerName: peer.name,
          color: peerNameColor(peer.name, peer.id).stroke,
          document: doc,
          stops: [implicitStop],
          pointerId: `implicit:${peer.id}:${sig}`,
        });
      }
    },
    onRectsCaptured() {
      if (!pendingCrossFile) return;
      const pend = pendingCrossFile;
      if (Date.now() > pend.expiresAtMs) {
        pendingCrossFile = null;
        return;
      }
      if (normalizePath(deps.getState().session.activePcPath) === pend.file) {
        pendingCrossFile = null;
        resolveAndPresentStop(pend.stops, pend.stopIndex, pend.author, {
          recordBack: false,
          forceCenter: true,
          ttlMs: pend.ttlMs,
          pointerId: pend.pointerId,
        });
      }
    },
    syncFollowedPeerCamera,
    cancelGlide,
    dispose() {
      disposed = true;
      cancelGlide();
      clearFadeTimer();
      if (dwellTimer) clearTimeout(dwellTimer);
      unmountAdapter();
    },
  };

  const unmountAdapter = adapter.mount({
    onWindowSeen() {
      if (!adapter.isWindowVisibleAndFocused()) return;
      const cur = deps.getState().session.activeBeacon;
      if (cur && cur.visibilityPhase === 'armed_unseen') {
        armBeaconWithVisibility({ ...cur, visibilityPhase: 'visible', seenAtMs: Date.now() });
      }
    },
    onPointerDown() {
      pointerDown = true;
      cancelGlide();
    },
    onPointerUp() {
      pointerDown = false;
    },
    onWheel: cancelGlide,
    onUrlNavigation: handleUrlNavigation,
    onHashChange: (rawHash) => applyRawHash(rawHash, 'url-hash'),
    onTabHandoffHash: (rawHash) => applyRawHash(rawHash, 'handoff'),
    onBackShortcut() {
      if (isUserBusy() || deps.getState().session.backStack.length === 0) return false;
      handle.restoreBack();
      return true;
    },
    onTourStepShortcut(delta) {
      if (isUserBusy()) return false;
      const beacon = deps.getState().session.activeBeacon;
      if (!beacon || beacon.stops.length <= 1) return false;
      handle.stepTour(delta);
      return true;
    },
  });

  return handle;
}
