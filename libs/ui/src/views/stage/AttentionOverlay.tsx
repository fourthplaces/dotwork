// Pure, dumb visual overlay for Spatial Attention beacons, off-screen edge arrows,
// multi-stop guided tour steppers (`1 / N`), quiet nudges, and `<- Back` breadcrumbs.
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
    tour,
    nudge,
    backLabel,
    onCenterBeacon,
    onCycleInstance,
    onDismissBeacon,
    onBeaconHover,
    onStepTour,
    onAcceptNudge,
    onDismissNudge,
    onMutePeer,
    onRestoreBack,
  } = props;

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

      {tour ? (
        <div
          className="dw-attention-floating-bar"
          role="region"
          aria-label="Guided walkthrough"
          data-testid="attention-tour-bar"
          onMouseEnter={() => onBeaconHover?.(true)}
          onMouseLeave={() => onBeaconHover?.(false)}
        >
          <span>
            <strong>
              {tour.index + 1} / {tour.total}
            </strong>{' '}
            · {tour.label}
          </span>
          <button
            type="button"
            className="dw-attention-mini-btn"
            data-testid="attention-tour-prev"
            onClick={() => onStepTour?.(-1)}
          >
            ‹ Prev
          </button>
          <button
            type="button"
            className="dw-attention-mini-btn"
            data-testid="attention-tour-next"
            onClick={() => onStepTour?.(1)}
          >
            Next ›
          </button>
          <button
            type="button"
            className="dw-attention-mini-btn"
            data-testid="attention-tour-done"
            onClick={() => onDismissBeacon?.()}
          >
            Done
          </button>
        </div>
      ) : nudge ? (
        <div
          className="dw-attention-floating-bar"
          role="status"
          data-testid="attention-nudge-pill"
          style={{ borderColor: nudge.authorColor }}
        >
          <span
            className="dw-attention-caption-dot"
            style={{ background: nudge.authorColor }}
          />
          <span>
            <strong>{nudge.authorName}</strong> pointed at {nudge.targetLabel}
          </span>
          <button
            type="button"
            className="dw-attention-mini-btn"
            data-testid="attention-nudge-show-btn"
            onClick={() => onAcceptNudge?.()}
          >
            Show
          </button>
          <button
            type="button"
            className="dw-attention-mini-btn"
            data-testid="attention-nudge-mute-btn"
            title={`Mute steering from ${nudge.authorName}`}
            onClick={() => onMutePeer?.(nudge.peerId)}
          >
            Mute
          </button>
          <button
            type="button"
            className="dw-attention-mini-btn"
            aria-label="Dismiss nudge"
            onClick={() => onDismissNudge?.()}
          >
            ×
          </button>
        </div>
      ) : backLabel ? (
        <div
          className="dw-attention-floating-bar"
          role="navigation"
          aria-label="Return to previous view"
          data-testid="attention-back-breadcrumb"
        >
          <button
            type="button"
            className="dw-attention-mini-btn"
            data-testid="attention-back-btn"
            title="Return to previous view (Alt+[)"
            onClick={() => onRestoreBack?.()}
          >
            ← Back to {backLabel}
          </button>
        </div>
      ) : null}
    </>
  );
}
