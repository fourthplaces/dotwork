// A THING THAT IS TURNED ANOTHER WAY IN THE NEXT STATE GOES ROUND (src/line.js, "rounded").
//   node --test packages/particle-engine/test/round.test.mjs
//
// Craig: "if I want to change the XYZ coordinates or the rotation of an object ... like a 3D
// rotation." And of one idea, not two: each part of how a thing stands (where, which way, how
// big) is a number that goes from one state to the next. "Right, that's exactly right."
//
// Measured before this was built: a thing turned half round in the plane of its painting, each
// dot going straight to its new place, shrank to a point half way. Now its turn goes round.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf, BOOK_NUMBERS } from '../src/book.js';
import { change } from '../src/change.js';
import { PAGE } from '../src/page.js';

const RATE = 60,
  TICKS = 120,
  HALF = Math.PI,
  near = (a, b, what, by = 1e-4) =>
    assert.ok(Math.abs(a - b) <= by, what + ': ' + a + ', and it should be ' + b);
// A painting made by hand, 100 across and 50 down: a ring of dots about its middle, and one out
// to the right.
const ring = Array.from({ length: 24 }, (_, k) => [
    50 + 40 * Math.cos((k * Math.PI) / 12),
    25 + 20 * Math.sin((k * Math.PI) / 12)
  ]),
  painting = {
    ...{ picture: 'by hand', width: 100, height: 50, painted: 0.5, palette: ['#ff0000'] },
    x: Float32Array.from(ring, dot => dot[0]),
    y: Float32Array.from(ring, dot => dot[1]),
    c: new Uint8Array(ring.length)
  };
// A book of one thing, as it stands in each of some states; and the change from the first to
// the second, each dot going evenly, all together.
const bookWith = (stands, form = {}) =>
    bookOf(
      {
        book: {
          entities: { it: { dots: 24, forms: { painted: { painting: 'p', ...form } } } },
          scenes: stands.map(it => ({ holds: { it: { size: 0.5, ...it } } }))
        },
        paintingNamed: () => painting
      },
      { rate: RATE, budget: 48000 }
    ),
  turnOf = (book, from = 0, to = 1) =>
    change(book.picture(from), book.picture(to), { ticks: TICKS, ease: 'linear' }, 0),
  // (every dot of a thing at a tick: [across, down, deep])
  dotsAt = (thing, tick) => {
    const d = thing.at(tick),
      out = [];
    for (let i = 0; i < d.id.length; i++) if (d.id[i] >= 0) out.push([d.x[i], d.y[i], d.z[i]]);
    return out;
  },
  // (how far each is from a place, across and down and deep)
  outFrom = (places, middle) =>
    places.map(([x, y, z]) => Math.hypot(x - middle[0], y - middle[1], z - (middle[2] || 0)));

test('turned half round in the plane of its painting, a thing comes round: no dot is nearer its middle on the way than it was', () => {
  const book = bookWith([{}, { turn: { axis: 'depth', angle: HALF } }]),
    turn = turnOf(book),
    kinds = new Set(Array.from({ length: turn.n }, (_, i) => turn.kindOf(i)));
  assert.deepEqual([...kinds], ['same'], 'it is the same thing: every dot is carried');
  const was = outFrom(dotsAt(turn, 0), [0, 0]);
  for (const tick of [30, 60, 90]) {
    const now = dotsAt(turn, tick);
    outFrom(now, [0, 0]).forEach((far, i) =>
      near(far, was[i], 'tick ' + tick + ', dot ' + i, 0.02)
    );
  }
  // (half way, each dot is a quarter round from where it was: what was to the right is below,
  // or above. Which, is the short way's to say, and a half turn has two.)
  const [x0, y0] = dotsAt(turn, 0)[0],
    [x1, y1] = dotsAt(turn, 60)[0];
  near(Math.abs(x1), Math.abs(y0), 'a quarter round, across', 0.02);
  near(Math.abs(y1), Math.abs(x0), 'a quarter round, down', 0.02);
  // (and it lands where the next state has it)
  const landed = dotsAt(turn, TICKS),
    there = dotsAt(book.picture(1), TICKS);
  landed.forEach((dot, i) => dot.forEach((far, k) => near(far, there[i][k], 'landed, dot ' + i)));
});

test('turned like a door, it swings through depth: half way a dot is as far from the hinge line as it was, and deep', () => {
  const book = bookWith([{}, { turn: { axis: 'upright', angle: HALF / 2 } }]),
    turn = turnOf(book),
    was = dotsAt(turn, 0),
    half = dotsAt(turn, 60);
  half.forEach(([x, y, z], i) => {
    const out = Math.hypot(x, z / BOOK_NUMBERS.apart);
    near(out, Math.abs(was[i][0]), 'dot ' + i + ', from the hinge', 0.03);
    near(y, was[i][1], 'dot ' + i + ', down', 0.02);
  });
  const deepest = Math.max(...half.map(dot => Math.abs(dot[2])));
  assert.ok(deepest > 0.2, 'it goes through depth: ' + deepest);
});

test('it goes round about its middle while its middle goes straight, and it grows as it goes: place, turn and size together', () => {
  const book = bookWith([
      { at: [-0.25, 0] },
      { at: [0.25, 0.1], size: 1, depth: 0.2, turn: { axis: 'depth', angle: HALF / 2 } }
    ]),
    turn = turnOf(book),
    wide = PAGE.wide,
    middle = [0, 0.05 * wide, 0.1 * wide * BOOK_NUMBERS.apart],
    was = outFrom(dotsAt(turn, 0), [-0.25 * wide, 0]),
    half = outFrom(dotsAt(turn, 60), middle);
  // (half way it is half way between its two sizes: one and a half times as big as it was)
  half.forEach((far, i) => near(far, was[i] * 1.5, 'dot ' + i + ', from its middle', 0.03));
});

test('what goes on of itself goes on through the change: a thing that spins is still spinning half way, and no dot leaps', () => {
  const book = bookWith(
      [{}, { at: [0.2, 0], turn: { axis: 'across', angle: 0.9 } }],
      { spin: { duration: 3 } }
    ),
    turn = turnOf(book);
  let before = dotsAt(turn, 0),
    most = 0;
  for (let tick = 1; tick <= TICKS + 10; tick++) {
    const now = dotsAt(turn, tick);
    now.forEach((dot, i) => {
      most = Math.max(most, Math.hypot(dot[0] - before[i][0], dot[1] - before[i][1]));
    });
    before = now;
  }
  assert.ok(most < 0.05, 'the most a dot moved in a tick: ' + most);
  assert.ok(most > 0.005, 'and it does move: ' + most);
});

test('a thing turned the same way in both states goes the straight way, as it always did: to the bit', () => {
  const lean = { axis: 'across', angle: 0.6 },
    book = bookWith([{ turn: lean }, { turn: lean, at: [0.3, 0.1], size: 0.8 }]),
    turn = turnOf(book),
    [from, to] = [dotsAt(book.picture(0), 60), dotsAt(book.picture(1), 60)];
  dotsAt(turn, 60).forEach((dot, i) =>
    dot.forEach((far, k) =>
      assert.equal(far, Math.fround(from[i][k] + (to[i][k] - from[i][k]) * Math.fround(0.5)))
    )
  );
});

test('a dot that is carried round came no way of its own: asked where it was, it was where it is', () => {
  const book = bookWith([{}, { turn: { axis: 'depth', angle: HALF } }]),
    turn = turnOf(book),
    now = turn.at(45),
    [x, y] = [now.x.slice(), now.y.slice()],
    was = turn.was(45, new Float32Array(turn.n).fill(6));
  for (let i = 0; i < turn.n; i++) {
    near(was.x[i], x[i], 'dot ' + i + ', across', 1e-6);
    near(was.y[i], y[i], 'dot ' + i + ', down', 1e-6);
  }
});

test('any tick, in any order, the same answer', () => {
  const book = bookWith([{}, { turn: { axis: [1, 1, 0], angle: 2 } }], { spin: { duration: 3 } }),
    turn = turnOf(book),
    first = dotsAt(turn, 77);
  dotsAt(turn, 110);
  dotsAt(turn, 3);
  assert.deepEqual(dotsAt(turn, 77), first);
});
