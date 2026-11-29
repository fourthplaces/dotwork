// THE RIVERS a change of page goes by.
//   node --test packages/particle-engine/test/rivers.test.mjs
//
// Craig: "From A to B, find your nearest river that flows into the nearest delta."
// "Yes, that's it."
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  change,
  riverBetween,
  RIVERS
} from '../src/index.js';
import {
  how,
  paced,
  fromDots,
  toDots,
  theRiver,
  asPicture,
  fieldA,
  fieldB,
  turned,
  longOf
} from './by-hand.mjs';

test('a river between two scenes has rivers that reach to where the paint is, one stream, and a delta that reaches to where it is to go; the same chance makes the same one', () => {
  const sides = theRiver.branches.map(b => b.side);
  assert.equal(sides[0], 'trunk');
  assert.ok(
    sides.filter(v => v === 'up').length >= 3 && sides.filter(v => v === 'down').length >= 3,
    sides.join(' ')
  );
  assert.deepEqual(
    riverBetween(fromDots, toDots, 3).branches.map(b => b.points),
    theRiver.branches.map(b => b.points)
  );
  assert.notDeepEqual(
    riverBetween(fromDots, toDots, 4).branches.map(b => b.points),
    theRiver.branches.map(b => b.points)
  );
  const off = (d, side) => {
    let sum = 0;
    for (let i = 0; i < d.n; i += 3) {
      const on = theRiver.claimed(d.x[i], d.y[i], side);
      sum += Math.hypot(on.x - d.x[i], on.y - d.y[i]);
    }
    return sum / Math.ceil(d.n / 3);
  };
  assert.ok(
    off(fromDots, 'up') < 0.12,
    'paint is ' + off(fromDots, 'up') + ' from its nearest river, on the whole'
  );
  assert.ok(
    off(toDots, 'down') < 0.12,
    'a place is ' + off(toDots, 'down') + ' from the delta, on the whole'
  );
  for (const b of theRiver.branches.slice(1))
    assert.ok(
      theRiver.branches[b.parent].points.some(
        p => Math.hypot(p[0] - b.points[0][0], p[1] - b.points[0][1]) < 0.08
      ),
      'a branch does not begin on the one it is a branch of'
    );
});
// Craig: "Better! But we need
// to randomize it". (And before, of paths: "Why is it still so uniform?" "It should be random,
// right?" "So the paths need to be random.")
test('a river is another river for another chance, and not only a little: its one stream lies another way, in another place, and it has another number of branches', () => {
  const made = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map(chance =>
      riverBetween(fromDots, toDots, chance)
    ),
    lean = r => {
      const t = r.branches[0].points;
      return Math.atan2(t[t.length - 1][1] - t[0][1], t[t.length - 1][0] - t[0][0]);
    },
    mid = r => {
      const t = r.branches[0].points,
        m = t[t.length >> 1];
      return m;
    };
  const leans = made.map(lean),
    least = Math.min(...leans),
    most = Math.max(...leans);
  assert.ok(
    most - least > 0.6,
    'every stream lies within ' + (most - least).toFixed(2) + ' of a turn of every other'
  );
  const ys = made.map(r => mid(r)[1]);
  assert.ok(Math.max(...ys) - Math.min(...ys) > 0.3, 'every stream goes through the same place');
  assert.ok(
    new Set(made.map(r => r.branches.length)).size >= 4,
    'every river has as many branches'
  );
  const bends = made.map(r => {
    const t = r.branches[0].points;
    let long = 0;
    for (let k = 1; k < t.length; k++)
      long += Math.hypot(t[k][0] - t[k - 1][0], t[k][1] - t[k - 1][1]);
    return long / Math.hypot(t[t.length - 1][0] - t[0][0], t[t.length - 1][1] - t[0][1]);
  });
  assert.ok(Math.max(...bends) > 1.06, 'no stream wanders');
  // (and whatever the chance, it still reaches the paint and the places, and still flows one way)
  for (const river of made) {
    let sum = 0;
    for (let i = 0; i < 600; i += 5) {
      const on = river.claimed(fromDots.x[i], fromDots.y[i], 'up');
      sum += Math.hypot(on.x - fromDots.x[i], on.y - fromDots.y[i]);
    }
    assert.ok(sum / 120 < 0.16, 'paint is ' + sum / 120 + ' from its nearest river');
    assert.ok(
      lean(river) > -1.3 && lean(river) < 1.3,
      'a stream runs back from where the paint is going'
    );
  }
});
test('every river in the bunch can be made, reaches the paint and the places, and flows one way along each of its streams', () => {
  assert.ok(RIVERS.length >= 6);
  assert.equal(new Set(RIVERS.map(k => k.id)).size, RIVERS.length);
  for (const kind of RIVERS)
    for (const chance of [1, 2, 3]) {
      const river = riverBetween(fieldA, fieldB, chance, kind.how),
        trunks = river.branches.filter(b => b.side === 'trunk');
      assert.ok(
        trunks.length >= 1 && trunks.length <= (kind.how.streams || 1),
        kind.id + ' has ' + trunks.length + ' streams'
      );
      let sum = 0;
      for (let i = 0; i < 900; i += 9) {
        const on = river.claimed(fieldA.x[i], fieldA.y[i], 'up');
        sum += Math.hypot(on.x - fieldA.x[i], on.y - fieldA.y[i]);
      }
      assert.ok(
        sum / 100 < 0.3,
        kind.id + ': paint is ' + (sum / 100).toFixed(2) + ' from its nearest river'
      );
      for (const [i, j] of [
        [0, 5],
        [300, 44],
        [777, 600]
      ]) {
        const a = river.claimed(fieldA.x[i], fieldA.y[i], 'up'),
          b = river.claimed(fieldB.x[j], fieldB.y[j], 'down');
        if (river.branches[a.branch].system !== river.branches[b.branch].system) continue;
        const way = river.route(fieldA.x[i], fieldA.y[i], fieldB.x[j], fieldB.y[j]),
          trunk = river.branches.findIndex(
            v => v.side === 'trunk' && v.system === river.branches[a.branch].system
          );
        for (let k = 1; k < way.length; k++)
          assert.ok(
            Math.hypot(way[k][0] - way[k - 1][0], way[k][1] - way[k - 1][1]) < 0.25,
            kind.id + ': a break in the way'
          );
        const on = way
          .filter(p => {
            const q = river.nearest(trunk, p[0], p[1]);
            return Math.hypot(q[0] - p[0], q[1] - p[1]) < 1e-6;
          })
          .map(p => river.along(trunk, p[0], p[1]));
        // (a stream that crosses itself has two places at one point: there the check cannot tell
        // which it is at, so it is asked only of streams that do not)
        if (['across', 'wind'].includes(kind.how.course))
          for (let k = 1; k < on.length; k++)
            assert.ok(on[k] >= on[k - 1] - 1e-6, kind.id + ': it goes back up its stream');
      }
    }
});
test('a stream may swirl: it goes round, more than once about; and a stream may make a loop on its way, a whole turn, and go on', () => {
  for (const chance of [1, 2, 3, 4]) {
    const swirl = riverBetween(fieldA, fieldB, chance, { course: 'swirl' }).branches[0],
      loop = riverBetween(fieldA, fieldB, chance, { course: 'loop' }).branches[0],
      plain = riverBetween(fieldA, fieldB, chance, { course: 'across' }).branches[0];
    assert.ok(turned(swirl) > 1, 'the swirl goes ' + turned(swirl).toFixed(2) + ' of a turn round');
    assert.ok(
      turned(loop) > 0.8 && turned(loop) < 1.6,
      'the loop goes ' + turned(loop).toFixed(2) + ' of a turn round'
    );
    assert.ok(
      turned(plain) < 0.5,
      'a stream that only goes across goes ' + turned(plain).toFixed(2) + ' of a turn round'
    );
  }
});
test('each stream its own way: of several streams one may be long and one short, and they do not all take the same course', () => {
  const courses = new Set();
  let most = 0;
  for (const chance of [1, 2, 3, 4, 5, 6]) {
    const trunks = riverBetween(fieldA, fieldB, chance, {
      streams: 4,
      course: 'any'
    }).branches.filter(b => b.side === 'trunk');
    assert.ok(trunks.length >= 2);
    for (const t of trunks) courses.add(t.course);
    const longs = trunks.map(longOf);
    most = Math.max(most, Math.max(...longs) / Math.min(...longs));
  }
  assert.ok(courses.size >= 4, 'only these courses were taken: ' + [...courses].join(', '));
  assert.ok(most > 3, 'the longest stream is only ' + most.toFixed(1) + ' times the shortest');
});
test('with more than one stream, paint goes by the stream that claims it to a place that stream reaches, and never from one stream to another; what a stream cannot place goes, or comes, where it is', () => {
  for (const kind of RIVERS.filter(k => (k.how.streams || 1) > 1)) {
    let river = null;
    const c = change(
      asPicture(fieldA),
      asPicture(fieldB),
      how({ river: (from, to) => (river = riverBetween(from, to, 4, kind.how)), paces: paced }),
      0
    );
    assert.ok(c.count.became > 500, kind.id + ': only ' + c.count.became + ' of 900 travel');
    assert.equal(c.count.became + c.count.goes, 900);
    assert.equal(c.count.became + c.count.comes, 900);
    for (let i = 0; i < c.n; i++)
      if (c.kindOf(i) === 'became')
        assert.equal(
          river.streamAt(fieldA.x[c.fromRow[i]], fieldA.y[c.fromRow[i]], 'up'),
          river.streamAt(fieldB.x[c.toRow[i]], fieldB.y[c.toRow[i]], 'down'),
          kind.id + ': a dot went from one stream to another'
        );
  }
});
test('they do not all go through the middle: by many small rivers, paint half way along its way is spread over the page; by one stream through the middle, it is gathered there', () => {
  const spread = id => {
    const kind = RIVERS.find(k => k.id === id),
      c = change(
        asPicture(fieldA),
        asPicture(fieldB),
        how({ river: (from, to) => riverBetween(from, to, 4, kind.how), loose: 0 }),
        0
      );
    let sx = 0,
      sy = 0,
      n = 0;
    const at = [];
    for (let i = 0; i < c.n; i++)
      if (c.kindOf(i) === 'became') {
        const d = c.at(50);
        at.push([d.x[i], d.y[i]]);
        sx += d.x[i];
        sy += d.y[i];
        n++;
      }
    return Math.sqrt(
      at.reduce((sum, p) => sum + (p[0] - sx / n) ** 2 + (p[1] - sy / n) ** 2, 0) / n
    );
  };
  const middle = spread('middle'),
    many = spread('many');
  assert.ok(
    many > 1.8 * middle,
    'by many rivers paint is spread ' + many.toFixed(2) + ', and by one stream ' + middle.toFixed(2)
  );
});
test('from A to B: the way begins on the river nearest the paint, runs down into the one stream, along it the way it flows, and out by the delta nearest its place', () => {
  const along = p => theRiver.along(0, p[0], p[1]);
  for (const [i, j] of [
    [0, 0],
    [7, 300],
    [201, 44],
    [599, 599],
    [120, 121]
  ]) {
    const way = theRiver.route(fromDots.x[i], fromDots.y[i], toDots.x[j], toDots.y[j]),
      begun = theRiver.claimed(fromDots.x[i], fromDots.y[i], 'up'),
      ended = theRiver.claimed(toDots.x[j], toDots.y[j], 'down');
    assert.ok(Math.hypot(way[0][0] - begun.x, way[0][1] - begun.y) < 1e-6);
    assert.ok(
      Math.hypot(way[way.length - 1][0] - ended.x, way[way.length - 1][1] - ended.y) < 1e-6
    );
    for (let k = 1; k < way.length; k++)
      assert.ok(
        Math.hypot(way[k][0] - way[k - 1][0], way[k][1] - way[k - 1][1]) < 0.2,
        'a break in the way'
      );
    const on = way
      .filter(p => {
        const q = theRiver.nearest(0, p[0], p[1]);
        return Math.hypot(q[0] - p[0], q[1] - p[1]) < 1e-6;
      })
      .map(p => along(p));
    assert.ok(on.length >= 2, 'the way does not pass along the one stream');
    for (let k = 1; k < on.length; k++)
      assert.ok(on[k] >= on[k - 1] - 1e-6, 'it goes back up the stream');
  }
});
test('a river needs paint to gather: with fewer than twelve dots at either end there is none, and nothing fails', () => {
  const some = n => ({
    n,
    x: Float32Array.from({ length: n }, (_, i) => i * 0.1),
    y: new Float32Array(n)
  });
  for (const [a, b] of [
    [0, 5],
    [5, 0],
    [3, 3],
    [11, 40],
    [40, 11]
  ])
    assert.equal(riverBetween(some(a), some(b), 3), null, a + ' and ' + b + ' dots');
  assert.ok(riverBetween(some(12), some(12), 3), 'twelve at each end is enough');
});
