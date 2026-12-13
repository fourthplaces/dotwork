// Grouped stalks (examples/living-painting/stems.js). Synthetic pictures only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { pictureField } from '../examples/living-painting/picture-field.js';
import { passingBreeze } from '../examples/living-painting/passing-breeze.js';
import { groupedStalks } from '../examples/living-painting/stems.js';

const MEADOW = new Uint8Array(480 * 360 * 3);
for (let y = 0; y < 360; y++)
  for (let x = 0; x < 480; x++) MEADOW.set(y * 2 < 430 ? [100, 170, 230] : [200, 170, 70], (y * 480 + x) * 3);

const BREEZE = { crossing: 6, period: 13, strength: 1 };
const STEM = [420, 700, 450, 630, 540, 570];
const SPEC = { kind: 'grass', line: 0.6, grassEdge: [[0, 500], [960, 500]], breeze: BREEZE };
const wind = passingBreeze(BREEZE);
const copy = f => ({ n: f.n, path: f.path.slice(0, f.n * 6) });
// (page px of the middle of row i)
const mx = (f, i) => f.path[i * 6 + 2] * 400 + 480, my = (f, i) => f.path[i * 6 + 3] * 400 + 360;

test('the hold is whole by the head, feathered outward, and gone at the root', () => {
  const { bind } = groupedStalks([STEM], wind);
  // (across the middle of the head: unit normal of joint to tip)
  const d = Math.hypot(90, -60), at = off => bind(495 + (60 / d) * off, 600 + (90 / d) * off)?.weight ?? 0;
  assert.ok(at(0) > 0.999 && at(15) > 0.999);
  assert.ok(at(29) > 0.3 && at(29) < 0.7);
  assert.equal(at(43), 0);
  for (let off = 1; off < 45; off++) assert.ok(at(off) <= at(off - 1) && at(off - 1) - at(off) < 0.08);
  assert.equal(bind(420, 700), null);
});

test('the tip follows the joint, rightward and down, by a few pixels', () => {
  // (a tip well above its joint, which the slanting front alone would reach first)
  for (const stem of [STEM, [450, 700, 460, 600, 465, 400]]) {
    const stalks = groupedStalks([stem], wind), start = wind.arrival(stem[2], stem[3]) - 3,
      joint = { x: 0, y: 0 }, tip = { x: 0, y: 0 };
    let jointAt = null, tipAt = null, most = 0, down = 0;
    for (let t = start; t < start + 6; t += 0.02) {
      stalks.begin(t, 1, () => 0);
      stalks.shift(0, 1, 0.5, joint);
      stalks.shift(0, 1, 1, tip);
      if (jointAt === null && joint.x > 1.4) jointAt = t;
      if (tipAt === null && tip.x > 4) tipAt = t;
      most = Math.max(most, tip.x);
      down = Math.max(down, tip.y);
    }
    assert.ok(jointAt !== null && tipAt > jointAt, `joint ${jointAt}, tip ${tipAt}`);
    assert.ok(most > 7 && most <= 9.01, `right ${most}`);
    assert.ok(down >= 3 && down <= 5, `down ${down}`);
    stalks.begin(start, 0, () => 0);
    assert.ok(Math.abs(stalks.shift(0, 1, 1, tip).x) <= 1 && tip.y === 0);
  }
});

test('only marks near a stalk in the grass move; dots agree and seeking repeats', () => {
  const plain = pictureField(MEADOW, SPEC), held = pictureField(MEADOW, { ...SPEC, stems: [STEM] }),
    t = wind.arrival(540, 570) + 0.5, a = copy(plain.frame(t)), b = copy(held.frame(t));
  assert.equal(a.n, b.n);
  assert.deepEqual(held.homes.x, plain.homes.x);
  const { bind } = groupedStalks([STEM], wind);
  let near = 0, carried = 0;
  for (let i = 0; i < a.n; i++) {
    const x = held.homes.x[i], y = held.homes.y[i];
    if (y < 500 || !bind(x, y)) {
      for (let k = i * 6; k < i * 6 + 6; k++) assert.equal(b.path[k], a.path[k]);
    } else if (Math.hypot(x - 540, y - 570) < 14) {
      near++;
      carried += mx(b, i) - x;
    }
  }
  assert.ok(near > 10);
  // (all but the tiny turn each dab has of its own)
  assert.ok(carried / near > 5 && carried / near < 10, `carried ${carried / near}`);
  const dots = held.frame(t, true);
  for (let i = 0; i < b.n; i++)
    if (bind(held.homes.x[i], held.homes.y[i])) {
      assert.ok(Math.abs(dots.now.x[i] * 400 + 480 - mx(b, i)) < 0.01);
      assert.ok(Math.abs(dots.now.y[i] * 400 + 360 - my(b, i)) < 0.01);
    }
  held.frame(t + 7);
  assert.deepEqual(copy(held.frame(t)), b);
});
