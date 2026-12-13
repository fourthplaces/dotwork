// The spiral night: paint streaming inward along tilted log spirals (night-motion.js).
import test from 'node:test';
import assert from 'node:assert/strict';
import { nightMotion } from '../examples/living-painting/night-motion.js';

const SPIRAL = 7, N = 14000, CENTER = [480, 360], TILT = -0.52, SQUASH = 0.48;
const C = Math.cos(TILT), S = Math.sin(TILT);
const radii = [90, 220, 400];

// (marks laid by hand on three rings; rows past 13000 are the finer marks)
function scene(disc = {}) {
  const motion = nightMotion({ kind: 'spiral', disc: { center: CENTER, tilt: TILT, squash: SQUASH, ...disc } });
  const rows = Object.fromEntries(
    ['HX', 'HY', 'TX', 'TY', 'LN', 'SZ', 'AL', 'CR', 'CG', 'CB', 'KEY'].map(k => [k, new Float32Array(N)]));
  rows.CL = new Uint8Array(N).fill(SPIRAL);
  for (let i = 0; i < N; i++) {
    const r = radii[i % 3], a = i * 2.399963, ex = r * Math.cos(a), ey = r * SQUASH * Math.sin(a);
    rows.HX[i] = CENTER[0] + ex * C - ey * S;
    rows.HY[i] = CENTER[1] + ex * S + ey * C;
    rows.TX[i] = 1;
    rows.LN[i] = 8;
    rows.AL[i] = 1;
  }
  assert.equal(motion.bind(N, rows), N);
  return (i, t) => {
    const out = {};
    motion.pose(i, t, rows, out);
    return out;
  };
}

// (back into the untilted disc: radius and angle of a place, and a direction)
const flat = (x, y) => [x * C + y * S, (y * C - x * S) / SQUASH];
const polar = p => {
  const [x, y] = flat(p.x - CENTER[0], p.y - CENTER[1]);
  return { r: Math.hypot(x, y), a: Math.atan2(y, x) };
};
const angle = d => Math.atan2(Math.sin(d), Math.cos(d));
// (broad and fine marks on every ring)
const SAMPLE = [...Array(60).keys(), ...Array.from({ length: 60 }, (_, i) => 13200 + i)];

for (const [name, disc, way, pitch] of [
  ['default', {}, -1, 0.29],
  ['reversed, steeper', { spin: 0.067, pitch: 0.4 }, 1, 0.4]
])
  test(`${name}: every mark drifts inward on its log spiral, stroke along the path`, () => {
    const pose = scene(disc);
    for (const i of SAMPLE) {
      const p = pose(i, 0.5), q = pose(i, 0.6), a = polar(p), b = polar(q), turn = angle(b.a - a.a);
      assert.ok(b.r < a.r, 'radius falls');
      assert.equal(Math.sign(turn), way, 'turns the way of spin');
      assert.ok(Math.abs(Math.log(a.r / b.r) / Math.abs(turn) - pitch) < 0.01, 'log spiral pitch');
      // (the stroke, in screen space, lies along the way actually travelled)
      const mx = q.x - p.x, my = q.y - p.y,
        along = (p.dx * mx + p.dy * my) / (Math.hypot(p.dx, p.dy) * Math.hypot(mx, my));
      assert.ok(along > 0.999, `aligned: ${along}`);
    }
  });

test('the core sweeps faster than the outer arms', () => {
  const pose = scene(), rate = ring => {
    let sum = 0;
    for (let i = ring; i < 600; i += 3) sum += Math.abs(angle(polar(pose(i, 0.5)).a - polar(pose(i, 0)).a));
    return sum;
  };
  assert.ok(rate(0) > rate(1) * 1.3);
  assert.ok(rate(1) > rate(2) * 1.2);
});

test('marks hand off unseen, at different moments, and the picture never contracts', () => {
  const pose = scene(), moments = new Set(), dt = 1 / 30;
  for (const i of SAMPLE) {
    let last = pose(i, 0), jumps = 0;
    assert.equal(last.al, 1, 'whole painting at the start');
    for (let f = 1; f <= 600; f++) {
      const now = pose(i, f * dt);
      assert.ok(Math.abs(now.al - last.al) < 0.2, 'no flicker');
      if (polar(now).r > polar(last).r) {
        assert.ok(now.al < 0.1 && last.al < 0.1, 'jumps only while unseen');
        moments.add(f);
        jumps++;
      }
      last = now;
    }
    assert.ok(jumps > 0, 'goes back');
  }
  assert.ok(moments.size > 40, 'staggered');
  // (long after, each ring is still about where it was painted)
  for (const t of [100, 1000])
    for (let ring = 0; ring < 3; ring++) {
      let sum = 0;
      for (let i = ring; i < 3000; i += 3) sum += polar(pose(i, t)).r;
      assert.ok(Math.abs(sum / 1000 / radii[ring] - 1) < 0.1);
    }
});

test('a stopped disc holds still and does not fade', () => {
  const pose = scene({ spin: 0 });
  for (const i of SAMPLE) {
    const a = pose(i, 0), b = pose(i, 7.3);
    assert.ok(Math.hypot(b.x - a.x, b.y - a.y) < 1e-9);
    assert.equal(b.al, 1);
  }
});
