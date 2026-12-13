import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachine } from '@fourthplaces/machine';
import { particleInspectorAdapter } from '@dotwork/particle-host';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { StageHost } from '@dotwork/stage-protocol';
import { registerInspectorAdapter } from '../src/app/inspector.ts';
import { initialState, type DotworkState } from '../src/app/state.ts';
import type { DotworkEvent } from '../src/app/events.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { stageEngine, type StageEngineDeps } from '../src/domains/stage/engine.ts';
import {
  applyHoldTransformPreviews,
  backplateGroupSiblings,
  buildBrushworkTransformParams,
  holdTransformKey,
  type PendingHoldTransform,
} from '../src/session/brushworkTransform.ts';

registerInspectorAdapter('dotwork/brushwork', particleInspectorAdapter, { isDefault: true });

const PROJECT_ID = 'plates';
const PC_PATH = 'pc/brushwork.pc';

// `far` roots an explicit edit group with `glow`; `near` is ungrouped; `mist` is both a
// backplate and a scene hold; `flock` roots an explicit top-level hold group with `bird`.
function makeBook(sizes: { far?: number; glow?: number } = {}): BookDocument {
  return {
    name: 'Plates',
    entities: { mist: { shape: 'field' }, flock: { shape: 'orb' }, bird: { shape: 'orb' } },
    scenes: [
      {
        name: 'dawn',
        holds: {
          mist: { at: [0, 0], size: 1 },
          flock: { at: [0, 0], size: 1, editGroup: 'flock' },
          bird: { at: [0.2, 0.1], size: 0.5, editGroup: 'flock' },
        },
      },
    ],
    backplates: [
      { id: 'far', depth: -1, size: sizes.far ?? 1 },
      { id: 'glow', depth: -0.9, size: sizes.glow ?? 0.5 },
      { id: 'near', depth: -0.5, size: 0.8 },
      { id: 'mist', depth: -0.4, size: 1 },
      { id: 'hidden', depth: -0.3, size: 1, visible: false },
      { id: 'twin', depth: -0.2, size: 1 },
      { id: 'twin', depth: -0.1, size: 1 },
    ],
    layeredManifest: {
      layers: [
        { id: 'far', editGroup: 'far' },
        { id: 'glow', editGroup: 'far' },
        { id: 'near' },
        { id: 'stray', editGroup: 'nobody' },
      ],
    },
  } as BookDocument;
}

const sizeOf = (book: BookDocument | undefined, id: string) =>
  book?.backplates?.find((bp) => bp.id === id)?.size;

const backplateEntry = (entityId: string, backplateSize: number): PendingHoldTransform => ({
  projectId: PROJECT_ID,
  sceneIndex: 0,
  entityId,
  backplateSize,
  seq: 1,
});

describe('brushwork backplate transform mapping', () => {
  it('builds exactly { path, backplateId, size } for a unique visible backplate', () => {
    const book = makeBook();
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, book, { sceneIndex: 0, entityId: 'far', backplateSize: 1.5 }),
      { path: PC_PATH, backplateId: 'far', size: 1.5 },
    );
    for (const id of ['hidden', 'twin', 'missing']) {
      assert.equal(
        buildBrushworkTransformParams(PC_PATH, book, { sceneIndex: 0, entityId: id, backplateSize: 1.5 }),
        null,
        id,
      );
    }
    assert.equal(
      buildBrushworkTransformParams(PC_PATH, book, { sceneIndex: 0, entityId: 'far', backplateSize: 0 }),
      null,
    );
    assert.equal(
      buildBrushworkTransformParams('', book, { sceneIndex: 0, entityId: 'far', backplateSize: 1.5 }),
      null,
    );
  });

  it('reads edit-group siblings only when the root names itself', () => {
    const book = makeBook();
    assert.deepEqual(backplateGroupSiblings(book, 'far'), ['glow']);
    assert.deepEqual(backplateGroupSiblings(book, 'glow'), []);
    assert.deepEqual(backplateGroupSiblings(book, 'near'), []);
    assert.deepEqual(backplateGroupSiblings(book, 'nobody'), []);
  });

  it('previews a root resize with proportional siblings, derived from current sizes', () => {
    const previews = { k: backplateEntry('far', 2) };
    const shown = applyHoldTransformPreviews(makeBook(), previews, PROJECT_ID);
    assert.equal(sizeOf(shown, 'far'), 2);
    assert.equal(sizeOf(shown, 'glow'), 1);
    assert.equal(sizeOf(shown, 'near'), 0.8);

    // After the recompile lands, the still-pending preview must not scale siblings again.
    const recompiled = makeBook({ far: 2, glow: 1 });
    const again = applyHoldTransformPreviews(recompiled, previews, PROJECT_ID);
    assert.equal(sizeOf(again, 'far'), 2);
    assert.equal(sizeOf(again, 'glow'), 1);

    // A non-root member changes alone.
    const member = applyHoldTransformPreviews(makeBook(), { k: backplateEntry('glow', 0.7) }, PROJECT_ID);
    assert.equal(sizeOf(member, 'glow'), 0.7);
    assert.equal(sizeOf(member, 'far'), 1);
  });

  it('previews an explicit top-level hold group following its root, without double applying', () => {
    const hold: PendingHoldTransform = {
      projectId: PROJECT_ID,
      sceneIndex: 0,
      entityId: 'flock',
      hold: { at: [0.1, 0], size: 2 },
      seq: 1,
    };
    const shown = applyHoldTransformPreviews(makeBook(), { k: hold }, PROJECT_ID);
    const holds = shown.scenes[0]?.holds;
    assert.deepEqual(holds?.flock?.at, [0.1, 0]);
    assert.equal(holds?.flock?.size, 2);
    assert.deepEqual(holds?.bird?.at, [0.5, 0.2]);
    assert.equal(holds?.bird?.size, 1);
    assert.deepEqual(holds?.mist, { at: [0, 0], size: 1 });

    const again = applyHoldTransformPreviews(shown, { k: hold }, PROJECT_ID);
    assert.deepEqual(again.scenes[0]?.holds?.bird, holds?.bird);
  });
});

describe('session-routed backplate size in the Studio machine', () => {
  type Change = Parameters<NonNullable<StageEngineDeps['onHoldTransform']>>[0];

  function setup(routed: boolean) {
    const sent: Array<Record<string, unknown>> = [];
    const host = {
      send: (cmd: Record<string, unknown>) => sent.push(cmd),
      subscribe: () => () => {},
      dispose: () => {},
    } as unknown as StageHost;
    const changes: Change[] = [];
    const machine = createMachine<DotworkState, DotworkEvent, StageEngineDeps>({
      reducer: rootReducer,
      engines: [stageEngine],
      initialState,
      deps: { getStageHost: () => host, onHoldTransform: (c) => changes.push(c) },
    });
    machine.dispatch({
      type: 'ui/appOpened',
      projectId: PROJECT_ID,
      projects: [
        {
          id: PROJECT_ID,
          title: 'Plates',
          collectionTitle: 'Test',
          bookId: 'plates',
          sceneIndex: 0,
          defaultLook: 'brushed',
          pcPath: PC_PATH,
          pipeline: { canvas: true, illustration: null, sketch: null },
        },
      ],
    });
    machine.dispatch({ type: 'catalog/bookLoaded', projectId: PROJECT_ID, book: makeBook(), sceneIndex: 0 });
    if (routed) {
      machine.dispatch({
        type: 'stage/holdTransformRouteSynced',
        route: { projectId: PROJECT_ID, path: PC_PATH },
      });
    }
    const history = () => {
      const ov = machine.getState().stage.overridesByProject[PROJECT_ID];
      return ov?.branches?.[ov.activeBranchId ?? 'crafted']?.history ?? [];
    };
    const lastBook = () =>
      [...sent].reverse().find((c) => c.kind === 'setBook')?.book as BookDocument | undefined;
    return { machine, changes, history, lastBook };
  }

  const resize = (targetId: string, value: number, gesturePhase?: 'move' | 'end' | 'cancel') =>
    ({
      type: 'ui/inspectorControlChanged',
      targetId,
      controlId: 'entity.size',
      value,
      coalesceKey: 'drag:entity.size',
      ...(gesturePhase ? { gesturePhase } : {}),
    }) as const;

  it('routes a backplate resize through the pending preview and coalesced commit path', () => {
    const { machine, changes, history, lastBook } = setup(true);
    machine.dispatch(resize('far', 1.5, 'move'));
    machine.dispatch(resize('far', 2, 'end'));

    const key = holdTransformKey(0, 'far');
    const entry = machine.getState().stage.pendingHoldTransforms[key];
    assert.equal(entry?.backplateSize, 2);
    assert.equal(entry?.hold, undefined, 'no fake hold for a plane');
    assert.equal(history().length, 0);
    assert.deepEqual(
      changes.map((c) => [c.key, c.gesturePhase]),
      [
        [key, 'move'],
        [key, 'end'],
      ],
    );
    assert.equal(sizeOf(lastBook(), 'far'), 2);
    assert.equal(sizeOf(lastBook(), 'glow'), 1);
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, entry!),
      { path: PC_PATH, backplateId: 'far', size: 2 },
    );

    machine.dispatch({ type: 'stage/holdTransformSettled', key, seq: entry!.seq });
    assert.equal(machine.getState().stage.pendingHoldTransforms[key], undefined);
    assert.equal(sizeOf(lastBook(), 'far'), 1);
    assert.equal(sizeOf(lastBook(), 'glow'), 0.5);
  });

  it('cancelling a backplate gesture drops the preview', () => {
    const { machine, changes, lastBook } = setup(true);
    machine.dispatch(resize('far', 1.5, 'move'));
    machine.dispatch(resize('far', 1.5, 'cancel'));
    assert.deepEqual(machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(changes.at(-1)?.entry, null);
    assert.equal(sizeOf(lastBook(), 'far'), 1);
  });

  it('prefers a matching scene hold over a same-id backplate', () => {
    const { machine } = setup(true);
    machine.dispatch(resize('mist', 1.3));
    const entry = machine.getState().stage.pendingHoldTransforms[holdTransformKey(0, 'mist')];
    assert.deepEqual(entry?.hold, { size: 1.3 });
    assert.equal(entry?.backplateSize, undefined);
  });

  it('ignores hidden, ambiguous, or unrouted backplates', () => {
    const routed = setup(true);
    routed.machine.dispatch(resize('hidden', 1.5));
    routed.machine.dispatch(resize('twin', 1.5));
    assert.deepEqual(routed.machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(routed.changes.length, 0);

    const local = setup(false);
    local.machine.dispatch(resize('far', 1.5));
    assert.deepEqual(local.machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(local.changes.length, 0);
  });
});
