import { useEffect, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';
import type { Box, Transform } from '@dotwork/stage-protocol';

export type SelectableAccentColor = {
  stroke: string;
  chipBg: string;
  chipInk: string;
  glow: string;
};

export type SelectableProps = {
  label: string;
  box: Box;
  transform: Transform;
  variant: 'selected' | 'hover' | 'peer';
  accentColor?: SelectableAccentColor;
  interactive?: boolean;
  onDragMove?: (
    dxScreen: number,
    dyScreen: number,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  onResize?: (
    scaleRatio: number,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  /** Exact 8-point independent box resize (corners + edges) for artboards & layout nodes. */
  onResizeBox?: (
    nextBox: Box,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  onNudge?: (dxPx: number, dyPx: number) => void;
};

const CORNERS = ['nw', 'ne', 'sw', 'se'] as const;
const EDGES = ['n', 's', 'e', 'w'] as const;
type HandleDir = (typeof CORNERS)[number] | (typeof EDGES)[number];

export function Selectable({
  label,
  box,
  transform,
  variant,
  accentColor,
  interactive = false,
  onDragMove,
  onResize,
  onResizeBox,
  onNudge,
}: SelectableProps) {
  const [gestureLabel, setGestureLabel] = useState<string | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const [previewBox, setPreviewBox] = useState<Box | null>(null);
  const seqRef = useRef(0);
  const cleanupGestureRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    return () => {
      cleanupGestureRef.current?.();
      cleanupGestureRef.current = null;
    };
  }, []);

  useEffect(() => {
    if (variant !== 'selected' || !interactive || !onNudge) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return;
      }
      const stepPx = e.shiftKey ? 10 : 1;
      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        onNudge(-stepPx, 0);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        onNudge(stepPx, 0);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        onNudge(0, -stepPx);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        onNudge(0, stepPx);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [variant, interactive, onNudge]);

  const activeBox = previewBox ?? box;
  const screenLeft = activeBox.x * transform.z + transform.x;
  const screenTop = activeBox.y * transform.z + transform.y;
  const screenWidth = Math.max(24, activeBox.width * transform.z);
  const screenHeight = Math.max(24, activeBox.height * transform.z);

  const canInteract =
    variant === 'selected' && interactive && Boolean(onDragMove || onResize || onResizeBox);
  const cls = [
    'dw-selectable',
    variant === 'hover' ? 'dw-selectable--hover' : '',
    variant === 'peer' ? 'dw-selectable--peer' : '',
    canInteract ? 'dw-selectable--interactive' : '',
    isDragging ? 'dw-selectable--dragging' : '',
  ]
    .filter(Boolean)
    .join(' ');

  const handleBodyPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!canInteract || !onDragMove || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    const startX = e.clientX;
    const startY = e.clientY;
    const startBox = { ...box };
    const z = Math.max(0.1, transform.z || 1);
    seqRef.current += 1;
    const key = `layer-move:${seqRef.current}`;
    let moved = false;
    setIsDragging(true);
    onDragMove(0, 0, 'start', key);

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      const dy = ev.clientY - startY;
      if (Math.abs(dx) > 1 || Math.abs(dy) > 1) moved = true;
      if (!moved) return;
      setPreviewBox({
        ...startBox,
        x: startBox.x + dx / z,
        y: startBox.y + dy / z,
      });
      setGestureLabel(`${dx >= 0 ? '+' : ''}${Math.round(dx)}, ${dy >= 0 ? '+' : ''}${Math.round(dy)}`);
      onDragMove(dx, dy, 'move', key);
    };

    const onUp = (ev: PointerEvent) => {
      cleanup();
      setIsDragging(false);
      setGestureLabel(null);
      setPreviewBox(null);
      if (moved) {
        onDragMove(ev.clientX - startX, ev.clientY - startY, 'end', key);
      }
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      if (cleanupGestureRef.current === cleanup) {
        cleanupGestureRef.current = null;
      }
    };

    cleanupGestureRef.current?.();
    cleanupGestureRef.current = cleanup;
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  };

  const handleHandlePointerDown = (
    dir: HandleDir,
    e: ReactPointerEvent<HTMLDivElement>,
  ) => {
    if (!canInteract || (!onResize && !onResizeBox) || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();

    if (onResizeBox) {
      const startX = e.clientX;
      const startY = e.clientY;
      const startBox = { ...box };
      const z = Math.max(0.1, transform.z || 1);
      seqRef.current += 1;
      const key = `layer-resize-box:${dir}:${seqRef.current}`;
      let moved = false;
      let latestBox = startBox;
      setIsDragging(true);
      onResizeBox(startBox, 'start', key);

      const computeBox = (clientX: number, clientY: number): Box => {
        const dx = (clientX - startX) / z;
        const dy = (clientY - startY) / z;
        let x = startBox.x;
        let y = startBox.y;
        let width = startBox.width;
        let height = startBox.height;
        if (dir.includes('e')) width = Math.max(40, startBox.width + dx);
        if (dir.includes('w')) {
          width = Math.max(40, startBox.width - dx);
          x = startBox.x + (startBox.width - width);
        }
        if (dir.includes('s')) height = Math.max(24, startBox.height + dy);
        if (dir.includes('n')) {
          height = Math.max(24, startBox.height - dy);
          y = startBox.y + (startBox.height - height);
        }
        return {
          x: Math.round(x),
          y: Math.round(y),
          width: Math.round(width),
          height: Math.round(height),
        };
      };

      const onMove = (ev: PointerEvent) => {
        if (Math.hypot(ev.clientX - startX, ev.clientY - startY) > 2) moved = true;
        if (!moved) return;
        latestBox = computeBox(ev.clientX, ev.clientY);
        setPreviewBox(latestBox);
        setGestureLabel(`${latestBox.width} × ${latestBox.height}`);
        onResizeBox(latestBox, 'move', key);
      };

      const onUp = (ev: PointerEvent) => {
        cleanup();
        setIsDragging(false);
        setGestureLabel(null);
        setPreviewBox(null);
        if (moved) {
          latestBox = computeBox(ev.clientX, ev.clientY);
          onResizeBox(latestBox, 'end', key);
        }
      };

      const cleanup = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
        window.removeEventListener('pointercancel', onUp);
        if (cleanupGestureRef.current === cleanup) cleanupGestureRef.current = null;
      };
      cleanupGestureRef.current?.();
      cleanupGestureRef.current = cleanup;
      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
      window.addEventListener('pointercancel', onUp);
      return;
    }

    if (!onResize) return;
    const boxRect = e.currentTarget.offsetParent?.getBoundingClientRect();
    const centerViewportX = boxRect ? boxRect.left + boxRect.width / 2 : screenLeft + screenWidth / 2;
    const centerViewportY = boxRect ? boxRect.top + boxRect.height / 2 : screenTop + screenHeight / 2;
    const startDist = Math.max(
      14,
      Math.hypot(e.clientX - centerViewportX, e.clientY - centerViewportY),
    );
    seqRef.current += 1;
    const key = `layer-resize:${dir}:${seqRef.current}`;
    let moved = false;
    setIsDragging(true);
    onResize(1, 'start', key);

    const onMove = (ev: PointerEvent) => {
      const curDist = Math.max(
        8,
        Math.hypot(ev.clientX - centerViewportX, ev.clientY - centerViewportY),
      );
      const ratio = Math.max(0.15, Math.min(4.0, curDist / startDist));
      if (Math.abs(ratio - 1) > 0.005) moved = true;
      if (!moved) return;
      setGestureLabel(`${Math.round(ratio * 100)}%`);
      onResize(ratio, 'move', key);
    };

    const onUp = (ev: PointerEvent) => {
      cleanup();
      setIsDragging(false);
      setGestureLabel(null);
      if (moved) {
        const curDist = Math.max(
          8,
          Math.hypot(ev.clientX - centerViewportX, ev.clientY - centerViewportY),
        );
        onResize(Math.max(0.15, Math.min(4.0, curDist / startDist)), 'end', key);
      }
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      if (cleanupGestureRef.current === cleanup) {
        cleanupGestureRef.current = null;
      }
    };

    cleanupGestureRef.current?.();
    cleanupGestureRef.current = cleanup;
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  };

  return (
    <div
      className={cls}
      data-testid={
        variant === 'selected'
          ? 'selected-frame'
          : variant === 'peer'
            ? 'peer-selected-frame'
            : 'hover-frame'
      }
      style={{
        left: `${screenLeft}px`,
        top: `${screenTop}px`,
        width: `${screenWidth}px`,
        height: `${screenHeight}px`,
        ...(variant === 'peer' && accentColor
          ? {
              borderColor: accentColor.stroke,
              boxShadow: `0 0 0 1px rgba(10, 12, 16, 0.6), 0 0 18px ${accentColor.glow}`,
            }
          : null),
      }}
      onPointerDown={handleBodyPointerDown}
      onClick={(e) => {
        if (canInteract) e.stopPropagation();
      }}
    >
      {variant !== 'hover' ? (
        <span
          className="dw-selectable-chip"
          style={
            variant === 'peer' && accentColor
              ? { background: accentColor.chipBg, color: accentColor.chipInk }
              : undefined
          }
        >
          {label}
        </span>
      ) : null}

      {canInteract ? (
        <>
          {CORNERS.map((corner) => (
            <div
              key={corner}
              className={`dw-selectable-handle dw-selectable-handle--${corner}`}
              data-testid={`resize-handle-${corner}`}
              title="Drag to resize"
              onPointerDown={(e) => handleHandlePointerDown(corner, e)}
            />
          ))}
          {onResizeBox
            ? EDGES.map((edge) => (
                <div
                  key={edge}
                  className={`dw-selectable-edge dw-selectable-edge--${edge}`}
                  data-testid={`resize-edge-${edge}`}
                  title="Drag edge to resize"
                  onPointerDown={(e) => handleHandlePointerDown(edge, e)}
                />
              ))
            : null}
          <span className="dw-selectable-dims">
            {gestureLabel ?? `${Math.round(activeBox.width)} × ${Math.round(activeBox.height)}`}
          </span>
        </>
      ) : null}
    </div>
  );
}
