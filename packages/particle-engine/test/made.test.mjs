// WHAT A THING IS MADE OF (src/made.js, where it is written once): what each thing hands on for
// whoever works the same out elsewhere, the graphics card.
//   node --test packages/particle-engine/test/made.test.mjs
//
// The card's own sums are held by pages (checks/card-*-test.html): a card
// cannot be asked from the command line. This holds the seam the card reads through.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MADE, listed } from '../src/made.js';
import { createShow, PROPS } from '../src/index.js';
import { changeAt } from '../src/change-at.js';
import { shapeAt } from '../src/shape-at.js';
import { heldAt } from '../src/held-at.js';
import { pictureAt } from '../src/picture.js';
import { readFileSync } from 'node:fs';
import { book } from './the-book.mjs';
import { heldIn } from './shared.mjs';

// (a page of the book is a thing made of things, each a picture with a top layer of its own)
const thingsOf = page => book.picture(page).made.things,
  topsOf = page => thingsOf(page).map(thing => thing.made.top);

const exactly = (made, what, whose) =>
  assert.deepEqual(Object.keys(made).sort(), [...MADE[what]].sort(), whose);

test('every page of the book, each picture and each holding in it, and each shape say exactly what is listed as what they are made of', () => {
  const sums = new Set();
  for (let page = 0; page < book.count; page++) {
    exactly(book.picture(page).made, 'things', 'page ' + (page + 1));
    for (const picture of thingsOf(page))
      exactly(picture.made, 'picture', 'a picture of page ' + (page + 1));
    for (const { made: held } of heldIn(book.picture(page))) {
      exactly(held, 'holding', 'what is held of ' + held.shapeId);
      const made = held.made;
      assert.ok(made.sum in MADE, held.shapeId + ' says a sum that is not listed: ' + made.sum);
      sums.add(made.sum);
      exactly(made, made.sum, held.shapeId);
      exactly(made.placing, 'placing', 'where ' + held.shapeId + ' is placed');
      if (!made.stream) continue;
      exactly(made.stream, 'stream', 'the stream of ' + held.shapeId);
      exactly(made.stream.line, 'line', 'the line of ' + held.shapeId);
    }
  }
  assert.deepEqual([...sums].sort(), ['runs', 'stays', 'to and fro'], 'the book has every sum');
});

test('a change says exactly what is listed as what it is made of', () => {
  const turn = createShow(book, { page: 7, chance: 5 }).tap(8, 100);
  exactly(turn.change.made, 'change', 'a change');
});

test('what a thing is made of is read by its listed names only: a name that is not listed is refused, and not taken for nothing', () => {
  const made = listed('change', { tap: 3, tapp: 4 }, 'A change');
  assert.equal(made.tap, 3);
  assert.throws(() => made.tapp, /A change is not made of anything called tapp/);
  assert.throws(() => made.taps, /not made of anything called taps/);
  assert.throws(() => listed('chang', {}, 'A change'), /Nothing is listed/);
});

// ONCE, AND EVERY TICK, KEPT APART (docs/particle-foundation.md, Fix 3). What is worked out once
// is a record: what the thing is made of. What is worked out at a tick reads that record and
// nothing else. So the record is enough: handed to whoever works a tick out, by its listed names
// only, the answer is the thing's own.
test('a change is what it says it is made of: worked out again from that alone, and its two ends, every dot is the same at every tick', () => {
  const show = createShow(book, { page: 7, chance: 5, shows: 0.4 }),
    { change } = show.tap(8, 100),
    again = changeAt(listed('change', change.made, 'A change'), change.from, change.to);
  for (const tick of [40, 100, 101, 160, 290, 100 + change.lasts - 1, 100 + change.lasts + 30]) {
    const own = change.at(tick),
      kept = Object.fromEntries([...PROPS, 'id', 'left'].map(p => [p, own[p].slice()])),
      is = again.at(tick);
    for (const p in kept) assert.deepEqual(is[p], kept[p], p + ' at tick ' + tick);
  }
  // (and its ease, turned, is turned in the record: there is no second copy to fall behind)
  change.set('ease', [0, 0, 1, 1]);
  assert.deepEqual(change.made.ease, [0, 0, 1, 1]);
});

// (what a shape is made of, to be read by its listed names only, all the way in)
const guarded = (made, id) => {
  const stream = made.stream && listed('stream', made.stream, 'The stream of ' + id),
    placing = listed('placing', made.placing, 'Where ' + id + ' is placed');
  return listed(made.sum, { ...made, placing, ...(stream ? { stream } : {}) }, id);
};
test('a shape is worked out from the listed names of what it is made of, and from no other: read through the list, every place is where it is', () => {
  let looked = 0;
  for (let page = 0; page < book.count; page++)
    for (const { made: held } of heldIn(book.picture(page))) {
      const own = shapeAt(held.made),
        again = shapeAt(guarded(held.made, held.shapeId)),
        step = Math.max(1, Math.floor(held.spots.length / 25));
      for (let k = 0; k < held.spots.length; k += step)
        for (const moment of [0, 1.7, 33.3, -4]) {
          const is = again(held.spots[k], moment, [0, 0, 0]),
            was = own(held.spots[k], moment, [0, 0, 0]);
          assert.deepEqual(is, was, held.shapeId + ', place ' + k);
          looked++;
        }
    }
  assert.ok(looked > 5000, 'places looked at: ' + looked);
});
// (A GUARD ON WORDS, NOT A PROOF. That a shape is worked out from its record alone is held by the
// test above. This only stops the word creeping back into the file that makes the record.)
test('a guard on words: the file that makes an entity\'s shapes does not say "moment", but in its comments', () => {
  const code = readFileSync(new URL('../src/painted.js', import.meta.url), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/\/\/[^\n]*/g, '');
  assert.doesNotMatch(code, /\bmoment\b/);
});

test('what the top layer holds is what its holdings say they are made of: worked out again from those alone, every point is the same at any moment', () => {
  let looked = 0;
  for (const page of [0, 3, 8, 10])
   for (const top of topsOf(page)) {
    const again = heldAt(
        top.holdings().map(held => listed('holding', held, 'What is held of ' + held.shapeId))
      );
    // (forward, back, and before the first moment: what is kept as it goes is only so as not to
    // work it out twice)
    for (const moment of [0, 2.5, 41, 2.5, -3]) {
      const n = top.at(moment);
      assert.equal(again.at(moment), n, 'page ' + (page + 1) + ' at ' + moment + ': how many');
      for (const rows of ['points', 'keys'])
        for (const name in top[rows])
          assert.deepEqual(
            again[rows][name].subarray(0, n),
            top[rows][name].subarray(0, n),
            'page ' + (page + 1) + ' at ' + moment + ': ' + name
          );
      looked += n;
    }
  }
  assert.ok(looked > 20000, 'points looked at: ' + looked);
});
// (A guard on words, not a proof, as above: what is held is worked out from its record alone by
// the test above this.)
test('a guard on words: the file that makes the top layer does not say "moment", but in its comments', () => {
  const code = readFileSync(new URL('../src/held.js', import.meta.url), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/\/\/[^\n]*/g, '');
  assert.doesNotMatch(code, /\bmoment\b/);
});

test('a picture is what it says it is made of: worked out again from that alone, every dot is the same at any tick', () => {
  for (const page of [0, 8, 10])
   for (const picture of thingsOf(page)) {
    const again = pictureAt(listed('picture', picture.made, 'A picture'), picture.n);
    for (const tick of [0, 300, 4999, 300, -200]) {
      const own = picture.at(tick),
        kept = Object.fromEntries([...PROPS, 'id', 'left'].map(p => [p, own[p].slice()])),
        is = again(tick);
      const where = ', page ' + (page + 1) + ', tick ' + tick;
      for (const p in kept) assert.deepEqual(is[p], kept[p], p + where);
    }
  }
});

// A RECORD IS DATA (docs/particle-architecture.md, B). What a thing is made of is numbers and
// names, and nothing that must be run: so that the processor, the graphics card, and anything
// that reads a book can each take it as it is.
const functionsIn = (thing, where, seen = new Set()) => {
  if (typeof thing === 'function') return [where];
  const plain = !thing || typeof thing !== 'object' || ArrayBuffer.isView(thing);
  if (plain || seen.has(thing)) return [];
  seen.add(thing);
  const inside = thing instanceof Map ? [...thing.entries()] : Object.entries(thing);
  return inside.flatMap(([name, one]) => functionsIn(one, where + '.' + name, seen));
};
test('what the top layer holds is data: no holding of the book has anything in it that must be run', () => {
  let looked = 0;
  for (let page = 0; page < book.count; page++)
    for (const { made: holding } of heldIn(book.picture(page))) {
      assert.deepEqual(functionsIn(holding, 'holding'), [], 'page ' + (page + 1));
      looked++;
    }
  assert.ok(looked > 200, 'holdings looked at: ' + looked);
});
test('a holding copied as data is the same holding: worked out from the copies alone, every point of the page is where it was', () => {
  for (const page of [4, 10])
   for (const top of topsOf(page)) {
    const // (the machine's own way of copying data: it refuses anything that must be run)
      copies = top.holdings().map(holding => structuredClone(holding)),
      again = heldAt(copies);
    for (const moment of [0, 7.25, 60, -2]) {
      const n = top.at(moment);
      assert.equal(again.at(moment), n, 'page ' + (page + 1) + ' at ' + moment + ': how many');
      for (const rows of ['points', 'keys'])
        for (const name in top[rows])
          assert.deepEqual(
            again[rows][name].subarray(0, n),
            top[rows][name].subarray(0, n),
            'page ' + (page + 1) + ' at ' + moment + ': ' + name
          );
    }
  }
});

