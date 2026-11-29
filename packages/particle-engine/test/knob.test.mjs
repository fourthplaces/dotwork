// ONE KNOB AND ONE CLOCK (docs/particle-consistency.md, rules 7, 8 and 10).
//   node --test packages/particle-engine/test/knob.test.mjs
//
// Whatever may be turned while it plays is turned one way, set(name, value), and is looked over;
// whoever would then say otherwise says so. Seconds are made ticks by one sum. And "not said" is
// one thing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { readInNode } from '../../../playground/demos/book/read.js';
import { bookOf } from '../src/book.js';
import { createShow } from '../src/show.js';
import { createStrokes } from '../src/strokes.js';
import { pageTurn } from '../src/turn.js';
import { dots } from '../src/dots.js';
import { STREAK, ticksIn } from '../src/clock.js';
import { HELD_NUMBERS } from '../src/held.js';
import { NOT_SAID } from '../src/told.js';
import { SAYS } from '../src/said.js';
import { between, still } from './shared.mjs';

const folder = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'src'),
  files = fs.readdirSync(folder).filter(name => name.endsWith('.js')),
  // (the code of a file, without what it says to a reader)
  codeOf = name =>
    fs
      .readFileSync(path.join(folder, name), 'utf8')
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/\/\/[^\n]*/g, ''),
  RATE = 120,
  written = await readInNode(),
  aBook = () => bookOf(written, { rate: RATE, budget: 4000 });

test('whatever has knobs is turned one way, set(name, value): nothing in the engine is turned by writing on it', () => {
  for (const name of files)
    assert.doesNotMatch(codeOf(name), /\bset \w+\(/, name + ' has a knob turned by writing on it');
  const book = aBook(),
    show = createShow(book, { chance: 3 });
  show.tap(1, 0);
  const things = {
    'A book': book,
    'A picture': book.picture(0).made.things[0],
    'A line': between(still(dots(2)), still(dots(2)), { ticks: 10 }, 0),
    'A change': show.last(0).change,
    'The strokes': createStrokes({ tail: 4 }),
    'A show': show
  };
  for (const [whose, thing] of Object.entries(things)) {
    assert.equal(typeof thing.set, 'function', whose + ' has no set');
    assert.throws(
      () => thing.set('knob', 1),
      new RegExp(whose + ' has nothing to turn called knob'),
      whose
    );
  }
});

test('a knob is looked over when it is turned, as when it is first told: "a dot comes in -3 seconds" is refused', () => {
  assert.throws(() => bookOf(written, { rate: RATE, comes: -3 }), /how long a dot comes/);
  assert.throws(() => bookOf(written, { rate: RATE, motion: 'far' }), /motion/);
  const book = aBook(),
    show = createShow(book, { chance: 3 }),
    strokes = createStrokes({ tail: 4 });
  show.tap(1, 0);
  const change = show.last(0).change,
    refused = [
      [book, 'comes', -3],
      [book, 'comes', 'soon'],
      [book, 'motion', -1],
      [book.picture(0).made.things[0], 'comes', -3],
      [book.picture(0).made.things[0], 'motion', NaN],
      [change, 'brush', -1],
      [strokes, 'tail', -1],
      [strokes, 'tail', 'long'],
      [show, 'stroke', -0.1],
      [show, 'duration', -5],
      [show, 'river', 'no such river']
    ];
  for (const [thing, name, value] of refused)
    assert.throws(() => thing.set(name, value), Error, name + ' took ' + value);
  // (and what was refused was not taken)
  assert.equal(book.comes, aBook().comes);
  assert.equal(book.motion, 1);
  assert.equal(strokes.tail, 4);
});

test('whoever would now say otherwise says so: a picture is retold when how long a dot comes or its motion is turned, and so is the page it is of', () => {
  const book = aBook(),
    page = book.picture(8),
    [picture] = page.made.things;
  page.at(100);
  assert.equal(page.retold, 0, 'asked, it is not retold');
  let was = page.retold;
  for (const [name, to] of [
    ['motion', 2],
    ['comes', 0.5]
  ]) {
    book.set(name, to);
    assert.equal(picture.made[name], to, 'every picture of the book is told its ' + name);
    assert.notEqual(page.retold, was, 'the book turned its ' + name + ' and its page did not say');
    was = page.retold;
  }
  const own = picture.retold;
  picture.set('motion', 1);
  assert.equal(picture.retold, own + 1);
  // (a change's brush is what its travelling dots say: turned, the change is retold)
  const show = createShow(book, { chance: 3 });
  show.tap(1, 0);
  const { change } = show.last(0),
    before = change.retold;
  change.set('brush', 30);
  assert.notEqual(change.retold, before);
});

test('seconds are made ticks by one sum, in clock.js: whole ticks, never fewer than reach that far, and none is none', () => {
  assert.equal(ticksIn(0.1, 120), 12);
  assert.equal(ticksIn(Math.fround(0.1), 120), 12, 'a tenth kept a little long is still 12');
  assert.equal(ticksIn(0.3, 120), 36);
  assert.equal(ticksIn(5, 60), 300);
  assert.equal(ticksIn(0.004, 120), 1, 'a very short time is not rounded away');
  assert.equal(ticksIn(0.104, 120), 13);
  assert.ok(Object.is(ticksIn(0, 120), 0));
  // (no other file multiplies seconds by a rate and rounds)
  for (const name of files) {
    if (name === 'clock.js') continue;
    assert.doesNotMatch(
      codeOf(name),
      /Math\.(round|ceil|floor)\([^()]*\*\s*(\w+\.)?rate\b/,
      name + ' makes seconds ticks by a sum of its own'
    );
  }
  // (and a turn's times are that sum's)
  const book = aBook(),
    turn = pageTurn(book.picture(0), book.picture(1), {
      ...{ rate: RATE, comes: book.comes, chance: 3 },
      ...{ duration: 1.004, stroke: 0.004 }
    });
  assert.equal(turn.change.lasts, 121);
  assert.equal(turn.change.brush, 1);
});

test('how long a streak is when nobody says is said once: a brush and a stroke are the same tenth of a second', () => {
  assert.equal(STREAK, 0.1);
  assert.equal(HELD_NUMBERS.brush, STREAK);
  assert.equal(createShow(aBook()).settings.stroke, STREAK);
  for (const name of ['held.js', 'show.js'])
    assert.doesNotMatch(codeOf(name), /\b0\.1\b/, name + ' types the tenth again');
});

test('"not said" is one thing: nothing. What must be told settles nothing; and no word of the book settles no, or a list of none', () => {
  assert.equal(NOT_SAID, undefined);
  for (const name of files)
    if (name !== 'told.js')
      assert.doesNotMatch(codeOf(name), /const NOT_\w+ =/, name + ' has a sign of its own');
  const book = aBook();
  assert.throws(() => bookOf(written, {}), /rate/);
  assert.throws(() => createStrokes(), /must be told how long a stroke is/);
  assert.throws(
    () => pageTurn(book.picture(0), book.picture(1), { comes: 1 }),
    /must be told its rate/
  );
  assert.throws(
    () => pageTurn(book.picture(0), book.picture(1), { rate: RATE }),
    /must be told how long a dot comes/
  );
  for (const [kind, words] of Object.entries(SAYS))
    for (const [word, settled] of Object.entries(words)) {
      const none = settled === false || (Array.isArray(settled) && !settled.length);
      assert.ok(!none, 'the ' + word + ' of a ' + kind + ' settles ' + JSON.stringify(settled));
    }
  assert.equal(SAYS.arrow.reach, NOT_SAID, 'an arrow that says no reach has none: it reaches all');
});
