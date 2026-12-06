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
  onBackgroundClick?: () => void;
  renderLayer: ReactNode;
  boardLayer?: ReactNode;
  toolsLayer: ReactNode;
  chromeLayer?: ReactNode;
}) {
  const shellRef = useRef<HTMLDivElement | null>(null);
  const onWheelRef = useRef(props.onWheel);
  onWheelRef.current = props.onWheel;

  useEffect(() => {
    const el = shellRef.current;
    if (!el) return;

    let gestureActive = false;
    let lastGestureScale = 1;
    let lastPointerClient: Point = { x: 0, y: 0 };
    let hasPointer = false;

    const handlePointerMove = (ev: PointerEvent) => {
      lastPointerClient = { x: ev.clientX, y: ev.clientY };
      hasPointer = true;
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

    el.addEventListener('pointermove', handlePointerMove, { passive: true });
    el.addEventListener('wheel', handleWheel, { passive: false });
    el.addEventListener('gesturestart', handleGestureStart, { passive: false });
    el.addEventListener('gesturechange', handleGestureChange, { passive: false });
    el.addEventListener('gestureend', handleGestureEnd, { passive: false });
    return () => {
      el.removeEventListener('pointermove', handlePointerMove);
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
