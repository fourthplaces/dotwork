import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createMachine } from '../src/app/machineTypes.ts';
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
  asHoldTransform,
  buildBrushworkTransformParams,
  createHoldTransformCommitter,
  holdTransformKey,
  mergeHoldTransform,
  type BrushworkTransformParams,
  type PendingHoldTransform,
} from '../src/session/brushworkTransform.ts';
import type { StudioSessionSnapshot } from '../src/session/types.ts';

registerInspectorAdapter('dotwork/brushwork', particleInspectorAdapter, { isDefault: true });

const PROJECT_ID = 'voyage';
const PC_PATH = 'pc/brushwork.pc';

// Two scenes reuse the same local hold id (`clouds`) — edits must stay scoped to one scene.
function makeBook(): BookDocument {
  return {
    name: 'Voyage',
    entities: { clouds: { shape: 'field' }, boat: { shape: 'orb' }, sail: { shape: 'orb' } },
    scenes: [
      {
        name: 'calm',
        holds: {
          clouds: { at: [0, -0.175, 0.2] as unknown as [number, number], size: 1.1, depth: 0.375 },
          boat: { at: [0, -0.008], size: 0.62, children: { sail: { at: [0.1, 0.1], size: 0.3 } } },
        },
      },
      {
        name: 'storm',
        holds: { clouds: { at: [0, -0.175], size: 1.1, depth: 0.375 } },
      },
    ],
  };
}

const snapshot = (rev: number) => ({ rev }) as unknown as StudioSessionSnapshot;
const tick = () => new Promise<void>((r) => setTimeout(r, 0));

describe('brushwork transform mapping', () => {
  it('accepts flat .pc hold fields (at/size/depth/dots/brush/as/palette) and rejects complex sub-structures', () => {
    assert.deepEqual(asHoldTransform({ at: [0.1, 0.2] }), { at: [0.1, 0.2] });
    assert.deepEqual(asHoldTransform({ size: 0.5, depth: -0.2 }), { size: 0.5, depth: -0.2 });
    assert.deepEqual(asHoldTransform({ at: [0.1, 0.2], palette: ['#fff'] }), {
      at: [0.1, 0.2],
      palette: ['#fff'],
    });
    assert.deepEqual(asHoldTransform({ dots: 400, brush: 0.5, as: 'calm' }), {
      dots: 400,
      brush: 0.5,
      as: 'calm',
    });
    assert.equal(asHoldTransform({ at: [0.1, 0.2], turn: [{ axis: 'y', angle: 0.5 }] }), null);
    assert.equal(asHoldTransform({ at: [0.1] }), null);
    assert.equal(asHoldTransform({ size: Number.NaN }), null);
    assert.equal(asHoldTransform({}), null);
  });

  it('merges X then Y into one `at` and preserves Z when moving', () => {
    const afterX = mergeHoldTransform(undefined, [0, -0.175, 0.2], { at: [0.3, -0.175] });
    const afterY = mergeHoldTransform(afterX, afterX.at, { at: [0.3, 0.4] });
    const sized = mergeHoldTransform(afterY, afterY.at, { size: 1.4 });
    assert.deepEqual(sized, { at: [0.3, 0.4, 0.2], size: 1.4 });
    assert.deepEqual(mergeHoldTransform(undefined, [1, 2], { at: [3, 4] }), { at: [3, 4] });
  });

  it('builds scene-name scoped params with the stable hold id and the routed path', () => {
    const book = makeBook();
    const params = buildBrushworkTransformParams(PC_PATH, book, {
      sceneIndex: 1,
      entityId: 'clouds',
      hold: { at: [0.2, -0.1], size: 1.2 },
    });
    assert.deepEqual(params, {
      path: PC_PATH,
      scene: 'storm',
      holdId: 'clouds',
      at: [0.2, -0.1],
      size: 1.2,
    });
    // Nested holds keep their own stable id.
    assert.equal(
      buildBrushworkTransformParams(PC_PATH, book, { sceneIndex: 0, entityId: 'sail', hold: { depth: 0.1 } })
        ?.holdId,
      'sail',
    );
  });

  it('omits an ambiguous or missing scene name and refuses unknown holds/paths', () => {
    const book = makeBook();
    book.scenes[1]!.name = 'calm';
    const dup = buildBrushworkTransformParams(PC_PATH, book, {
      sceneIndex: 1,
      entityId: 'clouds',
      hold: { size: 1 },
    });
    assert.equal(dup?.scene, undefined);
    delete book.scenes[0]!.name;
    assert.equal(
      buildBrushworkTransformParams(PC_PATH, book, { sceneIndex: 0, entityId: 'boat', hold: { size: 1 } })
        ?.scene,
      undefined,
    );
    assert.equal(
      buildBrushworkTransformParams(PC_PATH, book, { sceneIndex: 1, entityId: 'boat', hold: { size: 1 } }),
      null,
    );
    assert.equal(
      buildBrushworkTransformParams('', book, { sceneIndex: 0, entityId: 'boat', hold: { size: 1 } }),
      null,
    );
    assert.equal(
      buildBrushworkTransformParams(PC_PATH, book, { sceneIndex: 0, entityId: 'boat', hold: {} }),
      null,
    );
  });

  it('overlays previews only on the addressed scene/project without mutating the Book', () => {
    const book = makeBook();
    const before = JSON.stringify(book);
    const previews: Record<string, PendingHoldTransform> = {
      [holdTransformKey(1, 'clouds')]: {
        projectId: PROJECT_ID,
        sceneIndex: 1,
        entityId: 'clouds',
        hold: { at: [0.5, 0.5] },
        seq: 1,
      },
      [holdTransformKey(0, 'sail')]: {
        projectId: PROJECT_ID,
        sceneIndex: 0,
        entityId: 'sail',
        hold: { size: 0.9 },
        seq: 2,
      },
    };
    const out = applyHoldTransformPreviews(book, previews, PROJECT_ID);
    assert.deepEqual(out.scenes[1]!.holds!.clouds!.at, [0.5, 0.5]);
    assert.deepEqual(out.scenes[0]!.holds!.clouds!.at, [0, -0.175, 0.2]);
    assert.equal(out.scenes[0]!.holds!.boat!.children!.sail!.size, 0.9);
    assert.equal(JSON.stringify(book), before);
    assert.equal(applyHoldTransformPreviews(book, previews, 'other-project'), book);
  });
});

describe('brushwork transform committer', () => {
  function harness(fail?: (p: BrushworkTransformParams) => boolean) {
    const sent: BrushworkTransformParams[] = [];
    const committed: number[] = [];
    const failed: number[] = [];
    let release: (() => void) | null = null;
    let gate = false;
    const committer = createHoldTransformCommitter({
      send: async (params) => {
        sent.push(params);
        if (gate) await new Promise<void>((r) => (release = r));
        if (fail?.(params)) throw new Error('scene `x` not found');
        return snapshot(sent.length);
      },
      onCommitted: (commit) => {
        committed.push(commit.seq);
      },
      onFailed: (commit) => {
        failed.push(commit.seq);
      },
    });
    return {
      committer,
      sent,
      committed,
      failed,
      hold: () => (gate = true),
      release: () => {
        gate = false;
        release?.();
      },
    };
  }
  const commit = (seq: number, at: number[], key = '0|boat') => ({
    key,
    seq,
    params: { path: PC_PATH, scene: 'calm', holdId: key.split('|')[1]!, at },
  });

  it('coalesces a drag into a single command carrying the latest value', async () => {
    const h = harness();
    h.committer.submit(commit(1, [0.1, 0]), false);
    h.committer.submit(commit(2, [0.2, 0]), false);
    await tick();
    assert.equal(h.sent.length, 0);
    h.committer.submit(commit(3, [0.3, 0.1]), true);
    await h.committer.whenIdle();
    assert.deepEqual(h.sent.map((p) => p.at), [[0.3, 0.1]]);
    assert.deepEqual(h.committed, [3]);
  });

  it('collapses the X and Y updates of one standalone edit into one command', async () => {
    const h = harness();
    h.committer.submit(commit(1, [0.4, 0]), true);
    h.committer.submit(commit(2, [0.4, 0.2]), true);
    await h.committer.whenIdle();
    assert.equal(h.sent.length, 1);
    assert.deepEqual(h.sent[0]!.at, [0.4, 0.2]);
  });

  it('flushes an inspector scrub on release and drops cancelled gestures', async () => {
    const h = harness();
    h.committer.submit(commit(1, [0.1, 0]), false);
    h.committer.cancel('0|boat');
    h.committer.flush();
    await h.committer.whenIdle();
    assert.equal(h.sent.length, 0);
    h.committer.submit(commit(2, [0.2, 0]), false);
    h.committer.flush();
    await h.committer.whenIdle();
    assert.deepEqual(h.committed, [2]);
  });

  it('is single-flight: a newer drag waits and is sent after the in-flight command', async () => {
    const h = harness();
    h.hold();
    h.committer.submit(commit(1, [0.1, 0]), true);
    await tick();
    h.committer.submit(commit(2, [0.2, 0]), true);
    h.committer.submit(commit(3, [0.5, 0], '1|clouds'), true);
    await tick();
    assert.equal(h.sent.length, 1);
    h.release();
    await h.committer.whenIdle();
    assert.deepEqual(
      h.sent.map((p) => [p.holdId, p.at]),
      [
        ['boat', [0.1, 0]],
        ['boat', [0.2, 0]],
        ['clouds', [0.5, 0]],
      ],
    );
    assert.deepEqual(h.committed, [1, 2, 3]);
  });

  it('reports failures per command and keeps sending later edits', async () => {
    const h = harness((p) => p.holdId === 'boat');
    h.committer.submit(commit(1, [0.1, 0]), true);
    h.committer.submit(commit(2, [0.5, 0], '1|clouds'), true);
    await h.committer.whenIdle();
    assert.deepEqual(h.failed, [1]);
    assert.deepEqual(h.committed, [2]);
  });
});

describe('session-routed brushwork transforms in the Studio machine', () => {
  type Change = Parameters<NonNullable<StageEngineDeps['onHoldTransform']>>[0];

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
          title: 'Voyage',
          collectionTitle: 'Test',
          bookId: 'voyage',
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
      [...sent].reverse().find((c) => c.kind === 'setDocument')?.document as BookDocument | undefined;
    const setBookCount = () => sent.filter((c) => c.kind === 'setDocument').length;
    return { machine, changes, history, lastBook, setBookCount, previews, cleared };
  }

  const move = (controlId: string, value: number, gesturePhase?: 'move' | 'end' | 'cancel') =>
    ({
      type: 'ui/inspectorControlChanged',
      targetId: 'clouds',
      controlId,
      value,
      coalesceKey: `drag:${controlId}`,
      ...(gesturePhase ? { gesturePhase } : {}),
    }) as const;

  it('keeps a scene-scoped preview (with Z) via zero-recompile previewControl and hands it to the session', () => {
    const { machine, changes, history, setBookCount, previews } = setup(true);
    const beforeSetBooks = setBookCount();
    machine.dispatch(move('entity.x', 0.3, 'move'));
    machine.dispatch(move('entity.y', 0.25, 'move'));
    machine.dispatch(move('entity.size', 1.4, 'end'));

    const key = holdTransformKey(0, 'clouds');
    const entry = machine.getState().stage.pendingHoldTransforms[key];
    assert.deepEqual(entry?.hold, { at: [0.3, 0.25, 0.2], size: 1.4 });
    assert.equal(history().length, 0, 'routed edits never write the local override op log');
    assert.equal(setBookCount(), beforeSetBooks, 'zero compileAndSwap / setBook during drag preview');
    assert.deepEqual(previews, [
      { controlId: 'entity.x', value: 0.3, targetId: 'clouds' },
      { controlId: 'entity.y', value: 0.25, targetId: 'clouds' },
      { controlId: 'entity.size', value: 1.4, targetId: 'clouds' },
    ]);

    assert.deepEqual(
      changes.map((c) => [c.key, c.gesturePhase, c.entry?.seq === entry?.seq]),
      [
        [key, 'move', false],
        [key, 'move', false],
        [key, 'end', true],
      ],
    );
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, entry!),
      { path: PC_PATH, scene: 'calm', holdId: 'clouds', at: [0.3, 0.25, 0.2], size: 1.4 },
    );

    // Settling an older seq keeps the newer preview; settling the latest clears it.
    machine.dispatch({ type: 'stage/holdTransformSettled', key, seq: entry!.seq - 1 });
    assert.ok(machine.getState().stage.pendingHoldTransforms[key]);
    machine.dispatch({ type: 'stage/holdTransformSettled', key, seq: entry!.seq });
    assert.equal(machine.getState().stage.pendingHoldTransforms[key], undefined);
  });

  it('cancelling a gesture drops the preview and calls clearPreviewControl', () => {
    const { machine, changes, cleared } = setup(true);
    machine.dispatch(move('entity.x', 0.6, 'move'));
    machine.dispatch(move('entity.x', 0.6, 'cancel'));
    assert.deepEqual(machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(changes.at(-1)?.entry, null);
    assert.deepEqual(cleared, [{ controlId: undefined, targetId: 'clouds' }]);
  });

  it('falls back to the local override op log when no session route is declared', () => {
    const { machine, changes, history } = setup(false);
    machine.dispatch(move('entity.x', 0.3, 'move'));
    machine.dispatch(move('entity.size', 1.4));
    assert.deepEqual(machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(changes.length, 0);
    assert.ok(history().length > 0);
  });

  it('routes hold scalar inspector controls (brush, dots, color), Book style knobs, and Scene ops straight to .pc (zero local op-log)', () => {
    const { machine, changes, history } = setup(true);
    machine.dispatch({
      type: 'ui/inspectorControlChanged',
      targetId: 'clouds',
      controlId: 'entity.brush',
      value: 0.4,
    });
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, changes.at(-1)!.entry!),
      { path: PC_PATH, scene: 'calm', holdId: 'clouds', brush: 0.4 },
    );

    machine.dispatch({
      type: 'ui/inspectorControlChanged',
      targetId: 'clouds',
      controlId: 'entity.dots',
      value: 1400,
    });
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, changes.at(-1)!.entry!),
      { path: PC_PATH, scene: 'calm', holdId: 'clouds', brush: 0.4, dots: 1400 },
    );

    // Style knobs (`style.glow`, `style.ground`) route to Book `style { ... }` in `.pc`.
    machine.dispatch({
      type: 'ui/inspectorControlChanged',
      targetId: null,
      controlId: 'style.glow',
      value: 1.5,
      gesturePhase: 'end',
    });
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, changes.at(-1)!.entry!),
      { path: PC_PATH, bookStyle: { glow: 1.5 } },
    );

    // Scene add / rename / remove route directly to `.pc` via `sceneOp`.
    machine.dispatch({
      type: 'ui/variantSaved',
      label: 'Storm',
    });
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, changes.at(-1)!.entry!),
      { path: PC_PATH, sceneOp: { kind: 'add', label: 'Storm', fromSceneIndex: 0 } },
    );

    machine.dispatch({
      type: 'ui/variantRenamed',
      variantId: 'calm',
      label: 'Dawn',
    });
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, changes.at(-1)!.entry!),
      { path: PC_PATH, sceneOp: { kind: 'rename', sceneIndex: 0, label: 'Dawn' } },
    );

    assert.equal(history().length, 0, 'routed Brushwork edits must never write to the unsaved local op-log');
  });

  it('never writes unsaved shadow VariationBranch.history entries on .pc sessions for unrouted sub-controls', () => {
    const { machine, changes, history } = setup(true);
    machine.dispatch({
      type: 'ui/inspectorControlChanged',
      targetId: 'clouds',
      controlId: 'entity.turn.yaw',
      value: 0.5,
    });
    assert.equal(changes.length, 0);
    assert.deepEqual(machine.getState().stage.pendingHoldTransforms, {});
    assert.equal(history().length, 0, '.pc sessions must never fall back to shadow VariationBranch.history');
  });

  it('routes Layers-drawer depth, entity visibility, entity delete, and Book look straight to .pc (zero local op-log)', () => {
    const { machine, changes, history } = setup(true);

    machine.dispatch({
      type: 'ui/layerDepthAdjusted',
      projectId: PROJECT_ID,
      layerId: 'clouds',
      depth: 0.42,
    });
    const depthEntry = changes.at(-1)?.entry;
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, depthEntry!),
      { path: PC_PATH, scene: 'calm', holdId: 'clouds', depth: 0.42 },
    );

    machine.dispatch({
      type: 'ui/entityVisibilityToggled',
      entityId: 'clouds',
    });
    const visEntry = changes.at(-1)?.entry;
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, visEntry!),
      { path: PC_PATH, scene: 'calm', holdId: 'clouds', depth: 0.42, visible: false },
    );

    machine.dispatch({
      type: 'ui/entityDeleted',
      entityId: 'clouds',
    });
    const delEntry = changes.at(-1)?.entry;
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, delEntry!),
      { path: PC_PATH, scene: 'calm', holdId: 'clouds', delete: true },
    );

    machine.dispatch({
      type: 'ui/inspectorControlChanged',
      targetId: null,
      controlId: 'style.paper',
      value: 0.45,
    });
    const styleEntry = changes.at(-1)?.entry;
    assert.deepEqual(
      buildBrushworkTransformParams(PC_PATH, machine.getState().stage.baseBook, styleEntry!),
      { path: PC_PATH, bookStyle: { paper: 0.45 } },
    );

    assert.equal(history().length, 0, 'none of depth/visibility/delete/bookStyle should pollute the unsaved local op-log');
  });

  it('routes session-backed .pc undo/redo exclusively to the single session stack and standalone books to host undo', () => {
    let sessionUndos = 0;
    let sessionRedos = 0;
    let hostUndos = 0;
    let hostRedos = 0;
    const host = {
      send: () => {},
      subscribe: () => () => {},
      authoring: {
        undo: () => {
          hostUndos += 1;
        },
        redo: () => {
          hostRedos += 1;
        },
      },
    } as unknown as StageHost;

    // 1. Session-backed .pc document: Cmd+Z / Cmd+Shift+Z ALWAYS calls sessionUndo/sessionRedo, never host.
    const routedMachine = createMachine<DotworkState, DotworkEvent, StageEngineDeps>({
      reducer: rootReducer,
      engines: [stageEngine],
      initialState,
      deps: {
        getStageHost: () => host,
        sessionUndo: () => {
          sessionUndos += 1;
        },
        sessionRedo: () => {
          sessionRedos += 1;
        },
      },
    });
    routedMachine.dispatch({
      type: 'stage/holdTransformRouteSynced',
      route: { projectId: PROJECT_ID, path: PC_PATH },
    });
    routedMachine.dispatch({
      type: 'stage/sessionSynced',
      canUndo: true,
      canRedo: true,
      cursor: 1,
      history: [{ id: 'c1', label: 'Move clouds', by: 'user' }],
      sources: [],
    });
    routedMachine.dispatch({ type: 'stage/historySynced', canUndo: false, canRedo: false });
    routedMachine.dispatch({ type: 'ui/historyUndone' });
    routedMachine.dispatch({ type: 'ui/historyRedone' });
    assert.equal(sessionUndos, 1);
    assert.equal(sessionRedos, 1);
    assert.equal(hostUndos, 0, 'clean session-backed .pc undo must call sessionUndo');
    assert.equal(hostRedos, 0, 'clean session-backed .pc redo must call sessionRedo');

    // When a transient host preview (Roll/Sweep) is active on a session doc, Cmd+Z unwinds it first.
    routedMachine.dispatch({ type: 'stage/historySynced', canUndo: true, canRedo: true });
    routedMachine.dispatch({ type: 'ui/historyUndone' });
    routedMachine.dispatch({ type: 'ui/historyRedone' });
    assert.equal(hostUndos, 1, 'transient Roll/Sweep preview undo is reachable');
    assert.equal(hostRedos, 1, 'transient Roll/Sweep preview redo is reachable');

    // 2. Standalone offline document (no session route/history): uses host authoring undo/redo.
    const offlineMachine = createMachine<DotworkState, DotworkEvent, StageEngineDeps>({
      reducer: rootReducer,
      engines: [stageEngine],
      initialState,
      deps: { getStageHost: () => host },
    });
    offlineMachine.dispatch({ type: 'stage/historySynced', canUndo: true, canRedo: true });
    offlineMachine.dispatch({ type: 'ui/historyUndone' });
    offlineMachine.dispatch({ type: 'ui/historyRedone' });
    assert.equal(hostUndos, 2);
    assert.equal(hostRedos, 2);
  });
});
