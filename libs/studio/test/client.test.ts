import test from 'node:test';
import assert from 'node:assert/strict';
import { DotworkSessionClient } from '../src/session/client.ts';

test('DotworkSessionClient speaks exclusively to the injected session endpoint', async () => {
  const calls: Array<{ url: string; method: string; body?: string }> = [];
  const fakeSnapshot = {
    sessionId: 'sess-7',
    title: 'Currents',
    rev: 2,
    activeDesignId: 'currents',
    canUndo: true,
    canRedo: false,
    designs: [{ id: 'currents', name: 'Currents', triggers: [] }],
    activeDesign: null,
  };

  const mockFetch = (async (input: string | URL | Request, init?: RequestInit) => {
    const url = typeof input === 'string' ? input : input.toString();
    const method = init?.method ?? 'GET';
    const body = typeof init?.body === 'string' ? init.body : undefined;
    calls.push({ url, method, body });

    if (url.endsWith('/export-dotwork')) {
      return new Response(
        JSON.stringify({
          ok: true,
          filename: 'currents.dotwork',
          skinHash: 'sha256:abc',
          dotworkBase64: btoa('{"format":"dotwork.bundle"}'),
        }),
        { status: 200 },
      );
    }
    return new Response(JSON.stringify({ ok: true, snapshot: fakeSnapshot }), { status: 200 });
  }) as typeof globalThis.fetch;

  const client = new DotworkSessionClient({
    endpoint: 'http://127.0.0.1:4444/host/sessions/sess-7/',
    fetchImpl: mockFetch,
  });

  const snap = await client.getSnapshot();
  assert.equal(snap.sessionId, 'sess-7');

  await client.dispatch('params.set', { values: { wake: 0.2 } });
  await client.importDotwork(new TextEncoder().encode('{}'), 'dropped.dotwork');
  const exp = await client.exportDotwork();
  assert.equal(exp.filename, 'currents.dotwork');
  assert.equal(new TextDecoder().decode(exp.bytes), '{"format":"dotwork.bundle"}');

  assert.deepEqual(
    calls.map((c) => `${c.method} ${c.url}`),
    [
      'GET http://127.0.0.1:4444/host/sessions/sess-7',
      'POST http://127.0.0.1:4444/host/sessions/sess-7/command',
      'POST http://127.0.0.1:4444/host/sessions/sess-7/import-dotwork',
      'POST http://127.0.0.1:4444/host/sessions/sess-7/export-dotwork',
    ],
  );
});
