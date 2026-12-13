import test from 'node:test';
import assert from 'node:assert/strict';
import { riverGuide, flowNoise, flowSurge } from '../examples/living-painting/picture-river.js';

const banks = [[300, 440, 520], [420, 300, 430], [560, 420, 640], [720, 200, 760]];

test('flow noise is bounded, continuous and repeatable', () => {
  for (let j = 0; j < 2000; j++) {
    const x = j * 0.137 - 40, y = j * 0.051 - 3, z = j * 0.029 - 9, v = flowNoise(x, y, z);
    assert.ok(v >= 0 && v < 1);
    assert.equal(flowNoise(x, y, z), v);
    assert.ok(Math.abs(flowNoise(x + 1e-4, y, z) - v) < 1e-3);
  }
});

test('patches change pace smoothly and never run upstream', () => {
  let low = Infinity, high = -Infinity;
  for (let arc = 0; arc < 900; arc += 45)
    for (let t = 0; t < 30; t += 0.05) {
      const rate = (flowSurge(arc, 0.4, t + 0.05) - flowSurge(arc, 0.4, t)) / 0.05;
      assert.ok(Math.abs(rate) < 0.45, `rate ${rate}`);
      low = Math.min(low, rate);
      high = Math.max(high, rate);
    }
  assert.ok(high - low > 0.2, 'pace really varies');
});

test('neighbours go together, far patches and lanes differ', () => {
  let near = 0, far = 0;
  for (let t = 0; t < 40; t += 0.5) {
    const here = flowSurge(200, 0.3, t);
    near += Math.abs(flowSurge(203, 0.31, t) - here);
    far += Math.abs(flowSurge(600, 0.85, t) - here);
  }
  assert.ok(near * 4 < far, `near ${near}, far ${far}`);
});

test('eddies keep the current inside its banks, curved, downstream and unbroken', () => {
  const river = riverGuide(banks), out = {}, next = {};
  for (const f of [0, 0.15, 0.5, 0.85, 1]) {
    const length = river.length(river.lane(f));
    for (const t of [0, 3.3, 11, 47]) {
      let lastY = -Infinity;
      for (let s = 0; s <= length; s += 3) {
        river.current(f, s, t, out);
        assert.ok(out.x > river.left(out.y) && out.x < river.right(out.y));
        assert.ok(out.y >= lastY);
        lastY = out.y;
        river.current(f, s, t + 1 / 60, next);
        assert.ok(Math.hypot(next.x - out.x, next.y - out.y) < 0.6);
      }
    }
  }
});
