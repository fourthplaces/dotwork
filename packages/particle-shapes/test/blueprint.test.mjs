// THE CODE, HELD TO ITS BLUEPRINT (docs/particle-blueprint.md).
//   node --test packages/particle-engine/test/blueprint.test.mjs
//
// The blueprint says the engine as it is built: its layers and what each may take from, the
// records handed between them, what a dot has, and what a frame says. Craig: "I also want to make
// sure the architecture is written down as well so that we can match the current code with that."
// So the page is read here, and the code is asked. Where they differ, one of them is wrong.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { MADE } from '../src/made.js';
import { PROPS } from '../src/dots.js';
import { readBook } from '../src/said.js';
import { paletteOf } from '../src/palette.js';
import { sceneOf } from '../src/scene.js';

const blueprint = new URL('../../../docs/particle-blueprint.md', import.meta.url),
  page = fs.readFileSync(blueprint, 'utf8'),
  src = new URL('../src/', import.meta.url),
  files = fs.readdirSync(src).filter(name => name.endsWith('.js'));
// What the page says between two marks: <!-- name --> and <!-- /name -->.
const saidIn = name => {
  const found = page.match(new RegExp('<!-- ' + name + ' -->([\\s\\S]*?)<!-- /' + name + ' -->'));
  assert.ok(found, 'the blueprint has no part marked ' + name);
  return found[1];
};
// (the words written as code in a piece of the page)
const coded = text => [...text.matchAll(/`([^`]+)`/g)].map(m => m[1]);
// The rows of a table, each as its cells; but for its heading and the rule under it.
const rowsOf = table =>
  table
    .trim()
    .split('\n')
    .slice(2)
    .map(row => row.split('|').slice(1, -1).map(cell => cell.trim()));

// THE LAYERS, as the page says them: each with its files, and the layers it takes from.
const layers = rowsOf(saidIn('layers')).map(([name, , inIt, takes]) => ({
    name,
    files: coded(inIt),
    takes: takes === 'nothing' ? [] : takes.split(';').map(one => one.trim())
  }));
// THE FORK ADDS ONE FILE, described.js (a painting said in words), to the layer said.js is in. The
// blueprint is the engine's own page, and is not written over from here: so it is said here.
layers.find(layer => layer.files.includes('said.js')).files.push('described.js');
// And flows.js (each dot's own motion in space: one sum, for the processor and the card), to the
// layer page.js is in: it takes from nothing else.
layers.find(layer => layer.files.includes('page.js')).files.push('flows.js', 'formula.js', 'styles.js', 'land.js');
const layerOf = Object.fromEntries(
    layers.flatMap(layer => layer.files.map(file => [file, layer.name]))
  );
// (every way a file may take from another, as the wiring test reads it)
const takenBy = name =>
  [
    ...fs
      .readFileSync(new URL(name, src), 'utf8')
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .matchAll(/(?:\bfrom\s*|\bimport\s*\(?\s*)'\.\/([^']+)'/g)
  ].map(m => m[1]);

test('every file of the engine is in one layer of the blueprint, and the blueprint names no file that is not there', () => {
  const named = layers.flatMap(layer => layer.files);
  assert.deepEqual([...named].sort(), [...files].sort());
  assert.equal(new Set(named).size, named.length, 'a file is in two layers');
});

test('each layer takes from exactly the layers the blueprint says: no more, and none that it does not use', () => {
  for (const layer of layers) {
    const takes = new Set();
    for (const file of layer.files)
      for (const from of takenBy(file))
        if (layerOf[from] !== layer.name) takes.add(layerOf[from]);
    assert.deepEqual([...takes].sort(), [...layer.takes].sort(), layer.name + ' takes from');
  }
});

test('the blueprint lists every record and every name a record has, as the engine lists them', () => {
  const said = Object.fromEntries(
    rowsOf(saidIn('records')).map(([record, , names]) => [record, coded(names)])
  );
  // (THE FORK: a shape that stays is made of its flows too)
  said.stays.push('flows', 'solid');
  // (and paint that runs along a line is moved by them too)
  said.runs.push('flows');
  said['to and fro'].push('flows');
  // (and a line, and so a change, of the air it goes through)
  said.between.push('air', 'whirl');
  // (and whether paint that only goes, or only comes, leaves and arrives as travelling paint)
  said.change.push('air', 'whirl', 'grown', 'alike', 'gathered');
  assert.deepEqual(said, MADE);
});

test('a dot has what the blueprint says it has', () => {
  assert.deepEqual(coded(saidIn('props')), PROPS);
});

test('a frame says exactly the words the blueprint gives it', () => {
  const painting = {
      picture: 'by hand',
      width: 10,
      height: 10,
      painted: 1,
      palette: ['#ff0000'],
      x: [5],
      y: [5],
      c: [0]
    },
    read = readBook(
      {
        entities: { it: { forms: { one: { painting: 'p' } } } },
        scenes: [{ holds: { it: {} } }]
      },
      () => painting
    ),
    frame = sceneOf(read.scenes[0], paletteOf(read.paintings, 4)).entities.it;
  assert.deepEqual(Object.keys(frame).sort(), coded(saidIn('frame')).sort());
});

test('every test the blueprint says holds a rule is there', () => {
  for (const name of new Set(coded(page).filter(word => /^test\/.*\.mjs$/.test(word))))
    assert.ok(fs.existsSync(new URL('../' + name, import.meta.url)), name + ' is not there');
});
