import test from "node:test";
import assert from "node:assert/strict";
import { pictureField } from "../examples/living-painting/picture-field.js";
import { CLOUD, PERIOD } from "../examples/living-painting/picture-clouds.js";

// a white cloud in a blue sky, over dark green land
const rgb = new Uint8Array(480 * 360 * 3);
for (let y = 0, o = 0; y < 360; y++)
  for (let x = 0; x < 480; x++, o += 3)
    rgb.set(y >= 270 ? [70, 110, 50] : Math.hypot((x - 240) / 2, y - 120) < 60 ? [240, 236, 230] : [90, 150, 225], o);

const spec = (formation, physics) => ({
  kind: "clouds",
  line: 0.75,
  clouds: {
    ridge: [[0, 180], [320, 180]],
    blue: [[100, 150, 210], [130, 175, 220], [180, 205, 230]],
    formation,
    physics,
  },
});
const tower = { seed: 7, lobes: [[300, 300, 110, 90], [300, 200, 80, 80], [330, 130, 55, 50]] };
const shelf = { seed: 7, lobes: [[700, 160, 220, 40, 0.1], [1030, 170, 120, 45]] };

const cloudsOf = field => {
  const out = [];
  field.roles.forEach((role, i) => role === CLOUD && out.push([field.homes.x[i], field.homes.y[i]]));
  return out;
};
const share = (points, inside) => points.filter(inside).length / points.length;

test("only the cloud marks change, and they keep their keys", () => {
  const plain = pictureField(rgb, spec()), shaped = pictureField(rgb, spec(tower));
  assert.deepEqual(shaped.roles, plain.roles);
  const a = plain.frame(0), b = shaped.frame(0);
  assert.equal(b.n, a.n);
  assert.deepEqual(b.keys, a.keys);
  let moved = 0;
  for (let i = 0; i < a.n; i++) {
    if (plain.roles[i] === CLOUD) {
      moved += a.now.x[i] !== b.now.x[i];
      continue;
    }
    for (const f of ["x", "y", "r", "g", "b", "size", "seen"]) assert.equal(b.now[f][i], a.now[f][i]);
  }
  assert.ok(moved > 0);
});

test("each formation rests in its own shape, round the seam too, the same every time", () => {
  const high = cloudsOf(pictureField(rgb, spec(tower))), wide = cloudsOf(pictureField(rgb, spec(shelf)));
  assert.ok(high.length > 0);
  assert.ok(share(high, ([x, y]) => x > 160 && x < 440 && y > 50 && y < 420) > 0.97);
  assert.ok(share(wide, ([, y]) => y > 80 && y < 250) > 0.97);
  // (the lobe past the period's end comes round to the left)
  assert.ok(share(wide, ([x]) => x < 110) > 0.02);
  for (const [x, y] of [...high, ...wide]) assert.ok(x >= 0 && x < PERIOD && y >= 0 && y < 720);
  assert.deepEqual(cloudsOf(pictureField(rgb, spec(tower))), high);
});

test("the air carries the new shape, and every dab stays finite", () => {
  const field = pictureField(rgb, spec(tower, {}));
  field.frame(0);
  const moved = field.frame(3), x = moved.now.x.slice(0, moved.n), y = moved.now.y.slice(0, moved.n);
  for (const a of [x, y, moved.path.subarray(0, moved.n * 6), moved.now.r.subarray(0, moved.n)])
    assert.ok(a.every(Number.isFinite));
  field.setCloudMode("drift");
  const slid = field.frame(3);
  assert.ok(field.roles.some((role, i) => role === CLOUD && Math.hypot(slid.now.x[i] - x[i], slid.now.y[i] - y[i]) > 0.001));
});
