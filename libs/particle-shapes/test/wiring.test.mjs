// HOW THE ENGINE IS WIRED: which file takes from which.
//   node --test libs/particle-shapes/test/wiring.test.mjs
//
// Each file of the engine says at its top which other files it takes from, and takes nothing any
// other way. So "the top layer knows nothing of a change" is a fact about its first lines, and
// this holds it. (Once it was held by searching each file for banned words: "fade",
// "wind", "round". That could not see what a file was wired to, and it bent the code: a number
// was rounded by adding a half and taking the floor, because "round" was a banned word.)
//
// A NEW FILE MUST BE PUT IN ITS PLACE HERE before the tests pass: that is the point.
//
// ONE THING COMES IN BY ANOTHER DOOR, and is held here by name, since an import cannot show it:
// the screen's own things (the document, how fine its dots are) are touched only by the files that
// draw a page. The book as written is not read by the engine at all: it is read beside the book
// (docs/demos/book/read.js), and handed in.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const src = new URL('../src/', import.meta.url),
  // (every file, in folders too, named from src/ with forward slashes)
  files = fs
    .readdirSync(src, { recursive: true })
    .map(name => name.split(path.sep).join('/'))
    .filter(name => name.endsWith('.js') || name.endsWith('.json')),
  textOf = name => fs.readFileSync(new URL(name, src), 'utf8'),
  // (every way a file may take from another: "from", an import by itself, and one made as it runs;
  // what is taken is named from src/, as the files are)
  takenBy = name =>
    [
      ...textOf(name)
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .matchAll(/(?:\bfrom\s*|\bimport\s*\(?\s*)(['"])(\.\.?\/[^'"\n]+)\1/g)
    ].map(m => path.posix.join(path.posix.dirname(name), m[2]));

// WHAT EACH FILE MAY TAKE FROM. The layers, from the bottom:
const MAY = {
  // things with nothing of the engine in them
  'chance.js': [],
  'told.js': [],
  'names.js': [],
  'page.js': [],
  'clock.js': [],
  'ease.js': [],
  'nearest.js': [],
  // what a dot is, and what can be asked of anything that holds dots
  'dots.js': [],
  // WHAT A SCENE HOLDS: what makes a scene as written into it (the book's colours; a drawn line;
  // what an entity paints; the scene), and the top layer above it. They take nothing of dots,
  // lines, changes or strokes.
  // THE FLOOR: every word a book may say, and a book read
  // (and a thing's own chance, by its name: how it differs from the others that are one of its
  // entity, if that says they vary)
  // (and the line a turn is about, looked over where it is said: standing.js)
  // (THE FORK: and a painting said in words, made by formula: described.js)
  // (and each dot's own motion in space, the same sum for the processor and for the card: flows.js)
  // (and a sum said in words, read sign by sign: formula.js)
  'formula.js': [],
  // (and the ways a painter may paint the same dots: styles.js + single-source looks.json)
  'looks.json': [],
  'styles.js': ['looks.json'],
  // (and named looks made of those ways)
  'filters.js': ['styles.js'],
  // (and where the earth's land is: land.js)
  'land.js': [],
  'described.js': ['chance.js', 'formula.js', 'land.js'],
  'flows.js': ['page.js'],
  'said.js': [
    ...['page.js', 'told.js', 'chance.js', 'river-kinds.js', 'standing.js'],
    ...['described.js', 'flows.js']
  ],
  'palette.js': [],
  'drawn-line.js': ['page.js'],
  'thread-curve.js': ['page.js', 'chance.js'],
  // (a shape at a moment, worked out from what it is made of: it takes nothing of how one is made)
  'shape-at.js': ['chance.js', 'page.js', 'drawn-line.js', 'flows.js'],
  'painted.js': ['drawn-line.js', 'shape-at.js', 'chance.js', 'page.js', 'told.js'],
  // HOW A THING STANDS IN SPACE: one standing, and where that is at a moment.
  'standing.js': ['page.js'],
  'scene.js': ['painted.js', 'standing.js', 'thread-curve.js'],
  // (what is held at a moment, worked out from what each holding is made of)
  'held-at.js': ['chance.js', 'shape-at.js', 'standing.js', 'thread-curve.js'],
  'held.js': ['held-at.js', 'shape-at.js', 'standing.js', 'chance.js', 'told.js', 'clock.js'],
  'picture.js': ['dots.js', 'names.js', 'told.js', 'clock.js'],
  // (a thing made of things: it knows only what holds dots)
  'things.js': ['dots.js'],
  // A CHANGE: the line, the rivers, and which dot goes to which.
  'line.js': ['dots.js', 'ease.js', 'told.js', 'standing.js'],
  'rivers.js': ['chance.js', 'told.js', 'page.js'],
  'river-kinds.js': [],
  // (a change at a tick, worked out from what it is made of: it takes nothing of how one is made)
  'change-at.js': ['dots.js', 'line.js', 'page.js', 'standing.js'],
  'change.js': ['line.js', 'change-at.js', 'chance.js', 'nearest.js', 'told.js', 'page.js'],
  // THE STROKES, and whoever paints them. They take nothing of a change or of the book.
  'strokes.js': ['told.js', 'chance.js'],
  'canvas.js': ['page.js'],
  'backplates.js': ['page.js'],
  'impasto.js': [],
  'painterly-paper.js': [],
  'painterly-pigment.js': [],
  'painterly-shaders.js': ['painterly-pigment.js'],
  'painterly.js': ['painterly-shaders.js'],
  'painter.js': [
    ...['page.js', 'canvas.js', 'sheets.js', 'card.js', 'card-strokes.js', 'told.js', 'styles.js'],
    ...['painterly-paper.js', 'impasto.js', 'painterly.js', 'backplates.js', 'chance.js'],
    'card-wind.js'
  ],
  'ways.js': ['canvas.js', 'page.js', 'told.js'],
  // THE GRAPHICS CARD. Sheets know nothing of a layer. Each layer's pass takes the sheets, and
  // what its own layer shares; what it works out, each thing says it is made of. One file puts
  // the passes together.
  'sheets.js': [],
  'made.js': [],
  'card-scene.js': [
    ...['sheets.js', 'chance.js', 'made.js', 'held-at.js', 'drawn-line.js', 'shape-at.js'],
    ...['clock.js', 'standing.js', 'flows.js', 'thread-curve.js']
  ],
  'card-things.js': ['made.js'],
  'card-change.js': ['sheets.js', 'made.js', 'line.js', 'page.js', 'standing.js'],
  'card-strokes.js': ['sheets.js', 'strokes.js', 'told.js'],
  // (a planned stroke wind at a tick: its ease and fade are the change pass's own)
  'card-wind.js': ['sheets.js', 'card-change.js'],
  'card.js': [
    ...['sheets.js', 'card-scene.js', 'card-things.js', 'card-change.js', 'card-strokes.js']
  ],
  // THE BOOK, and WHAT IS SHOWN: the only files that put the layers together.
  'book.js': [
    ...['said.js', 'palette.js', 'scene.js', 'held.js', 'picture.js', 'page.js', 'names.js'],
    ...['told.js', 'things.js']
  ],
  'turn.js': ['change.js', 'rivers.js', 'river-kinds.js', 'chance.js', 'told.js', 'clock.js'],
  // (change-at.js: the one place that says when a change is over, asked of a turn's own record)
  'show.js': ['turn.js', 'change-at.js', 'strokes.js', 'told.js', 'clock.js'],
  // MOTION: bodies that float, and what moves a painted frame's marks. It takes nothing of a book,
  // a scene or a painter; only the finger-drawn currents take the drawn line, and only the stroke
  // transition takes a change (playback takes a turn's way of drawing its chance, and no more).
  'motion/common.js': [],
  'motion/float.js': ['motion/common.js'],
  'motion/clusters.js': ['motion/common.js'],
  'motion/thread.js': ['motion/common.js'],
  'motion/group.js': ['motion/float.js', 'motion/clusters.js', 'motion/thread.js'],
  'motion/attraction.js': [],
  'motion/gestures.js': ['drawn-line.js'],
  'motion/vibration.js': [],
  'motion/drift.js': ['chance.js'],
  'motion/trails.js': [],
  // (many behaviours over one set of marks; and the last touches on a frame of strokes)
  'motion/behaviors.js': [],
  'motion/finish.js': ['motion/drift.js', 'motion/frames.js'],
  // (stroke frames kept, copied and put in order; and paint carried from one to another, on the
  // wind of a change)
  'motion/frames.js': ['chance.js'],
  'motion/transition.js': [
    ...['dots.js', 'change.js', 'chance.js', 'motion/trails.js', 'motion/frames.js']
  ],
  // (coded scenes played one after another, and turned)
  'motion/playback.js': [
    ...['motion/finish.js', 'motion/frames.js', 'motion/transition.js'],
    ...['turn.js', 'filters.js']
  ]
};

test('every file of the engine has its place, and takes only from the files its place allows', () => {
  for (const name of files) {
    if (name === 'index.js') continue;
    assert.ok(name in MAY, name + ' has no place: say in this test what it may take from');
    for (const from of takenBy(name))
      assert.ok(MAY[name].includes(from), name + ' takes from ' + from + ', which it may not');
    // (and it takes from every file listed for it: a listing nothing uses would let a file
    // lean on another later, unnoticed)
    for (const from of MAY[name])
      assert.ok(takenBy(name).includes(from), name + ' is listed as taking from ' + from);
  }
  for (const name in MAY) assert.ok(files.includes(name), name + ' is named here and is not there');
});
test('nothing takes in a circle: every file takes only from files that could be read before it', () => {
  const read = new Set(),
    left = new Set(Object.keys(MAY));
  while (left.size) {
    const next = [...left].find(name => MAY[name].every(from => read.has(from)));
    assert.ok(next, 'these take from each other in a circle: ' + [...left].join(', '));
    read.add(next);
    left.delete(next);
  }
});
test('the front door gives what the files give, and makes nothing of its own', () => {
  const code = textOf('index.js')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/export \{[^}]*\} from (['"])\.\/[^'"\n]+\1;/g, '')
    .trim();
  assert.equal(code, '', 'index.js does more than hand on: ' + code.slice(0, 80));
  for (const from of takenBy('index.js')) assert.ok(files.includes(from), from + ' is not there');
});

// THE ENGINE HAS NO CLOCK AND NO CHANCE OF ITS OWN. Every layer answers from the tick it is asked
// about; chance comes from names and numbers. The machine's clock, its timers and its own chance
// are named in the engine only where this says, each for the reason beside it.
const MACHINE = /\b(Date|performance|setTimeout|setInterval|requestAnimationFrame|Math\.random)\b/g,
  ALLOWED = {
    'book.js': ['setTimeout'], // "madeBefore": the page breathes between one scene and the next
    'turn.js': ['Math.random'] // a turn's chance, unless it is told it, or told a source
  };
test("no file asks the machine the time, sets a timer, or takes the machine's chance, but where it is said", () => {
  for (const name of files) {
    const code = textOf(name)
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/\/\/[^\n]*/g, ''),
      found = [...new Set([...code.matchAll(MACHINE)].map(m => m[1]))].sort(),
      allowed = (ALLOWED[name] || []).slice().sort();
    assert.deepEqual(found, allowed, name + ' names ' + found.join(', '));
  }
});
// THE ENGINE READS NO FILE, AND STANDS ON NOTHING OF THE OLDER ENGINE. The book is handed to it;
// no file of the engine names a file of the demos, a module of node's, or the older engine.
test('the engine reads no file from outside itself: the book is handed to it', () => {
  for (const name of files) {
    const code = textOf(name)
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/\/\/[^\n]*/g, '');
    const stripped = name === 'styles.js' ? code.replace(/['"]\.\/looks\.json['"]/g, "''") : code;
    assert.doesNotMatch(stripped, /['"]node:|docs\/demos|layers\/|\.json['"]/, name + ' reads a file');
    assert.doesNotMatch(textOf(name), /particle-game\//, name + ' names the older engine');
  }
});
// WHAT COMES IN BY ANOTHER DOOR: the book's own names, and the screen's.
const DOORS = {
  'canvas.js': ['globalThis']
};
test("the book's own names are touched by no file of the engine, and the screen's only by the files that are said to", () => {
  // (a name that stands by itself: not after a dot, and not a name that is being given a value)
  // (the names the paintings' scripts leave; the older book's; and the screen's)
  const outside = [
      ...['PAINTINGS\\w*', 'BIRDS\\w*', 'BOAT_VIEWS', 'AUTUMN', 'MAPLE_TREE', 'BOOK', 'CAST'],
      ...['document', 'window', 'globalThis', 'navigator', 'fetch']
    ],
    names = new RegExp("(?<![\\w.$'])(" + outside.join('|') + ")(?![\\w$']|\\s*:)", 'g');
  for (const name of files) {
    const code = textOf(name)
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/\/\/[^\n]*/g, '')
        // (one pass for both quotes, so a quote of one kind inside the other opens nothing)
        .replace(/'(?:[^'\\\n]|\\.)*'|"(?:[^"\\\n]|\\.)*"/g, "''"),
      found = [...new Set([...code.matchAll(names)].map(m => m[1]))].sort(),
      allowed = (DOORS[name] || []).slice().sort();
    assert.deepEqual(found, allowed, name + ' reaches for ' + found.join(', '));
  }
});
