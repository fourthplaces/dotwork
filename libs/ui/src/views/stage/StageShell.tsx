import { memo, useEffect, useRef } from 'react';
import type { ReactNode } from 'react';
import type { Point, Transform } from '@dotwork/stage-protocol';
import { normalizeWheel } from './normalizeWheel.ts';

export type StageWheelPayload = {
  delta: Point;
  mousePosition: Point;
  metaKey: boolean;
  ctrlKey: boolean;
  /** Exact multiplicative scale ratio from native WebKit/macOS trackpad pinch (`gesturechange`). */
  zoomFactor?: number;
};

export type StagePixelGridSpec = {
  /** World-space width/height of 1 raster pixel (`1` for CSS/Canvas, `frameBox.width / pixelWidth` for scaled native frames). */
  unitX: number;
  unitY: number;
  /** World-space origin of the pixel grid so lines align pixel-for-pixel with frame boundaries. */
  originX: number;
  originY: number;
};

const DEFAULT_PIXEL_GRID: StagePixelGridSpec = { unitX: 1, unitY: 1, originX: 0, originY: 0 };

type WebKitGestureEvent = Event & {
  scale?: number;
  clientX?: number;
  clientY?: number;
};

function StageShellInner(props: {
  transform: Transform;
  leftPanelOpen?: boolean;
  rightPanelOpen?: boolean;
  previewMode?: boolean;
  previewViewport?: 'fill' | '16:9' | 'desktop' | 'mobile';
  smoothCamera?: boolean;
  pixelGrid?: StagePixelGridSpec | null;
  onWheel?: (payload: StageWheelPayload) => void;
  /** Fired on touch double-tap over the canvas to trigger zoom-to-fit (`T12`). */
  onDoubleTapZoomFit?: () => void;
  onBackgroundClick?: () => void;
  renderLayer: ReactNode;
  boardLayer?: ReactNode;
  toolsLayer: ReactNode;
  chromeLayer?: ReactNode;
}) {
  const shellRef = useRef<HTMLDivElement | null>(null);
  const onWheelRef = useRef(props.onWheel);
  onWheelRef.current = props.onWheel;
  const onDoubleTapRef = useRef(props.onDoubleTapZoomFit);
  onDoubleTapRef.current = props.onDoubleTapZoomFit;

  useEffect(() => {
    const el = shellRef.current;
    if (!el) return;

    let gestureActive = false;
    let lastGestureScale = 1;
    let lastPointerClient: Point = { x: 0, y: 0 };
    let hasPointer = false;

    // Cached shell bounding rect updated via ResizeObserver to avoid forced layout reads on every wheel tick.
    let cachedRect: { left: number; top: number; width: number; height: number } | null = null;
    const readRect = () => {
      if (cachedRect && cachedRect.width > 0 && cachedRect.height > 0) return cachedRect;
      const r = el.getBoundingClientRect();
      cachedRect = { left: r.left, top: r.top, width: r.width, height: r.height };
      return cachedRect;
    };
    const invalidateRect = () => {
      cachedRect = null;
    };
    const resizeObs =
      typeof ResizeObserver === 'function'
        ? new ResizeObserver(() => {
            invalidateRect();
          })
        : null;
    resizeObs?.observe(el);
    window.addEventListener('resize', invalidateRect, { passive: true });

    // rAF-coalesced wheel/pinch pipeline: combines multiple raw events per vsync into 1 pure dispatch.
    let pendingPan: StageWheelPayload | null = null;
    let pendingZoom: StageWheelPayload | null = null;
    let flushRaf: number | null = null;
    let movingTimer: ReturnType<typeof setTimeout> | null = null;

    const markCameraMoving = () => {
      if (el.getAttribute('data-camera-moving') !== 'true') {
        el.setAttribute('data-camera-moving', 'true');
      }
      if (movingTimer !== null) clearTimeout(movingTimer);
      movingTimer = setTimeout(() => {
        movingTimer = null;
        el.removeAttribute('data-camera-moving');
      }, 140);
    };

    const flushCameraQueue = () => {
      flushRaf = null;
      const handler = onWheelRef.current;
      const pan = pendingPan;
      const zoom = pendingZoom;
      pendingPan = null;
      pendingZoom = null;
      if (!handler) return;
      if (pan) handler(pan);
      if (zoom) handler(zoom);
    };

    const enqueueCameraPayload = (payload: StageWheelPayload) => {
      markCameraMoving();
      const isZoom =
        (typeof payload.zoomFactor === 'number' && Number.isFinite(payload.zoomFactor)) ||
        payload.metaKey ||
        payload.ctrlKey;

      if (isZoom) {
        if (!pendingZoom) {
          pendingZoom = { ...payload, delta: { ...payload.delta }, mousePosition: { ...payload.mousePosition } };
        } else if (
          typeof payload.zoomFactor === 'number' &&
          typeof pendingZoom.zoomFactor === 'number'
        ) {
          pendingZoom.zoomFactor *= payload.zoomFactor;
          pendingZoom.mousePosition = payload.mousePosition;
        } else if (
          typeof payload.zoomFactor !== 'number' &&
          typeof pendingZoom.zoomFactor !== 'number'
        ) {
          pendingZoom.delta.x += payload.delta.x;
          pendingZoom.delta.y += payload.delta.y;
          pendingZoom.mousePosition = payload.mousePosition;
        } else {
          // Mixed zoom mode (rare): flush previous immediately before queuing the new kind
          onWheelRef.current?.(pendingZoom);
          pendingZoom = { ...payload, delta: { ...payload.delta }, mousePosition: { ...payload.mousePosition } };
        }
      } else {
        if (!pendingPan) {
          pendingPan = { ...payload, delta: { ...payload.delta }, mousePosition: { ...payload.mousePosition } };
        } else {
          pendingPan.delta.x += payload.delta.x;
          pendingPan.delta.y += payload.delta.y;
          pendingPan.mousePosition = payload.mousePosition;
        }
      }

      if (typeof requestAnimationFrame !== 'function') {
        flushCameraQueue();
        return;
      }
      if (flushRaf === null) {
        flushRaf = requestAnimationFrame(flushCameraQueue);
      }
    };

    // Multi-touch gesture tracking (`T12`: 1-finger pan, 2-finger pinch-zoom, double-tap fit)
    const activeTouches = new Map<number, Point>();
    let touchPanStart: Point | null = null;
    let touchPanning = false;
    let lastPinchDist = 0;
    let lastPinchMid: Point | null = null;
    let lastTapAt = 0;
    let lastTapPt: Point | null = null;

    const handlePointerDown = (ev: PointerEvent) => {
      if (ev.pointerType !== 'touch' || !onWheelRef.current) return;
      activeTouches.set(ev.pointerId, { x: ev.clientX, y: ev.clientY });
      if (activeTouches.size === 1) {
        touchPanStart = { x: ev.clientX, y: ev.clientY };
        touchPanning = false;
        lastPinchDist = 0;
        lastPinchMid = null;
      } else if (activeTouches.size === 2) {
        const pts = [...activeTouches.values()];
        lastPinchDist = Math.hypot(pts[1]!.x - pts[0]!.x, pts[1]!.y - pts[0]!.y);
        lastPinchMid = {
          x: (pts[0]!.x + pts[1]!.x) * 0.5,
          y: (pts[0]!.y + pts[1]!.y) * 0.5,
        };
        touchPanning = true;
      }
    };

    const handlePointerMove = (ev: PointerEvent) => {
      lastPointerClient = { x: ev.clientX, y: ev.clientY };
      hasPointer = true;
      if (ev.pointerType !== 'touch' || !onWheelRef.current || !activeTouches.has(ev.pointerId)) {
        return;
      }
      const prev = activeTouches.get(ev.pointerId)!;
      const cur: Point = { x: ev.clientX, y: ev.clientY };
      activeTouches.set(ev.pointerId, cur);
      const rect = readRect();

      if (activeTouches.size === 1) {
        if (!touchPanning && touchPanStart) {
          if (Math.hypot(cur.x - touchPanStart.x, cur.y - touchPanStart.y) < 6) {
            return;
          }
          touchPanning = true;
        }
        const dx = cur.x - prev.x;
        const dy = cur.y - prev.y;
        if (Math.abs(dx) > 0.1 || Math.abs(dy) > 0.1) {
          enqueueCameraPayload({
            delta: { x: -dx, y: -dy },
            mousePosition: { x: cur.x - rect.left, y: cur.y - rect.top },
            metaKey: false,
            ctrlKey: false,
          });
        }
      } else if (activeTouches.size === 2) {
        const pts = [...activeTouches.values()];
        const dist = Math.hypot(pts[1]!.x - pts[0]!.x, pts[1]!.y - pts[0]!.y);
        const mid: Point = {
          x: (pts[0]!.x + pts[1]!.x) * 0.5,
          y: (pts[0]!.y + pts[1]!.y) * 0.5,
        };
        const ratio = lastPinchDist > 4 ? dist / lastPinchDist : 1;
        const midDx = lastPinchMid ? mid.x - lastPinchMid.x : 0;
        const midDy = lastPinchMid ? mid.y - lastPinchMid.y : 0;
        lastPinchDist = dist;
        lastPinchMid = mid;
        if (Math.abs(midDx) > 0.1 || Math.abs(midDy) > 0.1) {
          enqueueCameraPayload({
            delta: { x: -midDx, y: -midDy },
            mousePosition: { x: mid.x - rect.left, y: mid.y - rect.top },
            metaKey: false,
            ctrlKey: false,
          });
        }
        if (Number.isFinite(ratio) && Math.abs(ratio - 1) >= 1e-3) {
          enqueueCameraPayload({
            delta: { x: 0, y: 0 },
            mousePosition: { x: mid.x - rect.left, y: mid.y - rect.top },
            metaKey: false,
            ctrlKey: true,
            zoomFactor: ratio,
          });
        }
      }
    };

    const handlePointerUp = (ev: PointerEvent) => {
      if (ev.pointerType !== 'touch') return;
      const wasSingleTap = activeTouches.size === 1 && !touchPanning;
      activeTouches.delete(ev.pointerId);
      if (activeTouches.size < 2) {
        lastPinchDist = 0;
        lastPinchMid = null;
      }
      if (activeTouches.size === 0) {
        touchPanStart = null;
        touchPanning = false;
        if (wasSingleTap) {
          const now = ev.timeStamp;
          const pt: Point = { x: ev.clientX, y: ev.clientY };
          if (
            lastTapPt &&
            now - lastTapAt < 300 &&
            Math.hypot(pt.x - lastTapPt.x, pt.y - lastTapPt.y) < 28
          ) {
            lastTapAt = 0;
            lastTapPt = null;
            onDoubleTapRef.current?.();
          } else {
            lastTapAt = now;
            lastTapPt = pt;
          }
        }
      }
    };

    const handleWheel = (ev: WheelEvent) => {
      if (!onWheelRef.current) return;
      ev.preventDefault();
      // When macOS WebKit fires native `gesturechange`, avoid double-zooming from paired ctrl+wheel.
      if (gestureActive && (ev.ctrlKey || ev.metaKey)) return;
      const { pixelX, pixelY } = normalizeWheel(ev);
      const rect = readRect();
      lastPointerClient = { x: ev.clientX, y: ev.clientY };
      hasPointer = true;
      enqueueCameraPayload({
        delta: { x: pixelX, y: pixelY },
        mousePosition: { x: ev.clientX - rect.left, y: ev.clientY - rect.top },
        metaKey: ev.metaKey,
        ctrlKey: ev.ctrlKey,
      });
    };

    const handleGestureStart = (raw: Event) => {
      if (!onWheelRef.current) return;
      raw.preventDefault();
      const ev = raw as WebKitGestureEvent;
      gestureActive = true;
      lastGestureScale = typeof ev.scale === 'number' && ev.scale > 0 ? ev.scale : 1;
    };

    const handleGestureChange = (raw: Event) => {
      if (!onWheelRef.current) return;
      raw.preventDefault();
      const ev = raw as WebKitGestureEvent;
      const scale = typeof ev.scale === 'number' && ev.scale > 0 ? ev.scale : lastGestureScale;
      const ratio = lastGestureScale > 0 ? scale / lastGestureScale : 1;
      lastGestureScale = scale;
      if (!Number.isFinite(ratio) || Math.abs(ratio - 1) < 1e-4) return;
      const rect = readRect();
      const cx =
        typeof ev.clientX === 'number' && (ev.clientX !== 0 || ev.clientY !== 0)
          ? ev.clientX
          : hasPointer
            ? lastPointerClient.x
            : rect.left + rect.width * 0.5;
      const cy =
        typeof ev.clientY === 'number' && (ev.clientX !== 0 || ev.clientY !== 0)
          ? ev.clientY
          : hasPointer
            ? lastPointerClient.y
            : rect.top + rect.height * 0.5;
      enqueueCameraPayload({
        delta: { x: 0, y: 0 },
        mousePosition: { x: cx - rect.left, y: cy - rect.top },
        metaKey: false,
        ctrlKey: true,
        zoomFactor: ratio,
      });
    };

    const handleGestureEnd = (raw: Event) => {
      raw.preventDefault();
      gestureActive = false;
      lastGestureScale = 1;
      if (flushRaf !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(flushRaf);
        flushCameraQueue();
      }
    };

    el.addEventListener('pointerdown', handlePointerDown, { passive: true });
    el.addEventListener('pointermove', handlePointerMove, { passive: true });
    el.addEventListener('pointerup', handlePointerUp, { passive: true });
    el.addEventListener('pointercancel', handlePointerUp, { passive: true });
    el.addEventListener('wheel', handleWheel, { passive: false });
    el.addEventListener('gesturestart', handleGestureStart, { passive: false });
    el.addEventListener('gesturechange', handleGestureChange, { passive: false });
    el.addEventListener('gestureend', handleGestureEnd, { passive: false });
    return () => {
      resizeObs?.disconnect();
      window.removeEventListener('resize', invalidateRect);
      if (flushRaf !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(flushRaf);
        flushRaf = null;
      }
      if (movingTimer !== null) {
        clearTimeout(movingTimer);
        movingTimer = null;
      }
      el.removeAttribute('data-camera-moving');
      el.removeEventListener('pointerdown', handlePointerDown);
      el.removeEventListener('pointermove', handlePointerMove);
      el.removeEventListener('pointerup', handlePointerUp);
      el.removeEventListener('pointercancel', handlePointerUp);
      el.removeEventListener('wheel', handleWheel);
      el.removeEventListener('gesturestart', handleGestureStart);
      el.removeEventListener('gesturechange', handleGestureChange);
      el.removeEventListener('gestureend', handleGestureEnd);
    };
  }, []);

  const { x, y, z } = props.transform;
  const layerTransform = `translate(${x}px, ${y}px) scale(${z})`;
  const gridSpec = props.pixelGrid ?? DEFAULT_PIXEL_GRID;
  const pixelCellW = gridSpec.unitX * z;
  const pixelCellH = gridSpec.unitY * z;
  const pixelCellMin = Math.min(pixelCellW, pixelCellH);
  // Switch raster surfaces to crisp nearest-neighbor (`image-rendering: pixelated`) once zoomed
  // past 1.5x native pixel resolution so upscaled pixels render as crisp squares rather than blur.
  const isPixelZoom = !props.previewMode && pixelCellMin >= 1.5;
  // Fade in the 1px screen-space pixel grid once each pixel is >= 8 screen px wide (Figma-style).
  const showPixelGrid = !props.previewMode && pixelCellMin >= 8;
  const pixelGridOpacity = showPixelGrid ? Math.min(1, (pixelCellMin - 8) / 8) : 0;

  return (
    <div
      ref={shellRef}
      className="dw-stage-shell"
      data-testid="stage-shell"
      data-left-open={props.leftPanelOpen === false ? 'false' : 'true'}
      data-right-open={props.rightPanelOpen === false ? 'false' : 'true'}
      data-preview={props.previewMode ? 'true' : 'false'}
      data-preview-viewport={props.previewViewport ?? 'fill'}
      data-smooth-camera={props.smoothCamera ? 'true' : 'false'}
      data-pixel-zoom={isPixelZoom ? 'true' : 'false'}
      data-pixel-grid={showPixelGrid ? 'true' : 'false'}
      onClick={(ev) => {
        const target = ev.target as HTMLElement | null;
        if (
          target === shellRef.current ||
          target?.classList.contains('dw-board-stage') ||
          target?.classList.contains('dw-board-layer')
        ) {
          props.onBackgroundClick?.();
        }
      }}
    >
      <div
        className="dw-render-layer"
        style={{
          transform: layerTransform,
          transformOrigin: 'top left',
        }}
      >
        {props.renderLayer}
      </div>
      {props.boardLayer ? (
        <div
          className="dw-board-stage"
          style={{
            transform: layerTransform,
            transformOrigin: 'top left',
          }}
        >
          {props.boardLayer}
        </div>
      ) : null}
      {showPixelGrid ? (
        <div
          aria-hidden="true"
          className="dw-pixel-grid"
          data-testid="stage-pixel-grid"
          style={{
            backgroundSize: `${pixelCellW}px ${pixelCellH}px`,
            backgroundPosition: `${x + gridSpec.originX * z}px ${y + gridSpec.originY * z}px`,
            opacity: pixelGridOpacity,
          }}
        />
      ) : null}
      {props.toolsLayer}
      {props.chromeLayer}
    </div>
  );
}

export const StageShell = memo(StageShellInner);
