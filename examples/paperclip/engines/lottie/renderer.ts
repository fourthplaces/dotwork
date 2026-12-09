// Pure Canvas 2D Bodymovin Lottie Renderer for `custom/lottie`.
// Supports Shapes (`gr`, `rc`, `el`, `sr`, `sh`, `fl`, `st`, `gf`, `gs`, `tm`, `rp`, `tr`),
// Solids, Precomps, Nulls, Text, Images, Masks, Parent Transform Chains, Blend Modes,
// Track Mattes, live Token ColorSlot / Layer / TextSlot overrides, and per-layer bounds tracking.

import {
  clamp,
  evalColor,
  evalMulti,
  evalNumber,
  evalShape,
  hexToRgba01,
  lerp,
  makeLottieVirtualLayerId,
  matchesPattern,
  normalizeColorArray,
  rgba01ToCss,
  rgba01ToHex,
  type LottieAsset,
  type LottieBezierShape,
  type LottieCompiledScene,
  type LottieFitMode,
  type LottieJson,
  type LottieLayer,
  type LottieLayerOverride,
  type LottieShapeItem,
  type LottieTransform,
} from './model.ts';

export interface CompViewportTransform {
  offsetX: number;
  offsetY: number;
  scaleX: number;
  scaleY: number;
  compW: number;
  compH: number;
}

export interface Mat2D {
  a: number;
  b: number;
  c: number;
  d: number;
  e: number;
  f: number;
}

interface CubicSeg {
  x0: number;
  y0: number;
  cx1: number;
  cy1: number;
  cx2: number;
  cy2: number;
  x1: number;
  y1: number;
}

interface BuiltSubpath {
  segments: CubicSeg[];
  closed: boolean;
}

interface TrimSpec {
  start: number; // 0..1
  end: number; // 0..1
  offset: number; // revolutions
  individual: boolean;
}

export interface RenderLottieOptions {
  compiled: LottieCompiledScene;
  frame: number;
  width: number;
  height: number;
  dpr: number;
  mode: 'design' | 'preview';
  runtimeColorOverrides?: Record<string, string>;
  runtimeHiddenLayers?: Record<string, boolean>;
  runtimeLayerTransforms?: Record<string, { x?: number; y?: number; scale?: number; rotation?: number }>;
  onAssetReady?: () => void;
}

export interface RenderLottieResult {
  boundsBySourceId: Record<string, { x: number; y: number; width: number; height: number }>;
  compTransform: CompViewportTransform;
}

const DEG_TO_RAD = Math.PI / 180;
const KAPPA = 0.5522847498307936;

export function computeCompTransform(
  compW: number,
  compH: number,
  viewW: number,
  viewH: number,
  fit: LottieFitMode,
): CompViewportTransform {
  const safeW = Math.max(1, compW);
  const safeH = Math.max(1, compH);
  const sx = viewW / safeW;
  const sy = viewH / safeH;
  if (fit === 'fill') {
    return { offsetX: 0, offsetY: 0, scaleX: sx, scaleY: sy, compW: safeW, compH: safeH };
  }
  const s = fit === 'cover' ? Math.max(sx, sy) : Math.min(sx, sy);
  const drawW = safeW * s;
  const drawH = safeH * s;
  return {
    offsetX: (viewW - drawW) * 0.5,
    offsetY: (viewH - drawH) * 0.5,
    scaleX: s,
    scaleY: s,
    compW: safeW,
    compH: safeH,
  };
}

// ---------------------------------------------------------------------------
// 2D Affine Matrix Math (for parent chains & exact world-space bounding boxes)
// ---------------------------------------------------------------------------

function matIdentity(): Mat2D {
  return { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 };
}

function matMul(m1: Mat2D, m2: Mat2D): Mat2D {
  return {
    a: m1.a * m2.a + m1.c * m2.b,
    b: m1.b * m2.a + m1.d * m2.b,
    c: m1.a * m2.c + m1.c * m2.d,
    d: m1.b * m2.c + m1.d * m2.d,
    e: m1.a * m2.e + m1.c * m2.f + m1.e,
    f: m1.b * m2.e + m1.d * m2.f + m1.f,
  };
}

function matPoint(m: Mat2D, x: number, y: number): [number, number] {
  return [m.a * x + m.c * y + m.e, m.b * x + m.d * y + m.f];
}

function evalTransformMatrix(
  ks: LottieTransform | undefined,
  frame: number,
  override?: LottieLayerOverride,
): { mat: Mat2D; opacity: number } {
  const anchor = evalMulti(ks?.a, frame, [0, 0]);
  const pos = evalMulti(ks?.p, frame, [0, 0]);
  const sc = evalMulti(ks?.s, frame, [100, 100]);
  const rot = evalNumber(ks?.r, frame, 0);
  const op = clamp(evalNumber(ks?.o, frame, 100) / 100, 0, 1);
  const skew = evalNumber(ks?.sk, frame, 0);
  const skewAxis = evalNumber(ks?.sa, frame, 0);

  const px = override?.x !== undefined ? override.x : (pos[0] ?? 0);
  const py = override?.y !== undefined ? override.y : (pos[1] ?? 0);
  const scaleMul = override?.scale !== undefined ? override.scale : 1;
  const sx = ((sc[0] ?? 100) / 100) * scaleMul;
  const sy = ((sc[1] ?? 100) / 100) * scaleMul;
  const rad = (rot + (override?.rotation ?? 0)) * DEG_TO_RAD;
  const ax = anchor[0] ?? 0;
  const ay = anchor[1] ?? 0;

  let m: Mat2D = { a: 1, b: 0, c: 0, d: 1, e: px, f: py };

  if (Math.abs(rad) > 1e-6) {
    const cos = Math.cos(rad);
    const sin = Math.sin(rad);
    m = matMul(m, { a: cos, b: sin, c: -sin, d: cos, e: 0, f: 0 });
  }

  if (Math.abs(skew) > 1e-4) {
    const saRad = skewAxis * DEG_TO_RAD;
    const cosA = Math.cos(saRad);
    const sinA = Math.sin(saRad);
    const tanSk = Math.tan(-skew * DEG_TO_RAD);
    m = matMul(m, { a: cosA, b: -sinA, c: sinA, d: cosA, e: 0, f: 0 });
    m = matMul(m, { a: 1, b: 0, c: tanSk, d: 1, e: 0, f: 0 });
    m = matMul(m, { a: cosA, b: sinA, c: -sinA, d: cosA, e: 0, f: 0 });
  }

  m = matMul(m, { a: sx, b: 0, c: 0, d: sy, e: 0, f: 0 });
  m = matMul(m, { a: 1, b: 0, c: 0, d: 1, e: -ax, f: -ay });

  const finalOpacity = override?.opacity !== undefined ? clamp(op * override.opacity, 0, 1) : op;
  return { mat: m, opacity: finalOpacity };
}

function resolveLayerWorldMatrix(
  layer: LottieLayer,
  layersByInd: Map<number, LottieLayer>,
  frame: number,
  overrideByInd: Map<number, LottieLayerOverride>,
  depth = 0,
): { mat: Mat2D; opacity: number } {
  const ov = layer.ind !== undefined ? overrideByInd.get(layer.ind) : undefined;
  const local = evalTransformMatrix(layer.ks, frame, ov);
  if (layer.parent !== undefined && depth < 16) {
    const parent = layersByInd.get(layer.parent);
    if (parent) {
      const parentRes = resolveLayerWorldMatrix(parent, layersByInd, frame, overrideByInd, depth + 1);
      // Parent opacity does NOT multiply in After Effects/Bodymovin; only transforms inherit.
      return {
        mat: matMul(parentRes.mat, local.mat),
        opacity: local.opacity,
      };
    }
  }
  return local;
}

// ---------------------------------------------------------------------------
// Geometry Builders & Cubic Bezier Trim Paths (De Casteljau Subdivision)
// ---------------------------------------------------------------------------

function buildRectSubpath(cx: number, cy: number, w: number, h: number, radius: number): BuiltSubpath {
  const hw = w * 0.5;
  const hh = h * 0.5;
  const r = clamp(radius, 0, Math.min(Math.abs(hw), Math.abs(hh)));
  const x0 = cx - hw;
  const x1 = cx + hw;
  const y0 = cy - hh;
  const y1 = cy + hh;
  const segs: CubicSeg[] = [];
  const line = (ax: number, ay: number, bx: number, by: number) => {
    segs.push({ x0: ax, y0: ay, cx1: ax, cy1: ay, cx2: bx, cy2: by, x1: bx, y1: by });
  };
  if (r <= 0.01) {
    line(x1, y0, x1, y1);
    line(x1, y1, x0, y1);
    line(x0, y1, x0, y0);
    line(x0, y0, x1, y0);
  } else {
    const k = r * KAPPA;
    // Top-right corner -> bottom-right -> bottom-left -> top-left
    segs.push({ x0: x1 - r, y0, cx1: x1 - r + k, cy1: y0, cx2: x1, cy2: y0 + r - k, x1, y1: y0 + r });
    line(x1, y0 + r, x1, y1 - r);
    segs.push({ x0: x1, y0: y1 - r, cx1: x1, cy1: y1 - r + k, cx2: x1 - r + k, cy2: y1, x1: x1 - r, y1 });
    line(x1 - r, y1, x0 + r, y1);
    segs.push({ x0: x0 + r, y0: y1, cx1: x0 + r - k, cy1: y1, cx2: x0, cy2: y1 - r + k, x1: x0, y1: y1 - r });
    line(x0, y1 - r, x0, y0 + r);
    segs.push({ x0: x0, y0: y0 + r, cx1: x0, cy1: y0 + r - k, cx2: x0 + r - k, cy2: y0, x1: x0 + r, y1: y0 });
    line(x0 + r, y0, x1 - r, y0);
  }
  return { segments: segs, closed: true };
}

function buildEllipseSubpath(cx: number, cy: number, w: number, h: number): BuiltSubpath {
  const rx = w * 0.5;
  const ry = h * 0.5;
  const kx = rx * KAPPA;
  const ky = ry * KAPPA;
  return {
    closed: true,
    segments: [
      { x0: cx, y0: cy - ry, cx1: cx + kx, cy1: cy - ry, cx2: cx + rx, cy2: cy - ky, x1: cx + rx, y1: cy },
      { x0: cx + rx, y0: cy, cx1: cx + rx, cy1: cy + ky, cx2: cx + kx, cy2: cy + ry, x1: cx, y1: cy + ry },
      { x0: cx, y0: cy + ry, cx1: cx - kx, cy1: cy + ry, cx2: cx - rx, cy2: cy + ky, x1: cx - rx, y1: cy },
      { x0: cx - rx, y0: cy, cx1: cx - rx, cy1: cy - ky, cx2: cx - kx, cy2: cy - ry, x1: cx, y1: cy - ry },
    ],
  };
}

function buildPolystarSubpath(
  cx: number,
  cy: number,
  isStar: boolean,
  points: number,
  outerR: number,
  innerR: number,
  rotDeg: number,
): BuiltSubpath {
  const count = Math.max(3, Math.round(points));
  const totalVerts = isStar ? count * 2 : count;
  const startRad = (rotDeg - 90) * DEG_TO_RAD;
  const pts: Array<[number, number]> = [];
  for (let i = 0; i < totalVerts; i += 1) {
    const angle = startRad + (Math.PI * 2 * i) / totalVerts;
    const rad = isStar && i % 2 === 1 ? innerR : outerR;
    pts.push([cx + Math.cos(angle) * rad, cy + Math.sin(angle) * rad]);
  }
  const segs: CubicSeg[] = [];
  for (let i = 0; i < pts.length; i += 1) {
    const a = pts[i]!;
    const b = pts[(i + 1) % pts.length]!;
    segs.push({ x0: a[0], y0: a[1], cx1: a[0], cy1: a[1], cx2: b[0], cy2: b[1], x1: b[0], y1: b[1] });
  }
  return { segments: segs, closed: true };
}

function buildBezierSubpath(shape: LottieBezierShape): BuiltSubpath {
  const n = shape.v.length;
  if (n === 0) return { segments: [], closed: false };
  const segs: CubicSeg[] = [];
  const count = shape.c ? n : n - 1;
  for (let idx = 0; idx < count; idx += 1) {
    const nextIdx = (idx + 1) % n;
    const p0 = shape.v[idx]!;
    const p1 = shape.v[nextIdx]!;
    const o0 = shape.o[idx] ?? [0, 0];
    const i1 = shape.i[nextIdx] ?? [0, 0];
    segs.push({
      x0: p0[0],
      y0: p0[1],
      cx1: p0[0] + o0[0],
      cy1: p0[1] + o0[1],
      cx2: p1[0] + i1[0],
      cy2: p1[1] + i1[1],
      x1: p1[0],
      y1: p1[1],
    });
  }
  return { segments: segs, closed: Boolean(shape.c) };
}

function cubicLength(s: CubicSeg): number {
  const steps = 8;
  let len = 0;
  let px = s.x0;
  let py = s.y0;
  for (let i = 1; i <= steps; i += 1) {
    const t = i / steps;
    const u = 1 - t;
    const x =
      u * u * u * s.x0 + 3 * u * u * t * s.cx1 + 3 * u * t * t * s.cx2 + t * t * t * s.x1;
    const y =
      u * u * u * s.y0 + 3 * u * u * t * s.cy1 + 3 * u * t * t * s.cy2 + t * t * t * s.y1;
    len += Math.hypot(x - px, y - py);
    px = x;
    py = y;
  }
  return len;
}

function splitCubic(s: CubicSeg, t: number): [CubicSeg, CubicSeg] {
  const x01 = lerp(s.x0, s.cx1, t);
  const y01 = lerp(s.y0, s.cy1, t);
  const x12 = lerp(s.cx1, s.cx2, t);
  const y12 = lerp(s.cy1, s.cy2, t);
  const x23 = lerp(s.cx2, s.x1, t);
  const y23 = lerp(s.cy2, s.y1, t);
  const x012 = lerp(x01, x12, t);
  const y012 = lerp(y01, y12, t);
  const x123 = lerp(x12, x23, t);
  const y123 = lerp(y12, y23, t);
  const xm = lerp(x012, x123, t);
  const ym = lerp(y012, y123, t);
  return [
    { x0: s.x0, y0: s.y0, cx1: x01, cy1: y01, cx2: x012, cy2: y012, x1: xm, y1: ym },
    { x0: xm, y0: ym, cx1: x123, cy1: y123, cx2: x23, cy2: y23, x1: s.x1, y1: s.y1 },
  ];
}

function sliceCubic(s: CubicSeg, t0: number, t1: number): CubicSeg {
  const a = clamp(t0, 0, 1);
  const b = clamp(t1, 0, 1);
  if (a <= 1e-5 && b >= 1 - 1e-5) return s;
  const [, right] = splitCubic(s, a);
  const localT = a < 1 - 1e-6 ? clamp((b - a) / (1 - a), 0, 1) : 1;
  const [mid] = splitCubic(right, localT);
  return mid;
}

function trimSubpath(sp: BuiltSubpath, trim: TrimSpec): BuiltSubpath[] {
  if (sp.segments.length === 0) return [];
  const rawS = Math.min(trim.start, trim.end);
  const rawE = Math.max(trim.start, trim.end);
  const span = rawE - rawS;
  if (span <= 1e-4) return [];
  if (span >= 1 - 1e-4) return [sp];

  const lengths = sp.segments.map(cubicLength);
  const total = lengths.reduce((a, b) => a + b, 0);
  if (total <= 1e-4) return [];

  const off = ((trim.offset % 1) + 1) % 1;
  const startNorm = (rawS + off) % 1;
  const endNorm = startNorm + span;

  const intervals: Array<[number, number]> =
    endNorm <= 1
      ? [[startNorm * total, endNorm * total]]
      : [
          [startNorm * total, total],
          [0, (endNorm - 1) * total],
        ];

  const results: BuiltSubpath[] = [];
  for (const [dStart, dEnd] of intervals) {
    const outSegs: CubicSeg[] = [];
    let acc = 0;
    for (let i = 0; i < sp.segments.length; i += 1) {
      const seg = sp.segments[i]!;
      const len = lengths[i]!;
      const segStart = acc;
      const segEnd = acc + len;
      acc = segEnd;
      if (len <= 1e-5 || segEnd <= dStart || segStart >= dEnd) continue;
      const t0 = clamp((dStart - segStart) / len, 0, 1);
      const t1 = clamp((dEnd - segStart) / len, 0, 1);
      if (t1 - t0 > 1e-4) {
        outSegs.push(sliceCubic(seg, t0, t1));
      }
    }
    if (outSegs.length > 0) {
      results.push({ segments: outSegs, closed: false });
    }
  }
  return results;
}

function emitSubpathsToCtx(
  ctx: CanvasRenderingContext2D,
  subpaths: BuiltSubpath[],
  worldMat: Mat2D,
  boundsAcc: { minX: number; minY: number; maxX: number; maxY: number },
): void {
  ctx.beginPath();
  for (const sp of subpaths) {
    if (sp.segments.length === 0) continue;
    const first = sp.segments[0]!;
    ctx.moveTo(first.x0, first.y0);
    const includePoint = (lx: number, ly: number) => {
      const [wx, wy] = matPoint(worldMat, lx, ly);
      if (wx < boundsAcc.minX) boundsAcc.minX = wx;
      if (wy < boundsAcc.minY) boundsAcc.minY = wy;
      if (wx > boundsAcc.maxX) boundsAcc.maxX = wx;
      if (wy > boundsAcc.maxY) boundsAcc.maxY = wy;
    };
    includePoint(first.x0, first.y0);
    for (const seg of sp.segments) {
      ctx.bezierCurveTo(seg.cx1, seg.cy1, seg.cx2, seg.cy2, seg.x1, seg.y1);
      includePoint(seg.cx1, seg.cy1);
      includePoint(seg.cx2, seg.cy2);
      includePoint(seg.x1, seg.y1);
    }
    if (sp.closed) ctx.closePath();
  }
}

function trimSubpathList(subpaths: BuiltSubpath[], trim: TrimSpec): BuiltSubpath[] {
  if (subpaths.length === 0) return [];
  if (trim.individual || subpaths.length === 1) {
    return subpaths.flatMap((sp) => trimSubpath(sp, trim));
  }
  const rawS = Math.min(trim.start, trim.end);
  const rawE = Math.max(trim.start, trim.end);
  const span = rawE - rawS;
  if (span <= 1e-4) return [];
  if (span >= 1 - 1e-4) return subpaths;

  const perPath = subpaths.map((sp) => {
    const segLens = sp.segments.map(cubicLength);
    return { sp, segLens, total: segLens.reduce((a, b) => a + b, 0) };
  });
  const grandTotal = perPath.reduce((a, b) => a + b.total, 0);
  if (grandTotal <= 1e-4) return [];

  const off = ((trim.offset % 1) + 1) % 1;
  const startNorm = (rawS + off) % 1;
  const endNorm = startNorm + span;
  const intervals: Array<[number, number]> =
    endNorm <= 1
      ? [[startNorm * grandTotal, endNorm * grandTotal]]
      : [
          [startNorm * grandTotal, grandTotal],
          [0, (endNorm - 1) * grandTotal],
        ];

  const out: BuiltSubpath[] = [];
  for (const [dStart, dEnd] of intervals) {
    let acc = 0;
    for (const entry of perPath) {
      const segs: CubicSeg[] = [];
      for (let i = 0; i < entry.sp.segments.length; i += 1) {
        const seg = entry.sp.segments[i]!;
        const len = entry.segLens[i]!;
        const s0 = acc;
        const s1 = acc + len;
        acc = s1;
        if (len <= 1e-5 || s1 <= dStart || s0 >= dEnd) continue;
        const t0 = clamp((dStart - s0) / len, 0, 1);
        const t1 = clamp((dEnd - s0) / len, 0, 1);
        if (t1 - t0 > 1e-4) segs.push(sliceCubic(seg, t0, t1));
      }
      if (segs.length > 0) out.push({ segments: segs, closed: false });
    }
  }
  return out;
}

function createScratchCanvas(w: number, h: number): { canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D } | null {
  if (typeof document === 'undefined' || typeof document.createElement !== 'function') return null;
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(w));
  c.height = Math.max(1, Math.round(h));
  const ctx = c.getContext('2d');
  return ctx ? { canvas: c, ctx } : null;
}

const imageAssetCache = new Map<string, HTMLImageElement | 'loading' | 'error'>();

function resolveImageAsset(asset: LottieAsset, onReady?: () => void): HTMLImageElement | null {
  if (typeof Image === 'undefined') return null;
  const rawP = asset.p ?? '';
  if (!rawP) return null;
  const src = asset.e === 1 || rawP.startsWith('data:') || /^https?:\/\//i.test(rawP)
    ? rawP
    : `${asset.u ?? ''}${rawP}`;
  const cached = imageAssetCache.get(src);
  if (cached && cached !== 'loading' && cached !== 'error') {
    return cached.complete && cached.naturalWidth > 0 ? cached : null;
  }
  if (cached === 'loading' || cached === 'error') return null;
  imageAssetCache.set(src, 'loading');
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.onload = () => {
    imageAssetCache.set(src, img);
    onReady?.();
  };
  img.onerror = () => {
    imageAssetCache.set(src, 'error');
  };
  img.src = src;
  return null;
}

function evalGradientAlphaAt(rawStops: number[], colorCount: number, offset: number): number {
  const alphaStart = colorCount * 4;
  if (rawStops.length < alphaStart + 2) return 1;
  const pairs: Array<[number, number]> = [];
  for (let i = alphaStart; i + 1 < rawStops.length; i += 2) {
    pairs.push([clamp(rawStops[i]!, 0, 1), clamp(rawStops[i + 1]!, 0, 1)]);
  }
  if (pairs.length === 0) return 1;
  if (offset <= pairs[0]![0]) return pairs[0]![1];
  const last = pairs[pairs.length - 1]!;
  if (offset >= last[0]) return last[1];
  for (let i = 0; i < pairs.length - 1; i += 1) {
    const a = pairs[i]!;
    const b = pairs[i + 1]!;
    if (offset >= a[0] && offset <= b[0]) {
      const u = b[0] > a[0] ? (offset - a[0]) / (b[0] - a[0]) : 0;
      return lerp(a[1], b[1], u);
    }
  }
  return 1;
}

function resolveEffectiveColor(
  baseRgba: [number, number, number, number],
  kind: 'fill' | 'stroke',
  layerName: string,
  shapeName: string,
  compiled: LottieCompiledScene,
  layerOverride: LottieLayerOverride | undefined,
  runtimeColorOverrides: Record<string, string> | undefined,
): [number, number, number, number] {
  const baseHex = rgba01ToHex(baseRgba).toLowerCase();

  // 1. Direct layer override fill / stroke
  if (kind === 'fill' && layerOverride?.fill) {
    return hexToRgba01(layerOverride.fill, baseRgba);
  }
  if (kind === 'stroke' && layerOverride?.stroke) {
    return hexToRgba01(layerOverride.stroke, baseRgba);
  }

  // 2. Declarative `<ColorSlot>` token rules (take precedence over transient runtime recolors so `.pc` edits & Undo always win)
  for (const slot of compiled.colorSlots) {
    if (slot.target !== 'all' && slot.target !== kind) continue;
    const matchHex = slot.match.toLowerCase();
    if (
      matchHex === baseHex ||
      matchesPattern(layerName, slot.match) ||
      matchesPattern(shapeName, slot.match)
    ) {
      const [r, g, b, a] = hexToRgba01(slot.color, baseRgba);
      return [r, g, b, slot.opacity !== undefined ? a * slot.opacity : a];
    }
  }

  // 3. Interactive runtime palette recolor (from Studio SPA when no declarative ColorSlot owns it)
  if (runtimeColorOverrides && runtimeColorOverrides[baseHex]) {
    return hexToRgba01(runtimeColorOverrides[baseHex]!, baseRgba);
  }

  return baseRgba;
}

// ---------------------------------------------------------------------------
// Shape Group Renderer (recursive: supports `gr`, `rp`, `tm`, `fl`, `st`, `gf`, `gs`)
// ---------------------------------------------------------------------------

function buildGradient(
  ctx: CanvasRenderingContext2D,
  item: LottieShapeItem,
  frame: number,
  opacity: number,
): CanvasGradient | string {
  const sp = evalMulti(item.s, frame, [0, 0]);
  const ep = evalMulti(item.e, frame, [100, 0]);
  const rawStops = evalMulti(item.g?.k, frame, [0, 1, 1, 1, 1, 0, 0, 0]);
  const colorCount = Math.max(1, item.g?.p ?? Math.floor(rawStops.length / 4));
  const isRadial = item.t === 2;
  const dist = Math.max(1, Math.hypot((ep[0] ?? 0) - (sp[0] ?? 0), (ep[1] ?? 0) - (sp[1] ?? 0)));
  const grad = isRadial
    ? ctx.createRadialGradient(sp[0] ?? 0, sp[1] ?? 0, 0, sp[0] ?? 0, sp[1] ?? 0, dist)
    : ctx.createLinearGradient(sp[0] ?? 0, sp[1] ?? 0, ep[0] ?? 100, ep[1] ?? 0);

  for (let i = 0; i < colorCount; i += 1) {
    const base = i * 4;
    const stop = clamp(rawStops[base] ?? i / Math.max(1, colorCount - 1), 0, 1);
    const stopAlpha = evalGradientAlphaAt(rawStops, colorCount, stop);
    const rgba = normalizeColorArray([
      rawStops[base + 1] ?? 1,
      rawStops[base + 2] ?? 1,
      rawStops[base + 3] ?? 1,
      stopAlpha,
    ]);
    grad.addColorStop(stop, rgba01ToCss(rgba, opacity));
  }
  return grad;
}

function renderShapeItems(
  ctx: CanvasRenderingContext2D,
  items: LottieShapeItem[],
  frame: number,
  parentOpacity: number,
  worldMat: Mat2D,
  layerName: string,
  compiled: LottieCompiledScene,
  layerOverride: LottieLayerOverride | undefined,
  runtimeColorOverrides: Record<string, string> | undefined,
  inheritedTrim: TrimSpec | null,
  boundsAcc: { minX: number; minY: number; maxX: number; maxY: number },
): void {
  // Check for group transform (`ty === 'tr'`), repeater (`ty === 'rp'`), and trim paths (`ty === 'tm'`)
  let groupTr: LottieShapeItem | undefined;
  let repeater: LottieShapeItem | undefined;
  let localTrim: TrimSpec | null = inheritedTrim;

  for (const item of items) {
    if (item.hd) continue;
    if (item.ty === 'tr') groupTr = item;
    else if (item.ty === 'rp') repeater = item;
    else if (item.ty === 'tm') {
      const s = clamp(evalNumber(item.s as unknown as { a?: number; k: number }, frame, 0) / 100, 0, 1);
      const e = clamp(evalNumber(item.e as unknown as { a?: number; k: number }, frame, 100) / 100, 0, 1);
      const o = evalNumber(item.o, frame, 0) / 360;
      localTrim = { start: s, end: e, offset: o, individual: item.m === 2 };
    }
  }

  const drawPass = (passOpacity: number, passMat: Mat2D) => {
    ctx.save();
    let curMat = passMat;
    let curOpacity = passOpacity;
    if (groupTr) {
      const trRes = evalTransformMatrix(groupTr as unknown as LottieTransform, frame);
      ctx.transform(trRes.mat.a, trRes.mat.b, trRes.mat.c, trRes.mat.d, trRes.mat.e, trRes.mat.f);
      curMat = matMul(curMat, trRes.mat);
      curOpacity *= trRes.opacity;
    }

    const collectedPaths: BuiltSubpath[] = [];

    for (const item of items) {
      if (item.hd) continue;
      if (item.ty === 'gr' && Array.isArray(item.it)) {
        renderShapeItems(
          ctx,
          item.it,
          frame,
          curOpacity,
          curMat,
          layerName,
          compiled,
          layerOverride,
          runtimeColorOverrides,
          localTrim,
          boundsAcc,
        );
      } else if (item.ty === 'rc') {
        const p = evalMulti(item.p, frame, [0, 0]);
        const s = evalMulti(item.s, frame, [100, 100]);
        const r = evalNumber(item.r, frame, 0);
        collectedPaths.push(buildRectSubpath(p[0] ?? 0, p[1] ?? 0, s[0] ?? 100, s[1] ?? 100, r));
      } else if (item.ty === 'el') {
        const p = evalMulti(item.p, frame, [0, 0]);
        const s = evalMulti(item.s, frame, [100, 100]);
        collectedPaths.push(buildEllipseSubpath(p[0] ?? 0, p[1] ?? 0, s[0] ?? 100, s[1] ?? 100));
      } else if (item.ty === 'sr') {
        const p = evalMulti(item.p, frame, [0, 0]);
        const pts = evalNumber(item.pt, frame, 5);
        const or = evalNumber(item.or, frame, 50);
        const ir = evalNumber(item.ir, frame, or * 0.5);
        const rot = evalNumber(item.r, frame, 0);
        collectedPaths.push(
          buildPolystarSubpath(p[0] ?? 0, p[1] ?? 0, item.sy !== 2, pts, or, ir, rot),
        );
      } else if (item.ty === 'sh') {
        const shape = evalShape(item.ks, frame);
        if (shape) collectedPaths.push(buildBezierSubpath(shape));
      }
    }

    const finalPaths = localTrim
      ? trimSubpathList(collectedPaths, localTrim)
      : collectedPaths;

    if (finalPaths.length > 0) {
      // Paint fills and strokes in Bodymovin bottom-to-top order (last in array paints first in AE)
      for (let i = items.length - 1; i >= 0; i -= 1) {
        const item = items[i]!;
        if (item.hd) continue;
        if (item.ty === 'fl') {
          const op = clamp(evalNumber(item.o, frame, 100) / 100, 0, 1) * curOpacity;
          if (op <= 1e-3) continue;
          const baseColor = evalColor(item.c, frame, [1, 1, 1, 1]);
          const effective = resolveEffectiveColor(
            baseColor,
            'fill',
            layerName,
            item.nm ?? 'Fill',
            compiled,
            layerOverride,
            runtimeColorOverrides,
          );
          emitSubpathsToCtx(ctx, finalPaths, curMat, boundsAcc);
          ctx.fillStyle = rgba01ToCss(effective, op);
          ctx.fill();
        } else if (item.ty === 'gf') {
          const op = clamp(evalNumber(item.o, frame, 100) / 100, 0, 1) * curOpacity;
          if (op <= 1e-3) continue;
          emitSubpathsToCtx(ctx, finalPaths, curMat, boundsAcc);
          ctx.fillStyle = buildGradient(ctx, item, frame, op);
          ctx.fill();
        } else if (item.ty === 'st' || item.ty === 'gs') {
          const op = clamp(evalNumber(item.o, frame, 100) / 100, 0, 1) * curOpacity;
          const w =
            layerOverride?.strokeWidth !== undefined
              ? layerOverride.strokeWidth
              : evalNumber(item.w, frame, 2);
          if (op <= 1e-3 || w <= 0) continue;
          emitSubpathsToCtx(ctx, finalPaths, curMat, boundsAcc);
          ctx.lineWidth = w;
          ctx.lineCap = item.lc === 1 ? 'butt' : item.lc === 3 ? 'square' : 'round';
          ctx.lineJoin = item.lj === 1 ? 'miter' : item.lj === 3 ? 'bevel' : 'round';
          if (typeof item.ml === 'number') ctx.miterLimit = item.ml;
          if (Array.isArray(item.d) && item.d.length > 0 && typeof ctx.setLineDash === 'function') {
            const dashes: number[] = [];
            let dashOffset = 0;
            for (const d of item.d) {
              const val = evalNumber(d.v, frame, 0);
              if (d.n === 'o') dashOffset = val;
              else if (val >= 0) dashes.push(val);
            }
            if (dashes.length > 0) {
              ctx.setLineDash(dashes);
              ctx.lineDashOffset = dashOffset;
            }
          }
          if (item.ty === 'gs') {
            ctx.strokeStyle = buildGradient(ctx, item, frame, op);
          } else {
            const baseColor = evalColor(item.c, frame, [1, 1, 1, 1]);
            const effective = resolveEffectiveColor(
              baseColor,
              'stroke',
              layerName,
              item.nm ?? 'Stroke',
              compiled,
              layerOverride,
              runtimeColorOverrides,
            );
            ctx.strokeStyle = rgba01ToCss(effective, op);
          }
          ctx.stroke();
          if (typeof ctx.setLineDash === 'function') {
            ctx.setLineDash([]);
            ctx.lineDashOffset = 0;
          }
        }
      }
    }

    ctx.restore();
  };

  if (repeater) {
    const copies = Math.max(1, Math.min(32, Math.round(evalNumber(repeater.c as unknown as { a?: number; k: number }, frame, 1))));
    const offset = evalNumber(repeater.o, frame, 0);
    const rpTr = repeater.tr;
    const so = clamp(evalNumber(rpTr?.so, frame, 100) / 100, 0, 1);
    const eo = clamp(evalNumber(rpTr?.eo, frame, 100) / 100, 0, 1);
    const rPos = evalMulti(rpTr?.p, frame, [0, 0]);
    const rRot = evalNumber(rpTr?.r, frame, 0);
    const rSc = evalMulti(rpTr?.s, frame, [100, 100]);

    for (let c = 0; c < copies; c += 1) {
      const k = c + offset;
      const frac = copies > 1 ? c / (copies - 1) : 0;
      const copyOp = parentOpacity * lerp(so, eo, frac);
      const rad = rRot * k * DEG_TO_RAD;
      const cos = Math.cos(rad);
      const sin = Math.sin(rad);
      const scx = Math.pow((rSc[0] ?? 100) / 100, k);
      const scy = Math.pow((rSc[1] ?? 100) / 100, k);
      const stepMat: Mat2D = {
        a: cos * scx,
        b: sin * scx,
        c: -sin * scy,
        d: cos * scy,
        e: (rPos[0] ?? 0) * k,
        f: (rPos[1] ?? 0) * k,
      };
      ctx.save();
      ctx.transform(stepMat.a, stepMat.b, stepMat.c, stepMat.d, stepMat.e, stepMat.f);
      drawPass(copyOp, matMul(worldMat, stepMat));
      ctx.restore();
    }
  } else {
    drawPass(parentOpacity, worldMat);
  }
}

// ---------------------------------------------------------------------------
// Layer & Composition Renderer
// ---------------------------------------------------------------------------

function blendModeToComposite(bm: number | undefined): GlobalCompositeOperation {
  switch (bm) {
    case 1:
      return 'multiply';
    case 2:
      return 'screen';
    case 3:
      return 'overlay';
    case 4:
      return 'darken';
    case 5:
      return 'lighten';
    case 6:
      return 'color-dodge';
    case 7:
      return 'color-burn';
    case 8:
      return 'hard-light';
    case 9:
      return 'soft-light';
    case 10:
      return 'difference';
    case 11:
      return 'exclusion';
    default:
      return 'source-over';
  }
}

function renderSingleLayerContent(
  ctx: CanvasRenderingContext2D,
  layer: LottieLayer,
  layerIdx: number,
  layersByInd: Map<number, LottieLayer>,
  overrideByInd: Map<number, LottieLayerOverride>,
  assetsById: Map<string, LottieAsset>,
  localFrame: number,
  opacity: number,
  worldMat: Mat2D,
  compiled: LottieCompiledScene,
  ov: LottieLayerOverride | undefined,
  runtimeColorOverrides: Record<string, string> | undefined,
  runtimeHiddenLayers: Record<string, boolean> | undefined,
  boundsBySourceId: Record<string, { x: number; y: number; width: number; height: number }>,
  boundsAcc: { minX: number; minY: number; maxX: number; maxY: number },
  onAssetReady?: () => void,
): void {
  const layerName = layer.nm ?? `Layer ${layerIdx + 1}`;

  // Apply vector masks if present
  if (Array.isArray(layer.masksProperties) && layer.masksProperties.length > 0 && typeof ctx.clip === 'function') {
    for (const mask of layer.masksProperties) {
      if (mask.mode === 'n') continue;
      const mShape = evalShape(mask.pt, localFrame);
      if (!mShape) continue;
      const sp = buildBezierSubpath(mShape);
      const dummyBounds = { minX: 0, minY: 0, maxX: 0, maxY: 0 };
      emitSubpathsToCtx(ctx, [sp], worldMat, dummyBounds);
      ctx.clip();
    }
  }

  if (layer.ty === 4 && Array.isArray(layer.shapes)) {
    renderShapeItems(
      ctx,
      layer.shapes,
      localFrame,
      opacity,
      worldMat,
      layerName,
      compiled,
      ov,
      runtimeColorOverrides,
      null,
      boundsAcc,
    );
  } else if (layer.ty === 1) {
    const sw = layer.sw ?? compiled.json.w;
    const sh = layer.sh ?? compiled.json.h;
    const baseColor = hexToRgba01(layer.sc ?? '#000000', [0, 0, 0, 1]);
    const eff = resolveEffectiveColor(
      baseColor,
      'fill',
      layerName,
      'Solid',
      compiled,
      ov,
      runtimeColorOverrides,
    );
    ctx.fillStyle = rgba01ToCss(eff, opacity);
    ctx.fillRect(0, 0, sw, sh);
    for (const [cx, cy] of [
      [0, 0],
      [sw, 0],
      [sw, sh],
      [0, sh],
    ] as const) {
      const [wx, wy] = matPoint(worldMat, cx, cy);
      boundsAcc.minX = Math.min(boundsAcc.minX, wx);
      boundsAcc.minY = Math.min(boundsAcc.minY, wy);
      boundsAcc.maxX = Math.max(boundsAcc.maxX, wx);
      boundsAcc.maxY = Math.max(boundsAcc.maxY, wy);
    }
  } else if (layer.ty === 2 && layer.refId) {
    const asset = assetsById.get(layer.refId);
    if (asset) {
      const img = resolveImageAsset(asset, onAssetReady);
      const iw = asset.w ?? img?.naturalWidth ?? 128;
      const ih = asset.h ?? img?.naturalHeight ?? 128;
      if (img && typeof ctx.drawImage === 'function') {
        ctx.globalAlpha *= opacity;
        ctx.drawImage(img, 0, 0, iw, ih);
      }
      for (const [cx, cy] of [
        [0, 0],
        [iw, 0],
        [iw, ih],
        [0, ih],
      ] as const) {
        const [wx, wy] = matPoint(worldMat, cx, cy);
        boundsAcc.minX = Math.min(boundsAcc.minX, wx);
        boundsAcc.minY = Math.min(boundsAcc.minY, wy);
        boundsAcc.maxX = Math.max(boundsAcc.maxX, wx);
        boundsAcc.maxY = Math.max(boundsAcc.maxY, wy);
      }
    }
  } else if (layer.ty === 0 && layer.refId) {
    const asset = assetsById.get(layer.refId);
    if (asset && Array.isArray(asset.layers)) {
      const sr = layer.sr ?? 1;
      const st = layer.st ?? 0;
      const preFrame = (localFrame - st) / (Math.abs(sr) > 1e-4 ? sr : 1);
      const pw = layer.w ?? asset.w ?? compiled.json.w;
      const ph = layer.h ?? asset.h ?? compiled.json.h;
      if (typeof ctx.clip === 'function') {
        ctx.beginPath();
        ctx.rect(0, 0, pw, ph);
        ctx.clip();
      }
      ctx.globalAlpha *= opacity;
      renderLayerList(
        ctx,
        asset.layers,
        assetsById,
        preFrame,
        worldMat,
        compiled,
        runtimeColorOverrides,
        runtimeHiddenLayers,
        undefined,
        boundsBySourceId,
        false,
        onAssetReady,
      );
    }
  } else if (layer.ty === 5) {
    const baseDoc = layer.t?.d?.k?.[0]?.s;
    const slot = compiled.textSlots.find((ts) => matchesPattern(layerName, ts.match, layerIdx));
    const text = slot?.text || baseDoc?.t || '';
    const fontSize = slot?.size ?? baseDoc?.s ?? 24;
    const fontFamily = baseDoc?.f || 'Inter, system-ui, sans-serif';
    const baseColor = baseDoc?.fc
      ? normalizeColorArray(baseDoc.fc)
      : ([0.97, 0.98, 0.99, 1] as [number, number, number, number]);
    const effColor = slot?.color
      ? hexToRgba01(slot.color, baseColor)
      : resolveEffectiveColor(
          baseColor,
          'fill',
          layerName,
          'Text',
          compiled,
          ov,
          runtimeColorOverrides,
        );
    if (text) {
      ctx.font = `700 ${fontSize}px ${fontFamily}`;
      ctx.textAlign = baseDoc?.j === 0 ? 'left' : baseDoc?.j === 1 ? 'right' : 'center';
      ctx.textBaseline = 'middle';
      ctx.fillStyle = rgba01ToCss(effColor, opacity);
      ctx.fillText(text, 0, 0);
      const estW =
        typeof ctx.measureText === 'function'
          ? Math.max(fontSize * 1.5, ctx.measureText(text).width)
          : text.length * fontSize * 0.6;
      const estH = fontSize * 1.25;
      const xOff = baseDoc?.j === 0 ? 0 : baseDoc?.j === 1 ? -estW : -estW * 0.5;
      for (const [cx, cy] of [
        [xOff, -estH * 0.5],
        [xOff + estW, -estH * 0.5],
        [xOff + estW, estH * 0.5],
        [xOff, estH * 0.5],
      ] as const) {
        const [wx, wy] = matPoint(worldMat, cx, cy);
        boundsAcc.minX = Math.min(boundsAcc.minX, wx);
        boundsAcc.minY = Math.min(boundsAcc.minY, wy);
        boundsAcc.maxX = Math.max(boundsAcc.maxX, wx);
        boundsAcc.maxY = Math.max(boundsAcc.maxY, wy);
      }
    }
  }
  void layersByInd;
  void overrideByInd;
}

function renderLayerList(
  ctx: CanvasRenderingContext2D,
  layers: LottieLayer[],
  assetsById: Map<string, LottieAsset>,
  frame: number,
  parentWorldMat: Mat2D,
  compiled: LottieCompiledScene,
  runtimeColorOverrides: Record<string, string> | undefined,
  runtimeHiddenLayers: Record<string, boolean> | undefined,
  runtimeLayerTransforms:
    | Record<string, { x?: number; y?: number; scale?: number; rotation?: number }>
    | undefined,
  boundsBySourceId: Record<string, { x: number; y: number; width: number; height: number }>,
  isRootComp: boolean,
  onAssetReady?: () => void,
): void {
  const layersByInd = new Map<number, LottieLayer>();
  const overrideByInd = new Map<number, LottieLayerOverride>();

  layers.forEach((layer, idx) => {
    const ind = layer.ind ?? idx + 1;
    layersByInd.set(ind, layer);
    if (isRootComp) {
      const layerName = layer.nm ?? `Layer ${idx + 1}`;
      const baseOv = compiled.layerOverrides.find((o) => matchesPattern(layer.nm ?? '', o.match, idx));
      const liveOv = runtimeLayerTransforms?.[layerName] ?? runtimeLayerTransforms?.[String(idx)];
      if (baseOv || liveOv) {
        overrideByInd.set(ind, {
          sourceId: baseOv?.sourceId ?? makeLottieVirtualLayerId(idx, layerName),
          match: baseOv?.match ?? layerName,
          ...(baseOv ?? {}),
          ...(liveOv ?? {}),
        });
      }
    }
  });

  // Bodymovin renders from bottom (last index) to top (index 0)
  for (let i = layers.length - 1; i >= 0; i -= 1) {
    const layer = layers[i]!;
    if (layer.hd === true || layer.td === 1) continue;
    const layerName = layer.nm ?? `Layer ${i + 1}`;
    const ind = layer.ind ?? i + 1;
    const ov = isRootComp ? overrideByInd.get(ind) : undefined;
    if (ov?.visible === false) continue;
    if (
      isRootComp &&
      ov?.visible !== true &&
      (runtimeHiddenLayers?.[layerName] === true || runtimeHiddenLayers?.[String(i)] === true)
    ) {
      continue;
    }

    const localFrame = frame + (ov?.timeOffset ?? 0);
    if (localFrame < layer.ip || localFrame > layer.op) continue;
    if (layer.ty === 3) continue; // Null layers hold parent transforms only

    const { mat: layerMat, opacity } = resolveLayerWorldMatrix(
      layer,
      layersByInd,
      localFrame,
      overrideByInd,
    );
    if (opacity <= 1e-3) continue;

    const worldMat = matMul(parentWorldMat, layerMat);
    const ovRotDeg = isRootComp && ov && typeof ov.rotation === 'number' && Number.isFinite(ov.rotation)
      ? ov.rotation
      : 0;
    let boundsWorldMat = worldMat;
    if (isRootComp && Math.abs(ovRotDeg) > 1e-3 && ov) {
      // Compute bounds in the layer's pre-override-rotation frame so Studio's OBB selection box
      // stays tight around the true rotated geometry rather than inflating into an axis-aligned AABB.
      const unrotOverrides = new Map(overrideByInd);
      unrotOverrides.set(ind, { ...ov, rotation: 0 });
      const unrot = resolveLayerWorldMatrix(layer, layersByInd, localFrame, unrotOverrides);
      boundsWorldMat = matMul(parentWorldMat, unrot.mat);
    }
    const boundsAcc = {
      minX: Number.POSITIVE_INFINITY,
      minY: Number.POSITIVE_INFINITY,
      maxX: Number.NEGATIVE_INFINITY,
      maxY: Number.NEGATIVE_INFINITY,
    };

    // Track matte (`tt: 1` alpha, `tt: 2` alpha inverted, `tt: 3/4` luma) using previous layer (`i - 1`)
    const matteLayer =
      layer.tt && layer.tt >= 1 && layer.tt <= 4 && i > 0 ? layers[i - 1] : undefined;
    const scratch =
      matteLayer && typeof ctx.drawImage === 'function'
        ? createScratchCanvas(compiled.json.w, compiled.json.h)
        : null;

    if (matteLayer && scratch) {
      const mRes = resolveLayerWorldMatrix(matteLayer, layersByInd, localFrame, overrideByInd);
      const sctx = scratch.ctx;
      sctx.save();
      sctx.transform(layerMat.a, layerMat.b, layerMat.c, layerMat.d, layerMat.e, layerMat.f);
      renderSingleLayerContent(
        sctx,
        layer,
        i,
        layersByInd,
        overrideByInd,
        assetsById,
        localFrame,
        opacity,
        boundsWorldMat,
        compiled,
        ov,
        runtimeColorOverrides,
        runtimeHiddenLayers,
        boundsBySourceId,
        boundsAcc,
        onAssetReady,
      );
      sctx.restore();

      const matteScratch = createScratchCanvas(compiled.json.w, compiled.json.h);
      if (matteScratch) {
        const mctx = matteScratch.ctx;
        mctx.save();
        mctx.transform(mRes.mat.a, mRes.mat.b, mRes.mat.c, mRes.mat.d, mRes.mat.e, mRes.mat.f);
        const dummyBounds = { minX: 0, minY: 0, maxX: 0, maxY: 0 };
        renderSingleLayerContent(
          mctx,
          matteLayer,
          i - 1,
          layersByInd,
          overrideByInd,
          assetsById,
          localFrame,
          mRes.opacity,
          matMul(parentWorldMat, mRes.mat),
          compiled,
          undefined,
          runtimeColorOverrides,
          runtimeHiddenLayers,
          boundsBySourceId,
          dummyBounds,
          onAssetReady,
        );
        mctx.restore();

        sctx.save();
        sctx.globalCompositeOperation =
          layer.tt === 2 || layer.tt === 4 ? 'destination-out' : 'destination-in';
        sctx.drawImage(matteScratch.canvas, 0, 0);
        sctx.restore();
      }

      ctx.save();
      if (layer.bm && layer.bm > 0) {
        ctx.globalCompositeOperation = blendModeToComposite(layer.bm);
      }
      ctx.drawImage(scratch.canvas, 0, 0);
      ctx.restore();
    } else {
      ctx.save();
      ctx.transform(layerMat.a, layerMat.b, layerMat.c, layerMat.d, layerMat.e, layerMat.f);
      if (layer.bm && layer.bm > 0) {
        ctx.globalCompositeOperation = blendModeToComposite(layer.bm);
      }
      renderSingleLayerContent(
        ctx,
        layer,
        i,
        layersByInd,
        overrideByInd,
        assetsById,
        localFrame,
        opacity,
        boundsWorldMat,
        compiled,
        ov,
        runtimeColorOverrides,
        runtimeHiddenLayers,
        boundsBySourceId,
        boundsAcc,
        onAssetReady,
      );
      ctx.restore();
    }

    if (isRootComp) {
      const sourceId = compiled.sourceIdByLayerIndex[i];
      if (
        sourceId &&
        Number.isFinite(boundsAcc.minX) &&
        Number.isFinite(boundsAcc.minY) &&
        boundsAcc.maxX > boundsAcc.minX &&
        boundsAcc.maxY > boundsAcc.minY
      ) {
        let bx = boundsAcc.minX;
        let by = boundsAcc.minY;
        const bw = Math.max(12, boundsAcc.maxX - boundsAcc.minX);
        const bh = Math.max(12, boundsAcc.maxY - boundsAcc.minY);
        if (Math.abs(ovRotDeg) > 1e-3) {
          const anchor = evalMulti(layer.ks?.a, localFrame, [0, 0]);
          const [pivotX, pivotY] = matPoint(worldMat, anchor[0] ?? 0, anchor[1] ?? 0);
          const cx0 = bx + bw * 0.5;
          const cy0 = by + bh * 0.5;
          const rad = ovRotDeg * DEG_TO_RAD;
          const cos = Math.cos(rad);
          const sin = Math.sin(rad);
          const dx = cx0 - pivotX;
          const dy = cy0 - pivotY;
          const rotCx = pivotX + dx * cos - dy * sin;
          const rotCy = pivotY + dx * sin + dy * cos;
          bx = rotCx - bw * 0.5;
          by = rotCy - bh * 0.5;
        }
        const box = { x: bx, y: by, width: bw, height: bh };
        boundsBySourceId[sourceId] = box;
        if (!layer._dwSourceId) {
          const vid = makeLottieVirtualLayerId(i, layer.nm ?? `Layer ${i + 1}`);
          if (vid !== sourceId && !boundsBySourceId[vid]) {
            boundsBySourceId[vid] = box;
          }
        }
      }
    }
  }
}

export function renderLottieFrame(
  ctx: CanvasRenderingContext2D,
  opts: RenderLottieOptions,
): RenderLottieResult {
  const { compiled, frame, width, height, dpr, mode } = opts;
  const doc: LottieJson = compiled.json;
  const cssW = Math.max(1, width / Math.max(1, dpr));
  const cssH = Math.max(1, height / Math.max(1, dpr));
  const compTransform = computeCompTransform(doc.w, doc.h, cssW, cssH, compiled.playback.fit);
  const boundsBySourceId: Record<string, { x: number; y: number; width: number; height: number }> = {};

  ctx.save();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);

  // Stage backdrop
  const bg = compiled.playback.background;
  if (bg && bg !== 'transparent' && bg !== 'none') {
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, cssW, cssH);
  }

  // Subtle composition frame & grid in Design mode
  if (mode === 'design' && compiled.playback.showGuides) {
    const cx = compTransform.offsetX;
    const cy = compTransform.offsetY;
    const cw = doc.w * compTransform.scaleX;
    const ch = doc.h * compTransform.scaleY;

    ctx.strokeStyle = 'rgba(148, 163, 184, 0.08)';
    ctx.lineWidth = 1;
    const step = Math.max(24, Math.round(cw / 8));
    for (let x = cx + step; x < cx + cw; x += step) {
      ctx.beginPath();
      ctx.moveTo(x, cy);
      ctx.lineTo(x, cy + ch);
      ctx.stroke();
    }
    for (let y = cy + step; y < cy + ch; y += step) {
      ctx.beginPath();
      ctx.moveTo(cx, y);
      ctx.lineTo(cx + cw, y);
      ctx.stroke();
    }

    ctx.strokeStyle = 'rgba(82, 255, 216, 0.24)';
    ctx.lineWidth = 1;
    ctx.strokeRect(cx + 0.5, cy + 0.5, Math.max(1, cw - 1), Math.max(1, ch - 1));
  }

  // Composition space transform
  ctx.save();
  ctx.translate(compTransform.offsetX, compTransform.offsetY);
  ctx.scale(compTransform.scaleX, compTransform.scaleY);

  // Clip strictly to Lottie composition viewport
  if (typeof ctx.clip === 'function') {
    ctx.beginPath();
    ctx.rect(0, 0, doc.w, doc.h);
    ctx.clip();
  }

  const rootWorldMat: Mat2D = {
    a: compTransform.scaleX,
    b: 0,
    c: 0,
    d: compTransform.scaleY,
    e: compTransform.offsetX,
    f: compTransform.offsetY,
  };

  const assetsById = new Map<string, LottieAsset>();
  for (const a of doc.assets ?? []) {
    if (a && a.id) assetsById.set(a.id, a);
  }

  renderLayerList(
    ctx,
    doc.layers,
    assetsById,
    frame,
    rootWorldMat,
    compiled,
    opts.runtimeColorOverrides,
    opts.runtimeHiddenLayers,
    opts.runtimeLayerTransforms,
    boundsBySourceId,
    true,
    opts.onAssetReady,
  );

  ctx.restore();

  // Subtle bottom-left corner frame pill in Design mode (stays clear of Studio's top Stage nav pill)
  if (mode === 'design' && compiled.playback.showGuides) {
    const label = `${doc.nm ?? 'Lottie'} · f${Math.round(frame)}/${Math.round(doc.op)} · ${doc.fr}fps`;
    ctx.font = '600 10px ui-monospace, SFMono-Regular, monospace';
    const tw = typeof ctx.measureText === 'function' ? ctx.measureText(label).width : label.length * 6;
    const px = compTransform.offsetX + (doc.w * compTransform.scaleX - (tw + 16)) / 2;
    const py = compTransform.offsetY + 60;
    ctx.fillStyle = 'rgba(10, 15, 30, 0.72)';
    if (typeof ctx.roundRect === 'function') {
      ctx.beginPath();
      ctx.roundRect(px, py, tw + 16, 20, 6);
      ctx.fill();
    } else {
      ctx.fillRect(px, py, tw + 16, 20);
    }
    ctx.fillStyle = '#94a3b8';
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillText(label, px + 8, py + 10.5);
  }

  ctx.restore();
  return { boundsBySourceId, compTransform };
}
