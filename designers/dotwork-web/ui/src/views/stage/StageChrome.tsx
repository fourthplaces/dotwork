import { useEffect, useState } from 'react';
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

export type HistoryStepItem = {
  id: string;
  label: string;
  by: 'user' | 'ai';
};

export type StageChromeProps = {
  playing: boolean;
  placingComment: boolean;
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
  onTogglePlay: () => void;
  onResetSim?: () => void;
  onToggleCommentMode: () => void;
  onOpenDoodle: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onScrubHistory: (cursor: number) => void;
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

        <div className="dw-toolbar" role="toolbar" aria-label="Canvas tools" data-testid="stage-toolbar">
          <button
            type="button"
            className="dw-tool-btn"
            title={props.playing ? 'Pause (Space)' : 'Play (Space)'}
            aria-label={props.playing ? 'Pause' : 'Play'}
            onClick={props.onTogglePlay}
          >
            {props.playing ? <IconPause /> : <IconPlay />}
          </button>

          {props.onResetSim ? (
            <button
              type="button"
              className="dw-tool-btn"
              title="Reset simulation"
              aria-label="Reset simulation"
              data-testid="transport-reset-sim"
              onClick={props.onResetSim}
            >
              <span className="dw-reset-glyph" aria-hidden="true">↺</span>
            </button>
          ) : null}

          <span className="dw-tool-sep" aria-hidden="true" />

          <button
            type="button"
            className={`dw-tool-btn${props.placingComment ? ' dw-tool-btn--active' : ''}`}
            title="Comment pin"
            aria-label="Comment pin"
            aria-pressed={props.placingComment}
            onClick={props.onToggleCommentMode}
          >
            <IconComment />
          </button>
          <button
            type="button"
            className="dw-tool-btn"
            title="Doodle"
            aria-label="Doodle"
            onClick={props.onOpenDoodle}
          >
            <IconPencil />
          </button>

          {total > 0 || props.canUndoOverride !== undefined || props.canRedoOverride !== undefined ? (
            <>
              <span className="dw-tool-sep" aria-hidden="true" />
              <button
                type="button"
                className="dw-tool-btn"
                title="Undo (⌘Z)"
                aria-label="Undo"
                data-testid="history-undo"
                disabled={props.canUndoOverride !== undefined ? !props.canUndoOverride : cursor <= 0}
                onClick={() => {
                  setReplaying(false);
                  props.onUndo();
                }}
              >
                <IconUndo />
              </button>
              <button
                type="button"
                className="dw-tool-btn"
                title="Redo (⇧⌘Z)"
                aria-label="Redo"
                data-testid="history-redo"
                disabled={props.canRedoOverride !== undefined ? !props.canRedoOverride : cursor >= total}
                onClick={() => {
                  setReplaying(false);
                  props.onRedo();
                }}
              >
                <IconRedo />
              </button>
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

          <span className="dw-tool-sep" aria-hidden="true" />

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
              <span className="dw-tool-sep dw-telemetry-meta" aria-hidden="true" />
              <span className="dw-tool-meta dw-telemetry-meta">
                {props.fps > 0 ? `${props.fps} fps · ` : ''}
                {dotsLabel}
              </span>
            </>
          ) : null}
        </div>
      </div>
    </>
  );
}
