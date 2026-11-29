// THE MANNER OF A CHANGE IS SAID, AND NOT BUILT IN.
//   node --test packages/particle-engine/test/manner.test.mjs
//
// Craig, 28 November (docs/particle-ledger.md, 11.68): "I want to make sure that everything is
// addressable and in a way that's elegant." A review had found that every change of state went as
// a page turn does: five seconds, by a river, its paint dimmed on the way. Right for a page; not
// for a boat moved on at a word. So a book names its manners of change, once, as it names its
// forms; a scene says which brings it on; a tap may say one too; and the nearest said holds.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readBook, bookOf, createShow, PLAIN } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { sameChance } from './shared.mjs';

const written = await readInNode(),
  RATE = 60,
  small = (more = {}) => ({
    entities: written.book.entities,
    changes: {
      page: { duration: 4, river: 'swirl', shows: 0.1 },
      nudge: { duration: 0.5, shows: 1, keeps: 0 }
    },
    scenes: [
      { name: 'open sea', wide: 0.9, holds: { wave_near: { at: [0, 0.2] } } },
      { name: 'a boat', after: 'open sea', holds: { boat: { at: [-0.3, 0.1], size: 0.3 } } },
      { name: 'on', after: 'a boat', change: 'nudge', holds: { boat: { at: [0.1, 0.1] } } },
      { name: 'night', change: { duration: 2 }, holds: { sky: {} } }
    ],
    ...more
  }),
  read = (more, say = () => {}) => {
    const said = small(more);
    say(said);
    return readBook(said, written.paintingNamed);
  },
  showOf = (more, told = {}) => {
    const book = bookOf({ ...written, book: small(more) }, { rate: RATE, budget: 3000 });
    return { book, show: createShow(book, { page: 0, random: sameChance(5), ...told }) };
  };

test('a book names its manners of change, and a scene says one by its name, or its words outright: only what is said', () => {
  const scenes = read().scenes.map(scene => scene.change);
  assert.deepEqual(scenes, [{}, {}, { duration: 0.5, shows: 1, keeps: 0 }, { duration: 2 }]);
});

test('the book may say a manner for every scene: a scene still says only its own words, and whoever shows the book lays them over the book\'s', () => {
  const said = read({ change: 'page' });
  assert.deepEqual(said.change, { duration: 4, river: 'swirl', shows: 0.1 });
  assert.deepEqual(said.scenes[2].change, { duration: 0.5, shows: 1, keeps: 0 });
  const { show } = showOf({ change: 'page' }),
    paged = show.tap('a boat', 10),
    nudged = show.tap('on', 1000),
    night = show.tap('night', 2000);
  assert.equal(paged.change.lasts, 240);
  assert.deepEqual([paged.told.river, paged.told.shows], ['swirl', 0.1]);
  assert.deepEqual([nudged.change.lasts, nudged.told.river, nudged.told.shows], [30, 'swirl', 1]);
  assert.deepEqual([night.change.lasts, night.told.shows], [120, 0.1]);
  // (and a hand on the show's knob is nearer than the book's own, though not than a scene's)
  const { show: turned } = showOf({ change: 'page' }, { duration: 1 });
  assert.equal(turned.tap('a boat', 10).change.lasts, 60);
  assert.equal(turned.tap('on', 1000).change.lasts, 30);
});

test('a manner nobody named is refused, and so is a word a manner has not, or one out of its range', () => {
  const refused = (say, why) => assert.throws(() => read({}, say), why);
  refused(said => (said.scenes[1].change = 'leap'), /Scene 2.*not named: leap/);
  assert.throws(() => read({ change: 'leap' }), /The book.*not named: leap/);
  refused(said => (said.changes.nudge.speed = 2), /nudge.*nothing called speed/);
  refused(said => (said.changes.nudge.shows = 2), /nudge.*shows.*from 0 to 1/);
  refused(said => (said.changes.nudge.duration = 0), /nudge.*duration in seconds/);
  assert.throws(() => read({ changes: 'quick' }), /names its manners of change/);
});

test('a show changes in the manner said for the scene it goes to; where nothing is said, in its own', () => {
  const { show } = showOf(),
    plain = show.tap('a boat', 10),
    nudged = show.tap('on', 1000),
    night = show.tap('night', 2000);
  assert.equal(plain.change.lasts, Math.round(PLAIN.duration * RATE));
  assert.equal(plain.told.shows, PLAIN.shows);
  assert.equal(nudged.change.lasts, 30);
  assert.equal(nudged.told.shows, 1);
  assert.equal(nudged.told.keeps, 0);
  assert.equal(night.change.lasts, 120);
  assert.equal(night.told.shows, PLAIN.shows, 'what it does not say is the show\'s own');
});

// (Measured before this was written, and not as was first thought: a thing carried whole was
// never dimmed, by any manner. Only paint that becomes other paint, or hers in another form, is.)
test('a thing carried whole to another place is in full sight all the way, in any manner; paint that becomes other paint is as seen as the manner says', () => {
  const leastSeen = (to, manner) => {
    const { show } = showOf(),
      turn = show.tap('a boat', 10) && show.tap(to, 1000, manner),
      dots = turn.change.at(1000 + (turn.change.lasts >> 1));
    let least = 1;
    for (let i = 0; i < turn.change.n; i++)
      if (dots.id[i] >= 0) least = Math.min(least, dots.seen[i]);
    return least;
  };
  assert.ok(leastSeen('on') > 0.99, 'the boat, nudged on: ' + leastSeen('on'));
  assert.ok(leastSeen('on', 'page') > 0.99, 'and moved on as a page turns');
  // (paint that becomes other paint: how seen it is in the middle of its way, all of it added up)
  const seenIn = manner => {
    const { show } = showOf(),
      change = show.tap('night', 10, { ...manner, duration: 2, paces: null }).change,
      dots = change.at(10 + (change.lasts >> 1));
    let seen = 0;
    for (let i = 0; i < change.n; i++) if (dots.id[i] >= 0) seen += dots.seen[i];
    return seen;
  };
  const dimmed = seenIn({ shows: 0.1 }),
    plain = seenIn({ shows: 1 });
  assert.ok(dimmed < plain / 2, 'dimmed to a tenth: ' + dimmed + ', and in full sight: ' + plain);
});

test('a tap may say its manner: one the book named, or its words; and it is the nearest said', () => {
  const { show } = showOf(),
    named = show.tap('night', 10, 'nudge'),
    worded = show.tap('open sea', 1000, { duration: 1.5 });
  assert.equal(named.change.lasts, 30, 'over what the scene says');
  assert.equal(worded.change.lasts, 90);
  assert.throws(() => show.tap('night', 2000, 'leap'), /A tap.*not named: leap/);
  assert.throws(() => show.tap('night', 2000, { speed: 1 }), /nothing called speed/);
});

test('a change made again is made in the manner it was tapped in', () => {
  const { show } = showOf(),
    turn = show.tap('night', 10, 'nudge'),
    was = turn.change;
  let tick = 1000;
  for (const name of ['open sea', 'a boat', 'on', 'open sea', 'a boat'])
    show.tap(name, (tick += 600));
  show.at(tick + 900);
  assert.notEqual(turn.change, was);
  assert.equal(turn.change.lasts, 30);
});
