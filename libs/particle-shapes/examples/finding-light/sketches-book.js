/* ============================================================
   FINDING LIGHT — LIVING SKETCHBOOK (from Craig's 2026-12-02 sketches)
   7 living particle paintings built strictly on native @dotwork/particle-shapes primitives
   (body: 'ball', declarative palette overrides, orbit/twist/curl/pulse flows, arrows, live Thread):
     1. pure yang & yin      — Radiant white-gold Yang + deep velvet-obsidian Yin apart in space
     2. earth in the meeting — Yang & Yin glide into overlap, birthing a turning 3D sculpted Earth
     3. source horizon       — Atom, thought, mountain & universe rising as waves off one curved Source
     4. ego & subconscious   — Swirling golden subconscious aura framing a tight contracted ego ring
     5. no self              — The ego boundary dissolves into an open dotted horizon & radiant center
     6. idea → forms         — One radiant Idea cloud flowing into Circle, Square, and Triangle
     7. collective star      — Circle, Square & Triangle gather into the shared cloud to birth a Star
   ============================================================ */
import {
  W, H, TAU, makeRng, clamp, lerp, smoothstep,
  makePainting, addDot,
  paintSky, paintSphere, paintCube3D, paintOverlapGlows
} from './paint-layer.js';
import { toArrow, toSceneAt, catmullToPoly } from './entities.js';

const BASE_SIZE = 1.08;

// Simple deterministic 2D value noise for organic Earth continents & clouds
function hash2(ix, iy, seed) {
  let h = (ix * 374761393 + iy * 668265263 + seed * 1442695041) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
function noise2(x, y, seed = 17) {
  const ix = Math.floor(x), iy = Math.floor(y);
  const fx = x - ix, fy = y - iy;
  const ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy);
  const a = hash2(ix, iy, seed), b = hash2(ix + 1, iy, seed);
  const c = hash2(ix, iy + 1, seed), d = hash2(ix + 1, iy + 1, seed);
  return lerp(lerp(a, b, ux), lerp(c, d, ux), uy);
}
function fbm2(x, y, seed = 17) {
  return (
    noise2(x, y, seed) * 0.55 +
    noise2(x * 2.1 + 3.7, y * 2.1 - 1.9, seed + 11) * 0.30 +
    noise2(x * 4.3 - 2.2, y * 4.3 + 5.1, seed + 29) * 0.15
  );
}

// ----------------------------------------------------------------------------
// SKETCH PAINTING 1: Living 3D Sculpted Earth (oceans, continents, clouds on a ball)
// ----------------------------------------------------------------------------
function paintEarthSphere(name, opts = {}) {
  const { dots = 7800, seed = 811, sizePx = 768 } = opts;
  // 0..2: deep-to-bright cobalt oceans; 3..5: lush emerald/jade/sunlit continents; 6..7: soft ivory clouds
  const pal = [
    '#0a2d68', '#1458a8', '#2c96de',
    '#1b6e3a', '#3cb058', '#8ee072',
    '#dff2ff', '#ffffff'
  ];
  const p = makePainting(name, pal, 0.22, sizePx, sizePx);
  const rand = makeRng(seed);
  const cx = sizePx * 0.5, cy = sizePx * 0.5, R = sizePx * 0.44;
  const ld = [-0.48, -0.42, 0.77];

  for (let i = 0; i < dots; i++) {
    // Uniform spherical distribution (rendered natively onto body: { shape: 'ball' }!)
    const u = rand() * 2 - 1;
    const phi = rand() * TAU;
    const s = Math.sqrt(Math.max(0, 1 - u * u));
    const nx = s * Math.cos(phi);
    const ny = u;
    const nz = s * Math.sin(phi);

    // Map spherical angles cleanly to paint canvas disk so body:'ball' wraps continents seamlessly!
    const px = cx + nx * R;
    const py = cy + ny * R;
    const lit = clamp(nx * ld[0] + ny * ld[1] + nz * ld[2] * 0.55 + 0.48, 0, 1);

    // Evaluate wrapped continent & cloud noise on the sphere surface
    const lon = Math.atan2(nz, nx);
    const lat = Math.asin(clamp(ny, -1, 1));
    const cont = fbm2(Math.cos(lon) * 1.9 + 2.4, lat * 2.2 + Math.sin(lon) * 1.6, seed);
    const cloud = fbm2(Math.cos(lon + 0.8) * 2.8, lat * 3.1 + Math.sin(lon - 0.5) * 2.0, seed + 53);

    let ci;
    if (cloud > 0.67 && rand() < 0.72) {
      ci = lit > 0.52 ? 7 : 6;
    } else if (cont > 0.505) {
      const landShade = clamp((cont - 0.505) * 4.2 + lit * 0.55, 0, 0.999);
      ci = 3 + Math.min(2, Math.floor(landShade * 3));
    } else {
      const seaShade = clamp(lit * 0.88 + (rand() - 0.5) * 0.14, 0, 0.999);
      ci = Math.min(2, Math.floor(seaShade * 3));
    }
    const ang = Math.atan2(ny, nx) + Math.PI * 0.5;
    const dotS = lerp(0.56, 1.05, rand());
    addDot(p, px, py, 0, ci, ang, dotS, 1.0);
  }
  return p;
}

// ----------------------------------------------------------------------------
// SKETCH PAINTING 2: Source Horizon + 4 Rising Wave Ribbons (atom, thought, mountain, universe)
// ----------------------------------------------------------------------------
function buildSourceHorizonData() {
  // Glowing spinning Source sphere geometry centered below lower edge so its luminous rim arcs across y ~ 0.58..0.82
  const sphereCx = W * 0.50;
  const sphereCy = H * 1.15;
  const sphereR = H * 0.58;
  const horizonYAt = x => {
    const dx = x - sphereCx;
    const under = Math.max(0, sphereR * sphereR - dx * dx);
    return sphereCy - Math.sqrt(under);
  };

  // 4 clean, graceful single-line wave arcs rising gently off the glowing Source sphere rim
  const makeWaveRibbon = ({ x0, x1, lift, ripples, amp, seed }) => {
    const pts = [];
    const N = 48;
    for (let i = 0; i <= N; i++) {
      const t = i / N;
      const x = lerp(x0, x1, t);
      const baseY = horizonYAt(x) - 10;
      const env = Math.sin(t * Math.PI);
      const y = baseY - env * lift - Math.sin(t * Math.PI * 2 * ripples + seed) * amp * Math.pow(env, 0.85);
      pts.push([x, y]);
    }
    return pts;
  };

  const waves = [
    {
      id: 'wave_atom',
      label: 'atom',
      pts: makeWaveRibbon({ x0: W * 0.14, x1: W * 0.31, lift: 76, ripples: 4.0, amp: 8, seed: 0.4 }),
      palette: ['#18784c', '#36c87a', '#86f2b4', '#d8ffea', '#ffffff'],
      speed: 0.028
    },
    {
      id: 'wave_thought',
      label: 'thought',
      pts: makeWaveRibbon({ x0: W * 0.34, x1: W * 0.56, lift: 96, ripples: 5.0, amp: 9, seed: 1.2 }),
      palette: ['#642ca8', '#a85ef0', '#d69eff', '#f2ddff', '#ffffff'],
      speed: 0.032
    },
    {
      id: 'wave_mountain',
      label: 'mountain',
      pts: makeWaveRibbon({ x0: W * 0.59, x1: W * 0.77, lift: 84, ripples: 3.0, amp: 8, seed: 2.1 }),
      palette: ['#1668a8', '#3cb2ec', '#90dcff', '#dcf6ff', '#ffffff'],
      speed: 0.024
    },
    {
      id: 'wave_universe',
      label: 'universe',
      pts: makeWaveRibbon({ x0: W * 0.78, x1: W * 0.91, lift: 78, ripples: 3.5, amp: 7, seed: 0.8 }),
      palette: ['#a62632', '#e85848', '#ffa07a', '#ffdec2', '#fff8e8'],
      speed: 0.028
    }
  ];

  return { waves };
}

// Subtle, finely-particled glowing 3D Source sphere (rendered natively onto body: { shape: 'ball' })
function paintGlowingSourceSphere(name, opts = {}) {
  const { dots = 18500, seed = 821, sizePx = 768 } = opts;
  const pal = ['#12182b', '#1e2742', '#3d3638', '#7a5a2c', '#b9883e', '#e5c072', '#faebc2'];
  const p = makePainting(name, pal, 0.14, sizePx, sizePx);
  const rand = makeRng(seed);
  const cx = sizePx * 0.5, cy = sizePx * 0.5, R = sizePx * 0.44;

  for (let i = 0; i < dots; i++) {
    const u = rand() * 2 - 1;
    const phi = rand() * TAU;
    const s = Math.sqrt(Math.max(0, 1 - u * u));
    const nx = s * Math.cos(phi);
    const ny = u;
    const nz = s * Math.sin(phi);
    const px = cx + nx * R;
    const py = cy + ny * R;

    // Velvety atmospheric dome with soft warm candlelight glow along the upper horizon rim
    const lon = Math.atan2(nz, nx);
    const lat = Math.asin(clamp(ny, -1, 1));
    const swirl = fbm2(Math.cos(lon) * 2.4 + 1.4, lat * 3.0 + Math.sin(lon) * 1.4, seed);
    const rim = Math.pow(clamp(1 - Math.abs(nz), 0, 1), 1.8);
    const topGlow = smoothstep(0.45, -0.78, ny);
    const bright = clamp(0.14 + swirl * 0.24 + rim * 0.34 + topGlow * 0.30, 0, 0.999);
    const ci = Math.min(pal.length - 1, Math.floor(bright * pal.length));
    const ang = Math.atan2(ny, nx) + Math.PI * 0.5;
    const dotS = lerp(0.22, 0.46, bright) * lerp(0.82, 1.15, rand());
    const dotO = lerp(0.26, 0.74, Math.max(rim * 0.9, topGlow * 0.72));
    addDot(p, px, py, Math.round(nz * 120), ci, ang, dotS, dotO);
  }
  return p;
}

function paintSourceRimAura(name, opts = {}) {
  const { dots = 2600, seed = 825 } = opts;
  const pal = ['#7a4a10', '#d49626', '#ffd666', '#fff2b8', '#ffffff'];
  const p = makePainting(name, pal, 0.16);
  const rand = makeRng(seed);
  const sphereCx = W * 0.50;
  const sphereCy = H * 1.15;
  const sphereR = H * 0.58;

  for (let i = 0; i < dots; i++) {
    const a = lerp(-Math.PI * 0.78, -Math.PI * 0.22, rand());
    const dr = (rand() + rand() - 1) * 44;
    const r = sphereR + dr;
    const px = sphereCx + Math.cos(a) * r;
    const py = sphereCy + Math.sin(a) * r;
    const closeness = Math.exp(-Math.abs(dr) / 18);
    const ci = clamp(Math.floor((0.25 + closeness * 0.72) * (pal.length - 1)), 0, pal.length - 1);
    addDot(p, px, py, 16, ci, a + Math.PI * 0.5, lerp(0.45, 0.92, closeness), lerp(0.10, 0.54, closeness));
  }
  return p;
}

// Crisp single calligraphic wave line (zero thick double-outline tube look!)
function paintWaveRibbon(name, pts, palette, opts = {}) {
  const { dots = 1500, seed = 831 } = opts;
  const p = makePainting(name, palette, 0.08);
  const rand = makeRng(seed);

  for (let i = 0; i < dots; i++) {
    const u = (i + rand() * 0.8) / dots;
    const f = u * (pts.length - 1);
    const lo = Math.floor(f), t = f - lo;
    const a = pts[lo], b = pts[Math.min(pts.length - 1, lo + 1)];
    const dx = b[0] - a[0], dy = b[1] - a[1];
    const len = Math.hypot(dx, dy) || 1;
    const nx = -dy / len, ny = dx / len;
    const ang = Math.atan2(dy, dx);

    const env = Math.sin(u * Math.PI);
    // Razor-clean single calligraphic line (1.2px -> 3.0px half-width)
    const halfW = lerp(0.9, 2.4, env);
    const lat = (rand() + rand() - 1) * halfW;
    const px = lerp(a[0], b[0], t) + nx * lat;
    const py = lerp(a[1], b[1], t) + ny * lat;
    const core = 1 - Math.min(1, Math.abs(lat) / (halfW + 0.35));
    const isGlint = rand() < 0.22;
    const ci = isGlint
      ? palette.length - 1
      : clamp(Math.floor((0.35 + core * 0.58) * (palette.length - 1)), 0, palette.length - 2);
    const dotS = lerp(0.20, 0.36, core) * lerp(0.85, 1.12, rand());
    const dotO = isGlint ? 1.0 : lerp(0.62, 0.98, core) * (0.30 + 0.70 * env);
    addDot(p, px, py, -16, ci, ang, dotS, dotO);
  }
  return p;
}

// ----------------------------------------------------------------------------
// SKETCH PAINTING 3: Ego Ring, Swirling Golden Subconscious Aura, Open Horizon & No-Self Star
// ----------------------------------------------------------------------------
function paintSubconsciousAura(name, opts = {}) {
  const { dots = 6400, seed = 841 } = opts;
  const pal = ['#7a4206', '#c87e12', '#f2be2a', '#ffe36e', '#fff6c2', '#ffffff'];
  const p = makePainting(name, pal, 0.14);
  const rand = makeRng(seed);
  const cx = W * 0.5, cy = H * 0.47;

  // Calligraphic swirling loops orbiting around the inner space (matching Craig's yellow scribble aura!)
  const strands = 4;
  for (let i = 0; i < dots; i++) {
    const sIdx = i % strands;
    const u = ((i / strands) + rand()) / (dots / strands);
    const baseAng = u * TAU;
    const loops = 11 + sIdx * 3;
    const loopA = u * TAU * loops + sIdx * 1.3;
    const R = 212 + sIdx * 16 + Math.sin(baseAng * 3 + sIdx) * 10;
    const loopR = 26 + sIdx * 6 + Math.sin(baseAng * 5) * 6;
    const px = cx + Math.cos(baseAng) * R + Math.cos(loopA) * loopR + (rand() - 0.5) * 5;
    const py = cy + Math.sin(baseAng) * R + Math.sin(loopA) * loopR + (rand() - 0.5) * 5;
    const tang = baseAng + Math.PI * 0.5 + Math.cos(loopA) * 0.6;
    const isGlint = rand() < 0.14;
    const ci = isGlint ? 5 : clamp(Math.floor((0.25 + rand() * 0.75) * 4.8), 0, 4);
    const dotS = lerp(0.32, 0.62, rand());
    const dotO = isGlint ? 1.0 : lerp(0.45, 0.90, rand());
    addDot(p, px, py, 8, ci, tang, dotS, dotO);
  }
  return p;
}

function paintEgoRing(name, opts = {}) {
  const { dots = 4200, radius = 155, dotted = false, seed = 845, palette } = opts;
  const pal = palette || (dotted
    ? ['#345074', '#6a96c4', '#a8d4f4', '#dff4ff', '#ffffff']
    : ['#5a1018', '#b8282c', '#ec5c3a', '#ffa86a', '#fff0d6']);
  const p = makePainting(name, pal, 0.12);
  const rand = makeRng(seed);
  const cx = W * 0.5, cy = H * 0.47;
  const dashes = 44;

  for (let i = 0; i < dots; i++) {
    let a = (i / dots) * TAU + (rand() - 0.5) * 0.012;
    if (dotted) {
      const slot = Math.floor(rand() * dashes);
      a = ((slot + (rand() - 0.5) * 0.32) / dashes) * TAU;
    }
    const thick = dotted ? 4.5 : 11.5;
    const r = radius + (rand() + rand() - 1) * thick;
    const px = cx + Math.cos(a) * r;
    const py = cy + Math.sin(a) * r;
    const core = 1 - Math.min(1, Math.abs(r - radius) / (thick + 0.5));
    const ci = clamp(Math.floor((0.22 + core * 0.68 + rand() * 0.18) * (pal.length - 1)), 0, pal.length - 1);
    const dotS = dotted ? lerp(0.34, 0.58, core) : lerp(0.44, 0.82, core);
    const dotO = dotted ? lerp(0.35, 0.80, core) : lerp(0.65, 1.0, core);
    addDot(p, px, py, -10, ci, a + Math.PI * 0.5, dotS, dotO);
  }
  return p;
}

function paintRadiantCenter(name, opts = {}) {
  const { dots = 4800, rays = 14, radius = 148, seed = 849 } = opts;
  const pal = ['#7a4810', '#d49022', '#ffd45e', '#fff2ba', '#ffffff'];
  const p = makePainting(name, pal, 0.12);
  const rand = makeRng(seed);
  const cx = W * 0.5, cy = H * 0.47;

  for (let i = 0; i < dots; i++) {
    const isCore = i < dots * 0.36;
    if (isCore) {
      const rf = Math.pow(rand(), 1.8) * 32;
      const a = rand() * TAU;
      const ci = rf < 10 ? 4 : rf < 20 ? 3 : 2;
      addDot(p, cx + Math.cos(a) * rf, cy + Math.sin(a) * rf, -16, ci, a, lerp(0.45, 0.88, 1 - rf / 32), 1.0);
    } else {
      const rayIdx = i % rays;
      const baseA = (rayIdx / rays) * TAU + (rand() - 0.5) * 0.08;
      const f = Math.pow(rand(), 0.75);
      const r = 18 + f * radius;
      const spread = (rand() - 0.5) * (6 + f * 12);
      const px = cx + Math.cos(baseA) * r - Math.sin(baseA) * spread;
      const py = cy + Math.sin(baseA) * r + Math.cos(baseA) * spread;
      const ci = clamp(Math.floor((1 - f * 0.82 + rand() * 0.22) * (pal.length - 1)), 0, pal.length - 1);
      addDot(p, px, py, -14, ci, baseA, lerp(0.68, 0.28, f), lerp(0.95, 0.20, f));
    }
  }
  return p;
}

// ----------------------------------------------------------------------------
// SKETCH PAINTING 4: Idea Cloud, Geometric Forms (Circle, Triangle), & Collective Star
// ----------------------------------------------------------------------------
function paintIdeaCloud(name, opts = {}) {
  const { dots = 5600, seed = 861, enriched = false } = opts;
  const pal = enriched
    ? ['#1d5a9e', '#2ea874', '#e8a828', '#f6d868', '#a8e6ff', '#fff8e2', '#ffffff']
    : ['#2c4c78', '#5c8ec2', '#a8d4f4', '#f8d874', '#fff4cc', '#ffffff'];
  const p = makePainting(name, pal, 0.14);
  const rand = makeRng(seed);
  const cx = W * 0.5, cy = H * 0.48;
  // Fluffy scalloped cloud puffs
  const puffs = [
    [0, 0, 118, 68], [-86, 10, 74, 56], [86, 10, 74, 56],
    [-46, -34, 68, 52], [46, -34, 68, 52], [-44, 32, 64, 46], [44, 32, 64, 46]
  ];
  for (let i = 0; i < dots; i++) {
    const pf = puffs[i % puffs.length];
    const a = rand() * TAU;
    const rf = Math.pow(rand(), 0.62);
    const px = cx + pf[0] + Math.cos(a) * pf[2] * rf;
    const py = cy + pf[1] + Math.sin(a) * pf[3] * rf;
    const edge = smoothstep(0.68, 1.0, rf);
    const ci = enriched
      ? clamp(Math.floor(rand() * pal.length), 0, pal.length - 1)
      : clamp(Math.floor((0.25 + (1 - rf) * 0.45 + edge * 0.35 + rand() * 0.25) * (pal.length - 1)), 0, pal.length - 1);
    const dotS = lerp(0.76, 0.38, rf) * lerp(0.85, 1.15, rand());
    const dotO = lerp(0.88, 0.42, rf) + edge * 0.25;
    addDot(p, px, py, (rand() - 0.5) * 14, ci, a + Math.PI * 0.5, dotS, clamp(dotO, 0, 1));
  }
  return p;
}

function paintTrianglePrism(name, opts = {}) {
  const { dots = 4200, seed = 871, sizePx = 512 } = opts;
  const pal = ['#083628', '#146e50', '#2ab882', '#6ef0b4', '#d4ffe8', '#ffffff'];
  const p = makePainting(name, pal, 0.16, sizePx, sizePx);
  const rand = makeRng(seed);
  const cx = sizePx * 0.5, cy = sizePx * 0.54, R = sizePx * 0.36;
  const verts = [0, 1, 2].map(k => {
    const a = -Math.PI * 0.5 + (k * TAU) / 3;
    return [cx + Math.cos(a) * R, cy + Math.sin(a) * R];
  });
  for (let i = 0; i < dots; i++) {
    const isEdge = i < dots * 0.55;
    let px, py, ang, ci, dotS;
    if (isEdge) {
      const e = i % 3;
      const a = verts[e], b = verts[(e + 1) % 3];
      const t = rand();
      ang = Math.atan2(b[1] - a[1], b[0] - a[0]);
      const nx = -Math.sin(ang), ny = Math.cos(ang);
      const lat = (rand() + rand() - 1) * 7.5;
      px = lerp(a[0], b[0], t) + nx * lat;
      py = lerp(a[1], b[1], t) + ny * lat;
      ci = rand() < 0.22 ? 5 : 2 + Math.floor(rand() * 3);
      dotS = lerp(0.46, 0.82, rand());
    } else {
      let r1 = rand(), r2 = rand();
      if (r1 + r2 > 1) { r1 = 1 - r1; r2 = 1 - r2; }
      const r3 = 1 - r1 - r2;
      px = r1 * verts[0][0] + r2 * verts[1][0] + r3 * verts[2][0];
      py = r1 * verts[0][1] + r2 * verts[1][1] + r3 * verts[2][1];
      ang = Math.atan2(py - cy, px - cx) + Math.PI * 0.5;
      const d = Math.hypot(px - cx, py - cy) / R;
      ci = clamp(Math.floor((0.15 + (1 - d) * 0.65 + rand() * 0.22) * 5), 0, 4);
      dotS = lerp(0.42, 0.72, rand());
    }
    addDot(p, px, py, (rand() - 0.5) * 14, ci, ang, dotS, isEdge ? 0.96 : 0.72);
  }
  return p;
}

function paintCollectiveStar(name, opts = {}) {
  const { dots = 6800, points = 8, seed = 881, sizePx = 640 } = opts;
  const pal = ['#a82c46', '#e86e2c', '#f8bc2e', '#56d8c4', '#ffe888', '#fff8de', '#ffffff'];
  const p = makePainting(name, pal, 0.16, sizePx, sizePx);
  const rand = makeRng(seed);
  const cx = sizePx * 0.5, cy = sizePx * 0.5;
  const rOuter = sizePx * 0.42, rInner = sizePx * 0.18;
  const verts = Array.from({ length: points * 2 }, (_, k) => {
    const a = -Math.PI * 0.5 + (k * Math.PI) / points;
    const r = k % 2 === 0 ? rOuter : rInner;
    return [cx + Math.cos(a) * r, cy + Math.sin(a) * r];
  });

  for (let i = 0; i < dots; i++) {
    const isRim = i < dots * 0.48;
    let px, py, ang, ci, dotS, dotO;
    if (isRim) {
      const e = i % verts.length;
      const a = verts[e], b = verts[(e + 1) % verts.length];
      const t = rand();
      ang = Math.atan2(b[1] - a[1], b[0] - a[0]);
      const nx = -Math.sin(ang), ny = Math.cos(ang);
      const lat = (rand() + rand() - 1) * 7.5;
      px = lerp(a[0], b[0], t) + nx * lat;
      py = lerp(a[1], b[1], t) + ny * lat;
      ci = rand() < 0.28 ? 6 : 2 + Math.floor(rand() * 4);
      dotS = lerp(0.46, 0.84, rand());
      dotO = 0.98;
    } else {
      const tri = i % verts.length;
      const a = verts[tri], b = verts[(tri + 1) % verts.length];
      let r1 = rand(), r2 = rand();
      if (r1 + r2 > 1) { r1 = 1 - r1; r2 = 1 - r2; }
      const r3 = 1 - r1 - r2;
      px = r1 * cx + r2 * a[0] + r3 * b[0];
      py = r1 * cy + r2 * a[1] + r3 * b[1];
      const d = Math.hypot(px - cx, py - cy) / rOuter;
      ang = Math.atan2(py - cy, px - cx);
      ci = d < 0.25 ? 6 : clamp(Math.floor(((1 - d) * 0.72 + rand() * 0.45) * (pal.length - 1)), 0, pal.length - 1);
      dotS = lerp(0.76, 0.38, d);
      dotO = lerp(1.0, 0.56, d);
    }
    addDot(p, px, py, (rand() - 0.5) * 16, ci, ang, dotS, dotO);
  }
  return p;
}

// ----------------------------------------------------------------------------
// BUILD THE LIVING SKETCHBOOK
// ----------------------------------------------------------------------------
export function createSketchesBook() {
  const SOURCE = buildSourceHorizonData();

  // Palettes for Pure Yang & Pure Yin (reusing ONE sculpted ball painting via declarative palette override!)
  const YANG_PALETTE = ['#a88844', '#d8b86a', '#f2da92', '#fcecb8', '#fff8e0', '#fffdf2', '#ffffff'];
  const YIN_PALETTE  = ['#04060c', '#080d1a', '#101a34', '#1d305c', '#3c5e98', '#8cb4e8', '#dcecff'];
  const GOLD_CIRCLE_PALETTE = ['#4a2a04', '#9e620e', '#e0a21e', '#fcd658', '#fff0a4', '#ffffff'];

  const paintings = {
    'sk.sky': paintSky('sk.sky', { seed: 801, count: 7600 }),
    'sk.sphere': paintSphere('sk.sphere', {
      palette: YANG_PALETTE,
      dots: 7200,
      seed: 805,
      swirlBands: 5.0,
      vortexCount: 3,
      zJitter: 0
    }),
    'sk.earth': paintEarthSphere('sk.earth', { dots: 7400, seed: 811 }),
    'sk.overlap_glow': paintOverlapGlows('sk.overlap_glow', [
      { x: W * 0.5, y: H * 0.5, rx: 112, ry: 155, angle: 0 }
    ], { seed: 815, z: -8, dotsPerOverlap: 2200 }, {
      palette: ['#285674', '#4ea8c8', '#9ee8f6', '#e4fcff', '#ffffff']
    }),
    'sk.horizon': paintGlowingSourceSphere('sk.horizon', { dots: 8200, seed: 821 }),
    'sk.horizon_aura': paintSourceRimAura('sk.horizon_aura', { dots: 2600, seed: 825 }),
    ...Object.fromEntries(SOURCE.waves.map((w, idx) => [
      `sk.${w.id}`,
      paintWaveRibbon(`sk.${w.id}`, w.pts, w.palette, { dots: 1500, seed: 831 + idx * 13 })
    ])),
    'sk.subconscious': paintSubconsciousAura('sk.subconscious', { dots: 5800, seed: 841 }),
    'sk.ego_ring': paintEgoRing('sk.ego_ring', { dots: 4000, radius: 152, dotted: false, seed: 845 }),
    'sk.open_horizon': paintEgoRing('sk.open_horizon', { dots: 2600, radius: 220, dotted: true, seed: 847 }),
    'sk.radiant_center': paintRadiantCenter('sk.radiant_center', { dots: 4600, rays: 16, radius: 146, seed: 849 }),
    'sk.idea_cloud': paintIdeaCloud('sk.idea_cloud', { dots: 5200, seed: 861, enriched: false }),
    'sk.shared_cloud': paintIdeaCloud('sk.shared_cloud', { dots: 5800, seed: 865, enriched: true }),
    'sk.cube': paintCube3D('sk.cube', { dots: 4400, seed: 869, halfPx: 235 }),
    'sk.triangle': paintTrianglePrism('sk.triangle', { dots: 4000, seed: 871 }),
    'sk.star': paintCollectiveStar('sk.star', { dots: 6400, points: 8, seed: 881 })
  };

  const base = { at: [0, 0], size: BASE_SIZE };

  const waveEntities = Object.fromEntries(SOURCE.waves.map(w => [
    w.id,
    {
      label: `${w.label} single-line wave rising from source`,
      dots: 1450,
      brush: 0.14,
      forms: {
        rising: {
          painting: `sk.${w.id}`,
          arrows: [{
            path: w.pts.map(pt => toArrow(pt[0], pt[1])),
            speed: w.speed,
            reach: 0.015,
            vary: 0.01,
            run: 0.94,
            brush: 0.15,
            opacity: [0.12, 0.96, 1.0, 0.96, 0.12]
          }],
          flows: [{ kind: 'curl', far: 0.0025, duration: 9.0, grain: 1.5, gust: 0.08 }]
        }
      }
    }
  ]));

  const book = {
    title: 'Finding Light — Living Sketchbook',
    evenDots: true,
    changes: {
      winding: {
        duration: 4.4, river: 'wind', keeps: 1, shows: 1, drift: 0.3,
        paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 }
      },
      swirl: {
        duration: 4.4, river: 'swirl', keeps: 1, shows: 1, drift: 0.3,
        paces: { least: 0.5, most: 0.85, far: 2.4, uneven: 0.3, gusts: 0.2 }
      },
      morph: {
        duration: 2.6, river: 'straight', keeps: 0, shows: 1, drift: 0.1,
        paces: { least: 0.45, most: 0.85, far: 1.6, uneven: 0.5, gusts: 0 }
      }
    },
    change: 'winding',
    entities: {
      sky: {
        label: 'the starry sky',
        dots: 7600,
        brush: 0.65,
        forms: {
          night: {
            painting: 'sk.sky',
            arrows: [
              { swirl: { at: toArrow(W * 0.20, H * 0.24), size: 0.18, turns: 1.5 }, speed: 0.006, reach: 0.08 },
              { swirl: { at: toArrow(W * 0.80, H * 0.22), size: 0.18, turns: 1.5 }, speed: 0.006, reach: 0.08 }
            ]
          }
        }
      },

      // Scenes 1 & 2: Pure Yang, Pure Yin & Living 3D Earth
      yang_sphere: {
        label: 'Pure Yang — radiant light sphere',
        dots: 6800,
        brush: 0.11,
        forms: {
          turning: {
            painting: 'sk.sphere',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 16, axis: [0.16, 1.0, 0.10] },
            flows: [
              { kind: 'orbit', duration: 9.5, inner: 1.25, foot: 1.15, axis: [0.20, 1.0, 0.12] },
              { kind: 'twist', angle: 0.28, duration: 9.8, waves: 1.4, axis: [0.1, 1.0, 0.15] }
            ]
          }
        }
      },
      yin_sphere: {
        label: 'Pure Yin — deep obsidian sphere',
        dots: 6800,
        brush: 0.11,
        forms: {
          turning: {
            painting: 'sk.sphere',
            palette: YIN_PALETTE,
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 18, reverse: true, axis: [-0.14, 1.0, 0.08] },
            flows: [
              { kind: 'orbit', duration: 10.2, inner: 1.25, foot: 1.15, axis: [-0.18, 1.0, 0.14], reverse: true },
              { kind: 'twist', angle: 0.28, duration: 10.4, waves: 1.4, axis: [-0.1, 1.0, 0.12] }
            ]
          }
        }
      },
      earth_sphere: {
        label: 'living 3D Earth born in the overlap',
        dots: 8400,
        brush: 0.10,
        forms: {
          turning: {
            painting: 'sk.earth',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 14, axis: [0.18, 0.98, 0.06] },
            flows: [{ kind: 'pulse', far: 0.014, duration: 6.4, waves: 1.6 }]
          }
        }
      },
      meeting_glow: {
        label: 'luminous meeting halo',
        dots: 2200,
        brush: 0.18,
        forms: {
          glowing: {
            painting: 'sk.overlap_glow',
            flows: [{ kind: 'pulse', far: 0.036, duration: 5.4, waves: 2.2 }]
          }
        }
      },
      yin_yang_thread: {
        label: 'golden-silver attraction thread between Yang and Yin',
        dots: 3400,
        brush: 0.24,
        forms: {
          drawing: {
            thread: {
              palette: ['#5e84b8', '#b8d4f4', '#fce08a', '#fff6d4', '#ffffff'],
              width: 0.0018,
              speed: 0.026,
              shimmer: 0.68,
              loop: true,
              dotMin: 0.10,
              dotMax: 0.16,
              alphaMin: 0.58,
              alphaMax: 1.0
            }
          }
        }
      },

      // Scene 3: Subtle, finely-particled glowing spinning 3D Source Sphere & 4 single-line Energy Waves
      source_horizon: {
        label: 'the subtle glowing spinning Source sphere',
        dots: 18500,
        brush: 0.04,
        forms: {
          radiating: {
            painting: 'sk.horizon',
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 54, axis: [0.12, 1.0, 0.06] },
            flows: [
              { kind: 'orbit', duration: 42, inner: 1.06, foot: 1.04, axis: [0.14, 1.0, 0.08] },
              { kind: 'twist', angle: 0.14, duration: 22, waves: 1.0, axis: [0.06, 1.0, 0.10] },
              { kind: 'pulse', far: 0.008, duration: 8.4, waves: 1.4 }
            ]
          }
        }
      },
      source_aura: {
        label: 'the warm golden horizon glow around Source',
        dots: 2400,
        brush: 0.22,
        forms: {
          glowing: {
            painting: 'sk.horizon_aura',
            flows: [{ kind: 'pulse', far: 0.024, duration: 6.2, waves: 1.8 }]
          }
        }
      },
      ...waveEntities,

      // Scenes 4 & 5: Ego, Subconscious Aura, Open Horizon & No-Self Starlight
      subconscious_aura: {
        label: 'the swirling golden subconscious aura',
        dots: 5800,
        brush: 0.24,
        forms: {
          swirling: {
            painting: 'sk.subconscious',
            spin: { duration: 48, axis: [0, 0, 1] },
            flows: [{ kind: 'curl', far: 0.009, duration: 7.2, grain: 1.6, gust: 0.18 }]
          }
        }
      },
      ego_ring: {
        label: 'the contracted ego boundary',
        dots: 4000,
        brush: 0.18,
        forms: {
          holding: {
            painting: 'sk.ego_ring',
            flows: [
              { kind: 'pulse', far: 0.036, duration: 4.4, waves: 2.0 },
              { kind: 'curl', far: 0.005, duration: 6.2, grain: 1.9, gust: 0.14 }
            ]
          }
        }
      },
      open_horizon: {
        label: 'the open dotted horizon',
        dots: 2600,
        brush: 0.10,
        forms: {
          open: {
            painting: 'sk.open_horizon',
            spin: { duration: 80, axis: [0, 0, 1] },
            flows: [{ kind: 'pulse', far: 0.016, duration: 7.4, waves: 1.4 }]
          }
        }
      },
      radiant_center: {
        label: 'the radiant center of No Self',
        dots: 4600,
        brush: 0.22,
        forms: {
          shining: {
            painting: 'sk.radiant_center',
            spin: { duration: 44, axis: [0, 0, 1] },
            flows: [
              { kind: 'pulse', far: 0.044, duration: 4.8, waves: 2.4 },
              { kind: 'curl', far: 0.004, duration: 8.5, grain: 1.5, gust: 0.10 }
            ]
          }
        }
      },

      // Scenes 6 & 7: Idea Cloud -> Circle, Square, Triangle -> Collective Star
      idea_cloud: {
        label: 'the radiant Idea cloud',
        dots: 5200,
        brush: 0.22,
        forms: {
          radiating: {
            painting: 'sk.idea_cloud',
            flows: [
              { kind: 'curl', far: 0.010, duration: 8.4, grain: 1.5, gust: 0.16 },
              { kind: 'pulse', far: 0.024, duration: 6.0, waves: 1.8 }
            ]
          },
          enriched: {
            painting: 'sk.shared_cloud',
            flows: [
              { kind: 'curl', far: 0.012, duration: 7.8, grain: 1.6, gust: 0.18 },
              { kind: 'pulse', far: 0.028, duration: 5.4, waves: 2.0 }
            ]
          }
        }
      },
      form_circle: {
        label: 'the expressed Circle',
        dots: 3600,
        brush: 0.11,
        forms: {
          turning: {
            painting: 'sk.sphere',
            palette: GOLD_CIRCLE_PALETTE,
            body: { shape: 'ball' },
            solid: true,
            spin: { duration: 15, axis: [0.16, 1.0, 0.10] },
            flows: [{ kind: 'orbit', duration: 8.0, inner: 1.25, foot: 1.2, axis: [0.2, 1.0, 0.1] }]
          }
        }
      },
      form_square: {
        label: 'the expressed Square / Cube',
        dots: 4200,
        brush: 0.16,
        forms: {
          turning: {
            painting: 'sk.cube',
            spin: { duration: 14, axis: [0.36, 1.0, 0.20] },
            flows: [{ kind: 'pulse', far: 0.020, duration: 6.4, waves: 1.6 }]
          }
        }
      },
      form_triangle: {
        label: 'the expressed Triangle',
        dots: 3800,
        brush: 0.16,
        forms: {
          turning: {
            painting: 'sk.triangle',
            spin: { duration: 16, axis: [-0.14, 1.0, 0.10] },
            flows: [{ kind: 'pulse', far: 0.022, duration: 6.0, waves: 1.8 }]
          }
        }
      },
      idea_thread: {
        label: 'luminous current linking the Idea cloud and forms',
        dots: 3800,
        brush: 0.24,
        forms: {
          flowing: {
            thread: {
              palette: ['#4aa4d8', '#8ce0f8', '#fde072', '#fff6cc', '#ffffff'],
              width: 0.0018,
              speed: 0.024,
              shimmer: 0.70,
              loop: true,
              dotMin: 0.10,
              dotMax: 0.16,
              alphaMin: 0.56,
              alphaMax: 1.0
            }
          }
        }
      },
      collective_star: {
        label: 'the new radiant Star born from the shared field',
        dots: 6400,
        brush: 0.22,
        forms: {
          shining: {
            painting: 'sk.star',
            spin: { duration: 24, axis: [0.14, 0.22, 1.0] },
            flows: [
              { kind: 'pulse', far: 0.040, duration: 4.6, waves: 2.2 },
              { kind: 'curl', far: 0.006, duration: 7.4, grain: 1.6, gust: 0.14 }
            ]
          }
        }
      }
    },
    scenes: [
      {
        name: 'pure yang & yin',
        holds: {
          sky:         { as: 'night',   ...base, depth: 1.35 },
          yang_sphere: { as: 'turning', at: [-0.21, -0.04], size: 0.29, depth: 0.02, effects: [{ move: [ 0.015, 0.010, -0.03], duration: 6.8, returns: true }] },
          yin_sphere:  { as: 'turning', at: [ 0.21, -0.04], size: 0.29, depth: 0.02, effects: [{ move: [-0.015,-0.010,  0.03], duration: 6.8, returns: true }] },
          yin_yang_thread: {
            as: 'drawing',
            follows: [
              'yang_sphere',
              { of: 'yang_sphere', offset: [ 0.11, -0.14, 0] },
              [0, -0.04, -0.04],
              { of: 'yin_sphere',  offset: [-0.11,  0.14, 0] },
              'yin_sphere',
              { of: 'yin_sphere',  offset: [-0.11, -0.14, 0] },
              [0, -0.04,  0.04],
              { of: 'yang_sphere', offset: [ 0.11,  0.14, 0] }
            ],
            curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.2, seed: 41 },
            depth: -0.05
          }
        }
      },
      {
        name: 'earth in the meeting',
        holds: {
          sky:          { as: 'night',   ...base, depth: 1.35 },
          yang_sphere:  { as: 'turning', at: [-0.105, -0.03], size: 0.30, depth: 0.10, effects: [{ move: [-0.008, 0.006, -0.02], duration: 7.4, returns: true }] },
          yin_sphere:   { as: 'turning', at: [ 0.105, -0.03], size: 0.30, depth: 0.10, effects: [{ move: [ 0.008,-0.006,  0.02], duration: 7.4, returns: true }] },
          meeting_glow: { as: 'glowing', at: [0, -0.03], size: BASE_SIZE, depth: 0.02 },
          earth_sphere: { as: 'turning', at: [0, -0.03], size: 0.19, depth: -0.22, effects: [{ move: [0, 0.008, -0.02], duration: 6.6, returns: true }] }
        }
      },
      {
        name: 'source horizon',
        holds: {
          sky:            { as: 'night',     ...base, depth: 1.35 },
          source_aura:    { as: 'glowing',   ...base, depth: 0.16 },
          source_horizon: { as: 'radiating', at: [0, 0.56], size: 0.96, depth: 0.04 },
          wave_atom:      { as: 'rising',    ...base, depth: -0.06 },
          wave_thought:   { as: 'rising',    ...base, depth: -0.08 },
          wave_mountain:  { as: 'rising',    ...base, depth: -0.06 },
          wave_universe:  { as: 'rising',    ...base, depth: -0.08 }
        }
      },
      {
        name: 'ego & subconscious',
        holds: {
          sky:               { as: 'night',    ...base, depth: 1.35 },
          subconscious_aura: { as: 'swirling', ...base, depth: 0.06 },
          ego_ring:          { as: 'holding',  ...base, depth: -0.04 },
          radiant_center:    { as: 'shining',  at: [0, -0.02], size: 0.42, depth: -0.10 }
        }
      },
      {
        name: 'no self',
        holds: {
          sky:            { as: 'night',   ...base, depth: 1.35 },
          open_horizon:   { as: 'open',    ...base, depth: 0.06 },
          radiant_center: { as: 'shining', ...base, depth: -0.08 }
        }
      },
      {
        name: 'idea → forms',
        holds: {
          sky:           { as: 'night',     ...base, depth: 1.35 },
          idea_cloud:    { as: 'radiating', at: [0, -0.22], size: 0.56, depth: 0.02, effects: [{ move: [0, 0.009, 0], duration: 6.4, returns: true }] },
          form_circle:   { as: 'turning',   at: [-0.24, 0.12], size: 0.17, depth: -0.04, effects: [{ move: [0, -0.012, 0.02], duration: 5.8, returns: true }] },
          form_square:   { as: 'turning',   at: [ 0.00, 0.14], size: 0.18, depth: -0.04, effects: [{ move: [0,  0.012,-0.02], duration: 6.4, returns: true }] },
          form_triangle: { as: 'turning',   at: [ 0.24, 0.12], size: 0.20, depth: -0.04, effects: [{ move: [0, -0.010, 0.02], duration: 6.0, returns: true }] },
          idea_thread: {
            as: 'flowing',
            follows: [
              'idea_cloud',
              { of: 'idea_cloud', offset: [-0.18, 0.14, 0] },
              'form_circle',
              { of: 'form_square', offset: [-0.12, 0.09, 0] },
              'form_square',
              { of: 'form_square', offset: [ 0.12, 0.09, 0] },
              'form_triangle',
              { of: 'idea_cloud', offset: [ 0.18, 0.14, 0] }
            ],
            curve: { kind: 'cubic', loops: 0.24, loopSize: 0.036, loopGap: 0.20, seed: 89 },
            depth: -0.08
          }
        }
      },
      {
        name: 'collective star',
        holds: {
          sky:             { as: 'night',    ...base, depth: 1.35 },
          idea_cloud:      { as: 'enriched', at: [0, -0.20], size: 0.72, stretch: [1.35, 1.0, 1], depth: 0.06, effects: [{ move: [0, 0.008, 0], duration: 6.2, returns: true }] },
          form_circle:     { as: 'turning',  at: [-0.085, -0.20], size: 0.058, depth: -0.04 },
          form_square:     { as: 'turning',  at: [ 0.000, -0.20], size: 0.062, depth: -0.04 },
          form_triangle:   { as: 'turning',  at: [ 0.085, -0.20], size: 0.068, depth: -0.04 },
          collective_star: { as: 'shining',  at: [0, 0.11], size: 0.29, depth: -0.10, effects: [{ move: [0, -0.010, -0.02], duration: 5.4, returns: true }] },
          idea_thread: {
            as: 'flowing',
            follows: [
              'idea_cloud',
              { of: 'idea_cloud', offset: [ 0.15, 0.16, 0] },
              'collective_star',
              { of: 'idea_cloud', offset: [-0.15, 0.16, 0] }
            ],
            curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.2, seed: 97 },
            depth: -0.06
          }
        }
      }
    ]
  };

  // Interactive word-cue captions: clicking any cued word jumps directly to that scene!
  const scripts = [
    [
      { text: 'Pure ' },
      { text: 'Yang', scene: 0 },
      { text: ' and pure ' },
      { text: 'Yin', scene: 0 },
      { text: ' turn across space — until they meet and birth a ' },
      { text: 'living Earth', scene: 1 },
      { text: '.' }
    ],
    [
      { text: 'Where ' },
      { text: 'light and shadow', scene: 0 },
      { text: ' overlap, a ' },
      { text: 'living world', scene: 1 },
      { text: ' emerges — or rises as waves off one ' },
      { text: 'source horizon', scene: 2 },
      { text: '.' }
    ],
    [
      { text: 'Atom, thought, mountain, and universe — all rising off the same curved ' },
      { text: 'source', scene: 2 },
      { text: ', before attention contracts into ' },
      { text: 'ego', scene: 3 },
      { text: '.' }
    ],
    [
      { text: 'Inside a swirling golden subconscious aura, a tight ' },
      { text: 'ego boundary', scene: 3 },
      { text: ' holds — until it softens into ' },
      { text: 'no self', scene: 4 },
      { text: '.' }
    ],
    [
      { text: 'With the shell dissolved, only a radiant center and open horizon remain — ready to receive an ' },
      { text: 'idea', scene: 5 },
      { text: ' or step back to ' },
      { text: 'ego', scene: 3 },
      { text: '.' }
    ],
    [
      { text: 'One radiant ' },
      { text: 'idea cloud', scene: 5 },
      { text: ' flows through different instruments as circle, square, and triangle — gathering into a ' },
      { text: 'new star', scene: 6 },
      { text: '.' }
    ],
    [
      { text: 'Every shared expression enriches the field, birthing a radiant ' },
      { text: 'collective star', scene: 6 },
      { text: ' — or returning to ' },
      { text: 'pure Yang & Yin', scene: 0 },
      { text: '.' }
    ]
  ];

  return {
    book,
    scripts,
    paintingNamed: name => {
      if (!paintings[name]) throw new Error('Unknown sketch painting: ' + name);
      return paintings[name];
    }
  };
}
