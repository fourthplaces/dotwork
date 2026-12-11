import type { PointerEvent as ReactPointerEvent } from 'react';
import type { Box, SelectionGesturePhase, Size, Transform } from '@dotwork/stage-protocol';
import type { SelectableSnapGuides } from './Selectable.tsx';
import { computeBoxSnapDelta, computeUnionBox } from './stageGeometry.ts';

export type GroupDragOffset = {
  dxWorld: number;
  dyWorld: number;
};

export type MultiSelectionGroupBoxProps = {
  boxes: readonly Box[];
  transform: Transform;
  stageSize: Size;
  snapTargets?: readonly Box[];
  offset: GroupDragOffset | null;
  canMove: boolean;
  onOffsetChange: (offset: GroupDragOffset | null) => void;
  onSnapGuidesChange: (guides: SelectableSnapGuides | null) => void;
  onGestureActiveChange: (active: boolean) => void;
  onGestureConsumedClick: () => void;
  onMoveGroup?: (dxWorld: number, dyWorld: number, phase: SelectionGesturePhase) => void;
  registerCleanup: (cleanup: (() => void) | null) => void;
};

/**
 * Pure dumb presentation + pointer-drag bounding box for active multi-selections.
 * Uses the shared `computeBoxSnapDelta` / `computeUnionBox` geometry module and delegates
 * unmount cleanup to `ToolsLayer`'s audited DOM boundary (zero `useEffect` here).
 */
export function MultiSelectionGroupBox({
  boxes,
  transform,
  stageSize,
  snapTargets,
  offset,
  canMove,
  onOffsetChange,
  onSnapGuidesChange,
  onGestureActiveChange,
  onGestureConsumedClick,
  onMoveGroup,
  registerCleanup,
}: MultiSelectionGroupBoxProps) {
  if (boxes.length < 2) return null;
  const groupWorldBox = computeUnionBox(boxes);
  if (!groupWorldBox) return null;

  const dxW = offset?.dxWorld ?? 0;
  const dyW = offset?.dyWorld ?? 0;
  const left = (groupWorldBox.x + dxW) * transform.z + transform.x;
  const top = (groupWorldBox.y + dyW) * transform.z + transform.y;
  const width = groupWorldBox.width * transform.z;
  const height = groupWorldBox.height * transform.z;

  const handlePointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!canMove || !onMoveGroup || e.button !== 0 || e.pointerType === 'touch') return;
    // Allow Shift/Cmd/Ctrl+drag on the group box to initiate marquee selection instead of moving.
    if (e.shiftKey || e.metaKey || e.ctrlKey) return;
    e.stopPropagation();

    const startX = e.clientX;
    const startY = e.clientY;
    const z = Math.max(0.1, transform.z || 1);
    const snapBounds =
      stageSize.width > 0 && stageSize.height > 0
        ? { x: 0, y: 0, width: stageSize.width, height: stageSize.height }
        : null;
    let moved = false;
    let lastDxWorld = 0;
    let lastDyWorld = 0;

    const resetUi = () => {
      onOffsetChange(null);
      onSnapGuidesChange(null);
      onGestureActiveChange(false);
    };

    const onMove = (ev: PointerEvent) => {
      let dxScreen = ev.clientX - startX;
      let dyScreen = ev.clientY - startY;
      if (!moved && Math.hypot(dxScreen, dyScreen) < 3) return;
      if (!moved) {
        moved = true;
        onGestureConsumedClick();
        onGestureActiveChange(true);
        onMoveGroup(0, 0, 'start');
      }
      if (ev.shiftKey) {
        if (Math.abs(dxScreen) >= Math.abs(dyScreen)) dyScreen = 0;
        else dxScreen = 0;
      }
      const snapped = computeBoxSnapDelta({
        box: groupWorldBox,
        dxWorld: dxScreen / z,
        dyWorld: dyScreen / z,
        zoom: z,
        snapBounds,
        snapTargets,
        disableSnap: ev.altKey,
      });
      lastDxWorld = Math.round(snapped.dxWorld);
      lastDyWorld = Math.round(snapped.dyWorld);
      onSnapGuidesChange(
        snapped.guideX !== null || snapped.guideY !== null
          ? { x: snapped.guideX, y: snapped.guideY }
          : null,
      );
      onOffsetChange({ dxWorld: lastDxWorld, dyWorld: lastDyWorld });
      onMoveGroup(lastDxWorld, lastDyWorld, 'move');
    };

    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key !== 'Escape') return;
      ev.preventDefault();
      ev.stopPropagation();
      cleanup();
      resetUi();
      if (moved) {
        onGestureConsumedClick();
        onMoveGroup(0, 0, 'cancel');
      }
    };

    const onUp = () => {
      cleanup();
      resetUi();
      if (moved && (lastDxWorld !== 0 || lastDyWorld !== 0)) {
        onGestureConsumedClick();
        onMoveGroup(lastDxWorld, lastDyWorld, 'end');
      }
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      window.removeEventListener('keydown', onKeyDown, true);
      registerCleanup(null);
    };

    registerCleanup(cleanup);
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
    window.addEventListener('keydown', onKeyDown, true);
  };

  const pillText = offset
    ? `${offset.dxWorld >= 0 ? '+' : ''}${offset.dxWorld}, ${offset.dyWorld >= 0 ? '+' : ''}${offset.dyWorld}`
    : `${boxes.length} selected`;

  return (
    <div
      data-testid="multi-selection-group-box"
      onPointerDown={handlePointerDown}
      style={{
        position: 'absolute',
        left: `${left}px`,
        top: `${top}px`,
        width: `${width}px`,
        height: `${height}px`,
        border: offset
          ? '1.5px solid rgba(96, 149, 255, 0.95)'
          : '1px dashed rgba(96, 149, 255, 0.72)',
        background: offset ? 'rgba(96, 149, 255, 0.06)' : 'transparent',
        borderRadius: 4,
        pointerEvents: canMove ? 'auto' : 'none',
        cursor: canMove ? (offset ? 'grabbing' : 'grab') : 'default',
        zIndex: 14,
      }}
    >
      <span
        style={{
          position: 'absolute',
          top: -22,
          right: 0,
          padding: '1px 7px',
          borderRadius: 999,
          background: '#3b82f6',
          color: '#ffffff',
          fontSize: 'var(--dw-textMicro, 11px)',
          fontWeight: 600,
          letterSpacing: '0.02em',
          whiteSpace: 'nowrap',
          pointerEvents: 'none',
          boxShadow: '0 2px 8px rgba(0,0,0,0.35)',
        }}
      >
        {pillText}
      </span>
    </div>
  );
}
