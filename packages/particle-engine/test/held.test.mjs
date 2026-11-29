// THE TOP LAYER: WHAT IS HELD.
//   node --test packages/particle-engine/test/held.test.mjs
//
// From docs/particle-top-layer.md; the numbers in the headings below are that page's sections.
// Craig: "that top layer only cares about the lines, the moving lines, the flows of these lines.
// Sprites, entities, shapes, what's held." It answers one question: what points are held at a
// moment, and where is each one.
// IT HOLDS ONE SCENE. Getting from one scene to another is a change's (test/change.test.mjs): each
// scene has a top layer of its own. So nothing here shows it a second scene.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHeld, bookOf } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { sameChance as lcg } from './shared.mjs';
import { SUMS } from '../src/shape-at.js';
const written = await readInNode();

// ---- scenes made by hand, as the seam hands them on (src/scene.js) ----
const universe = {
  red: { rgb: [226, 83, 63] },
  gold: { rgb: [242, 197, 61] },
  blue: { rgb: [88, 184, 224] }
};
// (A shape is what it is made of: numbers and names. These are made by hand, each worked out by a
// sum of its own, added to the engine's list under its own name: shape-at.js, "SUMS".)
SUMS['by hand: a disc'] = {
  at: made => ([u, k], moment, into) => {
    into[0] = made.points[k][0] + (made.runs ? u * made.runs : 0);
    into[1] = made.points[k][1];
    into[2] = 0;
    return into;
  },
  colour: made => made.colour
};
const disc = (id, n, r, colour, more = {}) => {
  const R = lcg(id.length * 97 + n),
    points = Array.from({ length: n }, () => {
      const a = R() * 6.2832,
        d = Math.sqrt(R()) * r;
      return [Math.cos(a) * d, Math.sin(a) * d];
    });
  return {
    id,
    entity: more.entity ?? id,
    form: more.form ?? 'one',
    density: 1,
    whole: true,
    space: n / 16800,
    spot: (random, nth) => [more.arrow ? (nth * 0.6180339) % 1 : 0, nth],
    made: { sum: 'by hand: a disc', points, colour, runs: more.runs || 0 },
    ...(more.arrow ? { arrow: more.arrow } : {})
  };
};
// A line that winds (a spiral), whose paint runs in rounds and begins again at a painted spot taken
// by chance: the galaxy's kind.
SUMS['by hand: a spiral'] = {
  at: made => ([u, k], moment, into) => {
    into[0] = Math.cos(u * 9) * (0.1 + 0.3 * u) + made.across[k];
    into[1] = Math.sin(u * 9) * (0.1 + 0.3 * u);
    into[2] = 0;
    return into;
  },
  colour: made => made.colour,
  again(made, run, spot, random) {
    const k = Math.floor(random() * made.places.length);
    spot[0] = Math.max(0, made.places[k] - run / 2);
    spot[1] = k;
  },
  paths: made => made.places.length
};
const spiral = (() => {
  const R = lcg(5),
    n = 300,
    across = Array.from({ length: n }, () => (R() - 0.5) * 0.04),
    places = Array.from({ length: n }, () => R());
  return {
    id: 'spiral',
    entity: 'spiral',
    form: 'one',
    density: 1,
    whole: true,
    space: n / 16800,
    spot: (random, nth) => [places[nth], nth],
    made: { sum: 'by hand: a spiral', across, places, colour: 'blue' },
    arrow: { speed: 0.06, run: 0.3, again: true }
  };
})();
const scene = (shapes, frames, more = {}) => ({
  shapes,
  entities: Object.fromEntries(
    Object.entries(frames).map(([k, f]) => [k, { at: [f[0], f[1], 0], size: f[2] ?? 1, scale: 1 }])
  ),
  ...more
});
const boat = disc('boat', 300, 0.1, 'gold'),
  boatTurned = disc('boat', 300, 0.1, 'gold', { form: 'turned' }),
  sun = disc('sun', 200, 0.08, 'red'),
  moon = disc('moon', 200, 0.08, 'blue'),
  stream = disc('stream', 300, 0.05, 'blue', { arrow: { speed: 0.05 }, runs: 0.6 });
const FIRST = scene([stream, boat, sun], {
    stream: [-0.3, 0.5],
    boat: [-0.5, 0],
    sun: [0.6, -0.5]
  }),
  SECOND = scene([stream, boat, moon], {
    stream: [-0.3, 0.5],
    boat: [0.4, 0.1],
    moon: [-0.6, -0.5]
  }),
  ALL = scene([stream, boat, sun, spiral], {
    stream: [-0.3, 0.5],
    boat: [-0.5, 0],
    sun: [0.6, -0.5],
    spiral: [0.3, 0.2]
  });
// The top layer of a scene, with room for 4,000 points unless it is told otherwise.
const showing = (s, more = {}) => createHeld(universe, s, { budget: 4000, ...more });
// What is held at a moment: every point by its name. (It fails if two points have one name: section
// 2.) "tops": a top layer, or several: a page of the book has one for each thing it holds.
const held = (tops, t) => {
  const out = new Map();
  for (const h of [tops].flat()) heldBy(h, t, out);
  return out;
};
const heldBy = (h, t, out) => {
  const n = h.at(t),
    P = h.points;
  for (let p = 0; p < n; p++) {
    const name = h.name(p);
    assert.ok(!out.has(name), 'two points have the name ' + name + ' at ' + t);
    out.set(name, {
      x: P.X[p],
      y: P.Y[p],
      z: P.Z[p],
      colour: P.COLOUR[p],
      size: P.SIZE[p],
      strong: P.STRONG[p],
      been: P.BEEN[p],
      left: P.LEFT[p],
      entity: h.whose(p).entity,
      form: h.whose(p).form,
      place: h.whose(p).place,
      round: h.whose(p).round
    });
  }
};
const of = (map, entity) => new Map([...map].filter(([, v]) => v.entity === entity));
const alike = (a, b, what) => {
  assert.equal(a.size, b.size, what);
  for (const [k, v] of a) {
    const w = b.get(k);
    assert.ok(
      w && v.x === w.x && v.y === w.y && v.z === w.z && v.colour === w.colour,
      what + ': ' + k + ' differs'
    );
  }
};
// The farthest any named point moves between two answers a thirtieth of a second apart, over a
// stretch of time.
const farthestLeap = (h, from, to) => {
  let last = null,
    worst = 0,
    names = 0,
    where = '';
  for (let t = from; t < to; t += 1 / 30) {
    const now = held(h, t);
    if (last)
      for (const [k, v] of now) {
        const w = last.get(k);
        if (!w) continue;
        names++;
        const far = Math.hypot(v.x - w.x, v.y - w.y, v.z - w.z);
        if (far > worst) {
          worst = far;
          where = k + ' at ' + t.toFixed(2);
        }
      }
    last = now;
  }
  return { worst, names, where };
};

// ---- 1: a pure function ----
test('asked about the same moment twice, whatever was asked between, the answer is the same', () => {
  const h = showing(ALL),
    a = held(h, 3.7);
  held(h, 9);
  held(h, 3.2);
  alike(a, held(h, 3.7), 'asked again');
});
test('two of it, told the same things, answer alike', () => {
  const a = showing(ALL),
    b = showing(ALL);
  for (let t = 2; t < 3; t += 0.1) held(a, t);
  alike(held(a, 4), held(b, 4), 'the other one');
});

// ---- 2: what it answers with, and the one promise ----
test('each point has a name, a place, a colour, a look, how long it has been and has left, and its brush: and nothing about being seen', () => {
  const h = showing(FIRST),
    now = held(h, 2);
  assert.equal(now.size, 800);
  for (const [k, v] of now) {
    assert.ok(Number.isFinite(v.x) && Number.isFinite(v.y) && Number.isFinite(v.z), k);
    assert.ok(v.colour >= 0 && v.colour < 3);
    assert.ok(v.size > 0 && v.strong > 0);
  }
  assert.deepEqual(Object.keys(h.points).sort().join(), 'BEEN,BRUSH,COLOUR,LEFT,SIZE,STRONG,X,Y,Z');
  assert.deepEqual(Object.keys(h.keys).sort().join(), 'PLACE,ROUND,WHO');
});
test('no named point ever leaps: a still thing, paint on a line, paint that runs in rounds on a winding line', () => {
  const leap = farthestLeap(showing(ALL), 0.5, 30);
  assert.ok(leap.names > 500000, 'names looked at: ' + leap.names);
  assert.ok(leap.worst < 0.03, 'the point ' + leap.where + ' leapt ' + leap.worst);
});
test('a new round is a new name, and a point is never held past the end of its line', () => {
  const h = showing(scene([spiral], { spiral: [0, 0] })),
    rounds = new Map();
  let past = 0;
  for (let t = 0.5; t < 30; t += 0.1)
    for (const [k, v] of held(h, t)) {
      rounds.set(v.place, (rounds.get(v.place) || new Set()).add(v.round));
      if (Math.hypot(v.x, v.y) > 0.4 + 0.03) past++;
    }
  assert.equal(past, 0, past + ' points were held beyond the end of the spiral');
  assert.ok(
    [...rounds.values()].every(s => s.size >= 2),
    'every place has had more than one round'
  );
});
test('paint goes along a winding line at an even speed, however it winds', () => {
  const h = showing(scene([spiral], { spiral: [0, 0] })),
    a = held(h, 5),
    b = held(h, 5.5);
  const speeds = [];
  for (const [k, v] of a) {
    const w = b.get(k);
    if (w) speeds.push(Math.hypot(v.x - w.x, v.y - w.y) / 0.5);
  }
  speeds.sort((x, y) => x - y);
  const mid = speeds[speeds.length >> 1];
  assert.ok(speeds.length > 200);
  assert.ok(
    Math.abs(mid - 0.06) < 0.012,
    'half go slower than ' + mid + ', and the line says 0.06'
  );
  assert.ok(
    speeds[Math.floor(speeds.length * 0.95)] < 0.09 &&
      speeds[Math.floor(speeds.length * 0.05)] > 0.035,
    'some go at ' + speeds[0] + ' and some at ' + speeds[speeds.length - 1]
  );
});
test('a point has been no time when it begins and has none left when it ends; between, each changes by the time that went by and no more, and the two together are its whole life; a point that does not run in rounds has always been and has always left', () => {
  const h = showing(scene([spiral, boat], { spiral: [0, 0], boat: [0.5, 0.5] })),
    dt = 1 / 30,
    slack = dt + 1e-4;
  let last = null,
    began = 0,
    over = 0,
    step = 0,
    atBegin = 0,
    atEnd = 0,
    longest = 0,
    lifeMoved = 0;
  for (let t = 0.5; t < 30; t += dt) {
    const now = held(h, t);
    for (const [k, v] of now) {
      if (v.entity === 'boat') {
        assert.equal(v.been, Infinity);
        assert.equal(v.left, Infinity);
        continue;
      }
      assert.ok(v.been >= 0 && v.left >= 0, k + ': ' + v.been + ', ' + v.left);
      longest = Math.max(longest, v.been + v.left);
      const w = last && last.get(k);
      if (w) {
        step = Math.max(step, Math.abs(v.been - w.been - dt), Math.abs(w.left - v.left - dt));
        lifeMoved = Math.max(lifeMoved, Math.abs(v.been + v.left - w.been - w.left));
      } else if (last) {
        began++;
        atBegin = Math.max(atBegin, v.been);
      }
    }
    if (last)
      for (const [k, w] of last)
        if (!now.has(k)) {
          over++;
          atEnd = Math.max(atEnd, w.left);
        }
    last = now;
  }
  assert.ok(began > 200 && over > 200, 'few began or ended: ' + began + ', ' + over);
  assert.ok(longest > 2, 'none lived long: ' + longest);
  assert.ok(atBegin <= slack, 'one that had just begun had been ' + atBegin);
  assert.ok(atEnd <= slack, 'one on its last moment had ' + atEnd + ' left');
  assert.ok(step <= 1e-3, 'in one step it changed by ' + step + ' more or less than the step');
  assert.ok(lifeMoved <= 1e-3, 'its whole life changed by ' + lifeMoved);
});
test('said twice in one scene, a shape of an entity is held once; and how strong its paint is follows from how dense it is', () => {
  const twice = showing(scene([boat, boat], { boat: [0, 0] }));
  assert.equal(twice.who().length, 1);
  assert.equal(twice.at(0), boat.space * 16800, 'its points are there once');
  const strongOf = density => {
    // (as many points whatever its density: it is said to take that much less space)
    const dense = { ...boat, density, space: boat.space / density },
      h = showing(scene([dense], { boat: [0, 0] }));
    h.at(0);
    return h.points.STRONG[0];
  };
  assert.ok(Math.abs(strongOf(0.5) - (0.45 + 0.55 * 0.5)) < 1e-6);
  assert.equal(strongOf(1), 1);
  assert.equal(strongOf(3), 1, 'never more than all');
});
test('any moment may be asked, and one before the first: a place on a line is then in an earlier round, and says the same each time it is asked', () => {
  const h = showing(scene([spiral], { spiral: [0, 0] })),
    before = held(h, -2),
    rounds = [...before.values()].map(point => point.round);
  assert.ok(before.size > 100, 'only ' + before.size + ' points are held before the first moment');
  assert.ok(rounds.some(round => round < 0), 'no place is in a round before the first');
  h.at(7);
  const again = held(h, -2);
  assert.equal(again.size, before.size);
  for (const [name, point] of before) {
    const other = again.get(name);
    assert.ok(other, name + ' is not held when asked again');
    assert.equal(other.x, point.x);
    assert.equal(other.y, point.y);
  }
});
test('places on a line do not all begin their rounds together: at one moment they are each some way through', () => {
  const h = showing(scene([spiral], { spiral: [0, 0] })),
    been = [...held(h, 3).values()].map(point => point.been.toFixed(3));
  assert.ok(new Set(been).size > been.length * 0.8, 'many have been exactly as long as another');
});
test('an entity is where its scene has it, and as big: and its points have the same names and the same places inside it', () => {
  const a = held(showing(scene([boat], { boat: [-0.5, 0] })), 1),
    b = held(showing(scene([boat, sun], { boat: [0.4, 0.1, 2], sun: [0, 0] })), 1);
  assert.equal(of(b, 'boat').size, 300);
  for (const [k, v] of a) {
    const w = b.get(k);
    assert.ok(w, 'the boat has no point called ' + k + ' in the other scene');
    assert.ok(
      Math.abs((w.x - 0.4) / 2 - (v.x + 0.5)) < 1e-6 && Math.abs((w.y - 0.1) / 2 - v.y) < 1e-6,
      k + ' is somewhere else inside the boat'
    );
  }
});
test('an entity has as many points whatever is with it, and whatever size it is', () => {
  assert.equal(of(held(showing(FIRST), 1), 'boat').size, 300);
  assert.equal(of(held(showing(scene([boat], { boat: [0, 0, 3] })), 1), 'boat').size, 300);
});
test('what there is no room for is refused, and there is no top layer then; and a setting there is no name for is refused', () => {
  const crowded = scene([moon, stream, boat, sun], {
    moon: [0, 0],
    stream: [0, 0.5],
    boat: [0.4, 0],
    sun: [0, 0]
  });
  assert.throws(() => showing(crowded, { budget: 700 }), /room/);
  const fits = showing(scene([boat, sun], { boat: [0, 0], sun: [0.5, 0] }), { budget: 700 });
  assert.equal(held(fits, 1).size, 500);
  assert.throws(() => showing(FIRST, { fade: 1 }), /fade/);
  assert.throws(() => showing(FIRST, { spare: 1 }), /spare/);
  assert.throws(() => createHeld(universe, FIRST), /budget/);
});

// ---- 5: one scene ----
test('it is made of one scene, and holds it for all of its time; there is no way to tell it another', () => {
  const h = showing(FIRST);
  for (const t of [0, 0.5, 40, 4000]) assert.equal(held(h, t).size, 800, 'at ' + t);
  // (all that a top layer says: none of it takes a scene)
  assert.deepEqual(Object.keys(h).sort(), [
    ...['at', 'carried', 'colours', 'holdings', 'keys', 'name', 'points', 'who', 'whose']
  ]);
});
test('what a scene says about a change is not read: how long it takes, what follows it, how an entity gets there', () => {
  const plain = showing(FIRST),
    said = showing({
      ...FIRST,
      takes: 9,
      follows: { scene: SECOND, after: 1 },
      entities: Object.fromEntries(
        Object.entries(FIRST.entities).map(([k, f]) => [k, { ...f, arc: true }])
      )
    });
  for (const t of [0, 0.5, 1.5, 5, 20]) alike(held(plain, t), held(said, t), 'at ' + t);
});

// ---- THE BOOK ITSELF, as the engine makes it (book.js): each page's top layers, one for each
// thing it holds.
const book = bookOf(written, { rate: 60, budget: 12000 }),
  beats = written.book.scenes,
  page = n => book.picture(n).made.things.map(thing => thing.made.top);
test('the twelve-page book: on every page, no two points share a name and no named point leaps', () => {
  for (let n = 0; n < beats.length; n++) {
    const h = page(n),
      leap = farthestLeap(h, 0, 4);
    assert.ok(leap.names > 100000, 'page ' + (n + 1) + ': names looked at ' + leap.names);
    assert.ok(leap.worst < 0.06, `page ${n + 1}: the point ${leap.where} leapt ${leap.worst}`);
    assert.ok(held(h, 4).size > 1000);
  }
});
test('in the book, an entity that is on two pages running, in the same form, has the same names on both', () => {
  const a = held(page(4), 3),
    b = held(page(5), 3);
  let both = 0;
  for (const k of a.keys()) if (b.has(k)) both++;
  assert.ok(both > 2000, both + ' names are on page 5 and on page 6, of ' + a.size);
});
