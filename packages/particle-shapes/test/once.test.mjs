// A NUMBER IS TYPED ONCE (docs/particle-consistency.md, rule 9).
//   node --test packages/particle-engine/test/once.test.mjs
//
// A number both workers use is said by the processor's file, and written into the card's sum from
// there; how near the card must be is said once, with the list of checks; and every page takes the
// engine by its front door. A copy typed by hand agrees only until one of them is changed.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { MIXED } from '../src/chance.js';
import { THINNEST } from '../src/shape-at.js';
import { SOONEST } from '../src/line.js';

const package_ = path.join(path.dirname(fileURLToPath(import.meta.url)), '..'),
  demos = path.join(package_, '..', '..', 'playground/demos'),
  inFolder = (folder, ending) =>
    fs
      .readdirSync(folder)
      .filter(name => name.endsWith(ending))
      .map(name => path.join(folder, name)),
  src = inFolder(path.join(package_, 'src'), '.js'),
  checks = inFolder(path.join(package_, 'checks'), '.html'),
  textOf = file => fs.readFileSync(file, 'utf8'),
  named = file => path.relative(path.join(package_, '..', '..'), file),
  // (the code of a file, without what it says to a reader)
  codeOf = file =>
    textOf(file)
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/<!--[\s\S]*?-->/g, '')
      .replace(/\/\/[^\n]*/g, '');
// EVERY WAY A NUMBER MAY BE TYPED: as it is, and in hexadecimal.
const spellings = n => [String(n), '0x' + n.toString(16)];

test("chance's numbers are typed in chance.js alone: the card and its check of chance take them from there", () => {
  for (const file of [...src, ...checks]) {
    if (path.basename(file) === 'chance.js') continue;
    const code = codeOf(file).toLowerCase();
    for (const [name, n] of Object.entries(MIXED))
      for (const spelt of spellings(n))
        assert.ok(!code.includes(spelt), named(file) + ' types ' + name + ' (' + spelt + ') again');
  }
});
test('the card is told the thinnest a stream may be, and the soonest a dot may go, by the files that say them', () => {
  // (both are a millionth: the test would need to say otherwise if either were changed)
  assert.equal(THINNEST, 1e-6);
  assert.equal(SOONEST, 1e-6);
  for (const file of src.filter(file => /card-|painter/.test(path.basename(file))))
    assert.doesNotMatch(codeOf(file), /\b1e-6\b|0\.000001\b/, named(file) + ' types a millionth');
});
test('how near the card must be is said once, with the list of checks', () => {
  for (const file of checks)
    assert.doesNotMatch(codeOf(file), /\bconst\s+(NEAR|SAME)\b/, named(file) + ' says it again');
});
test('every page takes the engine by its front door', () => {
  const pages = [
    ...checks,
    ...fs
      .readdirSync(demos, { recursive: true })
      .filter(name => name.endsWith('.html'))
      .map(name => path.join(demos, name))
  ];
  for (const file of pages)
    for (const [, taken] of codeOf(file).matchAll(/from\s*'(\/engine\/[^']*)'/g))
      assert.equal(taken, '/engine/index.js', named(file) + ' takes ' + taken);
});
