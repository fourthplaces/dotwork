// THE NEAREST FIRST.
//   node --test packages/particle-engine/test/nearest.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  nearestFirst
} from '../src/index.js';
import {
  lcg
} from './by-hand.mjs';

// THE NEAREST IS THE NEAREST. Stopping one ring of cells past the first that holds anything is
// not enough: a place found on the slant of its ring may be farther off than one straight along in
// a ring beyond. (So it was, once: 20 turns in 45,000 took a place that was not the nearest free.)
test('the nearest first takes the nearest that is still free, every turn: the same as looking at every one', () => {
  const R = lcg(11);
  let turns = 0;
  for (let run = 0; run < 60; run++) {
    const na = 200 + Math.floor(R() * 1500),
      nb = 200 + Math.floor(R() * 1500),
      wide = 0.6 + R() * 2.4,
      ax = new Float32Array(na),
      ay = new Float32Array(na),
      bx = new Float32Array(nb),
      by = new Float32Array(nb);
    for (let i = 0; i < na; i++) {
      ax[i] = (R() - 0.5) * wide;
      ay[i] = (R() - 0.5) * wide * 0.7;
    }
    for (let i = 0; i < nb; i++) {
      bx[i] = (R() - 0.5) * wide + 0.3;
      by[i] = (R() - 0.5) * wide * 0.7;
    }
    const pa = new Int32Array(na),
      pb = new Int32Array(na),
      made = nearestFirst(
        Array.from({ length: na }, (_, i) => i),
        Array.from({ length: nb }, (_, i) => i),
        ax,
        ay,
        bx,
        by,
        3,
        pa,
        pb
      ),
      free = new Uint8Array(nb).fill(1);
    assert.ok(made > 0.9 * Math.min(na, nb), 'it made only ' + made + ' pairs');
    for (let m = 0; m < made; m++) {
      const a = pa[m],
        b = pb[m];
      let best = Infinity;
      for (let j = 0; j < nb; j++)
        if (free[j]) best = Math.min(best, Math.hypot(bx[j] - ax[a], by[j] - ay[a]));
      const got = Math.hypot(bx[b] - ax[a], by[b] - ay[a]);
      assert.ok(free[b], 'a place was taken twice');
      free[b] = 0;
      turns++;
      assert.ok(
        got <= best + 1e-6,
        'run ' +
          run +
          ', turn ' +
          m +
          ': it took a place ' +
          got.toFixed(4) +
          ' off; one ' +
          best.toFixed(4) +
          ' off was free'
      );
    }
  }
  assert.ok(turns > 40000);
});
