// THE DURATION OF THE MOVE TO A PAGE: the book may say it.
//   node --test packages/particle-engine/test/duration.test.mjs
//
// The book says it of page 6: "change": { "duration": 3 }. (Since 28 November the move to a page
// is said in one word, "change", with which river it goes by.)
// (It said "takes", and the show said "window": two
// words for one thing. Craig, 25 November: "this is an engine though why not duration". One
// word, the one every animation engine uses.) The record (docs/particle-ledger.md, 3.7): an entity
// moves from place to place smoothly; and the design it was built from: "The scene says how long
// its change takes ... One for the whole change. Plain seconds." It waited. Written before it
// was kept.
//   "choose the options that actually fit with the algorithm that we pick. That isn't bolted
//    on." (4.45)      so: a page turn has one length already (its window). The book says it for
//                     a page; where the book says none, the show's own holds. As with a brush:
//                     the nearest said.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readBook, bookOf, createShow, WAITING, PLAIN } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { sameChance } from './shared.mjs';

const written = await readInNode(),
  RATE = 60,
  book = bookOf(written, { rate: RATE, budget: 4000 }),
  // (the page of the book that says it, and one that does not; counted from 0)
  SAYS_IT = written.book.scenes.findIndex(
    scene => scene.change && scene.change.duration !== undefined
  ),
  SAYS_NONE = written.book.scenes.findIndex(
    (scene, n) => n > 0 && !(scene.change && scene.change.duration)
  ),
  showOf = (more = {}) => createShow(book, { page: 0, random: sameChance(5), ...more }),
  withDuration = duration => {
    const said = structuredClone(written.book);
    said.scenes[1].change = { duration };
    return said;
  };

// (the page turn Craig judged by eye: the gull book's own manner, laid over a plain turn)
const JUDGED = { ...PLAIN, ...written.book.changes.page };

test('the book says how long the move to a page takes, in seconds; read, it is kept, and is no longer a word that waits', () => {
  assert.ok(SAYS_IT > 0, 'the book says it of a page');
  const read = readBook(written.book, written.paintingNamed);
  assert.equal(read.scenes[SAYS_IT].change.duration, written.book.scenes[SAYS_IT].change.duration);
  assert.equal(read.scenes[SAYS_NONE].change.duration, undefined);
  assert.ok(!('duration' in WAITING) && !('takes' in WAITING), 'it waits no more');
  assert.ok(!read.waiting.some(one => one.word === 'duration'));
});

test('it is a number of seconds, more than none: anything else is refused, with where it was said', () => {
  for (const wrong of [0, -2, 'slow', NaN, Infinity, true])
    assert.throws(
      () => readBook(withDuration(wrong), written.paintingNamed),
      /Scene 2 must say its duration in seconds/,
      String(wrong)
    );
  assert.equal(readBook(withDuration(1.5), written.paintingNamed).scenes[1].change.duration, 1.5);
});

test('a book says, of each page, how long the move to it takes: what was said, or nothing', () => {
  assert.equal(book.change(SAYS_IT).duration, written.book.scenes[SAYS_IT].change.duration);
  assert.equal(book.change(SAYS_NONE).duration, undefined);
});

test('a turn to a page that says how long it takes is that long; to a page that says none, as long as the show was told', () => {
  const show = showOf(),
    said = written.book.scenes[SAYS_IT].change.duration;
  assert.notEqual(said, JUDGED.duration, 'the book says another length than the one judged');
  const to = show.tap(SAYS_IT, 0);
  assert.equal(to.change.made.lasts, Math.round(said * RATE));
  assert.ok(to.change.lasts <= Math.round(said * RATE), 'and no dot outlasts it');
  const on = show.tap(SAYS_NONE, 5000);
  assert.equal(on.change.made.lasts, Math.round(JUDGED.duration * RATE));
});

test('the nearest said holds: the show\'s own length, turned, is heard by turns to pages that say none, and not by a page that says its own', () => {
  const show = showOf({ duration: 2 });
  assert.equal(show.tap(SAYS_NONE, 0).change.made.lasts, 2 * RATE);
  show.set('duration', 8);
  assert.equal(
    show.tap(SAYS_IT, 5000).change.made.lasts,
    Math.round(written.book.scenes[SAYS_IT].change.duration * RATE)
  );
  assert.equal(show.tap(SAYS_NONE, 10000).change.made.lasts, 8 * RATE);
});

test('it is the move TO the page: leaving a page that says how long it takes is as long as where it goes says, or the show', () => {
  const show = showOf({ page: SAYS_IT });
  assert.equal(show.tap(SAYS_NONE, 0).change.made.lasts, Math.round(JUDGED.duration * RATE));
});

test('it changes when, and nothing else: told the same chance, a turn of that length made by hand is the same turn, dot for dot', () => {
  const said = written.book.scenes[SAYS_IT].change.duration,
    byBook = createShow(book, { page: 0, chance: 7 }),
    byHand = createShow(book, { page: 0, chance: 7, duration: said }),
    a = byBook.tap(SAYS_IT, 0),
    b = byHand.tap(SAYS_IT, 0);
  for (const tick of [1, 40, 90, 170]) {
    const one = byBook.shown(tick).at(tick),
      x = Float32Array.from(one.x),
      y = Float32Array.from(one.y),
      id = Int32Array.from(one.id),
      other = byHand.shown(tick).at(tick);
    assert.ok(a.change.n === b.change.n);
    let differ = 0;
    for (let i = 0; i < a.change.n; i++)
      if (id[i] !== other.id[i] || x[i] !== other.x[i] || y[i] !== other.y[i]) differ++;
    assert.ok(differ === 0, 'at tick ' + tick + ', dots that differ: ' + differ);
  }
});
