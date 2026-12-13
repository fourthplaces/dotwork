// The painted rainbow (examples/living-painting/rainbow.js). Synthetic dabs only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { rainbow, rainbowAngle } from '../examples/living-painting/rainbow.js';

const config = {
  arc: [[150, 355], [260, 235], [410, 162], [580, 105], [752, 40]],
  ridge: [[0, 430], [300, 400], [410, 300], [500, 390], [960, 380]],
  width: 105,
};

// a grid of dabs over the whole painting, every third one broad
const points = [];
for (let y = 4; y < 720; y += 8) for (let x = 4; x < 960; x += 8) points.push([x, y]);
const count = points.length;
const column = f => Float32Array.from(points, f);
const rows = {
  HX: column(p => p[0]), HY: column(p => p[1]),
  CL: column(() => 0), CR: column(() => 70), CG: column(() => 78), CB: column(() => 96),
  KEY: column((_, i) => (i * 0.618034) % 1), SZ: column((_, i) => (i % 3 ? 4 : 18)),
  LN: column(() => 12), TX: column(() => 10), TY: column(() => 3),
};

const make = () => rainbow(config, rows, count);
const still = () => 0;
const at = (rig, i, t, gain = 1) => {
  rig.begin(t, 0, gain, still);
  return rig.pose(i, {});
};
const index = (x, y) => points.findIndex(p => Math.abs(p[0] - x) <= 4 && Math.abs(p[1] - y) <= 4);
const bound = rig => points.map((_, i) => i).filter(i => rig.bound[i]);

test('Snell: the primary bow is near 42 degrees, red outermost', () => {
  const degrees = [1.3311, 1.3334, 1.3371, 1.3395].map(n => rainbowAngle(n) * 180 / Math.PI);
  assert.ok(degrees[0] > 42 && degrees[0] < 42.6, `red ${degrees[0]}`);
  assert.ok(degrees[3] > 40.8 && degrees[3] < 41.4, `blue ${degrees[3]}`);
  for (let i = 1; i < degrees.length; i++) assert.ok(degrees[i] < degrees[i - 1]);
});

test('red above, yellow on the guide, blue below', () => {
  const rig = make();
  // across the guide at its knot (410, 162)
  const red = at(rig, index(404, 140), 2), yellow = at(rig, index(410, 162), 2), blue = at(rig, index(428, 218), 2);
  assert.ok(red.r > red.g * 1.3 && red.r > red.b * 1.3, `red ${red.r},${red.g},${red.b}`);
  assert.ok(yellow.g > yellow.b * 1.4 && yellow.r > yellow.b * 1.4, `yellow ${yellow.r},${yellow.g},${yellow.b}`);
  assert.ok(blue.b > blue.r * 1.3, `blue ${blue.r},${blue.g},${blue.b}`);
});

test('only the band over the skyline is bound; everything else is as painted', () => {
  const rig = make();
  assert.ok(bound(rig).length > 500);
  for (const [x, y] of [[50, 50], [800, 500], [410, 320], [410, 20], [900, 100]])
    assert.equal(rig.bound[index(x, y)], 0, `${x},${y}`);
  for (const i of [index(50, 50), index(410, 320)]) {
    const p = at(rig, i, 7);
    assert.deepEqual([p.x, p.y, p.r, p.g, p.b, p.dx, p.dy, p.size, p.opacity],
      [rows.HX[i], rows.HY[i], 70, 78, 96, 10, 3, 1, 1]);
  }
});

test('stays near home, above the land, in range, with whole strokes', () => {
  const rig = make(), ids = bound(rig), out = {};
  for (let t = 0; t < 40; t += 0.7) {
    rig.begin(t, { x: 1 }, 1.6, () => 1);
    for (const i of ids) {
      rig.pose(i, out);
      assert.ok(Math.hypot(out.x - rows.HX[i], out.y - rows.HY[i]) < 10);
      assert.ok(!(rows.HX[i] > 408 && rows.HX[i] < 412) || out.y < 300);
      for (const v of [out.r, out.g, out.b]) assert.ok(v >= 0 && v <= 245);
      assert.ok(Math.abs(Math.hypot(out.dx, out.dy) - Math.hypot(10, 3)) < 1e-4);
      assert.ok(out.opacity > 0.9 && out.opacity < 1.1);
    }
  }
});

test('smooth at 60fps', () => {
  const rig = make(), ids = bound(rig).filter((_, k) => k % 37 === 0);
  for (const i of ids) {
    let last = at(rig, i, 0);
    for (let f = 1; f <= 600; f++) {
      const p = at(rig, i, f / 60);
      assert.ok(Math.hypot(p.x - last.x, p.y - last.y) < 0.2);
      for (const c of ['r', 'g', 'b']) assert.ok(Math.abs(p[c] - last[c]) < 6, `${c} jumps`);
      last = p;
    }
  }
});

test('the same after any seek', () => {
  const a = make(), b = make(), i = index(410, 162);
  for (let t = 0; t < 9; t += 0.1) at(a, i, t);
  assert.deepEqual(at(a, i, 12.34), at(b, i, 12.34));
});

test('shimmer is visible and local, not one global pulse', () => {
  const rig = make(), ids = bound(rig).filter(i => Math.abs(rows.HY[i] - 162) < 40 && Math.abs(rows.HX[i] - 410) < 200);
  const light = t => {
    rig.begin(t, 0, 1, still);
    return ids.map(i => {
      const p = rig.pose(i, {});
      return p.r + p.g + p.b;
    });
  };
  const a = light(3), b = light(6), change = b.map((v, k) => v - a[k]);
  assert.ok(change.some(v => v > 12), 'some brighten');
  assert.ok(change.some(v => v < -12), 'some subside');
});

test('gain 0 leaves the painting alone', () => {
  const p = at(make(), index(410, 162), 5, 0);
  assert.deepEqual([p.x, p.y, p.r, p.g, p.b, p.dx, p.dy], [rows.HX[index(410, 162)], rows.HY[index(410, 162)], 70, 78, 96, 10, 3]);
});
