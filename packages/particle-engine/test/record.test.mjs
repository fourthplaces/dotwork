// THE RECORD TELLS THE TRUTH: rule 12 of docs/particle-consistency.md.
//   node --test packages/particle-engine/test/record.test.mjs
//
// Craig, 26 November: "Consistency is the most important part." A page of the record says
// whether it is current; and what the engine's own page (README.md) says of the engine is so.
// Written before the pages were mended.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as engine from '../src/index.js';

const docs = new URL('../../../docs/', import.meta.url),
  pages = fs.readdirSync(docs).filter(name => /^particle-.*\.md$/.test(name)),
  read = name => fs.readFileSync(new URL(name, docs), 'utf8'),
  readme = fs.readFileSync(new URL('../README.md', import.meta.url), 'utf8'),
  // A PAGE'S STATUS: said once, near its top, in one of two words.
  STATUS = /^\*\*Status: (current|history)\b/m,
  statusOf = name => {
    const said = read(name).split('\n').slice(0, 8).join('\n').match(STATUS);
    return said ? said[1] : null;
  };

test('every page of the record says, near its top, whether it is current or history', () => {
  assert.ok(pages.length > 30, 'pages looked at: ' + pages.length);
  for (const name of pages)
    assert.ok(statusOf(name), name + ' does not say "**Status: current" or "**Status: history"');
});

test('the engine\'s own page lists the pages that are current, every one and no other', () => {
  const part = readme.match(/## The record\n([\s\S]*?)(\n## |$)/);
  assert.ok(part, 'the README has no part called "The record"');
  const listed = [...part[1].matchAll(/`docs\/(particle-[a-z0-9-]+\.md)`/g)].map(m => m[1]).sort(),
    current = pages.filter(name => statusOf(name) === 'current').sort();
  assert.deepEqual(listed, current);
});

test('what the engine\'s own page shows of using it is so: every name it takes is at the front door, and every file it names is there', () => {
  const taken = [...readme.matchAll(/import \{([^}]+)\} from '\/engine\/index\.js'/g)].flatMap(m =>
    m[1].split(',').map(name => name.trim())
  );
  assert.ok(taken.length >= 4, 'names taken in the example: ' + taken.length);
  for (const name of taken)
    assert.ok(name in engine, 'the front door gives nothing called ' + name);
  const FILE = /`((?:src|test|checks|measure)\/[a-z0-9./-]+)`/g,
    named = [...readme.matchAll(FILE)].map(m => m[1]);
  assert.ok(named.length >= 5, 'files named: ' + named.length);
  for (const file of named)
    assert.ok(fs.existsSync(new URL('../' + file, import.meta.url)), 'there is no ' + file);
  // (and every command it gives is one the package has)
  const pack = fs.readFileSync(new URL('../package.json', import.meta.url), 'utf8'),
    has = JSON.parse(pack).scripts;
  for (const [, script] of readme.matchAll(/^npm run ([a-z:]+)$/gm))
    assert.ok(script in has, 'the package has no command called ' + script);
});

test('a page that is the plan, or the design, of something built is not cited by the code as "the plan"', () => {
  const src = new URL('../src/', import.meta.url);
  for (const file of fs.readdirSync(src).filter(name => name.endsWith('.js'))) {
    const code = fs.readFileSync(new URL(file, src), 'utf8');
    for (const [, page] of code.matchAll(/the plan is\s+docs\/(particle-[a-z0-9-]+\.md)/g))
      assert.equal(statusOf(page), 'current', file + ' calls ' + page + ' the plan');
  }
});
