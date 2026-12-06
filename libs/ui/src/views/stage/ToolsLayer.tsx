import { useEffect, useRef, useState } from 'react';
import type { MouseEvent as ReactMouseEvent } from 'react';
import type { Box, Point, Size, Transform } from '@dotwork/stage-protocol';
import { Selectable, type SelectableAccentColor } from './Selectable.tsx';
import { CanvasPinComposer, CanvasPinMarker } from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';
import { PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';

export type StagePinItem = {
  id: string;
  index: number;
  x: number;
  y: number;
  /** Infinite-canvas world coordinates (when present, overrides normalized `x`/`y` * `stageSize`). */
  worldX?: number;
  worldY?: number;
  orphaned?: boolean;
  claimedBy?: string | null;
  active: boolean;
  label: string;
};

export type StageDraftPin = {
  x: number;
  y: number;
  worldX?: number;
  worldY?: number;
  entityName: string | null;
};

export type ToolsLayerProps = {
  stageSize: Size;
  transform: Transform;
  placingComment: boolean;
  selected: { id: string; label: string; box: Box } | null;
  highlighted: { id: string; label: string; box: Box } | null;
  peerSelections?: Array<{
    id: string;
    label: string;
    box: Box;
    accentColor?: SelectableAccentColor;
  }>;
  pins: StagePinItem[];
  draftPin: StageDraftPin | null;
  onCanvasClick: (point: Point, altKey: boolean) => void;
  onMoveSelected?: (
    dxScreen: number,
    dyScreen: number,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  onResizeSelected?: (
    scaleRatio: number,
    phase: 'start' | 'move' | 'end',
    coalesceKey: string,
  ) => void;
  onNudgeSelected?: (dxNorm: number, dyNorm: number) => void;
  onPinClick: (pinId: string) => void;
  onDraftPinSubmit: (text: string, isRule: boolean) => void;
  onDraftPinDismiss: () => void;
};

export function ToolsLayer(props: ToolsLayerProps) {
  const [pinText, setPinText] = useState('');
  const pinInputRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    if (!props.draftPin) return;
    const id = requestAnimationFrame(() => {
      pinInputRef.current?.focus();
    });
    return () => cancelAnimationFrame(id);
  }, [props.draftPin]);

  const handleClick = (ev: ReactMouseEvent<HTMLDivElement>) => {
    const rect = ev.currentTarget.getBoundingClientRect();
    props.onCanvasClick(
      { x: ev.clientX - rect.left, y: ev.clientY - rect.top },
      ev.altKey,
    );
  };

  return (
    <div
      className={`dw-tools-layer${props.placingComment ? ' dw-tools-layer--comment' : ''}`}
      data-testid="tools-layer"
      onClick={handleClick}
    >
      {props.highlighted ? (
        <Selectable
          label={props.highlighted.label}
          box={props.highlighted.box}
          transform={props.transform}
          variant="hover"
        />
      ) : null}

      {(props.peerSelections ?? []).map((peer) => (
        <Selectable
          key={peer.id}
          label={peer.label}
          box={peer.box}
          transform={props.transform}
          variant="peer"
          accentColor={peer.accentColor}
        />
      ))}

      {props.selected ? (
        <Selectable
          label={props.selected.label}
          box={props.selected.box}
          transform={props.transform}
          variant="selected"
          interactive={!props.placingComment && Boolean(props.onMoveSelected || props.onResizeSelected)}
          onDragMove={props.onMoveSelected}
          onResize={props.onResizeSelected}
          onNudge={props.onNudgeSelected}
        />
      ) : null}

      {props.pins.map((pin) => {
        const px =
          pin.worldX != null
            ? pin.worldX * props.transform.z + props.transform.x
            : pin.x * props.stageSize.width * props.transform.z + props.transform.x;
        const py =
          pin.worldY != null
            ? pin.worldY * props.transform.z + props.transform.y
            : pin.y * props.stageSize.height * props.transform.z + props.transform.y;
        const badgeTitle = [
          pin.label,
          pin.claimedBy ? `Claimed by ${pin.claimedBy}` : null,
          pin.orphaned ? '(orphaned anchor)' : null,
        ]
          .filter(Boolean)
          .join(' · ');
        return (
          <CanvasPinMarker
            key={pin.id}
            active={pin.active}
            claimed={Boolean(pin.claimedBy)}
            orphaned={Boolean(pin.orphaned)}
            style={{
              position: 'absolute',
              left: `${px}px`,
              top: `${py}px`,
              transform: 'translate(-50%, -50%)',
              pointerEvents: 'auto',
              zIndex: pin.active ? 22 : 18,
            }}
            root={{
              title: badgeTitle,
              onClick: (e) => {
                e.stopPropagation();
                props.onPinClick(pin.id);
              },
            }}
          >
            {pin.index}
          </CanvasPinMarker>
        );
      })}

      {props.draftPin ? (
        <CanvasPinComposer
          className="dw-pin-bubble"
          style={{
            position: 'absolute',
            left: `${
              props.draftPin.worldX != null
                ? props.draftPin.worldX * props.transform.z + props.transform.x
                : props.draftPin.x * props.stageSize.width * props.transform.z + props.transform.x
            }px`,
            top: `${
              props.draftPin.worldY != null
                ? props.draftPin.worldY * props.transform.z + props.transform.y
                : props.draftPin.y * props.stageSize.height * props.transform.z + props.transform.y
            }px`,
            transform: 'translate(10px, 10px)',
            pointerEvents: 'auto',
            zIndex: 28,
          }}
          root={{
            role: 'dialog',
            'aria-label': 'Canvas comment bubble',
            onClick: (e) => e.stopPropagation(),
          }}
          header={
            <>
              <span>{props.draftPin.entityName ? `Pin on ${props.draftPin.entityName}` : 'Canvas pin'}</span>
              <button type="button" aria-label="Dismiss comment bubble" onClick={props.onDraftPinDismiss}>✕</button>
            </>
          }
          body={
            <textarea
              ref={pinInputRef}
              autoFocus
              value={pinText}
              placeholder="Describe a note or change here…"
              onChange={(e) => setPinText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey && pinText.trim()) {
                  e.preventDefault();
                  props.onDraftPinSubmit(pinText.trim(), false);
                  setPinText('');
                }
              }}
            />
          }
          footer={
            <>
              <span style={{ fontSize: 10, color: 'var(--faint, var(--dw-muted))' }}>Enter to pin</span>
              <PillButton
                tone="primary"
                root={{
                  disabled: !pinText.trim(),
                  onClick: () => {
                    if (!pinText.trim()) return;
                    props.onDraftPinSubmit(pinText.trim(), false);
                    setPinText('');
                  },
                }}
              >
                Pin
              </PillButton>
            </>
          }
        />
      ) : null}
    </div>
  );
}
