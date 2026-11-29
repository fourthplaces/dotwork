// HOW A THING STANDS IN SPACE: ONE STANDING (src/standing.js).
//   node --test packages/particle-engine/test/standing.test.mjs
//
// Craig: "if I want to change the XYZ coordinates or the rotation of an object and just keep that
// object in rotation, like a 3D rotation." "3D must not be bolted on." And of one idea, not two:
// "Right, that's exactly right."
//
// Every thing has one standing: where its middle is, how big it is (and how stretched along its
// own three ways), and which way it is turned, about any line. What goes on of itself (a spin, a
// swing, a sway) is laid on top. What holds a thing hands it its own standing. It all comes to
// one table and one place at a moment, and every dot is set down by that.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { paletteOf } from '../src/palette.js';
import { sceneOf } from '../src/scene.js';
import { createHeld } from '../src/held.js';
import { readBook } from '../src/said.js';
import { PAGE } from '../src/page.js';
import { standsAt, frameOf, setOf, turnAbout, wayOf, movedAt } from '../src/standing.js';
import { readEntities, leaning } from './shared.mjs';

const WIDE = 2,
  QUARTER = Math.PI / 2,
  // (a dot is nudged in depth a little, each by its own measure: no more than this)
  NUDGED = 0.0151;
const near = (a, b, what, by = 1e-9) =>
  assert.ok(Math.abs(a - b) <= by, what + ': ' + a + ', and it should be ' + b);
// A PAINTING MADE BY HAND: 100 across and 50 down, with a dot at each place given. In a scene 2
// wide, a thing of it at its full size is 2 across and 1 down: a dot painted at [100, 25] is 1
// to the right of its middle.
const paintingOf = dots => ({
  ...{ picture: 'by hand', width: 100, height: 50, painted: 0.5, palette: ['#ff0000'] },
  x: Float32Array.from(dots, dot => dot[0]),
  y: Float32Array.from(dots, dot => dot[1]),
  c: new Uint8Array(dots.length)
});
const RIGHT = [100, 25],
  BELOW = [50, 50];
// Where the dots of some things are at a moment, as they are held: each [across, down, deep].
const topOf = (read, apart = 1) => {
  const palette = paletteOf(read.paintings, 4);
  return createHeld(palette.universe, sceneOf(read.scenes[0], palette, apart), { budget: 400 });
};
const pointsOf = (entities, moment = 0, apart = 1) => {
  const top = topOf(readEntities(entities, { wide: WIDE / PAGE.wide }), apart),
    n = top.at(moment);
  return Array.from({ length: n }, (_, p) => [top.points.X[p], top.points.Y[p], top.points.Z[p]]);
};
// One dot of one thing, as it stands.
const dotOf = (dot, words, moment) =>
  pointsOf([{ name: 'a', painting: paintingOf([dot]), dots: 1, ...words }], moment)[0];
const sameDot = (one, other, what, by = NUDGED) =>
  one.forEach((far, k) => near(far, other[k], what + ', ' + ['across', 'down', 'deep'][k], by));

test('a thing is turned about any line through its middle: its own across, upright or depth, by name; or any line, as three numbers', () => {
  sameDot(dotOf(RIGHT, { turn: { axis: 'depth', angle: QUARTER } }), [0, 1, 0], 'in its own plane');
  sameDot(dotOf(RIGHT, { turn: { axis: 'upright', angle: QUARTER } }), [0, 0, -1], 'like a door');
  sameDot(dotOf(RIGHT, { turn: { axis: 'across', angle: QUARTER } }), [1, 0, 0], 'on that line');
  sameDot(dotOf(BELOW, { turn: { axis: 'across', angle: QUARTER } }), [0, 0, 0.5], 'leaned');
  // (a third of a round about the line that is as much across as down as deep: what was
  // across is down, what was down is deep)
  const third = { axis: [1, 1, 1], angle: (2 * Math.PI) / 3 };
  sameDot(dotOf(RIGHT, { turn: third }), [0, 1, 0], 'about any line');
  sameDot(dotOf(BELOW, { turn: third }), [0, 0, 0.5], 'about any line');
  sameDot(dotOf(RIGHT, { turn: { axis: [0, 0, 5], angle: QUARTER } }), [0, 1, 0], 'however long');
});

test('several turns are done in the order they are said, the first first; and where it stands and how big it is are laid on after', () => {
  const door = { axis: 'upright', angle: QUARTER },
    lean = { axis: 'across', angle: QUARTER };
  sameDot(dotOf(RIGHT, { turn: [door, lean] }), [0, 1, 0], 'swung round, then leaned');
  sameDot(dotOf(RIGHT, { turn: [lean, door] }), [0, 0, -1], 'leaned, then swung round');
  const placed = { turn: door, size: 0.5, at: [0.25, -0.1], depth: 0.3 };
  sameDot(dotOf(RIGHT, placed), [0.5, -0.2, 0.6 - 0.5], 'half as big, and elsewhere');
});

test('a stretch is along its own three ways, before it is turned; ground is a painting leaned back and stretched, and covers the page as it did upright', () => {
  sameDot(dotOf(RIGHT, { stretch: [0.5, 1, 1] }), [0.5, 0, 0], 'half as wide');
  sameDot(dotOf(BELOW, { stretch: [1, 3, 1] }), [0, 1.5, 0], 'three times as tall');
  const stretched = { stretch: [1, 2, 1], turn: { axis: 'depth', angle: QUARTER } };
  sameDot(dotOf(BELOW, stretched), [-1, 0, 0], 'stretched, then turned');
  // (ground: its top 0.5 of the scene's width off, its bottom as much toward us. The thing is
  // half as tall as the scene is wide.)
  const ground = leaning(0.5, -0.5, 0.5);
  sameDot(dotOf([50, 0], ground), [0, -0.5, 1], 'its top is where it was, and far', 0.04);
  sameDot(dotOf(BELOW, ground), [0, 0.5, -1], 'its bottom is where it was, and near', 0.04);
  sameDot(dotOf(RIGHT, ground), [1, 0, 0], 'its side is as it was', 0.04);
});

test('facing left it is its own mirror, as it stands: turned and all', () => {
  sameDot(dotOf(RIGHT, { faces: 'left' }), [-1, 0, 0], 'the other way round');
  const turned = { faces: 'left', turn: { axis: 'depth', angle: QUARTER } };
  sameDot(dotOf(RIGHT, turned), [0, 1, 0], 'turned, and then its mirror');
  sameDot(dotOf(BELOW, turned), [0.5, 0, 0], 'turned, and then its mirror');
});

test('a spin goes on round any line through its middle, laid on top of how it stands: its own upright if it says none', () => {
  const spin = { duration: 4 };
  sameDot(dotOf(RIGHT, { spin }, 1), [0, 0, -1], 'a quarter round its upright');
  sameDot(dotOf(RIGHT, { spin: { ...spin, axis: 'depth' } }, 1), [0, 1, 0], 'in its plane');
  sameDot(dotOf(BELOW, { spin: { ...spin, axis: 'across' } }, 1), [0, 0, 0.5], 'head over heels');
  sameDot(dotOf(RIGHT, { spin: { ...spin, axis: 'across' } }, 1), [1, 0, 0], 'the line is still');
  // (and the thing stands as it stands, with the spin inside that: a top on a tilted table)
  const leaned = { spin, turn: { axis: 'depth', angle: QUARTER } };
  sameDot(dotOf(RIGHT, leaned, 1), [0, 0, -1], 'spun about its own upright, then turned');
  sameDot(dotOf(RIGHT, leaned, 2), [0, -1, 0], 'half round');
  // (any moment, in any order: and a long time loses nothing)
  const late = dotOf(RIGHT, { spin }, 4 * 250000 + 1);
  sameDot(late, [0, 0, -1], 'a quarter round, a million seconds in', NUDGED);
  sameDot(dotOf(RIGHT, { spin }, 1), [0, 0, -1], 'and asked again');
});

test('the whole of a thing may swing about any line through a place: a door on its hinge', () => {
  // (the hinge is down its left edge; it swings a quarter round each way, in 2 seconds)
  const swing = { about: [-0.5, 0], axis: 'upright', angle: QUARTER, duration: 2 };
  sameDot(dotOf([0, 25], { swing }, 1), [-1, 0, 0], 'its hinge stays where it is');
  sameDot(dotOf(RIGHT, { swing }, 0), [1, 0, 0], 'shut');
  sameDot(dotOf(RIGHT, { swing }, 1), [-1, 0, -2], 'open: its far edge is its width off');
  sameDot(dotOf(RIGHT, { swing }, 3), [-1, 0, 2], 'and open the other way');
  // (a swing that says no line is in the plane of its painting, as it always was)
  const rocks = { about: [-0.5, 0], angle: QUARTER, duration: 2 };
  sameDot(dotOf(RIGHT, { swing: rocks }, 1), [-1, 2, 0], 'rocking');
});

test('what holds a thing hands it its whole standing: a child of ground that leans back is laid on that ground, wherever on it it stands', () => {
  const painting = paintingOf([[50, 25]]),
    held = ground =>
      readBook(
        {
          entities: Object.fromEntries(
            ['ground', 'stone'].map(name => [name, { dots: 1, forms: { one: { painting: 'p' } } }])
          ),
          scenes: [
            {
              wide: WIDE / PAGE.wide,
              holds: { ground: { ...ground, children: { stone: { at: [0, 0.2], size: 0.1 } } } }
            }
          ]
        },
        () => painting
      ),
    middles = ground => {
      const top = topOf(held(ground)),
        n = top.at(0);
      assert.equal(n, 2);
      return [0, 1].map(p => [top.points.X[p], top.points.Y[p], top.points.Z[p]]);
    },
    [, flat] = middles({}),
    [, laid] = middles(leaning(0.5, -0.5, 0.5));
  // (0.2 of the scene's width down from the ground's middle: 0.4 of the page, of its 0.5 to
  // the bottom. So it is 0.8 of the way from the ground's middle depth to its near edge.)
  near(laid[0], flat[0], 'across, as it was', NUDGED);
  near(laid[1], flat[1], 'down, as it was', NUDGED);
  near(laid[2] - flat[2], -0.8, 'and as deep as the ground is there', 0.05);
});

test('it comes to one table and one place at a moment: the same as each step done in turn', () => {
  const way = wayOf([0.3, -1, 0.4], 'A test'),
    said = {
      ...{ at: [0.4, -0.2, 0.7], size: 0.6, deep: 1.6 },
      set: setOf({ turns: [{ axis: way, angle: 0.9 }], stretch: [1, 1.7, 0.8], mirrored: true }),
      motions: [
        { axis: [0, 0, 1], through: [0.2, 0.1, 0], angle: 0.5, pace: 0.25, phase: 0.1 },
        { axis: [0, 1, 0], through: [0, 0, 0], pace: 0.2, phase: 0.3, round: true }
      ],
      sways: [{ by: [0.3, 0, 0.2], duration: 3 }]
    },
    frame = frameOf(said),
    moment = 1.7,
    { by, about } = standsAt(frame, moment, 1, { by: [], about: [0, 0, 0] }),
    inside = [0.31, -0.12, 0.05],
    times = (m, [x, y, z]) => [0, 3, 6].map(r => m[r] * x + m[r + 1] * y + m[r + 2] * z);
  // (by hand: the swing about its place, the spin, the stretch, the turn, the mirror; how big
  // and where, as far as its sway has carried it; and the whole so many times deeper)
  const swung = 0.5 * Math.sin(2 * Math.PI * (0.25 * moment + 0.1)),
    [a, b] = [inside[0] - 0.2, inside[1] - 0.1],
    [cs, sn] = [Math.cos(swung), Math.sin(swung)],
    one = [0.2 + a * cs - b * sn, 0.1 + a * sn + b * cs, 0.05],
    two = times(turnAbout([0, 1, 0], 2 * Math.PI * (0.2 * moment + 0.3)), one),
    three = [two[0], two[1] * 1.7, two[2] * 0.8],
    four = times(turnAbout(way, 0.9), three),
    five = [-four[0], four[1], four[2]],
    carried = -Math.cos((Math.PI * moment) / 3) / 2,
    six = [
      0.4 + 0.3 * carried + 0.6 * five[0],
      -0.2 + 0.6 * five[1],
      (0.7 + 0.2 * carried + 0.6 * five[2]) * 1.6
    ],
    stands = times(by, inside).map((far, k) => far + about[k]);
  sameDot(stands, six, 'one table and one place', 1e-12);
  // (and what goes on of itself, alone: a table and a move)
  const moved = movedAt(said.motions, moment, { move: [0, 0, 0] });
  sameDot(times(moved.by, inside).map((far, k) => far + moved.move[k]), two, 'what goes on', 1e-12);
});

test('what is not said whole is refused, with where it was said', () => {
  const painting = paintingOf([RIGHT]),
    refused = (words, how) =>
      assert.throws(() => pointsOf([{ name: 'a', painting, ...words }]), how);
  refused({ turn: { axis: 'sideways', angle: 1 } }, /turn of a, in scene 1, must say the line/);
  refused({ turn: { axis: [0, 0, 0], angle: 1 } }, /must say the line it turns about/);
  refused({ turn: { axis: 'across' } }, /turn of a, in scene 1, must say its angle/);
  refused({ turn: { axis: 'across', angle: 1, speed: 2 } }, /has nothing called speed/);
  refused({ stretch: [1, 2] }, /must say its stretch as three numbers/);
  refused({ spin: { duration: 2, axis: 'round' } }, /spin of .* must say the line/);
  const bends = { about: [0, 0], angle: 1, duration: 1, axis: 'upright', lag: 0.2 };
  refused({ swing: bends }, /says its axis is a swing of the whole thing/);
  refused({ lies: { far: 1, near: 0 } }, /has nothing called lies/);
  refused({ tilted: { pitch: 1 } }, /has nothing called tilted/);
});
