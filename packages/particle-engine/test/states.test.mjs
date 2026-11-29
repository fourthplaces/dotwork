// A SCENE IS A STATE OF THE STAGE: what it holds, each thing by its id, and how each stands.
//   node --test packages/particle-engine/test/states.test.mjs
//
// Craig, 28 November (docs/particle-ledger.md, 11.66 and 11.67): "What is a scene? ... things
// appear and things disappear." "Suppose I have the whole story on a single page. It should
// still work." "Being able to flip through states, transition through states at any point. If
// I ... jump from page one to page 5, and then I jump from page 5 to word 7 to word 3, it
// should all just work like that." And of who is on the stage: "you may have an actor leave
// the scene and then come back ... They're never really gone; they've just disappeared."
// So: a scene has a name; it may be said as another scene with differences; the book has a
// cast, each actor said once; and a show goes to any scene by its name, from wherever it is.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readBook, bookOf, createShow } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { heldIn, sameChance } from './shared.mjs';

const written = await readInNode(),
  ROCK = { about: [0, 0.1], angle: 0.1, duration: 2 },
  // A SMALL BOOK of the gull book's own entities: a sea; then a boat on it; then the boat
  // farther on, and her; and then a night that is said whole.
  small = () => ({
    entities: written.book.entities,
    scenes: [
      { name: 'open sea', wide: 0.9, brush: 0.2, holds: { wave_near: { at: [0, 0.2] } } },
      { name: 'a boat', after: 'open sea', holds: { boat: { at: [-0.3, 0.1], size: 0.3 } } },
      {
        name: 'company',
        after: 'a boat',
        change: { duration: 2 },
        holds: { boat: { at: [0.1, 0.1] }, her: { at: [0.15, -0.05], size: 0.08 } }
      },
      { name: 'night', holds: { sky: {} } }
    ]
  }),
  readWith = (say = () => {}) => {
    const said = small();
    say(said);
    return readBook(said, written.paintingNamed);
  },
  held = (read, n) => Object.fromEntries(read.scenes[n].holds.map(one => [one.name, one])),
  near = (a, b, what) => assert.ok(Math.abs(a - b) < 1e-9, what + ': ' + a + ' and ' + b);

test('a scene has a name: the one it says, or its number; and no two have the same', () => {
  const read = readWith(said => delete said.scenes[3].name);
  assert.deepEqual(
    read.scenes.map(scene => scene.name),
    ['open sea', 'a boat', 'company', '4']
  );
  assert.throws(() => readWith(said => (said.scenes[3].name = 'company')), /Scene 4.*company/);
  assert.throws(() => readWith(said => (said.scenes[3].name = 7)), /Scene 4.*name/);
});

test('a scene said "after" another is that scene, with its differences: what it holds besides, and what stands otherwise', () => {
  const read = readWith(),
    [sea, boat, company, night] = [0, 1, 2, 3].map(n => held(read, n));
  assert.deepEqual(Object.keys(sea), ['wave_near']);
  assert.deepEqual(Object.keys(boat), ['wave_near', 'boat']);
  assert.deepEqual(Object.keys(company), ['wave_near', 'boat', 'her']);
  assert.deepEqual(Object.keys(night), ['sky'], 'a scene that says no "after" is said whole');
  // (the sea is as the first scene says it, in all three)
  assert.deepEqual(boat.wave_near.at, sea.wave_near.at);
  assert.deepEqual(company.wave_near.at, sea.wave_near.at);
  // (the boat stands elsewhere, and is otherwise as it was said: its size is kept)
  near(company.boat.at[0], 0.1, 'across');
  near(company.boat.size, 0.3, 'its size');
  near(boat.boat.at[0], -0.3, 'and the scene before is not touched');
});

test('what a scene says of itself goes with it: how wide, its brush; but the move to it is its own, and so is its name', () => {
  const read = readWith();
  assert.equal(read.scenes[2].wide, read.scenes[0].wide);
  assert.equal(held(read, 2).her.brushAbove, 0.2, 'the first scene\'s brush');
  assert.equal(read.scenes[2].change.duration, 2);
  assert.equal(read.scenes[1].change.duration, undefined);
  // (and a scene after "company" does not take its manner of change)
  const more = readWith(said => said.scenes.push({ after: 'company', holds: {} }));
  assert.equal(more.scenes[4].change.duration, undefined);
  assert.deepEqual(Object.keys(held(more, 4)), ['wave_near', 'boat', 'her']);
});

test('a thing said as nothing is no longer held; and so down the tree: a child is changed, or gone, by its id', () => {
  const gone = readWith(said =>
    said.scenes.push({ name: 'alone', after: 'company', holds: { boat: null } })
  );
  assert.deepEqual(Object.keys(held(gone, 4)), ['wave_near', 'her']);
  assert.throws(
    () => readWith(said => said.scenes.push({ after: 'open sea', holds: { boat: null } })),
    /Scene 5.*boat.*not held/
  );
  // (her, as the boat's child; then moved on the boat; then gone from it)
  const tree = readWith(said => {
    said.scenes[1].holds.boat.children = { her: { at: [0, -0.2], size: 0.2 } };
    said.scenes[2].holds = { boat: { children: { her: { at: [0.1, -0.2] } } } };
    said.scenes.push({ after: 'company', holds: { boat: { children: { her: null } } } });
  });
  assert.equal(held(tree, 1).her.parent, 'boat');
  assert.equal(held(tree, 2).her.parent, 'boat');
  near(held(tree, 2).her.size, 0.2 * 0.3, 'her size, of the boat\'s');
  assert.ok(held(tree, 2).her.at[0] > held(tree, 1).her.at[0], 'moved on the boat');
  assert.deepEqual(Object.keys(held(tree, 4)), ['wave_near', 'boat']);
});

test('it may be after any scene, said before it or later; one that is no scene is refused, and so is a ring', () => {
  const later = readWith(said => {
    said.scenes[0] = { name: 'open sea', after: 'night', holds: { wave_near: { at: [0, 0.2] } } };
  });
  assert.deepEqual(Object.keys(held(later, 0)), ['sky', 'wave_near']);
  assert.throws(() => readWith(said => (said.scenes[1].after = 'storm')), /Scene 2.*storm/);
  assert.throws(
    () => readWith(said => (said.scenes[0].after = 'company')),
    /after.*(open sea|a boat|company)/
  );
});

test('the cast: an actor is said once for the book, what it is one of and what is its own; a scene says only how it stands', () => {
  const read = readWith(said => {
      said.cast = { skiff: { of: 'boat', swing: [ROCK], brush: 0.4 } };
      said.scenes[1].holds = { skiff: { at: [-0.3, 0.1], size: 0.3 } };
      said.scenes[2].holds = { skiff: { at: [0.1, 0.1], still: true, brush: 0.6 } };
    }),
    on = held(read, 1).skiff,
    then = held(read, 2).skiff;
  assert.equal(on.of, 'boat');
  assert.equal(on.swing.length, 1);
  assert.equal(on.swing[0].angle, ROCK.angle);
  assert.equal(on.brush, 0.4, 'its own brush, as the actor says');
  // (the nearest said: the component, then the actor, then its use in a scene)
  assert.equal(then.brush, 0.6);
  assert.equal(then.still, true);
  assert.equal(then.swing.length, 1, 'and what the scene does not say is the actor\'s still');
});

test('an actor is said as an actor: one of an entity the book has, and nothing of where it stands', () => {
  const cast = more => () => readWith(said => (said.cast = { skiff: more }));
  assert.throws(cast({ of: 'ship' }), /actor skiff.*ship/);
  assert.throws(cast({ of: 'boat', at: [0, 0] }), /actor skiff has nothing called at/);
  assert.throws(cast({}), /actor skiff must say what it is/);
  assert.doesNotThrow(cast({ is: written.book.entities.boat }));
});

test('a book says its scenes by name, and a show goes to one by its name, from wherever it is: in any order', () => {
  const book = bookOf(
      { ...written, book: small() },
      { rate: 60, budget: 3000 }
    ),
    show = createShow(book, { page: 0, random: sameChance(5), duration: 1 });
  assert.deepEqual(book.names, ['open sea', 'a boat', 'company', 'night']);
  assert.equal(book.named('company'), 2);
  assert.throws(() => book.named('storm'), /no scene called storm/);
  // (to the last, back to the second, on to the third: each sets out from what is showing)
  let tick = 0;
  for (const [name, n] of [['night', 3], ['a boat', 1], ['company', 2], ['open sea', 0]]) {
    const turn = show.tap(name, (tick += 30));
    assert.ok(turn, 'a turn to ' + name);
    assert.equal(turn.change.to, book.picture(n));
  }
  assert.throws(() => show.tap('storm', 500), /no scene called storm/);
});

// WHAT A CHANGE BETWEEN TWO STATES DOES TO EACH THING, by its id alone. Measured on the small
// book before anything was built for it, and found to hold already: so these keep it so.
const rowsBy = picture => {
    const whose = [];
    for (const one of heldIn(picture))
      for (let i = 0; i < one.points; i++) whose[one.first + i] = one.entity;
    return whose;
  },
  changed = (from, to) => {
    const book = bookOf({ ...written, book: small() }, { rate: 60, budget: 6000 }),
      show = createShow(book, { page: from, random: sameChance(5), duration: 2 }),
      change = show.tap(to, 100).change;
    return { change, P: book.picture(from), Q: book.picture(to) };
  };

test('a change of one thing touches one thing: what is the same in both states plays on, dot for dot, as if nothing had been asked', () => {
  for (const [from, to] of [[0, 1], [1, 2], [2, 0]]) {
    const { change, P } = changed(from, to),
      whose = rowsBy(P),
      { fromRow } = change.made;
    let looked = 0;
    for (const tick of [100, 130, 160, 190, 219]) {
      const d = change.at(tick),
        now = { x: d.x.slice(), y: d.y.slice(), id: d.id.slice(), seen: d.seen.slice() },
        alone = P.at(tick);
      for (let i = 0; i < change.n; i++) {
        const a = fromRow[i];
        if (a < 0 || whose[a] !== 'wave_near' || alone.id[a] < 0) continue;
        looked++;
        assert.equal(change.kindOf(i), 'same');
        assert.equal(now.id[i], alone.id[a], 'the same dot');
        assert.ok(now.x[i] === alone.x[a] && now.y[i] === alone.y[a], 'where it would be');
        assert.equal(now.seen[i], alone.seen[a], 'as much seen');
      }
    }
    assert.ok(looked > 3000, 'rows of the sea looked at: ' + looked);
  }
});

test('a thing held in both states, standing elsewhere, is carried whole: every dot of it as far along its way as every other', () => {
  const { change, P, Q } = changed(1, 2),
    whose = rowsBy(P),
    { fromRow, toRow } = change.made;
  let was = -1;
  for (const tick of [110, 130, 160, 190, 215]) {
    const d = change.at(tick),
      xs = d.x.slice(),
      p = P.at(tick),
      px = p.x.slice(),
      q = Q.at(tick);
    let least = Infinity,
      most = -Infinity,
      dots = 0;
    for (let i = 0; i < change.n; i++) {
      const a = fromRow[i],
        b = toRow[i];
      if (a < 0 || b < 0 || whose[a] !== 'boat') continue;
      const share = (xs[i] - px[a]) / (q.x[b] - px[a]);
      least = Math.min(least, share);
      most = Math.max(most, share);
      dots++;
    }
    assert.ok(dots > 1000, 'dots of the boat: ' + dots);
    assert.ok(most - least < 1e-3, 'at tick ' + tick + ', from ' + least + ' to ' + most);
    assert.ok(least > was && least > 0 && most < 1, 'and farther along at each tick');
    was = least;
  }
});

test('several changes, asked close together: each sets out from wherever the stage is, in any order, and no dot that keeps its name jumps', () => {
  const said = small();
  said.scenes[2].holds.boat.at = [0.3, 0.1];
  said.scenes.push({ name: 'far', after: 'a boat', holds: { boat: { at: [0, -0.2] } } });
  const book = bookOf({ ...written, book: said }, { rate: 60, budget: 4000 }),
    show = createShow(book, { page: 1, random: sameChance(5), duration: 2 }),
    // (six askings in under four seconds, each before the last has arrived but one)
    asked = { 100: 'company', 130: 'far', 150: 'a boat', 165: 'company', 300: 'open sea' },
    last = { 320: 'company' };
  let was = null,
    most = 0;
  for (let tick = 90; tick <= 460; tick++) {
    const to = asked[tick] || last[tick];
    if (to) assert.ok(show.tap(to, tick), 'a change to ' + to);
    const d = show.at(tick).now,
      now = new Map();
    for (let i = 0; i < d.id.length; i++)
      if (d.id[i] >= 0 && d.seen[i] * d.here[i] > 0.2) now.set(i + ':' + d.id[i], [d.x[i], d.y[i]]);
    if (was)
      for (const [name, [x, y]] of now) {
        const before = was.get(name);
        if (before) most = Math.max(most, Math.hypot(x - before[0], y - before[1]));
      }
    was = now;
  }
  // (the boat goes 0.6 of the scene in two seconds, eased: two hundredths of the page a tick
  // at its fastest. A jump would be many times that.)
  assert.ok(most > 0.005 && most < 0.03, 'the most a seen dot moved in a tick: ' + most);
  // (and when the last has arrived, the stage is the scene last asked for, and nothing else)
  const end = show.at(460 + 200).now,
    there = book.picture(book.named('company')).at(460 + 200);
  let dots = 0;
  for (let i = 0; i < there.id.length; i++) if (there.id[i] >= 0) dots++;
  let shown = 0;
  for (let i = 0; i < end.id.length; i++) if (end.id[i] >= 0 && end.seen[i] > 0) shown++;
  assert.equal(shown, dots, 'as many dots as the scene has');
});

// AN ACTOR IS NEVER GONE, ONLY OFF THE STAGE. Craig: "you may have an actor leave the scene and
// then come back to the scene at some point. They're never really gone; they've just
// disappeared." An actor may say how it stands when no scene holds it ("offstage"): then every
// scene that does not place it holds it there. So it is in both states of every change, and is
// carried on and off whole, as anything held in both is. It remembers nothing: offstage it is
// as the cast says, whichever scene was left.
const GULL = { of: 'her', offstage: { at: [0.8, -0.3], size: 0.08 } },
  withGull = said => {
    said.cast = { gull: GULL };
    delete said.scenes[2].holds.her;
    said.scenes[2].holds.gull = { at: [0.15, -0.05], size: 0.08 };
  };

test('an actor that says its offstage is held there by every scene that does not place it; one that says none is not held', () => {
  const read = readWith(said => {
    withGull(said);
    said.cast.skiff = { of: 'boat' };
  });
  for (const n of [0, 1, 3]) {
    const off = held(read, n).gull;
    assert.ok(off, 'scene ' + (n + 1) + ' holds it');
    assert.equal(off.of, 'her');
    near(off.at[0], 0.8, 'across');
    near(off.size, 0.08, 'its size there');
    assert.equal('skiff' in held(read, n), false);
  }
  near(held(read, 2).gull.at[0], 0.15, 'and where a scene places it, it stands as that says');
  // (held as something's child, it is not offstage as well)
  const child = readWith(said => {
    withGull(said);
    delete said.scenes[2].holds.gull;
    said.scenes[2].holds.boat.children = { gull: { at: [0, -0.3], size: 0.2 } };
  });
  assert.equal(held(child, 2).gull.parent, 'boat');
  assert.equal(child.scenes[2].holds.filter(one => one.name === 'gull').length, 1);
});

test('offstage is said as a placing is, and refused with where', () => {
  const off = offstage => () => readWith(said => (said.cast = { gull: { of: 'her', offstage } }));
  assert.throws(off({ at: [0.8, 0], colour: 'red' }), /gull.*nothing called colour/);
  assert.throws(off({ at: [0.8, 0], children: {} }), /actor gull.*offstage.*children/);
  assert.throws(off([0.8, 0]), /actor gull.*offstage/);
});

test('so it comes on and goes off whole, from and to its offstage: the same dots, carried, in a change from any scene to any other', () => {
  const book = bookOf(
      { ...written, book: (said => (withGull(said), said))(small()) },
      { rate: 60, budget: 6000 }
    ),
    travels = (from, to) => {
      const show = createShow(book, { page: from, random: sameChance(5), duration: 2 }),
        change = show.tap(to, 100).change,
        whose = rowsBy(book.picture(from)),
        rows = [];
      for (let i = 0; i < change.n; i++)
        if (change.made.fromRow[i] >= 0 && whose[change.made.fromRow[i]] === 'gull') rows.push(i);
      assert.ok(rows.length > 50, 'dots of the gull: ' + rows.length);
      for (const i of rows) assert.equal(change.kindOf(i), 'same', 'carried, not made again');
      const middle = tick => {
        const d = change.at(tick);
        return rows.reduce((sum, i) => sum + d.x[i], 0) / rows.length;
      };
      return [middle(100), middle(160), middle(225)];
    };
  // (on: from the open sea, where it is offstage, to "company")
  const [off, half, on] = travels(0, 2);
  // (the page is 2 wide, from -1 to 1: offstage it is past the right edge)
  assert.ok(off > 1.2, 'it sets out from its offstage, off the page: ' + off);
  assert.ok(on > 0 && on < 0.6, 'and comes to where the scene has it: ' + on);
  assert.ok(half < off && half > on, 'by way of between');
  // (off again: to the night, which is said whole and never names it)
  const [was, , gone] = travels(2, 3);
  assert.ok(was > 0 && was < 0.6 && gone > 1.2, was + ' to ' + gone);
});
