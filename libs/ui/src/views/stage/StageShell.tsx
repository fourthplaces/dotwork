import { useEffect, useRef } from 'react';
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

type WebKitGestureEvent = Event & {
  scale?: number;
  clientX?: number;
  clientY?: number;
};

export function StageShell(props: {
  transform: Transform;
  leftPanelOpen?: boolean;
  rightPanelOpen?: boolean;
  previewMode?: boolean;
  previewViewport?: 'fill' | '16:9' | 'desktop' | 'mobile';
  smoothCamera?: boolean;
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
      const rect = el.getBoundingClientRect();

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
          onWheelRef.current({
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
          onWheelRef.current({
            delta: { x: -midDx, y: -midDy },
            mousePosition: { x: mid.x - rect.left, y: mid.y - rect.top },
            metaKey: false,
            ctrlKey: false,
          });
        }
        if (Number.isFinite(ratio) && Math.abs(ratio - 1) >= 1e-3) {
          onWheelRef.current({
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
      const rect = el.getBoundingClientRect();
      lastPointerClient = { x: ev.clientX, y: ev.clientY };
      hasPointer = true;
      onWheelRef.current({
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
      const rect = el.getBoundingClientRect();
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
      onWheelRef.current({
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
          transform: `translateX(${x}px) translateY(${y}px) scale(${z}) translateZ(0)`,
          transformOrigin: 'top left',
        }}
      >
        {props.renderLayer}
      </div>
      {props.boardLayer ? (
        <div
          className="dw-board-stage"
          style={{
            transform: `translateX(${x}px) translateY(${y}px) scale(${z}) translateZ(0)`,
            transformOrigin: 'top left',
          }}
        >
          {props.boardLayer}
        </div>
      ) : null}
      {props.toolsLayer}
      {props.chromeLayer}
    </div>
  );
}
