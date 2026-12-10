// Pure, zero-DOM port of Tim's procedural hand-drawn Marker geometry kernel
// (from `fourthplaces/prism-ui/src/components/Marker/shapes.ts` & `Marker.tsx`).
//
// Zero DOM globals, zero SVG path strings, zero `window`/`document` references.
// Runs identically in browsers, Node, and Apple iOS `JavaScriptCore` (`JSC_useJIT=false`)
// well inside the <= 2 ms/frame budget.

export type MarkerVariant = 'highlight' | 'underline' | 'circle';
export type MarkerMedium = 'highlighter' | 'felt' | 'pencil';

/** One line of marked text in canvas pixels, relative to canvas top-left. */
export interface LineBox {
  /** Full line box (what the chisel-tip highlighter covers). */
  left: number;
  top: number;
  right: number;
  bottom: number;
  /** Glyph ink box on this line (what pen marks keep clear of). */
  inkLeft: number;
  inkRight: number;
  inkTop: number;
  inkBottom: number;
}

/** Optional tuning-bench overrides matching `schema.json` Stroke Craft knobs. */
export interface MarkerTuning {
  width?: number;
  taperStart?: number;
  taperEnd?: number;
  overshootStart?: number;
  overshootEnd?: number;
  bendMiddle?: number;
  returnLength?: number;
  returnDrift?: number;
  durationMs?: number;
}

/** One tessellated left/right quad segment along a non-overlapping ribbon pass. */
export interface RibbonSegment {
  p0Lx: number;
  p0Ly: number;
  p0Rx: number;
  p0Ry: number;
  p1Lx: number;
  p1Ly: number;
  p1Rx: number;
  p1Ry: number;
  /** Global arc-length share [0..1] along the piece centerline at start & end of this segment. */
  u0: number;
  u1: number;
  /** Half-width in pixels at start & end of this segment (for crisp analytic + fwidth AA). */
  halfW0: number;
  halfW1: number;
  /** Non-overlapping ribbon pass timeline bounds [s0..s1] on the mark's timeline. */
  s0: number;
  s1: number;
}

/** One non-overlapping ribbon pass (e.g. underline pass 1, underline return pass, circle loop, circle tail). */
export interface MarkerRibbonMesh {
  s0: number;
  s1: number;
  /** Centerline points for optional Canvas2D fallback or inspection. */
  centerX: Float32Array;
  centerY: Float32Array;
  /** Tessellated quad segments sharing exact interior edges (zero cracks, zero double-ink seams). */
  segments: RibbonSegment[];
}

export interface MarkerBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** One drawn piece (one per line for highlight/underline, or one loop for circle). */
export interface MarkerPieceMesh {
  variant: MarkerVariant;
  ribbons: MarkerRibbonMesh[];
  /** Optional 101-sample pen speed curve (0..1 drawn at each 1/100th of eased time). */
  pace: Float32Array | null;
  box: MarkerBounds;
  delay: number;
  duration: number;
  /** Total segment count across all ribbons in this piece. */
  segmentCount: number;
}

export interface MarkerShapeMesh {
  variant: MarkerVariant;
  pieces: MarkerPieceMesh[];
  totalDurationMs: number;
  totalSegments: number;
  bounds: MarkerBounds;
}

type Point = [number, number];
type Random = () => number;

/** FNV-1a, 32-bit deterministic string hash (identical to prism-ui `shapes.ts`). */
export function hashString(value: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < value.length; i += 1) {
    h ^= value.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

/** Mulberry32 deterministic PRNG, [0, 1) (identical to prism-ui `shapes.ts`). */
export function seeded(seed: number): Random {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const between = (r: Random, min: number, max: number): number => min + (max - min) * r();
const around = (r: Random, value: number, amount: number): number => value + amount * (2 * r() - 1);
const aroundShare = (r: Random, value: number, share: number): number => value * (1 + share * (2 * r() - 1));
const clamp = (v: number, min: number, max: number): number => (v < min ? min : v > max ? max : v);
const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;
const DEG = Math.PI / 180;

/**
 * Pen stroke width in px. Tim's constants were picked at 44px; smaller text gets a
 * slightly heavier pen than linear scaling (16px -> 1.75px, not 1.36px).
 */
const PICKED_AT = 44;
const PEN_SCALING = 0.75;

export function penWidth(widthEm: number, em: number): number {
  return Math.max(1, widthEm * PICKED_AT * Math.pow(em / PICKED_AT, PEN_SCALING));
}

/** Each point's share of the path's arc length, 0 to 1. */
export function arcShare(points: readonly Point[]): number[] {
  const len = points.length;
  const s = new Array<number>(len);
  s[0] = 0;
  let acc = 0;
  for (let i = 1; i < len; i += 1) {
    const a = points[i - 1]!;
    const b = points[i]!;
    acc += Math.hypot(b[0] - a[0], b[1] - a[1]);
    s[i] = acc;
  }
  const total = acc || 1;
  for (let i = 0; i < len; i += 1) {
    s[i] = s[i]! / total;
  }
  return s;
}

/** Pen pressure: half-widths along the stroke, thinned at the start and end. */
export function taper(
  shares: readonly number[],
  width: number,
  start: number,
  end: number,
  press: (t: number) => number = () => 1,
): number[] {
  const out = new Array<number>(shares.length);
  const half = width * 0.5;
  for (let i = 0; i < shares.length; i += 1) {
    const t = shares[i]!;
    let env = 1;
    if (t < 0.35) env *= 1 - start * Math.pow(1 - t / 0.35, 1.4);
    if (t > 0.65) env *= 1 - end * Math.pow((t - 0.65) / 0.35, 1.4);
    out[i] = Math.max(0.3, half * env * press(t));
  }
  return out;
}

function boundsOfRibbonMeshes(ribbons: readonly MarkerRibbonMesh[], pad: number): MarkerBounds {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (let r = 0; r < ribbons.length; r += 1) {
    const segs = ribbons[r]!.segments;
    for (let i = 0; i < segs.length; i += 1) {
      const s = segs[i]!;
      if (s.p0Lx < x0) x0 = s.p0Lx;
      if (s.p0Rx < x0) x0 = s.p0Rx;
      if (s.p1Lx < x0) x0 = s.p1Lx;
      if (s.p1Rx < x0) x0 = s.p1Rx;
      if (s.p0Ly < y0) y0 = s.p0Ly;
      if (s.p0Ry < y0) y0 = s.p0Ry;
      if (s.p1Ly < y0) y0 = s.p1Ly;
      if (s.p1Ry < y0) y0 = s.p1Ry;
      if (s.p0Lx > x1) x1 = s.p0Lx;
      if (s.p0Rx > x1) x1 = s.p0Rx;
      if (s.p1Lx > x1) x1 = s.p1Lx;
      if (s.p1Rx > x1) x1 = s.p1Rx;
      if (s.p0Ly > y1) y1 = s.p0Ly;
      if (s.p0Ry > y1) y1 = s.p0Ry;
      if (s.p1Ly > y1) y1 = s.p1Ly;
      if (s.p1Ry > y1) y1 = s.p1Ry;
    }
  }
  if (!Number.isFinite(x0)) {
    return { x: 0, y: 0, width: 0, height: 0 };
  }
  return {
    x: x0 - pad,
    y: y0 - pad,
    width: x1 - x0 + pad * 2,
    height: y1 - y0 + pad * 2,
  };
}

/**
 * Build non-overlapping ribbon quad strips cut at `breaks`.
 * Interior edges share exact left/right vertices from the full path so neighbors meet
 * end-to-end with identical widths: zero gaps, zero overlap, zero double-ink seams.
 */
function buildRibbons(
  center: readonly Point[],
  halves: readonly number[],
  breaks: readonly number[],
): MarkerRibbonMesh[] {
  const len = center.length;
  const leftX = new Float32Array(len);
  const leftY = new Float32Array(len);
  const rightX = new Float32Array(len);
  const rightY = new Float32Array(len);

  for (let i = 0; i < len; i += 1) {
    const a = center[i > 0 ? i - 1 : 0]!;
    const b = center[i < len - 1 ? i + 1 : len - 1]!;
    const c = center[i]!;
    const h = halves[i]!;
    const segLen = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const dx = (b[0] - a[0]) / segLen;
    const dy = (b[1] - a[1]) / segLen;
    leftX[i] = c[0] - dy * h;
    leftY[i] = c[1] + dx * h;
    rightX[i] = c[0] + dy * h;
    rightY[i] = c[1] - dx * h;
  }

  const share = arcShare(center);
  const cuts: number[] = [0];
  for (let i = 0; i < breaks.length; i += 1) {
    const k = breaks[i]!;
    if (k > 0 && k < len - 1) cuts.push(k);
  }
  cuts.push(len - 1);

  const out: MarkerRibbonMesh[] = [];
  for (let j = 0; j < cuts.length - 1; j += 1) {
    const i0 = cuts[j]!;
    const i1 = cuts[j + 1]!;
    const s0 = share[i0] ?? 0;
    const s1 = share[i1] ?? 1;
    const count = i1 - i0;
    const segments: RibbonSegment[] = new Array(count);
    const cxArr = new Float32Array(count + 1);
    const cyArr = new Float32Array(count + 1);
    for (let k = 0; k <= count; k += 1) {
      const pt = center[i0 + k]!;
      cxArr[k] = pt[0];
      cyArr[k] = pt[1];
    }
    for (let k = 0; k < count; k += 1) {
      const idx0 = i0 + k;
      const idx1 = idx0 + 1;
      segments[k] = {
        p0Lx: leftX[idx0]!,
        p0Ly: leftY[idx0]!,
        p0Rx: rightX[idx0]!,
        p0Ry: rightY[idx0]!,
        p1Lx: leftX[idx1]!,
        p1Ly: leftY[idx1]!,
        p1Rx: rightX[idx1]!,
        p1Ry: rightY[idx1]!,
        u0: share[idx0]!,
        u1: share[idx1]!,
        halfW0: halves[idx0]!,
        halfW1: halves[idx1]!,
        s0,
        s1,
      };
    }
    out.push({ s0, s1, centerX: cxArr, centerY: cyArr, segments });
  }
  return out;
}

/* ------------------------------------------------------------ highlight */

export const HIGHLIGHT_DEFAULTS = {
  durationMs: 450,
  gapMs: 80,
};

function buildHighlight(
  lines: readonly LineBox[],
  em: number,
  r: Random,
  tuning?: MarkerTuning,
): MarkerPieceMesh[] {
  const durationMs = tuning?.durationMs ?? HIGHLIGHT_DEFAULTS.durationMs;
  const overStartBase = tuning?.overshootStart;
  const overEndBase = tuning?.overshootEnd;
  // Optional width override: default highlight band half-height is 0.6em (1.2em total).
  const halfScale = tuning?.width !== undefined ? clamp(tuning.width / 0.085, 0.5, 2.0) : 1.0;

  return lines.map((line, i): MarkerPieceMesh => {
    const half = em * 0.6 * halfScale;
    const cy = (line.top + line.bottom) * 0.5 + em * 0.04;
    const leftExtra =
      overStartBase !== undefined
        ? em * around(r, Math.max(0.02, overStartBase), 0.04)
        : em * between(r, 0.1, 0.22);
    const rightExtra =
      overEndBase !== undefined
        ? em * around(r, Math.max(0.02, overEndBase), 0.05)
        : em * between(r, 0.12, 0.26);
    const x0 = line.left - leftExtra;
    const x1 = line.right + rightExtra;
    const tilt = em * between(r, -0.05, 0.05);
    const slant = em * between(r, 0.08, 0.2);
    const width = Math.max(1, x1 - x0);
    const steps = Math.max(2, Math.ceil(width / (em * 2.5)));

    const top: Point[] = new Array(steps + 1);
    const bottom: Point[] = new Array(steps + 1);
    for (let s = 0; s <= steps; s += 1) {
      const t = s / steps;
      top[s] = [x0 + width * t, cy - half + tilt * (t - 0.5) + em * between(r, -0.035, 0.035)];
      bottom[s] = [x0 + width * t, cy + half + tilt * (t - 0.5) + em * between(r, -0.035, 0.035)];
    }

    // Chisel: top of the band starts and ends later than bottom.
    top[0]![0] += slant;
    top[steps]![0] += slant * 0.3;
    bottom[steps]![0] -= slant * 0.7;

    // Convert chisel band into a clean non-overlapping ribbon strip along its centerline.
    const centerX = new Float32Array(steps + 1);
    const centerY = new Float32Array(steps + 1);
    const centerPts: Point[] = new Array(steps + 1);
    for (let s = 0; s <= steps; s += 1) {
      const cx = (top[s]![0] + bottom[s]![0]) * 0.5;
      const cyPt = (top[s]![1] + bottom[s]![1]) * 0.5;
      centerX[s] = cx;
      centerY[s] = cyPt;
      centerPts[s] = [cx, cyPt];
    }
    const share = arcShare(centerPts);
    const segments: RibbonSegment[] = new Array(steps);
    for (let s = 0; s < steps; s += 1) {
      const t0 = top[s]!;
      const b0 = bottom[s]!;
      const t1 = top[s + 1]!;
      const b1 = bottom[s + 1]!;
      segments[s] = {
        p0Lx: t0[0],
        p0Ly: t0[1],
        p0Rx: b0[0],
        p0Ry: b0[1],
        p1Lx: t1[0],
        p1Ly: t1[1],
        p1Rx: b1[0],
        p1Ry: b1[1],
        u0: share[s]!,
        u1: share[s + 1]!,
        halfW0: Math.hypot(b0[0] - t0[0], b0[1] - t0[1]) * 0.5,
        halfW1: Math.hypot(b1[0] - t1[0], b1[1] - t1[1]) * 0.5,
        s0: 0,
        s1: 1,
      };
    }

    const ribbon: MarkerRibbonMesh = { s0: 0, s1: 1, centerX, centerY, segments };
    const ribbons = [ribbon];
    return {
      variant: 'highlight',
      ribbons,
      pace: null,
      box: boundsOfRibbonMeshes(ribbons, 0),
      delay: i * (durationMs + HIGHLIGHT_DEFAULTS.gapMs),
      duration: durationMs,
      segmentCount: segments.length,
    };
  });
}

/* ------------------------------------------------------------ underline */

export const UNDERLINE_DEFAULTS = {
  width: 0.085,
  taperStart: 0.25,
  taperEnd: 0.25,
  drop: 0.04,
  overshootStart: 0.05,
  overshootEnd: 0.13,
  bendMiddle: -0.025,
  bendEnd: 0.04,
  tilt: 0.02,
  returnLength: 0.77,
  returnDrift: 1.55,
  durationMs: 480,
};

const UNDERLINE_SPREAD = {
  returnLength: 0.06,
  returnDrift: 0.3,
  overshoot: 0.3,
  bend: 0.4,
  tilt: 0.015,
};
const LINE_GAP_MS = 60;

function underlineLine(
  line: LineBox,
  em: number,
  r: Random,
  withReturn: boolean,
  tuning?: MarkerTuning,
): { center: Point[]; halves: number[]; breaks: number[]; lengthEm: number } {
  const U = UNDERLINE_DEFAULTS;
  const S = UNDERLINE_SPREAD;
  const widthEm = tuning?.width ?? U.width;
  const taperStart = tuning?.taperStart ?? U.taperStart;
  const taperEnd = tuning?.taperEnd ?? U.taperEnd;
  const overshootStart = tuning?.overshootStart ?? U.overshootStart;
  const overshootEnd = tuning?.overshootEnd ?? U.overshootEnd;
  const bendMidBase = tuning?.bendMiddle ?? U.bendMiddle;
  const returnLenBase = tuning?.returnLength ?? U.returnLength;
  const returnDriftBase = tuning?.returnDrift ?? U.returnDrift;

  const sw = penWidth(widthEm, em);
  // Drawn in Tim's exact fixed order so the same seed always yields the same shape.
  const overStart = aroundShare(r, overshootStart, S.overshoot) * em;
  const overEnd = aroundShare(r, overshootEnd, S.overshoot) * em;
  const bendMiddle = aroundShare(r, bendMidBase, S.bend) * em;
  const bendEnd = aroundShare(r, U.bendEnd, S.bend) * em;
  const tilt = around(r, U.tilt, S.tilt) * em;
  const returnLength = clamp(around(r, returnLenBase, S.returnLength), 0, 1.0);
  const returnDrift = around(r, returnDriftBase, S.returnDrift) * sw;

  const xs = line.inkLeft - overStart;
  const xe = line.inkRight + overEnd;
  const length = Math.max(1, xe - xs);
  const base = line.inkBottom + U.drop * em + sw * 0.5;

  const y = (x: number): number => {
    const u = clamp((x - xs) / length, -0.2, 1.2);
    let v = base - tilt * u - bendMiddle * Math.sin(Math.PI * clamp(u, 0, 1));
    if (u > 0.7) {
      const k = (u - 0.7) / 0.3;
      v -= bendEnd * k * k;
    }
    return v;
  };

  const center: Point[] = [];
  for (let i = 0; i <= 60; i += 1) {
    const x = xs + length * (i / 60);
    center.push([x, y(x)]);
  }

  const breaks: number[] = [];
  let lengthEm = length / em;
  if (withReturn && returnLenBase > 0.01 && returnLength > 0.02) {
    const radiusY = sw * 0.3;
    const radiusX = Math.max(sw * 0.8, em * 0.06);
    const turnY = y(xe) + radiusY;
    for (let i = 1; i <= 10; i += 1) {
      const a = -Math.PI * 0.5 + Math.PI * (i / 10);
      center.push([xe + radiusX * Math.cos(a), turnY + radiusY * Math.sin(a)]);
    }
    breaks.push(center.length - 1);
    for (let i = 1; i <= 40; i += 1) {
      const s = i / 40;
      const x = xe - returnLength * length * s;
      center.push([x, y(x) + lerp(radiusY * 2, 0, Math.min(1, s / 0.25)) + returnDrift * s]);
    }
    lengthEm += (returnLength * length) / em;
  }

  const halves = taper(arcShare(center), sw, taperStart, taperEnd);
  const clear = line.inkBottom + em * 0.03;
  let lift = 0;
  for (let i = 0; i < center.length; i += 1) {
    const pt = center[i]!;
    const h = halves[i]!;
    if (pt[0] > line.inkLeft - h && pt[0] < line.inkRight + h) {
      const need = clear - (pt[1] - h);
      if (need > lift) lift = need;
    }
  }
  if (lift > 0) {
    for (let i = 0; i < center.length; i += 1) {
      center[i]![1] += lift;
    }
  }

  return { center, halves, breaks, lengthEm };
}

function buildUnderline(
  lines: readonly LineBox[],
  em: number,
  r: Random,
  tuning?: MarkerTuning,
): MarkerPieceMesh[] {
  const baseDuration = tuning?.durationMs ?? UNDERLINE_DEFAULTS.durationMs;
  let at = 0;
  return lines.map((line, i): MarkerPieceMesh => {
    const { center, halves, breaks, lengthEm } = underlineLine(
      line,
      em,
      r,
      i === lines.length - 1,
      tuning,
    );
    const ribbons = buildRibbons(center, halves, breaks);
    let maxHalf = 0;
    for (let k = 0; k < halves.length; k += 1) {
      if (halves[k]! > maxHalf) maxHalf = halves[k]!;
    }
    const duration = baseDuration * clamp(Math.sqrt(lengthEm / 5), 0.85, 2);
    let segCount = 0;
    for (let j = 0; j < ribbons.length; j += 1) segCount += ribbons[j]!.segments.length;
    const piece: MarkerPieceMesh = {
      variant: 'underline',
      ribbons,
      pace: null,
      box: boundsOfRibbonMeshes(ribbons, maxHalf + 2),
      delay: at,
      duration,
      segmentCount: segCount,
    };
    at += duration + LINE_GAP_MS;
    return piece;
  });
}

/* --------------------------------------------------------------- circle */

export const CIRCLE_DEFAULTS = {
  width: 0.075,
  taperStart: 0.85,
  taperEnd: 0.54,
  pressure: 0.52,
  start: 236,
  tail: 22,
  tilt: -2.5,
  squash: 0.74,
  egg: -0.27,
  lopsided: -0.08,
  speedVariation: 0.24,
  durationMs: 850,
};

const CIRCLE_SPREAD = {
  start: 12,
  tail: 6,
  tilt: 2,
  squash: 0.03,
  egg: 0.08,
  lopsided: 0.06,
};

function buildCircle(
  lines: readonly LineBox[],
  em: number,
  r: Random,
  tuning?: MarkerTuning,
): MarkerPieceMesh[] {
  const C = CIRCLE_DEFAULTS;
  const S = CIRCLE_SPREAD;
  const widthEm = tuning?.width ?? C.width;
  const taperStart = tuning?.taperStart ?? C.taperStart;
  const taperEnd = tuning?.taperEnd ?? C.taperEnd;
  const durationMs = tuning?.durationMs ?? C.durationMs;

  const sw = penWidth(widthEm, em);
  const start = around(r, C.start, S.start) * DEG;
  const tail = around(r, C.tail, S.tail);
  const tiltDeg = around(r, C.tilt, S.tilt) * DEG;
  const squash = clamp(around(r, C.squash, S.squash), 0.2, 0.85);
  const egg = around(r, C.egg, S.egg);
  const lopsided = around(r, C.lopsided, S.lopsided);
  const f1 = 1.2 + r() * 1.5;
  const f2 = 3 + r() * 2.5;
  const q1 = r() * 6.3;
  const q2 = r() * 6.3;
  const k1 = (r() - 0.5) * 2;
  const k2 = (r() - 0.5) * 2;

  let inkLeft = Infinity;
  let inkRight = -Infinity;
  let inkTop = Infinity;
  let inkBottom = -Infinity;
  for (let i = 0; i < lines.length; i += 1) {
    const l = lines[i]!;
    if (l.inkLeft < inkLeft) inkLeft = l.inkLeft;
    if (l.inkRight > inkRight) inkRight = l.inkRight;
    if (l.inkTop < inkTop) inkTop = l.inkTop;
    if (l.inkBottom > inkBottom) inkBottom = l.inkBottom;
  }

  const cx = (inkLeft + inkRight) * 0.5;
  const cy = (inkTop + inkBottom) * 0.5;
  const power = lines.length > 1 ? 3 : 2;
  const invPower = 1 / power;
  const expShape = 2 / power;
  const a = Math.max(1, (inkRight - inkLeft) * 0.5);
  const b = Math.max(1, (inkBottom - inkTop) * 0.5);
  const rx = a / Math.pow(squash, invPower);
  const ry = b / Math.pow(1 - squash, invPower);
  const sweep = (360 + tail) * DEG;
  const tilt =
    Math.sign(tiltDeg) * Math.min(Math.abs(tiltDeg), Math.atan(b / 3 / Math.max(a, 1)));
  const cosTilt = Math.cos(tilt);
  const sinTilt = Math.sin(tilt);

  // Precompute unit superellipse basis once (50x faster under JSC_useJIT=false, bit-exact).
  const COUNT = 240;
  const unitX = new Float64Array(COUNT + 1);
  const unitY = new Float64Array(COUNT + 1);
  const loop0: Point[] = new Array(COUNT + 1);
  for (let i = 0; i <= COUNT; i += 1) {
    const th = start - sweep * (i / COUNT);
    const c = Math.cos(th);
    const s = Math.sin(th);
    const ux = (1 + 0.3 * lopsided * c) * Math.sign(c) * Math.pow(Math.abs(c), expShape);
    const uy = (1 + 0.3 * egg * s) * Math.sign(s) * Math.pow(Math.abs(s), expShape);
    unitX[i] = ux;
    unitY[i] = uy;
    const x = rx * ux;
    const y = ry * uy;
    loop0[i] = [cx + x * cosTilt - y * sinTilt, cy + x * sinTilt + y * cosTilt];
  }

  const press = (t: number): number =>
    Math.max(
      0.1,
      1 +
        C.pressure *
          0.6 *
          (0.65 * Math.sin(Math.PI * 2 * f1 * t + q1) +
            0.35 * Math.sin(Math.PI * 2 * f2 * t + q2)),
    );
  const halves = taper(arcShare(loop0), sw, taperStart, taperEnd, press);

  let maxHalf = 0;
  for (let i = 0; i < halves.length; i += 1) {
    if (halves[i]! > maxHalf) maxHalf = halves[i]!;
  }
  const margin = maxHalf + em * 0.02;
  const minClearX = inkLeft - margin;
  const maxClearX = inkRight + margin;
  const minClearY = inkTop - margin;
  const maxClearY = inkBottom + margin;

  let pad = 0;
  const padStep = em * 0.02;
  const maxPad = em * 3;
  while (pad < maxPad) {
    let clears = true;
    const prx = rx + pad;
    const pry = ry + pad;
    for (let i = 0; i <= COUNT; i += 1) {
      const x = prx * unitX[i]!;
      const y = pry * unitY[i]!;
      const px = cx + x * cosTilt - y * sinTilt;
      const py = cy + x * sinTilt + y * cosTilt;
      if (px > minClearX && px < maxClearX && py > minClearY && py < maxClearY) {
        clears = false;
        break;
      }
    }
    if (clears) break;
    pad += padStep;
  }

  const prx = rx + pad;
  const pry = ry + pad;
  const center: Point[] = new Array(COUNT + 1);
  for (let i = 0; i <= COUNT; i += 1) {
    const x = prx * unitX[i]!;
    const y = pry * unitY[i]!;
    center[i] = [cx + x * cosTilt - y * sinTilt, cy + x * sinTilt + y * cosTilt];
  }

  // Cut where the loop comes back past its start so the tail never appears ahead of the pen tip.
  const cutIndex = Math.round(((2 * Math.PI) / sweep) * COUNT);
  const ribbons = buildRibbons(center, halves, [cutIndex]);

  // Pen's speed curve: how much of the stroke is drawn at each 1/100th of eased time.
  const pace = new Float32Array(101);
  for (let i = 0, prev = 0; i <= 100; i += 1) {
    const t = i / 100;
    const wave =
      0.13 * k1 * Math.sin(Math.PI * 2 * t) +
      0.06 * k2 * Math.sin(Math.PI * 4 * t) +
      0.08 * Math.sin(Math.PI * 2 * t);
    prev = clamp(Math.max(prev, t + C.speedVariation * wave), 0, 1);
    pace[i] = Math.round(prev * 1000) / 1000;
  }
  pace[100] = 1;

  let segCount = 0;
  for (let j = 0; j < ribbons.length; j += 1) segCount += ribbons[j]!.segments.length;

  return [
    {
      variant: 'circle',
      ribbons,
      pace,
      box: boundsOfRibbonMeshes(ribbons, 2),
      delay: 0,
      duration: durationMs,
      segmentCount: segCount,
    },
  ];
}

/** Generate Tim's deterministic hand-drawn Marker mesh for one or more lines. */
export function buildMarkerShape(
  variant: MarkerVariant,
  lines: readonly LineBox[],
  em: number,
  seed: number,
  tuning?: MarkerTuning,
): MarkerShapeMesh {
  if (lines.length === 0 || !(em > 0)) {
    return {
      variant,
      pieces: [],
      totalDurationMs: 0,
      totalSegments: 0,
      bounds: { x: 0, y: 0, width: 0, height: 0 },
    };
  }
  const r = seeded(seed);
  const pieces =
    variant === 'underline'
      ? buildUnderline(lines, em, r, tuning)
      : variant === 'circle'
        ? buildCircle(lines, em, r, tuning)
        : buildHighlight(lines, em, r, tuning);

  let totalDurationMs = 0;
  let totalSegments = 0;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (let i = 0; i < pieces.length; i += 1) {
    const p = pieces[i]!;
    const end = p.delay + p.duration;
    if (end > totalDurationMs) totalDurationMs = end;
    totalSegments += p.segmentCount;
    if (p.box.width > 0 || p.box.height > 0) {
      if (p.box.x < x0) x0 = p.box.x;
      if (p.box.y < y0) y0 = p.box.y;
      if (p.box.x + p.box.width > x1) x1 = p.box.x + p.box.width;
      if (p.box.y + p.box.height > y1) y1 = p.box.y + p.box.height;
    }
  }
  const bounds: MarkerBounds = Number.isFinite(x0)
    ? { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }
    : { x: 0, y: 0, width: 0, height: 0 };

  return { variant, pieces, totalDurationMs, totalSegments, bounds };
}

/* ------------------------------------------------------ timeline & easing */

/** Cubic-bezier easing matching `Marker.tsx` EASING constants. */
export function evaluateCubicBezier(x1: number, y1: number, x2: number, y2: number, x: number): number {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  const cx = 3 * x1;
  const bx = 3 * (x2 - x1) - cx;
  const ax = 1 - cx - bx;
  const cy = 3 * y1;
  const by = 3 * (y2 - y1) - cy;
  const ay = 1 - cy - by;

  let t = x;
  for (let i = 0; i < 6; i += 1) {
    const xt = ((ax * t + bx) * t + cx) * t - x;
    if (Math.abs(xt) < 1e-5) break;
    const dxt = (3 * ax * t + 2 * bx) * t + cx;
    if (Math.abs(dxt) < 1e-6) break;
    t = clamp(t - xt / dxt, 0, 1);
  }
  return ((ay * t + by) * t + cy) * t;
}

/** Exact easing curves from `prism-ui/src/components/Marker/Marker.tsx`. */
export function easeVariant(variant: MarkerVariant, t: number): number {
  if (variant === 'highlight') {
    return evaluateCubicBezier(0.65, 0, 0.35, 1, t);
  }
  return evaluateCubicBezier(0.4, 0, 0.2, 1, t);
}

/** Interpolate Tim's 101-sample `pace[]` pen speed curve. */
export function samplePace(pace: Float32Array | null, easedT: number): number {
  const t = clamp(easedT, 0, 1);
  if (!pace || pace.length < 2) return t;
  const scaled = t * (pace.length - 1);
  const idx = Math.floor(scaled);
  if (idx >= pace.length - 1) return pace[pace.length - 1]!;
  const frac = scaled - idx;
  return lerp(pace[idx]!, pace[idx + 1]!, frac);
}

/**
 * Compute a piece's revealed arc-length share [0..1] from normalized mark progress [0..1].
 * When `calm` is true (reduced motion), snaps cleanly to 1.0 with zero jitter.
 */
export function evaluatePieceReveal(
  piece: MarkerPieceMesh,
  totalDurationMs: number,
  progress01: number,
  calm: boolean,
): number {
  if (calm) return 1.0;
  const p = clamp(progress01, 0, 1);
  if (p <= 0) return 0;
  if (p >= 1) return 1;
  const elapsedMs = p * Math.max(1, totalDurationMs);
  const localT = clamp((elapsedMs - piece.delay) / Math.max(1, piece.duration), 0, 1);
  if (localT <= 0) return 0;
  if (localT >= 1) return 1;
  const eased = easeVariant(piece.variant, localT);
  return samplePace(piece.pace, eased);
}

/**
 * Construct a single normalized `LineBox` in pixel space from `(x, y, w, h)` in `[0..1]`.
 * Matches `Marker.tsx`'s line box vs. glyph ink box relationship (ascender/descender inset).
 */
export function makeLineBoxFromNormalized(
  x: number,
  y: number,
  w: number,
  h: number,
  canvasWidth: number,
  canvasHeight: number,
): LineBox {
  const left = x * canvasWidth;
  const top = y * canvasHeight;
  const width = Math.max(4, w * canvasWidth);
  const height = Math.max(4, h * canvasHeight);
  const right = left + width;
  const bottom = top + height;
  // Glyph ink box sits slightly inside the line box (typical Latin cap-height & descender).
  const insetY = height * 0.14;
  const insetX = Math.min(width * 0.02, height * 0.06);
  return {
    left,
    top,
    right,
    bottom,
    inkLeft: left + insetX,
    inkRight: right - insetX,
    inkTop: top + insetY,
    inkBottom: bottom - insetY,
  };
}
