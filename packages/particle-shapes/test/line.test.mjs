// THE LINE: how a dot gets from one dot to another.
//   node --test packages/particle-engine/test/line.test.mjs
//
// Craig: "dot needs to get from A -> B. There is a path defined there, I suspect, and then a step
// function." "that's all a property of 'transition this A dot to B dot'. X, Y, Z, Color are all
// transition props."
// So: a dot is a handful of props. A line takes an A dot to a B dot, prop by prop, by one step
// function. Nothing else is here: no book, no paintings, no change of page.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  PROPS,
  dots,
  EASES,
  easeOf,
  ticksOf
} from '../src/index.js';
import { earlier, still, between, through } from './shared.mjs';
// One step of the line between two rows of dots that stand still, into "out".
const transition = (A, B, way, tick, out) => {
  const at = between(still(A), still(B), way, 0).at(tick);
  for (const name of [...PROPS, 'id', 'left']) out[name].set(at[name]);
  return out;
};

// Two handfuls of dots, with every prop different at the two ends.
const A = dots(5),
  B = dots(5);
for (let i = 0; i < 5; i++) {
  A.x[i] = i;
  A.y[i] = -i;
  A.z[i] = 0.5;
  A.r[i] = 255;
  A.g[i] = 10 * i;
  A.b[i] = 0;
  A.size[i] = 2;
  A.seen[i] = 1;
  B.x[i] = 10 + i * 2;
  B.y[i] = 4;
  B.z[i] = -0.5;
  B.r[i] = 0;
  B.g[i] = 200;
  B.b[i] = 255;
  B.size[i] = 6;
  B.seen[i] = 1;
}
const at = (way, tick) => {
  const out = dots(5);
  transition(A, B, way, tick, out);
  return out;
};

test('a dot has these props, and a transition has no others', () => {
  assert.deepEqual(PROPS, ['x', 'y', 'z', 'r', 'g', 'b', 'size', 'seen', 'here', 'brush']);
});
// "here": how much of the dot is here, from none to all (docs/particle-coming-and-going.md). It is
// a prop like the others: the line carries it. It is not its sight: that is how strong its paint
// is.
test('a dot is wholly here unless something says otherwise', () => {
  const d = dots(3);
  assert.deepEqual(Array.from(d.here), [1, 1, 1]);
  assert.deepEqual(Array.from(d.seen), [0, 0, 0]);
});
// HOW LONG A DOT HAS LEFT, in ticks (docs/particle-coming-and-going.md, 11). Like which dot it is,
// it is not a prop: nothing is mixed. A change reads it at the tap, to send a dot on a journey only
// if it will last it.
test('a dot lasts for ever unless something says otherwise; and one between two lasts as long as the sooner of them', () => {
  const C = dots(2),
    D = dots(2);
  assert.deepEqual(Array.from(C.left), [Infinity, Infinity]);
  C.left[0] = 40;
  D.left[0] = 90;
  C.left[1] = 300;
  D.left[1] = 100;
  const out = dots(2);
  transition(C, D, { ticks: 60, ease: 'linear' }, 15, out);
  // (the first dot is sooner over at the one end, the second at the other)
  assert.deepEqual(Array.from(out.left), [40, 100]);
  assert.deepEqual(
    Array.from(through(still(C), still(D), { ticks: 60, ease: 'linear' }, 0).at(15).left),
    [40, 100]
  );
});
test('how much of a dot is here is carried by the line like any other prop', () => {
  const C = dots(1),
    D = dots(1);
  C.here[0] = 0.2;
  D.here[0] = 1;
  C.seen[0] = D.seen[0] = 0.8;
  const out = dots(1);
  transition(C, D, { ticks: 60, ease: 'linear' }, 15, out);
  assert.ok(Math.abs(out.here[0] - 0.4) < 1e-6, 'here is ' + out.here[0]);
  assert.ok(Math.abs(out.seen[0] - 0.8) < 1e-6, 'its sight was touched');
});
test('at the first tick every dot is its A dot, in every prop; at the last, its B dot', () => {
  const first = at({ ticks: 120 }, 0),
    last = at({ ticks: 120 }, 120);
  for (const p of PROPS)
    for (let i = 0; i < 5; i++) {
      assert.equal(first[p][i], A[p][i], p + ' of dot ' + i + ' at the first tick');
      assert.equal(last[p][i], B[p][i], p + ' of dot ' + i + ' at the last tick');
    }
});
test('between, every prop is the same share of the way from A to B: where it is, its colour and its size are not treated differently', () => {
  for (const tick of [1, 17, 60, 99, 119]) {
    const now = at({ ticks: 120, ease: 'linear' }, tick),
      share = tick / 120;
    for (const p of PROPS)
      for (let i = 0; i < 5; i++)
        assert.ok(
          Math.abs(now[p][i] - (A[p][i] + (B[p][i] - A[p][i]) * share)) < 1e-4,
          `${p} of dot ${i} at tick ${tick} is ${now[p][i]}`
        );
  }
});
test('the step function is the ease: how far along a dot is, for how many ticks have gone', () => {
  const far = (ease, tick) => (at({ ticks: 120, ease }, tick).x[0] - A.x[0]) / (B.x[0] - A.x[0]);
  for (const tick of [0, 30, 60, 90, 120])
    assert.ok(Math.abs(far('linear', tick) - tick / 120) < 1e-6);
  assert.ok(
    far('easeInOut', 12) < 0.03 && far('easeInOut', 108) > 0.97,
    'it sets out slowly and comes in slowly'
  );
  assert.ok(Math.abs(far('easeInOut', 60) - 0.5) < 1e-6);
  for (const tick of [10, 30, 50])
    assert.ok(
      Math.abs(far('easeInOut', tick) + far('easeInOut', 120 - tick) - 1) < 1e-6,
      'it is the same shape at both ends'
    );
  assert.ok(far('easeIn', 60) < 0.2 && far('easeOut', 60) > 0.8);
  assert.ok(Math.abs(far(u => u * u, 60) - 0.25) < 1e-6, 'a transition may give its own');
  for (const name of Object.keys(EASES)) {
    assert.equal(easeOf(name)(0), 0, name + ' at the start');
    assert.equal(easeOf(name)(1), 1, name + ' at the end');
  }
});
test('it is worked out from the tick and nothing else: asked twice, or one tick back, the answer is the same', () => {
  const way = { ticks: 120 },
    a = at(way, 47);
  at(way, 100);
  at(way, 3);
  const b = at(way, 47),
    back = at(way, 46),
    again = at(way, 46);
  for (const p of PROPS)
    for (let i = 0; i < 5; i++) {
      assert.equal(a[p][i], b[p][i]);
      assert.equal(back[p][i], again[p][i]);
    }
  assert.ok(back.x[0] < a.x[0]);
});
test('a dot that appears, or disappears, is not a special case: it is a transition with one end unseen', () => {
  const C = dots(1),
    D = dots(1);
  C.seen[0] = 0;
  D.seen[0] = 1;
  C.x[0] = 3;
  D.x[0] = 3;
  const out = dots(1);
  transition(C, D, { ticks: 60, ease: 'linear' }, 15, out);
  assert.ok(Math.abs(out.seen[0] - 0.25) < 1e-6);
  transition(D, C, { ticks: 60, ease: 'linear' }, 15, out);
  assert.ok(Math.abs(out.seen[0] - 0.75) < 1e-6);
});
test('a dot may be told to wait: it is its A dot until then, and takes as many ticks after', () => {
  const way = { ticks: 100, ease: 'linear', wait: [0, 20, 0, 0, 40] },
    mid = at(way, 50);
  assert.ok(Math.abs(mid.x[0] - (A.x[0] + (B.x[0] - A.x[0]) * 0.5)) < 1e-4);
  assert.ok(Math.abs(mid.x[1] - (A.x[1] + (B.x[1] - A.x[1]) * 0.3)) < 1e-4);
  assert.ok(Math.abs(mid.x[4] - (A.x[4] + (B.x[4] - A.x[4]) * 0.1)) < 1e-4);
  assert.equal(at(way, 20).x[1], A.x[1]);
  assert.equal(at(way, 140).x[4], B.x[4]);
});
test('before the first tick and after the last it stays at the end it is nearer; and an ease with a name there is none of is refused', () => {
  assert.equal(at({ ticks: 120 }, -5).x[2], A.x[2]);
  assert.equal(at({ ticks: 120 }, 500).x[2], B.x[2]);
  assert.throws(() => at({ ticks: 120, ease: 'bouncy' }, 3), /bouncy/);
});
// Craig: "better. I would like to be able to adjust the easing
// functions too". So an ease is not a formula with a name. It is four numbers: where the two
// handles of its curve are. To adjust it is to move one.
const far = (ease, tick) => (at({ ticks: 120, ease }, tick).x[0] - A.x[0]) / (B.x[0] - A.x[0]);
test('an ease is four numbers, and every one with a name is only that: where the two handles of its curve are', () => {
  for (const name of Object.keys(EASES)) {
    const four = EASES[name];
    assert.ok(
      Array.isArray(four) && four.length === 4 && four.every(Number.isFinite),
      name + ' is ' + four
    );
    assert.ok(
      four[0] >= 0 && four[0] <= 1 && four[2] >= 0 && four[2] <= 1,
      name + ' has a handle outside the box'
    );
    for (const tick of [7, 40, 60, 113])
      assert.equal(
        far(name, tick),
        far([...four], tick),
        name + ' by its name and by its numbers, at tick ' + tick
      );
  }
});
test('a transition may be given any four numbers, and they are the curve they say', () => {
  for (const tick of [0, 13, 30, 60, 90, 120]) {
    const u = tick / 120;
    assert.ok(Math.abs(far([0, 0, 1, 1], tick) - u) < 1e-6, 'a straight line is linear');
    assert.ok(
      Math.abs(far([1 / 3, 0, 2 / 3, 0], tick) - u * u * u) < 1e-6,
      'tick ' + tick + ' of the cube'
    );
    assert.ok(
      Math.abs(far([1 / 3, 0, 2 / 3, 1 / 3], tick) - u * u) < 1e-6,
      'tick ' + tick + ' of the square'
    );
  }
});
test('to adjust an ease is to move a handle: a little moves the dots a little, at every tick, and nothing leaps', () => {
  let most = 0;
  for (let tick = 0; tick <= 120; tick++) {
    const gap = Math.abs(far([0.65, 0, 0.35, 1], tick) - far([0.66, 0.01, 0.35, 1], tick));
    most = Math.max(most, gap);
    assert.ok(gap < 0.02, 'tick ' + tick + ' moved ' + gap);
  }
  assert.ok(most > 0.001, 'moving a handle did nothing');
});
test('wherever the handles are in their box, a dot sets out from A, arrives at B, and never goes backward', () => {
  let seed = 7;
  const any = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  for (let n = 0; n < 60; n++) {
    const four =
      n < 4
        ? [
            [0, 0, 0, 0],
            [1, 1, 1, 1],
            [0, 1, 1, 0],
            [1, 0, 0, 1]
          ][n]
        : [any(), any(), any(), any()];
    let last = 0;
    assert.equal(far(four, 0), 0);
    assert.equal(far(four, 120), 1);
    for (let tick = 1; tick <= 120; tick++) {
      const now = far(four, tick);
      assert.ok(
        now >= last - 1e-6 && now <= 1 + 1e-6,
        four + ' at tick ' + tick + ' went from ' + last + ' to ' + now
      );
      last = now;
    }
  }
});
test('a handle cannot be left or right of its box; and an ease that is not a name, four numbers or a function is refused', () => {
  for (const tick of [20, 60, 100]) assert.equal(far([-1, 0, 2, 1], tick), far([0, 0, 1, 1], tick));
  assert.throws(() => at({ ticks: 120, ease: [0.2, 0.4, 0.6] }, 3), /four numbers/);
  assert.throws(() => at({ ticks: 120, ease: [0.2, 0.4, 0.6, NaN] }, 3), /four numbers/);
  assert.throws(() => at({ ticks: 120, ease: 5 }, 3), /four numbers/);
});
// Craig: "A B that moves". An end need not stand
// still. It is anything that can say where its dots are at a tick. The one line is as it was: it is
// only given each end as that end is at this tick.
const turning = (cx, cy, far, rate, red) => {
  const d = dots(4);
  return {
    n: 4,
    at(tick) {
      for (let i = 0; i < 4; i++) {
        const turn = i * 1.3 + tick * rate;
        d.x[i] = cx + Math.cos(turn) * far;
        d.y[i] = cy + Math.sin(turn) * far;
        d.z[i] = 0;
        d.r[i] = red;
        d.g[i] = 90;
        d.b[i] = 40;
        d.size[i] = 2;
        d.seen[i] = 1;
      }
      return d;
    }
  };
};
const one = turning(-4, 0, 3, 0.05, 240),
  two = turning(5, 1, 2, -0.07, 60),
  three = turning(0, 6, 1.5, 0.04, 150),
  slow = { ticks: 120 };
const place = (end, tick) => {
    const d = end.at(tick);
    return [d.x[0], d.y[0]];
  },
  stride = (end, tick) => {
    const a = place(end, tick),
      b = place(end, tick + 1);
    return [b[0] - a[0], b[1] - a[1]];
  },
  apart = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const same = (a, b, tick, why) => {
  const got = {};
  const x = a.at(tick);
  for (const p of PROPS) got[p] = Array.from(x[p]);
  const y = b.at(tick);
  for (const p of PROPS)
    assert.deepEqual(got[p], Array.from(y[p]), p + ' at tick ' + tick + ': ' + why);
};
test('an end may move: before it sets out a dot is its A dot wherever that is, and from the last tick on it is its B dot wherever that has gone', () => {
  const going = between(one, two, slow, 10);
  for (const tick of [-3, 0, 10]) same(going, one, tick, 'it has not set out');
  for (const tick of [130, 131, 200, 500]) same(going, two, tick, 'it has arrived');
  assert.ok(apart(place(two, 130), place(two, 200)) > 1, 'B did not move in this test');
});
test('a dot leaves as its A dot was going, and arrives as its B dot is going: nothing stops at the tap and nothing starts at the end', () => {
  const going = between(one, two, slow, 10);
  assert.ok(apart(stride(one, 10), [0, 0]) > 0.1 && apart(stride(two, 129), [0, 0]) > 0.1);
  assert.ok(apart(stride(going, 10), stride(one, 10)) < 0.01, "its first step is not A's step");
  assert.ok(apart(stride(going, 129), stride(two, 129)) < 0.01, "its last step is not B's step");
  // Had its A dot been stopped where it was at the tap, the dot would stop dead: this is why the
  // end goes on moving.
  const d = one.at(10),
    held = dots(4);
  for (const p of PROPS) held[p].set(d[p]);
  assert.ok(apart(stride(between(still(held), two, slow, 10), 10), [0, 0]) < 0.01);
});
test('between two ends that move, a dot never leaps', () => {
  const going = between(one, two, slow, 10);
  for (let tick = 0; tick < 150; tick++) {
    const step = apart(stride(going, tick), [0, 0]);
    assert.ok(step < 0.15 + 0.14 + (16 * 3) / 120, 'tick ' + tick + ' stepped ' + step);
  }
});
test('a transition may set out from another that is still going: it is that one at the tap, steps as it was stepping, and ends on its own B', () => {
  const first = between(one, two, slow, 10),
    next = between(first, three, slow, 50);
  same(next, first, 50, 'at the tap');
  same(next, first, 49, 'one tick back from the tap');
  assert.ok(apart(stride(next, 50), stride(first, 50)) < 0.01, 'it leapt, or stopped, at the tap');
  for (const tick of [170, 300]) same(next, three, tick, 'it has arrived');
  for (let tick = 40; tick < 180; tick++)
    assert.ok(apart(stride(next, tick), [0, 0]) < 0.6, 'tick ' + tick);
});
test('with ends that move it is still worked out from the tick alone: asked twice, in any order, the answer is the same', () => {
  const going = between(one, two, slow, 10),
    a = place(going, 77);
  place(going, 140);
  place(going, 3);
  assert.deepEqual(place(going, 77), a);
  assert.equal(going.done(129), false);
  assert.equal(going.done(130), true);
  const d = dots(4);
  assert.equal(still(d).at(5), d);
});
// Craig: "if we're going to be slicing this up, I think we're going to be missing the
// mark." The whole is in docs/particle-transition-whole.md. Its section 5, the path: the one line
// used on itself, through dots it is drawn toward. Said as how far ASIDE of the straight way a dot
// is drawn, as it joins and as it leaves: so the path moves with its ends.
const asides = (x, y, seen) => {
  const d = dots(4);
  for (let i = 0; i < 4; i++) {
    d.x[i] = x + i * 0.1;
    d.y[i] = y;
    d.seen[i] = seen;
  }
  return d;
};
const joins = asides(0.5, 2, -0.3),
  parts = asides(-1, 1.5, -0.6);
// (A path is said prop by prop: for each prop that has one, the places it is drawn toward, in
// turn.)
const paths = list => Object.fromEntries(PROPS.map(p => [p, list.map(d => d[p])]));
const every = (end, tick) => {
  const d = end.at(tick),
    out = {};
  for (const p of PROPS) out[p] = Array.from(d[p]);
  return out;
};
test('a path is the one line used on itself: through two dots that stand aside of the straight way, it is the same as the line on the line on the line', () => {
  const via = (share, aside) => {
    const d = dots(4);
    return {
      n: 4,
      at(tick) {
        const a = every(one, tick),
          b = every(two, tick);
        for (const p of PROPS)
          for (let i = 0; i < 4; i++) d[p][i] = a[p][i] + (b[p][i] - a[p][i]) * share + aside[p][i];
        return d;
      }
    };
  };
  const B1 = (a, b) => between(a, b, slow, 10),
    nested = (v1, v2) => B1(B1(B1(one, v1), B1(v1, v2)), B1(B1(v1, v2), B1(v2, two)));
  const whole = nested(via(1 / 3, joins), via(2 / 3, parts)),
    direct = through(one, two, slow, 10, paths([joins, parts]));
  for (const tick of [10, 11, 25, 40, 70, 100, 129, 130, 200]) {
    const a = every(whole, tick),
      b = every(direct, tick);
    for (const p of PROPS)
      for (let i = 0; i < 4; i++)
        assert.ok(
          Math.abs(a[p][i] - b[p][i]) < 1e-4,
          p + ' of dot ' + i + ' at tick ' + tick + ': ' + a[p][i] + ' and ' + b[p][i]
        );
  }
});
test('drawn aside by nothing, a path is the straight way; and whatever it is drawn by, it is its A dot at the tap and its B dot at the end', () => {
  const straight = through(one, two, slow, 10),
    plain = between(one, two, slow, 10),
    bent = through(one, two, slow, 10, paths([joins, parts]));
  for (const tick of [10, 30, 70, 110, 130]) {
    const a = every(straight, tick),
      b = every(plain, tick);
    for (const p of PROPS)
      for (let i = 0; i < 4; i++) assert.ok(Math.abs(a[p][i] - b[p][i]) < 1e-5);
  }
  same(bent, one, 10, 'at the tap');
  same(bent, two, 130, 'at the end');
  same(bent, two, 400, 'after');
  assert.ok(apart(place(bent, 70), place(straight, 70)) > 0.3, 'it was not drawn aside');
  assert.equal(bent.done(129), false);
  assert.equal(bent.done(130), true);
});
test('on a path a dot still leaves as its A dot was going and arrives as its B dot is going, and never leaps', () => {
  const bent = through(one, two, slow, 10, paths([joins, parts]));
  assert.ok(apart(stride(bent, 10), stride(one, 10)) < 0.01);
  assert.ok(apart(stride(bent, 129), stride(two, 129)) < 0.01);
  for (let tick = 0; tick < 150; tick++)
    assert.ok(apart(stride(bent, tick), [0, 0]) < 0.6, 'tick ' + tick);
});
test('a path is the same one forward and back: from B to A, drawn by the same two the other way round, a dot is where it was', () => {
  const line = { ticks: 120, ease: 'linear' },
    A = still(every0(one)),
    B = still(every0(two)),
    out = through(A, B, line, 0, paths([joins, parts])),
    back = through(B, A, line, 0, paths([parts, joins]));
  for (const tick of [15, 40, 60, 97]) {
    const a = every(out, tick),
      b = every(back, 120 - tick);
    for (const p of PROPS)
      for (let i = 0; i < 4; i++)
        assert.ok(Math.abs(a[p][i] - b[p][i]) < 1e-4, p + ' at tick ' + tick);
  }
});
// Craig: "picking dots that are closest to a specific line and then moving it towards
// there. Like a gravitational well." To run with a line a dot is drawn toward more than two places
// on it. It is the same thing with more numbers: the one line used on itself as many times over as
// there are places.
test('a path may be drawn toward any number of places: it is still the one line used on itself, over and over', () => {
  const third = asides(0.2, -1, -0.1),
    list = [joins, parts, third],
    A = every0(one),
    B = every0(two),
    line = { ticks: 120, ease: 'linear' },
    path = through(still(A), still(B), line, 0, paths(list));
  // (worked out here the long way: between each two neighbours, and again between those, until one
  // is left)
  for (const tick of [0, 9, 30, 60, 77, 120]) {
    const s = tick / 120,
      got = every(path, tick);
    for (const p of ['x', 'y', 'seen'])
      for (let i = 0; i < 4; i++) {
        let row = [
          A[p][i],
          ...list.map((v, j) => A[p][i] + ((B[p][i] - A[p][i]) * (j + 1)) / 4 + v[p][i]),
          B[p][i]
        ];
        while (row.length > 1) row = row.slice(1).map((v, k) => row[k] + (v - row[k]) * s);
        assert.ok(
          Math.abs(got[p][i] - row[0]) < 1e-4,
          p + ' of dot ' + i + ' at tick ' + tick + ': ' + got[p][i] + ' and ' + row[0]
        );
      }
  }
});
// EACH PROP HAS A PATH OF ITS OWN. Where a dot goes and how it looks on the way are different
// things, and need not be drawn toward the same number of places. (How soon paint fades was once
// tied to how many places its way through a river had, because one list held both.)
test('each prop may have a path of its own, with its own number of places: each is still the one line used on itself', () => {
  const A = every0(one),
    B = every0(two),
    line = { ticks: 120, ease: 'linear' },
    dim = [-0.2, -0.5, -0.4, -0.1, -0.3].map(v => new Float32Array(4).fill(v)),
    said = { x: [joins.x, parts.x], y: [joins.y, parts.y], seen: dim },
    path = through(still(A), still(B), line, 0, said);
  for (const tick of [0, 9, 30, 60, 77, 120]) {
    const s = tick / 120,
      got = every(path, tick);
    for (const p of ['x', 'y', 'seen', 'z'])
      for (let i = 0; i < 4; i++) {
        const list = said[p] || [];
        let row = [
          A[p][i],
          ...list.map(
            (v, j) => A[p][i] + ((B[p][i] - A[p][i]) * (j + 1)) / (list.length + 1) + v[i]
          ),
          B[p][i]
        ];
        while (row.length > 1) row = row.slice(1).map((v, k) => row[k] + (v - row[k]) * s);
        assert.ok(
          Math.abs(got[p][i] - row[0]) < 1e-4,
          p + ' of dot ' + i + ' at tick ' + tick + ': ' + got[p][i] + ' and ' + row[0]
        );
      }
  }
  /* (and how one prop is drawn changes nothing of another) */ const fewer = every(
      through(still(A), still(B), line, 0, { x: said.x, y: said.y }),
      40
    ),
    both = every(path, 40);
  assert.deepEqual(both.x, fewer.x);
  assert.deepEqual(both.y, fewer.y);
  assert.notDeepEqual(both.seen, fewer.seen);
  assert.throws(() => through(still(A), still(B), line, 0, { where: [joins.x] }), /where/);
});
test('a dot may be told it is no longer drawn: from then its way is the straight one', () => {
  const live = new Uint8Array([1, 0, 1, 0]),
    path = through(one, two, slow, 10, paths([joins, parts]), live),
    straight = through(one, two, slow, 10),
    bent = through(one, two, slow, 10, paths([joins, parts]));
  const a = every(path, 70),
    b = every(straight, 70),
    c = every(bent, 70);
  for (const p of PROPS)
    for (let i = 0; i < 4; i++) assert.ok(Math.abs(a[p][i] - (live[i] ? c : b)[p][i]) < 1e-5);
});
// Craig: "I suspect that the wind actually needs to come in different times." "The
// whole transition may take a specific period of time. We fit everything in, we'll say 3 seconds,
// but within ... those 3 seconds, some transitions may be faster than others." So a dot may wait,
// and a dot may take a number of ticks of its own.
test('a dot may take its own number of ticks: some are quicker than others, and the whole lasts until the last has arrived', () => {
  const way = {
      ticks: 120,
      ease: 'linear',
      takes: [60, 120, 30, 120, 90],
      wait: [0, 0, 30, 0, 30]
    },
    x = (tick, i) => (at(way, tick).x[i] - A.x[i]) / (B.x[i] - A.x[i]);
  assert.ok(Math.abs(x(30, 0) - 0.5) < 1e-6);
  assert.equal(x(60, 0), 1);
  assert.ok(Math.abs(x(30, 1) - 0.25) < 1e-6);
  assert.equal(x(30, 2), 0);
  assert.ok(Math.abs(x(45, 2) - 0.5) < 1e-6);
  assert.equal(x(60, 2), 1);
  assert.ok(Math.abs(x(75, 4) - 0.5) < 1e-6);
  assert.equal(ticksOf(way), 120);
  assert.equal(ticksOf({ ticks: 120, takes: [60, 20], wait: [100, 0] }), 160);
  const path = through(still(A), still(B), way, 0, {}),
    d = path.at(45);
  assert.ok(Math.abs((d.x[2] - A.x[2]) / (B.x[2] - A.x[2]) - 0.5) < 1e-6);
  assert.equal(path.done(119), false);
  assert.equal(path.done(120), true);
  // (a dot that waits and then takes its time arrives after the window: the whole lasts till then)
  const waits = through(
    still(A),
    still(B),
    { ticks: 120, takes: [60, 20, 20, 20, 20], wait: [100, 0, 0, 0, 0] },
    0,
    {}
  );
  assert.equal(waits.done(159), false);
  assert.equal(waits.done(160), true);
});
// A DOT MAY REST AT EACH END OF ITS TIME. Craig: fade out, then go, and "the
// colors should only fade in when they're actually in position". And when its sight
// was made to run ahead of its place by one number for both ends of a journey: "these pills ...
// they're kind of chunking in again. This is especially when fading in." So how a dot's time is
// spent may be said: for "rests" ticks after it is due it is still where it was, and for as many at
// the end it is already where it is going. What rests there may go out of sight, and come up, where
// it is. (This morning's way of it is gone with its tests: a prop drawn toward one place 160 times
// over.)
test('a dot may rest at each end of its time: for that long it is still where it was, for that long at the end it is already where it is going, and between it goes as ever; how long it lasts is not changed', () => {
  const A = every0(one),
    B = every0(two),
    line = { ticks: 100, ease: 'linear', rests: 20 },
    c = through(still(A), still(B), line, 0),
    at = (ch, tick) => every(ch, tick);
  for (const tick of [0, 10, 20])
    for (const p of PROPS)
      for (let i = 0; i < 4; i++)
        assert.equal(at(c, tick)[p][i], A[p][i], p + ' of dot ' + i + ' at tick ' + tick);
  for (const tick of [80, 90, 100])
    for (const p of PROPS)
      for (let i = 0; i < 4; i++)
        assert.equal(at(c, tick)[p][i], B[p][i], p + ' of dot ' + i + ' at tick ' + tick);
  for (const [tick, share] of [
    [35, 0.25],
    [50, 0.5],
    [65, 0.75]
  ])
    for (let i = 0; i < 4; i++)
      assert.ok(
        Math.abs(at(c, tick).x[i] - (A.x[i] + (B.x[i] - A.x[i]) * share)) < 1e-5,
        'at tick ' + tick + ' dot ' + i + ' is at ' + at(c, tick).x[i]
      );
  assert.equal(ticksOf(line), 100);
  assert.equal(c.done(99), false);
  assert.equal(c.done(100), true);
  // (each dot may rest its own time; and with its own wait and its own length, it rests inside
  // those)
  const each = through(
      still(A),
      still(B),
      { ticks: 100, ease: 'linear', rests: Float32Array.from([0, 10, 20, 30]) },
      0
    ),
    want = [0.25, 15 / 80, 5 / 60, 0];
  for (let i = 0; i < 4; i++)
    assert.ok(
      Math.abs(at(each, 25).x[i] - (A.x[i] + (B.x[i] - A.x[i]) * want[i])) < 1e-5,
      'dot ' + i + ' at tick 25'
    );
  const own = through(
    still(A),
    still(B),
    {
      ticks: 100,
      ease: 'linear',
      wait: Float32Array.from([0, 10, 10, 40]),
      takes: Float32Array.from([100, 50, 50, 60]),
      rests: Float32Array.from([0, 10, 0, 20])
    },
    0
  );
  assert.ok(Math.abs(at(own, 35).x[1] - (A.x[1] + (B.x[1] - A.x[1]) * 0.5)) < 1e-5);
  assert.ok(Math.abs(at(own, 35).x[2] - (A.x[2] + (B.x[2] - A.x[2]) * 0.5)) < 1e-5);
  assert.equal(at(own, 60).x[3], A.x[3]);
  assert.equal(at(own, 80).x[3], B.x[3]);
});
test('a dot that rests is drawn aside only while it is going', () => {
  const A = every0(one),
    B = every0(two),
    bend = [asides(0.4, 0.2, 0), asides(-0.1, 0.5, 0)],
    c = through(still(A), still(B), { ticks: 100, ease: 'linear', rests: 20 }, 0, {
      x: bend.map(d => d.x),
      y: bend.map(d => d.y)
    });
  for (const tick of [5, 20]) assert.equal(every(c, tick).x[0], A.x[0]);
  for (const tick of [80, 95]) assert.equal(every(c, tick).x[0], B.x[0]);
  assert.ok(
    Math.abs(every(c, 50).x[0] - (A.x[0] + B.x[0]) / 2) > 0.05,
    'half way it is on the straight line'
  );
});
function every0(end) {
  const src = end.at(0),
    d = dots(4);
  for (const p of PROPS) d[p].set(src[p]);
  return d;
}
test('how long the whole lasts is worked out from the way as it is now: nothing is remembered, and nothing is written on what it was given', () => {
  const takes = new Float32Array([60, 20]),
    wait = new Float32Array([100, 0]),
    way = { ticks: 120, takes, wait };
  assert.equal(ticksOf(way), 160);
  takes[0] = 10;
  assert.equal(ticksOf(way), 110);
  wait[1] = 200;
  assert.equal(ticksOf(way), 220);
  assert.deepEqual(Object.keys(takes), ['0', '1']);
  assert.deepEqual(Object.keys(wait), ['0', '1']);
  assert.equal(ticksOf({ ticks: 120 }), 120);
  assert.equal(ticksOf({ ticks: 120, wait: 30 }), 150);
  assert.equal(ticksOf({ ticks: 120, wait: new Float32Array([5, 40, 0]) }), 160);
});
test('a dot has an ID, and it is not a prop: it is never mixed', () => {
  const d = dots(3);
  assert.ok(d.id instanceof Int32Array && d.id.length === 3);
  assert.ok(!PROPS.includes('id'));
});
// WHICH DOT A DOT BETWEEN TWO IS. Once it had a name of its own on the way, "of the
// two it goes between", so that no stroke joined it to what came after when it was cut short.
// Nothing is cut short now (change.js: a dot sets out only if it will last), and a dot on its way
// is the dot it is going to be. So the rule is that, and the name is gone.
test('a dot between two is the dot it is going to be; going to be none, it is the dot it was; with none at either end there is none. The same at both ends, it is that dot all the way', () => {
  const P = dots(2),
    Q = dots(2),
    out = dots(2),
    way = { ticks: 10, ease: 'linear' },
    id = () => transition(P, Q, way, 5, out).id[0];
  P.id[0] = 3;
  Q.id[0] = 8;
  assert.equal(id(), 8);
  P.id[0] = 4;
  assert.equal(id(), 8);
  Q.id[0] = 9;
  assert.equal(id(), 9, 'it is the same dot though the one it is going to be is another');
  // (-1: there is no dot. One end with none is still a dot, coming or going; neither end, and there
  // is none)
  Q.id[0] = -1;
  assert.equal(id(), 4);
  P.id[0] = -1;
  assert.equal(id(), -1);
  assert.equal(through(still(P), still(Q), way, 0).at(5).id[0], -1);
  P.id[0] = -1;
  Q.id[0] = 8;
  assert.equal(id(), 8);
  P.id[0] = Q.id[0] = 6;
  P.id[1] = Q.id[1] = 0;
  for (const tick of [0, 5, 10, 30]) {
    assert.equal(transition(P, Q, way, tick, out).id[0], 6);
    assert.equal(out.id[1], 0);
    assert.equal(through(still(P), still(Q), way, 0).at(tick).id[0], 6);
  }
});
// A picture whose first place holds one point until tick 50 and another after, somewhere else; its
// other place holds one point throughout.
const begins = (() => {
  const d = dots(2);
  return {
    n: 2,
    at(tick) {
      d.x[0] = tick < 50 ? tick * 0.01 : 5 + (tick - 50) * 0.01;
      d.y[0] = 0;
      d.id[0] = tick < 50 ? 0 : 1;
      d.x[1] = -tick * 0.02;
      d.y[1] = 1;
      d.id[1] = 7;
      d.seen[0] = d.seen[1] = 1;
      return d;
    }
  };
})();
test('the one question: where was the dot with this ID at that tick? It may answer that it was not there', () => {
  const a = earlier(begins, 40, 30);
  assert.equal(a.there[0], 1);
  assert.ok(Math.abs(a.x[0] - 0.3) < 1e-6);
  assert.equal(a.there[1], 1);
  assert.ok(Math.abs(a.x[1] + 0.6) < 1e-6);
  assert.ok(Math.abs(a.now.x[0] - 0.4) < 1e-6, 'and it gives the dots as they are now');
  const b = earlier(begins, 55, 45);
  assert.equal(b.there[0], 0, 'the place held another point then: this dot was not there');
  assert.equal(b.there[1], 1);
  assert.ok(Math.abs(b.x[1] + 0.9) < 1e-6);
  const c = earlier(begins, 70, 60);
  assert.equal(c.there[0], 1);
  assert.ok(Math.abs(c.x[0] - 5.1) < 1e-6);
  // (a place that holds no dot now held this dot at no tick, though it held none then too)
  const empty = {
    n: 1,
    at() {
      const d = dots(1);
      d.id[0] = -1;
      return d;
    }
  };
  assert.equal(earlier(empty, 40, 30).there[0], 0);
});

// A THING THAT WOULD NOW SAY OTHERWISE SAYS SO. A line's way may be turned while it goes; then it
// would say otherwise about every tick it has been asked about. Whoever keeps what it said must
// know (the strokes do: Astra's review found a stroke pointing backward after the
// ease was turned). So it says how often it has been RETOLD: a number that is another one whenever
// its way is; and a line set out from a line is retold when that one is.
test('a way is told by name: a word it has not is refused, when a line is made and when its way is turned; and it must say how many ticks', () => {
  assert.throws(() => between(still(A), still(B), { tick: 10 }, 0), /way has nothing called tick/);
  assert.throws(() => between(still(A), still(B), { ease: 'linear' }, 0), /must say its ticks/);
  assert.throws(() => through(still(A), still(B), { ticks: 10, waits: 3 }, 0), /called waits/);
  const line = between(still(A), still(B), { ticks: 10 }, 0);
  assert.throws(() => line.set('way', { ticks: 10, eases: 'linear' }), /called eases/);
  assert.equal(line.retold, 0, 'a way that was refused has not been taken');
  line.set('way', { ticks: 20, ease: 'linear', wait: 2, takes: null, rests: 1 });
  assert.equal(line.retold, 1);
});
test('a line says when it has been retold: whenever its way is turned, and whenever the way of a line it set out from is', () => {
  for (const line of [between, through]) {
    const c = line(still(A), still(B), { ticks: 100, ease: 'linear' }, 0),
      was = c.retold;
    c.at(40);
    assert.equal(c.retold, was, 'asking it retold it');
    c.set('way', { ...c.way, ease: 'easeIn' });
    assert.notEqual(c.retold, was);
    assert.equal(c.way.ease, 'easeIn');
    assert.ok(
      Math.abs(c.at(50).x[0] - (A.x[0] + (B.x[0] - A.x[0]) * 0.125)) < 1e-5,
      'and it goes by the way it has now'
    );
  }
  const inner = through(still(A), still(B), { ticks: 100 }, 0),
    outer = through(inner, still(B), { ticks: 100 }, 10),
    was = outer.retold;
  inner.set('way', { ...inner.way, ticks: 80 });
  assert.notEqual(
    outer.retold,
    was,
    'a line set out from a line that was retold says nothing of it'
  );
});
