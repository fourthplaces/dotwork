// Drawn currents over the maple's leaves (examples/living-painting/leaf-currents.js), on small
// synthetic frames. The page is 2.4 x 1.8, centred; strokes are normalized 0..1, y down.
import test from 'node:test';
import assert from 'node:assert/strict';
import { leafCurrents } from '../examples/living-painting/leaf-currents.js';
import { cleanStrokes } from '../examples/living-painting/draw.js';

const LEAF = 7, OTHER = 9;
const ASPECT = 4 / 3;

/** a frame of rows at [x, y]: three places a row, each the row's own x, y */
function frameOf(rows) {
  const n = rows.length;
  const path = new Float32Array(n * 6);
  const now = { x: new Float32Array(n), y: new Float32Array(n), seen: new Float32Array(n).fill(1), z: new Float32Array(n) };
  rows.forEach(([x, y], i) => {
    for (let k = 0; k < 3; k++) { path[i * 6 + k * 2] = x; path[i * 6 + k * 2 + 1] = y; }
    now.x[i] = x; now.y[i] = y;
  });
  return { places: 3, path, now, long: new Float32Array(n).fill(1) };
}
/** a plain copy of everything a frame holds (outputs may reuse buffers) */
const snap = (f) => ({
  places: f.places, path: Array.from(f.path), long: Array.from(f.long),
  x: Array.from(f.now.x), y: Array.from(f.now.y), seen: Array.from(f.now.seen), z: Array.from(f.now.z),
});
/** one row of a snapshot */
const rowOf = (s, i) => ({ path: s.path.slice(i * 6, i * 6 + 6), x: s.x[i], y: s.y[i], seen: s.seen[i], z: s.z[i], long: s.long[i] });
const near = (a, b, eps = 1e-6) => Math.abs(a - b) <= eps;

const ARROW = cleanStrokes([{ points: [[0.2, 0.5], [0.8, 0.5]], loop: false }], ASPECT);
/** a circle of world radius 0.5 about the page's centre, as a loop stroke */
const circle = (reverse) => {
  const points = [];
  for (let i = 0; i < 48; i++) {
    const a = (i / 48) * Math.PI * 2;
    points.push([0.5 + (0.5 * Math.cos(a)) / 2.4, 0.5 + (0.5 * Math.sin(a)) / 1.8]);
  }
  if (reverse) points.reverse();
  return cleanStrokes([{ points, loop: true }], ASPECT);
};

// rows: two leaves near the centre, another entity near the centre, a leaf far off the page
const ROWS = [[0, 0], [0.05, 0.02], [0, 0.01], [3, 2]];
const maple = () => ({ n: 4, entity: Int32Array.from([LEAF, LEAF, OTHER, LEAF]) });
const currents = () => leafCurrents(maple(), new Set([LEAF]));

test('an arrow carries leaves near it toward +X; other entities and far rows are untouched', () => {
  const c = currents();
  c.setStrokes(ARROW);
  const frame = frameOf(ROWS), before = snap(frame);
  const out = snap(c.apply(frame, 1));
  assert.ok(out.x[0] > before.x[0], `centre leaf goes +X (${before.x[0]} -> ${out.x[0]})`);
  assert.ok(out.x[1] > before.x[1], `near leaf goes +X (${before.x[1]} -> ${out.x[1]})`);
  assert.deepEqual(rowOf(out, 2), rowOf(before, 2), 'another entity is not carried');
  assert.deepEqual(rowOf(out, 3), rowOf(before, 3), 'a row outside the page is not carried');
});

test('a circle drawn the other way turns the other way', () => {
  const c = currents();
  const frame = frameOf([[0.25, 0], [0, 0], [0, 0.01], [3, 2]]); // row 0: right of centre, well inside the disc
  c.setStrokes(circle(false));
  const one = snap(c.apply(frame, 1)).y[0];
  c.setStrokes(circle(true));
  const other = snap(c.apply(frame, 1)).y[0];
  assert.ok(Math.abs(one) > 1e-6 && Math.abs(other) > 1e-6, `both turn (${one}, ${other})`);
  assert.ok(one * other < 0, `opposite handedness (${one}, ${other})`);
});

test('the input frame is left as it was, seen too; the same time gives the same frame', () => {
  const c = currents();
  c.setStrokes(ARROW);
  const frame = frameOf(ROWS), before = snap(frame);
  const first = snap(c.apply(frame, 1));
  assert.deepEqual(snap(frame), before, 'input unchanged after apply');
  const later = snap(c.apply(frame, 2));
  assert.deepEqual(snap(frame), before, 'input unchanged after a second apply');
  assert.notDeepEqual(later, before);
  assert.deepEqual(snap(c.apply(frame, 1)), first, 'same seconds, same frame');
});

test('no strokes, or strokes cleared: the frame as it is', () => {
  const c = currents();
  const frame = frameOf(ROWS), before = snap(frame);
  assert.deepEqual(snap(c.apply(frame, 1)), before, 'never given strokes');
  c.setStrokes([]);
  assert.deepEqual(snap(c.apply(frame, 1)), before, 'given none');
  c.setStrokes(ARROW);
  assert.notDeepEqual(snap(c.apply(frame, 1)), before);
  c.setStrokes([]);
  assert.deepEqual(snap(c.apply(frame, 1)), before, 'cleared');
});

test('a change with its rows reordered: same phase at the tap, incoming ignored, gone before landing', () => {
  const A = [-0.05, 0], B = [0.1, 0.03], IN = [0, 0];
  const c = leafCurrents({ n: 2, entity: Int32Array.from([LEAF, LEAF]) }, new Set([LEAF]));
  c.setStrokes(ARROW);
  const TAP = 240, LASTS = 100, secondsAt = (tick) => tick / 60;
  const fromRow = Int32Array.from([1, -1, 0]); // change row -> maple row; -1 comes in
  const change = { n: 3, fromRow, made: { tap: TAP, lasts: LASTS, fromRow, wait: [0, 0, 0], takes: [100, 100, 100] } };

  // at the tap: each row that came from the maple is where the maple alone would have it
  const alone = snap(c.apply(frameOf([A, B]), secondsAt(TAP)));
  assert.ok(alone.x[0] > A[0] && alone.x[1] > B[0], 'the maple alone is carried at that time');
  const mixed = frameOf([B, IN, A]), before = snap(mixed);
  const at = snap(c.apply(mixed, secondsAt(TAP), change, TAP));
  assert.ok(near(at.x[0], alone.x[1]) && near(at.y[0], alone.y[1]), `row 0 is maple row 1 (${at.x[0]}, ${at.y[0]} vs ${alone.x[1]}, ${alone.y[1]})`);
  assert.ok(near(at.x[2], alone.x[0]) && near(at.y[2], alone.y[0]), `row 2 is maple row 0 (${at.x[2]}, ${at.y[2]} vs ${alone.x[0]}, ${alone.y[0]})`);
  assert.deepEqual(rowOf(at, 1), rowOf(before, 1), 'the incoming row is not carried');
  assert.deepEqual(snap(mixed), before, 'input unchanged');

  // one tick before every row lands: nothing is carried any more
  const last = TAP + LASTS - 1;
  const end = snap(c.apply(mixed, secondsAt(last), change, last));
  for (let i = 0; i < 3; i++) {
    assert.ok(near(end.x[i], before.x[i]) && near(end.y[i], before.y[i]), `row ${i} is where it was given (${end.x[i]}, ${end.y[i]})`);
  }
});

test('a timed arrow: nothing at or before its start, then its own clock, the same a pass later and on seeking back', () => {
  const START = 5;
  const timed = currents(), plain = currents();
  timed.setStrokes(ARROW.map((s) => ({ ...s, start: START }))); // (cleanStrokes keeps no start)
  plain.setStrokes(ARROW);
  const frame = frameOf(ROWS), before = snap(frame);
  const same = (a, b, what) => {
    for (const key of ['path', 'x', 'y', 'seen']) {
      a[key].forEach((v, i) => assert.ok(near(v, b[key][i]), `${what}: ${key}[${i}] ${v} vs ${b[key][i]}`));
    }
  };
  assert.deepEqual(snap(timed.apply(frame, START)), before, 'at its start');
  assert.deepEqual(snap(timed.apply(frame, START - 2)), before, 'before its start');
  const want = snap(plain.apply(frame, 2));
  assert.notDeepEqual(want, before);
  same(snap(timed.apply(frame, START + 2)), want, '2 s after its start');
  same(snap(timed.apply(frame, START + 2 + 90)), want, 'a full pass later');
  assert.deepEqual(snap(timed.apply(frame, START)), before, 'sought back to its start');
  same(snap(timed.apply(frame, START + 2)), want, 'sought back to 2 s after');
  assert.deepEqual(snap(frame), before, 'input unchanged');
});
