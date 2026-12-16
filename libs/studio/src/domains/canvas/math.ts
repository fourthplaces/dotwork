// Pure Layer 1 geometry & camera framing math for `canvas.machine` (`kernels: [canvasKernel]`).
// Zero Proxy / CoW, zero I/O, zero cross-domain imports (Walls 6 & 7).

import {
  centerTransformZoom,
  DEFAULT_TRANSFORM,
  type BoardFrame,
  type Box,
  type Size,
  type Transform,
} from '@dotwork/stage-protocol';
import { memoize } from '../../app/memo.ts';
import { computeSmartFraming } from '../../session/smartFraming.ts';

export const CANVAS_MIN_ZOOM = 0.05;
export const CANVAS_MAX_ZOOM = 256;
const ZOOM_EXP_SENSITIVITY = 0.01;
const ZOOM_STEP = 1.25;
const FRAME_HEADER_STRIP_HEIGHT = 24;
const DEFAULT_SIDEBAR_WIDTH = 280;
const HUD_RAIL_MARGIN = 24;

export const clampCanvasZoom = (z: number): number =>
  Math.min(CANVAS_MAX_ZOOM, Math.max(CANVAS_MIN_ZOOM, Number.isFinite(z) ? z : 1));

export interface CanvasClampContext {
  readonly contentBounds: Box | null;
  readonly leftPanelOpen: boolean;
  readonly rightPanelOpen: boolean;
  readonly leftPanelWidth: number;
  readonly rightPanelWidth: number;
}

export function computeViewportInsets(
  w: number,
  h: number,
  leftOpen: boolean,
  rightOpen: boolean,
  leftWidth = DEFAULT_SIDEBAR_WIDTH,
  rightWidth = DEFAULT_SIDEBAR_WIDTH,
): { visibleW: number; visibleH: number; centerX: number; centerY: number } {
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

export function computeFitBoxTransform(
  size: Size,
  currentTransform: Transform,
  box: Box,
  opts: {
    readonly leftOpen: boolean;
    readonly rightOpen: boolean;
    readonly leftWidth: number;
    readonly rightWidth: number;
    readonly preserveLowerZoom?: boolean;
    readonly fillRatio?: { readonly x: number; readonly y: number };
  },
): Transform {
  const w = Math.max(240, size.width || 1000);
  const h = Math.max(200, size.height || 700);
  const { visibleW, visibleH, centerX: visibleCenterX, centerY: visibleCenterY } =
    computeViewportInsets(
      w,
      h,
      opts.leftOpen,
      opts.rightOpen,
      opts.leftWidth || DEFAULT_SIDEBAR_WIDTH,
      opts.rightWidth || DEFAULT_SIDEBAR_WIDTH,
    );
  const rx = opts.fillRatio?.x ?? 0.9;
  const ry = opts.fillRatio?.y ?? 0.88;
  const fitZ = Math.min(
    1,
    box.width > 0 ? (visibleW * rx) / box.width : 1,
    box.height > 0 ? (visibleH * ry) / box.height : 1,
  );
  const targetZ = opts.preserveLowerZoom ? Math.min(currentTransform.z || 1, fitZ) : fitZ;
  const z = clampCanvasZoom(Number(targetZ.toFixed(3)));
  const centerX = box.x + box.width / 2;
  const centerY = box.y + box.height / 2;
  return {
    x: Math.round(visibleCenterX - centerX * z),
    y: Math.round(visibleCenterY - centerY * z),
    z,
  };
}

/** WeakMap-memoized union bounding box of all top-level artboard frames (`frame:N`), including 24px title strips. */
export const computeAllFramesUnionBox = memoize((rects: Record<string, Box>): Box | null => {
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
export const computeAllRectsUnionBox = memoize((rects: Record<string, Box>): Box | null => {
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

export function computeContentBounds(
  rects: Record<string, Box>,
  frames: ReadonlyArray<BoardFrame>,
  size: Size,
  usesPixelStageRects: boolean,
): Box | null {
  const htmlUnion = usesPixelStageRects
    ? (computeAllFramesUnionBox(rects) ?? computeAllRectsUnionBox(rects))
    : null;
  let minX = htmlUnion ? htmlUnion.x : Number.POSITIVE_INFINITY;
  let minY = htmlUnion ? htmlUnion.y : Number.POSITIVE_INFINITY;
  let maxX = htmlUnion ? htmlUnion.x + htmlUnion.width : Number.NEGATIVE_INFINITY;
  let maxY = htmlUnion ? htmlUnion.y + htmlUnion.height : Number.NEGATIVE_INFINITY;

  for (const f of frames) {
    if (f.width <= 0 || f.height <= 0) continue;
    minX = Math.min(minX, f.x);
    minY = Math.min(minY, f.y);
    maxX = Math.max(maxX, f.x + f.width);
    maxY = Math.max(maxY, f.y + f.height);
  }

  if (Number.isFinite(minX) && maxX > minX && maxY > minY) {
    return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
  }
  if (size.width > 0 && size.height > 0) {
    return { x: 0, y: 0, width: size.width, height: size.height };
  }
  return null;
}

export function clampTransform(
  size: Size,
  tf: Transform,
  ctx: CanvasClampContext | null,
): Transform {
  const z = clampCanvasZoom(tf.z);
  const w = size.width;
  const h = size.height;
  if (w <= 0 || h <= 0 || !ctx) return { x: tf.x, y: tf.y, z };

  const content = ctx.contentBounds ?? { x: 0, y: 0, width: w, height: h };
  const leftInset = ctx.leftPanelOpen && w > 720 ? (ctx.leftPanelWidth || DEFAULT_SIDEBAR_WIDTH) : 0;
  const rightInset =
    ctx.rightPanelOpen && w > 720 ? (ctx.rightPanelWidth || DEFAULT_SIDEBAR_WIDTH) : 0;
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

export function panOrZoomTransform(
  cur: Transform,
  size: Size,
  ev: {
    readonly dx: number;
    readonly dy: number;
    readonly mouseX: number;
    readonly mouseY: number;
    readonly zoomFactor: number | null;
    readonly zoomGesture: boolean;
  },
  clampCtx: CanvasClampContext | null,
): Transform {
  let raw: Transform;
  if (typeof ev.zoomFactor === 'number' && Number.isFinite(ev.zoomFactor) && ev.zoomFactor > 0) {
    const nextZoom = clampCanvasZoom(cur.z * ev.zoomFactor);
    raw = centerTransformZoom(cur, size, nextZoom, { x: ev.mouseX, y: ev.mouseY });
  } else if (ev.zoomGesture) {
    const clampedDy = Math.max(-80, Math.min(80, ev.dy));
    const nextZoom = clampCanvasZoom(cur.z * Math.exp(-clampedDy * ZOOM_EXP_SENSITIVITY));
    raw = centerTransformZoom(cur, size, nextZoom, { x: ev.mouseX, y: ev.mouseY });
  } else {
    raw = {
      x: cur.x - ev.dx,
      y: cur.y - ev.dy,
      z: cur.z,
    };
  }
  return clampTransform(size, raw, clampCtx);
}

export function stepZoomTransform(
  cur: Transform,
  size: Size,
  direction: 'in' | 'out',
  centerX: number | null,
  centerY: number | null,
  clampCtx: CanvasClampContext | null,
): Transform {
  const curZ = cur.z || 1;
  const step =
    direction === 'in'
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
  const factor = direction === 'in' ? step : 1 / step;
  const nextZoom = clampCanvasZoom(+(curZ * factor).toFixed(3));
  const raw =
    centerX !== null && centerY !== null
      ? centerTransformZoom(cur, size, nextZoom, { x: centerX, y: centerY })
      : centerTransformZoom(cur, size, nextZoom);
  return clampTransform(size, raw, clampCtx);
}

export function computeTargetFocusTransform(
  size: Size,
  currentTransform: Transform,
  box: Box,
  panels: {
    readonly leftOpen: boolean;
    readonly rightOpen: boolean;
    readonly leftWidth: number;
    readonly rightWidth: number;
  },
): Transform | null {
  const framing = computeSmartFraming({
    box,
    viewportSize: size,
    currentTransform,
    panels: {
      leftOpen: panels.leftOpen,
      rightOpen: panels.rightOpen,
      leftWidth: panels.leftWidth,
      rightWidth: panels.rightWidth,
    },
  });
  return framing.shouldMove ? framing.targetTransform : null;
}

export const defaultCanvasTransform: Transform = DEFAULT_TRANSFORM;
