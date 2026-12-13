// The travelling cloud bank (examples/living-painting/picture-clouds.js). Synthetic picture only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { layeredPicture } from '../examples/living-painting/picture-depth.js';
import { CLOUD, SKYBED, PERIOD } from '../examples/living-painting/picture-clouds.js';

const BLUE = [[60, 130, 220], [100, 170, 230], [140, 195, 240]];
const SPEC = {
  kind: 'clouds', line: 0.75,
  clouds: { ridge: [[0, 100], [320, 100]], speed: 8, blue: BLUE, z: 0.38, contrast: 70 },
};
// (480 x 360: a cloud about page (400, 150), lit warm above and mauve below; one lone sparkle)
function picture() {
  const rgb = new Uint8Array(480 * 360 * 3);
  for (let y = 0; y < 360; y++)
    for (let x = 0; x < 480; x++) {
      const px = x * 2, py = y * 2;
      let c = py < 300 ? BLUE[1] : [60, 110, 50];
      if (((px - 400) / 110) ** 2 + ((py - 150) / 60) ** 2 <= 1) c = py < 150 ? [250, 225, 200] : [170, 150, 180];
      if (x === 350 && y === 60) c = [255, 255, 255];
      rgb.set(c, (y * 480 + x) * 3);
    }
  return rgb;
}
const RGB = picture(), UNDER = 13000;
const headX = (f, i) => f.now.x[i] * 400 + 480, headY = (f, i) => f.now.y[i] * 400 + 360;
const rowsWhere = (field, keep) => {
  const rows = [];
  for (let i = 0; i < field.roles.length; i++) if (keep(i)) rows.push(i);
  return rows;
};
const inCloud = field => rowsWhere(field, i => field.roles[i] === CLOUD && field.homes.x[i] > 280 && field.homes.x[i] < 520);
const mean = (f, rows) => rows.reduce((s, i) => s + headX(f, i), 0) / rows.length;

test('the whole cloud travels 8 px a second, broad and fine dabs alike', () => {
  const field = pictureField(RGB, SPEC), rows = inCloud(field);
  const coarse = rows.filter(i => i < UNDER), fine = rows.filter(i => i >= UNDER);
  assert.ok(coarse.length > 100 && fine.length > 100);
  const a = field.frame(0), a0 = [mean(a, coarse), mean(a, fine)];
  const b = field.frame(8), a1 = [mean(b, coarse), mean(b, fine)];
  for (let j = 0; j < 2; j++) assert.ok(Math.abs(a1[j] - a0[j] - 64) < 4, `moved ${a1[j] - a0[j]}`);
  for (const i of rows) assert.ok(b.now.seen[i] > 0.7, 'no fading on the way');
});

test('once it has passed, only blue is left, with no holes; a lone sparkle makes no cloud', () => {
  const field = pictureField(RGB, SPEC), f = field.frame(30); // 240 px on
  let seen = 0;
  for (let i = 0; i < f.n; i++) {
    const x = headX(f, i), y = headY(f, i);
    if (x < 300 || x > 500 || y < 100 || y > 200 || f.now.seen[i] === 0) continue;
    assert.ok(f.now.b[i] - f.now.r[i] > 70, `not blue at ${x}, ${y}`);
    seen++;
  }
  assert.ok(seen > 200);
  for (let x = 300; x <= 500; x += 12)
    for (let y = 100; y <= 200; y += 12) {
      let near = false;
      for (let i = 0; i < f.n && !near; i++)
        near = field.roles[i] === SKYBED && Math.hypot(headX(f, i) - x, headY(f, i) - y) < 12;
      assert.ok(near, `hole at ${x}, ${y}`);
    }
  assert.equal(rowsWhere(field, i => field.roles[i] === CLOUD && Math.hypot(field.homes.x[i] - 701, field.homes.y[i] - 121) < 8).length, 0);
});

test('one bank: forward only, through the wrap, which happens out of sight', () => {
  const field = pictureField(RGB, SPEC), rows = inCloud(field).filter((_, j) => j % 40 === 0);
  let f = field.frame(0);
  const last = rows.map(i => headX(f, i)), gaps = rows.map(i => headX(f, i) - headX(f, rows[0]));
  let wraps = 0;
  for (let t = 1; t <= 140; t++) {
    f = field.frame(t);
    rows.forEach((i, j) => {
      const x = headX(f, i);
      let step = x - last[j];
      if (step < 0) {
        assert.ok(last[j] > 960 && x < 0, `wrapped in view: ${last[j]} -> ${x}`);
        step += PERIOD;
        wraps++;
      }
      assert.ok(step > 6 && step < 10, `step ${step}`);
      last[j] = x;
    });
  }
  assert.ok(wraps >= rows.length);
  rows.forEach((i, j) => {
    const gap = headX(f, i) - headX(f, rows[0]) - gaps[j];
    assert.ok(Math.abs(gap - Math.round(gap / PERIOD) * PERIOD) < 8, 'keeps its place in the bank');
  });
});

test('the bed keeps no negative of a large cloud', () => {
  const rgb = picture();
  for (let y = 0; y < 150; y++)
    for (let x = 0; x < 480; x++)
      if (((x * 2 - 300) / 180) ** 2 + ((y * 2 - 150) / 100) ** 2 <= 1) rgb.set([240, 225, 215], (y * 480 + x) * 3);
  const field = pictureField(rgb, SPEC);
  // (only the reused marks, not the extra bed laid under them)
  const within = cx => rowsWhere(field, i => i < UNDER + 31000 && field.roles[i] === SKYBED &&
    ((field.homes.x[i] - cx) / 150) ** 2 + ((field.homes.y[i] - 150) / 80) ** 2 <= 1).length;
  const old = within(300), clear = within(750);
  assert.ok(clear > 500);
  assert.ok(Math.abs(old / clear - 1) < 0.1, `${old} where the cloud was, ${clear} beside it`);
});

test('tree tops and roofs at the skyline do not sail off with the cloud', () => {
  const rgb = picture(), dark = [[50, 70, 40], [90, 60, 45]];
  // (a cream cloud down to the skyline, with a tree and a roof standing 16 px above it)
  for (let y = 110; y < 150; y++)
    for (let x = 100; x < 300; x++) rgb.set(y < 142 ? [245, 225, 205] : dark[x < 200 ? 0 : 1], (y * 480 + x) * 3);
  const spec = { ...SPEC, clouds: { ...SPEC.clouds, clearance: 30 } };
  const leaked = field => rowsWhere(field, i => field.roles[i] === CLOUD && field.homes.y[i] >= 284 &&
    field.homes.y[i] < 300 && field.homes.x[i] >= 200 && field.homes.x[i] < 600).length;
  assert.ok(leaked(pictureField(rgb, SPEC)) > 0, 'the synthetic skyline does leak unguarded');
  const field = pictureField(rgb, spec);
  assert.equal(leaked(field), 0);
  assert.ok(rowsWhere(field, i => field.roles[i] === CLOUD && field.homes.y[i] < 280).length > 200);
});

test('roles and depths; the ground keeps its place', () => {
  const field = pictureField(RGB, SPEC), layered = layeredPicture(field, SPEC);
  assert.notEqual(layered, field);
  for (let i = 0; i < field.roles.length; i++) {
    const role = field.roles[i];
    assert.notEqual(role, 1, 'no old sky flow is left');
    if (role === CLOUD) assert.equal(layered.depths[i], Math.fround(0.38));
    if (role === SKYBED) assert.equal(layered.depths[i], Math.fround(0.45));
    if (field.homes.y[i] >= 300) assert.ok(role !== CLOUD && role !== SKYBED);
  }
});

test('deterministic, stable keys, and dots lie at the strokes’ centres', () => {
  const a = pictureField(RGB, SPEC), b = pictureField(RGB, SPEC);
  const fa = a.frame(7), fb = b.frame(7);
  assert.equal(fa.n, fb.n);
  assert.deepEqual(fa.path, fb.path);
  const keys = fa.keys.slice(), n = fa.n, xs = fa.now.x.slice(), tails = fa.path.slice();
  const dots = a.frame(7, true);
  assert.equal(dots.n, n);
  assert.deepEqual(dots.keys, keys);
  for (const i of inCloud(a)) assert.ok(Math.abs(dots.now.x[i] * 2 - xs[i] - tails[i * 6]) < 1e-5);
});

test('drawn wind hurries the whole bank forward', () => {
  const run = strokes => {
    const field = pictureField(RGB, SPEC), rows = inCloud(field);
    field.setStrokes(strokes);
    let f = field.frame(0);
    const x0 = mean(f, rows);
    for (let t = 1; t <= 40; t++) f = field.frame(t / 10);
    return mean(f, rows) - x0;
  };
  const calm = run([]), windy = run([{ points: [[0, 0.2], [1, 0.2]] }]);
  assert.ok(windy > calm + 2, `${windy} against ${calm}`);
});
