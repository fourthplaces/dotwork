import assert from 'node:assert/strict';
import test from 'node:test';

import { crestPath, projectCrest } from '../examples/living-painting/tide/crest-path.js';
import { crest } from '../examples/living-painting/tide/crest.js';
import { extractTide } from '../examples/living-painting/tide/field.js';
import { tide } from '../examples/living-painting/tide/tide.js';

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
      view.setInt16(at + 4, Math.round(1.5 * swell * 1000), true);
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
const scene = crest(art, profile);
const BASE = { edition: 2, motion: 1, foam: 1, angle: 0 };

function marks(t, controls = {}) {
  const all = [];
  scene.draw(t, { ...BASE, ...controls }, (...mark) => all.push(mark.slice(0, 10)));
  return all;
}

const same = (a, b) => a.length === b.length && a.every((m, i) => m.every((v, j) => Object.is(v, b[i][j])));

function path(q) {
  return { ...crestPath(0, 200, 180, 60, q, {}) };
}

test('crestPath reuses out and answers finite values', () => {
  const out = {};
  for (let i = 0; i <= 100; i++) {
    assert.equal(crestPath(30, 200, 180, 60, i / 100, out), out);
    for (const k of ['x', 'y', 'z', 'white', 'alpha']) assert.ok(Number.isFinite(out[k]), `${k} at q=${i / 100}`);
  }
});

test('the gesture rises left, then hooks right, down and toward the viewer', () => {
  const samples = Array.from({ length: 101 }, (_, i) => path(i / 100));
  const top = samples.reduce((best, s, i) => (s.y > samples[best].y ? i : best), 0);
  const apex = samples[top], end = samples[100];
  assert.ok(top >= 55 && top <= 92, `apex at q=${top / 100}`);
  assert.ok(apex.y > samples[0].y);
  assert.ok(samples[20].x < samples[0].x, 'x decreases at first');
  assert.ok(end.x > apex.x, 'hook comes right');
  assert.ok(end.y < apex.y, 'hook comes down');
  assert.ok(end.z < apex.z, 'hook comes toward the viewer');
  assert.ok(apex.white > 0.7 && apex.white > samples[0].white);
  assert.ok(end.white > 0.7, 'stays white');
  assert.ok(samples[0].alpha < 0.05 && end.alpha < 0.05);
  assert.ok(apex.alpha > 0.2);
});

test('projectCrest places the origin, recedes with depth and turns with angle', () => {
  const project = (x, y, z, angle) => ({ ...projectCrest(x, y, z, angle, {}) });
  const out = {};
  assert.equal(projectCrest(0, 0, 0, 0, out), out);
  assert.ok(Math.abs(out.x - 480) < 1e-6 && Math.abs(out.y - 493) < 1e-6);
  const near = project(0, 0, 0, 0), far = project(0, 0, 200, 0);
  assert.ok(far.x < near.x, 'recedes left');
  assert.ok(far.y < near.y, 'recedes up');
  assert.ok(far.scale < near.scale);
  assert.ok(far.depth > near.depth);
  const straight = project(150, 80, 100, 0), turned = project(150, 80, 100, 25);
  assert.ok(Math.hypot(straight.x - turned.x, straight.y - turned.y) > 1);
});

test('the scene declares its three editions', () => {
  assert.equal(scene.full, true);
  assert.equal(scene.ocean, true);
  assert.equal(scene.orbit, true);
  assert.deepEqual(scene.editions, ['Paths', 'Sunset', 'Crest']);
});

test('marks are finite, bounded and stable for a time', () => {
  for (const edition of [0, 1, 2]) {
    for (const t of [0, 4.2, 12]) {
      const first = marks(t, { edition });
      assert.ok(first.length > 0 && first.length <= 110000, `edition ${edition}, t=${t}: ${first.length}`);
      assert.ok(first.every((m) => m.every(Number.isFinite)), `edition ${edition}, t=${t}`);
    }
    const a = marks(3, { edition });
    marks(7, { edition });
    assert.ok(same(a, marks(3, { edition })), `edition ${edition} is deterministic`);
    assert.ok(!same(a, marks(3.5, { edition })), `edition ${edition} moves`);
  }
});

test('angle changes the picture and Paths is sparser than Crest', () => {
  assert.ok(!same(marks(5), marks(5, { angle: 25 })));
  assert.ok(marks(5, { edition: 0 }).length < marks(5).length);
});

test('the tide adapter paints the scene and defaults to Crest', () => {
  const painting = tide(art, (raw) => crest(raw, profile));
  assert.deepEqual(painting.editions, ['Paths', 'Sunset', 'Crest']);
  assert.deepEqual(painting.ground, [7, 15, 31]);
  const snapshot = (controls) => {
    const { n, now } = painting.frame(5, 'Oil', controls);
    return [n, ...['x', 'y', 'r', 'g', 'b', 'size', 'seen'].map((k) => now[k].slice(0, n))];
  };
  const plain = snapshot({});
  assert.ok(plain[0] > 0 && plain[0] <= 110000);
  assert.deepEqual(plain, snapshot({ edition: 2 }));
});
