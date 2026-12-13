// The living painting's rooted grass (examples/living-painting/grass.js): two-bone blades on
// fixed roots, bent by a pre-baked damped spring chain. Synthetic gust only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { grassRig, grassPatches, restBend } from '../examples/living-painting/grass.js';

const HW = 1.2, D = 12;
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const smooth = (a, b, v) => { const k = clamp((v - a) / (b - a), 0, 1); return k * k * (3 - 2 * k); };
// the painting's gust: from the right, crossing left over t = 1..5, gone by the loop's end
function gust(x, t, lag, seed, hw) {
  const ta = 1 + clamp((hw * 1.15 - x) / (hw * 2.3), 0, 1) * 4 + lag;
  const tau = t - ta;
  if (tau <= 0) return [0, 0];
  const G = ((1 - Math.exp(-3.5 * tau)) * Math.exp(-tau / 1.5) / 0.59) * (1 - smooth(10, 11.9, t));
  return [G, 0];
}

const blade = (x, kind = 'near', seed = 0.5) => ({ kind, x, y: 0.4, ux: 0.4 / Math.hypot(0.4, 0.9), uy: -0.9 / Math.hypot(0.4, 0.9), half: 0.03, seed });
const signed = (ax, ay, bx, by) => Math.atan2(ax * by - ay * bx, ax * bx + ay * by);
function angles(m, p) {
  const base = signed(m.ux, m.uy, p[2] - p[0], p[3] - p[1]);
  const tip = signed(m.ux, m.uy, p[4] - p[2], p[5] - p[3]) - restBend(m.seed);
  return [base, tip];
}
const times = (dt = 1 / 60) => Array.from({ length: Math.round(D / dt) }, (_, i) => i * dt);
const fieldMarks = [];
for (let i = 0; i < 24; i++) fieldMarks.push(blade(-1.3 + (2.6 * i) / 23, i % 3 ? 'near' : 'foreground', (i * 0.37) % 1));

test('roots stay fixed and both bones keep their length', () => {
  const pose = grassRig(HW, 1, D, gust), p = new Float64Array(8);
  for (const m of fieldMarks) for (const t of times(0.05)) {
    pose(m, t, p, 2);
    assert.ok(Math.abs(p[2] - (m.x - m.ux * m.half)) < 1e-12 && Math.abs(p[3] - (m.y - m.uy * m.half)) < 1e-12, 'root moved');
    assert.ok(Math.abs(Math.hypot(p[4] - p[2], p[5] - p[3]) - m.half) < 1e-9, 'base bone stretched');
    assert.ok(Math.abs(Math.hypot(p[6] - p[4], p[7] - p[5]) - m.half) < 1e-9, 'tip bone stretched');
  }
});

test('the gust bends blades left, by a bounded amount, foreground a little more', () => {
  const pose = grassRig(HW, 1, D, gust), p = new Float64Array(6);
  const peak = m => {
    let lo0 = 0, lo1 = 0, hi1 = 0;
    for (const t of times()) { pose(m, t, p, 0); const [a, b] = angles(m, p); lo0 = Math.min(lo0, a); lo1 = Math.min(lo1, b); hi1 = Math.max(hi1, b); }
    return { lo0, lo1, hi1 };
  };
  for (const m of fieldMarks) {
    const { lo0, lo1, hi1 } = peak(m);
    assert.ok(lo0 > -0.2 && lo0 < -0.08, `base flex ${lo0}`);
    assert.ok(lo1 > -0.45 && lo1 < -0.22, `tip flex ${lo1}`);
    assert.ok(hi1 < 0.15, `rightward rebound ${hi1}`);
  }
  const near = peak(blade(0.2, 'near', 0.5)), fore = peak(blade(0.2, 'foreground', 0.5));
  assert.ok(fore.lo1 < near.lo1, 'foreground moves more');
});

test('the bend lags the gust, crosses right to left, and settles back', () => {
  const pose = grassRig(HW, 1, D, gust), p = new Float64Array(6);
  const span = 1.2 * HW, bandX = b => -span + (2 * span * (b + 0.5)) / 36;
  const peakTime = m => {
    let best = 0, at = 0;
    for (const t of times()) { pose(m, t, p, 0); const a = -angles(m, p)[0]; if (a > best) { best = a; at = t; } }
    return at;
  };
  const right = blade(bandX(30), 'near', 0), left = blade(bandX(5), 'near', 0);
  const tR = peakTime(right), tL = peakTime(left);
  assert.ok(tL - tR > 2, `gust crosses right to left (${tR} -> ${tL})`);
  let gAt = 0, gBest = 0;
  for (const t of times()) { const g = gust(right.x, t, 0, 0, HW)[0]; if (g > gBest) { gBest = g; gAt = t; } }
  assert.ok(tR >= gAt, `blade peaks after the gust does (${tR} vs ${gAt})`);
  for (const m of fieldMarks) for (const t of [0, 0.3, 0.8, 11.95]) {
    pose(m, t, p, 0);
    const [a, b] = angles(m, p);
    assert.ok(Math.abs(a) < 0.035 && Math.abs(b) < 0.06, `not settled at t=${t}: ${a}, ${b}`);
  }
});

test('any time is seekable and the loop has no seam', () => {
  const pose = grassRig(HW, 1, D, gust), fresh = grassRig(HW, 1, D, gust);
  const a = new Float64Array(6), b = new Float64Array(6);
  const same = (x, y, eps) => x.every((v, i) => Math.abs(v - y[i]) < eps);
  for (const m of fieldMarks) {
    for (const t of [3.7, 0, 11.99, 6.25, 1.5]) {
      pose(m, t, a, 0);
      fresh(m, t + D, b, 0); assert.ok(same(a, b, 1e-6), 'one loop later is the same');
      fresh(m, t - 2 * D, b, 0); assert.ok(same(a, b, 1e-6), 'seeking backwards is the same');
    }
    // across the wrap, a frame moves no more than an ordinary quiet frame
    pose(m, D - 1 / 60, a, 0); pose(m, 0, b, 0);
    assert.ok(same(a, b, 5e-4), 'seam'); // a full gust bend moves the tip ~1e-2
  }
});

// a blade's base-angle trace over one loop
const trace = (pose, m, dt = 1 / 30) => {
  const p = new Float64Array(6);
  return times(dt).map(t => { pose(m, t, p, 0); return angles(m, p)[0]; });
};
const at = (x, y, seed = 0) => ({ ...blade(x, 'near', seed), y });

test('patches vary in y too: same x, different rows move differently', () => {
  const pose = grassRig(HW, 1, D, gust), G = grassPatches(HW);
  assert.equal(G.rows > 1 && G.cols > 1, true);
  const x = G.xs[7];
  const traces = Array.from(G.ys, y => trace(pose, at(x, y)));
  let distinct = 0;
  for (let r = 1; r < traces.length; r++) {
    const diff = Math.max(...traces[r].map((v, i) => Math.abs(v - traces[r - 1][i])));
    if (diff > 2e-3) distinct++;
  }
  assert.ok(distinct >= traces.length - 2, `distinct rows ${distinct}`);
  // the gust reaches the rows at different times
  const peakAt = tr => tr.indexOf(Math.min(...tr));
  const peaks = new Set(traces.map(peakAt));
  assert.ok(peaks.size >= 3, `peak frames ${[...peaks]}`);
  // adjoining blades blend softly: a tiny step in y is a tiny change
  const a = trace(pose, at(x, 0.3)), b = trace(pose, at(x, 0.301));
  assert.ok(Math.max(...a.map((v, i) => Math.abs(v - b[i]))) < 2e-3, 'soft blend between patches');
});

test('neighbouring patches hand the pulse on (elastic coupling), fading with distance', () => {
  const G = grassPatches(HW), c = 8, r = 2;
  // a gust that only touches one column of patches
  const local = (x, t, lag, seed, hw) => (Math.abs(x - G.xs[c]) < 1e-9 ? gust(0, t, lag, seed, hw) : [0, 0]);
  const on = grassRig(HW, 1, D, local), off = grassRig(HW, 1, D, local, { couple: 0 });
  const handed = dc => {
    const m = at(G.xs[c + dc], G.ys[r]), a = trace(on, m), b = trace(off, m);
    return Math.max(...a.map((v, i) => Math.abs(v - b[i])));
  };
  const h1 = handed(1), h3 = handed(3);
  assert.ok(h1 > 5e-3, `neighbour feels the pulse ${h1}`);
  assert.ok(h3 < h1 * 0.5, `fades with distance ${h1} -> ${h3}`);
  // the neighbour bends left with it, after the pulsed column does
  const src = trace(on, at(G.xs[c], G.ys[r])), nb = trace(on, at(G.xs[c + 1], G.ys[r]));
  const lo = tr => tr.indexOf(Math.min(...tr));
  assert.ok(Math.min(...nb) < -5e-3 && lo(nb) >= lo(src), `neighbour follows (${lo(src)} -> ${lo(nb)})`);
});

test('baking is deterministic: two rigs give bit-identical poses', () => {
  const a = grassRig(HW, 1, D, gust), b = grassRig(HW, 1, D, gust);
  const p = new Float64Array(6), q = new Float64Array(6);
  for (const m of fieldMarks) for (const y of [0, 0.3, 0.7]) for (const t of [0.5, 2.25, 4.1, 7.77]) {
    const mm = { ...m, y };
    a(mm, t, p, 0); b(mm, t, q, 0);
    assert.deepEqual([...p], [...q]);
  }
});

test('at rest the field breathes only slightly; a few patches sway a little more', () => {
  const pose = grassRig(HW, 1, D, gust), G = grassPatches(HW), p = new Float64Array(6);
  const sway = [];
  for (const y of G.ys) for (const x of G.xs) {
    const m = at(x, y);
    let most = 0;
    for (const t of times(0.05)) if (t > 11.9 || t < 0.9) { pose(m, t, p, 0); most = Math.max(most, Math.abs(angles(m, p)[0])); }
    sway.push(most);
  }
  sway.sort((a, b) => a - b);
  const median = sway[sway.length >> 1], top = sway[sway.length - 1];
  assert.ok(median > 1e-4 && median < 0.012, `breathing ${median}`);
  assert.ok(top > median * 1.4, `a few livelier patches ${top} vs ${median}`);
});

test('wind 0 (or no gust) is still: every blade at rest, every frame', () => {
  for (const pose of [grassRig(HW, 0, D, gust), grassRig(HW, 1, D)]) {
    const p = new Float64Array(6), q = new Float64Array(6);
    for (const m of fieldMarks) {
      pose(m, 0, q, 0);
      const [a, b] = angles(m, q);
      assert.ok(Math.abs(a) < 1e-12 && Math.abs(b) < 1e-12, 'rest pose');
      for (const t of times(0.25)) { pose(m, t, p, 0); assert.deepEqual([...p], [...q]); }
    }
  }
});
