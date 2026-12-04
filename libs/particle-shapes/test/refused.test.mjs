// WHAT THE CARD REFUSES IS LISTED, AND NOTHING ELSE IS REFUSED. The list is checks/list.mjs,
// REFUSED; a page provokes each (checks/card-scene-test.html). Here: every refusal written in
// the card's files is one of the list, and every one of the list is written in them.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { REFUSED, OF_THE_DEVICE } from '../checks/list.mjs';

const SRC = new URL('../src/', import.meta.url),
  files = readdirSync(SRC).filter(name => /^(card.*|sheets)\.js$/.test(name)),
  text = files.map(name => readFileSync(new URL(name, SRC), 'utf8')).join('\n'),
  every = text.match(/throw new Error\(/g).length,
  worded = [...text.matchAll(/throw new Error\(\s*(?:[\w.]+ \+ )?'([^']*)'/g)].map(m => m[1]),
  // (a sum of the card's own that the device will not put together: the device's words, not ours)
  ofTheDevice = text.match(/throw new Error\(gl\.get(Shader|Program)InfoLog/g).length;

test('every refusal in the card\'s files is one of the list, and each of the list is there', () => {
  assert.equal(worded.length + ofTheDevice, every, 'a refusal is worded in a way not read here');
  for (const words of worded) {
    const which = REFUSED.filter(([, , says]) => says.test(words));
    assert.equal(which.length, 1, 'not listed once: ' + words);
  }
  for (const [name, what, says] of REFUSED)
    assert.ok(worded.some(words => says.test(words)), name + ' is listed and not refused: ' + what);
});

test('each of the list is provoked by the page, but what is a device\'s own', () => {
  const page = readFileSync(new URL('../checks/card-scene-test.html', import.meta.url), 'utf8'),
    block = page.slice(page.indexOf('provoked = {'));
  assert.ok(block.length > 100, 'the page has what provokes them');
  for (const [name] of REFUSED)
    assert.equal(
      new RegExp('\\n      ' + name + ': \\[').test(block),
      !OF_THE_DEVICE.includes(name),
      name
    );
});
