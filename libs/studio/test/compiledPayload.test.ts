import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { RenderEnginePlugin, StageHost } from '@dotwork/stage-protocol';
import type { DotworkEvent } from '../src/app/events.ts';
import { initialState } from '../src/app/state.ts';
import { createCompiledPayloadHydrator } from '../src/session/compiledPayload.ts';

function makeBook(sceneCount = 2): BookDocument {
  return {
    name: 'Test Book',
    scenes: Array.from({ length: sceneCount }, (_, i) => ({
      name: `Scene ${i + 1}`,
      holds: {},
    })),
    entities: {},
  };
}

describe('createCompiledPayloadHydrator', () => {
  it('fences stale out-of-order async compiles with one monotonic generation counter', () => {
    const hydrator = createCompiledPayloadHydrator();
    const g1 = hydrator.nextGen();
    const g2 = hydrator.nextGen();
    assert.equal(hydrator.isCurrent(g1), false);
    assert.equal(hydrator.isCurrent(g2), true);
    hydrator.invalidate();
    assert.equal(hydrator.isCurrent(g2), false);
  });

  it('routes plugin-described documents through catalog/bookLoaded without duplicate applyPayload and preserves sceneIndex', () => {
    const hydrator = createCompiledPayloadHydrator();
    const state = structuredClone(initialState);
    state.workspace.openProjectId = 'proj-1';
    state.stage.sceneIndex = 1;

    const events: DotworkEvent[] = [];
    const sent: unknown[] = [];
    const host = {
      send(cmd: unknown) {
        sent.push(cmd);
      },
      subscribe: () => () => {},
      dispose: () => {},
    } as unknown as StageHost;

    const book = makeBook(3);
    const plugin = {
      describeCompiledPayload: (payload: unknown, pcPath: string) => ({
        document: payload,
        routePath: pcPath,
      }),
    } as unknown as RenderEnginePlugin;

    const res = hydrator.apply({
      compiled: {
        payload: book,
        diagnostics: [{ severity: 'warning', message: 'check' }],
        mountedArtifacts: {
          child: {
            artifactKey: 'child',
            targetId: 'html',
            capabilities: { surfaceKind: 'dom' },
            payload: { html: '<div/>' },
            interface: {},
          } as unknown as import('@dotwork/stage-protocol').CompiledMountArtifact,
        },
      },
      pcPath: 'brushwork.pc',
      projectId: 'proj-1',
      plugin,
      host,
      state,
      dispatch: (ev) => events.push(ev),
      syncHoldTransformRoute: true,
    });

    assert.equal(res.describedDocument, true);
    // Mounted artifacts sent to host, but NO raw applyPayload because catalog/bookLoaded handles it.
    assert.equal(sent.length, 1);
    assert.equal((sent[0] as { kind: string }).kind, 'updateMountedArtifacts');

    const routeIdx = events.findIndex((e) => e.type === 'stage/holdTransformRouteSynced');
    const loadedIdx = events.findIndex((e) => e.type === 'catalog/bookLoaded');
    assert.ok(routeIdx >= 0 && loadedIdx > routeIdx, 'holdTransformRouteSynced must dispatch BEFORE catalog/bookLoaded');

    const loaded = events[loadedIdx] as Extract<DotworkEvent, { type: 'catalog/bookLoaded' }>;
    assert.equal(loaded.sceneIndex, 1, 'must preserve active sceneIndex');

    const routeEv = events[routeIdx] as Extract<DotworkEvent, { type: 'stage/holdTransformRouteSynced' }>;
    assert.deepEqual(routeEv.route, { projectId: 'proj-1', path: 'brushwork.pc' });

    const diagEv = events.find((e) => e.type === 'stage/pcDiagnosticsSynced');
    assert.ok(diagEv, 'expected diagnostics to be synced');
  });

  it('forwards raw applyPayload with optional pcPath for non-document targets', () => {
    const hydrator = createCompiledPayloadHydrator();
    const state = structuredClone(initialState);
    state.workspace.openProjectId = 'proj-html';

    const sent: unknown[] = [];
    const host = {
      send(cmd: unknown) {
        sent.push(cmd);
      },
      subscribe: () => () => {},
      dispose: () => {},
    } as unknown as StageHost;

    const res = hydrator.apply({
      compiled: { payload: { components: [] } },
      pcPath: 'pages/home.pc',
      projectId: 'proj-html',
      plugin: null,
      host,
      state,
      dispatch: () => {},
      attachPcPathToPayload: true,
    });

    assert.equal(res.describedDocument, false);
    assert.equal(sent.length, 1);
    assert.deepEqual(sent[0], {
      kind: 'applyPayload',
      payload: { components: [], pcPath: 'pages/home.pc' },
    });
  });
});
