// The four paint studies (examples/living-painting/paint-studies.js): valid painter styles, full
// painterly and flow-aligned, progressive only on living, over Drift's scene, inputs untouched.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { STYLES, PLAIN, styleOf } from '../src/styles.js';

const before = JSON.stringify(STYLES);
const { PAINT_STUDIES, STUDY_SCENE } = await import('../examples/living-painting/paint-studies.js');
const NAMES = ['fine', 'flowing', 'impasto', 'living'];

test('four studies, each a valid style of only known words', () => {
  assert.deepEqual(Object.keys(PAINT_STUDIES), NAMES);
  for (const k of NAMES) {
    for (const w in PAINT_STUDIES[k]) assert.ok(Object.hasOwn(PLAIN, w), `${k} says ${w}`);
    const s = styleOf(PAINT_STUDIES[k], k);
    for (const w in PLAIN) if (typeof PLAIN[w] === 'number') assert.ok(Number.isFinite(s[w]), `${k}.${w}`);
  }
});

test('shared treatment: painted brush marks, unframed, no glow/trail/twinkle/outlines', () => {
  for (const k of NAMES) {
    const s = PAINT_STUDIES[k];
    assert.equal(s.mark, 'brush'); assert.equal(s.blend, 'paint');
    for (const w of ['framed', 'outlines', 'trail', 'twinkle', 'glow']) assert.equal(s[w], 0, `${k}.${w}`);
    assert.deepEqual([...s.ground], [7, 12, 20]);
    assert.equal(s.pigmentMix, 0.92); assert.equal(s.vivid, 1.18);
  }
});

test('true painterly and motion aligned', () => {
  for (const k of NAMES) {
    const s = PAINT_STUDIES[k];
    assert.ok(s.painterly > 0.3 && s.brushScale > 0, k);
    assert.equal(s.flowOrient, 1); assert.equal(s.depthBrush, 0.66); assert.equal(s.bend, 0.15);
  }
  const p = NAMES.map((k) => PAINT_STUDIES[k].painterly);
  assert.ok(PAINT_STUDIES.fine.painterly < PAINT_STUDIES.impasto.painterly, String(p));
  assert.equal(PAINT_STUDIES.impasto.relief, 1); assert.equal(PAINT_STUDIES.impasto.lightHeight, 0.32);
});

test('progressive (accumulate) only on living', () => {
  for (const k of NAMES) assert.equal(PAINT_STUDIES[k].accumulate, k === 'living' ? 1 : 0, k);
});

test('over Drift scene: flecks and trailScale 3.6', () => {
  assert.deepEqual({ ...STUDY_SCENE }, { flecks: true, trailScale: 3.6 });
});

test('input styles unchanged and studies frozen', () => {
  assert.equal(JSON.stringify(STYLES), before);
  assert.equal(STYLES['oil painting'].accumulate, 1);
  for (const k of NAMES) assert.ok(Object.isFrozen(PAINT_STUDIES[k]));
});
