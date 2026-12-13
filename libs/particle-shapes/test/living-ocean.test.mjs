// Riptide: the recorded 3D water, painted as dabs. Synthetic recordings only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ocean } from '../examples/living-painting/tide/ocean.js';

const MAGIC = 0x33415657, FPS = 20, FRAMES = 97;
const art = new Uint8ClampedArray(960 * 720 * 4);
for (let i = 0; i < art.length; i += 4) art.set([60, 110, 140, 255], i);
const controls = { height: 1, peel: 1, foam: 1, impact: 1 };

// The stated projection of a world point to the 960 x 720 picture.
const project = ([x, z, h]) => ({ x: 480 + 64 * x, y: 165 + 26 * z - 59 * h, depth: 165 + 26 * z });

// Each path, frame -> [x, z, h], becomes a small patch of 25 exposed, foaming particles.
function record(paths) {
  const count = paths.length * 25;
  const buffer = new ArrayBuffer(16 + count * FRAMES * 8);
  const view = new DataView(buffer);
  [MAGIC, count, FRAMES, FPS].forEach((v, i) => view.setUint32(i * 4, v, true));
  let at = 16;
  for (let f = 0; f < FRAMES; f++) {
    for (const path of paths) {
      const [x, z, h] = path(f);
      for (let i = 0; i < 25; i++, at += 8) {
        view.setInt16(at, Math.round((x + (i % 5 - 2) * 0.06) * 1000), true);
        view.setInt16(at + 2, Math.round((z + (Math.floor(i / 5) - 2) * 0.06) * 1000), true);
        view.setInt16(at + 4, Math.round(h * 1000), true);
        view.setUint8(at + 6, 255);
        view.setUint8(at + 7, 200);
      }
    }
  }
  return buffer;
}

function paint(water, t) {
  const back = [], front = [];
  water.prepare(t, controls);
  water.back((...dab) => back.push(dab));
  water.front((...dab) => front.push(dab));
  return { back, front, all: [...back, ...front] };
}

// Dabs at a world point: put(x, y, dx, dy, size, r, g, b, opacity, key, depth).
const near = (dabs, point) => {
  const p = project(point);
  return dabs.filter((d) => Math.abs(d[0] - p.x) < 30 && Math.abs(d[1] - p.y) < 30 && Math.abs(d[10] - p.depth) < 12);
};

test('a malformed or truncated recording is refused', () => {
  const good = record([() => [0, 10, 0.3]]);
  const wrongMagic = good.slice(0);
  new DataView(wrongMagic).setUint32(0, 0x12345678, true);
  for (const [name, buffer] of [
    ['empty', new ArrayBuffer(0)],
    ['short header', good.slice(0, 12)],
    ['wrong magic', wrongMagic],
    ['header only', good.slice(0, 16)],
    ['part of a record', good.slice(0, good.byteLength - 3)],
    ['a frame short', good.slice(0, good.byteLength - 25 * 8)],
  ]) {
    assert.throws(() => ocean(buffer, art), name);
  }
});

test('dabs are finite and the same every time', () => {
  const buffer = record([() => [0, 10, 0.3]]);
  const water = ocean(buffer, art);
  assert.equal(water.ocean, true);
  assert.equal(water.depth, true);
  for (const t of [0, 3.3, 12]) {
    const { all } = paint(water, t);
    for (const dab of all) {
      for (const value of dab) if (value !== undefined) assert.ok(Number.isFinite(value), `t ${t}: ${dab}`);
    }
  }
  const first = paint(water, 3.3);
  assert.ok(near(first.all, [0, 10, 0.3]).length > 0, 'the surface water is seen');
  paint(water, 8);
  assert.deepEqual(paint(water, 3.3), first, 'no history');
  assert.deepEqual(paint(ocean(buffer, art), 3.3), first, 'no chance');
});

test('the water goes where the recording takes it, in depth too', () => {
  const path = (f) => [-1 + 2 * f / (FRAMES - 1), 8 + 4 * f / (FRAMES - 1), 0.3];
  const water = ocean(record([path]), art);
  const early = path(0), late = path((FRAMES - 1) / 2); // t = 6 of 12 is the middle frame
  const a = paint(water, 0).all, b = paint(water, 6).all;
  assert.ok(near(a, early).length > 0, 'at the start');
  assert.ok(near(b, late).length > 0, 'half way');
  assert.equal(near(a, late).length, 0, 'not there yet');
  assert.equal(near(b, early).length, 0, 'gone');
});

test('water behind a rock stays under it, water in front goes over it', () => {
  const behind = [5, 10, 0.2], before = [5, 16.4, 0.5]; // the rock at x 5 spans z 10.92 to 15.24
  const { back, front, all } = paint(ocean(record([() => behind, () => before]), art), 2);
  assert.ok(near(all, behind).length > 0, 'the far water is painted');
  assert.equal(near(front, behind).length, 0, 'and never over the rock');
  assert.ok(near(front, before).length > 0, 'the near water is painted after the rocks');
  assert.equal(near(back, before).length, 0);
});
