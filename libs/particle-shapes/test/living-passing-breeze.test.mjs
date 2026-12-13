// The one passing gust (examples/living-painting/passing-breeze.js). Synthetic pictures only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { passingBreeze } from '../examples/living-painting/passing-breeze.js';
import { CLOUD } from '../examples/living-painting/picture-clouds.js';

const GRASS = 2, TREE = 10, TRUNK = 11, UNDER = 13000;
const BLUE = [[60, 130, 220], [100, 170, 230], [140, 195, 240]];
const paint = colour => {
  const rgb = new Uint8Array(480 * 360 * 3);
  for (let y = 0; y < 360; y++)
    for (let x = 0; x < 480; x++) rgb.set(colour(x * 2, y * 2), (y * 480 + x) * 3);
  return rgb;
};
// (blue sky, gold wheat from 430 down, one olive crown on a brown stem)
const MEADOW = paint((x, y) => {
  if (Math.abs(x - 200) < 8 && y > 300 && y < 390) return [110, 75, 55];
  if (((x - 200) / 80) ** 2 + ((y - 300) / 90) ** 2 <= 1) return [110, 125, 50];
  return y < 430 ? BLUE[1] : [200, 170, 70];
});
const BREEZE = { crossing: 6, period: 13, strength: 1, chaff: 18 };
const SPEC = {
  kind: 'grass', line: 0.6, grassEdge: [[0, 500], [960, 500]], crowns: [[200, 300, 80, 90]], breeze: BREEZE,
};
const wind = passingBreeze(BREEZE);
const copy = f => ({ n: f.n, path: f.path.slice(0, f.n * 6), seen: f.now.seen.slice(0, f.n) });
// (page px of point p (0 tail, 1 middle, 2 head) of row i)
const px = (f, i, p) => f.path[i * 6 + p * 2] * 400 + 480, py = (f, i, p) => f.path[i * 6 + p * 2 + 1] * 400 + 360;
const rowsWhere = (field, keep) => [...field.roles.keys()].filter(keep);
const mean = (rows, of) => rows.reduce((s, i) => s + of(i), 0) / rows.length;

test('one crest crosses left to right, top first, and rests between', () => {
  const crest = (b, x, y) => {
    let best = 0, at = 0;
    for (let t = 0; t < 13; t += 0.02) {
      const v = b.sample(x, y, t);
      if (v > best) [best, at] = [v, t];
    }
    assert.ok(best > 0.999);
    return at;
  };
  const left = crest(wind, 0, 0), mid = crest(wind, 480, 0), right = crest(wind, 960, 0), foot = crest(wind, 0, 720);
  assert.ok(Math.abs(left - 1) < 0.05);
  assert.ok(Math.abs(mid - 4) < 0.3 && Math.abs(right - 7) < 0.3);
  assert.ok(Math.abs(foot - left - 1.7) < 0.3);
  assert.ok(crest(passingBreeze({ ...BREEZE, crossing: 9 }), 960, 0) > right + 2);
  assert.equal(wind.sample(0, 0, 6), 0);
  assert.ok(Math.abs(wind.sample(300, 200, 2.5) - wind.sample(300, 200, 15.5)) < 1e-9);
  assert.ok(Math.abs(wind.sample(300, 200, 3, 0.5) - wind.sample(300, 200, 2.5)) < 1e-9);
  for (let t = 0, last = wind.sample(300, 200, 0); t < 26; t += 0.01) {
    const v = wind.sample(300, 200, t);
    assert.ok(v >= 0 && v <= 1 && Math.abs(v - last) < 0.02);
    last = v;
  }
});

test('any time may be sought, and setting the strength reseeds nothing', () => {
  const field = pictureField(MEADOW, SPEC), homes = field.homes.x.slice(), first = copy(field.frame(5));
  field.frame(19);
  assert.deepEqual(copy(field.frame(5)), first);
  field.setBreeze(0);
  const calm = copy(field.frame(5));
  assert.notDeepEqual(calm, first);
  assert.deepEqual(copy(pictureField(MEADOW, { ...SPEC, breeze: { ...BREEZE, strength: 0 } }).frame(5)), calm);
  field.setBreeze(1);
  assert.deepEqual(copy(field.frame(5)), first);
  assert.deepEqual(field.homes.x, homes);
});

test('without a breeze, asking for one changes nothing', () => {
  const { breeze, ...plain } = SPEC, field = pictureField(MEADOW, plain), before = copy(field.frame(4));
  field.setBreeze(1.6);
  assert.deepEqual(copy(field.frame(4)), before);
});

test('wheat leans from its roots, the tip furthest; dots sit at the middle', () => {
  const field = pictureField(MEADOW, SPEC), t = wind.arrival(480, 600) + 0.3;
  field.setBreeze(0);
  const calm = copy(field.frame(t));
  const rows = rowsWhere(field, i => field.roles[i] === GRASS && Math.abs(field.homes.x[i] - 480) < 80 &&
    field.homes.y[i] > 560 && field.homes.y[i] < 640 &&
    Math.hypot(px(calm, i, 2) - px(calm, i, 0), py(calm, i, 2) - py(calm, i, 0)) > 6 &&
    py(calm, i, 0) - py(calm, i, 2) > 5);
  assert.ok(rows.length > 40);
  const moved = gain => {
    field.setBreeze(gain);
    const f = field.frame(t);
    return [0, 1, 2].map(p => mean(rows, i => px(f, i, p) - px(calm, i, p)));
  };
  const [root, joint, tip] = moved(1), strong = moved(1.6);
  assert.ok(Math.abs(root) < 0.1, `root ${root}`);
  assert.ok(joint > 0.8 && tip > joint * 2 && tip > 3 && tip < 10, `joint ${joint}, tip ${tip}`);
  assert.ok(strong[2] > tip + 1);
  field.setBreeze(1);
  const f = copy(field.frame(t)), dots = field.frame(t, true);
  for (const i of rows.slice(0, 20)) assert.ok(Math.abs(dots.now.x[i] - f.path[i * 6 + 2]) < 1e-5);
});

test('the crown sways right with the gust while its trunk holds', () => {
  const field = pictureField(MEADOW, SPEC), t = wind.arrival(200, 300) + 0.35;
  const leaves = rowsWhere(field, i => field.roles[i] === TREE && field.homes.y[i] < 280),
    wood = rowsWhere(field, i => field.roles[i] === TRUNK);
  assert.ok(leaves.length > 100 && wood.length > 20);
  field.setBreeze(0);
  const calm = copy(field.frame(t));
  field.setBreeze(1);
  const f = field.frame(t);
  const sway = mean(leaves, i => px(f, i, 1) - px(calm, i, 1));
  assert.ok(sway > 2.5 && sway < 6.5, `sway ${sway}`);
  for (const i of wood) assert.ok(Math.abs(px(f, i, 1) - px(calm, i, 1)) < 0.01);
});

test('a few golden specks lift off, drift right, and come home', () => {
  const field = pictureField(MEADOW, SPEC), away = new Set();
  for (let t = 0; t < 13; t += 0.25) {
    const f = field.frame(t);
    for (let i = UNDER; i < f.n; i++)
      // (not the sky, whose own marks run along their streams)
      if (field.homes.y[i] > 440 && px(f, i, 1) - field.homes.x[i] > 20 && f.now.seen[i] > 0.1) away.add(i);
  }
  assert.ok(away.size > 5 && away.size <= 18, `${away.size}`);
  for (const i of away) {
    const f = field.frame(wind.arrival(field.homes.x[i], field.homes.y[i]) + 8);
    assert.ok(Math.abs(px(f, i, 1) - field.homes.x[i]) < 2 && f.now.seen[i] > 0.8);
  }
});

test('a travelling cloud catches the gust and never turns back', () => {
  const sky = paint((x, y) => (((x - 400) / 110) ** 2 + ((y - 150) / 60) ** 2 <= 1 ? [250, 225, 200]
    : y < 300 ? BLUE[1] : [60, 110, 50]));
  const spec = {
    kind: 'clouds', line: 0.75, breeze: { ...BREEZE, strength: 1.6 },
    clouds: { ridge: [[0, 100], [320, 100]], speed: 7, blue: BLUE, contrast: 70 },
  };
  const field = pictureField(sky, spec);
  const rows = rowsWhere(field, i => field.roles[i] === CLOUD && field.homes.x[i] > 300 && field.homes.x[i] < 500)
    .filter((_, j) => j % 25 === 0);
  let f = field.frame(0);
  const last = rows.map(i => px(f, i, 1));
  for (let t = 0.25; t <= 26; t += 0.25) {
    f = field.frame(t);
    rows.forEach((i, j) => {
      const x = px(f, i, 1);
      assert.ok(x > last[j], `turned back at ${t}`);
      last[j] = x;
    });
  }
  const t = wind.arrival(450, 150), blown = mean(rows, i => px(field.frame(t), i, 1));
  field.setBreeze(0);
  const calm = field.frame(t), caught = blown - mean(rows, i => px(calm, i, 1));
  assert.ok(caught > 3 && caught < 7, `caught ${caught}`);
});
