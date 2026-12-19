import type {
  Box,
  CanvasToolEvent,
  NodeRef,
  Point,
  StageInteractionHost,
  Transform,
} from '@dotwork/stage-protocol';
import { computeEdgeAutoPan, toSurfacePoint } from './stageGeometry.ts';

export type LiveMarqueeState = {
  startSurface: Point;
  currentSurface: Point;
  additive: boolean;
  deep: boolean;
  spaceHeld?: boolean;
};

export type MarqueeResolvedHit = {
  id: string;
  ref?: NodeRef | null;
};

export type MarqueeSelectEmission = {
  start: Point;
  current: Point;
  phase: 'start' | 'move' | 'commit' | 'cancel';
  additive: boolean;
  deep: boolean;
  resolvedHits?: readonly MarqueeResolvedHit[];
};

export type MarqueePointerLike = {
  button: number;
  pointerId: number;
  pointerType: string;
  clientX: number;
  clientY: number;
  shiftKey: boolean;
  metaKey: boolean;
  ctrlKey: boolean;
};

export type MarqueeSurfaceTarget = {
  getBoundingClientRect(): { left: number; top: number; width: number; height: number };
  setPointerCapture?(pointerId: number): void;
  hasPointerCapture?(pointerId: number): boolean;
  releasePointerCapture?(pointerId: number): void;
};

export type MarqueeControllerEnv = {
  addWindowListener?: (type: string, fn: EventListener, capture?: boolean) => void;
  removeWindowListener?: (type: string, fn: EventListener, capture?: boolean) => void;
  requestFrame?: (cb: () => void) => number;
  cancelFrame?: (id: number) => void;
};

export type MarqueeFenceContext = {
  docGeneration?: number;
  surfaceId?: string;
  layoutRevision?: number;
};

export type MarqueeControllerDeps = {
  isAllowed: () => boolean;
  getTransform: () => Transform;
  getStageElement: () => MarqueeSurfaceTarget | null;
  getInteraction: () => StageInteractionHost | null | undefined;
  getScopeRef: () => NodeRef | null | undefined;
  /** Optional 5-tuple async hit-test fence metadata (docGeneration, surfaceId, layoutRevision). */
  getFenceContext?: () => MarqueeFenceContext;
  onLiveMarqueeChange: (state: LiveMarqueeState | null) => void;
  onSelect: (payload: MarqueeSelectEmission) => void;
  onToolEvent?: (event: CanvasToolEvent) => void;
  onPanViewport?: (dxScreen: number, dyScreen: number) => void;
  onActivateDrag?: () => void;
  env?: MarqueeControllerEnv;
};

export interface MarqueeController {
  isActive(): boolean;
  hasCandidate(): boolean;
  handlePointerDown(ev: MarqueePointerLike, target: MarqueeSurfaceTarget): boolean;
  handlePointerMove(ev: MarqueePointerLike, target: MarqueeSurfaceTarget): boolean;
  handlePointerUp(ev: MarqueePointerLike, target: MarqueeSurfaceTarget): boolean;
  cancel(target?: MarqueeSurfaceTarget): void;
  dispose(): void;
}

type ActiveGesture = {
  pointerId: number;
  startClient: Point;
  lastClient: Point;
  startSurface: Point;
  currentSurface: Point;
  additive: boolean;
  deep: boolean;
  spaceHeld: boolean;
  stageEl: MarqueeSurfaceTarget;
};

const DRAG_THRESHOLD_PX = 4;

/**
 * Pure TypeScript DOM gesture controller for rubber-band marquee selection.
 * Owns pointer arming/activation, Space-bar box reposition, instant mid-drag Shift/Cmd/Ctrl
 * updates, Escape/blur cancel, 60fps edge auto-pan, and monotonic requestId-fenced
 * `StageInteractionHost.hitTestBox` queries — keeping `ToolsLayer` thin and enabling full
 * deterministic unit testing outside React.
 */
export function createMarqueeController(deps: MarqueeControllerDeps): MarqueeController {
  const addWin =
    deps.env?.addWindowListener ??
    ((t, fn, cap) => {
      if (typeof window !== 'undefined') window.addEventListener(t, fn, cap);
    });
  const removeWin =
    deps.env?.removeWindowListener ??
    ((t, fn, cap) => {
      if (typeof window !== 'undefined') window.removeEventListener(t, fn, cap);
    });
  const reqFrame =
    deps.env?.requestFrame ??
    ((cb) => (typeof requestAnimationFrame === 'function' ? requestAnimationFrame(cb) : 0));
  const cancelFrame =
    deps.env?.cancelFrame ??
    ((id) => {
      if (typeof cancelAnimationFrame === 'function') cancelAnimationFrame(id);
    });

  let phase: 'idle' | 'armed' | 'active' = 'idle';
  let gesture: ActiveGesture | null = null;
  let reqSeq = 0;
  let gestureGen = 0;
  let hasEmittedStart = false;
  let panRafId: number | null = null;
  let listenersBound = false;
  let virtualTransform: Transform | null = null;

  const readFence = (): { docGeneration: number; surfaceId: string; layoutRevision: number } => {
    const raw = deps.getFenceContext?.();
    return {
      docGeneration: raw?.docGeneration ?? 0,
      surfaceId: raw?.surfaceId ?? 'main',
      layoutRevision: raw?.layoutRevision ?? 0,
    };
  };

  const currentTransform = (): Transform => virtualTransform ?? deps.getTransform();

  const pushVisual = () => {
    if (!gesture || phase !== 'active') {
      deps.onLiveMarqueeChange(null);
      return;
    }
    deps.onLiveMarqueeChange({
      startSurface: gesture.startSurface,
      currentSurface: gesture.currentSurface,
      additive: gesture.additive,
      deep: gesture.deep,
      spaceHeld: gesture.spaceHeld,
    });
  };

  const emitSelection = (
    emitPhase: 'start' | 'move' | 'commit',
    start: Point,
    current: Point,
    additive: boolean,
    deep: boolean,
  ) => {
    const interaction = deps.getInteraction();
    if (!interaction?.hitTestBox) {
      if (emitPhase === 'start') hasEmittedStart = true;
      else if (emitPhase === 'commit' && !hasEmittedStart) {
        hasEmittedStart = true;
        deps.onSelect({ start, current, phase: 'start', additive, deep });
      }
      deps.onSelect({ start, current, phase: emitPhase, additive, deep });
      return;
    }

    const reqId = ++reqSeq;
    const sentGestureGen = gestureGen;
    const sentFence = readFence();
    const scopeRef = deps.getScopeRef() ?? null;
    void interaction
      .hitTestBox({
        requestId: reqId,
        surfaceId: sentFence.surfaceId,
        start,
        current,
        deep,
        currentScope: scopeRef,
      })
      .then((res) => {
        // 5-tuple async fence validation:
        // (docGeneration, surfaceId, gestureGeneration, layoutRevision, requestSeq)
        const curFence = readFence();
        if (
          res.requestId !== reqSeq ||
          gestureGen !== sentGestureGen ||
          curFence.docGeneration !== sentFence.docGeneration ||
          curFence.surfaceId !== sentFence.surfaceId
        ) {
          return;
        }
        if (typeof res.revision === 'number' && res.revision < sentFence.layoutRevision) {
          return;
        }
        const resolvedHits: MarqueeResolvedHit[] = res.targets.map((cand) => ({
          id: cand.ref.virtId ?? cand.ref.runtimeId,
          ref: cand.ref,
        }));
        if (!hasEmittedStart) {
          hasEmittedStart = true;
          if (emitPhase === 'commit') {
            deps.onSelect({ start, current, phase: 'start', additive, deep, resolvedHits });
            deps.onSelect({ start, current, phase: 'commit', additive, deep, resolvedHits });
            return;
          }
          deps.onSelect({ start, current, phase: 'start', additive, deep, resolvedHits });
          return;
        }
        deps.onSelect({ start, current, phase: emitPhase, additive, deep, resolvedHits });
      });
  };

  const stopAutoPan = () => {
    if (panRafId !== null) {
      cancelFrame(panRafId);
      panRafId = null;
    }
    virtualTransform = null;
  };

  const scheduleAutoPan = () => {
    if (!deps.onPanViewport || panRafId !== null) return;
    const tick = () => {
      panRafId = null;
      if (phase !== 'active' || !gesture) return;
      const stageEl = deps.getStageElement() ?? gesture.stageEl;
      if (!gesture.spaceHeld && stageEl) {
        const r = stageEl.getBoundingClientRect();
        const stageBox: Box = { x: r.left, y: r.top, width: r.width, height: r.height };
        const pan = computeEdgeAutoPan(gesture.lastClient, stageBox);
        if (pan.x !== 0 || pan.y !== 0) {
          deps.onPanViewport?.(pan.x, pan.y);
          const curTf = currentTransform();
          const nextTf: Transform = { x: curTf.x - pan.x, y: curTf.y - pan.y, z: curTf.z };
          virtualTransform = nextTf;
          const curScreen: Point = {
            x: gesture.lastClient.x - r.left,
            y: gesture.lastClient.y - r.top,
          };
          gesture.currentSurface = toSurfacePoint(curScreen, nextTf);
          pushVisual();
          deps.onToolEvent?.({
            type: 'marqueeMove',
            start: gesture.startSurface,
            point: gesture.currentSurface,
            additive: gesture.additive,
            deep: gesture.deep,
            spaceHeld: gesture.spaceHeld,
          });
          emitSelection(
            'move',
            gesture.startSurface,
            gesture.currentSurface,
            gesture.additive,
            gesture.deep,
          );
        } else {
          virtualTransform = null;
        }
      }
      if (phase === 'active') {
        panRafId = reqFrame(tick);
      }
    };
    panRafId = reqFrame(tick);
  };

  const syncKeyEvent = (rawEv: Event, isDown: boolean) => {
    const e = rawEv as KeyboardEvent;
    if (phase !== 'active' || !gesture) return;
    if (isDown && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      cancelActive();
      return;
    }
    if (e.code === 'Space') {
      e.preventDefault();
      if (gesture.spaceHeld !== isDown) {
        gesture.spaceHeld = isDown;
        pushVisual();
        deps.onToolEvent?.({
          type: 'marqueeMove',
          start: gesture.startSurface,
          point: gesture.currentSurface,
          additive: gesture.additive,
          deep: gesture.deep,
          spaceHeld: gesture.spaceHeld,
        });
      }
      return;
    }
    if (e.key === 'Shift' || e.key === 'Meta' || e.key === 'Control') {
      const nextAdditive = e.shiftKey;
      const nextDeep = e.metaKey || e.ctrlKey;
      if (gesture.additive !== nextAdditive || gesture.deep !== nextDeep) {
        gesture.additive = nextAdditive;
        gesture.deep = nextDeep;
        pushVisual();
        deps.onToolEvent?.({
          type: 'marqueeMove',
          start: gesture.startSurface,
          point: gesture.currentSurface,
          additive: nextAdditive,
          deep: nextDeep,
          spaceHeld: gesture.spaceHeld,
        });
        emitSelection(
          'move',
          gesture.startSurface,
          gesture.currentSurface,
          nextAdditive,
          nextDeep,
        );
      }
    }
  };

  const onKeyDown: EventListener = (e) => syncKeyEvent(e, true);
  const onKeyUp: EventListener = (e) => syncKeyEvent(e, false);
  const onBlur: EventListener = () => cancelActive();

  const attachActiveListeners = () => {
    if (listenersBound) return;
    listenersBound = true;
    addWin('keydown', onKeyDown, true);
    addWin('keyup', onKeyUp, true);
    addWin('blur', onBlur);
    scheduleAutoPan();
  };

  const detachActiveListeners = () => {
    stopAutoPan();
    if (!listenersBound) return;
    listenersBound = false;
    removeWin('keydown', onKeyDown, true);
    removeWin('keyup', onKeyUp, true);
    removeWin('blur', onBlur);
  };

  const releaseCapture = (target: MarqueeSurfaceTarget | undefined, pointerId: number) => {
    if (!target?.hasPointerCapture?.(pointerId)) return;
    try {
      target.releasePointerCapture?.(pointerId);
    } catch {
      /* ignore synthetic pointer events */
    }
  };

  const cancelActive = (target?: MarqueeSurfaceTarget) => {
    const prev = gesture;
    const wasActive = phase === 'active';
    const emittedStart = hasEmittedStart;
    phase = 'idle';
    gesture = null;
    hasEmittedStart = false;
    reqSeq += 1;
    gestureGen += 1;
    detachActiveListeners();
    if (!wasActive) return;
    if (prev) {
      releaseCapture(target ?? prev.stageEl, prev.pointerId);
    }
    deps.onLiveMarqueeChange(null);
    deps.onToolEvent?.({ type: 'cancel' });
    if (prev && emittedStart) {
      deps.onSelect({
        start: prev.startSurface,
        current: prev.startSurface,
        phase: 'cancel',
        additive: prev.additive,
        deep: prev.deep,
      });
    }
  };

  return {
    isActive() {
      return phase === 'active';
    },

    hasCandidate() {
      return phase !== 'idle';
    },

    handlePointerDown(ev, target) {
      if (ev.button !== 0 || ev.pointerType === 'touch' || !deps.isAllowed()) {
        return false;
      }
      const rect = target.getBoundingClientRect();
      const startScreen: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
      const startSurface = toSurfacePoint(startScreen, deps.getTransform());
      // Bump gestureGen immediately so any delayed async commit from a prior pointer-up
      // cannot survive a subsequent pointer-down!
      gestureGen += 1;
      phase = 'armed';
      hasEmittedStart = false;
      virtualTransform = null;
      gesture = {
        pointerId: ev.pointerId,
        startClient: { x: ev.clientX, y: ev.clientY },
        lastClient: { x: ev.clientX, y: ev.clientY },
        startSurface,
        currentSurface: startSurface,
        additive: ev.shiftKey,
        deep: ev.metaKey || ev.ctrlKey,
        spaceHeld: false,
        stageEl: target,
      };
      return true;
    },

    handlePointerMove(ev, target) {
      if (!gesture || gesture.pointerId !== ev.pointerId) return false;
      const isFirstFrame = phase === 'armed';
      if (isFirstFrame) {
        const dist = Math.hypot(
          ev.clientX - gesture.startClient.x,
          ev.clientY - gesture.startClient.y,
        );
        if (dist < DRAG_THRESHOLD_PX) return false;
        phase = 'active';
        deps.onActivateDrag?.();
        try {
          target.setPointerCapture?.(ev.pointerId);
        } catch {
          /* ignore synthetic pointer events */
        }
        attachActiveListeners();
        deps.onToolEvent?.({
          type: 'marqueeStart',
          point: gesture.startSurface,
          additive: ev.shiftKey,
          deep: ev.metaKey || ev.ctrlKey,
        });
      }

      const rect = target.getBoundingClientRect();
      virtualTransform = null;
      const tf = deps.getTransform();
      const z = Math.max(0.05, tf.z || 1);
      if (gesture.spaceHeld) {
        const dxWorld = (ev.clientX - gesture.lastClient.x) / z;
        const dyWorld = (ev.clientY - gesture.lastClient.y) / z;
        gesture.startSurface = {
          x: gesture.startSurface.x + dxWorld,
          y: gesture.startSurface.y + dyWorld,
        };
        gesture.currentSurface = {
          x: gesture.currentSurface.x + dxWorld,
          y: gesture.currentSurface.y + dyWorld,
        };
      } else {
        const curScreen: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
        gesture.currentSurface = toSurfacePoint(curScreen, tf);
      }
      gesture.lastClient = { x: ev.clientX, y: ev.clientY };
      gesture.additive = ev.shiftKey;
      gesture.deep = ev.metaKey || ev.ctrlKey;

      pushVisual();
      deps.onToolEvent?.({
        type: 'marqueeMove',
        start: gesture.startSurface,
        point: gesture.currentSurface,
        additive: gesture.additive,
        deep: gesture.deep,
        spaceHeld: gesture.spaceHeld,
      });
      emitSelection(
        isFirstFrame ? 'start' : 'move',
        gesture.startSurface,
        gesture.currentSurface,
        gesture.additive,
        gesture.deep,
      );
      return true;
    },

    handlePointerUp(ev, target) {
      if (!gesture || gesture.pointerId !== ev.pointerId) return false;
      const prev = gesture;
      const wasActive = phase === 'active';
      phase = 'idle';
      gesture = null;
      detachActiveListeners();
      if (!wasActive) return false;

      releaseCapture(target, ev.pointerId);
      let finalCurrent = prev.currentSurface;
      if (!prev.spaceHeld) {
        const rect = target.getBoundingClientRect();
        const curScreen: Point = { x: ev.clientX - rect.left, y: ev.clientY - rect.top };
        finalCurrent = toSurfacePoint(curScreen, deps.getTransform());
      }
      deps.onLiveMarqueeChange(null);
      deps.onToolEvent?.({ type: 'marqueeEnd' });
      emitSelection('commit', prev.startSurface, finalCurrent, ev.shiftKey, ev.metaKey || ev.ctrlKey);
      return true;
    },

    cancel(target) {
      cancelActive(target);
    },

    dispose() {
      cancelActive();
    },
  };
}
