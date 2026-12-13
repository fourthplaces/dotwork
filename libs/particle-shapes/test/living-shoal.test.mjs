import { test } from 'node:test';
import assert from 'node:assert/strict';
import { section } from '../examples/living-painting/shoal/section.js';

// the file layout section() reads: header, 261 floats of sea bed, then x, y, vx, vy per particle
const N = 24, FRAMES = 5, FPS = 4, BED = 261, HEAD = 16;
const VIEW = { cx: 13, cy: 0.4, width: 15, spacing: 0.1 };
const SCALE = 3.2 / VIEW.width;

// curved paths, so interpolating across the wrong pair of frames shows
const particle = (f, i) => [
  11 + (i % 6) * 0.3 + 0.11 * f + 0.02 * f * f,
  -0.6 + Math.floor(i / 6) * 0.2 + 0.07 * Math.sin(f * 1.3 + i),
  0.4 + 0.3 * f + 0.01 * i,
  0.5 * Math.cos(f * 1.3 + i),
];

function fixture() {
  const buffer = new ArrayBuffer(HEAD + BED * 4 + FRAMES * N * 16);
  const head = new DataView(buffer);
  [12345, N, FRAMES - 1, FPS].forEach((v, i) => head.setUint32(i * 4, v, true));
  new Float32Array(buffer, HEAD, BED).fill(-2);
  const data = new Float32Array(buffer, HEAD + BED * 4);
  for (let f = 0; f < FRAMES; f++) for (let i = 0; i < N; i++) data.set(particle(f, i), (f * N + i) * 4);
  return buffer;
}

// frame() reuses its arrays, so copy the live part before asking for another
const snapshot = ({ n, places, now, path, long, keys }) => ({
  n,
  now: Object.fromEntries(Object.entries(now).map(([k, v]) => [k, v.slice(0, n)])),
  path: path.slice(0, n * places * 2),
  long: long.slice(0, n),
  keys: keys.slice(0, n),
});

const near = (actual, expected, label) =>
  assert.ok(Math.abs(actual - expected) < 1e-5, `${label}: ${actual} != ${expected}`);

function assertOnTrajectories(shot, seconds) {
  const u = Math.min(Math.max(seconds, 0), (FRAMES - 1) / FPS) * FPS;
  const a = Math.floor(u), b = Math.min(FRAMES - 1, a + 1), w = u - a;
  assert.equal(shot.n, N);
  for (let i = 0; i < N; i++) {
    const from = particle(a, i), to = particle(b, i);
    const x = from[0] + (to[0] - from[0]) * w, y = from[1] + (to[1] - from[1]) * w;
    near(shot.now.x[i], (x - VIEW.cx) * SCALE, `x of ${i} at ${seconds}s`);
    near(shot.now.y[i], (VIEW.cy - y) * SCALE, `y of ${i} at ${seconds}s`);
  }
}

test('shoal dots follow their trajectories through interpolation and scrubbing', () => {
  const wave = section(fixture(), VIEW);
  assert.equal(wave.duration, (FRAMES - 1) / FPS);
  assert.equal(wave.fps, FPS);

  const seen = new Map();
  for (const t of [0, 0.1, 0.25, 0.6, 1, 0.6, 0.1, 0.9, 0, -3, 7]) {
    const shot = snapshot(wave.frame(t, true));
    assertOnTrajectories(shot, t);
    if (seen.has(t)) assert.deepEqual(shot, seen.get(t));
    seen.set(t, shot);
  }
  assert.deepEqual(snapshot(wave.frame(NaN, true)), seen.get(0));
});

test('shoal dots mode is one unadorned mark per particle', () => {
  const wave = section(fixture(), VIEW);
  wave.frame(0.3); // a painted frame first must leave nothing behind
  const shot = snapshot(wave.frame(0.6, true));

  assert.equal(shot.n, N);
  assert.equal(new Set(shot.now.size).size, 1);
  for (let i = 0; i < N; i++) {
    assert.equal(shot.long[i], 0);
    for (let place = 0; place < 3; place++) {
      assert.equal(shot.path[(i * 3 + place) * 2], shot.now.x[i]);
      assert.equal(shot.path[(i * 3 + place) * 2 + 1], shot.now.y[i]);
    }
  }
});

test('shoal painted frames are finite and do not depend on what was asked before', () => {
  const wave = section(fixture(), VIEW);
  const first = snapshot(wave.frame(0.6));
  assert.ok(first.n > N, 'sky and sea bed are painted along with the water');
  for (const values of [...Object.values(first.now), first.path, first.long, first.keys]) {
    assert.ok(values.every(Number.isFinite));
  }

  wave.frame(1);
  wave.frame(0.1, true);
  assert.deepEqual(snapshot(wave.frame(0.6)), first);
  assert.deepEqual(snapshot(section(fixture(), VIEW).frame(0.6)), first);
});

test('shoal leaves the simulation file untouched', () => {
  const buffer = fixture();
  const original = new Uint8Array(buffer.slice(0));
  const wave = section(buffer, VIEW);
  for (const t of [0.6, 0, 1, 0.35]) {
    wave.frame(t);
    wave.frame(t, true);
  }
  assert.deepEqual(new Uint8Array(buffer), original);
});
