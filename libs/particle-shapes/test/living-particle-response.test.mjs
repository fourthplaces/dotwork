// Local impulses with a damped spring return (examples/living-painting/particle-response.js).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createParticleResponse } from '../examples/living-painting/particle-response.js';
import { foldSphere } from '../examples/living-painting/fold-sphere.js';

const near = (a, b, eps, msg) => assert.ok(Math.abs(a - b) <= eps, `${msg ?? ''} ${a} vs ${b}`);
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const peak = (r) => {
  let best = 0;
  for (let t = 0; t < 5; t += 0.001) best = Math.max(best, r.kernel(t));
  return best;
};

test('the exact damped oscillator: under, critical and over damped', () => {
  for (const damping of [0, 6, 2 * Math.sqrt(64), 40]) {
    const mass = 2, stiffness = 32, r = createParticleResponse({ mass, stiffness, damping });
    r.push(1, (add) => add('a', 3, -1, 0.5));
    const x = (t) => r.displace('a', t, [0, 0, 0]);
    assert.deepEqual(x(0.5), [0, 0, 0]);
    assert.deepEqual(x(1), [0, 0, 0]);
    const h = 1e-4;
    near((x(1 + h)[0] - x(1)[0]) / h, 3 / mass, 0.01, `damping ${damping} initial velocity`);
    for (const t of [1.1, 1.4, 2.3]) {
      const a = x(t - h)[0], b = x(t)[0], c = x(t + h)[0];
      near((mass * (c - 2 * b + a)) / (h * h) + (damping * (c - a)) / (2 * h) + stiffness * b, 0, 0.001, `damping ${damping} at ${t}`);
      const v = x(t);
      near(v[1], -v[0] / 3, 1e-12);
    }
    if (damping > 0) near(x(60)[0], 0, 1e-6);
  }
});

test('mass, stiffness and damping each temper the response', () => {
  const hit = (o) => {
    const r = createParticleResponse(o);
    r.push(0, (add) => add(0, 1, 0, 0));
    let best = 0;
    for (let t = 0; t < 3; t += 0.005) best = Math.max(best, r.displace(0, t, [0, 0, 0])[0]);
    return best;
  };
  const base = hit({ mass: 1, stiffness: 32, damping: 6 });
  assert.ok(hit({ mass: 3, stiffness: 32, damping: 6 }) < base);
  assert.ok(hit({ mass: 1, stiffness: 90, damping: 6 }) < base);
  assert.ok(hit({ mass: 1, stiffness: 32, damping: 14 }) < base);
});

test('bad parameters are refused; memory and impulse size are bounded; clear', () => {
  for (const o of [{ mass: 0 }, { mass: NaN }, { stiffness: -1 }, { damping: -0.1 }, { capacity: 0 }]) {
    assert.throws(() => createParticleResponse(o), RangeError, JSON.stringify(o));
  }
  const r = createParticleResponse({ capacity: 2, maxImpulse: 1 });
  for (let id = 0; id < 3; id++) assert.equal(r.push(0, (add) => add(id, 100, 0, 0)), 1);
  assert.equal(r.push(0, () => {}), 0);
  assert.equal(r.size, 2);
  assert.equal(r.displace(0, 0.2, [0, 0, 0])[0], 0, 'the oldest is forgotten');
  near(r.displace(2, 0.2, [0, 0, 0])[0], r.kernel(0.2), 1e-12);
  r.clear();
  assert.equal(r.size, 0);
  assert.deepEqual(r.displace(2, 0.2, [0, 0, 0]), [0, 0, 0]);
});

// The touch must cover paint both in front and behind at time T, so the
// "no splash on the back" check has something to check. With the finalized
// Lorenz tuning, (0.05, -0.10) has both (41 near, 79 far projected samples).
const N = 3000, T = 4, X = 0.05, Y = -0.10;
const rest = foldSphere({ count: N });
const offsets = (s, t) => Array.from({ length: N }, (_, i) => dist(s.point(i, t), rest.point(i, t)));
const pushed = () => {
  const s = foldSphere({ count: N });
  const count = s.push(T, X, Y);
  return { s, count };
};

test('a push is local in 3D, on the front only, and leaves far paint alone', () => {
  const { s, count } = pushed();
  const moved = offsets(s, T + 0.21);
  const ids = moved.flatMap((d, i) => (d > 0 ? [i] : []));
  assert.ok(count > 0 && count < N / 3, `hit ${count}`);
  assert.equal(ids.length, count);
  const top = Math.max(...moved);
  assert.ok(top > 0.05 && top < 0.11, `peak ${top}`);
  for (const i of ids) assert.ok(dist(rest.point(i, T), rest.point(ids[0], T)) < 2 * 0.27, `id ${i} is not local`);

  const f = rest.frame(T);
  const under = [];
  for (let row = 0; row < N; row++) if (Math.hypot(f.now.x[row] - X, f.now.y[row] - Y) <= 0.04) under.push(row);
  const front = Math.min(...under.map((row) => f.now.z[row]));
  const behind = under.filter((row) => f.now.z[row] > front + 0.35);
  assert.ok(behind.length > 0, 'something lies behind the touch');
  for (const row of behind) assert.equal(moved[f.ids[row]], 0, 'no splash on the back');
});

test('off the sphere nothing happens', () => {
  const s = foldSphere({ count: N });
  assert.equal(s.push(T, 1.15, 0.85), 0);
  assert.equal(s.push(T, NaN, 0), 0);
  assert.deepEqual(s.frame(T + 0.2).path, rest.frame(T + 0.2).path);
});

test('the same pushes give the same picture, in any order and at any frame rate', () => {
  const a = pushed().s, b = pushed().s;
  for (let t = T; t < T + 1; t += 1 / 24) a.frame(t);
  for (let t = T + 1; t > T - 1; t -= 1 / 90) b.point(5, t);
  assert.deepEqual(a.frame(T + 0.5).path, b.frame(T + 0.5).path);
  assert.deepEqual(a.frame(T + 0.5).ids, b.frame(T + 0.5).ids);
});

test('dots and brush share the pushed heads, and point() agrees', () => {
  const { s } = pushed();
  const heads = (opts) => {
    const f = s.frame(T + 0.2, opts), out = [];
    for (let row = 0; row < N; row++) out[f.ids[row]] = [f.now.x[row], f.now.y[row], f.now.z[row]];
    return out;
  };
  const brush = heads({}), dots = heads({ dots: true });
  assert.deepEqual(dots, brush);
  const still = rest.frame(T + 0.2);
  let changed = 0;
  for (let row = 0; row < N; row++) {
    const i = still.ids[row], shifted = Math.hypot(brush[i][0] - still.now.x[row], brush[i][1] - still.now.y[row]) > 1e-4;
    if (shifted) { changed++; assert.ok(dist(s.point(i, T + 0.2), rest.point(i, T + 0.2)) > 0); }
  }
  assert.ok(changed > 0);
});

test('paint returns to its moving path, and clearPushes is immediate', () => {
  const { s } = pushed();
  assert.equal(Math.max(...offsets(s, T - 0.5)), 0, 'the past is untouched');
  assert.equal(Math.max(...offsets(s, T)), 0, 'no jump at the touch');
  assert.ok(Math.max(...offsets(s, T + 10)) < 1e-9);
  assert.ok(Math.max(...offsets(s, T + 0.2)) > 0.05);
  s.clearPushes();
  assert.equal(Math.max(...offsets(s, T + 0.2)), 0);
});

test('tuning reaches the sphere', () => {
  const soft = foldSphere({ count: N, response: { strength: 0.3, reach: 0.12 } });
  const count = soft.push(T, X, Y);
  assert.ok(count > 0 && count < pushed().count);
  assert.ok(Math.max(...offsets(soft, T + 0.21)) <= 0.3 * peak(createParticleResponse()) + 1e-9);
});
