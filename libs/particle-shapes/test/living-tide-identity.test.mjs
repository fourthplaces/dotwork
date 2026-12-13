// The painter joins a row's past places into its stroke, so a row must stay the same mark from
// one frame to the next, seen or not.
import assert from 'node:assert/strict';
import test from 'node:test';

import { direction } from '../examples/living-painting/tide/direction.js';
import { surf } from '../examples/living-painting/tide/surf.js';
import { tide } from '../examples/living-painting/tide/tide.js';

// Orange sky, a teal sea with an ivory lip, brown rocks below.
const art = new Uint8ClampedArray(960 * 720 * 4);
for (let y = 0; y < 720; y++) {
  for (let x = 0; x < 960; x++) {
    const lip = x >= 300 && x < 660 && y >= 100 && y < 160;
    const colour = lip ? [244, 236, 208] : y < 200 ? [232, 138, 78] : y < 500 ? [40, 122, 128] : [112, 72, 46];
    art.set([...colour, 255], (y * 960 + x) * 4);
  }
}

const FIELDS = ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here'];
// Time, foam and stroke all change; motion stays above 0.
const FRAMES = [
  [0, {}],
  [1 / 60, {}],
  [0.9, { foam: 0.3, stroke: 0 }],
  [2.4, { foam: 1.4, stroke: 1.6, relief: 0 }],
  [5.5, { motion: 0.05, foam: 0.3 }],
  [8.1, { motion: 1.6, foam: 1.4, relief: 1.6 }],
  [11.99, {}],
  [12, {}],
];

const PAINTINGS = [
  ['Glass', surf],
  ['Ember', direction],
  ['Gust', direction],
  ['Falls', direction],
  ['Veil', direction],
];

for (const [name, make] of PAINTINGS) {
  for (const look of ['Oil', 'Dots']) {
    test(`${name} (${look}): each row stays one mark while it fades in and out`, () => {
      const scene = tide(art, (pixels) => make(pixels, name));
      let count = 0, keys = null, before = null, hid = 0, returned = 0;
      for (const [t, controls] of FRAMES) {
        const f = scene.frame(t, look, controls);
        const at = `t=${t} ${JSON.stringify(controls)}`;
        if (!keys) {
          count = f.n;
          keys = f.keys.slice(0, f.n);
          assert.ok(count > 0 && count < 110000, `count ${count}`);
        }
        assert.equal(f.n, count, `count changed, ${at}`);
        assert.equal(keys.findIndex((key, i) => key !== f.keys[i]), -1, `a row changed marks, ${at}`);
        for (const field of FIELDS) {
          assert.equal(f.now[field].subarray(0, count).findIndex((v) => !Number.isFinite(v)), -1, `${field}, ${at}`);
        }
        assert.equal(f.path.subarray(0, count * f.places * 2).findIndex((v) => !Number.isFinite(v)), -1, `path, ${at}`);
        assert.equal(f.long.subarray(0, count).findIndex((v) => !Number.isFinite(v)), -1, `long, ${at}`);
        if (look === 'Dots') assert.ok(f.long.subarray(0, count).every((v) => v === 0), `a dot with length, ${at}`);

        const seen = f.now.seen.slice(0, count);
        assert.ok(seen.some((v) => v > 0), `nothing visible, ${at}`);
        for (let i = 0; before && i < count; i++) {
          if (before[i] > 0 && seen[i] === 0) hid++;
          if (before[i] === 0 && seen[i] > 0) returned++;
        }
        before = seen;
      }
      assert.ok(hid > 0, 'no row went invisible');
      assert.ok(returned > 0, 'no row came back');
    });
  }
}

test('an unseen mark keeps its row only for a producer that asks', () => {
  const draw = (t, controls, put) => {
    put(100, 100, 4, 0, 2, 9, 9, 9, 0.004, 0.1, 0);
    put(NaN, 100, 4, 0, 0, 9, 9, 9, 1, 0.2, 0);
    put(200, 200, 4, 0, 2, 9, 9, 9, 1, 0.3, 0);
  };
  const painted = (stableRows) => {
    const f = tide(art, () => ({ full: true, stableRows, draw })).frame(0);
    return Array.from({ length: f.n }, (_, i) => [f.now.seen[i], Number.isFinite(f.now.x[i] + f.now.size[i])]);
  };
  assert.deepEqual(painted(false), [[1, true]]);
  assert.deepEqual(painted(true), [[0, true], [0, true], [1, true]]);
});
