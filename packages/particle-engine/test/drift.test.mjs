// EVERYTHING ARRIVES ON THE WIND, AND LEAVES ON IT (src/change.js, "drift").
//   node --test packages/particle-engine/test/drift.test.mjs
//
// Craig, 28 November, of every change: "there should be the wind going from and to all these
// objects." "It's either one of two things. If a particle is not used, then it kind of fades
// away in whatever direction, or it blows and gets reused, and this reuse is like wind coming
// in." So no dot appears or vanishes standing still: a dot that is not used drifts off as it
// fades, and a new one blows in as it appears.
//
// Measured before this was built: each faded where it was (change.js said so: "what is left
// over goes, or comes, where it is").
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { change, riverBetween } from '../src/index.js';
import { PAGE } from '../src/page.js';
import { made, how, rows, cloud, boatHere } from './by-hand.mjs';

const DRIFT = 0.25,
  FAR = DRIFT * PAGE.wide,
  leaves = cloud(40, 3, 'leaves', -0.6, 0.3),
  water = cloud(20, 9, 'water', 0.7, 0.3),
  only = (c, tick, kind) => rows(c, tick).filter(v => v.kind === kind),
  // (how far, and which way, each dot of a kind is at one tick from where it is at another)
  moved = (c, kind, from, to) => {
    const then = only(c, from, kind);
    return only(c, to, kind).map((v, k) => [v.x - then[k].x, v.y - then[k].y]);
  },
  river = (from, to) => riverBetween(from, to, 2);

test('told no drift, a dot that is not used fades where it is, and a new one comes up where it lands: as it always did', () => {
  const goes = change(made([...boatHere, ...leaves]), made(boatHere), how(), 0),
    comes = change(made(boatHere), made([...boatHere, ...leaves]), how(), 0);
  assert.equal(goes.count.goes, 40);
  assert.equal(comes.count.comes, 40);
  for (const [dx, dy] of [...moved(goes, 'goes', 0, 70), ...moved(comes, 'comes', 30, 100)])
    assert.deepEqual([dx, dy], [0, 0]);
});

test('a dot that is not used drifts off as it fades: all of them one way, on the wind of that change, each about so far', () => {
  const c = change(made([...boatHere, ...leaves]), made(boatHere), how({ drift: DRIFT }), 0);
  for (const v of only(c, 0, 'goes')) assert.equal(v.seen, 1, 'at the tap it is all there');
  const half = moved(c, 'goes', 0, 50),
    whole = moved(c, 'goes', 0, 99),
    [wx, wy] = [whole[0][0], whole[0][1]].map(v => v / Math.hypot(...whole[0]));
  whole.forEach(([dx, dy], k) => {
    const far = Math.hypot(dx, dy);
    assert.ok(far > 0.49 * FAR && far < 1.5 * FAR, 'it has gone ' + far + ' of about ' + FAR);
    assert.ok(Math.abs(dx / far - wx) < 1e-4 && Math.abs(dy / far - wy) < 1e-4, 'one wind');
    assert.ok(Math.abs(Math.hypot(...half[k]) - far * (50 / 99)) < 1e-3, 'evenly, by its ease');
  });
  for (const v of only(c, 99, 'goes')) assert.ok(v.seen < 0.02, 'and is all but gone: ' + v.seen);
  // (what stays is not touched)
  for (const [dx, dy] of moved(c, 'same', 0, 99)) assert.deepEqual([dx, dy], [0, 0]);
});

test('a new dot blows in as it appears: from up the same wind, and it lands on its own place in full sight', () => {
  const told = how({ drift: DRIFT, chance: 4 }),
    comes = change(made(boatHere), made([...boatHere, ...leaves]), told, 0),
    goes = change(made([...boatHere, ...leaves]), made(boatHere), told, 0);
  for (const v of only(comes, 1, 'comes')) assert.ok(v.seen < 0.02, 'hardly there: ' + v.seen);
  const blown = moved(comes, 'comes', 1, 100),
    gone = moved(goes, 'goes', 0, 99)[0],
    wind = gone.map(v => v / Math.hypot(...gone));
  for (const [dx, dy] of blown) {
    const far = Math.hypot(dx, dy);
    assert.ok(far > 0.48 * FAR && far < 1.5 * FAR, 'it came ' + far);
    assert.ok(Math.abs(dx / far - wind[0]) < 1e-3 && Math.abs(dy / far - wind[1]) < 1e-3);
  }
  const landed = only(comes, 100, 'comes'),
    want = made([...boatHere, ...leaves]).at(100);
  for (const v of landed) {
    assert.equal(v.seen, 1);
    assert.equal(v.x, want.x[v.to]);
    assert.equal(v.y, want.y[v.to]);
  }
});

test('where there is a river it goes by the river: a dot that is not used sets out the way one that flew from there would, and none leaps', () => {
  const c = change(made(leaves), made(water), how({ drift: DRIFT, river, ticks: 200 }), 0),
    back = change(made(water), made(leaves), how({ drift: DRIFT, river, ticks: 200 }), 0);
  assert.deepEqual([c.count.became, c.count.goes], [20, 20]);
  assert.deepEqual([back.count.became, back.count.comes], [20, 20]);
  for (const [one, kind] of [
    [c, 'goes'],
    [back, 'comes']
  ]) {
    let most = 0;
    for (let tick = 1; tick <= 199; tick++)
      for (const step of moved(one, kind, tick - 1, tick))
        most = Math.max(most, Math.hypot(...step));
    assert.ok(most < 0.05, kind + ': the most one goes in a tick is ' + most);
    const whole = kind === 'goes' ? moved(one, kind, 0, 199) : moved(one, kind, 1, 200);
    for (const [dx, dy] of whole) {
      const far = Math.hypot(dx, dy);
      assert.ok(far > 0.05 && far < 1.5 * FAR + 1e-6, kind + ' has gone ' + far);
    }
  }
  // (the way down the river from the leaves is toward the water)
  const mean = moved(c, 'goes', 0, 199).reduce((sum, [dx]) => sum + dx, 0) / 20;
  assert.ok(mean > 0, 'toward where the paint is going: ' + mean);
});

test('it is the same asked about any tick, in any order', () => {
  const c = change(made(leaves), made(water), how({ drift: DRIFT, river }), 0),
    first = rows(c, 40).map(v => [v.x, v.y, v.seen]);
  c.at(90);
  c.at(3);
  assert.deepEqual(rows(c, 40).map(v => [v.x, v.y, v.seen]), first);
});
