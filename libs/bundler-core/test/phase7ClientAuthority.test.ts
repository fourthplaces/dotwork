import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { createDraftOverlayContext } from '../src/machines/contexts/draftOverlay.gen.ts';
import {
  connectFetchSse,
  DraftOverlayController,
  draftOverlayPure,
  type LiveDraftManifest,
} from '../src/index.ts';

function makeManifest(overrides: Partial<LiveDraftManifest> = {}): LiveDraftManifest {
  return {
    authorityInstanceId: 'auth-1',
    sessionId: 'sess-1',
    sessionIncarnation: 1,
    manifestVersion: 1,
    projectionGen: 0,
    refName: 'take/live-bar/default',
    refExists: true,
    capabilities: { liveView: true, legacyEvents: true, foreignTakeLiveView: true },
    hasDraft: false,
    unsavedBeats: 0,
    mainBeatId: 'b-1',
    mainTreeSha256: 'tree-main-1',
    changedPaths: [],
    pcFiles: ['app.pc'],
    designerReady: false,
    designerProvider: '',
    designerModel: '',
    ...overrides,
  };
}

describe('Phase 7 Client Authority Gates (G16, G17, G18, B13, B15, fetch-SSE)', () => {
  it('Gate G16: prototype-colliding ref names survive draftOverlay state machine & rollback cleanly', () => {
    const machine = createDraftOverlayContext({ pure: draftOverlayPure });
    const dangerousRefs = ['__proto__', 'constructor', 'toString', 'hasOwnProperty', 'valueOf'];
    for (const refName of dangerousRefs) {
      machine.in.subscribeOverride({ refName, knownPaths: ['pc/a.pc'], treeSha256: `sha-${refName}` });
      machine.in.beginOverrideOp({ refName, bumpReqSeq: true });
      const st = machine.views.state();
      const sub = st.overrideSubs[refName];
      assert.ok(sub, `expected overrideSubs entry for ${refName}`);
      machine.in.commitOverrideManifest({
        refName,
        startGen: sub.gen,
        seq: st.overrideReqSeq[refName]!,
        manifest: makeManifest({ refName, hasDraft: true, draftTreeSha256: `sha-${refName}` }),
        treeSha256: `sha-${refName}`,
        changedPaths: ['pc/a.pc'],
        knownPaths: ['pc/a.pc'],
        hasDraft: true,
      });
      machine.in.endOverrideOp({ refName });
    }

    const finalState = machine.views.state();
    assert.equal(finalState.subscribedCount, dangerousRefs.length);
    for (const refName of dangerousRefs) {
      assert.equal(finalState.overrideCache[refName]?.treeSha256, `sha-${refName}`);
    }
    // Verify no prototype pollution on Object.prototype!
    assert.equal((Object.prototype as Record<string, unknown>).treeSha256, undefined);
  });

  it('Gate G17: numeric ref names preserve true LRU eviction order via r: prefixed internal keys', () => {
    const machine = createDraftOverlayContext({ pure: draftOverlayPure });
    // Fill all 512 slots with numeric ref names "0" .. "511"
    for (let i = 0; i < 512; i += 1) {
      machine.in.subscribeOverride({ refName: String(i), knownPaths: [], treeSha256: `sha-${i}` });
    }
    // Touch "0" so it moves to the MRU tail; "1" is now the true LRU!
    machine.in.subscribeOverride({ refName: '0', knownPaths: [], treeSha256: 'sha-0-touched' });
    // Insert non-numeric "alpha" -> MUST evict "1", NOT "0"!
    machine.in.subscribeOverride({ refName: 'alpha', knownPaths: [], treeSha256: 'sha-alpha' });

    const st = machine.views.state();
    assert.equal(st.subscribedCount, 512);
    assert.ok(Object.prototype.hasOwnProperty.call(st.overrideSubs, '0'), 'touched numeric ref "0" must survive LRU eviction');
    assert.ok(Object.prototype.hasOwnProperty.call(st.overrideSubs, 'alpha'), 'newly inserted ref must be present');
    assert.equal(Object.prototype.hasOwnProperty.call(st.overrideSubs, '1'), false, 'untouched LRU ref "1" must be evicted');
  });

  it('Gate G18: 513th concurrent foreign override compile returns capacity_exceeded with ZERO fetch calls', async () => {
    const origFetch = globalThis.fetch;
    let fetchCalls = 0;
    const resolvers: Array<() => void> = [];
    globalThis.fetch = (async (input: RequestInfo | URL) => {
      fetchCalls += 1;
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        if (url.includes('ref=take%2Flive-bar%2Fdefault')) {
          return new Response(JSON.stringify(makeManifest()), { status: 200 });
        }
        await new Promise<void>((resolve) => resolvers.push(resolve));
        return new Response(JSON.stringify(makeManifest({ hasDraft: true, draftTreeSha256: 'tree-f' })), {
          status: 200,
        });
      }
      return new Response(
        JSON.stringify({ ok: true, pcPath: 'app.pc', refName: 'main', treeSha256: 'tree-main-1', js: '' }),
        { status: 200 },
      );
    }) as typeof globalThis.fetch;

    try {
      const ctrl = new DraftOverlayController({
        daemon: {
          endpoint: 'http://127.0.0.1:9999',
          sessionId: 'sess-1',
          token: 'tok',
          projectRoot: process.cwd(),
          repoRoot: process.cwd(),
          spawned: false,
          close: async () => {},
        },
      });
      await ctrl.refreshManifest();

      // Start 512 concurrent foreign override manifest fetches so all 512 slots are simultaneously in-flight.
      const pending: Array<Promise<unknown>> = [];
      for (let i = 0; i < 512; i += 1) {
        pending.push(ctrl.refreshManifestForRef(`take/slot-${i}`));
      }
      const callsBefore513 = fetchCalls;
      const res513 = await ctrl.compilePc('app.pc', undefined, true, 'take/slot-513');
      assert.equal(res513.ok, false);
      assert.equal(res513.reason, 'capacity_exceeded');
      assert.equal(fetchCalls, callsBefore513, '513th op MUST make ZERO fetch calls');

      for (const r of resolvers) r();
      await Promise.all(pending);
      ctrl.clearOverrideRefSubscriptions();
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it('Gate B13 & B15: scoped manifestVersion fence rejects stale A->B->A and 9-tuple cache invalidates on projectionGen', async () => {
    const origFetch = globalThis.fetch;
    let manifestQueue: LiveDraftManifest[] = [
      makeManifest({ manifestVersion: 2, projectionGen: 0, mainTreeSha256: 'tree-v2' }),
      makeManifest({ manifestVersion: 1, projectionGen: 0, mainTreeSha256: 'tree-stale-v1' }),
      makeManifest({ manifestVersion: 2, projectionGen: 1, mainTreeSha256: 'tree-v2' }),
    ];
    let compileCount = 0;
    globalThis.fetch = (async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes('/draft/manifest')) {
        const next = manifestQueue.shift() ?? makeManifest();
        return new Response(JSON.stringify(next), { status: 200 });
      }
      if (url.includes('/draft/compile-pc')) {
        compileCount += 1;
        return new Response(
          JSON.stringify({
            ok: true,
            authorityInstanceId: 'auth-1',
            sessionIncarnation: 1,
            projectionGen: compileCount === 1 ? 0 : 1,
            pcPath: 'app.pc',
            refName: 'main',
            treeSha256: 'tree-v2',
            js: `export const n = ${compileCount};`,
            dependencies: ['tokens.pc'],
          }),
          { status: 200 },
        );
      }
      return new Response('{}', { status: 404 });
    }) as typeof globalThis.fetch;

    try {
      const ctrl = new DraftOverlayController({
        daemon: {
          endpoint: 'http://127.0.0.1:9999',
          sessionId: 'sess-1',
          token: 'tok',
          projectRoot: process.cwd(),
          repoRoot: process.cwd(),
          spawned: false,
          close: async () => {},
        },
      });
      const m1 = await ctrl.refreshManifest();
      assert.equal(m1.manifestVersion, 2);
      assert.equal(m1.mainTreeSha256, 'tree-v2');

      // Delayed stale manifestVersion=1 MUST be rejected (kept at v2)!
      const mStale = await ctrl.refreshManifest();
      assert.equal(mStale.manifestVersion, 2);
      assert.equal(mStale.mainTreeSha256, 'tree-v2');

      // Compile at projectionGen=0 -> cached
      const c1 = await ctrl.compilePc('app.pc');
      const c1Hit = await ctrl.compilePc('app.pc');
      assert.equal(compileCount, 1);
      assert.deepEqual(c1.dependencies, ['tokens.pc']);
      assert.equal(c1Hit.js, c1.js);

      // Same-tree manifest with projectionGen=1 accepted & invalidates 9-tuple compile cache!
      const mProj = await ctrl.refreshManifest();
      assert.equal(mProj.projectionGen, 1);
      const c2 = await ctrl.compilePc('app.pc');
      assert.equal(compileCount, 2, 'projectionGen change must bypass stale compileCache entry');
      assert.notEqual(c2.js, c1.js);
      ctrl.clearOverrideRefSubscriptions();
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it('Shared fetch-SSE transport parses frames and stops permanently on revoke frame', async () => {
    let connectAttempts = 0;
    const received: string[] = [];
    let revokedCount = 0;

    const fakeFetch = (async () => {
      connectAttempts += 1;
      const enc = new TextEncoder();
      const stream = new ReadableStream<Uint8Array>({
        start(controller) {
          controller.enqueue(enc.encode('event: draft_updated\ndata: {"v":1}\n\n'));
          controller.enqueue(enc.encode('event: session_closed\ndata: {"reason":"closed"}\n\n'));
          controller.close();
        },
      });
      return new Response(stream, {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      });
    }) as typeof globalThis.fetch;

    const handle = connectFetchSse({
      url: 'http://127.0.0.1:9999/events',
      fetchImpl: fakeFetch,
      initialBackoffMs: 10,
      onFrame(frame) {
        received.push(`${frame.event}:${frame.data}`);
      },
      onRevoke() {
        revokedCount += 1;
      },
    });

    await new Promise((r) => setTimeout(r, 60));
    assert.deepEqual(received, ['draft_updated:{"v":1}']);
    assert.equal(revokedCount, 1);
    assert.equal(handle.revoked, true);
    assert.equal(handle.closed, true);
    assert.equal(connectAttempts, 1, 'revoked SSE stream must NEVER reconnect');
  });
});
