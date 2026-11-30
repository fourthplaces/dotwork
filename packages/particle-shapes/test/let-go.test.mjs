// PAINT LET GO, AND THEN GATHERED (change.js, "gathered").
//   node --test packages/particle-shapes/test/let-go.test.mjs
//
// Craig, 30 November, of the winds: "the transition effect still is a little disjointed,
// inconsistent. If these dabs are moving ... and they're pointed in a specific direction, that is
// the direction that they should be headed. And if they are stationary, like just static dabs,
// they should just drift apart and then move where they gravitate to next, just like a particle
// engine." Each test here is one clause of that, measured.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { change } from '../src/index.js';
import { PAGE } from '../src/page.js';
import { made, how, rows, row, cloud, lcg } from './by-hand.mjs';

const TAP = 50,
  // (a stream: so many dots about a place, all going across at one pace)
  PACE = 0.002,
  stream = (n, seed, home, cx, cy, half, pace = PACE) => {
    const R = lcg(seed);
    return Array.from({ length: n }, (_, i) => {
      const [x, y] = [cx + (R() * 2 - 1) * half, cy + (R() * 2 - 1) * half];
      return row(x, y, home, i, home, { xAt: tick => x + pace * tick });
    });
  },
  // (a still cloud about a place)
  still = (n, seed, home, cx, cy, half) =>
    cloud(n, seed, home, cx, half).map(v => ({ ...v, y: v.y + cy })),
  letGo = (more = {}) => how({ gathered: 1, onward: 0.2, apart: 0.08, drift: 0.4, alike: 1, ...more }),
  only = (c, tick, kind) => rows(c, tick).filter(v => v.kind === kind),
  off = (a, b) => [a.x - b.x, a.y - b.y],
  long = ([x, y]) => Math.hypot(x, y);

test('a dab that was heading somewhere goes on that way: it sets out with the motion it had, and is turned to its place only later', () => {
  const sea = stream(30, 3, 'sea', -0.5, 0, 0.1),
    gull = still(30, 5, 'gull', 0.2, 0.9, 0.1),
    c = change(made(sea), made(gull), letGo(), TAP),
    at = tick => only(c, tick, 'became'),
    home = at(TAP);
  assert.equal(home.length, 30);
  // (its motion does not leap at the tap: a pull begins there, and its step the tick after is
  // its step the tick before and one tick of that pull. Sent straight to its place at an even
  // pace, as a plain change sends it, its step leaps ten times as far.)
  const jolts = it => {
    const [before, now, after] = [TAP - 1, TAP, TAP + 1].map(tick => only(it, tick, 'became'));
    return now.map((v, k) => {
      const [was, is] = [off(v, before[k]), off(after[k], v)];
      return Math.hypot(is[0] - was[0], is[1] - was[1]);
    });
  };
  for (const jolt of jolts(c)) assert.ok(jolt < 0.0014, 'its step changed by ' + jolt);
  for (const jolt of jolts(change(made(sea), made(gull), how(), TAP)))
    assert.ok(jolt > 0.008, 'a plain change leaps: ' + jolt);
  // (for the first third of its way it has gone where it pointed: across, and no other way,
  // though its place is up and to the other side)
  for (const tick of [TAP + 5, TAP + 15, TAP + 30])
    at(tick).forEach((v, k) => {
      const [dx, dy] = off(v, home[k]);
      assert.ok(dx > 0 && Math.abs(dy) < dx * Math.tan(Math.PI / 12), 'at ' + tick + ' it has gone ' + [dx, dy]);
    });
  // (and it goes farther that way than its own motion alone would take it)
  at(TAP + 30).forEach((v, k) => assert.ok(v.x - home[k].x > PACE * 30 * 2));
});

test('a dab that stands sets out from rest and drifts off its own way: so they drift apart, and not all one way', () => {
  const boat = still(60, 7, 'boat', 0, 0, 0.05),
    gull = still(60, 9, 'gull', 0.1, 1, 0.05),
    c = change(made(boat), made(gull), letGo(), TAP),
    at = tick => only(c, tick, 'became'),
    home = at(TAP),
    middle = list => [list.reduce((s, v) => s + v.x, 0) / list.length, list.reduce((s, v) => s + v.y, 0) / list.length],
    spread = list => {
      const [mx, my] = middle(list);
      return list.reduce((s, v) => s + Math.hypot(v.x - mx, v.y - my), 0) / list.length;
    };
  // (from rest: two ticks on it has hardly moved)
  at(TAP + 2).forEach((v, k) => assert.ok(long(off(v, home[k])) < 0.002, 'it leapt'));
  // (a quarter of the way on they are farther from each other than they were)
  const then = at(TAP + 25);
  assert.ok(spread(then) > spread(home) * 1.3, spread(home) + ' apart, then ' + spread(then));
  // (each its own way: all of them together have gone hardly anywhere, though each has)
  const each = then.reduce((s, v, k) => s + long(off(v, home[k])), 0) / then.length,
    all = long(off({ x: middle(then)[0], y: middle(then)[1] }, { x: middle(home)[0], y: middle(home)[1] }));
  assert.ok(each > 0.03 && all < each / 2, 'each ' + each + ', all together ' + all);
});

test('then each is drawn to the place nearest WHERE THAT LEFT IT: paint that runs on takes the places ahead of it, though others are nearer behind', () => {
  // (the stream is about 0, going across; one thing lies just behind it, another where going
  // onward leaves it)
  const sea = stream(20, 3, 'sea', 0, 0, 0.05),
    behind = still(20, 5, 'behind', -0.25, 0, 0.05),
    ahead = still(20, 6, 'ahead', 0.48, 0, 0.05),
    there = [...behind, ...ahead],
    c = change(made(sea), made(there), letGo(), TAP),
    ends = only(c, TAP + 100, 'became');
  assert.equal(ends.length, 20);
  for (const v of ends) assert.ok(v.x > 0.3, 'it went to the thing behind it: ' + v.x);
  // (and the thing behind is made of paint that only comes)
  assert.equal(c.count.comes, 20);
  // (as it was, by the nearest place to where it IS, the stream turns back)
  const was = change(made(sea), made(there), how({ reach: 1 }), TAP),
    back = only(was, TAP + 100, 'became').filter(v => v.x < 0);
  assert.ok(back.length > 10, 'as it was, ' + back.length + ' go back');
});

test('it lands on its place and stays: slower and slower as it comes in, never past it, there on the last tick', () => {
  const boat = still(40, 7, 'boat', 0, 0, 0.1),
    gull = still(40, 9, 'gull', 0.6, 0.4, 0.1),
    there = made(gull),
    c = change(made(boat), there, letGo(), TAP),
    want = there.at(TAP + 100),
    place = v => ({ x: want.x[v.to], y: want.y[v.to] }),
    at = tick => only(c, tick, 'became');
  at(TAP + 100).forEach(v => assert.ok(long(off(v, place(v))) < 1e-6, 'it is not in its place'));
  let before = at(TAP + 80);
  for (let tick = TAP + 81; tick <= TAP + 100; tick++) {
    const now = at(tick);
    now.forEach((v, k) => {
      const [was, is] = [long(off(before[k], place(v))), long(off(v, place(v)))];
      assert.ok(is <= was + 1e-7, 'it went back out, at ' + tick);
    });
    before = now;
  }
  // (its last steps are next to nothing)
  const [a, b] = [at(TAP + 98), at(TAP + 99)];
  a.forEach((v, k) => assert.ok(long(off(b[k], v)) < 0.001));
});

test('what no place takes only goes: the way it was let go, farther, and thinning out; and it is the paint nearest a thing that makes it', () => {
  const sea = stream(60, 3, 'sea', 0, 0, 0.5),
    gull = still(10, 9, 'gull', 0.48, 0, 0.05),
    c = change(made(sea), made(gull), letGo(), TAP);
  assert.deepEqual([c.count.became, c.count.goes], [10, 50]);
  const home = only(c, TAP, 'goes');
  for (const tick of [TAP + 20, TAP + 50, TAP + 80])
    only(c, tick, 'goes').forEach((v, k) => {
      const [dx, dy] = off(v, home[k]);
      assert.ok(dx > 0 && Math.abs(dy) < 1e-6, 'it left its heading: ' + [dx, dy]);
    });
  // (farther than paint that is gathered goes onward: "drift" is twice "onward" here)
  only(c, TAP + 99, 'goes').forEach((v, k) => assert.ok(v.x - home[k].x > 0.2 * PAGE.wide * 0.7 * 1.5));
  // (and less and less of it is seen)
  let before = home;
  for (let tick = TAP + 10; tick <= TAP + 100; tick += 10) {
    const now = only(c, tick, 'goes');
    now.forEach((v, k) => assert.ok(v.seen <= before[k].seen + 1e-6));
    before = now;
  }
  only(c, TAP + 99, 'goes').forEach(v => assert.ok(v.seen < 0.02, 'still seen: ' + v.seen));
  // (the ten that make the gull are those that going onward leaves nearest her)
  const taken = only(c, TAP, 'became');
  for (const v of taken) assert.ok(Math.hypot(v.x + 0.48 - 0.48, v.y) < 0.35, 'from far off: ' + [v.x, v.y]);
});

test('a place whose dot is heading somewhere is come to from behind it; and paint that only comes there blows in from behind, the same', () => {
  const boat = still(20, 7, 'boat', 0, -0.8, 0.05),
    sea = stream(50, 3, 'sea', 0, 0, 0.3),
    there = made(sea),
    c = change(made(boat), there, letGo(), TAP);
  assert.deepEqual([c.count.became, c.count.comes], [20, 30]);
  for (const kind of ['became', 'comes'])
    for (const tick of [TAP + 92, TAP + 97]) {
      const q = there.at(tick),
        place = v => ({ x: q.x[v.to], y: q.y[v.to] });
      // (its place is going across: it is behind it, and all but level with it)
      for (const v of only(c, tick, kind)) {
        const [dx, dy] = off(v, place(v));
        assert.ok(dx < 0 && Math.abs(dy) < -dx * 0.5 + 1e-4, kind + ' at ' + tick + ' is ' + [dx, dy] + ' from its place');
      }
    }
});

test('"late": none, and every dot is let go at the tap, the one with less far to go there the sooner', () => {
  const boat = still(40, 7, 'boat', 0, 0, 0.6),
    gull = still(40, 9, 'gull', 0, 0.2, 0.6),
    c = change(made(boat), made(gull), letGo({ paces: { least: 0.5, most: 1, far: 1, uneven: 0, gusts: 0, late: 0 } }), TAP);
  let shorter = 0;
  for (let i = 0; i < c.n; i++) {
    if (c.kindOf(i) !== 'became') continue;
    assert.equal(c.made.wait[i], 0);
    if (c.made.takes[i] < 100) shorter++;
  }
  assert.ok(shorter > 10, 'only ' + shorter + ' are there sooner');
});
