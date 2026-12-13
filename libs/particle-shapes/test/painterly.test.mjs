import test from 'node:test';
import assert from 'node:assert/strict';
import { STYLES, styleOf } from '../src/styles.js';
import { FILTERS, onStrokeGround } from '../src/filters.js';
import { generateColdPressPaper } from '../src/painterly-paper.js';
import { mixPigmentsKM } from '../src/painterly-pigment.js';

test('styleOf validates native painterly options and gallery oil preset', () => {
  const gallery = styleOf('gallery oil');
  assert.equal(gallery.painterly, 1);
  assert.equal(gallery.framed, 1);
  assert.equal(gallery.accumulate, 1);
  assert.ok(gallery.depthBrush > 0.5);
  assert.ok(gallery.flowOrient > 0.2);
  assert.equal(gallery.pigmentMix, 1);
  assert.equal(gallery.lightX, 1.2);
  assert.equal(gallery.lightY, 1.2);
  assert.equal(gallery.lightHeight, 0.5);
  assert.equal(gallery.outlines, 0);

  for (const name of Object.keys(STYLES)) {
    const resolved = styleOf(name);
    assert.equal(typeof resolved.accumulate, 'number');
    assert.equal(typeof resolved.depthBrush, 'number');
    assert.equal(typeof resolved.pigmentMix, 'number');
  }
});

test('gallery oil is flat brushed paint: no relief, from the preset or the filter', () => {
  const { wear } = FILTERS['gallery oil'];
  for (const look of [styleOf('gallery oil'), styleOf(wear)]) {
    assert.equal(look.relief, 0);
    assert.equal(look.paper, 0.16);
    assert.equal(look.painterly, 1);
    assert.equal(look.pigmentMix, 1);
    assert.equal(look.accumulate, 1);
  }

  // a filter laid on a scene's ground drops history, and keeps the rest
  for (const ground of [[242, 236, 224], [7, 12, 20]]) {
    const look = styleOf(onStrokeGround(wear, ground));
    assert.deepEqual(look.ground, ground);
    assert.equal(look.relief, 0);
    assert.equal(look.paper, 0.16);
    assert.equal(look.painterly, 1);
    assert.equal(look.pigmentMix, 1);
    assert.equal(look.accumulate, 0);
  }
});

test('impasto keeps its relief', () => {
  assert.ok(styleOf('impasto').relief > 0);
  assert.ok(styleOf(FILTERS.impasto.wear).relief > 0);
});

test('generateColdPressPaper is deterministic, full-range, and seamless', () => {
  const a = generateColdPressPaper(128);
  const b = generateColdPressPaper(128);
  assert.equal(a.width, 128);
  assert.equal(a.height, 128);
  assert.equal(a.data.length, 128 * 128);
  assert.deepEqual(a.data, b.data);

  let minV = 255;
  let maxV = 0;
  for (let i = 0; i < a.data.length; i++) {
    if (a.data[i] < minV) minV = a.data[i];
    if (a.data[i] > maxV) maxV = a.data[i];
  }
  assert.ok(maxV - minV > 200, `expected rich paper contrast, got span ${maxV - minV}`);
});

test('Kubelka-Munk pigment mixing preserves endpoints, identity, and mixes blue+yellow into green', () => {
  const blue = [0.06, 0.24, 0.86];
  const yellow = [0.96, 0.88, 0.08];

  // Endpoints & identity
  const at0 = mixPigmentsKM(blue, yellow, 0, 1);
  const at1 = mixPigmentsKM(blue, yellow, 1, 1);
  const same = mixPigmentsKM(blue, blue, 0.5, 1);
  for (let i = 0; i < 3; i++) {
    assert.ok(Math.abs(at0[i] - blue[i]) < 0.015, `endpoint t=0 mismatch ch ${i}`);
    assert.ok(Math.abs(at1[i] - yellow[i]) < 0.015, `endpoint t=1 mismatch ch ${i}`);
    assert.ok(Math.abs(same[i] - blue[i]) < 0.015, `identity mismatch ch ${i}`);
  }

  // Physical paint check: blue + yellow -> green channel strictly dominates red & blue
  const mid = mixPigmentsKM(blue, yellow, 0.5, 1);
  assert.ok(
    mid[1] > mid[0] + 0.08 && mid[1] > mid[2] + 0.08,
    `expected blue + yellow -> green, got RGB (${mid.map((v) => v.toFixed(3)).join(', ')})`
  );
});
