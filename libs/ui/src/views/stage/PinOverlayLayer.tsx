import { useState } from 'react';
import type { Box, Size, Transform } from '@dotwork/stage-protocol';
import {
  CanvasPinActivityPill,
  CanvasPinComposer,
  CanvasPinMarker,
} from '../../studio-ui.dotproj/pc/chat-room.pc.tsx';
import { PillButton } from '../../studio-ui.dotproj/pc/modals.pc.tsx';
import {
  ThreadView,
  type ThreadViewActivePeer,
  type ThreadViewEntry,
} from '../room/ThreadView.tsx';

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
  /** Live participant/AI activity label projected onto this stage pin (triggers pulsing ring + floating pill). */
  activityLabel?: string | null;
  replyCount?: number;
  resolved?: boolean;
  entries?: ThreadViewEntry[];
  activePeers?: ThreadViewActivePeer[];
  seenBy?: string[];
  active: boolean;
  label: string;
  /** Human-readable attached element / entity name shown in the comment popover header. */
  entityName?: string | null;
};

export type StageDraftPin = {
  x: number;
  y: number;
  worldX?: number;
  worldY?: number;
  entityName: string | null;
  targetBox?: Box | null;
};

export type PinOverlayLayerProps = {
  stageSize: Size;
  transform: Transform;
  pins: StagePinItem[];
  draftPin: StageDraftPin | null;
  selectedTargetLabel?: string | null;
  activeSketchCount?: number;
  doodleColor?: string;
  onPinClick: (pinId: string) => void;
  onPinReply?: (pinId: string, text: string) => void;
  onPinToggleResolve?: (pinId: string, nextResolved: boolean) => void;
  onPinClose?: () => void;
  onPinCancelActive?: (pinId: string) => void;
  onPinRevertTx?: (txId: string, txGroupId?: string | null) => void;
  onPinTypingChange?: (pinId: string, typing: boolean) => void;
  onPinAnswerPrompt?: (
    entryId: string,
    promptId: string,
    answer: { selectedIds?: string[]; value?: number | null; note?: string | null },
  ) => void;
  onPinSelectGallery?: (entryId: string, galleryId: string, itemId: string) => void;
  onPinReact?: (entryId: string, emoji: string) => void;
  onPinUploadFile?: (pinId: string, file: File) => void;
  resolveBlobUrl?: (sha256: string) => string;
  onDraftPinSubmit: (text: string, isRule: boolean) => void;
  onDraftPinDismiss: () => void;
};

/**
 * Pure canvas overlay for anchored comment pins, thread popovers, and the draft pin composer.
 */
export function PinOverlayLayer(props: PinOverlayLayerProps) {
  const [pinText, setPinText] = useState('');

  return (
    <>
      {props.pins.map((pin) => {
        const px =
          pin.worldX != null
            ? pin.worldX * props.transform.z + props.transform.x
            : pin.x * props.stageSize.width * props.transform.z + props.transform.x;
        const py =
          pin.worldY != null
            ? pin.worldY * props.transform.z + props.transform.y
            : pin.y * props.stageSize.height * props.transform.z + props.transform.y;
        const isWorking = Boolean(pin.activityLabel);
        const hasReplies = Boolean(pin.replyCount && pin.replyCount > 0);
        const badgeTitle = [
          pin.label,
          pin.activityLabel ? pin.activityLabel : pin.claimedBy ? `Claimed by ${pin.claimedBy}` : null,
          hasReplies ? `${pin.replyCount} ${pin.replyCount === 1 ? 'reply' : 'replies'}` : null,
          pin.orphaned ? '(orphaned anchor)' : null,
        ]
          .filter(Boolean)
          .join(' · ');
        return (
          <div key={pin.id}>
            <CanvasPinMarker
              active={pin.active}
              claimed={Boolean(pin.claimedBy)}
              working={isWorking}
              responded={hasReplies}
              orphaned={Boolean(pin.orphaned)}
              style={{
                position: 'absolute',
                left: `${px}px`,
                top: `${py}px`,
                transform: 'translate(-50%, -50%)',
                pointerEvents: 'auto',
                zIndex: pin.active ? 26 : isWorking ? 22 : 18,
              }}
              root={{
                'data-testid': `stage-pin-marker-${pin.id}`,
                title: badgeTitle,
                onPointerDown: (e) => e.stopPropagation(),
                onClick: (e) => {
                  e.stopPropagation();
                  props.onPinClick(pin.id);
                },
              }}
            >
              {pin.index}
            </CanvasPinMarker>

            {!pin.active && pin.activityLabel ? (
              <CanvasPinActivityPill
                style={{
                  position: 'absolute',
                  left: `${px + 18}px`,
                  top: `${py}px`,
                  transform: 'translateY(-50%)',
                  zIndex: 23,
                }}
                root={{
                  'data-testid': `stage-pin-activity-${pin.id}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    props.onPinClick(pin.id);
                  },
                }}
              >
                {pin.activityLabel}
              </CanvasPinActivityPill>
            ) : null}

            {pin.active ? (
              <CanvasPinComposer
                responded={hasReplies || isWorking}
                className="dw-pin-popover"
                style={{
                  position: 'absolute',
                  left: `${px + 14}px`,
                  top: `${py + 14}px`,
                  width: 316,
                  pointerEvents: 'auto',
                  zIndex: 30,
                }}
                root={{
                  role: 'dialog',
                  'data-testid': `stage-pin-popover-${pin.id}`,
                  'aria-label': `Comment thread ${pin.index}`,
                  onClick: (e) => e.stopPropagation(),
                  onPointerDown: (e) => e.stopPropagation(),
                }}
                header={
                  <>
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                      <span>
                        Comment #{pin.index}
                        {pin.orphaned ? ' · detached' : ''}
                      </span>
                      {pin.entityName ? (
                        <span
                          data-testid={`stage-pin-target-chip-${pin.id}`}
                          style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            padding: '1px 6px',
                            borderRadius: 999,
                            background: 'rgba(110, 231, 183, 0.14)',
                            border: '1px solid rgba(110, 231, 183, 0.3)',
                            color: '#a7f3d0',
                            fontSize: 10,
                            fontWeight: 550,
                            maxWidth: 150,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          ◇ {pin.entityName}
                        </span>
                      ) : null}
                    </span>
                    <button
                      type="button"
                      aria-label="Close comment thread"
                      onClick={(e) => {
                        e.stopPropagation();
                        props.onPinClose?.();
                      }}
                    >
                      ✕
                    </button>
                  </>
                }
                body={
                  <ThreadView
                    variant="popover"
                    threadId={pin.id}
                    rootText={pin.label}
                    entries={pin.entries ?? []}
                    activePeers={pin.activePeers ?? []}
                    claimedBy={pin.claimedBy}
                    workingLabel={pin.activityLabel}
                    resolved={pin.resolved}
                    onReply={(text) => props.onPinReply?.(pin.id, text)}
                    onTypingChange={
                      props.onPinTypingChange
                        ? (typing) => props.onPinTypingChange?.(pin.id, typing)
                        : undefined
                    }
                    onToggleResolve={
                      props.onPinToggleResolve
                        ? () => props.onPinToggleResolve?.(pin.id, !pin.resolved)
                        : undefined
                    }
                    onCancelActive={
                      props.onPinCancelActive ? () => props.onPinCancelActive?.(pin.id) : undefined
                    }
                    onRevertTx={props.onPinRevertTx}
                    onQuickReply={(prompt) => props.onPinReply?.(pin.id, prompt)}
                    resolveBlobUrl={props.resolveBlobUrl}
                    onAnswerPrompt={props.onPinAnswerPrompt}
                    onSelectGallery={props.onPinSelectGallery}
                    onReact={props.onPinReact}
                    seenBy={pin.seenBy}
                    onUploadFile={
                      props.onPinUploadFile
                        ? (file) => props.onPinUploadFile?.(pin.id, file)
                        : undefined
                    }
                    onClose={props.onPinClose}
                  />
                }
                footer={null}
              />
            ) : null}
          </div>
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
            onPointerDown: (e) => e.stopPropagation(),
          }}
          header={
            <>
              <span>
                {props.draftPin.entityName ? `Pin on ${props.draftPin.entityName}` : 'Canvas pin'}
              </span>
              <button
                type="button"
                aria-label="Dismiss comment bubble"
                onClick={props.onDraftPinDismiss}
              >
                ✕
              </button>
            </>
          }
          body={
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              {(props.draftPin.entityName || props.selectedTargetLabel || (props.activeSketchCount ?? 0) > 0) ? (
                <div
                  data-testid="pin-context-chips"
                  style={{
                    display: 'flex',
                    flexWrap: 'wrap',
                    alignItems: 'center',
                    gap: 5,
                    fontSize: 10.5,
                    color: 'var(--dw-prose, #cbd5e1)',
                  }}
                >
                  {(props.draftPin.entityName || props.selectedTargetLabel) ? (
                    <span
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 4,
                        padding: '2px 7px',
                        borderRadius: 999,
                        background: 'rgba(110, 231, 183, 0.12)',
                        border: '1px solid rgba(110, 231, 183, 0.28)',
                        color: '#a7f3d0',
                        fontWeight: 550,
                      }}
                    >
                      ◇ {props.draftPin.entityName || props.selectedTargetLabel}
                    </span>
                  ) : null}
                  {(props.activeSketchCount ?? 0) > 0 ? (
                    <span
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 4,
                        padding: '2px 7px',
                        borderRadius: 999,
                        background: 'rgba(255, 255, 255, 0.06)',
                        border: '1px solid rgba(255, 255, 255, 0.14)',
                        color: 'var(--dw-prose, #e2e8f0)',
                        fontWeight: 500,
                      }}
                    >
                      <span
                        aria-hidden="true"
                        style={{
                          width: 6,
                          height: 6,
                          borderRadius: '999px',
                          background: props.doodleColor || '#f472b6',
                        }}
                      />
                      {props.activeSketchCount}{' '}
                      {props.activeSketchCount === 1 ? 'sketch stroke' : 'sketch strokes'}
                    </span>
                  ) : null}
                </div>
              ) : null}
              <textarea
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
            </div>
          }
          footer={
            <>
              <span style={{ fontSize: 10, color: 'var(--dw-faint, var(--dw-muted))' }}>
                Enter to pin
              </span>
              <PillButton
                tone="primary"
                root={{
                  disabled: !pinText.trim(),
                  onPointerDown: (e) => e.stopPropagation(),
                  onClick: (e) => {
                    e.stopPropagation();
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
    </>
  );
}
