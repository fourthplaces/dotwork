// A CHANGE OF PAGE.
//   node --test packages/particle-engine/test/change.test.mjs
//
// From docs/particle-named-dots.md, section 6, with docs/particle-coming-and-going.md. It holds
// what Craig judged right on the way here:
//   "Yeah dots should have names or IDs right?"
//       a dot is its ID and its props
//   "From A to B, find your nearest river that flows into the nearest delta."
//       rivers and deltas: "Yes, that's it"
//   "We fit everything in, we'll say 3 seconds, but within ... those 3 seconds, some transitions
//    may be faster than others."
//       one window
// The pictures it is held on are made by hand (by-hand.mjs); the book's own are in book.test.mjs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  PROPS,
  ticksOf,
  change,
  riverBetween
} from '../src/index.js';
import { earlier } from './shared.mjs';
import {
  made,
  row,
  how,
  rows,
  inSight,
  far,
  cloud,
  count,
  boatHere,
  boatThere,
  paced,
  her,
  first,
  second,
  level,
  column,
  times,
  windy,
  again
} from './by-hand.mjs';

test('a dot that is in both scenes is the same dot: it is found by whose it is and which place of theirs, wherever it is in the list', () => {
  const c = change(made(boatHere), made(boatThere), how(), 0);
  assert.equal(c.n, 6);
  assert.deepEqual(count(c), { same: 6, turned: 0, became: 0, goes: 0, comes: 0 });
  for (const v of rows(c, 50)) {
    assert.equal(v.kind, 'same');
    const place = boatHere[v.from].place;
    assert.equal(boatThere[v.to].place, place);
    assert.ok(
      Math.abs(v.x - (place * 0.1 + 0.25)) < 1e-5 && Math.abs(v.y - 0.15) < 1e-5,
      'it is half way along the straight way'
    );
    assert.equal(v.seen, 1);
  }
});
test('what is the same in both scenes is not touched: at every tick it is exactly as it would have been, whatever river and pacing the change has', () => {
  const P = made(boatHere, 0.01),
    Q = made(boatHere.slice().reverse(), 0.01),
    c = change(
      P,
      Q,
      how({ ease: 'easeInOut', river: (from, to) => riverBetween(from, to, 2), paces: paced }),
      7
    );
  for (const tick of [7, 8, 30, 77, 107, 300]) {
    const d = c.at(tick),
      want = made(boatHere, 0.01).at(tick);
    for (let i = 0; i < c.n; i++) {
      const a = c.fromRow[i];
      assert.equal(d.x[i], want.x[a]);
      assert.equal(d.y[i], want.y[a]);
      assert.equal(d.seen[i], 1);
    }
  }
});
test('an entity that is another form of itself keeps its dots: each goes to a dot of hers, straight and in full sight, by no river', () => {
  const c = change(
    made(first),
    made(second),
    how({
      river: (from, to) => ({
        route: (x, y, tx, ty) => [
          [x, y + 5],
          [tx, ty + 5]
        ]
      })
    }),
    0
  );
  assert.deepEqual(count(c), { same: 0, turned: 5, became: 4, goes: 2, comes: 0 });
  assert.equal(c.n, 11);
  for (const v of rows(c, 50))
    if (v.kind === 'turned') {
      assert.equal(first[v.from].entity, 'her');
      assert.equal(second[v.to].entity, 'her');
      assert.ok(Math.abs(v.seen - 1) < 1e-6);
      const a = first[v.from],
        b = second[v.to];
      assert.ok(
        Math.abs(v.x - (a.x + b.x) / 2) < 1e-5 && Math.abs(v.y - (a.y + b.y) / 2) < 1e-5,
        'it went by the river'
      );
    }
});
// THE REST: which dot goes to which place is by chance, among what is free; what is left over goes
// or comes where it is.
test('paint that is free becomes what is free to be gone to, each dot once; when the scenes have different amounts, what is left over goes, or comes, where it is', () => {
  const A = cloud(50, 3, 'leaves'),
    B = cloud(30, 9, 'water'),
    c = change(made(A), made(B), how(), 0);
  assert.deepEqual(count(c), { same: 0, turned: 0, became: 30, goes: 20, comes: 0 });
  assert.equal(c.n, 50);
  const usedA = new Set(),
    usedB = new Set();
  for (let i = 0; i < c.n; i++) {
    if (c.fromRow[i] >= 0) {
      assert.ok(!usedA.has(c.fromRow[i]));
      usedA.add(c.fromRow[i]);
    }
    if (c.toRow[i] >= 0) {
      assert.ok(!usedB.has(c.toRow[i]));
      usedB.add(c.toRow[i]);
    }
  }
  assert.equal(usedA.size, 50);
  assert.equal(usedB.size, 30);
  for (const tick of [0, 40, 99])
    for (const v of rows(c, tick))
      if (v.kind === 'goes') {
        assert.ok(far(v, A[v.from]) < 1e-6, 'paint that only goes went somewhere');
        assert.ok(Math.abs(v.seen - (1 - tick / 100)) < 1e-6);
      }
  assert.deepEqual(
    inSight(c, 100),
    inSight({ n: 30, at: t => made(B).at(t) }, 100),
    'at the end, what is in sight is the second scene and nothing else'
  );
  const back = change(made(B), made(A), how(), 0);
  assert.deepEqual(count(back), { same: 0, turned: 0, became: 30, goes: 0, comes: 20 });
  for (const v of rows(back, 40))
    if (v.kind === 'comes') {
      assert.ok(far(v, A[v.to]) < 1e-6);
      assert.ok(Math.abs(v.seen - 0.4) < 1e-6);
    }
});
test('which dot goes to which place is by chance: the same chance is the same answer, and another chance another', () => {
  const mk = chance =>
      change(made(cloud(40, 3, 'leaves')), made(cloud(40, 9, 'water')), how({ chance }), 0),
    a = mk(1),
    b = mk(1),
    c = mk(2);
  assert.deepEqual(Array.from(a.toRow), Array.from(b.toRow));
  assert.notDeepEqual(Array.from(a.toRow), Array.from(c.toRow));
  // (by chance: not the nearest. Half of them, at least, go farther than their nearest place)
  const A = cloud(40, 3, 'leaves'),
    B = cloud(40, 9, 'water');
  let farther = 0;
  for (let i = 0; i < a.n; i++) {
    const mine = far(A[a.fromRow[i]], B[a.toRow[i]]),
      nearest = Math.min(...B.map(v => far(A[a.fromRow[i]], v)));
    if (mine > nearest + 1e-9) farther++;
  }
  assert.ok(farther > 20, 'only ' + farther + ' of 40 go farther than their nearest place');
});
test('a change makes its river from the paint that is free to travel and the places free to be gone to, and from nothing else; and the paint goes by it', () => {
  let shown = null;
  const P = made([...boatHere, ...cloud(40, 3, 'leaves', -0.8, 0.2)]),
    Q = made([...boatThere, ...cloud(30, 9, 'water', 0.8, 0.2)]);
  const c = change(
    P,
    Q,
    how({
      river: (from, to) => {
        shown = { from, to };
        return riverBetween(from, to, 2);
      }
    }),
    0
  );
  assert.equal(shown.from.n, 40);
  assert.equal(shown.to.n, 30);
  assert.ok(
    Array.from(shown.from.x).every(x => x < -0.5) && Array.from(shown.to.x).every(x => x > 0.5),
    'the boat was shown to it'
  );
  assert.deepEqual(count(c), { same: 6, turned: 0, became: 30, goes: 10, comes: 0 });
  let sum = 0,
    n = 0;
  for (let i = 0; i < c.n; i++)
    if (c.kindOf(i) === 'became') {
      sum += Math.abs(c.at(c.way.wait[i] + c.way.takes[i] * 0.5).x[i]);
      n++;
    }
  assert.ok(
    sum / n < 0.45,
    'half way dots are ' + sum / n + ' from the middle, where the one stream is'
  );
});
test('"keeps": how closely paint keeps to its river. Wholly, and half way a dot is on it; not at all, and its way is straight; and some more loosely than others by chance, so that a stream has some width', () => {
  const ys = Array.from({ length: 40 }, (_, i) => 0.1 + 0.005 * i),
    wide = more => {
      const c = change(
          made(column(-1, 'leaves', ys)),
          made(column(1, 'water', ys)),
          how({ river: level, ...more }),
          0
        ),
        v = rows(c, 50).map(r => r.y);
      return [Math.min(...v), Math.max(...v)];
    };
  const on = wide({ keeps: 1, loose: 0 });
  assert.ok(on[0] > -0.01 && on[1] < 0.01, 'kept wholly they are at ' + on);
  const off = wide({ keeps: 0 });
  assert.ok(off[0] > 0.09 && off[1] > 0.2, 'not kept at all they are at ' + off);
  const loose = wide({ keeps: 1, loose: 0.5 });
  assert.ok(
    loose[1] - loose[0] > 0.03 && loose[1] < 0.2,
    'kept loosely they are ' + (loose[1] - loose[0]) + ' wide'
  );
  // (by chance: dots that set out from one place, for one place, are still not all as close)
  const one = Array.from({ length: 40 }, () => 0.2),
    spread = more => {
      const c = change(
          made(column(-1, 'leaves', one)),
          made(column(1, 'water', one)),
          how({ river: level, keeps: 1, ...more }),
          0
        ),
        v = rows(c, 50).map(r => r.y);
      return Math.max(...v) - Math.min(...v);
    };
  assert.ok(spread({ loose: 0.5 }) > 0.03, 'all as close: ' + spread({ loose: 0.5 }));
  assert.ok(spread({ loose: 0 }) < 1e-6, 'with no looseness they differ');
});
// Craig: "figure out how we can get the particles to fade out during transition into
// almost black and then fade into the color that they find themselves in. Is that an easy thing to
// do with our transition logic?" It is: how much of a dot is seen is a prop like any other, and a
// dot's way may carry any prop. "shows": how much of a travelling dot is seen on its way. It goes
// out of sight as it sets out, travels so, and comes up as it arrives.
test('"shows": a travelling dot goes out of sight where it is, then goes, and comes up where it lands, in the colour of the place it has come to', () => {
  const A = [row(-1, 0, 'leaves', 0, 'leaves', { red: 240 })],
    B = [row(1, 0, 'water', 0, 'water', { red: 20 })];
  for (const river of [undefined, level]) {
    const c = change(made(A), made(B), how({ river, shows: 0.1, resting: 10 }), 0),
      at = tick => {
        const d = c.at(tick);
        return { seen: d.seen[0], red: d.r[0], x: d.x[0] };
      };
    assert.equal(at(0).seen, 1);
    assert.equal(at(100).seen, 1);
    assert.equal(at(0).red, 240);
    assert.equal(at(100).red, 20);
    /* IT GOES OUT WHERE IT IS: ten ticks, and it has not moved */ assert.ok(
      at(5).seen < 1 && at(5).seen > at(10).seen,
      'it is seen ' + at(5).seen + ' then ' + at(10).seen
    );
    assert.ok(Math.abs(at(10).seen - 0.1) < 1e-5);
    for (const tick of [3, 10]) {
      assert.equal(at(tick).x, -1, 'at tick ' + tick + ' it has left its place');
      assert.equal(at(tick).red, 240);
    }
    /* THEN IT GOES, as little seen as that all the way */ for (const tick of [11, 30, 50, 70, 89])
      assert.ok(
        Math.abs(at(tick).seen - 0.1) < 1e-5,
        'at tick ' + tick + ' it is seen ' + at(tick).seen
      );
    assert.ok(Math.abs(at(50).x) < 1e-5, 'half way it is at ' + at(50).x);
    // AND IT COMES UP WHERE IT LANDS: it is there ten ticks before its time is up, in the colour of
    // that place
    for (const tick of [90, 97]) {
      assert.ok(Math.abs(at(tick).x - 1) < 1e-6, 'at tick ' + tick + ' it is at ' + at(tick).x);
      assert.equal(at(tick).red, 20);
    }
    assert.ok(Math.abs(at(90).seen - 0.1) < 1e-5 && at(95).seen > at(90).seen && at(95).seen < 1);
  }
  /* (and left alone, it is in full sight all the way and rests nowhere, as it was) */ const plain =
    change(made(A), made(B), how(), 0);
  assert.equal(plain.at(50).seen[0], 1);
  assert.ok(Math.abs(plain.at(5).x[0] - -0.9) < 1e-5);
});
test('"comes": how long a travelling dot takes to go out where it is, and to come up where it lands. Never more than a third of its own time each; and paint in full sight all the way does not rest', () => {
  const A = [row(-1, 0, 'leaves', 0, 'leaves')],
    B = [row(1, 0, 'water', 0, 'water')],
    at = (more, tick) => {
      const d = change(made(A), made(B), how({ shows: 0.1, ...more }), 0).at(tick);
      return { seen: d.seen[0], x: d.x[0] };
    };
  assert.equal(at({ resting: 20 }, 20).x, -1);
  assert.ok(at({ resting: 20 }, 10).seen > 0.3, 'with twice as long it is no slower to go');
  assert.ok(Math.abs(at({ resting: 20 }, 20).seen - 0.1) < 1e-5);
  assert.ok(Math.abs(at({ resting: 20 }, 80).x - 1) < 1e-6);
  /* (a third of its time at most: of a hundred ticks, 33) */ assert.equal(
    at({ resting: 80 }, 33).x,
    -1
  );
  assert.ok(at({ resting: 80 }, 36).x > -1);
  assert.ok(Math.abs(at({ resting: 80 }, 50).x) < 1e-5);
  assert.ok(Math.abs(at({ resting: 80 }, 67).x - 1) < 1e-6);
  /* (no time at all: it is dimmed at a stroke, and goes all its time) */ assert.ok(
    Math.abs(at({ resting: 0 }, 1).seen - 0.1) < 1e-5
  );
  assert.ok(at({ resting: 0 }, 1).x > -1);
  /* (in full sight it does not rest, whatever "comes" is) */ assert.ok(
    Math.abs(change(made(A), made(B), how({ resting: 20 }), 0).at(10).x[0] - -0.8) < 1e-5
  );
});
test('an entity that is the same painting, only somewhere else and another size, keeps each dot at the place of the same number: though another place of hers is nearer', () => {
  // (eight places in a row; the last two are close together, and in the second picture they have
  // changed sides: so the nearest place to each is the other's)
  const xs = [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.601],
    swapped = [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6011, 0.6],
    A = made(xs.map((x, i) => row(x, 0, 'her|side', i, 'her', { shape: 1 }))),
    B = made(swapped.map((x, i) => row(2 * x + 3, 1, 'her|front', i, 'her', { shape: 1 }))),
    c = change(A, B, how(), 0);
  assert.equal(c.count.turned, 8);
  for (let i = 0; i < c.n; i++)
    assert.equal(A.place[c.fromRow[i]], B.place[c.toRow[i]], 'the dot of place ' + i);
  // (with no shape said, each goes to the nearest of hers: and the two change places)
  const plain = change(
    made(xs.map((x, i) => row(x, 0, 'her|side', i, 'her'))),
    made(swapped.map((x, i) => row(2 * x + 3, 1, 'her|front', i, 'her'))),
    how(),
    0
  );
  assert.ok([...plain.fromRow].some((a, i) => a !== plain.toRow[i]), 'by nearest, none changed');
});

test('every row of a change says whose it is: a dot that only goes is still of the entity it was, and one that only comes of the one it will be', () => {
  const sun = row(1, 1, 'sun|one', 0, 'sun'),
    withSun = made([...boatHere, sun]),
    without = made(boatThere),
    sets = change(withSun, without, how(), 0),
    rises = change(without, withSun, how(), 0),
    only = (c, kind) => [...Array(c.n).keys()].filter(i => c.kindOf(i) === kind);
  assert.equal(only(sets, 'goes').length, 1);
  assert.equal(only(rises, 'comes').length, 1);
  assert.equal(sets.entity[only(sets, 'goes')[0]], withSun.entity[6]);
  assert.equal(rises.entity[only(rises, 'comes')[0]], withSun.entity[6]);
  assert.notEqual(withSun.entity[6], withSun.entity[0], 'the sun is the boat');
});

// Craig, of the storybook (27 November): "make sure when transitioning that the pills dim as
// well" "it's jarring to see colors fly around". Asked which paint: "Everything that moves".
// And on 28 November, seeing the bird and the boat fade: "I want the flying particles to fade
// out more. The entities that are solid shouldn't fade."
test('"shows" is for paint that flies to another thing: it goes out of sight where it is and comes up where it lands; an entity in another form of itself, and what stays, are in full sight all the way', () => {
  const c = change(
      made([...boatHere, ...first]),
      made([...boatThere, ...second]),
      how({ shows: 0.1, resting: 10 }),
      0
    ),
    only = kind => [...Array(c.n).keys()].filter(i => c.kindOf(i) === kind),
    seenAt = (tick, i) => c.at(tick).seen[i];
  assert.ok(only('turned').length > 0 && only('became').length > 0);
  for (const i of only('became')) {
    assert.equal(seenAt(0, i), 1, 'at the tap');
    assert.ok(Math.abs(seenAt(50, i) - 0.1) < 1e-5, 'it is seen ' + seenAt(50, i));
    assert.equal(seenAt(c.lasts, i), 1, 'when it has landed');
  }
  // (hers in another form: a solid thing, in full sight at every tick)
  for (const i of only('turned'))
    for (const tick of [0, 5, 50, c.lasts - 5, c.lasts])
      assert.equal(seenAt(tick, i), 1, 'turned, at tick ' + tick);
  // (it goes out where it is: while it rests it has not moved; and it comes up where it lands)
  const [one] = only('became'),
    x = tick => c.at(tick).x[one];
  assert.equal(x(8), x(0));
  assert.ok(seenAt(5, one) < 1 && seenAt(5, one) > seenAt(10, one));
  assert.notEqual(x(50), x(0));
  assert.equal(x(c.lasts - 8), x(c.lasts));
  assert.ok(seenAt(c.lasts - 5, one) > 0.1 && seenAt(c.lasts - 5, one) < 1);
  // (what is the same dot in the same place of both scenes goes nowhere, and is not dimmed)
  const P = made(boatHere),
    stays = change(P, made(boatHere), how({ shows: 0.1, resting: 10 }), 0);
  assert.equal(stays.count.same, boatHere.length);
  for (const v of rows(stays, 50)) assert.equal(v.seen, 1, v.kind + ' is seen ' + v.seen);
  // (and left alone, "shows" at 1, nothing rests and nothing is dimmed)
  const plain = change(made(boatHere), made(boatThere), how(), 0);
  for (const v of rows(plain, 50)) assert.equal(v.seen, 1);
  assert.notEqual(plain.at(5).x[0], plain.at(0).x[0]);
});
test('one window: within it dots set out at different times, some are quicker than others, and all of it fits: none arrives after it, and the last arrives as it ends', () => {
  const c = change(
      made(cloud(300, 3, 'leaves')),
      made(cloud(300, 9, 'water')),
      how({ paces: { least: 0.3, most: 0.8, far: 3, uneven: 0.4, gusts: 0 } }),
      0
    ),
    t = times(c);
  assert.equal(t.length, 300);
  assert.equal(c.lasts, 100);
  assert.equal(c.done(99), false);
  assert.equal(c.done(100), true);
  // (a dot's wait and its length are whole ticks, as the window is: so the last arrives on the last
  // tick exactly, not nearly)
  let last = 0;
  for (const v of t) {
    assert.ok(
      Number.isInteger(v.wait) && Number.isInteger(v.takes),
      'a dot waits ' + v.wait + ' and takes ' + v.takes
    );
    assert.ok(
      v.wait >= 0 && v.takes > 0 && v.wait + v.takes <= 100,
      'a dot arrives at ' + (v.wait + v.takes)
    );
    last = Math.max(last, v.wait + v.takes);
  }
  assert.equal(last, 100);
  assert.equal(ticksOf(c.way), 100);
  const spread = list => {
    const m = list.reduce((a, b) => a + b, 0) / list.length;
    return Math.sqrt(list.reduce((a, b) => a + (b - m) * (b - m), 0) / list.length);
  };
  assert.ok(spread(t.map(v => v.wait)) > 8, 'they set out together');
  assert.ok(spread(t.map(v => v.takes)) > 3, 'they all take as long');
  const half = t.map(v => (50 - v.wait) / v.takes);
  assert.ok(
    half.filter(u => u <= 0).length > 15 &&
      half.filter(u => u > 0 && u < 1).length > 60 &&
      half.filter(u => u >= 1).length > 15,
    'half way: ' +
      half.filter(u => u <= 0).length +
      ' waiting, ' +
      half.filter(u => u > 0 && u < 1).length +
      ' going, ' +
      half.filter(u => u >= 1).length +
      ' there'
  );
});
test('a dot with farther to go takes longer, so that they go at about one speed; and none takes less than the least', () => {
  const c = change(
      made([row(-1, 0, 'a', 0)]),
      made([row(-0.5, 0, 'b', 0)]),
      how({ paces: { least: 0.3, most: 0.6, far: 1, uneven: 0, gusts: 0 } }),
      0
    ),
    d = change(
      made([row(-1, 0, 'a', 0), row(-1, 0.8, 'a', 1)]),
      made([row(0.5, 0, 'b', 0), row(-0.99, 0.8, 'b', 1)]),
      how({ paces: { least: 0.3, most: 0.6, far: 1, uneven: 0, gusts: 0 } }),
      0
    );
  assert.equal(times(c).length, 1);
  const t = times(d),
    ways = t.map(v => {
      const a = [
          [-1, 0],
          [-1, 0.8]
        ][v.from],
        b = [
          [0.5, 0],
          [-0.99, 0.8]
        ][d.toRow[v.from]];
      return Math.hypot(a[0] - b[0], a[1] - b[1]);
    });
  const long = t[ways[0] > ways[1] ? 0 : 1],
    short = t[ways[0] > ways[1] ? 1 : 0];
  assert.ok(
    long.takes > short.takes * 1.2,
    'the longer way does not take longer: ' + long.takes + ' and ' + short.takes
  );
  assert.ok(
    short.takes / long.takes >= 0.3 / 0.6 - 1e-3,
    'one took less than the least: ' + short.takes + ' beside ' + long.takes
  );
});
test('in gusts: dots claimed by one river set out near each other in time, and the rivers at different times', () => {
  const A = [
      ...[0, 1, 2, 3, 4].map(i => row(-1 + i * 0.05, 0.02 * i, 'leaves', i)),
      ...[0, 1, 2, 3, 4].map(i => row(-1 + i * 0.05, 1 + 0.02 * i, 'leaves', 5 + i))
    ],
    B = A.map((v, i) => row(v.x + 0.5, v.y, 'water', i));
  const c = change(
      made(A),
      made(B),
      how({
        river: level,
        keeps: 0,
        paces: { least: 0.5, most: 0.5, far: 1, uneven: 0, gusts: 1 }
      }),
      0
    ),
    t = times(c),
    low = t.filter(v => v.from < 5).map(v => v.wait),
    high = t.filter(v => v.from >= 5).map(v => v.wait);
  assert.ok(
    Math.max(...low) - Math.min(...low) < 1e-3 && Math.max(...high) - Math.min(...high) < 1e-3,
    'dots of one river set out apart'
  );
  assert.ok(Math.abs(low[0] - high[0]) > 1, 'the two rivers set out together');
});
test('both scenes move, and a dot leaves as its A dot was going and arrives as its B dot is going; between, it never leaps', () => {
  const P = made(cloud(200, 3, 'leaves'), 0.004),
    Q = made(cloud(200, 9, 'water'), -0.003),
    c = change(P, Q, windy(), 20);
  const xy = tick => {
    const d = c.at(tick);
    return Array.from({ length: c.n }, (_, i) => [d.x[i], d.y[i], d.seen[i], d.id[i]]);
  };
  let last = xy(19),
    worst = 0;
  for (let tick = 20; tick <= 20 + c.lasts + 3; tick++) {
    const now = xy(tick);
    for (let i = 0; i < c.n; i++) {
      if (!(now[i][2] > 0 && last[i][2] > 0)) continue;
      const step = Math.hypot(now[i][0] - last[i][0], now[i][1] - last[i][1]);
      worst = Math.max(worst, step);
      if (tick !== 20 + c.lasts)
        assert.equal(now[i][3], last[i][3], 'a dot became another, with nothing ending');
      if (tick === 21 && c.fromRow[i] >= 0)
        assert.ok(
          Math.abs(now[i][0] - last[i][0] - 0.004) < 0.002,
          "its first step is not its A dot's"
        );
      if (tick === 20 + c.lasts + 2 && c.toRow[i] >= 0)
        assert.ok(
          Math.abs(now[i][0] - last[i][0] + 0.003) < 1e-4,
          "its last step is not its B dot's"
        );
    }
    last = now;
  }
  assert.ok(worst < 0.08, 'a dot went ' + worst + ' in one tick');
});
test('it is worked out from the tick alone, and what is settled at the tap is settled by nothing but the two scenes and the tick: asked twice, or made twice, it is the same', () => {
  const mk = () =>
      change(
        made(cloud(200, 3, 'leaves'), 0.004),
        made(cloud(200, 9, 'water'), -0.003),
        windy(),
        20
      ),
    a = mk(),
    b = mk();
  const all = (c, tick) => {
    const d = c.at(tick);
    return [...PROPS.map(p => Array.from(d[p])), Array.from(d.id)];
  };
  const once = all(a, 61);
  all(a, 240);
  all(a, 22);
  assert.deepEqual(all(a, 61), once);
  assert.deepEqual(all(b, 61), once);
  assert.deepEqual(Array.from(a.fromRow), Array.from(b.fromRow));
});
test('a place that holds nothing at a tick is not seen at that end, and the dot is on its other end', () => {
  const A = boatHere.map((v, i) => (i === 2 ? { ...v, holds: tick => tick < 30 || tick > 60 } : v)),
    c = change(made(A), made(boatThere), how(), 0),
    mine = tick => rows(c, tick).find(v => v.from === 2);
  assert.ok(Math.abs(mine(20).seen - 1) < 1e-6);
  const v = mine(40),
    b = boatThere[v.to];
  assert.ok(Math.abs(v.seen - 0.4) < 1e-6, 'it is seen ' + v.seen);
  assert.ok(far(v, b) < 1e-6);
  assert.ok(Math.abs(mine(80).seen - 1) < 1e-6);
});
// A DOT SETS OUT ONLY IF IT WILL LAST THE JOURNEY (docs/particle-coming-and-going.md, 11).
// Before, it set out regardless, and was cut short on the way when the place it left, or
// the place it was going to, began again with another dot: 1 to 7 in a hundred never arrived. And
// so that a stroke would not join the dot that was cut to the one that came after, a travelling dot
// had a name of its own, "of the two it goes between", and was named again when it arrived: which
// is what made every stroke start again at the end of a page turn. Now it is settled at the tap,
// from how long each dot says it has left; every dot that sets out arrives; and it has one name all
// the way, the name of the dot it becomes.
test('a dot sets out only if it, and the dot it would become, will both last the window. One that will not goes where it is, as it would at rest; and the place it would have gone to comes where it is', () => {
  const c = change(
    made([row(-1, 0, 'leaves', 0, 'leaves', again)]),
    made([row(1, 0.5, 'water', 0)]),
    how(),
    0
  );
  assert.deepEqual(count(c), { same: 0, turned: 0, became: 0, goes: 1, comes: 1 });
  const at = (ch, tick, kind) => rows(ch, tick).find(v => v.kind === kind);
  assert.ok(
    Math.abs(at(c, 40, 'goes').x - -1) < 1e-6 && Math.abs(at(c, 40, 'goes').seen - 0.6) < 1e-5,
    'it has left its place'
  );
  assert.ok(
    Math.abs(at(c, 40, 'comes').x - 1) < 1e-6 &&
      Math.abs(at(c, 40, 'comes').y - 0.5) < 1e-6 &&
      Math.abs(at(c, 40, 'comes').seen - 0.4) < 1e-5
  );
  assert.equal(at(c, 60, 'goes').seen, 0, 'its place is shown beginning again');
  assert.equal(at(c, 60, 'goes').id, -1);
  assert.ok(Math.abs(at(c, 100, 'comes').seen - 1) < 1e-6);
  /* (and the same when it is the dot it would become that will not last) */ const d = change(
    made([row(-1, 0, 'leaves', 0)]),
    made([row(1, 0.5, 'water', 0, 'water', again)]),
    how(),
    0
  );
  assert.deepEqual(count(d), { same: 0, turned: 0, became: 0, goes: 1, comes: 1 });
  // (one that will last it travels; and so does one that says nothing of how long it has left)
  assert.equal(
    change(
      made([row(-1, 0, 'leaves', 0, 'leaves', { ends: 500 })]),
      made([row(1, 0.5, 'water', 0)]),
      how(),
      0
    ).count.became,
    1
  );
  assert.equal(
    change(made([row(-1, 0, 'leaves', 0)]), made([row(1, 0.5, 'water', 0)]), how(), 0).count.became,
    1
  );
  // (an entity in another form of itself is the same: her dot that will not last does not go
  // with her)
  const e = change(
    made([row(-1, 0, 'her|side', 0, 'her', again), row(-1, 0.1, 'her|side', 1, 'her')]),
    made([row(1, 0, 'her|front', 0, 'her'), row(1, 0.1, 'her|front', 1, 'her')]),
    how(),
    0
  );
  assert.deepEqual(count(e), { same: 0, turned: 1, became: 0, goes: 1, comes: 1 });
});
test('every dot that sets out arrives, and is one dot all the way, under the name of the dot it becomes: the one question answers for it from before the tap to after the window', () => {
  const P = made(
      cloud(120, 3, 'leaves').map((v, i) => ({ ...v, point: () => 7 })),
      0.004
    ),
    Q = made(
      cloud(120, 9, 'water').map((v, i) => ({ ...v, point: () => 100 + i })),
      -0.003
    ),
    c = change(
      P,
      Q,
      how({ paces: { least: 0.3, most: 0.7, far: 2, uneven: 0.3, gusts: 0.5 } }),
      20
    );
  assert.equal(c.count.became, 120);
  for (const tick of [20, 21, 60, 119, 120, 121, 140]) {
    const d = c.at(tick),
      q = Q.at(tick);
    for (let i = 0; i < c.n; i++)
      assert.equal(
        d.id[i],
        q.id[c.toRow[i]],
        'at tick ' + tick + ' a dot on its way is called ' + d.id[i]
      );
  }
  {
    const d = c.at(120),
      q = Q.at(120);
    for (let i = 0; i < c.n; i++)
      assert.ok(
        Math.abs(d.x[i] - q.x[c.toRow[i]]) < 1e-5 && Math.abs(d.y[i] - q.y[c.toRow[i]]) < 1e-5,
        'one did not arrive'
      );
  }
  for (const [now, then] of [
    [25, 15],
    [70, 60],
    [120, 110],
    [126, 116]
  ]) {
    const e = earlier(c, now, then);
    for (let i = 0; i < c.n; i++)
      assert.equal(
        e.there[i],
        1,
        'from tick ' + then + ' to ' + now + ' it is said to be another dot'
      );
  }
});
test('nothing is born in the scene that is being left: paint that only goes, and whose point ends, is gone, and its place is not shown beginning again', () => {
  const c = change(
      made([row(-1, 0, 'leaves', 0, 'leaves', again), row(-1, 0.3, 'leaves', 1)]),
      made([row(1, 0.5, 'water', 0)]),
      how({ chance: 3 }),
      0
    ),
    goer = rows(c, 0).find(v => v.kind === 'goes');
  if (goer.from === 0) {
    assert.ok(Math.abs(rows(c, 40)[goer.i].seen - 0.6) < 1e-5);
    assert.equal(rows(c, 60)[goer.i].seen, 0);
    assert.equal(rows(c, 60)[goer.i].id, -1);
    assert.equal(rows(c, 90)[goer.i].seen, 0);
  } else assert.ok(Math.abs(rows(c, 60)[goer.i].seen - 0.4) < 1e-5);
  const only = change(made([row(-1, 0, 'leaves', 0, 'leaves', again)]), made([]), how(), 0);
  assert.deepEqual(count(only), { same: 0, turned: 0, became: 0, goes: 1, comes: 0 });
  assert.ok(Math.abs(rows(only, 40)[0].seen - 0.6) < 1e-5);
  assert.equal(rows(only, 60)[0].seen, 0);
  assert.equal(rows(only, 60)[0].id, -1);
});
test('a dot that is the same in both scenes begins again in both at once, as it does at rest: one name ends and another begins, and the place is in sight throughout', () => {
  const c = change(
    made([row(-1, 0, 'river|one', 0, 'river', again)]),
    made([
      row(0, 0.5, 'river|one', 0, 'river', { point: again.point, xAt: tick => again.xAt(tick) + 1 })
    ]),
    how(),
    0
  );
  assert.equal(c.count.same, 1);
  const v = rows(c, 60)[0];
  assert.ok(Math.abs(v.seen - 1) < 1e-6);
  assert.ok(Math.abs(v.x - (0.9 + 0.6)) < 1e-5 && Math.abs(v.y - 0.3) < 1e-5);
  assert.notEqual(rows(c, 49)[0].id, rows(c, 50)[0].id);
  assert.equal(rows(c, 50)[0].id, rows(c, 99)[0].id);
  assert.equal(earlier(c, 55, 45).there[0], 0, 'a stroke would join the two');
});
test('new paint in the scene that is coming begins its rounds as it does at rest', () => {
  const c = change(made([]), made([row(1, 0.5, 'water', 0, 'water', again)]), how(), 0),
    mine = tick => rows(c, tick)[0];
  assert.equal(mine(0).kind, 'comes');
  assert.ok(Math.abs(mine(40).x - -1) < 1e-6 && Math.abs(mine(40).seen - 0.4) < 1e-5);
  assert.ok(Math.abs(mine(60).x - 0.9) < 1e-6 && Math.abs(mine(60).seen - 0.6) < 1e-5);
  assert.notEqual(mine(40).id, mine(60).id);
});
test('a change may set out from a change still going: at the tap it shows what that one shows, and it ends on its own scene', () => {
  const P = made(first, 0.002),
    Q = made(second, -0.001),
    R = made([
      ...boatHere,
      ...her(5).map(i => row(0.4 + (i % 4) * 0.2, -0.5, 'her|front', i, 'her'))
    ]),
    going = change(P, Q, windy(), 0),
    next = change(going, R, windy(), 40);
  assert.deepEqual(inSight(next, 40), inSight(going, 40), 'at the tap');
  assert.equal(next.count.same, 5, 'she is in both, in the same form');
  assert.deepEqual(
    inSight(next, 40 + next.lasts),
    inSight({ n: R.n, at: t => R.at(t) }, 40 + next.lasts)
  );
  let last = null;
  for (let tick = 38; tick < 44; tick++) {
    const d = next.at(tick),
      now = Array.from({ length: next.n }, (_, i) => [d.x[i], d.y[i], d.seen[i], d.id[i]]);
    if (last)
      for (let i = 0; i < next.n; i++)
        if (now[i][2] > 0.05 && last[i][2] > 0.05 && now[i][3] === last[i][3])
          assert.ok(
            Math.hypot(now[i][0] - last[i][0], now[i][1] - last[i][1]) < 0.05,
            'a dot leapt at the tap'
          );
    last = now;
  }
});
test('once every dot has arrived, the scene that was left is not asked about again', () => {
  let asks = 0;
  const P = made(first),
    Q = made(second),
    watched = {
      ...P,
      at: tick => {
        asks++;
        return P.at(tick);
      }
    },
    c = change(watched, Q, how({ paces: paced }), 0);
  c.at(50);
  assert.ok(asks > 0);
  asks = 0;
  c.at(99);
  assert.ok(asks > 0, 'it is not over yet');
  asks = 0;
  c.at(100);
  c.at(500);
  assert.equal(asks, 0);
  assert.deepEqual(
    inSight(c, 500),
    inSight({ n: second.length, at: t => made(second).at(t) }, 500)
  );
});
test('a change is told only what it has: anything else is refused', () => {
  assert.throws(() => change(made(first), made(second), how({ becomes: 'all' }), 0), /becomes/);
  assert.throws(() => change(made(first), made(second), how({ paces: { quick: 1 } }), 0), /quick/);
});
// BEFORE THE TAP, A CHANGE SAYS WHAT WAS. "A dot is the dot it was at the tap." Asked about a tick
// before the tap (a stroke looks back across it), a dot that travels was where the scene it left
// had it, for as long as its place there held the dot it held at the tap; and it is THAT dot, under
// the name it has at the tap. What the place it is going to held before the tap is nothing to it.
// (Until now the row was named by that place as it was THEN: so a dot beginning there, in a scene
// not yet shown, cut the stroke of a dot in plain sight.) And a dot that only comes was not there
// before the tap at all.
test('before the tap a travelling dot is the dot it is at the tap, whatever the place it goes to held then; and a dot that only comes was not there', () => {
  const P = made([
      row(0, 0, 'leaf', 0, 'leaf', { point: t => (t < 15 ? 4 : 5) }),
      row(0, 1, 'leaf', 1, 'leaf', { point: () => 2 })
    ]),
    Q = made([
      row(1, 0, 'water', 0, 'water', { point: t => (t < 20 ? 0 : 1) }),
      row(1, 1, 'water', 1, 'water', { holds: t => t >= 25, ends: 500 }),
      row(2, 2, 'star', 0, 'star', { point: t => (t < 22 ? 0 : 1), ends: 900 })
    ]),
    c = change(P, Q, how(), 30),
    tap = Int32Array.from(c.at(30).id);
  let went = 0,
    came = 0;
  for (let i = 0; i < c.n; i++) {
    const kind = c.kindOf(i);
    if (kind === 'became') {
      went++;
      assert.ok(tap[i] >= 0);
      for (const t of [10, 17, 22, 27, 29]) {
        const same = c.fromRow[i] !== 0 || t >= 15,
          d = c.at(t);
        assert.equal(
          d.id[i],
          same ? tap[i] : -1,
          'at tick ' +
            t +
            ' the dot from place ' +
            c.fromRow[i] +
            ' to place ' +
            c.toRow[i] +
            ' is named ' +
            d.id[i] +
            '; at the tap, ' +
            tap[i]
        );
        assert.ok(Math.abs(d.x[i]) < 1e-6 || !same, 'and it is where it was');
        if (same)
          assert.equal(
            d.left[i],
            c.at(30).left[i] + (30 - t),
            'and it has as much longer left as the tap is off'
          );
      }
    }
    if (kind === 'comes') {
      came++;
      assert.ok(tap[i] >= 0, 'at the tap it is there');
      for (const t of [10, 22, 27, 29])
        assert.equal(
          c.at(t).id[i],
          -1,
          'at tick ' + t + ', before the tap, a dot that only comes is named ' + c.at(t).id[i]
        );
    }
  }
  assert.equal(went, 2);
  assert.equal(came, 1);
});
// WHICH OF ITS ROWS ARE WHICH OF ANOTHER'S. A change keeps its dots in rows of its own. It says, of
// the scene it left and of the scene it goes to, which row of that scene each of its rows is; of
// anything else it knows nothing.
test('a change says which of its rows are which rows of the scene it left, and of the scene it goes to; and nothing of any other', () => {
  const P = made(first),
    Q = made(second),
    c = change(P, Q, how(), 0);
  assert.equal(c.rowsIn(P), c.fromRow);
  assert.equal(c.rowsIn(Q), c.toRow);
  assert.equal(c.rowsIn(made(first)), null);
});
