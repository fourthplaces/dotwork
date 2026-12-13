// makeVibration keeps what follows from each row's key; a kept value must never outlast its key.
//   node --test libs/particle-shapes/test/motion-vibration.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { makeVibration } from '../src/motion/vibration.js';

const PLACES = 3, PERIOD = 12;

// A frame of `capacity` rows, the first n in use, its marks told apart by where they lie.
function frameOf(keys, n = keys.length, capacity = keys.length) {
  const now = { x: new Float32Array(capacity), y: new Float32Array(capacity) };
  const path = new Float32Array(capacity * PLACES * 2);
  const own = new Float32Array(capacity);
  own.set(keys);
  for (let i = 0; i < capacity; i++) {
    now.x[i] = i * 0.01;
    now.y[i] = -i * 0.02;
    for (let p = 0; p < PLACES * 2; p++) path[i * PLACES * 2 + p] = i * 0.03 + p * 0.001;
  }
  return { n, now, places: PLACES, path, keys: own };
}

// What is in use of a vibrated frame, copied out of the arrays the next call reuses.
const used = ({ n, now, path }) => ({
  x: now.x.slice(0, n),
  y: now.y.slice(0, n),
  path: path.slice(0, n * PLACES * 2),
});

// A vibration that has kept nothing yet says what the answer is.
const fresh = (frame, seconds, strength) => used(makeVibration({ period: PERIOD })(frame, seconds, strength));

test('rows whose keys change or change places move by their new keys', () => {
  const vibrate = makeVibration({ period: PERIOD });
  const frames = [
    frameOf([0.1, 0.2, 0.3, 0.4]),
    frameOf([0.4, 0.3, 0.2, 0.1]), // reordered
    frameOf([0.4, 0.9, 0.2, 0]), // some changed, one to zero
    frameOf([0.1, 0.2, 0.3, 0.4]), // and back
  ];
  frames.forEach((frame, i) => {
    const seconds = 1.7 + i * 0.4;
    assert.deepEqual(used(vibrate(frame, seconds, 1.3)), fresh(frame, seconds, 1.3));
  });
});

test('the number of rows may fall, rise again and outgrow the buffers', () => {
  const vibrate = makeVibration({ period: PERIOD });
  const frames = [
    frameOf([0.1, 0.2, 0.3], 3, 5),
    frameOf([0.5], 1, 5),
    frameOf([0.5, 0.6, 0.3, 0, 0.8], 5, 5),
    frameOf([0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1, 0]),
    frameOf([0, 0, 0], 3, 3),
  ];
  for (const frame of frames) assert.deepEqual(used(vibrate(frame, 3.25)), fresh(frame, 3.25));
});

test('a time asked again gives the same frame, whatever was asked between', () => {
  const vibrate = makeVibration({ period: PERIOD });
  const frame = frameOf([0.15, 0.55, 0.95]);
  const first = used(vibrate(frame, 2.5));
  vibrate(frameOf([0.9, 0.8, 0.7]), 7, 2);
  vibrate(frame, 9.125, 0.4);
  assert.deepEqual(used(vibrate(frame, 2.5)), first);
  assert.deepEqual(used(vibrate(frame, 2.5 + PERIOD)), first);
});
