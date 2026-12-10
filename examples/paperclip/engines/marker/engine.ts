// Portable-GPU Custom Rendering Engine for Tim's hand-drawn `Marker`
// (extracted from `fourthplaces/prism-ui/src/components/Marker/`).
//
// Runs identically on Apple Metal (iOS/macOS, zero WKWebView), WebGPU, and WebGL2,
// and plugs directly into Dotwork Studio with Lego Inspector + progress scrubbing.

import { defineGpuEngine, type WebEngineScene } from '@dotwork/engine-kit';
import {
  buildMarkerShape,
  CIRCLE_DEFAULTS,
  evaluatePieceReveal,
  hashString,
  HIGHLIGHT_DEFAULTS,
  makeLineBoxFromNormalized,
  UNDERLINE_DEFAULTS,
  type MarkerMedium,
  type MarkerShapeMesh,
  type MarkerTuning,
  type MarkerVariant,
} from './geometry.ts';
import schema from './schema.json';

interface MarkSpec {
  id: string;
  variant: MarkerVariant;
  medium: MarkerMedium;
  color: string;
  opacity: number;
  /** Per-mark progress override [0..1], or < 0 to inherit Sheet/driver progress. */
  progress: number;
  durationMs: number;
  seed: string;
  x: number;
  y: number;
  w: number;
  h: number;
  fontSize: number;
  tooth: number;
  width?: number;
  taperStart?: number;
  taperEnd?: number;
  overshootStart?: number;
  overshootEnd?: number;
  bendMiddle?: number;
  returnLength?: number;
  returnDrift?: number;
}

interface CachedShape {
  key: string;
  mesh: MarkerShapeMesh;
  pieceLengthsPx: Float32Array;
  seedFrac: number;
}

interface MarkerEngineState {
  paper: string;
  paperGrain: number;
  paperOpacity: number;
  progress: number;
  autoPlay: boolean;
  calm: boolean;
  marks: MarkSpec[];
  cache: Map<string, CachedShape>;
  ticks: number;
}

// Prism OKLCH-derived default paper & marker palette (matches prism-ui/src/tokens/color.stylex.ts).
const PRISM_PAPER = '#fbfaf8';
const PRISM_COLORS: Record<string, [number, number, number]> = {
  yellow: [255, 221, 0],
  page: [253, 234, 120],
  pink: [255, 112, 170],
  blue: [90, 170, 255],
  orange: [232, 114, 62],
  accent: [232, 114, 62],
  berry: [150, 34, 94],
  graphite: [44, 42, 41],
};

// Default 3-variant Prism showcase when rendered standalone (e.g. `dotwork preview marker.dotwork --metal`).
const DEFAULT_MARKS: readonly MarkSpec[] = [
  {
    id: 'highlight-mark',
    variant: 'highlight',
    medium: 'highlighter',
    color: '#ffdd00',
    opacity: 0.48,
    progress: -1,
    durationMs: HIGHLIGHT_DEFAULTS.durationMs,
    seed: 'the one thing',
    x: 0.14,
    y: 0.16,
    w: 0.72,
    h: 0.14,
    fontSize: 1.0,
    tooth: 0.18,
  },
  {
    id: 'underline-mark',
    variant: 'underline',
    medium: 'felt',
    color: '#e8723e',
    opacity: 0.94,
    progress: -1,
    durationMs: UNDERLINE_DEFAULTS.durationMs,
    seed: 'every time',
    x: 0.16,
    y: 0.44,
    w: 0.68,
    h: 0.13,
    fontSize: 1.0,
    tooth: 0.22,
    width: UNDERLINE_DEFAULTS.width,
    taperStart: UNDERLINE_DEFAULTS.taperStart,
    taperEnd: UNDERLINE_DEFAULTS.taperEnd,
    overshootStart: UNDERLINE_DEFAULTS.overshootStart,
    overshootEnd: UNDERLINE_DEFAULTS.overshootEnd,
    bendMiddle: UNDERLINE_DEFAULTS.bendMiddle,
    returnLength: UNDERLINE_DEFAULTS.returnLength,
    returnDrift: UNDERLINE_DEFAULTS.returnDrift,
  },
  {
    id: 'circle-mark',
    variant: 'circle',
    medium: 'pencil',
    color: '#96225e',
    opacity: 0.92,
    progress: -1,
    durationMs: CIRCLE_DEFAULTS.durationMs,
    seed: '42',
    x: 0.30,
    y: 0.71,
    w: 0.40,
    h: 0.16,
    fontSize: 1.0,
    tooth: 0.56,
    width: CIRCLE_DEFAULTS.width,
    taperStart: CIRCLE_DEFAULTS.taperStart,
    taperEnd: CIRCLE_DEFAULTS.taperEnd,
  },
];

function num(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

function optNum(v: unknown): number | undefined {
  return typeof v === 'number' && Number.isFinite(v) ? v : undefined;
}

function bool(v: unknown, fallback: boolean): boolean {
  if (typeof v === 'boolean') return v;
  if (typeof v === 'number') return v !== 0;
  if (typeof v === 'string') return v === 'true' || v === '1';
  return fallback;
}

function str(v: unknown, fallback: string): string {
  if (typeof v === 'number' && Number.isFinite(v)) return String(v);
  return typeof v === 'string' && v.trim().length > 0 ? v.trim() : fallback;
}

function clamp01(v: number): number {
  return v < 0 ? 0 : v > 1 ? 1 : v;
}

function parseVariant(v: unknown, fallback: MarkerVariant): MarkerVariant {
  if (v === 'highlight' || v === 'underline' || v === 'circle') return v;
  return fallback;
}

function parseMedium(v: unknown, variant: MarkerVariant): MarkerMedium {
  if (v === 'highlighter' || v === 'felt' || v === 'pencil') return v;
  return variant === 'highlight' ? 'highlighter' : 'felt';
}

function mediumToByte(medium: MarkerMedium): number {
  if (medium === 'highlighter') return 0;
  if (medium === 'felt') return 128;
  return 255;
}

function parseColorRgb(raw: string, fallback: [number, number, number]): [number, number, number] {
  const clean = raw.trim().toLowerCase();
  const named = PRISM_COLORS[clean];
  if (named) return named;

  if (clean.startsWith('#')) {
    const hex = clean.slice(1);
    if (hex.length === 3) {
      const r = parseInt(hex[0]! + hex[0]!, 16);
      const g = parseInt(hex[1]! + hex[1]!, 16);
      const b = parseInt(hex[2]! + hex[2]!, 16);
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) return [r, g, b];
    } else if (hex.length === 6 || hex.length === 8) {
      const n = parseInt(hex.slice(0, 6), 16);
      if (Number.isFinite(n)) return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }
  }

  const rgbMatch = /^rgba?\(\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)/.exec(clean);
  if (rgbMatch) {
    return [
      Math.max(0, Math.min(255, Math.round(Number(rgbMatch[1])))),
      Math.max(0, Math.min(255, Math.round(Number(rgbMatch[2])))),
      Math.max(0, Math.min(255, Math.round(Number(rgbMatch[3])))),
    ];
  }

  return fallback;
}

function parseMarkFromArgs(
  id: string,
  args: Record<string, unknown>,
  tokens: Record<string, unknown>,
  fallback: MarkSpec,
): MarkSpec {
  const variant = parseVariant(args.variant, fallback.variant);
  const medium = parseMedium(args.medium, variant);
  const defaultColor =
    variant === 'highlight'
      ? str(tokens.markerYellow ?? tokens.marker, '#ffdd00')
      : str(tokens.accent ?? tokens.markerOrange, '#e8723e');
  const defaultOpacity = medium === 'highlighter' ? 0.44 : 0.94;
  const defaultDuration =
    variant === 'circle'
      ? CIRCLE_DEFAULTS.durationMs
      : variant === 'underline'
        ? UNDERLINE_DEFAULTS.durationMs
        : HIGHLIGHT_DEFAULTS.durationMs;

  return {
    id,
    variant,
    medium,
    color: str(args.color ?? args.tint, fallback.color || defaultColor),
    opacity: clamp01(num(args.opacity, args.medium !== undefined ? defaultOpacity : fallback.opacity)),
    progress: num(args.progress, fallback.progress),
    durationMs: Math.max(80, num(args.durationMs, defaultDuration)),
    seed: str(args.seed, fallback.seed),
    x: num(args.x, fallback.x),
    y: num(args.y, fallback.y),
    w: Math.max(0.02, num(args.w, fallback.w)),
    h: Math.max(0.02, num(args.h, fallback.h)),
    fontSize: Math.max(0.25, num(args.fontSize, fallback.fontSize)),
    tooth: clamp01(num(args.tooth, medium === 'pencil' ? 0.56 : fallback.tooth)),
    width: optNum(args.width),
    taperStart: optNum(args.taperStart),
    taperEnd: optNum(args.taperEnd),
    overshootStart: optNum(args.overshootStart),
    overshootEnd: optNum(args.overshootEnd),
    bendMiddle: optNum(args.bendMiddle),
    returnLength: optNum(args.returnLength),
    returnDrift: optNum(args.returnDrift),
  };
}

function syncStateFromScene(doc: WebEngineScene, state: MarkerEngineState): void {
  const sheet = doc.firstTag('Sheet');
  const params = doc.params ?? {};
  const tokens = doc.tokens ?? {};
  const drivers = doc.drivers ?? {};
  const variants = doc.variants ?? {};
  const roles = (doc as unknown as { roles?: Record<string, string> }).roles ?? {};

  // Surface / paper backdrop
  const rawPaper =
    sheet?.args.paper ??
    params.paper ??
    roles.surface ??
    tokens.ground ??
    tokens.surface ??
    PRISM_PAPER;
  state.paper = str(rawPaper, PRISM_PAPER);
  state.paperGrain = clamp01(num(sheet?.args.paperGrain ?? params.paperGrain, 0.22));
  const transparent = bool(sheet?.args.transparent ?? params.transparent, false);
  state.paperOpacity = transparent ? 0.0 : 1.0;

  // Reduced motion (`calm` variant or explicit prop/param)
  state.calm = bool(variants.calm ?? sheet?.args.calm ?? params.calm, false);
  state.autoPlay = bool(params.autoPlay, false);

  // Draw-in progress: explicit driver (`progress` or `scroll`) > param > Sheet arg > default 1.0
  const driverProgress =
    typeof drivers.progress === 'number'
      ? drivers.progress
      : typeof drivers.scroll === 'number'
        ? drivers.scroll
        : undefined;
  const explicitProgress =
    driverProgress !== undefined
      ? driverProgress
      : optNum(params.progress) ?? optNum(sheet?.args.progress);
  state.progress = explicitProgress !== undefined ? clamp01(explicitProgress) : 1.0;

  // Resolve Mark list:
  // 1) `.pc` scene `<Mark>` elements (Studio tuning bench / multi-mark scene)
  // 2) Single-mark SwiftUI/cross-target `params` (e.g. `DotworkView("marker").param("variant", "underline")`)
  // 3) Standalone 3-variant Prism showcase default
  const markNodes = doc.byTag('Mark');
  if (markNodes.length > 0) {
    const next: MarkSpec[] = new Array(markNodes.length);
    for (let i = 0; i < markNodes.length; i += 1) {
      const node = markNodes[i]!;
      const fb = DEFAULT_MARKS[i % DEFAULT_MARKS.length]!;
      next[i] = parseMarkFromArgs(node.name ?? node.id ?? `mark-${i + 1}`, node.args, tokens, fb);
    }
    state.marks = next;
    return;
  }

  const hasSingleMarkParams =
    params.variant !== undefined ||
    params.medium !== undefined ||
    params.color !== undefined ||
    params.tint !== undefined ||
    params.x !== undefined ||
    params.w !== undefined ||
    params.seed !== undefined ||
    roles.ink !== undefined;

  if (hasSingleMarkParams) {
    const mergedArgs: Record<string, unknown> = {
      ...(sheet?.args ?? {}),
      ...params,
      ...(roles.ink && params.color === undefined ? { color: roles.ink } : {}),
    };
    const singleFallback: MarkSpec = {
      ...DEFAULT_MARKS[1]!,
      id: 'mounted-mark',
      x: 0.10,
      y: 0.28,
      w: 0.80,
      h: 0.44,
    };
    state.marks = [parseMarkFromArgs('mounted-mark', mergedArgs, tokens, singleFallback)];
    return;
  }

  if (state.marks.length === 0) {
    state.marks = DEFAULT_MARKS.map((m) => ({ ...m }));
  }
}

function getOrBuildCachedShape(
  state: MarkerEngineState,
  mark: MarkSpec,
  width: number,
  height: number,
): CachedShape {
  const line = makeLineBoxFromNormalized(mark.x, mark.y, mark.w, mark.h, width, height);
  // Optical em size scales naturally with target LineBox height & `fontSize` (em multiplier).
  const baseEm = (line.bottom - line.top) / 1.28;
  const em = Math.max(8, baseEm * mark.fontSize);

  const key = [
    mark.variant,
    mark.seed,
    Math.round(line.left * 2),
    Math.round(line.top * 2),
    Math.round(line.right * 2),
    Math.round(line.bottom * 2),
    Math.round(em * 4),
    mark.width ?? '',
    mark.taperStart ?? '',
    mark.taperEnd ?? '',
    mark.overshootStart ?? '',
    mark.overshootEnd ?? '',
    mark.bendMiddle ?? '',
    mark.returnLength ?? '',
    mark.returnDrift ?? '',
    mark.durationMs,
  ].join('|');

  const hit = state.cache.get(mark.id);
  if (hit && hit.key === key) {
    return hit;
  }

  const tuning: MarkerTuning = {
    width: mark.width,
    taperStart: mark.taperStart,
    taperEnd: mark.taperEnd,
    overshootStart: mark.overshootStart,
    overshootEnd: mark.overshootEnd,
    bendMiddle: mark.bendMiddle,
    returnLength: mark.returnLength,
    returnDrift: mark.returnDrift,
    durationMs: mark.durationMs,
  };
  const seedHash = hashString(`${mark.variant}:${mark.seed}`);
  const mesh = buildMarkerShape(mark.variant, [line], em, seedHash, tuning);

  const pieceLengthsPx = new Float32Array(mesh.pieces.length);
  for (let p = 0; p < mesh.pieces.length; p += 1) {
    const piece = mesh.pieces[p]!;
    let lenPx = 0;
    for (let r = 0; r < piece.ribbons.length; r += 1) {
      const segs = piece.ribbons[r]!.segments;
      for (let s = 0; s < segs.length; s += 1) {
        const seg = segs[s]!;
        const c0x = (seg.p0Lx + seg.p0Rx) * 0.5;
        const c0y = (seg.p0Ly + seg.p0Ry) * 0.5;
        const c1x = (seg.p1Lx + seg.p1Rx) * 0.5;
        const c1y = (seg.p1Ly + seg.p1Ry) * 0.5;
        lenPx += Math.hypot(c1x - c0x, c1y - c0y);
      }
    }
    pieceLengthsPx[p] = Math.max(1, lenPx);
  }

  const entry: CachedShape = {
    key,
    mesh,
    pieceLengthsPx,
    seedFrac: (seedHash & 255) / 255,
  };
  if (state.cache.size > 64) {
    state.cache.clear();
  }
  state.cache.set(mark.id, entry);
  return entry;
}

function resolveMarkProgress(
  state: MarkerEngineState,
  mark: MarkSpec,
  timeSecs: number,
): number {
  if (state.calm) return 1.0;
  if (mark.progress >= 0) return clamp01(mark.progress);
  if (state.autoPlay) {
    const durSecs = Math.max(0.15, mark.durationMs / 1000);
    return clamp01(timeSecs / durSecs);
  }
  return state.progress;
}

export const plugin = defineGpuEngine<MarkerEngineState>({
  schema,
  instanceLayout: [
    { name: 'p0_left', format: 'f32x2' },
    { name: 'p0_right', format: 'f32x2' },
    { name: 'p1_left', format: 'f32x2' },
    { name: 'p1_right', format: 'f32x2' },
    { name: 'uv_span', format: 'f32x4' },
    { name: 'timing', format: 'f32x4' },
    { name: 'color', format: 'unorm8x4' },
    { name: 'style_meta', format: 'unorm8x4' },
  ],
  maxInstances: 1024,
  maxTriangles: 2048,
  fixedStepSecs: 1 / 60,
  seed: 42,
  passes: [
    {
      id: 'marker',
      wgsl: 'passes/marker.wgsl',
      blend: 'premultiplied-alpha',
      loadOp: 'clear',
      onResize: 'clear',
      drawMode: 'instanced-quads',
    },
    {
      id: 'present',
      wgsl: 'passes/present.wgsl',
      blend: 'none',
      loadOp: 'clear',
      isFinalPresent: true,
    },
  ],
  init() {
    return {
      paper: PRISM_PAPER,
      paperGrain: 0.22,
      paperOpacity: 1.0,
      progress: 1.0,
      autoPlay: false,
      calm: false,
      marks: DEFAULT_MARKS.map((m) => ({ ...m })),
      cache: new Map(),
      ticks: 0,
    };
  },
  update(state, doc, _dt, ctx) {
    syncStateFromScene(doc, state);
    state.ticks += 1;

    const view = ctx.instances.view;
    const stride = ctx.instances.strideBytes;
    const capacity = ctx.instances.capacity;
    let instanceCount = 0;

    const [pr, pg, pb] = parseColorRgb(state.paper, [251, 250, 248]);
    ctx.setUniforms([pr / 255, pg / 255, pb / 255, state.paperGrain, state.paperOpacity, 0, 0, 0]);

    // Instance 0: full-screen linear paper reset quad.
    // Overwrites the rgba16float offscreen buffer cleanly on every frame so scrubbing
    // `progress` backward or changing variants never ghosts even when Metal uses loadOp="load".
    if (capacity > 0) {
      const base = 0;
      view.setFloat32(base + 0, 0, true);
      view.setFloat32(base + 4, 0, true);
      view.setFloat32(base + 8, 0, true);
      view.setFloat32(base + 12, 0, true);
      view.setFloat32(base + 16, 0, true);
      view.setFloat32(base + 20, 0, true);
      view.setFloat32(base + 24, 0, true);
      view.setFloat32(base + 28, 0, true);
      view.setFloat32(base + 32, 0, true);
      view.setFloat32(base + 36, 1, true);
      view.setFloat32(base + 40, 1, true);
      view.setFloat32(base + 44, 1, true);
      view.setFloat32(base + 48, 0, true);
      view.setFloat32(base + 52, 1, true);
      view.setFloat32(base + 56, 1, true);
      view.setFloat32(base + 60, 1, true);
      view.setUint8(base + 64, pr);
      view.setUint8(base + 65, pg);
      view.setUint8(base + 66, pb);
      view.setUint8(base + 67, 255);
      view.setUint8(base + 68, 0);
      view.setUint8(base + 69, 0);
      view.setUint8(base + 70, 0);
      view.setUint8(base + 71, 255); // isBackdrop = 1.0
      instanceCount = 1;
    }

    // Also populate `ctx.triangles` when provided by Web/stepper hosts (note: Apple JSC omits `ctx.triangles`).
    const tri = ctx.triangles;
    let vCursor = 0;
    let iCursor = 0;

    for (let mIdx = 0; mIdx < state.marks.length; mIdx += 1) {
      const mark = state.marks[mIdx]!;
      const progress01 = resolveMarkProgress(state, mark, ctx.time);
      if (progress01 <= 0.0001) continue;

      const cached = getOrBuildCachedShape(state, mark, ctx.width, ctx.height);
      const [cr, cg, cb] = parseColorRgb(mark.color, [232, 114, 62]);
      const alphaByte = Math.max(0, Math.min(255, Math.round(mark.opacity * 255)));
      const medByte = mediumToByte(mark.medium);
      const toothByte = Math.max(0, Math.min(255, Math.round(mark.tooth * 255)));
      const seedByte = Math.max(0, Math.min(255, Math.round(cached.seedFrac * 255)));

      const pieces = cached.mesh.pieces;
      for (let p = 0; p < pieces.length; p += 1) {
        const piece = pieces[p]!;
        const reveal = evaluatePieceReveal(piece, cached.mesh.totalDurationMs, progress01, state.calm);
        if (reveal <= 0.0001) continue;

        const totalLenPx = cached.pieceLengthsPx[p] ?? 1;
        const ribbons = piece.ribbons;
        for (let r = 0; r < ribbons.length; r += 1) {
          const ribbon = ribbons[r]!;
          // Early cull: crossing/return ribbon never enters GPU before the pen reaches `s0`.
          if (reveal <= ribbon.s0 + 0.00005) continue;

          const segs = ribbon.segments;
          for (let s = 0; s < segs.length; s += 1) {
            const seg = segs[s]!;
            if (seg.u0 > reveal + 0.002) continue;
            if (instanceCount >= capacity) break;

            const base = instanceCount * stride;
            view.setFloat32(base + 0, seg.p0Lx, true);
            view.setFloat32(base + 4, seg.p0Ly, true);
            view.setFloat32(base + 8, seg.p0Rx, true);
            view.setFloat32(base + 12, seg.p0Ry, true);
            view.setFloat32(base + 16, seg.p1Lx, true);
            view.setFloat32(base + 20, seg.p1Ly, true);
            view.setFloat32(base + 24, seg.p1Rx, true);
            view.setFloat32(base + 28, seg.p1Ry, true);
            view.setFloat32(base + 32, seg.u0, true);
            view.setFloat32(base + 36, seg.u1, true);
            view.setFloat32(base + 40, seg.halfW0, true);
            view.setFloat32(base + 44, seg.halfW1, true);
            view.setFloat32(base + 48, seg.s0, true);
            view.setFloat32(base + 52, seg.s1, true);
            view.setFloat32(base + 56, reveal, true);
            view.setFloat32(base + 60, totalLenPx, true);
            view.setUint8(base + 64, cr);
            view.setUint8(base + 65, cg);
            view.setUint8(base + 66, cb);
            view.setUint8(base + 67, alphaByte);
            view.setUint8(base + 68, medByte);
            view.setUint8(base + 69, toothByte);
            view.setUint8(base + 70, seedByte);
            view.setUint8(base + 71, 0); // isBackdrop = 0
            instanceCount += 1;

            if (tri && vCursor + 4 <= tri.maxVertices && iCursor + 6 <= tri.maxIndices) {
              const vOff = vCursor * 4;
              tri.vertices[vOff + 0] = seg.p0Lx;
              tri.vertices[vOff + 1] = seg.p0Ly;
              tri.vertices[vOff + 2] = seg.u0;
              tri.vertices[vOff + 3] = -1;

              tri.vertices[vOff + 4] = seg.p0Rx;
              tri.vertices[vOff + 5] = seg.p0Ry;
              tri.vertices[vOff + 6] = seg.u0;
              tri.vertices[vOff + 7] = 1;

              tri.vertices[vOff + 8] = seg.p1Lx;
              tri.vertices[vOff + 9] = seg.p1Ly;
              tri.vertices[vOff + 10] = seg.u1;
              tri.vertices[vOff + 11] = -1;

              tri.vertices[vOff + 12] = seg.p1Rx;
              tri.vertices[vOff + 13] = seg.p1Ry;
              tri.vertices[vOff + 14] = seg.u1;
              tri.vertices[vOff + 15] = 1;

              tri.indices[iCursor + 0] = vCursor;
              tri.indices[iCursor + 1] = vCursor + 2;
              tri.indices[iCursor + 2] = vCursor + 1;
              tri.indices[iCursor + 3] = vCursor + 1;
              tri.indices[iCursor + 4] = vCursor + 2;
              tri.indices[iCursor + 5] = vCursor + 3;
              vCursor += 4;
              iCursor += 6;
            }
          }
        }
      }
    }

    if (tri) {
      tri.vertexCount = vCursor;
      tri.indexCount = iCursor;
    }

    return instanceCount;
  },
  fallbackPaint2d(ctx2d, state, doc, frame) {
    syncStateFromScene(doc, state);
    const [pr, pg, pb] = parseColorRgb(state.paper, [251, 250, 248]);
    if (state.paperOpacity > 0.01) {
      ctx2d.fillStyle = `rgb(${pr}, ${pg}, ${pb})`;
      ctx2d.fillRect(0, 0, frame.width, frame.height);
    } else {
      ctx2d.clearRect(0, 0, frame.width, frame.height);
    }

    for (let mIdx = 0; mIdx < state.marks.length; mIdx += 1) {
      const mark = state.marks[mIdx]!;
      const progress01 = resolveMarkProgress(state, mark, frame.time);
      if (progress01 <= 0.0001) continue;

      const cached = getOrBuildCachedShape(state, mark, frame.width, frame.height);
      const [cr, cg, cb] = parseColorRgb(mark.color, [232, 114, 62]);
      ctx2d.save();
      ctx2d.fillStyle = `rgba(${cr}, ${cg}, ${cb}, ${mark.opacity})`;
      if (mark.medium === 'highlighter') {
        ctx2d.globalCompositeOperation = 'multiply';
      }

      for (let p = 0; p < cached.mesh.pieces.length; p += 1) {
        const piece = cached.mesh.pieces[p]!;
        const reveal = evaluatePieceReveal(piece, cached.mesh.totalDurationMs, progress01, state.calm);
        if (reveal <= 0.0001) continue;

        for (let r = 0; r < piece.ribbons.length; r += 1) {
          const ribbon = piece.ribbons[r]!;
          if (reveal <= ribbon.s0 + 0.00005) continue;

          // Build one closed polygon per visible ribbon prefix so there are zero Canvas2D seam lines.
          const leftPts: Array<[number, number]> = [];
          const rightPts: Array<[number, number]> = [];
          for (let s = 0; s < ribbon.segments.length; s += 1) {
            const seg = ribbon.segments[s]!;
            if (seg.u0 > reveal) break;
            if (leftPts.length === 0) {
              leftPts.push([seg.p0Lx, seg.p0Ly]);
              rightPts.push([seg.p0Rx, seg.p0Ry]);
            }
            if (seg.u1 <= reveal) {
              leftPts.push([seg.p1Lx, seg.p1Ly]);
              rightPts.push([seg.p1Rx, seg.p1Ry]);
            } else {
              const span = Math.max(1e-6, seg.u1 - seg.u0);
              const frac = clamp01((reveal - seg.u0) / span);
              leftPts.push([
                seg.p0Lx + (seg.p1Lx - seg.p0Lx) * frac,
                seg.p0Ly + (seg.p1Ly - seg.p0Ly) * frac,
              ]);
              rightPts.push([
                seg.p0Rx + (seg.p1Rx - seg.p0Rx) * frac,
                seg.p0Ry + (seg.p1Ry - seg.p0Ry) * frac,
              ]);
              break;
            }
          }

          if (leftPts.length >= 2) {
            ctx2d.beginPath();
            ctx2d.moveTo(leftPts[0]![0], leftPts[0]![1]);
            for (let i = 1; i < leftPts.length; i += 1) {
              ctx2d.lineTo(leftPts[i]![0], leftPts[i]![1]);
            }
            for (let i = rightPts.length - 1; i >= 0; i -= 1) {
              ctx2d.lineTo(rightPts[i]![0], rightPts[i]![1]);
            }
            ctx2d.closePath();
            ctx2d.fill();
          }
        }
      }
      ctx2d.restore();
    }
  },
  bounds(doc, width, height) {
    const out: Record<string, { x: number; y: number; width: number; height: number }> = {};
    const marks = doc.byTag('Mark');
    for (let i = 0; i < marks.length; i += 1) {
      const node = marks[i]!;
      const id = node.sourceId ?? node.name ?? node.id ?? `mark-${i + 1}`;
      const fb = DEFAULT_MARKS[i % DEFAULT_MARKS.length]!;
      const x = num(node.args.x, fb.x) * width;
      const y = num(node.args.y, fb.y) * height;
      const w = Math.max(8, num(node.args.w, fb.w) * width);
      const h = Math.max(8, num(node.args.h, fb.h) * height);
      out[id] = { x: x - 12, y: y - 12, width: w + 24, height: h + 24 };
    }
    return out;
  },
  hitTest(x, y, doc, width, height) {
    const marks = doc.byTag('Mark');
    for (let i = marks.length - 1; i >= 0; i -= 1) {
      const node = marks[i]!;
      const fb = DEFAULT_MARKS[i % DEFAULT_MARKS.length]!;
      const bx = num(node.args.x, fb.x) * width - 12;
      const by = num(node.args.y, fb.y) * height - 12;
      const bw = Math.max(8, num(node.args.w, fb.w) * width) + 24;
      const bh = Math.max(8, num(node.args.h, fb.h) * height) + 24;
      if (x >= bx && x <= bx + bw && y >= by && y <= by + bh) {
        return node.sourceId ?? node.name ?? node.id ?? `mark-${i + 1}`;
      }
    }
    return null;
  },
  snapshot(state) {
    return {
      paper: state.paper,
      paperGrain: state.paperGrain,
      paperOpacity: state.paperOpacity,
      progress: state.progress,
      autoPlay: state.autoPlay,
      calm: state.calm,
      marks: state.marks.map((m) => ({ ...m })),
      ticks: state.ticks,
    };
  },
  restore(state, saved) {
    if (!saved || typeof saved !== 'object') return;
    const prev = saved as Partial<MarkerEngineState>;
    if (typeof prev.paper === 'string') state.paper = prev.paper;
    if (typeof prev.paperGrain === 'number') state.paperGrain = prev.paperGrain;
    if (typeof prev.paperOpacity === 'number') state.paperOpacity = prev.paperOpacity;
    if (typeof prev.progress === 'number') state.progress = prev.progress;
    if (typeof prev.autoPlay === 'boolean') state.autoPlay = prev.autoPlay;
    if (typeof prev.calm === 'boolean') state.calm = prev.calm;
    if (Array.isArray(prev.marks)) {
      state.marks = prev.marks.map((m) => ({ ...m }));
      state.cache.clear();
    }
    if (typeof prev.ticks === 'number') state.ticks = prev.ticks;
  },
});

export default plugin;
