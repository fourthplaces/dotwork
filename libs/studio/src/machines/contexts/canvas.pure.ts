import {
  defineCanvasPure,
  type CanvasSnapshot,
  type CanvasViewportData,
} from './canvas.gen.ts';
import type {
  Box,
  CanvasClampContext,
  CanvasToolEvent,
  CanvasToolState,
  Size,
  Transform,
} from './types.gen.ts';

export interface CanvasMathKernel {
  readonly idleCanvasToolState: CanvasToolState;
  readonly transitionCanvasTool: (
    prev: CanvasToolState,
    event: CanvasToolEvent,
  ) => CanvasToolState;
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
    root: {
      canvasPanned(_st, ev, data, kernels) {
        const next = kernels.canvasKernel.panOrZoom(
          { x: data.x, y: data.y, z: data.z },
          { width: data.width, height: data.height },
          ev,
          ev.clampCtx,
        );
        applyTransform(data, next, kernels.canvasKernel.clampZoom);
      },
      canvasZoomStepped(_st, ev, data, kernels) {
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
      canvasZoomReset(_st, ev, data, kernels) {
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
      canvasCenterBox(_st, ev, data, kernels) {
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
      transformSet(_st, ev, data, kernels) {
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
      targetFocused(_st, ev, data, kernels) {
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
      fitFulfilled(_st, ev, data, kernels) {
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
      framesSynced(_st, ev, data) {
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
      frameSelected(_st, ev, data) {
        if (data.frames.some((f) => f.id === ev.frameId)) {
          data.activeFrameId = ev.frameId;
        }
      },
      frameMoved(_st, ev, data) {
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
    },
    unmeasured: {
      canvasResized(_st, ev, next, data, kernels) {
        const valid = applyResizeAndOptionalFit(ev, data, kernels);
        return valid ? next.measured() : next.stay();
      },
    },
    measured: {
      canvasResized(_st, ev, data, kernels) {
        applyResizeAndOptionalFit(ev, data, kernels);
      },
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
    pendingAll: {
      canvasResized(_st, ev, next) {
        const valid =
          Number.isFinite(ev.width) && Number.isFinite(ev.height) && ev.width > 0 && ev.height > 0;
        return valid && ev.fitBox ? next.idle() : next.stay();
      },
      fitFulfilled(_st, ev, next) {
        return ev.clearWhenApplied ? next.idle() : next.stay();
      },
    },
    pendingTarget: {
      canvasResized(_st, ev, next) {
        const valid =
          Number.isFinite(ev.width) && Number.isFinite(ev.height) && ev.width > 0 && ev.height > 0;
        return valid && ev.fitBox ? next.idle() : next.stay();
      },
      fitFulfilled(_st, ev, next) {
        return ev.clearWhenApplied ? next.idle() : next.stay();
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
    },
    properties: {
      'commentModeExited always returns commentTool to off'(_before, after: CanvasSnapshot, ev) {
        if (ev.type !== 'commentModeExited') return true;
        return after.commentTool.state === 'off';
      },
    },
  },
  interaction: {
    ready: {
      canvasToolEventDispatched(_st, ev, data, kernels) {
        const prev = data.canvasToolState ?? kernels.canvasKernel.idleCanvasToolState;
        data.canvasToolState = kernels.canvasKernel.transitionCanvasTool(prev, ev.event);
      },
    },
    properties: {
      'homePressed resets interaction tool and overlays'(_before, after: CanvasSnapshot, ev) {
        if (ev.type !== 'homePressed') return true;
        const inter = after.interactionData;
        return (
          inter.selectedCanvasToolId === 'select' &&
          inter.canvasToolState === null &&
          inter.inlineTextEdit === null &&
          inter.canvasMenu === null
        );
      },
    },
  },
  views: {
    ui(reads) {
      const vp = reads.viewport.data;
      const fitState = reads.fit.state;
      const inter = reads.interaction.data;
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
        selectedCanvasToolId: inter.selectedCanvasToolId,
        canvasToolMode: inter.canvasToolState?.mode ?? 'idle',
        inlineTextEdit: inter.inlineTextEdit,
        canvasMenu: inter.canvasMenu,
        frames: vp.frames,
        activeFrameId: vp.activeFrameId,
      };
    },
  },
});
