// The population of particles, checked without drawing anything:  pnpm test
import assert from 'node:assert/strict';
import { test } from 'node:test';
// @ts-ignore plain JavaScript, shared with the drawing code
import { BACKGROUND, REST_LOOK, along, arrange, createPool, where } from '../src/pool.js';

const ring = (n: number, r: number, cx = 0) => { const pts: number[] = []; for (let i = 0; i < n; i++) pts.push(cx + Math.cos((i / n) * 6.2832) * r, Math.sin((i / n) * 6.2832) * r); return pts; };
const roles = (pool: any) => { const out: Record<number, number> = {}; for (const r of pool.role) out[r] = (out[r] || 0) + 1; return out; };
const spot = (pool: any, t: number) => Array.from({ length: pool.count }, (_, i) => where(pool, i, t).slice());
const farthest = (a: number[][], b: number[][]) => Math.max(...a.map((p, i) => Math.hypot(p[0] - b[i][0], p[1] - b[i][1])));

test('one population, and it never changes size: a frame takes the particles it needs and the rest stay in the background', () => {
  const pool = createPool(4000);
  assert.deepEqual(roles(pool), { [BACKGROUND]: 4000 });
  const members = arrange(pool, [{ points: ring(600, 0.8), colour: [1, 1, 1], look: { alpha: 0.9, size: 1 } }, { points: ring(200, 0.3), colour: null }], 0, 2);
  assert.deepEqual([members[0].length, members[1].length, roles(pool)], [600, 200, { [BACKGROUND]: 3200, 0: 600, 1: 200 }]);
  // once the journeys are over, every particle of the ring is on the ring
  const there = spot(pool, 10);
  for (const i of members[0]) assert.ok(Math.abs(Math.hypot(there[i][0], there[i][1]) - 0.8) < 1e-4);
  // sent away, they all go back to where they live in the background, and look as they did
  arrange(pool, [], 10, 2);
  assert.deepEqual(roles(pool), { [BACKGROUND]: 4000 });
  const home = spot(pool, 30);
  for (let i = 0; i < pool.count; i += 97) { assert.ok(Math.hypot(home[i][0] - pool.base[i * 3], home[i][1] - pool.base[i * 3 + 1]) < 1e-4); assert.equal(pool.look[i * 2], Math.fround(REST_LOOK.alpha)); }
});

test('the particles nearest a place are the ones that go to it', () => {
  const pool = createPool(4000);
  const members = arrange(pool, [{ points: ring(300, 0.25, 1.2), colour: null }], 0, 2);
  // they came from close by, not from across the stage (which is five units wide): a small ring draws in its neighbourhood
  const trips = members[0].map((i: number) => Math.hypot(pool.home[i * 3] - pool.from[i * 3], pool.home[i * 3 + 1] - pool.from[i * 3 + 1]));
  const mean = trips.reduce((x: number, y: number) => x + y, 0) / trips.length;
  assert.ok(mean < 0.45 && Math.max(...trips) < 1, `mean ${mean.toFixed(2)}, farthest ${Math.max(...trips).toFixed(2)}`);
});

test('nothing jumps: sent anywhere at any moment, every particle carries on from exactly where it is', () => {
  const pool = createPool(3000);
  const a = [{ points: ring(900, 0.9), colour: [1, 0.5, 0.2] }], b = [{ points: ring(500, 0.4, -0.6), colour: null }, { points: ring(700, 1.3), colour: [0.2, 0.6, 1] }];
  let seed = 3; const rnd = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296;
  let t = 0;
  for (let n = 0; n < 40; n++) {
    t += rnd() * 1.6;                                           // often before the last journey is over
    const before = spot(pool, t), colBefore = Array.from(pool.count ? { length: pool.count } : [], (_, i) => pool.colFrom[i * 3] + (pool.col[i * 3] - pool.colFrom[i * 3]) * along(pool, i, t));
    arrange(pool, [a, b, [], a][Math.floor(rnd() * 4)], t, 0.5 + rnd() * 3);
    const after = spot(pool, t);
    assert.ok(farthest(before, after) < 1e-4, `a particle jumped ${farthest(before, after).toFixed(4)} when sent on at ${t.toFixed(2)}`);
    for (let i = 0; i < pool.count; i += 53) assert.ok(Math.abs(colBefore[i] - (pool.colFrom[i * 3] + (pool.col[i * 3] - pool.colFrom[i * 3]) * along(pool, i, t))) < 1e-4, 'a colour jumped');
    // and a moment later nobody has moved far
    assert.ok(farthest(after, spot(pool, t + 0.004)) < 0.05);
  }
});

test('shown again, an arrangement leaves its particles exactly as they are', () => {
  const pool = createPool(2000), a = [{ points: ring(500, 0.7), colour: null }];
  arrange(pool, a, 0, 2);
  const t0 = Array.from(pool.t0), home = Array.from(pool.home);
  arrange(pool, a, 5, 2);
  assert.deepEqual([Array.from(pool.t0), Array.from(pool.home)], [t0, home]);
});

test('a frame that asks for more than there is gets thinned, every layer alike, and still nothing is made', () => {
  const pool = createPool(1000);
  const members = arrange(pool, [{ points: ring(3000, 0.9), colour: null }, { points: ring(1000, 0.4), colour: null }], 0, 2);
  assert.deepEqual([members[0].length, members[1].length], [675, 225]);          // nine tenths of the population, in the proportions asked for
  assert.equal(pool.count, 1000);
});
