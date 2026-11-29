// A DOT SAYS HOW LONG IT HAS BEEN.
//   node --test packages/particle-engine/test/been.test.mjs
//
// The formula, line 3: a streak is the dot's own way. A way reaches no farther back than the dot
// has been (docs/particle-two-clocks.md, 13.3). Until now the strokes found that out by looking
// through what they remembered of earlier ticks. A dot says it: beside how long it has left, and
// like that never mixed with its other numbers. Written before it was built.
//
// THE OUTSIDE CHECK: watch a thing tick by tick, and count for each row how long it has held the
// name it holds. What a dot says must be that.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf, PROPS, dots, change } from '../src/index.js';
import { still, through } from './shared.mjs';
import { readInNode } from '../../../playground/demos/book/read.js';
import { pageTurn } from '../src/turn.js';

const written = await readInNode(),
  RATE = 120,
  book = bookOf(written, { rate: RATE, budget: 4000 });
// WATCHED FROM ONE TICK TO ANOTHER: for every row that holds a dot, what it says it has been,
// against how long that row has held that name. "of(row, tick)": which lot a row is counted in.
// It gives, for each lot: how many said more than was so ("over"), how many less ("under"), by
// more than a tick; of the rows whose name began while they were watched.
function watched(thing, from, to, of = () => 'all') {
  const n = thing.n,
    held = new Float64Array(n),
    last = new Int32Array(n).fill(-2),
    found = {};
  for (let t = from; t <= to; t++) {
    const d = thing.at(t);
    for (let i = 0; i < n; i++) {
      if (d.id[i] === last[i]) held[i]++;
      else {
        held[i] = 0;
        last[i] = d.id[i];
      }
      if (d.id[i] < 0) continue;
      const lot = (found[of(i, t)] ||= { rows: 0, over: 0, under: 0, old: 0 }),
        sinceWatched = held[i] >= t - from;
      lot.rows++;
      // (a name held since before the watch began: it has been at least that long)
      if (sinceWatched) lot.old += d.been[i] < held[i] - 1.01 ? 1 : 0;
      else if (d.been[i] > held[i] + 1.01) lot.over++;
      else if (d.been[i] < held[i] - 1.01) lot.under++;
    }
  }
  return found;
}

test('a dot made by hand has always been; and how long a dot has been is not one of the numbers that go from one dot to another', () => {
  const some = dots(3);
  assert.deepEqual([...some.been], [Infinity, Infinity, Infinity]);
  assert.ok(!PROPS.includes('been') && !PROPS.includes('left'));
  const a = dots(2),
    b = dots(2);
  a.been.set([5, 7]);
  b.been.set([40, 50]);
  b.id.set([3, -1]);
  a.id.set([1, 2]);
  // (a line's dot is the dot it is going to be, or going to be none, the dot it was: and it has
  // been as long as that one)
  const line = through(still(a), still(b), { ticks: 10 }, 0).at(4);
  assert.deepEqual([...line.id], [3, 2]);
  assert.deepEqual([...line.been], [40, 7]);
});

test('on a page, a dot has been exactly as long as its row has held its name: paint that starts again as another dot, paint that is carried round the edge, and what stays', () => {
  for (const page of [3, 7, 8, 10]) {
    const found = watched(book.picture(page), 0, 500).all;
    assert.ok(found.rows > 100000, 'page ' + (page + 1) + ' was watched');
    assert.deepEqual(
      { over: found.over, under: found.under, old: found.old },
      { over: 0, under: 0, old: 0 },
      'page ' + (page + 1)
    );
  }
  // (a row that holds no dot says nothing)
  const d = book.picture(3).at(77);
  for (let i = 0; i < d.id.length; i++) if (d.id[i] < 0) assert.ok(d.been[i] === 0);
});

test('through a page turn, before every dot has arrived, no dot says it has been longer than its row has held its name; and a dot that travels has been as long as the dot it set out as', () => {
  for (const [from, to] of [
    [8, 10],
    [6, 7],
    [2, 3],
    [3, 8]
  ]) {
    const tap = 400,
      turn = pageTurn(
        book.picture(from),
        book.picture(to),
        { rate: RATE, comes: book.comes, stroke: 0.1, chance: 4 },
        tap
      ).change,
      found = watched(turn, tap - 150, tap + turn.lasts - 1, i => turn.kindOf(i));
    for (const [kind, lot] of Object.entries(found))
      assert.deepEqual(
        { over: lot.over, under: lot.under, old: lot.old },
        { over: 0, under: 0, old: 0 },
        'page ' + (from + 1) + ' to ' + (to + 1) + ', dots that ' + kind
      );
    const rows = Object.values(found).reduce((sum, lot) => sum + lot.rows, 0);
    assert.ok(rows > 100000, 'the turn was watched: ' + rows);
  }
});

test('a dot that only comes was no dot before the tap: it has been no longer than since then, in the turn and once every dot has arrived', () => {
  const tap = 400,
    turn = pageTurn(
      book.picture(2),
      book.picture(3),
      { rate: RATE, comes: book.comes, stroke: 0.1, chance: 4 },
      tap
    ).change;
  let comes = 0;
  const last = tap + turn.lasts;
  for (const tick of [tap + 1, tap + 90, last - 1, last, last + 50]) {
    const d = turn.at(tick);
    for (let i = 0; i < turn.n; i++) {
      if (turn.kindOf(i) !== 'comes' || d.id[i] < 0) continue;
      comes++;
      assert.ok(d.been[i] <= tick - tap + 1e-6, 'at tick ' + tick + ': ' + d.been[i]);
    }
  }
  assert.ok(comes > 100, 'dots that only come: ' + comes);
});

test('it is worked out from the tick and nothing else: asked in any order, the same', () => {
  const turn = change(book.picture(8), book.picture(10), { ticks: 240, chance: 3 }, 100),
    ticks = [40, 100, 160, 400, 160, 40],
    first = ticks.map(tick => Float32Array.from(turn.at(tick).been));
  ticks
    .map((tick, k) => [tick, k])
    .reverse()
    .forEach(([tick, k]) => {
      const again = turn.at(tick).been;
      let differ = 0;
      for (let i = 0; i < turn.n; i++) if (again[i] !== first[k][i]) differ++;
      assert.ok(differ === 0, 'tick ' + tick + ': ' + differ);
    });
});
