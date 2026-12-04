import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf } from '../src/book.js';
import { readBook } from '../src/said.js';
import { PAGE } from '../src/page.js';
import { THREAD_SAMPLES, solveThreadCurve } from '../src/thread-curve.js';

const tinyOrb = {
  width: 64,
  height: 64,
  painted: 0.25,
  palette: ['#f8d858', '#ffffff'],
  x: [32, 30, 34, 32],
  y: [32, 30, 34, 28],
  c: [0, 0, 1, 1]
};

function makeBookWithThread(threadOverrides = {}, holdOverrides = {}) {
  return {
    book: {
      title: 'Live Thread Test',
      entities: {
        orb: {
          dots: 16,
          forms: { idle: { painting: 'orb' } }
        },
        golden_thread: {
          dots: 400,
          brush: 0.15,
          forms: {
            weaving: {
              thread: {
                palette: ['#c47e16', '#f9d656', '#ffffff'],
                width: 0.0,
                speed: 0.05,
                shimmer: 0.4,
                loop: true,
                ...threadOverrides
              }
            }
          }
        }
      },
      scenes: [
        {
          name: 'floating',
          holds: {
            orb_a: {
              of: 'orb',
              at: [-0.25, -0.15],
              size: 0.1,
              depth: -0.05,
              effects: [{ move: [0.12, 0.08, 0.06], duration: 4, returns: true }]
            },
            orb_b: {
              of: 'orb',
              at: [0.22, -0.12],
              size: 0.1,
              depth: 0.04,
              effects: [{ move: [-0.08, 0.14, -0.05], duration: 3, returns: true }]
            },
            orb_c: {
              of: 'orb',
              at: [0.05, 0.24],
              size: 0.1,
              depth: 0.02,
              effects: [{ move: [0.10, -0.09, 0.08], duration: 5, returns: true }]
            },
            golden_thread: {
              as: 'weaving',
              follows: ['orb_a', 'orb_b', 'orb_c'],
              curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.1, seed: 7 },
              depth: 0,
              ...holdOverrides
            }
          }
        }
      ]
    },
    paintingNamed: name => {
      if (name === 'orb') return tinyOrb;
      throw new Error('Unknown painting: ' + name);
    }
  };
}

test('thread DSL validates follows, curve, and refuses unknown or self targets', () => {
  assert.throws(
    () => readBook(makeBookWithThread({}, { follows: ['orb_a', 'missing_orb'] }).book, () => tinyOrb),
    /does not hold/
  );
  assert.throws(
    () => readBook(makeBookWithThread({}, { follows: ['orb_a', 'golden_thread'] }).book, () => tinyOrb),
    /cannot follow itself/
  );
  assert.throws(
    () => readBook(makeBookWithThread({}, { follows: ['orb_a', { of: 'missing_orb', offset: [0.1, 0, 0] }] }).book, () => tinyOrb),
    /does not hold/
  );
  assert.throws(
    () => readBook(makeBookWithThread({}, { follows: ['orb_a'] }).book, () => tinyOrb),
    /at least two/
  );
});

test('solveThreadCurve passes through every 3D anchor with and without chord-relative loops', () => {
  const anchors = [
    [-0.3, -0.2, -0.1],
    [0.32, -0.15, 0.12],
    [0.18, 0.28, -0.06],
    [-0.26, 0.24, 0.09]
  ];
  for (const loops of [0, 0.75]) {
    const samples = new Float32Array(THREAD_SAMPLES * 4);
    const { totalLength } = solveThreadCurve(anchors, { loop: true, loops, loopSize: 0.06, loopGap: 0.15, seed: 11 }, samples);
    assert.ok(totalLength > 1.0, 'curve should have non-trivial arc length');
    for (const a of anchors) {
      let best = Infinity;
      for (let k = 0; k < THREAD_SAMPLES; k++) {
        const d = Math.hypot(samples[k * 4] - a[0], samples[k * 4 + 1] - a[1], samples[k * 4 + 2] - a[2]);
        if (d < best) best = d;
      }
      assert.ok(best < 0.012, `curve (loops=${loops}) must pass through live anchor [${a}], closest dist=${best}`);
    }
  }
});

test('live Thread tracks moving orbs in 3D at every tick and is strictly deterministic', () => {
  const built = bookOf(makeBookWithThread(), { rate: 60, budget: 48000 });
  const page = built.picture(0);
  const things = page.made.things;
  assert.equal(things.length, 4);
  const threadThing = things.find(th => th.n > 100);
  const orbThings = things.filter(th => th !== threadThing);
  assert.equal(orbThings.length, 3);
  assert.ok(threadThing && threadThing.n >= 300);

  const measureAt = tick => {
    const td = threadThing.at(tick);
    const threadPts = [];
    for (let i = 0; i < td.n; i++) {
      if (td.id[i] >= 0) threadPts.push([td.x[i], td.y[i], td.z[i]]);
    }
    const centers = orbThings.map(ot => {
      const od = ot.at(tick);
      let sx = 0, sy = 0, sz = 0, c = 0;
      for (let i = 0; i < od.n; i++) {
        if (od.id[i] >= 0) { sx += od.x[i]; sy += od.y[i]; sz += od.z[i]; c++; }
      }
      return [sx / c, sy / c, sz / c];
    });
    return { threadPts, centers };
  };

  const t0 = measureAt(0);
  const t1 = measureAt(135); // orbs have floated substantially along their 3D effects!
  const t0Again = measureAt(0);

  // Confirm orbs actually moved in 3D between tick 0 and tick 135
  const orbDisplacement = Math.hypot(
    t1.centers[0][0] - t0.centers[0][0],
    t1.centers[0][1] - t0.centers[0][1],
    t1.centers[0][2] - t0.centers[0][2]
  );
  assert.ok(orbDisplacement > 0.02, `expected orb to float in 3D, displacement=${orbDisplacement}`);

  // At BOTH ticks, the golden thread must pass right through every orb's live 3D centre!
  for (const [label, snap] of [['t=0', t0], ['t=135', t1]]) {
    for (const c of snap.centers) {
      let best = Infinity;
      for (const p of snap.threadPts) {
        const d = Math.hypot(p[0] - c[0], p[1] - c[1], p[2] - c[2]);
        if (d < best) best = d;
      }
      assert.ok(best < 0.025, `thread must track live orb centre at ${label}, closest=${best}`);
    }
  }

  // Strict stateless determinism: asking t=0 after t=135 produces identical thread positions
  for (let i = 0; i < 20; i++) {
    assert.equal(t0Again.threadPts[i][0], t0.threadPts[i][0]);
    assert.equal(t0Again.threadPts[i][1], t0.threadPts[i][1]);
    assert.equal(t0Again.threadPts[i][2], t0.threadPts[i][2]);
  }
});

test('loop topology stays continuous across moving frames (no chunking or popping)', () => {
  // Two orbs oscillating directly across loopGap (0.10): must never pop knots or jump positions!
  const built = bookOf(
    makeBookWithThread(
      { speed: 0 },
      { curve: { kind: 'cubic', loops: 1.0, loopSize: 0.04, loopGap: 0.35, seed: 3 } }
    ),
    { rate: 60, budget: 48000 }
  );
  const page = built.picture(0);
  const threadThing = page.made.things.find(th => th.n > 100);
  let prev = null;
  let maxStep = 0;
  for (let tick = 0; tick <= 240; tick += 4) {
    const td = threadThing.at(tick);
    const snap = Float32Array.from({ length: 60 }, (_, i) => td.x[i * 4]);
    if (prev) {
      for (let i = 0; i < snap.length; i++) {
        const d = Math.abs(snap[i] - prev[i]);
        if (d > maxStep) maxStep = d;
      }
    }
    prev = snap;
  }
  assert.ok(maxStep < 0.025, `thread particles must glide smoothly with zero popping jumps, maxStep=${maxStep}`);
});

test('mixed follows accepts actor names, static [x, y, z] waypoints, and relative { of, offset } anchors', () => {
  const staticWaypoint = [0.0, -0.28, 0.0];
  const offset = [0.12, -0.06, 0.02];
  const built = bookOf(
    makeBookWithThread(
      { speed: 0 },
      {
        follows: [
          'orb_a',
          staticWaypoint,
          { of: 'orb_b', offset },
          'orb_c'
        ],
        curve: { kind: 'cubic', loops: 0, loopSize: 0.04, loopGap: 0.2, seed: 19 }
      }
    ),
    { rate: 60, budget: 48000 }
  );
  const page = built.picture(0);
  const threadThing = page.made.things.find(th => th.n > 100);
  // Paint order is farthest-first: orb_b (depth 0.04) is index 0, orb_c (0.02) is 1, orb_a (-0.05) is 2.
  const orbB = page.made.things.filter(th => th !== threadThing)[0];

  const atTick = tick => {
    const td = threadThing.at(tick);
    const pts = [];
    for (let i = 0; i < td.n; i++) if (td.id[i] >= 0) pts.push([td.x[i], td.y[i], td.z[i]]);
    const od = orbB.at(tick);
    let sx = 0, sy = 0, sz = 0, c = 0;
    for (let i = 0; i < od.n; i++) if (od.id[i] >= 0) { sx += od.x[i]; sy += od.y[i]; sz += od.z[i]; c++; }
    return { pts, orbB: [sx / c, sy / c, sz / c] };
  };

  for (const tick of [0, 90]) {
    const snap = atTick(tick);
    // Page coordinates are scaled by PAGE.wide (2.4); relative anchor moves in lock-step with orb_b!
    const expectedStaticPt = staticWaypoint.map(v => v * PAGE.wide);
    const expectedOffsetPt = [
      snap.orbB[0] + offset[0] * PAGE.wide,
      snap.orbB[1] + offset[1] * PAGE.wide,
      snap.orbB[2] + offset[2] * PAGE.wide
    ];
    for (const target of [expectedStaticPt, expectedOffsetPt]) {
      let best = Infinity;
      for (const p of snap.pts) {
        const d = Math.hypot(p[0] - target[0], p[1] - target[1], p[2] - target[2]);
        if (d < best) best = d;
      }
      assert.ok(best < 0.03, `mixed follows thread must pass through [${target}] at tick=${tick}, closest=${best}`);
    }
  }
});

test('steer curve kind solves a smooth deterministic bounded-curvature ribbon', () => {
  const anchors = [
    [0.0, 0.0, 0.0],
    [-0.18, -0.14, 0.0],
    [0.18, -0.14, 0.0],
    [0.24, 0.14, 0.0],
    [-0.22, 0.16, 0.0]
  ];
  const samplesA = new Float32Array(THREAD_SAMPLES * 4);
  const samplesB = new Float32Array(THREAD_SAMPLES * 4);
  const resA = solveThreadCurve(anchors, { kind: 'steer', minRadius: 0.055, loops: 0.9, loop: true, seed: 101 }, samplesA);
  const resB = solveThreadCurve(anchors, { kind: 'steer', minRadius: 0.055, loops: 0.9, loop: true, seed: 101 }, samplesB);
  assert.ok(resA.totalLength > 1.2, `expected long steered ribbon, got ${resA.totalLength}`);
  // Strictly deterministic
  for (let i = 0; i < samplesA.length; i++) assert.equal(samplesA[i], samplesB[i]);
  // Closed loop seam continuity
  const seamDist = Math.hypot(
    samplesA[0] - samplesA[(THREAD_SAMPLES - 1) * 4],
    samplesA[1] - samplesA[(THREAD_SAMPLES - 1) * 4 + 1]
  );
  assert.ok(seamDist < 0.02, `steered ribbon seam should be closed and smooth, seamDist=${seamDist}`);
  // Also builds cleanly via bookOf with static waypoints
  const built = bookOf(
    makeBookWithThread(
      { speed: 0.02 },
      {
        follows: anchors,
        curve: { kind: 'steer', minRadius: 0.055, loops: 0.9, seed: 101 }
      }
    ),
    { rate: 60, budget: 48000 }
  );
  const page = built.picture(0);
  const threadThing = page.made.things.find(th => th.n > 100);
  const td = threadThing.at(30);
  assert.ok(td.n >= 300);
});
