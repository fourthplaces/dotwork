// THE NEAREST SAID HOLDS (docs/particle-consistency.md, rule 6): for every word that carries.
//   node --test packages/particle-engine/test/nearest-said.test.mjs
//
// One chain: the book, the page, what holds a thing, the thing itself, its form, its line; and
// then the use of it in a scene, which is nearest. And a use of a thing may say anything its
// form says of how it looks and moves. Craig, 27 November: "When we define movement of a boat
// or of a bird, we can also modify that per scene."
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookOf } from '../src/index.js';
import { readBook } from '../src/said.js';
import { readInNode } from '../../../docs/demos/book/read.js';
import { heldIn } from './shared.mjs';

const RATE = 120,
  written = await readInNode(),
  LAND = 3, // (the page with the river, the meadow and the hills, counted from 0)
  // (THE BOOK, SAYING NO BRUSH ANYWHERE, and then whatever a test has it say)
  noBrushSaid = said => {
    delete said.brush;
    for (const scene of said.scenes) delete scene.brush;
    for (const entity of Object.values(said.entities)) {
      delete entity.brush;
      for (const form of Object.values(entity.forms)) {
        delete form.brush;
        for (const arrow of form.arrows || []) delete arrow.brush;
      }
    }
    return said;
  },
  saying = say => {
    const said = noBrushSaid(structuredClone(written.book));
    say(said);
    return said;
  },
  bookWith = say => bookOf({ ...written, book: saying(say) }, { rate: RATE, budget: 12000 }),
  readWith = say => readBook(saying(say), written.paintingNamed),
  // (the brush, in seconds, of each shape a page holds, by its shape's name)
  brushesOn = (book, page) => {
    const out = {};
    for (const held of heldIn(book.picture(page))) out[held.shape] = held.made.brush;
    return out;
  },
  river = said => said.scenes[LAND].holds.river,
  riverForm = said => said.entities.river.forms.land_river,
  heldAs = (read, page, name) => read.scenes[page].holds.find(one => one.name === name);

test('a brush said where a thing stands is nearest of all: over its line, its form, its entity, the page and the book; and only there', () => {
  const book = bookWith(said => {
    said.brush = 0.9;
    said.scenes[LAND].brush = 0.8;
    said.entities.river.brush = 0.7;
    riverForm(said).brush = 0.6;
    riverForm(said).arrows[0].brush = 0.5;
    river(said).brush = 0.15;
  });
  assert.equal(brushesOn(book, LAND)['river~1'], 0.15);
  // (another page that holds the river and says nothing there: its line's own)
  const other = written.book.scenes.findIndex((scene, n) => n !== LAND && scene.holds.river);
  assert.ok(other >= 0, 'the book holds the river on another page');
  assert.equal(brushesOn(book, other)['river~1'], 0.5);
  // (and a brush of none, said there, is said)
  const none = bookWith(said => {
    riverForm(said).arrows[0].brush = 0.5;
    river(said).brush = 0;
  });
  assert.equal(brushesOn(none, LAND)['river~1'], 0);
});

test('what holds a thing hands its brush down to it: nearer than the page, and not as near as what the thing says of itself', () => {
  // (a speck of fireflies, held by the river on the land page)
  const withSpeck = more => said => {
      river(said).children = { speck: { of: 'fireflies', size: 0.2 } };
      said.scenes[LAND].brush = 0.8;
      more(said);
    },
    speck = say => brushesOn(bookWith(withSpeck(say)), LAND).speck;
  assert.equal(speck(() => {}), 0.8, 'nothing nearer said: the page');
  assert.equal(
    speck(said => (said.entities.river.brush = 0.7)),
    0.7,
    'the entity of what holds it'
  );
  assert.equal(
    speck(said => {
      said.entities.river.brush = 0.7;
      river(said).brush = 0.6;
    }),
    0.6,
    'what holds it, where that stands'
  );
  assert.equal(
    speck(said => {
      river(said).brush = 0.6;
      said.entities.fireflies.brush = 0.3;
    }),
    0.3,
    'its own entity is nearer'
  );
  assert.equal(
    speck(said => {
      said.entities.fireflies.brush = 0.3;
      river(said).children.speck.brush = 0.2;
    }),
    0.2,
    'and what it says where it stands, nearest'
  );
});

test('a use of a thing may say anything its form says of how it looks and moves: it holds there, over its form, and nowhere else', () => {
  const runs = { by: [0, -0.1], speed: 0.2 },
    body = { shape: 'disc', size: 0.3, thick: 0.1 },
    read = readWith(said =>
      Object.assign(river(said), { stroke: 1, runs, body, density: 5, dots: 300 })
    ),
    here = heldAs(read, LAND, 'river'),
    other = written.book.scenes.findIndex((scene, n) => n !== LAND && scene.holds.river),
    there = heldAs(read, other, 'river'),
    form = riverForm(written.book);
  assert.equal(here.stroke, 1);
  assert.deepEqual(here.runs, { ...runs, round: undefined });
  assert.deepEqual(here.body, body);
  assert.equal(here.density, 5);
  assert.equal(here.dots, 300);
  // (what it does not say there is its form's)
  assert.equal(here.arrows.length, form.arrows.length);
  // (and on the other page all of it is its form's)
  assert.equal(there.stroke, form.stroke ?? 0);
  assert.equal(there.runs, undefined);
  assert.equal(there.body, form.body);
  assert.equal(there.dots, written.book.entities.river.dots);
});

test('a list said where a thing stands takes the place of its form\'s: a river told no arrows there has no paint on a line there, and has it elsewhere', () => {
  const book = bookWith(said => (river(said).arrows = [])),
    other = written.book.scenes.findIndex((scene, n) => n !== LAND && scene.holds.river);
  assert.equal('river~1' in brushesOn(book, LAND), false, 'no line there');
  assert.equal('river' in brushesOn(book, LAND), true, 'all of it stays');
  assert.equal('river~1' in brushesOn(book, other), true, 'its line, elsewhere');
  // (and one arrow said there is the only one)
  const [arrow] = riverForm(written.book).arrows,
    one = readWith(said => (river(said).arrows = [{ ...arrow, speed: 0.5 }]));
  assert.equal(heldAs(one, LAND, 'river').arrows.length, 1);
  assert.equal(heldAs(one, LAND, 'river').arrows[0].speed, 0.5);
});

test('what a thing says where it stands is looked over as its form\'s is, and refused with where; its painting is not a word it may say there', () => {
  const refused = (more, how) =>
    assert.throws(() => readWith(said => Object.assign(river(said), more)), how);
  refused({ brush: -1 }, /river, in scene 4.*brush/);
  refused({ runs: { by: [0, 0], speed: 1, round: true } }, /river, in scene 4.*how far/);
  refused({ runs: { far: 1 } }, /nothing called far/);
  refused({ body: { shape: 'cube' } }, /river, in scene 4.*body of the shape cube/);
  refused({ dots: 1.5 }, /river, in scene 4.*dots/);
  refused({ swing: { angle: 1 } }, /river, in scene 4/);
  refused({ painting: 'land.river' }, /river, in scene 4 has nothing called painting/);
  refused({ only: 'water' }, /river, in scene 4 has nothing called only/);
});

test('a scene says the move to it in one word, "change": how long, and by which kind of river; a river the engine has not is refused, and "wind" is no word', () => {
  const read = say => readBook(saying(say), written.paintingNamed).scenes[LAND],
    turned = read(said => (said.scenes[LAND].change = { duration: 2, river: 'swirl' }));
  assert.equal(turned.change.duration, 2);
  assert.equal(turned.change.river, 'swirl');
  const none = read(said => delete said.scenes[LAND].change);
  assert.equal(none.change.duration, undefined);
  assert.equal(none.change.river, undefined);
  const no = (say, why) => assert.throws(() => read(say), why);
  no(said => (said.scenes[LAND].change = { river: 'gale' }), /Scene 4.*gale/);
  no(said => (said.scenes[LAND].change = { wind: 1 }), /nothing called wind/);
  assert.throws(() => read(said => (said.scenes[LAND].wind = 'rising')), /nothing called wind/);
  no(said => (said.scenes[LAND].turn = { duration: 2 }), /nothing called turn/);
  assert.throws(() => read(said => (said.scenes[LAND].duration = 3)), /nothing called duration/);
});

test('a palette override follows nearest-said: hold wins over form, form wins over painting, and invalid colours are refused', () => {
  const formPal = ['#112233', '#224466', '#336699', '#4488cc', '#55aaff'];
  const holdPal = ['#cc2244', '#ee4466', '#ff6688', '#ff99aa', '#ffccd5'];
  const book = bookWith(said => {
    riverForm(said).palette = formPal;
    river(said).palette = holdPal;
  });
  const other = written.book.scenes.findIndex((scene, n) => n !== LAND && scene.holds.river);
  assert.ok(other >= 0, 'the book holds the river on another page');

  const avgRed = pageIdx => {
    const pic = book.picture(pageIdx);
    const thing = pic.made.things.find(t => t.made.top.who().some(w => w.shape.startsWith('river')));
    const dots = thing.at(0);
    let sum = 0, count = 0;
    for (let i = 0; i < dots.n; i++) {
      if (dots.id[i] >= 0) { sum += dots.r[i]; count++; }
    }
    return sum / count;
  };

  // On LAND, the hold's crimson-pink palette overrides the form's blue palette;
  // on the other page, the form's blue palette overrides the painting's default.
  const redLand = avgRed(LAND);
  const redOther = avgRed(other);
  assert.ok(redLand > 190, `expected hold crimson palette on LAND (avgR=${redLand})`);
  assert.ok(redOther < 90, `expected form blue palette on other page (avgR=${redOther})`);

  assert.throws(
    () => readWith(said => (river(said).palette = ['not-a-hex'])),
    /palette as #rrggbb colours/
  );
  assert.throws(
    () => readWith(said => (riverForm(said).palette = [])),
    /palette as #rrggbb colours/
  );
});
