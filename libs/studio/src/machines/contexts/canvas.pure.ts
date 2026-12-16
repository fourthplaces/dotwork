import {
  defineCanvasPure,
  type CanvasSnapshot,
  type CanvasViewportData,
} from './canvas.gen.ts';
import type { BoardFrame, Box, Transform } from './types.gen.ts';

export interface CanvasMathKernel {
  readonly clampZoom: (z: number) => number;
  readonly panOrZoom: (
    cur: Transform,
    ev: {
      readonly dx: number;
      readonly dy: number;
      readonly mouseX: number;
      readonly mouseY: number;
      readonly zoomGesture: boolean;
    },
  ) => Transform;
  readonly stepZoom: (
    cur: Transform,
    width: number,
    height: number,
    direction: 'in' | 'out',
    centerX: number | null,
    centerY: number | null,
  ) => Transform;
  readonly fitBox: (
    viewportWidth: number,
    viewportHeight: number,
    box: Box,
    leftOpen: boolean,
    rightOpen: boolean,
    leftWidth: number,
    rightWidth: number,
  ) => Transform;
}

function applyTransform(data: CanvasViewportData, t: Transform, clampZoom: (z: number) => number) {
  data.x = Number.isFinite(t.x) ? t.x : 0;
  data.y = Number.isFinite(t.y) ? t.y : 0;
  data.z = clampZoom(Number.isFinite(t.z) ? t.z : 1);
}

function commonViewportHandlers() {
  return {
    canvasPanned(
      _st: unknown,
      ev: {
        readonly dx: number;
        readonly dy: number;
        readonly mouseX: number;
        readonly mouseY: number;
        readonly zoomGesture: boolean;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const next = kernels.canvasKernel.panOrZoom(
        { x: data.x, y: data.y, z: data.z },
        ev,
      );
      applyTransform(data, next, kernels.canvasKernel.clampZoom);
    },
    canvasZoomStepped(
      _st: unknown,
      ev: {
        readonly direction: 'in' | 'out';
        readonly centerX: number | null;
        readonly centerY: number | null;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const next = kernels.canvasKernel.stepZoom(
        { x: data.x, y: data.y, z: data.z },
        data.width,
        data.height,
        ev.direction,
        ev.centerX,
        ev.centerY,
      );
      applyTransform(data, next, kernels.canvasKernel.clampZoom);
    },
    canvasZoomReset(
      _st: unknown,
      _ev: unknown,
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      applyTransform(data, { x: 0, y: 0, z: 1 }, kernels.canvasKernel.clampZoom);
    },
    transformSet(
      _st: unknown,
      ev: { readonly x: number; readonly y: number; readonly z: number },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      applyTransform(data, ev, kernels.canvasKernel.clampZoom);
    },
    fitFulfilled(
      _st: unknown,
      ev: {
        readonly box: Box;
        readonly leftOpen: boolean;
        readonly rightOpen: boolean;
        readonly leftWidth: number;
        readonly rightWidth: number;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const next = kernels.canvasKernel.fitBox(
        data.width,
        data.height,
        ev.box,
        ev.leftOpen,
        ev.rightOpen,
        ev.leftWidth,
        ev.rightWidth,
      );
      applyTransform(data, next, kernels.canvasKernel.clampZoom);
    },
    framesReplaced(
      _st: unknown,
      ev: { readonly frames: ReadonlyArray<BoardFrame>; readonly activeFrameId: string | null },
      data: CanvasViewportData,
    ) {
      data.frames = [...ev.frames];
      data.activeFrameId = ev.activeFrameId;
    },
  };
}

export const canvasPure = defineCanvasPure<{ readonly canvasKernel: CanvasMathKernel }>({
  viewport: {
    unmeasured: {
      canvasResized(_st, ev, next, data) {
        data.width = Math.max(1, Number.isFinite(ev.width) ? ev.width : 1280);
        data.height = Math.max(1, Number.isFinite(ev.height) ? ev.height : 800);
        return next.measured();
      },
      ...commonViewportHandlers(),
    },
    measured: {
      canvasResized(_st, ev, data) {
        data.width = Math.max(1, Number.isFinite(ev.width) ? ev.width : data.width);
        data.height = Math.max(1, Number.isFinite(ev.height) ? ev.height : data.height);
      },
      ...commonViewportHandlers(),
    },
    properties: {
      'viewport zoom always stays strictly clamped between 0.05 and 256'(
        _before,
        after: CanvasSnapshot,
      ) {
        const z = after.viewportData.z;
        return Number.isFinite(z) && z >= 0.05 && z <= 256;
      },
    },
  },
  fit: {
    idle: {
      fitAllArmed(_st, _ev, next) {
        return next.pendingAll();
      },
      fitTargetArmed(_st, ev, next) {
        return next.pendingTarget({ targetId: ev.targetId, fitZoom: ev.fitZoom });
      },
    },
    pendingAll: {
      fitFulfilled(_st, _ev, next) {
        return next.idle();
      },
      fitCleared(_st, _ev, next) {
        return next.idle();
      },
      canvasPanned(_st, _ev, next) {
        return next.idle();
      },
      transformSet(_st, _ev, next) {
        return next.idle();
      },
      fitTargetArmed(_st, ev, next) {
        return next.pendingTarget({ targetId: ev.targetId, fitZoom: ev.fitZoom });
      },
    },
    pendingTarget: {
      fitFulfilled(_st, _ev, next) {
        return next.idle();
      },
      fitCleared(_st, _ev, next) {
        return next.idle();
      },
      canvasPanned(_st, _ev, next) {
        return next.idle();
      },
      transformSet(_st, _ev, next) {
        return next.idle();
      },
      fitAllArmed(_st, _ev, next) {
        return next.pendingAll();
      },
    },
    properties: {
      'fitFulfilled and fitCleared always return fit to idle'(
        _before,
        after: CanvasSnapshot,
        ev,
      ) {
        if (ev.type === 'fitFulfilled' || ev.type === 'fitCleared') {
          return after.fit.state === 'idle';
        }
        return true;
      },
    },
  },
  commentTool: {
    off: {
      commentModeToggled(_st, ev, next) {
        return ev.active === false ? next.stay() : next.placing();
      },
    },
    placing: {
      commentModeToggled(_st, ev, next) {
        return ev.active === true ? next.stay() : next.off();
      },
      commentModeExited(_st, _ev, next) {
        return next.off();
      },
    },
    properties: {
      'commentModeExited always returns commentTool to off'(
        _before,
        after: CanvasSnapshot,
        ev,
      ) {
        if (ev.type !== 'commentModeExited') return true;
        return after.commentTool.state === 'off';
      },
    },
  },
  views: {
    ui(reads) {
      const vp = reads.viewport.data;
      const fitState = reads.fit.state;
      return {
        size: { width: vp.width, height: vp.height },
        hasMeasuredSize: reads.viewport.state.state === 'measured',
        transform: { x: vp.x, y: vp.y, z: vp.z },
        pendingFitKind:
          fitState.state === 'pendingAll'
            ? 'all'
            : fitState.state === 'pendingTarget'
              ? 'target'
              : 'none',
        pendingFitTargetId: fitState.state === 'pendingTarget' ? fitState.targetId : null,
        placingComment: reads.commentTool.state.state === 'placing',
        frames: vp.frames,
        activeFrameId: vp.activeFrameId,
      };
    },
  },
});
