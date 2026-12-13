import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';

const SW = 480, SH = 360;
// (a dark blue canvas, with discs painted on it, given in 960 x 720)
const picture = (discs = []) => {
  const rgb = new Uint8ClampedArray(SW * SH * 3);
  for (let y = 0; y < SH; y++)
    for (let x = 0; x < SW; x++) {
      const hit = discs.find(([cx, cy, r]) => Math.hypot(x * 2 + 1 - cx, y * 2 + 1 - cy) <= r);
      rgb.set(hit ? hit[3] : [20, 34, 70], (y * SW + x) * 3);
    }
  return rgb;
};
// (every mark's centre at a time, copied out of the reused frame)
const at = (scene, t) => {
  const { n, now } = scene.frame(t, true);
  return {
    n,
    x: Array.from({ length: n }, (_, i) => now.x[i] * 400 + 480),
    y: Array.from({ length: n }, (_, i) => now.y[i] * 400 + 360),
    size: Array.from(now.size.subarray(0, n))
  };
};
const near = (scene, x, y, r) =>
  [...scene.roles.keys()].filter(i => Math.hypot(scene.homes.x[i] - x, scene.homes.y[i] - y) < r);
const mean = list => list.reduce((s, v) => s + v, 0) / list.length;
const drift = (a, b) => Math.max(...a.x.map((x, i) => Math.hypot(b.x[i] - x, b.y[i] - a.y[i])));

const warm = [500, 311, 50, [255, 215, 150]];

for (const [name, disc] of [['given', { center: [500, 311], tilt: -0.52, squash: 0.48 }], ['estimated', undefined]])
  test(`spiral with a ${name} centre turns counterclockwise, above and below the line`, () => {
    const scene = pictureField(picture([warm]), { kind: 'spiral', line: 0.6, disc }),
      a = at(scene, 0), b = at(scene, 2),
      move = (x, y, key) => mean(near(scene, x, y, 14).filter(i => i < 13000).map(i => b[key][i] - a[key][i])),
      c = Math.cos(-0.52), s = Math.sin(-0.52);
    assert.ok(move(500 + 220 * c, 311 + 220 * s, 'y') < -5, 'right tip goes up');
    assert.ok(move(500 - 220 * c, 311 - 220 * s, 'y') > 5, 'left tip goes down');
    // (below the old horizontal cut, on the near side of the disc)
    assert.ok(move(500 - 400 * 0.48 * s, 311 + 400 * 0.48 * c, 'x') > 8, 'near side turns');
    assert.ok([...scene.roles].every(role => role === 7 || role === 25));
  });

const lake = [[200, 500], [760, 500], [700, 660], [260, 660]];
const inside = (x, y) => y > 500 && y < 660 && x > 200 + (y - 500) * 0.375 && x < 760 - (y - 500) * 0.375;
const moon = [800, 110, 45];
const sky = () => picture([
  [161, 101, 3, [235, 240, 255]],
  [521, 81, 3, [255, 225, 180]],
  [...moon, [250, 245, 215]],
  [481, 581, 30, [240, 235, 210]]
]);
const moonlit = extra => pictureField(sky(), {
  kind: 'stars', line: 0.65, moon, skyline: [[0, 420], [960, 420]], ...extra
});

test('water lies only inside the lake and never leaves it, bright reflection included', () => {
  const scene = moonlit({ lake }), water = [...scene.roles.keys()].filter(i => scene.roles[i] === 5);
  assert.ok(water.length > 1000);
  scene.roles.forEach((role, i) => assert.equal(role === 5, inside(scene.homes.x[i], scene.homes.y[i])));
  const first = at(scene, 0);
  let moved = 0;
  for (const t of [0.7, 2.3, 9.1]) {
    // (both ends and the middle of every stroke)
    const { path } = scene.frame(t);
    for (const i of water)
      for (let q = i * 6; q < i * 6 + 6; q += 2)
        assert.ok(inside(path[q] * 400 + 480, path[q + 1] * 400 + 360));
    const later = at(scene, t);
    for (const i of water) {
      assert.ok(inside(later.x[i], later.y[i]));
      moved = Math.max(moved, Math.abs(later.x[i] - first.x[i]));
    }
  }
  assert.ok(moved > 1.5, 'ripples move');
});

test('stars are the painted ones, not the moon; nothing floats; the land holds', () => {
  const scene = moonlit({ lake }), stars = [...scene.roles.keys()].filter(i => scene.roles[i] === 26),
    { x, y } = scene.homes;
  assert.equal(stars.length, 2);
  for (const [sx, sy] of [[161, 101], [521, 81]])
    assert.ok(stars.some(i => Math.hypot(x[i] - sx, y[i] - sy) < 5));
  assert.ok(!scene.roles.includes(9));
  const a = at(scene, 0), b = at(scene, 1.3);
  assert.ok([0.6, 1.3, 2.9].some(t => {
    const later = at(scene, t);
    return stars.some(i => Math.abs(a.size[i] - later.size[i]) > 0.05);
  }), 'twinkles');
  scene.roles.forEach((role, i) => {
    if (role !== 5) assert.ok(Math.hypot(b.x[i] - a.x[i], b.y[i] - a.y[i]) <= 0.31);
    if (role !== 5) assert.ok(Math.hypot(a.x[i] - x[i], a.y[i] - y[i]) <= 0.16);
  });
});

test('stars with no guide leave all water off', () => {
  assert.ok(!pictureField(sky(), { kind: 'stars', line: 0.65 }).roles.includes(5));
});

test('lanterns leave only the source dabs, all but still', () => {
  const scene = pictureField(picture([warm]), { kind: 'lights', line: 0.6, lanterns: [[500, 300]] });
  assert.equal(scene.roles.length, 44000);
  assert.ok(scene.roles.every(role => role === 0));
  const a = at(scene, 0);
  scene.roles.forEach((_, i) =>
    assert.ok(Math.hypot(a.x[i] - scene.homes.x[i], a.y[i] - scene.homes.y[i]) <= 0.19));
  assert.ok(drift(a, at(scene, 3)) <= 0.37);
});
