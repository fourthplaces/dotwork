// ONE MEASURE OF PLACE (docs/particle-consistency.md, rule 7; src/said.js, the top). Wherever a
// book says where, how far or how fast, it is a share of the width of whatever holds the thing,
// from its middle: a thing in a scene, a child in its parent, a spot in a painting.
//   node --test packages/particle-engine/test/measure.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readBook } from '../src/said.js';
import { sceneOf } from '../src/scene.js';
import { paletteOf } from '../src/palette.js';
import { shapeAt } from '../src/shape-at.js';
import { PAGE } from '../src/page.js';

// A painting made by hand, twice as wide as high: one dot at its left edge, half way down.
const painting = {
  picture: 'by hand',
  width: 100,
  height: 50,
  painted: 0.5,
  palette: ['#ff0000'],
  x: Float32Array.of(0),
  y: Float32Array.of(25),
  c: new Uint8Array(1)
};
const near = (a, b, what) => assert.ok(Math.abs(a - b) < 1e-9, what + ': ' + a + ' and ' + b);
// What a scene holds, read from a book of things of that painting. "holds": the scene's.
const held = (holds, { wide, form = {} } = {}) => {
  const names = [],
    all = things => {
      for (const [name, one] of Object.entries(things)) {
        names.push(name);
        if (one.children) all(one.children);
      }
    };
  all(holds);
  const read = readBook(
    {
      entities: Object.fromEntries(
        names.map(name => [name, { forms: { one: { painting: 'p', ...form } } }])
      ),
      scenes: [{ holds, ...(wide === undefined ? {} : { wide }) }]
    },
    () => painting
  );
  return { read: read.scenes[0], scene: sceneOf(read.scenes[0], paletteOf(read.paintings, 4)) };
};

test('a thing in a scene: where it is, how deep and how far it moves are shares of the scene\'s width, from its middle', () => {
  const said = {
      a: { at: [0.25, -0.1], depth: 0.5, effects: [{ move: [0.1, 0], duration: 2, returns: true }] }
    },
    { scene } = held(said),
    a = scene.entities.a;
  // (a scene that says nothing is as wide as the page)
  near(a.at[0], 0.25 * PAGE.wide, 'across');
  near(a.at[1], -0.1 * PAGE.wide, 'down: a share of the width too, not of the height');
  near(a.at[2], 0.5 * PAGE.wide, 'deep');
  near(a.sways[0].by[0], 0.1 * PAGE.wide, 'how far it is carried');
});

test('a scene half as wide holds the same things half as far apart: nothing is said in the page\'s own measure', () => {
  const said = {
      a: { at: [0.25, -0.1], size: 0.5, depth: 0.5, turn: { axis: 'across', angle: -0.7 } },
      b: { at: [-0.4, 0.2], effects: [{ move: [0.1, 0.05], duration: 2, returns: true }] }
    },
    whole = held(said).scene.entities,
    half = held(said, { wide: 0.5 }).scene.entities;
  for (const name of ['a', 'b']) {
    whole[name].at.forEach((far, k) => near(half[name].at[k], far / 2, name + ', where it is'));
    assert.equal(half[name].size, whole[name].size, 'how large it is stays a share');
  }
  assert.deepEqual(half.a.set, whole.a.set, 'which way it is turned is no measure of place');
  near(half.b.sways[0].by[1], whole.b.sways[0].by[1] / 2, 'how far it is carried');
});

test('a child in its parent: where it is, how large and how far it moves are shares of its parent\'s width, from its parent\'s middle', () => {
  const effects = [{ move: [1, 0], duration: 2, returns: true }],
    child = { at: [0.5, 0], size: 0.25, effects },
    { read } = held({ parent: { at: [0.1, 0.2], size: 0.4, children: { child } } }),
    [parent, one] = read.holds;
  assert.equal(one.parent, 'parent');
  // (at its parent's right edge: half the parent's width from the parent's middle)
  near(one.at[0], 0.1 + 0.5 * 0.4, 'across, as a share of the scene');
  near(one.at[1], 0.2, 'down');
  near(one.size, 0.25 * 0.4, 'a quarter as wide as its parent');
  near(one.sways[0].by[0], 0.4, 'its move: once its parent\'s width');
  // (and so the same child in a parent twice as large is twice as far out and twice as large)
  const twice = held({ parent: { at: [0.1, 0.2], size: 0.8, children: { child } } }).read.holds[1];
  near(twice.at[0] - 0.1, 2 * (one.at[0] - 0.1), 'twice as far from its parent\'s middle');
  near(twice.size, 2 * one.size, 'twice as large');
  assert.equal(parent.size, 0.4);
});

test('a spot in a painting: a line, what a thing swings about and how far a dot runs are shares of the painting\'s width, from its middle', () => {
  // (the dot is at the painting's left edge, half way down: -0.5 across and 0 down. It swings
  // about the painting's middle; so a quarter turn puts it straight above, half a width up)
  const swing = { about: [0, 0], angle: Math.PI / 2, duration: 0.5, phase: 0 },
    turned = held({ a: { size: 0.5 } }, { form: { swing } }).scene.shapes[0],
    at = shapeAt(turned.made),
    // (inside, a thing is worked out as it would be at its full size: the scene's width)
    wide = 0.5 * PAGE.wide,
    far = [0, 0.25, 0.5, 0.75].map(moment => {
      const [x, y] = at(turned.spot(() => 0.5), moment, [0, 0, 0]);
      return Math.hypot(x, y);
    });
  for (const each of far) near(each, PAGE.wide / 2, 'always half its width from its middle');
  // (and a dot's own run: once its thing's width to the right)
  const runs = { by: [1, 0], speed: 1 },
    run = held({ a: { size: 0.5 } }, { form: { runs } }).scene.shapes[0];
  near(run.made.runs.by[0], wide, 'how far it runs, at the size it is itself');
});
