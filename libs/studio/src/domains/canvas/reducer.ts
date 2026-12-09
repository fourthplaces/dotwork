import type { Recipe } from '@fourthplaces/machine';
import { centerTransformZoom, DEFAULT_TRANSFORM, type Box } from '@dotwork/stage-protocol';
import {
  isDomSurfaceProject,
  resolvePeerSelectionBoxes,
  resolveTargetSelectionBox,
} from '../../session/peerSelection.ts';
import { computeSmartFraming } from '../../session/smartFraming.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

const MIN_ZOOM = 0.05;
const MAX_ZOOM = 6;
const ZOOM_EXP_SENSITIVITY = 0.01;
const ZOOM_STEP = 1.25;
const FRAME_HEADER_STRIP_HEIGHT = 24;
const DEFAULT_SIDEBAR_WIDTH = 280;
const HUD_RAIL_MARGIN = 24;

const clampZoom = (z: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));

function computeViewportInsets(
  w: number,
  h: number,
  leftOpen: boolean,
  rightOpen: boolean,
  leftWidth = DEFAULT_SIDEBAR_WIDTH,
  rightWidth = DEFAULT_SIDEBAR_WIDTH,
): { visibleW: number; visibleH: number; centerX: number; centerY: number } {
  // Frame into the unobstructed glass viewport between floating sidebars & below top toolbar.
  const leftInset = leftOpen && w > 720 ? leftWidth + HUD_RAIL_MARGIN : HUD_RAIL_MARGIN;
  const rightInset = rightOpen && w > 720 ? rightWidth + HUD_RAIL_MARGIN : HUD_RAIL_MARGIN;
  const topInset = h > 360 ? 64 : 24;
  const bottomInset = 28;
  const visibleW = Math.max(220, w - leftInset - rightInset);
  const visibleH = Math.max(160, h - topInset - bottomInset);
  return {
    visibleW,
    visibleH,
    centerX: leftInset + visibleW / 2,
    centerY: topInset + visibleH / 2,
  };
}

function fitBoxIntoCanvas(
  cv: DotworkState['canvas'],
  box: Box,
  leftOpen = true,
  rightOpen = true,
  preserveLowerZoom = false,
  leftWidth = DEFAULT_SIDEBAR_WIDTH,
  rightWidth = DEFAULT_SIDEBAR_WIDTH,
): void {
  const w = Math.max(240, cv.size.width || 1000);
  const h = Math.max(200, cv.size.height || 700);
  const { visibleW, visibleH, centerX: visibleCenterX, centerY: visibleCenterY } =
    computeViewportInsets(w, h, leftOpen, rightOpen, leftWidth, rightWidth);
  const fitZ = Math.min(
    1,
    box.width > 0 ? (visibleW * 0.9) / box.width : 1,
    box.height > 0 ? (visibleH * 0.88) / box.height : 1,
  );
  const targetZ = preserveLowerZoom ? Math.min(cv.transform.z || 1, fitZ) : fitZ;
  const z = clampZoom(Number(targetZ.toFixed(3)));
  const centerX = box.x + box.width / 2;
  const centerY = box.y + box.height / 2;
  cv.transform = {
    x: Math.round(visibleCenterX - centerX * z),
    y: Math.round(visibleCenterY - centerY * z),
    z,
  };
}

function frameBoxIntoCanvas(
  cv: DotworkState['canvas'],
  box: Box,
  leftOpen = true,
  rightOpen = true,
  leftWidth = DEFAULT_SIDEBAR_WIDTH,
  rightWidth = DEFAULT_SIDEBAR_WIDTH,
): void {
  fitBoxIntoCanvas(cv, box, leftOpen, rightOpen, true, leftWidth, rightWidth);
}

/** Union bounding box of all top-level artboard frames (`frame:N`), including their 24px title strips. */
function computeAllFramesUnionBox(rects: Record<string, Box>): Box | null {
  const frameBoxes = Object.entries(rects)
    .filter(([k, b]) => /^frame:\d+$/.test(k) && b.width > 0 && b.height > 0)
    .map(([, b]) => b);
  if (frameBoxes.length === 0) return null;

  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  for (const b of frameBoxes) {
    minX = Math.min(minX, b.x);
    minY = Math.min(minY, b.y - FRAME_HEADER_STRIP_HEIGHT);
    maxX = Math.max(maxX, b.x + b.width);
    maxY = Math.max(maxY, b.y + b.height);
  }
  if (!Number.isFinite(minX) || maxX <= minX || maxY <= minY) return null;
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

/** Fulfill `cv.pendingFit` if artboard/target rects are available. Returns true when applied. */
function tryApplyPendingFit(
  draft: DotworkState,
  rects: Record<string, Box>,
  clearWhenApplied: boolean,
): boolean {
  const cv = draft.canvas;
  if (!cv.pendingFit) return false;
  if (cv.size.width <= 0 || cv.size.height <= 0) return false;
  if (draft.session.followingPeerId) {
    cv.pendingFit = null;
    return false;
  }
  const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
  if (proj && !isDomSurfaceProject(proj)) {
    return false;
  }

  let targetBox: Box | null = null;
  let preserveLowerZoom = false;
  if (cv.pendingFit.kind === 'target') {
    const direct = rects[cv.pendingFit.targetId];
    if (direct && direct.width > 0 && direct.height > 0) {
      targetBox = direct;
      preserveLowerZoom = !cv.pendingFit.fitZoom;
    } else {
      // Fallback to all frames if the requested target isn't in this file
      targetBox = computeAllFramesUnionBox(rects);
    }
  } else {
    targetBox = computeAllFramesUnionBox(rects);
  }

  if (!targetBox) return false;
  fitBoxIntoCanvas(
    cv,
    targetBox,
    draft.workspace.leftPanelOpen,
    draft.workspace.rightPanelOpen,
    preserveLowerZoom,
    draft.workspace.leftPanelWidth,
    draft.workspace.rightPanelWidth,
  );
  if (clearWhenApplied) {
    cv.pendingFit = null;
  }
  return true;
}

function frameFollowedPeer(
  draft: DotworkState,
  collaborators: DotworkState['session']['collaborators'],
  rects: DotworkState['stage']['rects'],
  pcInterface: DotworkState['stage']['pcInterface'],
  followId: string | null,
): void {
  if (!followId) return;
  const peer = collaborators.find((p) => p.id === followId);
  if (!peer) return;
  const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
  const resolved = resolvePeerSelectionBoxes({
    collaborators,
    rects,
    pcInterface,
    entities: draft.stage.entities,
    isSurfaceEngine: isDomSurfaceProject(proj),
    stageSize: draft.canvas.size,
  }).find((p) => p.peerId === followId);
  if (resolved) {
    const framing = computeSmartFraming({
      box: resolved.box,
      viewportSize: draft.canvas.size,
      currentTransform: draft.canvas.transform,
      panels: {
        leftOpen: draft.workspace.leftPanelOpen,
        rightOpen: draft.workspace.rightPanelOpen,
        leftWidth: draft.workspace.leftPanelWidth,
        rightWidth: draft.workspace.rightPanelWidth,
      },
    });
    if (framing.shouldMove) {
      draft.canvas.transform = framing.targetTransform;
    }
    return;
  }
  // When following a collaborator who is panning/zooming without a selection box on this page,
  // mirror their live viewport center + zoom into our canvas transform.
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
    const myW = Math.max(240, draft.canvas.size.width || 1000);
    const myH = Math.max(200, draft.canvas.size.height || 700);
    const z = clampZoom(vp.zoom);
    draft.canvas.transform = {
      x: Math.round(myW / 2 - worldCenterX * z),
      y: Math.round(myH / 2 - worldCenterY * z),
      z,
    };
  }
}

export const canvasReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const cv = draft.canvas;
  switch (event.type) {
    case 'ui/canvasResized': {
      cv.size = event.size;
      const hasValidSize = event.size.width > 0 && event.size.height > 0;
      if (hasValidSize) {
        cv.hasMeasuredSize = true;
      }
      // If a file loaded before the viewport was measured, re-fit once to the real screen dimensions.
      if (hasValidSize && cv.pendingFit) {
        tryApplyPendingFit(draft, draft.stage.rects, true);
      }
      return;
    }
    case 'ui/projectOpened': {
      cv.transform = { ...DEFAULT_TRANSFORM };
      cv.pendingFit = { kind: 'all' };
      cv.placingComment = false;
      cv.frames = [];
      cv.activeFrameId = null;
      return;
    }
    case 'ui/canvasAutoFitRequested': {
      cv.pendingFit = event.target ?? { kind: 'all' };
      return;
    }
    case 'ui/homePressed': {
      cv.pendingFit = null;
      cv.frames = [];
      cv.activeFrameId = null;
      return;
    }
    case 'stage/boardSynced': {
      const prevById = new Map(cv.frames.map((f) => [f.id, f]));
      cv.frames = event.canvases.map((c) => {
        const prev = prevById.get(c.id);
        return {
          id: c.id,
          title: c.title,
          x: prev ? prev.x : Math.round(c.x),
          y: prev ? prev.y : Math.round(c.y),
          width: Math.round(c.width),
          height: Math.round(c.height),
          variantId: c.variantId ?? prev?.variantId ?? null,
        };
      });
      cv.activeFrameId = event.activeCanvasId || cv.frames[0]?.id || null;
      return;
    }
    case 'ui/canvasSelected': {
      if (cv.frames.some((f) => f.id === event.canvasId)) {
        cv.activeFrameId = event.canvasId;
      }
      return;
    }
    case 'ui/canvasMoved': {
      const target = cv.frames.find((f) => f.id === event.canvasId);
      if (target) {
        target.x = Math.round(event.x);
        target.y = Math.round(event.y);
      }
      return;
    }
    case 'ui/canvasPanned': {
      cv.pendingFit = null;
      if (
        typeof event.zoomFactor === 'number' &&
        Number.isFinite(event.zoomFactor) &&
        event.zoomFactor > 0
      ) {
        const nextZoom = clampZoom(cv.transform.z * event.zoomFactor);
        cv.transform = centerTransformZoom(cv.transform, cv.size, nextZoom, event.mousePosition);
      } else if (event.metaKey || event.ctrlKey) {
        const clampedDy = Math.max(-80, Math.min(80, event.delta.y));
        const nextZoom = clampZoom(cv.transform.z * Math.exp(-clampedDy * ZOOM_EXP_SENSITIVITY));
        cv.transform = centerTransformZoom(cv.transform, cv.size, nextZoom, event.mousePosition);
      } else {
        cv.transform = {
          ...cv.transform,
          x: cv.transform.x - event.delta.x,
          y: cv.transform.y - event.delta.y,
        };
      }
      return;
    }
    case 'ui/canvasZoomStepped': {
      cv.pendingFit = null;
      const factor = event.direction === 'in' ? ZOOM_STEP : 1 / ZOOM_STEP;
      const nextZoom = clampZoom(+(cv.transform.z * factor).toFixed(3));
      cv.transform = centerTransformZoom(cv.transform, cv.size, nextZoom);
      return;
    }
    case 'ui/canvasZoomReset': {
      cv.pendingFit = null;
      const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
      const allFramesBox =
        proj && isDomSurfaceProject(proj) ? computeAllFramesUnionBox(draft.stage.rects) : null;
      if (allFramesBox) {
        fitBoxIntoCanvas(
          cv,
          allFramesBox,
          draft.workspace.leftPanelOpen,
          draft.workspace.rightPanelOpen,
          false,
          draft.workspace.leftPanelWidth,
          draft.workspace.rightPanelWidth,
        );
      } else {
        cv.transform = { ...DEFAULT_TRANSFORM };
      }
      return;
    }
    case 'ui/canvasCenterBox': {
      cv.pendingFit = null;
      const box = event.box;
      if (event.fitZoom) {
        fitBoxIntoCanvas(
          cv,
          box,
          draft.workspace.leftPanelOpen,
          draft.workspace.rightPanelOpen,
          false,
          draft.workspace.leftPanelWidth,
          draft.workspace.rightPanelWidth,
        );
      } else {
        frameBoxIntoCanvas(
          cv,
          box,
          draft.workspace.leftPanelOpen,
          draft.workspace.rightPanelOpen,
          draft.workspace.leftPanelWidth,
          draft.workspace.rightPanelWidth,
        );
      }
      return;
    }
    case 'session/followPeerToggled': {
      cv.pendingFit = null;
      const nextFollowId =
        event.peerId === null || draft.session.followingPeerId === event.peerId
          ? null
          : event.peerId;
      frameFollowedPeer(
        draft,
        draft.session.collaborators,
        draft.stage.rects,
        draft.stage.pcInterface,
        nextFollowId,
      );
      return;
    }
    case 'session/collaboratorsUpdated': {
      frameFollowedPeer(
        draft,
        event.collaborators,
        draft.stage.rects,
        draft.stage.pcInterface,
        draft.session.followingPeerId,
      );
      return;
    }
    case 'stage/rectsCaptured': {
      if (cv.pendingFit) {
        // Fit immediately on the first valid rects; if viewport hasn't reported its measured size
        // yet, keep `pendingFit` armed so the first `ui/canvasResized` snaps to exact screen dims.
        tryApplyPendingFit(draft, event.rects, cv.hasMeasuredSize);
      }
      frameFollowedPeer(
        draft,
        draft.session.collaborators,
        event.rects,
        draft.stage.pcInterface,
        draft.session.followingPeerId,
      );
      return;
    }
    case 'stage/pcInterfaceSynced': {
      frameFollowedPeer(
        draft,
        draft.session.collaborators,
        draft.stage.rects,
        event.pcInterface,
        draft.session.followingPeerId,
      );
      return;
    }
    case 'ui/commentModeToggled': {
      cv.placingComment = !cv.placingComment;
      return;
    }
    case 'ui/doodleModeChanged': {
      if (event.mode !== 'off') {
        cv.placingComment = false;
      }
      return;
    }
    case 'canvas/transformSet': {
      cv.transform = {
        x: Math.round(event.transform.x),
        y: Math.round(event.transform.y),
        z: clampZoom(event.transform.z),
      };
      return;
    }
    case 'canvas/targetFocused': {
      const proj = draft.workspace.projects.find((p) => p.id === draft.workspace.openProjectId);
      const resolved = resolveTargetSelectionBox({
        rawTarget: event.targetId,
        rects: draft.stage.rects,
        instanceRects: draft.stage.instanceRects,
        instanceIndex: event.instanceIndex,
        pcInterface: draft.stage.pcInterface,
        entities: draft.stage.entities,
        isSurfaceEngine: isDomSurfaceProject(proj),
        stageSize: draft.canvas.size,
      });
      if (resolved) {
        const framing = computeSmartFraming({
          box: resolved.box,
          viewportSize: draft.canvas.size,
          currentTransform: draft.canvas.transform,
          panels: {
            leftOpen: draft.workspace.leftPanelOpen,
            rightOpen: draft.workspace.rightPanelOpen,
            leftWidth: draft.workspace.leftPanelWidth,
            rightWidth: draft.workspace.rightPanelWidth,
          },
        });
        if (framing.shouldMove) {
          draft.canvas.transform = framing.targetTransform;
        }
      }
      return;
    }
    case 'ui/canvasClicked': {
      if (cv.placingComment || event.altKey) {
        cv.placingComment = false;
      }
      return;
    }
    case 'ui/escapePressed': {
      if (draft.modals.doodle || draft.modals.newProject) return;
      if (cv.placingComment) {
        cv.placingComment = false;
      }
      return;
    }
  }
};
