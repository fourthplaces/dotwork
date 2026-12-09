// Pure, dumb visual overlay for spatial in-canvas Attention beacons (halo + caption pill)
// and off-screen edge arrows. Floating bars (tour stepper, nudges, back breadcrumb) live
// inside the unified Top Bar (`StageTopBar`) so no loose bars collide with the bottom dock.
// Zero state, zero effects, zero clocks — all CSS lives in `libs/ui/src/styles/stage.css`.

import type { CSSProperties } from 'react';

export type AttentionHaloSpec = {
  x: number;
  y: number;
  width: number;
  height: number;
  authorName: string;
  authorColor: string;
  label: string;
  hiddenGhost?: boolean;
  instanceIndex: number;
  instanceCount: number;
};

export type AttentionEdgeArrowSpec = {
  x: number;
  y: number;
  angleDeg: number;
  authorName: string;
  authorColor: string;
  label: string;
};

export type AttentionTourSpec = {
  index: number;
  total: number;
  label: string;
};

export type AttentionNudgeSpec = {
  peerId: string;
  authorName: string;
  authorColor: string;
  targetLabel: string;
};

export type AttentionOverlayProps = {
  halo?: AttentionHaloSpec | null;
  edgeArrow?: AttentionEdgeArrowSpec | null;
  tour?: AttentionTourSpec | null;
  nudge?: AttentionNudgeSpec | null;
  backLabel?: string | null;
  onCenterBeacon?: () => void;
  onCycleInstance?: (delta: number) => void;
  onDismissBeacon?: () => void;
  onBeaconHover?: (hovering: boolean) => void;
  onStepTour?: (delta: number) => void;
  onAcceptNudge?: () => void;
  onDismissNudge?: () => void;
  onMutePeer?: (peerId: string) => void;
  onRestoreBack?: () => void;
};

export function AttentionOverlay(props: AttentionOverlayProps) {
  const {
    halo,
    edgeArrow,
    onCenterBeacon,
    onCycleInstance,
    onDismissBeacon,
    onBeaconHover,
  } = props;

  if (!edgeArrow && !halo) return null;

  return (
    <>
      {edgeArrow ? (
        <button
          type="button"
          className="dw-attention-edge-arrow"
          data-testid="attention-edge-arrow"
          style={
            {
              left: edgeArrow.x,
              top: edgeArrow.y,
              '--dw-attention-accent': edgeArrow.authorColor,
            } as CSSProperties
          }
          onClick={() => onCenterBeacon?.()}
        >
          <span
            style={{
              display: 'inline-block',
              transform: `rotate(${edgeArrow.angleDeg}deg)`,
            }}
          >
            ▶
          </span>
          <span>
            {edgeArrow.authorName} · {edgeArrow.label}
          </span>
        </button>
      ) : halo ? (
        <div
          className={`dw-attention-halo${halo.hiddenGhost ? ' dw-attention-halo--ghost' : ''}`}
          data-testid="attention-canvas-beacon"
          style={
            {
              left: halo.x - 4,
              top: halo.y - 4,
              width: halo.width + 8,
              height: halo.height + 8,
              '--dw-attention-accent': halo.authorColor,
              '--dw-attention-glow': `${halo.authorColor}66`,
            } as CSSProperties
          }
        >
          <div
            className="dw-attention-caption-pill"
            data-testid="attention-caption-pill"
            onMouseEnter={() => onBeaconHover?.(true)}
            onMouseLeave={() => onBeaconHover?.(false)}
          >
            <span className="dw-attention-caption-dot" />
            <span>
              <strong>{halo.authorName}</strong> · {halo.label}
            </span>
            {halo.instanceCount > 1 ? (
              <button
                type="button"
                className="dw-attention-mini-btn"
                data-testid="attention-next-instance-btn"
                onClick={() => onCycleInstance?.(1)}
              >
                {halo.instanceIndex + 1}/{halo.instanceCount} ›
              </button>
            ) : null}
            <button
              type="button"
              className="dw-attention-mini-btn"
              aria-label="Dismiss pointer"
              onClick={() => onDismissBeacon?.()}
            >
              ×
            </button>
          </div>
        </div>
      ) : null}
    </>
  );
}
