// THE GLUE AND THE ENGINE TOGETHER: a whole story on one page, its states fired at its words.
//   node --test packages/particle-glue/test/with-the-engine.test.mjs
//
// Craig, 28 November: "Suppose I have the whole story on a single page. It should still work.
// Triggered at various points." And: "from page 5 to word 7 to word 3, it should all just work."
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf, createShow } from '../../particle-engine/src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { readStory, createReading } from '../src/index.js';
import { heldIn } from '../../particle-engine/test/shared.mjs';

// (the rows of a scene that are one entity's)
const heldRows = (picture, entity) =>
  heldIn(picture)
    .filter(one => one.entity === entity)
    .flatMap(one => Array.from({ length: one.points }, (_, i) => one.first + i));

const written = await readInNode(),
  // A small book of the gull book's own things: four states, three said as differences.
  states = {
    entities: written.book.entities,
    scenes: [
      { name: 'open sea', wide: 0.9, holds: { wave_near: { at: [0, 0.2] } } },
      { name: 'a boat', after: 'open sea', holds: { boat: { at: [-0.3, 0.1], size: 0.3 } } },
      {
        name: 'company',
        after: 'a boat',
        holds: { boat: { at: [0.1, 0.1] }, her: { at: [0.15, -0.05], size: 0.08 } }
      },
      { name: 'night', holds: { sky: {} } }
    ]
  },
  // 0 On, 1 the, 2 sea, 3 something, 4 small, 5 was, 6 going. 7 It, 8 was, 9 a, 10 boat, 11 and,
  // 12 she, 13 went, 14 with, 15 it. 16 Then, 17 night, 18 came.
  story = readStory({
    text: 'On the sea something small was going. It was a boat and she went with it.\n\nThen night came.',
    opens: 'open sea',
    cues: [
      { at: { word: 'something' }, go: 'a boat' },
      { at: { word: 'she' }, go: 'company' },
      { at: { paragraph: 1 }, go: 'night' }
    ]
  });

test('one page of words, and the stage goes where the reading is: on, far on, and back', () => {
  const book = bookOf({ ...written, book: states }, { rate: 60, budget: 3000 }),
    show = createShow(book, { page: 0, duration: 1 }),
    reading = createReading(story, show, { names: book.names });
  let tick = 0;
  const comesTo = (word, name) => {
    assert.equal(reading.to(word, (tick += 20)), name, 'at word ' + word);
    assert.equal(show.state(tick), name, 'the show goes to ' + name);
    // (and it can be painted there, in the middle of whatever was going on)
    assert.ok(show.at(tick + 7).n > 0);
  };
  comesTo(0, 'open sea');
  comesTo(2, 'open sea');
  comesTo(3, 'a boat');
  comesTo(17, 'night');
  comesTo(7, 'a boat');
  comesTo(13, 'company');
  comesTo(3, 'a boat');
  comesTo(0, 'open sea');
  // (a word that changes nothing asks nothing of the show: no turn is made)
  const kept = show.last(tick);
  reading.to(1, (tick += 20));
  assert.equal(show.last(tick), kept);
});

test('the gull book as pages: its story beside it says each page\'s words, and which state they bring on', async () => {
  const { readFile } = await import('node:fs/promises'),
    said = JSON.parse(
      await readFile(new URL('../../../playground/demos/book/the-gull-story.json', import.meta.url), 'utf8')
    ),
    pages = readStory(said),
    book = bookOf(written, { rate: 60, budget: 1500 });
  assert.equal(pages.paragraphs, book.count, 'a paragraph for each scene');
  assert.deepEqual(
    [pages.opens, ...pages.cues.map(cue => cue.go)],
    book.names,
    'each brings on the scene of its number'
  );
  assert.ok(!('line' in written.book.scenes[0]), 'and the book itself has no words of the story');
});

// A CUE THAT CHANGES ONE THING. Craig's review asked for a move that goes one way, once; and I
// had said a cue could only go to a whole state. Both are a difference: the state that stood,
// with one thing standing otherwise.
test('a cue sets one thing, and only that thing moves; two set at two words each go in their own time; and it is still any word, in any order', () => {
  const moving = readStory({
      text: 'On the sea a boat was going. She came down to it. Then it went on, and on.',
      opens: 'company',
      cues: [
        { at: { word: 'she' }, set: { her: { at: [0.3, -0.2] } }, change: { duration: 0.5 } },
        { at: { word: 'went' }, set: { boat: { at: [0.5, 0.1] } }, change: { duration: 4 } }
      ]
    }),
    book = bookOf({ ...written, book: states }, { rate: 60, budget: 3000 }),
    show = createShow(book, { page: book.named('company') }),
    reading = createReading(moving, show, { names: book.names });
  assert.equal(book.count, 4, 'the four states: nothing of the story is put in the book');
  // (where the middle of a thing's dots is, in what is shown at a tick)
  const middleOf = (entity, tick) => {
    const shown = show.shown(tick),
      d = show.at(tick).now,
      rows = shown.made.kind ? null : heldRows(shown, entity);
    let x = 0,
      n = 0;
    for (const i of rows || []) {
      x += d.x[i];
      n++;
    }
    return n ? x / n : NaN;
  };
  const before = { her: middleOf('her', 5), boat: middleOf('boat', 5) };
  reading.to(7, 10);
  assert.equal(show.last(10).change.lasts, 30, 'she comes down in half a second');
  assert.equal(show.last(10).change.count.became + show.last(10).change.count.goes, 0, 'carried');
  reading.to(14, 20);
  assert.equal(show.last(20).change.lasts, 240, 'the boat goes on for four');
  assert.equal(show.last(20).under, show.last(10), 'while she is still coming down');
  const after = { her: middleOf('her', 400), boat: middleOf('boat', 400) };
  assert.ok(after.her - before.her > 0.2, 'she has moved: ' + before.her + ' to ' + after.her);
  assert.ok(after.boat - before.boat > 0.5, 'and the boat: ' + before.boat + ' to ' + after.boat);
  // (back to before either: both are where they were, by the word alone)
  reading.to(2, 500);
  assert.equal(show.state(500), 'company');
  // (to within what its own rocking moves it)
  assert.ok(Math.abs(middleOf('boat', 900) - before.boat) < 0.02);
  // (and straight to the last: both moved, in one change)
  reading.to(15, 1000);
  assert.equal(show.state(1000), 'company, from word 14');
  assert.ok(Math.abs(middleOf('her', 1400) - after.her) < 0.02);
});
