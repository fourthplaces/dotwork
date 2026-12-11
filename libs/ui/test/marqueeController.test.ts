import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import type {
  CanvasToolEvent,
  HitTestBoxRequest,
  HitTestBoxResult,
  StageInteractionHost,
  Transform,
} from '@dotwork/stage-protocol';
import {
  createMarqueeController,
  type MarqueePointerLike,
  type MarqueeSelectEmission,
  type MarqueeSurfaceTarget,
} from '../src/views/stage/marqueeController.ts';
import type { LiveMarqueeState } from '../src/views/stage/MarqueeOverlay.tsx';

function createFakeEnv() {
  const listeners = new Map<string, Set<EventListener>>();
  let nextRaf = 1;
  const rafQueue = new Map<number, () => void>();
  return {
    env: {
      addWindowListener(type: string, fn: EventListener) {
        if (!listeners.has(type)) listeners.set(type, new Set());
        listeners.get(type)!.add(fn);
      },
      removeWindowListener(type: string, fn: EventListener) {
        listeners.get(type)?.delete(fn);
      },
      requestFrame(cb: () => void) {
        const id = nextRaf++;
        rafQueue.set(id, cb);
        return id;
      },
      cancelFrame(id: number) {
        rafQueue.delete(id);
      },
    },
    emitWindow(type: string, event: Record<string, unknown>) {
      const ev = { preventDefault() {}, stopPropagation() {}, ...event } as unknown as Event;
      for (const fn of [...(listeners.get(type) ?? [])]) fn(ev);
    },
    flushFrame() {
      const entries = [...rafQueue.entries()];
      rafQueue.clear();
      for (const [, cb] of entries) cb();
    },
    listenerCount(type: string) {
      return listeners.get(type)?.size ?? 0;
    },
  };
}

function makeTarget(rect = { left: 100, top: 50, width: 800, height: 600 }): MarqueeSurfaceTarget {
  const captured = new Set<number>();
  return {
    getBoundingClientRect: () => rect,
    setPointerCapture: (id) => captured.add(id),
    hasPointerCapture: (id) => captured.has(id),
    releasePointerCapture: (id) => captured.delete(id),
  };
}

function pt(overrides: Partial<MarqueePointerLike> = {}): MarqueePointerLike {
  return {
    button: 0,
    pointerId: 1,
    pointerType: 'mouse',
    clientX: 200,
    clientY: 150,
    shiftKey: false,
    metaKey: false,
    ctrlKey: false,
    ...overrides,
  };
}

describe('createMarqueeController (pure DOM gesture controller)', () => {
  it('enforces 4px drag threshold, emits statechart events, and commits cleanly', () => {
    const fake = createFakeEnv();
    const target = makeTarget();
    const visuals: Array<LiveMarqueeState | null> = [];
    const selections: MarqueeSelectEmission[] = [];
    const toolEvents: CanvasToolEvent[] = [];

    const ctrl = createMarqueeController({
      isAllowed: () => true,
      getTransform: () => ({ x: 0, y: 0, z: 1 }),
      getStageElement: () => target,
      getInteraction: () => null,
      getScopeRef: () => null,
      onLiveMarqueeChange: (s) => visuals.push(s),
      onSelect: (p) => selections.push(p),
      onToolEvent: (e) => toolEvents.push(e),
      env: fake.env,
    });

    assert.equal(ctrl.handlePointerDown(pt({ clientX: 200, clientY: 150 }), target), true);
    // 2px move stays below threshold
    assert.equal(ctrl.handlePointerMove(pt({ clientX: 202, clientY: 151 }), target), false);
    assert.equal(ctrl.isActive(), false);
    assert.equal(selections.length, 0);

    // 20px move activates marquee
    assert.equal(ctrl.handlePointerMove(pt({ clientX: 220, clientY: 170 }), target), true);
    assert.equal(ctrl.isActive(), true);
    assert.equal(toolEvents[0]?.type, 'marqueeStart');
    assert.equal(toolEvents[1]?.type, 'marqueeMove');
    assert.equal(selections[0]?.phase, 'start');
    assert.deepEqual(selections[0]?.start, { x: 100, y: 100 });
    assert.deepEqual(selections[0]?.current, { x: 120, y: 120 });

    assert.equal(ctrl.handlePointerUp(pt({ clientX: 300, clientY: 250 }), target), true);
    assert.equal(ctrl.isActive(), false);
    assert.equal(visuals[visuals.length - 1], null);
    assert.equal(toolEvents[toolEvents.length - 1]?.type, 'marqueeEnd');
    assert.equal(selections[selections.length - 1]?.phase, 'commit');
    assert.equal(fake.listenerCount('keydown'), 0);
  });

  it('supports Space-bar box reposition, instant Cmd/Shift mid-drag preview, and Escape cancel', () => {
    const fake = createFakeEnv();
    const target = makeTarget();
    let latestVisual: LiveMarqueeState | null = null;
    const selections: MarqueeSelectEmission[] = [];

    const ctrl = createMarqueeController({
      isAllowed: () => true,
      getTransform: () => ({ x: 0, y: 0, z: 2 }),
      getStageElement: () => target,
      getInteraction: () => null,
      getScopeRef: () => null,
      onLiveMarqueeChange: (s) => {
        latestVisual = s;
      },
      onSelect: (p) => selections.push(p),
      env: fake.env,
    });

    ctrl.handlePointerDown(pt({ clientX: 200, clientY: 150 }), target);
    ctrl.handlePointerMove(pt({ clientX: 240, clientY: 190 }), target);
    assert.deepEqual(latestVisual?.startSurface, { x: 50, y: 50 });
    assert.deepEqual(latestVisual?.currentSurface, { x: 70, y: 70 });

    // Press Meta mid-drag while stationary -> immediately re-emits deep: true
    fake.emitWindow('keydown', { key: 'Meta', metaKey: true, shiftKey: false, ctrlKey: false });
    assert.equal(latestVisual?.deep, true);
    assert.equal(selections[selections.length - 1]?.deep, true);

    // Hold Space and drag (+20px screen = +10px world at z=2) -> translates both corners equally
    fake.emitWindow('keydown', { code: 'Space', key: ' ', metaKey: true, shiftKey: false, ctrlKey: false });
    assert.equal(latestVisual?.spaceHeld, true);
    ctrl.handlePointerMove(pt({ clientX: 260, clientY: 210, metaKey: true }), target);
    assert.deepEqual(latestVisual?.startSurface, { x: 60, y: 60 });
    assert.deepEqual(latestVisual?.currentSurface, { x: 80, y: 80 });

    // Escape cancels and detaches all listeners cleanly
    fake.emitWindow('keydown', { key: 'Escape' });
    assert.equal(ctrl.isActive(), false);
    assert.equal(latestVisual, null);
    assert.equal(selections[selections.length - 1]?.phase, 'cancel');
    assert.equal(fake.listenerCount('keydown'), 0);
  });

  it('auto-pans near stage edge and fences stale out-of-order async hitTestBox responses', async () => {
    const fake = createFakeEnv();
    const target = makeTarget({ left: 100, top: 50, width: 800, height: 600 });
    let tf: Transform = { x: 0, y: 0, z: 1 };
    const pans: Array<{ dx: number; dy: number }> = [];
    const selections: MarqueeSelectEmission[] = [];

    const pending: Array<{ req: HitTestBoxRequest; resolve: (r: HitTestBoxResult) => void }> = [];
    const interaction: StageInteractionHost = {
      async hitTest() {
        return { requestId: 0, revision: 1, target: null, path: [] };
      },
      hitTestBox(req) {
        return new Promise<HitTestBoxResult>((resolve) => {
          pending.push({ req, resolve });
        });
      },
    };

    const ctrl = createMarqueeController({
      isAllowed: () => true,
      getTransform: () => tf,
      getStageElement: () => target,
      getInteraction: () => interaction,
      getScopeRef: () => null,
      onLiveMarqueeChange: () => {},
      onSelect: (p) => selections.push(p),
      onPanViewport: (dx, dy) => {
        pans.push({ dx, dy });
        tf = { ...tf, x: tf.x - dx, y: tf.y - dy };
      },
      env: fake.env,
    });

    ctrl.handlePointerDown(pt({ clientX: 200, clientY: 150 }), target);
    // Drag near right edge (x = 895 vs right = 900)
    ctrl.handlePointerMove(pt({ clientX: 895, clientY: 200 }), target);
    assert.equal(pending.length, 1);

    // Trigger 1 rAF tick -> should auto-pan right and enqueue req #2
    fake.flushFrame();
    assert.equal(pans.length, 1);
    assert.ok(pans[0]!.dx > 0);
    assert.equal(pending.length, 2);

    // Resolve req #2 FIRST, then stale req #1 -> only req #2 should be applied!
    pending[1]!.resolve({
      requestId: pending[1]!.req.requestId,
      revision: 1,
      targets: [
        {
          ref: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'frame:1', virtId: 'site-root' },
          label: 'SampleWebsite',
          role: 'frame',
          selectable: true,
          drillable: true,
          overlays: [],
        },
      ],
    });
    pending[0]!.resolve({
      requestId: pending[0]!.req.requestId,
      revision: 1,
      targets: [
        {
          ref: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'frame:0', virtId: 'stale-card' },
          label: 'Stale',
          role: 'frame',
          selectable: true,
          drillable: true,
          overlays: [],
        },
      ],
    });

    await Promise.resolve();
    await Promise.resolve();

    assert.equal(selections.length, 1);
    assert.equal(selections[0]?.phase, 'start');
    assert.deepEqual(
      selections[0]?.resolvedHits?.map((h) => h.id),
      ['site-root'],
    );
    ctrl.dispose();
  });

  it('enforces 5-tuple async hitTestBox fence (pointer-up -> new pointer-down -> delayed commit rejected, doc/surface/rev fenced)', async () => {
    const fake = createFakeEnv();
    const target = makeTarget({ left: 0, top: 0, width: 800, height: 600 });
    const selections: MarqueeSelectEmission[] = [];
    let fence = { docGeneration: 1, surfaceId: 'main', layoutRevision: 5 };

    const pending: Array<{ req: HitTestBoxRequest; resolve: (r: HitTestBoxResult) => void }> = [];
    const interaction: StageInteractionHost = {
      async hitTest() {
        return { requestId: 0, revision: 5, target: null, path: [] };
      },
      hitTestBox(req) {
        return new Promise<HitTestBoxResult>((resolve) => {
          pending.push({ req, resolve });
        });
      },
    };

    const ctrl = createMarqueeController({
      isAllowed: () => true,
      getTransform: () => ({ x: 0, y: 0, z: 1 }),
      getStageElement: () => target,
      getInteraction: () => interaction,
      getScopeRef: () => null,
      getFenceContext: () => fence,
      onLiveMarqueeChange: () => {},
      onSelect: (p) => selections.push(p),
      env: fake.env,
    });

    // Gesture #1: pointerDown -> pointerMove -> pointerUp (queues async commit req #2)
    ctrl.handlePointerDown(pt({ clientX: 50, clientY: 50 }), target);
    ctrl.handlePointerMove(pt({ clientX: 120, clientY: 120 }), target);
    ctrl.handlePointerUp(pt({ clientX: 150, clientY: 150 }), target);
    assert.equal(pending.length, 2);

    // Before commit req #2 resolves, user starts Gesture #2 (pointerDown bumps gestureGen!)
    ctrl.handlePointerDown(pt({ pointerId: 2, clientX: 300, clientY: 300 }), target);

    // Delayed commit response from Gesture #1 arrives now -> MUST be rejected!
    pending[1]!.resolve({
      requestId: pending[1]!.req.requestId,
      revision: 5,
      targets: [
        {
          ref: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'stale-1', virtId: 'stale-1' },
          label: 'Stale',
          role: 'object',
          selectable: true,
          drillable: false,
          overlays: [],
        },
      ],
    });
    await Promise.resolve();
    await Promise.resolve();
    assert.equal(selections.length, 0, 'delayed commit from Gesture #1 must be rejected after Gesture #2 pointerDown');

    // Gesture #2 drags and enqueues req #3, then docGeneration changes before it resolves -> rejected!
    ctrl.handlePointerMove(pt({ pointerId: 2, clientX: 360, clientY: 360 }), target);
    assert.equal(pending.length, 3);
    fence = { ...fence, docGeneration: 2 };
    pending[2]!.resolve({
      requestId: pending[2]!.req.requestId,
      revision: 5,
      targets: [
        {
          ref: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'doc1-node', virtId: 'doc1-node' },
          label: 'Doc1',
          role: 'object',
          selectable: true,
          drillable: false,
          overlays: [],
        },
      ],
    });
    await Promise.resolve();
    await Promise.resolve();
    assert.equal(selections.length, 0, 'response from prior docGeneration must be rejected');

    // Gesture #2 moves again on docGeneration 2, but response arrives with older layoutRevision -> rejected!
    ctrl.handlePointerMove(pt({ pointerId: 2, clientX: 390, clientY: 390 }), target);
    assert.equal(pending.length, 4);
    pending[3]!.resolve({
      requestId: pending[3]!.req.requestId,
      revision: 4, // older than layoutRevision 5!
      targets: [
        {
          ref: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'old-rev', virtId: 'old-rev' },
          label: 'OldRev',
          role: 'object',
          selectable: true,
          drillable: false,
          overlays: [],
        },
      ],
    });
    await Promise.resolve();
    await Promise.resolve();
    assert.equal(selections.length, 0, 'response with stale layoutRevision must be rejected');

    // Valid response with matching 5-tuple succeeds cleanly
    ctrl.handlePointerMove(pt({ pointerId: 2, clientX: 410, clientY: 410 }), target);
    assert.equal(pending.length, 5);
    pending[4]!.resolve({
      requestId: pending[4]!.req.requestId,
      revision: 6,
      targets: [
        {
          ref: { targetId: 'html', surfaceId: 'main', mountPath: [], runtimeId: 'fresh-node', virtId: 'fresh-node' },
          label: 'Fresh',
          role: 'object',
          selectable: true,
          drillable: false,
          overlays: [],
        },
      ],
    });
    await Promise.resolve();
    await Promise.resolve();
    assert.equal(selections.length, 1);
    assert.deepEqual(selections[0]?.resolvedHits?.map((h) => h.id), ['fresh-node']);
    ctrl.dispose();
  });
});
