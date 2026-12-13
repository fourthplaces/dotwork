import test from 'node:test';
import assert from 'node:assert/strict';
import { makeWheat } from '../examples/living-painting/filament-gallery/wheat-sky.js';

const WIDE = 960, HIGH = 720, UNIT = 2.4 / WIDE;

const inEllipse = (x, y, cx, cy, rx, ry) => Math.hypot((x - cx) / rx, (y - cy) / ry);

// blue sky, two ivory banks, a dark cypress, a red roof and ochre wheat
function painting() {
  const art = new Uint8ClampedArray(WIDE * HIGH * 4);
  for (let y = 0; y < HIGH; y++) {
    for (let x = 0; x < WIDE; x++) {
      let c = [70 + y * 0.2, 125 + y * 0.2, 190 + y * 0.1];
      const d = Math.min(inEllipse(x, y, 400, 74, 295, 50), inEllipse(x, y, 698, 137, 245, 42));
      const q = Math.max(0, Math.min(1, (1.1 - d) / 0.3));
      c = c.map((v, j) => v + ([242, 228, 198][j] - v) * q);
      if (y >= 205) c = [190 + ((x * 7 + y * 3) % 40), 140 + ((x + y * 5) % 30), 60];
      if (x >= 180 && x <= 256 && y >= 182 && y < 215) c = [165, 75, 50];
      if (inEllipse(x, y, 277, 205, 17, 70) <= 1) c = [35, 60, 38];
      art.set([...c, 255], (y * WIDE + x) * 4);
    }
  }
  return art;
}

const art = painting(), before = art.slice();
const wheat = makeWheat(art);

// the frame's arrays are reused, so each call is copied out
function shot(seconds, clouds = 'air', look = 'Oil') {
  const out = wheat.frame(seconds, look, { clouds });
  const marks = [];
  for (let i = 0; i < out.n; i++) {
    const p = i * 6;
    marks.push({
      x: (out.path[p] + out.path[p + 4]) / 2 / UNIT + WIDE / 2,
      y: (out.path[p + 1] + out.path[p + 5]) / 2 / UNIT + HIGH / 2,
      path: Array.from(out.path.subarray(p, p + 6)),
      r: out.now.r[i], g: out.now.g[i], b: out.now.b[i],
      size: out.now.size[i], seen: out.now.seen[i], key: out.keys[i], long: out.long[i],
    });
  }
  return marks;
}

// cloud marks are laid after Gust's own
const ground = (seconds, look) => shot(seconds, 'off', look);
const cloudsAt = (seconds, mode = 'air', look = 'Oil') => shot(seconds, mode, look).slice(ground(seconds, look).length);

test('the art given is left as it was', () => {
  assert.deepEqual(art, before);
});

test('a Node Buffer given is left as it was', () => {
  const buffer = Buffer.from(art), copy = Buffer.from(buffer);
  makeWheat(buffer);
  assert.deepEqual(buffer, copy);
});

test('two banks are lifted, within the budget, with distinct keys', () => {
  const clouds = cloudsAt(0, 'drift');
  assert.ok(clouds.length > 2000 && clouds.length < 12000, `${clouds.length}`);
  assert.equal(new Set(clouds.map((m) => m.key)).size, clouds.length);
  assert.ok(clouds.some((m) => m.y < 90) && clouds.some((m) => m.y > 140 && m.x > 500));
});

test('off shows clear blue where the banks were', () => {
  const sky = ground(0).filter((m) => m.y > 15 && m.y < 170 && m.x > 110 && m.x < 940);
  assert.ok(sky.length > 500);
  const ivory = sky.filter((m) => m.r > 180 && m.g > 170);
  assert.ok(ivory.length < sky.length * 0.01, `${ivory.length} of ${sky.length}`);
});

test('the clouds leave grounded paint alone', () => {
  const off = ground(3), air = shot(3);
  assert.ok(air.length > off.length);
  assert.deepEqual(air.slice(0, off.length), off);
});

test('the wheat loops at 12 s while the clouds travel on', () => {
  assert.deepEqual(ground(13), ground(1));
  const early = new Map(cloudsAt(1, 'drift').map((m) => [m.key, m]));
  const moved = cloudsAt(13, 'drift').filter((m) => early.has(m.key)).map((m) => m.x - early.get(m.key).x);
  moved.sort((a, b) => a - b);
  assert.ok(Math.abs(moved[moved.length >> 1] - 96) < 8, `${moved[moved.length >> 1]}`);
  assert.notDeepEqual(cloudsAt(25), cloudsAt(13));
});

test('air reshapes the clouds, unlike a rigid drift', () => {
  const rigid = new Map(cloudsAt(10, 'drift').map((m) => [m.key, m]));
  const apart = cloudsAt(10).filter((m) => rigid.has(m.key))
    .map((m) => [m.x - rigid.get(m.key).x, m.y - rigid.get(m.key).y]);
  assert.ok(apart.length > 1000);
  for (const axis of [0, 1]) {
    const mean = apart.reduce((sum, v) => sum + v[axis], 0) / apart.length;
    const spread = Math.sqrt(apart.reduce((sum, v) => sum + (v[axis] - mean) ** 2, 0) / apart.length);
    assert.ok(spread > 0.5, `axis ${axis}: ${spread}`);
  }
});

test('cloud paint never covers the cypress, the roof or the field', () => {
  // long enough for both banks to pass the cypress
  for (const seconds of [0, 20, 40, 60, 90]) {
    for (const m of cloudsAt(seconds)) {
      assert.ok(m.y < 181, `y ${m.y} at ${seconds}`);
      assert.ok(inEllipse(m.x, m.y, 277, 205, 17, 70) > 0.95, `cypress at ${seconds}`);
    }
  }
});

test('Dots keeps the travelling clouds as dots', () => {
  const dots = cloudsAt(2, 'air', 'Dots');
  assert.ok(dots.length > 2000);
  assert.ok(dots.every((m) => m.long === 0));
});
