import test from 'node:test';
import assert from 'node:assert/strict';
import { cloudMotion } from '../examples/living-painting/cloud-motion.js';
import { CLOUD, SKYBED } from '../examples/living-painting/picture-clouds.js';

// a synthetic cloud: a block of dabs, and one of sky bed
const count = 101, roles = new Uint8Array(count).fill(CLOUD),
  x = new Float32Array(count), y = new Float32Array(count);
for (let i = 0; i < count; i++) {
  x[i] = 200 + (i % 10) * 12;
  y[i] = 100 + Math.floor(i / 10) * 12;
}
roles[100] = SKYBED;

/** sheared, lifting air that changes over time; water condenses or evaporates at `rate` g/kg/s */
function fakeAir(rate = 0) {
  let t = 0;
  return {
    reset() { t = 0; },
    step(dt) { t += dt; },
    sample(px, py, out) {
      out.vx = 3 + (py - 150) / 20 + Math.sin(t * 0.3);
      out.vy = -5 * Math.sin((px - 200) / 25);
      out.initial = 1;
      out.liquid = Math.max(0, 1 + rate * t);
      return out;
    },
  };
}
const make = config => cloudMotion({ roles, x, y, count, config });
const run = (m, fps, seconds, from = 0) => {
  for (let f = 0; f <= Math.round(seconds * fps); f++) {
    const t = from + f / fps;
    m.begin(t, t * 8, undefined, 1, undefined);
  }
  return m;
};
const pose = (m, i) => m.pose(i, {});
const rest = { x: 0, y: 0, turn: 0, opacity: 1, size: 1 };

test('starts exactly on the original pigment, and only cloud moves', () => {
  const m = make({ air: fakeAir() });
  m.begin(5, 40, undefined, 1, undefined);
  for (let i = 0; i < count; i++) assert.deepEqual(pose(m, i), rest);
  run(m, 30, 6, 5);
  assert.deepEqual(pose(m, 100), rest);
});

test('moves locally and not as a rigid body, within bounds', () => {
  const m = run(make({ air: fakeAir() }), 30, 6), left = pose(m, 2), right = pose(m, 8);
  assert.ok(Math.abs(left.y - right.y) > 6);
  assert.ok(Math.abs(pose(m, 0).x - pose(m, 90).x) > 6);
  run(m, 30, 60, 6);
  for (let i = 0; i < 100; i++) {
    const p = pose(m, i);
    assert.ok(Math.abs(p.x) <= 24 && Math.abs(p.y) <= 28 && Math.abs(p.turn) <= 0.22);
  }
});

test('is smooth at 60fps', () => {
  const m = make({ air: fakeAir(-0.05) });
  let last = rest;
  for (let f = 0; f <= 600; f++) {
    m.begin(f / 60, (f / 60) * 8, undefined, 1, undefined);
    const p = pose(m, 2);
    assert.ok(Math.hypot(p.x - last.x, p.y - last.y) < 0.25);
    assert.ok(Math.abs(p.opacity - last.opacity) < 0.01);
    last = p;
  }
});

test('the same at any frame rate', () => {
  const [a, b, c] = [24, 30, 60].map(fps => run(make({ air: fakeAir(-0.05) }), fps, 8));
  for (const i of [0, 37, 99])
    for (const key of Object.keys(rest)) {
      assert.ok(Math.abs(pose(a, i)[key] - pose(b, i)[key]) < 1e-4);
      assert.ok(Math.abs(pose(a, i)[key] - pose(c, i)[key]) < 1e-4);
    }
});

test('condensing thickens the paint and evaporating thins it', () => {
  const wet = pose(run(make({ air: fakeAir(0.1) }), 30, 6), 44),
    dry = pose(run(make({ air: fakeAir(-0.1) }), 30, 6), 44);
  assert.ok(wet.opacity > 1 && wet.size > 1);
  assert.ok(dry.opacity < 1 && dry.size < 1);
  assert.ok(dry.opacity > 0.75, 'the dense body stays legible');
});

test('rewinding starts again', () => {
  const m = run(make({ air: fakeAir(-0.05) }), 30, 5);
  m.begin(1, 8, undefined, 1, undefined);
  assert.deepEqual(pose(m, 37), rest);
});

test('a long seek does bounded work', () => {
  let steps = 0;
  const air = fakeAir(), step = air.step;
  air.step = dt => (steps++, step(dt));
  const m = make({ air });
  m.begin(0, 0, undefined, 1, undefined);
  m.begin(1000, 8000, undefined, 1, undefined);
  assert.equal(steps, 12 * 24);
});

test('runs in the real moist air', () => {
  const m = run(make({}), 30, 6);
  for (let i = 0; i < count; i++)
    for (const v of Object.values(pose(m, i))) assert.ok(Number.isFinite(v));
});
