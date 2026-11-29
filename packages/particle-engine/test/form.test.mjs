// A FORM AND A FRAME (docs/particle-architecture.md, C).
//   node --test packages/particle-engine/test/form.test.mjs
//
// Craig's contracts. B1: "A thing has a frame: where, which way, how big, how deep." B3: "Inside
// a thing, nothing depends on where the thing is or how big it is shown."
//
// So: one form of one entity, shown in two scenes, is the same INSIDE. Where a place of it is
// inside its entity, across, down and deep, in shares of its size, is the same in both; only its
// frame differs. And it is made once: in the book, the very same record on every page.
//
// A cold reader found that the book cannot hold this: it has no tilted thing at two places, and
// nothing without a size of its own at two sizes. So the cases the book lacks are made up here.
// (These were written before any of it was built, each marked as not yet holding; each mark came
// off as its step was built.)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { paletteOf } from '../src/palette.js';
import { sceneOf, formsOf } from '../src/scene.js';
import { shapeAt } from '../src/shape-at.js';
import { createHeld } from '../src/held.js';
import { SAYS, readBook } from '../src/said.js';
import { book } from './the-book.mjs';
import { heldIn, leaning } from './shared.mjs';
import { PAGE } from '../src/page.js';

// A painting made by hand: 100 across and 50 down. ("a": the way the brush went under each dot.)
const paintingOf = (dots, more = {}) => ({
  picture: 'by hand',
  width: 100,
  height: 50,
  painted: 0.5,
  palette: ['#ff0000'],
  x: Float32Array.from(dots, dot => dot[0]),
  y: Float32Array.from(dots, dot => dot[1]),
  c: new Uint8Array(dots.length),
  a: Uint8Array.from(dots, (_, k) => (k * 37) % 180),
  ...more
});
const some = Array.from({ length: 24 }, (_, k) => [(k * 37) % 100, (k * 53) % 50]),
  even = () => 0.5;
// THE INSIDE OF ONE ENTITY IN EACH OF TWO SCENES OF ONE BOOK: for each of its shapes, its first
// places, each as where its spot is inside at some moments. "one", "other": the entity as it is
// said in each scene, in one breath; what is its own and its form's is said once, and what
// differs is how it is placed.
const insidesOf = (one, other) => {
  const placing = said =>
      Object.fromEntries(Object.entries(said).filter(([word]) => word in SAYS.placing)),
    itself = Object.fromEntries(
      Object.entries({ ...one, ...other }).filter(([word]) => !(word in SAYS.placing))
    ),
    painting = paintingOf(some),
    read = readBook(
      {
        entities: {
          it: {
            ...Object.fromEntries(Object.entries(itself).filter(([w]) => w in SAYS.entity)),
            forms: {
              painted: {
                painting: 'by hand',
                ...Object.fromEntries(Object.entries(itself).filter(([w]) => w in SAYS.form))
              }
            }
          }
        },
        scenes: [one, other].map(said => ({ holds: { it: placing(said) } }))
      },
      () => painting
    ),
    palette = paletteOf(read.paintings, 4);
  return read.scenes.map(scene =>
    sceneOf(scene, palette).shapes.flatMap(shape => {
      const at = shapeAt(shape.made);
      return Array.from({ length: 12 }, (_, nth) => {
        const spot = shape.spot(even, nth),
          // (and a tenth farther along its line or its run, for a shape whose paint runs)
          on = [Math.min(1, spot[0] + 0.1), ...spot.slice(1)];
        return [
          ...[0, 1.3, 7].map(moment => [...at(spot, moment, [0, 0, 0])]),
          [...at(on, 0, [0, 0, 0])]
        ];
      });
    })
  );
};
// How far apart two insides are, at the most: in shares of the entity's size.
const apart = (one, other) => {
  assert.equal(one.length, other.length, 'as many places');
  let most = 0;
  one.forEach((place, k) =>
    place.forEach((at, m) =>
      at.forEach((v, axis) => (most = Math.max(most, Math.abs(v - other[k][m][axis]))))
    )
  );
  return most;
};
const sameInside = (one, other, what) => {
  const off = apart(...insidesOf(one, other));
  assert.ok(off < 1e-9, what + ': the inside differs by ' + off.toExponential(1) + ' of its size');
};

test('an upright entity is the same inside wherever it stands and however deep: only its frame differs', () => {
  sameInside({ at: [0, 0] }, { at: [0.6, -0.3], depth: 0.8 }, 'moved, and farther back');
});

test('an entity with a size of its own is the same inside at any size, with its brush and its swing', () => {
  const said = {
    paint: { size: 1 },
    stroke: 1,
    swing: { about: [0, 0], angle: 0.4, duration: 1, lag: 0.2 }
  };
  sameInside({ ...said, size: 1 }, { ...said, size: 0.4 }, 'at two sizes');
});

test('an entity that says no size of its own is itself at the size its book first shows it at: shown later at another, it is the same inside, its brush sliding and its swing lagging by shares of it', () => {
  const said = { stroke: 1, swing: { about: [0, 0], angle: 0.4, duration: 1, lag: 0.2 } };
  sameInside({ ...said, size: 1 }, { ...said, size: 0.4 }, 'at two sizes');
});

test('an entity turned in space is the same inside wherever it stands: which way it is turned is its frame\'s', () => {
  const turn = [
      { axis: 'across', angle: 1 },
      { axis: 'upright', angle: 0.3 }
    ],
    said = { turn, body: { shape: 'disc', size: 0.3, thick: 0.1 } };
  sameInside({ ...said, at: [0, 0] }, { ...said, at: [0.7, 0.3] }, 'at two places');
});

test('an entity that leans back is the same inside at any slope: how far back each place is, is its frame\'s', () => {
  sameInside(leaning(1, 0, 0.5), leaning(2, -1, 0.5), 'at two slopes');
});

test('an entity that goes round is the same inside at any size: its run is its own', () => {
  const runs = { by: [1.3, 0], speed: 0.1, round: true };
  sameInside({ runs, size: 1 }, { runs, size: 0.4 }, 'at two sizes');
});

test('an entity facing left is the same inside, and set down as its own mirror: across is the other way round, about where it stands', () => {
  const [right, left] = insidesOf({ faces: 'right' }, { faces: 'left' });
  assert.equal(apart(right, left), 0, 'the same inside, to the last digit');
  // (and as it is held: each point of the one is the other's, across the entity's own place)
  const painting = paintingOf(some),
    read = readBook(
      {
        entities: { it: { forms: { painted: { painting: 'by hand' } } } },
        scenes: ['right', 'left'].map(faces => ({ holds: { it: { faces, at: [0.125, 0.1] } } }))
      },
      () => painting
    ),
    palette = paletteOf(read.paintings, 4),
    [one, other] = read.scenes.map(scene => {
      const top = createHeld(palette.universe, sceneOf(scene, palette), { budget: 400 }),
        n = top.at(0);
      return { n, x: top.points.X.slice(0, n), y: top.points.Y.slice(0, n) };
    });
  assert.ok(one.n > 5 && one.n === other.n);
  for (let p = 0; p < one.n; p++) {
    assert.ok(Math.abs(one.x[p] - 0.3 + (other.x[p] - 0.3)) < 1e-6, 'across, the other way round');
    assert.equal(other.y[p], one.y[p]);
  }
});

test('paint on a line runs as far along it in a time, in shares of its entity, at any size', () => {
  const arrows = [{ path: [[-0.45, 0], [0.45, 0]], speed: 0.2 / PAGE.wide }],
    painting = paintingOf(some),
    read = readBook(
      {
        entities: { it: { forms: { painted: { painting: 'by hand', arrows } } } },
        scenes: [1, 0.4].map(size => ({ holds: { it: { size } } }))
      },
      () => painting
    ),
    palette = paletteOf(read.paintings, 4),
    speeds = read.scenes.map(
      scene => sceneOf(scene, palette).shapes.find(shape => shape.arrow).arrow.speed
    );
  assert.ok(Math.abs(speeds[1] - speeds[0]) < 1e-12, speeds[1] + ' and ' + speeds[0]);
});

test('shown at twice its own size, a form is the very same shapes, and its frame says its paint takes four times the room; one that says a size of its own takes the same room at any size', () => {
  const painting = paintingOf(some),
    scenesOf = entity => {
      const read = readBook(
          {
            entities: { it: { ...entity, forms: { painted: { painting: 'by hand' } } } },
            scenes: [1, 2].map(size => ({ holds: { it: { size } } }))
          },
          () => painting
        ),
        palette = paletteOf(read.paintings, 4),
        forms = formsOf(palette);
      return read.scenes.map(scene => sceneOf(scene, palette, 1, forms));
    },
    [first, second] = scenesOf({});
  assert.equal(second.shapes[0], first.shapes[0], 'the very same shape');
  assert.deepEqual([first.entities.it.room, second.entities.it.room], [1, 4]);
  // (and so it wants four times the points: to within the part of a point each count leaves off)
  const budget = 100000,
    points = scene => createHeld(paletteOf([painting], 4).universe, scene, { budget }).at(0);
  assert.ok(Math.abs(points(second) - 4 * points(first)) < 4, points(second) + ' points');
  const [own, ownTwice] = scenesOf({ paint: { size: 1 } });
  assert.deepEqual([own.entities.it.room, ownTwice.entities.it.room], [1, 1]);
});

// THE BOOK ITSELF: every shape of an entity and form that is on two pages.
test('in the book, a form is made once: on two pages its shapes are made of the very same record, and are the same inside on both', () => {
  const seen = new Map();
  let pairs = 0,
    worst = 0,
    which = '';
  for (let page = 0; page < book.count; page++) {
    heldIn(book.picture(page)).forEach(({ name, made: held }) => {
      const at = shapeAt(held.made),
        places = held.spots.slice(0, 40).map(spot => ({
          spot,
          at: [0, 2.5].map(moment => [...at(spot, moment, [0, 0, 0])])
        })),
        // (who the holding is: its entity, its shape, and which form)
        key = name,
        before = seen.get(key);
      if (!before) {
        seen.set(key, { page, places, made: held.made });
        return;
      }
      // (not one like it: the one)
      assert.equal(held.made, before.made, key + ': one record, on page ' + (page + 1));
      if (before.places.length !== places.length) return;
      pairs++;
      places.forEach((place, k) =>
        place.at.forEach((now, m) =>
          now.forEach((v, axis) => {
            const off = Math.abs(v - before.places[k].at[m][axis]);
            if (off > worst) {
              worst = off;
              which = held.shapeId + ', pages ' + (before.page + 1) + ' and ' + (page + 1);
            }
          })
        )
      );
    });
  }
  assert.ok(pairs > 50, 'shapes on two pages: ' + pairs);
  assert.ok(worst < 1e-9, 'the most one differs: ' + worst.toExponential(1) + ' (' + which + ')');
});

// A LINE ON A THING THAT LEANS BACK IS MEASURED AS IT IS LAID. Paint runs along it at an even speed
// along the ground, far to near, and not along the flat painting: so laid back more steeply, a
// line is longer, and its paint takes longer to run it. (This is how the book's river runs, as
// Craig judged it. Measured along the painting, its paint would run about three times as fast.)
test('a line on an entity that leans back is as long as it is there: laid back more steeply, its paint takes longer to run it', () => {
  const arrows = [{ path: [[0, -0.225], [0, 0.225]], speed: 0.2 / PAGE.wide }],
    painting = paintingOf(some),
    read = readBook(
      {
        entities: { it: { dots: 20, forms: { painted: { painting: 'by hand', arrows } } } },
        scenes: [{}, leaning(0.5, -0.5, 0.5), leaning(3, -3, 0.5)].map(it => ({ holds: { it } }))
      },
      () => painting
    ),
    palette = paletteOf(read.paintings, 4),
    // (how long each place has left, of those that run: the longest of them, at the first moment)
    lasts = read.scenes.map(scene => {
      const top = createHeld(palette.universe, sceneOf(scene, palette), { budget: 400 }),
        n = top.at(0);
      return Math.max(...Array.from(top.points.LEFT.subarray(0, n)).filter(Number.isFinite));
    });
  assert.ok(lasts[1] > lasts[0] * 1.05, 'laid back: ' + lasts[1] + ' against ' + lasts[0]);
  assert.ok(lasts[2] > lasts[1] * 2, 'steeply: ' + lasts[2] + ' against ' + lasts[1]);
});

