// Stroke trails, on made-up motion.
//   node --test libs/particle-shapes/test/motion-trails.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createStrokeTrails } from '../src/index.js';

const REACH = 0.4,
  GAP = 0.15,
  TURN = 3; // radians a second

const on = time => [Math.cos(TURN * time), Math.sin(TURN * time)];
// a stroke of no length at the head, on a circle
const stroke = (time, places = 5) => Float64Array.from({ length: places * 2 }, (_, k) => on(time)[k % 2]);

function play(trails, rate, until, places = 5) {
  let path, taken;
  for (let f = 0; f <= Math.round(until * rate); f++) {
    trails.begin(f / rate, REACH, GAP);
    path = stroke(f / rate, places);
    taken = trails.follow(0, path, 0, places, 1);
  }
  return { path, taken };
}

function assertAlong(path, time, places, within) {
  for (let p = 0; p < places; p++) {
    const age = 1 - p / (places - 1),
      [x, y] = on(time - age * age * REACH),
      off = Math.hypot(path[p * 2] - x, path[p * 2 + 1] - y);
    assert.ok(off < within, `place ${p} is ${off} off the way`);
  }
}

test('a curved way is followed by every place, at any frame rate', () => {
  for (const [rate, within] of [
    [30, 0.01],
    [60, 0.006],
    [240, 0.004]
  ])
    for (const places of [3, 5]) {
      const { path, taken } = play(createStrokeTrails(1), rate, 1, places);
      assert.equal(taken, 1);
      assertAlong(path, 1, places, within);
    }
});

test('a trail is taken only as far as the history reaches', () => {
  const trails = createStrokeTrails(1);
  assert.equal(play(trails, 100, 0).taken, 0);
  trails.forget();
  assert.ok(Math.abs(play(trails, 100, REACH / 2).taken - 0.5) < 1e-9);
});

test('a paused moment samples the same, however often', () => {
  const trails = createStrokeTrails(1),
    held = play(trails, 60, 1).path;
  for (let k = 0; k < 50; k++) {
    trails.begin(1, REACH, GAP);
    const path = stroke(1);
    trails.follow(0, path, 0, 5, 1);
    assert.deepEqual(path, held);
  }
});

test('a seek either way, or forgetting, starts the history over', () => {
  for (const to of [0.5, 2, null]) {
    const trails = createStrokeTrails(1);
    play(trails, 60, 1);
    if (to === null) trails.forget();
    const time = to ?? 1;
    trails.begin(time, REACH, GAP);
    const path = stroke(time);
    assert.equal(trails.follow(0, path, 0, 5, 1), 0);
    assert.deepEqual(path, stroke(time));
  }
});

test('a row writes only its own places, never its head, and never another row’s history', () => {
  const trails = createStrokeTrails(2),
    path = new Float64Array(24);
  for (let f = 0; f <= 60; f++) {
    const time = f / 60;
    path.fill(99);
    path.set([0, 0, 0, 0, 0, 0, 0, 0, time, 0], 2);
    path.set([0, 0, 0, 0, 0, 0, 0, 0, 0, -time], 12);
    trails.begin(time, REACH, GAP);
    trails.follow(0, path, 2, 5, 1);
    trails.follow(1, path, 12, 5, 1);
  }
  assert.deepEqual([path[0], path[1], path[22], path[23]], [99, 99, 99, 99]);
  assert.deepEqual([path[10], path[11], path[20], path[21]], [1, 0, 0, -1]);
  for (let p = 0; p < 4; p++) {
    assert.equal(path[2 + p * 2 + 1], 0);
    assert.equal(path[12 + p * 2], 0);
    assert.ok(path[2 + p * 2] > 0.5 && path[12 + p * 2 + 1] < -0.5);
  }
});

// row 0 wraps from the right of the page to the left at WRAP; row 1 goes steadily on
const WRAP = 0.8;
const pageHeads = time => [time < WRAP ? 1 + time / 4 : -1 + (time - WRAP) / 4, time / 4];
const pageStrokes = time => {
  const [a, b] = pageHeads(time);
  return Float64Array.from([a, 0, a, 0, a, 0, b, 1, b, 1, b, 1]);
};

test('a row that wraps across the page trails nothing across it, and leaves the other row be', () => {
  // (at these rates the wrap falls both on a new moment and on one written over)
  for (const rate of [30, 60, 240]) {
    const trails = createStrokeTrails(2, { maxStep: 0.5 }),
      unlimited = createStrokeTrails(2);
    for (let f = 0; f <= rate; f++) {
      const time = f / rate,
        path = pageStrokes(time),
        plain = pageStrokes(time);
      for (const [t, to] of [
        [trails, path],
        [unlimited, plain]
      ]) {
        t.begin(time, REACH, GAP);
        t.follow(0, to, 0, 3, 1);
        t.follow(1, to, 6, 3, 1);
      }
      assert.deepEqual(path.slice(6), plain.slice(6));
      const head = pageHeads(time)[0];
      assert.equal(path[4], head);
      if (time >= WRAP)
        for (const x of [path[0], path[2]])
          assert.ok(x >= -1 - 1e-6 && x <= head + 1e-6, `${x} is across the page at ${time}`);
    }
  }
});

test('with no maxStep, a jump of any size is followed', () => {
  const trails = createStrokeTrails(1);
  let path;
  for (let f = 0; f <= 54; f++) {
    trails.begin(f / 60, REACH, GAP);
    path = pageStrokes(f / 60).slice(0, 6);
    trails.follow(0, path, 0, 3, 1);
  }
  assert.ok(path[0] > 1);
});

test('maxStep is measured from the sample before, and a warm pause keeps the trail', () => {
  // (each step is under maxStep; the way between kept moments is well over it)
  const trails = createStrokeTrails(1, { maxStep: 0.02 }),
    held = play(trails, 240, 1).path;
  assert.deepEqual(held, play(createStrokeTrails(1), 240, 1).path);
  for (let k = 0; k < 50; k++) {
    trails.begin(1, REACH, GAP);
    const path = stroke(1);
    assert.equal(trails.follow(0, path, 0, 5, 1), 1);
    assert.deepEqual(path, held);
  }
});

test('no weight keeps the head and writes nothing', () => {
  const trails = createStrokeTrails(1);
  for (let f = 0; f <= 60; f++) {
    trails.begin(f / 60, REACH, GAP);
    const path = stroke(f / 60);
    assert.equal(trails.follow(0, path, 0, 5, 0), 0);
    assert.deepEqual(path, stroke(f / 60));
  }
  trails.begin(1, REACH, GAP);
  const path = stroke(1);
  trails.follow(0, path, 0, 5, 1);
  assertAlong(path, 1, 5, 0.006);
});
