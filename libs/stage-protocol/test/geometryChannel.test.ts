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
