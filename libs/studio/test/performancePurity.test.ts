import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { createFakeClock } from '../src/machines/testing.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';
import { particleInspectorAdapter } from '@dotwork/particle-host';
import type { BookDocument, NodeRect, RenderedEntity } from '@dotwork/particle-host/protocol';
import {
  getInspectorRegistryVersion,
  registerInspectorAdapter,
} from '../src/app/inspector.ts';
import { memoize } from '../src/app/memo.ts';
import {
  assignReconciled,
  assignReconciledKeyed,
  reconcileKeyedValue,
  reconcileValue,
} from '../src/app/reconcile.ts';
import { liveSignalTopicsForEvent } from '../src/session/client.ts';
import { doesPcUpdateAffectCanvas, isHtmlCanvasNoOpUpdate } from '../src/session/pcHtmlUpdate.ts';
import { selectLockedParamSet } from '../src/session/focusAndPatch.ts';
import {
  selectActiveBranch,
  selectActiveOverrides,
  selectActiveProject,
  selectActiveScope,
  selectEntityRows,
  selectExtraSelectedBoxes,
  selectHighlightedBox,
  selectInspectorSections,
  selectMultiSelectedItems,
  selectPeerSelectionBoxes,
  selectProjectedBook,
  selectRenderStyle,
  selectScopedNotes,
  selectSelectedBox,
  selectSelectedEntity,
  selectVisiblePins,
} from '../src/app/selectors.ts';
import { initialState } from '../src/app/state.ts';
import type { ProjectSummary } from '../src/domains/workspace/state.ts';

registerInspectorAdapter('dotwork/brushwork', particleInspectorAdapter, { isDefault: true });

const PROJECT: ProjectSummary = {
  id: 'perf-project',
  title: 'Perf Studio',
  collectionTitle: 'Benchmarks',
  bookId: 'bench',
  sceneIndex: 0,
  defaultLook: 'brushed',
  pipeline: { canvas: true, illustration: null, sketch: null },
};

const BOOK: BookDocument = {
  name: 'Perf Studio',
  entities: {
    sky: { shape: 'field' },
    sun: { shape: 'orb' },
    moon: { shape: 'orb' },
  },
  scenes: [
    {
      name: 'main',
      holds: {
        sky: { at: [0.5, 0.5], size: 1.0 },
        sun: { at: [0.3, 0.4], size: 0.25 },
        moon: { at: [0.7, 0.6], size: 0.2 },
      },
    },
  ],
};

const ENTITIES: RenderedEntity[] = [
  {
    id: 'sky',
    name: 'Sky',
    color: '#12151f',
    dots: 12000,
    indent: 0,
    bodyShape: null,
    at: [0.5, 0.5],
    size: 1.0,
    isBackdrop: true,
    normRect: { x: 0, y: 0, width: 1, height: 1 },
  },
  {
    id: 'sun',
    name: 'Sun',
    color: '#f5d796',
    dots: 8000,
    indent: 0,
    bodyShape: 'orb',
    at: [0.3, 0.4],
    size: 0.25,
    isBackdrop: false,
    normRect: { x: 0.2, y: 0.25, width: 0.2, height: 0.3 },
  },
  {
    id: 'moon',
    name: 'Moon',
    color: '#cdd6f4',
    dots: 6000,
    indent: 0,
    bodyShape: 'orb',
    at: [0.7, 0.6],
    size: 0.2,
    isBackdrop: false,
    normRect: { x: 0.6, y: 0.5, width: 0.18, height: 0.22 },
  },
];

function makeNodeRects(count: number, overrideIdx?: number, overrideX?: number): Record<string, NodeRect> {
  const out: Record<string, NodeRect> = {};
  for (let i = 0; i < count; i += 1) {
    const id = `node-${i}`;
    out[id] = {
      nodeId: id,
      sourceId: id,
      bounds: {
        x: i === overrideIdx && overrideX !== undefined ? overrideX : i * 10,
        y: i * 5,
        width: 80,
        height: 40,
      },
    };
  }
  return out;
}

function runInMachine<S extends Record<string, unknown>>(
  initial: S,
  mutate: (draft: S, prev: S) => void,
): S {
  const draft = { ...initial };
  let wrote = false;
  const proxy = new Proxy(draft, {
    set(target, prop, value) {
      wrote = true;
      (target as Record<PropertyKey, unknown>)[prop] = value;
      return true;
    },
  });
  mutate(proxy, initial);
  return wrote ? draft : initial;
}

function makeStudioMachine() {
  let seq = 0;
  const machine = createStudioRuntime({
    autoStartHostEffects: false,
    ids: () => `p-${++seq}`,
    nowIso: () => `2026-12-11T10:00:${String(seq).padStart(2, '0')}.000Z`,
  });
  machine.actions.appOpened({ projectId: PROJECT.id, projects: [PROJECT] });
  machine.actions.resizeCanvas({ size: { width: 1000, height: 600 } });
  machine.contexts.stage.in.bookLoaded({
    projectId: PROJECT.id,
    openProjectId: PROJECT.id,
    project: PROJECT,
    branchId: null,
    book: BOOK,
    sceneIndex: 0,
  });
  machine.contexts.stage.in.stageLoaded({
    sceneIndex: 0,
    entities: ENTITIES,
    rects: Object.fromEntries(ENTITIES.map((e) => [e.id, e.normRect])),
    palette: [{ hex: '#f5d796', entities: ['sun'] }],
    dotCount: 26000,
  });
  return { machine };
}

describe('Studio functional purity, structural sharing & memoization', () => {
  it('assignReconciled preserves exact references for 199/200 untouched rects and returns prev on no-op', () => {
    const initial = { rects: makeNodeRects(200) };

    // Identical clone -> Immer produces exact same root reference (zero writes)
    const noopNext = runInMachine(initial, (draft, prev) => {
      assignReconciled(draft, prev, 'rects', makeNodeRects(200));
    });
    assert.equal(noopNext, initial);
    assert.equal(noopNext.rects, initial.rects);

    // Patching 1 out of 200 rects preserves exact `===` identity on the other 199
    const patched = runInMachine(initial, (draft, prev) => {
      assignReconciled(draft, prev, 'rects', makeNodeRects(200, 42, 999));
    });
    assert.notEqual(patched, initial);
    assert.notEqual(patched.rects['node-42'], initial.rects['node-42']);
    assert.equal(patched.rects['node-42']?.bounds.x, 999);
    for (let i = 0; i < 200; i += 1) {
      if (i === 42) continue;
      assert.equal(
        patched.rects[`node-${i}`],
        initial.rects[`node-${i}`],
        `node-${i} should keep exact === reference`,
      );
    }
  });

  it('assignReconciledKeyed preserves unchanged element identities across reorder and insertion', () => {
    const initial = {
      items: [
        { id: 'a', label: 'Alpha', meta: { count: 1 } },
        { id: 'b', label: 'Beta', meta: { count: 2 } },
        { id: 'c', label: 'Gamma', meta: { count: 3 } },
      ],
    };

    // Identical array -> exact same root & array identity
    const noop = runInMachine(initial, (draft, prev) => {
      assignReconciledKeyed(
        draft,
        prev,
        'items',
        [
          { id: 'a', label: 'Alpha', meta: { count: 1 } },
          { id: 'b', label: 'Beta', meta: { count: 2 } },
          { id: 'c', label: 'Gamma', meta: { count: 3 } },
        ],
        (x) => x.id,
      );
    });
    assert.equal(noop, initial);
    assert.equal(noop.items, initial.items);

    // Reorder + update one + insert one -> unchanged items keep exact `===`
    const next = runInMachine(initial, (draft, prev) => {
      assignReconciledKeyed(
        draft,
        prev,
        'items',
        [
          { id: 'c', label: 'Gamma', meta: { count: 3 } },
          { id: 'a', label: 'Alpha!', meta: { count: 1 } },
          { id: 'd', label: 'Delta', meta: { count: 4 } },
          { id: 'b', label: 'Beta', meta: { count: 2 } },
        ],
        (x) => x.id,
      );
    });
    assert.equal(next.items[0], initial.items[2], 'reordered unchanged item c keeps ===');
    assert.equal(next.items[3], initial.items[1], 'reordered unchanged item b keeps ===');
    assert.notEqual(next.items[1], initial.items[0], 'mutated item a produces new ref');
    assert.equal(next.items[1]?.meta, initial.items[0]?.meta, 'untouched nested meta keeps ===');
    assert.equal(next.items[2]?.id, 'd');
  });

  it('assignReconciled leaves Immer draft untouched on deep-equal objects (root === prev)', () => {
    const base = { nested: { a: 1, list: [1, 2, 3], flag: true } };
    const same = runInMachine(base, (draft, prev) => {
      assignReconciled(draft, prev, 'nested', { a: 1, list: [1, 2, 3], flag: true });
    });
    assert.equal(same, base);
    assert.equal(same.nested, base.nested);
    assert.equal(same.nested.list, base.nested.list);
  });

  it('WeakMap memoize caches multi-argument combinations without 1-slot thrashing', () => {
    let calls = 0;
    const combine = memoize((obj: { x: number }, tag: string | null, flag: boolean) => {
      calls += 1;
      return { value: obj.x, tag, flag };
    });

    const a = { x: 1 };
    const b = { x: 2 };

    const r1 = combine(a, 'one', true);
    const r2 = combine(b, 'two', false);
    const r3 = combine(a, null, true);
    assert.equal(calls, 3);

    // Interleaved hits must all return exact cached references (no 1-slot thrashing)
    assert.equal(combine(a, 'one', true), r1);
    assert.equal(combine(b, 'two', false), r2);
    assert.equal(combine(a, null, true), r3);
    assert.equal(calls, 3);

    // New object identity computes fresh value
    const r4 = combine({ x: 1 }, 'one', true);
    assert.notEqual(r4, r1);
    assert.equal(calls, 4);
  });

  it('reducers preserve structural sharing on identical stage, session, and notes syncs', () => {
    const { machine } = makeStudioMachine();

    const roomPayload: Parameters<typeof machine.actions.syncRoom>[0] = {
      projectId: PROJECT.id,
      threads: [
        {
          id: 'thread-pin-1',
          status: 'open',
          version: 1,
          createdBy: { id: 'user-1', name: 'Craig', kind: 'human' },
          createdAtMs: 1733911200000,
          updatedAtMs: 1733911200000,
          anchor: {
            surface: 'stage',
            entityId: 'sun',
            localUv: [0.4, 0.5],
          },
        },
      ],
      messages: [
        {
          id: 'msg-1',
          threadId: 'thread-pin-1',
          actor: { id: 'user-1', name: 'Craig', kind: 'human' },
          text: 'Check contrast',
          atMs: 1733911200000,
        },
      ],
    };

    machine.contexts.stage.in.nodeRectsCaptured({ nodeRects: makeNodeRects(50) });
    machine.contexts.session.in.collaboratorsUpdated({
      collaborators: [
        { id: 'peer-1', name: 'Alex', kind: 'human', updatedAtMs: 1733911200000 },
        { id: 'peer-2', name: 'Sam', kind: 'human', updatedAtMs: 1733911200000 },
      ],
    });
    machine.actions.syncRoom(roomPayload);

    const before = machine.getState();

    // Re-sync identical snapshots -> exact same state slices
    machine.contexts.stage.in.nodeRectsCaptured({ nodeRects: makeNodeRects(50) });
    assert.equal(machine.getState().stage.nodeRects, before.stage.nodeRects);

    machine.contexts.session.in.collaboratorsUpdated({
      collaborators: [
        { id: 'peer-1', name: 'Alex', kind: 'human', updatedAtMs: 1733911200000 },
        { id: 'peer-2', name: 'Sam', kind: 'human', updatedAtMs: 1733911200000 },
      ],
    });
    assert.equal(machine.getState().session.collaborators, before.session.collaborators);

    machine.actions.syncRoom(structuredClone(roomPayload));
    assert.equal(machine.getState().notes.items, before.notes.items);

    // Patching 1 nodeRect out of 50 keeps the other 49 nodeRect references identical
    machine.contexts.stage.in.nodeRectsCaptured({ nodeRects: makeNodeRects(50, 7, 777) });
    const afterRect = machine.getState();
    assert.notEqual(afterRect.stage.nodeRects['node-7'], before.stage.nodeRects['node-7']);
    assert.equal(afterRect.stage.nodeRects['node-0'], before.stage.nodeRects['node-0']);
    assert.equal(afterRect.stage.nodeRects['node-49'], before.stage.nodeRects['node-49']);
  });

  it('all derived selectors remain Object.is-identical across 100 zoom/pan ticks', () => {
    const { machine } = makeStudioMachine();

    machine.actions.selectEntity('sun');
    machine.actions.selectEntity('moon', { mode: 'toggle' });
    machine.contexts.session.in.collaboratorsUpdated({
      collaborators: [
        { id: 'peer-1', name: 'Alex', kind: 'human', updatedAtMs: 1733911200000 },
      ],
    });
    machine.actions.syncRoom({
      projectId: PROJECT.id,
      threads: [
        {
          id: 'thread-pin-2',
          status: 'open',
          version: 1,
          createdBy: { id: 'user-1', name: 'Craig', kind: 'human' },
          createdAtMs: 1733911200000,
          updatedAtMs: 1733911200000,
          anchor: {
            surface: 'stage',
            entityId: 'sun',
            localUv: [0.3, 0.4],
          },
        },
      ],
      messages: [
        {
          id: 'msg-2',
          threadId: 'thread-pin-2',
          actor: { id: 'user-1', name: 'Craig', kind: 'human' },
          text: 'Glow radius',
          atMs: 1733911200000,
        },
      ],
    });

    const s0 = machine.getState();
    const baseline = {
      project: selectActiveProject(s0),
      overrides: selectActiveOverrides(s0),
      branch: selectActiveBranch(s0),
      rows: selectEntityRows(s0),
      selectedEntity: selectSelectedEntity(s0),
      selectedBox: selectSelectedBox(s0),
      extraBoxes: selectExtraSelectedBoxes(s0),
      highlightedBox: selectHighlightedBox(s0),
      peerBoxes: selectPeerSelectionBoxes(s0),
      scope: selectActiveScope(s0),
      notes: selectScopedNotes(s0),
      pins: selectVisiblePins(s0),
      book: selectProjectedBook(s0),
      renderStyle: selectRenderStyle(s0),
      sections: selectInspectorSections(s0),
      multiSelected: selectMultiSelectedItems(s0),
    };

    // Simulate 100 rapid 120Hz trackpad pan + pinch-zoom frames
    for (let i = 0; i < 100; i += 1) {
      machine.actions.panCanvas({
        delta: { x: i % 2 === 0 ? 4 : -3, y: i % 3 === 0 ? 2 : -1 },
        mousePosition: { x: 400, y: 300 },
        metaKey: false,
        ctrlKey: true,
        zoomFactor: i % 2 === 0 ? 1.02 : 0.985,
      });

      const s = machine.getState();
      assert.notEqual(s.canvas.transform, s0.canvas.transform, `tick ${i}: transform must update`);
      assert.equal(selectActiveProject(s), baseline.project, `tick ${i}: selectActiveProject`);
      assert.equal(selectActiveOverrides(s), baseline.overrides, `tick ${i}: selectActiveOverrides`);
      assert.equal(selectActiveBranch(s), baseline.branch, `tick ${i}: selectActiveBranch`);
      assert.equal(selectEntityRows(s), baseline.rows, `tick ${i}: selectEntityRows`);
      assert.equal(selectSelectedEntity(s), baseline.selectedEntity, `tick ${i}: selectSelectedEntity`);
      assert.equal(selectSelectedBox(s), baseline.selectedBox, `tick ${i}: selectSelectedBox`);
      assert.equal(selectExtraSelectedBoxes(s), baseline.extraBoxes, `tick ${i}: selectExtraSelectedBoxes`);
      assert.equal(selectHighlightedBox(s), baseline.highlightedBox, `tick ${i}: selectHighlightedBox`);
      assert.equal(selectPeerSelectionBoxes(s), baseline.peerBoxes, `tick ${i}: selectPeerSelectionBoxes`);
      assert.equal(selectActiveScope(s), baseline.scope, `tick ${i}: selectActiveScope`);
      assert.equal(selectScopedNotes(s), baseline.notes, `tick ${i}: selectScopedNotes`);
      assert.equal(selectVisiblePins(s), baseline.pins, `tick ${i}: selectVisiblePins`);
      assert.equal(selectProjectedBook(s), baseline.book, `tick ${i}: selectProjectedBook`);
      assert.equal(selectRenderStyle(s), baseline.renderStyle, `tick ${i}: selectRenderStyle`);
      assert.equal(selectInspectorSections(s), baseline.sections, `tick ${i}: selectInspectorSections`);
      assert.equal(selectMultiSelectedItems(s), baseline.multiSelected, `tick ${i}: selectMultiSelectedItems`);
    }
  });

  it('selectEntityRows preserves per-row === for untouched entities on hover change', () => {
    const { machine } = makeStudioMachine();

    const beforeRows = selectEntityRows(machine.getState());
    assert.equal(beforeRows.length, 3);

    machine.contexts.selection.in.entityHovered({ entityId: 'sun' });
    const afterRows = selectEntityRows(machine.getState());

    assert.equal(afterRows[0], beforeRows[0], 'untouched sky row keeps ===');
    assert.notEqual(afterRows[1], beforeRows[1], 'hovered sun row updates');
    assert.equal(afterRows[1]?.hovered, true);
    assert.equal(afterRows[2], beforeRows[2], 'untouched moon row keeps ===');
  });

  it('custom engine registry updates bump inspectorRegistryVersion and invalidate selectInspectorSections', () => {
    const { machine } = makeStudioMachine();
    machine.actions.selectEntity('sun');

    const s = machine.getState();
    const v0 = getInspectorRegistryVersion();
    const sectionsBefore = selectInspectorSections(s);
    assert.equal(selectInspectorSections(s), sectionsBefore, 'cache hit before HMR');

    // Simulate custom engine adapter HMR registration
    registerInspectorAdapter('test/hmr-engine', particleInspectorAdapter);

    const v1 = getInspectorRegistryVersion();
    assert.equal(v1, v0 + 1);
    const sectionsAfter = selectInspectorSections(s);
    assert.notEqual(sectionsAfter, sectionsBefore, 'HMR registry bump invalidates memoized sections');
  });

  it('pure reconcileValue and reconcileKeyedValue preserve exact === with zero Immer internals', () => {
    const rects0 = makeNodeRects(200);
    // Identical clone -> exact same root reference
    assert.equal(reconcileValue(rects0, makeNodeRects(200)), rects0);

    // 1 leaf changed -> 199/200 exact === references preserved
    const rects1 = reconcileValue(rects0, makeNodeRects(200, 17, 555));
    assert.notEqual(rects1, rects0);
    assert.equal(rects1['node-17']?.bounds.x, 555);
    for (let i = 0; i < 200; i += 1) {
      if (i === 17) continue;
      assert.equal(rects1[`node-${i}`], rects0[`node-${i}`]);
    }

    // Keyed array reorder preserves untouched item ===
    const list0 = [
      { id: 'x', meta: { v: 1 } },
      { id: 'y', meta: { v: 2 } },
    ];
    assert.equal(
      reconcileKeyedValue(
        list0,
        [
          { id: 'x', meta: { v: 1 } },
          { id: 'y', meta: { v: 2 } },
        ],
        (item) => item.id,
      ),
      list0,
    );
    const list1 = reconcileKeyedValue(
      list0,
      [
        { id: 'y', meta: { v: 2 } },
        { id: 'x', meta: { v: 99 } },
      ],
      (item) => item.id,
    );
    assert.equal(list1[0], list0[1]);
    assert.notEqual(list1[1], list0[0]);
    assert.equal(list1[1]?.meta.v, 99);
  });

  it('notes typingChanged is a zero-allocation O(1) no-op on assembled DotworkState (nextState === prevState)', () => {
    const { machine } = makeStudioMachine();
    const before = machine.getState();
    machine.contexts.notes.in.typingChanged({ threadId: 'main', typing: true });
    assert.equal(machine.getState(), before);
    machine.contexts.notes.in.typingChanged({ threadId: 'main', typing: false });
    assert.equal(machine.getState(), before);
  });

  it('liveSignalTopicsForEvent suppresses storms on streaming pc_updated, chat_delta, and volatile events', () => {
    assert.deepEqual(liveSignalTopicsForEvent('pc_updated', { streaming: true }), []);
    assert.deepEqual(liveSignalTopicsForEvent('chat_delta', { streaming: true }), []);
    assert.deepEqual(liveSignalTopicsForEvent('agent_step', {}), []);
    assert.deepEqual(liveSignalTopicsForEvent('presence_volatile', {}), []);
    assert.deepEqual(liveSignalTopicsForEvent('presence_changed', {}), []);
    assert.deepEqual(liveSignalTopicsForEvent('pc_updated', { streaming: false }), ['pc']);
    assert.deepEqual(liveSignalTopicsForEvent('reconcile_committed', {}), ['pc']);
    assert.deepEqual(liveSignalTopicsForEvent('staging_updated', {}), ['staging']);
    assert.deepEqual(liveSignalTopicsForEvent('room_message_appended', {}), ['room']);
  });

  it('doesPcUpdateAffectCanvas isolates off-screen .pc edits and honors bridged empty no-op commits', () => {
    const offscreenPayload = {
      path: 'settings.pc',
      htmlPatchesByCanvas: { 'settings.pc': [{ op: 'setText', frame: 0, path: [], value: 'Hi' }] },
      htmlOutputsByCanvas: {},
      mountedArtifactsUpdated: {},
    };
    assert.equal(doesPcUpdateAffectCanvas(offscreenPayload, 'home.pc'), false);
    assert.equal(doesPcUpdateAffectCanvas(offscreenPayload, 'settings.pc'), true);

    const bridgedNoOp = {
      path: 'home.pc',
      htmlPatchesByCanvas: { 'home.pc': [] },
      htmlOutputsByCanvas: {},
    };
    assert.equal(doesPcUpdateAffectCanvas(bridgedNoOp, 'home.pc'), true);
    assert.equal(isHtmlCanvasNoOpUpdate(bridgedNoOp, 'home.pc'), true);
  });

  it('selectLockedParamSet extracts locked controls cleanly without touching the DOM', () => {
    const { machine } = makeStudioMachine();
    const locked = selectLockedParamSet(machine.getState());
    assert.equal(locked instanceof Set, true);
    assert.equal(locked.size, 0);
  });

  it('assembleState skips untouched context views and returns cached state on repeated reads', () => {
    const { machine } = makeStudioMachine();
    const s0 = machine.getState();
    // Repeated reads with zero state transitions return the exact cached root reference
    for (let i = 0; i < 200; i += 1) {
      assert.equal(machine.getState(), s0);
    }

    // Zoom tick only mutates `canvas`; every other slice keeps exact === identity
    machine.actions.panCanvas({
      delta: { x: 0, y: 0 },
      mousePosition: { x: 500, y: 300 },
      metaKey: false,
      ctrlKey: true,
      zoomFactor: 1.05,
    });
    const s1 = machine.getState();
    assert.notEqual(s1, s0);
    assert.notEqual(s1.canvas, s0.canvas);
    assert.notEqual(s1.canvas.transform, s0.canvas.transform);
    assert.equal(s1.workspace, s0.workspace);
    assert.equal(s1.stage, s0.stage);
    assert.equal(s1.selection, s0.selection);
    assert.equal(s1.notes, s0.notes);
    assert.equal(s1.sources, s0.sources);
    assert.equal(s1.designer, s0.designer);
    assert.equal(s1.store, s0.store);
    assert.equal(s1.modals, s0.modals);
    assert.equal(s1.pipeline, s0.pipeline);
    assert.equal(s1.session, s0.session);
    assert.equal(machine.getState(), s1);
  });

  it('continuous zoom with connected collaborators arms presenceSync once instead of storming per tick', async () => {
    const clock = createFakeClock();
    let presenceCalls = 0;
    let lastSyncedZoom = 0;
    const stubClient = {
      syncContext: async (focus: Record<string, unknown>) => {
        presenceCalls += 1;
        lastSyncedZoom = Number((focus.viewport as { zoom?: number } | undefined)?.zoom ?? 0);
      },
    } as unknown as NonNullable<Parameters<typeof createStudioRuntime>[0]>['sessionClient'];

    const machine = createStudioRuntime({
      clock,
      autoStartHostEffects: false,
      sessionClient: stubClient,
      buildFocusContext: (st) => ({
        lockedParams: [],
        layers: [],
        controls: [],
        viewport: {
          x: st.canvas.transform.x,
          y: st.canvas.transform.y,
          zoom: st.canvas.transform.z,
          width: st.canvas.size.width,
          height: st.canvas.size.height,
        },
      }),
    });
    machine.actions.appOpened({ projectId: PROJECT.id, projects: [PROJECT] });
    machine.actions.resizeCanvas({ size: { width: 1000, height: 600 } });
    machine.contexts.session.in.collaboratorsUpdated({
      collaborators: [
        {
          id: 'peer-1',
          principalId: 'peer-1',
          name: 'Remote Peer',
          kind: 'human',
          updatedAtMs: 1733911200000,
        },
      ],
    });
    assert.equal(machine.contexts.session.views.ui().presenceState, 'idle');

    // First zoom tick schedules the 450ms presence sync
    machine.actions.panCanvas({
      delta: { x: 0, y: 0 },
      mousePosition: { x: 500, y: 300 },
      metaKey: false,
      ctrlKey: true,
      zoomFactor: 1.03,
    });
    assert.equal(machine.contexts.session.views.ui().presenceState, 'scheduled');
    const scheduledSnap = machine.contexts.session.getSnapshot();

    // Subsequent 59 zoom ticks while scheduled must NOT touch the session context at all
    for (let i = 0; i < 59; i += 1) {
      machine.actions.panCanvas({
        delta: { x: 0, y: 0 },
        mousePosition: { x: 500, y: 300 },
        metaKey: false,
        ctrlKey: true,
        zoomFactor: 1.03,
      });
      assert.equal(
        machine.contexts.session.getSnapshot(),
        scheduledSnap,
        `zoom tick ${i + 2} should not re-dispatch presenceSyncScheduled`,
      );
    }

    // Advancing 450ms flushes presence once with the latest zoom and returns to idle
    clock.advance(450);
    await new Promise<void>((r) => setImmediate(r));
    assert.equal(presenceCalls, 1);
    assert.equal(lastSyncedZoom, machine.getState().canvas.transform.z);
    assert.equal(machine.contexts.session.views.ui().presenceState, 'idle');
    machine.dispose();
  });
});
