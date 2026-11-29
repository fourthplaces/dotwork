// THE NEW ENGINE CAN BE READ.
//   node --test packages/particle-engine/test/layout.test.mjs
//
// Craig: "I want to make sure that everything is nice and clean, everything is
// tightened up, everything is as a developer would design for ergonomics." Its files were laid out
// one thing to a line: 105 of their lines had been over 200 characters wide, and the longest 518.
// Its tests were laid out after them: 289 of their lines had been over 200 wide.
// Nothing in the project lays them out, so this holds it: a wide line fails here.
//   Laid out with Prettier 3 (lines of 100, single quotes, no brackets round one argument, no
//   trailing commas). A line of code may run a little over where it holds one long sentence in
//   quotes; an opening comment was written wider; and a test's name is one sentence on one line,
//   however long.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const package_ = path.join(path.dirname(fileURLToPath(import.meta.url)), '..'),
  demos = path.join(package_, '..', '..', 'playground/demos');
// (every file of the engine, its tests and the scripts that measure it: whatever is in the folder)
const inFolder = (folder, ending) =>
  fs
    .readdirSync(path.join(package_, folder))
    .filter(name => name.endsWith(ending))
    .map(name => path.join(package_, folder, name));
const engine = inFolder('src', '.js'),
  tests = inFolder('test', '.mjs'),
  measures = inFolder('measure', '.mjs'),
  // (its pages, and the panel two of them use: everything in their folder; and the card's checks,
  // which live with the engine)
  pages = [
    ...fs
      .readdirSync(path.join(demos, 'transition-room'))
      .map(name => path.join(demos, 'transition-room', name)),
    ...inFolder('checks', '.html'),
    ...inFolder('checks', '.mjs')
  ];
const named = file => path.relative(path.join(package_, '..', '..'), file);
const linesOf = file => fs.readFileSync(file, 'utf8').split('\n');
// (the comment a file opens with: up to the first line that closes it)
const opening = lines => {
  const end = lines.findIndex(l => l.includes('*/') || l.includes('-->'));
  return end < 0 ? 0 : end + 1;
};

const wide = (file, most, lines = linesOf(file), from = 0) =>
  lines.slice(from).forEach((line, n) =>
    assert.ok(
      line.length <= most || /^\s*test\(/.test(line),
      named(file) + ', line ' + (from + n + 1) + ' is ' + line.length + ' wide'
    )
  );

test('no line of the engine, or of its pages, is over 131 characters wide', () => {
  for (const file of [...engine, ...pages]) wide(file, 131);
});
test('past the comment a file opens with, no line of the engine is over 120', () => {
  for (const file of engine) {
    const lines = linesOf(file);
    wide(file, 120, lines, opening(lines));
  }
});
test('and hardly any is over 100: a long sentence in quotes, or in a comment set among the code', () => {
  for (const file of engine) {
    const lines = linesOf(file),
      many = lines.slice(opening(lines)).filter(l => l.length > 100).length;
    assert.ok(many <= 6, named(file) + ' has ' + many + ' lines over 100 past its opening comment');
  }
});
test("the engine's tests and its measuring scripts can be read too: no line over 100 but a test's name", () => {
  for (const file of [...tests, ...measures]) wide(file, 100);
});
