// Sea studies: one recording, several particle choreographies. Synthetic recordings only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { extractTide, tideField } from '../examples/living-painting/tide/field.js';
import { studies } from '../examples/living-painting/tide/studies.js';
import { curls } from '../examples/living-painting/tide/curls.js';
import { tide } from '../examples/living-painting/tide/tide.js';

const MAGIC = 0x33415657, FPS = 20, FRAMES = 97;
const CAP = 110000;
const NAMES = ['Swell', 'Salt', 'Ribbons', 'Still', 'Constellation', 'Curls'];

// Banded art: warm sky, teal water, cream foam flecks.
const art = new Uint8ClampedArray(960 * 720 * 4);
for (let y = 0; y < 720; y++) {
  for (let x = 0; x < 960; x++) {
    const rgb = y < 180 ? [230, 160, 110] : (x + y) % 37 < 5 ? [240, 225, 200] : [30 + (x % 40), 110 + (y % 50), 130];
    art.set([...rgb, 255], (y * 960 + x) * 4);
  }
}

// Each path, frame -> [x, z, h, foam], becomes a small patch of 25 exposed particles.
function record(paths) {
  const count = paths.length * 25;
  const buffer = new ArrayBuffer(16 + count * FRAMES * 8);
  const view = new DataView(buffer);
  [MAGIC, count, FRAMES, FPS].forEach((v, i) => view.setUint32(i * 4, v, true));
  let at = 16;
  for (let f = 0; f < FRAMES; f++) {
    for (const path of paths) {
      const [x, z, h, foam] = path(f);
      for (let i = 0; i < 25; i++, at += 8) {
        view.setInt16(at, Math.round((x + (i % 5 - 2) * 0.2) * 1000), true);
        view.setInt16(at + 2, Math.round((z + (Math.floor(i / 5) - 2) * 0.2) * 1000), true);
        view.setInt16(at + 4, Math.round(h * 1000), true);
        view.setUint8(at + 6, 255);
        view.setUint8(at + 7, Math.round(foam * 255));
      }
    }
  }
  return buffer;
}

// A sheet of water; when moving, a foaming crest runs shoreward and throws some of it into the air.
function sheet(moving) {
  const paths = [];
  for (let x = -7; x <= 7; x += 1) {
    for (let z = 1; z <= 17; z += 1) {
      paths.push((f) => {
        if (!moving) return [x, z, 0.2, 0.1];
        const crest = 2 + 14 * f / (FRAMES - 1);
        const bump = Math.exp(-((z - crest) ** 2) / 2);
        const thrown = (x + z) % 4 === 0 ? 2 : 1;
        return [x, z + 1.2 * bump, 0.2 + 1.4 * thrown * bump, 0.1 + 0.85 * bump];
      });
    }
  }
  return record(paths);
}

const moving = sheet(true), still = sheet(false);
const wave = extractTide(moving), calm = extractTide(still);

const POINTS = [];
for (let x = 80; x <= 880; x += 50) for (let y = 160; y <= 640; y += 20) POINTS.push([x, y]);

const samples = (field, t) => POINTS.map(([x, y]) => ({ ...field.sample(x, y, t, {}) }));
const speed = (list) => Math.max(...list.map((s) => Math.hypot(s.u, s.v)));

test('a malformed recording is refused', () => {
  const wrongMagic = still.slice(0);
  new DataView(wrongMagic).setUint32(0, 0x12345678, true);
  for (const [name, buffer] of [
    ['empty', new ArrayBuffer(0)],
    ['short header', still.slice(0, 12)],
    ['wrong magic', wrongMagic],
    ['header only', still.slice(0, 16)],
    ['part of a record', still.slice(0, still.byteLength - 3)],
  ]) {
    assert.throws(() => extractTide(buffer), name);
  }
});

test('the profile survives JSON and samples are finite and bounded', () => {
  const direct = tideField(wave);
  const revived = tideField(JSON.parse(JSON.stringify(wave)));
  const out = {};
  assert.equal(direct.sample(480, 400, 3, out), out, 'sample returns out');
  for (const t of [0, 3.3, 7, 12]) {
    const list = samples(direct, t);
    assert.deepEqual(samples(revived, t), list, `t ${t}`);
    for (const s of list) {
      for (const key of ['u', 'v', 'lift', 'foam', 'energy']) assert.ok(Number.isFinite(s[key]), `${key} at ${t}`);
      assert.ok(s.lift >= 0 && s.lift <= 3, `lift ${s.lift}`);
      assert.ok(s.foam >= 0 && s.foam <= 1, `foam ${s.foam}`);
      assert.ok(s.energy >= 0 && s.energy <= 1, `energy ${s.energy}`);
    }
  }
});

test('momentum comes from the recording and changes with time', () => {
  const field = tideField(wave), flat = tideField(calm);
  const early = samples(field, 3), late = samples(field, 8);
  assert.notDeepEqual(late, early, 'the wave has moved');
  assert.ok(speed(early) > 3, `moving water has momentum: ${speed(early)}`);
  assert.ok(Math.max(...early.map((s) => s.v), ...late.map((s) => s.v)) > 1, 'shorewards is +v');
  for (const t of [3, 8]) assert.ok(speed(samples(flat, t)) < 1.5, 'still water has none');
});

test('spray is bounded, stable and repeatable', () => {
  const field = tideField(wave);
  const spray = (t) => {
    const list = [];
    field.spray(t, (...p) => list.push(p));
    return list;
  };
  let total = 0;
  for (let t = 0; t <= 12; t += 1) {
    const list = spray(t);
    total += list.length;
    assert.ok(list.length <= CAP);
    for (const p of list) {
      assert.ok(p.slice(0, 6).every(Number.isFinite), `${p}`);
      assert.ok(p[4] >= 0 && p[4] <= 1, `alpha ${p[4]}`);
      assert.ok(p[5] >= 0 && p[5] <= 1, `key ${p[5]}`);
    }
  }
  assert.ok(total > 0, 'a breaking wave throws spray');
  const first = spray(6);
  spray(2);
  assert.deepEqual(spray(6), first);
});

// A draw's marks as a count and a digest, checked as they arrive: no stroke list is held.
function strokes(draw, t, edition) {
  const hash = createHash('sha1');
  let n = 0, finite = true;
  draw(t, { edition, foam: 1, motion: 1 }, (...args) => {
    const dab = args.slice(0, 10);
    n++;
    finite &&= dab.every((v) => v === undefined || Number.isFinite(v));
    hash.update(`${dab.join(',')};`);
  });
  const name = `${NAMES[edition]} at ${t}`;
  assert.ok(n > 0, `${name} paints`);
  assert.ok(n <= CAP, `${name}: ${n} strokes`);
  assert.ok(finite, `${name} is finite`);
  return hash.digest('hex');
}

const five = studies(art, wave);

// Every edition with its draw: 0..4 from studies.js, Curls from curls.js.
const editions = (profile) => {
  const draw = studies(art, profile).draw;
  return [draw, draw, draw, draw, draw, curls(art, profile)];
};

test('each edition seeks across the duration without history or chance', () => {
  const draws = editions(wave);
  const again = editions(JSON.parse(JSON.stringify(wave)));
  NAMES.forEach((name, edition) => {
    for (const t of [0, 12]) strokes(draws[edition], t, edition);
    const first = strokes(draws[edition], 4, edition);
    assert.notEqual(strokes(draws[edition], 8, edition), first, `${name}: moves`);
    assert.equal(strokes(draws[edition], 4, edition), first, `${name}: no history`);
    assert.equal(strokes(again[edition], 4, edition), first, `${name}: no chance`);
  });
});

test('the editions make different marks, from a real recording and a quiet one', () => {
  for (const profile of [wave, calm]) {
    const marks = editions(profile).map((draw, edition) => strokes(draw, 5, edition));
    assert.equal(new Set(marks).size, NAMES.length);
  }
});

test('every edition answers to the recording', () => {
  const real = editions(wave), quiet = editions(calm);
  NAMES.forEach((name, edition) => {
    assert.notEqual(strokes(real[edition], 5, edition), strokes(quiet[edition], 5, edition), name);
  });
});

test('tide hands a full study the whole frame, with its controls clamped', () => {
  let got;
  const painter = tide(art, () => ({
    ocean: true,
    full: true,
    editions: [...five.editions, 'Curls'],
    draw(t, controls, put) {
      got = { t, edition: controls.edition, foam: controls.foam, motion: controls.motion };
      put(100, 200, 4, 0, 2, 10, 20, 30, 1, 0.25);
      put(300, 400, 0, 4, 2, 40, 50, 60, 1, 0.75);
    },
  }));
  assert.equal(painter.frame(2, 'Oil').n, 2, 'only the study paints');
  assert.deepEqual(got, { t: 2, edition: 5, foam: 1, motion: 1 });
  painter.frame(20, 'Oil', { edition: 9, foam: 5, motion: -1 });
  assert.deepEqual(got, { t: 12, edition: 5, foam: 1.4, motion: 0 });
  painter.frame(-1, 'Oil', { edition: -3, foam: 0, motion: 9 });
  assert.deepEqual(got, { t: 0, edition: 0, foam: 0.3, motion: 1.6 });
});

test('tide clamps the edition to the names a full study supplies, defaulting to the last', () => {
  for (const [names, last] of [[['Current'], 0], [five.editions, 4], [[...five.editions, 'Curls'], 5]]) {
    let edition;
    const painter = tide(art, () => ({
      full: true,
      editions: names,
      draw(t, controls) { edition = controls.edition; },
    }));
    for (const [asked, expected] of [[undefined, last], [NaN, last], [9, last], [-3, 0]]) {
      painter.frame(2, 'Oil', { edition: asked });
      assert.equal(edition, expected, `${names.length} editions, asked ${asked}`);
    }
  }
});
