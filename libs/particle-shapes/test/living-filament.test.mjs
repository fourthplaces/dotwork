import test from 'node:test';
import assert from 'node:assert/strict';
import { makeFilament } from '../examples/living-painting/bend/filament.js';
import { makeBend } from '../examples/living-painting/bend/scene.js';

const PIXEL = 2.4 / 960;

// strokes: [x0, y0, x1, y1, key] in art pixels, each with a slight bow
function frameOf(strokes) {
  const n = strokes.length;
  const path = new Float32Array(n * 6), long = new Float32Array(n), keys = new Float32Array(n);
  strokes.forEach(([x0, y0, x1, y1, key], i) => {
    const mx = (x0 + x1) / 2 - (y1 - y0) * 0.05, my = (y0 + y1) / 2 + (x1 - x0) * 0.05;
    path.set([x0, y0, mx, my, x1, y1].map((v) => v * PIXEL), i * 6);
    long[i] = (Math.hypot(mx - x0, my - y0) + Math.hypot(x1 - mx, y1 - my)) * PIXEL;
    keys[i] = key;
  });
  return { n, places: 3, path, long, keys, now: { size: new Float32Array(n).fill(3) } };
}

const STROKES = [[0, 0, 20, 0, 0.13], [5, 5, 9, 12, 0.71], [30, 8, 30, 40, 0.42]];
const way = (frame, i) => Array.from(frame.path.subarray(i * 14, i * 14 + 14));

test('seven places, the ends pinned, the rest moving a little', () => {
  const source = frameOf(STROKES), before = source.path.slice();
  const out = makeFilament()(source, 2.3, 1);
  assert.equal(out.places, 7);
  assert.equal(out.n, source.n);
  assert.equal(out.keys, source.keys);
  assert.equal(out.now, source.now);
  assert.deepEqual(source.path, before);
  const still = makeFilament()(source, 2.3, 1e-9);
  let moved = 0;
  for (let i = 0; i < source.n; i++) {
    const got = way(out, i), rest = way(still, i);
    for (const [place, at] of [[0, 0], [6, 4]]) {
      assert.equal(got[place * 2], source.path[i * 6 + at]);
      assert.equal(got[place * 2 + 1], source.path[i * 6 + at + 1]);
    }
    let length = 0;
    for (let k = 0; k < 7; k++) {
      const off = Math.hypot(got[k * 2] - rest[k * 2], got[k * 2 + 1] - rest[k * 2 + 1]);
      assert.ok(off <= 1.55 * PIXEL + 1e-7);
      moved = Math.max(moved, off);
      if (k) length += Math.hypot(got[k * 2] - got[k * 2 - 2], got[k * 2 + 1] - got[k * 2 - 1]);
    }
    assert.ok(Math.abs(out.long[i] - length) < 1e-7);
  }
  assert.ok(moved > 0.1 * PIXEL);
});

test('a stroke of no length stays a point', () => {
  const out = makeFilament()(frameOf([[7, 9, 7, 9, 0.3]]), 4, 2);
  const point = way(out, 0);
  for (let k = 0; k < 7; k++) {
    assert.ok(Math.abs(point[k * 2] - 7 * PIXEL) < 1e-7);
    assert.ok(Math.abs(point[k * 2 + 1] - 9 * PIXEL) < 1e-7);
  }
  assert.equal(out.long[0], 0);
});

test('a way depends on its stroke and the time alone', () => {
  const thread = makeFilament(), source = frameOf(STROKES);
  const first = STROKES.map((_, i) => way(thread(source, 6, 1), i));
  thread(source, 11, 1);
  const again = thread(source, 6, 1);
  STROKES.forEach((_, i) => assert.deepEqual(way(again, i), first[i]));
  const turned = makeFilament()(frameOf([...STROKES].reverse()), 6, 1);
  STROKES.forEach((_, i) => assert.deepEqual(way(turned, STROKES.length - 1 - i), first[i]));
});

test('a stroke changing size does not shift its phase', () => {
  const thread = makeFilament(), source = frameOf(STROKES);
  const first = STROKES.map((_, i) => way(thread(source, 17, 1), i));
  for (const size of [0.5, 1, 5, 9]) {
    source.now.size.fill(size);
    const out = thread(source, 17, 1);
    STROKES.forEach((_, i) => assert.deepEqual(way(out, i), first[i]));
  }
});

// Small painted patches on clear planes, enough for every plane to have marks.
function plane(x0, y0, x1, y1) {
  const art = new Uint8ClampedArray(960 * 720 * 4);
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) art.set([190, 140, 80, 255], (y * 960 + x) * 4);
  }
  return art;
}

test('a held scene stands still while its threads go on', () => {
  const scene = makeBend({
    sky: plane(0, 0, 200, 100), clouds: plane(300, 40, 400, 90), valley: plane(0, 300, 200, 420),
    boat: plane(430, 250, 600, 480), reeds: plane(0, 600, 120, 700),
  });
  const path = (seconds, look, controls) => {
    const f = scene.frame(seconds, look, controls);
    return f.path.slice(0, f.n * f.places * 2);
  };
  for (const motion of [1, 1.6]) {
    const bare = { motion, vibration: 0 };
    const at8 = path(8, 'Filament', bare);
    assert.notDeepEqual(path(11, 'Filament', bare), at8);
    assert.deepEqual(path(11, 'Filament', { ...bare, hold: 8 }), at8);
  }
  const held = { hold: 8 };
  assert.notDeepEqual(path(11, 'Filament', held), path(12, 'Filament', held));
  for (const hold of [null, undefined, NaN]) {
    assert.deepEqual(path(11, 'Filament', { hold }), path(11, 'Filament', {}));
  }
  assert.deepEqual(path(11, 'Filament', { hold: 99 }), path(11, 'Filament', { hold: 18 }));
  assert.deepEqual(path(11, 'Filament', { hold: -3 }), path(11, 'Filament', { hold: 0 }));
  assert.deepEqual(path(11, 'Filament', { ...held, motion: 0 }), path(3, 'Filament', { motion: 0 }));
  assert.deepEqual(path(11, 'Oil', held), path(11, 'Oil', {}));
});

test('vibration zero is the source frame', () => {
  const source = frameOf(STROKES);
  assert.equal(makeFilament()(source, 3, 0), source);
});
