// SHAPES OF DOTS IN SPACE.
//   node --test packages/particle-engine/test/space.test.mjs
//
// Craig, 28 November (docs/particle-ledger.md, 11.63): "being able to define, we'll say, a 3D
// sphere feels important as well." "No solid paint. Only dots." "I want to make sure it's not
// bolted on."
// So a shape in space is one more answer to the question every form already answers: where a
// place on its painting is inside the thing, across, down and deep. A painting may be flat, as
// it was painted; or it may be wrapped round a ball. All else is as it was: what turns the
// thing turns the ball, and its paint runs and swings over it as over a sheet.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { paletteOf } from '../src/palette.js';
import { sceneOf } from '../src/scene.js';
import { shapeAt } from '../src/shape-at.js';
import { readEntities } from './shared.mjs';
import { PAGE } from '../src/page.js';

const WIDE = 2,
  // (a painting 100 by 50, with a dot at each place given)
  paintingOf = dots => ({
    picture: 'by hand',
    width: 100,
    height: 50,
    painted: 0.5,
    palette: ['#ff0000'],
    x: Float32Array.from(dots, dot => dot[0]),
    y: Float32Array.from(dots, dot => dot[1]),
    c: new Uint8Array(dots.length)
  }),
  heldOf = entities => {
    const read = readEntities(entities, { wide: WIDE / PAGE.wide });
    return sceneOf(read.scenes[0], paletteOf(read.paintings, 4));
  },
  even = () => 0.5,
  // (where each dot of a thing's one shape is inside it, by which dot of its painting it is)
  placesOf = (scene, many) => {
    const [shape] = scene.shapes,
      out = [];
    for (let nth = 0; nth < many; nth++) {
      const spot = shape.spot(even, nth);
      out[spot[1]] = shapeAt(shape.made)(spot, 0, [0, 0, 0]);
    }
    return out;
  },
  near = (got, want, what) =>
    assert.ok(Math.abs(got - want) < 1e-9, what + ': ' + got + ', and it should be ' + want),
  // (half the width of a thing that fills its scene, inside it: how far a ball's dots are out)
  OUT = WIDE / 2;

test('a painting wrapped round a ball: every dot of it is half the thing\'s width from its middle', () => {
  const dots = [];
  for (let x = 0; x <= 100; x += 12.5) for (let y = 0; y <= 50; y += 6.25) dots.push([x, y]);
  const moon = { name: 'moon', painting: paintingOf(dots), body: { shape: 'ball' } },
    places = placesOf(heldOf([moon]), dots.length);
  assert.equal(places.length, dots.length);
  for (const [x, y, z] of places) near(Math.hypot(x, y, z), OUT, 'how far out');
});

test('the middle of the painting is the nearest of it; its two sides meet at the back; its top is the top of the ball', () => {
  const painting = paintingOf([
      [50, 25],
      [0, 25],
      [100, 25],
      [50, 0],
      [75, 25]
    ]),
    [middle, left, right, top, quarter] = placesOf(
      heldOf([{ name: 'moon', painting, body: { shape: 'ball' } }]),
      5
    ),
    is = (place, want, what) => want.forEach((v, k) => near(place[k], v, what + ', ' + 'xyz'[k]));
  is(middle, [0, 0, -OUT], 'the middle');
  is(left, [0, 0, OUT], 'the left side');
  is(right, [0, 0, OUT], 'the right side');
  is(top, [0, -OUT, 0], 'the top');
  is(quarter, [OUT, 0, 0], 'a quarter of the way round');
});

test('a body of a shape the engine has not is refused, and so is a number its shape does not say; and a form that says none is flat, as it was painted', () => {
  const painting = paintingOf([[50, 25]]);
  const bodied = body => () => heldOf([{ name: 'moon', painting, body }]);
  assert.throws(bodied({ shape: 'cube' }), /moon.*body of the shape cube.*only: flat, hill/);
  assert.throws(bodied({ shape: 'hill' }), /a hill, must say its rise/);
  assert.throws(bodied({ shape: 'ball', rise: 1 }), /a ball, says no rise/);
  const [flat] = placesOf(heldOf([{ name: 'moon', painting }]), 1);
  near(flat[0], 0, 'across');
  near(flat[1], 0, 'down');
  assert.ok(Math.abs(flat[2]) < 0.02, 'and hardly deep at all: ' + flat[2]);
});
