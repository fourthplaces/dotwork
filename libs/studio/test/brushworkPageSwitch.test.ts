import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { brushworkEnginePlugin } from '@dotwork/particle-host';
import type { DotworkEvent } from '../src/app/events.ts';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { ProjectSummary } from '../src/domains/workspace/state.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import { createPcActions } from '../src/session/pcActions.ts';

const PROJECT = { id: 'p1', title: 'P1', pcPath: 'old.pc' } as unknown as ProjectSummary;
const bookFor = (path: string) => ({ entities: {}, scenes: [{ id: `scene-${path}`, holds: [] }] });

function setup(engineId: string) {
  let state: DotworkState = {
    ...initialState,
    workspace: { ...initialState.workspace, openProjectId: PROJECT.id, projects: [PROJECT] },
    session: { ...initialState.session, activePcPath: 'old.pc' },
    stage: {
      ...initialState.stage,
      holdTransformRoute: { projectId: PROJECT.id, path: 'old.pc' },
    },
  };
  const events: DotworkEvent[] = [];
  const hostCommands: unknown[] = [];
  const pending = new Map<string, (v: unknown) => void>();
  const client = {
    selectPcEntry: async () => ({}),
    compilePcFile: (path: string) =>
      new Promise((resolve) => pending.set(path, () => resolve({ payload: bookFor(path) }))),
  };
  const actions = createPcActions({
    sessionClient: client as unknown as DotworkSessionClient,
    getState: () => state,
    dispatch: (event) => {
      events.push(event);
      if (event.type === 'session/activePcPathChanged') {
        state = { ...state, session: { ...state.session, activePcPath: event.path } };
      } else if (event.type === 'stage/holdTransformRouteSynced') {
        state = { ...state, stage: { ...state.stage, holdTransformRoute: event.route } };
      }
    },
    getProject: () => PROJECT,
    getHost: () => ({ send: (cmd: unknown) => hostCommands.push(cmd) }) as unknown as import('@dotwork/stage-protocol').StageHost,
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
  return { actions, events, hostCommands, getState: () => state, resolveCompile };
}

const ofType = <T extends DotworkEvent['type']>(events: DotworkEvent[], type: T) =>
  events.filter((e): e is Extract<DotworkEvent, { type: T }> => e.type === type);

describe('Brushwork page switch routes placement edits to the selected .pc', () => {
  it('invalidates the old route at once, then loads the Book and routes to the new path', async () => {
    const t = setup(brushworkEnginePlugin.targetId);
    t.actions.handleSelectPcPage('/pc/new.pc');
    assert.equal(t.getState().stage.holdTransformRoute, null);
    assert.equal(ofType(t.events, 'catalog/bookLoaded').length, 0);

    await t.resolveCompile('new.pc');
    const loaded = ofType(t.events, 'catalog/bookLoaded');
    assert.equal(loaded.length, 1);
    assert.equal(loaded[0]!.projectId, PROJECT.id);
    assert.deepEqual(loaded[0]!.book, bookFor('new.pc'));
    assert.deepEqual(t.getState().stage.holdTransformRoute, { projectId: PROJECT.id, path: 'new.pc' });
    // Must not send a trailing raw applyPayload that would overwrite the projected Book or reset scene to 0.
    assert.equal(
      t.hostCommands.filter((c) => (c as { kind?: string }).kind === 'applyPayload').length,
      0,
    );
  });

  it('ignores a stale compile for a page the user already switched away from', async () => {
    const t = setup(brushworkEnginePlugin.targetId);
    t.actions.handleSelectPcPage('a.pc');
    t.actions.handleSelectPcPage('b.pc');
    await t.resolveCompile('a.pc');
    assert.equal(ofType(t.events, 'catalog/bookLoaded').length, 0);
    assert.equal(t.getState().stage.holdTransformRoute, null);

    await t.resolveCompile('b.pc');
    assert.deepEqual(t.getState().stage.holdTransformRoute, { projectId: PROJECT.id, path: 'b.pc' });
  });

  it('leaves non-Brushwork pages unrouted and the base Book untouched', async () => {
    const t = setup('html');
    t.actions.handleSelectPcPage('new.pc');
    await t.resolveCompile('new.pc');
    assert.equal(ofType(t.events, 'catalog/bookLoaded').length, 0);
    assert.equal(t.getState().stage.holdTransformRoute, null);
    assert.equal(
      t.hostCommands.filter((c) => (c as { kind?: string }).kind === 'applyPayload').length,
      1,
    );
  });
});
