// THE STROKES: the rendering, as a layer of its own.
//   node --test packages/particle-engine/test/strokes.test.mjs
//
// Craig: "what I'm asking for is for the particles to turn into wind." And, of strokes that went
// from where a row was: "Stars are shooting across now". "Yeah dots should have names or IDs
// right?"
// The formula, line 3: a stroke is the dot's own way, with all that carries it held as it is
// now. The strokes ask a thing its two questions (dots.js): what are your dots at this tick;
// and where were they, so long before it. They keep nothing. (What a thing answers to the
// second, a scene and a change of page, is held in own-way.test.mjs and change.test.mjs: here
// it is only that the strokes ask rightly and draw what they are told.)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dots, createStrokes } from '../src/index.js';
import { PLACES, placesFor } from '../src/strokes.js';

// A THING THAT HOLDS DOTS, FOR THESE TESTS: each row's dot is where "x" and "y" say at a tick,
// was born at "born" (it has been as long as since then), and has the brush "brush". Asked
// where a dot was, it says where that same dot was then: never before it was born. It counts
// what it is asked.
const thingOf = rows => {
  const d = dots(rows.length),
    was = { x: new Float32Array(rows.length), y: new Float32Array(rows.length) },
    asked = { at: 0, was: 0 };
  return {
    n: rows.length,
    asked,
    at(tick) {
      asked.at++;
      rows.forEach((row, i) => {
        const here = row.id === undefined || row.id(tick) >= 0;
        d.id[i] = row.id ? row.id(tick) : i;
        d.x[i] = row.x(tick);
        d.y[i] = row.y ? row.y(tick) : 0;
        d.seen[i] = here ? 1 : 0;
        d.brush[i] = row.brush ?? 1000;
        d.been[i] = row.born ? tick - row.born(tick) : Infinity;
      });
      return d;
    },
    was(tick, ago) {
      asked.was++;
      rows.forEach((row, i) => {
        was.x[i] = row.x(tick - ago[i], tick);
        was.y[i] = row.y ? row.y(tick - ago[i], tick) : 0;
      });
      return was;
    }
  };
};
// (the places of a dot's way, each [across, down])
const wayOf = (s, i) =>
  Array.from({ length: s.places }, (_, k) => [
    s.path[(i * s.places + k) * 2],
    s.path[(i * s.places + k) * 2 + 1]
  ]);
const near = (a, b, by = 1e-5) => Math.abs(a - b) < by;
// Three rows: a dot that goes steadily; a dot that stands still; and a place that holds one dot
// until tick 50 and then another, far off, that runs on from there.
const three = () =>
  thingOf([
    { x: t => t * 0.02, y: () => 1 },
    { x: () => -1, y: () => -1 },
    {
      x: (t, now = t) => (now < 50 ? t * 0.01 : 5 + (t - 50) * 0.01),
      id: t => (t < 50 ? 7 : 8),
      born: t => (t < 50 ? -Infinity : 50)
    }
  ]);

test('the strokes must be told how long a stroke is, in ticks: none is settled for them', () => {
  assert.throws(() => createStrokes(), /how long a stroke is/);
  assert.throws(() => createStrokes({ tail: -3 }), /how long a stroke is/);
  assert.equal(createStrokes({ tail: 0 }).tail, 0);
  assert.equal(createStrokes({ tail: 12.4 }).tail, 12);
});

test('a stroke is the way from where a dot was, so many ticks ago, to where it is; a dot at rest is a dot', () => {
  const s = createStrokes({ tail: 10 }).at(three(), 40);
  assert.equal(s.n, 3);
  const [first, , last] = wayOf(s, 0);
  assert.ok(near(first[0], 0.6) && near(last[0], 0.8) && near(first[1], 1));
  assert.ok(near(s.long[0], 0.2), 'and it is as long as the way: ' + s.long[0]);
  assert.ok(s.now.x[0] === last[0], 'its last place is where the dot is');
  for (const place of wayOf(s, 1)) assert.deepEqual(place, [-1, -1]);
  assert.equal(s.long[1], 0, 'a dot at rest has a stroke of no length');
});

test('the way a dot came is said as places along it, evenly apart in time; a short stroke has three, a long one more, one for about every eight ticks, and never more than thirty-three', () => {
  assert.deepEqual(
    [0, 12, 16, 17, 36, 120, 500, 5000].map(placesFor),
    [3, 3, 3, 4, 6, 16, 33, 33]
  );
  assert.deepEqual(PLACES, { least: 3, most: 33, ticks: 8 });
  const s = createStrokes({ tail: 36 }).at(three(), 400),
    way = wayOf(s, 0);
  assert.equal(s.places, 6);
  way.forEach(([x], k) => assert.ok(near(x, (400 - 36 * (1 - k / 5)) * 0.02), 'place ' + k));
});

test('a stroke bends: every place of its way is where the dot was then, on the way the dot came and not on the straight line between its ends', () => {
  const round = thingOf([{ x: t => Math.cos(t / 20), y: t => Math.sin(t / 20) }]),
    s = createStrokes({ tail: 40 }).at(round, 100),
    way = wayOf(s, 0);
  way.forEach(([x, y]) => assert.ok(near(Math.hypot(x, y), 1), 'on the round'));
  const [a, b] = [way[0], way[way.length - 1]],
    straight = Math.hypot(b[0] - a[0], b[1] - a[1]);
  assert.ok(s.long[0] > straight * 1.1, 'longer than the straight line: ' + s.long[0]);
  assert.ok(near(s.long[0], 2, 0.05), 'about the arc it went round: ' + s.long[0]);
});

test('a stroke never joins two dots: a new dot is drawn from where it began, so its stroke grows tick by tick and does not appear all at once', () => {
  const strokes = createStrokes({ tail: 10 }),
    thing = three();
  let before = -1;
  for (let tick = 50; tick <= 62; tick++) {
    const s = strokes.at(thing, tick),
      way = wayOf(s, 2);
    // (the place held a dot at 0.5 until tick 50, and this one began at 5: no place of its way
    // is back there)
    for (const [x] of way) assert.ok(x >= 5 - 1e-6, 'at tick ' + tick + ', a place at ' + x);
    assert.ok(near(way[0][0], 5 + Math.max(0, tick - 60) * 0.01), 'it begins where it began');
    assert.ok(s.long[2] >= before - 1e-7, 'and never shrinks as it grows');
    if (tick > 50 && tick <= 60) assert.ok(s.long[2] > before + 0.005, 'it grows at tick ' + tick);
    before = s.long[2];
  }
  assert.ok(near(before, 0.1), 'and is whole once the dot is as old as a stroke is long');
});

test('a dot\'s way goes back the least of its brush, how long it has been, and a whole stroke; a dot with no brush is a dot, however it goes', () => {
  const thing = thingOf([
      { x: t => t * 0.01, brush: 1000 },
      { x: t => t * 0.01, brush: 4 },
      { x: t => t * 0.01, brush: 0 },
      { x: t => t * 0.01, brush: 1000, born: () => 97 }
    ]),
    s = createStrokes({ tail: 20 }).at(thing, 100);
  assert.ok(near(s.long[0], 0.2), 'a whole stroke: ' + s.long[0]);
  assert.ok(near(s.long[1], 0.04), 'its brush: ' + s.long[1]);
  assert.equal(s.long[2], 0, 'no brush: a dot');
  assert.ok(near(s.long[3], 0.03), 'how long it has been: ' + s.long[3]);
});

test('a row that holds no dot has no stroke; a stroke of no ticks is a dot; and how long a stroke is may be changed', () => {
  const gone = thingOf([{ x: t => t * 0.01, id: () => -1 }, { x: t => t * 0.01 }]),
    strokes = createStrokes({ tail: 0 });
  let s = strokes.at(gone, 100);
  assert.deepEqual(Array.from(s.long), [0, 0]);
  assert.equal(gone.asked.was, 0, 'and nothing is asked where anything was');
  strokes.set('tail', 20);
  s = strokes.at(gone, 100);
  assert.equal(s.long[0], 0, 'no dot, no stroke');
  assert.ok(near(s.long[1], 0.2));
  assert.equal(strokes.tail, 20);
});

test('it keeps nothing: the same tick is the same strokes however it was come to, played up to, stepped straight to, come back to, or with ticks passed over', () => {
  for (const tail of [12, 120, 500]) {
    const played = createStrokes({ tail }),
      thing = three();
    let last;
    for (let tick = 0; tick <= 130; tick++) last = played.at(thing, tick);
    const want = { path: Array.from(last.path), long: Array.from(last.long) },
      same = (s, how) => {
        assert.deepEqual(Array.from(s.path), want.path, how + ', a stroke of ' + tail);
        assert.deepEqual(Array.from(s.long), want.long, how + ', a stroke of ' + tail);
      };
    assert.ok(want.long[2] > 0, 'the young dot has a stroke');
    same(createStrokes({ tail }).at(three(), 130), 'stepped straight to');
    const back = createStrokes({ tail }),
      again = three();
    for (let tick = 0; tick <= 200; tick++) back.at(again, tick);
    same(back.at(again, 130), 'come back to');
    const skipping = createStrokes({ tail }),
      third = three();
    let s;
    for (let tick = 1; tick <= 130; tick += 3) s = skipping.at(third, tick);
    same(s, 'with ticks passed over');
    // (and of another thing altogether, it begins again with that)
    same(played.at(three(), 130), 'asked of another thing');
  }
});

test('at each asking it asks the thing once for its dots, and once for where they were at each place of a way but the last, which is where they are', () => {
  for (const tail of [12, 36, 500]) {
    const thing = three(),
      strokes = createStrokes({ tail });
    strokes.at(thing, 100);
    assert.deepEqual(thing.asked, { at: 1, was: placesFor(tail) - 1 }, 'a stroke of ' + tail);
    strokes.letGo();
    strokes.at(thing, 100);
    assert.deepEqual(thing.asked, { at: 2, was: 2 * (placesFor(tail) - 1) }, 'let go, and asked');
  }
});
