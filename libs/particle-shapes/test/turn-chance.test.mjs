// A TURN'S CHANCE: drawn once, kept, and the same turn again from the same number.
//   node --test libs/particle-shapes/test/turn-chance.test.mjs
// Synthetic dots only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dots, drawTurnChance } from '../src/index.js';
import { pageTurn } from '../src/turn.js';

const MANY = 48;

// A still thing of one entity: a small block of dots about (x, y).
function thing(entity, x, y) {
  const held = dots(MANY);
  held.seen.fill(1);
  held.size.fill(1);
  for (let i = 0; i < MANY; i++) {
    held.x[i] = x + (i % 8) * 0.03;
    held.y[i] = y + Math.floor(i / 8) * 0.03;
    held.id[i] = i;
  }
  return {
    n: MANY,
    home: new Int32Array(MANY).fill(-1),
    place: Int32Array.from({ length: MANY }, (_, i) => i),
    entity: new Int32Array(MANY).fill(entity),
    retold: 0,
    at: () => held,
    was: () => held
  };
}

const from = thing(0, -0.6, -0.2),
  to = thing(1, 0.4, 0.1);
const WIND = { rate: 60, comes: 0, duration: 2, apart: { mode: 'starry', travel: 0.476 } };
const turn = told => pageTurn(from, to, { ...WIND, ...told });

// (the rows given are written over at the next asking: so they are copied)
function placesAt(change, tick) {
  const now = change.at(tick);
  return Object.fromEntries(
    ['x', 'y', 'seen', 'here'].map(prop => [prop, Array.from(now[prop].subarray(0, change.n))])
  );
}

// (the machine's chance, held for the length of a call, and counted)
function withMachine(value, work) {
  const real = Math.random;
  let asked = 0;
  Math.random = () => {
    asked++;
    return value;
  };
  try {
    return { result: work(), asked };
  } finally {
    Math.random = real;
  }
}

test('a fresh chance is one draw from its source, or from the machine when told none', () => {
  let asked = 0;
  assert.equal(
    drawTurnChance(() => {
      asked++;
      return 0.25;
    }),
    250001
  );
  assert.equal(asked, 1);
  assert.equal(drawTurnChance(() => 0), 1);
  for (const none of [undefined, null]) {
    const drawn = withMachine(0.5, () => drawTurnChance(none));
    assert.equal(drawn.result, 500001);
    assert.equal(drawn.asked, 1);
  }
});

test('a page turn draws once from the source it is told', () => {
  let asked = 0;
  const made = turn({
    random: () => {
      asked++;
      return 0.75;
    }
  });
  assert.equal(made.chance, 750001);
  assert.equal(asked, 1);
});

test('a page turn told no source, or null, draws once from the machine', () => {
  for (const told of [{}, { random: null }]) {
    const drawn = withMachine(0.5, () => turn(told));
    assert.equal(drawn.result.chance, 500001);
    assert.equal(drawn.asked, 1);
  }
});

test('a told chance, 0 too, draws nothing and gives the same turn again', () => {
  for (const chance of [0, 7, 910000]) {
    const { result, asked } = withMachine(0.5, () => [turn({ chance }), turn({ chance })]),
      [one, again] = result;
    assert.equal(asked, 0);
    assert.equal(one.chance, chance);
    for (const share of [0, 0.25, 0.5, 0.75, 1]) {
      const tick = Math.round(one.change.lasts * share);
      assert.deepEqual(placesAt(one.change, tick), placesAt(again.change, tick));
    }
  }
});

test('a page turn may not be told both its chance and a source', () => {
  assert.throws(() => turn({ chance: 0, random: () => 0.5 }), /not both/);
});

test('different draws part midflight on the wind, and both settle intact', () => {
  const one = turn({ random: () => 0.1 }).change,
    other = turn({ random: () => 0.9 }).change,
    middle = Math.round(one.lasts / 2),
    [a, b] = [placesAt(one, middle), placesAt(other, middle)];
  assert.ok(
    a.x.some((x, i) => Math.hypot(x - b.x[i], a.y[i] - b.y[i]) > 0.01),
    'the two winds carry no dot differently'
  );
  for (const change of [one, other]) {
    const end = placesAt(change, change.lasts),
      there = to.at(change.lasts);
    let landed = 0;
    for (let row = 0; row < change.n; row++) {
      const place = change.toRow[row];
      if (place < 0) {
        assert.ok(end.seen[row] * end.here[row] < 1e-5, `row ${row} is still seen`);
        continue;
      }
      landed++;
      for (const prop of ['x', 'y', 'seen', 'here'])
        assert.ok(Math.abs(end[prop][row] - there[prop][place]) < 1e-5, `${prop} of row ${row}`);
    }
    assert.equal(landed, MANY);
  }
});
