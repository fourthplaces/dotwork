import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createDabDrift, gestureField } from '../src/index.js';

const PLACES = [1, 2, 3, 4, 5, 8];
const plainKey = i => Math.abs((Math.sin(i * 12.9898) * 43758.5453) % 1);

// n bent strokes of K places, with room after them that no motion may touch
function makeFrame(K, n = 9, spare = 0) {
  const path = new Float32Array(n * K * 2 + spare).fill(7);
  for (let j = 0; j < n; j++) {
    for (let p = 0; p < K; p++) {
      path[(j * K + p) * 2] = -0.4 + j * 0.09 + p * 0.01;
      path[(j * K + p) * 2 + 1] = 0.02 * (j % 3) + p * p * 0.002;
    }
  }
  return {
    n, places: K, path,
    now: { size: new Float32Array(n).fill(1.5), here: new Float32Array(n), seen: new Float32Array(n).fill(1) },
  };
}

// the frame's rows in another order, on new buffers, after `lead` other rows
function reorder(frame, order) {
  const span = frame.places * 2, n = order.length;
  const path = new Float32Array(n * span), keys = new Float32Array(n);
  order.forEach((from, to) => {
    path.set(frame.path.subarray(from * span, (from + 1) * span), to * span);
    keys[to] = frame.keys[from];
  });
  return { ...frame, n, path, keys, now: { size: new Float32Array(n).fill(1.5), here: new Float32Array(n) } };
}

const rowOf = (frame, j) => Array.from(frame.path.subarray(j * frame.places * 2, (j + 1) * frame.places * 2));

// every place of a row has moved by the same amount; returns that amount
function shiftOf(out, source, j) {
  const a = rowOf(out, j), b = rowOf(source, j);
  const dx = a[0] - b[0], dy = a[1] - b[1];
  for (let p = 0; p < a.length; p += 2) {
    assert.ok(Math.abs(a[p] - b[p] - dx) < 1e-6 && Math.abs(a[p + 1] - b[p + 1] - dy) < 1e-6, `row ${j} is torn`);
  }
  return [dx, dy];
}

const close = (a, b, within = 1e-6) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) <= within, `${v} != ${b[i]}`));

test('drift moves each row rigidly whatever its places, without writing the input', () => {
  for (const K of PLACES) {
    const frame = makeFrame(K);
    const source = frame.path.slice();
    const out = createDabDrift()(frame, 3);
    assert.deepEqual(frame.path, source);
    assert.equal(out.path.length, frame.n * K * 2);
    let moved = 0;
    for (let j = 0; j < frame.n; j++) moved += Math.hypot(...shiftOf(out, frame, j));
    assert.ok(moved > 1e-4, `places ${K} did not move`);
  }
});

test('drift does not let one row depend on another', () => {
  for (const K of PLACES) {
    const frame = makeFrame(K);
    const changed = { ...frame, path: frame.path.slice() };
    for (let k = 3 * K * 2; k < 4 * K * 2; k++) changed.path[k] += 0.3;
    const a = createDabDrift()(frame, 5), b = createDabDrift()(changed, 5);
    for (let j = 0; j < frame.n; j++) if (j !== 3) assert.deepEqual(rowOf(a, j), rowOf(b, j));
  }
});

test('drift reuses its buffers and follows a change of places', () => {
  const drift = createDabDrift();
  const three = makeFrame(3), five = makeFrame(5);
  five.now.here = three.now.here;
  const first = drift(three, 1);
  assert.equal(drift(three, 2).path, first.path);
  const out = drift(five, 2);
  assert.equal(out.path.length, five.n * 10);
  for (let j = 0; j < five.n; j++) shiftOf(out, five, j);
});

test('drift copies thread marks untouched at any places', () => {
  for (const K of PLACES) {
    const frame = { ...makeFrame(K), threadMask: new Uint8Array(9) };
    frame.threadMask[2] = 1;
    const out = createDabDrift()(frame, 4);
    assert.deepEqual(rowOf(out, 2), rowOf(frame, 2));
    assert.notDeepEqual(rowOf(out, 3), rowOf(frame, 3));
  }
});

test('stable keys keep a mark\'s motion through reordering and row offsets', () => {
  for (const K of PLACES) {
    const frame = { ...makeFrame(K), keys: Float32Array.from({ length: 9 }, (_, i) => plainKey(i + 20)) };
    const order = [8, 1, 0, 6, 3, 5, 4, 7, 2, 0];
    const moved = reorder(frame, order);
    const drift = createDabDrift({ stableKeys: true });
    for (const t of [0, 2.5, 11]) {
      const a = drift(frame, t), b = drift(moved, t);
      order.forEach((from, to) => close(shiftOf(b, moved, to), shiftOf(a, frame, from)));
    }
  }
});

test('stable keys are read again when a reused buffer changes', () => {
  const frame = { ...makeFrame(5), keys: Float32Array.from({ length: 9 }, (_, i) => plainKey(i)) };
  const drift = createDabDrift({ stableKeys: true });
  drift(frame, 3);
  frame.keys.reverse();
  const reused = drift(frame, 3).path.slice();
  assert.deepEqual(reused, createDabDrift({ stableKeys: true })(frame, 3).path);
});

test('stable keys without frame.keys match the plain keys supplied', () => {
  const frame = makeFrame(3);
  const keyed = { ...frame, keys: Float32Array.from({ length: 9 }, (_, i) => plainKey(i)) };
  const drift = createDabDrift({ stableKeys: true });
  const supplied = drift(keyed, 7).path.slice();
  assert.deepEqual(drift(frame, 7).path, supplied);
  assert.deepEqual(drift(keyed, 7).path, supplied);
});

test('drift is continuous, loops, and is absent at zero strength', () => {
  for (const K of PLACES) {
    const frame = makeFrame(K);
    const drift = createDabDrift({ period: 12, stableKeys: true });
    assert.equal(drift(frame, 3, 0), frame);
    const at = t => drift(frame, t).path.slice();
    close(at(3), at(3.0005), 1e-5);
    close(at(0), at(12), 1e-6);
    close(at(-0.0005), at(0), 1e-5);
  }
});

const STROKE = [{ points: [[0.1, 0.5], [0.5, 0.45], [0.9, 0.5]] }];
const marks = Array.from({ length: 9 }, () => ({}));
const field = () => gestureField(marks, 1.2, 0.9, STROKE);

test('gestures carry each row as a whole and nothing past the rows', () => {
  for (const K of PLACES) {
    const frame = makeFrame(K, 9, 6);
    const source = { ...frame, path: frame.path.slice() };
    field()(frame, 0.7);
    let moved = 0;
    for (let j = 0; j < frame.n; j++) {
      const a = rowOf(frame, j), b = rowOf(source, j);
      // rigid: every pair of places keeps its distance
      for (let p = 2; p < a.length; p += 2) {
        const was = Math.hypot(b[p] - b[0], b[p + 1] - b[1]);
        assert.ok(Math.abs(Math.hypot(a[p] - a[0], a[p + 1] - a[1]) - was) < 1e-5, `places ${K}: row ${j} is torn`);
      }
      moved += Math.hypot(a[0] - b[0], a[1] - b[1]);
    }
    assert.ok(moved > 1e-3, `places ${K} did not move`);
    assert.deepEqual(frame.path.subarray(9 * K * 2), source.path.subarray(9 * K * 2));
  }
});

test('gestures sample a row at the anchor it names, the head included', () => {
  for (const K of [2, 3, 4, 5, 8]) {
    for (const anchor of [undefined, 0, K - 1]) {
      const at = anchor ?? (K - 1) >> 1;
      const frame = { ...makeFrame(K), gestureAnchor: anchor };
      const alone = makeFrame(1);
      for (let j = 0; j < 9; j++) alone.path.set(rowOf(frame, j).slice(at * 2, at * 2 + 2), j * 2);
      field()(frame, 0.7);
      field()(alone, 0.7);
      for (let j = 0; j < 9; j++) close(rowOf(frame, j).slice(at * 2, at * 2 + 2), rowOf(alone, j));
    }
  }
});

test('gestures are deterministic and continuous in time', () => {
  for (const K of PLACES) {
    const at = t => field()(makeFrame(K), t).path;
    assert.deepEqual(at(0.7), at(0.7));
    close(at(0.7), at(0.7001), 1e-3);
  }
});
