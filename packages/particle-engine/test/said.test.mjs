// THE FLOOR: what a book may say, and what the engine does with each word (src/said.js;
// docs/particle-floor.md).
//   node --test packages/particle-engine/test/said.test.mjs
//
// Craig: "Almost like a little domain-specific language." "Instead of a thing, let's call it an
// entity." And, shown the floor's draft: "Yes, this shape". Written before the floor.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { readBook, WAITING, createShow } from '../src/index.js';
import { written, book } from './the-book.mjs';
import { recordOf } from './as-it-was.mjs';
import { heldIn } from './shared.mjs';

const said = written.book,
  asItWas = JSON.parse(readFileSync(new URL('./the-book-as-it-was.json', import.meta.url), 'utf8'));
// (the book, said again with one thing changed: "change" is given a copy to write on)
const with_ = change => {
  const copy = JSON.parse(JSON.stringify(said));
  change(copy);
  return () => readBook(copy, written.paintingNamed);
};

// THE BOOK AS IT WAS (test/the-book-as-it-was.json, written by test/as-it-was.mjs): for every
// entity on every page, how many dots it has and one number made of every one of them. It is taken
// afresh ONLY at a step that means to move a dot, and each such step is written down with how far
// (docs/particle-architecture.md). The last: so that a falling leaf can be seen, its line ends
// where it leaves the page and it has a dot count of its own. Only the five leaves changed, on
// pages 2 and 3; every other row of every page is the same to the bit. And then, 28 November: ONE
// MEASURE OF PLACE. The book's places were respelt as shares of a width, to six figures: no dot is
// more than four millionths of the page from where it was, at the start. And then, 28 November:
// A DOT'S OWN RUN GOES THROUGH WHERE IT WAS PAINTED, and the clouds go round by one. The fireflies
// and the stars that twinkle moved, each back along its run by as far as it began; the clouds'
// dots are where they were, and are named as dots that run. Nothing else changed. And then: NO
// SHAPE SAYS WHO WAS TOLD TO MOVE. Every dot has the brush nearest said, where what is carried
// had none: no dot is anywhere else, and none is drawn otherwise. And then, the same day: ONE
// STANDING IN SPACE. Ground is a painting leaned back and stretched (it was sheared), and the
// whole scene is so many times deeper at the last. Every flat thing is where it was across and
// down, to the bit; in depth it differs by its dots' own small nudge, now deeper with the scene
// (0.009 of the page at the most). Paint on ground is thick along the ground's own way out,
// and a hill rises that way: so a hill's dots are up to 0.08 of the page from where they were,
// and the river runs its line in a slightly different time. Measured against the book before.
test('the book is the book as it was: every entity has the dots it had, on every page', () => {
  const now = recordOf(book);
  let held = 0;
  now.forEach((entities, page) => {
    // (which entities there are. The order they are painted in is not held here: see the last
    // test of this file)
    const names = Object.keys(entities).sort();
    assert.deepEqual(names, Object.keys(asItWas[page]).sort(), 'page ' + (page + 1));
    for (const name in entities) {
      const where = name + ', page ' + (page + 1);
      assert.equal(entities[name].rows, asItWas[page][name].rows, where + ': how many dots');
      assert.deepEqual(entities[name].dots, asItWas[page][name].dots, where + ': its dots');
      held++;
    }
  });
  assert.equal(held, 123, 'entities held dot for dot, over the pages');
});

test('it is plain data: words and numbers, and paintings by name', () => {
  assert.deepEqual(JSON.parse(JSON.stringify(said)), said);
  for (const name in said.entities)
    for (const form of Object.values(said.entities[name].forms))
      assert.equal(typeof form.painting, 'string', name + ' names its painting');
});

test('a word that is not in the list is refused, with where it was said; and so is a name that names nothing', () => {
  assert.throws(
    with_(b => (b.entities.river.colour = 'blue')),
    /The entity river has nothing called colour/
  );
  assert.throws(
    with_(b => (b.entities.river.forms.land_river.speed = 2)),
    /The form land_river of the entity river has nothing called speed/
  );
  assert.throws(
    with_(b => (b.scenes[4].holds.river.deep = 1)),
    /river, in scene 5 has nothing called deep/
  );
  assert.throws(
    with_(b => (b.scenes[4].light = 1)),
    /Scene 5 has nothing called light/
  );
  assert.throws(
    with_(b => (b.scenes[4].holds.river.as = 'frozen')),
    /The entity river has no form called frozen/
  );
  assert.throws(
    with_(b => (b.scenes[4].holds.boat.on = 'lake')),
    /boat, in scene 5, stands on lake, which the scene does not hold/
  );
  assert.throws(
    with_(b => (b.scenes[4].holds.cloud = { at: [0, 0] })),
    /Scene 5 holds cloud, which is no entity of the book: it must say "of"/
  );
  assert.throws(
    with_(b => (b.entities.river.forms.land_river.painting = 'land.lake')),
    /no painting called land.lake/
  );
});

test('a word the engine does not yet keep is not passed over: the book says which they are, and where each was said', () => {
  const waiting = book.waiting;
  assert.deepEqual([...new Set(waiting.map(one => one.word))].sort(), Object.keys(WAITING).sort());
  for (const one of waiting) {
    assert.ok(WAITING[one.word], one.word);
    assert.equal(one.for, WAITING[one.word]);
    assert.match(one.where, /[Ss]cene \d+|^The entity /);
  }
  const handed = waiting.filter(one => one.word === 'paintFrom').map(one => one.where);
  assert.ok(handed.includes('mountain, in scene 5'), 'the mountain, which was to take paint');
});

// A falling leaf is strung out along its line (Craig: "the trail should be following the direction
// of the leaves"). Paint before the start of a line is not on it, and stays: so a leaf's line must
// begin before all of its paint. Measured when it began at the leaf's middle: of a leaf's three
// dots, two stayed for ever where it began, and one fell.
test('in the book, a thing strung out along its line is wholly on it: no dot of a falling leaf stays behind', () => {
  let leaves = 0;
  for (const page of [1, 2])
    for (const held of heldIn(book.picture(page))) {
      if (!/^leaf_/.test(held.entity)) continue;
      assert.match(held.shape, /~/, held.shape + ' on page ' + (page + 1) + ' is not on its line');
      leaves++;
    }
  assert.equal(leaves, 10, 'five leaves, on each of two pages');
});

test('which dot is the same dot is said by the book: an entity in the same form of itself has the same dots, wherever it is and however big', () => {
  // (the gull glides on both pages, in another place and at another size)
  const turn = createShow(book, { page: 4, chance: 5 }).tap(5, 10),
    c = turn.change,
    her = heldIn(book.picture(5)).find(held => held.entity === 'her'),
    first = her.first,
    kinds = {};
  for (let i = 0; i < c.n; i++)
    if (c.toRow[i] >= first && c.toRow[i] < first + her.points)
      kinds[c.kindOf(i)] = (kinds[c.kindOf(i)] || 0) + 1;
  assert.deepEqual(kinds, { same: her.points });
});

test('in the book, what makes way is painted before what it makes way for, and what stands on another after it: on every page', () => {
  let ties = 0;
  said.scenes.forEach((scene, page) => {
    const order = [...new Set(heldIn(book.picture(page)).map(held => held.entity))],
      at = name => order.indexOf(name);
    for (const [name, placed] of Object.entries(scene.holds)) {
      const where = name + ', page ' + (page + 1);
      if (placed.under) assert.ok(at(name) < at(placed.under), where + ' makes way'), ties++;
      if (placed.on) assert.ok(at(name) > at(placed.on), where + ' stands on'), ties++;
    }
  });
  assert.equal(ties, 24, 'ties looked at');
});

