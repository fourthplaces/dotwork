import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  createStageGeometryChannel,
  type Box,
  type EngineSelectionManipulator,
  type NodeRect,
  type PcLayerTree,
} from '@dotwork/stage-protocol';
import {
  normalizeMarqueeBox,
  resolveMarqueeSelection,
  resolveSelectAllIds,
} from '../src/domains/selection/marquee.ts';
import {
  canMoveSelectedGroup,
  planMultiSelectionMove,
} from '../src/domains/selection/groupMove.ts';
import { createStudioCommandRegistry } from '../src/commands/registry.ts';
import { initialState, type DotworkState } from '../src/app/state.ts';
import { rootReducer } from '../src/app/reducer.ts';

function makeRect(nodeId: string, box: Box, sourceId = nodeId): NodeRect {
  return { nodeId, sourceId, bounds: box };
}

function stamp<T extends Record<string, unknown>>(ev: T, seq: number) {
  return {
    ...ev,
    id: `marquee-test-${seq}`,
    at: '2026-01-01T00:00:00Z',
  };
}

function buildSampleTreeAndRects(): {
  pcTree: PcLayerTree;
  nodeRects: Record<string, NodeRect>;
} {
  const pcTree: PcLayerTree = {
    entry: 'canvas.pc',
    target: 'html',
    nodes: [
      {
        virtId: 'card-root',
        sourceId: 'card-root',
        kind: 'component',
        label: 'PlaygroundCard',
        children: [
          {
            virtId: 'header',
            sourceId: 'header',
            kind: 'element',
            label: 'header',
            children: [
              { virtId: 'eyebrow', sourceId: 'eyebrow', kind: 'element', label: 'eyebrow' },
              { virtId: 'heading', sourceId: 'heading', kind: 'element', label: 'heading' },
            ],
          },
          {
            virtId: 'actions',
            sourceId: 'actions',
            kind: 'element',
            label: 'actions',
            children: [
              { virtId: 'primaryBtn', sourceId: 'primaryBtn', kind: 'element', label: 'primaryBtn' },
              { virtId: 'ghostBtn', sourceId: 'ghostBtn', kind: 'element', label: 'ghostBtn' },
            ],
          },
          {
            virtId: 'badge-inst',
            sourceId: 'badge-inst',
            kind: 'instance',
            label: 'Badge',
            children: [
              { virtId: 'badge-inner', sourceId: 'badge-inner', kind: 'element', label: 'inner' },
            ],
          },
        ],
      },
      {
        virtId: 'site-root',
        sourceId: 'site-root',
        kind: 'component',
        label: 'SampleWebsite',
        children: [
          { virtId: 'site-nav', sourceId: 'site-nav', kind: 'element', label: 'nav' },
        ],
      },
    ],
  };

  const nodeRects: Record<string, NodeRect> = {
    'card-root': makeRect('card-root', { x: 80, y: 80, width: 420, height: 240 }),
    header: makeRect('header', { x: 104, y: 104, width: 240, height: 100 }),
    eyebrow: makeRect('eyebrow', { x: 104, y: 104, width: 140, height: 24 }),
    heading: makeRect('heading', { x: 104, y: 136, width: 220, height: 34 }),
    actions: makeRect('actions', { x: 104, y: 248, width: 372, height: 40 }),
    primaryBtn: makeRect('primaryBtn', { x: 104, y: 250, width: 110, height: 36 }),
    ghostBtn: makeRect('ghostBtn', { x: 222, y: 250, width: 130, height: 36 }),
    'badge-inst': makeRect('badge-inst', { x: 380, y: 104, width: 80, height: 24 }),
    'badge-inner': makeRect('badge-inner', { x: 384, y: 108, width: 72, height: 16 }),
    'site-root': makeRect('site-root', { x: 560, y: 80, width: 480, height: 320 }),
    'site-nav': makeRect('site-nav', { x: 580, y: 100, width: 440, height: 48 }),
  };

  return { pcTree, nodeRects };
}

function buildWorkspaceState(): DotworkState {
  const { pcTree, nodeRects } = buildSampleTreeAndRects();
  return {
    ...initialState,
    workspace: { ...initialState.workspace, screen: 'workspace' },
    session: { ...initialState.session, pcTree },
    stage: { ...initialState.stage, nodeRects },
  };
}

describe('Canvas marquee drag-to-select, group move & global store Select All', () => {
  it('normalizes reverse-direction drag boxes cleanly', () => {
    assert.deepEqual(normalizeMarqueeBox({ x: 300, y: 250 }, { x: 100, y: 50 }), {
      x: 100,
      y: 50,
      width: 200,
      height: 200,
    });
  });

  it('selects top-level artboards without duplicating nested descendants when dragging from empty backdrop', () => {
    const { pcTree, nodeRects } = buildSampleTreeAndRects();
    const hits = resolveMarqueeSelection({
      start: { x: 20, y: 20 },
      current: { x: 700, y: 360 },
      pcTree,
      nodeRects,
    });
    assert.deepEqual(hits, ['card-root', 'site-root']);
  });

  it('excludes enclosing containers when drag starts inside a frame or row (keeping leaf under start)', () => {
    const { pcTree, nodeRects } = buildSampleTreeAndRects();

    const cardChildHits = resolveMarqueeSelection({
      start: { x: 110, y: 220 },
      current: { x: 360, y: 290 },
      pcTree,
      nodeRects,
    });
    assert.deepEqual(cardChildHits, ['actions']);

    const buttonHits = resolveMarqueeSelection({
      start: { x: 106, y: 252 },
      current: { x: 340, y: 286 },
      pcTree,
      nodeRects,
    });
    assert.deepEqual(buttonHits, ['primaryBtn', 'ghostBtn']);
  });

  it('deep-selects leaf elements when Cmd/Ctrl (deep) is held', () => {
    const { pcTree, nodeRects } = buildSampleTreeAndRects();
    const hits = resolveMarqueeSelection({
      start: { x: 20, y: 245 },
      current: { x: 360, y: 295 },
      pcTree,
      nodeRects,
      deep: true,
    });
    assert.deepEqual(hits, ['primaryBtn', 'ghostBtn']);
  });

  it('stops at component instance boundaries normally and drills in with deep mode', () => {
    const { pcTree, nodeRects } = buildSampleTreeAndRects();

    assert.deepEqual(
      resolveMarqueeSelection({
        start: { x: 360, y: 95 },
        current: { x: 470, y: 135 },
        pcTree,
        nodeRects,
        deep: false,
      }),
      ['badge-inst'],
    );

    assert.deepEqual(
      resolveMarqueeSelection({
        start: { x: 360, y: 95 },
        current: { x: 470, y: 135 },
        pcTree,
        nodeRects,
        deep: true,
      }),
      ['badge-inner'],
    );
  });

  it('supports flat entity fallback skipping backdrop entities', () => {
    const hits = resolveMarqueeSelection({
      start: { x: 0, y: 0 },
      current: { x: 250, y: 250 },
      entities: [
        { id: 'bg', box: { x: 0, y: 0, width: 800, height: 600 }, isBackdrop: true },
        { id: 'boat', box: { x: 50, y: 60, width: 80, height: 40 } },
        { id: 'moon', box: { x: 180, y: 40, width: 40, height: 40 } },
        { id: 'far', box: { x: 500, y: 400, width: 40, height: 40 } },
      ],
    });
    assert.deepEqual(hits, ['boat', 'moon']);
  });

  it('reduces marqueeStarted/Updated/Committed/Cancelled purely in the global store with zero-churn updates', () => {
    let state = buildWorkspaceState();

    // 1. Start marquee dragging across both buttons inside `actions`
    state = rootReducer(
      state,
      stamp(
        {
          type: 'ui/marqueeStarted' as const,
          start: { x: 106, y: 252 },
          current: { x: 340, y: 286 },
          additive: false,
          deep: false,
        },
        1,
      ),
    );
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn']);
    assert.equal(state.selection.entityId, 'primaryBtn');
    assert.deepEqual(state.selection.marqueeOrigin?.entityIds, []);

    // 2. Identical marqueeUpdated produces zero state churn (identical selection reference)
    const beforeSame = state.selection;
    state = rootReducer(
      state,
      stamp(
        {
          type: 'ui/marqueeUpdated' as const,
          start: { x: 106, y: 252 },
          current: { x: 342, y: 286 },
          additive: false,
          deep: false,
        },
        2,
      ),
    );
    assert.equal(state.selection, beforeSame);

    // 3. Commit clears marqueeOrigin while preserving selected buttons
    state = rootReducer(
      state,
      stamp(
        {
          type: 'ui/marqueeCommitted' as const,
          start: { x: 106, y: 252 },
          current: { x: 340, y: 286 },
          additive: false,
          deep: false,
        },
        3,
      ),
    );
    assert.equal(state.selection.marqueeOrigin, null);
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn']);

    // 4. Additive Shift-marquee over header children, live-shrink, then Escape cancel restores buttons
    state = rootReducer(
      state,
      stamp(
        {
          type: 'ui/marqueeStarted' as const,
          start: { x: 106, y: 106 },
          current: { x: 300, y: 165 },
          additive: true,
          deep: false,
        },
        4,
      ),
    );
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn', 'eyebrow', 'heading']);

    state = rootReducer(
      state,
      stamp(
        {
          type: 'ui/marqueeUpdated' as const,
          start: { x: 106, y: 106 },
          current: { x: 160, y: 120 },
          additive: true,
          deep: false,
        },
        5,
      ),
    );
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn', 'eyebrow']);

    state = rootReducer(state, stamp({ type: 'ui/marqueeCancelled' as const }, 6));
    assert.equal(state.selection.marqueeOrigin, null);
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn']);
  });

  it('reduces ui/selectAllRequested through the global store with progressive hierarchy step-up', () => {
    let state = buildWorkspaceState();

    // 1. Nothing selected -> selects all top-level artboards
    state = rootReducer(state, stamp({ type: 'ui/selectAllRequested' as const }, 10));
    assert.deepEqual(state.selection.entityIds, ['card-root', 'site-root']);

    // 2. Select nested button `primaryBtn`, then press Select All 3 times to step up hierarchy
    state = rootReducer(
      state,
      stamp({ type: 'ui/entitySelected' as const, entityId: 'primaryBtn' }, 11),
    );
    assert.deepEqual(state.selection.entityIds, ['primaryBtn']);

    state = rootReducer(state, stamp({ type: 'ui/selectAllRequested' as const }, 12));
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn']);

    state = rootReducer(state, stamp({ type: 'ui/selectAllRequested' as const }, 13));
    assert.deepEqual(state.selection.entityIds, ['header', 'actions', 'badge-inst']);

    state = rootReducer(state, stamp({ type: 'ui/selectAllRequested' as const }, 14));
    assert.deepEqual(state.selection.entityIds, ['card-root', 'site-root']);

    // 3. Flat-entity fallback skips hidden and backdrop entities
    assert.deepEqual(
      resolveSelectAllIds({
        entities: [
          { id: 'bg', isBackdrop: true },
          { id: 'hidden', hidden: true },
          { id: 'boat' },
          { id: 'moon' },
        ],
      }),
      ['boat', 'moon'],
    );

    // 4. Command registry routes Mod+A on canvas to ui/selectAllRequested and leaves typing untouched
    const registry = createStudioCommandRegistry();
    const fakeCtrlA = {
      key: 'a',
      code: 'KeyA',
      ctrlKey: true,
      metaKey: false,
      shiftKey: false,
      altKey: false,
    } as unknown as KeyboardEvent;

    const matched = registry.matchKeyEvent(fakeCtrlA, state, false);
    assert.equal(matched?.id, 'selection.select_all');
    assert.equal(registry.matchKeyEvent(fakeCtrlA, state, true), null);

    const dispatched: Array<{ type: string }> = [];
    matched!.run({
      state,
      dispatch: (ev) => dispatched.push(ev),
    });
    assert.deepEqual(dispatched, [{ type: 'ui/selectAllRequested' }]);
  });

  it('plans atomic multi-selection group moves and nudges across movable frames', () => {
    const fakeManipulator: EngineSelectionManipulator = {
      describeSelection(ctx) {
        const isFrame = ctx.entityId === 'card-root' || ctx.entityId === 'site-root';
        return {
          canMove: isFrame,
          canResizeBox: isFrame,
          canScale: isFrame,
          canRotate: !isFrame,
        };
      },
      planTransform(gesture, ctx) {
        if (ctx.entityId !== 'card-root' && ctx.entityId !== 'site-root') return null;
        if (gesture.kind === 'move' && gesture.phase === 'end') {
          const z = Math.max(0.1, ctx.zoom || 1);
          return {
            kind: 'pcMutate',
            label: `Move ${ctx.entityLabel}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: ctx.entityId,
                x: Math.round(gesture.startBox.x + gesture.dxScreen / z),
                y: Math.round(gesture.startBox.y + gesture.dyScreen / z),
                width: ctx.box.width,
                height: ctx.box.height,
              },
            ],
          };
        }
        if (gesture.kind === 'nudge') {
          return {
            kind: 'pcMutate',
            label: `Nudge ${ctx.entityLabel}`,
            ops: [
              {
                op: 'setFrameBounds',
                targetId: ctx.entityId,
                x: Math.round(ctx.box.x + (gesture.dxPx ?? 0)),
                y: Math.round(ctx.box.y + (gesture.dyPx ?? 0)),
                width: ctx.box.width,
                height: ctx.box.height,
              },
            ],
          };
        }
        return null;
      },
    };

    const frameItems = [
      { id: 'card-root', label: 'PlaygroundCard', box: { x: 80, y: 80, width: 420, height: 240 } },
      { id: 'site-root', label: 'SampleWebsite', box: { x: 560, y: 80, width: 480, height: 320 } },
    ];
    const baseCtx = {
      manipulator: fakeManipulator,
      items: frameItems,
      stageSize: { width: 1200, height: 800 },
      zoom: 0.5,
      inspectorSections: [],
    };

    assert.equal(canMoveSelectedGroup(baseCtx), true);
    assert.equal(
      canMoveSelectedGroup({
        ...baseCtx,
        items: [
          { id: 'primaryBtn', label: 'primaryBtn', box: { x: 104, y: 250, width: 110, height: 36 } },
          { id: 'ghostBtn', label: 'ghostBtn', box: { x: 222, y: 250, width: 130, height: 36 } },
        ],
      }),
      false,
    );

    const movePlans = planMultiSelectionMove(baseCtx, { dxWorld: 40, dyWorld: -20, mode: 'move' });
    assert.equal(movePlans.length, 1);
    assert.equal(movePlans[0]!.kind, 'pcMutate');
    if (movePlans[0]!.kind === 'pcMutate') {
      assert.equal(movePlans[0]!.label, 'Move 2 items');
      assert.deepEqual(movePlans[0]!.ops, [
        { op: 'setFrameBounds', targetId: 'card-root', x: 120, y: 60, width: 420, height: 240 },
        { op: 'setFrameBounds', targetId: 'site-root', x: 600, y: 60, width: 480, height: 320 },
      ]);
    }

    const nudgePlans = planMultiSelectionMove(baseCtx, { dxWorld: 10, dyWorld: 0, mode: 'nudge' });
    assert.equal(nudgePlans.length, 1);
    if (nudgePlans[0]!.kind === 'pcMutate') {
      assert.equal(nudgePlans[0]!.label, 'Nudge 2 items');
      assert.deepEqual(nudgePlans[0]!.ops, [
        { op: 'setFrameBounds', targetId: 'card-root', x: 90, y: 80, width: 420, height: 240 },
        { op: 'setFrameBounds', targetId: 'site-root', x: 570, y: 80, width: 480, height: 320 },
      ]);
    }
  });

  it('supports engine-owned StageGeometryChannel.hitTestBox and preserves engine NodeRef in store', () => {
    const channel = createStageGeometryChannel({
      targetId: 'custom/demo',
      space: 'world-px',
      emit: () => {},
    });
    channel.commit({
      revision: 1,
      nodes: [
        { nodeId: 'surface', sourceId: 'surface', role: 'surface', bounds: { x: 0, y: 0, width: 800, height: 600 } },
        { nodeId: 'card', sourceId: 'card', role: 'frame', bounds: { x: 50, y: 50, width: 300, height: 200 } },
        { nodeId: 'btnA', sourceId: 'btnA', role: 'object', bounds: { x: 70, y: 120, width: 80, height: 36 } },
        { nodeId: 'btnB', sourceId: 'btnB', role: 'object', bounds: { x: 170, y: 120, width: 80, height: 36 } },
      ],
    });

    // Dragging inside `card` across `btnA` + `btnB` excludes enclosing `card` and `surface`
    const boxRes = channel.hitTestBox({
      requestId: 7,
      surfaceId: 'main',
      start: { x: 60, y: 110 },
      current: { x: 260, y: 165 },
    });
    assert.equal(boxRes.requestId, 7);
    assert.deepEqual(
      boxRes.targets.map((t) => t.ref.runtimeId),
      ['btnA', 'btnB'],
    );

    // Engine-owned resolvedHits preserve exact engine NodeRef (mountPath / componentRef) on single hit
    let state = buildWorkspaceState();
    const mountRef = {
      targetId: 'custom/demo',
      surfaceId: 'main' as const,
      mountPath: ['mount-hero'],
      runtimeId: 'btnA',
      virtId: 'btnA',
      sourceId: 'btnA',
    };
    state = rootReducer(
      state,
      stamp(
        {
          type: 'ui/marqueeCommitted' as const,
          start: { x: 60, y: 110 },
          current: { x: 140, y: 160 },
          additive: false,
          deep: false,
          resolvedHits: [{ id: 'btnA', ref: mountRef }],
        },
        99,
      ),
    );
    assert.deepEqual(state.selection.entityIds, ['btnA']);
    assert.deepEqual(state.selection.selectedRef, mountRef);
  });
});
