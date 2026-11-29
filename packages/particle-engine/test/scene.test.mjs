// WHAT A SCENE HOLDS: the seam under the top layer (src/scene.js, where a shape is written down).
//   node --test packages/particle-engine/test/scene.test.mjs
//
// The top layer is given what a scene holds. What that is, is written in one file, and this holds
// it both ways on the book's own scenes: the seam hands on what is written, and the top layer reads
// nothing that is not. (What each word of an entity comes to is held in painted.test.mjs.)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  paletteOf,
  sceneOf,
  readBook,
  createHeld,
  shareOf,
  BOOK_NUMBERS,
  bookOf,
  dotsFor
} from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { shapeAt } from '../src/shape-at.js';

const written = await readInNode(),
  said = readBook(written.book, written.paintingNamed),
  asRead = said.scenes,
  palette = paletteOf(said.paintings, BOOK_NUMBERS.colours),
  scenes = asRead.map(scene => sceneOf(scene, palette, BOOK_NUMBERS.apart));

// (what is written in src/scene.js)
const SCENE = ['entities', 'shapes'],
  FRAME = [
    ...['at', 'size', 'scale', 'set', 'deep', 'nearer', 'sways'],
    ...['motions', 'heldBy', 'room', 'brushSaid']
  ],
  SHAPE = [
    ...['id', 'entity', 'form', 'density', 'space', 'whole', 'count'],
    ...['made', 'spot', 'arrow', 'moves', 'brush']
  ],
  ARROW = ['speed', 'run', 'again'];
// A thing that notes every name read of it, and of what is in it by the names given.
const watched = (thing, read, inner = {}) =>
  new Proxy(thing, {
    get(of, name) {
      if (typeof name === 'string') read.add(name);
      const value = of[name];
      return inner[name] && value && typeof value === 'object' ? inner[name](value) : value;
    }
  });

test('the seam hands on a scene as its entities and its shapes, and nothing else', () => {
  for (const scene of scenes) assert.deepEqual(Object.keys(scene).sort(), SCENE);
  assert.ok(scenes[7].shapes.length > 3 && Object.keys(scenes[7].entities).length > 1);
});

test('the top layer reads of a scene, an entity and a shape only what is written; and it reads all of it somewhere in the book', () => {
  const read = { scene: new Set(), frame: new Set(), shape: new Set(), arrow: new Set() },
    numbers = dotsFor(6000),
    share = shareOf(scenes, numbers);
  scenes.forEach(scene => {
    const top = createHeld(
      palette.universe,
      watched(scene, read.scene, {
        shapes: shapes =>
          shapes.map(shape =>
            watched(shape, read.shape, { arrow: arrow => watched(arrow, read.arrow) })
          ),
        entities: entities =>
          Object.fromEntries(
            Object.entries(entities).map(([name, frame]) => [name, watched(frame, read.frame)])
          )
      }),
      { ...numbers, share }
    );
    for (const moment of [0, 1.5, 9]) top.at(moment);
  });
  const beyond = (set, may) => [...set].filter(name => !may.includes(name));
  assert.deepEqual(beyond(read.scene, SCENE), [], 'of a scene');
  assert.deepEqual(beyond(read.frame, FRAME), [], "of an entity's frame");
  assert.deepEqual(beyond(read.shape, SHAPE), [], 'of a shape');
  assert.deepEqual(beyond(read.arrow, ARROW), [], "of a shape's arrow");
  for (const [what, set, may] of [
    ['a scene', read.scene, SCENE],
    ['a frame', read.frame, FRAME],
    ['a shape', read.shape, SHAPE],
    ['an arrow', read.arrow, ARROW]
  ])
    for (const name of may)
      assert.ok(set.has(name), 'nothing ever reads "' + name + '" of ' + what);
});

test('a spot is what it is written to be: a short list of numbers; of a shape that runs along a line its first is from 0 to 1', () => {
  let ran = 0;
  const random = () => 0.37;
  for (const shape of scenes.flatMap(scene => scene.shapes)) {
    const spot = shape.spot(random, 0);
    assert.ok(Array.isArray(spot) && spot.length >= 2 && spot.every(Number.isFinite), shape.id);
    const place = shapeAt(shape.made)(spot, 0, [0, 0, 0]);
    assert.ok(place.length === 3 && place.every(Number.isFinite), shape.id);
    if (!shape.arrow) continue;
    ran++;
    assert.ok(spot[0] >= 0 && spot[0] <= 1, shape.id + ' begins at ' + spot[0]);
  }
  assert.ok(ran > 5, 'only ' + ran + ' shapes of the book run along a line');
});

test('one share for the whole book: a page that could hold more of its own paint holds the share that lets the fullest page fit', () => {
  const numbers = dotsFor(6000),
    share = shareOf(scenes, numbers),
    own = scenes.map(scene => shareOf([scene], numbers)),
    roomy = own.indexOf(Math.max(...own)),
    points = top => top.who().reduce((sum, one) => sum + one.points, 0),
    asTheBook = points(createHeld(palette.universe, scenes[roomy], { ...numbers, share })),
    byItself = points(createHeld(palette.universe, scenes[roomy], numbers));
  assert.ok(own[roomy] > share * 1.5, 'no page of the book has room to spare: nothing to tell by');
  assert.ok(byItself > asTheBook * 1.2, 'the share makes no difference to that page');
  const book = bookOf(written, { rate: 60, budget: numbers.budget });
  assert.equal(book.picture(roomy).n, asTheBook);
});

test('every scene of the book is held without changing what was read: the book reads the same after as before', () => {
  const words = scene =>
      // (a row of numbers by how many it has and what they come to: all of them written out
      // would be the whole book's paintings, twelve times over)
      JSON.stringify(scene, (name, value) =>
        ArrayBuffer.isView(value) ? [value.length, value.reduce((sum, v) => sum + v, 0)] : value
      ),
    before = asRead.map(words);
  asRead.forEach(scene => sceneOf(scene, palette, BOOK_NUMBERS.apart));
  assert.deepEqual(asRead.map(words), before);
  assert.ok(
    asRead.every(scene => !Object.isFrozen(scene.holds)),
    'what was read has been fixed'
  );
});
