import test from 'node:test';
import assert from 'node:assert/strict';
import { behindSails } from '../examples/living-painting/hidden-clouds.js';
import { CLOUD } from '../examples/living-painting/picture-clouds.js';
import { CANVAS } from '../examples/living-painting/sailing.js';

const sky = { line: () => 447 };

// (a 4px lattice about a block of sail, x 300..400, y 200..260; cloud where `cloudy` says)
function scene(cloudy, spare = 1000) {
  const marks = [];
  for (let y = 180; y <= 280; y += 4)
    for (let x = 180; x <= 520; x += 4) {
      const sail = x >= 300 && x <= 400 && y >= 200 && y <= 260;
      marks.push([x, y, sail ? CANVAS : cloudy(x) ? CLOUD : 0]);
    }
  const cap = marks.length + spare, field = {};
  for (const name of ['HX', 'HY', 'TX', 'TY', 'LN', 'SZ', 'AL', 'CR', 'CG', 'CB', 'KEY', 'A0', 'A1'])
    field[name] = new Float32Array(cap);
  field.CL = new Uint8Array(cap);
  marks.forEach(([x, y, role], i) => {
    field.HX[i] = x; field.HY[i] = y; field.CL[i] = role; field.CR[i] = role === CLOUD ? 230 : 40;
  });
  return { field, painted: marks.length, hidden: marks.filter(m => m[2] === CANVAS).length };
}
const run = (s, limit) => behindSails({}, sky, s.painted, limit, s.field);

test('cloud either side fills the hidden places with cloud paint', () => {
  const s = scene(() => true), n = run(s, 1000);
  assert.ok(n > s.hidden * 0.95);
  const { HX, HY, CL, CR, A0, A1, KEY } = s.field, keys = new Set();
  for (let i = s.painted; i < s.painted + n; i++) {
    assert.ok(HX[i] >= 300 && HX[i] <= 400 && HY[i] >= 200 && HY[i] <= 260);
    assert.deepEqual([CL[i], CR[i], A0[i], A1[i]], [CLOUD, 230, HX[i], 0]);
    keys.add(KEY[i]);
  }
  assert.equal(keys.size, n);
});

test('the limit and the arrays are respected', () => {
  const s = scene(() => true);
  assert.equal(run(s, 17), 17);
  assert.equal(s.field.CL[s.painted + 17], 0);
  assert.equal(run(scene(() => true, 5), 1000), 5);
});

test('clear sky gets no invented cloud', () => {
  assert.equal(run(scene(() => false), 1000), 0);
});

test('cloud on one side only thins toward the clear side', () => {
  const s = scene(x => x < 300), n = run(s, 1000);
  const xs = Array.from(s.field.HX.subarray(s.painted, s.painted + n));
  assert.ok(xs.filter(x => x < 320).length > 0);
  assert.equal(xs.filter(x => x > 380).length, 0);
});
