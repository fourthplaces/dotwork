import { useEffect, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';
import type { Box, SelectionGesturePhase, Transform } from '@dotwork/stage-protocol';

export type SelectableAccentColor = {
  stroke: string;
  chipBg: string;
  chipInk: string;
  glow: string;
};

export type SelectableSnapGuides = {
  x?: number | null;
  y?: number | null;
};

export type SelectableProps = {
  label: string;
  box: Box;
  transform: Transform;
  variant: 'selected' | 'hover' | 'peer';
  accentColor?: SelectableAccentColor;
  interactive?: boolean;
  /** Optional current rotation angle (degrees) for rendering an oriented bounding box (OBB). */
  rotationDeg?: number;
  /** Optional stage/artboard bounds in world coordinates for magnetic center snapping during Move. */
  snapBounds?: Box | null;
  /** Optional sibling element boxes in world coordinates for Figma-style edge & center smart guides. */
  snapTargets?: readonly Box[];
  /** Callback invoked with active snap guide world coordinates while dragging. */
  onSnapGuidesChange?: (guides: SelectableSnapGuides | null) => void;
  /** Notifies parent ToolsLayer when a move/resize/rotate gesture starts or ends so hover overlays stay quiet. */
  onGestureActiveChange?: (active: boolean) => void;
  /** Notifies parent ToolsLayer that a completed/cancelled pointer gesture should suppress the trailing click event. */
  onGestureConsumedClick?: () => void;
  onDragMove?: (
    dxScreen: number,
    dyScreen: number,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  onResize?: (
    scaleRatio: number,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  /** Exact 8-point independent box resize (corners + edges) for artboards & layout nodes. */
  onResizeBox?: (
    nextBox: Box,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  /** Figma-style outer-corner rotation gesture (clockwise delta in degrees; Shift snaps to 15°). */
  onRotate?: (
    deltaDeg: number,
    phase: SelectionGesturePhase,
    coalesceKey: string,
  ) => void;
  onNudge?: (dxPx: number, dyPx: number) => void;
};

const CORNERS = ['nw', 'ne', 'sw', 'se'] as const;
const EDGES = ['n', 's', 'e', 'w'] as const;
type CornerDir = (typeof CORNERS)[number];
type HandleDir = CornerDir | (typeof EDGES)[number];

export function Selectable({
  label,
  box,
  transform,
  variant,
  accentColor,
  interactive = false,
  rotationDeg = 0,
  snapBounds = null,
  snapTargets,
  onSnapGuidesChange,
  onGestureActiveChange,
  onGestureConsumedClick,
  onDragMove,
  onResize,
  onResizeBox,
  onRotate,
  onNudge,
}: SelectableProps) {
  const [gestureLabel, setGestureLabel] = useState<string | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const [previewBox, setPreviewBox] = useState<Box | null>(null);
  const [previewRotationDeg, setPreviewRotationDeg] = useState<number | null>(null);
  const seqRef = useRef(0);
  const cleanupGestureRef = useRef<(() => void) | null>(null);
  const cleanupPendingClickRef = useRef<(() => void) | null>(null);

  const swallowNextClick = () => {
    if (onGestureConsumedClick) {
      onGestureConsumedClick();
      return;
    }
    cleanupPendingClickRef.current?.();
    const onClick = (ev: MouseEvent) => {
      ev.stopPropagation();
      ev.preventDefault();
      detach();
    };
    const timer = window.setTimeout(() => detach(), 0);
    const detach = () => {
      window.clearTimeout(timer);
      window.removeEventListener('click', onClick, true);
      if (cleanupPendingClickRef.current === detach) cleanupPendingClickRef.current = null;
    };
    cleanupPendingClickRef.current = detach;
    window.addEventListener('click', onClick, { capture: true, once: true });
  };

  /** After Escape cancels a mid-drag gesture while the pointer is still held, swallow the eventual mouseup click. */
  const swallowClickAfterCancel = () => {
    cleanupPendingClickRef.current?.();
    const onCancelRelease = () => {
      detach();
      swallowNextClick();
    };
    const timer = window.setTimeout(() => detach(), 4000);
    const detach = () => {
      window.clearTimeout(timer);
      window.removeEventListener('pointerup', onCancelRelease, true);
      if (cleanupPendingClickRef.current === detach) cleanupPendingClickRef.current = null;
    };
    cleanupPendingClickRef.current = detach;
    window.addEventListener('pointerup', onCancelRelease, { capture: true, once: true });
  };

  /** Shared leak-free window pointer/Escape lifecycle for Move, Resize, Scale, and Rotate gestures. */
  const startWindowGesture = (handlers: {
    onMove: (ev: PointerEvent) => void;
    onEnd: (ev: PointerEvent) => boolean;
    onCancel: () => void;
  }) => {
    const resetUi = () => {
      setIsDragging(false);
      setGestureLabel(null);
      setPreviewBox(null);
      setPreviewRotationDeg(null);
      onSnapGuidesChange?.(null);
      onGestureActiveChange?.(false);
    };

    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key !== 'Escape') return;
      ev.preventDefault();
      ev.stopPropagation();
      cleanup();
      swallowClickAfterCancel();
      resetUi();
      handlers.onCancel();
    };

    const onUp = (ev: PointerEvent) => {
      cleanup();
      resetUi();
      if (handlers.onEnd(ev)) {
        swallowNextClick();
      }
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', handlers.onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      window.removeEventListener('keydown', onKeyDown, true);
      if (cleanupGestureRef.current === cleanup) {
        cleanupGestureRef.current = null;
      }
    };

    cleanupGestureRef.current?.();
    cleanupGestureRef.current = cleanup;
    setIsDragging(true);
    onGestureActiveChange?.(true);
    window.addEventListener('pointermove', handlers.onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
    window.addEventListener('keydown', onKeyDown, true);
  };

  useEffect(() => {
    return () => {
      cleanupGestureRef.current?.();
      cleanupGestureRef.current = null;
      cleanupPendingClickRef.current?.();
      cleanupPendingClickRef.current = null;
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
  const activeRotationDeg = previewRotationDeg ?? (Number.isFinite(rotationDeg) ? rotationDeg : 0);
  const screenLeft = activeBox.x * transform.z + transform.x;
  const screenTop = activeBox.y * transform.z + transform.y;
  const screenWidth = Math.max(24, activeBox.width * transform.z);
  const screenHeight = Math.max(24, activeBox.height * transform.z);

  const canInteract =
    variant === 'selected' &&
    interactive &&
    Boolean(onDragMove || onResize || onResizeBox || onRotate);
  const cls = [
    'dw-selectable',
    variant === 'hover' ? 'dw-selectable--hover' : '',
    variant === 'peer' ? 'dw-selectable--peer' : '',
    canInteract ? 'dw-selectable--interactive' : '',
    canInteract && onDragMove ? 'dw-selectable--movable' : '',
    isDragging ? 'dw-selectable--dragging' : '',
  ]
    .filter(Boolean)
    .join(' ');

  const handleBodyPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!canInteract || !onDragMove || e.button !== 0) return;
    // Allow Shift/Cmd/Ctrl+drag inside an already-selected artboard to initiate marquee selection
    // instead of moving the artboard.
    if (e.shiftKey || e.metaKey || e.ctrlKey) return;
    e.stopPropagation();
    e.preventDefault();
    const startX = e.clientX;
    const startY = e.clientY;
    const startBox = { ...box };
    const z = Math.max(0.1, transform.z || 1);
    const snapThreshWorld = 6 / z;
    const xTargets: number[] = [];
    const yTargets: number[] = [];
    if (snapBounds) {
      xTargets.push(snapBounds.x + snapBounds.width / 2);
      yTargets.push(snapBounds.y + snapBounds.height / 2);
    }
    if (snapTargets) {
      for (const sib of snapTargets) {
        if (sib.width <= 0 || sib.height <= 0) continue;
        xTargets.push(sib.x, sib.x + sib.width / 2, sib.x + sib.width);
        yTargets.push(sib.y, sib.y + sib.height / 2, sib.y + sib.height);
      }
    }
    seqRef.current += 1;
    const key = `layer-move:${seqRef.current}`;
    let moved = false;
    let lastDx = 0;
    let lastDy = 0;

    const findBestAxisSnap = (
      anchors: readonly [number, number, number],
      targets: readonly number[],
    ): { deltaWorld: number; guide: number } | null => {
      let bestAbs = snapThreshWorld + 1e-6;
      let best: { deltaWorld: number; guide: number } | null = null;
      for (const a of anchors) {
        for (const t of targets) {
          const diff = t - a;
          const abs = Math.abs(diff);
          if (abs < bestAbs) {
            bestAbs = abs;
            best = { deltaWorld: diff, guide: t };
          }
        }
      }
      return best;
    };

    const resolveDeltas = (ev: PointerEvent) => {
      let dx = ev.clientX - startX;
      let dy = ev.clientY - startY;
      if (ev.shiftKey) {
        if (Math.abs(dx) >= Math.abs(dy)) dy = 0;
        else dx = 0;
      }
      let guideX: number | null = null;
      let guideY: number | null = null;
      if (!ev.altKey && (xTargets.length > 0 || yTargets.length > 0)) {
        const nextLeft = startBox.x + dx / z;
        const nextTop = startBox.y + dy / z;
        const snapX = findBestAxisSnap(
          [nextLeft, nextLeft + startBox.width / 2, nextLeft + startBox.width],
          xTargets,
        );
        if (snapX) {
          dx += snapX.deltaWorld * z;
          guideX = snapX.guide;
        }
        const snapY = findBestAxisSnap(
          [nextTop, nextTop + startBox.height / 2, nextTop + startBox.height],
          yTargets,
        );
        if (snapY) {
          dy += snapY.deltaWorld * z;
          guideY = snapY.guide;
        }
      }
      return { dx, dy, guideX, guideY };
    };

    onDragMove(0, 0, 'start', key);
    startWindowGesture({
      onMove(ev) {
        const { dx, dy, guideX, guideY } = resolveDeltas(ev);
        if (Math.abs(ev.clientX - startX) > 1 || Math.abs(ev.clientY - startY) > 1) moved = true;
        if (!moved) return;
        lastDx = dx;
        lastDy = dy;
        onSnapGuidesChange?.(guideX !== null || guideY !== null ? { x: guideX, y: guideY } : null);
        setPreviewBox({
          ...startBox,
          x: startBox.x + dx / z,
          y: startBox.y + dy / z,
        });
        setGestureLabel(`${dx >= 0 ? '+' : ''}${Math.round(dx)}, ${dy >= 0 ? '+' : ''}${Math.round(dy)}`);
        onDragMove(dx, dy, 'move', key);
      },
      onEnd(ev) {
        if (!moved) return false;
        const { dx, dy } = resolveDeltas(ev);
        onDragMove(Number.isFinite(dx) ? dx : lastDx, Number.isFinite(dy) ? dy : lastDy, 'end', key);
        return true;
      },
      onCancel() {
        onDragMove(0, 0, 'cancel', key);
      },
    });
  };

  const handleHandlePointerDown = (
    dir: HandleDir,
    e: ReactPointerEvent<HTMLDivElement>,
  ) => {
    if (!canInteract || (!onResize && !onResizeBox) || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    const startBox = { ...box };

    if (onResizeBox) {
      const startX = e.clientX;
      const startY = e.clientY;
      const z = Math.max(0.1, transform.z || 1);
      seqRef.current += 1;
      const key = `layer-resize-box:${dir}:${seqRef.current}`;
      let moved = false;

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

      onResizeBox(startBox, 'start', key);
      startWindowGesture({
        onMove(ev) {
          if (Math.hypot(ev.clientX - startX, ev.clientY - startY) > 2) moved = true;
          if (!moved) return;
          const next = computeBox(ev.clientX, ev.clientY);
          setPreviewBox(next);
          setGestureLabel(`${next.width} × ${next.height}`);
          onResizeBox(next, 'move', key);
        },
        onEnd(ev) {
          if (!moved) return false;
          onResizeBox(computeBox(ev.clientX, ev.clientY), 'end', key);
          return true;
        },
        onCancel() {
          onResizeBox(startBox, 'cancel', key);
        },
      });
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

    const computeRatio = (ev: PointerEvent) => {
      const curDist = Math.max(
        8,
        Math.hypot(ev.clientX - centerViewportX, ev.clientY - centerViewportY),
      );
      return Math.max(0.15, Math.min(4.0, curDist / startDist));
    };

    onResize(1, 'start', key);
    startWindowGesture({
      onMove(ev) {
        const ratio = computeRatio(ev);
        if (Math.abs(ratio - 1) > 0.005) moved = true;
        if (!moved) return;
        const nextW = Math.max(12, startBox.width * ratio);
        const nextH = Math.max(12, startBox.height * ratio);
        setPreviewBox({
          x: startBox.x + (startBox.width - nextW) / 2,
          y: startBox.y + (startBox.height - nextH) / 2,
          width: nextW,
          height: nextH,
        });
        setGestureLabel(`${Math.round(ratio * 100)}%`);
        onResize(ratio, 'move', key);
      },
      onEnd(ev) {
        if (!moved) return false;
        onResize(computeRatio(ev), 'end', key);
        return true;
      },
      onCancel() {
        onResize(1, 'cancel', key);
      },
    });
  };

  const handleRotatePointerDown = (
    corner: CornerDir,
    e: ReactPointerEvent<HTMLDivElement>,
  ) => {
    if (!canInteract || !onRotate || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    const startRot = Number.isFinite(rotationDeg) ? rotationDeg : 0;
    const boxRect = e.currentTarget.offsetParent?.getBoundingClientRect();
    const centerViewportX = boxRect ? boxRect.left + boxRect.width / 2 : screenLeft + screenWidth / 2;
    const centerViewportY = boxRect ? boxRect.top + boxRect.height / 2 : screenTop + screenHeight / 2;
    let prevAngle = Math.atan2(e.clientY - centerViewportY, e.clientX - centerViewportX);
    let totalRad = 0;
    seqRef.current += 1;
    const key = `layer-rotate:${corner}:${seqRef.current}`;
    let moved = false;
    let lastDeltaDeg = 0;

    const computeDeg = (ev: PointerEvent): number => {
      const curAngle = Math.atan2(ev.clientY - centerViewportY, ev.clientX - centerViewportX);
      let step = curAngle - prevAngle;
      while (step > Math.PI) step -= Math.PI * 2;
      while (step < -Math.PI) step += Math.PI * 2;
      totalRad += step;
      prevAngle = curAngle;
      const rawDeg = (totalRad * 180) / Math.PI;
      return ev.shiftKey ? Math.round(rawDeg / 15) * 15 : Math.round(rawDeg * 10) / 10;
    };

    onRotate(0, 'start', key);
    startWindowGesture({
      onMove(ev) {
        const deltaDeg = computeDeg(ev);
        if (Math.abs(deltaDeg) > 0.25) moved = true;
        if (!moved) return;
        lastDeltaDeg = deltaDeg;
        const rounded = Math.round(deltaDeg);
        setPreviewRotationDeg(startRot + deltaDeg);
        setGestureLabel(`${rounded >= 0 ? '+' : ''}${rounded}°`);
        onRotate(deltaDeg, 'move', key);
      },
      onEnd(ev) {
        if (!moved) return false;
        const finalDeg = computeDeg(ev);
        onRotate(Number.isFinite(finalDeg) ? finalDeg : lastDeltaDeg, 'end', key);
        return true;
      },
      onCancel() {
        onRotate(0, 'cancel', key);
      },
    });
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
      data-rotation-deg={Math.round(activeRotationDeg * 10) / 10}
      style={{
        left: `${screenLeft}px`,
        top: `${screenTop}px`,
        width: `${screenWidth}px`,
        height: `${screenHeight}px`,
        ...(Math.abs(activeRotationDeg) > 1e-3
          ? {
              transform: `rotate(${activeRotationDeg}deg)`,
              transformOrigin: 'center center',
            }
          : null),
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
          {onRotate
            ? CORNERS.map((corner) => (
                <div
                  key={`rotate-${corner}`}
                  className={`dw-selectable-rotate dw-selectable-rotate--${corner}`}
                  data-testid={`rotate-handle-${corner}`}
                  title="Drag to rotate (Shift snaps 15°)"
                  onPointerDown={(e) => handleRotatePointerDown(corner, e)}
                />
              ))
            : null}
          {onResize || onResizeBox
            ? CORNERS.map((corner) => (
                <div
                  key={corner}
                  className={`dw-selectable-handle dw-selectable-handle--${corner}`}
                  data-testid={`resize-handle-${corner}`}
                  title="Drag to resize"
                  onPointerDown={(e) => handleHandlePointerDown(corner, e)}
                />
              ))
            : null}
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
          <span
            className="dw-selectable-dims"
            data-testid="selectable-dims"
            style={
              Math.abs(activeRotationDeg) > 1e-3
                ? { transform: `translateX(-50%) rotate(${-activeRotationDeg}deg)` }
                : undefined
            }
          >
            {gestureLabel ?? `${Math.round(activeBox.width)} × ${Math.round(activeBox.height)}`}
          </span>
        </>
      ) : null}
    </div>
  );
}
