import assert from 'node:assert/strict';
import test from 'node:test';

import {
  clipBoxToViewport,
  createStageGeometryChannel,
  isWorldPxRectSpace,
  type RendererFact,
} from '../src/index.ts';

test('isWorldPxRectSpace and clipBoxToViewport enforce canonical rect contracts', () => {
  assert.equal(isWorldPxRectSpace({ rectSpace: 'world-px', surfaceKind: 'canvas' }), true);
  assert.equal(isWorldPxRectSpace({ rectSpace: 'normalized', surfaceKind: 'canvas' }), false);
  assert.equal(isWorldPxRectSpace({ surfaceKind: 'dom' }), true);
  assert.equal(isWorldPxRectSpace({ surfaceKind: 'canvas' }), false);

  assert.equal(clipBoxToViewport({ x: 0, y: 0, width: 0, height: 10 }), null);
  assert.equal(clipBoxToViewport({ x: Number.NaN, y: 0, width: 10, height: 10 }), null);
  assert.deepEqual(
    clipBoxToViewport({ x: -10, y: 20, width: 50, height: 40 }, { x: 0, y: 0, width: 100, height: 100 }),
    { x: 0, y: 20, width: 40, height: 40 },
  );
  // Fully scrolled offscreen -> null
  assert.equal(
    clipBoxToViewport({ x: 0, y: 200, width: 50, height: 40 }, { x: 0, y: 0, width: 100, height: 100 }),
    null,
  );
});

test('StageGeometryChannel: epoch purge, stale revision guard, clipping, instance disambiguation, 1-click child hit-test, and 60fps liveOnly', () => {
  const facts: RendererFact[] = [];
  const channel = createStageGeometryChannel({
    targetId: 'swiftui',
    space: 'world-px',
    emit: (f) => facts.push(f),
  });

  const epoch0 = channel.getEpoch();
  const ok = channel.commit({
    revision: 2,
    epoch: epoch0,
    viewport: { x: 0, y: 0, width: 400, height: 800 },
    nodes: [
      {
        nodeId: 'Workouts::frame',
        sourceId: 'comp:PulseWorkoutsScreen',
        frameId: 'comp:PulseWorkoutsScreen',
        role: 'frame',
        label: 'PulseWorkoutsScreen',
        bounds: { x: 0, y: 0, width: 400, height: 800 },
      },
      {
        nodeId: 'Workouts::row@0',
        sourceId: 'el:row',
        frameId: 'comp:PulseWorkoutsScreen',
        role: 'object',
        label: 'Tempo Run',
        bounds: { x: 20, y: 100, width: 360, height: 64 },
      },
      {
        nodeId: 'Workouts::row@1',
        sourceId: 'el:row',
        frameId: 'comp:PulseWorkoutsScreen',
        role: 'object',
        label: 'Coastal Ride',
        bounds: { x: 20, y: 180, width: 360, height: 64 },
      },
      {
        nodeId: 'Workouts::offscreen',
        sourceId: 'el:offscreen',
        role: 'object',
        bounds: { x: 20, y: 950, width: 360, height: 64 },
      },
    ],
  });
  assert.equal(ok, true);
  // Scrolled-off node was clipped out
  assert.equal(channel.getNode('Workouts::offscreen'), undefined);

  // Stale revision rejected
  assert.equal(
    channel.commit({
      revision: 1,
      epoch: epoch0,
      nodes: [{ nodeId: 'stale', sourceId: 'stale', bounds: { x: 0, y: 0, width: 10, height: 10 } }],
    }),
    false,
  );
  assert.equal(channel.getNode('stale'), undefined);

  // 1-click child selection ranks interactive child (`object`) above outer `frame` AND pins duplicate `sourceId` to instance @1!
  const hit = channel.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 100, y: 200 },
    intent: 'select',
    currentSelection: null,
  });
  assert.equal(hit.target?.ref.runtimeId, 'Workouts::row@1');
  assert.equal(hit.target?.ref.sourceId, 'el:row');
  assert.equal(hit.path.length, 2, 'frame + child row both in hit path');
  assert.equal(hit.path[0]?.role, 'frame');
  assert.equal(hit.path[1]?.role, 'object');
  // Flat rect map now points `el:row` strictly at instance @1 (y: 180), not @0!
  assert.equal(channel.getFlatRects()['el:row']?.y, 180);

  // 60fps `liveOnly: true` updates `observeSelection` WITHOUT emitting Redux `rectsUpdated` facts!
  const observedBoxes: Array<number | null> = [];
  const unsub = channel.observeSelection(
    [
      {
        targetId: 'swiftui',
        surfaceId: 'main',
        mountPath: [],
        runtimeId: 'Workouts::row@1',
        sourceId: 'el:row',
      },
    ],
    (u) => {
      const ov = u.overlays[0];
      observedBoxes.push(ov && ov.shape.kind === 'rect' ? ov.shape.box.y : null);
    },
  );
  assert.deepEqual(observedBoxes, [180]);

  const factCountBeforeLive = facts.length;
  channel.commit({
    revision: 3,
    epoch: epoch0,
    liveOnly: true,
    nodes: [
      {
        nodeId: 'Workouts::row@1',
        sourceId: 'el:row',
        role: 'object',
        bounds: { x: 20, y: 215, width: 360, height: 64 },
      },
    ],
  });
  assert.equal(facts.length, factCountBeforeLive, 'liveOnly must not dispatch Redux rectsUpdated');
  assert.deepEqual(observedBoxes, [180, 215], 'observeSelection received 60fps box update immediately');

  // resetEpoch purges all rects, emits empty overlays, and rejects late commits from the old epoch!
  channel.resetEpoch();
  assert.equal(observedBoxes[observedBoxes.length - 1], null, 'resetEpoch clears selection overlays');
  assert.deepEqual(channel.getFlatRects(), {});
  assert.equal(
    channel.commit({
      revision: 99,
      epoch: epoch0,
      nodes: [{ nodeId: 'late', sourceId: 'late', bounds: { x: 0, y: 0, width: 50, height: 50 } }],
    }),
    false,
    'late response from previous epoch is discarded',
  );

  unsub();
  channel.dispose();
});

test('StageGeometryChannel enforces Figma/Paperclip component-instance boundary on 1-click, drill-in, and deep-select', () => {
  const events: unknown[] = [];
  const channel = createStageGeometryChannel({
    targetId: 'swiftui',
    space: 'world-px',
    emit: (ev) => {
      events.push(ev);
    },
  });

  channel.commit({
    revision: 1,
    epoch: channel.getEpoch(),
    viewport: { x: 0, y: 0, width: 393, height: 852 },
    nodes: [
      {
        nodeId: 'screen-root',
        sourceId: 'screen-root',
        role: 'object',
        label: 'VStack',
        bounds: { x: 0, y: 0, width: 393, height: 852 },
      },
      {
        nodeId: 'title-text',
        sourceId: 'title-text',
        role: 'text',
        label: 'Pulse iOS',
        bounds: { x: 20, y: 40, width: 200, height: 28 },
      },
      // Row 2 instance + equal-area inner root + nested shadow subtitle leaf
      {
        nodeId: '61c99246-1',
        sourceId: '61c99246-1',
        role: 'object',
        label: 'PulseActivityRow',
        bounds: { x: 20, y: 540, width: 353, height: 66 },
      },
      {
        nodeId: '61c99246-1/hstack-0',
        sourceId: 'hstack-0',
        instancePath: ['61c99246-1'],
        role: 'object',
        label: 'HStack',
        bounds: { x: 20, y: 540, width: 353, height: 66 },
      },
      {
        nodeId: '61c99246-1/2fa824ee-1',
        sourceId: '2fa824ee-1',
        instancePath: ['61c99246-1'],
        role: 'object',
        label: 'subtitle',
        bounds: { x: 76, y: 576, width: 160, height: 15 },
      },
      {
        nodeId: '61c99246-1/title-1',
        sourceId: 'title-1',
        instancePath: ['61c99246-1'],
        role: 'object',
        label: 'title',
        bounds: { x: 76, y: 552, width: 160, height: 18 },
      },
    ],
  });

  // 1. Normal 1-click & hover on shadow subtitle select the atomic call-site instance (`61c99246-1`)!
  const hoverSub = channel.hitTest({
    requestId: 1,
    surfaceId: 'main',
    point: { x: 110, y: 582 },
    intent: 'hover',
    currentSelection: null,
  });
  assert.equal(hoverSub.target?.ref.runtimeId, '61c99246-1');
  assert.equal(hoverSub.target?.ref.virtId, '61c99246-1');
  assert.equal(hoverSub.target?.ref.instancePath, undefined);

  const clickSub = channel.hitTest({
    requestId: 2,
    surfaceId: 'main',
    point: { x: 110, y: 582 },
    intent: 'select',
    currentSelection: null,
  });
  assert.equal(clickSub.target?.ref.runtimeId, '61c99246-1');
  // Outermost -> innermost path places outer instance strictly before equal-area inner root
  const pathIds = clickSub.path.map((c) => c.ref.runtimeId);
  assert.deepEqual(pathIds, ['screen-root', '61c99246-1', '61c99246-1/hstack-0', '61c99246-1/2fa824ee-1']);

  // 2. Caller-authored top-level Text still selects directly on 1-click
  const clickTitle = channel.hitTest({
    requestId: 3,
    surfaceId: 'main',
    point: { x: 80, y: 52 },
    intent: 'select',
    currentSelection: null,
  });
  assert.equal(clickTitle.target?.ref.runtimeId, 'title-text');

  // 3. Cmd-click (`deep-select`) reaches straight inside the shadow subtree with `instancePath`
  const deepSub = channel.hitTest({
    requestId: 4,
    surfaceId: 'main',
    point: { x: 110, y: 582 },
    intent: 'deep-select',
    currentSelection: null,
  });
  assert.equal(deepSub.target?.ref.runtimeId, '61c99246-1/2fa824ee-1');
  assert.deepEqual(deepSub.target?.ref.instancePath, ['61c99246-1']);

  // 3b. Hovering with `deep: true` (AI comment mode) bypasses the instance boundary without selection side effects
  const eventsBeforeDeepHover = events.length;
  const deepHoverTitle = channel.hitTest({
    requestId: 40,
    surfaceId: 'main',
    point: { x: 110, y: 560 },
    intent: 'hover',
    deep: true,
    currentSelection: null,
  });
  assert.equal(deepHoverTitle.target?.ref.runtimeId, '61c99246-1/title-1');
  assert.deepEqual(deepHoverTitle.target?.ref.instancePath, ['61c99246-1']);
  assert.equal(events.length, eventsBeforeDeepHover);

  // 4. Once deep-selected inside `61c99246-1`, normal 1-click on a sibling shadow child stays inside
  const clickSiblingInside = channel.hitTest({
    requestId: 5,
    surfaceId: 'main',
    point: { x: 110, y: 560 },
    intent: 'select',
    currentSelection: deepSub.target!.ref,
  });
  assert.equal(clickSiblingInside.target?.ref.runtimeId, '61c99246-1/title-1');

  // 5. Double-click (`drill-in`) from `61c99246-1` steps cleanly forward one level into `61c99246-1/hstack-0`
  const drillIntoRow = channel.hitTest({
    requestId: 6,
    surfaceId: 'main',
    point: { x: 110, y: 582 },
    intent: 'drill-in',
    currentSelection: clickSub.target!.ref,
  });
  assert.equal(drillIntoRow.target?.ref.runtimeId, '61c99246-1/hstack-0');
  assert.deepEqual(drillIntoRow.target?.ref.instancePath, ['61c99246-1']);

  // 6. Double-click (`drill-in`) when instance was selected from sidebar (unprefixed `sourceId`)
  //    or with a multi-screen `Frame::` prefix still steps directly into the instance on the first try
  channel.commit({
    revision: 2,
    epoch: channel.getEpoch(),
    viewport: { x: 0, y: 0, width: 393, height: 852 },
    nodes: [
      {
        nodeId: 'MobileBranchTree::mDusk',
        sourceId: 'mDusk',
        role: 'object',
        label: 'mDusk',
        bounds: { x: 100, y: 100, width: 174, height: 248 },
      },
      {
        nodeId: 'MobileBranchTree::mDusk/cardRoot',
        sourceId: 'cardRoot',
        instancePath: ['MobileBranchTree::mDusk'],
        role: 'object',
        label: 'cardRoot',
        bounds: { x: 100, y: 100, width: 174, height: 248 },
      },
      {
        nodeId: 'MobileBranchTree::mDusk/btnLabel',
        sourceId: 'btnLabel',
        instancePath: ['MobileBranchTree::mDusk'],
        role: 'text',
        label: 'btnLabel',
        bounds: { x: 120, y: 300, width: 120, height: 28 },
      },
    ],
  });
  const sidebarDrillIn = channel.hitTest({
    requestId: 7,
    surfaceId: 'main',
    point: { x: 150, y: 312 },
    intent: 'drill-in',
    currentSelection: {
      targetId: 'swiftui',
      surfaceId: 'main',
      mountPath: [],
      runtimeId: 'mDusk',
      virtId: 'mDusk',
      sourceId: 'mDusk',
    },
  });
  assert.equal(sidebarDrillIn.target?.ref.runtimeId, 'MobileBranchTree::mDusk/cardRoot');
  assert.deepEqual(sidebarDrillIn.target?.ref.instancePath, ['MobileBranchTree::mDusk']);

  channel.dispose();
});
