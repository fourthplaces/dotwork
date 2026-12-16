import type { Stamped } from '../../app/machineTypes.ts';
import { centerTransformZoom, DEFAULT_TRANSFORM, type Box } from '@dotwork/stage-protocol';
import {
  isDomSurfaceProject,
  resolveTargetSelectionBox,
} from '../../session/peerSelection.ts';
import { computeSmartFraming } from '../../session/smartFraming.ts';
import { memoize } from '../../app/memo.ts';
import {
  buildEscapeContext,
  decideEscapeCore,
  type EscapeDecision,
} from '../../app/designerCore.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';

const MIN_ZOOM = 0.05;
const MAX_ZOOM = 256;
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
  fillRatio?: { x: number; y: number },
): void {
  const w = Math.max(240, cv.size.width || 1000);
  const h = Math.max(200, cv.size.height || 700);
  const { visibleW, visibleH, centerX: visibleCenterX, centerY: visibleCenterY } =
    computeViewportInsets(w, h, leftOpen, rightOpen, leftWidth, rightWidth);
  const rx = fillRatio?.x ?? 0.9;
  const ry = fillRatio?.y ?? 0.88;
  const fitZ = Math.min(
    1,
    box.width > 0 ? (visibleW * rx) / box.width : 1,
    box.height > 0 ? (visibleH * ry) / box.height : 1,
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

/** WeakMap-memoized union bounding box of all top-level artboard frames (`frame:N`), including their 24px title strips. */
const computeAllFramesUnionBox = memoize((rects: Record<string, Box>): Box | null => {
  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  let found = false;
  for (const k of Object.keys(rects)) {
    if (!/^frame:\d+$/.test(k)) continue;
    const b = rects[k];
    if (!b || b.width <= 0 || b.height <= 0) continue;
    found = true;
    minX = Math.min(minX, b.x);
    minY = Math.min(minY, b.y - FRAME_HEADER_STRIP_HEIGHT);
    maxX = Math.max(maxX, b.x + b.width);
    maxY = Math.max(maxY, b.y + b.height);
  }
  if (!found || !Number.isFinite(minX) || maxX <= minX || maxY <= minY) return null;
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
});

/** Fallback WeakMap-memoized union of all pixel rects when no explicit `frame:N` keys exist. */
const computeAllRectsUnionBox = memoize((rects: Record<string, Box>): Box | null => {
  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  let found = false;
  for (const k of Object.keys(rects)) {
    const b = rects[k];
    if (!b || b.width <= 0 || b.height <= 0) continue;
    found = true;
    minX = Math.min(minX, b.x);
    minY = Math.min(minY, b.y);
    maxX = Math.max(maxX, b.x + b.width);
    maxY = Math.max(maxY, b.y + b.height);
  }
  if (!found || !Number.isFinite(minX) || maxX <= minX || maxY <= minY) return null;
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
});

/**
 * Dynamic world-space bounding box covering all live artboards/screens on the canvas.
 * Expands automatically as new screens or boards are added so pan clamping scales with content.
 * Reads `prev.stage.rects` (plain unwrapped state) through WeakMap memoization so 120Hz
 * zoom/pan ticks allocate ZERO Immer Proxies.
 */
export function computeCanvasContentBounds(
  draft: DotworkState,
  prev: DotworkState = draft,
): Box | null {
  const proj = prev.workspace.projects.find((p) => p.id === prev.workspace.openProjectId);
  const usesPixelStageRects = !proj || isDomSurfaceProject(proj);

  const plainRects = prev.stage.rects;
  const htmlUnion = usesPixelStageRects
    ? (computeAllFramesUnionBox(plainRects) ?? computeAllRectsUnionBox(plainRects))
    : null;
  let minX = htmlUnion ? htmlUnion.x : Number.POSITIVE_INFINITY;
  let minY = htmlUnion ? htmlUnion.y : Number.POSITIVE_INFINITY;
  let maxX = htmlUnion ? htmlUnion.x + htmlUnion.width : Number.NEGATIVE_INFINITY;
  let maxY = htmlUnion ? htmlUnion.y + htmlUnion.height : Number.NEGATIVE_INFINITY;

  for (const f of prev.canvas.frames) {
    if (f.width <= 0 || f.height <= 0) continue;
    minX = Math.min(minX, f.x);
    minY = Math.min(minY, f.y);
    maxX = Math.max(maxX, f.x + f.width);
    maxY = Math.max(maxY, f.y + f.height);
  }

  if (Number.isFinite(minX) && maxX > minX && maxY > minY) {
    return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
  }
  const { width, height } = draft.canvas.size;
  if (width > 0 && height > 0) {
    return { x: 0, y: 0, width, height };
  }
  return null;
}

/**
 * Clamp camera pan so at least a comfortable margin of the canvas content always stays
 * inside the visible viewport — preventing the user from ever getting lost in empty space.
 */
export function clampTransformToContent(
  draft: DotworkState,
  tf: { x: number; y: number; z: number },
  prev: DotworkState = draft,
): { x: number; y: number; z: number } {
  const z = clampZoom(tf.z);
  const w = draft.canvas.size.width;
  const h = draft.canvas.size.height;
  if (w <= 0 || h <= 0) return { x: tf.x, y: tf.y, z };

  const content = computeCanvasContentBounds(draft, prev);
  if (!content) return { x: tf.x, y: tf.y, z };

  const leftInset =
    draft.workspace.leftPanelOpen && w > 720
      ? (draft.workspace.leftPanelWidth || DEFAULT_SIDEBAR_WIDTH)
      : 0;
  const rightInset =
    draft.workspace.rightPanelOpen && w > 720
      ? (draft.workspace.rightPanelWidth || DEFAULT_SIDEBAR_WIDTH)
      : 0;
  const visLeft = leftInset;
  const visRight = Math.max(visLeft + 160, w - rightInset);
  const visW = visRight - visLeft;
  const visTop = h > 360 ? 48 : 16;
  const visBottom = Math.max(visTop + 120, h - (h > 360 ? 48 : 16));
  const visH = visBottom - visTop;

  const contentScreenW = content.width * z;
  const contentScreenH = content.height * z;
  const keepX = Math.min(120, visW * 0.25, Math.max(36, contentScreenW * 0.35));
  const keepY = Math.min(120, visH * 0.25, Math.max(36, contentScreenH * 0.35));

  const rawMinX = visLeft + keepX - (content.x + content.width) * z;
  const rawMaxX = visRight - keepX - content.x * z;
  const rawMinY = visTop + keepY - (content.y + content.height) * z;
  const rawMaxY = visBottom - keepY - content.y * z;

  const minX = Math.min(rawMinX, rawMaxX);
  const maxX = Math.max(rawMinX, rawMaxX);
  const minY = Math.min(rawMinY, rawMaxY);
  const maxY = Math.max(rawMinY, rawMaxY);

  return {
    x: Math.min(maxX, Math.max(minX, tf.x)),
    y: Math.min(maxY, Math.max(minY, tf.y)),
    z,
  };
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

export const canvasReducer = (
  draft: DotworkState,
  event: Stamped<DotworkEvent>,
  prev: DotworkState = draft,
  escapeDecision?: EscapeDecision,
): void => {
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
        tryApplyPendingFit(draft, prev.stage.rects, true);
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
      cv.placingComment = false;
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
        cv.transform = clampTransformToContent(
          draft,
          centerTransformZoom(cv.transform, cv.size, nextZoom, event.mousePosition),
          prev,
        );
      } else if (event.metaKey || event.ctrlKey) {
        const clampedDy = Math.max(-80, Math.min(80, event.delta.y));
        const nextZoom = clampZoom(cv.transform.z * Math.exp(-clampedDy * ZOOM_EXP_SENSITIVITY));
        cv.transform = clampTransformToContent(
          draft,
          centerTransformZoom(cv.transform, cv.size, nextZoom, event.mousePosition),
          prev,
        );
      } else {
        cv.transform = clampTransformToContent(
          draft,
          {
            ...cv.transform,
            x: cv.transform.x - event.delta.x,
            y: cv.transform.y - event.delta.y,
          },
          prev,
        );
      }
      return;
    }
    case 'ui/canvasZoomStepped': {
      cv.pendingFit = null;
      const curZ = cv.transform.z || 1;
      const step =
        event.direction === 'in'
          ? curZ >= 8
            ? 2
            : curZ >= 2
              ? 1.5
              : ZOOM_STEP
          : curZ > 8
            ? 2
            : curZ > 2
              ? 1.5
              : ZOOM_STEP;
      const factor = event.direction === 'in' ? step : 1 / step;
      const nextZoom = clampZoom(+(curZ * factor).toFixed(3));
      cv.transform = clampTransformToContent(
        draft,
        centerTransformZoom(cv.transform, cv.size, nextZoom),
        prev,
      );
      return;
    }
    case 'ui/canvasZoomReset': {
      cv.pendingFit = null;
      const proj = prev.workspace.projects.find((p) => p.id === prev.workspace.openProjectId);
      const allFramesBox =
        proj && isDomSurfaceProject(proj) ? computeAllFramesUnionBox(prev.stage.rects) : null;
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
    case 'session/followPeerToggled':
    case 'session/followResumed': {
      // Smooth 60fps camera glide is owned by `attentionController.syncFollowedPeerCamera()`.
      cv.pendingFit = null;
      return;
    }
    case 'stage/rectsCaptured': {
      if (cv.pendingFit) {
        // Fit immediately on the first valid rects; if viewport hasn't reported its measured size
        // yet, keep `pendingFit` armed so the first `ui/canvasResized` snaps to exact screen dims.
        tryApplyPendingFit(draft, event.rects, cv.hasMeasuredSize);
      }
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
    case 'ui/previewToggled': {
      cv.placingComment = false;
      return;
    }
    case 'canvas/transformSet': {
      const clamped = clampTransformToContent(draft, event.transform, prev);
      cv.transform = {
        x: Math.round(clamped.x),
        y: Math.round(clamped.y),
        z: clamped.z,
      };
      return;
    }
    case 'canvas/targetFocused': {
      const proj = prev.workspace.projects.find((p) => p.id === prev.workspace.openProjectId);
      const resolved = resolveTargetSelectionBox({
        rawTarget: event.targetId,
        rects: prev.stage.rects,
        instanceRects: prev.stage.instanceRects,
        instanceIndex: event.instanceIndex,
        pcInterface: prev.stage.pcInterface,
        entities: prev.stage.entities,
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
    case 'ui/escapePressed': {
      const decision =
        escapeDecision ?? decideEscapeCore(buildEscapeContext(prev));
      if (decision.kind === 'exitCommentPlacement' && cv.placingComment) {
        cv.placingComment = false;
      }
      return;
    }
  }
};
