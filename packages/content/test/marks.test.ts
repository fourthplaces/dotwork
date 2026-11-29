// Marks in the text:  pnpm test
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { animsIn, isRead, lineOf, mark, markWords, pictureLine, pictureOf, pieces, plain, rabbitOf, unmark, whereIs } from '../src/index.ts';

test('a line is read out of its marks: links, animations, both on the same words', () => {
  assert.deepEqual(pieces('I call this [Floating Leaf](~mk-7f2a).'), [{ text: 'I call this ' }, { text: 'Floating Leaf', anim: 'mk-7f2a' }, { text: '.' }]);
  assert.deepEqual(pieces('See [the next chapter](/sample-stories).')[1], { text: 'the next chapter', to: '/sample-stories' });
  assert.deepEqual(pieces('[Floating Leaf](/mind ~mk-7f2a)')[0], { text: 'Floating Leaf', to: '/mind', anim: 'mk-7f2a' });
  assert.deepEqual(pieces('[Floating Leaf](~mk-7f2a /mind)')[0], { text: 'Floating Leaf', to: '/mind', anim: 'mk-7f2a' });      // in either order
  assert.deepEqual(pieces('[x](~!!)')[0], { text: 'x' });                                                                        // not an id: no animation
  // marking never changes the words as they are read
  for (const line of ['I call this [Floating Leaf](~mk-7f2a).', '[Floating Leaf](/mind ~mk-7f2a), [we](~mk-0002) still stay.', 'Plain.']) assert.equal(plain(line), line.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1'));
  for (const line of ['I call this [Floating Leaf](~mk-7f2a).', '[Floating Leaf](/mind ~mk-7f2a)', 'See [this](https://example.com/a?b=1).', 'Plain.']) assert.equal(lineOf(pieces(line)), line);
});

test('two kinds of line are a mark and nothing else, and are not read', () => {
  assert.deepEqual([pictureOf('[picture](~mk-91bc)'), pictureOf(' [picture]( ~mk-91bc ) '), pictureOf('A [picture](~mk-91bc) here'), pictureOf('[picture](/x)')], ['mk-91bc', 'mk-91bc', null, null]);
  assert.equal(pictureLine('mk-91bc'), '[picture](~mk-91bc)');
  assert.deepEqual([isRead('We still stay.'), isRead('[picture](~mk-91bc)'), isRead('[rabbit](/collections)')], [true, false, false]);
  assert.equal(rabbitOf('[rabbit](/collections)'), '/collections');
});

test('putting a mark on words keeps what else is marked there, and joins up with itself', () => {
  const line = 'I like to call this place Floating Leaf.';
  const once = mark(line, 26, 39, 'mk-0001');
  assert.equal(once, 'I like to call this place [Floating Leaf](~mk-0001).');
  assert.equal(mark(once, 26, 39, 'mk-0001'), once);                                           // again changes nothing
  assert.equal(mark(once, 26, 39, null), line);                                                // and it comes off cleanly
  assert.equal(mark(once, 35, 39, 'mk-0002'), 'I like to call this place [Floating ](~mk-0001)[Leaf](~mk-0002).');   // words carry one animation: the new one takes those it covers
  const linked = 'I like to call [this place](/x) Floating Leaf.';
  assert.equal(mark(linked, 20, 34, 'mk-0001'), 'I like to call [this ](/x)[place](/x ~mk-0001)[ Floating](~mk-0001) Leaf.');   // across a link's edge: the link stays as it was
  assert.equal(plain(mark(linked, 20, 34, 'mk-0001')), plain(linked));
  assert.equal(markWords(line, 'Floating  Leaf', 'mk-0001'), once);
  assert.equal(markWords(line, 'not here', 'mk-0001'), null);
  assert.equal(mark('[picture](~mk-91bc)', 0, 4, 'mk-0001'), '[picture](~mk-91bc)');           // a picture's line has no words to mark
});

test('which animations a page refers to, where each is, and taking one off', () => {
  const lines = ['Title', 'I call this [Floating Leaf](~mk-0001).', '[picture](~mk-0002)', '[rabbit](/collections)', 'We [never](~mk-0003) [left](~mk-0001).'];
  assert.deepEqual(animsIn(lines), ['mk-0001', 'mk-0002', 'mk-0003']);
  assert.deepEqual([whereIs(lines, 'mk-0001'), whereIs(lines, 'mk-0002'), whereIs(lines, 'mk-9999')], [{ line: 1, words: 'Floating Leaf' }, { line: 2, words: null }, null]);
  assert.deepEqual(unmark(lines, 'mk-0001'), ['Title', 'I call this Floating Leaf.', '[picture](~mk-0002)', '[rabbit](/collections)', 'We [never](~mk-0003) left.']);
  assert.deepEqual(unmark(lines, 'mk-0002').length, 4);
});
