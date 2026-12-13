import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { makeBoat } from '../examples/living-painting/filament-gallery/boat.js';
import { makeFilament } from '../examples/living-painting/bend/filament.js';

const data = JSON.parse(
  readFileSync(new URL('../examples/finding-light/boat-and-waves.book.json', import.meta.url), 'utf8'),
);
const before = JSON.stringify(data.book);

// A small made-up painting: a grid of dabs in three colours, the same for any name.
function painting() {
  const made = { width: 1000, height: 400, painted: 0.4, palette: ['#173a7a', '#3f93ad', '#f0b429'], x: [], y: [], c: [] };
  for (let row = 0; row < 20; row++)
    for (let column = 0; column < 50; column++) {
      made.x.push(10 + column * 20);
      made.y.push(10 + row * 20);
      made.c.push((row + column) % 3);
    }
  return made;
}
const sheets = new Map();
const paintingNamed = (name) => {
  if (!sheets.has(name)) sheets.set(name, painting());
  return sheets.get(name);
};
const boat = makeBoat(data.book, { paintingNamed });

// the arrays are reused: keep a copy
const copy = (f) => ({
  n: f.n,
  path: f.path.slice(0, f.n * 6),
  long: f.long.slice(0, f.n),
  keys: f.keys.slice(0, f.n),
  now: Object.fromEntries(Object.entries(f.now).map(([k, v]) => [k, v.slice(0, f.n)])),
});
const finite = (row) => row.every(Number.isFinite);

test('the boat answers as a tide does, and leaves the book as it was', () => {
  assert.equal(boat.duration, 12);
  assert.deepEqual(boat.ground, [8, 12, 20]);
  assert.deepEqual(boat.dotsGround, [8, 12, 20]);
  assert.equal(JSON.stringify(data.book), before);
});

test('it must be given its paintings', () => {
  assert.throws(() => makeBoat(data.book), /paintingNamed/);
  assert.ok(sheets.size > 0, 'the paintings given are the ones asked for');
});

test('finite marks, the way each dot really came, that move', () => {
  const a = copy(boat.frame(1.5)), b = copy(boat.frame(4.5));
  for (const f of [a, b]) {
    assert.ok(f.n > 500, 'marks: ' + f.n);
    assert.ok(finite(f.path) && finite(f.long) && finite(f.keys));
    for (const row of Object.values(f.now)) assert.ok(finite(row));
    assert.ok(f.long.some((v) => v > 0), 'strokes');
    assert.ok(f.long.some((v) => v === 0), 'dots at rest');
    assert.ok(f.long.every((v) => v < 0.1), 'no invented trails');
  }
  const was = new Map(Array.from(a.keys, (key, i) => [key, i]));
  let moved = 0;
  b.keys.forEach((key, i) => {
    const k = was.get(key);
    if (k !== undefined && Math.hypot(b.now.x[i] - a.now.x[k], b.now.y[i] - a.now.y[k]) > 0.01) moved++;
  });
  assert.ok(moved > b.n * 0.1, 'moved: ' + moved);
});

test('each mark says how deep it is', () => {
  const f = boat.frame(3);
  const depth = f.now.z.subarray(0, f.n);
  assert.ok(finite(depth));
  assert.ok(new Set(depth).size > 1, 'the scene stands at more than one depth');
});

test('any time, in any order, gives the same frame', () => {
  const first = copy(boat.frame(7.25));
  boat.frame(2, 'Dots');
  assert.deepEqual(copy(boat.frame(7.25)), first);
  assert.deepEqual(copy(makeBoat(data.book, { paintingNamed }).frame(7.25)), first);
});

test('one shot: time is held at both ends, and does not come round', () => {
  const start = copy(boat.frame(0)), end = copy(boat.frame(12));
  assert.deepEqual(copy(boat.frame(-3)), start);
  assert.deepEqual(copy(boat.frame(NaN)), start);
  assert.deepEqual(copy(boat.frame(12.25)), end);
  assert.deepEqual(copy(boat.frame(40)), end);
  assert.notDeepEqual(end, start);
});

test('Dots are still and smaller', () => {
  const oil = copy(boat.frame(3)), dots = copy(boat.frame(3, 'Dots'));
  assert.equal(dots.n, oil.n);
  assert.ok(dots.long.every((v) => v === 0));
  assert.ok(dots.now.size.every((v, i) => v <= oil.now.size[i]));
});

const at = (skyTrail, seconds = 4.5, look = 'Oil') => copy(boat.frame(seconds, look, { skyTrail }));
const sameWay = (a, b, i) => {
  for (let j = i * 6; j < i * 6 + 6; j++) if (a.path[j] !== b.path[j]) return false;
  return true;
};

test('every head is where its dot is', () => {
  for (const skyTrail of [0, 0.5, 1]) {
    const f = at(skyTrail);
    for (let i = 0; i < f.n; i++) {
      assert.equal(f.path[i * 6 + 4], f.now.x[i]);
      assert.equal(f.path[i * 6 + 5], f.now.y[i]);
    }
  }
});

test('skyTrail lengthens only some strokes, and moves no dot', () => {
  const rest = at(0), half = at(0.5), full = at(1);
  for (const f of [half, full]) {
    assert.equal(f.n, rest.n);
    assert.deepEqual(f.keys, rest.keys);
    assert.deepEqual(f.now, rest.now);
  }
  let changed = 0;
  for (let i = 0; i < rest.n; i++) {
    if (sameWay(rest, full, i)) {
      assert.ok(sameWay(rest, half, i), 'a stroke that is not the sky trail stays as it was');
      continue;
    }
    changed++;
    assert.equal(rest.long[i], 0, 'at no trail, a sky swirl dot is at rest');
    assert.ok(full.long[i] >= half.long[i] - 1e-6);
  }
  assert.ok(changed > 0, 'the sky trail shows');
  assert.ok(changed < rest.n / 2, 'changed: ' + changed);
  assert.ok(full.long.some((v, i) => v > half.long[i] + 1e-4), 'a longer trail is longer');
});

test('skyTrail is 0.5 if not said, and held between 0 and 1', () => {
  assert.deepEqual(at(undefined), at(0.5));
  assert.deepEqual(at(NaN), at(0.5));
  assert.deepEqual(at(-2), at(0));
  assert.deepEqual(at(7), at(1));
});

test('the same skyTrail gives the same frame, whatever was asked before', () => {
  const first = at(1);
  at(0);
  at(0.5);
  assert.deepEqual(at(1), first);
  assert.deepEqual(copy(makeBoat(data.book, { paintingNamed }).frame(4.5, 'Oil', { skyTrail: 1 })), first);
  assert.equal(JSON.stringify(data.book), before);
});

test('Dots do not answer to skyTrail', () => {
  const dots = at(0.5, 3, 'Dots');
  assert.deepEqual(at(0, 3, 'Dots'), dots);
  assert.deepEqual(at(1, 3, 'Dots'), dots);
});

test('makeFilament takes the frame, and keeps its depth', () => {
  const source = boat.frame(3);
  const out = makeFilament()(source, 3);
  assert.equal(out.places, 7);
  assert.equal(out.n, source.n);
  assert.equal(out.now.z, source.now.z);
  assert.ok(finite(out.path.subarray(0, out.n * 14)));
  assert.ok(finite(out.long.subarray(0, out.n)));
});
