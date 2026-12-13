import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { curls } from '../examples/living-painting/tide/curls.js';
import { extractTide } from '../examples/living-painting/tide/field.js';
import { sea } from '../examples/living-painting/tide/sea.js';
import { studies } from '../examples/living-painting/tide/studies.js';
import { tide } from '../examples/living-painting/tide/tide.js';

const CAP = 110000;
const FIVE = ['Swell', 'Salt', 'Ribbons', 'Still', 'Constellation'];

// A small WAVE3 recording: a sheet of water with one crest running shorewards.
function recording() {
  const across = 40, deep = 40, frames = 49, fps = 4, count = across * deep;
  const buffer = new ArrayBuffer(16 + count * frames * 8);
  const view = new DataView(buffer);
  [0x33415657, count, frames, fps].forEach((v, i) => view.setUint32(i * 4, v, true));
  let at = 16;
  for (let f = 0; f < frames; f++) {
    for (let j = 0; j < deep; j++) {
      for (let i = 0; i < across; i++, at += 8) {
        const x = -7.4 + (14.8 * i) / (across - 1), z = (18.8 * j) / (deep - 1);
        const crest = Math.exp(-(((z - 2 - (f / fps) * 1.4) / 1.3) ** 2));
        view.setInt16(at, Math.round(x * 1000), true);
        view.setInt16(at + 2, Math.round((z + crest * 0.6) * 1000), true);
        view.setInt16(at + 4, Math.round(crest * 1600), true);
        view.setUint8(at + 6, 255);
        view.setUint8(at + 7, Math.round(crest * 255));
      }
    }
  }
  return buffer;
}

function picture() {
  const art = new Uint8ClampedArray(960 * 720 * 4);
  for (let y = 0; y < 720; y++) {
    for (let x = 0; x < 960; x++) {
      const white = (x + 3 * y) % 97 < 9 ? 160 : 0;
      art.set([20 + white, 60 + (y >> 3) + white, 110 + (x >> 4) + white, 255], (y * 960 + x) * 4);
    }
  }
  return art;
}

const art = picture();
// As the built page gets it: through JSON.
const profile = JSON.parse(JSON.stringify(extractTide(recording())));

// What a draw puts, as a count and a digest.
function drawn(draw, edition, t = 5) {
  const hash = createHash('sha1');
  let n = 0;
  draw(t, { edition, foam: 1, motion: 1 }, (...args) => {
    n++;
    hash.update(`${args.join(',')};`);
  });
  return { n, digest: hash.digest('hex') };
}

test('studies.js holds exactly its five editions', () => {
  assert.deepEqual(studies(art, profile).editions, FIVE);
});

test('sea is a full ocean scene of those five and Curls', () => {
  const scene = sea(art, profile);
  assert.equal(scene.full, true);
  assert.equal(scene.ocean, true);
  assert.deepEqual(scene.editions, [...FIVE, 'Curls']);
});

test('editions 0..4 reach studies.js, edition 5 reaches curls.js', () => {
  const digests = new Set();
  for (let edition = 0; edition < 6; edition++) {
    const got = drawn(sea(art, profile).draw, edition);
    const direct = edition === 5 ? curls(art, profile) : studies(art, profile).draw;
    assert.deepEqual(got, drawn(direct, edition), `edition ${edition}`);
    assert.ok(got.n > 0 && got.n <= CAP, `edition ${edition} puts ${got.n}`);
    digests.add(got.digest);
  }
  assert.equal(digests.size, 6, 'six distinct choreographies');
});

test('through tide(), the default edition is Curls and the count stays within capacity', () => {
  const scene = tide(art, (pixels) => sea(pixels, profile));
  assert.deepEqual(scene.editions, [...FIVE, 'Curls']);
  const take = (controls) => {
    const { n, now } = scene.frame(5, 'Oil', controls);
    assert.ok(n > 0 && n <= CAP);
    return [n, ...now.x.subarray(0, n), ...now.y.subarray(0, n)];
  };
  const byDefault = take({});
  assert.deepEqual(byDefault, take({ edition: 5 }));
  assert.notDeepEqual(byDefault, take({ edition: 0 }));
});
