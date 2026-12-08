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

test('selections reach the named handler and a parent frame with explicit origin, never wildcard', () => {
  const got: unknown[] = [];
  const parent = {
    postMessage: (m: unknown, targetOrigin: string) => got.push(['parent', m, targetOrigin]),
  };
  const win = {
    webkit: { messageHandlers: { someHost: { postMessage: (m: unknown) => got.push(['host', m]) } } },
    parent,
  } as unknown as Window;
  postContext(
    readEmbedTarget('?embed=someHost&parentOrigin=http://127.0.0.1:1420', 'http://127.0.0.1:8651', '/studio/'),
    'Button',
    { entityId: 'e1' },
    win,
  );
  assert.deepEqual(got, [
    ['host', { type: 'context', label: 'Button', data: { entityId: 'e1' } }],
    ['parent', { source: 'dotwork', type: 'context', label: 'Button', data: { entityId: 'e1' } }, 'http://127.0.0.1:1420'],
  ]);

  // Untrusted remote ?server= and ?parentOrigin= are rejected
  const blocked = readEmbedTarget(
    '?server=https://evil.example&parentOrigin=https://evil.example',
    'x',
    '/',
  );
  assert.equal(blocked.server, 'http://127.0.0.1:8651');
  assert.equal(blocked.parentOrigin, null);
  const dropped: unknown[] = [];
  postContext(
    blocked,
    'Button',
    { entityId: 'e2' },
    { parent: { postMessage: (...args: unknown[]) => dropped.push(args) } } as unknown as Window,
  );
  assert.equal(dropped.length, 0, 'must not postMessage to parent without a validated origin');

  const alone = { parent: undefined } as unknown as Window;
  (alone as unknown as { parent: Window }).parent = alone;
  postContext(readEmbedTarget('', 'http://127.0.0.1:8651', '/'), 'x', null, alone);
});
