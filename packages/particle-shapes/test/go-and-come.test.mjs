// A CHANGE OF SCENE BY THE RULES CRAIG GAVE FOR ONE (docs/particle-ledger.md, sections 5 and 6).
//   node --test packages/particle-shapes/test/go-and-come.test.mjs
//
// Craig, 29 November, of fourteen ways across made without them: "None of these are landing. I
// think we had some formulas defined for the engine. Basic rules about how particles should
// behave". They are his, of 21 to 24 November. Each test here is one of them, measured:
//   5.2   "a particle can only go so far" ("reach")
//   6.12  "Yes, go and come": his plainest change, where no paint is used again ("reuses")
//   6.7   "Arriving would mirror the decay element ... One function. Mirrored." ("alike")
//   5.18  never both plainly seen and on its way: it goes out of sight where it is, and comes
//         up where it lands ("shows", "rests")
//   6.8   "Every leaving and every arriving in change takes the same time."
//   6.1   what is the same is not touched; 6.4 nothing overshoots
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { change } from '../src/index.js';
import { PAGE } from '../src/page.js';
import { made, how, rows, cloud, boatHere } from './by-hand.mjs';

const leaves = cloud(40, 3, 'leaves', -0.6, 0.3),
  water = cloud(30, 9, 'water', 0.7, 0.3),
  only = (c, tick, kind) => rows(c, tick).filter(v => v.kind === kind),
  far = (a, b) => Math.hypot(a.x - b.x, a.y - b.y),
  SHOWS = 0.4,
  REST = 10,
  // (the change by the rules, on a window of 100 ticks; an ease that is not the same either way
  // round, so that a mirror is seen to be one)
  byRules = (more = {}) =>
    how({ reuses: 0, alike: 1, shows: SHOWS, resting: REST, drift: 0.2, ease: 'easeIn', ...more }),
  counted = c => [c.count.became, c.count.goes, c.count.comes],
  A = [...boatHere, ...leaves],
  B = [...boatHere, ...water];

test('"reuses": of the paint nobody has a place for, only so much is used again for another thing; none, and it all goes and the new all comes', () => {
  const all = change(made(A), made(B), how({ drift: 0.2 }), 0),
    half = change(made(A), made(B), how({ drift: 0.2, reuses: 0.5 }), 0),
    none = change(made(A), made(B), how({ drift: 0.2, reuses: 0 }), 0);
  assert.deepEqual(counted(all), [30, 10, 0]);
  assert.deepEqual(counted(half), [15, 25, 15]);
  assert.deepEqual(counted(none), [0, 40, 30]);
  // (and nothing of the one thing is ever seen at the other: no dot crosses between them)
  for (let tick = 0; tick <= 100; tick += 5)
    for (const v of only(none, tick, 'goes')) assert.ok(v.x < 0.1, 'a leaf by the leaves: ' + v.x);
});

test('"reach": a particle can only go so far. Paint is used again only by a place that near, the nearest first; the rest goes, and the rest of the new comes', () => {
  // (leaves about -0.6, water about 0.7, each 0.3 either way: the nearest of them are 0.7 apart)
  const near = change(made(A), made(B), how({ reach: 0.02 }), 0),
    wide = change(made(A), made(B), how({ reach: 5 }), 0);
  assert.deepEqual(counted(near), [0, 40, 30]);
  assert.deepEqual(counted(wide), [30, 10, 0]);
  // (two clouds that lie over one another: every dot used again goes no farther than is said)
  const here = cloud(60, 5, 'spray', 0, 0.3),
    there = cloud(60, 6, 'foam', 0.05, 0.3),
    REACH = 0.05,
    c = change(made(here), made(there), how({ reach: REACH }), 0),
    at = made(here).at(0),
    was = { x: Float32Array.from(at.x), y: Float32Array.from(at.y) },
    will = made(there).at(0);
  let most = 0;
  for (let i = 0; i < c.n; i++) {
    if (c.kindOf(i) !== 'became') continue;
    const [a, b] = [c.fromRow[i], c.toRow[i]];
    most = Math.max(most, Math.hypot(will.x[b] - was.x[a], will.y[b] - was.y[a]));
  }
  assert.ok(c.count.became > 10, 'some are near enough: ' + c.count.became);
  assert.ok(most <= REACH * PAGE.wide + 1e-6, 'the farthest any goes is ' + most);
});

test('what is the same in both scenes is not touched: not where it is, and not how much of it is seen', () => {
  const c = change(made(A), made(B), byRules(), 0),
    was = only(c, 0, 'same');
  assert.equal(was.length, 6);
  for (let tick = 1; tick <= 100; tick += 3)
    only(c, tick, 'same').forEach((v, k) =>
      assert.deepEqual([v.x, v.y, v.seen], [was[k].x, was[k].y, 1])
    );
});

test('every leaving and every arriving takes the same time: all of the window, each resting as long at each end', () => {
  const c = change(made(A), made(B), byRules(), 0);
  for (let i = 0; i < c.n; i++) {
    if (c.kindOf(i) !== 'goes' && c.kindOf(i) !== 'comes') continue;
    assert.deepEqual([c.made.wait[i], c.made.takes[i], c.made.rests[i]], [0, 100, REST]);
  }
});

test('"alike": paint that only goes sinks to what it shows WHERE IT IS, then drifts on and is gone; it is never both plainly seen and on its way', () => {
  const c = change(made(A), made(B), byRules(), 0),
    at = tick => only(c, tick, 'goes'),
    home = at(0);
  for (const v of home) assert.equal(v.seen, 1, 'at the tap it is all there');
  // (while it lets go it has not moved)
  for (let tick = 1; tick <= REST; tick++)
    at(tick).forEach((v, k) => {
      assert.equal(far(v, home[k]), 0, 'it rests where it is');
      assert.ok(v.seen <= 1 && v.seen >= SHOWS - 1e-6);
    });
  at(REST).forEach(v => assert.ok(Math.abs(v.seen - SHOWS) < 1e-6, 'it shows so much: ' + v.seen));
  // (on its way it is never more seen than that, and less and less; and nothing overshoots: it
  // never turns back)
  let before = at(REST);
  for (let tick = REST + 1; tick <= 100 - REST; tick++) {
    const now = at(tick);
    now.forEach((v, k) => {
      assert.ok(v.seen <= SHOWS + 1e-6 && v.seen <= before[k].seen + 1e-6);
      assert.ok(far(v, home[k]) >= far(before[k], home[k]) - 1e-6, 'it goes on, and not back');
    });
    before = now;
  }
  at(100 - REST).forEach((v, k) => {
    assert.ok(v.seen < 1e-6, 'gone');
    assert.ok(far(v, home[k]) > 0.1, 'and it has drifted off');
  });
});

test('paint that only comes blows in no more seen than that, and comes up in full only once it is in its place', () => {
  const c = change(made(A), made(B), byRules(), 0),
    at = tick => only(c, tick, 'comes'),
    want = made(B).at(100),
    place = v => ({ x: want.x[v.to], y: want.y[v.to] });
  for (let tick = 1; tick < 100 - REST; tick++)
    for (const v of at(tick)) assert.ok(v.seen <= SHOWS + 1e-6, 'on its way it is seen ' + v.seen);
  // (it comes up only where it lands; and nothing overshoots: once there, it stays)
  for (let tick = 100 - REST; tick <= 100; tick++)
    for (const v of at(tick)) assert.ok(far(v, place(v)) < 1e-6, 'it is in its place');
  at(100 - REST).forEach(v => assert.ok(Math.abs(v.seen - SHOWS) < 1e-6));
  at(100).forEach(v => assert.equal(v.seen, 1));
});

test('arriving mirrors leaving, one function: a thing that comes is that thing going, played backwards, tick for tick', () => {
  const told = byRules({ chance: 4 }),
    goes = change(made(A), made(boatHere), told, 0),
    comes = change(made(boatHere), made(A), told, 0),
    left = only(goes, 0, 'goes'),
    lands = only(comes, 100, 'comes');
  assert.equal(left.length, 40);
  assert.equal(lands.length, 40);
  // (how far each drifts in all: a row that has gone holds nothing once the change is over)
  const ended = only(goes, 100 - REST, 'goes'),
    began = only(comes, REST, 'comes'),
    whole = k => far(ended[k], left[k]),
    wholeIn = k => far(began[k], lands[k]);
  for (let tick = 0; tick < 100; tick += 2) {
    const going = only(goes, tick, 'goes'),
      coming = only(comes, 100 - tick, 'comes');
    going.forEach((v, k) => {
      // (how far along its drift, as a share of it; and how much of it is seen)
      const out = far(v, left[k]) / whole(k),
        back = far(coming[k], lands[k]) / wholeIn(k),
        when = 'at tick ' + tick + ': ';
      assert.ok(Math.abs(out - back) < 1e-4, when + out + ' going, ' + back + ' coming');
      assert.ok(Math.abs(v.seen - coming[k].seen) < 1e-4, when + 'seen alike');
    });
  }
});

test('left as it was ("alike" not said), paint that only goes fades evenly all its way, and has no rest', () => {
  const told = how({ reuses: 0, shows: SHOWS, resting: REST, drift: 0.2 }),
    c = change(made(A), made(B), told, 0);
  for (let i = 0; i < c.n; i++) if (c.kindOf(i) === 'goes') assert.equal(c.made.rests[i], 0);
  for (const v of only(c, 50, 'goes'))
    assert.ok(Math.abs(v.seen - 0.5) < 0.02, 'half way, half seen: ' + v.seen);
});
