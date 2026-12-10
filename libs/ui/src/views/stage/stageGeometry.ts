import type { Box, Point, Transform } from '@dotwork/stage-protocol';

/** Convert stage-relative screen coordinates into world/surface coordinates. */
export function toSurfacePoint(pt: Point, transform: Transform): Point {
  const z = transform.z || 1;
  return { x: (pt.x - transform.x) / z, y: (pt.y - transform.y) / z };
}

export interface EdgeAutoPanOptions {
  /** Edge threshold in screen pixels where auto-pan begins (default: 48). */
  marginPx?: number;
  /** Maximum pan speed in screen pixels per animation frame (default: 22). */
  maxSpeedPx?: number;
}

/**
 * Compute smooth quadratic-ramped viewport pan deltas (in screen px per frame) when the pointer
 * approaches or crosses the edges of the stage during a marquee drag.
 * Positive `x` pans right; positive `y` pans down.
 */
export function computeEdgeAutoPan(
  cursorClient: Point,
  stageRect: Box,
  opts?: EdgeAutoPanOptions,
): Point {
  if (stageRect.width <= 0 || stageRect.height <= 0) {
    return { x: 0, y: 0 };
  }
  const margin = Math.min(
    opts?.marginPx ?? 48,
    Math.max(12, Math.min(stageRect.width, stageRect.height) / 5),
  );
  const maxSpeed = opts?.maxSpeedPx ?? 22;

  const axisSpeed = (pos: number, minEdge: number, maxEdge: number): number => {
    const distFromMin = pos - minEdge;
    if (distFromMin < margin) {
      const p = Math.min(2, (margin - distFromMin) / margin);
      return -Math.min(maxSpeed, Math.max(2, p * p * maxSpeed * 0.65));
    }
    const distFromMax = maxEdge - pos;
    if (distFromMax < margin) {
      const p = Math.min(2, (margin - distFromMax) / margin);
      return Math.min(maxSpeed, Math.max(2, p * p * maxSpeed * 0.65));
    }
    return 0;
  };

  return {
    x: axisSpeed(cursorClient.x, stageRect.x, stageRect.x + stageRect.width),
    y: axisSpeed(cursorClient.y, stageRect.y, stageRect.y + stageRect.height),
  };
}

/**
 * Compute magnetic edge & center smart-guide snapping for a moving box (single selection or
 * multi-selection group) against stage center bounds and non-selected sibling boxes.
 */
export function computeBoxSnapDelta(args: {
  box: Box;
  dxWorld: number;
  dyWorld: number;
  zoom: number;
  snapBounds?: Box | null;
  snapTargets?: readonly Box[];
  disableSnap?: boolean;
}): { dxWorld: number; dyWorld: number; guideX: number | null; guideY: number | null } {
  let { dxWorld, dyWorld } = args;
  let guideX: number | null = null;
  let guideY: number | null = null;

  if (args.disableSnap) {
    return { dxWorld, dyWorld, guideX, guideY };
  }

  const z = Math.max(0.1, args.zoom || 1);
  const thresh = 6 / z;
  const xTargets: number[] = [];
  const yTargets: number[] = [];

  if (args.snapBounds && args.snapBounds.width > 0 && args.snapBounds.height > 0) {
    xTargets.push(args.snapBounds.x + args.snapBounds.width / 2);
    yTargets.push(args.snapBounds.y + args.snapBounds.height / 2);
  }
  if (args.snapTargets) {
    for (const sib of args.snapTargets) {
      if (sib.width <= 0 || sib.height <= 0) continue;
      xTargets.push(sib.x, sib.x + sib.width / 2, sib.x + sib.width);
      yTargets.push(sib.y, sib.y + sib.height / 2, sib.y + sib.height);
    }
  }

  const bestSnap = (anchors: readonly [number, number, number], targets: readonly number[]) => {
    let bestAbs = thresh + 1e-6;
    let best: { delta: number; guide: number } | null = null;
    for (const a of anchors) {
      for (const t of targets) {
        const diff = t - a;
        const abs = Math.abs(diff);
        if (abs < bestAbs) {
          bestAbs = abs;
          best = { delta: diff, guide: t };
        }
      }
    }
    return best;
  };

  if (xTargets.length > 0) {
    const nextLeft = args.box.x + dxWorld;
    const snapX = bestSnap(
      [nextLeft, nextLeft + args.box.width / 2, nextLeft + args.box.width],
      xTargets,
    );
    if (snapX) {
      dxWorld += snapX.delta;
      guideX = snapX.guide;
    }
  }

  if (yTargets.length > 0) {
    const nextTop = args.box.y + dyWorld;
    const snapY = bestSnap(
      [nextTop, nextTop + args.box.height / 2, nextTop + args.box.height],
      yTargets,
    );
    if (snapY) {
      dyWorld += snapY.delta;
      guideY = snapY.guide;
    }
  }

  return { dxWorld, dyWorld, guideX, guideY };
}

/** Compute the tight bounding box enclosing one or more boxes, or `null` if empty/degenerate. */
export function computeUnionBox(boxes: readonly Box[]): Box | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const b of boxes) {
    if (b.x < minX) minX = b.x;
    if (b.y < minY) minY = b.y;
    if (b.x + b.width > maxX) maxX = b.x + b.width;
    if (b.y + b.height > maxY) maxY = b.y + b.height;
  }
  if (!Number.isFinite(minX) || maxX <= minX || maxY <= minY) return null;
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}
