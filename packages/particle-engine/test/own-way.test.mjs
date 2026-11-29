// A STREAK IS THE DOT'S OWN WAY: the formula, line 3.
//   node --test packages/particle-engine/test/own-way.test.mjs
//
// Craig, 25 November, of the waves going to and fro with their paint running along them: "they
// should remain the same shape right? Not stretching ... or changing direction." And: "if we move
// the parent layer ... we can move that parent layer around without affecting ... the streak
// within the child or the descendant objects."
// The formula (docs/particle-blocks.md, section 0), line 3: "A dot's own motion leaves a streak.
// What carries a dot leaves none. So a streak is the dot's own way, with everything that carries
// it held as it is now."
//
// THE OUTSIDE CHECK, FOR A PAGE AT REST: the same book with its motions turned to nothing. There
// a thing stands still, so a streak is its dot's own way and nothing else. With the motions on,
// each streak must be that same streak, set down where its thing is carried to now.
//
// WRITTEN BEFORE THE MEND (docs/particle-two-clocks.md, section 13), and seen to fail by 19 to
// 191 in 100 of a streak's length while a streak was drawn through where its dot had been on the
// page.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readBook, bookOf, createStrokes } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';
import { heldIn } from './shared.mjs';
import { swayed } from '../src/held-at.js';

const written = await readInNode(),
  RATE = 120,
  SEA = 8,
  TAIL = 36;
const bookWith = (say = () => {}) => {
    const said = structuredClone(written.book);
    say(said);
    return { book: bookOf({ ...written, book: said }, { rate: RATE, budget: 6000 }), said };
  },
  // (the rows of a picture, by whose they are; and those of them whose paint runs on a line)
  rowsOf = picture => {
    const whose = [],
      runs = [];
    for (const held of heldIn(picture)) {
      const first = held.first;
      for (let i = 0; i < held.points; i++) {
        whose[first + i] = held.entity;
        runs[first + i] = /~/.test(held.shape);
      }
    }
    return { whose, runs };
  },
  // THE STROKES AT A TICK, come to by playing up to it: each dot's way, as places, and how long.
  strokesAt = (picture, tick) => {
    const strokes = createStrokes({ tail: TAIL });
    for (let t = tick - TAIL - 4; t < tick; t++) strokes.at(picture, t);
    const s = strokes.at(picture, tick);
    return {
      places: s.places,
      path: Float32Array.from(s.path),
      long: Float32Array.from(s.long),
      id: Int32Array.from(s.now.id)
    };
  };
// EVERY STREAK OF SOME THINGS, MOVING, AGAINST THE SAME STREAK AT REST SET DOWN WHERE ITS THING IS
// NOW: the farthest any place of any streak is from where it should be, as a share of how long
// that streak is; and how many streaks were looked at.
function against(say, things, tick) {
  const { book, said } = bookWith(say),
    picture = book.picture(SEA),
    { whose, runs } = rowsOf(picture),
    // (what carries each thing, in the page's measure: a book says it in shares of its scene's
    // width)
    scene = readBook(said, written.paintingNamed).scenes[SEA],
    onPage = ({ by, duration }) => ({ by: by.map(far => far * scene.wide), duration }),
    sways = Object.fromEntries(scene.holds.map(one => [one.name, one.sways.map(onPage)]));
  book.set('motion', 1);
  const moving = strokesAt(picture, tick);
  book.set('motion', 0);
  const atRest = strokesAt(picture, tick);
  let worst = 0,
    looked = 0;
  for (let i = 0; i < picture.n; i++) {
    if (!things.includes(whose[i]) || !runs[i]) continue;
    if (moving.id[i] < 0 || moving.id[i] !== atRest.id[i] || !(atRest.long[i] > 1e-4)) continue;
    const by = swayed(sways[whose[i]], tick / RATE, [0, 0], 1);
    looked++;
    for (let k = 0; k < moving.places; k++) {
      const o = (i * moving.places + k) * 2,
        off = Math.hypot(
          moving.path[o] - by[0] - atRest.path[o],
          moving.path[o + 1] - by[1] - atRest.path[o + 1]
        );
      worst = Math.max(worst, off / atRest.long[i]);
    }
  }
  return { worst, looked };
}
const held = (found, what) => {
  assert.ok(found.looked > 100, what + ': streaks looked at: ' + found.looked);
  assert.ok(
    found.worst < 0.02,
    what + ': a place is off by ' + (100 * found.worst).toFixed(0) + ' in 100 of its streak'
  );
};
const WAVES = ['wave_far', 'wave_mid', 'wave_near'];

test('the book\'s waves go to and fro, and their paint\'s streaks are as they are at rest: as long, leaning the same way, set down where the wave is now', () => {
  // (as each wave turns round; and at its fastest, one way and the other)
  for (const tick of [1476, 1800, 2520]) held(against(() => {}, WAVES, tick), 'at tick ' + tick);
});

test('and so on a slant: a thing moved across and down at once', () => {
  const slant = said => {
    const effects = [{ move: [0.125, -0.08], duration: 3, returns: true }];
    said.scenes[SEA].holds.wave_near.effects = effects;
  };
  for (const tick of [540, 900, 1260]) held(against(slant, ['wave_near'], tick), 'at tick ' + tick);
});

test('and down the tree: the streaks of a child\'s paint are not touched by what moves its parent', () => {
  // (the far wave, held by the near one, which moves; and with a motion of its own besides. A
  // child says where it is, how large and how deep in shares of its parent's width)
  const child = said => {
    const sea = said.scenes[SEA].holds,
      wide = sea.wave_near.size,
      far = {
        ...sea.wave_far,
        at: [0, (sea.wave_far.at[1] - sea.wave_near.at[1]) / wide],
        size: sea.wave_far.size / wide,
        depth: sea.wave_far.depth / wide
      };
    far.effects = [{ move: [0, 0.02], duration: 2, returns: true }];
    delete sea.wave_far;
    sea.wave_near.at = [0, sea.wave_near.at[1]];
    sea.wave_near.effects = [{ move: [0.16, 0], duration: 4, returns: true }];
    sea.wave_near.children = { wave_far: far };
  };
  for (const tick of [600, 840]) held(against(child, ['wave_far'], tick), 'at tick ' + tick);
});
