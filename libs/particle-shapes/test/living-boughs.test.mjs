// The living painting's snowy boughs (examples/living-painting/boughs.js).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { boughs } from '../examples/living-painting/boughs.js';
import { passingBreeze } from '../examples/living-painting/passing-breeze.js';

const SPEC = [[200, 300, 320, 330, 24], [600, 250, 480, 290, 24]];
const breeze = passingBreeze();
const SNOW = [0.92, 0.95, 1], PINE = [0.1, 0.2, 0.18];
// [x, y, role, colour, size, length]
const DABS = [
  [200, 300, 1, PINE, 6, 14], // 0: root
  [320, 330, 1, PINE, 6, 14], // 1: tip
  [260, 315, 2, PINE, 6, 14], // 2: middle
  [315, 329, 0, SNOW, 1.8, 5], // 3: powder by the tip
  [320, 330, 12, SNOW, 1.8, 5], // 4: river
  [320, 330, 13, SNOW, 1.8, 5], // 5: cloud
  [800, 600, 1, SNOW, 1.8, 5], // 6: far away
  [480, 290, 4, PINE, 6, 14], // 7: the other tip
];
const column = f => Float32Array.from(DABS, f);
const rows = {
  HX: column(d => d[0]), HY: column(d => d[1]), CL: column(d => d[2]), KEY: column((_, i) => i / 10),
  CR: column(d => d[3][0]), CG: column(d => d[3][1]), CB: column(d => d[3][2]), SZ: column(d => d[4]), LN: column(d => d[5]),
};
const make = () => boughs(SPEC, breeze, rows, DABS.length);
const at = (rig, i) => rig.pose(i, {});
const moved = (p, i) => Math.hypot(p.x - DABS[i][0], p.y - DABS[i][1]);
function sweep(gain, i, rig = make()) {
  const out = [];
  for (let k = 0; k <= breeze.period * 60; k++) { rig.begin(k / 60, gain); out.push(at(rig, i)); }
  return out;
}

test('roots stay pinned; only terrain near a bough is bound', () => {
  const rig = make();
  assert.deepEqual(Array.from(rig.bound), [0, 1, 1, 1, 0, 0, 0, 1]);
  for (const i of [0, 4, 5, 6]) for (const p of sweep(1, i, rig)) {
    assert.deepEqual(p, { x: DABS[i][0], y: DABS[i][1], turn: 0, opacity: 1 });
  }
});

test('the gust bows the tips a few px, more than the middle, without jumps', () => {
  for (const i of [1, 7]) {
    const path = sweep(1, i);
    const peak = Math.max(...path.map(p => moved(p, i)));
    assert.ok(peak > 4 && peak < 7.5, `tip ${peak}`);
    assert.ok(Math.max(...path.map(p => p.y - DABS[i][1])) > 3.5, 'bows downward');
    path.slice(1).forEach((p, k) => assert.ok(Math.hypot(p.x - path[k].x, p.y - path[k].y) < 0.5));
  }
  const middle = Math.max(...sweep(1, 2).map(p => moved(p, 2)));
  assert.ok(middle > 0.5 && middle < 3, `middle ${middle}`);
});

test('powder falls, fades, and returns unseen', () => {
  const path = sweep(1, 3);
  const seen = path.filter(p => p.opacity > 0.05);
  const drop = Math.max(...seen.map(p => p.y - DABS[3][1]));
  assert.ok(drop > 25 && drop < 95, `drop ${drop}`);
  assert.ok(path.some(p => p.opacity === 0));
  path.slice(1).forEach((p, k) => {
    const q = path[k], visible = Math.min(p.opacity, q.opacity);
    assert.ok(Math.hypot(p.x - q.x, p.y - q.y) * visible < 1.5, `jump at frame ${k}`);
    assert.ok(Math.abs(p.opacity - q.opacity) < 0.1);
  });
});

test('Calm only breathes; any time can be asked again', () => {
  for (const p of sweep(0, 3)) {
    assert.equal(p.opacity, 1);
    assert.ok(moved(p, 3) < 1.1);
  }
  const a = make(), b = make();
  a.begin(4.2, 1);
  const first = at(a, 3);
  a.begin(9, 1);
  a.begin(4.2, 1);
  b.begin(4.2, 1);
  assert.deepEqual(at(a, 3), first);
  assert.deepEqual(at(b, 3), first);
});
