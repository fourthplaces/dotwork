// The Red Cape's cloak and chimney smoke (examples/living-painting/mantle.js). Synthetic outlines only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mantle, CLOAK, SMOKE, FIGURE } from '../examples/living-painting/mantle.js';

const config = {
  cloak: [[156, 424], [90, 450], [4, 497], [7, 512], [54, 563], [96, 570], [130, 520], [165, 440]],
  figure: [[158, 400], [215, 400], [215, 580], [150, 580], [150, 470]],
  smoke: [[825, 180], [901, 180], [901, 334], [825, 334]],
  pin: [156, 431], hem: [[7, 500], [54, 559], [96, 566]], chimney: [851, 330],
};
const rig = (t, gain = 1) => { const m = mantle(config); m.begin(t, 0, gain, () => 0); return m; };
const at = (m, part, x, y) => m.pose(part, x, y, {});
const TIMES = Array.from({ length: 600 }, (_, i) => i / 30);
const track = (part, x, y) => { const m = mantle(config); return TIMES.map(t => (m.begin(t, 0, 1), at(m, part, x, y))); };
const range = v => Math.max(...v) - Math.min(...v);

test('roles', () => {
  const m = mantle(config);
  assert.equal(m.role(80, 500), CLOAK);
  assert.equal(m.role(190, 500), FIGURE);
  assert.equal(m.role(860, 250), SMOKE);
  assert.equal(m.role(500, 100), 0);
});

test('the neck, the seam and the figure are locked', () => {
  for (const t of [0, 1.3, 4, 9.9]) {
    const m = rig(t);
    for (const [part, x, y] of [[CLOAK, 156, 431], [CLOAK, 160, 438], [FIGURE, 190, 500]]) {
      const a = at(m, part, x, y);
      assert.ok(Math.hypot(a.x - x, a.y - y) < 0.01, `moved at ${x},${y}`);
    }
  }
});

test('the hem moves enough to read, slowly, and stays on the canvas', () => {
  for (const [x, y] of config.hem) {
    const p = track(CLOAK, x, y);
    for (const side of [Math.max(...p.map(a => a.y)) - y, y - Math.min(...p.map(a => a.y))]) {
      assert.ok(side >= 12.5 && side <= 15.5, `lift ${side}`);
    }
    assert.ok(range(p.map(a => a.x)) <= 10);
    assert.ok(p.every(a => a.x >= 7));
    for (let i = 1; i < p.length; i++) assert.ok(Math.hypot(p[i].x - p[i - 1].x, p[i].y - p[i - 1].y) < 0.75);
  }
});

test('the wave is delayed down the fold, so the cloth bends and is not a rigid turn', () => {
  const peak = p => p.slice(0, 210).reduce((best, a, i) => (a.y > p[best].y ? i : best), 0) / 30;
  const mid = track(CLOAK, 105, 495), end = track(CLOAK, 54, 559);
  const lag = ((peak(end) - peak(mid)) % 7 + 7) % 7;
  assert.ok(lag > 0.5 && lag < 4, `lag ${lag}`);
  assert.ok(range(mid.map(a => a.y)) < range(end.map(a => a.y)));
});

test('any second can be sought', () => {
  assert.deepEqual(at(rig(7.25), CLOAK, 60, 540), at(rig(7.25), CLOAK, 60, 540));
});

test('Calm stops the gust only: quiet cloak, rising smoke, drawn gesture', () => {
  const calm = mantle(config);
  const frames = TIMES.map(t => (calm.begin(t, 1, 0), [at(calm, CLOAK, 54, 559), at(calm, SMOKE, 864, 292)]));
  const quiet = range(frames.map(f => f[0].y));
  assert.ok(quiet > 6 && quiet < range(track(CLOAK, 54, 559).map(a => a.y)) * 0.6, `quiet ${quiet}`);
  assert.deepEqual(frames.map(f => f[1]), track(SMOKE, 864, 292));
  const drawn = mantle(config);
  drawn.begin(2, 0, 0, () => 1);
  assert.notDeepEqual(at(drawn, CLOAK, 54, 559), at(rig(2, 0), CLOAK, 54, 559));
});

test('the breeze is sampled at the neck; a numeric breeze still works', () => {
  const calls = [];
  const sampled = mantle(config), numeric = mantle(config);
  sampled.begin(2, { sample: (...args) => (calls.push(args), 0.8) });
  numeric.begin(2, 0.8);
  assert.deepEqual(calls, [[156, 431, 2]]);
  assert.deepEqual(at(sampled, CLOAK, 54, 559), at(numeric, CLOAK, 54, 559));
  assert.notDeepEqual(at(sampled, CLOAK, 54, 559), at(rig(2), CLOAK, 54, 559));
});

test('a sudden change of gust or breeze eases in', () => {
  const m = mantle(config), steady = mantle(config);
  m.begin(2, 1, 1); steady.begin(2 + 1 / 30, 1, 1);
  m.begin(2 + 1 / 30, 0, 0);
  const a = at(m, CLOAK, 54, 559), b = at(steady, CLOAK, 54, 559);
  assert.ok(Math.hypot(a.x - b.x, a.y - b.y) < 0.6);
});

test('smoke starts where painted, climbs, fades out before it wraps', () => {
  const start = at(rig(0), SMOKE, 864, 292);
  assert.ok(Math.hypot(start.x - 864, start.y - 292) < 3);
  const p = track(SMOKE, 864, 292);
  let wraps = 0, up = 0;
  for (let i = 1; i < p.length; i++) {
    const a = p[i - 1], b = p[i];
    if (b.y - a.y > 40) { wraps++; assert.ok(a.opacity < 0.02 && b.opacity < 0.02, 'wraps unseen'); continue; }
    assert.ok(Math.hypot(b.x - a.x, b.y - a.y) < 2, 'no teleport');
    if (b.y < a.y) up++;
  }
  assert.ok(wraps >= 1);
  assert.ok(up > (p.length - 1) * 0.9, `rising ${up}`);
  assert.ok(Math.max(...p.map(a => a.opacity)) > 0.9);
});

test('smoke marks are staggered, not one plume moving together', () => {
  const m = rig(3);
  const marks = [[851, 325], [864, 292], [840, 266], [862, 238], [885, 225]].map(([x, y]) => at(m, SMOKE, x, y));
  assert.ok(range(marks.map(a => a.y)) > 50);
  assert.ok(new Set(marks.map(a => a.opacity.toFixed(2))).size > 2);
});
