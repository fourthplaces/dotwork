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
  onNudge?: (dxNorm: number, dyNorm: number) => void;
};

const CORNERS = ['nw', 'ne', 'sw', 'se'] as const;

export function Selectable({
  label,
  box,
  transform,
  variant,
  accentColor,
  interactive = false,
  onDragMove,
  onResize,
  onNudge,
}: SelectableProps) {
  const [gestureLabel, setGestureLabel] = useState<string | null>(null);
  const [isDragging, setIsDragging] = useState(false);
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
      const step = e.shiftKey ? 0.05 : 0.01;
      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        onNudge(-step, 0);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        onNudge(step, 0);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        onNudge(0, -step);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        onNudge(0, step);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [variant, interactive, onNudge]);

  const screenLeft = box.x * transform.z + transform.x;
  const screenTop = box.y * transform.z + transform.y;
  const screenWidth = Math.max(24, box.width * transform.z);
  const screenHeight = Math.max(24, box.height * transform.z);

  const canInteract = variant === 'selected' && interactive && Boolean(onDragMove || onResize);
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
      setGestureLabel(`${dx >= 0 ? '+' : ''}${Math.round(dx)}, ${dy >= 0 ? '+' : ''}${Math.round(dy)}`);
      onDragMove(dx, dy, 'move', key);
    };

    const onUp = (ev: PointerEvent) => {
      cleanup();
      setIsDragging(false);
      setGestureLabel(null);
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

  const handleCornerPointerDown = (
    corner: (typeof CORNERS)[number],
    e: ReactPointerEvent<HTMLDivElement>,
  ) => {
    if (!canInteract || !onResize || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    const boxRect = e.currentTarget.offsetParent?.getBoundingClientRect();
    const centerViewportX = boxRect ? boxRect.left + boxRect.width / 2 : screenLeft + screenWidth / 2;
    const centerViewportY = boxRect ? boxRect.top + boxRect.height / 2 : screenTop + screenHeight / 2;
    const startDist = Math.max(
      14,
      Math.hypot(e.clientX - centerViewportX, e.clientY - centerViewportY),
    );
    seqRef.current += 1;
    const key = `layer-resize:${corner}:${seqRef.current}`;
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

      {canInteract ? (
        <>
          {CORNERS.map((corner) => (
            <div
              key={corner}
              className={`dw-selectable-handle dw-selectable-handle--${corner}`}
              data-testid={`resize-handle-${corner}`}
              title="Drag to resize"
              onPointerDown={(e) => handleCornerPointerDown(corner, e)}
            />
          ))}
          <span className="dw-selectable-dims">
            {gestureLabel ?? `${Math.round(box.width)} × ${Math.round(box.height)}`}
          </span>
        </>
      ) : null}
    </div>
  );
}
