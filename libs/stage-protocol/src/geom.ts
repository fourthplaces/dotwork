// Paperclip-style pure geometry primitives for stage bounds, viewport transforms, and hit-testing.
// Zero DOM, zero React, zero WebGL.

export type Point = {
  x: number;
  y: number;
};

export type Size = {
  width: number;
  height: number;
};

export type Box = {
  x: number;
  y: number;
  width: number;
  height: number;
};

export type Transform = {
  x: number;
  y: number;
  z: number;
};

export const DEFAULT_TRANSFORM: Transform = { x: 0, y: 0, z: 1 };

export const boxIntersectsPoint = (box: Box, point: Point): boolean =>
  box.x <= point.x &&
  box.y <= point.y &&
  box.x + box.width >= point.x &&
  box.y + box.height >= point.y;

export const boxArea = (box: Box): number => Math.max(0, box.width) * Math.max(0, box.height);

export const boxCenter = (box: Box): Point => ({
  x: box.x + box.width / 2,
  y: box.y + box.height / 2,
});

export const getScaledPoint = (
  point: Point,
  transform: Transform,
  scroll: Point = { x: 0, y: 0 },
): Point => ({
  x: (point.x - transform.x) / transform.z + scroll.x,
  y: (point.y - transform.y) / transform.z + scroll.y,
});

export const getScaledBox = (box: Box, transform: Transform): Box => ({
  x: box.x * transform.z + transform.x,
  y: box.y * transform.z + transform.y,
  width: box.width * transform.z,
  height: box.height * transform.z,
});

export const normalizedBoxToStage = (norm: Box, stageSize: Size): Box => ({
  x: norm.x * stageSize.width,
  y: norm.y * stageSize.height,
  width: norm.width * stageSize.width,
  height: norm.height * stageSize.height,
});

export const stageBoxToNormalized = (box: Box, stageSize: Size): Box => {
  const w = Math.max(1, stageSize.width);
  const h = Math.max(1, stageSize.height);
  return {
    x: box.x / w,
    y: box.y / h,
    width: box.width / w,
    height: box.height / h,
  };
};

export type RectSpace = 'world-px' | 'normalized';

/**
 * Project an engine-reported box into stage world CSS pixels using its declared `rectSpace`.
 * - `'world-px'`: already in world CSS px (e.g. HTML/CSS frames & elements).
 * - `'normalized'`: `[0..1]` fraction of `surfaceSize` (e.g. proportional Brushwork/Skin entities).
 */
export const projectSurfaceBox = (box: Box, rectSpace: RectSpace, surfaceSize: Size): Box =>
  rectSpace === 'normalized' ? normalizedBoxToStage(box, surfaceSize) : box;

/**
 * Canonical coordinate-space truth predicate for Studio selectors and overlays.
 * Replaces ad-hoc `isDomSurfaceProject` heuristics: an engine reports `'world-px'` boxes
 * when it explicitly declares `rectSpace: 'world-px'`, or defaults to `'world-px'` for
 * DOM surfaces that omit `rectSpace`.
 */
export const isWorldPxRectSpace = (
  caps?: { rectSpace?: RectSpace; surfaceKind?: string } | null,
): boolean => caps?.rectSpace === 'world-px' || (caps?.rectSpace == null && caps?.surfaceKind === 'dom');

/**
 * Validate and clip `box` against `viewport`, returning `null` if non-finite, zero-area,
 * or completely outside `viewport`.
 */
export const clipBoxToViewport = (box: Box, viewport?: Box | null): Box | null => {
  if (
    !box ||
    !Number.isFinite(box.x) ||
    !Number.isFinite(box.y) ||
    !Number.isFinite(box.width) ||
    !Number.isFinite(box.height) ||
    box.width <= 0 ||
    box.height <= 0
  ) {
    return null;
  }
  if (!viewport) return box;
  const x0 = Math.max(box.x, viewport.x);
  const y0 = Math.max(box.y, viewport.y);
  const x1 = Math.min(box.x + box.width, viewport.x + viewport.width);
  const y1 = Math.min(box.y + box.height, viewport.y + viewport.height);
  if (x1 <= x0 || y1 <= y0) return null;
  return {
    x: Math.round(x0 * 100) / 100,
    y: Math.round(y0 * 100) / 100,
    width: Math.round((x1 - x0) * 100) / 100,
    height: Math.round((y1 - y0) * 100) / 100,
  };
};

export const roundBox = (box: Box): Box => ({
  x: Math.round(box.x),
  y: Math.round(box.y),
  width: Math.round(box.width),
  height: Math.round(box.height),
});

export const mergeBoxes = (boxes: Box[]): Box => {
  if (boxes.length === 0) return { x: 0, y: 0, width: 0, height: 0 };
  if (boxes.length === 1) return boxes[0];
  let left = boxes[0].x;
  let top = boxes[0].y;
  let right = boxes[0].x + boxes[0].width;
  let bottom = boxes[0].y + boxes[0].height;
  for (let i = 1; i < boxes.length; i++) {
    const b = boxes[i];
    left = Math.min(left, b.x);
    top = Math.min(top, b.y);
    right = Math.max(right, b.x + b.width);
    bottom = Math.max(bottom, b.y + b.height);
  }
  return { x: left, y: top, width: right - left, height: bottom - top };
};

export const centerTransformZoom = (
  translate: Transform,
  bounds: Size,
  nextZoom: number,
  point?: Point,
): Transform => {
  const oldZoom = translate.z;
  const px = point ? point.x / Math.max(1, bounds.width) : 0.5;
  const py = point ? point.y / Math.max(1, bounds.height) : 0.5;
  const cx = bounds.width * px;
  const cy = bounds.height * py;
  const v2px = (cx - translate.x) / Math.max(1, bounds.width * oldZoom);
  const v2py = (cy - translate.y) / Math.max(1, bounds.height * oldZoom);
  return {
    x: cx - bounds.width * nextZoom * v2px,
    y: cy - bounds.height * nextZoom * v2py,
    z: nextZoom,
  };
};
