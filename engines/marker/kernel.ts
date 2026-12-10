// Pure, zero-DOM deterministic Mulberry32 stroke geometry kernel extracted from
// `fourthplaces/prism-ui` (`src/components/Marker/shapes.ts`).
//
// Shared across Dotwork Studio (`engines/marker/engine.ts`), Web Canvas/SVG, and
// 1:1 mirrored in SwiftUI (`PrismMarkerView.swift`) so the exact same seed produces
// identical hand-drawn highlight, two-pass felt-pen underline, and circle loops.

export type MarkerVariant = 'highlight' | 'underline' | 'circle';

export type Point = [number, number];
type Random = () => number;

export interface LineBox {
  left: number;
  top: number;
  right: number;
  bottom: number;
  inkLeft: number;
  inkRight: number;
  inkTop: number;
  inkBottom: number;
}

export interface MarkerRibbon {
  fill: string;
  center: string;
  fillPoints: Point[];
  centerPoints: Point[];
  brush: number;
  s0: number;
  s1: number;
}

export interface MarkerPiece {
  d?: string;
  polygon?: Point[];
  ribbons?: MarkerRibbon[];
  pace?: number[];
  box: { x: number; y: number; width: number; height: number };
  delay: number;
  duration: number;
}

export interface MarkerShape {
  pieces: MarkerPiece[];
}

export interface MarkerTuning {
  width?: number;
  taperStart?: number;
  taperEnd?: number;
  overshoot?: number;
  bendMiddle?: number;
  returnLength?: number;
  returnDrift?: number;
  pressure?: number;
  tail?: number;
  squash?: number;
  egg?: number;
  lopsided?: number;
  speedVariation?: number;
}

/** FNV-1a, 32 bits. */
export function hashString(value: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < value.length; i++) {
    h ^= value.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

/** mulberry32: deterministic seeded PRNG in [0, 1). */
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

const between = (r: Random, min: number, max: number) => min + (max - min) * r();
const around = (r: Random, value: number, amount: number) => value + amount * (2 * r() - 1);
const aroundShare = (r: Random, value: number, share: number) => value * (1 + share * (2 * r() - 1));
const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const n = (v: number) => Math.round(v * 100) / 100;
const DEG = Math.PI / 180;

function boundsOf(points: readonly Point[], pad: number) {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const [x, y] of points) {
    x0 = Math.min(x0, x);
    y0 = Math.min(y0, y);
    x1 = Math.max(x1, x);
    y1 = Math.max(y1, y);
  }
  return {
    x: n(x0 - pad),
    y: n(y0 - pad),
    width: n(x1 - x0 + pad * 2),
    height: n(y1 - y0 + pad * 2),
  };
}

function smoothPath(points: readonly Point[]): string {
  const first = points[0];
  if (!first) return '';
  let d = `M${n(first[0])} ${n(first[1])}`;
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[Math.max(0, i - 1)]!;
    const p1 = points[i]!;
    const p2 = points[i + 1]!;
    const p3 = points[Math.min(points.length - 1, i + 2)]!;
    d += ` C${n(p1[0] + (p2[0] - p0[0]) / 6)} ${n(p1[1] + (p2[1] - p0[1]) / 6)} ${n(
      p2[0] - (p3[0] - p1[0]) / 6,
    )} ${n(p2[1] - (p3[1] - p1[1]) / 6)} ${n(p2[0])} ${n(p2[1])}`;
  }
  return d;
}

export function arcShare(points: readonly Point[]): number[] {
  const s = [0];
  let acc = 0;
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1]!;
    const b = points[i]!;
    acc += Math.hypot(b[0] - a[0], b[1] - a[1]);
    s.push(acc);
  }
  const total = acc || 1;
  return s.map((v) => v / total);
}

const PICKED_AT = 44;
const PEN_SCALING = 0.75;
function penWidth(width: number, em: number): number {
  return Math.max(1, width * PICKED_AT * (em / PICKED_AT) ** PEN_SCALING);
}

function taper(
  shares: readonly number[],
  width: number,
  start: number,
  end: number,
  press: (t: number) => number = () => 1,
): number[] {
  return shares.map((t) => {
    let env = 1;
    if (t < 0.35) env *= 1 - start * Math.pow(1 - t / 0.35, 1.4);
    if (t > 0.65) env *= 1 - end * Math.pow((t - 0.65) / 0.35, 1.4);
    return Math.max(0.3, (width / 2) * env * press(t));
  });
}

function ribbons(
  center: readonly Point[],
  halves: readonly number[],
  breaks: readonly number[],
): { ribbons: MarkerRibbon[]; edge: Point[] } {
  const left: Point[] = [];
  const right: Point[] = [];
  for (let i = 0; i < center.length; i++) {
    const a = center[Math.max(0, i - 1)]!;
    const b = center[Math.min(center.length - 1, i + 1)]!;
    const c = center[i]!;
    const h = halves[i] ?? 0.5;
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const dx = (b[0] - a[0]) / len;
    const dy = (b[1] - a[1]) / len;
    left.push([c[0] - dy * h, c[1] + dx * h]);
    right.push([c[0] + dy * h, c[1] - dx * h]);
  }
  const share = arcShare(center);
  const cuts = [0, ...breaks.filter((k) => k > 0 && k < center.length - 1), center.length - 1];
  const out: MarkerRibbon[] = [];
  for (let j = 0; j < cuts.length - 1; j++) {
    const i0 = cuts[j]!;
    const i1 = cuts[j + 1]!;
    const outline = [...left.slice(i0, i1 + 1), ...right.slice(i0, i1 + 1).reverse()];
    const centerSlice = center.slice(i0, i1 + 1);
    out.push({
      fill: `M${outline.map(([x, y]) => `${n(x)} ${n(y)}`).join(' L')} Z`,
      center: smoothPath(centerSlice),
      fillPoints: outline,
      centerPoints: centerSlice,
      brush: n(Math.max(...halves.slice(i0, i1 + 1)) * 2 + 3),
      s0: share[i0] ?? 0,
      s1: share[i1] ?? 1,
    });
  }
  return { ribbons: out, edge: [...left, ...right] };
}

/* ── Highlight ── */
const HIGHLIGHT_MS = 450;
const HIGHLIGHT_GAP_MS = 80;

function highlight(lines: readonly LineBox[], em: number, r: Random): MarkerShape {
  const pieces = lines.map((line, i): MarkerPiece => {
    const half = em * 0.6;
    const cy = (line.top + line.bottom) / 2 + em * 0.04;
    const x0 = line.left - em * between(r, 0.1, 0.22);
    const x1 = line.right + em * between(r, 0.12, 0.26);
    const tilt = em * between(r, -0.05, 0.05);
    const slant = em * between(r, 0.08, 0.2);
    const width = x1 - x0;
    const steps = Math.max(2, Math.ceil(width / (em * 2.5)));
    const edge = (t: number, side: -1 | 1): Point => [
      x0 + width * t,
      cy + side * half + tilt * (t - 0.5) + em * between(r, -0.035, 0.035),
    ];
    const top: Point[] = [];
    const bottom: Point[] = [];
    for (let s = 0; s <= steps; s++) {
      top.push(edge(s / steps, -1));
      bottom.push(edge(s / steps, 1));
    }
    if (top[0]) top[0][0] += slant;
    if (top[steps]) top[steps]![0] += slant * 0.3;
    if (bottom[steps]) bottom[steps]![0] -= slant * 0.7;
    const points = [...top, ...bottom.reverse()];
    const d = `M${points.map(([x, y]) => `${n(x)} ${n(y)}`).join(' L')} Z`;
    return {
      d,
      polygon: points,
      box: boundsOf(points, 0),
      delay: i * (HIGHLIGHT_MS + HIGHLIGHT_GAP_MS),
      duration: HIGHLIGHT_MS,
    };
  });
  return { pieces };
}

/* ── Underline (two-pass felt pen) ── */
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
const UNDERLINE_SPREAD = { returnLength: 0.06, returnDrift: 0.3, overshoot: 0.3, bend: 0.4, tilt: 0.015 };
const LINE_GAP_MS = 60;

function underlineLine(
  line: LineBox,
  em: number,
  r: Random,
  withReturn: boolean,
  tuning?: MarkerTuning,
): { center: Point[]; halves: number[]; breaks: number[]; lengthEm: number } {
  const U = {
    ...UNDERLINE_DEFAULTS,
    width: tuning?.width ?? UNDERLINE_DEFAULTS.width,
    taperStart: tuning?.taperStart ?? UNDERLINE_DEFAULTS.taperStart,
    taperEnd: tuning?.taperEnd ?? UNDERLINE_DEFAULTS.taperEnd,
    overshootEnd: tuning?.overshoot ?? UNDERLINE_DEFAULTS.overshootEnd,
    overshootStart:
      tuning?.overshoot !== undefined
        ? tuning.overshoot * (UNDERLINE_DEFAULTS.overshootStart / UNDERLINE_DEFAULTS.overshootEnd)
        : UNDERLINE_DEFAULTS.overshootStart,
    bendMiddle: tuning?.bendMiddle ?? UNDERLINE_DEFAULTS.bendMiddle,
    returnLength: tuning?.returnLength ?? UNDERLINE_DEFAULTS.returnLength,
    returnDrift: tuning?.returnDrift ?? UNDERLINE_DEFAULTS.returnDrift,
  };
  const S = UNDERLINE_SPREAD;
  const sw = penWidth(U.width, em);
  const overStart = aroundShare(r, U.overshootStart, S.overshoot) * em;
  const overEnd = aroundShare(r, U.overshootEnd, S.overshoot) * em;
  const bendMiddle = aroundShare(r, U.bendMiddle, S.bend) * em;
  const bendEnd = aroundShare(r, U.bendEnd, S.bend) * em;
  const tilt = around(r, U.tilt, S.tilt) * em;
  const returnLength = clamp(around(r, U.returnLength, S.returnLength), 0, 1.15);
  const returnDrift = Math.max(0, around(r, U.returnDrift, S.returnDrift)) * sw;

  const xs = line.inkLeft - overStart;
  const xe = line.inkRight + overEnd;
  const length = Math.max(1, xe - xs);
  const base = line.inkBottom + U.drop * em + sw / 2;
  const y = (x: number) => {
    const u = clamp((x - xs) / length, -0.2, 1.2);
    let v = base - tilt * u - bendMiddle * Math.sin(Math.PI * clamp(u, 0, 1));
    if (u > 0.7) v -= bendEnd * ((u - 0.7) / 0.3) ** 2;
    return v;
  };
  const center: Point[] = [];
  for (let i = 0; i <= 60; i++) {
    const x = xs + length * (i / 60);
    center.push([x, y(x)]);
  }
  const breaks: number[] = [];
  let lengthEm = length / em;
  if (withReturn && returnLength > 0.02) {
    const radiusY = sw * 0.3;
    const radiusX = Math.max(sw * 0.8, em * 0.06);
    const turnY = y(xe) + radiusY;
    for (let i = 1; i <= 10; i++) {
      const a = -Math.PI / 2 + Math.PI * (i / 10);
      center.push([xe + radiusX * Math.cos(a), turnY + radiusY * Math.sin(a)]);
    }
    breaks.push(center.length - 1);
    for (let i = 1; i <= 40; i++) {
      const s = i / 40;
      const x = xe - returnLength * length * s;
      center.push([x, y(x) + lerp(radiusY * 2, 0, Math.min(1, s / 0.25)) + returnDrift * s]);
    }
    lengthEm += (returnLength * length) / em;
  }
  const halves = taper(arcShare(center), sw, U.taperStart, U.taperEnd);
  const clear = line.inkBottom + em * 0.03;
  let lift = 0;
  center.forEach(([x, v], i) => {
    const h = halves[i] ?? 0;
    if (x > line.inkLeft - h && x < line.inkRight + h) lift = Math.max(lift, clear - (v - h));
  });
  if (lift > 0) for (const p of center) p[1] += lift;
  return { center, halves, breaks, lengthEm };
}

function underline(lines: readonly LineBox[], em: number, r: Random, tuning?: MarkerTuning): MarkerShape {
  let at = 0;
  const pieces = lines.map((line, i): MarkerPiece => {
    const { center, halves, breaks, lengthEm } = underlineLine(line, em, r, i === lines.length - 1, tuning);
    const { ribbons: parts, edge } = ribbons(center, halves, breaks);
    const duration = UNDERLINE_DEFAULTS.durationMs * clamp(Math.sqrt(lengthEm / 5), 0.85, 2);
    const piece: MarkerPiece = {
      ribbons: parts,
      box: boundsOf([...edge, ...center], Math.max(...halves) + 2),
      delay: at,
      duration,
    };
    at += duration + LINE_GAP_MS;
    return piece;
  });
  return { pieces };
}

/* ── Circle loop ── */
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
const CIRCLE_SPREAD = { start: 12, tail: 6, tilt: 2, squash: 0.03, egg: 0.08, lopsided: 0.06 };

function circle(lines: readonly LineBox[], em: number, r: Random, tuning?: MarkerTuning): MarkerShape {
  const C = {
    ...CIRCLE_DEFAULTS,
    width: tuning?.width ?? CIRCLE_DEFAULTS.width,
    taperStart: tuning?.taperStart ?? CIRCLE_DEFAULTS.taperStart,
    taperEnd: tuning?.taperEnd ?? CIRCLE_DEFAULTS.taperEnd,
    pressure: tuning?.pressure ?? CIRCLE_DEFAULTS.pressure,
    tail: tuning?.tail ?? CIRCLE_DEFAULTS.tail,
    squash: tuning?.squash ?? CIRCLE_DEFAULTS.squash,
    egg: tuning?.egg ?? CIRCLE_DEFAULTS.egg,
    lopsided: tuning?.lopsided ?? CIRCLE_DEFAULTS.lopsided,
    speedVariation: tuning?.speedVariation ?? CIRCLE_DEFAULTS.speedVariation,
  };
  const S = CIRCLE_SPREAD;
  const sw = penWidth(C.width, em);
  const start = around(r, C.start, S.start) * DEG;
  const tail = around(r, C.tail, S.tail);
  const tiltDeg = around(r, C.tilt, S.tilt) * DEG;
  const squash = clamp(around(r, C.squash, S.squash), 0.2, 0.92);
  const egg = around(r, C.egg, S.egg);
  const lopsided = around(r, C.lopsided, S.lopsided);
  const f1 = 1.2 + r() * 1.5;
  const f2 = 3 + r() * 2.5;
  const q1 = r() * 6.3;
  const q2 = r() * 6.3;
  const k1 = (r() - 0.5) * 2;
  const k2 = (r() - 0.5) * 2;

  const ink = {
    left: Math.min(...lines.map((l) => l.inkLeft)),
    right: Math.max(...lines.map((l) => l.inkRight)),
    top: Math.min(...lines.map((l) => l.inkTop)),
    bottom: Math.max(...lines.map((l) => l.inkBottom)),
  };
  const cx = (ink.left + ink.right) / 2;
  const cy = (ink.top + ink.bottom) / 2;
  const power = lines.length > 1 ? 3 : 2;
  const a = Math.max(4, (ink.right - ink.left) / 2);
  const b = Math.max(4, (ink.bottom - ink.top) / 2);
  const rx = a / squash ** (1 / power);
  const ry = b / (1 - squash) ** (1 / power);
  const sweep = (360 + tail) * DEG;
  const tilt = Math.sign(tiltDeg) * Math.min(Math.abs(tiltDeg), Math.atan((b / 3) / Math.max(a, 1)));
  const loop = (count: number, pad: number): Point[] => {
    const points: Point[] = [];
    for (let i = 0; i <= count; i++) {
      const th = start - sweep * (i / count);
      const c = Math.cos(th);
      const s = Math.sin(th);
      const x = (rx + pad) * (1 + 0.3 * lopsided * c) * Math.sign(c) * Math.abs(c) ** (2 / power);
      const y = (ry + pad) * (1 + 0.3 * egg * s) * Math.sign(s) * Math.abs(s) ** (2 / power);
      points.push([cx + x * Math.cos(tilt) - y * Math.sin(tilt), cy + x * Math.sin(tilt) + y * Math.cos(tilt)]);
    }
    return points;
  };
  const press = (t: number) =>
    Math.max(
      0.1,
      1 + C.pressure * 0.6 * (0.65 * Math.sin(Math.PI * 2 * f1 * t + q1) + 0.35 * Math.sin(Math.PI * 2 * f2 * t + q2)),
    );
  const halves = taper(arcShare(loop(240, 0)), sw, C.taperStart, C.taperEnd, press);
  const m = Math.max(...halves) + em * 0.02;
  const clears = (points: readonly Point[]) =>
    points.every(([x, y]) => x <= ink.left - m || x >= ink.right + m || y <= ink.top - m || y >= ink.bottom + m);
  let pad = 0;
  while (!clears(loop(240, pad)) && pad < em * 3) pad += em * 0.02;
  const center = loop(240, pad);
  const { ribbons: parts, edge } = ribbons(center, halves, [Math.round(((2 * Math.PI) / sweep) * 240)]);
  const pace: number[] = [];
  for (let i = 0, prev = 0; i <= 100; i++) {
    const t = i / 100;
    const wave =
      0.13 * k1 * Math.sin(Math.PI * 2 * t) +
      0.06 * k2 * Math.sin(Math.PI * 4 * t) +
      0.08 * Math.sin(Math.PI * 2 * t);
    prev = clamp(Math.max(prev, t + C.speedVariation * wave), 0, 1);
    pace.push(Math.round(prev * 1000) / 1000);
  }
  pace[100] = 1;
  return { pieces: [{ ribbons: parts, pace, box: boundsOf(edge, 2), delay: 0, duration: C.durationMs }] };
}

/** Sample pen-speed `pace[0..100]` at normalized time `t in [0, 1]`. */
export function samplePace(pace: readonly number[] | undefined, t: number): number {
  const ct = clamp(t, 0, 1);
  if (!pace || pace.length < 2) return ct;
  const scaled = ct * (pace.length - 1);
  const i0 = Math.floor(scaled);
  const i1 = Math.min(pace.length - 1, i0 + 1);
  const frac = scaled - i0;
  return lerp(pace[i0] ?? 0, pace[i1] ?? 1, frac);
}

/** Local `[0, 1]` reveal fraction for a non-overlapping ribbon along the piece's unified timeline. */
export function ribbonRevealFraction(
  ribbon: Pick<MarkerRibbon, 's0' | 's1'>,
  progress: number,
  pace?: readonly number[],
): number {
  const drawn = samplePace(pace, progress);
  const span = Math.max(1e-6, ribbon.s1 - ribbon.s0);
  return clamp((drawn - ribbon.s0) / span, 0, 1);
}

/** Compute deterministic Marker geometry for `lines`, `em`, and `seed`. */
export function markerShape(
  variant: MarkerVariant,
  lines: readonly LineBox[],
  em: number,
  seed: number,
  tuning?: MarkerTuning,
): MarkerShape {
  if (lines.length === 0 || !(em > 0)) return { pieces: [] };
  const r = seeded(seed);
  if (variant === 'underline') return underline(lines, em, r, tuning);
  if (variant === 'circle') return circle(lines, em, r, tuning);
  return highlight(lines, em, r);
}
