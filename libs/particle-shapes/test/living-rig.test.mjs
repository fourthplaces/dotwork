// The living painting's rigs (examples/living-painting/interpret.js): rooted grass blades, a still
// tree whose leaf groups flex only at their tips, and the depth of the leaf clusters and free
// leaves. Synthetic book only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { interpret } from '../examples/living-painting/interpret.js';

const W = 640, H = 480, FIT = 2.4 / W, PX = 2.4 / 960; // one viewer pixel, in page units
const a = (px, py) => [(px - W / 2) / W, (py - H / 2) / W]; // book px -> swing "about" units

function scatter(n, [x0, y0, x1, y1], seed) {
  let s = seed >>> 0;
  const rnd = () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296);
  const x = [], y = [], c = [];
  for (let i = 0; i < n; i++) {
    x.push(Math.round(x0 + rnd() * (x1 - x0))); y.push(Math.round(y0 + rnd() * (y1 - y0))); c.push(Math.floor(rnd() * 4));
  }
  return { x, y, c };
}
const PAL = ['#1a2a40', '#71afd7', '#d9a441', '#f5e6b0'];
// the tree, as disjoint boxes per part; each leaf group: its base and its outer joint (book px)
const TREE = [
  { part: 'trunk', n: 150, box: [305, 260, 335, 470] },
  { part: 'crown', n: 120, box: [260, 205, 380, 255] },
  { part: 'leaves_0', n: 300, box: [120, 60, 290, 195], base: [290, 200], mid: [210, 135], out: [130, 70] },
  { part: 'leaves_1', n: 300, box: [330, 60, 500, 195], base: [330, 200], mid: [420, 135], out: [490, 70] },
];
const FIGURE_BOX = [520, 300, 600, 460];

function book(only) {
  const paintings = {}, entities = {};
  const tx = [], ty = [], tc = [], tp = [];
  TREE.forEach((g, k) => {
    const s = scatter(g.n, g.box, 31 + k);
    tx.push(...s.x); ty.push(...s.y); tc.push(...s.c); tp.push(...s.x.map(() => k));
  });
  paintings.tree_paint = { x: tx, y: ty, c: tc, p: tp, parts: TREE.map(g => g.part), palette: PAL };
  const swing = TREE.filter(g => g.base).map((g, i) => ({
    part: g.part, about: a(...g.base), angle: 0.005, duration: 2, phase: 0.1 * i,
    joints: [{ about: a(...g.mid), angle: 0.01 }, { about: a(...g.out), angle: 0.01 }],
  }));
  entities.tree = { id: 'tree', forms: { main: { painting: 'tree_paint', swing } } };
  const m = scatter(500, [0, 300, 640, 480], 7);
  paintings.meadow_paint = { ...m, palette: PAL };
  entities.meadow = { id: 'meadow', forms: { main: { painting: 'meadow_paint' } } };
  const f = scatter(150, FIGURE_BOX, 9);
  paintings.figure_paint = { ...f, palette: PAL };
  entities.figure = { id: 'figure', forms: { main: { painting: 'figure_paint' } } };
  const layers = [['meadow', 'near', 0.36], ['tree', 'tree', 0.28], ['figure', 'character', 0.14]]
    .filter(([id]) => only.includes(id))
    .map(([id, role, depth]) => ({ id, role, depth, renderMode: 'plane' }));
  return { width: W, height: H, paintings, entities, layeredManifest: { version: 1, layers } };
}

const P = (f, j, k, q) => f.path[(j * 3 + k) * 2 + q];
const toPx = (x, y) => [x / FIT + W / 2, y / FIT + H / 2];
const inBox = ([x, y], [x0, y0, x1, y1]) => x > x0 - 0.5 && x < x1 + 0.5 && y > y0 - 0.5 && y < y1 + 0.5;
// each tree mark (by its still place at wind 0): its part, and for leaves its projection along
// the group's base -> outer joint axis
function treeMarks(still) {
  const out = [];
  for (let j = 0; j < still.n; j++) {
    const px = toPx(P(still, j, 1, 0), P(still, j, 1, 1));
    const g = TREE.find(q => inBox(px, q.box));
    assert.ok(g, `mark ${j} at ${px} belongs to a part`);
    let proj = 0;
    if (g.base) {
      const ax = g.out[0] - g.base[0], ay = g.out[1] - g.base[1];
      proj = ((px[0] - g.base[0]) * ax + (px[1] - g.base[1]) * ay) / (ax * ax + ay * ay);
    }
    out.push({ j, part: g.part, proj });
  }
  return out;
}
const TIMES = Array.from({ length: 240 }, (_, i) => i * 0.05);

test('grass: roots never move, both bones keep their length, tips bend left; wind 0 is still', () => {
  const b = book(['meadow']);
  const life = interpret(b), still = interpret(b, { wind: 0 });
  const rest = still.frame(0);
  const n = rest.n, R = Array.from(rest.path.subarray(0, n * 6));
  let left = 0;
  for (const t of TIMES) {
    const f = life.frame(t), s = still.frame(t);
    assert.equal(f.n, n);
    for (let j = 0; j < n; j++) {
      assert.equal(P(f, j, 0, 0), R[j * 6], 'root x pinned');
      assert.equal(P(f, j, 0, 1), R[j * 6 + 1], 'root y pinned');
      const b0 = Math.hypot(P(f, j, 1, 0) - P(f, j, 0, 0), P(f, j, 1, 1) - P(f, j, 0, 1));
      const b1 = Math.hypot(P(f, j, 2, 0) - P(f, j, 1, 0), P(f, j, 2, 1) - P(f, j, 1, 1));
      assert.ok(Math.abs(b0 - b1) < 1e-5, `bones ${b0} ${b1}`);
      left = Math.min(left, P(f, j, 2, 0) - R[j * 6 + 4]);
      for (let i = 0; i < 6; i++) assert.equal(s.path[j * 6 + i], R[j * 6 + i], 'wind 0: still');
    }
  }
  assert.ok(left < -2 * PX, `tips bend left ${left / PX}px`);
});

test('tree: trunk, crown and the inside of each leaf group are 100% still', () => {
  const b = book(['tree']);
  const life = interpret(b), rest = interpret(b, { wind: 0 }).frame(0);
  const marks = treeMarks(rest);
  const fixed = marks.filter(m => m.part === 'trunk' || m.part === 'crown' || m.proj < 0.25);
  assert.ok(fixed.filter(m => m.part === 'trunk').length > 50 && fixed.filter(m => m.proj < 0.25 && m.part.startsWith('leaves')).length > 5);
  for (const t of TIMES) {
    const f = life.frame(t);
    for (const { j } of fixed) for (let i = 0; i < 6; i++) assert.equal(f.path[j * 6 + i], rest.path[j * 6 + i], `mark ${j} still at ${t}`);
  }
});

test('tree: outer tips flex left a few px with the gust and come back; wind 0 is still', () => {
  const b = book(['tree']);
  const life = interpret(b), quiet = interpret(b, { wind: 0 }), rest = quiet.frame(0);
  const marks = treeMarks(rest).filter(m => m.part.startsWith('leaves'));
  const tips = marks.filter(m => m.proj > 0.9);
  assert.ok(tips.length >= 4, `tips ${tips.length}`);
  const minDx = new Map(tips.map(m => [m.j, 0]));
  let most = 0;
  for (const t of TIMES) {
    const f = life.frame(t);
    for (const { j } of marks) {
      const dx = P(f, j, 1, 0) - P(rest, j, 1, 0), dy = P(f, j, 1, 1) - P(rest, j, 1, 1);
      most = Math.max(most, Math.hypot(dx, dy));
      if (minDx.has(j)) minDx.set(j, Math.min(minDx.get(j), dx));
    }
  }
  for (const [j, dx] of minDx) assert.ok(dx < -1 * PX, `tip ${j} bends left ${dx / PX}px`);
  const mean = [...minDx.values()].reduce((s, v) => s + v, 0) / minDx.size;
  assert.ok(mean < -2 * PX, `tips bend left ${mean / PX}px on average`);
  assert.ok(most < 6 * PX, `at most ${most / PX}px`);
  // after the gust: back to (about) where they were, only the ~1px rustle left
  const end = life.frame(11.95);
  for (const { j } of tips) assert.ok(Math.abs(P(end, j, 1, 0) - P(rest, j, 1, 0)) < 1.3 * PX);
  // no wind: nothing moves
  const calm = quiet.frame(4.8);
  for (let i = 0; i < rest.n * 6; i++) assert.equal(calm.path[i], rest.path[i]);
});

test('depth: wood at the tree z, leaf clusters within +/- 0.01, free leaves in front of their group but behind the figure', () => {
  const tree = book(['tree']);
  const rest = interpret(tree, { wind: 0 }).frame(0);
  const zOf = {};
  for (const { j, part } of treeMarks(rest)) {
    const z = rest.now.z[j];
    if (part === 'trunk' || part === 'crown') assert.equal(z, Math.fround(0.14), 'wood at the tree z');
    else {
      assert.ok(Math.abs(z - 0.14) <= 0.01 + 1e-6, `${part} z ${z}`);
      if (zOf[part] == null) zOf[part] = z;
      assert.equal(z, zOf[part], `${part}: one z for the whole cluster`);
    }
  }
  const life = interpret(book(['tree', 'figure']));
  const N = life.leaves;
  assert.ok(N >= 1, `leaves ${N}`);
  const groupZ = Object.values(zOf);
  const f = life.frame(6);
  for (let k = 0; k < N; k++) {
    const z = f.now.z[f.n - N + k];
    assert.ok(z > 0.07 + 0.03, `free leaf ${k} z ${z} behind the figure`);
    assert.ok(groupZ.some(g => Math.abs(z - (g - 0.012)) < 1e-6), `free leaf ${k} z ${z} just in front of its group`);
  }
  // the figure itself sits at 0.07
  for (let j = 0; j < f.n - N; j++) {
    if (inBox(toPx(P(f, j, 1, 0), P(f, j, 1, 1)), FIGURE_BOX) && f.now.z[j] < 0.1) assert.equal(f.now.z[j], Math.fround(0.07));
  }
});
