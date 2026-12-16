import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import { particleInspectorAdapter } from '@dotwork/particle-host';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { StageHost } from '@dotwork/stage-protocol';
import { registerInspectorAdapter } from '../src/app/inspector.ts';
import type { StageHostBridgeOptions } from '../src/domains/stage/stageHostBridge.ts';
import {
  applyHoldTransformPreviews,
  backplateChildIds,
  buildBrushworkTransformParams,
  holdTransformKey,
  type PendingHoldTransform,
} from '../src/session/brushworkTransform.ts';

registerInspectorAdapter('dotwork/brushwork', particleInspectorAdapter, { isDefault: true });

const PROJECT_ID = 'plates';
const PC_PATH = 'pc/brushwork.pc';

// `glow` is nested under `far` via `parent: 'far'`; `near` is standalone; `mist` is both a
// backplate and a scene hold; `bird` is nested inside `flock` via `children`.
function makeBook(sizes: { far?: number; glow?: number } = {}): BookDocument {
  return {
    name: 'Plates',
    entities: { mist: { shape: 'field' }, flock: { shape: 'orb' }, bird: { shape: 'orb' } },
    scenes: [
      {
        name: 'dawn',
        holds: {
          mist: { at: [0, 0], size: 1 },
          flock: { at: [0, 0], size: 1, children: { bird: { at: [0.2, 0.1], size: 0.5 } } },
        },
      },
    ],
    backplates: [
      { id: 'far', depth: -1, size: sizes.far ?? 1 },
      { id: 'glow', depth: -0.9, size: sizes.glow ?? 0.5, parent: 'far' },
      { id: 'near', depth: -0.5, size: 0.8 },
      { id: 'mist', depth: -0.4, size: 1 },
      { id: 'hidden', depth: -0.3, size: 1, visible: false },
      { id: 'twin', depth: -0.2, size: 1 },
      { id: 'twin', depth: -0.1, size: 1 },
    ],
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

  it('finds nested child backplates via their parent chain', () => {
    const book = makeBook();
    assert.deepEqual(backplateChildIds(book, 'far'), ['glow']);
    assert.deepEqual(backplateChildIds(book, 'glow'), []);
    assert.deepEqual(backplateChildIds(book, 'near'), []);
    assert.deepEqual(backplateChildIds(book, 'nobody'), []);
  });

  it('previews a root resize with proportional nested children, derived from current sizes', () => {
    const previews = { k: backplateEntry('far', 2) };
    const shown = applyHoldTransformPreviews(makeBook(), previews, PROJECT_ID);
    assert.equal(sizeOf(shown, 'far'), 2);
    assert.equal(sizeOf(shown, 'glow'), 1);
    assert.equal(sizeOf(shown, 'near'), 0.8);

    // After the recompile lands, the still-pending preview must not scale children again.
    const recompiled = makeBook({ far: 2, glow: 1 });
    const again = applyHoldTransformPreviews(recompiled, previews, PROJECT_ID);
    assert.equal(sizeOf(again, 'far'), 2);
    assert.equal(sizeOf(again, 'glow'), 1);

    // A nested child changes alone.
    const member = applyHoldTransformPreviews(makeBook(), { k: backplateEntry('glow', 0.7) }, PROJECT_ID);
    assert.equal(sizeOf(member, 'glow'), 0.7);
    assert.equal(sizeOf(member, 'far'), 1);
  });

  it('patches only the addressed parent hold (children inherit natively without editGroup duplication)', () => {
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
    assert.deepEqual(holds?.flock?.children?.bird, { at: [0.2, 0.1], size: 0.5 });
    assert.deepEqual(holds?.mist, { at: [0, 0], size: 1 });
  });
});

describe('session-routed backplate size in the Studio machine', () => {
  type Change = Parameters<NonNullable<StageHostBridgeOptions['onHoldTransform']>>[0];

  function setup(routed: boolean) {
    const sent: Array<Record<string, unknown>> = [];
    const previews: Array<{ controlId: string; value: unknown; targetId?: string | null }> = [];
    const cleared: Array<{ controlId?: string; targetId?: string | null }> = [];
    const host = {
      send: (cmd: Record<string, unknown>) => sent.push(cmd),
      subscribe: () => () => {},
      dispose: () => {},
      authoring: {
        previewControl: (controlId: string, value: unknown, targetId?: string | null) => {
          previews.push({ controlId, value, targetId });
          return true;
        },
        clearPreviewControl: (controlId?: string, targetId?: string | null) => {
          cleared.push({ controlId, targetId });
        },
      },
    } as unknown as StageHost;
    const changes: Change[] = [];
    const machine = createStudioRuntime({
      autoStartHostEffects: false,
      getStageHost: () => host,
      onHoldTransform: (c) => changes.push(c),
    });
    const project = {
      id: PROJECT_ID,
      title: 'Plates',
      collectionTitle: 'Test',
      bookId: 'plates',
      sceneIndex: 0,
      defaultLook: 'brushed',
      pcPath: PC_PATH,
      pipeline: { canvas: true, illustration: null, sketch: null },
    };
    machine.actions.appOpened({
      projectId: PROJECT_ID,
      projects: [project],
    });
    machine.contexts.stage.in.bookLoaded({
      projectId: PROJECT_ID,
      openProjectId: PROJECT_ID,
      project: {
        id: project.id,
        title: project.title,
        defaultLook: project.defaultLook,
        pipeline: project.pipeline,
      },
      branchId: null,
      book: makeBook(),
      sceneIndex: 0,
    });
    if (routed) {
      machine.contexts.stage.in.holdTransformRouteSynced({
        route: { projectId: PROJECT_ID, path: PC_PATH },
      });
    }
    const history = () => {
      const ov = machine.getState().stage.overridesByProject[PROJECT_ID];
      return ov?.branches?.[ov.activeBranchId ?? 'crafted']?.history ?? [];
    };
    const setBookCount = () => sent.filter((c) => c.kind === 'setDocument').length;
    return { machine, changes, history, setBookCount, previews, cleared };
  }

  const resize = (targetId: string, value: number, gesturePhase?: 'move' | 'end' | 'cancel') =>
    ({
      targetId,
      controlId: 'entity.size',
      value,
      coalesceKey: 'drag:entity.size',
      ...(gesturePhase ? { gesturePhase } : {}),
    }) as const;

  it('routes a backplate resize through zero-recompile previewControl and coalesced commit path', () => {
    const { machine, changes, history, setBookCount, previews } = setup(true);
    const beforeSetBooks = setBookCount();
    machine.actions.changeInspectorControl(resize('far', 1.5, 'move'));
    machine.actions.changeInspectorControl(resize('far', 2, 'end'));

    const key = holdTransformKey(0, 'far');
    const entry = machine.getState().stage.pendingHoldTransforms[key];
    assert.equal(entry?.backplateSize, 2);
    assert.equal(entry?.hold, undefined, 'no fake hold for a plane');
    assert.equal(history().length, 0);
    assert.equal(setBookCount(), beforeSetBooks, 'zero compileAndSwap / setBook during drag preview');
    assert.deepEqual(previews, [
      { controlId: 'entity.size', value: 1.5, targetId: 'far' },
      { controlId: 'entity.size', value: 2, targetId: 'far' },
    ]);
    assert.deepEqual(
      changes.map((c) => [c.key, c.gesturePhase]),
      [
        [key, 'move'],
        [key, 'end'],
      ],
    );
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, entry!),
      { path: PC_PATH, backplateId: 'far', size: 2 },
    );

    machine.contexts.stage.in.holdTransformSettled({ key, seq: entry!.seq });
    assert.equal(machine.getState().stage.pendingHoldTransforms[key], undefined);
  });

  it('cancelling a backplate gesture drops the preview and calls clearPreviewControl', () => {
    const { machine, changes, cleared } = setup(true);
    machine.actions.changeInspectorControl(resize('far', 1.5, 'move'));
    machine.actions.changeInspectorControl(resize('far', 1.5, 'cancel'));
    assert.deepEqual(machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(changes.at(-1)?.entry, null);
    assert.deepEqual(cleared, [{ controlId: undefined, targetId: 'far' }]);
  });

  it('prefers a matching scene hold over a same-id backplate', () => {
    const { machine } = setup(true);
    machine.actions.changeInspectorControl(resize('mist', 1.3));
    const entry = machine.getState().stage.pendingHoldTransforms[holdTransformKey(0, 'mist')];
    assert.deepEqual(entry?.hold, { size: 1.3 });
    assert.equal(entry?.backplateSize, undefined);
  });

  it('ignores hidden, ambiguous, or unrouted backplates', () => {
    const routed = setup(true);
    routed.machine.actions.changeInspectorControl(resize('hidden', 1.5));
    routed.machine.actions.changeInspectorControl(resize('twin', 1.5));
    assert.deepEqual(routed.machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(routed.changes.length, 0);

    const local = setup(false);
    local.machine.actions.changeInspectorControl(resize('far', 1.5));
    assert.deepEqual(local.machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(local.changes.length, 0);
  });
});
