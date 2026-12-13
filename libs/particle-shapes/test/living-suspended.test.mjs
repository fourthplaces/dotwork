import assert from 'node:assert/strict';
import test from 'node:test';

import { current } from '../examples/living-painting/tide/current.js';
import { extractTide } from '../examples/living-painting/tide/field.js';
import { suspended } from '../examples/living-painting/tide/suspended.js';
import { tide } from '../examples/living-painting/tide/tide.js';
import { undercurrent } from '../examples/living-painting/tide/undercurrent.js';

// A small WAVE3 recording: a grid of water under one swell running shorewards.
function recording() {
  const nx = 24, nz = 24, frames = 25, count = nx * nz, header = 16;
  const buffer = new ArrayBuffer(header + count * frames * 8);
  const view = new DataView(buffer);
  [0x33415657, count, frames, 2].forEach((v, i) => view.setUint32(i * 4, v, true));
  for (let f = 0; f < frames; f++) {
    for (let i = 0; i < count; i++) {
      const at = header + (f * count + i) * 8;
      const x = -7 + (14 * (i % nx)) / (nx - 1), z = (19 * Math.floor(i / nx)) / (nz - 1);
      const swell = Math.exp(-(((z - 2 - f * 0.6) / 2) ** 2));
      view.setInt16(at, Math.round(x * 1000), true);
      view.setInt16(at + 2, Math.round((z + 0.4 * swell) * 1000), true);
      view.setInt16(at + 4, Math.round(1500 * swell), true);
      view.setUint8(at + 6, 255);
      view.setUint8(at + 7, Math.round(255 * swell));
    }
  }
  return buffer;
}

// Orange sky, a teal sea with an ivory lip, brown rocks below.
const art = new Uint8ClampedArray(960 * 720 * 4);
for (let y = 0; y < 720; y++) {
  for (let x = 0; x < 960; x++) {
    const lip = x >= 300 && x < 660 && y >= 100 && y < 160;
    const colour = lip ? [244, 236, 208] : y < 200 ? [232, 138, 78] : y < 500 ? [40, 122, 128] : [112, 72, 46];
    const grain = lip ? 0 : ((x * 7 + y * 5) % 11) - 5;
    art.set([colour[0] + grain, colour[1] + grain, colour[2] + grain, 255], (y * 960 + x) * 4);
  }
}

const profile = extractTide(recording());
const make = () => tide(art, (raw) => suspended(raw, profile));
const painting = make();

// A copy of what one frame paints (the adapter reuses its arrays): ten numbers a stroke.
function marks(t, controls = {}, scene = painting) {
  const { n, now, path } = scene.frame(t, 'Oil', controls);
  return Array.from({ length: n }, (_, i) => [
    now.x[i], now.y[i], now.r[i], now.g[i], now.b[i], now.size[i], now.seen[i],
    path[i * 6], path[i * 6 + 1], path[i * 6 + 2],
  ]);
}

const same = (a, b, within = 0) => a.length === b.length
  && a.every((m, i) => m.every((v, j) => Math.abs(v - b[i][j]) <= within));

test('the scene declares its one edition', () => {
  const scene = suspended(art, profile);
  assert.equal(scene.full, true);
  assert.equal(scene.ocean, true);
  assert.equal(scene.suspended, true);
  assert.deepEqual(scene.editions, ['Suspended']);
  assert.equal(painting.suspended, true);
});

test('every frame is finite and under capacity', () => {
  for (const t of [0, 3, 4, 6, 9, 12]) {
    for (const controls of [{}, { motion: 1.6, foam: 1.4 }, { motion: 0, foam: 0.3 }]) {
      const all = marks(t, controls);
      const at = `t=${t} ${JSON.stringify(controls)}`;
      assert.ok(all.length > 10000 && all.length < 110000, `${all.length} strokes, ${at}`);
      assert.ok(all.every((m) => m.every(Number.isFinite)), at);
    }
  }
});

test('the loop has no seam at any setting', () => {
  for (const controls of [{}, { motion: 1.6, foam: 1.4 }, { motion: 0.4, foam: 0.3 }]) {
    // (a rounding's difference is allowed: page units and 0..255 colours)
    assert.ok(same(marks(0, controls), marks(12, controls), 0.01), JSON.stringify(controls));
  }
});

test('a time paints the same after seeking', () => {
  const first = marks(5.5);
  marks(11, { motion: 1.6 });
  marks(1, { motion: 0 });
  assert.ok(same(first, marks(5.5)));
  assert.ok(same(first, marks(5.5, {}, make())), 'a fresh scene agrees');
});

test('motion zero freezes everything', () => {
  const still = marks(0, { motion: 0 });
  for (const t of [3, 6, 7.3, 12]) assert.ok(same(still, marks(t, { motion: 0 })), `t=${t}`);
});

test('the water moves', () => {
  assert.ok(!same(marks(0), marks(6), 0.01));
  assert.ok(!same(marks(3), marks(3.5), 0.01));
});

test('the framing is fixed: the held current, with no transform', () => {
  const held = tide(art, (raw) => current(raw, profile, { suspended: true }));
  assert.ok(same(marks(6), marks(6, {}, held)));
});

test('older studies are not suspended', () => {
  for (const study of [current, undercurrent]) {
    const scene = tide(art, (raw) => study(raw, profile));
    assert.equal(scene.suspended, false, study.name);
  }
});
