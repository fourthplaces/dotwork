// ONE HOLDER (docs/particle-consistency.md, rule 1).
//   node --test packages/particle-engine/test/holder.test.mjs
//
// Everything that holds dots says the same things the same way: rows are counted one way; the same
// tick is worked out once; a line has one sum and says what it is made of; and a change's record
// says its tap and its length, and nothing else of when.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { readInNode } from '../../../playground/demos/book/read.js';
import * as door from '../src/index.js';
import { bookOf, dots, thingsOf, change, lineOf } from '../src/index.js';
import { sameAt } from '../src/dots.js';
import { overAt } from '../src/change-at.js';
import { still, through, between } from './shared.mjs';

const folder = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'src'),
  files = fs.readdirSync(folder).filter(name => name.endsWith('.js')),
  // (the code of a file, without what it says to a reader)
  codeOf = name =>
    fs
      .readFileSync(path.join(folder, name), 'utf8')
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/\/\/[^\n]*/g, ''),
  written = await readInNode(),
  book = bookOf(written, { rate: 120, budget: 4000 }),
  // (a thing, and how many times it was asked about a tick)
  counted = thing => {
    const asked = { at: 0 },
      seen = Object.create(thing, {
        at: {
          value(tick) {
            asked.at++;
            return thing.at(tick);
          }
        }
      });
    return { asked, thing: seen };
  },
  some = (n, x) => {
    const d = dots(n);
    d.x.fill(x);
    d.seen.fill(1);
    return d;
  };

test('rows are counted one way: the row the first row of each part is in is a list, by which part, counted from 0', () => {
  for (let n = 0; n < book.count; n++) {
    const page = book.picture(n);
    let row = 0;
    page.made.things.forEach((picture, k) => {
      assert.equal(page.made.firstRow[k], row, 'page ' + n + ', thing ' + k);
      row += picture.n;
      const who = picture.made.top.who();
      let place = 0;
      who.forEach((one, at) => {
        assert.equal(one.id, at, 'a holding is numbered from 0');
        assert.equal(picture.made.firstRow[one.id], place);
        place += one.points;
      });
      assert.equal(picture.made.firstRow.length, who.length);
    });
  }
  // (and nobody works the first rows out again from the record)
  for (const name of files)
    assert.doesNotMatch(codeOf(name), /firstRow\(/, name + ' asks for a first row by a function');
});

test('same tick, same answer: asked about a tick again, a thing gives the rows it gave and works nothing out; turned, it works it out again', () => {
  let worked = 0,
    told = 0;
  const at = sameAt(
    tick => {
      worked++;
      return { tick };
    },
    () => told
  );
  const first = at(5);
  assert.equal(at(5), first);
  assert.equal(worked, 1);
  assert.notEqual(at(6), first);
  told++;
  at(6);
  assert.equal(worked, 3, 'retold, it is worked out again at the same tick');
  // (every holder uses it: a page, a line, a change each ask what they are made of once a tick)
  const a = counted(book.picture(7)),
    b = counted(book.picture(8)),
    holders = {
      'a thing made of things': thingsOf([a.thing, b.thing]),
      'a line': between(a.thing, a.thing, { ticks: 10 }, 0)
    };
  for (const [what, holder] of Object.entries(holders)) {
    a.asked.at = 0;
    const rows = holder.at(3);
    const once = a.asked.at;
    assert.ok(once > 0, what);
    assert.equal(holder.at(3), rows, what);
    assert.equal(a.asked.at, once, what + ' asked its part about the same tick again');
  }
  const turn = change(a.thing, b.thing, { ticks: 60, chance: 4 }, 0);
  a.asked.at = b.asked.at = 0;
  const rows = turn.at(20);
  const [p, q] = [a.asked.at, b.asked.at];
  assert.equal(turn.at(20), rows);
  assert.deepEqual([a.asked.at, b.asked.at], [p, q], 'a change asked its scenes again');
  // (and a knob turned is heard at the same tick: its brush, and a picture's motion)
  const was = Float32Array.from(rows.brush);
  turn.set('brush', 77);
  assert.notDeepEqual(Float32Array.from(turn.at(20).brush), was, 'its brush, turned, unheard');
  const page = book.picture(8),
    before = Float32Array.from(page.at(40).x);
  book.set('motion', 3);
  assert.notDeepEqual(Float32Array.from(page.at(40).x), before, 'the motion turned, unheard');
  book.set('motion', 1);
  assert.deepEqual(Float32Array.from(page.at(40).x), before);
});

test('a line fits: the engine has one maker of it, with one sum for where its dots are and where they were; and it says what it is made of', () => {
  for (const name of ['through', 'between', 'still'])
    assert.ok(!(name in door), 'the engine still hands on ' + name);
  assert.equal(door.lineOf, lineOf);
  const A = some(6, -1),
    B = some(6, 1),
    line = through(still(A), still(B), { ticks: 20, ease: 'linear', wait: 2 }, 0, {
      x: [Float32Array.from([0, 0.5, 0, -0.5, 0, 0.25])]
    });
  assert.deepEqual(Object.keys(line.made).sort(), ['air', 'asides', 'began', 'ends', 'whirl']);
  assert.equal(line.made.began, 0);
  // (where a dot was no time ago is where it is: the two questions are one sum)
  const none = new Float32Array(6),
    back = new Float32Array(6).fill(3);
  for (const tick of [0, 5, 11, 30]) {
    const now = Float32Array.from(line.at(tick).x),
      was = line.was(tick, none);
    assert.notEqual(was.x, line.at(tick).x, 'where its dots were is in rows of its own');
    assert.deepEqual(Float32Array.from(was.x), now, 'tick ' + tick);
    // (and so many ticks ago, where it was at that tick: its ends stand still, its way is its own)
    assert.deepEqual(
      Float32Array.from(line.was(tick, back).x),
      Float32Array.from(line.at(tick - 3).x),
      'three ticks before tick ' + tick
    );
  }
  // (dots that stand still say where they were in rows of their own, not the rows "at" gives)
  const end = still(A);
  assert.notEqual(end.was(0, none).x, end.at(0).x);
  // (the sum is written once: one place in the engine goes from one end toward the other)
  const sums = codeOf('line.js').match(/\+ \(pb\[i\] - pa\[i\]\) \* s/g) || [];
  assert.equal(sums.length, 1);
});

test("a change's record says its tap and how long it lasts, and nothing else of when: what it says of them is the record's", () => {
  const turn = change(book.picture(7), book.picture(8), { ticks: 90, chance: 4 }, 12),
    { made } = turn;
  assert.equal(made.tap, 12);
  assert.equal(made.lasts, 90);
  for (const gone of ['over', 'ticks']) assert.ok(!(gone in made), 'its record still says ' + gone);
  assert.equal(turn.began, made.tap);
  assert.equal(turn.lasts, made.lasts);
  assert.equal(overAt(made), 102);
  assert.equal(turn.done(101), false);
  assert.equal(turn.done(102), true);
  // (the tick every dot has arrived by is one sum, in change-at.js: the card takes it from there)
  for (const name of files) {
    if (name === 'change-at.js') continue;
    assert.doesNotMatch(codeOf(name), /tap \+ \w*\.?lasts/, name + ' sums the tap and the length');
  }
});
