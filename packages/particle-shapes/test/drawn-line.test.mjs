// A DRAWN LINE, smoothed and measured (src/drawn-line.js): what an arrow on a painting becomes.
//   node --test packages/particle-engine/test/drawn-line.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { drawnLine, spiral } from '../src/drawn-line.js';

const near = (a, b, by, what) => assert.ok(Math.abs(a - b) <= by, what + ': ' + a + ' and ' + b);
// A line with a bend in it: along, then up.
const bent = [
  [0, 0],
  [1, 0],
  [2, 0],
  [2, 1],
  [2, 2]
];

test('a line goes through every point it was drawn through, from the first to the last', () => {
  const line = drawnLine(bent),
    at = [0, 0, 0, 0];
  line.where(0, at);
  near(at[0], 0, 1e-9, 'it begins across');
  near(at[1], 0, 1e-9, 'it begins down');
  line.where(1, at);
  near(at[0], 2, 1e-6, 'it ends across');
  near(at[1], 2, 1e-6, 'it ends down');
  for (const [x, y] of bent) near(line.nearest(x, y).away, 0, 0.02, 'through ' + x + ', ' + y);
});

test('it is asked by its length: a straight line two long is two long, and even steps along a bent one are evenly far apart', () => {
  const straight = drawnLine([
    [0, 0],
    [2, 0]
  ]);
  near(straight.length, 2, 1e-9, 'a straight line');
  const line = drawnLine(bent),
    a = [0, 0, 0, 0],
    b = [0, 0, 0, 0];
  near(line.length, 4, 0.15, 'two along and two up, less what the bend cuts off');
  let least = Infinity,
    most = 0;
  for (let k = 0; k < 50; k++) {
    line.where(k / 50, a);
    line.where((k + 1) / 50, b);
    const step = Math.hypot(b[0] - a[0], b[1] - a[1]);
    least = Math.min(least, step);
    most = Math.max(most, step);
  }
  assert.ok(most < least * 1.02, 'steps from ' + least + ' to ' + most);
});

test('which way is to one side is one long, at right angles to the way the line goes, and turns smoothly round a bend', () => {
  const line = drawnLine(bent),
    a = [0, 0, 0, 0],
    b = [0, 0, 0, 0];
  let turned = 0;
  for (let k = 0; k < 400; k++) {
    line.where(k / 400, a);
    line.where((k + 1) / 400, b);
    near(Math.hypot(a[2], a[3]), 1, 1e-9, 'how long the side is');
    const goes = Math.hypot(b[0] - a[0], b[1] - a[1]);
    near(((b[0] - a[0]) * a[2] + (b[1] - a[1]) * a[3]) / goes, 0, 0.05, 'at right angles');
    turned = Math.max(turned, Math.hypot(b[2] - a[2], b[3] - a[3]));
  }
  // (round a square corner the side turns a quarter turn in all: 1.4 from where it was)
  assert.ok(turned < 0.1, 'in one four-hundredth of the line the side turns ' + turned);
});

test('the place on it nearest a point: how far along, how far to one side, and which side; a point past its end is beyond it', () => {
  const line = drawnLine([
      [0, 0],
      [1, 0],
      [2, 0]
    ]),
    one = line.nearest(0.5, 0.3),
    other = line.nearest(0.5, -0.3);
  near(one.u, 0.25, 0.01, 'how far along');
  near(Math.abs(one.beside), 0.3, 0.01, 'how far to one side');
  near(one.beside, -other.beside, 1e-9, 'the other side');
  near(one.away, 0.3, 0.01, 'how far away');
  assert.equal(one.beyond, false);
  assert.equal(line.nearest(-0.4, 0.1).beyond, true, 'before its start');
  assert.equal(line.nearest(2.4, 0.1).beyond, true, 'past its end');
  assert.equal(line.nearest(1.99, 0.1).beyond, false, 'beside its end');
});

test('asking where it is writes into what it is given, and makes nothing; a line of one point is refused', () => {
  const line = drawnLine(bent),
    into = [9, 9, 9, 9];
  assert.equal(line.where(0.5, into), into);
  assert.ok(into.every(Number.isFinite) && into[0] !== 9);
  assert.throws(() => drawnLine([[0, 0]]), /two points/);
});

test('a spiral goes round its middle so many times, in toward it or out from it; across and down are one measure, so it is round', () => {
  const inward = spiral({ at: [0.1, -0.2], size: 0.4, turns: 2, inward: true }),
    outward = spiral({ at: [0.1, -0.2], size: 0.4, turns: 2, inward: false }),
    from = ([x, y]) => Math.hypot(x - 0.1, y + 0.2);
  near(from(inward[0]), 0.4, 1e-9, 'it begins its size from the middle');
  near(from(inward[inward.length - 1]), 0.4 * 0.15, 1e-9, 'and ends near it');
  near(from(outward[0]), 0.4 * 0.15, 1e-9, 'outward, it begins near the middle');
  let round = 0;
  for (let k = 1; k < inward.length; k++) {
    const a = inward[k - 1],
      b = inward[k];
    let by =
      Math.atan2(-(b[1] + 0.2), b[0] - 0.1) - Math.atan2(-(a[1] + 0.2), a[0] - 0.1);
    if (by < -Math.PI) by += 2 * Math.PI;
    round += by;
  }
  near(round / (2 * Math.PI), 2, 1e-6, 'how many times round');
});
