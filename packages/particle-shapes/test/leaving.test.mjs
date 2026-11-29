// HOW LONG THE PAGE LEFT IS NEEDED (docs/particle-consistency.md, rules 1 and 2).
//   node --test packages/particle-engine/test/leaving.test.mjs
//
// A change asks the thing it set out from until every dot has arrived; and, for where its dots
// were, a stroke's length longer: a dot's way may reach back to before it landed. The change says
// that once ("leaving"), and where its dots are and where they were go by it alike. The show and
// the graphics card read it of the change.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { readInNode } from '../../../playground/demos/book/read.js';
import { bookOf, change, createShow, createStrokes } from '../src/index.js';

const folder = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'src'),
  // (the code of a file, without what it says to a reader)
  codeOf = name =>
    fs
      .readFileSync(path.join(folder, name), 'utf8')
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/\/\/[^\n]*/g, ''),
  written = await readInNode(),
  book = bookOf(written, { rate: 120, budget: 4000 }),
  // (a thing, and how many times each question was asked of it)
  counted = thing => {
    const asked = { at: 0, was: 0 },
      count = name => ({
        value(...all) {
          asked[name]++;
          return thing[name](...all);
        }
      });
    return { asked, thing: Object.create(thing, { at: count('at'), was: count('was') }) };
  };

test('a change says how long it is leaving: until every dot has arrived, and as much longer as is looked back', () => {
  const turn = change(book.picture(7), book.picture(8), { ticks: 90, chance: 4 }, 10);
  assert.equal(turn.leaving(10), true);
  assert.equal(turn.leaving(99), true);
  assert.equal(turn.leaving(100), false, 'every dot has arrived at tick 100');
  assert.equal(turn.leaving(100, 12), true, 'a stroke of 12 ticks still reaches back into it');
  assert.equal(turn.leaving(111, 12), true);
  assert.equal(turn.leaving(112, 12), false);
});

test('once it is no longer leaving, a change asks nothing of the thing it set out from: not where its dots are, and not where they were', () => {
  const from = counted(book.picture(7)),
    turn = change(from.thing, book.picture(8), { ticks: 90, chance: 4, shows: 0.1 }, 0),
    ago = new Float32Array(turn.n).fill(12);
  from.asked.at = from.asked.was = 0;
  turn.at(89);
  turn.was(89, ago);
  assert.ok(from.asked.at > 0 && from.asked.was > 0, 'while it goes, it asks');
  from.asked.at = from.asked.was = 0;
  turn.at(90);
  assert.equal(from.asked.at, 0, 'every dot has arrived, and it asked where the page left is');
  // (a stroke that reaches back to before a dot landed still needs the page left)
  turn.was(95, ago);
  assert.ok(from.asked.was > 0, 'a way that reaches back into the going asked nothing of it');
  from.asked.at = from.asked.was = 0;
  turn.at(102);
  turn.was(102, ago);
  assert.deepEqual(from.asked, { at: 0, was: 0 }, 'twelve ticks after, it still asked');
  // (looked back no way at all, it is done with it the tick every dot has arrived)
  turn.was(90, new Float32Array(turn.n));
  assert.deepEqual(from.asked, { at: 0, was: 0 });
});

test('where its dots were no time ago is where they are: before a turn, through it, and after it is over', () => {
  const turn = change(book.picture(7), book.picture(8), { ticks: 90, chance: 4, shows: 0.1 }, 20),
    none = new Float32Array(turn.n);
  for (const tick of [0, 20, 21, 50, 109, 110, 111, 130, 400]) {
    const now = turn.at(tick),
      x = Float32Array.from(now.x),
      y = Float32Array.from(now.y),
      was = turn.was(tick, none);
    let wrong = 0;
    for (let i = 0; i < turn.n; i++)
      if (Math.abs(was.x[i] - x[i]) > 1e-6 || Math.abs(was.y[i] - y[i]) > 1e-6) wrong++;
    assert.equal(wrong, 0, wrong + ' of ' + turn.n + ' rows were elsewhere, at tick ' + tick);
  }
});

test('nobody else works out when the page left is let go: the show and the card ask the change', () => {
  for (const name of ['show.js', 'card.js', 'card-change.js', 'card-strokes.js', 'change.js'])
    assert.doesNotMatch(codeOf(name), /overAt/, name + ' sums the tap and the length itself');
  assert.doesNotMatch(codeOf('show.js'), /lasts \+/);
  // (and a show lets a turn go on the tick its change says, looked back as far as its strokes do)
  let tail = -1;
  const show = createShow(book, {
      ...{ page: 7, chance: 5, stroke: 0.1 },
      strokes(told) {
        tail = told.tail;
        return createStrokes(told);
      }
    }),
    { change: turn } = show.tap(8, 0);
  let last = -1;
  for (let tick = 0; tick < turn.lasts + 200; tick++) if (turn.leaving(tick, tail)) last = tick;
  assert.ok(tail > 0 && last === turn.lasts + tail - 1);
  assert.ok(show.shown(last) === turn, 'it let the turn go while it was still leaving');
  assert.ok(show.shown(last + 1) === turn.to, 'it kept the turn after it had left');
  assert.equal(show.turning(last + 1), null);
});
