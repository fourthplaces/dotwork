import test from 'node:test';
import assert from 'node:assert/strict';

import { riverWind } from '../examples/living-painting/river-wind.js';

const open = (...points) => ({ points, loop: false });

function circle(cx, cy, r, clockwise) {
  const points = [];
  for (let i = 0; i < 32; i++) {
    const a = ((clockwise ? i : -i) / 32) * Math.PI * 2;
    points.push([(cx + Math.cos(a) * r) / 960, (cy + Math.sin(a) * r) / 720]);
  }
  return { points, loop: true };
}

const snapshot = (model) => JSON.parse(JSON.stringify({ leaves: model.leaves, rings: model.rings }));
const heldCount = (model) => model.leaves.filter((l) => l.state === 'held').length;

test('calm breeze flows right at 13-22 px/s with travelling gusts', () => {
  const wind = riverWind();
  const out = {};
  let min = Infinity;
  let max = -Infinity;
  for (let t = 0; t < 60; t += 1.7) {
    for (let x = 0; x <= 960; x += 120) {
      for (let y = 0; y <= 720; y += 180) {
        const result = wind.sample(x, y, t, out);
        assert.equal(result, out);
        assert.equal(out.strength, 0);
        assert.ok(Math.abs(out.vy) < 5);
        min = Math.min(min, out.vx);
        max = Math.max(max, out.vx);
      }
    }
  }
  assert.ok(min >= 13 && max <= 22, `range ${min}..${max}`);
  assert.ok(max - min > 4, 'gusts vary');
  const fresh = wind.sample(100, 100, 0);
  assert.equal(typeof fresh.vx, 'number');
  assert.equal(typeof fresh.vy, 'number');
});

test('leaf agents are stable, clustered on the maple, some airborne at start', () => {
  const wind = riverWind();
  assert.equal(wind.leaves.length, 36);
  assert.equal(wind.time, 0);
  wind.leaves.forEach((leaf, i) => {
    assert.equal(leaf.id, i);
    assert.ok(leaf.homeX >= 20 && leaf.homeX <= 460 && leaf.homeY >= 85 && leaf.homeY <= 315);
    assert.ok(['held', 'air', 'water'].includes(leaf.state));
    assert.deepEqual(Object.keys(leaf), ['id', 'homeX', 'homeY', 'x', 'y', 'angle', 'alpha', 'state']);
  });
  const air = wind.leaves.filter((l) => l.state === 'air').length;
  assert.ok(air >= 2 && air <= 8, `airborne ${air}`);
  const same = wind.leaves;
  wind.step(2);
  assert.equal(wind.leaves, same);
  assert.equal(wind.leaves[0], same[0]);
});

test('open strokes push a directional current that eases in and settles after clear', () => {
  const wind = riverWind();
  const t = 2;
  const base = { ...wind.sample(480, 600, t) };

  wind.setStrokes([open([0.2, 600 / 720], [0.5, 600 / 720], [0.8, 600 / 720])]);
  assert.deepEqual({ ...wind.sample(480, 600, t) }, base, 'no pop before stepping');

  wind.step(0.4);
  const partial = wind.sample(480, 600, t);
  assert.ok(partial.vx > base.vx + 3 && partial.vx < 60, `easing ${partial.vx}`);
  assert.ok(partial.strength > 0 && partial.strength < 0.9);

  wind.step(2);
  const full = wind.sample(480, 600, t);
  assert.ok(full.vx > 65 && full.vx < 100, `along stroke ${full.vx}`);
  assert.ok(full.strength > 0.95 && full.strength <= 1);
  const bank = wind.sample(480, 600 - 80, t);
  assert.ok(bank.vx > base.vx && bank.vx < full.vx, 'soft bank falloff');
  assert.ok(bank.strength > 0 && bank.strength < full.strength);

  // Reverse and vertical directions follow the stroke.
  wind.setStrokes([open([0.8, 600 / 720], [0.5, 600 / 720], [0.2, 600 / 720])]);
  wind.step(5);
  assert.ok(wind.sample(480, 600, t).vx < -40);
  wind.setStrokes([open([0.5, 0.9], [0.5, 0.7], [0.5, 0.5])]);
  wind.step(8);
  assert.ok(wind.sample(480, 500, t).vy < -50);

  // Undo/clear settles exactly back to the calm breeze.
  wind.setStrokes([]);
  wind.step(8.3);
  assert.ok(wind.sample(480, 500, t).strength > 0, 'eases out, no pop');
  wind.step(11);
  assert.deepEqual({ ...wind.sample(480, 600, t) }, base);
});

test('a stroke through the maple sends a mild global gust to the sail', () => {
  const wind = riverWind();
  const base = { ...wind.sample(800, 480, 3) };
  wind.setStrokes([open([0.1, 0.3], [0.25, 0.28], [0.4, 0.25])]);
  wind.step(3);
  const sail = wind.sample(800, 480, 3);
  assert.equal(sail.strength, 0);
  assert.ok(sail.vx - base.vx > 8 && sail.vx - base.vx < 16, `gust ${sail.vx - base.vx}`);
});

test('closed loops orbit with their actual winding and pull leaves inward', () => {
  const t = 1;
  const cw = riverWind();
  cw.setStrokes([circle(480, 300, 100, true)]);
  cw.step(2);
  assert.ok(cw.sample(480, 200, t).vx > 40, 'clockwise top flows right');
  assert.ok(cw.sample(480, 400, t).vx < -20, 'clockwise bottom flows left');
  assert.ok(cw.sample(580, 300, t).vy > 40, 'clockwise right flows down');

  const ccw = riverWind();
  ccw.setStrokes([circle(480, 300, 100, false)]);
  ccw.step(2);
  assert.ok(ccw.sample(480, 200, t).vx < -40);
  assert.ok(ccw.sample(580, 300, t).vy < -40);

  for (const model of [cw, ccw]) {
    assert.ok(model.sample(630, 300, t).vx < 0, 'outside right pulled inward');
    assert.ok(model.sample(330, 300, t).vx > 20, 'outside left pulled inward');
    assert.equal(model.sample(900, 650, t).strength, 0);
    // No global gust from a loop.
    assert.ok(Math.abs(model.sample(900, 650, t).vx - riverWind().sample(900, 650, t).vx) < 1e-9);
  }
});

test('finger gusts detach nearby leaves beyond the calm baseline, never emptying the canopy', () => {
  const calm = riverWind();
  const gusty = riverWind();
  gusty.setStrokes([open([0.03, 0.29], [0.11, 0.3], [0.2, 0.29])]);
  calm.step(5);
  gusty.step(5);

  assert.ok(heldCount(calm) >= 28, 'mostly attached when calm');
  assert.ok(heldCount(gusty) <= heldCount(calm) - 3, `${heldCount(gusty)} vs ${heldCount(calm)}`);

  for (let i = 0; i < 36; i++) {
    const near = gusty.sample(gusty.leaves[i].homeX, gusty.leaves[i].homeY, 5).strength > 0;
    if (gusty.leaves[i].state !== calm.leaves[i].state) assert.ok(near, `leaf ${i} released away from stroke`);
    if (!near) assert.equal(gusty.leaves[i].state, calm.leaves[i].state);
  }

  for (let t = 5; t <= 60; t += 0.5) {
    gusty.step(t);
    assert.ok(heldCount(gusty) >= 16, `canopy thinned to ${heldCount(gusty)} at ${t}`);
  }
});

test('leaves land in the river, raise widening rings, drift downstream and rejoin unseen', () => {
  const wind = riverWind();
  const start = wind.leaves.map((l) => l.state);
  const id = start.indexOf('air');
  assert.ok(id >= 0);

  let tracked = null;
  let landedAt = -1;
  let lastX = -Infinity;
  let rejoined = false;
  let maxRings = 0;

  for (let i = 1; i <= 900 && !rejoined; i++) {
    const t = i * 0.1;
    const before = wind.leaves.map((l) => l.state);
    wind.step(t);
    maxRings = Math.max(maxRings, wind.rings.length);

    for (const ring of wind.rings) {
      assert.ok(ring.radius > 0 && ring.radius <= 100);
      assert.ok(ring.alpha >= 0 && ring.alpha <= 1);
    }
    for (const leaf of wind.leaves) {
      assert.ok(leaf.alpha >= 0 && leaf.alpha <= 1);
      if (leaf.state === 'water') assert.ok(leaf.y >= 525 && leaf.y <= 565, `afloat y ${leaf.y}`);
    }

    if (!tracked) {
      const idx = wind.leaves.findIndex((l, n) => l.state === 'water' && before[n] === 'air');
      if (idx >= 0) {
        tracked = wind.leaves[idx];
        landedAt = t;
        lastX = tracked.x;
        const near = [...wind.rings].filter((r) => Math.abs(r.x - tracked.x) < 30 && Math.abs(r.y - tracked.y) < 12);
        assert.ok(near.length >= 3, 'several simultaneous ripples');
        const radii = near.map((r) => r.radius);
        wind.step(t + 0.05);
        near.forEach((r, n) => assert.ok(r.radius > radii[n], 'ripples widen'));
      }
    } else if (tracked.state === 'water') {
      assert.ok(tracked.x > lastX, 'drifts right');
      lastX = tracked.x;
    } else {
      assert.equal(tracked.state, 'held');
      assert.equal(tracked.alpha, 0, 'rejoins unseen');
      assert.equal(tracked.x, tracked.homeX);
      assert.equal(tracked.y, tracked.homeY);
      assert.ok(lastX > 900, `exited right at ${lastX}`);
      rejoined = true;
    }
  }

  assert.ok(landedAt > 0 && landedAt < 12, `landed at ${landedAt}`);
  assert.ok(rejoined, 'leaf completed the cycle');
  assert.ok(maxRings >= 3);
  wind.step(wind.time + 3);
  assert.ok(tracked.alpha > 0 && tracked.state === 'held', 'fades back in on the tree');
});

test('calm falls take several seconds', () => {
  const wind = riverWind();
  const released = new Map();
  const falls = [];
  let prev = wind.leaves.map((l) => l.state);
  for (let i = 1; i <= 600; i++) {
    wind.step(i * 0.1);
    wind.leaves.forEach((leaf, n) => {
      if (prev[n] === 'held' && leaf.state === 'air') released.set(n, i * 0.1);
      if (prev[n] === 'air' && leaf.state === 'water' && released.has(n)) falls.push(i * 0.1 - released.get(n));
    });
    prev = wind.leaves.map((l) => l.state);
  }
  assert.ok(falls.length >= 3, `falls ${falls.length}`);
  for (const seconds of falls) assert.ok(seconds > 5.5 && seconds < 13, `fall ${seconds}s`);
});

test('playback is deterministic across step granularity, repeats, and rewinds', () => {
  const strokes = [open([0.05, 0.3], [0.2, 0.28], [0.4, 0.4]), circle(300, 420, 90, true)];

  const fine = riverWind();
  for (let i = 1; i <= 300; i++) fine.step(i / 60);
  fine.setStrokes(strokes);
  for (let i = 301; i <= 900; i++) fine.step(i / 60);

  const coarse = riverWind();
  coarse.step(5);
  coarse.setStrokes(strokes);
  for (let i = 151; i <= 450; i++) coarse.step(i / 30);

  assert.equal(fine.time, coarse.time);
  assert.deepEqual(snapshot(fine), snapshot(coarse));
  assert.deepEqual({ ...fine.sample(300, 330, 15) }, { ...coarse.sample(300, 330, 15) });

  const rewound = riverWind();
  rewound.step(20);
  rewound.step(3);
  const fresh = riverWind();
  fresh.step(3);
  assert.deepEqual(snapshot(rewound), snapshot(fresh));

  rewound.step(20);
  rewound.reset();
  assert.equal(rewound.time, 0);
  assert.deepEqual(snapshot(rewound), snapshot(riverWind()));
});

test('rewinding with installed strokes replays the fresh startup exactly', () => {
  const wind = riverWind();
  wind.setStrokes([open([0.03, 0.29], [0.11, 0.3], [0.2, 0.29]), circle(300, 420, 90, true)]);
  wind.step(3);
  const first = snapshot(wind);
  const firstSample = { ...wind.sample(120, 210, 3) };
  wind.step(11);
  wind.step(3);
  assert.equal(wind.time, 3);
  assert.deepEqual(snapshot(wind), first);
  assert.deepEqual({ ...wind.sample(120, 210, 3) }, firstSample);
});

test('redrawing strokes keeps forces bounded and retains unchanged ones', () => {
  const wind = riverWind();
  const keep = open([0.2, 0.8], [0.5, 0.8], [0.8, 0.8]);
  wind.setStrokes([keep]);
  wind.step(2);
  const steady = wind.sample(480, 576, 2).vx;

  for (let i = 0; i < 200; i++) {
    const y = 0.1 + (i % 20) * 0.01;
    wind.setStrokes([keep, open([0.6, y], [0.7, y], [0.6 + 0.3 * ((i % 7) + 1) / 7, y])]);
    wind.step(2 + (i + 1) / 30);
  }
  assert.ok(Math.abs(wind.sample(480, 576, 2).vx - steady) < 30, 'retained stroke keeps its current');
  assert.ok(wind.sample(480, 576, 2).strength > 0.95);

  wind.setStrokes([keep]);
  wind.step(12);
  assert.ok(Math.abs(wind.sample(480, 576, 2).vx - steady) < 1e-9, 'history fully settles');
});
