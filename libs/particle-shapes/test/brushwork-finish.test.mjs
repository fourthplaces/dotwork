// Stroke finishing, the lamp and the Brushwork filters.
//   node --test libs/particle-shapes/test/brushwork-finish.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createStrokeFinish, lightAt } from '../src/motion/finish.js';
import {
  DEFAULT_FILTER, FILTERS, FILTER_GROUPS, FILTER_KEYS, LOOKS, PAINT_STUDIES, STUDY_SCENE,
  mixStrokeLook, onStrokeGround,
} from '../src/filters.js';
import { STYLES, styleOf } from '../src/styles.js';

function makeFrame(n, places) {
  const path = new Float32Array(n * places * 2);
  for (let i = 0; i < n; i++)
    for (let p = 0; p < places; p++) {
      path[(i * places + p) * 2] = -0.5 + i * 0.11 + p * 0.013;
      path[(i * places + p) * 2 + 1] = 0.2 - i * 0.07 + p * p * 0.004;
    }
  const filled = (f) => Float32Array.from({ length: n }, (_, i) => f(i));
  return {
    n, places, path,
    long: filled((i) => 0.03 + i * 0.01),
    keys: filled((i) => (i + 1) / (n + 2)),
    now: {
      here: filled(() => 1), seen: filled(() => 1), size: filled((i) => 1 + i * 0.25),
      z: filled((i) => i), r: filled(() => 10), g: filled(() => 20), b: filled(() => 30),
    },
  };
}
const snapshot = (frame) => structuredClone(frame);
const taken = (out) => ({
  path: Array.from(out.path.subarray(0, out.n * out.places * 2)),
  long: Array.from(out.long.subarray(0, out.n)),
  size: Array.from(out.now.size.subarray(0, out.n)),
});
const near = (a, b, slack = 1e-6) => assert.ok(Math.abs(a - b) <= slack, `${a} is not ${b}`);

for (const places of [3, 5]) {
  test(`${places} points: length is measured from the last point, size is scaled, the source is not written`, () => {
    const source = makeFrame(4, places), before = snapshot(source);
    const out = createStrokeFinish()(source, 2, { life: 0, length: 2, size: 3 });
    assert.equal(out.n, 4);
    assert.equal(out.places, places);
    assert.equal(out.keys, source.keys);
    assert.equal(out.now.z, source.now.z);
    for (let i = 0; i < 4; i++) {
      const base = i * places * 2, head = base + (places - 1) * 2;
      for (let k = 0; k < places * 2; k++) {
        const end = source.path[head + (k & 1)];
        near(out.path[base + k], end + (source.path[base + k] - end) * 2);
      }
      near(out.long[i], source.long[i] * 2);
      near(out.now.size[i], source.now.size[i] * 3);
    }
    assert.deepEqual(source, before);
  });

  test(`${places} points: drift moves each stroke whole, and answers only from the time asked`, () => {
    const source = makeFrame(6, places), before = snapshot(source), finish = createStrokeFinish();
    const first = taken(finish(source, 3.25));
    let moved = 0;
    for (let i = 0; i < 6; i++) {
      const base = i * places * 2;
      const dx = first.path[base] - source.path[base], dy = first.path[base + 1] - source.path[base + 1];
      moved += Math.abs(dx) + Math.abs(dy);
      for (let p = 1; p < places; p++) {
        near(first.path[base + p * 2] - source.path[base + p * 2], dx);
        near(first.path[base + p * 2 + 1] - source.path[base + p * 2 + 1], dy);
      }
    }
    assert.ok(moved > 0);
    assert.notDeepEqual(taken(finish(source, 11)).path, first.path);
    finish(source, 3.25, { life: 0, length: 0.5, size: 2 });
    assert.deepEqual(taken(finish(source, 3.25)), first);
    assert.deepEqual(taken(createStrokeFinish()(source, 3.25)), first);
    assert.deepEqual(source, before);
  });
}

test('buffers are reused, and a smaller frame after a larger one is right for its rows', () => {
  const finish = createStrokeFinish(), large = makeFrame(8, 5), small = makeFrame(3, 3);
  const a = finish(large, 1), b = finish(large, 2);
  assert.equal(a.path, b.path);
  assert.equal(a.long, b.long);
  assert.equal(a.now.size, b.now.size);
  const c = finish(small, 1);
  assert.equal(c.n, 3);
  assert.equal(c.places, 3);
  assert.deepEqual(taken(c), taken(createStrokeFinish()(small, 1)));
});

test('length and size 1 give the same numbers, in buffers of its own, from longer or plain arrays', () => {
  const whole = makeFrame(5, 3), longer = { ...whole, n: 3 }, exact = makeFrame(3, 3);
  const plain = {
    ...longer,
    path: Array.from(whole.path), long: Array.from(whole.long),
    now: { ...whole.now, size: Array.from(whole.now.size) },
  };
  for (const source of [exact, longer, plain]) {
    const before = snapshot(source);
    for (const [length, size] of [[1, 1], [1, 2], [2, 1]]) {
      const out = createStrokeFinish()(source, 2, { life: 0, length, size });
      assert.notEqual(out.path, source.path);
      assert.notEqual(out.long, source.long);
      assert.notEqual(out.now.size, source.now.size);
      if (length === 1) {
        assert.deepEqual(taken(out).path, Array.from(exact.path));
        assert.deepEqual(taken(out).long, Array.from(exact.long));
      }
      if (size === 1) assert.deepEqual(taken(out).size, Array.from(exact.now.size));
      out.path.fill(9);
      out.long.fill(9);
      out.now.size.fill(9);
      assert.deepEqual(source, before);
    }
  }
});

test('a mark keeps its motion by its key when rows are reordered', () => {
  const source = makeFrame(2, 3), swapped = snapshot(source);
  for (let k = 0; k < 6; k++) {
    swapped.path[k] = source.path[6 + k];
    swapped.path[6 + k] = source.path[k];
  }
  for (const name of ['long', 'keys']) swapped[name].reverse();
  swapped.now.size.reverse();
  const finish = createStrokeFinish();
  const a = taken(finish(source, 5)), b = taken(finish(swapped, 5));
  assert.deepEqual(b.path, [...a.path.slice(6), ...a.path.slice(0, 6)]);
});

test('seed and gain change the drift; no gain leaves the marks still', () => {
  const source = makeFrame(4, 3);
  const usual = taken(createStrokeFinish()(source, 4)).path;
  assert.notDeepEqual(taken(createStrokeFinish({ seed: 18 })(source, 4)).path, usual);
  assert.deepEqual(taken(createStrokeFinish({ gain: 0 })(source, 4)).path, Array.from(source.path));
});

test('lamp: unit direction, bounded attenuation, safe at and far from the lamp', () => {
  const out = [0, 0, 0];
  near(lightAt([650, 0, 0], 0, 0, 0, out), 1, 1e-12);
  assert.deepEqual(out, [1, 0, 0]);
  near(lightAt([-315, -260, 540], 100, 50, -20, out), 0.82 + 0.24 / (1 + (415 ** 2 + 310 ** 2 + 560 ** 2) / (650 * 650 * 3)), 1e-12);
  near(Math.hypot(...out), 1, 1e-12);
  assert.equal(lightAt([1, 2, 3], 1, 2, 3, out), 1.06);
  assert.deepEqual(out, [0, 0, 1]);
  assert.equal(lightAt([1e200, 0, 0], 0, 0, 0, out), 0.82);
  assert.deepEqual(out, [0, 0, 1]);
});

test('every style and study is a filter, once, in one group, under its old key', () => {
  assert.equal(DEFAULT_FILTER, 'maple');
  assert.equal(FILTERS.maple.label, 'Maple brush');
  assert.equal(FILTERS.maple.wear, LOOKS.paint.wear);
  assert.deepEqual(FILTER_GROUPS.flatMap((g) => g.keys), FILTER_KEYS);
  assert.equal(new Set(FILTER_KEYS).size, FILTER_KEYS.length);
  assert.deepEqual(
    [...FILTER_KEYS].sort(),
    ['maple', ...Object.keys(PAINT_STUDIES).map((n) => 'study:' + n), ...Object.keys(STYLES)].sort()
  );
  assert.deepEqual(STUDY_SCENE, { flecks: true, trailScale: 3.6 });
});

test('every filter is a style, and on any ground keeps no history and leaves its source alone', () => {
  for (const key of FILTER_KEYS) {
    const { wear } = FILTERS[key], before = structuredClone(wear);
    styleOf(wear, key);
    for (const ground of [[7, 12, 20], [242, 236, 224]]) {
      const look = onStrokeGround(wear, ground);
      styleOf(look, key);
      assert.notEqual(look, wear);
      assert.deepEqual(look.ground, ground);
      for (const word of ['accumulate', 'trail', 'twinkle', 'framed']) assert.equal(look[word], 0, key + ' ' + word);
      assert.deepEqual(onStrokeGround(wear, ground), look);
    }
    assert.deepEqual(wear, before, key);
  }
});

test('on a ground, blend, glow and tone colours are made readable', () => {
  const dark = [10, 10, 10], pale = [240, 240, 240];
  const ink = { mark: 'brush', blend: 'ink' };
  const luminous = { mark: 'stroke', blend: 'light', wideBy: 0.4, glow: 0.8 };
  assert.equal(onStrokeGround(ink, dark).blend, 'paint');
  assert.equal(onStrokeGround(ink, pale).blend, 'ink');
  const lit = onStrokeGround(luminous, pale);
  assert.deepEqual([lit.blend, lit.wideBy, lit.strength, lit.glow], ['paint', 0.7, 1, 0]);
  assert.equal(onStrokeGround(luminous, dark).glow, luminous.glow);
  assert.deepEqual(onStrokeGround({ tone: 1, low: [0, 0, 0] }, dark).low, [110, 110, 110]);
  assert.deepEqual(onStrokeGround({ tone: 1, high: [255, 255, 255] }, pale).high, [130, 130, 130]);
});

test('one look moves into another without writing either', () => {
  const from = { mark: 'soft', ground: [0, 0, 0], wideBy: 1, longest: 0 };
  const to = { mark: 'brush', ground: [100, 201, 50], wideBy: 3, longest: 20 };
  const kept = structuredClone([from, to]);
  const early = mixStrokeLook(from, to, 0.25), half = mixStrokeLook(from, to, 0.5);
  assert.deepEqual([early.mark, early.wideBy, early.longest, early.ground], ['soft', 1.5, 50, [25, 50, 13]]);
  assert.deepEqual([half.mark, half.wideBy, half.longest, half.bristles], ['brush', 2, 40, 6]);
  assert.equal(mixStrokeLook(from, to, 1), to);
  assert.equal(mixStrokeLook(null, to, 0.2), to);
  assert.deepEqual(mixStrokeLook(from, to, 0.25), early);
  assert.deepEqual([from, to], kept);
});
