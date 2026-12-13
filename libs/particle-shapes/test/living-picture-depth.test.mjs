// The picture's depth planes (examples/living-painting/picture-depth.js). Synthetic scene only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { layeredPicture } from '../examples/living-painting/picture-depth.js';

const ROWS = ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here', 'id'];
// homes in 960 x 720: two marks per place (coarse, then fine); g holds the source row
const HOMES = [
  [480, 90], [486, 90], // sky: no geometry
  [480, 450], [486, 450], // below the ridge
  [150, 600], [156, 600], // inside the polygon
  [800, 660], [806, 660], // role 5
];
const ROLES = [1, 1, 3, 3, 3, 3, 5, 5];
const PLANES = [
  { name: 'sky', z: 0.45 },
  { name: 'hill', z: 0.3, ridge: [[100, 130], [200, 130]] },
  { name: 'tree', z: 0.15, poly: [[20, 170], [90, 170], [90, 230], [20, 230]] },
  { name: 'water', z: 0, roles: [5], ridge: [[0, 200], [320, 200]] },
];

function sceneOf() {
  const n = HOMES.length, places = 3;
  const now = Object.fromEntries(ROWS.map(k => [k, new Float32Array(n)]));
  const frame = {
    n, places, path: new Float32Array(n * 6), long: new Float32Array(n), keys: new Float32Array(n), now,
  };
  const strokes = [];
  return {
    strokes,
    roles: Uint8Array.from(ROLES),
    homes: { x: Float32Array.from(HOMES, h => h[0]), y: Float32Array.from(HOMES, h => h[1]) },
    ground: [1, 2, 3],
    wind: {},
    setStrokes: list => strokes.push(list),
    frame(t, dotsOnly = false) {
      HOMES.forEach(([x, y], i) => {
        const hx = (x - 480) / 400, hy = (y - 360) / 400, d = dotsOnly ? 0 : 0.01;
        for (let k = 0; k < places; k++) {
          frame.path[i * 6 + k * 2] = hx - d * (1 - k / 2);
          frame.path[i * 6 + k * 2 + 1] = hy;
        }
        frame.long[i] = d;
        frame.keys[i] = (i + 1) / 16;
        now.x[i] = hx; now.y[i] = hy; now.z[i] = 1;
        now.r[i] = 10; now.g[i] = i; now.b[i] = 30;
        now.size[i] = 2; now.seen[i] = 1; now.here[i] = 1;
      });
      return frame;
    },
  };
}
// the output row of each source row, by its key
const rowsOf = f => HOMES.map((_, i) => Array.from(f.keys.subarray(0, f.n)).indexOf((i + 1) / 16));
const xs = f => rowsOf(f).map(r => f.now.x[r]);
const ys = f => rowsOf(f).map(r => f.now.y[r]);

test('no planes: the scene itself', () => {
  const scene = sceneOf();
  assert.equal(layeredPicture(scene, {}), scene);
});

test('depth by geometry and role, far painted first, ties in source order', () => {
  const picture = layeredPicture(sceneOf(), { planes: PLANES });
  assert.deepEqual(Array.from(picture.depths), Array.from(Float32Array.from([0.45, 0.45, 0.3, 0.3, 0.15, 0.15, 0, 0])));
  const f = picture.frame(0);
  assert.deepEqual(rowsOf(f), [0, 1, 2, 3, 4, 5, 6, 7]);
});

test('the last matching plane wins', () => {
  const picture = layeredPicture(sceneOf(), { planes: [...PLANES, { name: 'front', z: 0.05 }] });
  assert.ok(picture.depths.every(z => z === Math.fround(0.05)));
});

test('near planes move farther than far ones; a plane moves as one; keys stay put', () => {
  const picture = layeredPicture(sceneOf(), { planes: PLANES });
  const a = picture.frame(0), x0 = xs(a), keys = Array.from(a.keys);
  const b = picture.frame(5), x1 = xs(b); // a quarter of the 20 s period
  assert.equal(a, b);
  assert.deepEqual(Array.from(b.keys), keys);
  const moved = x1.map((x, i) => x - x0[i]);
  for (const i of [0, 2, 4]) {
    // (the two marks of a place are 6 px apart: the dolly parts them by far less than a pixel)
    assert.ok(Math.abs(moved[i] - moved[i + 1]) < 1e-4, `plane at row ${i} moves as a unit`);
  }
  // (sideways travel alone: the dolly's share is taken out by measuring from the centre column)
  assert.ok(moved[2] > moved[0], 'hill over sky');
  assert.ok(Math.abs(moved[6]) > Math.abs(moved[0]), 'water over sky');
  for (let i = 0; i < b.n; i++) {
    assert.equal(b.now.x[i], b.path[i * 6 + 4]);
    assert.equal(b.now.y[i], b.path[i * 6 + 5]);
  }
});

test('parallax is overscanned; still is not, and depth order holds', () => {
  const picture = layeredPicture(sceneOf(), { planes: PLANES });
  const wide = picture.frame(0);
  assert.ok(wide.now.size[0] > 2 * 1.021 && wide.now.size[0] < 2 * 1.03);
  for (const t of [0, 5, 11]) {
    const f = picture.frame(t, false, 'still');
    assert.deepEqual(rowsOf(f), [0, 1, 2, 3, 4, 5, 6, 7]);
    HOMES.forEach(([x, y], i) => {
      assert.ok(Math.abs(xs(f)[i] - (x - 480) / 400) < 1e-6);
      assert.ok(Math.abs(ys(f)[i] - (y - 360) / 400) < 1e-6);
    });
    assert.equal(f.now.size[0], 2);
  }
});

test('dots have no tails', () => {
  const f = layeredPicture(sceneOf(), { planes: PLANES }).frame(5, true);
  for (let i = 0; i < f.n; i++) {
    assert.equal(f.long[i], 0);
    assert.equal(f.path[i * 6], f.now.x[i]);
    assert.equal(f.path[i * 6 + 1], f.now.y[i]);
  }
});

test('the layers diagnostic tints by depth in place, and leaves no colour behind', () => {
  const picture = layeredPicture(sceneOf(), { planes: PLANES });
  const still = picture.frame(3, false, 'still'), x = xs(still);
  const f = picture.frame(3, false, 'layers');
  assert.deepEqual(xs(f), x);
  const reds = [0, 2, 4, 6].map(r => f.now.r[r]);
  for (let i = 1; i < 4; i++) assert.ok(reds[i] > reds[i - 1], 'warmer toward the front');
  assert.ok(f.now.b[0] > f.now.b[6], 'cooler toward the back');
  for (const mode of ['still', 'parallax']) {
    const g = picture.frame(3, false, mode);
    for (let i = 0; i < g.n; i++) assert.deepEqual([g.now.r[i], g.now.b[i]], [10, 30]);
  }
});

test('wind, strokes and ground pass through', () => {
  const scene = sceneOf(), picture = layeredPicture(scene, { planes: PLANES }), list = [];
  picture.setStrokes(list);
  assert.equal(scene.strokes[0], list);
  assert.equal(picture.wind, scene.wind);
  assert.equal(picture.ground, scene.ground);
});
