import { SurfaceCanvasDecoder } from '@fourthplaces/surface-stream/browser';
import type { NativeDevicePreset } from './typesAndLayout.ts';
import {
  MAX_CONSECUTIVE_H264_ERRORS,
  type MultiDeviceCardEntry,
  type NativeSurfaceHostContext,
} from './hostContext.ts';
import type { NativeFramesController } from './hostFrames.ts';
import type { NativeStreamAndPreviewController } from './hostStreamAndPreview.ts';

export interface NativeMountController {
  attach(container: HTMLElement | null): void;
  cleanup(): void;
}

export function createNativeMountController(
  ctx: NativeSurfaceHostContext,
  frames: NativeFramesController,
  stream: NativeStreamAndPreviewController,
): NativeMountController {
  const mapPointerToLogical = (
    ev: MouseEvent | PointerEvent | WheelEvent,
  ): { x: number; y: number } | null => {
    if (!ctx.canvasEl) return null;
    const rect = ctx.canvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const x = ((ev.clientX - rect.left) / rect.width) * ctx.latestLogicalWidth;
    const y = ((ev.clientY - rect.top) / rect.height) * ctx.latestLogicalHeight;
    return {
      x: Math.max(0, Math.min(ctx.latestLogicalWidth, x)),
      y: Math.max(0, Math.min(ctx.latestLogicalHeight, y)),
    };
  };

  const onWindowBlur = () => {
    ctx.isPointerDown = false;
    stream.sendStreamJson({ type: 'key', action: 'releaseModifiers' });
  };

  const cleanup = () => {
    stream.closeStream();
    stream.cancelElementTruth();
    ctx.activeAbort?.abort();
    ctx.activeAbort = null;
    ctx.resizeObserver?.disconnect();
    ctx.resizeObserver = null;
    ctx.shellHostEl = null;
    if (typeof window !== 'undefined') {
      window.removeEventListener('blur', onWindowBlur);
    }
    ctx.activeFrameDragCleanup?.();
    ctx.activeFrameDragCleanup = null;
    if (ctx.barEl) {
      ctx.barEl.remove?.();
      ctx.barEl = null;
    }
    ctx.barMountedExternally = false;
    if (ctx.containerEl) {
      ctx.containerEl.textContent = '';
      ctx.containerEl = null;
    }
    ctx.streamDecoder?.dispose();
    ctx.streamDecoder = null;
    ctx.schemeBtnEl = null;
    ctx.h264CircuitOpen = false;
    ctx.canvasEl = null;
    ctx.imgEl = null;
    ctx.cropCanvasEl = null;
    ctx.activeElementCrop = null;
    ctx.frameEl = null;
    ctx.framesStageEl = null;
    ctx.framesButtonEl = null;
    ctx.addFrameButtonEl = null;
    ctx.framesCardEntries = [];
    ctx.framesStageBoxes = {};
    ctx.multiDeviceEl = null;
    ctx.multiDeviceCards = [];
    ctx.statusEl = null;
    ctx.errorEl = null;
    ctx.componentSelectEl = null;
    ctx.refreshDeviceButtonStylesFn = null;
    ctx.activateSingleDeviceFn = null;
    ctx.activateFramesModeFn = null;
    ctx.payloadInitialized = false;
    ctx.notifyFramesState();
  };

  const attach = (container: HTMLElement | null) => {
    cleanup();
    if (!container || ctx.disposed) return;
    ctx.containerEl = container;
    const doc = container.ownerDocument;
    container.textContent = '';

    const shellHost =
      typeof container.closest === 'function'
        ? (container.closest('.dw-stage-shell') as HTMLElement | null)
        : null;
    ctx.shellHostEl = shellHost;
    ctx.barMountedExternally = Boolean(shellHost);

    const stageWrap = doc.createElement('div');
    stageWrap.setAttribute('data-dotwork-native-surface', ctx.options.targetId);
    stageWrap.style.position = 'relative';
    stageWrap.style.width = '100%';
    stageWrap.style.height = '100%';
    stageWrap.style.display = 'flex';
    stageWrap.style.flexDirection = 'column';
    stageWrap.style.alignItems = 'center';
    stageWrap.style.justifyContent = 'center';
    stageWrap.style.gap = '10px';
    stageWrap.style.padding = shellHost ? '76px 20px 78px' : '66px 16px 76px';
    stageWrap.style.boxSizing = 'border-box';
    stageWrap.style.overflow = shellHost ? 'visible' : 'hidden';

    const bar = doc.createElement('div');
    bar.setAttribute('data-dotwork-native-toolbar', 'true');
    bar.style.flexShrink = '0';
    bar.style.display = 'flex';
    bar.style.alignItems = 'center';
    bar.style.justifyContent = 'center';
    bar.style.flexWrap = 'nowrap';
    bar.style.whiteSpace = 'nowrap';
    bar.style.maxWidth = shellHost ? 'calc(100% - 32px)' : '100%';
    bar.style.gap = '4px';
    bar.style.padding = '3px 8px';
    bar.style.borderRadius = '16px';
    bar.style.background = 'rgba(15, 23, 42, 0.9)';
    bar.style.border = '1px solid rgba(148, 163, 184, 0.22)';
    bar.style.boxShadow = '0 6px 20px rgba(0, 0, 0, 0.35)';
    bar.style.color = '#e2e8f0';
    bar.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
    bar.style.fontSize = '11px';
    bar.style.pointerEvents = 'auto';
    if (shellHost) {
      bar.style.position = 'absolute';
      bar.style.top = '58px';
      bar.style.left = '50%';
      bar.style.transform = 'translateX(-50%)';
      bar.style.zIndex = '16';
    }
    ctx.barEl = bar;
    ctx.syncExternalBarPosition();

    const deviceButtons: HTMLButtonElement[] = [];
    const refreshDeviceButtonStyles = () => {
      for (const btn of deviceButtons) {
        const btnId = btn.getAttribute('data-device-id');
        const active =
          ctx.viewMode === 'frames'
            ? btnId === '__frames__'
            : ctx.viewMode === 'allDevices'
              ? btnId === '__all__'
              : btnId === ctx.device.id;
        btn.style.background = active ? 'rgba(82, 255, 216, 0.18)' : 'transparent';
        btn.style.color = active ? '#52ffd8' : '#cbd5e1';
        btn.style.borderColor = active ? 'rgba(82, 255, 216, 0.45)' : 'transparent';
      }
    };
    ctx.refreshDeviceButtonStylesFn = refreshDeviceButtonStyles;

    const activateSingleDevice = (
      preset: NativeDevicePreset,
      componentOverride?: string,
    ) => {
      ctx.userChoseViewMode = true;
      const wasSingle = ctx.viewMode === 'single';
      const compChanged = Boolean(componentOverride && componentOverride !== ctx.selectedComponent);
      if (componentOverride) {
        ctx.selectedComponent = componentOverride;
        ctx.syncComponentOptions();
      }
      if (wasSingle && ctx.device.id === preset.id && !compChanged) return;
      ctx.viewMode = 'single';
      ctx.device = preset;
      ctx.latestLogicalWidth = ctx.device.width;
      ctx.latestLogicalHeight = ctx.device.height;
      ctx.latestNativeRects = {};
      ctx.latestRectSourceIds = {};
      ctx.geometry.resetEpoch();
      if (ctx.frameEl) ctx.frameEl.style.display = 'flex';
      if (ctx.multiDeviceEl) ctx.multiDeviceEl.style.display = 'none';
      if (ctx.framesStageEl) ctx.framesStageEl.style.display = 'none';
      ctx.notifyFramesState();
      ctx.syncComponentOptions();
      refreshDeviceButtonStyles();
      ctx.syncDeviceFrameChrome();
      if (ctx.activeElementCrop) {
        void stream.renderElementCropOverlay(ctx.activeElementCrop);
      } else if (ctx.wsConnected) {
        if (compChanged && ctx.selectedComponent) {
          stream.sendStreamJson({ type: 'component', name: ctx.selectedComponent });
        }
        stream.sendStreamJson({
          type: 'resize',
          width: ctx.device.width,
          height: ctx.device.height,
          scale: ctx.device.scale,
        });
      } else if (ctx.options.buildStreamUrl && typeof WebSocket !== 'undefined') {
        stream.connectStream();
      } else {
        void stream.requestNativeRender();
      }
    };
    ctx.activateSingleDeviceFn = activateSingleDevice;

    const activateFramesMode = (fromUser: boolean) => {
      if (fromUser) ctx.userChoseViewMode = true;
      if (ctx.artboardFrames.length === 0) return;
      ctx.viewMode = 'frames';
      stream.closeStream();
      ctx.geometry.resetEpoch();
      if (ctx.frameEl) ctx.frameEl.style.display = 'none';
      if (ctx.multiDeviceEl) ctx.multiDeviceEl.style.display = 'none';
      if (ctx.framesStageEl) ctx.framesStageEl.style.display = 'block';
      ctx.syncComponentOptions();
      refreshDeviceButtonStyles();
      frames.buildFramesCardsDom();
      void frames.requestFramesRender();
    };
    ctx.activateFramesModeFn = activateFramesMode;

    const activateMultiDevice = () => {
      ctx.userChoseViewMode = true;
      if (ctx.viewMode === 'allDevices') return;
      ctx.viewMode = 'allDevices';
      ctx.geometry.resetEpoch();
      if (ctx.frameEl) ctx.frameEl.style.display = 'none';
      if (ctx.framesStageEl) ctx.framesStageEl.style.display = 'none';
      if (ctx.multiDeviceEl) ctx.multiDeviceEl.style.display = 'grid';
      ctx.notifyFramesState();
      ctx.syncComponentOptions();
      refreshDeviceButtonStyles();
      ctx.syncDeviceFrameChrome();
      void frames.requestMultiDeviceRender();
    };

    const framesBtn = doc.createElement('button');
    framesBtn.type = 'button';
    framesBtn.setAttribute('data-device-id', '__frames__');
    framesBtn.textContent = `Frames (${ctx.artboardFrames.length})`;
    framesBtn.title = 'View all @frame screens side-by-side (double-click any screen to stream live)';
    framesBtn.style.display = ctx.artboardFrames.length > 0 ? 'inline-flex' : 'none';
    framesBtn.style.alignItems = 'center';
    framesBtn.style.border = '1px solid transparent';
    framesBtn.style.borderRadius = '999px';
    framesBtn.style.padding = '3px 8px';
    framesBtn.style.cursor = 'pointer';
    framesBtn.style.fontSize = '11px';
    framesBtn.style.fontWeight = '600';
    framesBtn.addEventListener('click', () => activateFramesMode(true));
    ctx.framesButtonEl = framesBtn;
    deviceButtons.push(framesBtn);
    bar.appendChild(framesBtn);

    for (const preset of ctx.presets) {
      const btn = doc.createElement('button');
      btn.type = 'button';
      btn.setAttribute('data-device-id', preset.id);
      btn.textContent = preset.label;
      btn.style.border = '1px solid transparent';
      btn.style.borderRadius = '999px';
      btn.style.padding = '3px 8px';
      btn.style.cursor = 'pointer';
      btn.style.fontSize = '11px';
      btn.style.fontWeight = '600';
      btn.addEventListener('click', () => activateSingleDevice(preset));
      deviceButtons.push(btn);
      bar.appendChild(btn);
    }

    if (ctx.presets.length > 1) {
      const allBtn = doc.createElement('button');
      allBtn.type = 'button';
      allBtn.setAttribute('data-device-id', '__all__');
      allBtn.textContent = 'All';
      allBtn.title = 'Compare all device presets side-by-side';
      allBtn.style.border = '1px solid transparent';
      allBtn.style.borderRadius = '999px';
      allBtn.style.padding = '3px 8px';
      allBtn.style.cursor = 'pointer';
      allBtn.style.fontSize = '11px';
      allBtn.style.fontWeight = '600';
      allBtn.addEventListener('click', activateMultiDevice);
      deviceButtons.push(allBtn);
      bar.appendChild(allBtn);
    }
    refreshDeviceButtonStyles();

    const schemeBtn = doc.createElement('button');
    ctx.schemeBtnEl = schemeBtn;
    schemeBtn.type = 'button';
    schemeBtn.setAttribute('data-native-scheme-toggle', 'true');
    schemeBtn.textContent = ctx.colorScheme === 'dark' ? 'Dark' : 'Light';
    schemeBtn.style.border = '1px solid rgba(148, 163, 184, 0.28)';
    schemeBtn.style.borderRadius = '999px';
    schemeBtn.style.padding = '3px 8px';
    schemeBtn.style.cursor = 'pointer';
    schemeBtn.style.background = 'rgba(255, 255, 255, 0.06)';
    schemeBtn.style.color = '#f8fafc';
    schemeBtn.style.fontSize = '11px';
    schemeBtn.style.fontWeight = '600';
    schemeBtn.addEventListener('click', () => {
      ctx.colorScheme = ctx.colorScheme === 'dark' ? 'light' : 'dark';
      schemeBtn.textContent = ctx.colorScheme === 'dark' ? 'Dark' : 'Light';
      ctx.syncDeviceFrameChrome();
      if (ctx.viewMode === 'frames') {
        void frames.requestFramesRender();
      } else if (ctx.viewMode === 'allDevices') {
        void frames.requestMultiDeviceRender();
      } else if (ctx.activeElementCrop) {
        void stream.renderElementCropOverlay(ctx.activeElementCrop);
      } else if (ctx.wsConnected) {
        stream.sendStreamJson({ type: 'colorScheme', value: ctx.colorScheme });
      } else {
        void stream.requestNativeRender();
      }
    });
    bar.appendChild(schemeBtn);

    const compSelect = doc.createElement('select');
    compSelect.setAttribute('data-native-component-select', 'true');
    compSelect.style.display = 'none';
    compSelect.style.background = 'rgba(15, 23, 42, 0.9)';
    compSelect.style.color = '#f8fafc';
    compSelect.style.border = '1px solid rgba(148, 163, 184, 0.28)';
    compSelect.style.borderRadius = '999px';
    compSelect.style.padding = '2px 8px';
    compSelect.style.height = '24px';
    compSelect.style.lineHeight = '18px';
    compSelect.style.whiteSpace = 'nowrap';
    compSelect.style.fontSize = '11px';
    compSelect.addEventListener('change', () => {
      ctx.selectedComponent = compSelect.value || undefined;
      if (ctx.viewMode === 'frames') {
        ctx.syncDeviceFrameChrome();
      } else if (ctx.viewMode === 'allDevices') {
        void frames.requestMultiDeviceRender();
      } else if (ctx.activeElementCrop) {
        void stream.renderElementCropOverlay(ctx.activeElementCrop);
      } else if (ctx.wsConnected && ctx.selectedComponent) {
        stream.sendStreamJson({ type: 'component', name: ctx.selectedComponent });
      } else {
        void stream.requestNativeRender();
      }
    });
    ctx.componentSelectEl = compSelect;
    bar.appendChild(compSelect);

    const addFrameBtn = doc.createElement('button');
    addFrameBtn.type = 'button';
    addFrameBtn.setAttribute('data-native-add-frame', 'true');
    addFrameBtn.textContent = '+ Frame';
    addFrameBtn.title = 'Add a new @frame screen to this file';
    addFrameBtn.style.display = ctx.options.primitives?.stack?.trim() ? 'inline-flex' : 'none';
    addFrameBtn.style.alignItems = 'center';
    addFrameBtn.style.border = '1px solid rgba(82, 255, 216, 0.32)';
    addFrameBtn.style.borderRadius = '999px';
    addFrameBtn.style.padding = '3px 8px';
    addFrameBtn.style.cursor = 'pointer';
    addFrameBtn.style.background = 'rgba(82, 255, 216, 0.08)';
    addFrameBtn.style.color = '#52ffd8';
    addFrameBtn.style.fontSize = '11px';
    addFrameBtn.style.fontWeight = '600';
    addFrameBtn.addEventListener('click', frames.emitAddArtboardFrame);
    ctx.addFrameButtonEl = addFrameBtn;
    bar.appendChild(addFrameBtn);

    const statusSpan = doc.createElement('span');
    statusSpan.setAttribute('data-native-status', 'true');
    statusSpan.style.color = '#94a3b8';
    statusSpan.style.paddingLeft = '4px';
    statusSpan.style.fontWeight = '600';
    statusSpan.style.fontSize = '10.5px';
    statusSpan.style.whiteSpace = 'nowrap';
    statusSpan.textContent = 'Ready';
    statusSpan.title = `${ctx.displayLabel} · ready`;
    ctx.statusEl = statusSpan;
    bar.appendChild(statusSpan);

    // Quiet single-driver Live runner baton pill: hidden when solo or when you hold the wheel;
    // appears only when another teammate/agent currently drives this shared native runner.
    const batonWrap = doc.createElement('span');
    batonWrap.setAttribute('data-native-baton', 'true');
    batonWrap.style.display = 'none';
    batonWrap.style.alignItems = 'center';
    batonWrap.style.gap = '6px';
    batonWrap.style.marginLeft = '4px';

    const batonLbl = doc.createElement('span');
    batonLbl.style.color = '#C67D3B';
    batonLbl.style.fontSize = '10.5px';
    batonLbl.style.fontWeight = '600';
    batonLbl.style.whiteSpace = 'nowrap';
    batonWrap.appendChild(batonLbl);

    const takeControlBtn = doc.createElement('button');
    takeControlBtn.type = 'button';
    takeControlBtn.textContent = 'Take control';
    takeControlBtn.style.border = '1px solid rgba(198, 125, 59, 0.45)';
    takeControlBtn.style.borderRadius = '999px';
    takeControlBtn.style.padding = '2px 8px';
    takeControlBtn.style.cursor = 'pointer';
    takeControlBtn.style.background = 'rgba(198, 125, 59, 0.14)';
    takeControlBtn.style.color = '#f8fafc';
    takeControlBtn.style.fontSize = '10.5px';
    takeControlBtn.style.fontWeight = '600';
    takeControlBtn.addEventListener('click', (ev) => {
      ev.stopPropagation();
      stream.sendStreamJson({ type: 'baton_claim' });
    });
    batonWrap.appendChild(takeControlBtn);
    ctx.batonPillEl = batonWrap;
    ctx.batonLabelEl = batonLbl;
    bar.appendChild(batonWrap);
    ctx.syncBatonChrome();

    const bezel = doc.createElement('div');
    bezel.setAttribute('data-dotwork-native-bezel', 'true');
    bezel.style.position = 'relative';
    bezel.style.flex = '1 1 auto';
    bezel.style.minHeight = '0';
    bezel.style.maxHeight = '100%';
    bezel.style.maxWidth = '100%';
    bezel.style.display = 'flex';
    bezel.style.alignItems = 'center';
    bezel.style.justifyContent = 'center';
    bezel.style.overflow = 'hidden';
    bezel.style.boxShadow = '0 24px 64px rgba(0, 0, 0, 0.55)';
    ctx.frameEl = bezel;
    ctx.syncDeviceFrameChrome();

    // Live WebCodecs / PNG interactive canvas
    const canvas = doc.createElement('canvas');
    canvas.setAttribute('data-dotwork-native-stream', ctx.options.targetId);
    canvas.tabIndex = 0;
    canvas.width = Math.round(ctx.device.width * ctx.device.scale);
    canvas.height = Math.round(ctx.device.height * ctx.device.scale);
    canvas.style.width = '100%';
    canvas.style.height = '100%';
    canvas.style.display = 'none';
    canvas.style.outline = 'none';
    canvas.style.userSelect = 'none';
    canvas.style.cursor = 'pointer';
    canvas.style.touchAction = 'none';

    canvas.addEventListener('pointerdown', (ev) => {
      if (!ctx.wsConnected || ctx.batonOtherDriverLabel) return;
      const pt = mapPointerToLogical(ev);
      if (!pt) return;
      ctx.isPointerDown = true;
      canvas.focus({ preventScroll: true });
      try {
        canvas.setPointerCapture?.(ev.pointerId);
      } catch {
        /* ignore */
      }
      stream.sendStreamJson({ type: 'pointer', action: 'down', x: pt.x, y: pt.y });
    });

    canvas.addEventListener('pointermove', (ev) => {
      if (!ctx.wsConnected) return;
      const pt = mapPointerToLogical(ev);
      if (!pt) return;
      const now = performance.now();
      if (ctx.isPointerDown) {
        if (now - ctx.lastMoveSentAt < 12) return;
        ctx.lastMoveSentAt = now;
        stream.sendStreamJson({ type: 'pointer', action: 'drag', x: pt.x, y: pt.y });
      } else {
        if (now - ctx.lastMoveSentAt < 32) return;
        ctx.lastMoveSentAt = now;
        stream.sendStreamJson({ type: 'pointer', action: 'move', x: pt.x, y: pt.y });
      }
    });

    const handlePointerEnd = (ev: PointerEvent) => {
      if (!ctx.wsConnected || !ctx.isPointerDown) return;
      ctx.isPointerDown = false;
      const pt = mapPointerToLogical(ev);
      if (!pt) return;
      stream.sendStreamJson({ type: 'pointer', action: 'up', x: pt.x, y: pt.y });
    };
    canvas.addEventListener('pointerup', handlePointerEnd);
    canvas.addEventListener('pointercancel', handlePointerEnd);

    canvas.addEventListener(
      'wheel',
      (ev) => {
        if (!ctx.wsConnected) return;
        const pt = mapPointerToLogical(ev);
        if (!pt) return;
        ev.preventDefault();
        stream.sendStreamJson({
          type: 'wheel',
          x: pt.x,
          y: pt.y,
          deltaX: ev.deltaX,
          deltaY: ev.deltaY,
        });
      },
      { passive: false },
    );

    canvas.addEventListener('keydown', (ev) => {
      if (!ctx.wsConnected) return;
      if (ev.key === 'Backspace') {
        ev.preventDefault();
        ev.stopPropagation();
        stream.sendStreamJson({ type: 'key', action: 'backspace' });
      } else if (ev.key === 'Enter') {
        ev.preventDefault();
        ev.stopPropagation();
        stream.sendStreamJson({ type: 'key', action: 'enter' });
      } else if (ev.key === 'Escape') {
        ev.preventDefault();
        ev.stopPropagation();
        stream.sendStreamJson({ type: 'key', action: 'escape' });
      } else if (ev.key.length === 1 && !ev.metaKey && !ev.ctrlKey && !ev.altKey) {
        ev.preventDefault();
        ev.stopPropagation();
        stream.sendStreamJson({ type: 'key', action: 'text', text: ev.key });
      }
    });

    ctx.canvasEl = canvas;
    ctx.streamDecoder =
      typeof canvas.getContext === 'function'
        ? new SurfaceCanvasDecoder(canvas, {
            onKeyframeRequest: () => {
              if (ctx.disposed || ctx.h264CircuitOpen) return;
              ctx.consecutiveH264Errors += 1;
              if (ctx.consecutiveH264Errors >= MAX_CONSECUTIVE_H264_ERRORS) {
                // Trip VideoDecoder error circuit breaker: fall back cleanly to lossless PNG
                // instead of looping `requestKeyframe` indefinitely.
                ctx.h264CircuitOpen = true;
                ctx.streamDecoder?.reset();
                stream.sendStreamJson({ type: 'preferPng' });
                return;
              }
              stream.sendStreamJson({ type: 'requestKeyframe' });
            },
            onPaint: (event) => {
              if (ctx.disposed) return;
              if (event.kind === 'h264') {
                ctx.consecutiveH264Errors = 0;
              }
              if (!ctx.hasReceivedStreamFrame) {
                ctx.hasReceivedStreamFrame = true;
                ctx.hasEverPaintedCanvas = true;
                ctx.setVisualMode(true);
                ctx.syncProjectedRects();
              }
            },
          })
        : null;
    bezel.appendChild(canvas);

    // Snapshot fallback image
    const img = doc.createElement('img');
    img.setAttribute('data-dotwork-native-frame', ctx.options.targetId);
    img.alt = `${ctx.options.targetId} native preview`;
    img.style.width = '100%';
    img.style.height = '100%';
    img.style.display = 'block';
    img.style.objectFit = 'contain';
    img.style.userSelect = 'none';
    img.draggable = false;
    img.addEventListener('load', () => ctx.syncProjectedRects());
    ctx.imgEl = img;
    bezel.appendChild(img);

    // Isolated Element Time Machine crop overlay (0ms rect-guided composite over frozen base frame)
    const cropCanvas = doc.createElement('canvas');
    cropCanvas.setAttribute('data-dotwork-native-element-crop', ctx.options.targetId);
    cropCanvas.style.position = 'absolute';
    cropCanvas.style.inset = '0';
    cropCanvas.style.width = '100%';
    cropCanvas.style.height = '100%';
    cropCanvas.style.pointerEvents = 'none';
    cropCanvas.style.display = 'none';
    cropCanvas.style.zIndex = '12';
    ctx.cropCanvasEl = cropCanvas;
    bezel.appendChild(cropCanvas);

    const errBox = doc.createElement('pre');
    errBox.setAttribute('data-dotwork-native-error', 'true');
    errBox.style.display = 'none';
    errBox.style.position = 'absolute';
    errBox.style.left = '16px';
    errBox.style.right = '16px';
    errBox.style.bottom = '16px';
    errBox.style.margin = '0';
    errBox.style.padding = '12px 14px';
    errBox.style.borderRadius = '10px';
    errBox.style.background = 'rgba(24, 10, 14, 0.94)';
    errBox.style.border = '1px solid rgba(248, 113, 113, 0.6)';
    errBox.style.color = '#fecaca';
    errBox.style.fontFamily = 'ui-monospace, SFMono-Regular, Menlo, monospace';
    errBox.style.fontSize = '12px';
    errBox.style.whiteSpace = 'pre-wrap';
    errBox.style.zIndex = '20';
    ctx.errorEl = errBox;

    // Multi-device side-by-side simultaneous viewport gallery (activated via "All" preset button)
    const gallery = doc.createElement('div');
    gallery.setAttribute('data-dotwork-native-multidevice', 'true');
    gallery.style.display = 'none';
    gallery.style.flex = '1 1 auto';
    gallery.style.minHeight = '0';
    gallery.style.width = '100%';
    gallery.style.maxWidth = '100%';
    gallery.style.height = '100%';
    gallery.style.gridTemplateColumns = `repeat(${Math.max(1, ctx.presets.length)}, minmax(0, 1fr))`;
    gallery.style.alignItems = 'center';
    gallery.style.justifyItems = 'center';
    gallery.style.gap = '16px';
    gallery.style.overflow = 'hidden';
    gallery.style.padding = '8px 16px';
    gallery.style.boxSizing = 'border-box';
    gallery.style.pointerEvents = 'auto';

    const builtCards: MultiDeviceCardEntry[] = [];
    for (const preset of ctx.presets) {
      const card = doc.createElement('div');
      card.setAttribute('data-multi-device-card', preset.id);
      card.style.display = 'flex';
      card.style.flexDirection = 'column';
      card.style.alignItems = 'center';
      card.style.justifyContent = 'center';
      card.style.gap = '6px';
      card.style.width = '100%';
      card.style.height = '100%';
      card.style.minWidth = '0';
      card.style.minHeight = '0';
      card.style.overflow = 'hidden';
      card.style.cursor = 'pointer';
      card.title = `Click to focus ${preset.label} live 60fps stream`;
      card.addEventListener('click', () => activateSingleDevice(preset));

      const header = doc.createElement('div');
      header.style.display = 'flex';
      header.style.alignItems = 'center';
      header.style.gap = '6px';
      header.style.flexShrink = '0';
      header.style.fontFamily = 'ui-sans-serif, -apple-system, BlinkMacSystemFont, sans-serif';
      header.style.fontSize = '11px';
      header.style.color = '#e2e8f0';
      header.style.whiteSpace = 'nowrap';
      header.style.overflow = 'hidden';
      header.style.textOverflow = 'ellipsis';
      header.style.maxWidth = '100%';

      const titleSpan = doc.createElement('strong');
      titleSpan.textContent = preset.label;
      const metaSpan = doc.createElement('span');
      metaSpan.style.color = '#94a3b8';
      metaSpan.textContent = `${preset.width}×${preset.height}`;
      header.appendChild(titleSpan);
      header.appendChild(metaSpan);

      const miniBezel = doc.createElement('div');
      miniBezel.style.position = 'relative';
      miniBezel.style.width = '100%';
      miniBezel.style.flex = '0 1 auto';
      miniBezel.style.minWidth = '0';
      miniBezel.style.minHeight = '0';
      miniBezel.style.maxWidth = '100%';
      miniBezel.style.maxHeight = 'calc(100% - 24px)';
      miniBezel.style.aspectRatio = `${preset.width} / ${preset.height}`;
      miniBezel.style.borderRadius = `${Math.max(8, Math.round(preset.cornerRadius * 0.55))}px`;
      miniBezel.style.overflow = 'hidden';
      miniBezel.style.display = 'flex';
      miniBezel.style.alignItems = 'center';
      miniBezel.style.justifyContent = 'center';
      miniBezel.style.boxShadow = '0 16px 40px rgba(0, 0, 0, 0.45)';

      const miniImg = doc.createElement('img');
      miniImg.alt = `${preset.label} preview`;
      miniImg.style.width = '100%';
      miniImg.style.height = '100%';
      miniImg.style.objectFit = 'contain';
      miniImg.style.display = 'none';
      miniImg.draggable = false;
      miniBezel.appendChild(miniImg);

      card.appendChild(header);
      card.appendChild(miniBezel);
      gallery.appendChild(card);
      builtCards.push({ preset, card, bezel: miniBezel, img: miniImg, status: metaSpan });
    }
    ctx.multiDeviceEl = gallery;
    ctx.multiDeviceCards = builtCards;
    ctx.syncDeviceFrameChrome();

    const framesStage = doc.createElement('div');
    framesStage.setAttribute('data-dotwork-native-frames', 'true');
    framesStage.style.position = 'absolute';
    framesStage.style.inset = '0';
    framesStage.style.display = 'none';
    framesStage.style.overflow = shellHost ? 'visible' : 'hidden';
    ctx.framesStageEl = framesStage;

    // Only mount the built-in device toolbar in standalone / headless hosts. Inside Dotwork
    // Studio (`shellHost`), Studio owns all top/bottom chrome so target engines never inject
    // mismatched floating bars over the canvas.
    if (!shellHost) {
      stageWrap.appendChild(bar);
    }
    stageWrap.appendChild(bezel);
    stageWrap.appendChild(gallery);
    stageWrap.appendChild(framesStage);
    stageWrap.appendChild(errBox);
    container.appendChild(stageWrap);

    if (typeof ResizeObserver !== 'undefined') {
      ctx.resizeObserver = new ResizeObserver(() => {
        if (ctx.viewMode === 'frames') {
          frames.computeAndApplyFramesGeometry();
          ctx.syncNativePixelRendering();
        } else {
          ctx.syncExternalBarPosition();
          ctx.syncProjectedRects();
        }
      });
      ctx.resizeObserver.observe(stageWrap);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('blur', onWindowBlur);
    }

    frames.syncFramesToolbarButtons();
    if (ctx.viewMode === 'frames' && ctx.artboardFrames.length > 0) {
      activateFramesMode(false);
    } else if (ctx.options.buildStreamUrl && typeof WebSocket !== 'undefined') {
      stream.connectStream();
    } else {
      void stream.requestNativeRender();
    }
  };

  return { attach, cleanup };
}
