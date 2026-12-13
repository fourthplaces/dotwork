// THE GALLERY'S SCENES AS A SOURCE OF FRAMES: assets handed in, no page, and sample() gives what
// paint() puts on a painter.
//   node --test libs/particle-shapes/test/living-scene-source.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { IDS, makeScene } from '../examples/living-painting/filament-gallery/scenes.js';

const W = 960, H = 720;

// A made-up picture: blue above, warm and green patches below, dark bars across.
function picture() {
  const art = new Uint8ClampedArray(W * H * 4);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const p = (y * W + x) * 4, patch = ((x >> 5) + (y >> 5)) % 2;
      const colour = x % 160 < 12 ? [30, 24, 20] : y < 340 ? [110, 150, 215] : patch ? [200, 120, 40] : [90, 140, 60];
      art.set([...colour, 255], p);
    }
  }
  return art;
}
const art = picture();
const source = () => {
  const asked = [];
  return { asked, pixels: async (name) => { asked.push(name); return art; } };
};

// Copies what a frame holds now: its arrays are reused by the next call.
function held(frame) {
  const { n, places } = frame;
  const now = {};
  for (const [key, values] of Object.entries(frame.now)) now[key] = Array.from(values.subarray(0, n));
  return {
    n, places, now,
    path: Array.from(frame.path.subarray(0, n * places * 2)),
    long: Array.from(frame.long.subarray(0, n)),
    keys: Array.from(frame.keys.subarray(0, n)),
    gestureAnchor: frame.gestureAnchor,
  };
}

// What paint() hands a painter for one instant.
function painted(scene, time, look, options) {
  const got = {};
  scene.paint({
    setTransparent() {},
    setClock(t) { got.time = t; },
    wear(wear) { got.wear = wear; },
    paint(frame) { got.frame = held(frame); },
  }, time, look, options);
  return got;
}

function same(scene, time, look, options) {
  const want = painted(scene, time, look, options);
  const got = scene.sample(time, look, options);
  assert.ok(want.frame.n > 0, 'nothing was painted');
  assert.deepEqual(held(got.frame), want.frame);
  assert.equal(got.wear, want.wear);
  assert.equal(got.time, want.time);
  return got;
}

test('a photograph is made from pixels handed in, without a page or the photos edition', async () => {
  assert.equal(globalThis.document, undefined);
  const { asked, pixels } = source();
  const scene = await makeScene('Maple', { photos: true, pixels });
  assert.deepEqual(asked, ['Maple']);
  assert.ok(!IDS.includes('Maple'), 'the standalone ids are unchanged');
  for (const look of ['Oil', 'Dots', 'Filament']) {
    same(scene, 3.25, look, {});
    same(scene, 31.5, look, { vibration: 0.4, hidden: ['sky'] });
    same(scene, 5, look, { vibration: 0, hold: 2 });
  }
  assert.equal(scene.sample(31.5, 'Oil').time, 31.5, 'an ambient scene runs on');
  assert.equal(scene.sample(31.5, 'Oil').clock, 31.5);
  assert.equal(scene.sample(1, 'no such look').look, 'Filament');
});

test('the clouds choice reaches the sampled frame as it does the painted one', async () => {
  const scene = await makeScene('Prairie', { photos: true, pixels: source().pixels });
  const air = held(same(scene, 9, 'Oil', { clouds: 'air' }).frame);
  const drift = held(same(scene, 9, 'Oil', { clouds: 'drift' }).frame);
  assert.notDeepEqual(air.path, drift.path);
});

test('a gallery painting samples what it paints', async () => {
  const { asked, pixels } = source();
  const scene = await makeScene('Gust', { pixels });
  assert.deepEqual(asked, ['Gust']);
  for (const look of ['Oil', 'Dots', 'Filament']) same(scene, 14.5, look, {});
});

test("the boat's paintings can be handed in", async () => {
  await assert.rejects(makeScene('Boat', { sheets: {} }), /No painting called/);
});

test('only known ids are made', async () => {
  const { asked, pixels } = source();
  await assert.rejects(makeScene('Maple', { pixels }), /No scene/);
  await assert.rejects(makeScene('Gust', { photos: true, pixels }), /No scene/);
  assert.deepEqual(asked, []);
});
