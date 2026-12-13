import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { BODY, WING, FAR_WING } from '../examples/living-painting/gull.js';
import { CLOUD, SKYBED } from '../examples/living-painting/picture-clouds.js';

const gullSpec = {
  body: [[540, 250], [700, 210], [800, 225], [790, 260], [640, 300]],
  wing: [[600, 260], [520, 100], [420, 60], [560, 250]],
  shoulder: [620, 265], elbow: [560, 190], wrist: [510, 130], tip: [420, 60], eye: [763, 234],
  sea: [[0, 500], [960, 500], [960, 720], [0, 720]]
};
const spec = {
  kind: 'gull', line: 0.65, gull: gullSpec,
  clouds: { ridge: [[0, 150], [320, 150]], blue: [[80, 140, 220], [110, 165, 230], [150, 190, 235]] }
};

// blue sky with a red band across it, a white gull with a dark eye, green land, teal sea with foam
const rgb = new Uint8Array(480 * 360 * 3);
for (let y = 0, o = 0; y < 360; y++)
  for (let x = 0; x < 480; x++, o += 3) {
    const X = x * 2 + 1, Y = y * 2 + 1;
    let c = Y < 450 ? [110, 165, 230] : Y < 500 ? [80, 140, 60] : x % 9 ? [40, 130, 150] : [235, 240, 240];
    if (Y > 330 && Y < 360) c = [200, 40, 40];
    if (inside(gullSpec.wing, X, Y) || inside(gullSpec.body, X, Y)) c = [236, 232, 224];
    if (Math.hypot(X - 763, Y - 234) < 4) c = [20, 16, 14];
    rgb.set(c, o);
  }
function inside(poly, x, y) {
  let hit = false;
  for (let i = 0, k = poly.length - 1; i < poly.length; k = i++) {
    const [xi, yi] = poly[i], [xk, yk] = poly[k];
    if (yi > y !== yk > y && x < ((xk - xi) * (y - yi)) / (yk - yi) + xi) hit = !hit;
  }
  return hit;
}

const field = pictureField(rgb, spec), { roles, homes } = field;
const where = role => [...roles.keys()].filter(i => roles[i] === role);

test('nothing above the skyline stays painted in place', () => {
  for (let i = 0; i < roles.length; i++)
    if (homes.y[i] < 448 && ![BODY, WING, FAR_WING].includes(roles[i]))
      assert.ok(roles[i] === CLOUD || roles[i] === SKYBED, `mark ${i} is ${roles[i]}`);
});

test('the far wing repeats every near wing mark, at the same rest, in shadow', () => {
  const near = where(WING), far = where(FAR_WING);
  assert.ok(near.length > 0);
  assert.equal(far.length, near.length);
  const { now, keys } = field.frame(0, true);
  for (let j = 0; j < near.length; j++) {
    assert.equal(homes.x[far[j]], homes.x[near[j]]);
    assert.equal(homes.y[far[j]], homes.y[near[j]]);
    assert.ok(now.r[far[j]] < now.r[near[j]]);
    assert.notEqual(keys[far[j]], keys[near[j]]);
  }
});

test('the eye has many dark marks in a light surround', () => {
  const { now } = field.frame(0, true);
  const around = where(BODY).filter(i => Math.hypot(homes.x[i] - 763, homes.y[i] - 234) < 9);
  assert.ok(around.filter(i => now.r[i] < 60).length > 20);
  assert.ok(around.filter(i => now.r[i] > 180).length > 20);
});

test('the sea is water, and rows are stable with dots and paint agreeing', () => {
  const WATER = 5;
  for (let i = 0; i < roles.length; i++) if (homes.y[i] > 502) assert.equal(roles[i], WATER);
  const paint = field.frame(1.5), n = paint.n, keys = paint.keys.slice(0, n),
    centres = where(WING).map(i => [
      (paint.path[i * 6] + paint.path[i * 6 + 4]) / 2, (paint.path[i * 6 + 1] + paint.path[i * 6 + 5]) / 2
    ]);
  const dots = field.frame(1.5, true);
  assert.equal(dots.n, n);
  assert.deepEqual(dots.keys.slice(0, n), keys);
  where(WING).forEach((i, j) => {
    assert.ok(Math.abs(dots.now.x[i] - centres[j][0]) < 1e-5);
    assert.ok(Math.abs(dots.now.y[i] - centres[j][1]) < 1e-5);
  });
});

test('the wing really moves', () => {
  const tip = where(WING).reduce((a, i) => (homes.y[i] < homes.y[a] ? i : a));
  const seen = [1, 1.6, 2.2].map(t => field.frame(t, true).now.y[tip]);
  assert.ok(Math.max(...seen) - Math.min(...seen) > 0.05);
});
