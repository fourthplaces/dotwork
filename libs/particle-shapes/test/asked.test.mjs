// WHAT CAN BE ASKED of anything that holds dots (src/dots.js, where it is written once).
//   node --test libs/particle-shapes/test/asked.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  PROPS,
  dots,
  change,
  createStrokes,
  drawWays
} from '../src/index.js';
import { still, through, between as plainLine } from './shared.mjs';
import {
  made,
  how,
  first,
  second
} from './by-hand.mjs';
import {
  book,
  valley,
  toSea
} from './the-book.mjs';

// WHAT CAN BE ASKED (dots.js, where it is written once). A scene, a line and a change are one
// kind of thing. What such a thing must say, and may say, was told in comments in three files. Now
// it is in one place, and these hold it: each thing says what it must, in the shape written there;
// and nobody asks a thing for anything that is not written there.
const MUST = ['n', 'at', 'was'],
  MAY = ['done', 'retold', 'rowsIn', 'home', 'place', 'entity', 'shape', 'made'],
  // (what each kind of thing says, as it is written in src/dots.js)
  SAYS = {
    // (a scene of the book is a thing made of things: things.js)
    'a scene': [...MUST, 'retold', 'home', 'place', 'entity', 'shape', 'made'],
    'a line': [...MUST, 'done', 'retold', 'set', 'began', 'from', 'to', 'way', 'made'],
    'a change': [
      ...MUST,
      ...MAY,
      ...['began', 'lasts', 'leaving', 'from', 'to', 'fromRow', 'toRow'],
      ...['kindOf', 'count', 'way', 'ease', 'brush', 'river', 'set', 'shows']
    ]
  },
  isA = (row, kind) => !!row && row.constructor.name === kind;
const watched = thing => {
  const read = new Set();
  return {
    read,
    thing: new Proxy(thing, {
      get(of, name) {
        if (typeof name === 'string') read.add(name);
        return of[name];
      }
    })
  };
};
test('a scene of the book, a line and a change each say what a thing must say, in the shape it is written in; and what they may say besides is as written too', () => {
  const scene = book.picture(7),
    line = through(still(dots(4)), still(dots(4)), { ticks: 10 }, 0),
    plain = plainLine(still(dots(4)), still(dots(4)), { ticks: 10 }, 0);
  for (const [what, thing] of [
    ['a scene', scene],
    ['a line', line],
    ['a plain line', plain],
    ['a change', toSea]
  ]) {
    assert.equal(typeof thing.n, 'number', what);
    const d = thing.at(40);
    for (const prop of PROPS)
      assert.ok(
        isA(d[prop], 'Float32Array') && d[prop].length >= thing.n,
        what + ' gives no ' + prop
      );
    assert.ok(isA(d.id, 'Int32Array') && d.id.length >= thing.n, what + ' gives no id');
    assert.ok(isA(d.left, 'Float32Array') && d.left.length >= thing.n, what + ' gives no left');
    if ('done' in thing) assert.equal(typeof thing.done(40), 'boolean', what);
    if ('retold' in thing) assert.equal(typeof thing.retold, 'number', what);
    if ('rowsIn' in thing) {
      assert.equal(thing.rowsIn({}), null, what);
    }
    for (const whose of ['home', 'place', 'entity', 'shape'])
      if (whose in thing)
        assert.ok(
          isA(thing[whose], 'Int32Array') && thing[whose].length === thing.n,
          what + ': ' + whose
        );
  }
  assert.ok(
    'done' in line &&
      'retold' in line &&
      'done' in toSea &&
      'retold' in toSea &&
      'rowsIn' in toSea &&
      'home' in scene &&
      'home' in toSea
  );
  assert.ok(isA(toSea.rowsIn(valley), 'Int32Array') && toSea.rowsIn(valley).length === toSea.n);
});
test('nobody asks a thing for more than is written: the strokes, a line and a change read only those names', () => {
  const allowed = new Set([...MUST, ...MAY]),
    over = read => [...read].filter(name => !allowed.has(name));
  /* the strokes, of a change and then of the scene it came to */ {
    const P = made(first),
      Q = made(second),
      c = watched(change(P, Q, how({ ticks: 20 }), 0)),
      q = watched(Q),
      s = createStrokes({ tail: 5 });
    for (let t = 0; t <= 26; t++) {
      s.at(c.thing, t);
    }
    s.at(q.thing, 27);
    assert.deepEqual(over(c.read), [], 'the strokes asked a change for ' + over(c.read));
    assert.deepEqual(over(q.read), [], 'the strokes asked a scene for ' + over(q.read));
    for (const name of ['n', 'at', 'was'])
      assert.ok(c.read.has(name), 'the strokes never asked for ' + name);
  }
  /* a line, of its two ends */ for (const line of [through, plainLine]) {
    const a = watched(still(dots(4))),
      b = watched(still(dots(4))),
      c = line(a.thing, b.thing, { ticks: 10 }, 0);
    c.at(3);
    c.done(3);
    void c.retold;
    assert.deepEqual(over(a.read), []);
    assert.deepEqual(over(b.read), []);
    assert.ok(a.read.has('at') && a.read.has('n') && a.read.has('retold'));
  }
  /* a change, of the two scenes it goes between */ {
    const p = watched(made(first)),
      q = watched(made(second)),
      c = change(p.thing, q.thing, how({ ticks: 20 }), 0);
    for (const t of [-3, 0, 7, 20, 25]) c.at(t);
    void c.retold;
    c.rowsIn(p.thing);
    assert.deepEqual(over(p.read), [], 'a change asked the scene it left for ' + over(p.read));
    assert.deepEqual(over(q.read), [], 'a change asked the scene it goes to for ' + over(q.read));
    for (const name of ['n', 'at', 'home', 'place', 'entity'])
      assert.ok(p.read.has(name) && q.read.has(name), 'a change never asked for ' + name);
  }
});
test('each kind of thing says exactly what is written for it: every name there, and no name besides', () => {
  const sorted = names => [...names].sort();
  for (const [what, thing] of [
    ['a scene', book.picture(7)],
    ['a line', through(still(dots(4)), still(dots(4)), { ticks: 10 }, 0)],
    ['a line', plainLine(still(dots(4)), still(dots(4)), { ticks: 10 }, 0)],
    ['a change', toSea]
  ])
    assert.deepEqual(
      sorted(Object.keys(thing)),
      sorted(SAYS[what]),
      what
    );
  assert.equal(toSea.shows, 1);
});
// A CHANGE, DRAWN STILL (ways.js) reads of a change only what a change says. It is given a canvas
// that takes any drawing and keeps none.
test('whoever draws the ways of a change reads only what a change says', () => {
  const pen = new Proxy({}, { get: () => () => {}, set: () => true }),
    canvas = { clientWidth: 300, clientHeight: 200, getContext: () => pen },
    c = watched(toSea);
  drawWays(canvas, c.thing);
  const beyond = [...c.read].filter(name => !SAYS['a change'].includes(name));
  assert.deepEqual(beyond, [], 'it asked a change for ' + beyond);
  for (const name of ['kindOf', 'began', 'lasts', 'at', 'river'])
    assert.ok(c.read.has(name), 'it never asked for ' + name);
});
