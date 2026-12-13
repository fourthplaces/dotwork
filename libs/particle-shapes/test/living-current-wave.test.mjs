import assert from 'node:assert/strict';
import test from 'node:test';

import { current, facePath } from '../examples/living-painting/tide/current.js';
import { extractTide } from '../examples/living-painting/tide/field.js';
import { tide } from '../examples/living-painting/tide/tide.js';

// A small WAVE3 recording: a grid of water under one swell running shorewards.
function recording({ start = 2, speed = 0.6, height = 1.5 } = {}) {
  const nx = 24, nz = 24, frames = 25, count = nx * nz, header = 16;
  const buffer = new ArrayBuffer(header + count * frames * 8);
  const view = new DataView(buffer);
  [0x33415657, count, frames, 2].forEach((v, i) => view.setUint32(i * 4, v, true));
  for (let f = 0; f < frames; f++) {
    for (let i = 0; i < count; i++) {
      const at = header + (f * count + i) * 8;
      const x = -7 + (14 * (i % nx)) / (nx - 1), z = (19 * Math.floor(i / nx)) / (nz - 1);
      const swell = Math.exp(-(((z - start - f * speed) / 2) ** 2));
      view.setInt16(at, Math.round(x * 1000), true);
      view.setInt16(at + 2, Math.round((z + 0.4 * swell) * 1000), true);
      view.setInt16(at + 4, Math.round(height * swell * 1000), true);
      view.setUint8(at + 6, 255);
      view.setUint8(at + 7, Math.round(255 * swell));
    }
  }
  return buffer;
}

const art = new Uint8ClampedArray(960 * 720 * 4);
for (let p = 0; p < art.length; p += 4) {
  const x = (p / 4) % 960, y = Math.floor(p / 4 / 960);
  art[p] = (x * 7 + y) % 200;
  art[p + 1] = (x + y * 5) % 220;
  art[p + 2] = 80 + ((x + y) % 160);
  art[p + 3] = 255;
}

const profile = extractTide(recording());
const scene = current(art, profile);
const BASE = { edition: 0, motion: 1, foam: 1 };

function marks(t, controls = {}, painting = scene) {
  const all = [];
  painting.draw(t, { ...BASE, ...controls }, (...mark) => all.push(mark.slice(0, 10)));
  return all;
}

const same = (a, b) => a.length === b.length && a.every((m, i) => m.every((v, j) => Object.is(v, b[i][j])));

// The page is y-down: "up" is a smaller y.
const gesture = (x = 500) => Array.from({ length: 101 }, (_, i) => ({ ...facePath(x, i / 100, {}) }));

test('facePath reuses out and answers finite, bounded values', () => {
  const out = {};
  for (const x of [470, 500, 530]) {
    for (let i = 0; i <= 100; i++) {
      assert.equal(facePath(x, i / 100, out), out);
      for (const k of ['x', 'y', 'white', 'alpha']) assert.ok(Number.isFinite(out[k]), `${k} at x=${x}, q=${i / 100}`);
      for (const k of ['white', 'alpha']) assert.ok(out[k] >= 0 && out[k] <= 1, `${k}=${out[k]} at x=${x}, q=${i / 100}`);
    }
  }
});

test('the face gesture starts low on the wave, sweeps up left, then turns right and down', () => {
  const samples = gesture();
  const first = samples[0], end = samples[100];
  assert.ok(Math.abs(first.x - 500) < 30, `starts at x=${first.x}`);
  assert.ok(Math.abs(first.y - 335) < 60, `starts at y=${first.y}`);
  assert.ok(samples[20].x < first.x, 'goes left at first');
  assert.ok(samples[20].y < first.y, 'goes up at first');

  const crest = samples.reduce((best, s, i) => (s.y < samples[best].y ? i : best), 0);
  assert.ok(crest > 20 && crest < 100, `turns over at q=${crest / 100}`);
  assert.ok(end.y > samples[crest].y, 'comes down');
  assert.ok(end.x > Math.min(...samples.map((s) => s.x)), 'comes back right');
});

test('the face gesture turns white and fades out at its end', () => {
  const samples = gesture();
  const first = samples[0], end = samples[100];
  assert.ok(end.white > 0.6 && end.white > first.white, `white ${first.white} -> ${end.white}`);
  assert.ok(Math.max(...samples.map((s) => s.alpha)) > 0.2, 'visible on the way');
  assert.ok(end.alpha < 1e-6, `alpha ${end.alpha} at the end`);
});

test('the scene declares its one edition', () => {
  assert.equal(scene.full, true);
  assert.equal(scene.ocean, true);
  assert.deepEqual(scene.editions, ['Current']);
});

test('the full scene is dense, finite and under capacity', () => {
  for (const t of [0, 4.2, 12]) {
    for (const controls of [{}, { motion: 1.6, foam: 1.4 }, { motion: 0, foam: 0.3 }]) {
      const all = marks(t, controls);
      const at = `t=${t} ${JSON.stringify(controls)}`;
      assert.ok(all.length > 10000 && all.length < 110000, `${all.length} strokes, ${at}`);
      assert.ok(all.every((m) => m.length === 10 && m.every(Number.isFinite)), at);
    }
  }
});

test('a time paints the same after seeking and changing motion', () => {
  const first = marks(3);
  assert.ok(!same(first, marks(3.5)), 'the water moves');
  marks(9, { motion: 1.6 });
  marks(1, { motion: 0 });
  assert.ok(same(first, marks(3)));
  assert.ok(same(first, marks(3, {}, current(art, profile))), 'a fresh scene agrees');
});

test('motion zero freezes the picture', () => {
  const still = marks(2, { motion: 0 });
  for (const t of [0, 7.3, 12]) assert.ok(same(still, marks(t, { motion: 0 })), `t=${t}`);
});

test('a different water recording paints differently', () => {
  const other = current(art, extractTide(recording({ start: 9, speed: 0.25, height: 0.7 })));
  assert.ok([2, 5, 8].some((t) => !same(marks(t), marks(t, {}, other))));
});

test('the tide adapter paints the scene', () => {
  const painting = tide(art, (raw) => current(raw, profile));
  assert.deepEqual(painting.editions, ['Current']);
  const { n } = painting.frame(5, 'Oil', {});
  assert.ok(n > 10000 && n < 110000, `${n} strokes`);
});
