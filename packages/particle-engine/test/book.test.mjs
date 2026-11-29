// THE ENGINE ON THE BOOK'S OWN SCENES: its pictures, a change between two of them, and the
// strokes on both.
//   node --test packages/particle-engine/test/book.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { wasX, wasY, wasXs, wasYs } from './shared.mjs';
import {
  bookOf,
  PROPS,
  change,
  riverBetween,
  createStrokes
} from '../src/index.js';
import {
  how,
  paced
} from './by-hand.mjs';
import {
  written,
  book,
  valley,
  sea,
  toSea,
  STEP,
  longer
} from './the-book.mjs';

test('a scene of the book is dots with IDs: a row for every place of every entity, always the same rows; the dot a place holds has the ID of its point, and a place that holds nothing has none', () => {
  const P = book.picture(6);
  assert.ok(P.n > 5000, 'only ' + P.n + ' rows');
  for (const tick of [0, 37, 600]) {
    const d = P.at(tick);
    let seen = 0,
      named = 0;
    for (let i = 0; i < P.n; i++) {
      if (d.seen[i] > 0) seen++;
      if (d.id[i] >= 0) named++;
      assert.equal(d.seen[i] > 0, d.id[i] >= 0);
    }
    const held = P.made.things.reduce((all, thing) => all + thing.made.top.at(tick / 60), 0);
    assert.equal(seen, held, 'at tick ' + tick);
    assert.ok(seen > 0.8 * P.n);
  }
  const a = Array.from(P.at(211).x);
  P.at(5);
  assert.deepEqual(Array.from(P.at(211).x), a, 'asked twice');
});
test('two scenes of the book know which dots are the same: an entity in both in the same form has the same rows, and where it has not moved they are in the same place at every tick', () => {
  const P = book.picture(5),
    Q = book.picture(6),
    c = change(P, Q, how(), 0);
  assert.ok(
    c.count.same > 0.5 * Math.min(P.n, Q.n),
    'only ' + c.count.same + ' of ' + P.n + ' and ' + Q.n + ' are the same'
  );
  let still = 0;
  const p = P.at(90),
    q = Q.at(90);
  for (let i = 0; i < c.n; i++)
    if (
      c.kindOf(i) === 'same' &&
      p.seen[c.fromRow[i]] > 0 &&
      q.seen[c.toRow[i]] > 0 &&
      p.x[c.fromRow[i]] === q.x[c.toRow[i]] &&
      p.y[c.fromRow[i]] === q.y[c.toRow[i]]
    )
      still++;
  assert.ok(still > 1000, 'only ' + still + ' dots are where they were');
});
test('the valley to the sea, by rivers and deltas: it begins as the one and ends as the other, inside its window; no dot leaps; and every dot that set out is one dot all the way and arrives', () => {
  const sight = (end, tick) => {
    const d = end.at(tick);
    let n = 0;
    for (let i = 0; i < end.n; i++) if (d.seen[i] > 0) n++;
    return n;
  };
  assert.equal(sight(toSea, 30), sight(valley, 30));
  assert.equal(sight(toSea, 270), sight(sea, 270));
  assert.equal(toSea.lasts, 240);
  assert.ok(toSea.count.became > 1000, 'only ' + toSea.count.became + ' dots travelled');
  // (A leap: a step out of all proportion to the dot's own step before it. A dot that is only fast
  // is not one: paint from far outside the picture goes up to 0.11 in a tick.)
  let last = null,
    leaps = 0,
    steps = 0,
    fastest = 0;
  const was = new Float32Array(toSea.n).fill(-1);
  for (let tick = 30; tick <= 270; tick++) {
    const d = toSea.at(tick),
      now = [
        Float32Array.from(d.x),
        Float32Array.from(d.y),
        Float32Array.from(d.seen),
        Int32Array.from(d.id)
      ];
    if (last)
      for (let i = 0; i < toSea.n; i++) {
        if (!(now[2][i] > 0.05 && last[2][i] > 0.05) || now[3][i] !== last[3][i]) {
          was[i] = -1;
          continue;
        }
        const step = Math.hypot(now[0][i] - last[0][i], now[1][i] - last[1][i]);
        steps++;
        fastest = Math.max(fastest, step);
        if (was[i] >= 0 && step > 0.03 && step > 3 * was[i] + 0.01) leaps++;
        was[i] = step;
      }
    last = now;
  }
  assert.ok(steps > 500000);
  assert.equal(leaps, 0, leaps + ' leaps in ' + steps + ' steps');
  assert.ok(fastest < 0.2, 'the fastest dot goes ' + fastest + ' in a tick');
  // (Before: 1 to 7 in a hundred of them were cut short on the way, and every one was named again
  // as it arrived.)
  {
    const first = Int32Array.from(toSea.at(30).id);
    let set = 0,
      named = 0,
      short = 0;
    for (let tick = 31; tick <= 271; tick += 8) {
      const d = toSea.at(tick);
      for (let i = 0; i < toSea.n; i++) {
        const k = toSea.kindOf(i);
        if (k !== 'became' && k !== 'turned') continue;
        if (tick === 31) set++;
        if (d.id[i] !== first[i]) named++;
      }
    }
    const d = toSea.at(270),
      q = sea.at(270);
    for (let i = 0; i < toSea.n; i++) {
      const k = toSea.kindOf(i);
      if (
        (k === 'became' || k === 'turned') &&
        Math.hypot(d.x[i] - q.x[toSea.toRow[i]], d.y[i] - q.y[toSea.toRow[i]]) > 1e-4
      )
        short++;
    }
    assert.ok(set > 5000, 'only ' + set + ' set out');
    assert.equal(named, 0, named + ' times a dot on its way was another dot');
    assert.equal(short, 0, short + ' did not arrive');
  }
});
test('at rest, on every page of the book, no dot arrives or leaves at more than one step of being here, and none that stays moves by more; and most are wholly here', () => {
  let arrived = 0,
    left = 0,
    whole = 0,
    all = 0;
  for (let p = 0; p < book.count; p++) {
    const P = book.picture(p),
      n = P.n,
      id = new Int32Array(n),
      here = new Float32Array(n);
    for (let t = 0; t <= 240; t++) {
      const d = P.at(t);
      if (t > 0)
        for (let i = 0; i < n; i++) {
          if (d.id[i] !== id[i]) {
            if (d.id[i] !== -1) {
              arrived++;
              assert.ok(
                d.here[i] <= STEP,
                'page ' + (p + 1) + ', tick ' + t + ': a dot arrived ' + d.here[i] + ' here'
              );
            }
            if (id[i] !== -1) {
              left++;
              assert.ok(
                here[i] <= STEP,
                'page ' + (p + 1) + ', tick ' + t + ': a dot left that was ' + here[i] + ' here'
              );
            }
          } else if (d.id[i] !== -1)
            assert.ok(
              Math.abs(d.here[i] - here[i]) <= STEP,
              'page ' +
                (p + 1) +
                ', tick ' +
                t +
                ': in one tick a dot went from ' +
                here[i] +
                ' to ' +
                d.here[i]
            );
        }
      if (t === 240)
        for (let i = 0; i < n; i++)
          if (d.id[i] !== -1) {
            all++;
            if (d.here[i] === 1) whole++;
          }
      id.set(d.id);
      here.set(d.here);
    }
  }
  assert.ok(arrived > 300 && left > 300, 'few came or went: ' + arrived + ', ' + left);
  assert.ok(whole > 0.9 * all, 'only ' + whole + ' of ' + all + ' are wholly here');
});
test('how much of a dot is here is its own number: nothing else about a picture is touched by it; and with no time to come or go, every dot is wholly here', () => {
  const plain = bookOf(written, { rate: 60, budget: 12000, comes: 0 });
  let some = 0;
  for (const p of [3, 7, 10])
    for (const t of [0, 77, 200]) {
      const d = book.picture(p).at(t),
        mine = {};
      for (const k of [...PROPS, 'id']) mine[k] = Array.from(d[k]);
      const e = plain.picture(p).at(t);
      for (const k of [...PROPS, 'id'])
        if (k !== 'here')
          assert.deepEqual(Array.from(e[k]), mine[k], k + ' on page ' + (p + 1) + ' at tick ' + t);
      for (let i = 0; i < e.n; i++)
        if (e.id[i] !== -1) {
          assert.equal(e.here[i], 1);
          if (mine.here[i] < 1) some++;
        }
    }
  assert.ok(
    some > 20,
    'with half a second to come or go, hardly a dot was coming or going: ' + some
  );
});
test('in a change of page, how much of a dot is here is carried by the line like everything else: across the tap, and across the end of the window, it moves by no more than a step', () => {
  const was = {
      here: Float32Array.from(valley.at(29).here),
      id: Int32Array.from(valley.at(29).id)
    },
    first = toSea.at(30);
  let tapped = 0,
    ended = 0;
  for (let i = 0; i < toSea.n; i++) {
    const a = toSea.fromRow[i];
    if (a < 0 || was.id[a] === -1 || valley.at(30).id[a] !== was.id[a]) continue;
    tapped++;
    assert.ok(
      Math.abs(first.here[i] - was.here[a]) <= STEP,
      'at the tap a dot went from ' +
        was.here[a] +
        ' to ' +
        first.here[i] +
        ' (' +
        toSea.kindOf(i) +
        ')'
    );
  }
  const end = 30 + toSea.lasts,
    last = { here: Float32Array.from(toSea.at(end).here), id: Int32Array.from(toSea.at(end).id) },
    after = sea.at(end + 1);
  for (let i = 0; i < toSea.n; i++) {
    const b = toSea.toRow[i];
    if (b < 0 || last.id[i] === -1 || after.id[b] !== sea.at(end).id[b]) continue;
    ended++;
    assert.ok(
      Math.abs(after.here[b] - last.here[i]) <= STEP,
      'at the end of the window a dot went from ' + last.here[i] + ' to ' + after.here[b]
    );
  }
  assert.ok(tapped > 5000 && ended > 5000, 'few were looked at: ' + tapped + ', ' + ended);
});
// THE STROKES, ON THE BOOK.
test('strokes on a scene of the book at rest: none is longer than its dot moved. (Before, 20 of 27,106 were lines across the picture: a place that began its round again, taken for one dot)', () => {
  const strokes = createStrokes({ tail: 12 });
  let most = 0,
    begun = 0;
  for (let tick = 200; tick < 320; tick++) {
    const s = strokes.at(valley, tick),
      d = s.now;
    for (let i = 0; i < s.n; i++) {
      if (!(d.seen[i] > 0)) continue;
      const long = Math.hypot(d.x[i] - wasX(s, i), d.y[i] - wasY(s, i));
      most = Math.max(most, long);
    }
  }
  // (and there were places that began again in that time: it is not that nothing happened)
  const a = Int32Array.from(valley.at(200).id),
    b = valley.at(320).id;
  for (let i = 0; i < valley.n; i++) if (a[i] >= 0 && b[i] >= 0 && a[i] !== b[i]) begun++;
  assert.ok(begun > 5, 'no place began again');
  assert.ok(most < 0.12, 'a stroke is ' + most + ' long');
});
test('strokes through a change of scene: none is longer than a dot can go in that many ticks', () => {
  const strokes = createStrokes({ tail: 12 });
  let most = 0;
  for (let tick = 30; tick <= 270; tick += 3) {
    const s = strokes.at(toSea, tick),
      d = s.now;
    for (let i = 0; i < s.n; i++)
      if (d.seen[i] > 0.02)
        most = Math.max(most, Math.hypot(d.x[i] - wasX(s, i), d.y[i] - wasY(s, i)));
  }
  assert.ok(most < 1.5, 'a stroke is ' + most + ' long');
}); /* (twelve ticks of the fastest dot, which comes from far outside the picture) */
// LOOKING BACK ACROSS THE TAP. A stroke asks a change where its dots were some ticks before the
// tap, and the change says: where the scene it set out from had them. But a place there may have
// held ANOTHER dot then, one that was over before the tap. A travelling dot is the dot its place
// held AT the tap: before that dot began, there is no such dot. (Found in a still:
// with the dot named only by where it was going, a stroke was drawn from where the dot before it
// had ended. A few dozen with a stroke of 12 ticks, some hundreds with 38, the longest nearly the
// whole picture.)
test('looking back across the tap, no stroke joins a travelling dot to the dot its place held before: on the book, with a long stroke, none is longer than its dot can have gone', () => {
  for (const tail of [12, 40]) {
    const strokes = createStrokes({ tail });
    for (let tick = 30 - tail - 2; tick < 30; tick++) strokes.at(valley, tick);
    let longest = 0,
      long = 0,
      looked = 0;
    // (at the tap and the two ticks after: nothing has yet gone anywhere, so a long stroke can only
    // be one that looked back to another dot)
    for (let tick = 30; tick <= 32; tick++) {
      const s = strokes.at(toSea, tick),
        d = s.now;
      for (let i = 0; i < s.n; i++) {
        if (d.id[i] === -1) continue;
        looked++;
        const l = Math.hypot(d.x[i] - wasX(s, i), d.y[i] - wasY(s, i));
        longest = Math.max(longest, l);
        if (l > 0.2) long++;
      }
    }
    assert.ok(looked > 30000, 'only ' + looked + ' strokes looked at');
    assert.equal(
      long,
      0,
      'a stroke of ' +
        tail +
        ' ticks: ' +
        long +
        ' strokes longer than 0.2 just after the tap, the longest ' +
        longest.toFixed(2)
    );
  }
});
// NEVER BOTH PLAINLY SEEN AND ON ITS WAY. Craig: "the colors should only fade in when
// they're actually in position." And, of paint that was still seen as it dashed for its
// river: "looks like shooting stars"; and of the number that hid that: "they're kind of chunking in
// again. This is especially when fading in."
test('on the book, a travelling dot is never both plainly seen and on its way: whenever more of it is painted than is seen on its way, it is exactly where its old place or its new place is', () => {
  const dim = change(
    valley,
    sea,
    {
      ticks: 240,
      shows: 0.1,
      resting: 30,
      river: (from, to) => riverBetween(from, to, 7),
      paces: paced
    },
    30
  );
  let plain = 0,
    astray = 0,
    going = 0,
    farthest = 0;
  for (let tick = 30; tick <= 270; tick += 2) {
    const d = dim.at(tick),
      x = Float32Array.from(d.x),
      y = Float32Array.from(d.y),
      seen = Float32Array.from(d.seen),
      a = valley.at(tick),
      ax = Float32Array.from(a.x),
      ay = Float32Array.from(a.y),
      aSeen = Float32Array.from(a.seen),
      b = sea.at(tick);
    for (let i = 0; i < dim.n; i++) {
      if (dim.kindOf(i) !== 'became') continue;
      const fa = dim.fromRow[i],
        tb = dim.toRow[i],
        most = Math.max(aSeen[fa], b.seen[tb]),
        off = Math.min(
          Math.hypot(x[i] - ax[fa], y[i] - ay[fa]),
          Math.hypot(x[i] - b.x[tb], y[i] - b.y[tb])
        );
      if (off > 1e-4) {
        going++;
        farthest = Math.max(farthest, seen[i] / most);
      }
      if (seen[i] > 0.13 * most) {
        plain++;
        if (off > 1e-4) astray++;
      }
    }
  }
  assert.ok(
    going > 100000 && plain > 100000,
    'few were looked at: ' + going + ' on their way, ' + plain + ' plainly seen'
  );
  assert.equal(astray, 0, astray + ' times a dot was plainly seen away from both its places');
  assert.ok(farthest < 0.11, 'on its way one was seen ' + farthest + ' of what it is');
});
test('what the strokes carry from the scene into the change is what the change itself says of those ticks: kept, or asked afresh, a stroke is from the same place', () => {
  const tail = 40,
    tap = 400,
    strokes = createStrokes({ tail });
  let worst = 0,
    looked = 0;
  for (let tick = tap - tail - 4; tick < tap; tick++) strokes.at(valley, tick);
  for (let tick = tap; tick <= tap + tail; tick += 7) {
    const s = strokes.at(longer, tick),
      keptX = wasXs(s),
      keptY = wasYs(s),
      then = Int32Array.from(longer.at(tick - tail).id),
      now = Int32Array.from(longer.at(tick).id),
      fresh = createStrokes({ tail }).at(longer, tick);
    for (let i = 0; i < longer.n; i++) {
      if (now[i] < 0 || then[i] !== now[i]) continue;
      looked++;
      const off = Math.hypot(keptX[i] - wasX(fresh, i), keptY[i] - wasY(fresh, i));
      worst = Math.max(worst, off);
    }
  }
  assert.ok(looked > 20000, 'only ' + looked + ' strokes looked at');
  assert.ok(worst < 1e-5, 'kept and asked afresh are ' + worst + ' apart');
});
// STOPPED AT A TICK, A KNOB IS TURNED. How long a dot takes to come and go may be turned while it
// plays (the page's slider). A change kept its two ends for the tick last asked about, whatever had
// been turned since: stopped, 1,176 of 12,479 rows were as before the slider moved, wrong by up to
// three quarters. Now nothing is kept from one asking to the next: one working-out serves both ends
// of the line, and that is all.
test('asked again about the same tick after how long a dot takes to come is turned, a change answers as one made afresh does', () => {
  const made_ = () =>
      change(
        valley,
        sea,
        { ticks: 240, river: (from, to) => riverBetween(from, to, 7), paces: paced },
        30
      ),
    c = made_(),
    was = book.comes;
  try {
    const before = Float32Array.from(c.at(150).here);
    book.set('comes', 2);
    const here = Float32Array.from(c.at(150).here),
      fresh = Float32Array.from(made_().at(150).here);
    let wrong = 0,
      differ = 0;
    for (let i = 0; i < c.n; i++) {
      if (Math.abs(here[i] - fresh[i]) > 1e-5) wrong++;
      if (Math.abs(fresh[i] - before[i]) > 1e-5) differ++;
    }
    assert.ok(differ > 100, 'turning it changed only ' + differ + ' dots: nothing to tell by');
    assert.equal(wrong, 0, wrong + ' rows are not as a change made afresh says');
  } finally {
    book.set('comes', was);
  }
});
