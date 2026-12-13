import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { CLOUD, SKYBED } from '../examples/living-painting/picture-clouds.js';

const SPEED = 8, RIDGE = 450;

// a white cloud in a blue sky, above a level ridge and dark land
const rgb = new Uint8Array(480 * 360 * 3);
for (let y = 0, o = 0; y < 360; y++)
  for (let x = 0; x < 480; x++, o += 3) {
    const cloud = ((x - 240) / 80) ** 2 + ((y - 150) / 55) ** 2 <= 1;
    rgb.set(y * 2 >= RIDGE ? [70, 60, 50] : cloud ? [240, 238, 232] : [90, 140, 225], o);
  }

const field = physics =>
  pictureField(rgb, {
    kind: 'clouds',
    line: RIDGE / 720,
    clouds: {
      ridge: [[0, RIDGE / 3], [320, RIDGE / 3]],
      speed: SPEED,
      roll: 0,
      blue: [[80, 130, 220], [110, 160, 230], [150, 190, 235]],
      ...(physics && { physics: {} })
    }
  });

// each mark's centre in page px: a dot's place, or the middle of a stroke
function centres(frame, dotsOnly) {
  const x = new Float64Array(frame.n), y = new Float64Array(frame.n);
  for (let i = 0; i < frame.n; i++) {
    const o = i * 6;
    x[i] = (dotsOnly ? frame.now.x[i] : (frame.path[o] + frame.path[o + 4]) / 2) * 400 + 480;
    y[i] = (dotsOnly ? frame.now.y[i] : (frame.path[o + 1] + frame.path[o + 5]) / 2) * 400 + 360;
  }
  return { x, y };
}

// frame by frame at 24 Hz, as the solver expects
function play(f, seconds, dotsOnly, each) {
  for (let k = 0; k <= seconds * 24; k++) {
    const t = k / 24, frame = f.frame(t, dotsOnly);
    each?.(frame, t);
  }
}

const rows = (f, role) => [...f.roles.keys()].filter(i => f.roles[i] === role);

test('without physics the bank keeps its legacy motion', () => {
  const f = field(false), cloud = rows(f, CLOUD), t = 2;
  assert.ok(cloud.length > 100);
  play(f, t, true);
  const { x, y } = centres(f.frame(t, true), true);
  for (const i of cloud) {
    if (f.homes.x[i] + SPEED * t >= 1000) continue;
    assert.ok(Math.abs(x[i] - f.homes.x[i] - SPEED * t) < 0.3);
    assert.ok(Math.abs(y[i] - f.homes.y[i]) < 0.3);
  }
});

test('moist air: the same marks in dots and paint, frame after frame', () => {
  const a = field(true), b = field(true), seen = [];
  play(a, 1, true, frame => seen.push({ n: frame.n, keys: frame.keys.slice(0, frame.n), ...centres(frame, true) }));
  let k = 0;
  play(b, 1, false, frame => {
    const dot = seen[k++], paint = centres(frame, false);
    assert.equal(frame.n, dot.n);
    assert.deepEqual(frame.keys.slice(0, frame.n), dot.keys);
    for (const i of rows(b, CLOUD)) {
      assert.ok(Math.abs(paint.x[i] - dot.x[i]) < 0.01);
      assert.ok(Math.abs(paint.y[i] - dot.y[i]) < 0.01);
    }
  });
});

test('moist air: marks move among themselves, clip at the ridge, and leave the bed alone', () => {
  const moist = field(true), legacy = field(false), cloud = rows(moist, CLOUD);
  play(legacy, 3, true);
  let first = null;
  play(moist, 3, true, (frame, t) => {
    const at = centres(frame, true);
    for (const i of cloud) if (at.y[i] > RIDGE + 5) assert.equal(frame.now.seen[i], 0);
    if (!first) first = at;
    if (t < 3) return;
    // (how far each has gone beyond the shared drift)
    const own = cloud
      .filter(i => moist.homes.x[i] > 100 && moist.homes.x[i] < 860)
      .map(i => at.x[i] - first.x[i] - SPEED * t);
    assert.ok(own.reduce((m, v) => Math.max(m, v), -Infinity) - own.reduce((m, v) => Math.min(m, v), Infinity) > 1);
  });
  const a = moist.frame(3, true), b = legacy.frame(3, true);
  for (const i of rows(moist, SKYBED)) {
    assert.equal(a.now.x[i], b.now.x[i]);
    assert.equal(a.now.y[i], b.now.y[i]);
    assert.equal(a.now.seen[i], b.now.seen[i]);
  }
});
