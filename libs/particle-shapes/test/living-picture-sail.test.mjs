// The painted sailboat inside the picture field. Synthetic pictures only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { sailing, HULL, CANVAS } from '../examples/living-painting/sailing.js';
import { CLOUD, SKYBED } from '../examples/living-painting/picture-clouds.js';

const BLUE = [[60, 130, 220], [100, 170, 230], [140, 195, 240]];
const BOAT = {
  pivot: [480, 500],
  rigid: [[[390, 470], [570, 470], [540, 520], [420, 520]], [[476, 180], [486, 180], [486, 470], [476, 470]]],
  cloth: [[[490, 200], [600, 440], [490, 440]]],
};
const boat = sailing(BOAT);
// (blue sky, teal sea from 430 down, a red sail, a yellow mast, a brown hull)
const PICTURE = new Uint8Array(480 * 360 * 3);
for (let y = 0; y < 360; y++)
  for (let x = 0; x < 480; x++) {
    const X = x * 2 + 1, Y = y * 2 + 1, part = boat.role(X, Y);
    PICTURE.set(part === CANVAS ? [220, 60, 50] : part === HULL ? (Y < 470 ? [230, 200, 60] : [110, 70, 50])
      : Y < 430 ? BLUE[1] : [40, 130, 150], (y * 480 + x) * 3);
  }
const SPEC = { kind: 'sail', line: 0.6, sailboat: BOAT, breeze: { crossing: 6, period: 13, strength: 1 } };
const CLOUDY = { ...SPEC, clouds: { ridge: [[0, 143], [320, 143]], speed: 7, blue: BLUE, contrast: 70 } };
const rowsWhere = (field, keep) => [...field.roles.keys()].filter(keep);
const copy = f => ({ n: f.n, path: f.path.slice(0, f.n * 6), seen: f.now.seen.slice(0, f.n) });
// (page px of the middle of row i)
const mx = (f, i) => f.path[i * 6 + 2] * 400 + 480, my = (f, i) => f.path[i * 6 + 3] * 400 + 360;

test('every painted mark of the boat is the boat, over sky and sail alike', () => {
  for (const spec of [SPEC, CLOUDY]) {
    const field = pictureField(PICTURE, spec), { x, y } = field.homes;
    let hull = 0, cloth = 0;
    field.roles.forEach((role, i) => {
      // (the sky laid anew behind everything stays sky)
      if (role === SKYBED) return;
      // (homes are Float32: leave the very edges alone)
      const part = boat.role(x[i], y[i]);
      if ([-0.01, 0.01].some(d => boat.role(x[i] + d, y[i] + d) !== part)) return;
      if (part) {
        assert.equal(role, part);
        if (part === HULL) hull++;
        else cloth++;
      } else assert.ok(role !== HULL && role !== CANVAS);
    });
    assert.ok(hull > 100 && cloth > 100, `hull ${hull}, cloth ${cloth}`);
  }
});

test('asked to, real cloud is laid behind the sails, in sky paint, and travels', () => {
  // (the same ship, under one solid ivory cloud)
  const IVORY = [240, 235, 220], picture = PICTURE.slice();
  for (let y = 0; y < 215; y++)
    for (let x = 0; x < 480; x++)
      if (!boat.role(x * 2 + 1, y * 2 + 1)) picture.set(IVORY, (y * 480 + x) * 3);
  const plain = pictureField(picture, CLOUDY),
    filled = pictureField(picture, { ...CLOUDY, sailboat: { ...BOAT, fillClouds: true } }),
    from = plain.roles.length, { x, y } = filled.homes,
    added = rowsWhere(filled, i => i >= from);
  assert.ok(added.length > 100, `added ${added.length}`);
  assert.deepEqual(filled.roles.subarray(0, from), plain.roles);
  assert.ok(added.some(i => boat.role(x[i], y[i]) === CANVAS));

  const a = filled.frame(1), r = a.now.r.slice(), g = a.now.g.slice(), b = a.now.b.slice(),
    before = added.map(i => mx(a, i));
  for (const i of added) {
    assert.equal(filled.roles[i], CLOUD);
    assert.ok(boat.role(x[i], y[i]), `row ${i} is not behind the boat`);
    // (ivory, give or take the dab's own tone: never the red of the sail)
    assert.ok(r[i] > 200 && g[i] > 200 && b[i] > 180, `paint ${r[i]} ${g[i]} ${b[i]}`);
  }
  const later = filled.frame(5),
    travelled = added.filter((i, j) => Math.abs(mx(later, i) - before[j]) > 10);
  assert.ok(travelled.length > added.length * 0.9, `travelled ${travelled.length} of ${added.length}`);
});

test('the hull rides the water without drifting from its mooring', () => {
  const field = pictureField(PICTURE, SPEC), { x, y } = field.homes,
    rows = rowsWhere(field, i => field.roles[i] === HULL && y[i] > 470);
  for (let t = 0; t < 26; t += 0.5) {
    const f = field.frame(t);
    for (const i of rows) {
      assert.ok(Math.abs(mx(f, i) - x[i]) < 3, `x at ${t}`);
      assert.ok(Math.abs(my(f, i) - y[i]) < 9, `y at ${t}`);
    }
  }
});

test('any time may be sought, and dots sit where the strokes do', () => {
  const field = pictureField(PICTURE, SPEC), first = copy(field.frame(5));
  field.frame(19);
  assert.deepEqual(copy(field.frame(5)), first);
  const dots = field.frame(5, true);
  for (const i of rowsWhere(field, i => field.roles[i] === HULL || field.roles[i] === CANVAS)) {
    assert.ok(Math.abs(dots.now.x[i] - first.path[i * 6 + 2]) < 1e-5);
    assert.ok(Math.abs(dots.now.y[i] - first.path[i * 6 + 3]) < 1e-5);
  }
});
