import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  computeEdgeAutoPan,
  computeGroupSnapDelta,
  type Box,
  type EngineSelectionManipulator,
  type NodeRect,
  type PcLayerTree,
} from '@dotwork/stage-protocol';
import {
  canMoveSelectedGroup,
  normalizeMarqueeBox,
  planMultiSelectionMove,
  resolveMarqueeSelection,
} from '../src/domains/selection/marquee.ts';
import { initialState } from '../src/app/state.ts';
import { rootReducer } from '../src/app/reducer.ts';

function makeRect(nodeId: string, box: Box, sourceId = nodeId): NodeRect {
  return { nodeId, sourceId, bounds: box };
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

describe('Canvas marquee drag-to-select', () => {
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

  it('excludes enclosing containers when drag starts inside a frame or row', () => {
    const { pcTree, nodeRects } = buildSampleTreeAndRects();

    // Drag starts inside PlaygroundCard empty middle space across header + actions
    const cardChildHits = resolveMarqueeSelection({
      start: { x: 110, y: 220 },
      current: { x: 360, y: 290 },
      pcTree,
      nodeRects,
    });
    assert.deepEqual(cardChildHits, ['actions']);

    // Drag starts inside `actions` across primaryBtn + ghostBtn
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

    const normalHits = resolveMarqueeSelection({
      start: { x: 360, y: 95 },
      current: { x: 470, y: 135 },
      pcTree,
      nodeRects,
      deep: false,
    });
    assert.deepEqual(normalHits, ['badge-inst']);

    const deepHits = resolveMarqueeSelection({
      start: { x: 360, y: 95 },
      current: { x: 470, y: 135 },
      pcTree,
      nodeRects,
      deep: true,
    });
    assert.deepEqual(deepHits, ['badge-inner']);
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

  it('reduces ui/entitiesMarqueeSelected cleanly for replace, additive live-shrink, and cancel restore', () => {
    let state = initialState;
    const stamp = <T extends Record<string, unknown>>(ev: T, seq: number) => ({
      ...ev,
      id: `marquee-test-${seq}`,
      at: '2026-01-01T00:00:00Z',
    });

    // 1. Replace selection with 2 marquee-hit buttons
    state = rootReducer(state, stamp({
      type: 'ui/entitiesMarqueeSelected' as const,
      entityIds: ['primaryBtn', 'ghostBtn'],
      additive: false,
    }, 1));
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn']);
    assert.equal(state.selection.entityId, 'primaryBtn');

    // 2. Shift-drag additive over [eyebrow, heading] relative to base ['primaryBtn', 'ghostBtn']
    state = rootReducer(state, stamp({
      type: 'ui/entitiesMarqueeSelected' as const,
      entityIds: ['eyebrow', 'heading'],
      baseEntityIds: ['primaryBtn', 'ghostBtn'],
      additive: true,
    }, 2));
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn', 'eyebrow', 'heading']);

    // 3. Shrinking Shift-drag marquee back to only ['eyebrow'] live-unselects 'heading' while preserving base
    state = rootReducer(state, stamp({
      type: 'ui/entitiesMarqueeSelected' as const,
      entityIds: ['eyebrow'],
      baseEntityIds: ['primaryBtn', 'ghostBtn'],
      additive: true,
    }, 3));
    assert.deepEqual(state.selection.entityIds, ['primaryBtn', 'ghostBtn', 'eyebrow']);

    // 4. Empty non-additive drag clears selection cleanly
    state = rootReducer(state, stamp({
      type: 'ui/entitiesMarqueeSelected' as const,
      entityIds: [],
      additive: false,
    }, 4));
    assert.deepEqual(state.selection.entityIds, []);
    assert.equal(state.selection.entityId, null);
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
      assert.equal(movePlans[0]!.ops.length, 2);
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

  it('computes smooth edge auto-pan deltas and magnetic group snap guides', () => {
    const stageRect: Box = { x: 100, y: 50, width: 800, height: 600 };
    assert.deepEqual(computeEdgeAutoPan({ x: 500, y: 350 }, stageRect), { x: 0, y: 0 });

    const rightEdge = computeEdgeAutoPan({ x: 895, y: 350 }, stageRect);
    assert.ok(rightEdge.x > 0 && rightEdge.x <= 22);
    assert.equal(rightEdge.y, 0);

    const topLeftOutside = computeEdgeAutoPan({ x: 50, y: 10 }, stageRect);
    assert.ok(topLeftOutside.x < 0 && topLeftOutside.x >= -22);
    assert.ok(topLeftOutside.y < 0 && topLeftOutside.y >= -22);

    const snapped = computeGroupSnapDelta({
      groupBox: { x: 100, y: 100, width: 200, height: 100 },
      dxWorld: 48,
      dyWorld: 20,
      zoom: 1,
      snapTargets: [{ x: 150, y: 300, width: 120, height: 80 }],
    });
    assert.equal(snapped.dxWorld, 50);
    assert.equal(snapped.guideX, 150);
    assert.equal(snapped.guideY, null);

    const unsnapped = computeGroupSnapDelta({
      groupBox: { x: 100, y: 100, width: 200, height: 100 },
      dxWorld: 48,
      dyWorld: 20,
      zoom: 1,
      snapTargets: [{ x: 150, y: 300, width: 120, height: 80 }],
      disableSnap: true,
    });
    assert.equal(unsnapped.dxWorld, 48);
    assert.equal(unsnapped.guideX, null);
  });
});
