import test from 'node:test';
import assert from 'node:assert/strict';
import { atmosphere } from '../examples/living-painting/atmosphere.js';

const COUNT = 44010;
const make = marks => {
  const f = () => new Float32Array(COUNT),
    rows = { HX: f(), HY: f(), CL: new Uint8Array(COUNT).fill(15), CR: f(), CG: f(), CB: f(), KEY: f(),
      SZ: f(), LN: f(), TX: f(), TY: f(), AL: f() };
  for (const [i, x, y, role = 1, rgb = [90, 130, 200]] of marks) {
    rows.HX[i] = x; rows.HY[i] = y; rows.CL[i] = role;
    [rows.CR[i], rows.CG[i], rows.CB[i]] = rgb;
    rows.KEY[i] = (i % 97) / 97;
  }
  return rows;
};
const start = (rows, i) => ({ x: rows.HX[i], y: rows.HY[i], r: rows.CR[i], g: rows.CG[i], b: rows.CB[i],
  size: 2, opacity: 0.9, dx: 8, dy: 0, bend: 0, calm: 0.1 });
const at = (a, rows, i, t, env = { gain: 1, breeze: null }) => {
  a.begin(t, env);
  const out = start(rows, i);
  a.pose(i, out);
  return out;
};
const ridge = [[0, 400], [960, 400]];

test('binds sky paint only, never clouds, guides, protected places or extra rows', () => {
  const rows = make([[0, 100, 100], [1, 120, 100, 13], [2, 140, 100, 10], [3, 160, 100, 15],
    [4, 500, 100], [5, 100, 600], [6, 200, 100, 14], [44000, 100, 100]]);
  const config = { ridge, protect: [[[480, 80], [520, 80], [520, 120], [480, 120]]] };
  assert.deepEqual([...atmosphere(config, rows, COUNT).bound.slice(0, 7)], [1, 0, 0, 0, 0, 0, 1]);
  assert.equal(atmosphere(config, rows, COUNT).bound[44000], 0);
  const bed = atmosphere({ ...config, skybedOnly: true }, rows, COUNT).bound;
  assert.equal(bed[0], 0);
  assert.equal(bed[6], 1);
  assert.equal(atmosphere({ ridge: [] }, rows, COUNT).bound[0], 0);
});

test('night leaves stars and moon alone', () => {
  const rows = make([[0, 100, 100, 1, [250, 250, 240]], [1, 200, 100, 6], [2, 300, 100, 1, [30, 40, 90]]]);
  assert.deepEqual([...atmosphere({ ridge, night: true }, rows, COUNT).bound.slice(0, 3)], [0, 0, 1]);
});

test('an eddy turns rigidly on its streamline, the same from any history', () => {
  const rows = make([[0, 340, 200], [1, 360, 200]]), config = { ridge, eddies: [[300, 200, 100, 50, 0.2]] };
  const rho = p => Math.hypot((p.x - 300) / 100, (p.y - 200) / 50);
  const a = atmosphere(config, rows, COUNT);
  const p = at(a, rows, 0, 9), q = at(a, rows, 1, 9);
  assert.ok(Math.abs(rho(p) - 0.4) < 1e-6 && Math.abs(rho(q) - 0.6) < 1e-6);
  assert.ok(Math.abs(Math.atan2(p.y - 200, p.x - 300) - Math.atan2(q.y - 200, q.x - 300)) < 1e-6);
  assert.ok(Math.hypot(p.x - 340, p.y - 200) > 20);
  assert.ok(Math.abs(Math.hypot(p.dx, p.dy) - 8) < 1e-6);
  assert.deepEqual(at(atmosphere(config, rows, COUNT), rows, 0, 9), p);
  // (calm air freezes it where it is, with no jump)
  const held = at(a, rows, 0, 20, { gain: 0 });
  assert.ok(Math.hypot(held.x - p.x, held.y - p.y) < 1e-6);
});

test('an orbit that would cross the ridge stays as quiet air', () => {
  const rows = make([[0, 360, 380]]);
  const a = atmosphere({ ridge, eddies: [[300, 380, 100, 80, 0.3]] }, rows, COUNT);
  const p = at(a, rows, 0, 12);
  assert.ok(Math.hypot(p.x - 360, p.y - 380) < 2);
});

test('sun rays pulse outward while the centre rests', () => {
  const yellow = [240, 200, 90], rows = make([[0, 500, 100, 6, yellow], [1, 570, 100, 6, yellow]]);
  const a = atmosphere({ ridge, sun: [500, 100, 40] }, rows, COUNT);
  const core = at(a, rows, 0, 3), ray = at(a, rows, 1, 3);
  assert.equal(core.x, 500);
  assert.equal(core.y, 100);
  assert.equal(ray.y, 100);
  assert.ok(Math.abs(ray.x - 570) <= 2.8 && ray.dx !== 8);
});

test('mist travels only light fine valley paint; the slopes hold still', () => {
  const pale = [210, 215, 220], marks = [];
  let i = 13000;
  for (let x = 204; x < 400; x += 8) marks.push([i++, x, 556, 0, pale]);
  marks.push([0, 300, 556, 0, pale], [1, 300, 480, 3, [40, 70, 40]]);
  const rows = make(marks);
  for (const [n] of marks) rows.KEY[n] = 0;
  const a = atmosphere({ ridge, mist: { floor: [[0, 600], [960, 600]], height: 120, speed: 5 } }, rows, COUNT);
  const moved = at(a, rows, 13012, 4), under = at(a, rows, 0, 4), slope = at(a, rows, 1, 4);
  assert.ok(Math.abs(moved.x - rows.HX[13012]) > 5 && moved.opacity < 0.9);
  assert.deepEqual([under.x, under.y], [300, 556]);
  assert.deepEqual([slope.x, slope.y, slope.calm], [300, 480, 0.05]);
});
