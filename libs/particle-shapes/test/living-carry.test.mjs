import assert from 'node:assert/strict';
import { test } from 'node:test';
import { current } from '../examples/living-painting/tide/carry.js';

const LOOP = 12;
const CONTROLS = Object.freeze({ height: 1, peel: 1, foam: 1, impact: 1 });
const NUMBERS = ['x', 'z', 'h', 'vx', 'vz', 'vh', 'u', 'v', 'key', 'age', 'release',
  'foam', 'alpha', 'hit', 'since', 'jet', 'kind'];
const VISIBLE = 0.05;

const sea = current();
// Prime stride, so that index-patterned kinds or rows are not aliased.
const ids = [];
for (let i = 0; i < sea.count; i += 37) ids.push(i);

// NaN poison exposes any field that sample() forgets to write.
const poisoned = () => Object.fromEntries([...NUMBERS, 'front'].map((f) => [f, NaN]));
const at = (i, t, controls = CONTROLS) => ({ ...sea.sample(i, t, controls, poisoned()) });

// One shared trajectory grid over the whole loop: 0.1 s steps.
const tracks = ids.map((i) => Array.from({ length: LOOP * 10 }, (_, n) => at(i, n / 10)));

test('fills the caller\'s object with finite, in-range state', () => {
  assert.equal(sea.count, 36000);
  const out = poisoned();
  assert.equal(sea.sample(0, 1, CONTROLS, out), out);
  for (const track of tracks) {
    for (const p of track) {
      for (const f of NUMBERS) assert.ok(Number.isFinite(p[f]), `${f} = ${p[f]}`);
      assert.equal(typeof p.front, 'boolean');
      assert.ok([0, 1, 2].includes(p.kind), `kind ${p.kind}`);
      assert.ok([0, 1, 2, 3, 4].includes(p.hit), `hit ${p.hit}`);
      for (const f of ['v', 'key', 'foam', 'alpha', 'jet']) {
        assert.ok(p[f] >= 0 && p[f] <= 1, `${f} = ${p[f]}`);
      }
      if (p.hit > 0) assert.ok(p.since >= 0, `hit ${p.hit} before contact`);
      assert.equal(p.key, track[0].key, 'key is stable over time');
    }
  }
});

test('central high water travels shorewards into the foreground', () => {
  const travel = [];
  for (const track of tracks) {
    const seen = track.filter((p) => p.alpha > VISIBLE);
    if (!seen.length) continue;
    const { kind, u, v } = seen[0];
    if (kind !== 0 || u < 300 || u > 660 || v < 0.6) continue;
    const z = seen.map((p) => p.z);
    travel.push({ span: Math.max(...z) - Math.min(...z), reach: Math.max(...z) });
  }
  assert.ok(travel.length >= 20, `only ${travel.length} central high particles`);
  const share = (ok) => travel.filter(ok).length / travel.length;
  assert.ok(share((p) => p.span > 100) > 0.4, `travelling share ${share((p) => p.span > 100)}`);
  assert.ok(share((p) => p.reach > 560) > 0.25, `foreground share ${share((p) => p.reach > 560)}`);
});

test('both large rocks are struck and throw jets that rise then fall', () => {
  for (const rock of [1, 2]) {
    let struck = 0;
    let arcs = 0;
    for (const track of tracks) {
      const after = track.filter((p) => p.hit === rock && p.alpha > VISIBLE)
        .sort((a, b) => a.since - b.since);
      if (!after.length) continue;
      struck++;
      const jets = after.map((p) => p.jet);
      const peak = Math.max(...jets);
      const top = jets.indexOf(peak);
      if (peak > 0.2 && Math.min(...jets.slice(0, top + 1)) < peak - 0.1
        && Math.min(...jets.slice(top)) < peak - 0.1) arcs++;
    }
    assert.ok(struck >= 5, `rock ${rock}: ${struck} contacts`);
    assert.ok(arcs >= 3, `rock ${rock}: ${arcs} rising and falling jets`);
  }
});

test('impact 0 is the rock-free counterfactual', () => {
  const calm = { ...CONTROLS, impact: 0 };
  for (const i of ids) {
    for (let t = 0; t < LOOP; t += 0.25) assert.equal(at(i, t, calm).hit, 0);
  }
});

test('visible particles move without spatial jumps, including across the loop seam', () => {
  for (let k = 0; k < ids.length; k += 3) {
    let prev = at(ids[k], 0);
    for (let n = 1; n <= LOOP * 60 + 1; n++) {
      const next = at(ids[k], n / 60);
      if (prev.alpha > VISIBLE && next.alpha > VISIBLE) {
        const step = Math.hypot(next.x - prev.x, next.z - prev.z, next.h - prev.h);
        assert.ok(step < 30, `particle ${ids[k]} jumped ${step.toFixed(1)} at t=${(n / 60).toFixed(3)}`);
      }
      prev = next;
    }
  }
});

test('particle 2442 passes its rock contact without a jump', () => {
  let prev = at(2442, 1);
  for (let n = 61; n <= 120; n++) {
    const next = at(2442, n / 60);
    const step = Math.hypot(next.x - prev.x, next.z - prev.z, next.h - prev.h);
    assert.ok(step < 30, `jumped ${step.toFixed(1)} at t=${(n / 60).toFixed(3)}`);
    prev = next;
  }
});

test('paths match the rock-free counterfactual until first contact', () => {
  const calm = { ...CONTROLS, impact: 0 };
  for (let i = 0; i < sea.count; i += 173) {
    for (let n = 0; n <= 40; n++) {
      const t = n / 10;
      const struck = at(i, t);
      if (struck.hit !== 0) break;
      const free = at(i, t, calm);
      for (const f of ['x', 'z', 'h']) {
        assert.ok(Math.abs(struck[f] - free[f]) <= 0.01,
          `particle ${i} t=${t}: ${f} ${struck[f]} != ${free[f]}`);
      }
    }
  }
});

test('scrubbing is deterministic and visible state repeats every loop', () => {
  const near = (a, b, label) => {
    for (const f of ['x', 'z', 'h', 'alpha']) {
      assert.ok(Math.abs(a[f] - b[f]) < 1e-6, `${label}: ${f} ${a[f]} != ${b[f]}`);
    }
  };
  const fresh = current();
  for (let k = 0; k < ids.length; k += 5) {
    const i = ids[k];
    for (const t of [8.35, 0.4, 11.95, 3.7]) {
      const first = at(i, t);
      assert.deepEqual({ ...fresh.sample(i, t, CONTROLS, poisoned()) }, first);
      const later = at(i, t + LOOP);
      if (first.alpha > VISIBLE || later.alpha > VISIBLE) near(first, later, `particle ${i} t=${t}`);
    }
  }
});
