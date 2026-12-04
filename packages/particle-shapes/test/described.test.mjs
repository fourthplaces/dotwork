/* ============================================================
   THE FORK'S OWN: a painting said in words (described.js), a sum said in words (formula.js), and
   each dot's own motion in space (flows.js).
   ============================================================ */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SHAPES, CANVAS, described } from '../src/described.js';
import { summed } from '../src/formula.js';
import { FLOWS, KINDS, flowKept, flown, flowsTold } from '../src/flows.js';
import { readBook } from '../src/index.js';

const SUMS = {
  curve: { across: '0.9 * cos(tau * t)', down: '0.9 * sin(tau * t)' },
  surface: { across: 'u - 0.5', down: 'v - 0.5', deep: 'sin(tau * u) / 4' }
};
const wordsOf = shape => ({ shape, dots: 800, ...(SUMS[shape] || {}) });

test('every described shape is a painting: the rows a painted one has, each as long', () => {
  for (const shape of Object.keys(SHAPES)) {
    const painting = described(wordsOf(shape));
    assert.equal(painting.width, CANVAS);
    for (const row of ['x', 'y', 'z', 'c', 'a']) assert.equal(painting[row].length, 800, shape);
    assert.ok(
      painting.c.every(c => c >= 0 && c < painting.palette.length),
      shape
    );
    assert.ok(
      painting.x.every(x => x >= 0 && x <= CANVAS) && painting.y.every(y => y >= 0 && y <= CANVAS),
      shape + ' stays on its canvas'
    );
    if (painting.parts)
      assert.ok(
        painting.p.every(p => p >= 0 && p < painting.parts.length),
        shape
      );
  }
});

test('said the same way twice, a shape is the one painting; another seed, another scatter', () => {
  const once = described({ shape: 'galaxy', dots: 500 });
  assert.equal(described({ shape: 'galaxy', dots: 500 }), once);
  assert.notDeepEqual(described({ shape: 'galaxy', dots: 500, seed: 'other' }).x, once.x);
});

test('a description that cannot be made is refused, in words', () => {
  assert.throws(() => described({ shape: 'teapot' }), /nobody has described/);
  assert.throws(() => described({ shape: 'ball', dots: 0 }), /whole number/);
  assert.throws(() => described({ shape: 'ball', colours: ['blue'] }), /colours/);
  assert.throws(() => described({ shape: 'curve', across: 'sin(q)' }), /not known here/);
});

test('a sum is read sign by sign, with the order sums have', () => {
  assert.equal(summed('1 + 2 * 3', [])(), 7);
  assert.equal(summed('-2 ^ 2', [])(), -4);
  assert.equal(summed('2 ^ 3 ^ 2', [])(), 512);
  assert.equal(summed('(1 + 2) * t', ['t'])(4), 12);
  assert.equal(summed('max(u, v) - min(u, v)', ['u', 'v'])(2, 5), 3);
  assert.ok(Math.abs(summed('sin(tau * t)', ['t'])(0.25) - 1) < 1e-12);
  assert.equal(summed(0.5, ['t'])(9), 0.5);
  for (const bad of ['1 +', '2 * (3', 'alert(1)', 't t', 'constructor', '1 ; 2', ''])
    assert.throws(() => summed(bad, ['t']), /sum|read/, bad);
});

test('a book may say a painting in words, and a form its flows', () => {
  const said = {
    entities: {
      knot: {
        forms: {
          a: {
            painting: { shape: 'torus knot', dots: 400 },
            flows: [{ kind: 'torus', duration: 20, ring: 0.3, winds: 2, loops: 3 }]
          }
        }
      }
    },
    scenes: [{ name: 'one', holds: { knot: { size: 0.4 } } }]
  };
  const book = readBook(said, () => null);
  assert.ok(book);
  const bad = structuredClone(said);
  bad.entities.knot.forms.a.flows = [{ kind: 'gallop' }];
  assert.throws(() => readBook(bad, () => null), /must say its kind/);
  bad.entities.knot.forms.a.flows = Array(FLOWS + 1).fill({ kind: 'pulse', far: 0.1, duration: 4 });
  assert.throws(() => readBook(bad, () => null));
});

const wayOf = line => (Array.isArray(line) ? line : { upright: [0, 1, 0], depth: [0, 0, 1] }[line]);
const far = p => Math.hypot(p[0], p[1], p[2]);

test('no flows, or a flow that goes nowhere, leaves a dot where it is', () => {
  const still = flowKept({ kind: 'wander', far: 0, duration: 5 }, wayOf, 'a flow');
  assert.deepEqual(flown([still], [0.3, -0.2, 0.1], 1, 5, 0.4), [0.3, -0.2, 0.1]);
});

test('an orbit keeps a dot as far from its line as it was, and as high', () => {
  const orbit = flowKept({ kind: 'orbit', duration: 10 }, wayOf, 'a flow');
  for (const t of [0, 1.7, 33]) {
    const p = flown([orbit], [0.3, -0.2, 0.1], 1, t, 0.5);
    assert.ok(Math.abs(Math.hypot(p[0], p[2]) - Math.hypot(0.3, 0.1)) < 1e-9);
    assert.ok(Math.abs(p[1] + 0.2) < 1e-9);
  }
  const round = flown([orbit], [0.3, -0.2, 0.1], 1, 10, 0.5);
  assert.ok(far([round[0] - 0.3, round[1] + 0.2, round[2] - 0.1]) < 1e-9, 'round once, and back');
});

test('a flow is worked out with the thing as wide as 1, whatever measure its dots are in', () => {
  const flows = [
    flowKept({ kind: 'wave', far: 0.1, duration: 3 }, wayOf, 'a flow'),
    flowKept({ kind: 'twist', angle: 40, duration: 7 }, wayOf, 'a flow')
  ];
  const small = flown(flows, [0.3, -0.2, 0.1], 1, 2.2, 0.3),
    large = flown(flows, [3, -2, 1], 10, 2.2, 0.3);
  small.forEach((v, i) => assert.ok(Math.abs(v * 10 - large[i]) < 1e-9));
});

test('the card is told each flow as rows of numbers, with room for all of them', () => {
  const told = flowsTold([flowKept({ kind: 'pulse', far: 0.1, duration: 4 }, wayOf, 'a flow')]);
  assert.equal(told.kinds.length, FLOWS);
  assert.equal(told.kinds[0], 6);
  assert.equal(told.kinds[1], 0);
  assert.deepEqual(
    Object.keys(KINDS),
    ['orbit', 'torus', 'wander', 'wave', 'twist', 'pulse', 'swell', 'curl']
  );
});
