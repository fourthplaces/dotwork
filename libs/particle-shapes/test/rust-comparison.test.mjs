import test from 'node:test';
import assert from 'node:assert/strict';
import { plainKey } from '../src/chance.js';
import { createStrokeFinish } from '../src/index.js';
import { poseRows, bookFor } from '../examples/rust-comparison/adapter.js';

// rows as { path: [x, y, ...], size, here, seen, z, rgb, long }
function frameOf(rows, { keys } = {}) {
  const column = read => Float32Array.from(rows, read);
  return {
    n: rows.length,
    places: rows.length ? rows[0].path.length / 2 : 3,
    path: Float32Array.from(rows.flatMap(row => row.path)),
    long: column(row => row.long ?? 0),
    ...(keys && { keys: Float32Array.from(keys) }),
    now: {
      size: column(row => row.size ?? 1),
      here: column(row => row.here ?? 1),
      seen: column(row => row.seen ?? 1),
      z: column(row => row.z ?? 0),
      r: column(row => row.rgb?.[0] ?? 0),
      g: column(row => row.rgb?.[1] ?? 0),
      b: column(row => row.rgb?.[2] ?? 0)
    }
  };
}

const near = (actual, expected) =>
  assert.ok(Math.abs(actual - expected) < 1e-3, actual + ' is not near ' + expected);

// (the middle places are far off: only the first and last are to be read)
const ROWS = [
  { path: [-0.5, 0.25, 9, 9, 0.5, -0.25], size: 2, seen: 2, z: 0.25, rgb: [255, 128, 0], long: 1 },
  { path: [0, 0, 9, 9, 0, 0.5], size: 0.5, here: 0.5, seen: 0.5, z: -0.5, rgb: [16, 16, 16] },
  // (half of the way from the roundest dab to the longest, for its radius)
  { path: [0, 0, 9, 9, 0.25, 0], size: 2, rgb: [255, 128, 0], long: (2 * 3.08 * 0.805) / 400 }
];

test('a row is the ends of the stroke and what it is now', () => {
  const rows = poseRows(frameOf(ROWS, { keys: [0.75, 0.125, 0.5] }));
  assert.equal(rows.length, 3 * 13);
  assert.deepEqual(
    rows.subarray(0, 26),
    // prettier-ignore
    Float32Array.of(
      -0.5, 0.25, 0.5, -0.25, 3.08, 0.25, 255, 128, 0, 1, 0.75, 1, 1,
      0, 0, 0, 0.5, 0.77, -0.5, 16, 16, 16, 0.25, 0.125, 0, 1
    )
  );
});

const driftOf = rows => Array.from({ length: rows.length / 13 }, (_, i) => rows[i * 13 + 12]);

test('a row the thread mask pins is given no drift, at every new pose', () => {
  const frame = frameOf(ROWS);
  const reuse = poseRows(frame);
  assert.deepEqual(driftOf(reuse), [1, 1, 1]);

  // (the same buffer each time: a weight from the last pose must not stay in it)
  for (const [mask, drift] of [
    [Uint8Array.of(0, 1, 0), [1, 0, 1]],
    [Uint8Array.of(1, 0, 1), [0, 1, 0]],
    [[2], [0, 1, 1]],
    [undefined, [1, 1, 1]]
  ]) {
    frame.threadMask = mask;
    assert.equal(poseRows(frame, reuse), reuse);
    assert.deepEqual(driftOf(reuse), drift);
  }

  frame.threadMask = Uint8Array.of(0, 1, 0);
  const { strokes } = bookFor(frame, [0, 0, 0]).paintings.art;
  assert.deepEqual(driftOf(strokes), [1, 0, 1]);
});

test('the rows given no drift are the ones the JS finish leaves still', () => {
  const frame = frameOf(ROWS);
  frame.threadMask = Uint8Array.of(0, 1, 0);
  const { path } = createStrokeFinish()(frame, 3.3, { life: 1 });
  const moved = ROWS.map((_, i) =>
    Number(path.subarray(i * 6, (i + 1) * 6).some((v, k) => v !== frame.path[i * 6 + k]))
  );
  assert.deepEqual(moved, driftOf(poseRows(frame)));
});

test('a book puts a dab at each head, and carries the rows whole', () => {
  const frame = frameOf(ROWS);
  const book = bookFor(frame, [1, 2, 255]);
  const art = book.paintings.art;

  assert.equal(book.palette.ground, '#0102ff');
  assert.deepEqual([art.width, art.height], [960, 720]);
  assert.deepEqual(art.x, [680, 480, 580]);
  assert.deepEqual(art.y, [260, 560, 360]);
  assert.deepEqual(art.palette, ['#ff8000', '#101010']);
  assert.deepEqual(art.c, [0, 1, 0]);
  assert.deepEqual(art.o, [1, 0.25, 1]);
  near(art.s[0], 3.08 / ((960 / 260) * 0.85));
  near(art.a[0], 153.435);
  near(art.a[1], 90);
  assert.equal(art.rl[0], 28);
  assert.equal(art.rl[1], 0);
  near(art.rl[2], 14);
  assert.deepEqual(art.strokes, Array.from(poseRows(frame)));
  assert.deepEqual(book.entities, { art: { brush: 0, forms: { main: { painting: 'art' } } } });
  assert.deepEqual(book.scenes[0].holds.art, { as: 'main', at: [0, 0], size: 1, depth: 0 });
});

test('paths of 3 and of 5 places give their first and last', () => {
  for (const places of [3, 5]) {
    const path = Array.from({ length: places * 2 }, (_, k) => k / 8);
    const rows = poseRows(frameOf([{ path }]));
    assert.deepEqual(Array.from(rows.subarray(0, 4)), [...path.slice(0, 2), ...path.slice(-2)]);
    assert.equal(rows[10], Math.fround(plainKey(0)));
  }
});

test('every row is kept, in order, past what one Rust draw holds', () => {
  const n = 70000;
  const frame = frameOf(
    Array.from({ length: n }, (_, i) => ({ path: [0, 0, 0, 0, i / n, 0] }))
  );
  const { strokes, x, y, c, s, o, a, rl } = bookFor(frame, [0, 0, 0]).paintings.art;
  assert.equal(strokes.length, n * 13);
  for (const list of [x, y, c, s, o, a, rl]) assert.equal(list.length, n);
  assert.equal(strokes[(n - 1) * 13 + 2], frame.path[n * 6 - 2]);
  assert.equal(strokes[(n - 1) * 13 + 10], Math.fround(plainKey(n - 1)));
  assert.equal(strokes[(n - 1) * 13 + 12], 1);
});

test('only a buffer of exactly the right size is used again', () => {
  const frame = frameOf(ROWS);
  const first = poseRows(frame);
  assert.equal(poseRows(frame, first), first);
  // (36 is three rows of the 12 numbers a row once had)
  const others = [13, 36, 52].map(length => new Float32Array(length));
  for (const other of [...others, new Float64Array(39)])
    assert.notEqual(poseRows(frame, other), other);
});

test('a number that is not finite is refused, and nothing is written', () => {
  const spoils = [
    frame => (frame.path[10] = NaN),
    frame => (frame.now.size[1] = Infinity),
    frame => (frame.now.here[1] = Infinity),
    frame => (frame.now.r[2] = NaN),
    frame => (frame.long[2] = NaN)
  ];
  for (const spoil of spoils) {
    const frame = frameOf(ROWS);
    spoil(frame);
    const reuse = new Float32Array(39).fill(-1);
    assert.throws(() => poseRows(frame, reuse), /no finite/);
    assert.ok(reuse.every(v => v === -1));
    assert.throws(() => bookFor(frame, [0, 0, 0]), /no finite/);
  }
  assert.throws(() => bookFor(frameOf(ROWS), [0, 0, 256]), /ground/);
});
