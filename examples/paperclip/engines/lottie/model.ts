// Pure leaf module for `custom/lottie`: Bodymovin Lottie JSON types, cubic-bezier keyframe
// evaluator, `.lottie` (dotLottie ZIP) unpacker, SVG-to-Lottie path parser, and declarative
// Paperclip `.pc` -> standard Bodymovin Lottie JSON compiler.
//
// Wall 24b pure: imports neither `./engine` nor `./controller`, zero external imports, zero DOM globals.

export interface LottieSceneNode {
  id: string;
  sourceId: string;
  tag: string;
  name?: string;
  args: Record<string, unknown>;
  styles?: Record<string, unknown>;
  text?: string;
  children: LottieSceneNode[];
}

export interface LottieSceneLike {
  nodes: LottieSceneNode[];
  tokens: Record<string, unknown>;
  drivers: Record<string, number>;
  variants: Record<string, boolean | string>;
  params: Record<string, unknown>;
  byTag: (tag: string) => LottieSceneNode[];
  firstTag: (tag: string) => LottieSceneNode | undefined;
}

export interface LottieBezierPoint {
  x: number | number[];
  y: number | number[];
}

export interface LottieKeyframe<T = number[]> {
  t: number;
  s?: T;
  e?: T;
  i?: LottieBezierPoint;
  o?: LottieBezierPoint;
  h?: number;
  to?: number[];
  ti?: number[];
}

export interface LottieAnimatable<T = number | number[]> {
  a?: number;
  k: T | LottieKeyframe<T extends number ? number[] : T>[];
  s?: boolean;
  x?: LottieAnimatable<number>;
  y?: LottieAnimatable<number>;
}

export interface LottieBezierShape {
  c?: boolean;
  v: Array<[number, number]>;
  i: Array<[number, number]>;
  o: Array<[number, number]>;
}

export interface LottieTransform {
  a?: LottieAnimatable<number[]>;
  p?: LottieAnimatable<number[]>;
  s?: LottieAnimatable<number[]>;
  r?: LottieAnimatable<number>;
  o?: LottieAnimatable<number>;
  sk?: LottieAnimatable<number>;
  sa?: LottieAnimatable<number>;
}

export interface LottieDashItem {
  n?: string;
  v?: LottieAnimatable<number>;
}

export interface LottieShapeItem {
  ty: string;
  nm?: string;
  hd?: boolean;
  // Group
  it?: LottieShapeItem[];
  // Rect / Trim / Gradient start
  p?: LottieAnimatable<number[]>;
  s?: LottieAnimatable<number | number[]>;
  r?: LottieAnimatable<number>;
  // Ellipse
  // (uses p, s)
  // Polystar
  sy?: number; // 1 = star, 2 = polygon
  pt?: LottieAnimatable<number>;
  or?: LottieAnimatable<number>;
  ir?: LottieAnimatable<number>;
  os?: LottieAnimatable<number>;
  is?: LottieAnimatable<number>;
  // Path
  ks?: LottieAnimatable<LottieBezierShape>;
  // Fill / Stroke
  c?: LottieAnimatable<number | number[]>;
  o?: LottieAnimatable<number>;
  w?: LottieAnimatable<number>;
  lc?: number; // 1 butt, 2 round, 3 square
  lj?: number; // 1 miter, 2 round, 3 bevel
  ml?: number;
  d?: LottieDashItem[];
  // Gradient Fill / Stroke / Trim end
  t?: number; // 1 linear, 2 radial
  e?: LottieAnimatable<number | number[]>; // end point or trim end
  g?: { p: number; k: LottieAnimatable<number[]> };
  // Trim path
  m?: number; // 1 simultaneous, 2 individually
  // Transform (ty === 'tr')
  a?: LottieAnimatable<number[]>;
  sk?: LottieAnimatable<number>;
  sa?: LottieAnimatable<number>;
  // Repeater
  tr?: LottieTransform & {
    so?: LottieAnimatable<number>;
    eo?: LottieAnimatable<number>;
  };
  // Direction
  d_dir?: number;
}

export interface LottieMask {
  mode?: string; // 'a' add, 's' subtract, 'i' intersect, 'n' none
  inv?: boolean;
  pt?: LottieAnimatable<LottieBezierShape>;
  o?: LottieAnimatable<number>;
  nm?: string;
}

export interface LottieTextDocument {
  t: string;
  s?: number;
  f?: string;
  fc?: number[];
  sc?: number[];
  sw?: number;
  j?: number; // 0 left, 1 right, 2 center
  lh?: number;
  tr?: number;
}

export interface LottieTextData {
  d?: {
    k?: Array<{ t: number; s: LottieTextDocument }>;
  };
}

export interface LottieLayer {
  ddd?: number;
  ind?: number;
  ty: number; // 0 precomp, 1 solid, 2 image, 3 null, 4 shape, 5 text
  nm?: string;
  hd?: boolean;
  parent?: number;
  sr?: number;
  st?: number;
  ip: number;
  op: number;
  bm?: number;
  tt?: number; // 1 alpha, 2 alpha inv, 3 luma, 4 luma inv
  td?: number; // 1 = matte source layer
  ks?: LottieTransform;
  shapes?: LottieShapeItem[];
  masksProperties?: LottieMask[];
  // Solid
  sc?: string;
  sw?: number;
  sh?: number;
  // Precomp / Image
  refId?: string;
  w?: number;
  h?: number;
  // Text
  t?: LottieTextData;
  // Dotwork extension metadata (stripped on clean Bodymovin export if desired)
  _dwSourceId?: string;
}

export interface LottieAsset {
  id: string;
  w?: number;
  h?: number;
  u?: string;
  p?: string;
  e?: number;
  layers?: LottieLayer[];
}

export interface LottieMarker {
  cm: string;
  tm: number;
  dr: number;
}

export interface LottieJson {
  v?: string;
  fr: number;
  ip: number;
  op: number;
  w: number;
  h: number;
  nm?: string;
  ddd?: number;
  assets?: LottieAsset[];
  layers: LottieLayer[];
  markers?: LottieMarker[];
}

export interface DotLottieAnimationEntry {
  id: string;
  name: string;
  data: LottieJson;
}

export type LottieLoopMode = 'loop' | 'bounce' | 'once';
export type LottieDirection = 'forward' | 'reverse';
export type LottieFitMode = 'contain' | 'cover' | 'fill';
export type LottieColorTarget = 'all' | 'fill' | 'stroke';

export interface LottieColorSlotRule {
  sourceId: string;
  match: string;
  color: string;
  opacity?: number;
  target: LottieColorTarget;
}

export interface LottieLayerOverride {
  sourceId: string;
  match: string;
  x?: number;
  y?: number;
  scale?: number;
  rotation?: number;
  opacity?: number;
  visible?: boolean;
  replace?: boolean;
  fill?: string;
  stroke?: string;
  strokeWidth?: number;
  timeOffset?: number;
}

export const LOTTIE_VIRTUAL_LAYER_PREFIX = 'lottie-layer:';

export function makeLottieVirtualLayerId(index: number, name: string): string {
  return `${LOTTIE_VIRTUAL_LAYER_PREFIX}${index}:${name}`;
}

export function parseLottieVirtualLayerId(id: string): { index: number; name: string } | null {
  if (!id.startsWith(LOTTIE_VIRTUAL_LAYER_PREFIX)) return null;
  const rest = id.slice(LOTTIE_VIRTUAL_LAYER_PREFIX.length);
  const sep = rest.indexOf(':');
  if (sep < 0) return null;
  const idx = Number(rest.slice(0, sep));
  if (!Number.isInteger(idx) || idx < 0) return null;
  return { index: idx, name: rest.slice(sep + 1) };
}

export interface LottieTextSlotRule {
  sourceId: string;
  match: string;
  text: string;
  color?: string;
  size?: number;
}

export interface LottiePlaybackConfig {
  src: string;
  playing: boolean;
  progress: number; // 0..1 design-mode scrub / initial frame
  speed: number;
  loopMode: LottieLoopMode;
  direction: LottieDirection;
  marker: string;
  fit: LottieFitMode;
  background: string;
  showGuides: boolean;
}

export interface LottieLayerSummary {
  index: number;
  ind: number;
  name: string;
  type: number;
  typeLabel: string;
  visible: boolean;
  inFrame: number;
  outFrame: number;
  sourceId?: string;
  colors: string[];
}

export interface LottieCompiledScene {
  json: LottieJson;
  playback: LottiePlaybackConfig;
  colorSlots: LottieColorSlotRule[];
  layerOverrides: LottieLayerOverride[];
  textSlots: LottieTextSlotRule[];
  sourceIdByLayerIndex: Record<number, string>;
  layers: LottieLayerSummary[];
  palette: string[];
  markers: LottieMarker[];
  durationSeconds: number;
  totalFrames: number;
}

export interface LottieEngineState {
  compiled: LottieCompiledScene;
  loadedPresets: Record<string, LottieJson>;
  activeSrc: string;
  runtimeSrcOverride: string | null;
  customJson: LottieJson | null;
  customName: string | null;
  loadedPackEntries: DotLottieAnimationEntry[];
  externalCache: Record<string, LottieJson>;
  externalPending: Record<string, boolean>;
  externalErrors: Record<string, string>;
  scrubTimeSeconds: number | null;
  lastFrame: number;
  layerBounds: Record<string, { x: number; y: number; width: number; height: number }>;
  runtimeColorOverrides: Record<string, string>;
  runtimeHiddenLayers: Record<string, boolean>;
  runtimeLayerTransforms: Record<string, { x?: number; y?: number; scale?: number; rotation?: number }>;
  dragBaseline: Record<string, { x: number; y: number; scale: number; rotation: number }>;
  runtimeProgressOverride: number | null;
  runtimePlayingOverride: boolean | null;
  runtimeSpeedOverride: number | null;
  runtimeLoopOverride: LottieLoopMode | null;
  runtimeDirectionOverride: LottieDirection | null;
  runtimeMarkerOverride: string | null;
  sceneKey: string;
  pcNodesKey?: string;
  invalidate?: () => void;
}

// ---------------------------------------------------------------------------
// Primitive helpers
// ---------------------------------------------------------------------------

export function num(v: unknown, fallback: number): number {
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  if (typeof v === 'string') {
    const n = Number.parseFloat(v.trim());
    if (Number.isFinite(n)) return n;
  }
  return fallback;
}

export function bool(v: unknown, fallback: boolean): boolean {
  if (typeof v === 'boolean') return v;
  if (typeof v === 'string') {
    const lower = v.trim().toLowerCase();
    if (lower === 'true' || lower === '1') return true;
    if (lower === 'false' || lower === '0') return false;
  }
  return fallback;
}

export function str(v: unknown, fallback: string): string {
  return typeof v === 'string' && v.trim().length > 0 ? v.trim() : fallback;
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

export function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

export function hexToRgba01(input: string, fallback: [number, number, number, number] = [1, 1, 1, 1]): [number, number, number, number] {
  const s = input.trim();
  if (s === 'transparent' || s === 'none') return [0, 0, 0, 0];
  if (s.startsWith('#')) {
    const hex = s.slice(1);
    if (hex.length === 3) {
      const r = parseInt(hex[0]! + hex[0]!, 16);
      const g = parseInt(hex[1]! + hex[1]!, 16);
      const b = parseInt(hex[2]! + hex[2]!, 16);
      if (Number.isFinite(r + g + b)) return [r / 255, g / 255, b / 255, 1];
    } else if (hex.length === 6 || hex.length === 8) {
      const r = parseInt(hex.slice(0, 2), 16);
      const g = parseInt(hex.slice(2, 4), 16);
      const b = parseInt(hex.slice(4, 6), 16);
      const a = hex.length === 8 ? parseInt(hex.slice(6, 8), 16) / 255 : 1;
      if (Number.isFinite(r + g + b + a)) return [r / 255, g / 255, b / 255, a];
    }
  }
  const rgbaMatch = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/i.exec(s);
  if (rgbaMatch) {
    return [
      clamp(Number(rgbaMatch[1]) / 255, 0, 1),
      clamp(Number(rgbaMatch[2]) / 255, 0, 1),
      clamp(Number(rgbaMatch[3]) / 255, 0, 1),
      rgbaMatch[4] !== undefined ? clamp(Number(rgbaMatch[4]), 0, 1) : 1,
    ];
  }
  return fallback;
}

export function normalizeColorArray(arr: number[]): [number, number, number, number] {
  const r0 = arr[0] ?? 0;
  const g0 = arr[1] ?? 0;
  const b0 = arr[2] ?? 0;
  const a0 = arr[3] ?? 1;
  const scale = r0 > 1.001 || g0 > 1.001 || b0 > 1.001 ? 1 / 255 : 1;
  return [
    clamp(r0 * scale, 0, 1),
    clamp(g0 * scale, 0, 1),
    clamp(b0 * scale, 0, 1),
    a0 > 1.001 ? clamp(a0 / 255, 0, 1) : clamp(a0, 0, 1),
  ];
}

export function rgba01ToHex(rgba: readonly number[]): string {
  const [r, g, b] = normalizeColorArray([...rgba]);
  const toHex = (c: number) => Math.round(clamp(c, 0, 1) * 255).toString(16).padStart(2, '0');
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function rgba01ToCss(rgba: readonly number[], opacityMultiplier = 1): string {
  const [r, g, b, a] = normalizeColorArray([...rgba]);
  const alpha = clamp(a * opacityMultiplier, 0, 1);
  return `rgba(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}, ${alpha.toFixed(4)})`;
}

// ---------------------------------------------------------------------------
// Cubic Bezier Easing & Bodymovin Keyframe Evaluator
// ---------------------------------------------------------------------------

function cubicBezierSample(a: number, b: number, t: number): number {
  const u = 1 - t;
  return 3 * u * u * t * a + 3 * u * t * t * b + t * t * t;
}

function cubicBezierSlope(a: number, b: number, t: number): number {
  const u = 1 - t;
  return 3 * u * u * a + 6 * u * t * (b - a) + 3 * t * t * (1 - b);
}

/** Solve Bodymovin cubic-bezier easing curve `(0,0) -> (ox,oy) -> (ix,iy) -> (1,1)`. */
export function solveCubicBezier(ox: number, oy: number, ix: number, iy: number, x: number): number {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  if (Math.abs(ox - oy) < 1e-5 && Math.abs(ix - iy) < 1e-5) return x;
  let t = x;
  for (let iter = 0; iter < 8; iter += 1) {
    const err = cubicBezierSample(ox, ix, t) - x;
    if (Math.abs(err) < 1e-6) break;
    const d = cubicBezierSlope(ox, ix, t);
    if (Math.abs(d) < 1e-6) break;
    t = clamp(t - err / d, 0, 1);
  }
  // Bisection fallback for steep curves
  let lo = 0;
  let hi = 1;
  let err = cubicBezierSample(ox, ix, t) - x;
  if (Math.abs(err) > 1e-4) {
    t = x;
    for (let iter = 0; iter < 16; iter += 1) {
      err = cubicBezierSample(ox, ix, t) - x;
      if (Math.abs(err) < 1e-5) break;
      if (err < 0) lo = t;
      else hi = t;
      t = (lo + hi) * 0.5;
    }
  }
  return cubicBezierSample(oy, iy, t);
}

function bezierComponent(pt: LottieBezierPoint | undefined, axis: 'x' | 'y', idx: number, fallback: number): number {
  if (!pt) return fallback;
  const raw = pt[axis];
  if (typeof raw === 'number' && Number.isFinite(raw)) return raw;
  if (Array.isArray(raw)) {
    const val = raw[Math.min(idx, raw.length - 1)];
    if (typeof val === 'number' && Number.isFinite(val)) return val;
  }
  return fallback;
}

function isKeyframeArray(k: unknown): k is LottieKeyframe<unknown>[] {
  if (!Array.isArray(k) || k.length === 0) return false;
  const first = k[0];
  return Boolean(first && typeof first === 'object' && 't' in (first as Record<string, unknown>));
}

function evalKeyframesNumeric(kfs: LottieKeyframe<number[]>[], frame: number, fallback: number[]): number[] {
  if (kfs.length === 0) return fallback;
  const first = kfs[0]!;
  if (frame <= first.t) {
    return Array.isArray(first.s) ? [...first.s] : fallback;
  }
  const last = kfs[kfs.length - 1]!;
  if (frame >= last.t) {
    if (Array.isArray(last.s)) return [...last.s];
    if (kfs.length >= 2 && Array.isArray(kfs[kfs.length - 2]?.e)) {
      return [...kfs[kfs.length - 2]!.e!];
    }
    return fallback;
  }
  for (let i = 0; i < kfs.length - 1; i += 1) {
    const kf = kfs[i]!;
    const next = kfs[i + 1]!;
    if (frame >= kf.t && frame <= next.t) {
      const start = Array.isArray(kf.s) ? kf.s : fallback;
      if (kf.h === 1 || next.t <= kf.t) return [...start];
      const end = Array.isArray(kf.e) ? kf.e : Array.isArray(next.s) ? next.s : start;
      const u = clamp((frame - kf.t) / (next.t - kf.t), 0, 1);

      // Spatial Bezier curve for 2D/3D positions if `to` / `ti` are present and non-zero
      const hasSpatial =
        start.length >= 2 &&
        end.length >= 2 &&
        Array.isArray(kf.to) &&
        Array.isArray(kf.ti) &&
        (Math.abs(kf.to[0] ?? 0) > 1e-4 ||
          Math.abs(kf.to[1] ?? 0) > 1e-4 ||
          Math.abs(kf.ti[0] ?? 0) > 1e-4 ||
          Math.abs(kf.ti[1] ?? 0) > 1e-4);

      if (hasSpatial) {
        const ox = bezierComponent(kf.o, 'x', 0, 0);
        const oy = bezierComponent(kf.o, 'y', 0, 0);
        const ix = bezierComponent(kf.i, 'x', 0, 1);
        const iy = bezierComponent(kf.i, 'y', 0, 1);
        const t = solveCubicBezier(ox, oy, ix, iy, u);
        const inv = 1 - t;
        const dims = Math.max(start.length, end.length);
        const out: number[] = [];
        for (let d = 0; d < dims; d += 1) {
          const p0 = start[d] ?? 0;
          const p3 = end[d] ?? p0;
          const p1 = p0 + (kf.to![d] ?? 0);
          const p2 = p3 + (kf.ti![d] ?? 0);
          out.push(
            inv * inv * inv * p0 +
              3 * inv * inv * t * p1 +
              3 * inv * t * t * p2 +
              t * t * t * p3,
          );
        }
        return out;
      }

      const dims = Math.max(start.length, end.length);
      const out: number[] = [];
      for (let d = 0; d < dims; d += 1) {
        const ox = bezierComponent(kf.o, 'x', d, 0);
        const oy = bezierComponent(kf.o, 'y', d, 0);
        const ix = bezierComponent(kf.i, 'x', d, 1);
        const iy = bezierComponent(kf.i, 'y', d, 1);
        const eased = solveCubicBezier(ox, oy, ix, iy, u);
        const sVal = start[d] ?? 0;
        const eVal = end[d] ?? sVal;
        out.push(lerp(sVal, eVal, eased));
      }
      return out;
    }
  }
  return fallback;
}

export function evalNumber(prop: LottieAnimatable<number | number[]> | undefined, frame: number, fallback: number): number {
  if (!prop) return fallback;
  if (typeof prop.k === 'number' && Number.isFinite(prop.k)) return prop.k;
  if (Array.isArray(prop.k)) {
    if (isKeyframeArray(prop.k)) {
      const res = evalKeyframesNumeric(prop.k as LottieKeyframe<number[]>[], frame, [fallback]);
      return res[0] ?? fallback;
    }
    const first = (prop.k as unknown[])[0];
    if (typeof first === 'number' && Number.isFinite(first)) return first;
  }
  return fallback;
}

export function evalMulti(prop: LottieAnimatable<number | number[]> | undefined, frame: number, fallback: number[]): number[] {
  if (!prop) return [...fallback];
  // Separated X / Y dimensions (common in After Effects position tracks)
  if (prop.s === true && (prop.x || prop.y)) {
    return [
      evalNumber(prop.x, frame, fallback[0] ?? 0),
      evalNumber(prop.y, frame, fallback[1] ?? 0),
    ];
  }
  if (typeof prop.k === 'number') return [prop.k, prop.k];
  if (Array.isArray(prop.k)) {
    if (isKeyframeArray(prop.k)) {
      return evalKeyframesNumeric(prop.k as LottieKeyframe<number[]>[], frame, fallback);
    }
    return (prop.k as number[]).map((n, i) => (typeof n === 'number' && Number.isFinite(n) ? n : (fallback[i] ?? 0)));
  }
  return [...fallback];
}

export function evalColor(
  prop: LottieAnimatable<number | number[]> | undefined,
  frame: number,
  fallback: [number, number, number, number] = [1, 1, 1, 1],
): [number, number, number, number] {
  const raw = evalMulti(prop, frame, fallback);
  return normalizeColorArray(raw);
}

function unwrapBezierShape(raw: unknown): LottieBezierShape | null {
  if (!raw) return null;
  if (Array.isArray(raw)) {
    return unwrapBezierShape(raw[0]);
  }
  if (typeof raw === 'object') {
    const obj = raw as Partial<LottieBezierShape>;
    if (Array.isArray(obj.v) && Array.isArray(obj.i) && Array.isArray(obj.o)) {
      return {
        c: Boolean(obj.c),
        v: obj.v as Array<[number, number]>,
        i: obj.i as Array<[number, number]>,
        o: obj.o as Array<[number, number]>,
      };
    }
  }
  return null;
}

export function evalShape(prop: LottieAnimatable<LottieBezierShape> | undefined, frame: number): LottieBezierShape | null {
  if (!prop) return null;
  if (!Array.isArray(prop.k)) {
    return unwrapBezierShape(prop.k);
  }
  if (!isKeyframeArray(prop.k)) {
    return unwrapBezierShape(prop.k);
  }
  const kfs = prop.k as unknown as LottieKeyframe<LottieBezierShape[]>[];
  if (kfs.length === 0) return null;
  if (frame <= kfs[0]!.t) return unwrapBezierShape(kfs[0]!.s);
  const last = kfs[kfs.length - 1]!;
  if (frame >= last.t) {
    return unwrapBezierShape(last.s) ?? (kfs.length >= 2 ? unwrapBezierShape(kfs[kfs.length - 2]!.e) : null);
  }
  for (let i = 0; i < kfs.length - 1; i += 1) {
    const kf = kfs[i]!;
    const next = kfs[i + 1]!;
    if (frame >= kf.t && frame <= next.t) {
      const sShape = unwrapBezierShape(kf.s);
      if (!sShape) return null;
      if (kf.h === 1 || next.t <= kf.t) return sShape;
      const eShape = unwrapBezierShape(kf.e) ?? unwrapBezierShape(next.s);
      if (!eShape || eShape.v.length !== sShape.v.length) return sShape;
      const u = clamp((frame - kf.t) / (next.t - kf.t), 0, 1);
      const ox = bezierComponent(kf.o, 'x', 0, 0);
      const oy = bezierComponent(kf.o, 'y', 0, 0);
      const ix = bezierComponent(kf.i, 'x', 0, 1);
      const iy = bezierComponent(kf.i, 'y', 0, 1);
      const t = solveCubicBezier(ox, oy, ix, iy, u);
      const v: Array<[number, number]> = [];
      const inp: Array<[number, number]> = [];
      const outp: Array<[number, number]> = [];
      for (let p = 0; p < sShape.v.length; p += 1) {
        const sv = sShape.v[p]!;
        const ev = eShape.v[p]!;
        const si = sShape.i[p] ?? [0, 0];
        const ei = eShape.i[p] ?? [0, 0];
        const so = sShape.o[p] ?? [0, 0];
        const eo = eShape.o[p] ?? [0, 0];
        v.push([lerp(sv[0], ev[0], t), lerp(sv[1], ev[1], t)]);
        inp.push([lerp(si[0], ei[0], t), lerp(si[1], ei[1], t)]);
        outp.push([lerp(so[0], eo[0], t), lerp(so[1], eo[1], t)]);
      }
      return { c: sShape.c, v, i: inp, o: outp };
    }
  }
  return unwrapBezierShape(last.s);
}

// ---------------------------------------------------------------------------
// Parsing Standard Lottie JSON & `.lottie` (dotLottie ZIP) Archives
// ---------------------------------------------------------------------------

export function parseLottieJson(raw: unknown): LottieJson | null {
  let obj: unknown = raw;
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    try {
      obj = JSON.parse(trimmed);
    } catch {
      return null;
    }
  }
  if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return null;
  const r = obj as Record<string, unknown>;
  if (!Array.isArray(r.layers)) return null;
  const fr = num(r.fr, 60);
  const ip = num(r.ip, 0);
  const op = Math.max(ip + 1, num(r.op, 120));
  const w = Math.max(1, num(r.w, 512));
  const h = Math.max(1, num(r.h, 512));
  return {
    v: typeof r.v === 'string' ? r.v : '5.12.2',
    fr: fr > 0 ? fr : 60,
    ip,
    op,
    w,
    h,
    nm: typeof r.nm === 'string' ? r.nm : 'Lottie Composition',
    ddd: num(r.ddd, 0),
    assets: Array.isArray(r.assets) ? (r.assets as LottieAsset[]) : [],
    layers: r.layers as LottieLayer[],
    markers: Array.isArray(r.markers) ? (r.markers as LottieMarker[]) : [],
  };
}

async function inflateRawBytes(
  compressed: Uint8Array,
  maxBytes = 32 * 1024 * 1024,
): Promise<Uint8Array> {
  if (typeof DecompressionStream !== 'undefined') {
    const ds = new DecompressionStream('deflate-raw');
    const writer = ds.writable.getWriter();
    const reader = ds.readable.getReader();
    // Read concurrently with writing so large payloads (> 16-64 KB) never hit backpressure deadlock.
    const writePromise = (async () => {
      try {
        await writer.write(compressed as unknown as BufferSource);
        await writer.close();
      } catch (err) {
        await reader.cancel(err).catch(() => {});
        throw err;
      }
    })();
    const readPromise = (async () => {
      const chunks: Uint8Array[] = [];
      let total = 0;
      while (true) {
        const { value, done } = await reader.read();
        if (done) break;
        if (value) {
          total += value.byteLength;
          if (total > maxBytes) {
            const limitErr = new Error('Decompressed .lottie entry exceeds 32 MiB limit');
            await reader.cancel(limitErr).catch(() => {});
            await writer.abort(limitErr).catch(() => {});
            throw limitErr;
          }
          chunks.push(value);
        }
      }
      const out = new Uint8Array(total);
      let offset = 0;
      for (const c of chunks) {
        out.set(c, offset);
        offset += c.byteLength;
      }
      return out;
    })();
    const [, out] = await Promise.all([writePromise, readPromise]);
    return out;
  }
  throw new Error('Deflate decompression requires Web DecompressionStream');
}

/**
 * Pure zero-dependency `.lottie` (dotLottie ZIP) unpacker.
 * Supports both Stored (method 0) and Deflate (method 8) ZIP entries, reads `manifest.json`
 * (dotLottie v1 & v2), and returns every valid Bodymovin animation inside the archive.
 */
export async function unpackDotLottie(
  bytes: Uint8Array,
  options?: { maxEntryBytes?: number; maxTotalBytes?: number; maxEntries?: number },
): Promise<DotLottieAnimationEntry[]> {
  if (bytes.byteLength < 22) return [];
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  // Locate End of Central Directory (0x06054b50) with exact comment-length verification
  let eocdOffset = -1;
  const minOffset = Math.max(0, bytes.byteLength - 65557);
  for (let i = bytes.byteLength - 22; i >= minOffset; i -= 1) {
    if (dv.getUint32(i, true) === 0x06054b50) {
      const commentLen = dv.getUint16(i + 20, true);
      if (i + 22 + commentLen === bytes.byteLength) {
        eocdOffset = i;
        break;
      }
    }
  }
  if (eocdOffset < 0) return [];

  const MAX_ENTRIES = options?.maxEntries ?? 256;
  const MAX_ENTRY_BYTES = options?.maxEntryBytes ?? 32 * 1024 * 1024;
  const MAX_TOTAL_BYTES = options?.maxTotalBytes ?? 64 * 1024 * 1024;
  const totalEntries = Math.min(dv.getUint16(eocdOffset + 10, true), MAX_ENTRIES);
  const cdOffset = dv.getUint32(eocdOffset + 16, true);
  if (cdOffset >= bytes.byteLength) return [];
  const decoder = new TextDecoder('utf-8');
  const files = new Map<string, Uint8Array>();
  let totalUncompressed = 0;

  let pos = cdOffset;
  for (let i = 0; i < totalEntries && pos + 46 <= bytes.byteLength; i += 1) {
    if (dv.getUint32(pos, true) !== 0x02014b50) break;
    const method = dv.getUint16(pos + 10, true);
    const compSize = dv.getUint32(pos + 20, true);
    const uncompSize = dv.getUint32(pos + 24, true);
    const nameLen = dv.getUint16(pos + 28, true);
    const extraLen = dv.getUint16(pos + 30, true);
    const commentLen = dv.getUint16(pos + 32, true);
    const localHeaderOffset = dv.getUint32(pos + 42, true);
    if (pos + 46 + nameLen > bytes.byteLength) break;
    const name = decoder.decode(bytes.subarray(pos + 46, pos + 46 + nameLen));
    pos += 46 + nameLen + extraLen + commentLen;

    if (name.endsWith('/') || !name.toLowerCase().endsWith('.json')) continue;
    if (localHeaderOffset + 30 > bytes.byteLength) continue;
    if (dv.getUint32(localHeaderOffset, true) !== 0x04034b50) continue;
    const localNameLen = dv.getUint16(localHeaderOffset + 26, true);
    const localExtraLen = dv.getUint16(localHeaderOffset + 28, true);
    const dataStart = localHeaderOffset + 30 + localNameLen + localExtraLen;
    if (dataStart > bytes.byteLength || dataStart + compSize > bytes.byteLength) continue;
    if (uncompSize > MAX_ENTRY_BYTES) continue;
    const remainingBudget = MAX_TOTAL_BYTES - totalUncompressed;
    if (remainingBudget <= 0) break;
    const entryBudget = Math.min(MAX_ENTRY_BYTES, remainingBudget);
    const rawSlice = bytes.subarray(dataStart, dataStart + compSize);
    if (method === 0) {
      if (rawSlice.byteLength > entryBudget) continue;
      totalUncompressed += rawSlice.byteLength;
      files.set(name, rawSlice);
    } else if (method === 8) {
      try {
        const inflated = await inflateRawBytes(rawSlice, entryBudget);
        totalUncompressed += inflated.byteLength;
        files.set(name, inflated);
      } catch {
        // Ignore entries that fail inflate or exceed size limits
      }
    }
  }

  const out: DotLottieAnimationEntry[] = [];
  const manifestBytes = files.get('manifest.json');
  const seenPaths = new Set<string>();

  if (manifestBytes) {
    try {
      const manifest = JSON.parse(decoder.decode(manifestBytes)) as {
        animations?: Array<{ id?: string; name?: string }>;
      };
      for (const anim of manifest.animations ?? []) {
        const id = typeof anim.id === 'string' ? anim.id : '';
        if (!id) continue;
        const candidates = [`animations/${id}.json`, `a/${id}.json`, `${id}.json`];
        for (const cand of candidates) {
          const buf = files.get(cand);
          if (!buf) continue;
          const parsed = parseLottieJson(decoder.decode(buf));
          if (parsed) {
            seenPaths.add(cand);
            out.push({ id, name: anim.name ?? parsed.nm ?? id, data: parsed });
          }
          break;
        }
      }
    } catch {
      // Fall back to scanning JSON entries
    }
  }

  for (const [name, buf] of files.entries()) {
    if (seenPaths.has(name) || !name.toLowerCase().endsWith('.json') || name === 'manifest.json') {
      continue;
    }
    const parsed = parseLottieJson(decoder.decode(buf));
    if (parsed) {
      const id = name.replace(/^.*\//, '').replace(/\.json$/i, '');
      out.push({ id, name: parsed.nm ?? id, data: parsed });
    }
  }

  return out;
}

export function decodeBase64Bytes(b64: string): Uint8Array {
  const clean = b64.replace(/\s+/g, '');
  if (typeof atob === 'function') {
    const bin = atob(clean);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i += 1) out[i] = bin.charCodeAt(i);
    return out;
  }
  // Pure fallback for non-browser JS runtimes
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const lookup = new Uint8Array(128).fill(255);
  for (let i = 0; i < alphabet.length; i += 1) lookup[alphabet.charCodeAt(i)] = i;
  const pad = clean.endsWith('==') ? 2 : clean.endsWith('=') ? 1 : 0;
  const outLen = Math.floor((clean.length * 3) / 4) - pad;
  const out = new Uint8Array(outLen);
  let p = 0;
  for (let i = 0; i < clean.length; i += 4) {
    const a = lookup[clean.charCodeAt(i)] ?? 0;
    const b = lookup[clean.charCodeAt(i + 1)] ?? 0;
    const c = lookup[clean.charCodeAt(i + 2)] ?? 0;
    const d = lookup[clean.charCodeAt(i + 3)] ?? 0;
    const n = (a << 18) | (b << 12) | (c << 6) | d;
    if (p < outLen) out[p++] = (n >> 16) & 255;
    if (p < outLen) out[p++] = (n >> 8) & 255;
    if (p < outLen) out[p++] = n & 255;
  }
  return out;
}

// ---------------------------------------------------------------------------
// SVG Path -> Native Bodymovin Bezier Path (`M/L/H/V/C/Q/Z`)
// ---------------------------------------------------------------------------

export function parseSvgPathToLottieBezier(d: string): LottieBezierShape {
  const tokens = d.match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
  const v: Array<[number, number]> = [];
  const inp: Array<[number, number]> = [];
  const outp: Array<[number, number]> = [];
  let closed = false;
  let cx = 0;
  let cy = 0;
  let sx = 0;
  let sy = 0;
  let idx = 0;
  let cmd = '';

  const readNum = (): number => {
    const t = tokens[idx++];
    return t !== undefined ? Number.parseFloat(t) || 0 : 0;
  };
  const isCmd = (t: string | undefined): boolean => Boolean(t && /^[a-zA-Z]$/.test(t));

  while (idx < tokens.length) {
    if (isCmd(tokens[idx])) {
      cmd = tokens[idx++]!;
    }
    if (!cmd) break;
    const rel = cmd === cmd.toLowerCase();
    const upper = cmd.toUpperCase();

    if (upper === 'Z') {
      closed = true;
      cx = sx;
      cy = sy;
      cmd = '';
      continue;
    }

    if (upper === 'M') {
      const nx = (rel ? cx : 0) + readNum();
      const ny = (rel ? cy : 0) + readNum();
      cx = nx;
      cy = ny;
      sx = nx;
      sy = ny;
      v.push([cx, cy]);
      inp.push([0, 0]);
      outp.push([0, 0]);
      cmd = rel ? 'l' : 'L';
      continue;
    }

    if (upper === 'L' || upper === 'H' || upper === 'V') {
      const nx = upper === 'V' ? cx : (rel ? cx : 0) + readNum();
      const ny = upper === 'H' ? cy : (rel ? cy : 0) + readNum();
      cx = nx;
      cy = ny;
      v.push([cx, cy]);
      inp.push([0, 0]);
      outp.push([0, 0]);
      continue;
    }

    if (upper === 'C') {
      const c1x = (rel ? cx : 0) + readNum();
      const c1y = (rel ? cy : 0) + readNum();
      const c2x = (rel ? cx : 0) + readNum();
      const c2y = (rel ? cy : 0) + readNum();
      const nx = (rel ? cx : 0) + readNum();
      const ny = (rel ? cy : 0) + readNum();
      if (v.length === 0) {
        v.push([cx, cy]);
        inp.push([0, 0]);
        outp.push([0, 0]);
      }
      outp[outp.length - 1] = [c1x - cx, c1y - cy];
      v.push([nx, ny]);
      inp.push([c2x - nx, c2y - ny]);
      outp.push([0, 0]);
      cx = nx;
      cy = ny;
      continue;
    }

    if (upper === 'Q') {
      const qx = (rel ? cx : 0) + readNum();
      const qy = (rel ? cy : 0) + readNum();
      const nx = (rel ? cx : 0) + readNum();
      const ny = (rel ? cy : 0) + readNum();
      const c1x = cx + (2 / 3) * (qx - cx);
      const c1y = cy + (2 / 3) * (qy - cy);
      const c2x = nx + (2 / 3) * (qx - nx);
      const c2y = ny + (2 / 3) * (qy - ny);
      if (v.length === 0) {
        v.push([cx, cy]);
        inp.push([0, 0]);
        outp.push([0, 0]);
      }
      outp[outp.length - 1] = [c1x - cx, c1y - cy];
      v.push([nx, ny]);
      inp.push([c2x - nx, c2y - ny]);
      outp.push([0, 0]);
      cx = nx;
      cy = ny;
      continue;
    }

    // Unsupported command: skip safely
    idx += 1;
  }

  return { c: closed, v, i: inp, o: outp };
}

// ---------------------------------------------------------------------------
// Built-in Vector Primitives for Vibe-Coded `<ShapeLayer>` -> Bodymovin JSON
// ---------------------------------------------------------------------------

function makeHeartBezier(r: number): LottieBezierShape {
  const s = r / 50;
  return {
    c: true,
    v: [
      [0, -18 * s],
      [44 * s, -12 * s],
      [0, 44 * s],
      [-44 * s, -12 * s],
    ],
    i: [
      [-14 * s, -22 * s],
      [0, -30 * s],
      [28 * s, -12 * s],
      [0, 22 * s],
    ],
    o: [
      [14 * s, -22 * s],
      [0, 22 * s],
      [-28 * s, -12 * s],
      [0, -30 * s],
    ],
  };
}

function makeBoltBezier(r: number): LottieBezierShape {
  const s = r / 50;
  const pts: Array<[number, number]> = [
    [8 * s, -48 * s],
    [-30 * s, 4 * s],
    [-4 * s, 4 * s],
    [-12 * s, 48 * s],
    [32 * s, -8 * s],
    [4 * s, -8 * s],
  ];
  return {
    c: true,
    v: pts,
    i: pts.map(() => [0, 0]),
    o: pts.map(() => [0, 0]),
  };
}

function makeCheckBezier(r: number): LottieBezierShape {
  const s = r / 50;
  const pts: Array<[number, number]> = [
    [-34 * s, 2 * s],
    [-10 * s, 26 * s],
    [36 * s, -24 * s],
  ];
  return {
    c: false,
    v: pts,
    i: pts.map(() => [0, 0]),
    o: pts.map(() => [0, 0]),
  };
}

function smoothEase(): { o: LottieBezierPoint; i: LottieBezierPoint } {
  return { o: { x: 0.42, y: 0 }, i: { x: 0.58, y: 1 } };
}

function snappyEase(): { o: LottieBezierPoint; i: LottieBezierPoint } {
  return { o: { x: 0.22, y: 1 }, i: { x: 0.36, y: 1 } };
}

export const LOTTIE_SHAPE_TAG_TO_KIND: Record<string, string> = {
  Rect: 'rect',
  Ellipse: 'ellipse',
  Ring: 'ring',
  Star: 'star',
  Polygon: 'polygon',
  Path: 'path',
  Bolt: 'bolt',
  Heart: 'heart',
  Check: 'check',
};

export function isLottieShapeTag(tag: string): boolean {
  return tag === 'ShapeLayer' || tag in LOTTIE_SHAPE_TAG_TO_KIND;
}

export function isLottieTextTag(tag: string): boolean {
  return tag === 'Text' || tag === 'TextLayer';
}

function compileShapeLayerNode(
  node: LottieSceneNode,
  ind: number,
  compW: number,
  compH: number,
  inFrame: number,
  outFrame: number,
): LottieLayer {
  const inferredKind = LOTTIE_SHAPE_TAG_TO_KIND[node.tag];
  const shapeKind = (inferredKind ?? str(node.args.shape, 'ellipse')).toLowerCase();
  const x = num(node.args.x, compW * 0.5);
  const y = num(node.args.y, compH * 0.5);
  const width = num(node.args.width, num(node.args.radius, 64) * 2);
  const height = num(node.args.height, num(node.args.radius, 64) * 2);
  const radius = num(node.args.radius, Math.min(width, height) * 0.5);
  const points = Math.max(3, Math.round(num(node.args.points, 5)));
  const innerRadius = num(node.args.innerRadius, radius * 0.46);
  const cornerRadius = Math.max(0, num(node.args.cornerRadius, 12));
  const fillStr = typeof node.args.fill === 'string' ? node.args.fill.trim() : '';
  const strokeStr = typeof node.args.stroke === 'string' ? node.args.stroke.trim() : '';
  const strokeWidth = Math.max(0, num(node.args.strokeWidth, strokeStr ? 6 : shapeKind === 'ring' || shapeKind === 'check' ? 8 : 0));
  const opacity = clamp(num(node.args.opacity, 1), 0, 1) * 100;
  const rotation = num(node.args.rotation, 0);
  const scale = num(node.args.scale, 1) * 100;
  const motion = str(node.args.motion, 'none').toLowerCase();
  const motionAmount = num(node.args.motionAmount, 1);
  const delay = clamp(num(node.args.delay, 0), 0, 0.85);
  const layerIn = num(node.args.inFrame, inFrame);
  const layerOut = num(node.args.outFrame, outFrame);
  const span = Math.max(1, layerOut - layerIn);
  const t0 = layerIn + span * delay * 0.5;
  const tMid = layerIn + span * 0.5;
  const t1 = layerOut;

  const groupItems: LottieShapeItem[] = [];

  // Geometry item
  if (shapeKind === 'rect') {
    groupItems.push({
      ty: 'rc',
      nm: 'Rect',
      p: { a: 0, k: [0, 0] },
      s: { a: 0, k: [width, height] },
      r: { a: 0, k: cornerRadius },
    });
  } else if (shapeKind === 'ellipse' || shapeKind === 'ring') {
    groupItems.push({
      ty: 'el',
      nm: shapeKind === 'ring' ? 'Ring' : 'Ellipse',
      p: { a: 0, k: [0, 0] },
      s: { a: 0, k: [width, height] },
    });
  } else if (shapeKind === 'star' || shapeKind === 'polygon') {
    groupItems.push({
      ty: 'sr',
      nm: shapeKind === 'star' ? 'Star' : 'Polygon',
      sy: shapeKind === 'star' ? 1 : 2,
      pt: { a: 0, k: points },
      p: { a: 0, k: [0, 0] },
      r: { a: 0, k: 0 },
      or: { a: 0, k: radius },
      ir: { a: 0, k: innerRadius },
      os: { a: 0, k: 0 },
      is: { a: 0, k: 0 },
    });
  } else if (shapeKind === 'heart') {
    groupItems.push({ ty: 'sh', nm: 'Heart', ks: { a: 0, k: makeHeartBezier(radius) } });
  } else if (shapeKind === 'bolt') {
    groupItems.push({ ty: 'sh', nm: 'Bolt', ks: { a: 0, k: makeBoltBezier(radius) } });
  } else if (shapeKind === 'check') {
    groupItems.push({ ty: 'sh', nm: 'Check', ks: { a: 0, k: makeCheckBezier(radius) } });
  } else if (shapeKind === 'path') {
    const pathData = str(node.args.pathData, 'M -40 0 C -20 -40 20 -40 40 0 C 20 40 -20 40 -40 0 Z');
    groupItems.push({
      ty: 'sh',
      nm: 'Path',
      ks: { a: 0, k: parseSvgPathToLottieBezier(pathData) },
    });
  }

  // Optional trim paths (explicit args OR `motion: "draw"`)
  const hasExplicitTrim =
    node.args.trimStart !== undefined ||
    node.args.trimEnd !== undefined ||
    node.args.trimOffset !== undefined;
  if (hasExplicitTrim || motion === 'draw') {
    const trimStart = clamp(num(node.args.trimStart, 0), 0, 100);
    const trimEnd = clamp(num(node.args.trimEnd, 100), 0, 100);
    const trimOffset = num(node.args.trimOffset, 0);
    const ease = snappyEase();
    groupItems.push({
      ty: 'tm',
      nm: 'Trim Paths',
      s: { a: 0, k: trimStart },
      e:
        motion === 'draw'
          ? {
              a: 1,
              k: [
                { t: t0, s: [0], e: [trimEnd], ...ease },
                { t: layerIn + span * 0.55, s: [trimEnd], e: [trimEnd], ...ease },
                { t: t1, s: [trimEnd] },
              ],
            }
          : { a: 0, k: trimEnd },
      o:
        motion === 'draw'
          ? {
              a: 1,
              k: [
                { t: layerIn, s: [trimOffset], e: [trimOffset + 360 * motionAmount] },
                { t: t1, s: [trimOffset + 360 * motionAmount] },
              ],
            }
          : { a: 0, k: trimOffset },
      m: 1,
    });
  }

  // Stroke
  const effectiveStroke =
    strokeStr || (shapeKind === 'ring' || shapeKind === 'check' ? fillStr || '#52ffd8' : '');
  if (effectiveStroke && effectiveStroke !== 'none' && strokeWidth > 0) {
    const [sr, sg, sb, sa] = hexToRgba01(effectiveStroke, [0.32, 1, 0.85, 1]);
    const dashLen = num(node.args.dashLength, 0);
    const dashGap = num(node.args.dashGap, dashLen);
    const dashes: LottieDashItem[] | undefined =
      dashLen > 0
        ? [
            { n: 'd', v: { a: 0, k: dashLen } },
            { n: 'g', v: { a: 0, k: dashGap } },
          ]
        : undefined;
    groupItems.push({
      ty: 'st',
      nm: 'Stroke',
      c: { a: 0, k: [sr, sg, sb, sa] },
      o: { a: 0, k: 100 },
      w: { a: 0, k: strokeWidth },
      lc: 2,
      lj: 2,
      ml: 4,
      ...(dashes ? { d: dashes } : {}),
    });
  }

  // Fill
  const shouldFill =
    fillStr !== 'none' &&
    fillStr !== 'transparent' &&
    (fillStr.length > 0 || (shapeKind !== 'ring' && shapeKind !== 'check'));
  if (shouldFill) {
    const [fr, fg, fb, fa] = hexToRgba01(fillStr || '#7c3aed', [0.49, 0.23, 0.93, 1]);
    groupItems.push({
      ty: 'fl',
      nm: 'Fill',
      c: { a: 0, k: [fr, fg, fb, fa] },
      o: { a: 0, k: 100 },
    });
  }

  // Group transform
  groupItems.push({
    ty: 'tr',
    p: { a: 0, k: [0, 0] },
    a: { a: 0, k: [0, 0] },
    s: { a: 0, k: [100, 100] },
    r: { a: 0, k: 0 },
    o: { a: 0, k: 100 },
  });

  // Layer transform with motion preset keyframes
  const ease = smoothEase();
  const snap = snappyEase();
  const ks: LottieTransform = {
    a: { a: 0, k: [0, 0, 0] },
    p: { a: 0, k: [x, y, 0] },
    s: { a: 0, k: [scale, scale, 100] },
    r: { a: 0, k: rotation },
    o: { a: 0, k: opacity },
  };

  if (motion === 'pulse') {
    const peak = scale * (1 + 0.16 * motionAmount);
    ks.s = {
      a: 1,
      k: [
        { t: layerIn, s: [scale, scale, 100], e: [peak, peak, 100], ...ease },
        { t: tMid, s: [peak, peak, 100], e: [scale, scale, 100], ...ease },
        { t: t1, s: [scale, scale, 100] },
      ],
    };
  } else if (motion === 'float') {
    const amp = 18 * motionAmount;
    ks.p = {
      a: 1,
      k: [
        { t: layerIn, s: [x, y, 0], e: [x, y - amp, 0], ...ease },
        { t: tMid, s: [x, y - amp, 0], e: [x, y, 0], ...ease },
        { t: t1, s: [x, y, 0] },
      ],
    };
  } else if (motion === 'bounce') {
    const amp = 34 * motionAmount;
    const tQ1 = layerIn + span * 0.25;
    const tQ3 = layerIn + span * 0.75;
    ks.p = {
      a: 1,
      k: [
        { t: layerIn, s: [x, y, 0], e: [x, y - amp, 0], ...snap },
        { t: tQ1, s: [x, y - amp, 0], e: [x, y, 0], ...ease },
        { t: tMid, s: [x, y, 0], e: [x, y - amp * 0.45, 0], ...snap },
        { t: tQ3, s: [x, y - amp * 0.45, 0], e: [x, y, 0], ...ease },
        { t: t1, s: [x, y, 0] },
      ],
    };
    ks.s = {
      a: 1,
      k: [
        { t: layerIn, s: [scale * 1.12, scale * 0.88, 100], e: [scale * 0.94, scale * 1.08, 100], ...snap },
        { t: tQ1, s: [scale * 0.94, scale * 1.08, 100], e: [scale * 1.08, scale * 0.92, 100], ...ease },
        { t: tMid, s: [scale * 1.08, scale * 0.92, 100], e: [scale, scale, 100], ...ease },
        { t: t1, s: [scale * 1.12, scale * 0.88, 100] },
      ],
    };
  } else if (motion === 'spin') {
    const deg = 360 * motionAmount;
    ks.r = {
      a: 1,
      k: [
        { t: layerIn, s: [rotation], e: [rotation + deg] },
        { t: t1, s: [rotation + deg] },
      ],
    };
  } else if (motion === 'orbit') {
    const rx = 28 * motionAmount;
    const ry = 20 * motionAmount;
    const t25 = layerIn + span * 0.25;
    const t50 = layerIn + span * 0.5;
    const t75 = layerIn + span * 0.75;
    ks.p = {
      a: 1,
      k: [
        { t: layerIn, s: [x + rx, y, 0], e: [x, y - ry, 0], ...ease },
        { t: t25, s: [x, y - ry, 0], e: [x - rx, y, 0], ...ease },
        { t: t50, s: [x - rx, y, 0], e: [x, y + ry, 0], ...ease },
        { t: t75, s: [x, y + ry, 0], e: [x + rx, y, 0], ...ease },
        { t: t1, s: [x + rx, y, 0] },
      ],
    };
  } else if (motion === 'pop') {
    const tPop = layerIn + span * (delay * 0.4 + 0.18);
    const tSettle = layerIn + span * (delay * 0.4 + 0.34);
    ks.s = {
      a: 1,
      k: [
        { t: layerIn, s: [0, 0, 100], e: [scale * 1.18, scale * 1.18, 100], ...snap },
        { t: tPop, s: [scale * 1.18, scale * 1.18, 100], e: [scale, scale, 100], ...ease },
        { t: tSettle, s: [scale, scale, 100] },
      ],
    };
    ks.o = {
      a: 1,
      k: [
        { t: layerIn, s: [0], e: [opacity], ...snap },
        { t: tPop, s: [opacity] },
      ],
    };
  } else if (motion === 'wave') {
    const amp = 14 * motionAmount;
    const t33 = layerIn + span * 0.33;
    const t66 = layerIn + span * 0.66;
    ks.r = {
      a: 1,
      k: [
        { t: layerIn, s: [rotation - amp], e: [rotation + amp], ...ease },
        { t: t33, s: [rotation + amp], e: [rotation - amp * 0.6], ...ease },
        { t: t66, s: [rotation - amp * 0.6], e: [rotation - amp], ...ease },
        { t: t1, s: [rotation - amp] },
      ],
    };
  } else if (motion === 'wiggle') {
    const amp = 10 * motionAmount;
    const steps = 6;
    const kfs: LottieKeyframe<number[]>[] = [];
    for (let s = 0; s <= steps; s += 1) {
      const f = layerIn + (span * s) / steps;
      const sign = s % 2 === 0 ? 1 : -1;
      const cur = s === 0 || s === steps ? [x, y, 0] : [x + sign * amp, y - sign * amp * 0.4, 0];
      const nextSign = (s + 1) % 2 === 0 ? 1 : -1;
      const nxt = s + 1 === steps ? [x, y, 0] : [x + nextSign * amp, y - nextSign * amp * 0.4, 0];
      kfs.push(s < steps ? { t: f, s: cur, e: nxt, ...ease } : { t: f, s: cur });
    }
    ks.p = { a: 1, k: kfs };
  }

  return {
    ddd: 0,
    ind,
    ty: 4,
    nm: str(node.args.name, node.name ?? `${shapeKind}-${ind}`),
    sr: 1,
    ks,
    ip: layerIn,
    op: layerOut,
    st: layerIn,
    bm: 0,
    shapes: [
      {
        ty: 'gr',
        nm: 'Shape Group',
        it: groupItems,
      },
    ],
    _dwSourceId: node.sourceId,
  };
}

function compileTextLayerNode(
  node: LottieSceneNode,
  ind: number,
  compW: number,
  compH: number,
  inFrame: number,
  outFrame: number,
): LottieLayer {
  const text = str(node.args.text ?? node.text, 'Dotwork');
  const x = num(node.args.x, compW * 0.5);
  const y = num(node.args.y, compH * 0.82);
  const size = Math.max(8, num(node.args.size, 28));
  const colorStr = str(node.args.color, '#f8fafc');
  const [cr, cg, cb] = hexToRgba01(colorStr, [0.97, 0.98, 0.99, 1]);
  const align = str(node.args.align, 'center').toLowerCase();
  const j = align === 'left' ? 0 : align === 'right' ? 1 : 2;
  const opacity = clamp(num(node.args.opacity, 1), 0, 1) * 100;
  const motion = str(node.args.motion, 'none').toLowerCase();
  const span = Math.max(1, outFrame - inFrame);
  const ease = smoothEase();
  const snap = snappyEase();

  const ks: LottieTransform = {
    a: { a: 0, k: [0, 0, 0] },
    p: { a: 0, k: [x, y, 0] },
    s: { a: 0, k: [100, 100, 100] },
    r: { a: 0, k: 0 },
    o: { a: 0, k: opacity },
  };

  if (motion === 'float') {
    ks.p = {
      a: 1,
      k: [
        { t: inFrame, s: [x, y, 0], e: [x, y - 10, 0], ...ease },
        { t: inFrame + span * 0.5, s: [x, y - 10, 0], e: [x, y, 0], ...ease },
        { t: outFrame, s: [x, y, 0] },
      ],
    };
  } else if (motion === 'pulse') {
    ks.s = {
      a: 1,
      k: [
        { t: inFrame, s: [100, 100, 100], e: [108, 108, 100], ...ease },
        { t: inFrame + span * 0.5, s: [108, 108, 100], e: [100, 100, 100], ...ease },
        { t: outFrame, s: [100, 100, 100] },
      ],
    };
  } else if (motion === 'pop' || motion === 'fade') {
    const tIn = inFrame + span * 0.2;
    ks.o = {
      a: 1,
      k: [
        { t: inFrame, s: [0], e: [opacity], ...snap },
        { t: tIn, s: [opacity] },
      ],
    };
    if (motion === 'pop') {
      ks.s = {
        a: 1,
        k: [
          { t: inFrame, s: [82, 82, 100], e: [105, 105, 100], ...snap },
          { t: tIn, s: [105, 105, 100], e: [100, 100, 100], ...ease },
          { t: inFrame + span * 0.35, s: [100, 100, 100] },
        ],
      };
    }
  }

  return {
    ddd: 0,
    ind,
    ty: 5,
    nm: str(node.args.name, node.name ?? `text-${ind}`),
    sr: 1,
    ks,
    ip: inFrame,
    op: outFrame,
    st: inFrame,
    bm: 0,
    t: {
      d: {
        k: [
          {
            t: 0,
            s: {
              t: text,
              s: size,
              f: str(node.args.font, 'Inter, system-ui, sans-serif'),
              fc: [cr, cg, cb],
              j,
              lh: size * 1.2,
            },
          },
        ],
      },
    },
    _dwSourceId: node.sourceId,
  };
}

// ---------------------------------------------------------------------------
// Palette & Layer Introspection
// ---------------------------------------------------------------------------

function collectShapeColors(items: LottieShapeItem[] | undefined, out: Set<string>): void {
  if (!items) return;
  for (const item of items) {
    if (item.ty === 'gr' && item.it) {
      collectShapeColors(item.it, out);
    } else if ((item.ty === 'fl' || item.ty === 'st') && item.c) {
      const hex = rgba01ToHex(evalColor(item.c, 0));
      out.add(hex);
    }
  }
}

export function layerTypeLabel(ty: number): string {
  switch (ty) {
    case 0:
      return 'Precomp';
    case 1:
      return 'Solid';
    case 2:
      return 'Image';
    case 3:
      return 'Null';
    case 4:
      return 'Shape';
    case 5:
      return 'Text';
    default:
      return `Layer(${ty})`;
  }
}

export function summarizeLottie(json: LottieJson): {
  layers: LottieLayerSummary[];
  palette: string[];
} {
  const paletteSet = new Set<string>();
  const layers: LottieLayerSummary[] = json.layers.map((layer, index) => {
    const layerColors = new Set<string>();
    if (layer.ty === 4) collectShapeColors(layer.shapes, layerColors);
    if (layer.ty === 1 && typeof layer.sc === 'string' && layer.sc) {
      layerColors.add(rgba01ToHex(hexToRgba01(layer.sc)));
    }
    if (layer.ty === 5 && layer.t?.d?.k?.[0]?.s?.fc) {
      layerColors.add(rgba01ToHex(layer.t.d.k[0].s.fc));
    }
    for (const c of layerColors) paletteSet.add(c);
    return {
      index,
      ind: layer.ind ?? index + 1,
      name: layer.nm ?? `Layer ${index + 1}`,
      type: layer.ty,
      typeLabel: layerTypeLabel(layer.ty),
      visible: layer.hd !== true,
      inFrame: layer.ip,
      outFrame: layer.op,
      sourceId: layer._dwSourceId,
      colors: Array.from(layerColors),
    };
  });
  return { layers, palette: Array.from(paletteSet) };
}

// ---------------------------------------------------------------------------
// Scene -> Compiled Lottie Document
// ---------------------------------------------------------------------------

function cloneLottieJson(src: LottieJson): LottieJson {
  return JSON.parse(JSON.stringify(src)) as LottieJson;
}

function collectInSubtree(root: LottieSceneNode | undefined, tag: string, out: LottieSceneNode[] = []): LottieSceneNode[] {
  if (!root) return out;
  if (root.tag === tag) out.push(root);
  for (const ch of root.children) {
    collectInSubtree(ch, tag, out);
  }
  return out;
}

function collectDrawableLayersInSubtree(root: LottieSceneNode | undefined, out: LottieSceneNode[] = []): LottieSceneNode[] {
  if (!root) return out;
  if (isLottieShapeTag(root.tag) || isLottieTextTag(root.tag)) {
    out.push(root);
  }
  for (const ch of root.children) {
    collectDrawableLayersInSubtree(ch, out);
  }
  return out;
}

export function compileSceneToLottieDocument(
  scene: LottieSceneLike,
  presets: Record<string, LottieJson>,
  customJson: LottieJson | null,
  externalCache: Record<string, LottieJson>,
  runtimeSrcOverride: string | null = null,
): LottieCompiledScene {
  const allRoots = scene.byTag('Lottie');
  const requestedComp = typeof scene.params.component === 'string' ? scene.params.component : '';
  const root =
    (requestedComp
      ? allRoots.find((r) => r.name === requestedComp || r.id === requestedComp)
      : undefined) ?? allRoots[0];
  const scopedByTag = (tag: string): LottieSceneNode[] =>
    root ? collectInSubtree(root, tag) : scene.byTag(tag);
  const drawableNodes = root
    ? collectDrawableLayersInSubtree(root)
    : scene.nodes.flatMap((n) => collectDrawableLayersInSubtree(n));

  const rawSrc =
    runtimeSrcOverride !== null
      ? runtimeSrcOverride
      : str(
          root?.args.src ?? scene.params.src,
          drawableNodes.length > 0 ? 'procedural' : 'rocket-launch',
        );

  // Variant shortcuts (e.g. `variant rocket`, `variant pulse`, `variant check`, `variant fast`)
  let effectiveSrc = rawSrc;
  if (runtimeSrcOverride === null) {
    if (scene.variants.rocket === true) effectiveSrc = 'rocket-launch';
    else if (scene.variants.pulse === true) effectiveSrc = 'pulse-orb';
    else if (scene.variants.check === true) effectiveSrc = 'success-check';
    else if (scene.variants.equalizer === true) effectiveSrc = 'music-equalizer';
  }

  const baseFromFile: LottieJson | null =
    customJson ??
    (effectiveSrc !== 'procedural'
      ? presets[effectiveSrc] ?? externalCache[effectiveSrc] ?? null
      : null);

  const compW = Math.max(32, num(root?.args.width, baseFromFile?.w ?? 512));
  const compH = Math.max(32, num(root?.args.height, baseFromFile?.h ?? 512));
  const fps = Math.max(1, num(root?.args.fps, baseFromFile?.fr ?? 60));
  const inFrame = num(root?.args.inFrame, baseFromFile?.ip ?? 0);
  const defaultOut = baseFromFile
    ? baseFromFile.op
    : Math.round(inFrame + Math.max(0.25, num(root?.args.duration, 2.4)) * fps);
  const outFrame = Math.max(inFrame + 1, num(root?.args.outFrame, defaultOut));

  const doc: LottieJson = baseFromFile
    ? cloneLottieJson(baseFromFile)
    : {
        v: '5.12.2',
        fr: fps,
        ip: inFrame,
        op: outFrame,
        w: compW,
        h: compH,
        nm: runtimeSrcOverride === 'procedural' ? 'Vibe .pc Lottie' : str(root?.name, 'Dotwork Lottie'),
        ddd: 0,
        assets: [],
        layers: [],
        markers: [],
      };

  // Append declarative vibe-coded vector & text layers from THIS root in exact painter's order
  const nextIndBase =
    doc.layers.reduce((acc, l) => Math.max(acc, l.ind ?? 0), 0) + 1;
  let nextInd = nextIndBase;

  const extraLayers: LottieLayer[] = [];
  // Lottie draws layers in reverse order (index 0 is topmost). Reverse declarative order so
  // later `.pc` siblings render on top — matching natural painter's order!
  for (let i = drawableNodes.length - 1; i >= 0; i -= 1) {
    const node = drawableNodes[i]!;
    if (isLottieTextTag(node.tag)) {
      extraLayers.push(
        compileTextLayerNode(node, nextInd++, doc.w, doc.h, doc.ip, doc.op),
      );
    } else {
      extraLayers.push(
        compileShapeLayerNode(node, nextInd++, doc.w, doc.h, doc.ip, doc.op),
      );
    }
  }
  if (extraLayers.length > 0) {
    doc.layers = [...extraLayers, ...doc.layers];
  }

  // Merge `<Marker>` children from THIS root only
  const markerNodes = scopedByTag('Marker');
  if (markerNodes.length > 0) {
    const existing = [...(doc.markers ?? [])];
    for (const m of markerNodes) {
      const cm = str(m.args.name, m.name ?? 'segment');
      const rawStart = num(m.args.start, 0);
      const tm = rawStart > 0 && rawStart < 1 ? doc.ip + (doc.op - doc.ip) * rawStart : rawStart;
      const dr = Math.max(1, num(m.args.duration, Math.round((doc.op - doc.ip) * 0.4)));
      const idx = existing.findIndex((e) => e.cm === cm);
      if (idx >= 0) existing[idx] = { cm, tm, dr };
      else existing.push({ cm, tm, dr });
    }
    doc.markers = existing;
  }

  // Extract `<ColorSlot>` rules from THIS root only
  const colorSlots: LottieColorSlotRule[] = scopedByTag('ColorSlot').map((n) => {
    const targetRaw = str(n.args.target, 'all').toLowerCase();
    const target: LottieColorTarget =
      targetRaw === 'fill' ? 'fill' : targetRaw === 'stroke' ? 'stroke' : 'all';
    return {
      sourceId: n.sourceId,
      match: str(n.args.match, '*'),
      color: str(n.args.color ?? scene.tokens.accent, '#52ffd8'),
      opacity: n.args.opacity !== undefined ? clamp(num(n.args.opacity, 1), 0, 1) : undefined,
      target,
    };
  });

  // Extract `<Layer>` live overrides from THIS root only
  const layerOverrides: LottieLayerOverride[] = scopedByTag('Layer').map((n) => {
    const replace = n.args.replace !== undefined ? bool(n.args.replace, false) : undefined;
    const explicitVisible = n.args.visible !== undefined ? bool(n.args.visible, true) : undefined;
    return {
      sourceId: n.sourceId,
      match: str(n.args.match, n.name ?? ''),
      x: n.args.x !== undefined ? num(n.args.x, 0) : undefined,
      y: n.args.y !== undefined ? num(n.args.y, 0) : undefined,
      scale: n.args.scale !== undefined ? num(n.args.scale, 1) : undefined,
      rotation: n.args.rotation !== undefined ? num(n.args.rotation, 0) : undefined,
      opacity: n.args.opacity !== undefined ? clamp(num(n.args.opacity, 1), 0, 1) : undefined,
      visible: replace === true ? false : explicitVisible,
      replace,
      fill: typeof n.args.fill === 'string' && n.args.fill.trim() ? n.args.fill.trim() : undefined,
      stroke: typeof n.args.stroke === 'string' && n.args.stroke.trim() ? n.args.stroke.trim() : undefined,
      strokeWidth: n.args.strokeWidth !== undefined ? num(n.args.strokeWidth, 2) : undefined,
      timeOffset: n.args.timeOffset !== undefined ? num(n.args.timeOffset, 0) : undefined,
    };
  });

  // Extract `<TextSlot>` live overrides from THIS root only
  const textSlots: LottieTextSlotRule[] = scopedByTag('TextSlot').map((n) => ({
    sourceId: n.sourceId,
    match: str(n.args.match, n.name ?? '*'),
    text: str(n.args.text ?? n.text, ''),
    color: typeof n.args.color === 'string' && n.args.color.trim() ? n.args.color.trim() : undefined,
    size: n.args.size !== undefined ? num(n.args.size, 24) : undefined,
  }));

  const loopRaw = str(root?.args.loopMode ?? root?.args.loop, 'loop').toLowerCase();
  const loopMode: LottieLoopMode =
    loopRaw === 'bounce' || loopRaw === 'pingpong'
      ? 'bounce'
      : loopRaw === 'once' || loopRaw === 'false'
        ? 'once'
        : 'loop';

  const dirRaw = str(root?.args.direction, 'forward').toLowerCase();
  const direction: LottieDirection = dirRaw === 'reverse' || dirRaw === '-1' ? 'reverse' : 'forward';

  const fitRaw = str(root?.args.fit, 'contain').toLowerCase();
  const fit: LottieFitMode = fitRaw === 'cover' ? 'cover' : fitRaw === 'fill' ? 'fill' : 'contain';

  const driverProgress =
    typeof scene.drivers.progress === 'number'
      ? clamp(scene.drivers.progress, 0, 1)
      : undefined;
  const driverSpeed =
    typeof scene.drivers.speed === 'number' ? scene.drivers.speed : undefined;

  let speed = driverSpeed ?? num(root?.args.speed ?? scene.params.speed, 1);
  if (scene.variants.fast === true) speed *= 1.8;
  if (scene.variants.slow === true) speed *= 0.45;

  const playback: LottiePlaybackConfig = {
    src: effectiveSrc,
    playing: bool(root?.args.playing ?? scene.params.playing, true),
    progress: clamp(driverProgress ?? num(root?.args.progress ?? scene.params.progress, 0.25), 0, 1),
    speed,
    loopMode,
    direction,
    marker: str(root?.args.marker ?? scene.params.marker, ''),
    fit,
    background: str(root?.args.background ?? scene.tokens.bg ?? scene.tokens.surface, '#0b1020'),
    showGuides: bool(root?.args.showGuides, true),
  };

  const sourceIdByLayerIndex: Record<number, string> = {};
  doc.layers.forEach((layer, idx) => {
    if (layer._dwSourceId) {
      sourceIdByLayerIndex[idx] = layer._dwSourceId;
    } else {
      const ov = layerOverrides.find((o) => matchesPattern(layer.nm ?? '', o.match, idx));
      if (ov) {
        sourceIdByLayerIndex[idx] = ov.sourceId;
      } else {
        sourceIdByLayerIndex[idx] = makeLottieVirtualLayerId(idx, layer.nm ?? `Layer ${idx + 1}`);
      }
    }
  });

  const { layers, palette } = summarizeLottie(doc);
  const totalFrames = Math.max(1, doc.op - doc.ip);
  const durationSeconds = totalFrames / Math.max(1, doc.fr);

  return {
    json: doc,
    playback,
    colorSlots,
    layerOverrides,
    textSlots,
    sourceIdByLayerIndex,
    layers,
    palette,
    markers: doc.markers ?? [],
    durationSeconds,
    totalFrames,
  };
}

export function matchesPattern(candidate: string, pattern: string, index?: number): boolean {
  const p = pattern.trim().toLowerCase();
  if (!p) return false;
  if (p === '*') return true;
  if (index !== undefined && (p === String(index) || p === `#${index}`)) return true;
  const c = candidate.trim().toLowerCase();
  if (c === p) return true;
  if (p.includes('*')) {
    const escaped = p.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*');
    return new RegExp(`^${escaped}$`, 'i').test(c);
  }
  return c.includes(p);
}

/**
 * Resolve frame number for a given elapsed time in seconds, respecting active marker segment,
 * loop mode (`loop` | `bounce` | `once`), speed, and direction.
 */
export function resolveFrameForTime(
  doc: LottieJson,
  timeSeconds: number,
  opts: {
    speed: number;
    loopMode: LottieLoopMode;
    direction: LottieDirection;
    marker: string;
  },
): { frame: number; segmentStart: number; segmentEnd: number; progress: number } {
  const activeMarker = opts.marker
    ? (doc.markers ?? []).find((m) => m.cm.toLowerCase() === opts.marker.toLowerCase())
    : undefined;
  const segStart = activeMarker ? clamp(activeMarker.tm, doc.ip, doc.op - 1) : doc.ip;
  const segEnd = activeMarker
    ? clamp(activeMarker.tm + Math.max(1, activeMarker.dr), segStart + 1, doc.op)
    : doc.op;
  const span = Math.max(1, segEnd - segStart);
  const signedSpeed = (opts.direction === 'reverse' ? -1 : 1) * opts.speed;
  const rawFrames = Math.abs(timeSeconds * doc.fr * signedSpeed);

  let local = 0;
  if (opts.loopMode === 'once') {
    local = Math.min(span - 0.001, rawFrames);
  } else if (opts.loopMode === 'bounce') {
    const cycle = span * 2;
    const m = rawFrames % cycle;
    local = m <= span ? m : cycle - m;
  } else {
    local = rawFrames % span;
  }

  const frame = signedSpeed < 0 ? segEnd - local : segStart + local;
  const clampedFrame = clamp(frame, segStart, segEnd);
  return {
    frame: clampedFrame,
    segmentStart: segStart,
    segmentEnd: segEnd,
    progress: clamp((clampedFrame - segStart) / span, 0, 1),
  };
}

/**
 * Export a clean, 100% spec-compliant Bodymovin Lottie JSON string with all internal
 * `_dw*` fields stripped and active color overrides baked in!
 */
export function exportLottieJson(
  compiled: LottieCompiledScene,
  runtimeColorOverrides: Record<string, string> = {},
  runtimeHiddenLayers: Record<string, boolean> = {},
): string {
  const out = cloneLottieJson(compiled.json);

  const rewriteColor = (
    hex: string,
    layerName: string,
    shapeName: string,
    kind: 'fill' | 'stroke',
    layerOv?: LottieLayerOverride,
  ): string | null => {
    if (kind === 'fill' && layerOv?.fill) return layerOv.fill;
    if (kind === 'stroke' && layerOv?.stroke) return layerOv.stroke;
    const lowerHex = hex.toLowerCase();
    for (const slot of compiled.colorSlots) {
      if (slot.target !== 'all' && slot.target !== kind) continue;
      if (
        slot.match.toLowerCase() === lowerHex ||
        matchesPattern(layerName, slot.match) ||
        matchesPattern(shapeName, slot.match)
      ) {
        return slot.color;
      }
    }
    if (runtimeColorOverrides[lowerHex]) return runtimeColorOverrides[lowerHex]!;
    return null;
  };

  const patchShapes = (
    items: LottieShapeItem[] | undefined,
    layerName: string,
    layerOv?: LottieLayerOverride,
  ): void => {
    if (!items) return;
    for (const item of items) {
      if (item.ty === 'gr' && item.it) {
        patchShapes(item.it, layerName, layerOv);
      } else if ((item.ty === 'fl' || item.ty === 'st') && item.c && !isKeyframeArray(item.c.k)) {
        const curHex = rgba01ToHex(evalColor(item.c, 0));
        const nextHex = rewriteColor(
          curHex,
          layerName,
          item.nm ?? '',
          item.ty === 'fl' ? 'fill' : 'stroke',
          layerOv,
        );
        if (nextHex) {
          const [r, g, b, a] = hexToRgba01(nextHex);
          item.c = { a: 0, k: [r, g, b, a] };
        }
        if (item.ty === 'st' && layerOv?.strokeWidth !== undefined) {
          item.w = { a: 0, k: layerOv.strokeWidth };
        }
      }
    }
  };

  const bakeScalarOffset = (
    prop: LottieAnimatable<number> | undefined,
    delta: number,
    fallback: number,
  ): LottieAnimatable<number> => {
    if (!prop) return { a: 0, k: fallback + delta };
    if (isKeyframeArray(prop.k)) {
      return {
        ...prop,
        k: (prop.k as LottieKeyframe[]).map((kf) => ({
          ...kf,
          s: Array.isArray(kf.s) ? kf.s.map((v) => v + delta) : kf.s,
          e: Array.isArray(kf.e) ? kf.e.map((v) => v + delta) : kf.e,
        })),
      };
    }
    if (typeof prop.k === 'number') return { ...prop, k: prop.k + delta };
    return prop;
  };

  const bakeVecScale = (
    prop: LottieAnimatable<number[]> | undefined,
    factor: number,
    fallback: number[],
  ): LottieAnimatable<number[]> => {
    if (!prop) return { a: 0, k: fallback.map((v) => v * factor) };
    if (isKeyframeArray(prop.k)) {
      return {
        ...prop,
        k: (prop.k as LottieKeyframe[]).map((kf) => ({
          ...kf,
          s: Array.isArray(kf.s) ? kf.s.map((v) => v * factor) : kf.s,
          e: Array.isArray(kf.e) ? kf.e.map((v) => v * factor) : kf.e,
        })),
      };
    }
    if (Array.isArray(prop.k)) return { ...prop, k: (prop.k as number[]).map((v) => v * factor) };
    return prop;
  };

  const bakeNumberScale = (
    prop: LottieAnimatable<number> | undefined,
    factor: number,
    fallback: number,
  ): LottieAnimatable<number> => {
    if (!prop) return { a: 0, k: fallback * factor };
    if (isKeyframeArray(prop.k)) {
      return {
        ...prop,
        k: (prop.k as LottieKeyframe[]).map((kf) => ({
          ...kf,
          s: Array.isArray(kf.s) ? kf.s.map((v) => v * factor) : kf.s,
          e: Array.isArray(kf.e) ? kf.e.map((v) => v * factor) : kf.e,
        })),
      };
    }
    if (typeof prop.k === 'number') return { ...prop, k: prop.k * factor };
    return prop;
  };

  out.layers = out.layers.map((layer, idx) => {
    const clean: LottieLayer = { ...layer };
    delete clean._dwSourceId;
    const nm = clean.nm ?? `Layer ${idx + 1}`;
    const ov = compiled.layerOverrides.find((o) => matchesPattern(nm, o.match, idx));
    const isHidden =
      ov?.replace === true ||
      (ov?.visible !== undefined
        ? ov.visible === false
        : runtimeHiddenLayers[nm] === true || runtimeHiddenLayers[String(idx)] === true);
    if (isHidden) {
      clean.hd = true;
    }

    // Bake declarative `<Layer>` transform & timing overrides
    if (ov) {
      const ks: LottieTransform = { ...(clean.ks ?? {}) };
      if (ov.x !== undefined || ov.y !== undefined) {
        if (ks.p && isKeyframeArray(ks.p.k)) {
          const patchVec = (arr: number[] | undefined): number[] | undefined => {
            if (!Array.isArray(arr)) return arr;
            const next = [...arr];
            if (ov.x !== undefined) next[0] = ov.x;
            if (ov.y !== undefined) next[1] = ov.y;
            return next;
          };
          ks.p = {
            ...ks.p,
            k: (ks.p.k as LottieKeyframe[]).map((kf) => ({
              ...kf,
              s: patchVec(kf.s),
              e: patchVec(kf.e),
            })),
          };
        } else {
          const curPos = evalMulti(ks.p, 0, [out.w * 0.5, out.h * 0.5, 0]);
          ks.p = {
            a: 0,
            k: [ov.x ?? curPos[0] ?? 0, ov.y ?? curPos[1] ?? 0, curPos[2] ?? 0],
          };
        }
      }
      if (ov.scale !== undefined) {
        ks.s = bakeVecScale(ks.s, ov.scale, [100, 100, 100]);
      }
      if (ov.rotation !== undefined) {
        ks.r = bakeScalarOffset(ks.r, ov.rotation, 0);
      }
      if (ov.opacity !== undefined) {
        ks.o = bakeNumberScale(ks.o, clamp(ov.opacity, 0, 1), 100);
      }
      clean.ks = ks;
      if (ov.timeOffset !== undefined && ov.timeOffset !== 0) {
        clean.st = (clean.st ?? 0) - ov.timeOffset;
      }
    }

    // Bake Solid layer (`ty === 1`) colors
    if (clean.ty === 1 && typeof clean.sc === 'string' && clean.sc) {
      const nextSolid = rewriteColor(clean.sc, nm, nm, 'fill', ov);
      if (nextSolid) clean.sc = nextSolid;
    }

    // Bake Shape layer (`ty === 4`) fill/stroke overrides
    if (clean.ty === 4) patchShapes(clean.shapes, nm, ov);

    // Bake `<TextSlot>` overrides on Text layers (`ty === 5`)
    if (clean.ty === 5 && clean.t?.d?.k && Array.isArray(clean.t.d.k)) {
      const matchedTextSlot = compiled.textSlots.find(
        (slot) =>
          matchesPattern(nm, slot.match, idx) ||
          clean.t!.d!.k!.some((kf) => matchesPattern(kf.s?.t ?? '', slot.match)),
      );
      if (matchedTextSlot) {
        clean.t = {
          ...clean.t,
          d: {
            ...clean.t.d,
            k: clean.t.d.k.map((kf) => {
              const nextS = { ...(kf.s ?? {}) };
              nextS.t = matchedTextSlot.text;
              if (matchedTextSlot.size !== undefined) {
                nextS.s = matchedTextSlot.size;
              }
              if (matchedTextSlot.color) {
                const [r, g, b] = hexToRgba01(matchedTextSlot.color);
                nextS.fc = [r, g, b];
              }
              return { ...kf, s: nextS };
            }),
          },
        };
      }
    }

    return clean;
  });

  return JSON.stringify(out, null, 2);
}

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i += 1) {
    let c = i;
    for (let k = 0; k < 8; k += 1) {
      c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i += 1) {
    crc = CRC32_TABLE[(crc ^ bytes[i]!) & 0xff]! ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function buildStoredZip(files: Array<{ name: string; data: Uint8Array }>): Uint8Array {
  const enc = new TextEncoder();
  const localChunks: Uint8Array[] = [];
  const centralChunks: Uint8Array[] = [];
  let offset = 0;

  for (const file of files) {
    const nameBytes = enc.encode(file.name);
    const data = file.data;
    const checksum = crc32(data);

    const local = new Uint8Array(30 + nameBytes.length);
    const lv = new DataView(local.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(4, 20, true);
    lv.setUint16(8, 0, true); // stored
    lv.setUint32(14, checksum, true);
    lv.setUint32(18, data.length, true);
    lv.setUint32(22, data.length, true);
    lv.setUint16(26, nameBytes.length, true);
    local.set(nameBytes, 30);
    localChunks.push(local, data);

    const central = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(central.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(4, 20, true);
    cv.setUint16(6, 20, true);
    cv.setUint16(10, 0, true); // stored
    cv.setUint32(16, checksum, true);
    cv.setUint32(20, data.length, true);
    cv.setUint32(24, data.length, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint32(42, offset, true);
    central.set(nameBytes, 46);
    centralChunks.push(central);

    offset += local.length + data.length;
  }

  let centralSize = 0;
  for (const c of centralChunks) centralSize += c.length;
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(8, files.length, true);
  ev.setUint16(10, files.length, true);
  ev.setUint32(12, centralSize, true);
  ev.setUint32(16, offset, true);

  const out = new Uint8Array(offset + centralSize + eocd.length);
  let pos = 0;
  for (const chunk of localChunks) {
    out.set(chunk, pos);
    pos += chunk.length;
  }
  for (const chunk of centralChunks) {
    out.set(chunk, pos);
    pos += chunk.length;
  }
  out.set(eocd, pos);
  return out;
}

/**
 * Pack a compiled Lottie scene into a standard `.lottie` (dotLottie v1 ZIP) archive
 * containing `manifest.json` and `animations/<id>.json` with all overrides baked in.
 */
export function packDotLottie(
  compiled: LottieCompiledScene,
  runtimeColorOverrides: Record<string, string> = {},
  runtimeHiddenLayers: Record<string, boolean> = {},
  animationId = 'animation',
): { bytes: Uint8Array; manifestJson: string; animationJson: string; filename: string } {
  const safeId =
    animationId
      .replace(/\.[^.]+$/, '')
      .replace(/[^a-zA-Z0-9_-]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'animation';
  const animationJson = exportLottieJson(compiled, runtimeColorOverrides, runtimeHiddenLayers);
  const manifestObj = {
    version: '1.0',
    generator: 'Dotwork Studio',
    animations: [
      {
        id: safeId,
        speed: compiled.playback.speed,
        loop: compiled.playback.loopMode !== 'once',
        direction: compiled.playback.direction === 'reverse' ? -1 : 1,
        playMode: compiled.playback.loopMode === 'bounce' ? 'bounce' : 'normal',
      },
    ],
  };
  const manifestJson = JSON.stringify(manifestObj, null, 2);
  const enc = new TextEncoder();
  const bytes = buildStoredZip([
    { name: 'manifest.json', data: enc.encode(manifestJson) },
    { name: `animations/${safeId}.json`, data: enc.encode(animationJson) },
  ]);
  return {
    bytes,
    manifestJson,
    animationJson,
    filename: `${safeId}.lottie`,
  };
}
