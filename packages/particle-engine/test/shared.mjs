// WHAT THE TESTS AND THE MEASURING SCRIPTS SHARE, each written once. Nothing here makes anything
// when it is read: it is small things to call.
import { lineOf } from '../src/line.js';
import { linesBy } from '../../../playground/demos/transition-room/lines.js';

// A LINE BETWEEN TWO THINGS, by itself, and dots that stand still: the makers the pages that show
// a line use (the engine makes a line only inside a change).
export const { still, through, between } = linesBy(lineOf);

// A source of chance that says the same things in the same order every time: so that a test, or
// two runs of a measuring script, can be set side by side.
export const sameChance =
  (seed = 31) =>
  () =>
    (seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296;

// EVERYTHING A PAGE HOLDS: each shape of each of its things (a page is a thing made of things,
// each a picture with a top layer of its own: book.js). For each: whose it is ("entity"), which
// shape, its name, how many points, the row of the page its first place is in ("first"), what it
// is made of ("made": a holding), and the top layer that holds it ("top").
export const heldIn = page =>
  page.made.things.flatMap((thing, k) => {
    const top = thing.made.top,
      holdings = top.holdings();
    return top.who().map(({ id, ...one }, j) => ({
      ...one,
      first: page.made.firstRow[k] + thing.made.firstRow[id],
      made: holdings[j],
      top
    }));
  });

// ALL THE STROKE THERE IS, in what the strokes hand on: the length of every stroke of a dot that
// is painted, added up ("long"); and how many of them are longer than a hundredth ("some").
export const allTheStroke = s => {
  const d = s.now;
  let long = 0,
    some = 0;
  for (let i = 0; i < s.n; i++)
    if (d.id[i] >= 0 && d.seen[i] * d.here[i] > 0.02) {
      long += s.long[i];
      if (s.long[i] > 0.01) some++;
    }
  return { long, some };
};

// SOME ENTITIES, EACH SAID IN ONE BREATH, AS A BOOK OF ONE SCENE. A test of what one word does
// says an entity whole: { name, painting, stroke, at ... }. This sorts each word to where the
// floor has it (its entity, its form, or how it is placed), BY THE FLOOR'S OWN LISTS
// (said.js), and reads the book that makes: so a test goes through the floor, and there is no
// second list of words. A word in none of the lists is left where it is placed, to be refused
// there. "forms": its forms by name, each with what the entity says for all of them.
// "more": what the scene says.
import { SAYS, readBook } from '../src/said.js';
export const readEntities = (said, more = {}) => {
  const paintings = [],
    named = painting => {
      if (!paintings.includes(painting)) paintings.push(painting);
      return 'painting.' + paintings.indexOf(painting);
    },
    of = (words, list, but = []) =>
      Object.fromEntries(
        Object.entries(words).filter(([word]) => word in list && !but.includes(word))
      ),
    // (a form: what the entity says for all its forms, and what this one says for itself,
    // whatever that is)
    formOf = (words, own = {}) => {
      const form = { ...of(words, SAYS.form, ['density']), ...own };
      return { ...form, ...(form.painting ? { painting: named(form.painting) } : {}) };
    },
    entities = {},
    holds = {};
  for (const { name, forms, ...words } of said) {
    entities[name] = {
      ...of(words, SAYS.entity),
      forms: forms
        ? Object.fromEntries(
            Object.entries(forms).map(([called, own]) => [called, formOf(words, own)])
          )
        : { painted: formOf(words) }
    };
    holds[name] = Object.fromEntries(
      Object.entries(words).filter(([word]) => !(word in SAYS.entity) && !(word in SAYS.form))
    );
  }
  return readBook({ entities, scenes: [{ holds, ...more }] }, name => {
    const painting = paintings[Number(String(name).split('.')[1])];
    if (!painting) throw new Error('No painting called ' + name);
    return painting;
  });
};

// THE ONE QUESTION (docs/particle-named-dots.md, 4): WHERE WAS THE DOT WITH THIS ID, AT THAT TICK?
// (For the tests that ask it of a line and of a change. The strokes ask the same of what they
// keep: src/strokes.js.)
// Asked of anything that can say where its dots are at a tick, for every dot it has now. It gives
// where each was then ("x", "y"), and whether it was there at all ("there"): if the place held
// another dot then, or none, this dot was not there, and it is given where it is now. ("now": its
// dots as they are at the tick asked from.) Whatever looks across two ticks asks only this. There
// is no way to ask about a row.
export function earlier(thing, now, then, into = {}) {
  const n = thing.n;
  if (!into.x || into.x.length < n) {
    into.x = new Float32Array(n);
    into.y = new Float32Array(n);
    into.there = new Uint8Array(n);
    into.ids = new Int32Array(n);
  }
  const was = thing.at(then);
  into.x.set(was.x.subarray(0, n));
  into.y.set(was.y.subarray(0, n));
  into.ids.set(was.id.subarray(0, n));
  const is = thing.at(now),
    x = into.x,
    y = into.y,
    there = into.there,
    ids = into.ids;
  for (let i = 0; i < n; i++) {
    const same = is.id[i] >= 0 && ids[i] === is.id[i];
    there[i] = same ? 1 : 0;
    if (!same) {
      x[i] = is.x[i];
      y[i] = is.y[i];
    }
  }
  into.now = is;
  return into;
}

// WHERE A DOT WAS A STROKE'S LENGTH AGO, as its strokes say it: the first place of the way it
// came. Of one dot; and of every dot, as a row.
export const wasX = (s, i) => s.path[i * s.places * 2],
  wasY = (s, i) => s.path[i * s.places * 2 + 1],
  wasXs = s => Float32Array.from({ length: s.n }, (_, i) => wasX(s, i)),
  wasYs = s => Float32Array.from({ length: s.n }, (_, i) => wasY(s, i));


// GROUND: a painting leaned back and stretched down its own length, so that it covers the page as
// it did upright, with its top "far" off and its bottom "near" (both shares of the scene's
// width, as a depth is). "tall": how tall the thing is there, as a share of the scene's width.
// It gives the words a thing says for that where it stands: its depth, its turn and its stretch.
export const leaning = (far, near, tall) => {
  const angle = Math.atan((near - far) / tall);
  return {
    depth: (far + near) / 2,
    turn: { axis: 'across', angle },
    stretch: [1, 1 / Math.cos(angle), 1]
  };
};
