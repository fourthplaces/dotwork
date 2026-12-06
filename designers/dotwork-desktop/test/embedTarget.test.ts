import { test } from 'node:test';
import assert from 'node:assert/strict';
import { postContext, readEmbedTarget } from '../src/embedTarget.ts';

test('a plain page keeps chat and talks to the default server', () => {
  const t = readEmbedTarget('?session=s1', 'http://127.0.0.1:1420', '/embed.html');
  assert.equal(t.server, 'http://127.0.0.1:8651');
  assert.equal(t.sessionId, 's1');
  assert.equal(t.hideChat, false);
  assert.equal(t.hostHandler, null);
  assert.equal(t.layout, 'slim');
});

test('an embedding host hides chat and names its message handler', () => {
  const t = readEmbedTarget('?embed=someHost&session=node-3&layout=full', 'http://127.0.0.1:8651', '/studio/embed.html');
  assert.equal(t.server, 'http://127.0.0.1:8651');
  assert.equal(t.hideChat, true);
  assert.equal(t.hostHandler, 'someHost');
  assert.equal(t.layout, 'full');
  assert.equal(readEmbedTarget('?chat=hidden', 'x', '/').hideChat, true);
  assert.equal(readEmbedTarget('?embed=bad name!', 'x', '/').hostHandler, null);
  assert.equal(readEmbedTarget('?server=http://127.0.0.1:9000/', 'x', '/').server, 'http://127.0.0.1:9000');
});

test('selections reach the named handler and a parent frame, and nothing else', () => {
  const got: unknown[] = [];
  const parent = { postMessage: (m: unknown) => got.push(['parent', m]) };
  const win = {
    webkit: { messageHandlers: { someHost: { postMessage: (m: unknown) => got.push(['host', m]) } } },
    parent,
  } as unknown as Window;
  postContext(readEmbedTarget('?embed=someHost', 'x', '/'), 'Button', { entityId: 'e1' }, win);
  assert.deepEqual(got, [
    ['host', { type: 'context', label: 'Button', data: { entityId: 'e1' } }],
    ['parent', { source: 'dotwork', type: 'context', label: 'Button', data: { entityId: 'e1' } }],
  ]);
  const alone = { parent: undefined } as unknown as Window;
  (alone as unknown as { parent: Window }).parent = alone;
  postContext(readEmbedTarget('', 'x', '/'), 'x', null, alone);
});
