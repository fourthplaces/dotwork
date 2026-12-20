// Pure, zero-React Wall-25b 60fps DOM/SVG Stage Viewport & Manipulation Surface.
// Replaces `StageShell`, `CanvasBoardLayer`, `ToolsLayer`, `Selectable`, `OverlayRenderer`,
// `FrameHeadersLayer`, `MultiSelectionGroupBox`, `DoodleLayer`, and `MarqueeOverlay`.
// Runs wheel/pinch zoom, pan, pointer-capture move/resize/marquee/doodle/tool-stroke,
// snap guides, frame headers, peer cursors/spotlights, inline text edit, and drag-and-drop
// directly on the DOM with zero React reconciliation.

import type {
  Box,
  DropSource,
  DropTarget,
  NodeRef,
  OverlayPrimitive,
  OverlayTone,
  Point,
  StageInteractionHost,
  Transform,
} from '@dotwork/stage-protocol';
import {
  DOTWORK_COMPONENT_DRAG_MIME,
  type CanvasBoardLayerData,
  type StageFrameHeader,
  type StagePixelGridSpec,
  type StageWheelPayload,
  type ToolsLayerData,
} from '../models.ts';
import { createMarqueeController, type LiveMarqueeState } from './marqueeController.ts';
import { normalizeWheel, wheelDeltaToZoomFactor } from './normalizeWheel.ts';
import { computeBoxSnapDelta, computeUnionBox, toSurfacePoint } from './stageGeometry.ts';
import { createPinOverlayWidget, type MountPinThreadFn } from './pinOverlay.ts';

const SVG_NS = 'http://www.w3.org/2000/svg';

export interface StageViewportData {
  transform: Transform;
  previewMode?: boolean;
  previewViewport?: 'fill' | '16:9' | 'desktop' | 'mobile';
  smoothCamera?: boolean;
  pixelGrid?: StagePixelGridSpec | null;
  onWheel?: (payload: StageWheelPayload) => void;
  onDoubleTapZoomFit?: () => void;
  onBackgroundClick?: () => void;
  board?: CanvasBoardLayerData | null;
  tools: ToolsLayerData;
  mountPinThread?: MountPinThreadFn;
}

export interface StageViewportStandaloneCtx {
  getData(): StageViewportData;
  subscribe(fn: () => void): () => void;
  onRenderMountEl?: (el: HTMLDivElement | null) => void;
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  styles?: Partial<CSSStyleDeclaration>,
  attrs?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (styles) Object.assign(n.style, styles);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  }
  return n;
}

const ACCENT_HEX: Record<string, string> = {
  accent: '#85aed1',
  purple: '#c2ade0',
  emerald: '#6ec49c',
  amber: '#d8b577',
  rose: '#e07a9a',
  cyan: '#67c8d6',
};

function accentHex(c?: { stroke: string } | string): string {
  if (!c) return '#85aed1';
  if (typeof c === 'object') return c.stroke || '#85aed1';
  return ACCENT_HEX[c] || c || '#85aed1';
}

function overlayToneColors(tone: OverlayTone): { stroke: string; fill: string; badgeBg: string; badgeInk: string } {
  switch (tone) {
    case 'selection':
      return { stroke: '#85aed1', fill: 'transparent', badgeBg: '#85aed1', badgeInk: '#0f1216' };
    case 'hover':
      return { stroke: 'rgba(133, 174, 209, 0.72)', fill: 'rgba(133, 174, 209, 0.05)', badgeBg: '#85aed1', badgeInk: '#0f1216' };
    case 'component':
      return { stroke: '#c2ade0', fill: 'rgba(194, 173, 224, 0.06)', badgeBg: '#c2ade0', badgeInk: '#0f1216' };
    case 'slot':
    case 'drop':
      return { stroke: '#6ec49c', fill: 'rgba(110, 196, 156, 0.10)', badgeBg: '#6ec49c', badgeInk: '#0f1216' };
    case 'measurement':
      return { stroke: '#f43f5e', fill: 'transparent', badgeBg: '#f43f5e', badgeInk: '#ffffff' };
    case 'padding':
      return { stroke: 'rgba(110, 196, 156, 0.55)', fill: 'rgba(110, 196, 156, 0.16)', badgeBg: '#6ec49c', badgeInk: '#0f1216' };
    case 'margin':
      return { stroke: 'rgba(216, 181, 119, 0.55)', fill: 'rgba(216, 181, 119, 0.16)', badgeBg: '#d8b577', badgeInk: '#0f1216' };
  }
}

function refKey(ref: NodeRef | null | undefined): string {
  if (!ref) return '';
  return `${ref.targetId}|${ref.surfaceId}|${ref.mountPath.join('/')}|${ref.runtimeId}|${ref.virtId ?? ''}|${ref.sourceId ?? ''}`;
}

function boxesNearlyEqual(a: Box, b: Box): boolean {
  return (
    Math.abs(a.x - b.x) < 0.75 &&
    Math.abs(a.y - b.y) < 0.75 &&
    Math.abs(a.width - b.width) < 0.75 &&
    Math.abs(a.height - b.height) < 0.75
  );
}

export function createStageViewportWidget(
  initialData: StageViewportData,
  onRenderMountEl?: (el: HTMLDivElement | null) => void,
  options?: { deferRenderMount?: boolean },
) {
  let data = initialData;
  let liveMarquee: LiveMarqueeState | null = null;
  let activeSnapX: number | null = null;
  let activeSnapY: number | null = null;
  let activeDropTarget: DropTarget | null = null;
  let incompatibleDrop = false;
  let liveToolStroke: { start: Point; end: Point } | null = null;
  let activeDoodlePoints: Array<[number, number]> | null = null;
  let activeDoodleTimes: number[] = [];
  let gestureSeq = 0;

  // Live 60fps interaction overlays (hover, observeSelection, Alt/Option measure)
  let hoverOverlays: readonly OverlayPrimitive[] = [];
  let observedOverlays: readonly OverlayPrimitive[] = [];
  let measureOverlays: readonly OverlayPrimitive[] = [];
  let hoverRefCurrent: NodeRef | null = null;
  let altHeld = false;
  let hoverReqSeq = 0;
  let clickReqSeq = 0;
  let dblClickReqSeq = 0;
  let measureReqSeq = 0;
  let hoverRaf: number | null = null;
  let pendingHoverScreenPt: Point | null = null;
  let pointerDownPt: Point | null = null;
  let suppressNextClick = false;
  let observeUnsub: (() => void) | null = null;
  let observedInteraction: StageInteractionHost | null = null;
  let observedFn: ToolsLayerData['observeSelection'] = undefined;
  let observedSelectedKey = '';

  // Root shell (`data-testid="stage-shell"`)
  const shell = el(
    'div',
    {
      position: 'relative',
      width: '100%',
      height: '100%',
      overflow: 'hidden',
      touchAction: 'none',
      userSelect: 'none',
    },
    { class: 'dw-stage-shell', 'data-testid': 'stage-shell' },
  );

  // World-transformed stage layer (hosts engine render surface + board cards)
  const worldLayer = el('div', {
    position: 'absolute',
    inset: '0',
    transformOrigin: '0 0',
    willChange: 'transform',
  });
  const renderHostEl = el(
    'div',
    { position: 'absolute', inset: '0', width: '100%', height: '100%', boxSizing: 'border-box' },
    { class: 'dw-stage-render-layer dw-html-stage-surface', 'data-testid': 'studio-surface-mount' },
  );
  const boardLayerEl = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none' }, { class: 'dw-canvas-board-layer' });
  worldLayer.append(renderHostEl, boardLayerEl);

  // Pixel grid overlay (visible at >= 8x zoom)
  const pixelGridEl = el(
    'div',
    { position: 'absolute', inset: '0', pointerEvents: 'none', display: 'none', zIndex: '4' },
    { 'data-testid': 'stage-pixel-grid' },
  );

  // Tools overlay layer (`data-testid="tools-layer"`)
  const toolsLayer = el(
    'div',
    { position: 'absolute', inset: '0', zIndex: '10', overflow: 'hidden' },
    { class: 'dw-tools-layer', 'data-testid': 'tools-layer' },
  );
  const overlaysHost = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none' });
  const svgOverlay = document.createElementNS(SVG_NS, 'svg');
  Object.assign(svgOverlay.style, {
    position: 'absolute',
    inset: '0',
    width: '100%',
    height: '100%',
    pointerEvents: 'none',
    overflow: 'visible',
  });
  const frameHeadersHost = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none' });
  const interactiveHost = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none' });
  const inlineTextHost = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none', zIndex: '28' });

  // Persistent selection box + badge + 4 corner resize handles (never detached during hover/click
  // so Chromium always fires native `dblclick` reliably on both selected and unselected nodes!).
  const persistentSelBox = el(
    'div',
    {
      position: 'absolute',
      display: 'none',
      border: '1.5px solid #85aed1',
      borderRadius: '2px',
      pointerEvents: 'none',
      boxSizing: 'border-box',
    },
    { 'data-testid': 'stage-selected-box' },
  );
  const persistentSelBadge = el('div', {
    position: 'absolute',
    left: '0',
    top: '-20px',
    padding: '1px 6px',
    borderRadius: '4px',
    background: '#85aed1',
    color: '#0f1216',
    fontSize: '10px',
    fontWeight: '600',
    whiteSpace: 'nowrap',
    pointerEvents: 'none',
  });
  persistentSelBox.appendChild(persistentSelBadge);

  persistentSelBox.addEventListener('pointerdown', (ev) => {
    const t = data.tools;
    const sel = t.selected;
    if (!sel || !t.onMoveSelected || ev.button !== 0 || ev.shiftKey) return;
    ev.stopPropagation();
    const startX = ev.clientX;
    const startY = ev.clientY;
    const startBox = { ...sel.box };
    gestureSeq += 1;
    const coalesceKey = `move:${sel.id}:${gestureSeq}`;
    let dragCaptured = false;
    const onMove = (me: PointerEvent) => {
      const dx = me.clientX - startX;
      const dy = me.clientY - startY;
      if (!dragCaptured) {
        if (Math.hypot(dx, dy) <= 3) return;
        dragCaptured = true;
        suppressNextClick = true;
        try { persistentSelBox.setPointerCapture(me.pointerId); } catch {}
      }
      const curT = data.tools;
      const curTr = curT.transform;
      if (curT.snapTargets && curT.snapTargets.length > 0) {
        const snap = computeBoxSnapDelta({
          box: startBox,
          dxWorld: dx / Math.max(0.05, curTr.z),
          dyWorld: dy / Math.max(0.05, curTr.z),
          zoom: curTr.z,
          snapTargets: curT.snapTargets,
        });
        activeSnapX = snap.guideX;
        activeSnapY = snap.guideY;
        curT.onMoveSelected?.(snap.dxWorld * curTr.z, snap.dyWorld * curTr.z, 'move', coalesceKey);
        renderSnapGuides();
      } else {
        curT.onMoveSelected?.(dx, dy, 'move', coalesceKey);
      }
    };
    const onUp = (ue: PointerEvent) => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      if (!dragCaptured) return;
      try {
        if (persistentSelBox.hasPointerCapture(ue.pointerId)) {
          persistentSelBox.releasePointerCapture(ue.pointerId);
        }
      } catch {}
      activeSnapX = null;
      activeSnapY = null;
      renderSnapGuides();
      data.tools.onMoveSelected?.(ue.clientX - startX, ue.clientY - startY, 'end', coalesceKey);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  });

  const cornerSpecs: Array<{ id: string; left: string; top: string; cursor: string; sx: number; sy: number }> = [
    { id: 'nw', left: '-4px', top: '-4px', cursor: 'nwse-resize', sx: -1, sy: -1 },
    { id: 'ne', left: 'calc(100% - 4px)', top: '-4px', cursor: 'nesw-resize', sx: 1, sy: -1 },
    { id: 'sw', left: '-4px', top: 'calc(100% - 4px)', cursor: 'nesw-resize', sx: -1, sy: 1 },
    { id: 'se', left: 'calc(100% - 4px)', top: 'calc(100% - 4px)', cursor: 'nwse-resize', sx: 1, sy: 1 },
  ];
  const persistentCornerHandles: HTMLDivElement[] = cornerSpecs.map((c) => {
    const h = el('div', {
      position: 'absolute',
      left: c.left,
      top: c.top,
      width: '8px',
      height: '8px',
      borderRadius: '2px',
      background: '#fff',
      border: '1.5px solid #85aed1',
      cursor: c.cursor,
      pointerEvents: 'auto',
      display: 'none',
    });
    h.addEventListener('pointerdown', (ev) => {
      const t = data.tools;
      const sel = t.selected;
      if (!sel || !t.onResizeSelectedBox || ev.button !== 0) return;
      ev.stopPropagation();
      const startX = ev.clientX;
      const startY = ev.clientY;
      const orig = { ...sel.box };
      const coalesceKey = `resize:${sel.id}:${c.id}`;
      try { h.setPointerCapture(ev.pointerId); } catch {}
      const calcBox = (cx: number, cy: number): Box => {
        const z = Math.max(0.05, data.tools.transform.z);
        const dw = (cx - startX) / z;
        const dh = (cy - startY) / z;
        const x = c.sx < 0 ? orig.x + dw : orig.x;
        const y = c.sy < 0 ? orig.y + dh : orig.y;
        const width = Math.max(8, c.sx < 0 ? orig.width - dw : orig.width + dw);
        const height = Math.max(8, c.sy < 0 ? orig.height - dh : orig.height + dh);
        return { x, y, width, height };
      };
      const onMove = (me: PointerEvent) => {
        if (Math.hypot(me.clientX - startX, me.clientY - startY) > 2) suppressNextClick = true;
        data.tools.onResizeSelectedBox?.(calcBox(me.clientX, me.clientY), 'move', coalesceKey);
      };
      const onUp = (ue: PointerEvent) => {
        h.removeEventListener('pointermove', onMove);
        h.removeEventListener('pointerup', onUp);
        data.tools.onResizeSelectedBox?.(calcBox(ue.clientX, ue.clientY), 'end', coalesceKey);
      };
      h.addEventListener('pointermove', onMove);
      h.addEventListener('pointerup', onUp);
    });
    persistentSelBox.appendChild(h);
    return h;
  });
  interactiveHost.appendChild(persistentSelBox);

  const pinWidget = createPinOverlayWidget({
    data: data.tools,
    mountPinThread: data.mountPinThread,
  });

  toolsLayer.append(overlaysHost, svgOverlay, frameHeadersHost, interactiveHost, inlineTextHost, pinWidget.root);
  shell.append(worldLayer, pixelGridEl, toolsLayer);

  // ─── Wheel / Trackpad Pinch Pipeline (rAF-coalesced) ───────────────────────
  let pendingPan: StageWheelPayload | null = null;
  let pendingZoom: StageWheelPayload | null = null;
  let flushRaf: number | null = null;
  let gestureActive = false;
  let lastGestureScale = 1;
  let lastPointerClient: Point = { x: 0, y: 0 };

  const flushCamera = () => {
    flushRaf = null;
    const fn = data.onWheel;
    const p = pendingPan;
    const z = pendingZoom;
    pendingPan = null;
    pendingZoom = null;
    if (!fn) return;
    if (p) fn(p);
    if (z) fn(z);
  };

  const enqueueWheel = (payload: StageWheelPayload) => {
    const isZoom =
      (typeof payload.zoomFactor === 'number' && Number.isFinite(payload.zoomFactor)) ||
      payload.metaKey ||
      payload.ctrlKey;
    if (isZoom) {
      if (!pendingZoom) {
        pendingZoom = { ...payload, delta: { ...payload.delta }, mousePosition: { ...payload.mousePosition } };
      } else if (typeof payload.zoomFactor === 'number' && typeof pendingZoom.zoomFactor === 'number') {
        pendingZoom.zoomFactor *= payload.zoomFactor;
        pendingZoom.mousePosition = payload.mousePosition;
      } else {
        pendingZoom.delta.x += payload.delta.x;
        pendingZoom.delta.y += payload.delta.y;
        pendingZoom.mousePosition = payload.mousePosition;
      }
    } else if (!pendingPan) {
      pendingPan = { ...payload, delta: { ...payload.delta }, mousePosition: { ...payload.mousePosition } };
    } else {
      pendingPan.delta.x += payload.delta.x;
      pendingPan.delta.y += payload.delta.y;
      pendingPan.mousePosition = payload.mousePosition;
    }
    if (flushRaf === null) flushRaf = requestAnimationFrame(flushCamera);
  };

  const onWheel = (ev: WheelEvent) => {
    if (data.previewMode) return;
    ev.preventDefault();
    const rect = shell.getBoundingClientRect();
    const { pixelX, pixelY } = normalizeWheel(ev);
    const isPinch = ev.ctrlKey || ev.metaKey;
    enqueueWheel({
      delta: { x: pixelX, y: pixelY },
      mousePosition: { x: ev.clientX - rect.left, y: ev.clientY - rect.top },
      metaKey: ev.metaKey,
      ctrlKey: ev.ctrlKey,
      ...(isPinch ? { zoomFactor: wheelDeltaToZoomFactor(pixelY) } : {}),
    });
  };
  shell.addEventListener('wheel', onWheel, { passive: false });

  type WebKitGestureEvent = Event & { scale?: number; clientX?: number; clientY?: number };
  const onGestureStart = (ev: WebKitGestureEvent) => {
    if (data.previewMode) return;
    ev.preventDefault();
    gestureActive = true;
    lastGestureScale = ev.scale ?? 1;
  };
  const onGestureChange = (ev: WebKitGestureEvent) => {
    if (!gestureActive || data.previewMode) return;
    ev.preventDefault();
    const nextScale = ev.scale ?? 1;
    const ratio = lastGestureScale > 0 ? nextScale / lastGestureScale : 1;
    lastGestureScale = nextScale;
    const rect = shell.getBoundingClientRect();
    const cx = typeof ev.clientX === 'number' ? ev.clientX : lastPointerClient.x;
    const cy = typeof ev.clientY === 'number' ? ev.clientY : lastPointerClient.y;
    enqueueWheel({
      delta: { x: 0, y: 0 },
      mousePosition: { x: cx - rect.left, y: cy - rect.top },
      metaKey: false,
      ctrlKey: true,
      zoomFactor: ratio,
    });
  };
  const onGestureEnd = () => {
    gestureActive = false;
    lastGestureScale = 1;
  };
  shell.addEventListener('gesturestart', onGestureStart as EventListener, { passive: false });
  shell.addEventListener('gesturechange', onGestureChange as EventListener, { passive: false });
  shell.addEventListener('gestureend', onGestureEnd);

  // ─── Marquee Controller ────────────────────────────────────────────────────
  const marqueeCtrl = createMarqueeController({
    isAllowed: () =>
      !data.previewMode &&
      !data.tools.placingComment &&
      (!data.tools.doodleMode || data.tools.doodleMode === 'off') &&
      (!data.tools.activeCanvasToolId || data.tools.activeCanvasToolId === 'select'),
    getTransform: () => data.tools.transform,
    getStageElement: () => toolsLayer,
    getInteraction: () => data.tools.interaction ?? null,
    getScopeRef: () => data.tools.marqueeScopeRef ?? null,
    onLiveMarqueeChange: (next) => {
      liveMarquee = next;
      renderToolsOverlays();
    },
    onSelect: (payload) => data.tools.onMarqueeSelect?.(payload),
    onToolEvent: (ev) => data.tools.onToolEvent?.(ev),
    onPanViewport: (dx, dy) => data.tools.onPanViewport?.(dx, dy),
  });

  // ─── Pointer / Gesture Handling on ToolsLayer ──────────────────────────────
  let activeDragMode: 'none' | 'doodle' | 'canvasTool' | 'pan' = 'none';
  let panLast: Point = { x: 0, y: 0 };
  let toolStartWorld: Point = { x: 0, y: 0 };
  let toolStartHitRefs: readonly NodeRef[] = [];
  let toolHitTested = false;

  const clientToScreen = (clientX: number, clientY: number): Point => {
    const rect = toolsLayer.getBoundingClientRect();
    return { x: clientX - rect.left, y: clientY - rect.top };
  };

  const clientToWorld = (clientX: number, clientY: number): Point => {
    return toSurfacePoint(clientToScreen(clientX, clientY), data.tools.transform);
  };

  const clearHoverOverlays = () => {
    hoverReqSeq += 1;
    hoverRefCurrent = null;
    if (hoverOverlays.length > 0 || measureOverlays.length > 0) {
      hoverOverlays = [];
      measureOverlays = [];
      renderToolsOverlays();
    }
  };

  const runMeasure = () => {
    const t = data.tools;
    if (!altHeld || !t.interaction?.measure || !t.selectedRef) {
      if (measureOverlays.length > 0) {
        measureOverlays = [];
        renderToolsOverlays();
      }
      return;
    }
    measureReqSeq += 1;
    const reqId = measureReqSeq;
    void t.interaction
      .measure({
        surfaceId: t.selectedRef.surfaceId,
        from: t.selectedRef,
        to: hoverRefCurrent,
      })
      .then((res) => {
        if (reqId !== measureReqSeq) return;
        measureOverlays = res;
        renderToolsOverlays();
      })
      .catch(() => {});
  };

  const runHoverHitTest = (screenPt: Point) => {
    const t = data.tools;
    const hoverAllowed =
      !t.toolMode || t.toolMode === 'idle' || t.toolMode === 'selecting';
    if (
      !t.interaction?.hitTest ||
      (!hoverAllowed && !t.placingComment) ||
      activeDragMode !== 'none' ||
      liveMarquee !== null
    ) {
      return;
    }
    const xf = t.previewCommentOnly ? { x: 0, y: 0, z: 1 } : t.transform;
    const surfacePt = toSurfacePoint(screenPt, xf);
    hoverReqSeq += 1;
    const reqId = hoverReqSeq;
    const isComment = Boolean(t.placingComment);
    void t.interaction
      .hitTest({
        requestId: reqId,
        surfaceId: 'main',
        point: surfacePt,
        intent: 'hover',
        deep: Boolean(t.deepHitTest ?? t.placingComment),
        currentSelection: isComment ? null : (t.selectedRef ?? null),
      })
      .then((res) => {
        if (reqId !== hoverReqSeq) return;
        hoverRefCurrent = res.target?.ref ?? null;
        if (!res.target) {
          if (hoverOverlays.length > 0) {
            hoverOverlays = [];
            renderToolsOverlays();
          }
          if (altHeld) runMeasure();
          return;
        }
        if (!isComment && t.selectedRef && res.target.ref.runtimeId === t.selectedRef.runtimeId) {
          if (hoverOverlays.length > 0) {
            hoverOverlays = [];
            renderToolsOverlays();
          }
          if (altHeld) runMeasure();
          return;
        }
        if (isComment) {
          const rawChipLabel = res.target.label ?? res.target.ref.runtimeId;
          const chipLabel =
            t.resolveOverlayLabel?.(
              res.target.ref.virtId ?? res.target.ref.runtimeId,
              rawChipLabel,
            ) ?? rawChipLabel;
          hoverOverlays = res.target.overlays.map((ov, idx) => ({
            ...ov,
            tone: 'slot' as const,
            label: idx === 0 ? `◇ ${chipLabel}` : undefined,
          }));
        } else {
          hoverOverlays = res.target.overlays.map((ov) => ({
            ...ov,
            tone: ov.tone === 'selection' ? 'hover' : ov.tone,
            label: undefined,
          }));
        }
        renderToolsOverlays();
        if (altHeld) runMeasure();
      })
      .catch(() => {});
  };

  const onWindowKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Alt' && !altHeld) {
      altHeld = true;
      runMeasure();
    }
  };
  const onWindowKeyUp = (e: KeyboardEvent) => {
    if (e.key === 'Alt' && altHeld) {
      altHeld = false;
      if (measureOverlays.length > 0) {
        measureOverlays = [];
        renderToolsOverlays();
      }
    }
  };
  const onWindowBlur = () => {
    if (altHeld) {
      altHeld = false;
      if (measureOverlays.length > 0) {
        measureOverlays = [];
        renderToolsOverlays();
      }
    }
  };
  if (typeof window !== 'undefined') {
    window.addEventListener('keydown', onWindowKeyDown);
    window.addEventListener('keyup', onWindowKeyUp);
    window.addEventListener('blur', onWindowBlur);
  }

  toolsLayer.addEventListener('pointerdown', (ev) => {
    lastPointerClient = { x: ev.clientX, y: ev.clientY };
    pointerDownPt = { x: ev.clientX, y: ev.clientY };
    const t = data.tools;
    if (t.previewCommentOnly && !t.placingComment) return;

    // Middle-button pan
    if (ev.button === 1) {
      ev.preventDefault();
      activeDragMode = 'pan';
      panLast = { x: ev.clientX, y: ev.clientY };
      try { toolsLayer.setPointerCapture(ev.pointerId); } catch {}
      return;
    }

    if (ev.button !== 0) return;

    // Doodle mode
    if (t.doodleMode && t.doodleMode !== 'off') {
      ev.preventDefault();
      const pt = clientToWorld(ev.clientX, ev.clientY);
      activeDragMode = 'doodle';
      activeDoodlePoints = [[pt.x, pt.y]];
      activeDoodleTimes = [ev.timeStamp];
      gestureSeq += 1;
      try { toolsLayer.setPointerCapture(ev.pointerId); } catch {}
      t.onDoodleLiveStroke?.({
        strokeId: `live-${gestureSeq}`,
        kind: t.doodleMode,
        color: t.doodleColor || '#85aed1',
        width: 3,
        points: activeDoodlePoints,
      });
      renderSvgOverlays();
      return;
    }

    // Active non-select canvas tool
    if (t.activeCanvasToolId && t.activeCanvasToolId !== 'select' && !t.placingComment) {
      ev.preventDefault();
      const pt = clientToWorld(ev.clientX, ev.clientY);
      activeDragMode = 'canvasTool';
      toolStartWorld = pt;
      liveToolStroke = { start: pt, end: pt };
      toolHitTested = Boolean(t.interaction?.hitTest);
      toolStartHitRefs = [];
      if (t.interaction?.hitTest) {
        gestureSeq += 1;
        const rid = gestureSeq;
        void t.interaction
          .hitTest({
            requestId: rid,
            surfaceId: 'main',
            point: pt,
            intent: 'select',
            deep: Boolean(t.deepHitTest),
            currentSelection: t.selectedRef ?? null,
          })
          .then((res) => {
            if (rid !== gestureSeq) return;
            const refs: NodeRef[] = [];
            if (res.target) refs.push(res.target.ref);
            for (const cand of res.path ?? []) {
              if (!refs.some((r) => r.runtimeId === cand.ref.runtimeId && r.sourceId === cand.ref.sourceId)) {
                refs.push(cand.ref);
              }
            }
            toolStartHitRefs = refs;
          })
          .catch(() => {});
      }
      try { toolsLayer.setPointerCapture(ev.pointerId); } catch {}
      renderSvgOverlays();
      return;
    }

    // Select mode: arm marquee if on empty space or shift-dragging
    if (!t.placingComment && t.onMarqueeSelect) {
      marqueeCtrl.handlePointerDown(ev, toolsLayer);
    }
  });

  toolsLayer.addEventListener('pointermove', (ev) => {
    lastPointerClient = { x: ev.clientX, y: ev.clientY };
    const t = data.tools;
    if (activeDragMode === 'pan') {
      const dx = ev.clientX - panLast.x;
      const dy = ev.clientY - panLast.y;
      panLast = { x: ev.clientX, y: ev.clientY };
      t.onPanViewport?.(dx, dy);
      return;
    }
    if (activeDragMode === 'doodle' && activeDoodlePoints && t.doodleMode && t.doodleMode !== 'off') {
      const pt = clientToWorld(ev.clientX, ev.clientY);
      activeDoodlePoints.push([pt.x, pt.y]);
      activeDoodleTimes.push(ev.timeStamp);
      t.onDoodleLiveStroke?.({
        strokeId: `live-${gestureSeq}`,
        kind: t.doodleMode,
        color: t.doodleColor || '#85aed1',
        width: 3,
        points: activeDoodlePoints,
      });
      renderSvgOverlays();
      return;
    }
    if (activeDragMode === 'canvasTool' && liveToolStroke) {
      liveToolStroke = { start: toolStartWorld, end: clientToWorld(ev.clientX, ev.clientY) };
      renderSvgOverlays();
      return;
    }
    if (marqueeCtrl.handlePointerMove(ev, toolsLayer)) return;
    if (t.interaction?.hitTest) {
      pendingHoverScreenPt = clientToScreen(ev.clientX, ev.clientY);
      if (hoverRaf === null) {
        hoverRaf = requestAnimationFrame(() => {
          hoverRaf = null;
          const latest = pendingHoverScreenPt;
          if (latest) runHoverHitTest(latest);
        });
      }
      return;
    }
    if (t.placingComment && t.onCommentHover) {
      const pt = clientToWorld(ev.clientX, ev.clientY);
      t.onCommentHover({
        x: t.stageSize.width > 0 ? pt.x / t.stageSize.width : 0,
        y: t.stageSize.height > 0 ? pt.y / t.stageSize.height : 0,
      });
    }
  });

  toolsLayer.addEventListener('pointerleave', () => {
    clearHoverOverlays();
    if (data.tools.placingComment) {
      data.tools.onCommentHover?.(null);
    }
  });

  toolsLayer.addEventListener('pointerup', (ev) => {
    const t = data.tools;
    if (activeDragMode === 'pan') {
      activeDragMode = 'none';
      try { if (toolsLayer.hasPointerCapture(ev.pointerId)) toolsLayer.releasePointerCapture(ev.pointerId); } catch {}
      return;
    }
    if (activeDragMode === 'doodle') {
      activeDragMode = 'none';
      try { if (toolsLayer.hasPointerCapture(ev.pointerId)) toolsLayer.releasePointerCapture(ev.pointerId); } catch {}
      const pts = activeDoodlePoints;
      const times = activeDoodleTimes;
      activeDoodlePoints = null;
      activeDoodleTimes = [];
      t.onDoodleLiveStroke?.(null);
      if (pts && pts.length >= 2 && t.doodleMode && t.doodleMode !== 'off') {
        const t0 = times[0] ?? 0;
        t.onDoodleStrokeCommit?.({
          kind: t.doodleMode,
          color: t.doodleColor || '#85aed1',
          width: 3,
          points: pts,
          pointTimesMs: times.map((ms) => Math.max(0, Math.round(ms - t0))),
          durationMs: Math.max(0, Math.round((times[times.length - 1] ?? t0) - t0)),
        });
      }
      renderSvgOverlays();
      return;
    }
    if (activeDragMode === 'canvasTool') {
      activeDragMode = 'none';
      try { if (toolsLayer.hasPointerCapture(ev.pointerId)) toolsLayer.releasePointerCapture(ev.pointerId); } catch {}
      const endWorld = clientToWorld(ev.clientX, ev.clientY);
      liveToolStroke = null;
      const scopeBox = t.activeScopeBox ?? { x: 0, y: 0, width: Math.max(1, t.stageSize.width), height: Math.max(1, t.stageSize.height) };
      if (t.activeCanvasToolId) {
        const startNorm: readonly [number, number] = [
          (toolStartWorld.x - scopeBox.x) / Math.max(1, scopeBox.width),
          (toolStartWorld.y - scopeBox.y) / Math.max(1, scopeBox.height),
        ];
        const endNorm: readonly [number, number] = [
          (endWorld.x - scopeBox.x) / Math.max(1, scopeBox.width),
          (endWorld.y - scopeBox.y) / Math.max(1, scopeBox.height),
        ];
        t.onCanvasToolGesture?.(
          {
            toolId: t.activeCanvasToolId,
            points: [startNorm, endNorm],
            start: startNorm,
            end: endNorm,
            shiftKey: ev.shiftKey,
            altKey: ev.altKey,
          },
          {
            worldStart: toolStartWorld,
            worldEnd: endWorld,
            hitTested: toolHitTested,
            hitRefs: toolStartHitRefs,
          },
        );
      }
      renderSvgOverlays();
      return;
    }
    if (marqueeCtrl.handlePointerUp(ev, toolsLayer)) {
      suppressNextClick = true;
      return;
    }
  });

  toolsLayer.addEventListener('click', (ev) => {
    const downPt = pointerDownPt;
    pointerDownPt = null;
    if (suppressNextClick) {
      suppressNextClick = false;
      return;
    }
    if (downPt && Math.hypot(ev.clientX - downPt.x, ev.clientY - downPt.y) > 5) {
      return;
    }
    const t = data.tools;
    if (t.previewCommentOnly && !t.placingComment) return;
    if (t.doodleMode && t.doodleMode !== 'off') return;
    if (t.activeCanvasToolId && t.activeCanvasToolId !== 'select' && !t.placingComment) return;

    const screenPt = clientToScreen(ev.clientX, ev.clientY);
    const xf = t.previewCommentOnly ? { x: 0, y: 0, z: 1 } : t.transform;
    const surfacePt = toSurfacePoint(screenPt, xf);

    if (t.placingComment) {
      clearHoverOverlays();
      t.onCommentHover?.(null);
      if (t.interaction?.hitTest) {
        clickReqSeq += 1;
        const rid = clickReqSeq;
        void t.interaction
          .hitTest({
            requestId: rid,
            surfaceId: 'main',
            point: surfacePt,
            intent: 'hover',
            deep: true,
            currentSelection: null,
          })
          .then((res) => {
            if (rid !== clickReqSeq) return;
            const cand = res.target;
            const rectOv = cand?.overlays?.find((o) => o.shape.kind === 'rect');
            const box = rectOv && rectOv.shape.kind === 'rect' ? rectOv.shape.box : null;
            const clickPt = t.previewCommentOnly ? surfacePt : screenPt;
            t.onCanvasClick(
              clickPt,
              ev.altKey,
              cand
                ? {
                    ref: cand.ref,
                    label:
                      t.resolveOverlayLabel?.(
                        cand.ref.virtId ?? cand.ref.runtimeId ?? cand.ref.sourceId ?? '',
                        cand.label ?? null,
                      ) ??
                      cand.label ??
                      null,
                    box,
                  }
                : null,
            );
          })
          .catch(() => t.onCanvasClick(t.previewCommentOnly ? surfacePt : screenPt, ev.altKey, null));
        return;
      }
      t.onCanvasClick(screenPt, ev.altKey);
      return;
    }

    if (!t.interaction?.hitTest || !t.onSelectRef) {
      t.onCanvasClick(screenPt, ev.altKey, undefined, ev.shiftKey);
      return;
    }

    if (t.draftPin) {
      t.onCanvasClick(screenPt, ev.altKey);
      return;
    }

    clickReqSeq += 1;
    const rid = clickReqSeq;
    const deep = Boolean(t.deepHitTest || ev.metaKey || ev.ctrlKey);
    const intent = deep ? 'deep-select' : 'select';
    const additive = ev.shiftKey;
    void t.interaction
      .hitTest({
        requestId: rid,
        surfaceId: 'main',
        point: surfacePt,
        intent,
        deep,
        currentSelection: t.selectedRef ?? null,
      })
      .then((res) => {
        if (rid !== clickReqSeq) return;
        clearHoverOverlays();
        const cand = res.target;
        const label = cand
          ? (t.resolveOverlayLabel?.(
              cand.ref.virtId ?? cand.ref.runtimeId ?? cand.ref.sourceId ?? '',
              cand.label,
            ) ?? cand.label)
          : undefined;
        t.onSelectRef?.(cand?.ref ?? null, label, { additive });
      })
      .catch(() => {
        if (rid !== clickReqSeq) return;
        t.onSelectRef?.(null, undefined, { additive });
      });
  });

  toolsLayer.addEventListener('dblclick', (ev) => {
    const t = data.tools;
    if (t.previewCommentOnly || t.placingComment) return;
    if (t.doodleMode && t.doodleMode !== 'off') return;
    if (t.activeCanvasToolId && t.activeCanvasToolId !== 'select') return;
    if (!t.interaction?.hitTest) {
      if (t.selectedRef && t.onDoubleClickRef) {
        ev.stopPropagation();
        clearHoverOverlays();
        t.onDoubleClickRef(t.selectedRef);
      }
      return;
    }
    if (!t.onSelectRef && !t.onDoubleClickRef) return;
    const pt = clientToWorld(ev.clientX, ev.clientY);
    dblClickReqSeq += 1;
    const rid = dblClickReqSeq;
    void t.interaction
      .hitTest({
        requestId: rid,
        surfaceId: 'main',
        point: pt,
        intent: 'drill-in',
        currentSelection: t.selectedRef ?? null,
      })
      .then((res) => {
        if (rid !== dblClickReqSeq) return;
        clearHoverOverlays();
        const cand = res.target;
        if (!cand || res.handled) return;
        const label =
          t.resolveOverlayLabel?.(
            cand.ref.virtId ?? cand.ref.runtimeId ?? cand.ref.sourceId ?? '',
            cand.label,
          ) ?? cand.label;
        const rectOv = cand.overlays?.find((o) => o.shape.kind === 'rect');
        const hitBox = rectOv && rectOv.shape.kind === 'rect' ? rectOv.shape.box : null;
        t.onSelectRef?.(cand.ref, label);
        t.onDoubleClickRef?.(cand.ref, label, hitBox);
      })
      .catch(() => {});
  });

  toolsLayer.addEventListener('contextmenu', (ev) => {
    const t = data.tools;
    if (!t.onContextMenuRef) return;
    ev.preventDefault();
    const pt = clientToWorld(ev.clientX, ev.clientY);
    const clientPt = { x: ev.clientX, y: ev.clientY };
    if (t.interaction?.hitTest) {
      gestureSeq += 1;
      void t.interaction
        .hitTest({
          requestId: gestureSeq,
          surfaceId: 'main',
          point: pt,
          intent: 'select',
          deep: Boolean(t.deepHitTest),
          currentSelection: t.selectedRef ?? null,
        })
        .then((res) => t.onContextMenuRef?.(res.target?.ref ?? null, clientPt))
        .catch(() => t.onContextMenuRef?.(null, clientPt));
    } else {
      t.onContextMenuRef(null, clientPt);
    }
  });

  // ─── Native HTML5 Drag-and-Drop (Component Library & QuickFind → Canvas) ───
  const parseDragSource = (ev: DragEvent): DropSource | null => {
    const raw = ev.dataTransfer?.getData(DOTWORK_COMPONENT_DRAG_MIME);
    if (raw) {
      try {
        return JSON.parse(raw) as DropSource;
      } catch {}
    }
    return data.tools.activeDragSource ?? null;
  };

  let dropSeq = 0;
  toolsLayer.addEventListener('dragover', (ev) => {
    const src = parseDragSource(ev);
    const hasDotworkMime = Boolean(ev.dataTransfer?.types?.includes(DOTWORK_COMPONENT_DRAG_MIME));
    if (!src && !hasDotworkMime) return;
    ev.preventDefault();
    if (ev.dataTransfer) ev.dataTransfer.dropEffect = 'copy';
    if (!src) return;
    const pt = clientToWorld(ev.clientX, ev.clientY);
    data.tools.onDragActiveChange?.(true);
    if (data.tools.interaction?.resolveDropTargets) {
      dropSeq += 1;
      const rid = dropSeq;
      void data.tools.interaction
        .resolveDropTargets({
          requestId: rid,
          surfaceId: 'main',
          point: pt,
          source: src,
          documentRevision: data.tools.documentRevision ?? 0,
        })
        .then((targets) => {
          if (rid !== dropSeq) return;
          activeDropTarget = targets.find((x) => x.acceptance.status === 'accepted') ?? targets[0] ?? null;
          incompatibleDrop = !activeDropTarget || activeDropTarget.acceptance.status === 'rejected';
          renderToolsOverlays();
        })
        .catch(() => {});
    }
  });

  toolsLayer.addEventListener('dragleave', () => {
    if (!activeDropTarget && !incompatibleDrop) return;
    activeDropTarget = null;
    incompatibleDrop = false;
    data.tools.onDragActiveChange?.(false);
    renderToolsOverlays();
  });

  toolsLayer.addEventListener('drop', (ev) => {
    const src = parseDragSource(ev);
    if (!src) return;
    ev.preventDefault();
    const pt = clientToWorld(ev.clientX, ev.clientY);
    const cached = activeDropTarget;
    activeDropTarget = null;
    incompatibleDrop = false;
    data.tools.onDragActiveChange?.(false);
    renderToolsOverlays();
    if (data.tools.interaction?.resolveDropTargets) {
      dropSeq += 1;
      void data.tools.interaction
        .resolveDropTargets({
          requestId: dropSeq,
          surfaceId: 'main',
          point: pt,
          source: src,
          documentRevision: data.tools.documentRevision ?? 0,
        })
        .then((targets) => {
          const hit = targets.find((x) => x.acceptance.status === 'accepted') ?? cached;
          if (hit && hit.acceptance.status === 'accepted') data.tools.onDropTargetCommit?.(hit, src);
        })
        .catch(() => {
          if (cached && cached.acceptance.status === 'accepted') data.tools.onDropTargetCommit?.(cached, src);
        });
    } else if (cached && cached.acceptance.status === 'accepted') {
      data.tools.onDropTargetCommit?.(cached, src);
    }
  });

  // ─── Canvas Board Layer Surface Mounting ───────────────────────────────────
  const boardCards = new Map<string, { card: HTMLDivElement; surface: HTMLDivElement }>();
  let prevBoardRef: CanvasBoardLayerData | null | undefined = undefined;

  const renderBoard = () => {
    const board = data.board;
    if (board === prevBoardRef) return;
    prevBoardRef = board;
    if (!board || board.canvases.length === 0) {
      for (const [id, entry] of boardCards) {
        board?.onSurfaceElement(id, null);
        entry.card.remove();
      }
      boardCards.clear();
      return;
    }

    const aliveIds = new Set(board.canvases.map((c) => c.id));
    for (const [id, entry] of boardCards) {
      if (!aliveIds.has(id)) {
        board.onSurfaceElement(id, null);
        entry.card.remove();
        boardCards.delete(id);
      }
    }

    for (const c of board.canvases) {
      let entry = boardCards.get(c.id);
      if (!entry) {
        const card = el('div', {
          position: 'absolute',
          pointerEvents: 'auto',
          borderRadius: '8px',
          overflow: 'hidden',
          border: '1px solid var(--dw-border)',
          background: 'var(--dw-bgPanel)',
        });
        const surface = el('div', { position: 'relative', width: '100%', height: '100%' });
        card.appendChild(surface);
        boardLayerEl.appendChild(card);
        board.onSurfaceElement(c.id, surface);
        entry = { card, surface };
        boardCards.set(c.id, entry);
      }
      entry.card.style.left = `${c.x}px`;
      entry.card.style.top = `${c.y}px`;
      entry.card.style.width = `${c.width}px`;
      entry.card.style.height = `${c.height}px`;
      entry.card.style.borderColor =
        c.id === board.activeCanvasId ? 'var(--dw-accent)' : 'var(--dw-border)';
    }
  };

  // ─── World-to-Screen Projection Helper ─────────────────────────────────────
  const boxToScreen = (b: Box) => {
    const tr = data.tools.transform;
    return {
      left: tr.x + b.x * tr.z,
      top: tr.y + b.y * tr.z,
      width: b.width * tr.z,
      height: b.height * tr.z,
    };
  };

  let svgHasContent = false;
  const renderSvgOverlays = () => {
    const t = data.tools;
    const hasStrokes =
      (t.doodleStrokes && t.doodleStrokes.length > 0) ||
      (t.liveDoodleStrokes && t.liveDoodleStrokes.length > 0) ||
      (activeDoodlePoints !== null && activeDoodlePoints.length >= 2) ||
      liveToolStroke !== null;
    if (!hasStrokes) {
      if (svgHasContent) {
        svgOverlay.replaceChildren();
        svgHasContent = false;
      }
      return;
    }
    svgHasContent = true;
    const tr = t.transform;
    const frag = document.createDocumentFragment();

    const appendStroke = (pts: ReadonlyArray<[number, number]>, color: string, width: number, dimmed: boolean, testId?: string) => {
      if (pts.length < 2) return;
      const d = pts
        .map(([wx, wy], i) => `${i === 0 ? 'M' : 'L'}${(tr.x + wx * tr.z).toFixed(1)},${(tr.y + wy * tr.z).toFixed(1)}`)
        .join(' ');
      const path = document.createElementNS(SVG_NS, 'path');
      path.setAttribute('d', d);
      path.setAttribute('fill', 'none');
      path.setAttribute('stroke', color);
      path.setAttribute('stroke-width', String(width));
      path.setAttribute('stroke-linecap', 'round');
      path.setAttribute('stroke-linejoin', 'round');
      if (dimmed) path.setAttribute('opacity', '0.32');
      if (testId) path.setAttribute('data-testid', testId);
      frag.appendChild(path);
    };

    for (const s of t.doodleStrokes ?? []) {
      appendStroke(s.points, s.color, s.width, Boolean(t.doodlesDimmed));
    }
    for (const s of t.liveDoodleStrokes ?? []) {
      appendStroke(s.points, s.color, s.width, false);
    }
    if (activeDoodlePoints && activeDoodlePoints.length >= 2) {
      appendStroke(activeDoodlePoints, t.doodleColor || '#85aed1', 3, false);
    }

    if (liveToolStroke) {
      const x1 = tr.x + liveToolStroke.start.x * tr.z;
      const y1 = tr.y + liveToolStroke.start.y * tr.z;
      const x2 = tr.x + liveToolStroke.end.x * tr.z;
      const y2 = tr.y + liveToolStroke.end.y * tr.z;
      const rect = document.createElementNS(SVG_NS, 'rect');
      rect.setAttribute('x', String(Math.min(x1, x2)));
      rect.setAttribute('y', String(Math.min(y1, y2)));
      rect.setAttribute('width', String(Math.max(1, Math.abs(x2 - x1))));
      rect.setAttribute('height', String(Math.max(1, Math.abs(y2 - y1))));
      rect.setAttribute('fill', 'rgba(133, 174, 209, 0.14)');
      rect.setAttribute('stroke', '#85aed1');
      rect.setAttribute('stroke-width', '1.5');
      rect.setAttribute('data-testid', 'live-tool-stroke');
      frag.appendChild(rect);
    }

    svgOverlay.replaceChildren(frag);
  };

  const renderToolsOverlays = () => {
    const t = data.tools;
    const tr = t.transform;
    const frag = document.createDocumentFragment();

    const renderOverlayPrimitive = (ov: OverlayPrimitive, resolvedLabel?: string) => {
      const colors = overlayToneColors(ov.tone);
      const labelText = resolvedLabel ?? ov.label;
      if (ov.shape.kind === 'rect') {
        const r = boxToScreen(ov.shape.box);
        const boxEl = el(
          'div',
          {
            position: 'absolute',
            left: `${r.left}px`,
            top: `${r.top}px`,
            width: `${r.width}px`,
            height: `${r.height}px`,
            border: `${ov.tone === 'selection' || ov.tone === 'component' ? '1.5px' : '1px'} ${ov.dashed ? 'dashed' : 'solid'} ${colors.stroke}`,
            background: colors.fill,
            borderRadius: '2px',
            pointerEvents: 'none',
            boxSizing: 'border-box',
          },
          { 'data-testid': `stage-overlay-${ov.tone}` },
        );
        if (labelText) {
          // Avoid overlapping an artboard's top-left title label when the selected rect
          // aligns with the top edge of a frame header.
          let collidesWithFrameHeader = false;
          for (const fh of t.frameHeaders ?? []) {
            const fr = boxToScreen(fh.box);
            if (Math.abs(r.top - fr.top) < 22 && r.left < fr.left + 180 && r.left + 140 > fr.left) {
              collidesWithFrameHeader = true;
              break;
            }
          }
          const badge = el('div', {
            position: 'absolute',
            left: collidesWithFrameHeader && r.height >= 28 ? '4px' : '0',
            top: collidesWithFrameHeader ? (r.height >= 28 ? '4px' : `${r.height + 4}px`) : '-20px',
            padding: '1px 6px',
            borderRadius: '4px',
            background: colors.badgeBg,
            color: colors.badgeInk,
            fontSize: '10px',
            fontWeight: '600',
            whiteSpace: 'nowrap',
            pointerEvents: 'none',
          });
          badge.textContent = labelText;
          boxEl.appendChild(badge);
        }
        frag.appendChild(boxEl);
      } else if (ov.shape.kind === 'polyline' && ov.shape.points.length >= 2) {
        const p0 = ov.shape.points[0]!;
        const p1 = ov.shape.points[ov.shape.points.length - 1]!;
        const x1 = tr.x + p0.x * tr.z;
        const y1 = tr.y + p0.y * tr.z;
        const x2 = tr.x + p1.x * tr.z;
        const y2 = tr.y + p1.y * tr.z;
        const dx = x2 - x1;
        const dy = y2 - y1;
        const len = Math.hypot(dx, dy);
        if (len >= 1) {
          const angle = Math.atan2(dy, dx) * (180 / Math.PI);
          const line = el('div', {
            position: 'absolute',
            left: `${x1}px`,
            top: `${y1}px`,
            width: `${len}px`,
            height: '1px',
            background: colors.stroke,
            transformOrigin: '0 0',
            transform: `rotate(${angle}deg)`,
            pointerEvents: 'none',
          });
          frag.appendChild(line);
          if (labelText) {
            const mx = (x1 + x2) / 2;
            const my = (y1 + y2) / 2;
            const pill = el('div', {
              position: 'absolute',
              left: `${mx}px`,
              top: `${my}px`,
              transform: 'translate(-50%, -50%)',
              padding: '1px 5px',
              borderRadius: '3px',
              background: colors.badgeBg,
              color: colors.badgeInk,
              fontSize: '10px',
              fontWeight: '600',
              whiteSpace: 'nowrap',
              pointerEvents: 'none',
            });
            pill.textContent = labelText;
            frag.appendChild(pill);
          }
        }
      }
    };

    // Observed live selection overlays (covers nested Paperclip nodes & live-tracked elements)
    if (!t.previewCommentOnly) {
      for (const ov of observedOverlays) {
        if (
          t.selected &&
          ov.shape.kind === 'rect' &&
          boxesNearlyEqual(ov.shape.box, t.selected.box)
        ) {
          continue;
        }
        const resolved =
          ov.label && t.resolveOverlayLabel
            ? t.resolveOverlayLabel(
                t.selectedRef?.virtId ?? t.selectedRef?.runtimeId ?? ov.id,
                ov.label,
              )
            : ov.label;
        renderOverlayPrimitive(ov, resolved ?? undefined);
      }
    }

    // Live 60fps hover overlays & Alt/Option measurement overlays
    for (const ov of hoverOverlays) {
      renderOverlayPrimitive(ov);
    }
    if (!t.previewCommentOnly) {
      for (const ov of measureOverlays) {
        renderOverlayPrimitive(ov);
      }
    }

    // Hover highlight (from Layers panel hover)
    if (t.highlighted) {
      const r = boxToScreen(t.highlighted.box);
      frag.appendChild(
        el('div', {
          position: 'absolute',
          left: `${r.left}px`,
          top: `${r.top}px`,
          width: `${r.width}px`,
          height: `${r.height}px`,
          border: '1px solid rgba(133, 174, 209, 0.65)',
          borderRadius: '2px',
          pointerEvents: 'none',
        }),
      );
    }

    // Selected box + interactive move & 4 corner resize handles (updated in place — never detached!)
    if (t.selected && !t.previewCommentOnly) {
      const sel = t.selected;
      const r = boxToScreen(sel.box);
      const interactiveAllowed =
        !t.placingComment &&
        (!t.doodleMode || t.doodleMode === 'off') &&
        Boolean(t.onMoveSelected);
      persistentSelBox.style.display = 'block';
      persistentSelBox.style.left = `${r.left}px`;
      persistentSelBox.style.top = `${r.top}px`;
      persistentSelBox.style.width = `${r.width}px`;
      persistentSelBox.style.height = `${r.height}px`;
      persistentSelBox.style.pointerEvents = interactiveAllowed ? 'auto' : 'none';
      persistentSelBox.style.cursor = interactiveAllowed ? 'move' : 'default';
      if (persistentSelBadge.textContent !== sel.label) {
        persistentSelBadge.textContent = sel.label;
      }
      const showCorners =
        !t.placingComment &&
        (!t.doodleMode || t.doodleMode === 'off') &&
        Boolean(t.onResizeSelectedBox);
      for (const h of persistentCornerHandles) {
        h.style.display = showCorners ? 'block' : 'none';
      }
    } else {
      persistentSelBox.style.display = 'none';
    }

    // Extra multi-selection boxes & group bounding box
    if (t.extraSelected && t.extraSelected.length > 0) {
      const boxes: Box[] = [];
      if (t.selected) boxes.push(t.selected.box);
      for (const ex of t.extraSelected) {
        boxes.push(ex.box);
        const r = boxToScreen(ex.box);
        frag.appendChild(
          el('div', {
            position: 'absolute',
            left: `${r.left}px`,
            top: `${r.top}px`,
            width: `${r.width}px`,
            height: `${r.height}px`,
            border: '1px solid #85aed1',
            pointerEvents: 'none',
          }),
        );
      }
      const union = computeUnionBox(boxes);
      if (union) {
        const ur = boxToScreen(union);
        frag.appendChild(
          el('div', {
            position: 'absolute',
            left: `${ur.left}px`,
            top: `${ur.top}px`,
            width: `${ur.width}px`,
            height: `${ur.height}px`,
            border: '1px dashed #85aed1',
            pointerEvents: 'none',
          }),
        );
      }
    }

    // Pooled, viewport-culled frame headers (O(visible) GPU translate3d updates, zero DOM churn on pan/zoom)
    renderFrameHeaders();

    // Peer selections
    for (const ps of t.peerSelections ?? []) {
      const r = boxToScreen(ps.box);
      const col = accentHex(ps.accentColor);
      frag.appendChild(
        el('div', {
          position: 'absolute',
          left: `${r.left}px`,
          top: `${r.top}px`,
          width: `${r.width}px`,
          height: `${r.height}px`,
          border: `1.5px solid ${col}`,
          pointerEvents: 'none',
        }),
      );
    }

    // Peer cursors & spotlights
    for (const cur of t.peerCursors ?? []) {
      const sx = tr.x + cur.point.x * tr.z;
      const sy = tr.y + cur.point.y * tr.z;
      const col = accentHex(cur.accentColor);
      const node = el(
        'div',
        {
          position: 'absolute',
          left: '0',
          top: '0',
          transform: `translate3d(${sx}px, ${sy}px, 0)`,
          pointerEvents: 'none',
          display: 'inline-flex',
          alignItems: 'center',
          gap: '4px',
        },
        { 'data-testid': `peer-cursor-${cur.id}` },
      );
      const tag = el('span', {
        padding: '1px 6px',
        borderRadius: '999px',
        background: col,
        color: '#0f1216',
        fontSize: '10px',
        fontWeight: '600',
      });
      tag.textContent = cur.name;
      node.appendChild(tag);
      if (cur.cursorChat) {
        const chat = el(
          'span',
          {
            padding: '2px 7px',
            borderRadius: '8px',
            background: 'var(--dw-bgPanel)',
            border: `1px solid ${col}`,
            color: 'var(--dw-inkPrimary)',
            fontSize: '11px',
          },
          { 'data-testid': `peer-cursor-chat-${cur.id}` },
        );
        chat.textContent = cur.cursorChat;
        node.appendChild(chat);
      }
      frag.appendChild(node);
    }

    for (const spot of t.peerSpotlights ?? []) {
      const sx = tr.x + spot.point.x * tr.z;
      const sy = tr.y + spot.point.y * tr.z;
      const col = accentHex(spot.accentColor);
      const elSpot = el(
        'div',
        {
          position: 'absolute',
          left: `${sx - 18}px`,
          top: `${sy - 18}px`,
          width: '36px',
          height: '36px',
          borderRadius: '999px',
          border: `2px solid ${col}`,
          pointerEvents: 'none',
        },
        { 'data-testid': `peer-spotlight-${spot.id}` },
      );
      frag.appendChild(elSpot);
    }

    // Pending AI Artboards
    for (const pa of t.pendingArtboards ?? []) {
      const r = boxToScreen(pa.box);
      const card = el(
        'div',
        {
          position: 'absolute',
          left: `${r.left}px`,
          top: `${r.top}px`,
          width: `${r.width}px`,
          height: `${r.height}px`,
          borderRadius: '10px',
          border: '1.5px dashed var(--dw-accent)',
          background: 'rgba(133,174,209,0.08)',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          gap: '4px',
          color: 'var(--dw-inkPrimary)',
          fontSize: '12px',
          pointerEvents: 'none',
        },
        { 'data-testid': `pending-artboard-${pa.id}` },
      );
      card.textContent = `${pa.agentName}: ${pa.label || pa.name}`;
      frag.appendChild(card);
    }

    // History spotlight boxes
    for (const hb of t.historySpotlightBoxes ?? []) {
      const r = boxToScreen(hb.box);
      frag.appendChild(
        el(
          'div',
          {
            position: 'absolute',
            left: `${r.left}px`,
            top: `${r.top}px`,
            width: `${r.width}px`,
            height: `${r.height}px`,
            border: '2px solid #fbbf24',
            background: 'rgba(251,191,36,0.1)',
            pointerEvents: 'none',
          },
          { 'data-testid': 'history-spotlight-box' },
        ),
      );
    }

    // Live Marquee rectangle (surface-local CSS pixels)
    if (liveMarquee) {
      const left = Math.min(liveMarquee.startSurface.x, liveMarquee.currentSurface.x);
      const top = Math.min(liveMarquee.startSurface.y, liveMarquee.currentSurface.y);
      const width = Math.abs(liveMarquee.currentSurface.x - liveMarquee.startSurface.x);
      const height = Math.abs(liveMarquee.currentSurface.y - liveMarquee.startSurface.y);
      frag.appendChild(
        el('div', {
          position: 'absolute',
          left: `${left}px`,
          top: `${top}px`,
          width: `${width}px`,
          height: `${height}px`,
          border: '1px solid #85aed1',
          background: 'rgba(133, 174, 209, 0.14)',
          pointerEvents: 'none',
        }),
      );
    }

    // Drop target highlight / incompatible veil
    const dropRectPrim = activeDropTarget?.overlays?.find((o) => o.shape.kind === 'rect');
    if (dropRectPrim && dropRectPrim.shape.kind === 'rect') {
      const r = boxToScreen(dropRectPrim.shape.box);
      frag.appendChild(
        el('div', {
          position: 'absolute',
          left: `${r.left}px`,
          top: `${r.top}px`,
          width: `${r.width}px`,
          height: `${r.height}px`,
          border: '2px solid #6ec49c',
          background: 'rgba(110, 196, 156, 0.12)',
          pointerEvents: 'none',
        }),
      );
    } else if (incompatibleDrop) {
      const veil = el(
        'div',
        {
          position: 'absolute',
          inset: '0',
          background: 'rgba(239, 68, 68, 0.08)',
          border: '2px dashed rgba(239, 68, 68, 0.45)',
          pointerEvents: 'none',
        },
        { 'data-testid': 'incompatible-drop-veil' },
      );
      frag.appendChild(veil);
    }

    overlaysHost.replaceChildren(frag);
    renderSnapGuides();
  };

  // Persistent pooled frame headers with 2D spatial grid culling & zoom-clamped labels
  const HEADER_GRID_THRESHOLD = 64;
  const HEADER_GRID_CELL = 1024;
  const HEADER_GRID_MAX_CELL_SPAN = 16;
  const HEADER_GRID_MAX_QUERY_CELLS = 256;
  const HEADER_CELL_OFFSET = 0x40000;
  const HEADER_CELL_STRIDE = 0x80000;

  type IndexedFrameHeader = {
    fh: StageFrameHeader;
    stamp: number;
  };

  const frameHeaderPool = new Map<
    string,
    {
      btn: HTMLButtonElement;
      text: string;
      selected: boolean;
      visible: boolean;
      x: number;
      y: number;
      maxW: number;
    }
  >();
  let prevFrameHeadersRef: ToolsLayerData['frameHeaders'] = undefined;
  let indexedHeaders: IndexedFrameHeader[] = [];
  let selectedIndexedHeaders: IndexedFrameHeader[] = [];
  let oversizedIndexedHeaders: IndexedFrameHeader[] = [];
  const headerSpatialGrid = new Map<number, IndexedFrameHeader[]>();
  let maxHeaderWorldWidth = 0;
  let headerQueryStamp = 0;
  let visibleHeaderIds = new Set<string>();
  let nextVisibleHeaderIds = new Set<string>();

  const headerCellKey = (cx: number, cy: number): number =>
    (cx + HEADER_CELL_OFFSET) * HEADER_CELL_STRIDE + (cy + HEADER_CELL_OFFSET);

  const rebuildHeaderSpatialIndex = (headers: readonly StageFrameHeader[]) => {
    headerSpatialGrid.clear();
    indexedHeaders = [];
    selectedIndexedHeaders = [];
    oversizedIndexedHeaders = [];
    maxHeaderWorldWidth = 0;

    const useGrid = headers.length > HEADER_GRID_THRESHOLD;
    for (let i = 0; i < headers.length; i += 1) {
      const fh = headers[i]!;
      if (fh.box.width > maxHeaderWorldWidth) maxHeaderWorldWidth = fh.box.width;
      const entry: IndexedFrameHeader = { fh, stamp: 0 };
      indexedHeaders.push(entry);
      if (fh.selected) selectedIndexedHeaders.push(entry);
      if (!useGrid) continue;

      const x0 = Math.floor(fh.box.x / HEADER_GRID_CELL);
      const y0 = Math.floor(fh.box.y / HEADER_GRID_CELL);
      const x1 = Math.floor((fh.box.x + fh.box.width) / HEADER_GRID_CELL);
      const y1 = Math.floor((fh.box.y + fh.box.height) / HEADER_GRID_CELL);
      if ((x1 - x0 + 1) * (y1 - y0 + 1) > HEADER_GRID_MAX_CELL_SPAN) {
        oversizedIndexedHeaders.push(entry);
        continue;
      }
      for (let cx = x0; cx <= x1; cx += 1) {
        for (let cy = y0; cy <= y1; cy += 1) {
          const key = headerCellKey(cx, cy);
          let bucket = headerSpatialGrid.get(key);
          if (!bucket) {
            bucket = [];
            headerSpatialGrid.set(key, bucket);
          }
          bucket.push(entry);
        }
      }
    }
  };

  const renderFrameHeaders = () => {
    const t = data.tools;
    const tr = t.transform;
    const headers = data.previewMode || t.previewCommentOnly ? [] : (t.frameHeaders ?? []);
    const vpW = t.stageSize.width > 0 ? t.stageSize.width : 1600;
    const vpH = t.stageSize.height > 0 ? t.stageSize.height : 1000;

    if (headers !== prevFrameHeadersRef) {
      prevFrameHeadersRef = headers;
      const alive = new Set<string>();
      for (const fh of headers) alive.add(fh.id);
      for (const [id, item] of frameHeaderPool) {
        if (!alive.has(id)) {
          item.btn.remove();
          frameHeaderPool.delete(id);
          visibleHeaderIds.delete(id);
        }
      }
      rebuildHeaderSpatialIndex(headers);
    }

    nextVisibleHeaderIds.clear();
    const z = tr.z > 0 ? tr.z : 1;

    const visitHeader = (fh: StageFrameHeader) => {
      const r = boxToScreen(fh.box);
      const inView =
        r.left + r.width >= -160 &&
        r.left <= vpW + 160 &&
        r.top + r.height >= -80 &&
        r.top <= vpH + 80;
      const show = inView && (fh.selected || r.width >= 28);
      if (!show) return;

      nextVisibleHeaderIds.add(fh.id);
      const nextText = fh.badge ? `${fh.label} · ${fh.badge}` : fh.label;
      const nx = Math.round(r.left * 2) / 2;
      const ny = Math.round((r.top - 22) * 2) / 2;
      const maxW =
        tr.z < 0.5
          ? Math.max(24, Math.floor(r.width))
          : Math.max(fh.selected ? 240 : 120, Math.floor(r.width));

      let item = frameHeaderPool.get(fh.id);
      if (!item) {
        const id = fh.id;
        const btn = el(
          'button',
          {
            position: 'absolute',
            left: '0',
            top: '0',
            transform: `translate3d(${nx}px, ${ny}px, 0)`,
            maxWidth: `${maxW}px`,
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            border: 'none',
            background: 'transparent',
            color: fh.selected ? '#85aed1' : 'var(--dw-inkMuted, #94a3b8)',
            fontSize: '11px',
            fontWeight: fh.selected ? '600' : '500',
            cursor: 'pointer',
            padding: '0 2px',
            pointerEvents: 'auto',
            whiteSpace: 'nowrap',
            textAlign: 'left',
          },
          { type: 'button', title: nextText },
        );
        btn.textContent = nextText;
        btn.addEventListener('pointerdown', (e) => e.stopPropagation());
        btn.addEventListener('click', (e) => {
          e.stopPropagation();
          data.tools.onSelectFrame?.(id, { additive: e.shiftKey });
        });
        frameHeadersHost.appendChild(btn);
        item = { btn, text: nextText, selected: Boolean(fh.selected), visible: true, x: nx, y: ny, maxW };
        frameHeaderPool.set(id, item);
        return;
      }

      if (!item.visible) {
        item.btn.style.display = '';
        item.visible = true;
      }
      if (item.x !== nx || item.y !== ny) {
        item.btn.style.transform = `translate3d(${nx}px, ${ny}px, 0)`;
        item.x = nx;
        item.y = ny;
      }
      if (item.maxW !== maxW) {
        item.btn.style.maxWidth = `${maxW}px`;
        item.maxW = maxW;
      }
      if (item.text !== nextText) {
        item.btn.textContent = nextText;
        item.btn.title = nextText;
        item.text = nextText;
      }
      const nextSel = Boolean(fh.selected);
      if (item.selected !== nextSel) {
        item.btn.style.color = nextSel ? '#85aed1' : 'var(--dw-inkMuted, #94a3b8)';
        item.btn.style.fontWeight = nextSel ? '600' : '500';
        item.btn.style.zIndex = nextSel ? '2' : '';
        item.selected = nextSel;
      }
    };

    if (headers.length > 0) {
      if (maxHeaderWorldWidth * z < 28) {
        // Extreme zoom-out fast path: only selected headers can ever pass `fh.selected || r.width >= 28`
        for (let i = 0; i < selectedIndexedHeaders.length; i += 1) {
          visitHeader(selectedIndexedHeaders[i]!.fh);
        }
      } else if (headers.length <= HEADER_GRID_THRESHOLD) {
        for (let i = 0; i < headers.length; i += 1) {
          visitHeader(headers[i]!);
        }
      } else {
        const minWx = (-160 - tr.x) / z;
        const maxWx = (vpW + 160 - tr.x) / z;
        const minWy = (-80 - tr.y) / z;
        const maxWy = (vpH + 80 - tr.y) / z;
        const cx0 = Math.floor(minWx / HEADER_GRID_CELL);
        const cx1 = Math.floor(maxWx / HEADER_GRID_CELL);
        const cy0 = Math.floor(minWy / HEADER_GRID_CELL);
        const cy1 = Math.floor(maxWy / HEADER_GRID_CELL);
        const cellCount = (cx1 - cx0 + 1) * (cy1 - cy0 + 1);

        if (cellCount <= HEADER_GRID_MAX_QUERY_CELLS) {
          headerQueryStamp += 1;
          const stamp = headerQueryStamp;
          for (let cx = cx0; cx <= cx1; cx += 1) {
            for (let cy = cy0; cy <= cy1; cy += 1) {
              const bucket = headerSpatialGrid.get(headerCellKey(cx, cy));
              if (!bucket) continue;
              for (let i = 0; i < bucket.length; i += 1) {
                const entry = bucket[i]!;
                if (entry.stamp === stamp) continue;
                entry.stamp = stamp;
                visitHeader(entry.fh);
              }
            }
          }
          for (let i = 0; i < oversizedIndexedHeaders.length; i += 1) {
            const entry = oversizedIndexedHeaders[i]!;
            if (entry.stamp === stamp) continue;
            entry.stamp = stamp;
            visitHeader(entry.fh);
          }
        } else {
          for (let i = 0; i < headers.length; i += 1) {
            visitHeader(headers[i]!);
          }
        }
      }
    }

    // Hide only headers that transitioned from visible -> offscreen (O(previously visible))
    for (const id of visibleHeaderIds) {
      if (!nextVisibleHeaderIds.has(id)) {
        const item = frameHeaderPool.get(id);
        if (item && item.visible) {
          item.btn.style.display = 'none';
          item.visible = false;
        }
      }
    }
    const prevVisible = visibleHeaderIds;
    visibleHeaderIds = nextVisibleHeaderIds;
    nextVisibleHeaderIds = prevVisible;
    nextVisibleHeaderIds.clear();
  };

  const snapHost = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none', zIndex: '22' });
  toolsLayer.appendChild(snapHost);

  const renderSnapGuides = () => {
    const tr = data.tools.transform;
    const frag = document.createDocumentFragment();
    if (activeSnapX !== null) {
      const sx = tr.x + activeSnapX * tr.z;
      frag.appendChild(
        el(
          'div',
          { position: 'absolute', left: `${sx}px`, top: '0', bottom: '0', width: '1px', background: '#f43f5e' },
          { 'data-testid': 'snap-guide-x' },
        ),
      );
    }
    if (activeSnapY !== null) {
      const sy = tr.y + activeSnapY * tr.z;
      frag.appendChild(
        el(
          'div',
          { position: 'absolute', top: `${sy}px`, left: '0', right: '0', height: '1px', background: '#f43f5e' },
          { 'data-testid': 'snap-guide-y' },
        ),
      );
    }
    snapHost.replaceChildren(frag);
  };

  // Inline text editor
  let currentInlineId: string | null = null;
  const renderInlineText = () => {
    const ed = data.tools.inlineTextEdit;
    if (!ed) {
      if (currentInlineId !== null) {
        currentInlineId = null;
        inlineTextHost.replaceChildren();
      }
      return;
    }
    const r = boxToScreen(ed.box);
    if (currentInlineId === ed.id && inlineTextHost.firstElementChild) {
      const inp = inlineTextHost.firstElementChild as HTMLInputElement;
      inp.style.left = `${r.left}px`;
      inp.style.top = `${r.top}px`;
      inp.style.minWidth = `${Math.max(60, r.width)}px`;
      return;
    }
    currentInlineId = ed.id;
    const inp = el(
      'input',
      {
        position: 'absolute',
        left: `${r.left}px`,
        top: `${r.top}px`,
        minWidth: `${Math.max(60, r.width)}px`,
        minHeight: `${Math.max(24, r.height)}px`,
        padding: '2px 6px',
        borderRadius: '4px',
        border: '1.5px solid var(--dw-accent)',
        background: 'var(--dw-bgPanel)',
        color: 'var(--dw-inkPrimary)',
        fontSize: '13px',
        pointerEvents: 'auto',
        outline: 'none',
      },
      { type: 'text', 'data-testid': 'canvas-inline-text-editor', value: ed.text },
    );
    let settled = false;
    inp.addEventListener('pointerdown', (e) => e.stopPropagation());
    inp.addEventListener('click', (e) => e.stopPropagation());
    inp.addEventListener('dblclick', (e) => e.stopPropagation());
    inp.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        e.stopPropagation();
        if (settled) return;
        settled = true;
        data.tools.onCommitInlineText?.(ed.id, inp.value);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (settled) return;
        settled = true;
        data.tools.onCancelInlineText?.();
      }
    });
    inp.addEventListener('blur', () => {
      if (settled) return;
      settled = true;
      data.tools.onCommitInlineText?.(ed.id, inp.value);
    });
    inlineTextHost.replaceChildren(inp);
    queueMicrotask(() => {
      inp.focus();
      inp.select();
    });
  };

  const syncSelectionObserver = () => {
    const t = data.tools;
    const nextFn = t.observeSelection;
    const nextInteraction = t.interaction ?? null;
    const nextKey = refKey(t.selectedRef);
    if (
      nextFn === observedFn &&
      nextInteraction === observedInteraction &&
      nextKey === observedSelectedKey
    ) {
      return;
    }
    observedFn = nextFn;
    observedInteraction = nextInteraction;
    observedSelectedKey = nextKey;
    observeUnsub?.();
    observeUnsub = null;
    hoverOverlays = [];
    measureOverlays = [];
    const observe = nextFn ?? nextInteraction?.observeSelection;
    if (!observe || !t.selectedRef) {
      observedOverlays = [];
      return;
    }
    observeUnsub = observe([t.selectedRef], (update) => {
      observedOverlays = update.overlays;
      renderToolsOverlays();
    });
  };

  const renderAll = () => {
    const tr = data.transform;
    worldLayer.style.transform = `translate3d(${tr.x}px, ${tr.y}px, 0) scale(${tr.z})`;
    worldLayer.style.transition = data.smoothCamera ? 'transform 220ms cubic-bezier(0.22, 1, 0.36, 1)' : '';

    // Pixel grid at >= 8x zoom
    if (data.pixelGrid && tr.z >= 8 && !data.previewMode) {
      const gx = data.pixelGrid.unitX * tr.z;
      const gy = data.pixelGrid.unitY * tr.z;
      pixelGridEl.style.display = 'block';
      pixelGridEl.style.backgroundSize = `${gx}px ${gy}px`;
      pixelGridEl.style.backgroundPosition = `${tr.x + data.pixelGrid.originX * tr.z}px ${tr.y + data.pixelGrid.originY * tr.z}px`;
      pixelGridEl.style.backgroundImage =
        'linear-gradient(to right, rgba(255,255,255,0.08) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.08) 1px, transparent 1px)';
    } else {
      pixelGridEl.style.display = 'none';
    }

    toolsLayer.style.pointerEvents =
      data.tools.previewCommentOnly && !data.tools.placingComment ? 'none' : 'auto';
    toolsLayer.style.cursor =
      data.tools.placingComment
        ? 'crosshair'
        : data.tools.doodleMode && data.tools.doodleMode !== 'off'
          ? 'crosshair'
          : data.tools.activeCanvasToolCursor || 'default';

    syncSelectionObserver();
    renderBoard();
    renderToolsOverlays();
    renderSvgOverlays();
    renderInlineText();
    pinWidget.update({ data: data.tools, mountPinThread: data.mountPinThread });
  };

  renderAll();
  if (!options?.deferRenderMount) {
    onRenderMountEl?.(renderHostEl);
  }

  return {
    root: shell,
    renderHostEl,
    update(next: StageViewportData) {
      data = next;
      renderAll();
    },
    destroy() {
      if (flushRaf !== null) cancelAnimationFrame(flushRaf);
      if (hoverRaf !== null) cancelAnimationFrame(hoverRaf);
      observeUnsub?.();
      observeUnsub = null;
      if (typeof window !== 'undefined') {
        window.removeEventListener('keydown', onWindowKeyDown);
        window.removeEventListener('keyup', onWindowKeyUp);
        window.removeEventListener('blur', onWindowBlur);
      }
      marqueeCtrl.dispose();
      onRenderMountEl?.(null);
      for (const [id, entry] of boardCards) {
        data.board?.onSurfaceElement(id, null);
        entry.card.remove();
      }
      boardCards.clear();
      for (const item of frameHeaderPool.values()) item.btn.remove();
      frameHeaderPool.clear();
      headerSpatialGrid.clear();
      indexedHeaders = [];
      selectedIndexedHeaders = [];
      oversizedIndexedHeaders = [];
      visibleHeaderIds.clear();
      nextVisibleHeaderIds.clear();
      pinWidget.destroy();
      shell.remove();
    },
  };
}

export function mountStageViewportStandalone(
  rootEl: Element,
  ctx: StageViewportStandaloneCtx,
): { destroy(): void } {
  const widget = createStageViewportWidget(ctx.getData(), ctx.onRenderMountEl, {
    deferRenderMount: true,
  });
  rootEl.appendChild(widget.root);
  ctx.onRenderMountEl?.(widget.renderHostEl);
  const unsub = ctx.subscribe(() => widget.update(ctx.getData()));
  return {
    destroy() {
      unsub();
      widget.destroy();
    },
  };
}
