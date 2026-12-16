import { memo, useRef } from 'react';
import type { Box, Transform } from '@dotwork/stage-protocol';

export type StageFrameHeader = {
  id: string;
  label: string;
  box: Box;
  selected?: boolean;
  pixelWidth?: number;
  pixelHeight?: number;
};

export type DraggingFrameState = {
  id: string;
  label: string;
  box: Box;
  dxWorld: number;
  dyWorld: number;
};

const VIEWPORT_OVERSCAN_PX = 240;
/** Hide unselected artboard titles below 16% zoom to prevent unreadable overlap and O(N) churn on 500+ boards. */
const HEADER_MIN_ZOOM_LOD = 0.16;

type FrameHeadersLayerProps = {
  frameHeaders?: readonly StageFrameHeader[];
  transform: Transform;
  viewportSize?: { width: number; height: number };
  draggingFrame: DraggingFrameState | null;
  groupDragOffset: { dxWorld: number; dyWorld: number } | null;
  onDraggingFrameChange: (next: DraggingFrameState | null) => void;
  onSelectFrame?: (frameId: string, opts?: { additive?: boolean }) => void;
  onMoveFrame?: (frameId: string, bounds: Box, label: string) => void;
};

/**
 * Pure, zero-DOM-read, compositor-positioned artboard frame header layer.
 *
 * - Uses `transform: translate3d(...)` so panning & zooming trigger 0 browser layouts.
 * - Culls off-screen headers against pure `viewportSize` state (zero DOM layout reads in render)
 *   and applies zoom-LOD below 16% zoom so 100–1,000+ canvases stay responsive.
 */
function FrameHeadersLayerInner(props: FrameHeadersLayerProps) {
  const { frameHeaders, transform, viewportSize, draggingFrame, groupDragOffset } = props;
  const dragRef = useRef<{
    pointerId: number;
    frame: StageFrameHeader;
    startX: number;
    startY: number;
    scale: number;
    moved: boolean;
    latestDx: number;
    latestDy: number;
  } | null>(null);
  if (!frameHeaders || frameHeaders.length === 0) return null;

  const viewW = viewportSize && viewportSize.width > 0 ? viewportSize.width : 2400;
  const viewH = viewportSize && viewportSize.height > 0 ? viewportSize.height : 1600;
  const { x: tx, y: ty, z } = transform;
  const hideUnselectedByLod = z < HEADER_MIN_ZOOM_LOD;

  return (
    <>
      {frameHeaders.map((fh) => {
        const isDraggingThis = draggingFrame?.id === fh.id;
        const isGroupDraggingThis = Boolean(groupDragOffset && fh.selected);
        if (hideUnselectedByLod && !fh.selected && !isDraggingThis) {
          return null;
        }
        const dxW = isDraggingThis
          ? draggingFrame.dxWorld
          : isGroupDraggingThis
            ? (groupDragOffset?.dxWorld ?? 0)
            : 0;
        const dyW = isDraggingThis
          ? draggingFrame.dyWorld
          : isGroupDraggingThis
            ? (groupDragOffset?.dyWorld ?? 0)
            : 0;
        const left = (fh.box.x + dxW) * z + tx;
        const top = (fh.box.y + dyW) * z + ty - 22;
        const screenW = Math.max(fh.box.width * z, 140);

        if (
          !fh.selected &&
          !isDraggingThis &&
          (left + screenW < -VIEWPORT_OVERSCAN_PX ||
            left > viewW + VIEWPORT_OVERSCAN_PX ||
            top + 32 < -VIEWPORT_OVERSCAN_PX ||
            top > viewH + VIEWPORT_OVERSCAN_PX)
        ) {
          return null;
        }

        return (
          <button
            key={`fh-${fh.id}`}
            type="button"
            className={`dw-frame-header${fh.selected || isDraggingThis ? ' dw-frame-header--selected' : ''}`}
            style={{
              transform: `translate3d(${left}px, ${top}px, 0)`,
              cursor: props.onMoveFrame ? (isDraggingThis ? 'grabbing' : 'grab') : 'pointer',
            }}
            onPointerDown={(e) => {
              e.stopPropagation();
              if (e.button !== 0 || !props.onMoveFrame || e.shiftKey) return;
              try {
                e.currentTarget.setPointerCapture(e.pointerId);
              } catch {
                // Synthetic test events may omit pointer capture
              }
              dragRef.current = {
                pointerId: e.pointerId,
                frame: fh,
                startX: e.clientX,
                startY: e.clientY,
                scale: Math.max(0.1, z || 1),
                moved: false,
                latestDx: 0,
                latestDy: 0,
              };
            }}
            onPointerMove={(e) => {
              const drag = dragRef.current;
              if (!drag || drag.pointerId !== e.pointerId || drag.frame.id !== fh.id) return;
              const dxScreen = e.clientX - drag.startX;
              const dyScreen = e.clientY - drag.startY;
              if (!drag.moved && Math.hypot(dxScreen, dyScreen) < 3) return;
              drag.moved = true;
              drag.latestDx = Math.round(dxScreen / drag.scale);
              drag.latestDy = Math.round(dyScreen / drag.scale);
              props.onDraggingFrameChange({
                id: fh.id,
                label: fh.label,
                box: fh.box,
                dxWorld: drag.latestDx,
                dyWorld: drag.latestDy,
              });
            }}
            onPointerUp={(e) => {
              const drag = dragRef.current;
              if (!drag || drag.pointerId !== e.pointerId || drag.frame.id !== fh.id) return;
              dragRef.current = null;
              try {
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
              } catch {
                // Ignore
              }
              props.onDraggingFrameChange(null);
              props.onSelectFrame?.(fh.id, { additive: false });
              if (drag.moved && (drag.latestDx !== 0 || drag.latestDy !== 0)) {
                props.onMoveFrame?.(
                  fh.id,
                  {
                    x: Math.round(fh.box.x + drag.latestDx),
                    y: Math.round(fh.box.y + drag.latestDy),
                    width: Math.max(80, Math.round(fh.box.width)),
                    height: Math.max(40, Math.round(fh.box.height)),
                  },
                  fh.label,
                );
              }
            }}
            onPointerCancel={(e) => {
              const drag = dragRef.current;
              if (!drag || drag.pointerId !== e.pointerId) return;
              dragRef.current = null;
              props.onDraggingFrameChange(null);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Escape' && dragRef.current) {
                e.stopPropagation();
                dragRef.current = null;
                props.onDraggingFrameChange(null);
              }
            }}
            onClick={(e) => {
              e.stopPropagation();
              if (!props.onMoveFrame || e.shiftKey) {
                props.onSelectFrame?.(fh.id, { additive: e.shiftKey });
              }
            }}
          >
            {fh.label}
            {isDraggingThis
              ? ` · ${Math.round(fh.box.x + dxW)}, ${Math.round(fh.box.y + dyW)}`
              : ''}
          </button>
        );
      })}

      {/* Live ghost preview outline while dragging an artboard frame */}
      {draggingFrame ? (
        <div
          data-testid="frame-drag-ghost"
          style={{
            position: 'absolute',
            left: 0,
            top: 0,
            transform: `translate3d(${(draggingFrame.box.x + draggingFrame.dxWorld) * z + tx}px, ${(draggingFrame.box.y + draggingFrame.dyWorld) * z + ty}px, 0)`,
            width: `${draggingFrame.box.width * z}px`,
            height: `${draggingFrame.box.height * z}px`,
            border: '1.5px dashed #6095ff',
            background: 'rgba(96, 149, 255, 0.08)',
            borderRadius: 8,
            pointerEvents: 'none',
            zIndex: 20,
          }}
        />
      ) : null}
    </>
  );
}

export const FrameHeadersLayer = memo(FrameHeadersLayerInner);
