import assert from 'node:assert/strict';
import test from 'node:test';

import { current } from '../examples/living-painting/tide/current.js';
import { extractTide } from '../examples/living-painting/tide/field.js';
import { foam } from '../examples/living-painting/tide/foam.js';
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
const scene = undercurrent(art, profile);
const base = current(art, profile);
const BASE = { edition: 0, motion: 1, foam: 1, break: 1 };

function marks(t, controls = {}, painting = scene) {
  const all = [];
  painting.draw(t, { ...BASE, ...controls }, (...mark) => all.push(mark.slice(0, 10)));
  return all;
}

const same = (a, b) => a.length === b.length && a.every((m, i) => m.every((v, j) => Object.is(v, b[i][j])));

// How much ivory paint lies where the crest stands.
const crestMass = (all) => all.reduce((sum, [x, y, dx, dy, size, r, g, b, opacity]) => (
  x > 240 && x < 720 && y > 70 && y < 190 && r > 205 && g > 200 && b > 170
    ? sum + opacity * size * (size + Math.hypot(dx, dy)) : sum), 0);

test('the scene declares its one edition', () => {
  assert.equal(scene.full, true);
  assert.equal(scene.ocean, true);
  assert.equal(scene.breaking, true);
  assert.deepEqual(scene.editions, ['Undercurrent']);
});

test('rise, peak, fall and retreat are finite and under capacity', () => {
  for (const t of [0, 2.5, 4, 5.5, 7, 9.5, 12]) {
    for (const controls of [{}, { motion: 1.6, foam: 1.4, break: 1.3 }]) {
      const all = marks(t, controls);
      const at = `t=${t} ${JSON.stringify(controls)}`;
      assert.ok(all.length > 10000 && all.length < 110000, `${all.length} strokes, ${at}`);
      assert.ok(all.every((m) => m.length === 10 && m.every(Number.isFinite)), at);
    }
  }
});

test('a time paints the same after seeking', () => {
  const first = marks(5.5);
  assert.ok(!same(first, marks(6)), 'the water moves');
  marks(11, { motion: 1.6, break: 1.3 });
  marks(1, { motion: 0 });
  assert.ok(same(first, marks(5.5)));
  assert.ok(same(first, marks(5.5, {}, undercurrent(art, profile))), 'a fresh scene agrees');
});

test('break zero is exactly Current', () => {
  for (const t of [0, 4, 7, 12]) {
    for (const controls of [{ break: 0 }, { break: 0, motion: 1.6, foam: 1.4 }]) {
      assert.ok(same(marks(t, controls), marks(t, controls, base)), `t=${t} ${JSON.stringify(controls)}`);
    }
  }
});

test('motion zero freezes on the peak', () => {
  const still = marks(4, { motion: 0 });
  for (const t of [0, 7.3, 12]) assert.ok(same(still, marks(t, { motion: 0 })), `t=${t}`);
  assert.ok(crestMass(still) > crestMass(marks(0)), 'the frozen crest is the full one');
});

test('the white crest is fullest near the peak', () => {
  const [start, peak, end] = [0, 4, 12].map((t) => crestMass(marks(t)));
  assert.ok(peak > start * 1.1, `peak ${peak}, start ${start}`);
  assert.ok(peak > end * 1.1, `peak ${peak}, end ${end}`);
});

test('the tide adapter defaults and clamps break', () => {
  const painting = tide(art, (raw) => undercurrent(raw, profile));
  const frame = (controls) => {
    const { n, now } = painting.frame(6, 'Oil', controls);
    return Array.from({ length: n }, (_, i) => [now.x[i], now.y[i], now.r[i], now.size[i], now.seen[i]]);
  };
  assert.deepEqual(painting.editions, ['Undercurrent']);
  assert.ok(same(frame({}), frame({ break: 1 })), 'default');
  assert.ok(same(frame({ break: 9 }), frame({ break: 1.3 })), 'upper clamp');
  assert.ok(same(frame({ break: -2 }), frame({ break: 0 })), 'lower clamp');
  assert.ok(!same(frame({ break: 0 }), frame({ break: 1 })), 'break reaches the scene');
});

test('foam runs only after the peak, and only when the water breaks and moves', () => {
  const draw = foam(art, profile);
  const emitted = (t, controls = {}) => {
    const all = [];
    draw(t, { ...BASE, ...controls }, (...mark) => all.push(mark.slice(0, 10)));
    return all;
  };
  for (const t of [0, 2, 4]) assert.equal(emitted(t).length, 0, `t=${t}`);
  assert.equal(emitted(6, { motion: 0 }).length, 0);
  assert.equal(emitted(6, { break: 0 }).length, 0);
  const running = [5, 6, 7, 8].flatMap((t) => emitted(t));
  assert.ok(running.length > 0, 'foam after the fall');
  assert.ok(running.every((m) => m.every(Number.isFinite)));
});
