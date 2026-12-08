import assert from 'node:assert/strict';
import test from 'node:test';
import { parseDotworkDeepLink } from '../src/machine/deepLink.ts';

test('parseDotworkDeepLink accepts canonical dotwork://session/<id> links and rejects malformed ones', () => {
  const withParams = parseDotworkDeepLink(
    'dotwork://session/sess_01?file=app.pc&node=HeroCard&select=1',
  );
  assert.deepEqual(withParams, {
    url: 'dotwork://session/sess_01?file=app.pc&node=HeroCard&select=1',
    sessionId: 'sess_01',
    hasTargetParams: true,
  });

  const bare = parseDotworkDeepLink('DOTWORK://SESSION/abc-123.v2');
  assert.deepEqual(bare, {
    url: 'dotwork://session/abc-123.v2',
    sessionId: 'abc-123.v2',
    hasTargetParams: false,
  });

  const withHash = parseDotworkDeepLink('dotwork://session/s9#layer=Header');
  assert.deepEqual(withHash, {
    url: 'dotwork://session/s9#layer=Header',
    sessionId: 's9',
    hasTargetParams: true,
  });

  assert.equal(parseDotworkDeepLink('https://example.com/session/1'), null);
  assert.equal(parseDotworkDeepLink('dotwork://session/'), null);
  assert.equal(parseDotworkDeepLink('dotwork://session/../etc'), null);
  assert.equal(parseDotworkDeepLink('dotwork://session/a/b'), null);
  assert.equal(parseDotworkDeepLink('dotwork://session/ok\nnewline'), null);
  assert.equal(parseDotworkDeepLink('dotwork://session/bad%20space'), null);
});
