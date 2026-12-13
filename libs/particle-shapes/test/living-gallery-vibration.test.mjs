import assert from 'node:assert/strict';
import test from 'node:test';
import { makeVibration } from '../examples/living-painting/filament-gallery/vibration.js';

const PIXEL = 2.4 / 960, PLACES = 3, PERIOD = 12;

// A frame of n marks; every other one is a zero-length dab. `order` says which mark sits where.
function frameOf(n = 200, order = [...Array(n).keys()]) {
  const now = {};
  for (const k of ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here']) now[k] = new Float32Array(n);
  const path = new Float32Array(n * PLACES * 2), long = new Float32Array(n), keys = new Float32Array(n);
  order.forEach((mark, i) => {
    const x = (mark % 20) * 0.1 - 1, y = Math.floor(mark / 20) * 0.1 - 0.5;
    const half = mark % 2 ? 0.02 : 0;
    path.set([x - half, y, x, y + half / 2, x + half, y], i * PLACES * 2);
    long[i] = 2 * Math.hypot(half, half / 2);
    keys[i] = (mark + 0.5) / n;
    now.x[i] = x + half;
    now.y[i] = y;
    now.z[i] = mark * 0.001;
    now.r[i] = mark % 255;
    now.size[i] = 2;
    now.seen[i] = 0.8;
    now.here[i] = 1;
  });
  return { n, now, places: PLACES, path, long, keys };
}

const moved = (out, source, i) => [out.now.x[i] - source.now.x[i], out.now.y[i] - source.now.y[i]];

test('every mark moves a little, dabs too', () => {
  const source = frameOf(), vibrate = makeVibration({ period: PERIOD });
  for (const t of [0, 1.3, 7.9]) {
    const out = vibrate(source, t);
    for (let i = 0; i < source.n; i++) {
      const radius = Math.hypot(...moved(out, source, i)) / PIXEL;
      assert.ok(radius > 0.44 && radius < 0.86, `mark ${i} at ${t}: ${radius}`);
    }
  }
  const before = vibrate(source, 0), xs = before.now.x.slice(), ys = before.now.y.slice();
  const after = vibrate(source, 0.5);
  for (let i = 0; i < source.n; i++) {
    assert.ok(Math.hypot(after.now.x[i] - xs[i], after.now.y[i] - ys[i]) > 0.1 * PIXEL, `mark ${i} stands`);
  }
});

test('a mark is moved whole, and nothing else of it changes', () => {
  const source = frameOf(), out = makeVibration()(source, 2.4);
  for (let i = 0; i < source.n; i++) {
    const [dx, dy] = moved(out, source, i);
    for (let k = 0; k < PLACES; k++) {
      const p = (i * PLACES + k) * 2;
      assert.ok(Math.abs(out.path[p] - source.path[p] - dx) < 1e-6);
      assert.ok(Math.abs(out.path[p + 1] - source.path[p + 1] - dy) < 1e-6);
    }
  }
  assert.equal(out.n, source.n);
  assert.equal(out.places, source.places);
  assert.equal(out.keys, source.keys);
  assert.equal(out.long, source.long);
  for (const k of ['z', 'r', 'g', 'b', 'size', 'seen', 'here']) assert.equal(out.now[k], source.now[k]);
});

test('the source is not written, and strength 0 gives it back', () => {
  const source = frameOf(), copy = frameOf(), vibrate = makeVibration({ period: PERIOD });
  const { path, now } = source;
  const first = vibrate(source, 3, 2);
  assert.deepEqual(source, copy);
  assert.equal(source.path, path);
  assert.equal(source.now, now);
  assert.equal(vibrate(source, 3, 0), source);
  const second = vibrate(source, 4);
  assert.equal(second.path, first.path);
  assert.equal(second.now.x, first.now.x);
});

test('strength scales the movement, to at most 2', () => {
  const source = frameOf();
  const at = (strength) => moved(makeVibration()(source, 1, strength), source, 7);
  const one = at(1), two = at(2);
  assert.ok(Math.abs(two[0] - 2 * one[0]) < 1e-6 && Math.abs(two[1] - 2 * one[1]) < 1e-6);
  assert.deepEqual(at(5), two);
});

test('the loop closes in position and velocity', () => {
  const source = frameOf(), vibrate = makeVibration({ period: PERIOD }), step = 0.01;
  const at = (t) => {
    const out = vibrate(source, t);
    return [...out.now.x, ...out.now.y];
  };
  const start = at(0), end = at(PERIOD), next = at(step), last = at(PERIOD - step);
  for (let i = 0; i < start.length; i++) {
    assert.ok(Math.abs(end[i] - start[i]) < 1e-6);
    // the step over the seam is the step after it
    assert.ok(Math.abs((start[i] - last[i]) - (next[i] - start[i])) < 0.02 * PIXEL);
  }
});

test('a mark follows its key, not its place, and a seek repeats', () => {
  const n = 200, order = [...Array(n).keys()].reverse();
  const source = frameOf(n), turned = frameOf(n, order);
  const vibrate = makeVibration();
  const a = vibrate(source, 5.5), xs = a.now.x.slice(), ys = a.now.y.slice(), path = a.path.slice();
  const b = makeVibration()(turned, 5.5);
  order.forEach((mark, i) => {
    assert.equal(b.now.x[i], xs[mark]);
    assert.equal(b.now.y[i], ys[mark]);
  });
  vibrate(source, 91);
  const again = vibrate(source, 5.5);
  assert.deepEqual(again.now.x, xs);
  assert.deepEqual(again.now.y, ys);
  assert.deepEqual(again.path, path);
});
