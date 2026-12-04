/* ============================================================
   THE BOOK, AS PICTURES

   The book as written (read beside it, by docs/demos/book/read.js, and handed in) says a scene for each of its
   pages. This makes of it what the engine shows: for each page a thing made of things (things.js): a picture
   (picture.js) for each thing the page holds, each of a top layer of its own (held.js).

   ONE PALETTE AND ONE SHARE FOR THE WHOLE BOOK: every page is told the same colours, and how thinly a crowded page is
   painted is settled once for all of them, so that a thing has as many dots on one page as on the next. That is what
   lets a dot be the same dot on two pages running.

   HOW MANY DOTS it has is one number ("budget"), and it is told no other: how thickly each thing is painted
   follows from it.
   ============================================================ */
import { createHeld, shareOf, brushOf, HELD_NUMBERS } from './held.js';
import { paletteOf } from './palette.js';
import { sceneOf, formsOf } from './scene.js';
import { PICTURE_NUMBERS, pictureOf } from './picture.js';
import { thingsOf } from './things.js';
import { fitOf } from './page.js';
import { numbered } from './names.js';
import { NOT_SAID, toldOver, turnedBy, notLessThanNone } from './told.js';
import { readBook } from './said.js';

// THE BOOK'S SETTLED NUMBERS.
const BOOK_NUMBERS = {
  colours: 64, // how many colours the whole book is told in
  apart: 1.6, // how far apart in depth its entities stand
  budget: 48000, // how many dots a full page has, at the most
  amount: 2.5, // how thickly a thing is painted, on a full page
  full: 495, // a canvas on which one unit of the page is so many of its own is a full page
  least: 0.3 // the smallest screen has this share of a full page's dots, and no less
};

// HOW MANY DOTS, AND SO HOW THICKLY: what a top layer is told, for a book of so many dots.
const dotsFor = budget => ({
  budget,
  amount: (BOOK_NUMBERS.amount * budget) / BOOK_NUMBERS.budget,
  // (and what share of a full page that is, for a thing that says its own count)
  full: budget / BOOK_NUMBERS.budget
});
// HOW MANY DOTS A CANVAS OF A SIZE HAS (in its own units): its share of a full page's.
const dotsAt = (wide, high) => {
  const share = Math.max(BOOK_NUMBERS.least, Math.min(1, fitOf(wide, high) / BOOK_NUMBERS.full));
  return Math.round(BOOK_NUMBERS.budget * share);
};

// EVERY PICTURE OF THE BOOK, each made when it is first asked for. "written": the book as written,
// as docs/demos/book/read.js reads it: the book, and its paintings by name. It is told:
//   rate      how many ticks make a second, on the screen it is shown on
//   budget    how many dots a page has at the most (how thickly it is painted follows: "dotsFor")
//   comes     how long a dot takes to come and to go, in seconds.
//   motion    how far its things' motions go ("effects", said.js), as a share of what each says:
//             1, as said; 0, nothing is carried. Craig, of the waves: "give me a knob."
// COMES AND MOTION MAY BE TURNED WHILE IT PLAYS: set('comes', seconds), set('motion', share). Every
// picture of the book is told, and says it has been retold.
function bookOf(written, told = {}) {
  const how = toldOver(
    { rate: NOT_SAID, comes: PICTURE_NUMBERS.comes, motion: 1, budget: BOOK_NUMBERS.budget },
    told,
    'A book'
  );
  if (!(how.rate > 0)) throw new Error('A book must be told its rate: how many ticks make a second');
  const said = readBook(written.book, written.paintingNamed),
    palette = paletteOf(said.paintings, BOOK_NUMBERS.colours),
    // (each form of each entity is made once for the book, and every scene it is in is given
    // that one)
    forms = formsOf(palette),
    scenes = said.scenes.map(scene => sceneOf(scene, palette, BOOK_NUMBERS.apart, forms)),
    // (one share for the whole book, settled once: how much of what may be thinned every page holds)
    held = dotsFor(how.budget),
    share = shareOf(scenes, held),
    // THE LONGEST BRUSH OF ANY SHAPE IN ANY SCENE, in seconds: no stroke of the book's own paint
    // reaches farther back. (A show keeps that far back, or as far as travelling paint reaches,
    // whichever is more: show.js.)
    brushesOf = scene =>
      scene.shapes.map(shape =>
        brushOf(shape, (scene.entities[shape.entity] || {}).brushSaid, HELD_NUMBERS.brush)
      ),
    pictures = [],
    // (the states said later, each by what was said of it: "state", below)
    later = new Map(),
    sceneNames = said.scenes.map(scene => scene.name),
    names = numbered();
  const asComes = seconds =>
      notLessThanNone(seconds, 'A book is told how long a dot comes, in seconds'),
    asMotion = share => notLessThanNone(share, 'A book is told its motion, as a share'),
    // (every picture made so far: each is told when a knob is turned)
    painted = [];
  let brushMost = Math.max(0, ...scenes.flatMap(brushesOf)),
    comes = asComes(how.comes),
    motion = asMotion(how.motion);
  // A PAGE IS A THING MADE OF THINGS (things.js): one for each thing its scene holds, in the
  // order they are painted. Each is a picture, with a top layer of its own: that thing's frame
  // as the scene settled it, and its shapes. (A thing that rides another was told so when the
  // book was read, said.js: so each stands by itself here.)
  const thing = (scene, name) => {
    const picture = pictureOf(
      createHeld(
        palette.universe,
        {
          entities: { [name]: scene.entities[name] },
          shapes: scene.shapes.filter(shape => shape.entity === name)
        },
        { ...held, share }
      ),
      { rate: how.rate, names, comes, motion }
    );
    painted.push(picture);
    return picture;
  };
  const page = scene =>
    thingsOf([...new Set(scene.shapes.map(shape => shape.entity))].map(name => thing(scene, name)));
  // A STATE SAID LATER (said.js, "later"): a scene of the book, by its name, with what stands
  // otherwise. Its number is given: it is a scene like any other from then on, and its picture
  // is made when first asked for. Said the same again, it is the same one. WHAT IT IS AFTER MAY
  // ITSELF BE A STATE SAID SO: a difference of a difference, said whole, so that it may be
  // gone to from anywhere, whatever was or was not shown before.
  // (How much of what may be thinned a page holds was settled for the book: it stays.)
  function state(told) {
    const nested = told && told.after && typeof told.after === 'object',
      one = nested ? { ...told, after: sceneNames[state(told.after)] } : told,
      key = JSON.stringify(one);
    if (!later.has(key)) {
      const n = said.later(one);
      scenes[n] = null;
      sceneNames[n] = said.scenes[n].name;
      scenes[n] = sceneOf(said.scenes[n], palette, BOOK_NUMBERS.apart, forms);
      brushMost = Math.max(brushMost, ...brushesOf(scenes[n]));
      later.set(key, n);
    }
    return later.get(key);
  }
  return {
    get count() {
      return scenes.length;
    },
    // (its scenes by name, in order; and which one a name is: said.js)
    names: sceneNames,
    entityId: name => names(JSON.stringify(['entity', name])),
    state,
    named(name) {
      const n = said.scenes.findIndex(scene => scene.name === name);
      if (n < 0) throw new Error('The book has no scene called ' + name);
      return n;
    },
    // (every place the book says a word the engine does not yet keep: said.js)
    waiting: said.waiting,
    rate: how.rate,
    // (the manner of the move to a scene: the words that scene says, and no others. A show has
    // each of its own for what is not said: show.js.
    // And a manner by itself, read as the book reads one: by its name, or its words: said.js)
    change: n => said.scenes[n].change,
    // (and the book's own manner, for every scene: the words it says, and no others)
    ownChange: said.change,
    manner: (told, whose = 'A tap') => said.mannerOf(told, whose),
    get brushMost() {
      return brushMost;
    },
    get comes() {
      return comes;
    },
    get motion() {
      return motion;
    },
    set: turnedBy('A book', {
      comes(seconds) {
        comes = asComes(seconds);
        for (const picture of painted) picture.set('comes', comes);
      },
      motion(share) {
        motion = asMotion(share);
        for (const picture of painted) picture.set('motion', motion);
      }
    }),
    picture: n => pictures[n] || (pictures[n] = page(scenes[n]))
  };
}

// EVERY SCENE MADE BEFORE THE FIRST IS SHOWN, so that none is made in the middle of a change.
// Between one and the next it lets the page breathe, and says how far it has come.
// "also": whoever else works a picture's dots out is handed each picture once it is made, to make
// what it needs of it too. (The graphics card: left to itself it makes a scene the first time it
// is asked about it, which is at the first tap to that page, in the middle of a change.)
async function madeBefore(book, said = () => {}, also = () => {}) {
  for (let n = 0; n < book.count; n++) {
    said(n + 1, book.count);
    await new Promise(next => setTimeout(next, 0));
    const picture = book.picture(n);
    picture.at(0);
    also(picture);
  }
}

export { BOOK_NUMBERS, bookOf, dotsFor, dotsAt, madeBefore };
