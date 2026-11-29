// WHAT AN ENTITY PAINTS, and a scene as its entities stand (src/painted.js, src/scene.js): each
// word an entity, a form of it, or its place in a scene may say (src/said.js), held on small
// paintings made by hand.
//   node --test packages/particle-engine/test/painted.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { paletteOf } from '../src/palette.js';
import { sceneOf } from '../src/scene.js';
import { createHeld } from '../src/held.js';
import { shapeAt, colourOf, againBy } from '../src/shape-at.js';
import { readEntities, leaning } from './shared.mjs';
import { PAGE } from '../src/page.js';
import { movedAt, TURNS_NOTHING } from '../src/standing.js';

// ONE MEASURE OF PLACE: what is said of where a thing is, is in shares of the width of what holds
// it, from its middle. The scenes here are 2 wide in the page's measure: so a thing said to be at
// [0.15, -0.1] has its middle at 0.3, -0.2 of the page; and a spot of a painting said at
// [-0.45, 0] is at -0.9 across an entity at its full size.
const TAU = Math.PI * 2,
  WIDE = 2;
const near = (a, b, by, what) => assert.ok(Math.abs(a - b) <= by, what + ': ' + a + ' and ' + b);
// A PAINTING MADE BY HAND: 100 across and 50 down, with a dot at each place given, [across, down].
// So in a scene 2 wide, an entity of it at its full size is 2 across and 1 down: a dot painted at
// [0, 0] is at -1, -0.5 from its middle, and one at [100, 50] is at 1, 0.5.
const paintingOf = (dots, more = {}) => ({
  picture: 'by hand',
  width: 100,
  height: 50,
  painted: 0.5,
  palette: ['#ff0000', '#0000ff'],
  x: Float32Array.from(dots, dot => dot[0]),
  y: Float32Array.from(dots, dot => dot[1]),
  c: new Uint8Array(dots.length),
  ...more
});
const corners = [
    [0, 0],
    [100, 50],
    [50, 25],
    [25, 40]
  ],
  // (where those are, from the middle of an entity at its full size)
  cornersAt = [
    [-1, -0.5],
    [1, 0.5],
    [0, 0],
    [-0.5, 0.3]
  ];
// What a scene of some entities holds.
const heldOf = (entities, more = {}, apart = 1) => {
  const read = readEntities(entities, { wide: WIDE / PAGE.wide, ...more });
  return sceneOf(read.scenes[0], paletteOf(read.paintings, 4), apart);
};
// A chance that nudges nothing: a place is then exactly where its dot was painted, but for the
// small nudge in depth each dot has (no more than this, of an entity at its own size).
const even = () => 0.5,
  NUDGED = 0.0151;
// The first places of a shape at a moment: each [across, down, deep], with its spot.
const placesOf = (shape, many, moment = 0) =>
  Array.from({ length: many }, (_, nth) => {
    const spot = shape.spot(even, nth);
    return Object.assign(shapeAt(shape.made)(spot, moment, [0, 0, 0]), { spot });
  });
// (in an order that does not depend on which dot a place was given)
const sorted = places => [...places].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
const samePlaces = (one, other, by, what) => {
  const a = sorted(one),
    b = sorted(other);
  assert.equal(a.length, b.length, what);
  a.forEach((place, k) => {
    near(place[0], b[k][0], by, what + ', across');
    near(place[1], b[k][1], by, what + ', down');
  });
};

test('an upright entity holds its paint where it was painted, in the measure of the scene; and that is the same inside it at any size, wherever it is put', () => {
  const plain = heldOf([{ name: 'a', painting: paintingOf(corners) }]),
    moved = heldOf([
      { name: 'a', painting: paintingOf(corners), size: 0.5, at: [0.15, -0.1], depth: 0.35 }
    ]);
  assert.deepEqual(
    plain.shapes.map(shape => shape.id),
    ['a']
  );
  samePlaces(placesOf(plain.shapes[0], 4), cornersAt, 1e-9, 'as painted');
  samePlaces(placesOf(moved.shapes[0], 4), cornersAt, 1e-9, 'smaller, and elsewhere');
  for (const place of placesOf(plain.shapes[0], 4)) near(place[2], 0, NUDGED, 'how deep');
});

test("its entity's frame says where its middle is, how deep and how big; and at what share of its own size it is shown", () => {
  const { entities } = heldOf([
    { name: 'a', painting: paintingOf(corners), size: 0.5, at: [0.15, -0.1], depth: 0.35 },
    { name: 'bird', painting: paintingOf(corners), size: 0.5, paint: { size: 2 } }
  ]);
  const flat = { set: TURNS_NOTHING, deep: 1, nearer: 0 },
    plain = { ...flat, sways: [], motions: [], heldBy: null, room: 1 },
    unsaid = { brushSaid: { form: null, above: null } };
  assert.deepEqual(entities.a, { at: [0.3, -0.2, 0.7], size: 0.5, scale: 1, ...plain, ...unsaid });
  assert.deepEqual(entities.bird, { at: [0, 0, 0], size: 0.5, scale: 0.25, ...plain, ...unsaid });
});

test('a shape is written into what it is given, and what it says is all that a shape is written to say', () => {
  const [shape] = heldOf([{ name: 'a', painting: paintingOf(corners) }]).shapes,
    into = [9, 9, 9];
  assert.equal(shapeAt(shape.made)(shape.spot(even, 0), 0, into), into);
  assert.ok(into.every(Number.isFinite) && into[0] !== 9);
  assert.deepEqual(
    Object.keys(shape).sort(),
    ['density', 'entity', 'form', 'id', 'made', 'space', 'spot', 'whole']
  );
  assert.equal(shape.density, 2, 'when it does not say');
  assert.equal(colourOf(shape.made, shape.spot(even, 0)), 'colour_1');
});

test('it says how much space its paint takes: the paint, not the canvas; and its shapes share that out by their dots', () => {
  const dots = [...corners, [10, 25], [30, 25], [50, 26], [70, 25]],
    plain = heldOf([{ name: 'a', painting: paintingOf(dots) }]),
    arrow = { path: [[-0.45, 0], [0.45, 0]], speed: 0.1, reach: 0.03 },
    parted = heldOf([{ name: 'a', painting: paintingOf(dots), arrows: [arrow] }]);
  // (half the canvas is painted; the canvas is 2 by 1; and paint is taken to be 0.2 thick)
  near(plain.shapes[0].space, 0.5 * 2 * 1 * 0.2, 1e-12, 'the whole entity');
  assert.deepEqual(
    parted.shapes.map(shape => shape.id),
    ['a', 'a~1']
  );
  // (five of the eight dots are on the line: the four said for it, and the middle one of the first)
  near(parted.shapes[0].space, 0.2 * (3 / 8), 1e-12, 'what the arrow does not reach');
  near(parted.shapes[1].space, 0.2 * (5 / 8), 1e-12, 'what runs along it');
});

test('ground is a painting leaned back and stretched by its frame: far at its top and near at its bottom, and flat inside; a hill is nearer in its middle than at its sides', () => {
  const top = [50, 0],
    bottom = [50, 50],
    side = [0, 25],
    middle = [50, 25],
    one = (entity, dot) => [{ name: 'a', painting: paintingOf([dot]), dots: 1, ...entity }],
    // (inside its entity; and as it is held, on the page)
    deepOf = (entity, dot) => placesOf(heldOf(one(entity, dot)).shapes[0], 1)[0][2],
    heldDeep = (entity, dot) => pointsOf(one(entity, dot))[0][2],
    lying = leaning(0.5, -0.5, 0.5);
  near(heldDeep(lying, top), 1, NUDGED, 'the top');
  near(heldDeep(lying, bottom), -1, NUDGED, 'the bottom');
  near(heldDeep(lying, middle), 0, NUDGED, 'half way down');
  for (const dot of [top, bottom, middle]) near(deepOf(lying, dot), 0, NUDGED, 'inside, flat');
  // (a rise of 0.2 of its width, which is 2)
  const hill = { body: { shape: 'hill', rise: 0.2 } };
  near(deepOf(hill, middle), -0.4, NUDGED, 'the middle of a hill');
  near(deepOf(hill, side), 0, NUDGED, 'its side');
});

test('a thing that stands on another has the depth the other has under its foot, and a little nearer; and "apart" sets every depth that much further', () => {
  const river = { name: 'river', painting: paintingOf(corners), ...leaning(0.5, -0.5, 0.5) },
    boat = { name: 'boat', on: 'river', painting: paintingOf(corners), size: 0.2, at: [0, 0.125] },
    // (how deep a thing is at the last: as its frame says, in a scene so many times deeper)
    deepOf = (all, name, apart) => {
      const { at, deep } = heldOf(all, {}, apart).entities[name];
      return at[2] * deep;
    };
  // (the boat is 0.2 high; its foot is 0.8 of the way down it: at 0.31, which is 0.81 of the way
  // down the river, where the river is at -0.62)
  near(deepOf([river, boat], 'boat', 1), -0.62 - 0.2, 1e-9, 'on the river');
  near(deepOf([river, boat], 'boat', 2), -1.24 - 0.2, 1e-9, 'twice as far apart');
  const hill = { name: 'hill', painting: paintingOf([[50, 0]]), depth: 0.25 };
  assert.equal(deepOf([hill], 'hill', 3), 1.5);
  // (and a thing that leans back is as much deeper as all else: its frame says how deep the
  // scene is, and its turn is as it was said)
  assert.equal(heldOf([river], {}, 3).entities.river.deep, 3);
});

test('the shapes of a scene come the farthest first; an entity that leans back counts as where its middle is', () => {
  const entities = [
    { name: 'near', painting: paintingOf(corners), depth: -0.25 },
    { name: 'far', painting: paintingOf(corners), depth: 0.75 },
    { name: 'lying', painting: paintingOf(corners), ...leaning(0.5, 0, 0.5) }
  ];
  assert.deepEqual(
    heldOf(entities).shapes.map(shape => shape.id),
    ['far', 'lying', 'near']
  );
});

test('an entity with forms is shown as the one it says, or the first; a form it has not is refused; told to face the other way it is the same inside, and its frame says it is its own mirror', () => {
  const forms = {
      perched: { painting: paintingOf(corners) },
      flying: { painting: paintingOf([[10, 10]]) }
    },
    shapeOf = more => heldOf([{ name: 'bird', forms, ...more }]).shapes[0];
  assert.equal(shapeOf({}).form, 'perched');
  samePlaces(placesOf(shapeOf({}), 4), cornersAt, 1e-9, 'the first form');
  assert.equal(shapeOf({ as: 'flying' }).form, 'flying');
  samePlaces(placesOf(shapeOf({ as: 'flying' }), 1), [[-0.8, -0.3]], 1e-9, 'the one it says');
  assert.throws(() => shapeOf({ as: 'diving' }), /no form called diving/);
  assert.throws(() => shapeOf({ paint: { as: 'diving' } }), /no form called diving/);
  samePlaces(placesOf(shapeOf({ faces: 'right' }), 4), cornersAt, 1e-9, 'facing as painted');
  // (facing the other way it is the same inside; its frame says it is set down as its mirror)
  samePlaces(placesOf(shapeOf({ faces: 'left' }), 4), cornersAt, 1e-9, 'facing the other way');
  const framed = faces => heldOf([{ name: 'bird', forms, faces }]).entities.bird.set[0];
  assert.deepEqual([framed('left'), framed('right'), framed(undefined)], [-1, 1, 1]);
});

test('paint of its own is whole, the same amount at any size, and the same inside at any size; and in every form it has the paint of the form it says', () => {
  const own = size =>
      heldOf([{ name: 'a', painting: paintingOf(corners), size, paint: { size: 1 } }]),
    full = own(1).shapes[0],
    small = own(0.25).shapes[0];
  assert.equal(full.whole, true);
  assert.equal(heldOf([{ name: 'a', painting: paintingOf(corners) }]).shapes[0].whole, false);
  near(small.space, full.space, 1e-12, 'counted at its own size');
  placesOf(full, 4).forEach((place, k) =>
    near(place[2], placesOf(small, 4)[k][2], 1e-9, 'how deep a dot is nudged, inside')
  );
  const forms = {
      perched: { painting: paintingOf(corners, { painted: 0.5 }) },
      flying: { painting: paintingOf(corners, { painted: 0.1 }) }
    },
    spaceAs = as =>
      heldOf([{ name: 'bird', forms, as, paint: { size: 1, as: 'perched' } }]).shapes[0].space;
  near(spaceAs('flying'), spaceAs('perched'), 1e-12, 'counted as the form it says');
});

test('"only": the entity is one part of its painting; a part its painting has not is refused', () => {
  const parts = { parts: ['trunk', 'leaves'], p: Uint8Array.of(0, 0, 1, 1) },
    painting = paintingOf(corners, parts),
    [shape] = heldOf([{ name: 'tree', painting, only: 'leaves' }]).shapes;
  samePlaces(placesOf(shape, 2), cornersAt.slice(2), 1e-9, 'its leaves alone');
  near(shape.space, 0.2 * (2 / 4), 1e-12, 'two of its four dots');
  assert.throws(() => heldOf([{ name: 'tree', painting, only: 'roots' }]), /no part roots/);
});

test('what swings turns about its place, to and fro: as far from it at every moment; later the farther out, if it lags; held still it does not move', () => {
  const painting = paintingOf([[100, 25]]),
    swing = { about: [0, 0], angle: 0.5, duration: 0.5 },
    sceneWith = more => heldOf([{ name: 'a', painting, swing, ...more }]),
    shapeOf = more => sceneWith(more).shapes[0],
    // (A SWING OF THE WHOLE THING IS ITS FRAME'S: the thing is turned as it stands, and inside
    // nothing moves. Where a place inside it is then: standing.js, "movedAt")
    whole = sceneWith({}),
    at = (shape, moment) => {
      const [x, y] = placesOf(shape, 1, moment)[0],
        { by, move } = movedAt(whole.entities.a.motions, moment, { move: [0, 0, 0] });
      return [x * by[0] + y * by[1] + move[0], x * by[3] + y * by[4] + move[1]];
    },
    swings = whole.shapes[0];
  assert.ok(!swings.moves, 'inside, nothing moves');
  near(at(swings, 0)[0], 1, 1e-9, 'at rest it is where it was painted');
  near(at(swings, 0.25)[0], Math.cos(0.5), 1e-9, 'a quarter of the way through: across');
  near(at(swings, 0.25)[1], Math.sin(0.5), 1e-9, 'and down');
  near(at(swings, 0.75)[1], -Math.sin(0.5), 1e-9, 'three quarters: the other way');
  for (const moment of [0.1, 0.4, 2.3]) {
    const place = at(swings, moment);
    near(Math.hypot(place[0], place[1]), 1, 1e-9, 'how far from where it turns about');
  }
  // (a quarter of a turn late for each unit it is from where it turns about)
  const lags = heldOf([{ name: 'a', painting, swing: { ...swing, lag: 0.25 } }]).shapes[0];
  assert.equal(lags.moves, true, 'a swing that bends is worked out dot by dot, inside');
  near(placesOf(lags, 1, 0)[0][1], -Math.sin(0.5), 1e-9, 'lagging');
  const still = shapeOf({ still: true });
  assert.ok(!still.moves, 'held still, it need not be asked at every moment');
  const held = sceneWith({ still: true }).entities.a;
  assert.deepEqual(held.motions, [], 'and its frame turns nothing');
  assert.deepEqual([...placesOf(still, 1, 0.25)[0]].slice(0, 2), [1, 0]);
});

test('a part swings alone, each part about its own place; a part the painting has not is refused', () => {
  const painting = paintingOf(
      [
        [100, 25],
        [0, 25]
      ],
      { parts: ['body', 'wing'], p: Uint8Array.of(0, 1) }
    ),
    swing = { about: [0, 0], angle: 0.5, duration: 0.5, part: 'wing' },
    [shape] = heldOf([{ name: 'bird', painting, swing: [swing] }]).shapes;
  samePlaces(
    placesOf(shape, 2, 0.25),
    [
      [1, 0],
      [-Math.cos(0.5), -Math.sin(0.5)]
    ],
    1e-9,
    'the body stays, the wing turns'
  );
  assert.throws(
    () => heldOf([{ name: 'bird', painting, swing: { ...swing, part: 'tail' } }]),
    /no part tail/
  );
});

test('"stroke": a still dot slides along the way the brush went, a little, to and fro; a dot where the paint is flat stays', () => {
  // (the brush went straight across under the first dot; under the second the paint is flat)
  const painting = paintingOf(
      [
        [30, 25],
        [70, 25]
      ],
      { a: Uint8Array.of(0, 255) }
    ),
    [shape] = heldOf([{ name: 'a', painting, stroke: 1 }]).shapes,
    slid = [],
    flat = [];
  assert.equal(shape.moves, true);
  for (let moment = 0; moment < 12; moment += 0.25) {
    const [a, b] = sorted(placesOf(shape, 2, moment));
    near(a[1], 0, 1e-9, 'it slides across only');
    slid.push(a[0] + 0.4);
    flat.push(b[0] - 0.4);
  }
  // (0.022 of the scene's width, at the most)
  assert.ok(Math.max(...slid) > 0.03 && Math.min(...slid) < -0.03, 'it hardly slides');
  assert.ok(Math.max(...slid.map(Math.abs)) <= 0.022 * WIDE + 1e-9, 'it slides too far');
  assert.ok(flat.every(by => Math.abs(by) < 1e-9), 'flat paint slid');
  assert.ok(!heldOf([{ name: 'a', painting }]).shapes[0].moves, 'with no stroke it is still');
});

test('"runs": each dot runs a short arrow of its own, through where it was painted, and begins anywhere along it', () => {
  const [shape] = heldOf([
      { name: 'a', painting: paintingOf([[50, 25]]), runs: { by: [0, -0.2], speed: 0.25 } }
    ]).shapes,
    spot = shape.spot(() => 0.3, 0),
    at = u => shapeAt(shape.made)([u, spot[1], 0, 0, spot[4]], 0, [0, 0, 0])[1];
  assert.deepEqual(shape.arrow, { speed: 0.5 });
  assert.equal(spot[0], 0.3);
  near(at(spot[0]), 0, 1e-9, 'as far along as it began, it is where it was painted');
  // (the run is 0.4 of the page long, upward: three tenths of it is behind the place, the rest
  // before it)
  near(at(0), 0.12, 1e-9, 'it sets out from behind its place');
  near(at(1), -0.28, 1e-9, 'and goes so far');
});

test('a run that goes "round": the whole thing goes together, each dot beginning where it was painted, and what leaves one end of its stretch comes in at the other as another dot', () => {
  // (two dots, half the thing's width apart. The stretch is 1.3 of its width, 2.6 of the page's
  // measure, about its middle: from -1.3 to 1.3. So fast: 0.1 of that measure a second.)
  const painting = paintingOf([
    [25, 25],
    [50, 25]
  ]);
  for (const way of [1, -1]) {
    const runs = { by: [1.3 * way, 0], speed: 0.05, round: true },
      read = readEntities([{ name: 'a', painting, runs, dots: 2 }], { wide: WIDE / PAGE.wide }),
      palette = paletteOf(read.paintings, 4),
      scene = sceneOf(read.scenes[0], palette),
      [shape] = scene.shapes;
    // (it is its dots' own run)
    assert.deepEqual(shape.arrow, { speed: 0.1 });
    assert.equal('slide' in scene.entities.a, false, 'its frame says nothing of it');
    const top = createHeld(palette.universe, scene, { budget: 400 }),
      at = moment => {
        assert.equal(top.at(moment), 2);
        const { X, BEEN, LEFT } = top.points,
          { PLACE, ROUND } = top.keys,
          dots = [];
        // (each by its place, whichever row has it)
        for (const r of [0, 1])
          dots[PLACE[r]] = { x: X[r], round: ROUND[r], been: BEEN[r], left: LEFT[r] };
        return dots;
      },
      [first] = at(0),
      left = at(0).findIndex(dot => Math.abs(dot.x + 0.5) < 0.02);
    assert.ok(left >= 0, 'one begins where it was painted, at -0.5');
    const one = moment => at(moment)[left],
      other = moment => at(moment)[1 - left];
    near(other(0).x, 0, 0.02, 'and so does the other, in the middle');
    assert.equal(first.round, 0);
    near(one(5).x, -0.5 + 0.5 * way, 0.02, 'five seconds on, half a unit along');
    near(other(5).x, 0.5 * way, 0.02, 'and the other with it: the thing keeps its shape');
    // (the left dot comes to the end of the stretch: after 18 seconds going right, 8 going left)
    const there = way > 0 ? 18 : 8;
    near(one(there - 1).x, 1.2 * way, 0.02, 'just before the end of the stretch');
    assert.equal(one(there - 1).round, 0);
    near(one(there - 1).left, 1, 0.02, 'it says how long it has left');
    near(one(there + 1).x, -1.2 * way, 0.02, 'it comes in at the other end');
    assert.equal(one(there + 1).round, 1, 'as another dot');
    near(one(there + 1).been, 1, 0.02, 'which says how long it has been');
    near(one(26).x, -0.5, 0.02, 'once round, it is where it was painted');
  }
  // (facing left, it is its own mirror, and its run with it: all of a thing's inside is turned)
  const mirror = { runs: { by: [1.3, 0], speed: 0.05, round: true }, faces: 'left' },
    read = readEntities([{ name: 'a', painting, dots: 2, ...mirror }], { wide: WIDE / PAGE.wide }),
    palette = paletteOf(read.paintings, 4),
    top = createHeld(palette.universe, sceneOf(read.scenes[0], palette), { budget: 400 }),
    across = moment => (top.at(moment), Math.max(...top.points.X.subarray(0, 2)));
  near(across(0), 0.5, 0.02, 'its mirror: painted on the left, it is on the right');
  near(across(2), 0.3, 0.02, 'and it goes the other way');
});

test('a run that goes round must say how far; and "slide" is no word of the book any more', () => {
  const painting = paintingOf([[25, 25]]),
    reads = form => () => readEntities([{ name: 'a', painting, ...form }]);
  assert.throws(reads({ runs: { by: [0, 0], speed: 0.05, round: true } }), /must say how far/);
  assert.throws(reads({ slide: 0.05 }), /nothing called slide/);
});

// A STREAM, painted: many dots within a little of a level line across the middle of the painting,
// and two dots far from it. (Many, since how wide a stream is, is read from its paint.)
const streamDots = [];
for (let k = 0; k < 600; k++)
  streamDots.push([5 + ((k * 37) % 90) + (k % 7) / 7, 25 + (((k * 53) % 61) / 60 - 0.5) * 6]);
const streamPainting = paintingOf([...streamDots, [50, 2], [50, 48]]),
  drawn = { path: [[-0.45, 0], [0.45, 0]], speed: 0.1, reach: 0.05 },
  streamOf = (arrow, more = {}) =>
    heldOf([{ name: 'a', painting: streamPainting, arrows: [{ ...drawn, ...arrow }], ...more }])
      .shapes;

test('paint within reach of a drawn line runs along it, each dot keeping its place across the stream; what the line does not reach stays', () => {
  const [stays, runs] = streamOf({});
  assert.equal(runs.id, 'a~1');
  assert.deepEqual(Object.keys(runs.arrow), ['speed']);
  assert.equal(runs.arrow.speed, 0.2);
  samePlaces(
    placesOf(stays, 2),
    [
      [0, -0.46],
      [0, 0.46]
    ],
    1e-9,
    'the two far dots'
  );
  for (const place of placesOf(runs, 200)) {
    // (the line runs from -0.9 to 0.9: a place so far along it is that far across)
    near(place[0], -0.9 + 1.8 * place.spot[0], 0.01, 'it begins where it was painted, across');
    const on = [0.2, place.spot[1]],
      further = [0.8, place.spot[1]],
      early = shapeAt(runs.made)(on, 0, [0, 0, 0]),
      late = shapeAt(runs.made)(further, 0, [0, 0, 0]);
    near(late[0] - early[0], 0.6 * 1.8, 1e-6, 'how far it has run');
    near(late[1], early[1], 0.02, 'its place across the stream');
    assert.ok(Math.abs(place[1]) <= 0.07, 'it is ' + place[1] + ' from a line it was painted by');
  }
  const sides = placesOf(runs, 200).map(place => Math.sign(place[1]));
  assert.ok(sides.includes(1) && sides.includes(-1), 'all the stream is to one side of its line');
});

test('how far an arrow reaches is its own: the same painting and line with a longer reach takes more of the paint', () => {
  const count = reach => placesOf(streamOf({ reach })[0], 1) && streamOf({ reach })[0].space;
  near(count(0.05), 0.2 * (2 / 602), 1e-12, 'what a reach of 0.05 leaves');
  assert.equal(streamOf({ reach: 0.6 }).length, 1, 'a reach of 0.6 leaves nothing');
  near(count(0.05), 0.2 * (2 / 602), 1e-12, 'and asked again, the shorter reach is as it was');
});

test('an arrow of less than no speed runs the other way; "run": a place holds one dot after another, each set about where a dot was painted', () => {
  const back = streamOf({ speed: -0.1 })[1];
  assert.equal(back.arrow.speed, 0.2);
  for (const place of placesOf(back, 50))
    near(place[0], 0.9 - 1.8 * place.spot[0], 0.01, 'the line is taken from its other end');
  const again = streamOf({ run: 0.3 })[1],
    spot = [0.99, 0],
    places = placesOf(again, 600);
  assert.equal(again.arrow.run, 0.3);
  againBy(again.made, again.arrow.run, spot, () => 0.5);
  const taken = places.find(place => place.spot[1] === spot[1]);
  assert.ok(taken, 'the next is not one of its dots');
  // (it starts half a run before where that dot was painted)
  near(spot[0], Math.max(0, taken.spot[0] - 0.15), 1e-9, 'where the next begins');
  assert.ok(!streamOf({ run: 0.3, strung: 0.1 })[1].arrow.again, 'strung out, it holds together');
});

test('"returns": the flow goes one way and comes back, all together, with nothing let go; as fast at its fastest as the arrow says', () => {
  const [, shape] = streamOf({ duration: 2, returns: true }),
    across = moment => placesOf(shape, 1, moment)[0][0];
  assert.ok(!shape.arrow && shape.moves === true);
  near(across(4), across(0), 1e-9, 'once in so many seconds');
  near(across(2), across(0), 1e-9, 'half way, it is back where it began');
  near(across(1) - across(0), (0.2 * 4) / TAU, 1e-6, 'how far it goes one way');
  near(across(3) - across(0), -(0.2 * 4) / TAU, 1e-6, 'and the other');
  near((across(0.001) - across(0)) / 0.001, 0.2, 1e-3, 'its speed as it passes its place');
});

test('"vary": the stream is given out in five speeds, a quarter faster or slower at the most, and each dot drifts; "strung": each sets out a little behind its place', () => {
  const varied = streamOf({ vary: 1 }).slice(1),
    plain = streamOf({})[1];
  assert.deepEqual(
    varied.map(shape => shape.id),
    ['a~1.1', 'a~1.2', 'a~1.3', 'a~1.4', 'a~1.5']
  );
  varied.forEach((shape, g) => near(shape.arrow.speed, 0.2 * (0.75 + 0.125 * g), 1e-12, 'speed'));
  near(
    varied.reduce((sum, shape) => sum + shape.space, 0),
    plain.space,
    1e-12,
    'the same paint in all'
  );
  const strung = streamOf({ strung: 0.1, vary: 1 }).slice(1);
  assert.deepEqual(
    strung.map(shape => shape.id),
    ['a~1'],
    'a thing strung out keeps one speed'
  );
  const set = placesOf(strung[0], 300).map(place => place.spot),
    painted = new Map(placesOf(plain, 600).map(place => [place.spot[1], place.spot[0]]));
  let behind = 0;
  for (const spot of set) {
    const by = (painted.get(spot[1]) - spot[0] + 1) % 1;
    assert.ok(by >= 0 && by < 0.1 + 1e-9, 'it sets out ' + by + ' behind');
    behind = Math.max(behind, by);
  }
  assert.ok(behind > 0.05, 'none sets out far behind');
});

// (the points of one scene of some entities, as the top layer holds them: across, down and deep
// on the page)
const pointsOf = (entities, more) => {
  const read = readEntities(entities, { wide: WIDE / PAGE.wide, ...more }),
    palette = paletteOf(read.paintings, 4),
    top = createHeld(palette.universe, sceneOf(read.scenes[0], palette), { budget: 400 }),
    n = top.at(0);
  return Array.from({ length: n }, (_, p) => [top.points.X[p], top.points.Y[p], top.points.Z[p]]);
};
test('an entity turned in space is turned in its frame, and drawn flat: tipped a quarter turn it is edge on; it is not drawn in or out by where it stands; and a disc is thick in its middle', () => {
  const ring = Array.from({ length: 60 }, (_, k) => [50 + 40 * Math.cos(k), 25 + 20 * Math.sin(k)]),
    disc = { name: 'disc', painting: paintingOf(ring), dots: 60 },
    // (inside, it is flat, whichever way it is turned)
    flat = heldOf([{ ...disc, turn: { axis: 'across', angle: Math.PI / 2 } }]).shapes[0];
  for (const place of placesOf(flat, 60))
    assert.ok(Math.abs(place[2]) <= NUDGED, 'inside it is ' + place[2] + ' deep');
  // (as it is held: tipped a quarter turn, it is edge on, and as deep as it was high)
  const edgeOn = pointsOf([{ ...disc, turn: { axis: 'across', angle: Math.PI / 2 } }]);
  for (const point of edgeOn) assert.ok(Math.abs(point[1]) < 0.02, 'edge on: ' + point[1]);
  assert.ok(Math.max(...edgeOn.map(point => Math.abs(point[2]))) > 0.3);
  // (THERE IS NO CAMERA: a dot one unit from the middle of an entity that stands one unit to the
  // right, turned a quarter turn away from us, is one unit farther off, and is just where the
  // entity stands across: not drawn in toward the middle of the scene)
  const away = pointsOf([
    {
      ...{ name: 'a', painting: paintingOf([[100, 25]]), dots: 1 },
      ...{ at: [0.5, 0], turn: { axis: 'upright', angle: -Math.PI / 2 } }
    }
  ]);
  near(away[0][0], 1, NUDGED, 'across, where it stands');
  near(Math.abs(away[0][2]), 1, NUDGED, 'one unit off in depth');
  const heart = Array.from({ length: 60 }, (_, k) => [50 + (k % 5) - 2, 25 + ((k * 3) % 5) - 2]),
    thick = heldOf([
      {
        name: 'galaxy',
        painting: paintingOf([...heart, ...ring]),
        turn: { axis: 'across', angle: 0 },
        body: { shape: 'disc', size: 0.1, thick: 0.3 }
      }
    ]).shapes[0],
    places = placesOf(thick, 120),
    out = place => Math.hypot(place[0], place[1]) > 0.3,
    deepest = far =>
      Math.max(...places.filter(place => out(place) === far).map(place => Math.abs(place[2])));
  assert.ok(deepest(false) > 0.2, 'its heart is only ' + deepest(false) + ' thick');
  assert.ok(deepest(true) < 0.03, 'its rim is ' + deepest(true) + ' thick');
});

test('each dot in turn: a shape gives every dot once before any twice, and the same place is always the same dot', () => {
  const [shape] = heldOf([{ name: 'a', painting: paintingOf(corners) }]).shapes,
    which = nth => shape.spot(even, nth)[1];
  assert.deepEqual([0, 1, 2, 3].map(which).sort(), [0, 1, 2, 3]);
  assert.equal(which(4), which(0));
  assert.equal(which(2), which(2));
});

test('a word a scene, an entity, a form, an arrow or a swing has not is refused by name: a slip is not a setting that does nothing', () => {
  const painting = paintingOf(corners),
    arrow = { path: [[-0.45, 0], [0.45, 0]], speed: 0.1 },
    swing = { about: [0, 0], angle: 0.5, duration: 0.5 };
  assert.throws(
    () => heldOf([{ name: 'a', painting, dept: 1 }]),
    /a, in scene 1 has nothing called dept/
  );
  assert.throws(
    () => heldOf([{ name: 'a', painting }], { hazy: 1 }),
    /Scene 1 has nothing called hazy/
  );
  assert.throws(
    () => heldOf([{ name: 'a', forms: { one: { painting, densty: 1 } } }]),
    /form one of the entity a has nothing called densty/
  );
  assert.throws(
    () => heldOf([{ name: 'a', painting, arrows: [{ ...arrow, sped: 1 }] }]),
    /arrow of the form painted of the entity a has nothing called sped/
  );
  assert.throws(
    () => heldOf([{ name: 'a', painting, swing: { ...swing, pase: 1 } }]),
    /swing of the form painted of the entity a has nothing called pase/
  );
  for (const [word, said] of [
    ['turn', { axis: 'across', angl: 1 }],
    ['body', { shape: 'disc', size: 1, thik: 1 }],
    ['runs', { by: [0, 1], sped: 1 }],
    ['paint', { sise: 1 }]
  ])
    assert.throws(
      () => heldOf([{ name: 'a', painting, [word]: said }]),
      /has nothing called/,
      word
    );
  assert.throws(() => heldOf([{ name: 'a' }]), /must name its painting/);
});

test('making a scene changes nothing of what it was given: a scene that cannot be written on is held as well, and twice over is the same', () => {
  const fixed = thing => {
      if (thing && typeof thing === 'object' && !ArrayBuffer.isView(thing)) {
        Object.freeze(thing);
        Object.values(thing).forEach(fixed);
      }
      return thing;
    },
    entities = fixed([
      {
        name: 'a',
        painting: streamPainting,
        arrows: [{ ...drawn, run: 0.3 }],
        swing: { about: [0, 0], angle: 0.1, duration: 0.5 }
      },
      { name: 'b', forms: { one: { painting: paintingOf(corners) } }, faces: 'left', on: 'a' }
    ]),
    was = JSON.stringify(entities),
    one = heldOf(entities),
    again = heldOf(entities);
  assert.equal(JSON.stringify(entities), was);
  one.shapes.forEach((shape, k) =>
    samePlaces(placesOf(shape, 20, 1.3), placesOf(again.shapes[k], 20, 1.3), 0, shape.id)
  );
});

test('an entity that is "under" another holds its paint where it would without it, and is still', () => {
  const hill = { name: 'hill', painting: paintingOf(corners), depth: 0.2 },
    river = { name: 'river', painting: paintingOf(corners), ...leaning(0.5, -0.5, 0.5) },
    alone = heldOf([hill]).shapes[0],
    under = heldOf([{ ...hill, under: 'river' }, river]).shapes.find(shape => shape.id === 'hill');
  assert.ok(!under.moves);
  placesOf(alone, 4).forEach((place, k) =>
    assert.deepEqual([...placesOf(under, 4)[k]], [...place])
  );
});

// WHICH IS PAINTED OVER WHICH. What is painted later covers what was painted before. Entities are
// painted the farthest first, each by where its middle is. Two words say otherwise, and are kept
// whatever the depths are. Craig: "Hills part for river." "The river is hiding the boat
// completely." (Contracts B5, B6.)
const paintedIn = (said, more) => [
  ...new Set(heldOf(said, more).shapes.map(shape => shape.entity))
];
test('an entity that makes way for another ("under") is painted before it, though its own middle is nearer; and it is not moved by that', () => {
  const hill = { name: 'hill', painting: paintingOf(corners), depth: -0.25 },
    river = { name: 'river', painting: paintingOf(corners), ...leaning(0.5, -0.1, 0.5) },
    far = { name: 'sky', painting: paintingOf(corners), depth: 1 };
  assert.deepEqual(paintedIn([hill, river, far]), ['sky', 'river', 'hill'], 'by depth alone');
  assert.deepEqual(paintedIn([{ ...hill, under: 'river' }, river, far]), ['sky', 'hill', 'river']);
  assert.throws(() => heldOf([{ ...hill, under: 'lake' }, river]), /makes way for lake, which/);
});
test('an entity that stands on another ("on") is painted after it, wherever on it it stands', () => {
  // (far up a river that leans back, a boat is farther off than the river's middle)
  const river = { name: 'river', painting: paintingOf(corners), ...leaning(1, -1, 0.5) },
    boat = { name: 'boat', painting: paintingOf(corners), size: 0.1, at: [0, -0.2] };
  assert.deepEqual(paintedIn([boat, river]), ['boat', 'river'], 'by depth alone');
  assert.deepEqual(paintedIn([{ ...boat, on: 'river' }, river]), ['river', 'boat']);
  // (and what stands on what makes way is after both)
  const hill = { name: 'hill', painting: paintingOf(corners), depth: -0.5, under: 'river' };
  assert.deepEqual(paintedIn([{ ...boat, on: 'river' }, river, hill]), ['hill', 'river', 'boat']);
  // (two that each make way for the other cannot be painted)
  assert.throws(
    () => heldOf([{ ...river, under: 'hill' }, hill]),
    /cannot be painted in any order/
  );
});

// ITS OWN DOT COUNT. Craig: "Each item should get its own dot count ... If a tree needs 10k dots,
// we give it 10k dots."
test('an entity that says its own dot count ("dots") has that many on a full page, in every form of it, shared among its shapes to the dot; and the same share of them on a smaller page', () => {
  const arrows = [{ path: [[-0.45, 0], [0.45, 0]], speed: 0.1, reach: 0.2 }],
    many = Array.from({ length: 40 }, (_, k) => [(k % 10) * 10 + 5, k < 20 ? 25 : 45]),
    tree = {
      name: 'tree',
      dots: 1000,
      forms: {
        summer: { painting: paintingOf(many), arrows },
        winter: { painting: paintingOf(corners) }
      }
    },
    pointsOf = (as, full = 1) => {
      const scene = heldOf([{ ...tree, as }]),
        top = createHeld(
          { colour_1: { rgb: [0, 0, 0] }, colour_2: { rgb: [0, 0, 0] } },
          scene,
          { budget: 5000, full }
        );
      assert.ok(scene.shapes.every(shape => shape.whole), 'it is never thinned');
      return top.who().map(held => held.points);
    },
    sum = points => points.reduce((a, b) => a + b, 0);
  assert.ok(pointsOf('summer').length > 1, 'what runs and what stays are two shapes');
  assert.equal(sum(pointsOf('summer')), 1000);
  assert.equal(sum(pointsOf('winter')), 1000, 'the same in another form of it');
  assert.ok(Math.abs(sum(pointsOf('summer', 0.25)) - 250) <= 1, 'a quarter of a page');
  assert.throws(() => heldOf([{ ...tree, dots: -5 }]), /dots/);
  assert.throws(() => heldOf([{ ...tree, dots: 2.5 }]), /dots/);
});

