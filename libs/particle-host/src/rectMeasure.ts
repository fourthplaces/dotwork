// Single shared particle-cloud bounding-box measurer for Brushwork (`mainHost` + `behaviorBridge`).
// Measures tight percentile-trimmed normalized [0..1] rects directly from evaluated particle
// coordinates `(xs, ys)` — supporting BOTH initial compiled poses and live animated/scrubbed frames.

import type { BookHold, Box, RenderedEntity } from './protocol.ts';

export type PaintingResolver = (name: string) => unknown;

/** Compute a stable normalized [0..1] bounding box for an entity hold. */
export function computeEntityNormRect(id: string, hold: BookHold): Box {
  const isBackdrop = /sky|backdrop|background|night/i.test(id);
  if (isBackdrop) {
    return { x: 0.02, y: 0.02, width: 0.96, height: 0.96 };
  }
  const at: [number, number] =
    Array.isArray(hold.at) && hold.at.length >= 2
      ? [Number(hold.at[0]) || 0, Number(hold.at[1]) || 0]
      : [0, 0];
  const size = typeof hold.size === 'number' && Number.isFinite(hold.size) ? hold.size : 0.45;
  const cx = Math.max(0.06, Math.min(0.94, 0.5 + at[0] * 0.78));
  const cy = Math.max(0.08, Math.min(0.92, 0.5 + at[1] * 0.96));
  const w = Math.max(0.09, Math.min(0.75, size * 0.34));
  const h = Math.max(0.11, Math.min(0.78, size * 0.44));
  const x = Math.max(0.01, Math.min(1 - w - 0.01, cx - w / 2));
  const y = Math.max(0.01, Math.min(1 - h - 0.01, cy - h / 2));
  return { x, y, width: w, height: h };
}

export type CompiledBookRectSource = {
  count: number;
  entityId?: (name: string) => number;
  picture: (index: number) => {
    n: number;
    entity?: ArrayLike<number>;
    at: (t: number) => { x?: ArrayLike<number>; y?: ArrayLike<number> } | null | undefined;
  } | null | undefined;
};

/**
 * Measure tight percentile-trimmed normalized `[0..1]` rects directly from an already-evaluated
 * live particle frame (`xs`, `ys`, `entityIds`) in `< 0.2 ms` via bounded stride sampling.
 */
export function measureLiveParticleRects(
  xs: ArrayLike<number> | null | undefined,
  ys: ArrayLike<number> | null | undefined,
  entArr: ArrayLike<number> | null | undefined,
  built: Pick<CompiledBookRectSource, 'entityId'> | null,
  entities: readonly RenderedEntity[],
  stageWidth: number,
  stageHeight: number,
  maxSamples = 8000,
): Record<string, Box> {
  const rects: Record<string, Box> = {};
  for (const e of entities) rects[e.id] = e.normRect;
  if (!built || typeof built.entityId !== 'function' || !entArr || !xs || !ys) return rects;

  const idToName = new Map<number, string>();
  const nonBackdrops = new Set<string>();
  for (const e of entities) {
    if (e.isBackdrop) continue;
    idToName.set(built.entityId(e.id), e.id);
    nonBackdrops.add(e.id);
  }
  if (nonBackdrops.size === 0) return rects;

  const buckets = new Map<string, { xs: number[]; ys: number[] }>();
  for (const name of nonBackdrops) buckets.set(name, { xs: [], ys: [] });

  const w = Math.max(1, stageWidth);
  const h = Math.max(1, stageHeight);
  const unit = Math.min(w / 2.4, h / 1.8);
  const total = Math.min(entArr.length, xs.length, ys.length);
  if (total <= 0) return rects;
  const step = Math.max(1, Math.floor(total / Math.max(1000, maxSamples)));

  for (let i = 0; i < total; i += step) {
    const name = idToName.get(entArr[i]!);
    if (!name) continue;
    const x = xs[i]!;
    const y = ys[i]!;
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    const b = buckets.get(name)!;
    b.xs.push(0.5 + (x * unit) / w);
    b.ys.push(0.5 + (y * unit) / h);
  }

  for (const [name, b] of buckets.entries()) {
    if (b.xs.length < 8) continue;
    b.xs.sort((a, c) => a - c);
    b.ys.sort((a, c) => a - c);
    const lo = Math.floor(b.xs.length * 0.02);
    const hi = Math.max(lo, Math.min(b.xs.length - 1, Math.floor(b.xs.length * 0.98)));
    const pad = 0.015;
    const minX = Math.max(0.01, Math.min(0.95, b.xs[lo]! - pad));
    const maxX = Math.max(minX + 0.06, Math.min(0.99, b.xs[hi]! + pad));
    const minY = Math.max(0.01, Math.min(0.95, b.ys[lo]! - pad));
    const maxY = Math.max(minY + 0.06, Math.min(0.99, b.ys[hi]! + pad));
    rects[name] = { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
  }

  return rects;
}

/** Measure compiled static-pose rects for `sceneIdx` (delegates to `measureLiveParticleRects`). */
export function measureCompiledRects(
  built: CompiledBookRectSource | null,
  sceneIdx: number,
  entities: readonly RenderedEntity[],
  stageWidth: number,
  stageHeight: number,
): Record<string, Box> {
  const fallback: Record<string, Box> = {};
  for (const e of entities) fallback[e.id] = e.normRect;
  if (!built || built.count <= 0) return fallback;
  const clampedIdx = Math.max(0, Math.min(sceneIdx, built.count - 1));
  const pic = built.picture(clampedIdx);
  if (!pic || !pic.entity || pic.n <= 0) return fallback;
  const frame = pic.at(0);
  if (!frame?.x || !frame?.y) return fallback;
  return measureLiveParticleRects(
    frame.x,
    frame.y,
    pic.entity,
    built,
    entities,
    stageWidth,
    stageHeight,
    12000,
  );
}
