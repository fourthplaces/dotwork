// THE PUBLIC COMPARISON FIXTURES (examples/rust-comparison).
//   node --test libs/particle-shapes/test/brushwork-comparison.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

import { bookFor } from '../examples/rust-comparison/adapter.js';
import { EXPORT_INSTANCE_LIMIT, instanceLimit } from '../examples/rust-comparison/budget.js';
import { DEFAULTS, build, catalog, hillside, lookOf } from '../examples/rust-comparison/fixtures.js';
import { createStrokeFinish, styleOf } from '../src/index.js';
import { checkStrokeFrame } from '../src/motion/frames.js';

const [tide] = catalog;
const scene = build(tide);
const FIELDS = ['seen', 'here', 'size', 'z', 'r', 'g', 'b'];

const copy = frame => [
  frame.path.slice(),
  frame.long.slice(),
  frame.keys.slice(),
  ...FIELDS.map(name => frame.now[name].slice())
];

// (by hand: a deep comparison of arrays this long is slow to report)
const farthest = (a, b) => {
  let most = 0;
  a.forEach((values, k) => {
    assert.equal(values.length, b[k].length);
    for (let i = 0; i < values.length; i++) most = Math.max(most, Math.abs(values[i] - b[k][i]));
  });
  return most;
};

test('the budget is every stroke, or no more than the export cap', () => {
  const cap = EXPORT_INSTANCE_LIMIT;
  for (const count of [0, 1, cap - 1, cap, cap + 1, 81920]) {
    assert.equal(instanceLimit(count, false), count);
    assert.equal(instanceLimit(count, true), Math.min(count, cap));
  }
  for (const bad of [-1, 1.5, NaN, Infinity, '7', undefined])
    assert.throws(() => instanceLimit(bad, true), RangeError);
});

test('the export cap is the one the compiler says', async () => {
  const rust = await readFile(
    new URL('../../rust/dotwork-compiler/src/shader/portable_gpu.rs', import.meta.url),
    'utf8'
  );
  const said = rust.match(/pub const BRUSHWORK_MAX_INSTANCES: usize = ([\d_]+);/);
  assert.ok(said, 'BRUSHWORK_MAX_INSTANCES is not where it was');
  assert.equal(EXPORT_INSTANCE_LIMIT, Number(said[1].replaceAll('_', '')));
});

test('Tide is a valid 3-place frame of more strokes than an export holds, with its own keys', () => {
  assert.equal(tide.id, 'tide');
  assert.equal(tide.title, 'Tide');
  assert.equal(tide.kind, 'living');
  assert.throws(() => build({ id: 'no such work' }));

  const frame = scene.frame(0, DEFAULTS);
  checkStrokeFrame(frame, 'Tide');
  assert.equal(frame.places, 3);
  assert.ok(frame.n > EXPORT_INSTANCE_LIMIT && frame.n < 90_000, 'strokes: ' + frame.n);
  assert.equal(new Set(frame.keys).size, frame.n);
  assert.ok(frame.keys.every(key => key >= 0 && key < 1));
  for (const values of copy(frame)) assert.ok(values.every(Number.isFinite));
  assert.ok(frame.now.here.every(v => v >= 0 && v <= 1));
  assert.equal(scene.ground.length, 3);
  assert.ok(scene.ground.every(v => Number.isInteger(v) && v >= 0 && v <= 255));
});

test('a moment is the same however it is come to, in buffers that are reused', () => {
  const first = scene.frame(7.25, DEFAULTS);
  const { path, long, keys, now } = first;
  const kept = copy(first);
  scene.frame(31, DEFAULTS);
  const again = scene.frame(7.25, DEFAULTS);
  assert.equal(again, first);
  assert.equal(again.path, path);
  assert.equal(again.long, long);
  assert.equal(again.keys, keys);
  assert.equal(again.now, now);
  assert.equal(farthest(copy(again), kept), 0);
  // a scene made again, asked only for this moment
  assert.equal(farthest(copy(build(tide).frame(7.25, DEFAULTS)), kept), 0);
});

test('Tide loops in 36 seconds, with no jump on the page at the seam', () => {
  const start = copy(scene.frame(0, DEFAULTS));
  assert.equal(farthest(copy(scene.frame(36, DEFAULTS)), start), 0);
  assert.ok(farthest(copy(scene.frame(9, DEFAULTS)), start) > 0.05, 'nothing moves');

  const { n, path, now } = scene.frame(36 - 1 / 600, DEFAULTS);
  const [startPath, here] = [start[0], start[4]];
  let most = 0,
    seen = 0;
  for (let i = 0; i < n; i++) {
    const head = i * 6 + 4;
    // (a mark that has come round again is past the page's side on both sides of the seam)
    if (Math.abs(path[head]) > 1.21 || Math.abs(startPath[head]) > 1.21) continue;
    most = Math.max(
      most,
      Math.hypot(path[head] - startPath[head], path[head + 1] - startPath[head + 1])
    );
    seen = Math.max(seen, Math.abs(now.here[i] - here[i]));
  }
  assert.ok(most < 0.003, 'a stroke jumps by ' + most);
  assert.ok(seen < 0.01, 'a stroke flashes by ' + seen);
});

test('a hidden part leaves every row where it is', () => {
  const all = copy(scene.frame(3, DEFAULTS));
  const frame = scene.frame(3, { ...DEFAULTS, hidden: ['waves'] });
  assert.equal(frame.now.here.filter((v, i) => v !== all[4][i]).length, 42_000);
  assert.equal(farthest([frame.path], [all[0]]), 0);
});

test('Tide wears a look the painter takes, and passes through the stroke finish', () => {
  const look = lookOf(scene, DEFAULTS);
  assert.equal(styleOf(look).mark, 'brush');
  assert.deepEqual(look.ground, [...scene.ground]);
  assert.equal(lookOf(scene, { ...DEFAULTS, length: 0.5 }).longest, look.longest / 2);
  assert.equal(scene.rate({ ...DEFAULTS, speed: 2 }), 2);
  assert.equal(scene.clock(5), 5);

  const frame = scene.frame(4, DEFAULTS);
  const finished = createStrokeFinish()(frame, 4, DEFAULTS);
  checkStrokeFrame(finished, 'Tide, finished');
  assert.equal(finished.n, frame.n);
});

test('the adapter makes a book of every Tide stroke', () => {
  const frame = scene.frame(0, DEFAULTS);
  const art = bookFor(frame, scene.ground).paintings.art;
  assert.equal(art.x.length, frame.n);
  assert.equal(art.strokes.length, frame.n * 13);
  assert.ok(art.palette.length < frame.n / 4, 'colours: ' + art.palette.length);
});

test('the hillside is a native book: its own paintings, holds by name, and no strokes', () => {
  assert.ok(!catalog.some(entry => entry.id === 'hillside'));
  assert.deepEqual(JSON.parse(JSON.stringify(hillside)), hillside);
  assert.equal(hillside.strokes, undefined);

  const ids = Object.keys(hillside.entities);
  assert.deepEqual(Object.keys(hillside.paintings), ids);
  assert.deepEqual(Object.keys(hillside.scenes[0].holds), ids);
  let total = 0;
  for (const id of ids) {
    assert.equal(hillside.entities[id].forms.main.painting, id);
    const art = hillside.paintings[id];
    assert.equal(art.strokes, undefined);
    assert.ok(art.x.length > 0, id + ' is empty');
    for (const name of ['y', 'c', 's', 'o', 'a', 'rl'])
      assert.equal(art[name].length, art.x.length, id + '.' + name);
    assert.ok(art.c.every(c => Number.isInteger(c) && c >= 0 && c < art.palette.length));
    for (const name of ['x', 'y', 's', 'o', 'a', 'rl'])
      assert.ok(art[name].every(Number.isFinite), id + '.' + name);
    assert.ok(art.s.every(s => s > 0 && s <= 16));
    assert.ok(art.rl.every(rl => rl >= 0 && rl <= 28));
    total += art.x.length;
  }
  assert.ok(total > 10_000 && total < EXPORT_INSTANCE_LIMIT, 'strokes: ' + total);
});

test('the house is registered at its foundation, and the hillside has motion of its own', () => {
  const { holds } = hillside.scenes[0];
  for (const part of ['window', 'smoke']) {
    assert.deepEqual(holds[part].at, holds.cottage.at);
    assert.equal(holds[part].size, holds.cottage.size);
    assert.equal(hillside.paintings[part].width, hillside.paintings.cottage.width);
    assert.equal(hillside.paintings[part].height, hillside.paintings.cottage.height);
  }
  // nothing of the cottage hangs far below its origin, so growing it leaves it standing
  const house = hillside.paintings.cottage;
  assert.ok(house.y.every(y => y <= house.height / 2 + 6));
  assert.ok(hillside.entities.clouds.forms.main.runs);
  for (const plate of hillside.backplates) assert.ok(hillside.entities[plate.id], plate.id);
  assert.ok(!hillside.backplates.some(plate => plate.id === 'cottage'));
});
