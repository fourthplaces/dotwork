// ============================================================================
// hillside-gestures.js — "Hillside Gestures", an original brushwork study.
//
// An abstract, sparse moving painting after the peeled hillside: ink, woodcut
// and gouache energy on warm ivory paper. Nothing is sampled from pixels; every
// mark comes from a gestural skeleton (a few control points) laid down as one
// pressured, tapering, sometimes broken brushstroke, or as clustered almond
// leaf dabs. Each semantic layer is one entity that owns its marks and its
// motion: wind blows to the LEFT through cape, branches and flowers, while the
// feet, the trunk and the hills stay planted.
// ============================================================================

const W = 960;
const H = 720;
const PI = Math.PI;

const PALETTE = [
  '#fbf2dc', // 0 warm ivory paper
  '#f1e2c2', // 1 paper shade
  '#25314a', // 2 ink indigo
  '#1e4c50', // 3 deep teal
  '#3f7b72', // 4 teal
  '#7f8b4c', // 5 olive
  '#a9b99d', // 6 cool sage
  '#d8a83c', // 7 mustard
  '#e07a5c', // 8 warm coral
  '#bdd2de', // 9 powder blue
  '#e6b864', // 10 soft ocher sun
  '#cf5236', // 11 vermilion
  '#5d6a72'  // 12 slate
];

function makeRng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
let rnd = makeRng(1931);
const rr = (a, b) => a + (b - a) * rnd();
const pick = arr => arr[Math.floor(rnd() * arr.length)];
const lerp = (a, b, t) => a + (b - a) * t;
const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
function hash1(i) {
  let n = Math.imul(i | 0, 374761393) ^ 0x5bd1e995;
  n = Math.imul(n ^ (n >>> 13), 1274126177);
  return ((n ^ (n >>> 16)) >>> 0) / 4294967296;
}
function noise1(x) {
  const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f);
  return lerp(hash1(i), hash1(i + 1), u);
}
const about = (x, y) => [+((x - 480) / 960).toFixed(4), +((y - 360) / 960).toFixed(4)];
const deg = rad => Math.round((((rad * 180) / PI) % 180 + 180) % 180) % 180;

// ---------------------------------------------------------------------------
// Painting + marks
// ---------------------------------------------------------------------------
function painting(picture, parts = [], painted = 0.3) {
  return { picture, width: W, height: H, painted, palette: PALETTE, parts,
    x: [], y: [], c: [], a: [], w: [], rl: [], s: [], o: [], p: [] };
}
function dab(P, x, y, c, ang, s, o = 1, part = null) {
  if (x < -80 || x > W + 80 || y < -80 || y > H + 80) return;
  P.x.push(Math.round(x)); P.y.push(Math.round(y));
  P.c.push(c); P.a.push(deg(ang)); P.w.push(18); P.rl.push(16);
  P.s.push(+clamp(s, 0.2, 10).toFixed(2)); P.o.push(+clamp(o, 0.04, 1).toFixed(2));
  P.p.push(part == null ? 0 : Math.max(0, P.parts.indexOf(part)));
}

// Catmull-Rom through a gestural skeleton -> dense polyline.
function curve(ctrl, per = 14) {
  const pts = [];
  for (let i = 0; i < ctrl.length - 1; i++) {
    const p0 = ctrl[Math.max(0, i - 1)], p1 = ctrl[i], p2 = ctrl[i + 1], p3 = ctrl[Math.min(ctrl.length - 1, i + 2)];
    for (let k = 0; k < per; k++) {
      const t = k / per, t2 = t * t, t3 = t2 * t;
      const f = (a, b, c, d) => 0.5 * (2 * b + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3);
      pts.push([f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1])]);
    }
  }
  pts.push(ctrl[ctrl.length - 1].slice());
  return pts;
}

// One continuous brushstroke along a skeleton: pressure = linear taper + belly,
// overlapping capsules spaced <= 0.75 radius, optional wobble, breaks, dry drag.
function stroke(P, ctrl, o) {
  const { c, s0 = 1, s1 = 0.3, bulge = 0, op = 0.9, part = null, wob = 0, breaks = 0, dry = 0, seed = 7, tint = null } = o;
  const pts = curve(ctrl);
  const cum = [0];
  for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  const L = cum[cum.length - 1];
  let d = 0, j = 1;
  while (d <= L) {
    while (j < cum.length - 1 && cum[j] < d) j++;
    const seg = cum[j] - cum[j - 1] || 1, u = clamp((d - cum[j - 1]) / seg, 0, 1);
    const ax = pts[j - 1][0], ay = pts[j - 1][1], bx = pts[j][0], by = pts[j][1];
    const ang = Math.atan2(by - ay, bx - ax), t = d / L;
    const press = 0.8 + 0.4 * noise1(seed * 13.1 + d / 45);
    const s = Math.max(0.22, (lerp(s0, s1, t) + bulge * Math.pow(Math.sin(PI * t), 0.8)) * press);
    const n = wob * (noise1(seed * 7.7 + d / 70) - 0.5) * 2;
    const x = lerp(ax, bx, u) - Math.sin(ang) * n, y = lerp(ay, by, u) + Math.cos(ang) * n;
    const gap = breaks > 0 && noise1(seed * 3.3 + d / 38) < breaks && t > 0.06 && t < 0.94;
    if (!gap) {
      const oo = op * (dry > 0 && rnd() < dry ? rr(0.35, 0.7) : 1);
      dab(P, x, y, tint && rnd() < 0.3 ? tint : c, ang + rr(-0.05, 0.05), s, oo, part);
    }
    d += Math.max(1.2, 0.75 * 4 * s);
  }
}

// Loose bundle of almond leaf dabs: light above, deep below, air between.
function bundle(P, cx, cy, rx, ry, n, part, lean = -0.35) {
  const subs = 3 + Math.floor(rnd() * 3);
  for (let k = 0; k < subs; k++) {
    const sx = cx + rr(-rx, rx) * 0.75, sy = cy + rr(-ry, ry) * 0.7, srx = rx * rr(0.3, 0.5), sry = ry * rr(0.35, 0.55);
    for (let i = 0; i < n / subs; i++) {
      const r = Math.sqrt(rnd()), th = rr(0, 2 * PI);
      const x = sx + Math.cos(th) * r * srx, y = sy + Math.sin(th) * r * sry;
      const v = (y - (cy - ry)) / (2 * ry);
      const c = v < 0.3 ? pick([6, 7, 6, 5]) : v < 0.65 ? pick([4, 5, 4]) : pick([3, 3, 2]);
      dab(P, x, y, c, lean + rr(-0.6, 0.6), rr(0.9, 1.7) * (v > 0.65 ? 1.1 : 0.9), rr(0.75, 0.97), part);
    }
  }
  for (let i = 0; i < 3; i++) dab(P, cx - rx - rr(10, 45), cy + rr(-ry, ry), pick([5, 6, 4]), lean + rr(-0.4, 0.4), rr(0.6, 1), 0.7, part);
}

// ---------------------------------------------------------------------------
// Layers
// ---------------------------------------------------------------------------
function paintPaper() {
  const P = painting('Warm ivory paper ground laid in broad horizontal washes.', ['ground'], 1);
  for (let row = 0, y = -16; y < H + 30; y += 24, row++) {
    for (let x = -60 + (row % 2) * 48; x < W + 70; x += 92) dab(P, x + rr(-8, 8), y + rr(-4, 4), 0, rr(-0.03, 0.03), rr(8, 10), 1);
  }
  for (let i = 0; i < 46; i++) dab(P, rr(0, W), rr(0, H), 1, rr(-0.05, 0.05), rr(8, 10), rr(0.18, 0.32));
  return P;
}

function paintSky() {
  const P = painting('Soft ocher sun and wispy dragged powder-blue sky.', ['sun', 'clouds'], 0.12);
  const sun = [742, 132];
  const R = 34;
  for (let k = 0; k < 9; k++) {
    const dy = -R + ((k + 0.5) * 2 * R) / 9, hw = Math.max(3, Math.sqrt(R * R - dy * dy) - 4);
    stroke(P, [[sun[0] - hw, sun[1] + dy], [sun[0], sun[1] + dy], [sun[0] + hw, sun[1] + dy]],
      { c: 10, s0: 2.2, s1: 2.2, op: 0.66, part: 'sun', seed: 40 + k });
  }
  const wisps = [[[40, 70], [180, 58], [330, 76]], [[470, 40], [600, 30], [700, 46]], [[560, 205], [700, 196], [860, 210], [950, 200]], [[20, 180], [110, 168], [170, 182]], [[820, 60], [900, 52], [990, 64]]];
  wisps.forEach((w, i) => stroke(P, w, { c: 9, s0: 0.8, s1: 0.4, bulge: 3.2, op: 0.42, part: 'clouds', breaks: 0.3, dry: 0.5, wob: 4, seed: 60 + i }));
  return P;
}

const FAR = [[-30, 372], [130, 338], [310, 386], [520, 350], [710, 392], [990, 336]];
const MID = [[-30, 474], [230, 436], [520, 460], [800, 446], [990, 428]];
const NEAR = [[-30, 612], [300, 548], [620, 582], [990, 540]];
const shift = (pts, dx, dy) => pts.map(([x, y]) => [x + dx, y + dy]);

function paintHills() {
  const P = painting('Three calm ridges as long overlapping tapering bands with ivory between.', ['ridges'], 0.28);
  stroke(P, FAR, { c: 6, s0: 0.5, s1: 0.4, bulge: 3.4, op: 0.55, breaks: 0.18, dry: 0.4, wob: 3, seed: 1 });
  stroke(P, shift(FAR, 20, -4), { c: 4, s0: 0.3, s1: 0.25, bulge: 0.7, op: 0.8, breaks: 0.35, seed: 2 });
  stroke(P, MID, { c: 5, s0: 0.6, s1: 0.5, bulge: 5.2, op: 0.82, breaks: 0.12, dry: 0.3, wob: 5, seed: 3 });
  stroke(P, shift(MID, -30, 34), { c: 6, s0: 0.4, s1: 0.3, bulge: 2.6, op: 0.6, breaks: 0.3, dry: 0.5, seed: 4 });
  stroke(P, shift(MID, 10, -8), { c: 3, s0: 0.35, s1: 0.25, bulge: 0.8, op: 0.85, breaks: 0.4, seed: 5 });
  stroke(P, NEAR, { c: 7, s0: 0.6, s1: 0.5, bulge: 5.6, op: 0.78, breaks: 0.1, dry: 0.35, wob: 6, seed: 6 });
  stroke(P, shift(NEAR, 40, 40), { c: 6, s0: 0.4, s1: 0.4, bulge: 3.0, op: 0.55, breaks: 0.35, dry: 0.4, seed: 7 });
  stroke(P, shift(NEAR, -20, -10), { c: 2, s0: 0.3, s1: 0.22, bulge: 0.6, op: 0.85, breaks: 0.45, seed: 8 });
  stroke(P, [[-30, 690], [260, 668], [560, 690], [990, 664]], { c: 5, s0: 0.5, s1: 0.4, bulge: 4.2, op: 0.7, breaks: 0.2, dry: 0.4, seed: 9 });
  return P;
}

function paintCottage() {
  const P = painting('A tiny cottage: slate roof angle, plain wall, one warm lit square.', ['house'], 0.02);
  for (let k = 0; k < 6; k++) stroke(P, [[766 + k * 13, 416], [781 + k * 13, 398], [794 + k * 13, 382]], { c: 12, s0: 1.4, s1: 1.1, op: 0.92, seed: 90 + k });
  stroke(P, [[792, 381], [848, 384], [858, 404]], { c: 2, s0: 0.45, s1: 0.3, op: 0.9, seed: 97 });
  for (let k = 0; k < 3; k++) stroke(P, [[772, 422 + k * 8], [840, 420 + k * 8]], { c: 6, s0: 1.3, s1: 1.1, op: 0.7, seed: 98 + k });
  stroke(P, [[768, 444], [806, 446], [850, 442]], { c: 2, s0: 0.35, s1: 0.3, op: 0.85, breaks: 0.3, seed: 101 });
  for (let i = 0; i < 2; i++) for (let j = 0; j < 2; j++) dab(P, 816 + i * 6, 426 + j * 6, i + j ? 7 : 8, 0, 0.9, 0.95);
  stroke(P, [[836, 392], [836, 376]], { c: 2, s0: 0.6, s1: 0.5, op: 0.9, seed: 102 });
  return P;
}

const ROOT = [335, 535];
const FORK = [384, 344];
const BRANCHES = {
  westLow:  [FORK, [332, 336], [268, 338], [222, 300], [146, 290], [74, 252]],
  westHigh: [FORK, [358, 284], [334, 226], [262, 196], [206, 132], [112, 98]],
  eastHigh: [FORK, [406, 282], [446, 238], [432, 174], [476, 126]],
  eastLow:  [FORK, [440, 334], [508, 326], [552, 282], [638, 266]]
};
function paintOak() {
  const P = painting('Dark teal oak: planted trunk curling up-right to a fork, four tapering limbs, loose leaf bundles.',
    ['trunk', 'westLow', 'westHigh', 'eastHigh', 'eastLow'], 0.22);
  const trunk = [ROOT, [338, 486], [350, 430], [370, 384], FORK];
  stroke(P, trunk, { c: 3, s0: 5.2, s1: 3.2, op: 0.96, part: 'trunk', wob: 1.5, seed: 11 });
  stroke(P, shift(trunk, 6, 2), { c: 2, s0: 1.2, s1: 0.6, op: 0.85, part: 'trunk', breaks: 0.4, seed: 12 });
  stroke(P, shift(trunk, -7, 0), { c: 4, s0: 0.7, s1: 0.4, op: 0.8, part: 'trunk', breaks: 0.45, seed: 13 });
  [[[335, 528], [300, 538], [262, 548]], [[340, 530], [372, 540], [410, 546]], [[333, 530], [318, 548], [296, 562]], [[338, 532], [352, 550], [376, 560]]]
    .forEach((r, i) => stroke(P, r, { c: 3, s0: 2.4, s1: 0.3, op: 0.92, part: 'trunk', seed: 20 + i }));
  Object.entries(BRANCHES).forEach(([name, ctrl], bi) => {
    stroke(P, ctrl, { c: 3, s0: 3.0, s1: 0.3, op: 0.95, part: name, wob: 2, seed: 30 + bi });
    stroke(P, shift(ctrl, 0, -3), { c: 4, s0: 0.6, s1: 0.2, op: 0.7, part: name, breaks: 0.45, seed: 35 + bi });
    const pts = curve(ctrl), at = t => pts[Math.floor(t * (pts.length - 1))];
    [0.5, 0.78].forEach((t, k) => {
      const [x, y] = at(t), up = name.startsWith('west') ? -1 : 1, dy = k ? -1 : 1;
      const end = [x + up * rr(30, 60) - 22, y + dy * rr(-38, -18)];
      stroke(P, [[x, y], [(x + end[0]) / 2, (y + end[1]) / 2 - 6], end], { c: 3, s0: 1.1, s1: 0.22, op: 0.9, part: name, seed: 40 + bi * 3 + k });
      bundle(P, end[0], end[1] - 6, rr(26, 36), rr(16, 22), 26, name);
    });
    const tip = ctrl[ctrl.length - 1];
    bundle(P, tip[0], tip[1] - 8, rr(44, 56), rr(26, 32), 60, name);
  });
  return P;
}

const HEAD = [228, 396];
const SHOULDER = [234, 420];
function paintTraveler() {
  const P = painting('Tiny traveler facing right, dark head and loose legs, ochre-vermilion cape flung left by the wind.',
    ['body', 'cape', 'hem'], 0.06);
  dab(P, HEAD[0], HEAD[1], 2, 0.3, 2.6, 1, 'body');
  dab(P, HEAD[0] + 3, HEAD[1] + 2, 2, 1.2, 1.8, 0.95, 'body');
  stroke(P, [[230, 406], SHOULDER, [236, 470], [238, 516]], { c: 2, s0: 1.6, s1: 2.0, bulge: 0.6, op: 0.96, part: 'body', seed: 71 });
  stroke(P, [[238, 512], [232, 568], [218, 634]], { c: 2, s0: 1.5, s1: 0.7, op: 0.95, part: 'body', seed: 72 });
  stroke(P, [[242, 514], [252, 576], [258, 632]], { c: 2, s0: 1.3, s1: 0.6, op: 0.9, part: 'body', breaks: 0.25, seed: 73 });
  dab(P, 222, 636, 2, 0, 0.8, 0.95, 'body');
  dab(P, 262, 635, 2, 0, 0.7, 0.95, 'body');
  const tips = [[65, 510], [96, 462], [118, 548], [150, 494], [182, 528]];
  tips.forEach(([tx, ty], i) => {
    const mid = [lerp(SHOULDER[0], tx, 0.5), lerp(SHOULDER[1], ty, 0.5) - 22 + i * 4];
    stroke(P, [SHOULDER, mid, [tx, ty]], { c: [7, 11, 7, 8, 11][i], s0: 1.0, s1: 0.35, bulge: [4.2, 3.0, 3.6, 3.2, 2.6][i],
      op: 0.86, dry: 0.25, part: 'cape', seed: 80 + i });
  });
  [[[226, 424], [170, 440], [110, 470], [70, 506]], [[230, 430], [184, 470], [128, 500]], [[232, 436], [196, 480], [150, 520], [116, 546]]]
    .forEach((f, i) => stroke(P, f, { c: i === 1 ? 2 : 11, s0: 0.7, s1: 0.22, op: 0.9, breaks: 0.25, part: 'cape', seed: 90 + i }));
  for (let i = P.x.length - 1; i >= 0; i--) if (P.p[i] === 1 && P.x[i] < 150) P.p[i] = 2;
  return P;
}

const FLOWER_BASES = { west: [138, 700], east: [500, 690] };
function paintFlowers() {
  const P = painting('A handful of wildflower lines slanting left with scattered red tips.', ['west', 'east'], 0.04);
  Object.entries(FLOWER_BASES).forEach(([part, [bx, by]], gi) => {
    for (let i = 0; i < 7; i++) {
      const x0 = bx + rr(-40, 40), y0 = by + rr(-8, 10), h = rr(70, 130), lean = rr(28, 62);
      const tip = [x0 - lean, y0 - h];
      stroke(P, [[x0, y0], [x0 - lean * 0.3, y0 - h * 0.55], tip], { c: pick([5, 4, 3, 2]), s0: 0.6, s1: 0.22, op: 0.85, part, seed: 120 + gi * 10 + i });
      if (rnd() < 0.75) {
        const c = rnd() < 0.7 ? 11 : pick([8, 7]);
        dab(P, tip[0], tip[1], c, -0.6 + rr(-0.5, 0.5), rr(0.9, 1.3), 0.95, part);
        if (rnd() < 0.5) dab(P, tip[0] + rr(-6, 6), tip[1] + rr(-5, 5), c, rr(0, PI), rr(0.5, 0.8), 0.85, part);
      }
    }
  });
  return P;
}

const BIRDS = [[836, 236], [878, 214], [806, 202]];
function paintBirds() {
  const P = painting('Three small distant birds as paired arcs.', ['b0', 'b1', 'b2'], 0.005);
  BIRDS.forEach(([x, y], i) => {
    const sz = [1, 0.8, 0.7][i];
    stroke(P, [[x - 14 * sz, y - 2 * sz], [x - 7 * sz, y - 6 * sz], [x, y]], { c: 2, s0: 0.25, s1: 0.4, op: 0.85, part: 'b' + i, seed: 150 + i });
    stroke(P, [[x, y], [x + 7 * sz, y - 6 * sz], [x + 14 * sz, y - 3 * sz]], { c: 2, s0: 0.4, s1: 0.25, op: 0.85, part: 'b' + i, seed: 160 + i });
  });
  return P;
}

// ---------------------------------------------------------------------------
// Book
// ---------------------------------------------------------------------------
export function createHillsideGestures() {
  rnd = makeRng(1931);
  const paintings = {
    'hillside.paper': paintPaper(),
    'hillside.sky': paintSky(),
    'hillside.hills': paintHills(),
    'hillside.cottage': paintCottage(),
    'hillside.oak': paintOak(),
    'hillside.flowers': paintFlowers(),
    'hillside.traveler': paintTraveler(),
    'hillside.birds': paintBirds()
  };
  const sw = (part, [x, y], angle, duration, phase = 0) => ({ part, about: about(x, y), angle, duration, phase });
  const layers = [
    ['paper', 'Paper', 'hillside.paper', []],
    ['sky', 'Sky & Sun', 'hillside.sky', [sw('clouds', [480, 1400], 0.006, 24)]],
    ['hills', 'Ridges', 'hillside.hills', []],
    ['cottage', 'Cottage', 'hillside.cottage', []],
    ['oak', 'Oak', 'hillside.oak', [
      sw('westLow', FORK, 0.035, 6.2, 0), sw('westHigh', FORK, 0.04, 5.4, 0.2),
      sw('eastHigh', FORK, 0.032, 5.8, 0.45), sw('eastLow', FORK, 0.028, 6.6, 0.7)]],
    ['flowers', 'Wildflowers', 'hillside.flowers', [
      sw('west', FLOWER_BASES.west, 0.09, 2.8, 0), sw('east', FLOWER_BASES.east, 0.08, 3.1, 0.35)]],
    ['traveler', 'Traveler', 'hillside.traveler', [sw('cape', SHOULDER, 0.07, 2.4, 0), sw('hem', SHOULDER, 0.11, 2.4, 0.12)]],
    ['birds', 'Birds', 'hillside.birds', BIRDS.map((b, i) => sw('b' + i, b, 0.22, 0.9 + i * 0.15, i * 0.3))]
  ];
  const entities = {};
  const holds = {};
  layers.forEach(([id, label, key, swing], order) => {
    entities[id] = { id, label, brush: 0.55, forms: { main: { painting: key, swing } } };
    holds[id] = { as: 'main', at: [0, 0], size: 1, depth: 0, order };
  });
  const book = {
    name: 'hillside-gestures',
    title: 'Hillside Gestures',
    look: { bg: '#fbf2dc', preset: 'gouache studio' },
    palette: PALETTE,
    paintings,
    entities,
    scenes: [{ name: 'breeze', holds }]
  };
  return {
    book,
    paintingNamed: name => {
      if (!paintings[name]) throw new Error('Unknown hillside painting: ' + name);
      return paintings[name];
    }
  };
}
