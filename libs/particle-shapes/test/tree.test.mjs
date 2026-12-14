// THE TREE: a thing may hold things, and a thing has motions of its own.
//   node --test libs/particle-shapes/test/tree.test.mjs
//
// Craig, 25 November (docs/particle-ledger.md, 11.27; the design: docs/particle-tree.md):
//   "You add an object, a child, we'll say, to a parent-child relationship. And parents can have
//    effects, children can have effects. Descendants can have effects. Ancestors can have
//    effects ... just add child. Each layer has its own animation to it."
// And the one rule (4.39): the thing was told to move, so its dots ride along.
// Only what was checked to be clean is here (the design's section 12): a thing's own motion,
// to and fro; and a child, which rides its parent. Written before either was built.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readBook, bookOf, change, createStrokes, BOOK_NUMBERS } from '../src/index.js';
import { readInNode } from '../../../docs/demos/book/read.js';
import { heldIn } from './shared.mjs';
import { PAGE } from '../src/page.js';
import { swayed } from '../src/held-at.js';

const written = await readInNode(),
  RATE = 120,
  SEA = 8, // (the page with the three waves and the boat, counted from 0)
  // (THE BOOK, SAYING NO MOTIONS, and then whatever a test has it say: these hold the rule, and
  // not what the book happens to say today. What the book itself says is held at the end.)
  noMotionsSaid = said => {
    for (const scene of said.scenes)
      for (const placing of Object.values(scene.holds)) delete placing.effects;
    return said;
  },
  bookWith = (say = () => {}) => {
    const said = noMotionsSaid(structuredClone(written.book));
    say(said);
    return bookOf({ ...written, book: said }, { rate: RATE, budget: 6000 });
  },
  readWith = say => {
    const said = noMotionsSaid(structuredClone(written.book));
    say(said);
    return readBook(said, written.paintingNamed);
  },
  holds = (said, page = SEA) => said.scenes[page].holds,
  // (the rows of a picture, by whose they are)
  rowsOf = picture => {
    const whose = [];
    for (const held of heldIn(picture)) {
      const first = held.first;
      for (let i = 0; i < held.points; i++) whose[first + i] = held.entity;
    }
    return whose;
  },
  kept = d => ({ x: d.x.slice(), y: d.y.slice(), id: d.id.slice(), brush: d.brush.slice() }),
  // HOW FAR A MOTION HAS CARRIED A THING, so many seconds in: its whole move from end to end,
  // about where it stands, and back, gently at each end. Every tick, in any order. A MOVE IS SAID
  // IN SHARES OF THE WIDTH OF WHAT HOLDS THE THING ("of": that, as a share of the scene's; the
  // scene itself, if not said); and how far a dot has gone is in the page's own measure.
  onPage = (far, of = 1) => far * of * PAGE.wide,
  carriedBy = (move, duration, seconds, of = 1) =>
    move.map(far => (-onPage(far, of) * Math.cos((Math.PI * seconds) / duration)) / 2),
  SWAY = { move: [0.2, -0.05], duration: 4, returns: true };
// HOW FAR EVERY DOT OF EACH THING IS FROM WHERE IT IS IN ANOTHER BOOK, at a tick: for each thing,
// the least and the most across and down, and how many rows hold another dot.
function carried(asItIs, moved, page, tick) {
  const P = asItIs.picture(page),
    Q = moved.picture(page),
    whose = rowsOf(Q),
    was = kept(P.at(tick)),
    now = Q.at(tick),
    by = {};
  assert.ok(P.n === Q.n, 'as many rows');
  for (let i = 0; i < Q.n; i++) {
    const none = () => ({ x: [Infinity, -Infinity], y: [Infinity, -Infinity], other: 0, dots: 0 }),
      one = (by[whose[i]] ||= none());
    if (was.id[i] !== now.id[i]) one.other++;
    if (now.id[i] < 0 || was.id[i] !== now.id[i]) continue;
    one.dots++;
    const dx = now.x[i] - was.x[i],
      dy = now.y[i] - was.y[i];
    one.x = [Math.min(one.x[0], dx), Math.max(one.x[1], dx)];
    one.y = [Math.min(one.y[0], dy), Math.max(one.y[1], dy)];
  }
  return by;
}
const near = (got, want, what) =>
  assert.ok(Math.abs(got - want) < 2e-6, what + ': ' + got + ', and it should be ' + want);

// ---------------------------------------------------------------
// A THING'S OWN MOTION.

test('a thing, where a page holds it, may say a motion: how far it moves, how long that takes, and that it comes back', () => {
  const read = readWith(said => (holds(said).wave_near.effects = [SWAY])),
    wave = read.scenes[SEA].holds.find(one => one.name === 'wave_near'),
    other = read.scenes[SEA].holds.find(one => one.name === 'wave_far');
  // (a move is handed on as three numbers: across, down, and deep, which is none if not said)
  assert.deepEqual(wave.sways, [{ by: [0.2, -0.05, 0], duration: 4 }]);
  assert.deepEqual(other.sways, [], 'a thing that says none has none');
});

test('a motion that is not said whole is refused, with where it was said', () => {
  const refused = (effect, how) =>
    assert.throws(() => readWith(said => (holds(said).wave_near.effects = [effect])), how);
  refused(
    { move: [0.2], duration: 4, returns: true },
    /wave_near, in scene 9.*move.*across and down/
  );
  refused({ move: [0.2, 'x'], duration: 4, returns: true }, /move.*across and down/);
  refused({ move: [0.2, 0], duration: 0, returns: true }, /duration.*more than none/);
  refused({ move: [0.2, 0], returns: true }, /duration/);
  refused({ move: [0.2, 0], duration: 4 }, /returns/);
  refused({ move: [0.2, 0], duration: 4, returns: false }, /returns/);
  refused({ duration: 4, returns: true }, /move/);
  refused({ move: [0.2, 0], duration: 4, returns: true, spin: 1 }, /spin/);
  assert.throws(() => readWith(said => (holds(said).wave_near.effects = SWAY)), /effects.*list/);
});

test('it carries the thing whole: every dot of it as far as every other, by exactly its move so far; and nothing else on the page moves at all', () => {
  const asItIs = bookWith(),
    moved = bookWith(said => (holds(said).wave_near.effects = [SWAY]));
  for (const tick of [1, 97, 240, 480, 700, 960, 5000]) {
    const by = carried(asItIs, moved, SEA, tick),
      want = carriedBy(SWAY.move, SWAY.duration, tick / RATE);
    for (const [name, one] of Object.entries(by)) {
      assert.equal(one.other, 0, name + ': no row holds another dot');
      if (!one.dots) continue;
      const [x, y] = name === 'wave_near' ? want : [0, 0];
      for (const got of one.x) near(got, x, name + ' across, at tick ' + tick);
      for (const got of one.y) near(got, y, name + ' down, at tick ' + tick);
    }
    assert.ok(by.wave_near.dots > 100, 'the wave has dots');
  }
});

// TIME IS SAID ONE WAY (the plan, rule 4): "duration", one way, about the middle; and "returns".
test('it goes about where the thing stands: it begins half its move back, is where it stands half way through its duration, half its move on after it, and back after twice that', () => {
  const asItIs = bookWith(),
    moved = bookWith(said => (holds(said).wave_near.effects = [SWAY])),
    at = seconds => carried(asItIs, moved, SEA, seconds * RATE).wave_near;
  near(at(0).x[1], onPage(-0.1), 'at the first moment');
  near(at(2).x[0], 0, 'half way through: where it stands');
  near(at(4).x[0], onPage(0.1), 'after its duration, across');
  near(at(4).y[0], onPage(-0.025), 'after its duration, down');
  near(at(8).x[1], onPage(-0.1), 'after twice its duration');
});

test('several motions of one thing add up', () => {
  const asItIs = bookWith(),
    moved = bookWith(said => {
      holds(said).wave_near.effects = [SWAY, { move: [0, 0.1], duration: 1.5, returns: true }];
    }),
    tick = 333,
    one = carried(asItIs, moved, SEA, tick).wave_near,
    a = carriedBy(SWAY.move, 4, tick / RATE),
    b = carriedBy([0, 0.1], 1.5, tick / RATE);
  near(one.x[0], a[0] + b[0], 'across');
  near(one.y[1], a[1] + b[1], 'down');
});

test('any tick, in any order, the same answer', () => {
  const moved = bookWith(said => (holds(said).wave_near.effects = [SWAY])),
    P = moved.picture(SEA),
    ticks = [5, 400, 77, 1200, 400, 5],
    first = ticks.map(tick => kept(P.at(tick)));
  ticks
    .map((tick, k) => [tick, k])
    .reverse()
    .forEach(([tick, k]) => {
      const again = P.at(tick);
      let differ = 0;
      for (let i = 0; i < P.n; i++)
        if (
          again.x[i] !== first[k].x[i] ||
          again.y[i] !== first[k].y[i] ||
          again.id[i] !== first[k].id[i]
        )
          differ++;
      assert.ok(differ === 0, 'tick ' + tick + ': rows that differ: ' + differ);
    });
});

test('the thing was told, not its dots: what of it is carried is drawn as a dot, however fast it goes and whatever its brush; and no dot\'s brush is changed', () => {
  const quick = { move: [0.6, 0], duration: 0.5, returns: true },
    asItIs = bookWith(),
    moved = bookWith(said => (holds(said).her.effects = [quick])),
    P = moved.picture(SEA),
    whose = rowsOf(P),
    strokes = createStrokes({ tail: 36 }),
    drawn = strokes.at(P, 30);
  let hers = 0,
    longest = 0;
  for (let i = 0; i < P.n; i++)
    if (whose[i] === 'her' && drawn.now.id[i] >= 0) {
      hers++;
      longest = Math.max(longest, drawn.long[i]);
      assert.ok(drawn.now.brush[i] > 0, 'a dot of hers has a brush');
    }
  assert.ok(hers > 20 && longest === 0, 'her longest stroke: ' + longest);
  // (and no dot's brush is other than it was)
  const was = kept(asItIs.picture(SEA).at(30)),
    now = P.at(30);
  for (let i = 0; i < P.n; i++) assert.ok(was.brush[i] === now.brush[i]);
});

test('a dot keeps its name: a page turn between two pages that hold the thing moving pairs the same dots as it does without', () => {
  const sway = said => {
      holds(said, 8).wave_near.effects = [SWAY];
      holds(said, 9).wave_near.effects = [SWAY];
    },
    counted = book =>
      change(book.picture(8), book.picture(9), { ticks: 240, chance: 3 }, 100).count;
  assert.deepEqual(counted(bookWith(sway)), counted(bookWith()));
});

test('how far a book\'s motions go may be turned while it plays, by one number: a share of what is said; at none, nothing is carried', () => {
  // Craig, of the waves: "can you increase to and fro" ... "More" ... "give me a knob".
  const asItIs = bookWith(),
    moved = bookWith(said => (holds(said).wave_near.effects = [SWAY])),
    tick = 333,
    whole = carriedBy(SWAY.move, 4, tick / RATE),
    at = () => carried(asItIs, moved, SEA, tick).wave_near;
  assert.equal(moved.motion, 1, 'told nothing, as far as is said');
  near(at().x[0], whole[0], 'as said');
  moved.set('motion', 2.5);
  near(at().x[0], 2.5 * whole[0], 'two and a half times as far, across');
  near(at().y[1], 2.5 * whole[1], 'and down');
  moved.set('motion', 0);
  near(at().x[1], 0, 'at none, it stands where it stands');
  moved.set('motion', 1);
  near(at().x[0], whole[0], 'turned back, as said');
  assert.throws(() => moved.set('motion', -1), /motion.*not less than none/);
  assert.throws(() => moved.set('motion', 'far'), /motion/);
  assert.equal(bookOf(written, { rate: RATE, budget: 6000, motion: 0.5 }).motion, 0.5);
});

test('turned while it plays, the strokes are as if it had always been so: none is drawn from where a thing was carried before the turn', () => {
  // (A cold reader found this, 25 November: turned just before a tick, 2,911 of 10,604 strokes
  // differed from a fresh start. A picture did not say it had been retold, so what the strokes
  // kept of earlier ticks was of another motion.)
  const moved = bookWith(said => (holds(said).wave_near.effects = [SWAY])),
    P = moved.picture(SEA),
    played = createStrokes({ tail: 36 }),
    fresh = createStrokes({ tail: 36 }),
    tick = 400;
  moved.set('motion', 0);
  for (let t = tick - 60; t < tick; t++) played.at(P, t);
  moved.set('motion', 1);
  const a = Float32Array.from(played.at(P, tick).long),
    b = fresh.at(P, tick).long;
  let differ = 0,
    worst = 0;
  for (let i = 0; i < P.n; i++)
    if (a[i] !== b[i]) {
      differ++;
      worst = Math.max(worst, Math.abs(a[i] - b[i]));
    }
  assert.ok(differ === 0, 'strokes that differ: ' + differ + ', the worst by ' + worst);
});

// ---------------------------------------------------------------
// A CHILD.

// (the boat, loose on the sea page as the book has it; and the same boat as a child of the middle
// wave: said from the wave's middle, in shares of the wave's width, as a child is)
const inside = (thing, of) => ({
    ...thing,
    at: thing.at.map((far, k) => (far - of.at[k]) / of.size),
    size: thing.size / of.size,
    ...(thing.depth === undefined ? {} : { depth: thing.depth / of.size })
  }),
  loose = said => {
    const boat = holds(said).boat;
    delete boat.on;
    boat.on = 'wave_mid';
  },
  asChild = said => {
    const { boat, wave_mid: wave } = holds(said),
      child = inside(boat, wave);
    delete child.on;
    delete holds(said).boat;
    wave.children = { boat: child };
  };

test('a thing may hold things: a child is said from its parent\'s middle, stands on it, and is otherwise as if it were loose there', () => {
  const read = readWith(asChild),
    boat = read.scenes[SEA].holds.find(one => one.name === 'boat'),
    wave = read.scenes[SEA].holds.find(one => one.name === 'wave_mid'),
    flat = readWith(loose).scenes[SEA].holds.find(one => one.name === 'boat');
  assert.equal(boat.parent, 'wave_mid');
  assert.equal(boat.on, 'wave_mid', 'it stands on its parent: as deep, and painted after it');
  near(boat.at[0], flat.at[0], 'across');
  near(boat.at[1], flat.at[1], 'down');
  assert.equal(wave.parent, undefined);
  // (and dot for dot it is the same page)
  const A = bookWith(loose).picture(SEA),
    B = bookWith(asChild).picture(SEA);
  assert.ok(A.n === B.n);
  for (const tick of [0, 250]) {
    const a = kept(A.at(tick)),
      b = B.at(tick);
    let differ = 0;
    for (let i = 0; i < A.n; i++)
      if (
        a.id[i] !== b.id[i] ||
        Math.abs(a.x[i] - b.x[i]) > 2e-6 ||
        Math.abs(a.y[i] - b.y[i]) > 2e-6
      )
        differ++;
    assert.ok(differ === 0, 'rows that differ at tick ' + tick + ': ' + differ);
  }
});

test('a child rides its parent: what moves the parent moves the child as far, and the child\'s own motion is laid on top', () => {
  const own = { move: [0, 0.03], duration: 2, returns: true },
    WAVE = holds(structuredClone(written.book)).wave_mid.size,
    asItIs = bookWith(asChild),
    rides = bookWith(said => {
      asChild(said);
      holds(said).wave_mid.effects = [SWAY];
    }),
    both = bookWith(said => {
      asChild(said);
      holds(said).wave_mid.effects = [SWAY];
      holds(said).wave_mid.children.boat.effects = [own];
    });
  for (const tick of [130, 480, 777]) {
    // (the child's own move is a share of its parent's width)
    const parent = carriedBy(SWAY.move, 4, tick / RATE),
      child = carriedBy(own.move, 2, tick / RATE, WAVE),
      one = carried(asItIs, rides, SEA, tick),
      two = carried(asItIs, both, SEA, tick);
    for (const name of ['wave_mid', 'boat']) {
      near(one[name].x[0], parent[0], name + ' rides, across');
      near(one[name].x[1], parent[0], name + ' rides, across');
      near(one[name].y[0], parent[1], name + ' rides, down');
    }
    near(two.wave_mid.y[1], parent[1], 'the parent is not moved by its child');
    near(two.boat.x[0], parent[0] + child[0], 'the child: both, across');
    near(two.boat.y[0], parent[1] + child[1], 'the child: both, down');
    near(two.boat.y[1], parent[1] + child[1], 'the child: both, down');
    for (const name of ['wave_far', 'wave_near', 'sky'])
      near(one[name].x[1], 0, name + ' is not moved');
  }
});

test('and so down the tree: a child of a child rides both', () => {
  // (the gull, a child of the boat, which is a child of the middle wave)
  const was = holds(structuredClone(written.book)),
    under = said => {
      asChild(said);
      const sea = holds(said),
        her = inside(sea.her, was.boat);
      delete sea.her;
      sea.wave_mid.effects = [SWAY];
      sea.wave_mid.children.boat.effects = [{ move: [0, 0.03], duration: 2, returns: true }];
      sea.wave_mid.children.boat.children = { her };
    },
    asItIs = bookWith(asChild),
    deep = bookWith(under),
    read = readWith(under),
    hers = read.scenes[SEA].holds.find(one => one.name === 'her');
  assert.equal(hers.parent, 'boat');
  // (what carries her, handed on in shares of the scene's width: the boat's own move is said as
  // a share of the wave's)
  assert.deepEqual(hers.sways, [
    { by: [0.2, -0.05, 0], duration: 4 },
    { by: [0, 0.03 * was.wave_mid.size, 0], duration: 2 }
  ]);
  const loosely = readWith(() => {}).scenes[SEA].holds.find(one => one.name === 'her');
  near(hers.at[0], loosely.at[0], 'she is where she was, across');
  near(hers.at[1], loosely.at[1], 'and down');
  near(hers.size, loosely.size, 'and as large');
  assert.ok(deep.picture(SEA).n === asItIs.picture(SEA).n);
});

test('a name is held once in a scene, wherever in the tree; and a child does not say what it stands on: it stands on its parent', () => {
  assert.throws(
    () =>
      readWith(said => {
        holds(said).wave_mid.children = { boat: { ...holds(said).boat } };
      }),
    /Scene 9 holds boat twice/
  );
  assert.throws(
    () =>
      readWith(said => {
        asChild(said);
        holds(said).wave_mid.children.boat.on = 'wave_far';
      }),
    /boat, in scene 9.*child.*stands on its parent/
  );
  assert.throws(
    () => readWith(said => (holds(said).wave_mid.children = [holds(said).boat])),
    /children/
  );
});

// A CHILD IS IN ITS PARENT'S SPACE. The plan, step 7: "a place is set down by its own frame, and
// that is a place inside its parent, and so on up. One rule, in one place." So whichever way a
// thing is set down, mirrored or turned, what it holds is set down with it, about its middle:
// across, down and deep. (And so will a shape of dots in space be: the ledger, 11.63.)
// (the boat a child of the middle wave, each with a motion of its own; and the wave as "stands"
// has it stand)
const ridingAWave = stands => said => {
    const sea = holds(said),
      effects = [{ move: [0.3, 0.1], duration: 3, returns: true }],
      boat = { ...sea.boat, as: 'v135', effects };
    delete sea.boat;
    Object.assign(sea.wave_mid, stands, { effects: [SWAY] });
    sea.wave_mid.children = { boat: inside(boat, sea.wave_mid) };
  },
  // (where the middle of a thing is at a tick, in a book where nothing turns it: across, down,
  // deep. As its standing has it: before the whole scene is set so many times deeper, DEEP)
  middleOf = (picture, id, tick) => {
    const frame = heldIn(picture).find(one => one.entity === id).made.frame,
      moved = swayed(frame.sways, tick / RATE, [0, 0]);
    return [frame.x + moved[0], frame.y + moved[1], frame.z];
  },
  rowsOfThe = (picture, id) => rowsOf(picture).flatMap((one, i) => (one === id ? [i] : [])),
  DEEP = BOOK_NUMBERS.apart,
  // (a child is a little nearer us than its parent's standing sets it down: scene.js, NEARER)
  NEARER = 0.2 / DEEP,
  TICKS = [0, 130, 451];

test('a child of a thing that faces the other way is set down the other way round with it: every dot of it, about its parent\'s middle, wherever their motions have carried them', () => {
  const plain = bookWith(ridingAWave({})).picture(SEA),
    faced = bookWith(ridingAWave({ faces: 'left' })).picture(SEA),
    rows = rowsOfThe(plain, 'boat');
  assert.ok(rows.length > 50, 'the boat has dots: ' + rows.length);
  for (const tick of TICKS) {
    const [mx] = middleOf(plain, 'wave_mid', tick),
      was = kept(plain.at(tick)),
      now = faced.at(tick);
    for (const i of rows) {
      assert.equal(now.id[i], was.id[i], 'row ' + i + ' holds the same dot');
      if (was.id[i] < 0) continue;
      near(now.x[i] - mx, -(was.x[i] - mx), 'tick ' + tick + ', row ' + i + ', across');
      near(now.y[i], was.y[i], 'tick ' + tick + ', row ' + i + ', down');
    }
  }
});

test('a child of a thing that is turned in space is turned with it, about its parent\'s middle: across, down and deep', () => {
  const pitch = 0.5,
    yaw = 0.3,
    plain = bookWith(ridingAWave({})).picture(SEA),
    turn = [
      { axis: 'across', angle: pitch },
      { axis: 'upright', angle: yaw }
    ],
    turned = bookWith(ridingAWave({ turn })).picture(SEA),
    rows = rowsOfThe(plain, 'boat'),
    [cp, sp, cy, sy] = [Math.cos(pitch), Math.sin(pitch), Math.cos(yaw), Math.sin(yaw)];
  for (const tick of TICKS) {
    const [mx, my, mz] = middleOf(plain, 'wave_mid', tick),
      was = { ...kept(plain.at(tick)), z: plain.at(tick).z.slice() },
      now = turned.at(tick);
    for (const i of rows) {
      if (was.id[i] < 0) continue;
      // (first tipped back, then swung round: as a thing's own turns are, the first said first)
      const [x, y, z] = [was.x[i] - mx, was.y[i] - my, was.z[i] / DEEP - mz + NEARER],
        y1 = y * cp - z * sp,
        z1 = y * sp + z * cp;
      near(now.x[i] - mx, x * cy + z1 * sy, 'tick ' + tick + ', row ' + i + ', across');
      near(now.y[i] - my, y1, 'tick ' + tick + ', row ' + i + ', down');
      const deep = now.z[i] / DEEP - mz + NEARER;
      near(deep, -x * sy + z1 * cy, 'tick ' + tick + ', row ' + i + ', deep');
    }
  }
});

test('and so up the tree: a child of a child of a thing that faces the other way is the other way round about that thing\'s middle', () => {
  const deep = stands => said => {
      const sea = holds(said),
        boat = { ...sea.boat, as: 'v135' },
        her = { ...sea.her };
      delete sea.boat;
      delete sea.her;
      delete her.on;
      Object.assign(sea.wave_mid, stands);
      sea.wave_mid.children = {
        boat: { ...inside(boat, sea.wave_mid), children: { her: inside(her, boat) } }
      };
    },
    plain = bookWith(deep({})).picture(SEA),
    faced = bookWith(deep({ faces: 'left' })).picture(SEA),
    rows = rowsOfThe(plain, 'her'),
    [mx] = middleOf(plain, 'wave_mid', 77),
    was = kept(plain.at(77)),
    now = faced.at(77);
  assert.ok(rows.length > 20, 'she has dots: ' + rows.length);
  for (const i of rows) {
    if (was.id[i] < 0) continue;
    near(now.x[i] - mx, -(was.x[i] - mx), 'row ' + i + ', across');
    near(now.y[i], was.y[i], 'row ' + i + ', down');
  }
});

test('a child with explicit depth keeps independent world depth while omitting depth rides its parent', () => {
  const at = depth => {
      const picture = bookWith(said => {
        ridingAWave({})(said);
        Object.assign(holds(said).wave_mid.children.boat, depth === null ? {} : { depth });
      }).picture(SEA);
      const { z, deep } = heldIn(picture).find(one => one.entity === 'boat').made.frame;
      return z * deep;
    };
  // Explicit `depth` on a nested child is independent world depth (not scaled by parent size or offset by parent depth).
  near(at(0.1), onPage(0.1, 1) * BOOK_NUMBERS.apart, 'explicit world depth');
  // Omitted `depth` still rides the parent plane slightly nearer.
  const waveDepth = heldIn(bookWith(ridingAWave({})).picture(SEA)).find(one => one.entity === 'wave_mid').made.frame;
  assert.ok(at(null) < waveDepth.z * waveDepth.deep, 'omitted depth rides slightly nearer than parent');
});

// A TURN IS A MOTION OF THE THING. The plan, rule 4: "A turn about a point: a motion of the
// thing." A thing that swings whole (no part named, and no bend said) is turned as it stands:
// all of it, whatever its paint does; and what it holds with it. Craig, 27 November: "if I add
// a passenger to a boat".
const ROCK = { about: [0.1, 0.05], angle: 0.4, duration: 1 },
  // (how far it has turned at a tick; and a place turned so about another)
  // (from one side to the other in its duration: a round, there and back, is twice that)
  rockedAt = tick => ROCK.angle * Math.sin((Math.PI * (tick / RATE)) / ROCK.duration),
  turnedAbout = (x, y, [px, py], angle) => [
    px + (x - px) * Math.cos(angle) - (y - py) * Math.sin(angle),
    py + (x - px) * Math.sin(angle) + (y - py) * Math.cos(angle)
  ],
  // (the middle wave, rocking; with the boat its child, if "rides")
  rocking = (rides, swing = ROCK) => said => {
    if (rides) ridingAWave({})(said);
    if (swing) said.entities.wave_mid.forms.starry_wave_mid.swing = swing;
  },
  // (the place a thing turns about, on the page, at a tick: so far from its middle, in shares of
  // its own width)
  pivotOf = (picture, id, tick) => {
    const frame = heldIn(picture).find(one => one.entity === id).made.frame,
      [mx, my] = middleOf(picture, id, tick),
      wide = frame.size * PAGE.wide;
    return [mx + ROCK.about[0] * wide, my + ROCK.about[1] * wide];
  },
  turnsWith = (rides, id) => {
    const plain = bookWith(rocking(rides, null)).picture(SEA),
      rocked = bookWith(rocking(rides)).picture(SEA),
      rows = rowsOfThe(plain, id);
    assert.ok(rows.length > 50, 'it has dots: ' + rows.length);
    for (const tick of TICKS) {
      const pivot = pivotOf(plain, 'wave_mid', tick),
        was = kept(plain.at(tick)),
        now = rocked.at(tick);
      for (const i of rows) {
        assert.equal(now.id[i], was.id[i], 'row ' + i + ' holds the same dot');
        if (was.id[i] < 0) continue;
        const [x, y] = turnedAbout(was.x[i], was.y[i], pivot, rockedAt(tick));
        near(now.x[i], x, 'tick ' + tick + ', row ' + i + ', across');
        near(now.y[i], y, 'tick ' + tick + ', row ' + i + ', down');
      }
    }
  };

test('a thing that swings whole is turned as it stands: all of it, the paint that runs along a line as far as the paint that stays', () => {
  turnsWith(false, 'wave_mid');
});

test('and what it holds turns with it, about the place it turns about: a passenger on a boat that rocks', () => {
  turnsWith(true, 'boat');
});

// A FLOCK DOES NOT MOVE AS ONE. Craig, 27 November: "if we have like a flock of birds for
// example and they all behave the same way, then that to me doesn't seem like it's a good
// experience." An entity may say how much its things vary ("varies"): each then swings a little
// faster or slower, and from another place in its round, by its own chance. Its own: by its
// name, so the same thing is the same on every page.
const flock = varies => said => {
    if (varies !== null) said.entities.boat.varies = varies;
    for (const page of [SEA, NEXT]) {
      const sea = holds(said, page),
        boat = { ...sea.boat, as: 'v135', of: 'boat' };
      delete sea.boat;
      sea.skiff = boat;
      sea.dinghy = { ...boat, at: [boat.at[0] - 0.2, boat.at[1]] };
    }
  },
  swingOf = (read, page, name) => read.scenes[page].holds.find(one => one.name === name).swing[0];

test('two of an entity swing as one, unless the entity says they vary: then each swings by its own chance, and the same on every page', () => {
  const one = readWith(flock(null)),
    many = readWith(flock(0.5)),
    [a, b] = ['skiff', 'dinghy'].map(name => swingOf(many, SEA, name)),
    said = swingOf(one, SEA, 'skiff');
  assert.deepEqual(swingOf(one, SEA, 'dinghy'), said, 'told nothing, alike');
  assert.ok(a.pace !== b.pace && a.phase !== b.phase, 'varying, not alike');
  for (const each of [a, b]) {
    // (no more than a quarter faster or slower, at a half)
    assert.ok(Math.abs(each.pace / said.pace - 1) <= 0.25 + 1e-12, 'how much faster: ' + each.pace);
    assert.ok(each.phase >= 0 && each.phase <= 0.5, 'where in its round: ' + each.phase);
    assert.equal(each.angle, said.angle, 'as far');
  }
  assert.deepEqual(swingOf(many, NEXT, 'skiff'), a, 'the same thing, the same on the next page');
});

test('how much they vary is from none to all: a share; and a thing that says its own swing where it stands swings just so', () => {
  assert.throws(() => readWith(flock(1.5)), /boat.*varies/);
  assert.throws(() => readWith(flock(-0.1)), /boat.*varies/);
  const own = readWith(said => {
    flock(0.5)(said);
    holds(said).skiff.swing = [ROCK];
  });
  assert.equal(swingOf(own, SEA, 'skiff').pace, 1 / (2 * ROCK.duration));
  assert.equal(swingOf(own, SEA, 'skiff').phase, 0);
});

// A THING MAY SAY ITS OWN SWING WHERE IT STANDS. Craig, 27 November: "if we have like a flock
// of birds for example and they all behave the same way, then that to me doesn't seem like
// it's a good experience." "When we define movement of a boat or of a bird, we can also modify
// that per scene." The nearest said holds: the thing where it stands, then its entity's form.
test('a thing may say its own swing where a scene holds it: that holds there, over what its entity says; and "still" there holds it at rest', () => {
  // (the middle wave on the two sea pages: its entity says no swing; the first page says one for
  // it, the second says nothing)
  const says = more => said => Object.assign(holds(said).wave_mid, more),
    plain = bookWith().picture(SEA),
    rocked = bookWith(says({ swing: [ROCK] })),
    rows = rowsOfThe(plain, 'wave_mid'),
    tick = 130,
    pivot = pivotOf(plain, 'wave_mid', tick),
    was = kept(plain.at(tick)),
    now = rocked.picture(SEA).at(tick);
  for (const i of rows) {
    if (was.id[i] < 0) continue;
    const [x, y] = turnedAbout(was.x[i], was.y[i], pivot, rockedAt(tick));
    near(now.x[i], x, 'row ' + i + ', across');
    near(now.y[i], y, 'row ' + i + ', down');
  }
  // (and the page that says nothing has it as its entity says: not turned)
  const next = kept(bookWith().picture(NEXT).at(tick)),
    nextNow = rocked.picture(NEXT).at(tick);
  for (const i of rowsOfThe(bookWith().picture(NEXT), 'wave_mid'))
    assert.ok(next.x[i] === nextNow.x[i] && next.y[i] === nextNow.y[i], 'row ' + i);
  // (its entity says a swing, and the thing says "still" where it stands)
  const held = bookWith(said => {
      rocking(false)(said);
      says({ still: true })(said);
    })
      .picture(SEA)
      .at(tick);
  for (const i of rows) assert.ok(held.x[i] === was.x[i] && held.y[i] === was.y[i], 'row ' + i);
});

test('a swing said where a thing stands is said whole, as its entity would say it', () => {
  assert.throws(
    () => readWith(said => (holds(said).wave_mid.swing = [{ angle: 0.2 }])),
    /wave_mid, in scene 9/
  );
});

// IN SPACE. Craig, 28 November (the ledger, 11.63): "dots can float around in XYZ coordinates."
// A thing may go on round, about its own upright ("spin"): a turn in space that does not come
// back. And a motion may say a third number: how far deep. Both are the thing's, so all of it
// goes, and all it holds: a moon about a world that spins.
const SPIN = { duration: 5, phase: 0.1 },
  spunAt = tick => 2 * Math.PI * (tick / RATE / SPIN.duration + SPIN.phase),
  // (the middle wave, spinning; with the boat its child, if "rides")
  spinning = rides => said => {
    if (rides) ridingAWave({})(said);
    said.entities.wave_mid.forms.starry_wave_mid.spin = SPIN;
  },
  spinsWith = (rides, id) => {
    const plain = bookWith(rides ? ridingAWave({}) : () => {}).picture(SEA),
      spun = bookWith(spinning(rides)).picture(SEA),
      rows = rowsOfThe(plain, id);
    assert.ok(rows.length > 50, 'it has dots: ' + rows.length);
    for (const tick of TICKS) {
      const [mx, , mz] = middleOf(plain, 'wave_mid', tick),
        was = { ...kept(plain.at(tick)), z: plain.at(tick).z.slice() },
        now = spun.at(tick),
        [c, s] = [Math.cos(spunAt(tick)), Math.sin(spunAt(tick))];
      for (const i of rows) {
        assert.equal(now.id[i], was.id[i], 'row ' + i + ' holds the same dot');
        if (was.id[i] < 0) continue;
        const [x, z] = [was.x[i] - mx, was.z[i] / DEEP - mz + (rides ? NEARER : 0)];
        near(now.x[i] - mx, x * c + z * s, 'tick ' + tick + ', row ' + i + ', across');
        near(now.y[i], was.y[i], 'tick ' + tick + ', row ' + i + ', down');
        const deep = now.z[i] / DEEP - mz + (rides ? NEARER : 0);
        near(deep, -x * s + z * c, 'tick ' + tick + ', row ' + i + ', deep');
      }
    }
  };

test('a thing that spins goes on round about its own upright: every dot of it, across and deep, and none of it up or down', () => {
  spinsWith(false, 'wave_mid');
});

test('and what it holds goes round with it, about its middle: a moon about a world that spins', () => {
  spinsWith(true, 'boat');
});

test('a motion may say a third number, how far deep: the whole thing goes so far back and comes again; and a move of four numbers is refused', () => {
  const deep = { move: [0.1, 0, 0.25], duration: 4, returns: true },
    asItIs = bookWith().picture(SEA),
    moved = bookWith(said => (holds(said).wave_near.effects = [deep])),
    rows = rowsOfThe(asItIs, 'wave_near'),
    tick = 333,
    // (how far deep is a depth, and the book sets its depths apart: book.js)
    [across, , back] = carriedBy(deep.move, deep.duration, tick / RATE),
    APART = BOOK_NUMBERS.apart,
    was = { ...kept(asItIs.at(tick)), z: asItIs.at(tick).z.slice() },
    now = moved.picture(SEA).at(tick);
  for (const i of rows) {
    if (was.id[i] < 0) continue;
    near(now.x[i] - was.x[i], across, 'row ' + i + ', across');
    near(now.z[i] - was.z[i], back * APART, 'row ' + i + ', deep');
  }
  assert.throws(
    () => readWith(said => (holds(said).wave_near.effects = [{ ...SWAY, move: [0, 0, 0, 0] }])),
    /move/
  );
});

// ---------------------------------------------------------------
// WHAT THE BOOK SAYS.

// A THING THAT CHANGES WHAT IT RIDES, ACROSS A PAGE TURN. Craig, 27 November: "I may have a boat
// ride a river on one scene, and then it's not part of the river, but it's just riding the river
// in one scene. And then another scene, it's floating in the clouds, or in another scene, it's
// floating on a wave." Who rides whom is each scene's own; the boat is the one boat.
test('a thing that rides one thing on a page and another on the next is the same thing across the turn: it travels as one, as if it were loose on both', () => {
  // (the boat in one look on both sea pages: riding the middle wave on the first, the near wave
  // on the second; and the same two pages with the boat loose, standing on the same waves)
  const on = { [SEA]: 'wave_mid', [NEXT]: 'wave_near' },
    looseOn = said => {
      for (const page of [SEA, NEXT])
        Object.assign(holds(said, page).boat, { as: 'v135', on: on[page] });
    },
    riding = said => {
      for (const page of [SEA, NEXT]) {
        const sea = holds(said, page),
          boat = { ...sea.boat, as: 'v135' };
        delete sea.boat;
        sea[on[page]].children = { boat: inside(boat, sea[on[page]]) };
      }
    },
    rides = bookWith(riding),
    A = turnOf(bookWith(looseOn)),
    B = turnOf(rides);
  assert.ok(A.n === B.n, 'as many rows');
  // (which rows of the turn are the boat's: those that are its rows on the page left)
  const whose = rowsOf(rides.picture(SEA));
  let boats = 0,
    kept = 0;
  for (let i = 0; i < B.n; i++) {
    assert.equal(B.kindOf(i), A.kindOf(i), 'row ' + i + ' is the same kind of dot');
    if (B.fromRow[i] < 0 || whose[B.fromRow[i]] !== 'boat') continue;
    boats++;
    if (B.kindOf(i) === 'same' || B.kindOf(i) === 'turned') kept++;
  }
  assert.ok(boats > 50, 'the boat has dots: ' + boats);
  assert.equal(kept, boats, 'every dot of the boat is its own dot on the next page: none goes');
  for (const tick of [0, 60, 120, 200, 240, 300]) {
    const a = { x: A.at(tick).x.slice(), y: A.at(tick).y.slice(), id: A.at(tick).id.slice() },
      b = B.at(tick);
    let differ = 0;
    const far = (p, q, i) => Math.abs(p[i] - q[i]) > 2e-6;
    for (let i = 0; i < B.n; i++)
      if (a.id[i] !== b.id[i] || far(a.x, b.x, i) || far(a.y, b.y, i)) differ++;
    assert.ok(differ === 0, 'rows that differ at tick ' + tick + ': ' + differ);
  }
});

// COMPONENTS AND INSTANCES. Craig, 27 November: "what if we define entities, we'll say as
// components ... give them the same name per scene so that we know that they can move from one
// scene to the next ... If we define different IDs between scenes, then it's a different entity
// entirely." What a scene holds is said by an id; "of" says which entity it is one of. Saying no
// "of", its id is its entity's name: as every book has said till now.
// (the boat of the two sea pages, held under an id of the test's choosing on each)
const NEXT = SEA + 1,
  boatCalled = ids => said => {
    for (const page of [SEA, NEXT]) {
      const sea = holds(said, page),
        boat = { ...sea.boat, as: 'v135', of: 'boat' };
      delete sea.boat;
      sea[ids[page]] = boat;
    }
  },
  turnOf = book => change(book.picture(SEA), book.picture(NEXT), { ticks: 240, chance: 3 }, 0),
  // (of the dots a thing has on the page left, how many are its own dots on the page come to)
  keptOf = (book, id) => {
    const turn = turnOf(book),
      whose = rowsOf(book.picture(SEA));
    let dots = 0,
      kept = 0;
    for (let i = 0; i < turn.n; i++) {
      if (turn.fromRow[i] < 0 || whose[turn.fromRow[i]] !== id) continue;
      dots++;
      if (turn.kindOf(i) === 'same' || turn.kindOf(i) === 'turned') kept++;
    }
    return { dots, kept };
  };

test('a thing held under the same id on two pages is the same thing: every dot of it is carried across the turn', () => {
  const { dots, kept } = keptOf(bookWith(boatCalled({ [SEA]: 'skiff', [NEXT]: 'skiff' })), 'skiff');
  assert.ok(dots > 50, 'the boat has dots: ' + dots);
  assert.equal(kept, dots, 'none goes');
});

test('held under another id on the next page, it is another thing: none of its dots is carried across, though it is the same entity', () => {
  const book = bookWith(boatCalled({ [SEA]: 'skiff', [NEXT]: 'dinghy' })),
    { dots, kept } = keptOf(book, 'skiff');
  assert.ok(dots > 50, 'the boat has dots: ' + dots);
  assert.equal(kept, 0, 'every dot of it goes');
});

test('a page may hold an entity twice, under two ids: each has all its dots, and the two are not dot for dot alike', () => {
  const book = bookWith(said => {
      const sea = holds(said),
        boat = { ...sea.boat, as: 'v135', of: 'boat' };
      delete sea.boat;
      sea.skiff = boat;
      sea.dinghy = { ...boat, at: [boat.at[0] - 0.2, boat.at[1]] };
    }),
    picture = book.picture(SEA),
    whose = rowsOf(picture),
    dots = picture.at(0),
    of = id => whose.flatMap((one, i) => (one === id ? [i] : []));
  const skiff = of('skiff'),
    dinghy = of('dinghy');
  assert.ok(skiff.length > 50, 'the first has dots: ' + skiff.length);
  assert.equal(dinghy.length, skiff.length, 'as many dots each');
  // (set side by side, the same entity's dots: were they made by one chance, every dot of one
  // would be just the move away from a dot of the other, row for row)
  let alike = 0;
  for (let k = 0; k < skiff.length; k++) {
    const dx = dots.x[skiff[k]] - dots.x[dinghy[k]] - onPage(0.2),
      dy = dots.y[skiff[k]] - dots.y[dinghy[k]];
    if (Math.abs(dx) < 1e-3 && Math.abs(dy) < 1e-3) alike++;
  }
  assert.ok(alike < skiff.length / 2, 'rows that are alike: ' + alike + ' of ' + skiff.length);
});

test('an id that is no entity must say what it is one of; and what it says must be an entity of the book', () => {
  const renamed = of => said => {
    const sea = holds(said),
      boat = { ...sea.boat };
    delete sea.boat;
    sea.skiff = of ? { ...boat, of } : boat;
  };
  assert.throws(() => readWith(renamed()), /skiff.*of/);
  assert.throws(() => readWith(renamed('raft')), /raft/);
  const read = readWith(renamed('boat')),
    skiff = read.scenes[SEA].holds.find(one => one.name === 'skiff');
  assert.equal(skiff.of, 'boat');
});

// SAID WHERE IT STANDS. Craig, 27 November: "what if I just wanted to define a boat within a
// scene without necessarily defining a component?" A thing may say what it is ("is": all an
// entity says) where a scene holds it, and the book need have no such entity.
test('a thing may say what it is where it stands, with no entity of the book: it is shown as if the book had said that entity', () => {
  const inPlace = said => {
      const sea = holds(said),
        boat = { ...sea.boat };
      delete sea.boat;
      // (the book's own boat, said over again here; "skiff" is no entity of the book)
      sea.skiff = { ...boat, is: structuredClone(said.entities.boat) };
      // (the boat is on the next page too: not what is tried here)
      delete holds(said, NEXT).boat;
    },
    byName = said => {
      const sea = holds(said);
      sea.skiff = { ...sea.boat, of: 'boat' };
      delete sea.boat;
      delete holds(said, NEXT).boat;
    },
    a = bookWith(byName).picture(SEA).at(0),
    b = bookWith(inPlace).picture(SEA).at(0);
  assert.equal(b.x.length, a.x.length, 'as many rows');
  let differ = 0;
  for (let i = 0; i < a.x.length; i++) if (a.x[i] !== b.x[i] || a.y[i] !== b.y[i]) differ++;
  assert.equal(differ, 0, 'rows that differ');
});

test('what a thing says it is, is read as an entity is: said wrongly, it is refused with where; and it does not say what it is one of as well', () => {
  const skiff = more => said => {
    const sea = holds(said),
      boat = { ...sea.boat };
    delete sea.boat;
    sea.skiff = { ...boat, ...more(said) };
  };
  assert.throws(() => readWith(skiff(() => ({ is: { forms: {} } }))), /skiff, in scene 9.*form/);
  assert.throws(
    () => readWith(skiff(said => ({ is: said.entities.boat, of: 'boat' }))),
    /skiff, in scene 9.*"is".*"of"/
  );
});

test('the book has its three waves go to and fro on the two sea pages: together, the near one farthest; and nothing else of the book moves so', () => {
  // Craig, 25 November: "you can take a whole shape ... and just change the speed of it so it
  // has the effect of near and far." Each wave has its own motion, of one duration, so that they
  // turn together; the nearer goes farther, and so faster.
  const read = readBook(written.book, written.paintingNamed),
    // (how far each goes, as a share of the scene's width)
    FAR = { wave_far: 0.0625, wave_mid: 0.125, wave_near: 0.208333 };
  read.scenes.forEach((scene, n) => {
    for (const held of scene.holds) {
      const sea = (n === 8 || n === 9) && held.name in FAR;
      assert.deepEqual(
        held.sways,
        sea ? [{ by: [FAR[held.name], 0, 0], duration: 6 }] : [],
        held.name + ', on page ' + (n + 1)
      );
      // (and the book holds one thing inside another: the maple's three crowns, in its trunk.
      // Craig, 27 November: "if I add a river to a scene, that I'm certainly adding layers to
      // that.")
      assert.equal(
        held.parent,
        /^maple_(left|top|right)$/.test(held.name) ? 'maple_trunk' : undefined,
        held.name + ', on page ' + (n + 1)
      );
    }
  });
});

