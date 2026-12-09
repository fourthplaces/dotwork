import test from 'node:test';
import assert from 'node:assert/strict';
import type { EngineCapabilities, PlaytestTimelineSnapshot } from '@dotwork/stage-protocol';
import {
  resolveActiveBarCapabilities,
  translateTimelineEditToPcOp,
} from '../src/domains/stage/barCapabilities.ts';
import { rootReducer } from '../src/app/reducer.ts';
import { initialState } from '../src/app/state.ts';

function makeCaps(overrides: Partial<EngineCapabilities>): EngineCapabilities {
  return {
    targetId: 'html',
    label: 'HTML',
    clockModel: 'static',
    supportsNodeRects: true,
    supportsComputedProps: true,
    supportsVariants: true,
    supportsTimeline: false,
    supportsScenes: false,
    supportsDrivers: false,
    supportsCues: false,
    supportsRollSweep: false,
    supportsCutout: false,
    supportsMultiSurface: false,
    supportsChildMounts: true,
    supportsBundleExport: false,
    ...overrides,
  };
}

const sampleTimeline: PlaytestTimelineSnapshot = {
  durationSeconds: 4,
  currentTimeSeconds: 1,
  fps: 30,
  markers: [
    { id: 'idle', label: 'idle', timeSeconds: 0 },
    { id: 'launch', label: 'launch', timeSeconds: 1.5 },
  ],
};

test('resolveActiveBarCapabilities resolves Document -> Mounted Child -> Selected Node universally', () => {
  const htmlCaps = makeCaps({ targetId: 'html', label: 'HTML', clockModel: 'static' });
  const tools = [
    { id: 'select', label: 'Select' },
    { id: 'frame', label: 'Frame' },
  ];

  // 1. Static HTML root shows Canvas + Direct, hides Animate
  const htmlOnly = resolveActiveBarCapabilities({
    rootCapabilities: htmlCaps,
    canvasTools: tools,
    hasDirectPrompt: true,
  });
  assert.deepEqual(
    htmlOnly.lenses.map((l) => l.id),
    ['canvas', 'direct'],
  );
  assert.equal(htmlOnly.resolved.timeline, null);

  // 1b. HTML component declaring `blend time` reports a live timeline and wakes up the Animate lens!
  const htmlWithBlendTime = resolveActiveBarCapabilities({
    rootCapabilities: htmlCaps,
    canvasTools: tools,
    playtestTimeline: sampleTimeline,
    hasDirectPrompt: true,
  });
  assert.deepEqual(
    htmlWithBlendTime.lenses.map((l) => l.id),
    ['canvas', 'animate', 'direct'],
  );
  assert.equal(htmlWithBlendTime.resolved.timeline?.scrubbable, true);
  assert.equal(htmlWithBlendTime.timeline?.durationSeconds, 4);

  // 2. Selecting a <Mount>ed scrubbable Lottie component inside HTML wakes up Animate scoped to the mount!
  const lottieCaps = makeCaps({
    targetId: 'custom/lottie',
    label: 'Lottie',
    clockModel: 'scrubbable',
    supportsTimeline: true,
    timeline: {
      scrubbable: true,
      editableKeyframes: true,
      editableMarkers: true,
      editableTiming: true,
    },
  });
  const mountedLottie = resolveActiveBarCapabilities({
    rootCapabilities: htmlCaps,
    mountedCapabilities: lottieCaps,
    mountedScopeId: 'mount-rocket',
    mountedScopeLabel: 'Rocket Launch',
    selectedNodeId: 'rocket-body',
    selectedNodeLabel: 'Rocket Body',
    canvasTools: tools,
    playtestTimeline: sampleTimeline,
    hasDirectPrompt: true,
    timelinePlaying: true,
  });
  assert.deepEqual(
    mountedLottie.lenses.map((l) => l.id),
    ['canvas', 'animate', 'direct'],
  );
  assert.equal(mountedLottie.resolved.timeline?.scopeId, 'mount-rocket');
  assert.equal(mountedLottie.resolved.timeline?.scopeLabel, 'Rocket Body');
  assert.equal(mountedLottie.resolved.timeline?.editableKeyframes, true);
  assert.equal(mountedLottie.lenses.find((l) => l.id === 'animate')?.activeDot, true);

  // 3. Selecting a <Mount>ed simulation shader inside HTML wakes up simulation reset
  const shaderCaps = makeCaps({
    targetId: 'custom/currents',
    label: 'Currents',
    clockModel: 'simulation',
    customLenses: [{ id: 'rig', label: 'Camera Rig', icon: 'camera' }],
  });
  const mountedShader = resolveActiveBarCapabilities({
    rootCapabilities: htmlCaps,
    mountedCapabilities: shaderCaps,
    mountedScopeId: 'mount-currents',
    hasPlaytest: true,
    hasDirectPrompt: true,
  });
  assert.equal(mountedShader.resolved.simulation?.canReset, true);
  assert.equal(mountedShader.resolved.simulation?.scopeId, 'mount-currents');
  assert.deepEqual(
    mountedShader.lenses.map((l) => l.id),
    ['rig', 'direct'],
  );

  // 4. Per-node override honestly disables keyframe editing on a locked layer while keeping markers
  const lockedNode = resolveActiveBarCapabilities({
    rootCapabilities: lottieCaps,
    selectedNodeId: 'bg-frame',
    selectedNodeLabel: 'Background',
    playtestTimeline: sampleTimeline,
    nodeOverride: {
      timeline: {
        scopeId: 'custom/lottie',
        scopeLabel: 'Background',
        scrubbable: true,
        editableKeyframes: false,
        editableMarkers: true,
      },
    },
  });
  assert.equal(lockedNode.resolved.timeline?.editableKeyframes, false);
  assert.equal(lockedNode.resolved.timeline?.editableMarkers, true);
  assert.equal(lockedNode.lenses[0]?.label, 'Timeline');
});

test('stage & selection reducers unwind Esc strictly one layer: timelineItem -> activeDockLens -> selection', () => {
  let seq = 0;
  const stamp = <T extends object>(ev: T) => ({ ...ev, id: `e${++seq}`, at: '2026-12-08T00:00:00Z' });
  let state = structuredClone(initialState);
  state = rootReducer(state, stamp({ type: 'ui/entitySelected', entityId: 'rocket-body' }));
  state = rootReducer(state, stamp({ type: 'ui/dockLensChanged', lens: 'animate' }));
  state = rootReducer(
    state,
    stamp({
      type: 'ui/timelineItemSelected',
      item: { kind: 'keyframe', scopeId: 'custom/lottie', nodeId: 'rocket-body', id: 'kf-1' },
    }),
  );

  assert.equal(state.selection.entityId, 'rocket-body');
  assert.equal(state.stage.activeDockLens, 'animate');
  assert.equal(state.stage.selectedTimelineItem?.id, 'kf-1');

  // Esc #1: clears selectedTimelineItem only
  state = rootReducer(state, stamp({ type: 'ui/escapePressed' }));
  assert.equal(state.stage.selectedTimelineItem, null);
  assert.equal(state.stage.activeDockLens, 'animate');
  assert.equal(state.selection.entityId, 'rocket-body');

  // Esc #2: collapses activeDockLens to null (resting pill) without clearing canvas selection
  state = rootReducer(state, stamp({ type: 'ui/escapePressed' }));
  assert.equal(state.stage.activeDockLens, null);
  assert.equal(state.selection.entityId, 'rocket-body');

  // Esc #3: clears canvas selection
  state = rootReducer(state, stamp({ type: 'ui/escapePressed' }));
  assert.equal(state.selection.entityId, null);
});

test('translateTimelineEditToPcOp maps blend edits to algebraic PcMutationOps and ignores non-blend scopes', () => {
  const tl: PlaytestTimelineSnapshot = {
    durationSeconds: 2.0,
    currentTimeSeconds: 0.5,
    loopMode: 'loop',
    markers: [
      { id: 'stop-0-0-base', label: 'base', timeSeconds: 0 },
      { id: 'stop-0-1-peak', label: 'peak', timeSeconds: 1.2 },
    ],
  };

  assert.equal(
    translateTimelineEditToPcOp({ kind: 'setTiming', scopeId: 'lottie-rocket', loopMode: 'pingpong' }, tl),
    null,
  );

  const timing = translateTimelineEditToPcOp(
    { kind: 'setTiming', scopeId: 'blend-LaunchCard-0', loopMode: 'pingpong', durationSeconds: 3.5 },
    tl,
  );
  assert.ok(timing);
  assert.equal(timing.ops.length, 2);
  assert.deepEqual(timing.ops[0], {
    op: 'setBlendProp',
    component: 'LaunchCard',
    blendIndex: 0,
    property: 'loop',
    value: { kind: 'keyword', value: 'pingpong' },
  });

  const retime = translateTimelineEditToPcOp(
    { kind: 'retimeMarker', scopeId: 'blend-LaunchCard-0', markerId: 'stop-0-1-peak', timeSeconds: 1.5, phase: 'commit' },
    tl,
  );
  assert.deepEqual(retime?.ops, [
    {
      op: 'upsertBlendStop',
      component: 'LaunchCard',
      blendIndex: 0,
      stopIndex: 1,
      at: { kind: 'measurement', value: { value: 75, unit: '%' } },
      state: 'peak',
    },
  ]);

  const add = translateTimelineEditToPcOp(
    { kind: 'addKeyframe', scopeId: 'blend-LaunchCard-0', nodeId: 'root', timeSeconds: 0.9 },
    tl,
  );
  assert.deepEqual(add?.ops, [
    {
      op: 'upsertBlendStop',
      component: 'LaunchCard',
      blendIndex: 0,
      stopIndex: null,
      at: { kind: 'measurement', value: { value: 45, unit: '%' } },
      state: 'beat45',
    },
  ]);

  const del = translateTimelineEditToPcOp(
    { kind: 'deleteMarker', scopeId: 'blend-LaunchCard-0', markerId: 'stop-0-1-peak' },
    tl,
  );
  assert.deepEqual(del?.ops, [
    {
      op: 'removeBlendStop',
      component: 'LaunchCard',
      blendIndex: 0,
      stopIndex: 1,
    },
  ]);
});
