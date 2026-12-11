import {
  IconChevronLeft,
  IconChevronRight,
  IconClose,
  IconHistory,
  IconPause,
  IconPlay,
} from '../../studio-ui.dotproj/pc/kit-icons.pc.tsx';
import {
  StageModeBtn,
  StageToolbarPill,
  StageToolSep,
} from '../../studio-ui.dotproj/pc/stage-chrome.pc.tsx';

export interface HistoryReelBeatItem {
  id: string;
  label: string;
  author: string;
  by: string;
  kind: string;
  rev: number;
  bookmarked?: boolean;
  visualMagnitude: number;
}

export interface HistoryTopBannerProps {
  activeRef: string;
  availableRefs: string[];
  onSelectRef: (refName: string) => void;
  elementScopeLabel?: string | null;
  onClearElementScope?: () => void;
  selectedTargetLabel?: string | null;
  onStartElementScope?: () => void;
  liveUpdatesBehind: number;
  onRefreshLive: () => void;
  placingComment?: boolean;
  onToggleCommentMode?: () => void;
  onExit: () => void;
}

/**
 * Morphing Top Bar pill shown while Stage-Native History Mode is active.
 * Strictly zero-clock, zero-side-effects presentation component.
 */
export function HistoryTopBanner(props: HistoryTopBannerProps) {
  const hasMultipleRefs = props.availableRefs.length > 1;
  return (
    <StageToolbarPill
      root={{
        role: 'region',
        'aria-label': 'History mode',
        'data-testid': 'history-top-banner',
        className: 'dw-top-bar-pill dw-top-mode-bar dw-history-top-bar',
        style: { position: 'relative', zIndex: 36 },
      }}
    >
      <span className="dw-history-mode-badge">
        <span className="dw-history-mode-dot" aria-hidden="true" />
        <IconHistory size="xs" />
        <span>History Mode</span>
      </span>

      {hasMultipleRefs ? (
        <>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <label className="dw-history-ref-wrap" title="Switch DAG Take">
            <span className="dw-history-ref-prefix">Take</span>
            <select
              className="dw-history-ref-select"
              data-testid="history-ref-select"
              aria-label="Active history take"
              value={props.activeRef}
              onChange={(e) => props.onSelectRef(e.target.value)}
            >
              {props.availableRefs.map((refName) => (
                <option key={refName} value={refName}>
                  {refName}
                </option>
              ))}
            </select>
          </label>
        </>
      ) : null}

      {props.elementScopeLabel ? (
        <>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <span className="dw-history-scope-chip" data-testid="history-element-scope-chip">
            <span>Element: {props.elementScopeLabel}</span>
            {props.onClearElementScope ? (
              <button
                type="button"
                className="dw-history-scope-clear"
                aria-label="Exit element time machine"
                onClick={props.onClearElementScope}
              >
                <IconClose size="xs" />
              </button>
            ) : null}
          </span>
        </>
      ) : props.selectedTargetLabel && props.onStartElementScope ? (
        <>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <StageModeBtn
            root={{
              'data-testid': 'history-element-scope-btn',
              title: `Scrub timeline for only "${props.selectedTargetLabel}"`,
              onClick: props.onStartElementScope,
            }}
          >
            Isolate: {props.selectedTargetLabel}
          </StageModeBtn>
        </>
      ) : null}

      {props.liveUpdatesBehind > 0 ? (
        <>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <button
            type="button"
            className="dw-history-live-behind-btn"
            data-testid="history-live-behind-btn"
            title="Live workspace updated while scrubbing — click to refresh timeline"
            onClick={props.onRefreshLive}
          >
            Live +{props.liveUpdatesBehind}
          </button>
        </>
      ) : null}

      {props.onToggleCommentMode ? (
        <>
          <StageToolSep root={{ 'aria-hidden': true }} />
          <StageModeBtn
            active={Boolean(props.placingComment)}
            root={{
              'data-testid': 'history-comment-btn',
              'aria-pressed': Boolean(props.placingComment),
              title: 'Drop a comment pin on this frame',
              onClick: props.onToggleCommentMode,
            }}
          >
            Comment
          </StageModeBtn>
        </>
      ) : null}

      <StageToolSep root={{ 'aria-hidden': true }} />
      <StageModeBtn
        active
        root={{
          'data-testid': 'history-exit-btn',
          title: 'Return to live committed stage (Esc)',
          onClick: props.onExit,
        }}
      >
        Exit
      </StageModeBtn>
    </StageToolbarPill>
  );
}

export type HistoryReelPlaybackSpeed = 0.5 | 1 | 2 | 5 | 10;

export interface HistoryReelBarProps {
  beats: HistoryReelBeatItem[];
  playheadIndex: number;
  liveBeatId: string | null;
  activeRef: string;
  playing: boolean;
  playbackSpeed: HistoryReelPlaybackSpeed;
  blinkCommitted: boolean;
  loading: boolean;
  preparing: boolean;
  elementScopeActive: boolean;
  changedCount: number;
  error?: string | null;
  onSeek: (index: number) => void;
  onTogglePlay: () => void;
  onSetSpeed: (speed: HistoryReelPlaybackSpeed) => void;
  onToggleBlinkCommitted: () => void;
  onToggleBookmark: () => void;
  onPrepareCommit: () => void;
}

const SPEEDS: ReadonlyArray<HistoryReelPlaybackSpeed> = [0.5, 1, 2, 5, 10];
const MAX_VISIBLE_TICKS = 96;

interface ScrubberTickBucket {
  key: string;
  seekIndex: number;
  heightPct: number;
  isCurrent: boolean;
  isLive: boolean;
  bookmarked: boolean;
  title: string;
}

function buildScrubberTicks(
  beats: readonly HistoryReelBeatItem[],
  clampedIdx: number,
  liveBeatId: string | null,
): ScrubberTickBucket[] {
  const total = beats.length;
  if (total === 0) return [];
  let maxMag = 1;
  for (let i = 0; i < total; i += 1) {
    const m = beats[i]!.visualMagnitude;
    if (m > maxMag) maxMag = m;
  }
  if (total <= MAX_VISIBLE_TICKS) {
    return beats.map((b, i) => ({
      key: b.id,
      seekIndex: i,
      heightPct: Math.max(22, Math.min(100, Math.round((Math.max(0, b.visualMagnitude) / maxMag) * 100))),
      isCurrent: i === clampedIdx,
      isLive: b.id === liveBeatId,
      bookmarked: Boolean(b.bookmarked),
      title: `${i + 1}. ${b.label} (${b.author})`,
    }));
  }
  // Downsample 100–10,000+ beat timelines into a crisp 96-bar histogram while keeping exact
  // playhead, live-tip, and bookmark highlights visible and click-seekable!
  const out: ScrubberTickBucket[] = [];
  for (let b = 0; b < MAX_VISIBLE_TICKS; b += 1) {
    const start = Math.floor((b * total) / MAX_VISIBLE_TICKS);
    const end = Math.max(start + 1, Math.floor(((b + 1) * total) / MAX_VISIBLE_TICKS));
    let bucketMag = 0;
    let isCurrent = false;
    let isLive = false;
    let bookmarked = false;
    let repIdx = start;
    for (let i = start; i < end && i < total; i += 1) {
      const item = beats[i]!;
      if (item.visualMagnitude >= bucketMag) {
        bucketMag = item.visualMagnitude;
        repIdx = i;
      }
      if (i === clampedIdx) isCurrent = true;
      if (item.id === liveBeatId) isLive = true;
      if (item.bookmarked) {
        bookmarked = true;
        repIdx = i;
      }
    }
    const rep = beats[repIdx]!;
    out.push({
      key: `bucket-${b}-${start}`,
      seekIndex: isCurrent ? clampedIdx : repIdx,
      heightPct: Math.max(22, Math.min(100, Math.round((Math.max(0, bucketMag) / maxMag) * 100))),
      isCurrent,
      isLive,
      bookmarked,
      title:
        end - start > 1
          ? `Beats ${start + 1}–${Math.min(end, total)} · ${rep.label}`
          : `${repIdx + 1}. ${rep.label} (${rep.author})`,
    });
  }
  return out;
}

/**
 * Expanding bottom Change Reel bar replacing the normal Stage dock while History Mode is active.
 * Strictly zero-clock, zero-side-effects presentation component.
 */
export function HistoryReelBar(props: HistoryReelBarProps) {
  const total = props.beats.length;
  const clampedIdx = total > 0 ? Math.max(0, Math.min(total - 1, props.playheadIndex)) : 0;
  const activeBeat = total > 0 ? props.beats[clampedIdx] ?? null : null;
  const isAtLiveMainTip =
    !props.elementScopeActive &&
    props.activeRef === 'main' &&
    activeBeat !== null &&
    activeBeat.id === props.liveBeatId;

  const ticks = buildScrubberTicks(props.beats, clampedIdx, props.liveBeatId);

  const cycleSpeed = () => {
    const idx = SPEEDS.indexOf(props.playbackSpeed);
    const next = SPEEDS[(idx + 1) % SPEEDS.length] ?? 1;
    props.onSetSpeed(next);
  };

  return (
    <div
      className="dw-history-reel-dock"
      role="region"
      aria-label="Change reel scrubber"
      data-testid="history-reel-bar"
      onPointerDown={(e) => e.stopPropagation()}
    >
      {props.error ? (
        <div className="dw-history-reel-error" role="alert">
          {props.error}
        </div>
      ) : null}

      <div className="dw-history-reel-meta">
        <div className="dw-history-reel-beat-info">
          <span className="dw-history-reel-counter" data-testid="history-reel-counter">
            {total > 0 ? `${clampedIdx + 1} / ${total}` : '0 / 0'}
          </span>
          <span className="dw-history-reel-label" title={activeBeat?.label ?? ''}>
            {props.loading
              ? 'Loading change reel…'
              : activeBeat
                ? activeBeat.label
                : 'No revisions yet'}
          </span>
          {activeBeat ? (
            <span className="dw-history-reel-author">
              {activeBeat.author}
              {activeBeat.id === props.liveBeatId ? ' · live' : ''}
            </span>
          ) : null}
          {props.changedCount > 0 && !props.blinkCommitted ? (
            <span className="dw-history-reel-spotlight-pill">
              {props.changedCount} changed
            </span>
          ) : null}
        </div>

        <div className="dw-history-reel-right-actions">
          <button
            type="button"
            className={`dw-history-chip-btn${activeBeat?.bookmarked ? ' dw-history-chip-btn--starred' : ''}`}
            data-testid="history-bookmark-btn"
            disabled={!activeBeat || props.loading}
            title={activeBeat?.bookmarked ? 'Remove bookmark' : 'Bookmark this revision'}
            onClick={props.onToggleBookmark}
          >
            {activeBeat?.bookmarked ? '★' : '☆'}
          </button>

          <button
            type="button"
            className={`dw-history-chip-btn${props.blinkCommitted ? ' dw-history-chip-btn--active' : ''}`}
            data-testid="history-blink-btn"
            disabled={total === 0 || props.loading}
            title="Toggle between this historical draft and live committed state"
            onClick={props.onToggleBlinkCommitted}
          >
            {props.blinkCommitted ? 'Viewing Live' : 'Compare Live'}
          </button>

          <button
            type="button"
            className="dw-history-commit-btn"
            data-testid="history-prepare-commit-btn"
            disabled={props.loading || props.preparing || !activeBeat || isAtLiveMainTip}
            title={
              isAtLiveMainTip
                ? 'Already at live committed state'
                : 'Inspect blast radius and commit this state onto live'
            }
            onClick={props.onPrepareCommit}
          >
            {props.preparing
              ? 'Preparing…'
              : props.elementScopeActive
                ? 'Prepare Element Commit…'
                : 'Prepare Commit…'}
          </button>
        </div>
      </div>

      <div className="dw-history-reel-controls">
        <div className="dw-history-transport">
          <button
            type="button"
            className="dw-history-icon-btn"
            data-testid="history-step-prev"
            aria-label="Previous revision"
            disabled={clampedIdx <= 0 || props.loading}
            onClick={() => props.onSeek(clampedIdx - 1)}
          >
            <IconChevronLeft size="xs" />
          </button>
          <button
            type="button"
            className={`dw-history-play-btn${props.playing ? ' dw-history-play-btn--playing' : ''}`}
            data-testid="history-play-btn"
            aria-label={props.playing ? 'Pause change reel' : 'Play change reel'}
            disabled={total <= 1 || props.loading}
            onClick={props.onTogglePlay}
          >
            {props.playing ? <IconPause size="xs" /> : <IconPlay size="xs" />}
          </button>
          <button
            type="button"
            className="dw-history-icon-btn"
            data-testid="history-step-next"
            aria-label="Next revision"
            disabled={clampedIdx >= total - 1 || props.loading}
            onClick={() => props.onSeek(clampedIdx + 1)}
          >
            <IconChevronRight size="xs" />
          </button>
          <button
            type="button"
            className="dw-history-speed-btn"
            data-testid="history-speed-btn"
            title="Cycle playback speed"
            disabled={total <= 1}
            onClick={cycleSpeed}
          >
            {props.playbackSpeed}×
          </button>
        </div>

        <div className="dw-history-scrubber-wrap">
          <div className="dw-history-ticks" aria-hidden="true">
            {ticks.map((t) => (
              <button
                key={t.key}
                type="button"
                tabIndex={-1}
                className={`dw-history-tick${t.isCurrent ? ' dw-history-tick--active' : ''}${t.bookmarked ? ' dw-history-tick--bookmarked' : ''}${t.isLive ? ' dw-history-tick--live' : ''}`}
                style={{ height: `${t.heightPct}%` }}
                title={t.title}
                onClick={() => props.onSeek(t.seekIndex)}
              />
            ))}
          </div>
          <input
            type="range"
            className="dw-history-range"
            data-testid="history-reel-slider"
            aria-label="Scrub revision timeline"
            min={0}
            max={Math.max(0, total - 1)}
            step={1}
            value={clampedIdx}
            disabled={total <= 1 || props.loading}
            onChange={(e) => props.onSeek(Number(e.target.value))}
          />
        </div>
      </div>
    </div>
  );
}
