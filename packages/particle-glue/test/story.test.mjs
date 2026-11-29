// THE GLUE: which state stands at which word, and a show told so as the reading moves.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readStory, createReading } from '../src/index.js';

const TEXT =
  'Dot dot a tree.\nDot dot tree, a gull.\n\nOne dot a boat dot dot. Dot gull went dot.';
const story = cues => readStory({ text: TEXT, cues });
// A show that only writes down what it is told: the glue asks nothing else of one.
const written = (page = 'tree') => {
  const taps = [];
  return { taps, state: () => page, tap: (to, tick) => taps.push([to, tick]) };
};

test('a story is its words in order, each in its paragraph', () => {
  const read = story([]);
  assert.equal(read.count, 19);
  assert.deepEqual(read.words[3], { text: 'tree.', paragraph: 0 });
  assert.deepEqual(read.words[8], { text: 'gull.', paragraph: 0 });
  assert.deepEqual(read.words[9], { text: 'One', paragraph: 1 });
  assert.equal(read.paragraphs, 2);
});

test('the state that stands at a word is the one the last cue before it went to', () => {
  const read = story([
    { at: { word: 7 }, go: 'gull' },
    { at: { word: 12 }, go: 'boat' }
  ]);
  assert.equal(read.stands(0), null);
  assert.equal(read.stands(6), null);
  assert.equal(read.stands(7), 'gull');
  assert.equal(read.stands(11), 'gull');
  assert.equal(read.stands(12), 'boat');
  assert.equal(read.stands(19), 'boat');
});

test('a cue may be at a word by what it reads, at a paragraph, or at the end of one', () => {
  const read = story([
    { at: { word: 'gull' }, go: 'gull' },
    { at: { paragraph: 1 }, go: 'day' },
    { at: { word: 'gull', nth: 1 }, go: 'both' },
    { at: { paragraph: 1, ends: true }, go: 'gone' }
  ]);
  assert.deepEqual(
    read.cues.map(cue => cue.word),
    [8, 9, 16, 19]
  );
  assert.equal(read.stands(16), 'both');
  assert.equal(read.stands(19), 'gone');
});

test('cues may be said in any order: the story puts them in the order they are read', () => {
  const read = story([
    { at: { word: 12 }, go: 'boat' },
    { at: { word: 7 }, go: 'gull' }
  ]);
  assert.equal(read.stands(8), 'gull');
});

test('a story refuses a cue it cannot place, and two at one word', () => {
  assert.throws(() => story([{ at: { word: 20 }, go: 'x' }]), /has no word 20/);
  assert.throws(() => story([{ at: { word: 'whale' }, go: 'x' }]), /no word that reads whale/);
  assert.throws(() => story([{ at: { paragraph: 2 }, go: 'x' }]), /has no paragraph 2/);
  assert.throws(() => story([{ at: { line: 2 }, go: 'x' }]), /does not say line/);
  assert.throws(() => story([{ at: {}, go: 'x' }]), /word or a paragraph/);
  assert.throws(() => story([{ at: { word: 2 } }]), /which state it goes to/);
  assert.throws(() => story([{ at: { word: 2 }, go: 'x', set: { a: {} } }]), /or what it sets/);
  assert.throws(() => story([{ at: { word: 2 }, set: {} }]), /or what it sets/);
  assert.throws(() => story([{ at: { word: 2 }, set: { a: {} } }]), /needs a state to set it on/);
  assert.throws(() => story([{ at: { word: 2 }, go: 'x', when: 1 }]), /does not say when/);
  assert.throws(
    () =>
      story([
        { at: { word: 9 }, go: 'x' },
        { at: { paragraph: 1 }, go: 'y' }
      ]),
    /Two cues at word 9/
  );
});

test('a reading tells the show the state that stands where it has come to', () => {
  const show = written(),
    reading = createReading(
      story([
        { at: { word: 7 }, go: 'gull' },
        { at: { word: 12 }, go: 'boat' }
      ]),
      show
    );
  assert.equal(reading.to(3, 10), 'tree');
  assert.equal(reading.to(7, 20), 'gull');
  assert.equal(reading.to(8, 30), 'gull');
  assert.equal(reading.to(13, 40), 'boat');
  // (told at every word: the show itself does nothing when it is already going there)
  assert.deepEqual(show.taps, [
    ['tree', 10],
    ['gull', 20],
    ['gull', 30],
    ['boat', 40]
  ]);
  assert.equal(reading.word, 13);
});

test('a reading may jump: on, back, and back to before any cue', () => {
  const show = written(3),
    reading = createReading(
      story([
        { at: { word: 7 }, go: 'gull' },
        { at: { word: 12 }, go: 'boat' }
      ]),
      show
    );
  reading.to(14, 1);
  reading.to(8, 2);
  reading.to(0, 3);
  assert.deepEqual(
    show.taps.map(tap => tap[0]),
    ['boat', 'gull', 3]
  );
});

test('a cue may say the manner of its change, and the show is told it', () => {
  const show = { state: () => 'tree', tap: (...told) => show.taps.push(told), taps: [] },
    reading = createReading(
      story([
        { at: { word: 7 }, go: 'gull', change: 'nudge' },
        { at: { word: 12 }, go: 'boat', change: { duration: 2 } }
      ]),
      show
    );
  reading.to(8, 1);
  reading.to(13, 2);
  reading.to(2, 3);
  assert.deepEqual(show.taps, [
    ['gull', 1, 'nudge'],
    ['boat', 2, { duration: 2 }],
    ['tree', 3]
  ]);
});

test('a story may say the state it opens on; and a reading looks its states over', () => {
  const read = readStory({ text: TEXT, opens: 'dawn', cues: [{ at: { word: 7 }, go: 'gull' }] }),
    show = written();
  assert.equal(read.stands(0), 'dawn');
  assert.equal(createReading(read, show).to(0, 0), 'dawn');
  assert.throws(
    () => createReading(read, show, { names: ['dawn', 'tree'] }),
    /The book has no state called gull/
  );
  assert.throws(() => createReading(read, show).to(20, 0), /has no word 20/);
});

test('a cue may set a difference: the state that stood, with that; said whole, and told to the show as it is said', () => {
  const read = readStory({
    text: TEXT,
    opens: 'tree',
    cues: [
      { at: { word: 4 }, set: { gull: { at: [0.1, 0] } } },
      { at: { word: 9 }, go: 'day' },
      { at: { word: 'boat' }, set: { boat: { at: [0.3, 0] } }, change: { duration: 6 } },
      { at: { word: 'went' }, set: { gull: null } }
    ]
  });
  const boatMoved = { name: 'day, from word 12', after: 'day', holds: { boat: { at: [0.3, 0] } } };
  assert.deepEqual(
    read.cues.map(cue => cue.state),
    [
      { name: 'tree, from word 4', after: 'tree', holds: { gull: { at: [0.1, 0] } } },
      undefined,
      boatMoved,
      // (a difference of a difference says the one it is after, whole)
      { name: 'day, from word 17', after: boatMoved, holds: { gull: null } }
    ]
  );
  assert.deepEqual(
    [0, 4, 8, 9, 12, 16, 17, 19].map(word => read.stands(word)),
    [
      ...['tree', 'tree, from word 4', 'tree, from word 4', 'day'],
      ...['day, from word 12', 'day, from word 12', 'day, from word 17', 'day, from word 17']
    ]
  );
  // (the show is told the state as it is said, in the manner its cue says; a state the book
  // has, by its name. And the book need not know the names of the states said so.)
  const tapped = [],
    show = { tap: (...told) => tapped.push(told), state: () => 'tree' },
    reading = createReading(read, show, { names: ['tree', 'day'] });
  assert.equal(reading.to(13, 5), 'day, from word 12');
  assert.equal(reading.to(10, 6), 'day');
  assert.deepEqual(tapped, [
    [boatMoved, 5, { duration: 6 }],
    ['day', 6]
  ]);
});
