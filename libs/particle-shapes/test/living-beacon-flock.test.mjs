import test from 'node:test';
import assert from 'node:assert/strict';
import { beacon } from '../examples/living-painting/beacon.js';
import { flock } from '../examples/living-painting/flock.js';

const N = 30000;
const fract = v => v - Math.floor(v);
// (an even spread of dabs; role and colour by place)
const world = paint => {
  const rows = { CL: new Uint8Array(N) };
  for (const k of ['HX', 'HY', 'CR', 'CG', 'CB', 'KEY', 'SZ', 'LN', 'TX', 'TY', 'AL']) rows[k] = new Float32Array(N);
  for (let i = 0; i < N; i++) {
    const x = fract(0.5 + i * 0.7548776662466927) * 960, y = fract(0.5 + i * 0.569840290998) * 720,
      [role, r, g, b] = paint(x, y);
    rows.HX[i] = x; rows.HY[i] = y; rows.CL[i] = role;
    rows.CR[i] = r; rows.CG[i] = g; rows.CB[i] = b;
    rows.KEY[i] = fract(i * 0.6180339887); rows.SZ[i] = 2; rows.LN[i] = 8; rows.TX[i] = 1; rows.AL[i] = 0.9;
  }
  return rows;
};
const blank = () => ({ x: 0, y: 0, r: 0, g: 0, b: 0, size: 1, opacity: 1, dx: 1, dy: 0, bend: 0, calm: 0.1 });
const frame = (scene, t) => {
  scene.begin(t, { gain: 1, breeze: null, drawnAt: () => 0 });
  const all = [];
  for (let i = 0; i < N; i++) {
    if (!scene.bound[i]) continue;
    const out = blank();
    scene.pose(i, out);
    assert.ok(Object.values(out).every(Number.isFinite));
    all.push(out);
  }
  return all;
};

const night = () => world((x, y) =>
  y >= 445 ? [5, 30, 70, 100]
    : x > 200 && y < 129 && y > 129 - (x - 200) * 0.35 ? [0, 230, 200, 110]
      : x > 800 && y > 300 ? [24, 230, 200, 110] : [0, 30, 55, 86]);

test('beacon borrows the beam, darkens its sky and turns', () => {
  const rows = night(), roles = rows.CL.slice(), scene = beacon({}, rows, N);
  assert.deepEqual(rows.CL, roles);
  assert.ok(scene.bound.some(Boolean));
  for (let i = 0; i < N; i++) {
    if (roles[i] === 24) assert.equal(scene.bound[i], 0);
    if (i < 13000 && scene.depth[i] >= 0) assert.ok(Math.abs(scene.depth[i] - 0.44) < 1e-6);
  }
  assert.ok(scene.depth.some(d => Math.abs(d - 0.38) < 1e-6));
  const a = frame(scene, 2);
  assert.notDeepEqual(frame(scene, 7), a);
  assert.deepEqual(frame(scene, 2), a);
});

test('flock is deterministic, smooth across its loop and never piles up', () => {
  const rows = world((x, y) => [y < 400 ? 14 : 0, 90, 130, 190]),
    scene = flock({}, rows, N), again = flock({}, rows, N);
  assert.equal(scene.bound.reduce((s, v) => s + v, 0), 66);
  assert.deepEqual(frame(again, 31.3), frame(scene, 31.3));
  let last = null;
  for (let t = 0; t <= 100; t += 1 / 30) {
    scene.begin(t, {});
    const bodies = [];
    for (let i = 0; i < N; i++) {
      if (!scene.bound[i]) continue;
      const out = blank();
      scene.pose(i, out);
      assert.ok(out.x > 0 && out.x < 960 && out.y > 80 && out.y < 370);
      // (only the body rows carry no bow)
      if (out.bend === 0) bodies.push(out);
    }
    assert.equal(bodies.length, 22);
    bodies.forEach((p, i) => {
      if (last) assert.ok(Math.hypot(p.x - last[i].x, p.y - last[i].y) < 4, `jump at ${t}`);
      for (let k = 0; k < i; k++) assert.ok(Math.hypot(p.x - bodies[k].x, p.y - bodies[k].y) > 1.5, `pile at ${t}`);
    });
    last = bodies;
  }
});
