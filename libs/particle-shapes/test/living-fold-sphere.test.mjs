// The living painting's folding sphere (examples/living-painting/fold-sphere.js).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { foldSphere } from '../examples/living-painting/fold-sphere.js';

const N = 3000, S = foldSphere({ count: N });
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const snap = (f) => ({
  path: f.path.slice(), long: f.long.slice(), ids: f.ids.slice(), keys: f.keys.slice(),
  seen: f.now.seen.slice(), z: f.now.z.slice(), size: f.now.size.slice(), r: f.now.r.slice(),
});
const byId = (f) => {
  const out = new Array(f.n);
  for (let row = 0; row < f.n; row++) out[f.ids[row]] = { x: f.now.x[row], y: f.now.y[row], z: f.now.z[row], key: f.keys[row], long: f.long[row] };
  return out;
};

test('default count, flat frame shape, finite values, reused arrays', () => {
  assert.equal(foldSphere().n, 27000);
  const f = S.frame(3.7);
  assert.equal(f.n, N); assert.equal(f.places, 5); assert.equal(f.gestureAnchor, 4);
  assert.equal(f.path.length, N * 10);
  for (const [k, v] of Object.entries(f.now)) { assert.equal(v.length, N, k); assert.ok(v.every(Number.isFinite), k); }
  assert.ok(f.path.every(Number.isFinite));
  assert.ok(f.now.seen.every((v) => v >= 0 && v <= 1));
  assert.ok(f.now.size.every((v) => v > 0 && v * 3.08 < 8));
  assert.equal(S.frame(5), f);
});

test('deterministic for a seed, different for another', () => {
  const a = snap(S.frame(2.5));
  S.frame(19);
  assert.deepEqual(snap(S.frame(2.5)), a);
  assert.deepEqual(snap(foldSphere({ count: N }).frame(2.5)), a);
  assert.notDeepEqual(snap(foldSphere({ count: N, seed: 9 }).frame(2.5)).path, a.path);
});

test('rows: far first, unique stable identities, head last, true lengths', () => {
  const f = S.frame(4);
  assert.equal(new Set(f.ids).size, N);
  assert.equal(new Set(f.keys).size, N);
  for (let row = 0; row < N; row++) {
    if (row) assert.ok(f.now.z[row] <= f.now.z[row - 1] + 0.005, `row ${row} is painted out of depth order`);
    const o = row * 10, p = f.path;
    assert.equal(p[o + 8], f.now.x[row]); assert.equal(p[o + 9], f.now.y[row]);
    let len = 0;
    for (let j = 2; j < 10; j += 2) len += Math.hypot(p[o + j] - p[o + j - 2], p[o + j + 1] - p[o + j - 1]);
    assert.ok(Math.abs(len - f.long[row]) < 1e-6);
  }
  const a = byId(S.frame(4)), b = byId(S.frame(11));
  assert.ok(a.every((m, i) => m.key === b[i].key), 'a key stays with its identity');
});

test('dots: the same identities and heads, no trails', () => {
  const full = byId(S.frame(6)), f = S.frame(6, { dots: true });
  assert.ok(f.long.every((v) => v === 0));
  byId(f).forEach((m, i) => {
    assert.equal(m.x, full[i].x); assert.equal(m.y, full[i].y); assert.equal(m.key, full[i].key);
  });
});

test('every particle goes in from the near side, through the true centre, and out the back', () => {
  for (const chaos of [0, 1, 2]) {
    for (let i = 0; i < N; i += 137) {
      let best = Infinity, when = 0;
      for (let t = 0; t <= 30; t += 0.05) { const d = Math.hypot(...S.point(i, t, chaos)); if (d < best) { best = d; when = t; } }
      assert.ok(best < 0.01, `chaos ${chaos} id ${i}: closest ${best}`);
      assert.ok(S.point(i, when - 1, chaos)[2] > 0, 'in from the near side');
      assert.ok(S.point(i, when + 1, chaos)[2] < 0, 'out of the back');
    }
  }
});

test('Lorenz offsets: off at 0, on at 1, larger at 2', () => {
  let one = 0, two = 0;
  for (let i = 0; i < N; i += 11) {
    const a = S.point(i, 3, 0), b = S.point(i, 3, 1), c = S.point(i, 3, 2);
    one += dist(a, b); two += dist(a, c);
    assert.deepEqual(S.point(i, 3, -4), a, 'clamped');
  }
  const k = Math.ceil(N / 11);
  assert.ok(one / k > 0.02, `mean offset ${one / k}`);
  assert.ok(two > 1.5 * one, `${two} vs ${one}`);
});

test('motion is continuous with no loop hitch, far into the run', () => {
  for (let i = 0; i < N; i += 211) {
    let moved = 0;
    for (const start of [0, 20, 1000]) {
      for (let t = start; t < start + 30; t += 1 / 30) {
        const d = dist(S.point(i, t, 2), S.point(i, t + 1 / 30, 2));
        assert.ok(d < 0.07, `id ${i} t ${t}: jump ${d}`);
        moved += d;
      }
    }
    assert.ok(moved > 1, `id ${i} travelled ${moved}`);
  }
});

test('a round centred globe with volume; tilt and yaw turn it', () => {
  const f = S.frame(8), radii = Array.from({ length: N }, (_, i) => Math.hypot(f.now.x[i], f.now.y[i])).sort((a, b) => a - b);
  const edge = radii[Math.floor(N * 0.99)];
  assert.ok(edge > 0.6 && edge < 0.83, `silhouette ${edge}`);
  assert.ok(f.now.z.some((z) => z > 0.3) && f.now.z.some((z) => z < -0.3));
  const a = byId(f);
  for (const view of [{ tilt: 60 }, { yaw: 40 }]) {
    const b = byId(S.frame(8, view));
    assert.ok(a.filter((m, i) => Math.hypot(m.x - b[i].x, m.y - b[i].y) > 0.01).length > N * 0.7, JSON.stringify(view));
  }
});
