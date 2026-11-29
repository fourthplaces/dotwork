// THE BOOK'S COLOURS (src/palette.js): one palette for all its scenes.
//   node --test packages/particle-engine/test/palette.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { paletteOf } from '../src/palette.js';
import { readBook } from '../src/index.js';
import { readInNode } from '../../../playground/demos/book/read.js';

const reds = ['#ff0000', '#f00000', '#e00808'],
  blues = ['#0000ff', '#0808f0'],
  // (some paintings: a painting brings its colours)
  scenes = [{ palette: reds }, { palette: blues }, { palette: ['#00ff00'] }];

test('it has as many colours as are asked for, or as many as are painted if those are fewer; and every painted colour goes by one of them', () => {
  const three = paletteOf(scenes, 3),
    many = paletteOf(scenes, 40);
  assert.equal(Object.keys(three.universe).length, 3);
  assert.equal(Object.keys(many.universe).length, 6, 'six colours are painted');
  for (const text of [...reds, ...blues, '#00ff00'])
    assert.ok(three.names.get(text) in three.universe, text + ' goes by no colour');
  for (const { rgb } of Object.values(three.universe))
    assert.ok(rgb.length === 3 && rgb.every(v => Number.isInteger(v) && v >= 0 && v <= 255));
});

test('painted colours that are alike go by one shared colour, which is in the middle of them', () => {
  const { names, universe } = paletteOf(scenes, 3),
    red = names.get('#ff0000');
  assert.ok(reds.every(text => names.get(text) === red), 'the reds go by more than one colour');
  assert.ok(blues.every(text => names.get(text) === names.get('#0000ff')));
  assert.equal(new Set([red, names.get('#0000ff'), names.get('#00ff00')]).size, 3);
  assert.deepEqual(universe[red].rgb, [Math.round((255 + 240 + 224) / 3), 3, 3]);
});

test('green counts most to the eye: of two colours as far from a third in number, the one that differs in green is kept apart', () => {
  // (grey; grey with more red; grey with as much more green)
  const { names } = paletteOf([{ palette: ['#808080', '#a08080', '#80a080'] }], 2);
  assert.equal(names.get('#a08080'), names.get('#808080'), 'more red goes with the grey');
  assert.notEqual(names.get('#80a080'), names.get('#808080'), 'more green does not');
});

test('the same paintings, the same palette: the book has 64 colours, and made again they are the same; and every form of every entity it shows brings its colours', async () => {
  const written = await readInNode(),
    { paintings } = readBook(written.book, written.paintingNamed),
    one = paletteOf(paintings, 64),
    again = paletteOf(paintings, 64);
  // (the gull is shown as four of her five forms: the fifth's colours are the book's too)
  assert.ok(paintings.includes(written.paintingNamed('bird.starry')));
  for (const form of Object.values(written.book.entities.her.forms))
    assert.ok(paintings.includes(written.paintingNamed(form.painting)), form.painting);
  assert.equal(Object.keys(one.universe).length, 64);
  assert.deepEqual(one.universe, again.universe);
  assert.deepEqual([...one.names], [...again.names]);
});
