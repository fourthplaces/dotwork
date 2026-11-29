// A THING MADE OF THINGS: it holds dots by holding its children.
//   node --test packages/particle-engine/test/things.test.mjs
//
// The formula, line 1 (docs/particle-blocks.md, 0): "A tree of things: a thing is a set of
// particles; it may hold things." Craig, 26 November: "Isn't that just a thing that is? ... Call
// a page a thing." The design is docs/particle-transition.md, 9.3; a trial showed a page built
// from its things is the page, to the bit. Written before the block was built.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PROPS, thingsOf, change } from '../src/index.js';
import { made, row, how } from './by-hand.mjs';
import { book } from './the-book.mjs';

// (three small things made by hand: the second drifts, and one of its places holds one point
// after another)
const A = made([row(0.1, 0.2, 'a', 0), row(0.3, 0.4, 'a', 1)]),
  B = made(
    [
      row(-0.5, 0, 'b', 0, 'b', { point: tick => Math.floor(tick / 10), ends: 40 }),
      row(-0.4, 0.1, 'b', 1, 'b', { holds: tick => tick < 50 }),
      row(-0.3, 0.2, 'b', 2)
    ],
    0.01
  ),
  C = made([row(0.7, -0.7, 'c', 0)]),
  ROWS = [...PROPS, 'id', 'left', 'been'],
  kept = d => Object.fromEntries(ROWS.map(name => [name, d[name].slice()]));

test('it holds its children\'s dots, laid end to end in the order it is given them: every row is its child\'s row, at any tick', () => {
  const all = thingsOf([A, B, C]);
  assert.equal(all.n, A.n + B.n + C.n);
  assert.deepEqual([...all.made.firstRow], [0, A.n, A.n + B.n]);
  assert.ok(all.made.things[1] === B, 'it says what it is made of: its children');
  // (forward, back, and a tick asked twice)
  for (const tick of [0, 7, 45, 45, 3, 60]) {
    const now = kept(all.at(tick));
    [A, B, C].forEach((child, k) => {
      const its = child.at(tick),
        first = all.made.firstRow[k];
      for (const name of ROWS)
        assert.deepEqual(
          now[name].subarray(first, first + child.n),
          its[name].subarray(0, child.n),
          'tick ' + tick + ', child ' + k + ': ' + name
        );
    });
  }
});

test('whose each row is, it says as its children do; and a word that a child does not say, it does not say', () => {
  const all = thingsOf([A, B, C]);
  for (const word of ['home', 'place', 'entity'])
    assert.deepEqual([...all[word]], [...A[word], ...B[word], ...C[word]], word);
  // (none of these three says which shape a row is of)
  assert.equal(all.shape, undefined);
});

test('where its dots were: each child is asked of its own rows, with its own rows of "ago"', () => {
  const all = thingsOf([A, B, C]),
    ago = Float32Array.from({ length: all.n }, (_, i) => 3 * i),
    was = all.was(40, ago);
  let looked = 0;
  [A, B, C].forEach((child, k) => {
    const first = all.made.firstRow[k],
      its = child.was(40, ago.subarray(first, first + child.n));
    for (const name of ['x', 'y'])
      assert.deepEqual(was[name].subarray(first, first + child.n), its[name].subarray(0, child.n));
    looked += child.n;
  });
  assert.equal(looked, all.n);
  assert.deepEqual(Object.keys(was), ['x', 'y'], 'only where: across and down');
  // (B drifts: so a row of it was somewhere else, and by how long ago ITS row says)
  assert.ok(Math.abs(was.x[4] - (-0.3 + 0.01 * (40 - 12))) < 1e-6);
  assert.ok(was !== all.at(40), 'and its rows are not the rows "at" gives');
});

test('a child may be another thing made of things, or a change: it is anything that holds dots', () => {
  const turn = change(B, made([row(0.5, 0.5, 'b', 0), row(0.6, 0.6, 'b', 1)]), how(), 10),
    inner = thingsOf([A, turn]),
    all = thingsOf([C, inner]);
  assert.equal(all.n, C.n + A.n + turn.n);
  for (const tick of [0, 30, 60, 200]) {
    const now = kept(all.at(tick)),
      its = turn.at(tick);
    for (const name of ROWS)
      assert.deepEqual(
        now[name].subarray(C.n + A.n),
        its[name].subarray(0, turn.n),
        'tick ' + tick + ': ' + name
      );
  }
  // (a change says when it would now say another thing: what holds it says so too)
  assert.equal(thingsOf([A, C]).retold, 0);
  const before = all.retold;
  turn.set('ease', turn.ease);
  assert.notEqual(all.retold, before);
});

test('a page of the book is a thing made of things: one for each thing it holds, in the order they are painted', () => {
  let looked = 0;
  for (let page = 0; page < book.count; page++) {
    const picture = book.picture(page),
      things = picture.made.things;
    assert.ok(things.length > 0, 'page ' + (page + 1));
    let first = 0;
    const entities = [];
    things.forEach((thing, k) => {
      assert.equal(picture.made.firstRow[k], first);
      // (each is one thing: every row of it is one entity's)
      const whose = new Set(thing.entity);
      assert.ok(whose.size <= 1, 'page ' + (page + 1) + ', thing ' + k);
      if (thing.n) entities.push(thing.entity[0]);
      first += thing.n;
      looked++;
    });
    assert.equal(first, picture.n);
    assert.equal(new Set(entities).size, entities.length, 'and no thing twice');
  }
  assert.ok(looked > 40, 'things looked at: ' + looked);
});

test('a thing of a page has as many rows as it holds dots, and no more: the page\'s budget does not size them', () => {
  for (const page of [0, 8]) {
    const picture = book.picture(page);
    for (const thing of picture.made.things)
      assert.equal(thing.made.top.points.X.length, thing.n, 'page ' + (page + 1));
  }
});
