import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createDabDrift } from '../src/index.js';

function makeFrame(n = 12) {
  const path = new Float32Array(n * 6);
  for (let j = 0; j < n; j++) {
    const x = -0.5 + j * 0.08, y = 0.1 * (j % 3);
    path.set([x, y, x + 0.02, y + 0.01, x + 0.04, y + 0.02], j * 6);
  }
  return { n, path, now: { size: new Float32Array(n).fill(1.5), here: new Float32Array(n) } };
}

const offsets = (out, source) => Array.from(out.path, (v, i) => v - source.path[i]);
const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-6, `${a} is not near ${b}`);

test('moves each path as a whole and leaves the source unwritten', () => {
  const frame = { ...makeFrame(), z: new Float32Array(12) };
  const source = frame.path.slice();
  const out = createDabDrift()(frame, 3);

  assert.deepEqual(frame.path, source);
  assert.notEqual(out, frame);
  assert.notEqual(out.path, frame.path);
  assert.equal(out.now, frame.now);
  assert.equal(out.z, frame.z);

  const moved = offsets(out, frame);
  for (let o = 0; o < moved.length; o += 6) {
    for (const p of [2, 4]) {
      near(moved[o + p], moved[o]);
      near(moved[o + p + 1], moved[o + 1]);
    }
  }
  assert.ok(moved.some((d) => Math.abs(d) > 1e-5));
  assert.ok(moved.every((d) => Math.abs(d) < 0.01));
});

test('copies thread marks untouched', () => {
  const frame = { ...makeFrame(), threadMask: new Uint8Array(12) };
  frame.threadMask[2] = 1;
  const out = createDabDrift()(frame, 3);

  assert.deepEqual(out.path.slice(12, 18), frame.path.slice(12, 18));
  assert.notDeepEqual(out.path, frame.path);
});

test('seeks to the same picture and repeats every period, before zero too', () => {
  const frame = makeFrame();
  const drift = createDabDrift({ period: 8 });
  const first = drift(frame, 3.25).path.slice();

  assert.notDeepEqual(drift(frame, 5).path, first);
  for (const seconds of [3.25, 11.25, -4.75]) {
    assert.deepEqual(drift(frame, seconds).path, first);
  }
  assert.deepEqual(createDabDrift({ period: 8 })(frame, 3.25).path, first);
});

test('gain scales the offsets', () => {
  const frame = makeFrame();
  const one = offsets(createDabDrift({ gain: 1 })(frame, 3), frame);
  const two = offsets(createDabDrift({ gain: 2 })(frame, 3), frame);

  two.forEach((d, i) => near(d, 2 * one[i]));
  assert.deepEqual(createDabDrift({ gain: 0 })(frame, 3).path, frame.path);
});

test('strength zero returns the source frame and strength above one is capped', () => {
  const frame = makeFrame();
  const drift = createDabDrift();

  assert.equal(drift(frame, 3, 0), frame);
  assert.equal(drift(frame, 3, -1), frame);
  const full = drift(frame, 3, 1).path.slice();
  assert.deepEqual(drift(frame, 3, 5).path, full);
});

test('keeps separate frames and separate instances apart', () => {
  const a = makeFrame(), b = makeFrame();
  const drift = createDabDrift();
  const outA = drift(a, 3);
  const kept = outA.path.slice();
  const outB = drift(b, 7);
  const outOther = createDabDrift()(a, 7);

  assert.notEqual(outB.path, outA.path);
  assert.notEqual(outOther.path, outA.path);
  assert.deepEqual(outA.path, kept);
});

test('reuses the output while the here array and mark count stay the same', () => {
  const frame = { ...makeFrame(), extra: true };
  const drift = createDabDrift();
  const out = drift(frame, 3);
  const path = out.path;

  const { extra, ...rest } = frame;
  const next = { ...rest, now: { ...frame.now } };
  const again = drift(next, 4);
  assert.equal(again, out);
  assert.equal(again.path, path);
  assert.equal(again.now, next.now);
  assert.equal('extra' in again, false);

  const fewer = { ...next, n: 6 };
  const resized = drift(fewer, 4);
  assert.notEqual(resized.path, path);
  assert.equal(resized.path.length, 36);
});

test('keys the cache by frame.now when there is no here array', () => {
  const frame = makeFrame();
  delete frame.now.here;
  const drift = createDabDrift();
  const out = drift(frame, 3);

  assert.equal(drift(frame, 4), out);
  assert.notEqual(drift({ ...frame, now: { ...frame.now } }, 4), out);
});

test('the seed picks a repeatable variation', () => {
  const frame = makeFrame();
  const first = createDabDrift({ seed: 7 })(frame, 3).path.slice();

  assert.deepEqual(createDabDrift({ seed: 7 })(frame, 3).path, first);
  assert.notDeepEqual(createDabDrift({ seed: 8 })(frame, 3).path, first);
});
