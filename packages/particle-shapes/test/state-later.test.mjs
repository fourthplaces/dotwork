// A STATE SAID LATER: a scene of the book with what stands otherwise, said once the book is read
// (src/said.js, "later"; src/book.js, "state").
//   node --test packages/particle-engine/test/state-later.test.mjs
//
// A story moves one thing at one word (the glue, "set"). That state used to be written into the
// book beforehand, as one more scene nobody had said. Now whoever wants it says it when it is
// wanted, and the engine makes it then: the same state a scene written "after" another is.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf } from '../src/book.js';
import { createShow } from '../src/show.js';

const ring = Array.from({ length: 24 }, (_, k) => [
    50 + 40 * Math.cos((k * Math.PI) / 12),
    25 + 20 * Math.sin((k * Math.PI) / 12)
  ]),
  painting = {
    ...{ picture: 'by hand', width: 100, height: 50, painted: 0.5, palette: ['#ff0000'] },
    x: Float32Array.from(ring, dot => dot[0]),
    y: Float32Array.from(ring, dot => dot[1]),
    c: new Uint8Array(ring.length)
  },
  entities = {
    it: { dots: 24, forms: { painted: { painting: 'p' } } },
    other: { dots: 24, forms: { painted: { painting: 'p' } } },
    unseen: { dots: 24, forms: { painted: { painting: 'q' } } }
  },
  HOLDS = { it: { size: 0.5 }, other: { size: 0.3, at: [0.3, 0.2] } },
  MOVED = { it: { at: [0.2, -0.1] } },
  GONE = { other: null },
  written = more => ({
    book: { entities, scenes: [{ name: 'first', holds: HOLDS }, ...more] },
    paintingNamed: name => (name === 'p' ? painting : { ...painting })
  }),
  made = (more = []) => bookOf(written(more), { rate: 60, budget: 48000 }),
  alike = (a, b, what) => {
    for (const row of ['x', 'y', 'z', 'id', 'r', 'size', 'seen'])
      assert.deepEqual(Array.from(a[row]), Array.from(b[row]), what + ': ' + row);
  };

test('a state said later is one more scene, with a number and a name; said the same again, the same one', () => {
  const said = written([]),
    book = bookOf(said, { rate: 60, budget: 48000 }),
    n = book.state({ after: 'first', holds: MOVED });
  assert.equal(n, 1);
  assert.equal(book.count, 2);
  assert.equal(book.state({ after: 'first', holds: MOVED }), 1, 'the same again');
  assert.equal(book.count, 2);
  assert.equal(book.state({ name: 'moved', after: 'first', holds: MOVED }), 2);
  assert.equal(book.named('moved'), 2);
  assert.deepEqual(book.names.slice(0, 1).concat(book.names[2]), ['first', 'moved']);
  assert.equal(said.book.scenes.length, 1, 'and the book as it was written is as it was');
});

test('it is the state a scene written after another is: every dot, to the bit', () => {
  const one = made([{ name: 'moved', after: 'first', holds: MOVED }]),
    other = made();
  for (const tick of [0, 30, 500])
    alike(
      other.picture(other.state({ after: 'first', holds: MOVED })).at(tick),
      one.picture(1).at(tick),
      'tick ' + tick
    );
});

test('what it is after may be a state said so too: a difference of a difference, said whole', () => {
  const one = made([
      { name: 'moved', after: 'first', holds: MOVED },
      { name: 'alone', after: 'moved', holds: GONE }
    ]),
    other = made(),
    n = other.state({ after: { after: 'first', holds: MOVED }, holds: GONE });
  assert.equal(other.count, 3, 'the one it is after is made too');
  alike(other.picture(n).at(40), one.picture(2).at(40), 'tick 40');
});

test('a show goes to a state as it is said, and says its name', () => {
  const book = made(),
    show = createShow(book, { page: 0, chance: 3 }),
    turn = show.tap({ name: 'moved', after: 'first', holds: MOVED }, 10);
  assert.equal(turn.page, 1);
  assert.equal(show.state(11), 'moved');
  assert.equal(turn.change.count.became + turn.change.count.goes, 0, 'carried');
  const again = show.tap({ name: 'moved', after: 'first', holds: MOVED }, 20);
  assert.equal(again, null, 'there already');
});

test('refused, it leaves nothing behind: after no scene, a name taken, a painting the book does not show', () => {
  const book = made();
  assert.throws(() => book.state({ after: 'nowhere', holds: MOVED }), /which is no scene/);
  assert.throws(() => book.state({ holds: MOVED }), /which scene it is after/);
  assert.throws(() => book.state({ name: 'first', after: 'first', holds: MOVED }), /another scene/);
  assert.throws(() => book.state({ after: 'first', holds: { ghost: {} } }), /ghost/);
  assert.throws(
    () => book.state({ after: 'first', holds: { unseen: { size: 0.2 } } }),
    /a painting the book does not show yet/
  );
  assert.equal(book.count, 1);
  assert.deepEqual(book.names, ['first']);
  assert.equal(book.state({ after: 'first', holds: MOVED }), 1, 'one that may be said still is');
});
