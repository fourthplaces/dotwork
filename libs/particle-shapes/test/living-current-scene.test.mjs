// The living painting's currents mode (examples/living-painting/interpret.js `{ currents: true }`,
// currents.js + gestures.js) and the viewer's drawn-stroke helpers (draw.js, DOM-free parts).
// Integration smoke on a synthetic book: opt-in only, row layout, unwrapped 60 s clock, strokes.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { interpret } from '../examples/living-painting/interpret.js';
import { strokeLoop, simplifyStroke, cleanStrokes, MAX_STROKES, MAX_POINTS } from '../examples/living-painting/draw.js';

const W = 640, H = 480;
function scatter(n, [x0, y0, x1, y1], seed, partOf) {
  let s = seed >>> 0;
  const rnd = () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296);
  const x = [], y = [], c = [], p = [];
  for (let i = 0; i < n; i++) {
    const px = Math.round(x0 + rnd() * (x1 - x0)), py = Math.round(y0 + rnd() * (y1 - y0));
    x.push(px); y.push(py); c.push(Math.floor(rnd() * 4));
    if (partOf) p.push(partOf(px, py));
  }
  return { x, y, c, p };
}
const PAL = ['#1a2a40', '#71afd7', '#d9a441', '#f5e6b0'];
const LAYERS = [
  ['sky', 'sky_base', 0.9, () => scatter(500, [0, 0, 640, 300], 3)],
  ['clouds', 'clouds', 0.8, () => scatter(150, [300, 40, 460, 120], 5)],
  ['meadow', 'near', 0.36, () => scatter(300, [0, 290, 640, 480], 7)],
  ['tree', 'tree', 0.28, () => scatter(300, [40, 0, 480, 360], 9, (x, y) => (y > 220 && x > 200 && x < 300 ? 0 : y > 210 ? 1 : x < 250 ? 2 : 3))],
  ['figure', 'character', 0.14, () => scatter(400, [85, 246, 202, 435], 11, (x, y) => (y > 369 ? 0 : y < 278 ? 2 : x < 143 ? 3 : 1))],
];
const BOOK = (() => {
  const paintings = {}, entities = {};
  for (const [id, role, , make] of LAYERS) {
    let parts, swing;
    if (role === 'tree') {
      parts = ['trunk', 'crown', 'leaves_0', 'leaves_1'];
      swing = ['leaves_0', 'leaves_1'].map((part) => ({ part, about: [-0.13, 0], angle: 0.005, duration: 2 }));
    }
    if (role === 'character') {
      parts = ['legs', 'torso', 'head', 'cloak'];
      swing = [
        { part: 'torso', about: [-0.2302, 0.2015], duration: 3.5 },
        { part: 'head', about: [-0.2286, 0.0615], duration: 3.5 },
        { part: 'cloak', about: [-0.2732, 0.0729], duration: 2.4 },
      ];
    }
    const s = make();
    paintings[`${id}_paint`] = { x: s.x, y: s.y, c: s.c, palette: PAL, ...(parts ? { p: s.p, parts } : {}) };
    entities[id] = { id, forms: { main: { painting: `${id}_paint`, ...(swing ? { swing } : {}) } } };
  }
  return {
    width: W, height: H, paintings, entities,
    layeredManifest: { version: 1, layers: LAYERS.map(([id, role, depth]) => ({ id, role, depth, renderMode: 'plane' })) },
  };
})();

const snap = (f) => ({ n: f.n, path: Array.from(f.path.subarray(0, f.n * 6)), seen: Array.from(f.now.seen.subarray(0, f.n)) });
const finite = (f) => snap(f).path.every(Number.isFinite);
const STROKES = [
  { points: [[0.1, 0.2], [0.3, 0.22], [0.5, 0.25], [0.7, 0.2]], loop: false },
  { points: Array.from({ length: 24 }, (_, i) => [0.6 + 0.1 * Math.cos((i / 23) * 2 * Math.PI), 0.3 + 0.1 * Math.sin((i / 23) * 2 * Math.PI)]), loop: true },
];

test('currents are opt-in: default and currents:false match exactly (strokes ignored)', () => {
  const a = interpret(BOOK), b = interpret(BOOK, { currents: false, strokes: STROKES });
  assert.equal(a.duration, 12);
  assert.equal(b.duration, 12);
  for (const t of [0, 2.5, 7.1, 11.9]) assert.deepEqual(snap(b.frame(t)), snap(a.frame(t)));
});

test('currents:true runs 60 s, drops only the flick rows, and stays finite and deterministic', () => {
  const rest = interpret(BOOK), cur = interpret(BOOK, { currents: true });
  assert.equal(cur.duration, 60);
  assert.equal(cur.flow, 0);
  assert.equal(cur.leaves, rest.leaves);
  const n = cur.frame(0).n;
  assert.equal(n, rest.frame(0).n - rest.flow);
  for (const t of [0, 1.7, 13.2, 37.5, 59.9]) {
    const f = snap(cur.frame(t));
    assert.equal(f.n, n);
    assert.ok(f.path.every(Number.isFinite), `finite at ${t}`);
    assert.deepEqual(snap(cur.frame(t)), f, `deterministic at ${t}`);
  }
  // the currents run on the unwrapped clock: 12 s apart is not the same picture
  const differs = [3, 6, 20].some((t) => JSON.stringify(snap(cur.frame(t)).path) !== JSON.stringify(snap(cur.frame(t + 12)).path));
  assert.ok(differs, 'currents are not on the 12 s loop');
});

test('drawn strokes change the currents scene, and nothing else about it', () => {
  const plain = interpret(BOOK, { currents: true }), drawn = interpret(BOOK, { currents: true, strokes: STROKES });
  assert.equal(drawn.duration, 60);
  assert.equal(drawn.frame(0).n, plain.frame(0).n);
  const ts = [1, 4, 9, 25];
  for (const t of ts) assert.ok(finite(drawn.frame(t)), `finite at ${t}`);
  const moved = ts.some((t) => JSON.stringify(snap(drawn.frame(t)).path) !== JSON.stringify(snap(plain.frame(t)).path));
  assert.ok(moved, 'strokes move marks');
  // an empty stroke list is the plain currents scene
  const empty = interpret(BOOK, { currents: true, strokes: [] });
  for (const t of ts) assert.deepEqual(snap(empty.frame(t)), snap(plain.frame(t)));
});

test('draw.js: loops detected either way round; lines, hooks and dots are not loops', () => {
  const ring = (dir, close = 1) => Array.from({ length: 40 }, (_, i) => {
    const a = dir * (i / 39) * 2 * Math.PI * close;
    return [0.5 + 0.12 * Math.cos(a), 0.5 + 0.16 * Math.sin(a)];
  });
  assert.equal(strokeLoop(ring(1), 4 / 3), true);
  assert.equal(strokeLoop(ring(-1), 4 / 3), true);
  assert.equal(strokeLoop(ring(1, 0.95), 4 / 3), true, 'a slightly open circle still swirls');
  assert.equal(strokeLoop(ring(1, 0.5), 4 / 3), false, 'a half circle is a current');
  const line = Array.from({ length: 30 }, (_, i) => [0.1 + i * 0.02, 0.4]);
  assert.equal(strokeLoop(line), false);
  assert.equal(strokeLoop([...line, ...line.slice().reverse()]), false, 'back and forth encloses nothing');
  const dot = Array.from({ length: 30 }, (_, i) => [0.5 + 0.005 * Math.cos(i), 0.5 + 0.005 * Math.sin(i)]);
  assert.equal(strokeLoop(dot), false);
});

test('draw.js: strokes bounded to 8 x 96 points, clamped, endpoints kept', () => {
  const long = Array.from({ length: 500 }, (_, i) => [i / 499 * 1.2 - 0.1, 0.5 + 0.3 * Math.sin(i / 40)]);
  const s = simplifyStroke(long);
  assert.ok(s.length <= MAX_POINTS && s.length >= 2);
  assert.ok(s.every(([x, y]) => x >= 0 && x <= 1 && y >= 0 && y <= 1));
  assert.deepEqual(s[0], [0, long[0][1]]);
  assert.deepEqual(s[s.length - 1], [1, long[499][1]]);
  const many = Array.from({ length: 12 }, (_, k) => ({ points: [[0, k / 12], [1, k / 12]] }));
  const clean = cleanStrokes([...many, null, { points: [[NaN, 1]] }, { points: [[0.5, 0.5]] }]);
  assert.equal(clean.length, MAX_STROKES);
  assert.deepEqual(clean[0].points, [[0, 4 / 12], [1, 4 / 12]], 'the latest strokes are kept');
  assert.ok(clean.every((c) => c.loop === false));
  assert.equal(cleanStrokes([{ points: [[0, 0], [1, 1]], loop: true }])[0].loop, true, 'an explicit loop is kept');
});
