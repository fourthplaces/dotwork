// A NAME LASTS EXACTLY AS LONG AS IT IS THE SAME DOT. These are held on small books made by hand.
// Each was found by a reader who did not build the engine (docs/particle-architecture.md, "What
// the reviewer found"): a dot that kept its name across a jump; a dot that was there and named as
// no dot; and two entities taken for one.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf } from '../src/book.js';
import { change } from '../src/change.js';
import { PAGE } from '../src/page.js';
import { leaning } from './shared.mjs';

// (A place is said in shares of the width of what holds it, from its middle. These were written
// in the page's own measure, and say the same places: so each is a share of the page's width.)
const W = PAGE.wide;

// A painting of one dot, in its middle.
const painting = {
  picture: 'by hand',
  width: 100,
  height: 100,
  painted: 1,
  palette: ['#ff0000'],
  x: [50],
  y: [50],
  c: [0]
};
// A book of one entity of one dot, in one form, placed as each scene says.
const bookWith = (form, placings = [{}]) =>
  bookOf(
    {
      paintingNamed: () => painting,
      book: {
        entities: { it: { dots: 1, forms: { one: { painting: 'p', ...form } } } },
        scenes: placings.map(it => ({ holds: { it } }))
      }
    },
    { rate: 60, budget: 48000 }
  );
// The most a dot that keeps its name, and can be seen, moves from one moment to the next, over a
// change looked at so finely.
const mostMoved = (turn, from, to, step) => {
  let most = 0,
    was = null;
  for (let tick = from; tick <= to; tick += step) {
    const d = turn.at(tick),
      now = [];
    for (let i = 0; i < d.id.length; i++)
      now.push({ id: d.id[i], x: d.x[i], y: d.y[i], shown: d.seen[i] * d.here[i] });
    if (was)
      now.forEach((dot, i) => {
        const before = was[i];
        if (dot.id < 0 || dot.id !== before.id || Math.min(dot.shown, before.shown) < 0.02) return;
        most = Math.max(most, Math.hypot(dot.x - before.x, dot.y - before.y));
      });
    was = now;
  }
  return most;
};

test('a dot that keeps its name does not jump: paint on a line, changed from upright to leaning back, runs its line in another time, and is not taken for the same dot', () => {
  const book = bookWith({ arrows: [{ path: [[0, -0.5], [0, 0.5]], speed: 1 / W }] }, [
      {},
      leaning(0.75 / W, -0.75 / W, 1)
    ]),
    [upright, lying] = [book.picture(0), book.picture(1)],
    turn = change(upright, lying, { ticks: 240 }, 0);
  // (a tick is a sixtieth of a second, and its paint runs its whole line in a little over one:
  // looked at every twentieth of a tick, a dot that runs goes a hundredth of the page at the most)
  const most = mostMoved(turn, 0, 240, 0.05);
  assert.ok(most < 0.05, 'the most a seen dot moved under one name: ' + most);
});

test('a dot that keeps its name does not jump: a thing that goes round, changed to another size, is the same dots going round', () => {
  const runs = { by: [1.3, 0], speed: 1 / W, round: true },
    book = bookWith({ runs }, [{ size: 1 }, { size: 2 }]),
    turn = change(book.picture(0), book.picture(1), { ticks: 240 }, 0);
  const most = mostMoved(turn, 0, 240, 0.05);
  assert.ok(most < 0.05, 'the most a seen dot moved under one name: ' + most);
});

test('the same thing placed the same way is still the same dots: upright on two pages, its running paint keeps its names through a change', () => {
  const book = bookWith({ arrows: [{ path: [[0, -0.5], [0, 0.5]], speed: 1 / W }] }, [
      { at: [-0.125, 0] },
      { at: [0.125, 0], depth: 0.5 / W }
    ]),
    turn = change(book.picture(0), book.picture(1), { ticks: 240 }, 0);
  assert.equal(turn.kindOf(0), 'same');
  assert.ok(mostMoved(turn, 0, 240, 0.05) < 0.05);
});

test('a dot that is there has a name, at a moment before the first as well: no round is named as no dot, and each round has its own name', () => {
  const book = bookWith({ arrows: [{ path: [[-0.5, 0], [0.5, 0]], speed: 1 / W }] }),
    picture = book.picture(0),
    names = new Set();
  for (const tick of [-400, -300, -180, -90, 0, 90, 180, 300]) {
    const d = picture.at(tick);
    if (!(d.seen[0] > 0)) continue;
    assert.ok(d.id[0] >= 0, 'at tick ' + tick + ' it is there, and named ' + d.id[0]);
    names.add(d.id[0]);
  }
  assert.ok(names.size >= 5, 'rounds apart have names apart: ' + [...names]);
});

test('two entities are two, whatever their names are made of: no name can be taken for another', () => {
  const book = bookOf(
    {
      paintingNamed: () => painting,
      book: {
        entities: {
          a: { dots: 1, forms: { 'a|a|one': { painting: 'p' } } },
          'a|a': { dots: 1, forms: { one: { painting: 'p' } } }
        },
        scenes: [{ holds: { a: { at: [-1 / W, 0] }, 'a|a': { at: [1 / W, 0] } } }]
      }
    },
    { rate: 60 }
  );
  assert.equal(book.picture(0).made.things.length, 2);
  assert.equal(book.picture(0).n, 2);
});
