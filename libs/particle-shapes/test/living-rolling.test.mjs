// The living painting's waves mode (examples/living-painting/interpret.js, `{ waves: true }`):
// rolling motion through leaves, cloak, clouds, meadow and mid trees, while wood, roofs, stone
// and light paths hold still. Synthetic book only. Marks are found by where they sit at t=0
// (book px) and judged by how they change over the loop, not by exact amounts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { interpret } from '../examples/living-painting/interpret.js';

const W = 640, H = 480;
const FIT = 2.4 / W; // page units per book px (default 2.4 x 1.8 frame)
const PX = 2.4 / 960; // one viewer px
const WAVES = { waves: true };
const toPx = (x, y) => [x / FIT + W / 2, y / FIT + H / 2];

// a seeded scatter inside a box: palette index from `colorOf` (else random), optional part index
function scatter(n, [x0, y0, x1, y1], seed, colorOf, partOf) {
  let s = seed >>> 0;
  const rnd = () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296);
  const x = [], y = [], c = [], p = [];
  for (let i = 0; i < n; i++) {
    const px = Math.round(x0 + rnd() * (x1 - x0)), py = Math.round(y0 + rnd() * (y1 - y0)), r = rnd();
    x.push(px); y.push(py); c.push(colorOf ? colorOf(px, py, r) : Math.floor(r * 4));
    if (partOf) p.push(partOf(px, py));
  }
  return { x, y, c, p };
}
const join = (...ss) => ({ x: ss.flatMap(s => s.x), y: ss.flatMap(s => s.y), c: ss.flatMap(s => s.c), p: ss.flatMap(s => s.p) });

const PAL = ['#1a2a40', '#71afd7', '#d9a441', '#f5e6b0'];
// mid: two greens (treetops above y 208), an orange roof, cream stone
const TOWN = ['#2e6b34', '#4a8a3c', '#c8641e', '#c0a882'];
const LAMP = ['#ffd35a', '#f2a12a', '#fff1b0', '#b5620f'];
const ROOF = [470, 240, 560, 275];
const inRoof = (x, y) => x >= ROOF[0] && x <= ROOF[2] && y >= ROOF[1] && y <= ROOF[3];
const townColor = (x, y, r) => (y < 208 ? (r < 0.5 ? 0 : 1) : inRoof(x, y) ? 2 : 3);
// three separate cloud clusters
const BLOBS = [[90, 50, 210, 120], [300, 60, 420, 130], [470, 40, 590, 110]];
const treePart = (x, y) => (y > 220 && x > 200 && x < 300 ? 0 : y > 210 ? 1 : x < 250 ? 2 : 3);
const figPart = (x, y) => (y > 369 ? 0 : y < 278 ? 2 : x < 143 ? 3 : 1);

const LAYERS = [
  ['sky', 'sky_base', 0.9, PAL, s => scatter(1200, [0, 0, 640, 480], s)],
  ['clouds', 'clouds', 0.8, PAL, s => join(...BLOBS.map((b, k) => scatter(110, b, s + 100 * k)))],
  ['town', 'mid', 0.5, TOWN, s => scatter(500, [396, 171, 638, 333], s, townColor)],
  ['lamps', 'light', 0.47, LAMP, s => join(scatter(30, [480, 282, 540, 296], s), scatter(50, [430, 305, 600, 330], s + 100))],
  ['meadow', 'near', 0.36, PAL, s => scatter(600, [0, 290, 640, 480], s)],
  ['tree', 'tree', 0.28, PAL, s => scatter(600, [40, 0, 480, 360], s, null, treePart)],
  ['figure', 'character', 0.14, PAL, s => scatter(600, [85, 246, 202, 435], s, null, figPart)],
];
function book(only) {
  const paintings = {}, entities = {};
  LAYERS.forEach(([id, role, , palette, make], k) => {
    let parts, swing;
    if (role === 'tree') {
      parts = ['trunk', 'crown', 'leaves_0', 'leaves_1'];
      swing = ['leaves_0', 'leaves_1'].map((part, i) => ({ part, about: [-0.13, 0], angle: 0.0055, duration: 1.95, phase: 0.14 + i * 0.03 }));
    }
    if (role === 'character') {
      parts = ['legs', 'torso', 'head', 'cloak'];
      swing = [
        { part: 'torso', about: [-0.2302, 0.2015], angle: 0.0046, duration: 3.5, phase: 0 },
        { part: 'head', about: [-0.2286, 0.0615], angle: 0.0185, duration: 3.5, phase: 0.12 },
        { part: 'cloak', about: [-0.2732, 0.0729], angle: -0.0074, duration: 2.4, phase: 0 },
      ];
    }
    const s = make(17 + k);
    paintings[`${id}_paint`] = { x: s.x, y: s.y, c: s.c, palette, width: W, height: H, ...(parts ? { p: s.p, parts } : {}) };
    entities[id] = { id, forms: { main: { painting: `${id}_paint`, ...(swing ? { swing } : {}) } } };
  });
  return {
    width: W, height: H, paintings, entities,
    layeredManifest: {
      version: 1,
      layers: LAYERS.filter(([id]) => !only || only.includes(id)).map(([id, role, depth]) => ({ id, role, depth, renderMode: 'plane' })),
    },
  };
}

const snap = f => ({
  n: f.n, path: Array.from(f.path.subarray(0, f.n * 6)), long: Array.from(f.long.subarray(0, f.n)),
  ...Object.fromEntries(['r', 'g', 'b', 'size', 'seen', 'here', 'z'].map(k => [k, Array.from(f.now[k].subarray(0, f.n))])),
});
// copies of the frames at each time (frame() reuses its arrays)
const run = (life, times) => times.map(t => {
  const f = life.frame(t), n = f.n;
  return { n, path: f.path.slice(0, n * 6), r: f.now.r.slice(0, n), g: f.now.g.slice(0, n), b: f.now.b.slice(0, n), seen: f.now.seen.slice(0, n) };
});
const at = (f, j, k = 1) => toPx(f.path[(j * 3 + k) * 2], f.path[(j * 3 + k) * 2 + 1]);
const rowsWhere = (f, keep) => { const out = []; for (let j = 0; j < f.n; j++) if (keep(...at(f, j), j)) out.push(j); return out; };
// per row: the farthest any of `places` gets from where it was in the first frame (page units)
const excursion = (frames, rows, places = [1]) => rows.map(j => {
  let m = 0;
  for (const k of places) {
    const o = (j * 3 + k) * 2;
    for (const f of frames) m = Math.max(m, Math.hypot(f.path[o] - frames[0].path[o], f.path[o + 1] - frames[0].path[o + 1]));
  }
  return m;
});
const LOOP = Array.from({ length: 48 }, (_, i) => i * 0.25);
const mean = a => a.reduce((s, v) => s + v, 0) / a.length;
const median = a => [...a].sort((x, y) => x - y)[a.length >> 1];

test('waves is opt-in: default and waves:false are the Breeze, waves:true differs', () => {
  const b = book();
  const breeze = snap(interpret(b).frame(4.7));
  assert.deepEqual(snap(interpret(b, { waves: false }).frame(4.7)), breeze);
  const w = interpret(b, WAVES);
  assert.equal(w.duration, 12);
  assert.notDeepEqual(snap(w.frame(4.7)), breeze);
});

test('waves: valid frames, deterministic, and a seamless 12s loop', () => {
  const b = book(), life = interpret(b, WAVES);
  const f = life.frame(3.3);
  for (let j = 0; j < f.n; j++) {
    for (const k of ['r', 'g', 'b']) assert.ok(f.now[k][j] >= 0 && f.now[k][j] <= 255, k);
    assert.ok(f.now.size[j] > 0 && f.now.seen[j] >= 0 && f.now.seen[j] <= 1 && Number.isFinite(f.long[j]));
    for (let i = j * 6; i < j * 6 + 6; i++) assert.ok(Number.isFinite(f.path[i]));
  }
  assert.deepEqual(snap(interpret(b, WAVES).frame(5.5)), snap(life.frame(5.5)));
  const s0 = snap(life.frame(0));
  assert.deepEqual(snap(life.frame(12)), s0);
  assert.deepEqual(snap(life.frame(24)), s0);
  const end = snap(life.frame(11.999));
  let most = 0;
  for (let j = 0; j < s0.n; j++) {
    if (!(s0.seen[j] > 0 && end.seen[j] > 0)) continue;
    for (let i = j * 6; i < j * 6 + 6; i++) most = Math.max(most, Math.abs(end.path[i] - s0.path[i]));
  }
  assert.ok(most < 0.01, `seam jump ${most}`);
});

test('tree: every leaf moves, the inner ones too; the wood stays fixed', () => {
  const frames = run(interpret(book(['tree']), WAVES), LOOP), f0 = frames[0];
  const leaves = rowsWhere(f0, (x, y) => y < 200);
  // nearest the leaf groups' base (about [-0.13, 0] -> 237, 240): still in the Breeze
  const inner = rowsWhere(f0, (x, y) => y > 160 && y < 200 && Math.hypot(x - 237, y - 240) < 80);
  const wood = rowsWhere(f0, (x, y) => y > 222);
  assert.ok(leaves.length > 100 && inner.length > 5 && wood.length > 50, `${leaves.length} / ${inner.length} / ${wood.length}`);
  const still = ex => ex.filter(e => e < 0.3 * PX).length;
  assert.equal(still(excursion(frames, leaves)), 0, 'leaves that never move');
  assert.equal(still(excursion(frames, inner)), 0, 'inner leaves that never move');
  const woodMost = Math.max(...excursion(frames, wood, [0, 1, 2]));
  assert.ok(woodMost < 0.01 * PX, `wood moved ${woodMost / PX}px`);
});

test('cloak: the outer edge swings well past the Breeze, the collar holds, no seam', () => {
  const b = book(['figure']);
  // the painted cloth only (the flowing paint and any free leaves come after it)
  const cloth = (life, f) => {
    const own = f.n - (life.flow || 0) - (life.leaves || 0);
    return rowsWhere(f, (x, y, j) => j < own && x < 140 && y > 282 && y < 366);
  };
  const measure = life => {
    const frames = run(life, LOOP), rows = cloth(life, frames[0]);
    const pos = rows.map(j => at(frames[0], j)), ex = excursion(frames, rows);
    const d = pos.map(([x, y]) => Math.hypot(x - 143, y - 280)); // from the collar, at the seam
    const cut = [...d].sort((p, q) => p - q)[Math.floor(d.length * 0.75)];
    const collar = ex.filter((_, i) => pos[i][0] > 122 && pos[i][1] < 300);
    return { outer: mean(ex.filter((_, i) => d[i] >= cut)), collar: collar.length ? mean(collar) : NaN, nCollar: collar.length };
  };
  const w = measure(interpret(b, WAVES)), z = measure(interpret(b));
  assert.ok(w.nCollar >= 3, `collar marks ${w.nCollar}`);
  assert.ok(w.outer > 1.5 * z.outer, `outer edge ${w.outer / PX}px vs Breeze ${z.outer / PX}px`);
  assert.ok(w.collar < 0.4 * w.outer, `collar ${w.collar / PX}px vs outer ${w.outer / PX}px`);
  // continuous: the step over the loop point is no bigger than the cloth's ordinary steps
  const life = interpret(b, WAVES), dt = 1 / 60;
  const frames = run(life, Array.from({ length: 721 }, (_, i) => i * dt)), rows = cloth(life, frames[0]);
  const step = (a, c) => { let m = 0; for (const j of rows) for (let i = j * 6; i < j * 6 + 6; i++) m = Math.max(m, Math.abs(c.path[i] - a.path[i])); return m; };
  let most = 0;
  for (let k = 1; k < 720; k++) most = Math.max(most, step(frames[k - 1], frames[k]));
  const seam = step(frames[719], frames[0]);
  assert.ok(most < 3 * PX, `largest step ${most / PX}px per frame`);
  assert.ok(seam <= 1.5 * most + 1e-9, `seam step ${seam / PX}px vs ${most / PX}px`);
});

test('clouds: each cluster gains one shared motion on top of its own swirls', () => {
  const b = book(['clouds']);
  const breeze = interpret(b), waves = interpret(b, WAVES);
  const b0 = run(breeze, [0])[0];
  assert.equal(waves.frame(0).n, b0.n, 'the same cloud marks in both modes');
  const pad = 15;
  for (const [x0, y0, x1, y1] of BLOBS) {
    const rows = rowsWhere(b0, (x, y) => x > x0 - pad && x < x1 + pad && y > y0 - pad && y < y1 + pad);
    assert.ok(rows.length > 40, `cluster marks ${rows.length}`);
    let best = 0, coherence = 0;
    for (const t of [1, 3, 5, 7, 9, 11]) {
      const [fb] = run(breeze, [t]), [fw] = run(waves, [t]);
      let mx = 0, my = 0, a = 0;
      for (const j of rows) {
        const o = (j * 3 + 1) * 2, dx = fw.path[o] - fb.path[o], dy = fw.path[o + 1] - fb.path[o + 1];
        mx += dx; my += dy; a += Math.hypot(dx, dy);
      }
      const m = Math.hypot(mx, my) / rows.length;
      if (m > best) { best = m; coherence = m / (a / rows.length); }
    }
    assert.ok(best > 0.5 * PX, `cluster at ${x0},${y0}: shared shift ${best / PX}px`);
    assert.ok(coherence > 0.6, `cluster at ${x0},${y0}: coherence ${coherence}`);
  }
});

test('meadow: roots stay planted, every blade bends, a light wave runs across the blades', () => {
  const T = Array.from({ length: 360 }, (_, i) => i / 30);
  const frames = run(interpret(book(['meadow']), WAVES), T), f0 = frames[0];
  const rows = Array.from({ length: f0.n }, (_, j) => j);
  assert.ok(rows.length > 300, `blades ${rows.length}`);
  const roots = Math.max(...excursion(frames, rows, [0]));
  assert.ok(roots < 0.01 * PX, `a root moved ${roots / PX}px`);
  const tips = excursion(frames, rows, [2]);
  assert.equal(tips.filter(e => e < 0.2 * PX).length, 0, 'blades that never bend');
  // brightness as seen, per blade and per column of blades (by root x)
  const light = (f, j) => (0.2126 * f.r[j] + 0.7152 * f.g[j] + 0.0722 * f.b[j]) * f.seen[j];
  const flat = rows.filter(j => {
    const tr = frames.map(f => light(f, j));
    return Math.max(...tr) - Math.min(...tr) < 0.02 * mean(tr);
  }).length;
  assert.ok(flat < 0.1 * rows.length, `blades with no light change ${flat} / ${rows.length}`);
  const BINS = 8, bins = Array.from({ length: BINS }, () => []);
  for (const j of rows) bins[Math.min(BINS - 1, Math.max(0, Math.floor((at(f0, j, 0)[0] / W) * BINS)))].push(j);
  const peaks = new Set(bins.filter(b => b.length).map(b => {
    const tr = frames.map(f => mean(b.map(j => light(f, j))));
    return tr.indexOf(Math.max(...tr));
  }));
  assert.ok(peaks.size >= 3, `columns peak at ${[...peaks].map(i => T[i])}s: the light should travel`);
});

test('mid: green treetops above the roof move; orange roof, stone and light paths hold still', () => {
  const frames = run(interpret(book(['town', 'lamps']), WAVES), LOOP), f0 = frames[0];
  const tops = rowsWhere(f0, (x, y) => y < 200 && x > 396 && x < 638);
  const roof = rowsWhere(f0, (x, y) => x > ROOF[0] + 5 && x < ROOF[2] - 5 && y > ROOF[1] + 5 && y < ROOF[3] - 5);
  const held = rowsWhere(f0, (x, y) => y > 215); // roof, stone walls, windows and paths
  assert.ok(tops.length > 30 && roof.length > 10 && held.length > 100, `${tops.length} / ${roof.length} / ${held.length}`);
  const topMove = median(excursion(frames, tops));
  assert.ok(topMove > 0.3 * PX, `treetops move ${topMove / PX}px`);
  const roofMost = Math.max(...excursion(frames, roof, [0, 1, 2]));
  const heldMost = Math.max(...excursion(frames, held, [0, 1, 2]));
  assert.ok(roofMost < 0.02 * PX, `roof moved ${roofMost / PX}px`);
  assert.ok(heldMost < 0.02 * PX, `roof / stone / light moved ${heldMost / PX}px`);
});
