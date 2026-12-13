import { test } from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { CLOAK, SMOKE, FIGURE } from '../examples/living-painting/mantle.js';

const UNDERPAINT = 23, SKY = 1;
const rgb = new Uint8Array(480 * 360 * 3);
for (let y = 0, o = 0; y < 360; y++)
  for (let x = 0; x < 480; x++, o += 3) rgb.set(y < 200 ? [150, 185, 225] : [150, 160, 60], o);

const box = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const mantle = {
  cloak: box(250, 300, 520, 600), figure: box(486, 280, 560, 650), smoke: box(690, 120, 760, 270),
  pin: [470, 310], hem: [[260, 590], [250, 450], [270, 340]], chimney: [710, 270]
};
const plain = { kind: 'grass', line: 0.6, breeze: { strength: 1 } };
const spec = { ...plain, mantle };

const roleRows = (field, role) => [...field.roles.keys()].filter(i => field.roles[i] === role);
const snap = (field, t, still) => {
  const f = field.frame(t, still);
  return { n: f.n, x: f.now.x.slice(0, f.n), y: f.now.y.slice(0, f.n), z: f.now.z.slice(0, f.n),
    seen: f.now.seen.slice(0, f.n), path: f.path.slice(0, f.n * 6), keys: f.keys.slice(0, f.n) };
};
// (furthest any of these strokes' middles lies from where it was painted, px)
const travel = (field, s, rows) => Math.max(...rows.map(i =>
  Math.hypot(s.path[i * 6 + 2] * 400 + 480 - field.homes.x[i], s.path[i * 6 + 3] * 400 + 360 - field.homes.y[i])));

test('mantle roles, added marks, underpaint and unique keys', () => {
  const field = pictureField(rgb, spec), s = snap(field, 3);
  const cloak = roleRows(field, CLOAK), smoke = roleRows(field, SMOKE), under = roleRows(field, UNDERPAINT);
  assert.ok(roleRows(field, FIGURE).length);
  assert.equal(roleRows(field, SKY).length, 0);
  assert.equal(under.length, cloak.length + smoke.length - 2200 - 400);
  assert.equal(s.n, field.roles.length);
  assert.equal(new Set(s.keys).size, s.n);
  for (const i of under) assert.equal(s.z[i], 1.5);
});

test('cloak waves but is pinned, smoke climbs, figure and underpaint hold', () => {
  const field = pictureField(rgb, spec);
  const cloak = roleRows(field, CLOAK), smoke = roleRows(field, SMOKE);
  const pinned = cloak.filter(i => Math.hypot(field.homes.x[i] - 470, field.homes.y[i] - 310) < 12);
  assert.ok(pinned.length);
  let waved = 0, climbed = 0;
  for (const t of [1, 2.5, 4, 8]) {
    const s = snap(field, t);
    waved = Math.max(waved, travel(field, s, cloak));
    climbed = Math.max(climbed, travel(field, s, smoke));
    assert.ok(travel(field, s, pinned) < 1.5);
    assert.ok(travel(field, s, roleRows(field, FIGURE)) < 1);
    assert.ok(travel(field, s, roleRows(field, UNDERPAINT)) < 1);
  }
  assert.ok(waved > 5);
  assert.ok(climbed > 40);
});

test('dots and strokes agree about centres', () => {
  const field = pictureField(rgb, spec), a = snap(field, 2.5), b = snap(field, 2.5, true);
  for (let i = 0; i < a.n; i++) {
    if (field.roles[i] < CLOAK) continue;
    // (the stroke's middle is at path point 1; a still dot sits there)
    assert.ok(Math.abs(a.path[i * 6 + 2] - b.x[i]) < 1e-5);
    assert.ok(Math.abs(a.path[i * 6 + 3] - b.y[i]) < 1e-5);
  }
});

test('boughs need a breeze, and without either option nothing changes', () => {
  const boughs = [[100, 100, 300, 120, 60]];
  const base = snap(pictureField(rgb, plain), 4);
  assert.deepEqual(snap(pictureField(rgb, { ...plain, boughs: undefined, mantle: undefined }), 4), base);
  const calm = { kind: 'grass', line: 0.6 };
  assert.deepEqual(snap(pictureField(rgb, { ...calm, boughs }), 4), snap(pictureField(rgb, calm), 4));
  const bent = snap(pictureField(rgb, { ...plain, boughs }), 4);
  assert.equal(bent.n, base.n);
  assert.notDeepEqual(bent.x, base.x);
});
