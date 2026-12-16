import { test } from 'node:test';
import assert from 'node:assert/strict';
import { postContext, readEmbedTarget, subscribeSurfacePortHost } from '../src/embedTarget.ts';
import { SURFACE_PORT_VERSION, wrapSurfacePortEnvelope } from '@fourthplaces/surface-port';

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

test('tauri://localhost is accepted as a trusted parentOrigin and subscribeSurfacePortHost enforces source, origin, and v1 envelope', () => {
  const t = readEmbedTarget(
    '?embed=mothership&session=node-3&parentOrigin=tauri%3A%2F%2Flocalhost',
    'http://127.0.0.1:8651',
    '/studio/',
  );
  assert.equal(t.parentOrigin, 'tauri://localhost');
  assert.equal(t.explicitParentOrigin, true);

  // Reject bogus tauri origins (non-localhost host or port)
  const bogusTauri = readEmbedTarget(
    '?embed=mothership&parentOrigin=tauri%3A%2F%2Fevil.example',
    'x',
    '/',
  );
  assert.equal(bogusTauri.parentOrigin, null);

  const listeners = new Set<(ev: MessageEvent) => void>();
  const parent = {
    postMessage: () => {},
  };
  const win = {
    parent,
    location: { origin: 'http://127.0.0.1:8651' },
    document: { referrer: '' },
    addEventListener: (_type: string, fn: (ev: MessageEvent) => void) => listeners.add(fn),
    removeEventListener: (_type: string, fn: (ev: MessageEvent) => void) => listeners.delete(fn),
  } as unknown as Window;

  const received: string[] = [];
  const unsub = subscribeSurfacePortHost(t, { onFocus: (uri) => received.push(uri) }, win);

  // Valid SurfacePort v1 focus envelope from parent + tauri://localhost succeeds
  for (const fn of listeners) {
    fn({
      source: parent,
      origin: 'tauri://localhost',
      data: wrapSurfacePortEnvelope({
        v: SURFACE_PORT_VERSION,
        type: 'focus',
        targetId: 'dotwork://session/node-3?node=HeroCard',
      }),
    } as unknown as MessageEvent);
    // Raw non-v1 legacy payload is dropped
    fn({
      source: parent,
      origin: 'tauri://localhost',
      data: { type: 'fourthplaces:focus', uri: 'dotwork://session/node-3?node=Legacy' },
    } as unknown as MessageEvent);
    // Wrong origin is dropped
    fn({
      source: parent,
      origin: 'https://evil.example',
      data: wrapSurfacePortEnvelope({
        v: SURFACE_PORT_VERSION,
        type: 'focus',
        targetId: 'dotwork://session/node-3?node=Evil',
      }),
    } as unknown as MessageEvent);
    // Wrong source is dropped
    fn({
      source: {},
      origin: 'tauri://localhost',
      data: wrapSurfacePortEnvelope({
        v: SURFACE_PORT_VERSION,
        type: 'focus',
        targetId: 'dotwork://session/node-3?node=Spoof',
      }),
    } as unknown as MessageEvent);
  }

  assert.deepEqual(received, ['dotwork://session/node-3?node=HeroCard']);
  unsub();
  assert.equal(listeners.size, 0);
});
