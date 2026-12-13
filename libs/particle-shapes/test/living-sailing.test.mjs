// The living painting's sailboat (examples/living-painting/sailing.js). Synthetic breeze only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sailing, HULL, CANVAS } from '../examples/living-painting/sailing.js';

const spec = {
  pivot: [480, 500],
  rigid: [
    [[400, 480], [570, 480], [545, 505], [420, 505]], // hull
    [[477, 240], [483, 240], [483, 480], [477, 480]] // mast
  ],
  cloth: [[[483, 250], [580, 460], [483, 460]]] // a sail with a sloping leech
};
// a gust crossing left to right over about six seconds
const breeze = { sample: (x, y, t, lag) => Math.exp(-(((t - lag - 1 - (x / 960) * 6) / 0.9) ** 2)) };
const PEAK = 4; // when it is at the pivot
const posed = (boat, x, y, part = boat.role(x, y)) => boat.pose(part, x, y, {});
const heelOf = boat => {
  const a = posed(boat, 480, 500, HULL), b = posed(boat, 480, 300, HULL);
  return Math.atan2(b.x - a.x, a.y - b.y);
};

test('roles: rigid, cloth, neither; rigid wins where they meet', () => {
  const boat = sailing(spec);
  assert.equal(boat.role(480, 495), HULL);
  assert.equal(boat.role(480, 300), HULL);
  assert.equal(boat.role(510, 420), CANVAS);
  assert.equal(boat.role(483, 400), HULL);
  assert.equal(boat.role(200, 200), 0);
});

test('the hull sits on the water: the pivot rises exactly with the swell', () => {
  const boat = sailing(spec);
  for (let t = 0; t < 12; t += 0.05) {
    boat.begin(t, breeze, 1.6, 0);
    const p = posed(boat, 480, 500, HULL);
    assert.ok(Math.abs(p.x - 480) < 1e-9);
    assert.ok(Math.abs(p.y - 500 - boat.swell(480, 500)) < 1e-9);
  }
});

test('calm swell is small, the horizon is still, the heel stays slight', () => {
  const boat = sailing(spec);
  for (let t = 0; t < 12; t += 0.1) {
    boat.begin(t, null, 1, 0);
    for (let x = 0; x <= 960; x += 37) {
      assert.ok(Math.abs(boat.swell(x, 600)) <= 1.8 + 1e-9);
      assert.equal(boat.swell(x, 380), 0);
    }
    boat.begin(t, breeze, 1.6, 1);
    assert.ok(Math.abs(heelOf(boat)) < 0.02);
  }
});

test('the gust fills the sail to the right inside, and leaves every edge sewn', () => {
  const windy = sailing(spec), calm = sailing(spec);
  windy.begin(PEAK, breeze, 1, 0);
  calm.begin(PEAK, null, 1, 0);
  // (the pull of the cloth alone: its pose against the rigid pose of the same point)
  const belly = (boat, x, y) => {
    const a = posed(boat, x, y, CANVAS), b = posed(boat, x, y, HULL);
    return Math.hypot(a.x - b.x, a.y - b.y) * Math.sign(a.x - b.x);
  };
  const gain = belly(windy, 511, 420) - belly(calm, 511, 420);
  assert.ok(gain > 4 && gain < 7, `belly ${gain}`);
  const poly = spec.cloth[0];
  for (let e = 0; e < 3; e++) {
    const [ax, ay] = poly[e], [bx, by] = poly[(e + 1) % 3];
    for (let u = 0; u <= 1; u += 0.01)
      assert.ok(Math.abs(belly(windy, ax + (bx - ax) * u, ay + (by - ay) * u)) < 1e-9, `edge ${e} at ${u}`);
  }
});

test('a drawn gesture pushes its own way', () => {
  const boat = sailing(spec);
  boat.begin(2, null, 1, 1);
  const right = posed(boat, 511, 420).x, lean = heelOf(boat);
  boat.begin(2, null, 1, -1);
  assert.ok(right - posed(boat, 511, 420).x > 8);
  assert.ok(lean > heelOf(boat));
});

test('the heel builds after the gust arrives', () => {
  const boat = sailing(spec), still = sailing(spec);
  const extra = t => {
    boat.begin(t, breeze, 1, 0);
    still.begin(t, null, 1, 0);
    return heelOf(boat) - heelOf(still);
  };
  let best = 0, when = 0;
  for (let t = 0; t < 10; t += 0.05) if (extra(t) > best) [best, when] = [extra(t), t];
  assert.ok(best > 0.006 && when > PEAK + 0.3, `heel ${best} at ${when}`);
});

test('any time can be sought, and motion has no jumps', () => {
  const a = sailing(spec), b = sailing(spec);
  a.begin(9, breeze, 1, 0);
  a.begin(3.3, breeze, 1, 0);
  b.begin(3.3, breeze, 1, 0);
  assert.deepEqual(posed(a, 511, 420), posed(b, 511, 420));
  assert.equal(a.swell(200, 600), b.swell(200, 600));
  let last = null;
  for (let t = 0; t < 12; t += 1 / 60) {
    a.begin(t, breeze, 1, 0);
    const p = posed(a, 511, 420);
    if (last) assert.ok(Math.hypot(p.x - last.x, p.y - last.y) < 0.5);
    last = p;
  }
});

test('pose writes into out, and leaves what is not the boat where it was', () => {
  const boat = sailing(spec), out = { x: 0, y: 0 };
  boat.begin(PEAK, breeze, 1, 0);
  assert.equal(boat.pose(0, 100, 200, out), out);
  assert.deepEqual(out, { x: 100, y: 200 });
});
