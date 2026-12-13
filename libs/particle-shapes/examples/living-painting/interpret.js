/* ============================================================
   THE LIVING PAINTING: a book's layered manifest, read as a night impasto.

   interpret(book, direction) -> { duration: 12, frame(seconds) }
   frame(seconds) -> { n, now: { r, g, b, size, seen, here, z }, places: 3, path, long }
   which is exactly what strokePainter().paint() takes. The arrays are made once and reused.

   Only each layer's painting x/y samples and palette are read (no raster). Every layer of
   book.layeredManifest.layers is painted back to front, all fitted to one frame:
     book px -> page units:  x = (px - W/2) * fit,  y = (py - H/2) * fit   (y down, as the painter)
     swing "about" units:    px = W/2 + about[0] * W,  py = H/2 + about[1] * W
   direction: { frameWidth = 2.4, frameHeight = 1.8, scale = 1, mix = 1, wind = 1, waves = false,
              currents = false, strokes = [] }
   waves: the slow rolling waves performance (waves.js): the cloak billows neck to hem, the meadow
   rolls and brightens with a travelling swell, every leaf and the cottage's upper foliage sway,
   and the clouds drift as large clumps. Every wave term is scaled by wind (wind 0: none).
   Everything is a function of t (mod 12): deterministic, seekable, and a seamless loop. What is
   precomputed once: sky/cloud streamlines (integrated along the swirl field) and the free leaves'
   fixed-step (1/60 s) flight paths; frames only look them up.
   Row order: every layer's marks, window glows, the cloak's flowing paint (cape.js, `flow` rows),
   then the free leaves (the last `leaves` rows). Row count is fixed for a book and direction.
   currents (opt-in, direction.currents === true): sky and clouds start at rest (no streamlines),
   the cloak drops its own waving and flick rows, and currents.js (plus gestures.js for any
   direction.strokes [{ points: [[x, y], ...] top-left 0..1, loop }]) moves the finished frame on
   the unwrapped clock. duration becomes 60 s; the rest of the scene keeps its 12 s clock.
   ============================================================ */
import { flowKept, flown } from '../../src/flows.js';
import { grassRig } from './grass.js';
import { capeFolds, capeMarks, capeFlick } from './cape.js';
import { waves } from './waves.js';
import { currents } from './currents.js';
import { gestureField } from './gestures.js';

const DURATION = 12;
const TAU = Math.PI * 2;
// stroke width in page units -> painter size (painter: width px = size * unit / 130)
const SIZE_PER_UNIT = 130;

// ---- small numeric helpers --------------------------------------------------------------
const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const lerp = (a, b, t) => a + (b - a) * t;
const frac = v => v - Math.floor(v);
// deterministic hash of (a, b, c) -> [0, 1)
const hash = (a, b, c = 0) => {
  let h = Math.imul(a | 0, 0x27d4eb2d) ^ Math.imul(b | 0, 0x165667b1) ^ Math.imul(c | 0, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
// stable integer id for a layer (FNV-1a of its id): a solo layer hashes the same as in the full book
const idHash = s => {
  let h = 0x811c9dc5;
  for (const ch of String(s)) h = Math.imul(h ^ ch.charCodeAt(0), 0x01000193);
  return h | 0;
};
const hex = s => {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(s ?? ''));
  const n = m ? parseInt(m[1], 16) : 0x808080;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};
const ramp = stops => {
  const c = stops.map(hex);
  return v => {
    const f = clamp(v, 0, 1) * (c.length - 1), i = Math.min(c.length - 2, Math.floor(f)), t = f - i;
    return [lerp(c[i][0], c[i + 1][0], t), lerp(c[i][1], c[i + 1][1], t), lerp(c[i][2], c[i + 1][2], t)];
  };
};
const lum = ([r, g, b]) => (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
const sat = ([r, g, b]) => { const M = Math.max(r, g, b), m = Math.min(r, g, b); return M ? (M - m) / M : 0; };

// ---- the night palette, by role (dark -> light) ------------------------------------------
const RAMP = {
  sky: ramp(['#040818', '#0a1640', '#13327a', '#2459ad', '#3a8fcb', '#5fc0cf', '#a8e2d2']),
  // muted slate indigo -> silvery blue; the last stop is kept for a few moonlit peaks
  cloud: ramp(['#161a36', '#262c52', '#3a4270', '#535f88', '#7484a2', '#9aabc2', '#c4d0de', '#e8eef4']),
  far: ramp(['#060d1f', '#0c2238', '#14404c', '#22625f', '#3f8a7c', '#78b09a']),
  // mid: trees dark blue-teal, walls neutral cream stone / ochre, roofs muted red
  midTree: ramp(['#03080f', '#071622', '#0d2532', '#163a46', '#235058']),
  stone: ramp(['#1e1912', '#3d3326', '#685840', '#958060', '#bfa882', '#e2d3ae']),
  roof: ramp(['#16080a', '#2e1012', '#4c1a1a', '#682826', '#7f3a32']),
  light: ramp(['#4a1c06', '#b5620f', '#f2a12a', '#ffd35a', '#fff1b0']),
  meadow: ramp(['#030b10', '#06201f', '#0d3d2f', '#17603f', '#2d844d', '#6aae5a', '#b8d27a']),
  trunk: ramp(['#04050c', '#0d0b18', '#1d1322', '#33202a', '#4f3028']),
  leafDark: ramp(['#03070e', '#071a1c', '#0e2d28', '#1b4332']),
  // vermilion -> tangerine; only the final stop is light gold
  fire: ramp(['#5e1006', '#9a1e0b', '#cc3318', '#e3441c', '#ee621e', '#f5832a', '#ffcf62']),
  shade: ramp(['#03040b', '#0b1024', '#18203c', '#2b2d4c', '#433a58']),
  cape: ramp(['#4a2304', '#9c5a07', '#d98b12', '#f4b02a', '#ffd25a', '#ffeaa0']),
  // the gold carried onto the torso: dark ochre shaded up to honey
  tunic: ramp(['#3e2406', '#64400c', '#8c5e16', '#b47e26', '#d49c3e', '#e6b45a']),
  ground: ramp(['#020a0c', '#06201a', '#10402c', '#245f3a', '#4f8a48']),
};
// true flowers only, coloured by their own source hue
const FLOWER_WHITE = [255, 240, 196], FLOWER_GOLD = [255, 197, 58], FLOWER_ORANGE = [255, 150, 48], FLOWER_RED = [240, 84, 34];
const flowerOf = src => {
  const [r, g, b] = src, L = lum(src), S = sat(src);
  if (L > 0.78 && S < 0.18) return FLOWER_WHITE;
  if (S > 0.4 && L > 0.35 && r > g && r > 1.6 * b) return g > 0.72 * r ? FLOWER_GOLD : g > 0.45 * r ? FLOWER_ORANGE : FLOWER_RED;
  return null;
};

// ---- per-role marks: width / length relative to sample spacing, how many survive, motion ---
//   w, l     stroke width and length in sample spacings
//   keep     share of samples painted (darks are thinned further, so the ground shows)
//   (near / foreground marks are rooted two-bone blades, posed by grass.js)
const ROLE = {
  sky_base: { w: 1.3, l: 3.5, keep: 0.86, darkKeep: 0.6 },
  clouds: { w: 1.2, l: 1.7, keep: 0.9, darkKeep: 0.5 },
  far: { w: 1.1, l: 1.8, keep: 0.9, darkKeep: 0.6 },
  mid: { w: 1.0, l: 1.3, keep: 0.95, darkKeep: 0.7 },
  light: { w: 0.95, l: 0.7, keep: 1, darkKeep: 1 },
  near: { w: 1.1, l: 2.3, keep: 0.92, darkKeep: 0.5 },
  tree: { w: 0.95, l: 1.15, keep: 0.94, darkKeep: 0.62 },
  character: { w: 0.8, l: 1.25, keep: 1, darkKeep: 0.9 },
  foreground: { w: 1.0, l: 1.8, keep: 0.9, darkKeep: 0.45 },
};
// painter size factor per role (the oil shader widens marks a lot); tree branches use TRUNK_SIZE
const SIZEF = { sky_base: 0.34, clouds: 0.42, far: 0.42, mid: 0.6, near: 0.34, tree: 0.48, character: 0.72, foreground: 0.39, light: 0.8 };
const TRUNK_SIZE = 0.64;
// a leaf group's outer tips bend at most this many viewer px with the full gust (plus ~1px rustle)
const TREE_TIP = 4;
const roleOf = layer => {
  const r = String(layer.role || '');
  if (ROLE[r]) return r;
  if (/sky/.test(r)) return 'sky_base';
  if (/cloud/.test(r)) return 'clouds';
  if (/tree|foliage/.test(r)) return 'tree';
  if (/char|subject|figure/.test(r)) return 'character';
  return layer.renderMode === 'particles' ? 'tree' : 'mid';
};

// ---- the one gust: arrives from the RIGHT, crosses to the LEFT over t = 1..5 ---------------
// returns G (0..1 push, decays) and writes F (anchored flutter) into GF[1]
const GF = new Float64Array(2);
function gust(x, t, lag, seed, hw) {
  const ta = 1 + clamp((hw * 1.15 - x) / (hw * 2.3), 0, 1) * 4 + lag;
  const tau = t - ta;
  if (tau <= 0) { GF[0] = 0; GF[1] = 0; return GF; }
  const end = 1 - smooth(10, 11.9, t);
  const G = ((1 - Math.exp(-3.5 * tau)) * Math.exp(-tau / 1.5) / 0.59) * end;
  GF[0] = G;
  GF[1] = G * Math.sin(TAU * 2.6 * tau + seed * TAU) * (0.55 + 0.45 * Math.exp(-tau / 2));
  return GF;
}
// the same gust as the figure feels it: a soft smoothstep swell (no attack) peaking 0.75s after it
// arrives at x (4.7s at the traveler's cloak), then a long soft ebb; 0 well before the loop ends
function softGust(x, t, lag, hw) {
  const ta = 1 + clamp((hw * 1.15 - x) / (hw * 2.3), 0, 1) * 4 + lag;
  return smooth(ta - 0.35, ta + 0.75, t) * (1 - smooth(ta + 0.75, ta + 5.2, t)) * (1 - smooth(10, 11.9, t));
}
// a breath of air that is always there (integer cycles per loop: seamless)
const ambient = (x, t, seed) =>
  0.6 * Math.sin(TAU * (2 * t) / DURATION + x * 1.7 + seed * TAU) + 0.4 * Math.sin(TAU * (5 * t) / DURATION + seed * 9.1);

export function interpret(book, direction = {}) {
  const W = Number(book?.width) || 640, H = Number(book?.height) || 480;
  const fw = Number(direction.frameWidth) || 2.4, fh = Number(direction.frameHeight) || 1.8;
  const fit = Math.min(fw / W, fh / H);
  const hw = (W * fit) / 2, hh = (H * fit) / 2;
  const scale = direction.scale == null ? 1 : Math.max(0, Number(direction.scale) || 0);
  const mix = direction.mix == null ? 1 : clamp(Number(direction.mix) || 0, 0, 1);
  const wind = direction.wind == null ? 1 : Number(direction.wind) || 0;
  // the slow rolling waves (opt-in): built once, sampled synchronously into scratch arrays
  const wave = direction.waves ? waves(hw, DURATION) : null;
  const WAVY = !!wave && wind !== 0; // every wave motion term is scaled by wind
  // currents (opt-in): sky, clouds and cloak are left at rest here and moved by currents.js
  const active = direction.currents === true;
  const toX = px => (px - W / 2) * fit, toY = py => (py - H / 2) * fit;
  const aboutTo = a => [Number(a?.[0] || 0) * W * fit, Number(a?.[1] || 0) * W * fit];

  // sky swirls: a few tight vortices over the exposed sky, and a faint drift to the right
  const VORT = [
    { x: 0.77 * hw, y: -0.61 * hh, s: 1, r: 0.3 * hw }, // over the large right cloud
    { x: -0.87 * hw, y: -0.7 * hh, s: -1, r: 0.24 * hw }, // exposed left sky
    { x: 0.35 * hw, y: -0.22 * hh, s: -1, r: 0.2 * hw },
  ];
  const swirl = (x, y) => {
    let ux = 1, uy = 0.12, band = 0, wsum = 0.35;
    ux *= 0.2; uy *= 0.2;
    for (const v of VORT) {
      const dx = x - v.x, dy = y - v.y, d = Math.hypot(dx, dy) + 1e-6, w = Math.exp(-d / v.r);
      ux += (-dy / d) * v.s * w; uy += (dx / d) * v.s * w;
      band += w * Math.sin((d / v.r) * 9 - Math.atan2(dy, dx) * v.s);
      wsum += w;
    }
    const l = Math.hypot(ux, uy) || 1;
    return [ux / l, uy / l, band / wsum];
  };
  // a short local streamline through (x, y), `len` long in total: RK2 along the unit swirl, STEPS
  // back and STEPS forward, so the mark's painted place is the middle of its run
  const PX = (2 * hw) / 960; // one viewer pixel (canvas is 960 wide)
  const STEPS = 4;
  const streamline = (x, y, len) => {
    const pts = new Float64Array((2 * STEPS + 1) * 2), h = len / (2 * STEPS);
    pts[STEPS * 2] = x; pts[STEPS * 2 + 1] = y;
    for (const dir of [1, -1]) {
      let px = x, py = y;
      for (let s = 1; s <= STEPS; s++) {
        const [ax, ay] = swirl(px, py), [bx, by] = swirl(px + ax * h * dir * 0.5, py + ay * h * dir * 0.5);
        px += bx * h * dir; py += by * h * dir;
        pts[(STEPS + dir * s) * 2] = px; pts[(STEPS + dir * s) * 2 + 1] = py;
      }
    }
    return pts;
  };
  // Catmull-Rom along a streamline at u in [0, 1] -> S = [x, y, unit tangent x, y]
  const S = new Float64Array(4);
  const along = (pts, u) => {
    const last = 2 * STEPS, f = clamp(u, 0, 1) * last, i = Math.min(last - 1, Math.floor(f)), s = f - i;
    const a = Math.max(0, i - 1) * 2, b = i * 2, c = (i + 1) * 2, d = Math.min(last, i + 2) * 2;
    for (let q = 0; q < 2; q++) {
      const p0 = pts[a + q], p1 = pts[b + q], p2 = pts[c + q], p3 = pts[d + q];
      const k1 = p2 - p0, k2 = 2 * p0 - 5 * p1 + 4 * p2 - p3, k3 = -p0 + 3 * p1 - 3 * p2 + p3;
      S[q] = p1 + 0.5 * s * (k1 + s * (k2 + s * k3));
      S[2 + q] = 0.5 * (k1 + s * (2 * k2 + 3 * s * k3));
    }
    const l = Math.hypot(S[2], S[3]) || 1;
    S[2] /= l; S[3] /= l;
    return S;
  };

  // the engine's own curl eddies (flows.js): a clustered rustle in the leaves, and the air a free
  // leaf falls through. Curl has non-integer harmonics, so the rustle crossfades t with t - 12.
  const UNIT = 2 * hw; // flows measure in shares of the frame's width
  const RUSTLE = [flowKept({ kind: 'curl', far: 0.0035, duration: 3, grain: 7 }, null, 'the tree rustle')];
  const AIR = [flowKept({ kind: 'curl', far: 0.02, duration: 4, grain: 2 }, null, 'the leaf air')];
  const FP = [0, 0, 0], RU = new Float64Array(2);
  const curlAt = (flows, x, y, t) => {
    FP[0] = x; FP[1] = y; FP[2] = 0;
    flown(flows, FP, UNIT, t, 0);
    FP[0] -= x; FP[1] -= y;
    return FP;
  };
  const rustle = (x, y, t) => {
    const tt = frac(t / DURATION) * DURATION, w = smooth(0, DURATION, tt);
    const a = curlAt(RUSTLE, x, y, tt), ax = a[0], ay = a[1], b = curlAt(RUSTLE, x, y, tt - DURATION);
    RU[0] = lerp(ax, b[0], w); RU[1] = lerp(ay, b[1], w);
    return RU;
  };

  // ---- read every layer, back to front, into one flat plan ----------------------------------
  const layers = (book?.layeredManifest?.layers || []).filter(l => l && l.id);
  const P = []; // per mark: plain objects first, packed below
  const leafPick = [];
  const windowsAt = [];
  const capes = []; // per character layer with a cloak: what its paint flow is read from
  layers.forEach(layer => {
    const li = idHash(layer.id);
    const ent = book.entities?.[layer.id];
    const form = ent?.forms?.main || ent?.forms?.still;
    const painting = book.paintings?.[form?.painting];
    if (!painting || !Array.isArray(painting.x)) return;
    const role = roleOf(layer), R = ROLE[role];
    const pal = (painting.palette || []).map(hex);
    const xs = painting.x, ys = painting.y, cs = painting.c || [], ps = painting.p || [];
    const parts = painting.parts || [];
    const n = Math.min(xs.length, ys.length);
    if (!n) return;
    const swings = {};
    for (const s of form.swing || []) if (s && s.part) swings[s.part] = s;

    // sample spacing (book px) from the occupied area on an 8px grid
    const cells = new Set();
    for (let i = 0; i < n; i++) cells.add(((xs[i] >> 3) << 12) | (ys[i] >> 3));
    const spacing = Math.sqrt((cells.size * 64) / n) * fit;
    // luminance range of this layer (robust: 5th..95th)
    const Ls = new Float32Array(n);
    for (let i = 0; i < n; i++) Ls[i] = lum(pal[cs[i]] || [128, 128, 128]);
    const sorted = Float32Array.from(Ls).sort();
    const lo = sorted[Math.floor(n * 0.05)], hi = sorted[Math.floor(n * 0.95)];
    const rel = L => clamp((L - lo) / Math.max(0.05, hi - lo), 0, 1);

    // ground of the tree (for an anchored trunk) and of the figure
    let maxY = -1e9;
    for (let i = 0; i < n; i++) maxY = Math.max(maxY, ys[i]);
    const baseY = toY(maxY);
    let rootSum = 0, rootN = 0;
    for (let i = 0; i < n; i++) if (ys[i] > maxY - 0.06 * H) { rootSum += xs[i]; rootN++; }
    const rootX = toX(rootN ? rootSum / rootN : W / 2);

    // parts in painting order, with the cloak behind the body
    const partName = i => parts[ps[i]] || '';
    // the cloak's right edge, where it is stitched to the torso
    let seamPx = -1e9;
    if (role === 'character') for (let i = 0; i < n; i++) if (partName(i) === 'cloak') seamPx = Math.max(seamPx, xs[i]);
    const seam = seamPx > -1e9 ? toX(seamPx) : 0;
    const order = Array.from({ length: n }, (_, i) => i);
    if (role === 'character') order.sort((a, b) => (partName(a) === 'cloak' ? 0 : 1) - (partName(b) === 'cloak' ? 0 : 1) || a - b);
    else if (parts.length) order.sort((a, b) => (ps[a] | 0) - (ps[b] | 0) || a - b);

    const depth = Number(layer.depth) || 0;
    const start = P.length;
    const midSrc = []; // waves: the source sample of each kept mid mark, in P order
    for (const i of order) {
      let lit = true;
      const L = Ls[i], v = rel(L), h1 = hash(li, i, 1), h2 = hash(li, i, 2), h3 = hash(li, i, 3);
      const keep = R.keep * lerp(R.darkKeep, 1, smooth(0.05, 0.4, v));
      if (h1 > keep) continue;
      const x = toX(xs[i]), y = toY(ys[i]), part = partName(i);
      const src = pal[cs[i]] || [128, 128, 128];
      let col, ang, w = R.w, l = R.l, kind = role, sf = SIZEF[role], line = null, jit = 0;

      if (role === 'sky_base') {
        const [ux, uy, band] = swirl(x, y);
        const yn = (y + hh) / (2 * hh);
        col = RAMP.sky(0.08 + 0.3 * yn + 0.34 * (0.5 + 0.5 * band) + 0.22 * (v - 0.5) + 0.12 * (h2 - 0.5));
        jit = (h3 - 0.5) * 0.35;
        ang = Math.atan2(uy, ux) + jit;
        if (!active) line = streamline(x, y, 35 * PX);
      } else if (role === 'clouds') {
        const peak = v > 0.9 && h3 > 0.75; // a few pale moonlit peaks
        col = RAMP.cloud(peak ? 0.9 + 0.1 * h2 : 0.08 + 0.7 * v + 0.1 * (h2 - 0.5));
        const [ux, uy] = swirl(x, y);
        jit = (h3 - 0.5) * 0.3;
        ang = Math.atan2(uy, ux) + jit;
        if (!active) line = streamline(x, y, 22 * PX);
      } else if (role === 'far') {
        const yn = clamp((y - toY(H * 0.5)) / (hh * 0.9), 0, 1);
        col = RAMP.far(0.12 + 0.6 * v * (1 - 0.4 * yn) + 0.08 * (h2 - 0.5));
        ang = (h3 - 0.5) * 0.4 - 0.08;
      } else if (role === 'mid') {
        const treeish = src[1] > 0.9 * src[0];
        const roof = !treeish && src[0] > 1.35 * src[1] && v < 0.6;
        col = (treeish ? RAMP.midTree : roof ? RAMP.roof : RAMP.stone)(0.08 + 0.85 * v + 0.08 * (h2 - 0.5));
        ang = h3 < 0.6 ? Math.PI / 2 + (h2 - 0.5) * 0.2 : (h2 - 0.5) * 0.2;
      } else if (role === 'light') {
        col = RAMP.light(0.35 + 0.65 * v);
        ang = (h3 - 0.5) * 1.2; kind = 'light';
        windowsAt.push(P.length);
      } else if (role === 'near' || role === 'foreground') {
        const flower = role === 'foreground' ? flowerOf(src) : null;
        if (flower) { col = flower; w *= 1.1; l = 0.9; }
        else col = (role === 'near' ? RAMP.meadow : RAMP.ground)(0.06 + 0.86 * v + 0.12 * (h2 - 0.5));
        // grass leans up-and-right, and the gust bends it back to the left
        ang = -Math.PI / 2 + 0.42 + (h3 - 0.5) * 0.55;
      } else if (role === 'tree') {
        if (part === 'trunk' || part === 'crown') {
          col = RAMP.trunk(0.1 + 0.8 * v);
          // branches radiate from the root of the trunk
          ang = Math.atan2(y - baseY, x - rootX || 1e-6) + (h3 - 0.5) * 0.4;
          l = 1.9; w *= 0.9; sf = TRUNK_SIZE;
        } else {
          // clustered leafy dabs: a shared angle per small cell, the lit ones fiery
          const cell = hash(li, (xs[i] / 10) | 0, ((ys[i] / 10) | 0) + 7777);
          ang = cell * Math.PI + (h3 - 0.5) * 0.5;
          lit = h2 < smooth(0.42, 0.72, v + 0.15 * (cell - 0.5));
          col = lit ? RAMP.fire(clamp(0.15 + 0.85 * v + 0.25 * (cell - 0.5), 0, 1)) : RAMP.leafDark(0.1 + 0.9 * v);
          if (lit && v > 0.78 && h3 > 0.55) leafPick.push({ at: P.length, part, x, y, v, h: h3 });
        }
      } else if (role === 'character') {
        if (part === 'cloak') { col = RAMP.cape(0.2 + 0.8 * v); ang = Math.PI / 2 + 0.5 + (h3 - 0.5) * 0.4; l = 1.5; }
        else {
          // the gold continues onto a warm torso, so the cape is worn, not a floating flag
          const warm = part === 'torso' && src[0] > 1.2 * src[1] && src[1] > 1.2 * src[2];
          col = warm ? RAMP.tunic(0.1 + 0.85 * v) : RAMP.shade(0.05 + 0.75 * v);
          ang = Math.PI / 2 + (h3 - 0.5) * 0.4;
        }
        if (part === 'head') { w *= 0.8; l = 0.8; }
      }

      // grain, then the palette mix toward the source colours
      const grain = 1 + (h2 - 0.5) * 0.12;
      const r = lerp(src[0], col[0], mix) * grain, g = lerp(src[1], col[1], mix) * grain, b = lerp(src[2], col[2], mix) * grain;
      const width = spacing * w * (0.85 + 0.3 * h3);
      P.push({
        x, y, ux: Math.cos(ang), uy: Math.sin(ang), half: Math.max(width * 0.2, (spacing * l * (0.8 + 0.4 * h1)) / 2 - width / 2),
        r: clamp(r, 0, 255), g: clamp(g, 0, 255), b: clamp(b, 0, 255),
        size: width * SIZE_PER_UNIT * scale * sf, seen: 0.82 + 0.18 * h2, z: depth * 0.5,
        kind, part, seed: h3, swing: swings[part], baseY, seam,
        line, jc: Math.cos(jit), js: Math.sin(jit), phase: hash(li, i, 4),
        lit, reach: 0, flex: 0, gx: x, gi: 0,
      });
      if (wave && (role === 'near' || role === 'foreground')) {
        // waves: slightly longer blades (the root stays exactly where it was), so the roll reads
        const m = P[P.length - 1], nh = Math.max(m.half * 1.35, 4 * PX), d = nh - m.half;
        m.x += m.ux * d; m.y += m.uy * d; m.half = nh;
      }
      if (wave && role === 'mid') midSrc.push(i);
    }

    // ---- waves: a conservative foliage mask over the mid layer (the cottage's trees), read once
    // from the source colour (green-rich, never the orange roof) and the place within the layer's
    // bounds: the upper canopy above the roof line and the outer upper-right foliage sway, damped
    // toward the base; stone, windows and roof stay perfectly still (flex 0).
    if (wave && role === 'mid' && midSrc.length) {
      let x0 = 1e9, x1 = -1e9, y0 = 1e9, y1 = -1e9;
      for (let i = 0; i < n; i++) {
        if (xs[i] < x0) x0 = xs[i]; if (xs[i] > x1) x1 = xs[i];
        if (ys[i] < y0) y0 = ys[i]; if (ys[i] > y1) y1 = ys[i];
      }
      const bw = Math.max(1, x1 - x0), bh = Math.max(1, y1 - y0);
      const roofish = c => c[0] > 1.15 * c[1] && c[0] > 1.1 * c[2];
      const greenOf = c => (roofish(c) ? 0 : smooth(0, 0.07, (c[1] - Math.max(c[0], 0.92 * c[2])) / Math.max(c[1], 24)));
      // the mean greenness of each 6px cell, so a mask edge never tears single dabs apart
      const CELL = 6, cellKey = i => ((xs[i] / CELL) | 0) * 65536 + ((ys[i] / CELL) | 0);
      const sum = new Map(), cnt = new Map();
      for (let i = 0; i < n; i++) {
        const k = cellKey(i);
        sum.set(k, (sum.get(k) || 0) + greenOf(pal[cs[i]] || [128, 128, 128]));
        cnt.set(k, (cnt.get(k) || 0) + 1);
      }
      // evidence: a significant share of clearly green samples in the upper-right canopy (above the
      // roof, which starts at v .27) confirms the upper-right treetops are foliage, so its golden lit
      // leaves and shadows sway with the green ones. Without it, only green dabs ever move.
      // the outer right edge (u > .82, .28 < v < .61) needs its own green evidence, so stone there stays put
      let upN = 0, upG = 0, sdN = 0, sdG = 0;
      for (let i = 0; i < n; i++) {
        const u = (xs[i] - x0) / bw, v = (ys[i] - y0) / bh;
        const green = greenOf(pal[cs[i]] || [128, 128, 128]) > 0.5;
        if (u > 0.82 && v > 0.28 && v < 0.61) { sdN++; if (green) sdG++; }
        if (v >= 0.25 || u <= 0.5) continue;
        upN++;
        if (green) upG++;
      }
      const canopy = upN >= 12 && upG >= 6 && upG / upN > 0.08;
      const sideGreen = sdN >= 12 && sdG >= 6 && sdG / sdN > 0.08;
      midSrc.forEach((i, q) => {
        const m = P[start + q], c = pal[cs[i]] || [128, 128, 128];
        if (roofish(c)) return;
        const k = cellKey(i), mean = sum.get(k) / cnt.get(k);
        const u = (xs[i] - x0) / bw, v = (ys[i] - y0) / bh;
        let g = smooth(0.3, 0.7, 0.5 * mean + 0.5 * greenOf(c));
        if (canopy) {
          // the confirmed treetops: above the roof (u > .53, v < .25) and the outer right (u > .84, v < .61)
          const top = smooth(0.51, 0.55, u) * (1 - smooth(0.23, 0.26, v));
          const side = sideGreen ? smooth(0.82, 0.86, u) * (1 - smooth(0.58, 0.63, v)) : 0;
          g = Math.max(g, 0.85 * Math.max(top, side));
        }
        if (!g) return;
        const upper = 1 - smooth(0.17, 0.26, v); // above the roof line
        const th = lerp(0.64, 0.9, v); // the outer right edge, receding as it goes down
        const right = smooth(th, th + 0.05, u) * (1 - smooth(0.7, 0.95, v));
        const damp = 1 - 0.85 * smooth(0.15, 1, v); // stiffer toward the base
        m.flex = g * Math.max(upper, right) * damp;
        m.reach = clamp(1 - v, 0, 1);
        m.gi = 20; // one group for the whole layer: no seams between neighbours
      });
    }

    // ---- the tree's skeleton, read once: wood is 100% still; each leaf group bends from its base
    // (swing.about) toward its outer joint (swing.joints, last), stiff inside, flexible at the rim.
    // Each leaf group sits a stable hair in front of or behind the wood (+/- 0.01) for parallax.
    if (role === 'tree') {
      const groups = {};
      for (let q = start; q < P.length; q++) {
        const m = P[q];
        if (m.part === 'trunk' || m.part === 'crown') continue;
        (groups[m.part] ||= []).push(m);
      }
      for (const part of Object.keys(groups)) {
        const ms = groups[part], s = swings[part];
        const [bx, by] = s ? aboutTo(s.about) : [rootX, baseY];
        const js = s && Array.isArray(s.joints) ? s.joints.filter(q => q && Array.isArray(q.about)) : [];
        let [ox, oy] = js.length ? aboutTo(js[js.length - 1].about) : [bx, by];
        if (Math.hypot(ox - bx, oy - by) < 1e-6) {
          // no outer joint: the group's farthest mark from its base
          let far = -1;
          for (const m of ms) { const d = Math.hypot(m.x - bx, m.y - by); if (d > far) { far = d; ox = m.x; oy = m.y; } }
        }
        const ax = ox - bx, ay = oy - by, l2 = ax * ax + ay * ay || 1;
        const z = depth * 0.5 + (hash(li, idHash(part), 5) - 0.5) * 0.02;
        const gi = Math.max(0, parts.indexOf(part));
        for (const m of ms) {
          m.reach = smooth(0.3, 1, ((m.x - bx) * ax + (m.y - by) * ay) / l2);
          m.flex = m.reach * (m.lit ? 1 : 0.65); // the dark inner foliage gives less
          m.gx = bx; m.gi = gi; m.z = z;
        }
      }
    }

    // ---- the cloak's paint flow: its samples (all of them, page units) and the figure's pivots
    if (role === 'character') {
      const cx = [], cy = [], cv = [], crgb = [];
      for (let i = 0; i < n; i++) {
        if (partName(i) !== 'cloak') continue;
        cx.push(toX(xs[i])); cy.push(toY(ys[i])); cv.push(rel(Ls[i])); crgb.push(pal[cs[i]] || [128, 128, 128]);
      }
      if (cx.length >= 8) {
        const sw = swings.cloak;
        // fastened at the neck (the head's pivot), else at the top of the cloak's seam
        const neck = swings.head ? aboutTo(swings.head.about) : [seam, Math.min(...cy)];
        const joints = (sw?.joints || []).filter(q => q && Array.isArray(q.about)).map(q => aboutTo(q.about));
        capes.push({
          li, seam, z: depth * 0.5 - 0.004, // just in front of the figure
          cloth: { neck, pivot: sw ? aboutTo(sw.about) : null, joints, xs: cx, ys: cy, vs: cv, rgb: crgb },
        });
      }
    }
  });

  // ---- the gold leaves that let go: the brightest one of each leaf group (none without wind) --
  const leaves = [];
  const byPart = {};
  if (wind > 0) for (const c of leafPick) (byPart[c.part] ||= []).push(c);
  Object.keys(byPart).sort().forEach((part, gi) => {
    const c = byPart[part].sort((a, b) => b.v + b.h * 0.2 - (a.v + a.h * 0.2))[0];
    leaves.push({ ...c, j: leaves.length, gi });
  });
  for (const lf of leaves) {
    const h = hash(7, lf.j, 11);
    lf.src = P[lf.at];
    // let go one by one, spread over ~3s after the gust reaches the group (golden-ratio stagger)
    lf.launch = Math.min(7.2, 1 + clamp((hw * 1.15 - lf.x) / (hw * 2.3), 0, 1) * 4 + 0.4 + frac(lf.j * 0.618034 + 0.3 * h) * 3);
    // fully faded by `gone` (<= 11.7s), whatever the launch: a high one fades out still in the air
    lf.gone = Math.min(11.7, lf.launch + 7.5);
    lf.color = [255, lerp(178, 214, h), lerp(48, 92, h)];
  }

  // window glow: a soft larger mark over every third window sample
  const glows = windowsAt.filter((_, k) => k % 3 === 0);

  // ---- gold paint running down the cloak (cape.js): a fixed set of flicks per cloak -----------
  const flows = [];
  for (const c of active ? [] : capes) { // (no flick rows under currents)
    const folds = capeFolds(c.cloth);
    const marks = capeMarks(folds, { count: 26, seed: c.li, period: DURATION });
    if (!marks.length) continue;
    for (const mk of marks) {
      // a warm highlight (honey to pale gold) or a deeper ochre shadow, lit by the cloth under it
      mk.hi = RAMP.cape(mk.shadow ? 0.42 + 0.12 * mk.tone : 0.74 + 0.22 * mk.tone);
      mk.lo = mk.shadow ? RAMP.tunic(0.38 + 0.15 * mk.tone) : RAMP.cape(0.56 + 0.12 * mk.tone);
      mk.size = mk.wid * PX * SIZE_PER_UNIT * scale * SIZEF.character;
    }
    flows.push({ ...c, folds, marks });
  }
  const flowCount = flows.reduce((s, f) => s + f.marks.length, 0);
  const total = P.length + glows.length + flowCount + leaves.length;

  // ---- the reusable output --------------------------------------------------------------------
  const places = 3;
  const now = {};
  for (const k of ['r', 'g', 'b', 'size', 'seen', 'here', 'z']) now[k] = new Float32Array(Math.max(1, total));
  const path = new Float32Array(Math.max(1, total) * places * 2);
  const long = new Float32Array(Math.max(1, total));
  const out = { n: total, now, places, path, long };
  now.here.fill(1);

  // displacement of a mark at time t: writes D[0], D[1]
  const D = new Float64Array(2);
  const rotAbout = (x, y, px, py, a) => {
    const c = Math.cos(a), s = Math.sin(a), dx = x - px, dy = y - py;
    D[0] += px + dx * c - dy * s - x; D[1] += py + dx * s + dy * c - y;
  };
  const charPivots = {}, charSwing = {};
  for (const m of P) if (m.kind === 'character' && m.swing && !charPivots[m.part]) {
    charPivots[m.part] = aboutTo(m.swing.about);
    charSwing[m.part] = m.swing;
  }
  const cycles = s => Math.max(1, Math.round(DURATION / (Number(s?.duration) || 3)));
  function displace(m, t) {
    D[0] = 0; D[1] = 0;
    switch (m.kind) {
      // (sky and clouds travel their streamlines in frame(); grass is posed by grassRig)
      case 'tree': {
        // trunk, crown and every interior mark: 100% still (flex 0). No root sway, no group
        // rotation: only the periphery of each leaf group flexes, left with the gust and back.
        const f = m.flex;
        if (!f || !wind) return;
        // one push per group (at its base), tips a touch later than the inside, groups staggered
        const G = softGust(m.gx, t, 0.08 + 0.06 * m.gi + 0.15 * m.reach, hw);
        const A = wind * f * TREE_TIP * PX * (wave ? 0.55 : 1); // gentler under the waves
        D[0] = -A * G;
        D[1] = 0.2 * A * G; // the bent tip dips a little
        // the engine's clustered curl rustle, ~1px at the tips only
        const [rx, ry] = rustle(m.x, m.y, t), gain = 0.35 * wind * f * (0.6 + 0.4 * G);
        let qx = gain * rx, qy = gain * ry;
        const ql = Math.hypot(qx, qy), cap = 1.2 * PX * f;
        if (ql > cap) { qx *= cap / ql; qy *= cap / ql; }
        D[0] += qx; D[1] += qy;
        // the outer bundles float together, slowly, ~1px up and down (the inside and wood stay put)
        D[1] += wind * m.reach * 0.9 * PX * Math.sin(TAU * (2 * t) / DURATION + 0.8 * m.gi);
        return;
      }
      case 'character': {
        if (m.part === 'legs') return; // planted
        const tp = charPivots.torso;
        // the whole figure feels one soft swell (timed at its cloak), peaking ~4.7s at the traveler
        const gx = (charPivots.cloak || tp || [0])[0];
        const Gb = tp ? softGust(gx, t, 0, hw) : 0;
        if (tp) {
          const breath = 0.004 * Math.sin(TAU * (cycles(charSwing.torso) * t) / DURATION);
          rotAbout(m.x, m.y, tp[0], tp[1], breath + wind * 0.012 * Gb); // leans a little into the wind
        }
        if (m.part === 'head' && charPivots.head) {
          const [hx, hy] = charPivots.head;
          rotAbout(m.x, m.y, hx, hy, 0.02 * Math.sin(TAU * (3 * t) / DURATION + 0.7) + wind * 0.02 * Gb);
        }
        // (with waves the cloak's own motion is the travelling billow, waveAt(); the body's soft
        // lean above still carries it)
        if (m.part === 'cloak' && !wave && !active) {
          const [cx, cy] = charPivots.cloak || charPivots.torso || [m.x, m.y];
          // reach from the pivot (0..1), softly pinned to zero along the seam with the torso
          const pin = smooth(0, 0.06 * hw, m.seam - m.x);
          const a = pin * clamp(Math.hypot(m.x - cx, m.y - cy) / (0.2 * hw), 0, 1);
          const G = softGust(cx, t, 0.15 * a, hw);
          // a slow coherent roll (6 cycles per loop: seamless), no per-mark phase (no tearing)
          const roll = Math.sin(TAU * 6 * t / DURATION - a * 3);
          const air = ambient(cx, t, 0.37);
          // subdued: the tip goes at most ~0.0095 hw (~4.5px at 960 wide) left with wind 1; the
          // paint flowing down it carries the motion
          D[0] += -wind * a ** 1.3 * hw * 0.0095 * G + 0.0018 * hw * a * air;
          D[1] += -wind * a ** 1.5 * hw * 0.004 * G + 0.0007 * hw * a * roll * (0.4 + G);
        }
        return;
      }
      default:
        return;
    }
  }
  // ---- the slow rolling waves: one extra displacement per mark per frame (WV), sampled once at
  // t - WLAG and added to all of a mark's places, so the brush never stretches along the wave
  const WV = new Float64Array(2), WS = new Float64Array(2);
  const WLAG = 0.05;
  const NECK = charPivots.head || capes[0]?.cloth.neck || charPivots.cloak || charPivots.torso || [0, 0];
  function waveAt(m, t) {
    WV[0] = 0; WV[1] = 0;
    if (!WAVY) return WV;
    let k = wind;
    switch (m.kind) {
      case 'tree':
        if (m.part === 'trunk' || m.part === 'crown') return WV; // the wood stays still
        wave.canopy(m.x, m.y, t, m.gi, m.reach, WS);
        break;
      case 'mid':
        if (!(m.flex > 0)) return WV; // stone, windows, roof: perfectly still
        wave.canopy(m.x, m.y, t, m.gi, m.reach, WS);
        k *= m.flex;
        break;
      case 'character':
        if (m.part !== 'cloak' || active) return WV; // (currents move the cloak)
        wave.cape(m.x, m.y, t, NECK[0], NECK[1], m.seam, WS);
        break;
      case 'clouds':
        if (active) return WV; // (clouds start at rest; currents move them)
        wave.cloud(m.x, m.y, t, WS);
        break;
      default:
        return WV;
    }
    WV[0] = k * WS[0]; WV[1] = k * WS[1];
    return WV;
  }
  // ---- free leaves: simulated once, at a fixed 1/60 s, from where the mark really is at launch --
  // gravity; linear drag toward the air (a gentle leftward breeze + the same gust the meadow feels
  // + the engine's curl eddies); a periodic flutter lift; a flat-plate tumble. It rests where it
  // meets the grass, then fades; frames interpolate the stored path (seekable).
  const DT = 1 / 60;
  for (const lf of leaves) {
    displace(lf.src, lf.launch);
    waveAt(lf.src, lf.launch - WLAG); // exactly where its dot is painted at launch
    const h = hash(7, lf.j, 11), h2 = hash(7, lf.j, 12);
    let x = lf.x + D[0] + WV[0], y = lf.y + D[1] + WV[1], vx = 0, vy = 0, th = h * TAU, om = 0;
    const land = Math.min(0.92 * hh, Math.max(lerp(0.45, 0.8, h2) * hh, y + 0.15 * hh));
    const steps = Math.ceil((lf.gone - lf.launch) / DT) + 1;
    const fl = new Float64Array(steps * 3);
    lf.landed = lf.gone;
    for (let s = 0; s < steps; s++) {
      fl[s * 3] = x; fl[s * 3 + 1] = y; fl[s * 3 + 2] = th;
      const t = lf.launch + s * DT, age = t - lf.launch;
      if (y >= land) { if (lf.landed === lf.gone) lf.landed = t; continue; }
      // about half the old pace: a light gravity against drag, a gentle breeze, a slow lift
      const G = gust(x, t, 0, 0, hw)[0], c = curlAt(AIR, x, y, t);
      const ax = -wind * hw * (0.028 + 0.1 * G) + 1.8 * c[0], ay = 1.8 * c[1];
      const lift = 0.15 * hw * Math.sin(TAU * (0.55 + 0.2 * h) * age + h2 * TAU);
      vx += (1.8 * (ax - vx)) * DT;
      vy += (0.25 * hw - lift + 1.8 * (ay - vy)) * DT;
      const rx = ax - vx, ry = ay - vy, q = Math.hypot(rx, ry) / (0.1 * hw);
      om += (-1.5 * q * Math.sin(2 * (th - Math.atan2(ry, rx))) + 0.8 * q * (h < 0.5 ? -1 : 1) - 1.5 * om) * DT;
      om = clamp(om, -1.2 * TAU, 1.2 * TAU);
      x = Math.max(-1.1 * hw, x + vx * DT); y = Math.min(land, y + vy * DT); th += om * DT;
    }
    lf.flight = fl; lf.steps = steps;
    lf.fadeAt = Math.min(lf.landed + 1, lf.gone - 1.4); // a long soft fade, in the air if need be
  }
  // the grass: rooted two-bone blades (grass.js), baked once when there is any ground
  const pose = P.some(m => m.kind === 'near' || m.kind === 'foreground')
    ? (wave ? grassRig(hw, wind, DURATION, gust, { wave }) : grassRig(hw, wind, DURATION, gust))
    : null;
  // currents: built once from the finished rest plan; applied to each frame on the unwrapped clock
  const applyCurrents = active ? currents(P, hw, hh) : null;
  const applyGestures = active && direction.strokes?.length ? gestureField(P, hw, hh, direction.strokes) : null;
  const LAG = [0.1, 0.05, 0];
  // the cloth under a flowing flick, as a cloak mark (only its place and seam are read)
  const CLOTH = { kind: 'character', part: 'cloak', x: 0, y: 0, seam: 0 };
  const FO = new Float64Array(13);
  const place = (j, k, x, y) => { path[(j * places + k) * 2] = x; path[(j * places + k) * 2 + 1] = y; };
  const finish = j => {
    let len = 0;
    for (let k = 1; k < places; k++) {
      const o = (j * places + k) * 2;
      len += Math.hypot(path[o] - path[o - 2], path[o + 1] - path[o - 1]);
    }
    long[j] = len;
  };

  function frame(seconds) {
    const t = frac((Number(seconds) || 0) / DURATION) * DURATION;
    const on = 0.22 + 0.78 * (smooth(4, 6, t) - smooth(8.2, 11.8, t)); // windows
    const tw = t - WLAG; // when the waves are sampled (once per mark)
    let j = 0;
    for (const m of P) {
      let seen = m.seen, r = m.r, g = m.g, b = m.b;
      if (pose && (m.kind === 'near' || m.kind === 'foreground')) {
        // root pinned, two bones turned by the wind: no history, no slide
        pose(m, t, path, j * 6);
        if (WAVY) {
          // the travelling swell softly lights and shades the meadow as it rolls (~+/-15%)
          const lightK = Math.max(0, 1 + 0.15 * wind * wave.swell(m.x, m.y, t));
          r = clamp(r * lightK, 0, 255); g = clamp(g * lightK, 0, 255); b = clamp(b * lightK, 0, 255);
        }
      } else if (m.line) {
        const wv = waveAt(m, tw), wx = wv[0], wy = wv[1]; // clouds drift as large clumps
        // sky / cloud: travel one way along its own streamline once per loop (staggered by seed),
        // brush laid along the local tangent; faded to exactly 0 around the wrap, and every LAG
        // sample is taken unwrapped from the same pass, so a recycle never streaks or pops
        const U = frac(t / DURATION + m.phase);
        seen *= smooth(0.02, 0.1, U) * (1 - smooth(0.9, 0.98, U));
        for (let k = 0; k < places; k++) {
          const s = (k - 1) * m.half;
          along(m.line, U - LAG[k] / DURATION);
          const tx = S[2] * m.jc - S[3] * m.js, ty = S[2] * m.js + S[3] * m.jc;
          place(j, k, S[0] + tx * s + wx, S[1] + ty * s + wy);
        }
      } else {
        const wv = waveAt(m, tw), wx = wv[0], wy = wv[1];
        for (let k = 0; k < places; k++) {
          const s = (k - 1) * m.half; // tail .. dot
          displace(m, t - LAG[k]);
          place(j, k, m.x + m.ux * s + D[0] + wx, m.y + m.uy * s + D[1] + wy);
        }
      }
      finish(j);
      if (m.kind === 'light') { const lit = on * (0.9 + 0.1 * Math.sin(TAU * 4 * t / DURATION + m.seed * 9)); r *= 0.35 + 0.65 * lit; g *= 0.25 + 0.75 * lit; b *= 0.2 + 0.8 * lit; }
      now.r[j] = r; now.g[j] = g; now.b[j] = b; now.size[j] = m.size; now.seen[j] = seen; now.z[j] = m.z;
      j++;
    }
    for (const at of glows) {
      const m = P[at];
      for (let k = 0; k < places; k++) place(j, k, m.x, m.y);
      long[j] = 0;
      now.r[j] = 255; now.g[j] = 196; now.b[j] = 92; now.size[j] = m.size * 2.6; now.seen[j] = 0.2 * on; now.z[j] = m.z;
      j++;
    }
    // the cloak's flowing paint: each flick down its fold, carried by the cloth under it
    for (const fl of flows) {
      CLOTH.seam = fl.seam;
      for (const mk of fl.marks) {
        capeFlick(mk, fl.folds[mk.fold], t, PX, FO);
        CLOTH.x = FO[8]; CLOTH.y = FO[9];
        displace(CLOTH, t);
        const wv = waveAt(CLOTH, tw), wx = wv[0], wy = wv[1]; // carried by the billow too
        for (let k = 0; k < places; k++) place(j, k, FO[k * 2] + D[0] + wx, FO[k * 2 + 1] + D[1] + wy);
        finish(j);
        const w = clamp(0.2 + 0.8 * FO[7], 0, 1);
        now.r[j] = lerp(FO[10], lerp(mk.lo[0], mk.hi[0], w), mix);
        now.g[j] = lerp(FO[11], lerp(mk.lo[1], mk.hi[1], w), mix);
        now.b[j] = lerp(FO[12], lerp(mk.lo[2], mk.hi[2], w), mix);
        // (under the waves the billow carries the motion: the flicks are quieter)
        now.size[j] = mk.size; now.seen[j] = FO[6] * (wave ? 0.4 : 1); now.z[j] = fl.z;
        j++;
      }
    }
    // detached leaves: hidden on the tree while they are away, following their simulated flight
    for (const lf of leaves) {
      const away = t >= lf.launch;
      // (the leaf grows back on the tree over the loop's first second, so the loop is seamless)
      now.seen[lf.at] = lf.src.seen * smooth(0, 1, t) * (1 - smooth(lf.launch, lf.launch + 0.5, t));
      // (once it has faded it waits, unseen, back where it starts: the loop has no seam)
      const f = t < lf.gone ? clamp((t - lf.launch) * 60, 0, lf.steps - 1) : 0;
      const i0 = Math.min(lf.steps - 2, Math.floor(f)), u = f - i0, fl = lf.flight;
      const bx = lerp(fl[i0 * 3], fl[i0 * 3 + 3], u), by = lerp(fl[i0 * 3 + 1], fl[i0 * 3 + 4], u);
      const spin = lerp(fl[i0 * 3 + 2], fl[i0 * 3 + 5], u), half = lf.src.half * 0.9 + 0.004;
      const sx = Math.cos(spin) * half, sy = Math.sin(spin) * half * 0.55; // foreshortened spin
      place(j, 0, bx - sx, by - sy);
      place(j, 1, bx, by);
      place(j, 2, bx + sx, by + sy);
      finish(j);
      const fade = away && t < lf.gone ? smooth(lf.launch, lf.launch + 0.5, t) * (1 - smooth(lf.fadeAt, lf.gone, t)) : 0;
      now.r[j] = lf.color[0]; now.g[j] = lf.color[1]; now.b[j] = lf.color[2];
      now.size[j] = lf.src.size * 1.15; now.seen[j] = fade;
      // just in front of its own leaf group, still behind the figure (z 0.07; higher z is farther)
      now.z[j] = lf.src.z - 0.012;
      j++;
    }
    out.n = j;
    // (unwrapped seconds: the currents have their own, longer clock)
    const sec = Number(seconds) || 0;
    applyCurrents?.(out, sec);
    applyGestures?.(out, sec);
    return out;
  }

  // flow: the cloak's flowing paint rows, just before the leaves (the last `leaves` rows)
  return { duration: active ? 60 : DURATION, frame, leaves: leaves.length, flow: flowCount };
}
