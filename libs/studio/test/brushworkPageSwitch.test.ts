import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import type { StageHost } from '@dotwork/stage-protocol';
import type { ProjectSummary } from '../src/domains/workspace/state.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import { createPcActions } from '../src/session/pcActions.ts';
import { createStudioRuntime, type StudioRuntime } from '../src/studio/studioRuntime.ts';

const PROJECT = { id: 'p1', title: 'P1', pcPath: 'old.pc' } as unknown as ProjectSummary;
const bookFor = (path: string) => ({ entities: {}, scenes: [{ id: `scene-${path}`, holds: [] }] });

type BookLoadedPayload = Parameters<StudioRuntime['contexts']['stage']['in']['bookLoaded']>[0];

function setup(engineId: string) {
  const studio = createStudioRuntime({ autoStartHostEffects: false });
  studio.actions.appOpened({ projectId: PROJECT.id, projects: [PROJECT] });
  studio.actions.setActivePcPath('old.pc');
  studio.contexts.stage.in.holdTransformRouteSynced({
    route: { projectId: PROJECT.id, path: 'old.pc' },
  });

  const bookLoads: BookLoadedPayload[] = [];
  const instrumentedStudio: StudioRuntime = {
    ...studio,
    contexts: {
      ...studio.contexts,
      stage: {
        ...studio.contexts.stage,
        in: {
          ...studio.contexts.stage.in,
          bookLoaded: (payload) => {
            bookLoads.push(payload);
            studio.contexts.stage.in.bookLoaded(payload);
          },
        },
      },
    },
  };

  const hostCommands: unknown[] = [];
  const pending = new Map<string, (v: unknown) => void>();
  const client = {
    selectPcEntry: async () => ({}),
    compilePcFile: (path: string) =>
      new Promise((resolve) => pending.set(path, () => resolve({ payload: bookFor(path) }))),
  };
  const actions = createPcActions({
    sessionClient: client as unknown as DotworkSessionClient,
    getState: () => studio.getState(),
    studio: instrumentedStudio,
    getProject: () => PROJECT,
    getHost: () => ({ send: (cmd: unknown) => hostCommands.push(cmd) }) as unknown as StageHost,
    getActiveEngineId: () => engineId,
    getEnginePlugin: (id) => (id === brushworkEnginePlugin.targetId ? brushworkEnginePlugin : undefined),
    syncSnapshot: () => {},
    recordRecentEdit: () => {},
    clearDragAndFlush: () => {},
  });
  const resolveCompile = async (path: string) => {
    pending.get(path)?.(undefined);
    await new Promise((r) => setTimeout(r, 0));
  };
  return {
    actions,
    bookLoads,
    hostCommands,
    getState: () => studio.getState(),
    resolveCompile,
    dispose: () => studio.dispose(),
  };
}

describe('Brushwork page switch routes placement edits to the selected .pc', () => {
  it('invalidates the old route at once, then loads the Book and routes to the new path', async () => {
    const t = setup(brushworkEnginePlugin.targetId);
    try {
      t.actions.handleSelectPcPage('/pc/new.pc');
      assert.equal(t.getState().stage.holdTransformRoute, null);
      assert.equal(t.bookLoads.length, 0);

      await t.resolveCompile('new.pc');
      assert.equal(t.bookLoads.length, 1);
      assert.equal(t.bookLoads[0]!.projectId, PROJECT.id);
      assert.deepEqual(t.bookLoads[0]!.book, bookFor('new.pc'));
      assert.deepEqual(t.getState().stage.holdTransformRoute, { projectId: PROJECT.id, path: 'new.pc' });
      // Must not send a trailing raw applyPayload that would overwrite the projected Book or reset scene to 0.
      assert.equal(
        t.hostCommands.filter((c) => (c as { kind?: string }).kind === 'applyPayload').length,
        0,
      );
    } finally {
      t.dispose();
    }
  });

  it('ignores a stale compile for a page the user already switched away from', async () => {
    const t = setup(brushworkEnginePlugin.targetId);
    try {
      t.actions.handleSelectPcPage('a.pc');
      t.actions.handleSelectPcPage('b.pc');
      await t.resolveCompile('a.pc');
      assert.equal(t.bookLoads.length, 0);
      assert.equal(t.getState().stage.holdTransformRoute, null);

      await t.resolveCompile('b.pc');
      assert.deepEqual(t.getState().stage.holdTransformRoute, { projectId: PROJECT.id, path: 'b.pc' });
    } finally {
      t.dispose();
    }
  });

  it('leaves non-Brushwork pages unrouted and the base Book untouched', async () => {
    const t = setup('html');
    try {
      t.actions.handleSelectPcPage('new.pc');
      await t.resolveCompile('new.pc');
      assert.equal(t.bookLoads.length, 0);
      assert.equal(t.getState().stage.holdTransformRoute, null);
      assert.equal(
        t.hostCommands.filter((c) => (c as { kind?: string }).kind === 'applyPayload').length,
        1,
      );
    } finally {
      t.dispose();
    }
  });
});
