import { useEffect, useRef, useState } from 'react';
import type {
  CanvasToolSpec,
  InspectorTokenSwatch,
  PlaytestTimelineSnapshot,
} from '@dotwork/stage-protocol';
import {
  IconComment,
  IconMinus,
  IconPencil,
  IconPlus,
} from '../../primitives/Icons.tsx';
import {
  StageToolbarPill,
  StageToolBtn,
  StageToolSep,
} from '../../studio-ui.dotproj/pc/stage-chrome.pc.tsx';
import { ColorPickerControl } from '../panels/ColorPickerControl.tsx';

export type HistoryStepItem = {
  id: string;
  label: string;
  by: 'user' | 'ai';
};

export type StageFilmstripFrame = {
  time: number;
  url: string;
};

export type StagePlaytestPill = {
  id: string;
  label: string;
  kind: 'cue' | 'variant' | 'scene';
  active?: boolean;
  flashing?: boolean;
};

export type StageChromeProps = {
  /** Selectively render only the stage loader overlay, only the bottom toolbar, or both (default). */
  renderOnly?: 'all' | 'loader' | 'toolbar';
  playing: boolean;
  placingComment: boolean;
  doodleActive?: boolean;
  doodleColor?: string;
  doodleTokenSwatches?: InspectorTokenSwatch[];
  hasDoodleStrokes?: boolean;
  doodleStrokeCount?: number;
  onDoodleColorChange?: (color: string) => void;
  onUndoDoodle?: () => void;
  onClearDoodles?: () => void;
  sketchingPath?: boolean;
  hasGesturePath?: boolean;
  filmstripFrames?: StageFilmstripFrame[];
  filmstripLoading?: boolean;
  zoom: number;
  fps: number;
  dotCount: number;
  loadingText: string;
  loadingDetail?: string;
  loadingProgress?: number | null;
  history: HistoryStepItem[];
  historyCursor: number;
  canUndoOverride?: boolean;
  canRedoOverride?: boolean;
  onTogglePlay?: () => void;
  onResetSim?: () => void;
  onToggleCommentMode: () => void;
  onToggleSketchPath?: () => void;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onClearFilmstrip?: () => void;
  onOpenDoodle: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onScrubHistory: (cursor: number) => void;
  /** Floating one-click state/marker/variant playtest pills (rendered when >= 2 items exist). */
  playtestPills?: StagePlaytestPill[];
  onSelectPlaytestPill?: (pill: StagePlaytestPill) => void;
  /** Target label shown inside the inline Direct AI prompt pill (e.g. selected layer name). */
  directPromptTargetLabel?: string | null;
  directPromptBusy?: boolean;
  directPromptFocusNonce?: number;
  onSubmitDirectPrompt?: (text: string) => void;
  /** Optional declarative canvas drawing/insertion tools provided by the active engine plugin. */
  canvasTools?: readonly CanvasToolSpec[];
  activeCanvasToolId?: string;
  onSelectCanvasTool?: (toolId: string) => void;
  /** Optional scrubbable timeline snapshot (shown when active engine declares `clockModel: 'scrubbable'`). */
  timeline?: PlaytestTimelineSnapshot | null;
  timelinePlaying?: boolean;
  onToggleTimelinePlay?: () => void;
  onSeekTimeline?: (timeSeconds: number) => void;
  onSelectTimelineMarker?: (markerId: string, timeSeconds: number) => void;
};

export function StageChrome(props: StageChromeProps) {
  const [elapsedSec, setElapsedSec] = useState(0);
  const [directOpen, setDirectOpen] = useState(false);
  const [directDraft, setDirectDraft] = useState('');
  const directInputRef = useRef<HTMLInputElement | null>(null);
  const lastFocusNonceRef = useRef(props.directPromptFocusNonce ?? 0);
  const prevDoodleCountRef = useRef(props.doodleStrokeCount ?? 0);
  const timelineDur = props.timeline?.durationSeconds ?? 0;
  const activeTimelineTime = props.timeline?.currentTimeSeconds ?? 0;

  useEffect(() => {
    const nextNonce = props.directPromptFocusNonce ?? 0;
    if (nextNonce > lastFocusNonceRef.current) {
      lastFocusNonceRef.current = nextNonce;
      setDirectOpen(true);
      setTimeout(() => directInputRef.current?.focus(), 0);
    }
  }, [props.directPromptFocusNonce]);

  // As soon as the user finishes sketching a doodle stroke, surface & focus the AI Director input
  // so sketching + typing an annotation feels like one continuous gesture (while pen stays active).
  useEffect(() => {
    const count = props.doodleStrokeCount ?? 0;
    if (props.doodleActive && count > prevDoodleCountRef.current && props.onSubmitDirectPrompt) {
      setDirectOpen(true);
      setTimeout(() => directInputRef.current?.focus(), 0);
    }
    prevDoodleCountRef.current = count;
  }, [props.doodleActive, props.doodleStrokeCount, props.onSubmitDirectPrompt]);

  // Global keyboard polish while the Morphing Island or Doodle pen is active:
  // - Escape collapses cleanly in one press when draft is empty (or exits pen first if draft has text).
  // - Mod+Z undoes the last doodle stroke when actively sketching with an empty prompt input.
  useEffect(() => {
    if (!directOpen && !props.doodleActive) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        e.stopImmediatePropagation?.();
        if (props.doodleActive && directDraft.trim().length > 0) {
          props.onOpenDoodle();
          return;
        }
        setDirectOpen(false);
        if (props.doodleActive) {
          props.onOpenDoodle();
        }
        return;
      }
      if (
        props.doodleActive &&
        props.onUndoDoodle &&
        (props.doodleStrokeCount ?? 0) > 0 &&
        (e.metaKey || e.ctrlKey) &&
        !e.shiftKey &&
        e.key.toLowerCase() === 'z' &&
        directDraft.length === 0
      ) {
        e.preventDefault();
        e.stopPropagation();
        props.onUndoDoodle();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [
    directOpen,
    directDraft,
    props.doodleActive,
    props.doodleStrokeCount,
    props.onOpenDoodle,
    props.onUndoDoodle,
  ]);

  const submitDirect = () => {
    const text = directDraft.trim();
    if (!text || !props.onSubmitDirectPrompt || props.directPromptBusy) return;
    props.onSubmitDirectPrompt(text);
    setDirectDraft('');
    setDirectOpen(false);
    if (props.doodleActive) {
      props.onOpenDoodle();
    }
  };

  const isLoading = Boolean(props.loadingText);
  useEffect(() => {
    if (!isLoading) {
      setElapsedSec(0);
      return;
    }
    setElapsedSec(0);
    const id = setInterval(() => {
      setElapsedSec((s) => s + 1);
    }, 1000);
    return () => clearInterval(id);
  }, [isLoading, props.loadingText]);

  const progressPct =
    typeof props.loadingProgress === 'number' && Number.isFinite(props.loadingProgress)
      ? Math.max(4, Math.min(100, Math.round(props.loadingProgress * 100)))
      : null;

  const dotsLabel =
    props.dotCount >= 1000 ? `${(props.dotCount / 1000).toFixed(1)}k` : String(props.dotCount);
  const zoomPct = `${Math.round(props.zoom * 100)}%`;

  const renderMode = props.renderOnly ?? 'all';
  const showLoader = renderMode !== 'toolbar';
  const showToolbar = renderMode !== 'loader';

  return (
    <>
      {showLoader && isLoading ? (
        <div
          className="dw-loader-overlay"
          role="status"
          aria-live="polite"
          data-testid="stage-loader"
        >
          <div className="dw-loader-card">
            <div className="dw-loader-head">
              <svg className="dw-loader-orbit" viewBox="0 0 36 36" aria-hidden="true">
                <circle className="dw-loader-ring-bg" cx="18" cy="18" r="14" />
                <circle className="dw-loader-ring-arc" cx="18" cy="18" r="14" />
                <circle className="dw-loader-core" cx="18" cy="18" r="3" />
              </svg>
              <div className="dw-loader-copy">
                <div className="dw-loader-title-row">
                  <span className="dw-loader-title">{props.loadingText}</span>
                  {progressPct !== null ? (
                    <span className="dw-loader-pct">{progressPct}%</span>
                  ) : elapsedSec >= 2 ? (
                    <span className="dw-loader-pct">{elapsedSec}s</span>
                  ) : null}
                </div>
                {props.loadingDetail ? (
                  <div className="dw-loader-detail">{props.loadingDetail}</div>
                ) : null}
              </div>
            </div>
            <div className="dw-loader-track" aria-hidden="true">
              {progressPct !== null ? (
                <div className="dw-loader-fill" style={{ width: `${progressPct}%` }} />
              ) : (
                <div className="dw-loader-fill dw-loader-fill--indeterminate" />
              )}
            </div>
          </div>
        </div>
      ) : null}

      {showToolbar ? (
      <div className="dw-stage-bottom">
        {props.filmstripFrames && props.filmstripFrames.length > 0 ? (
          <div className="dw-filmstrip-popover" data-testid="stage-filmstrip-popover">
            <div className="dw-filmstrip-popover-head">
              <span className="dw-filmstrip-popover-title">Motion Filmstrip · click or hover to scrub</span>
              <div style={{ display: 'inline-flex', gap: 6, alignItems: 'center' }}>
                {props.onCaptureFilmstrip ? (
                  <button
                    type="button"
                    className="dw-filmstrip-action"
                    disabled={props.filmstripLoading}
                    onClick={props.onCaptureFilmstrip}
                  >
                    {props.filmstripLoading ? 'Capturing…' : 'Refresh'}
                  </button>
                ) : null}
                {props.onClearFilmstrip ? (
                  <button
                    type="button"
                    className="dw-filmstrip-action"
                    onClick={props.onClearFilmstrip}
                  >
                    Close
                  </button>
                ) : null}
              </div>
            </div>
            <div className="dw-filmstrip-grid">
              {props.filmstripFrames.map((frame) => (
                <button
                  key={frame.time}
                  type="button"
                  className="dw-filmstrip-tile"
                  title={`Seek to ${frame.time.toFixed(2)}s`}
                  onMouseEnter={() => props.onScrubFilmstripTime?.(frame.time)}
                  onClick={() => props.onScrubFilmstripTime?.(frame.time)}
                >
                  <img src={frame.url} alt={`Frame at ${frame.time.toFixed(2)}s`} />
                  <span className="dw-filmstrip-time">{frame.time.toFixed(1)}s</span>
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {props.placingComment ? (
          <div
            className="dw-pin-mode-pill"
            role="status"
            data-testid="stage-pin-mode-pill"
            onPointerDown={(e) => e.stopPropagation()}
          >
            <IconComment />
            <span>Click anywhere on canvas to drop a pin</span>
            <button
              type="button"
              className="dw-pin-mode-cancel"
              title="Exit pin mode (Esc)"
              aria-label="Exit pin mode"
              onClick={props.onToggleCommentMode}
            >
              ✕
            </button>
          </div>
        ) : (directOpen || props.doodleActive) && props.onSubmitDirectPrompt ? (
          <form
            className="dw-morph-island"
            data-testid="stage-direct-prompt"
            onPointerDown={(e) => e.stopPropagation()}
            onSubmit={(e) => {
              e.preventDefault();
              submitDirect();
            }}
          >
            <div className="dw-morph-island-top">
              <div className="dw-morph-island-chips">
                <span className="dw-direct-chip" title="Current AI target">
                  <span className="dw-direct-spark" aria-hidden="true">✦</span>
                  <span>{props.directPromptTargetLabel || 'Canvas'}</span>
                </span>
                {props.hasDoodleStrokes && (props.doodleStrokeCount ?? 0) > 0 ? (
                  <span className="dw-morph-doodle-chip">
                    <span
                      className="dw-morph-doodle-swatch"
                      style={{ background: props.doodleColor || '#f472b6' }}
                    />
                    <span>
                      {props.doodleStrokeCount} {props.doodleStrokeCount === 1 ? 'doodle' : 'doodles'}
                    </span>
                    {props.onUndoDoodle ? (
                      <button
                        type="button"
                        className="dw-direct-chip-clear"
                        data-testid="doodle-undo-btn"
                        title="Undo last stroke (⌘Z)"
                        aria-label="Undo last doodle stroke"
                        onClick={(e) => {
                          e.stopPropagation();
                          props.onUndoDoodle?.();
                        }}
                      >
                        ↩
                      </button>
                    ) : null}
                    {props.onClearDoodles ? (
                      <button
                        type="button"
                        className="dw-direct-chip-clear"
                        data-testid="doodle-clear-btn"
                        title="Clear all doodles"
                        aria-label="Clear doodles"
                        onClick={(e) => {
                          e.stopPropagation();
                          props.onClearDoodles?.();
                        }}
                      >
                        ×
                      </button>
                    ) : null}
                  </span>
                ) : null}
              </div>

              <div className="dw-morph-island-right">
                {props.doodleActive && props.onDoodleColorChange ? (
                  <div
                    className="dw-morph-inks"
                    data-testid="doodle-color-fan"
                    role="group"
                    aria-label="Doodle ink colors"
                  >
                    {[
                      { hex: '#6ee7b7', label: 'Emerald ink' },
                      { hex: '#7dd3fc', label: 'Sky ink' },
                      { hex: '#fcd34d', label: 'Amber ink' },
                      { hex: '#f472b6', label: 'Rose ink' },
                      { hex: '#f8fafc', label: 'Chalk ink' },
                    ].map((sw) => {
                      const selected =
                        (props.doodleColor || '#6ee7b7').toLowerCase() === sw.hex.toLowerCase();
                      return (
                        <button
                          key={sw.hex}
                          type="button"
                          className={`dw-ink-dot${selected ? ' dw-ink-dot--selected' : ''}`}
                          title={sw.label}
                          aria-label={sw.label}
                          aria-pressed={selected}
                          style={{ background: sw.hex }}
                          onClick={() => props.onDoodleColorChange?.(sw.hex)}
                        />
                      );
                    })}
                    <ColorPickerControl
                      targetId={null}
                      placement="top"
                      control={{
                        kind: 'color',
                        id: 'doodle-ink',
                        label: 'Doodle ink',
                        value: props.doodleColor || '#6ee7b7',
                        allowGradient: false,
                        tokenSwatches:
                          props.doodleTokenSwatches && props.doodleTokenSwatches.length > 0
                            ? props.doodleTokenSwatches
                            : undefined,
                        swatches: ['#6ee7b7', '#7dd3fc', '#fcd34d', '#f472b6', '#f8fafc'],
                      }}
                      onChange={(_targetId, _controlId, nextColor) => {
                        props.onDoodleColorChange?.(nextColor);
                      }}
                      renderTrigger={({ open, toggle }) => (
                        <button
                          type="button"
                          className={`dw-ink-dot dw-ink-dot--rainbow${open ? ' dw-ink-dot--selected' : ''}`}
                          title="Custom doodle color"
                          aria-label="Custom doodle color"
                          aria-expanded={open}
                          aria-haspopup="dialog"
                          data-testid="doodle-custom-color-trigger"
                          onClick={(e) => {
                            e.stopPropagation();
                            toggle(e.currentTarget);
                          }}
                        />
                      )}
                    />
                  </div>
                ) : null}
                <button
                  type="button"
                  className="dw-morph-close"
                  title="Collapse bar (Esc)"
                  aria-label="Collapse bar"
                  onClick={() => {
                    setDirectOpen(false);
                    if (props.doodleActive) props.onOpenDoodle();
                  }}
                >
                  {props.doodleActive ? 'Done' : 'Esc'}
                </button>
              </div>
            </div>

            <div className="dw-morph-island-main">
              <input
                ref={directInputRef}
                type="text"
                className="dw-direct-input"
                value={directDraft}
                disabled={props.directPromptBusy}
                placeholder={
                  props.hasDoodleStrokes
                    ? props.directPromptTargetLabel
                      ? `Annotate your doodle for "${props.directPromptTargetLabel}"…`
                      : 'Annotate your doodle…'
                    : props.directPromptTargetLabel
                      ? `Direct "${props.directPromptTargetLabel}"…`
                      : 'Direct this canvas…'
                }
                aria-label="Direct selection with AI"
                data-testid="stage-direct-input"
                onChange={(e) => setDirectDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') {
                    e.stopPropagation();
                    setDirectOpen(false);
                    if (props.doodleActive) props.onOpenDoodle();
                  }
                }}
              />
              <button
                type="button"
                className={`dw-direct-pin-btn${props.doodleActive ? ' dw-direct-pin-btn--active' : ''}`}
                style={props.doodleActive && props.doodleColor ? { color: props.doodleColor } : undefined}
                title={props.doodleActive ? 'Stop sketching' : 'Sketch on canvas for AI'}
                aria-label="Sketch on canvas"
                aria-pressed={Boolean(props.doodleActive)}
                data-testid="stage-direct-doodle-btn"
                onClick={props.onOpenDoodle}
              >
                <IconPencil />
              </button>
              <button
                type="button"
                className="dw-direct-pin-btn"
                title="Drop a spatial pin on canvas (C)"
                aria-label="Drop comment pin"
                data-testid="stage-direct-pin-btn"
                onClick={() => {
                  setDirectOpen(false);
                  if (props.doodleActive) props.onOpenDoodle();
                  props.onToggleCommentMode();
                }}
              >
                <IconComment />
              </button>
              <button
                type="submit"
                className="dw-direct-send"
                disabled={props.directPromptBusy || !directDraft.trim()}
                title="Send to AI Designer (Enter)"
                data-testid="stage-direct-submit"
              >
                {props.directPromptBusy ? '…' : '↵'}
              </button>
            </div>
          </form>
        ) : (
        <>
        {props.timeline && props.onSeekTimeline && timelineDur > 0 ? (
          <div
            className="dw-timeline-pill"
            role="group"
            aria-label="Timeline transport"
            data-testid="stage-timeline-pill"
            onPointerDown={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              className={`dw-timeline-play${props.timelinePlaying ? ' dw-timeline-play--active' : ''}`}
              title={props.timelinePlaying ? 'Pause playback' : 'Play timeline'}
              aria-label={props.timelinePlaying ? 'Pause' : 'Play'}
              aria-pressed={Boolean(props.timelinePlaying)}
              data-testid="timeline-play-toggle"
              onClick={props.onToggleTimelinePlay}
            >
              {props.timelinePlaying ? '❚❚' : '▶'}
            </button>
            <div className="dw-timeline-track-wrap">
              <input
                type="range"
                className="dw-timeline-scrubber"
                aria-label="Scrub timeline"
                data-testid="timeline-scrubber"
                min={0}
                max={timelineDur}
                step={Math.max(0.005, timelineDur / 240)}
                value={Math.max(0, Math.min(timelineDur, activeTimelineTime))}
                onChange={(e) => {
                  const next = Number(e.target.value);
                  if (!Number.isFinite(next)) return;
                  props.onSeekTimeline?.(next);
                }}
              />
              {(props.timeline.markers ?? []).map((marker) => {
                const pct = Math.max(0, Math.min(100, (marker.timeSeconds / timelineDur) * 100));
                return (
                  <button
                    key={marker.id}
                    type="button"
                    className={`dw-timeline-tick${marker.active ? ' dw-timeline-tick--active' : ''}`}
                    style={{ left: `${pct}%` }}
                    title={`${marker.label} (${marker.timeSeconds.toFixed(2)}s)`}
                    aria-label={`Jump to marker ${marker.label}`}
                    data-testid={`timeline-marker-${marker.id}`}
                    onClick={() => {
                      if (props.onSelectTimelineMarker) {
                        props.onSelectTimelineMarker(marker.id, marker.timeSeconds);
                      } else {
                        props.onSeekTimeline?.(marker.timeSeconds);
                      }
                    }}
                  />
                );
              })}
            </div>
            <span className="dw-timeline-readout" data-testid="timeline-readout">
              {props.timeline.fps
                ? `f${Math.round(activeTimelineTime * props.timeline.fps)}/${Math.round(timelineDur * props.timeline.fps)}`
                : `${activeTimelineTime.toFixed(2)}s / ${timelineDur.toFixed(2)}s`}
            </span>
          </div>
        ) : null}
        <StageToolbarPill
          root={{ role: 'toolbar', 'aria-label': 'Canvas tools', 'data-testid': 'stage-toolbar' }}
        >
          {props.canvasTools && props.canvasTools.length > 1 && props.onSelectCanvasTool ? (
            <>
              {props.canvasTools.map((tool) => {
                const isActive = tool.id === props.activeCanvasToolId;
                const badge = tool.shortcut || tool.label.slice(0, 1).toUpperCase();
                return (
                  <StageToolBtn
                    key={tool.id}
                    active={isActive}
                    root={{
                      title: tool.shortcut ? `${tool.label} (${tool.shortcut})` : tool.label,
                      'aria-label': tool.label,
                      'aria-pressed': isActive,
                      'data-testid': `canvas-tool-${tool.id}`,
                      onClick: () => props.onSelectCanvasTool?.(tool.id),
                    }}
                  >
                    <span style={{ fontSize: '11px', fontWeight: 600, letterSpacing: '0.02em' }}>
                      {badge}
                    </span>
                  </StageToolBtn>
                );
              })}
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}
          {props.onResetSim ? (
            <>
              <StageToolBtn
                root={{
                  title: 'Reset simulation',
                  'aria-label': 'Reset simulation',
                  'data-testid': 'transport-reset-sim',
                  onClick: props.onResetSim,
                }}
              >
                <span className="dw-reset-glyph" aria-hidden="true">↺</span>
              </StageToolBtn>
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}
          {props.onSubmitDirectPrompt ? (
            <button
              type="button"
              className="dw-morph-trigger"
              title={
                props.directPromptTargetLabel
                  ? `Direct "${props.directPromptTargetLabel}" with AI (⌘J)`
                  : 'Direct with AI (⌘J)'
              }
              aria-label="Direct with AI"
              data-testid="stage-direct-toggle"
              onClick={() => {
                setDirectOpen(true);
                setTimeout(() => directInputRef.current?.focus(), 0);
              }}
            >
              <span className="dw-direct-spark" aria-hidden="true">✦</span>
              {props.hasDoodleStrokes && (props.doodleStrokeCount ?? 0) > 0 ? (
                <span
                  className="dw-morph-trigger-dot"
                  data-testid="stage-doodle-badge"
                  aria-hidden="true"
                  style={{ background: props.doodleColor || '#f472b6' }}
                />
              ) : null}
            </button>
          ) : (
            <StageToolBtn
              active={props.placingComment}
              root={{
                title: 'Comment pin',
                'aria-label': 'Comment pin',
                'aria-pressed': props.placingComment,
                onClick: props.onToggleCommentMode,
              }}
            >
              <IconComment />
            </StageToolBtn>
          )}

          <StageToolSep root={{ 'aria-hidden': true }} />

          <div className="dw-zoom-group" role="group" aria-label="Zoom">
            <button
              type="button"
              className="dw-zoom-step"
              title="Zoom out (⌘-)"
              data-testid="zoom-out"
              onClick={props.onZoomOut}
            >
              <IconMinus />
            </button>
            <button
              type="button"
              className="dw-zoom-pct"
              title="Reset zoom (⌘0)"
              data-testid="zoom-pct"
              onClick={props.onZoomReset}
            >
              {zoomPct}
            </button>
            <button
              type="button"
              className="dw-zoom-step"
              title="Zoom in (⌘+)"
              data-testid="zoom-in"
              onClick={props.onZoomIn}
            >
              <IconPlus />
            </button>
          </div>

          {props.dotCount > 0 ? (
            <>
              <StageToolSep className="dw-telemetry-meta" root={{ 'aria-hidden': true }} />
              <span className="dw-tool-meta dw-telemetry-meta">
                {props.fps > 0 ? `${props.fps} fps · ` : ''}
                {dotsLabel}
              </span>
            </>
          ) : null}
        </StageToolbarPill>
        </>
        )}
      </div>
      ) : null}
    </>
  );
}
