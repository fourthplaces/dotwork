import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { RenderEnginePlugin, StageHost } from '@dotwork/stage-protocol';
import { initialState } from '../src/app/state.ts';
import { createCompiledPayloadHydrator } from '../src/session/compiledPayload.ts';
import { createStudioRuntime, type StudioRuntime } from '../src/studio/studioRuntime.ts';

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

    const studio = createStudioRuntime({ autoStartHostEffects: false });
    type StageIn = StudioRuntime['contexts']['stage']['in'];
    type RecordedCall =
      | { kind: 'holdTransformRouteSynced'; payload: Parameters<StageIn['holdTransformRouteSynced']>[0] }
      | { kind: 'bookLoaded'; payload: Parameters<StageIn['bookLoaded']>[0] }
      | { kind: 'pcDiagnosticsSynced'; payload: Parameters<StageIn['pcDiagnosticsSynced']>[0] };
    const calls: RecordedCall[] = [];
    const instrumentedStudio: StudioRuntime = {
      ...studio,
      contexts: {
        ...studio.contexts,
        stage: {
          ...studio.contexts.stage,
          in: {
            ...studio.contexts.stage.in,
            holdTransformRouteSynced: (payload) => {
              calls.push({ kind: 'holdTransformRouteSynced', payload });
              studio.contexts.stage.in.holdTransformRouteSynced(payload);
            },
            bookLoaded: (payload) => {
              calls.push({ kind: 'bookLoaded', payload });
              studio.contexts.stage.in.bookLoaded(payload);
            },
            pcDiagnosticsSynced: (payload) => {
              calls.push({ kind: 'pcDiagnosticsSynced', payload });
              studio.contexts.stage.in.pcDiagnosticsSynced(payload);
            },
          },
        },
      },
    };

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
      studio: instrumentedStudio,
      syncHoldTransformRoute: true,
    });

    assert.equal(res.describedDocument, true);
    // Mounted artifacts sent to host, but NO raw applyPayload because stage.in.bookLoaded handles it.
    assert.equal(sent.length, 1);
    assert.equal((sent[0] as { kind: string }).kind, 'updateMountedArtifacts');

    const routeIdx = calls.findIndex((c) => c.kind === 'holdTransformRouteSynced');
    const loadedIdx = calls.findIndex((c) => c.kind === 'bookLoaded');
    assert.ok(routeIdx >= 0 && loadedIdx > routeIdx, 'holdTransformRouteSynced must run BEFORE bookLoaded');

    const loaded = calls[loadedIdx] as Extract<RecordedCall, { kind: 'bookLoaded' }>;
    assert.equal(loaded.payload.sceneIndex, 1, 'must preserve active sceneIndex');

    const routeCall = calls[routeIdx] as Extract<RecordedCall, { kind: 'holdTransformRouteSynced' }>;
    assert.deepEqual(routeCall.payload.route, { projectId: 'proj-1', path: 'brushwork.pc' });

    const diagCall = calls.find((c) => c.kind === 'pcDiagnosticsSynced');
    assert.ok(diagCall, 'expected diagnostics to be synced');
    studio.dispose();
  });

  it('forwards raw applyPayload with optional pcPath for non-document targets', () => {
    const hydrator = createCompiledPayloadHydrator();
    const state = structuredClone(initialState);
    state.workspace.openProjectId = 'proj-html';
    const studio = createStudioRuntime({ autoStartHostEffects: false });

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
      studio,
      attachPcPathToPayload: true,
    });

    assert.equal(res.describedDocument, false);
    assert.equal(sent.length, 1);
    assert.deepEqual(sent[0], {
      kind: 'applyPayload',
      payload: { components: [], pcPath: 'pages/home.pc' },
    });
    studio.dispose();
  });
});
