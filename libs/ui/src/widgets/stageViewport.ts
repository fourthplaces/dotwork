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
  Point,
  Transform,
} from '@dotwork/stage-protocol';
import {
  DOTWORK_COMPONENT_DRAG_MIME,
  type CanvasBoardLayerData,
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

export function createStageViewportWidget(
  initialData: StageViewportData,
  onRenderMountEl?: (el: HTMLDivElement | null) => void,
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

  const clientToWorld = (clientX: number, clientY: number): Point => {
    const rect = toolsLayer.getBoundingClientRect();
    return toSurfacePoint(
      { x: clientX - rect.left, y: clientY - rect.top },
      data.tools.transform,
    );
  };

  toolsLayer.addEventListener('pointerdown', (ev) => {
    lastPointerClient = { x: ev.clientX, y: ev.clientY };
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
    if (t.placingComment && t.onCommentHover) {
      const pt = clientToWorld(ev.clientX, ev.clientY);
      t.onCommentHover({
        x: t.stageSize.width > 0 ? pt.x / t.stageSize.width : 0,
        y: t.stageSize.height > 0 ? pt.y / t.stageSize.height : 0,
      });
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
    if (marqueeCtrl.handlePointerUp(ev, toolsLayer)) return;
  });

  toolsLayer.addEventListener('click', (ev) => {
    const t = data.tools;
    if (t.previewCommentOnly && !t.placingComment) return;
    if (t.doodleMode && t.doodleMode !== 'off') return;
    if (t.activeCanvasToolId && t.activeCanvasToolId !== 'select' && !t.placingComment) return;
    const pt = clientToWorld(ev.clientX, ev.clientY);
    const finishClick = (hitRef: NodeRef | null, hitLabel: string | null, hitBox: Box | null) => {
      const label = hitRef
        ? (t.resolveOverlayLabel?.(hitRef.runtimeId ?? hitRef.sourceId ?? '', hitLabel) ?? hitLabel ?? hitRef.runtimeId ?? hitRef.sourceId ?? '')
        : null;
      if (!t.placingComment && hitRef && t.onSelectRef) {
        t.onSelectRef(hitRef, label ?? undefined, { additive: ev.shiftKey });
      } else if (!t.placingComment && !hitRef) {
        data.onBackgroundClick?.();
      }
      t.onCanvasClick(pt, ev.altKey, hitRef ? { ref: hitRef, label, box: hitBox } : null, ev.shiftKey);
    };
    if (t.interaction?.hitTest) {
      gestureSeq += 1;
      const rid = gestureSeq;
      void t.interaction
        .hitTest({
          requestId: rid,
          surfaceId: 'main',
          point: pt,
          intent: t.placingComment ? 'hover' : 'select',
          deep: Boolean(t.deepHitTest || t.placingComment),
          currentSelection: t.selectedRef ?? null,
        })
        .then((res) => {
          const cand = res.target;
          const firstRect = cand?.overlays?.find((o) => o.shape.kind === 'rect');
          const box = firstRect && firstRect.shape.kind === 'rect' ? firstRect.shape.box : null;
          finishClick(cand?.ref ?? null, cand?.label ?? null, box);
        })
        .catch(() => finishClick(null, null, null));
    } else {
      finishClick(null, null, null);
    }
  });

  toolsLayer.addEventListener('dblclick', (ev) => {
    const t = data.tools;
    if (t.previewCommentOnly || t.placingComment || !t.onDoubleClickRef) return;
    const pt = clientToWorld(ev.clientX, ev.clientY);
    if (!t.interaction?.hitTest) return;
    gestureSeq += 1;
    void t.interaction
      .hitTest({
        requestId: gestureSeq,
        surfaceId: 'main',
        point: pt,
        intent: 'drill-in',
        deep: true,
        currentSelection: t.selectedRef ?? null,
      })
      .then((res) => {
        const cand = res.target;
        if (!cand) return;
        const label =
          t.resolveOverlayLabel?.(cand.ref.runtimeId ?? cand.ref.sourceId ?? '', cand.label) ??
          cand.label;
        t.onDoubleClickRef?.(cand.ref, label);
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
    if (!src) return;
    ev.preventDefault();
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
    const interFrag = document.createDocumentFragment();

    // Hover highlight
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

    // Selected box + interactive move & 4 corner resize handles
    if (t.selected) {
      const sel = t.selected;
      const r = boxToScreen(sel.box);
      const selBox = el('div', {
        position: 'absolute',
        left: `${r.left}px`,
        top: `${r.top}px`,
        width: `${r.width}px`,
        height: `${r.height}px`,
        border: '1.5px solid #85aed1',
        borderRadius: '2px',
        pointerEvents: t.placingComment || (t.doodleMode && t.doodleMode !== 'off') ? 'none' : 'auto',
        cursor: t.onMoveSelected ? 'move' : 'default',
      });

      const badge = el('div', {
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
      badge.textContent = sel.label;
      selBox.appendChild(badge);

      // Drag-to-move selected box with magnetic snapping
      if (t.onMoveSelected) {
        selBox.addEventListener('pointerdown', (ev) => {
          if (ev.button !== 0 || ev.shiftKey) return;
          ev.stopPropagation();
          const startX = ev.clientX;
          const startY = ev.clientY;
          gestureSeq += 1;
          const coalesceKey = `move:${sel.id}:${gestureSeq}`;
          try { selBox.setPointerCapture(ev.pointerId); } catch {}
          const onMove = (me: PointerEvent) => {
            const dx = me.clientX - startX;
            const dy = me.clientY - startY;
            if (t.snapTargets && t.snapTargets.length > 0) {
              const snap = computeBoxSnapDelta({
                box: sel.box,
                dxWorld: dx / Math.max(0.05, tr.z),
                dyWorld: dy / Math.max(0.05, tr.z),
                zoom: tr.z,
                snapTargets: t.snapTargets,
              });
              activeSnapX = snap.guideX;
              activeSnapY = snap.guideY;
              t.onMoveSelected?.(snap.dxWorld * tr.z, snap.dyWorld * tr.z, 'move', coalesceKey);
              renderSnapGuides();
            } else {
              t.onMoveSelected?.(dx, dy, 'move', coalesceKey);
            }
          };
          const onUp = (ue: PointerEvent) => {
            selBox.removeEventListener('pointermove', onMove);
            selBox.removeEventListener('pointerup', onUp);
            activeSnapX = null;
            activeSnapY = null;
            renderSnapGuides();
            t.onMoveSelected?.(ue.clientX - startX, ue.clientY - startY, 'end', coalesceKey);
          };
          selBox.addEventListener('pointermove', onMove);
          selBox.addEventListener('pointerup', onUp);
        });
      }

      // Corner resize handles
      if (t.onResizeSelectedBox) {
        const corners: Array<{ id: string; left: string; top: string; cursor: string; sx: number; sy: number }> = [
          { id: 'nw', left: '-4px', top: '-4px', cursor: 'nwse-resize', sx: -1, sy: -1 },
          { id: 'ne', left: 'calc(100% - 4px)', top: '-4px', cursor: 'nesw-resize', sx: 1, sy: -1 },
          { id: 'sw', left: '-4px', top: 'calc(100% - 4px)', cursor: 'nesw-resize', sx: -1, sy: 1 },
          { id: 'se', left: 'calc(100% - 4px)', top: 'calc(100% - 4px)', cursor: 'nwse-resize', sx: 1, sy: 1 },
        ];
        for (const c of corners) {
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
          });
          h.addEventListener('pointerdown', (ev) => {
            if (ev.button !== 0) return;
            ev.stopPropagation();
            const startX = ev.clientX;
            const startY = ev.clientY;
            const orig = { ...sel.box };
            const coalesceKey = `resize:${sel.id}:${c.id}`;
            try { h.setPointerCapture(ev.pointerId); } catch {}
            const calcBox = (cx: number, cy: number): Box => {
              const dw = (cx - startX) / Math.max(0.05, tr.z);
              const dh = (cy - startY) / Math.max(0.05, tr.z);
              const x = c.sx < 0 ? orig.x + dw : orig.x;
              const y = c.sy < 0 ? orig.y + dh : orig.y;
              const width = Math.max(8, c.sx < 0 ? orig.width - dw : orig.width + dw);
              const height = Math.max(8, c.sy < 0 ? orig.height - dh : orig.height + dh);
              return { x, y, width, height };
            };
            const onMove = (me: PointerEvent) => t.onResizeSelectedBox?.(calcBox(me.clientX, me.clientY), 'move', coalesceKey);
            const onUp = (ue: PointerEvent) => {
              h.removeEventListener('pointermove', onMove);
              h.removeEventListener('pointerup', onUp);
              t.onResizeSelectedBox?.(calcBox(ue.clientX, ue.clientY), 'end', coalesceKey);
            };
            h.addEventListener('pointermove', onMove);
            h.addEventListener('pointerup', onUp);
          });
          selBox.appendChild(h);
        }
      }

      interFrag.appendChild(selBox);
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
    interactiveHost.replaceChildren(interFrag);
    renderSnapGuides();
  };

  // Persistent pooled frame headers with viewport culling & zoom-clamped labels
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

  const renderFrameHeaders = () => {
    const t = data.tools;
    const headers = t.frameHeaders ?? [];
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
        }
      }
    }

    for (const fh of headers) {
      const r = boxToScreen(fh.box);
      const inView =
        r.left + r.width >= -160 &&
        r.left <= vpW + 160 &&
        r.top + r.height >= -80 &&
        r.top <= vpH + 80;
      const show = inView && (fh.selected || r.width >= 28);
      let item = frameHeaderPool.get(fh.id);
      if (!show) {
        if (item && item.visible) {
          item.btn.style.display = 'none';
          item.visible = false;
        }
        continue;
      }
      const nextText = fh.badge ? `${fh.label} · ${fh.badge}` : fh.label;
      const nx = Math.round(r.left * 2) / 2;
      const ny = Math.round((r.top - 22) * 2) / 2;
      const maxW = Math.max(24, Math.floor(r.width));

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
        continue;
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
        item.selected = nextSel;
      }
    }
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
    inp.addEventListener('pointerdown', (e) => e.stopPropagation());
    inp.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        data.tools.onCommitInlineText?.(ed.id, inp.value);
      } else if (e.key === 'Escape') {
        e.stopPropagation();
        data.tools.onCancelInlineText?.();
      }
    });
    inp.addEventListener('blur', () => data.tools.onCommitInlineText?.(ed.id, inp.value));
    inlineTextHost.replaceChildren(inp);
    queueMicrotask(() => {
      inp.focus();
      inp.select();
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

    renderBoard();
    renderToolsOverlays();
    renderSvgOverlays();
    renderInlineText();
    pinWidget.update({ data: data.tools, mountPinThread: data.mountPinThread });
  };

  renderAll();
  onRenderMountEl?.(renderHostEl);

  return {
    root: shell,
    renderHostEl,
    update(next: StageViewportData) {
      data = next;
      renderAll();
    },
    destroy() {
      if (flushRaf !== null) cancelAnimationFrame(flushRaf);
      marqueeCtrl.dispose();
      onRenderMountEl?.(null);
      for (const [id, entry] of boardCards) {
        data.board?.onSurfaceElement(id, null);
        entry.card.remove();
      }
      boardCards.clear();
      for (const item of frameHeaderPool.values()) item.btn.remove();
      frameHeaderPool.clear();
      pinWidget.destroy();
      shell.remove();
    },
  };
}

export function mountStageViewportStandalone(
  rootEl: Element,
  ctx: StageViewportStandaloneCtx,
): { destroy(): void } {
  const widget = createStageViewportWidget(ctx.getData(), ctx.onRenderMountEl);
  rootEl.appendChild(widget.root);
  const unsub = ctx.subscribe(() => widget.update(ctx.getData()));
  return {
    destroy() {
      unsub();
      widget.destroy();
    },
  };
}
