import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { parseEmbedParams } from '../src/embedParams';

describe('parseEmbedParams', () => {
  it('defaults to slim layout, auto chrome, hidden chat, and 127.0.0.1:8651', () => {
    const p = parseEmbedParams('?open=/tmp/a.dotproj');
    assert.deepEqual(p, {
      openPath: '/tmp/a.dotproj',
      sessionId: null,
      layout: 'slim',
      chrome: 'auto',
      showChat: false,
      rightTab: 'design',
      surface: 'default',
      server: 'http://127.0.0.1:8651',
    });
  });

  it('uses same-origin server automatically when served under /studio/', () => {
    const p = parseEmbedParams('?session=sess-4', {
      origin: 'http://127.0.0.1:9999',
      pathname: '/studio/',
    });
    assert.equal(p.sessionId, 'sess-4');
    assert.equal(p.server, 'http://127.0.0.1:9999');
  });

  it('honors explicit server, layout=full|canvas, chrome=fixed, and chat=1', () => {
    const p = parseEmbedParams(
      '?session=sess-2&layout=full&chrome=fixed&chat=1&rightTab=chat&server=http://127.0.0.1:8777/',
    );
    assert.deepEqual(p, {
      openPath: null,
      sessionId: 'sess-2',
      layout: 'full',
      chrome: 'fixed',
      showChat: true,
      rightTab: 'chat',
      surface: 'default',
      server: 'http://127.0.0.1:8777',
    });

    const canvasOnly = parseEmbedParams('?session=sess-3&layout=canvas&chat=0&rightTab=chat&surface=isolated');
    assert.equal(canvasOnly.layout, 'canvas');
    assert.equal(canvasOnly.showChat, false);
    assert.equal(canvasOnly.rightTab, 'design');
    assert.equal(canvasOnly.surface, 'isolated');
    assert.equal(parseEmbedParams('?sandbox=1').surface, 'isolated');
  });

  it('rejects untrusted remote ?server= overrides and falls back to derived base', () => {
    const evil = parseEmbedParams('?session=s1&server=https://evil.example:8651', {
      origin: 'http://127.0.0.1:8651',
      pathname: '/studio/',
    });
    assert.equal(evil.server, 'http://127.0.0.1:8651');

    const evilCreds = parseEmbedParams('?server=http://user:pass@127.0.0.1:8651');
    assert.equal(evilCreds.server, 'http://127.0.0.1:8651');

    const sameOrigin = parseEmbedParams('?server=https://studio.tailnet.ts.net/proxy', {
      origin: 'https://studio.tailnet.ts.net',
      pathname: '/proxy/studio/',
    });
    assert.equal(sameOrigin.server, 'https://studio.tailnet.ts.net/proxy');
  });
});
