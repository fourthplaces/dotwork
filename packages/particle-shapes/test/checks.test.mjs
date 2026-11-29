// THE CARD'S CHECKS, BY ONE COMMAND (checks/run.mjs; docs/particle-architecture.md, A).
//   node --test packages/particle-engine/test/checks.test.mjs
//
// The card's sums cannot be run here: they need a graphics card, and so a browser. Each is held
// by a page that says in its title how many of its lines said yes. What can be held here is the
// one rule by which a page is judged, which the page of all checks and the command both go by.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CHECKS, NEAR, saidYes } from '../checks/list.mjs';

test('a check has said yes only if every line of it did, and it looked at something', () => {
  assert.equal(saidYes('all 15 yes: a scene on the card, checked'), true);
  assert.equal(saidYes('all 1 yes: something'), true);
  // (one line said no; in either of the two ways a page words it)
  assert.equal(saidYes('9 of 10 yes: a change on the card, checked'), false);
  assert.equal(saidYes('2 NO: the drawing, tested'), false);
  // (it looked at nothing; it has not finished; it said nothing; there was no page)
  assert.equal(saidYes('all 0 yes: nothing'), false);
  assert.equal(saidYes('A scene on the card, checked'), false);
  assert.equal(saidYes(''), false);
  assert.equal(saidYes(undefined), false);
  // (and "yes" somewhere in a title is not a yes)
  assert.equal(saidYes('not all 3 yes'), false);
});

test('every check is a page that is there, and is named once', () => {
  const pages = CHECKS.map(([page]) => page);
  assert.ok(pages.length >= 6);
  assert.equal(new Set(pages).size, pages.length);
  for (const [page, what] of CHECKS) {
    assert.match(page, /^[-\w]+\.html$/);
    assert.ok(what.length > 3, page);
  }
});
