import { useEffect, useState } from 'react';
import type { CanvasToolSpec } from '@dotwork/stage-protocol';
import {
  IconComment,
  IconMinus,
  IconPause,
  IconPencil,
  IconPlay,
  IconPlus,
  IconRedo,
  IconUndo,
} from '../../primitives/Icons.tsx';
import {
  StageToolbarPill,
  StageToolBtn,
  StageToolSep,
} from '../../studio-ui.dotproj/pc/stage-chrome.pc.tsx';

export type HistoryStepItem = {
  id: string;
  label: string;
  by: 'user' | 'ai';
};

export type StageFilmstripFrame = {
  time: number;
  url: string;
};

export type StageChromeProps = {
  playing: boolean;
  placingComment: boolean;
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
  /** Declarative engine-owned canvas tools for the active editing scope (`scopeStack` top). */
  canvasTools?: readonly CanvasToolSpec[];
  activeCanvasToolId?: string;
  onSelectCanvasTool?: (toolId: string) => void;
};

export function StageChrome(props: StageChromeProps) {
  const [historyOpen, setHistoryOpen] = useState(false);
  const [replaying, setReplaying] = useState(false);
  const [elapsedSec, setElapsedSec] = useState(0);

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
  const total = props.history.length;
  const cursor = Math.max(0, Math.min(total, props.historyCursor));

  useEffect(() => {
    if (total === 0) {
      setHistoryOpen(false);
      setReplaying(false);
    }
  }, [total]);

  useEffect(() => {
    if (!replaying || total === 0) return;
    if (cursor >= total) {
      setReplaying(false);
      return;
    }
    const id = setTimeout(() => {
      props.onScrubHistory(cursor + 1);
    }, 650);
    return () => clearTimeout(id);
  }, [replaying, cursor, total, props.onScrubHistory]);

  const toggleReplay = () => {
    if (replaying) {
      setReplaying(false);
      return;
    }
    if (cursor >= total) {
      props.onScrubHistory(0);
    }
    setReplaying(true);
  };

  return (
    <>
      {isLoading ? (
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

        {historyOpen && total > 0 ? (
          <div className="dw-history-popover" data-testid="history-popover">
            <div className="dw-history-head">
              <button
                type="button"
                className="dw-tool-btn dw-tool-btn--xs"
                title={replaying ? 'Stop playback' : 'Play changes'}
                onClick={toggleReplay}
              >
                {replaying ? <IconPause /> : <IconPlay />}
              </button>
              <input
                type="range"
                className="dw-history-slider"
                min={0}
                max={total}
                step={1}
                value={cursor}
                aria-label="Scrub history"
                onChange={(e) => {
                  setReplaying(false);
                  props.onScrubHistory(Number(e.target.value));
                }}
              />
              <span className="dw-history-count">
                {cursor}/{total}
              </span>
            </div>
            <div className="dw-history-list">
              <button
                type="button"
                className={`dw-history-row${cursor === 0 ? ' dw-history-row--active' : ''}`}
                onClick={() => {
                  setReplaying(false);
                  props.onScrubHistory(0);
                }}
              >
                <span className="dw-history-idx">0</span>
                <span className="dw-history-lbl">Original</span>
              </button>
              {props.history.map((item, i) => {
                const step = i + 1;
                const active = cursor === step;
                const future = step > cursor;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={`dw-history-row${active ? ' dw-history-row--active' : ''}${future ? ' dw-history-row--future' : ''}`}
                    onClick={() => {
                      setReplaying(false);
                      props.onScrubHistory(step);
                    }}
                  >
                    <span className="dw-history-idx">{step}</span>
                    <span className="dw-history-lbl">{item.label}</span>
                  </button>
                );
              })}
            </div>
          </div>
        ) : null}

        <StageToolbarPill
          root={{ role: 'toolbar', 'aria-label': 'Canvas tools', 'data-testid': 'stage-toolbar' }}
        >
          {props.onTogglePlay ? (
            <StageToolBtn
              root={{
                title: props.playing ? 'Pause (Space)' : 'Play (Space)',
                'aria-label': props.playing ? 'Pause' : 'Play',
                onClick: props.onTogglePlay,
              }}
            >
              {props.playing ? <IconPause /> : <IconPlay />}
            </StageToolBtn>
          ) : null}

          {props.onResetSim ? (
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
          ) : null}

          {props.onTogglePlay || props.onResetSim ? (
            <StageToolSep root={{ 'aria-hidden': true }} />
          ) : null}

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
          <StageToolBtn
            root={{
              title: 'Doodle',
              'aria-label': 'Doodle',
              onClick: props.onOpenDoodle,
            }}
          >
            <IconPencil />
          </StageToolBtn>
          {props.onToggleSketchPath ? (
            <StageToolBtn
              active={Boolean(props.sketchingPath || props.hasGesturePath)}
              root={{
                title: 'Sketch motion path for AI',
                'aria-label': 'Sketch motion path',
                'aria-pressed': Boolean(props.sketchingPath),
                'data-testid': 'stage-sketch-path-btn',
                onClick: props.onToggleSketchPath,
              }}
            >
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                <path
                  d="M2.5 12.5C4.5 6 7 3.5 9.5 6.5C11.2 8.5 12.5 6.5 13.5 3.5"
                  stroke="currentColor"
                  strokeWidth="1.5"
                  strokeLinecap="round"
                />
                <circle cx="2.5" cy="12.5" r="1.5" fill="currentColor" />
                <circle cx="13.5" cy="3.5" r="1.5" fill="currentColor" />
              </svg>
            </StageToolBtn>
          ) : null}
          {props.onCaptureFilmstrip ? (
            <StageToolBtn
              active={Boolean(props.filmstripFrames && props.filmstripFrames.length > 0)}
              disabled={Boolean(props.filmstripLoading)}
              root={{
                title: 'Capture & scrub motion filmstrip',
                'aria-label': 'Motion filmstrip',
                disabled: props.filmstripLoading,
                'data-testid': 'stage-filmstrip-btn',
                onClick: props.onCaptureFilmstrip,
              }}
            >
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                <rect x="2" y="3" width="12" height="10" rx="1.5" stroke="currentColor" strokeWidth="1.4" />
                <line x1="6" y1="3" x2="6" y2="13" stroke="currentColor" strokeWidth="1.2" />
                <line x1="10" y1="3" x2="10" y2="13" stroke="currentColor" strokeWidth="1.2" />
              </svg>
            </StageToolBtn>
          ) : null}

          {props.canvasTools && props.canvasTools.length > 0 ? (
            <>
              {props.canvasTools.map((tool) => {
                const isActive = (props.activeCanvasToolId ?? props.canvasTools![0]?.id) === tool.id;
                return (
                  <button
                    key={tool.id}
                    type="button"
                    className={`dw-zoom-pct${isActive ? ' dw-tool-btn--active' : ''}`}
                    title={tool.shortcut ? `${tool.label} (${tool.shortcut})` : tool.label}
                    data-testid={`canvas-tool-${tool.id}`}
                    onClick={() => props.onSelectCanvasTool?.(tool.id)}
                  >
                    {tool.label}
                  </button>
                );
              })}
              <StageToolSep root={{ 'aria-hidden': true }} />
            </>
          ) : null}

          {total > 0 || props.canUndoOverride !== undefined || props.canRedoOverride !== undefined ? (
            <>
              <StageToolSep root={{ 'aria-hidden': true }} />
              <StageToolBtn
                disabled={props.canUndoOverride !== undefined ? !props.canUndoOverride : cursor <= 0}
                root={{
                  title: 'Undo (⌘Z)',
                  'aria-label': 'Undo',
                  'data-testid': 'history-undo',
                  disabled: props.canUndoOverride !== undefined ? !props.canUndoOverride : cursor <= 0,
                  onClick: () => {
                    setReplaying(false);
                    props.onUndo();
                  },
                }}
              >
                <IconUndo />
              </StageToolBtn>
              <StageToolBtn
                disabled={props.canRedoOverride !== undefined ? !props.canRedoOverride : cursor >= total}
                root={{
                  title: 'Redo (⇧⌘Z)',
                  'aria-label': 'Redo',
                  'data-testid': 'history-redo',
                  disabled: props.canRedoOverride !== undefined ? !props.canRedoOverride : cursor >= total,
                  onClick: () => {
                    setReplaying(false);
                    props.onRedo();
                  },
                }}
              >
                <IconRedo />
              </StageToolBtn>
              {total > 0 ? (
                <button
                  type="button"
                  className={`dw-zoom-pct${historyOpen ? ' dw-tool-btn--active' : ''}`}
                  title="History"
                  data-testid="history-toggle"
                  onClick={() => setHistoryOpen((o) => !o)}
                >
                  {cursor}/{total}
                </button>
              ) : null}
            </>
          ) : null}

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
      </div>
    </>
  );
}
