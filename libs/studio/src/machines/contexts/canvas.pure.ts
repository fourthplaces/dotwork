import {
  defineCanvasPure,
  type CanvasSnapshot,
  type CanvasViewportData,
} from './canvas.gen.ts';
import type { BoardCanvasItem, Box, CanvasClampContext, Size, Transform } from './types.gen.ts';

export interface CanvasMathKernel {
  readonly clampZoom: (z: number) => number;
  readonly clampTransform: (
    size: Size,
    tf: Transform,
    ctx: CanvasClampContext | null,
  ) => Transform;
  readonly panOrZoom: (
    cur: Transform,
    size: Size,
    ev: {
      readonly dx: number;
      readonly dy: number;
      readonly mouseX: number;
      readonly mouseY: number;
      readonly zoomFactor: number | null;
      readonly zoomGesture: boolean;
    },
    clampCtx: CanvasClampContext | null,
  ) => Transform;
  readonly stepZoom: (
    cur: Transform,
    size: Size,
    direction: 'in' | 'out',
    centerX: number | null,
    centerY: number | null,
    clampCtx: CanvasClampContext | null,
  ) => Transform;
  readonly fitBox: (
    size: Size,
    cur: Transform,
    box: Box,
    opts: {
      readonly leftOpen: boolean;
      readonly rightOpen: boolean;
      readonly leftWidth: number;
      readonly rightWidth: number;
      readonly preserveLowerZoom?: boolean;
    },
  ) => Transform;
  readonly targetFocus: (
    size: Size,
    cur: Transform,
    box: Box,
    panels: {
      readonly leftOpen: boolean;
      readonly rightOpen: boolean;
      readonly leftWidth: number;
      readonly rightWidth: number;
    },
  ) => Transform | null;
}

function applyTransform(data: CanvasViewportData, t: Transform, clampZoom: (z: number) => number) {
  data.x = Number.isFinite(t.x) ? t.x : 0;
  data.y = Number.isFinite(t.y) ? t.y : 0;
  data.z = clampZoom(Number.isFinite(t.z) ? t.z : 1);
}

function commonViewportHandlers() {
  return {
    projectOpened(_st: unknown, _ev: unknown, data: CanvasViewportData) {
      data.x = 0;
      data.y = 0;
      data.z = 1;
      data.frames = [];
      data.activeFrameId = null;
    },
    homePressed(_st: unknown, _ev: unknown, data: CanvasViewportData) {
      data.frames = [];
      data.activeFrameId = null;
    },
    canvasPanned(
      _st: unknown,
      ev: {
        readonly dx: number;
        readonly dy: number;
        readonly mouseX: number;
        readonly mouseY: number;
        readonly zoomFactor: number | null;
        readonly zoomGesture: boolean;
        readonly clampCtx: CanvasClampContext | null;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const next = kernels.canvasKernel.panOrZoom(
        { x: data.x, y: data.y, z: data.z },
        { width: data.width, height: data.height },
        ev,
        ev.clampCtx,
      );
      applyTransform(data, next, kernels.canvasKernel.clampZoom);
    },
    canvasZoomStepped(
      _st: unknown,
      ev: {
        readonly direction: 'in' | 'out';
        readonly centerX: number | null;
        readonly centerY: number | null;
        readonly clampCtx: CanvasClampContext | null;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const next = kernels.canvasKernel.stepZoom(
        { x: data.x, y: data.y, z: data.z },
        { width: data.width, height: data.height },
        ev.direction,
        ev.centerX,
        ev.centerY,
        ev.clampCtx,
      );
      applyTransform(data, next, kernels.canvasKernel.clampZoom);
    },
    canvasZoomReset(
      _st: unknown,
      ev: {
        readonly allFramesBox: Box | null;
        readonly leftOpen: boolean;
        readonly rightOpen: boolean;
        readonly leftWidth: number;
        readonly rightWidth: number;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      if (ev.allFramesBox) {
        const next = kernels.canvasKernel.fitBox(
          { width: data.width, height: data.height },
          { x: data.x, y: data.y, z: data.z },
          ev.allFramesBox,
          {
            leftOpen: ev.leftOpen,
            rightOpen: ev.rightOpen,
            leftWidth: ev.leftWidth,
            rightWidth: ev.rightWidth,
            preserveLowerZoom: false,
          },
        );
        applyTransform(data, next, kernels.canvasKernel.clampZoom);
      } else {
        applyTransform(data, { x: 0, y: 0, z: 1 }, kernels.canvasKernel.clampZoom);
      }
    },
    canvasCenterBox(
      _st: unknown,
      ev: {
        readonly box: Box;
        readonly fitZoom: boolean;
        readonly leftOpen: boolean;
        readonly rightOpen: boolean;
        readonly leftWidth: number;
        readonly rightWidth: number;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const next = kernels.canvasKernel.fitBox(
        { width: data.width, height: data.height },
        { x: data.x, y: data.y, z: data.z },
        ev.box,
        {
          leftOpen: ev.leftOpen,
          rightOpen: ev.rightOpen,
          leftWidth: ev.leftWidth,
          rightWidth: ev.rightWidth,
          preserveLowerZoom: !ev.fitZoom,
        },
      );
      applyTransform(data, next, kernels.canvasKernel.clampZoom);
    },
    transformSet(
      _st: unknown,
      ev: {
        readonly x: number;
        readonly y: number;
        readonly z: number;
        readonly clampCtx: CanvasClampContext | null;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const clamped = kernels.canvasKernel.clampTransform(
        { width: data.width, height: data.height },
        { x: ev.x, y: ev.y, z: ev.z },
        ev.clampCtx,
      );
      applyTransform(
        data,
        { x: Math.round(clamped.x), y: Math.round(clamped.y), z: clamped.z },
        kernels.canvasKernel.clampZoom,
      );
    },
    targetFocused(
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
      const next = kernels.canvasKernel.targetFocus(
        { width: data.width, height: data.height },
        { x: data.x, y: data.y, z: data.z },
        ev.box,
        {
          leftOpen: ev.leftOpen,
          rightOpen: ev.rightOpen,
          leftWidth: ev.leftWidth,
          rightWidth: ev.rightWidth,
        },
      );
      if (next) {
        applyTransform(data, next, kernels.canvasKernel.clampZoom);
      }
    },
    fitFulfilled(
      _st: unknown,
      ev: {
        readonly box: Box;
        readonly preserveLowerZoom: boolean;
        readonly leftOpen: boolean;
        readonly rightOpen: boolean;
        readonly leftWidth: number;
        readonly rightWidth: number;
      },
      data: CanvasViewportData,
      kernels: { readonly canvasKernel: CanvasMathKernel },
    ) {
      const next = kernels.canvasKernel.fitBox(
        { width: data.width, height: data.height },
        { x: data.x, y: data.y, z: data.z },
        ev.box,
        {
          leftOpen: ev.leftOpen,
          rightOpen: ev.rightOpen,
          leftWidth: ev.leftWidth,
          rightWidth: ev.rightWidth,
          preserveLowerZoom: ev.preserveLowerZoom,
        },
      );
      applyTransform(data, next, kernels.canvasKernel.clampZoom);
    },
    framesSynced(
      _st: unknown,
      ev: { readonly canvases: ReadonlyArray<BoardCanvasItem>; readonly activeCanvasId: string | null },
      data: CanvasViewportData,
    ) {
      const prevById = new Map(data.frames.map((f) => [f.id, f]));
      data.frames = ev.canvases.map((c) => {
        const prev = prevById.get(c.id);
        return {
          id: c.id,
          title: c.title,
          x: prev ? prev.x : Math.round(c.x),
          y: prev ? prev.y : Math.round(c.y),
          width: Math.round(c.width),
          height: Math.round(c.height),
          variantId: c.variantId ?? prev?.variantId ?? null,
        };
      });
      data.activeFrameId = ev.activeCanvasId || data.frames[0]?.id || null;
    },
    frameSelected(_st: unknown, ev: { readonly frameId: string }, data: CanvasViewportData) {
      if (data.frames.some((f) => f.id === ev.frameId)) {
        data.activeFrameId = ev.frameId;
      }
    },
    frameMoved(
      _st: unknown,
      ev: { readonly frameId: string; readonly x: number; readonly y: number },
      data: CanvasViewportData,
    ) {
      const idx = data.frames.findIndex((f) => f.id === ev.frameId);
      if (idx >= 0) {
        const nextFrames = [...data.frames];
        nextFrames[idx] = {
          ...nextFrames[idx]!,
          x: Math.round(ev.x),
          y: Math.round(ev.y),
        };
        data.frames = nextFrames;
      }
    },
  };
}

function applyResizeAndOptionalFit(
  ev: {
    readonly width: number;
    readonly height: number;
    readonly fitBox: Box | null;
    readonly preserveLowerZoom: boolean;
    readonly leftOpen: boolean;
    readonly rightOpen: boolean;
    readonly leftWidth: number;
    readonly rightWidth: number;
  },
  data: CanvasViewportData,
  kernels: { readonly canvasKernel: CanvasMathKernel },
): boolean {
  const valid = Number.isFinite(ev.width) && Number.isFinite(ev.height) && ev.width > 0 && ev.height > 0;
  data.width = Number.isFinite(ev.width) ? ev.width : data.width;
  data.height = Number.isFinite(ev.height) ? ev.height : data.height;
  if (valid && ev.fitBox) {
    const next = kernels.canvasKernel.fitBox(
      { width: data.width, height: data.height },
      { x: data.x, y: data.y, z: data.z },
      ev.fitBox,
      {
        leftOpen: ev.leftOpen,
        rightOpen: ev.rightOpen,
        leftWidth: ev.leftWidth,
        rightWidth: ev.rightWidth,
        preserveLowerZoom: ev.preserveLowerZoom,
      },
    );
    applyTransform(data, next, kernels.canvasKernel.clampZoom);
  }
  return valid;
}

export const canvasPure = defineCanvasPure<{ readonly canvasKernel: CanvasMathKernel }>({
  viewport: {
    unmeasured: {
      canvasResized(_st, ev, next, data, kernels) {
        const valid = applyResizeAndOptionalFit(ev, data, kernels);
        return valid ? next.measured() : next.stay();
      },
      ...commonViewportHandlers(),
    },
    measured: {
      canvasResized(_st, ev, data, kernels) {
        applyResizeAndOptionalFit(ev, data, kernels);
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
      projectOpened(_st, _ev, next) {
        return next.pendingAll();
      },
      fitAllArmed(_st, _ev, next) {
        return next.pendingAll();
      },
      fitTargetArmed(_st, ev, next) {
        return next.pendingTarget({ targetId: ev.targetId, fitZoom: ev.fitZoom });
      },
    },
    pendingAll: {
      projectOpened() {},
      homePressed(_st, _ev, next) {
        return next.idle();
      },
      canvasResized(_st, ev, next) {
        const valid =
          Number.isFinite(ev.width) && Number.isFinite(ev.height) && ev.width > 0 && ev.height > 0;
        return valid && ev.fitBox ? next.idle() : next.stay();
      },
      fitFulfilled(_st, ev, next) {
        return ev.clearWhenApplied ? next.idle() : next.stay();
      },
      fitCleared(_st, _ev, next) {
        return next.idle();
      },
      canvasPanned(_st, _ev, next) {
        return next.idle();
      },
      canvasZoomStepped(_st, _ev, next) {
        return next.idle();
      },
      canvasZoomReset(_st, _ev, next) {
        return next.idle();
      },
      canvasCenterBox(_st, _ev, next) {
        return next.idle();
      },
      fitTargetArmed(_st, ev, next) {
        return next.pendingTarget({ targetId: ev.targetId, fitZoom: ev.fitZoom });
      },
    },
    pendingTarget: {
      projectOpened(_st, _ev, next) {
        return next.pendingAll();
      },
      homePressed(_st, _ev, next) {
        return next.idle();
      },
      canvasResized(_st, ev, next) {
        const valid =
          Number.isFinite(ev.width) && Number.isFinite(ev.height) && ev.width > 0 && ev.height > 0;
        return valid && ev.fitBox ? next.idle() : next.stay();
      },
      fitFulfilled(_st, ev, next) {
        return ev.clearWhenApplied ? next.idle() : next.stay();
      },
      fitCleared(_st, _ev, next) {
        return next.idle();
      },
      canvasPanned(_st, _ev, next) {
        return next.idle();
      },
      canvasZoomStepped(_st, _ev, next) {
        return next.idle();
      },
      canvasZoomReset(_st, _ev, next) {
        return next.idle();
      },
      canvasCenterBox(_st, _ev, next) {
        return next.idle();
      },
      fitAllArmed(_st, _ev, next) {
        return next.pendingAll();
      },
      fitTargetArmed(_st, ev, next) {
        return next.pendingTarget({ targetId: ev.targetId, fitZoom: ev.fitZoom });
      },
    },
    properties: {
      'fitCleared always returns fit to idle'(_before, after: CanvasSnapshot, ev) {
        if (ev.type === 'fitCleared') {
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
      projectOpened(_st, _ev, next) {
        return next.off();
      },
      homePressed(_st, _ev, next) {
        return next.off();
      },
    },
    properties: {
      'commentModeExited always returns commentTool to off'(_before, after: CanvasSnapshot, ev) {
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
        pendingFitZoom: fitState.state === 'pendingTarget' ? fitState.fitZoom : true,
        placingComment: reads.commentTool.state.state === 'placing',
        frames: vp.frames,
        activeFrameId: vp.activeFrameId,
      };
    },
  },
});
