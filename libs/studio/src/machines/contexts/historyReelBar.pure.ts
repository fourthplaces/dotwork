import { defineHistoryReelBarPure, type HrbTickView } from './historyReelBar.gen.ts';
import type { HistoryReelBeatItem, HistoryReelPlaybackSpeed } from '@dotwork/ui';

const SPEEDS: ReadonlyArray<HistoryReelPlaybackSpeed> = Object.freeze([0.5, 1, 2, 5, 10]);
const MAX_VISIBLE_TICKS = 96;

function buildTicks(
  beats: readonly HistoryReelBeatItem[],
  clampedIdx: number,
  liveBeatId: string | null,
): HrbTickView[] {
  const total = beats.length;
  if (total === 0) return [];
  let maxMag = 1;
  for (let i = 0; i < total; i += 1) {
    const m = beats[i]!.visualMagnitude;
    if (m > maxMag) maxMag = m;
  }
  if (total <= MAX_VISIBLE_TICKS) {
    return beats.map((b, i) => ({
      id: b.id,
      seekIndex: i,
      heightPct: Math.max(22, Math.min(100, Math.round((Math.max(0, b.visualMagnitude) / maxMag) * 100))),
      titleText: `${i + 1}. ${b.label} (${b.author})`,
      current: i === clampedIdx,
      bookmarked: Boolean(b.bookmarked),
      live: b.id === liveBeatId,
    }));
  }
  const out: HrbTickView[] = [];
  for (let b = 0; b < MAX_VISIBLE_TICKS; b += 1) {
    const start = Math.floor((b * total) / MAX_VISIBLE_TICKS);
    const end = Math.max(start + 1, Math.floor(((b + 1) * total) / MAX_VISIBLE_TICKS));
    let bucketMag = 0;
    let current = false;
    let live = false;
    let bookmarked = false;
    let repIdx = start;
    for (let i = start; i < end && i < total; i += 1) {
      const item = beats[i]!;
      if (item.visualMagnitude >= bucketMag) {
        bucketMag = item.visualMagnitude;
        repIdx = i;
      }
      if (i === clampedIdx) current = true;
      if (item.id === liveBeatId) live = true;
      if (item.bookmarked) {
        bookmarked = true;
        repIdx = i;
      }
    }
    const rep = beats[repIdx]!;
    out.push({
      id: `bucket-${b}-${start}`,
      seekIndex: current ? clampedIdx : repIdx,
      heightPct: Math.max(22, Math.min(100, Math.round((Math.max(0, bucketMag) / maxMag) * 100))),
      titleText:
        end - start > 1
          ? `Beats ${start + 1}–${Math.min(end, total)} · ${rep.label}`
          : `${repIdx + 1}. ${rep.label} (${rep.author})`,
      current,
      bookmarked,
      live,
    });
  }
  return out;
}

export const historyReelBarPure = defineHistoryReelBarPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.beats = ev.beats;
        data.playheadIndex = ev.playheadIndex;
        data.liveBeatId = ev.liveBeatId;
        data.activeRef = ev.activeRef;
        data.playing = ev.playing;
        data.playbackSpeed = ev.playbackSpeed;
        data.blinkCommitted = ev.blinkCommitted;
        data.loading = ev.loading;
        data.preparing = ev.preparing;
        data.elementScopeActive = ev.elementScopeActive;
        data.changedCount = ev.changedCount;
        data.error = ev.error;
      },
      bookmarkClicked(_st, _ev, next) {
        return next.stay();
      },
      blinkClicked(_st, _ev, next) {
        return next.stay();
      },
      prepareClicked(_st, _ev, next) {
        return next.stay();
      },
      prevClicked(_st, _ev, next, data) {
        const total = data.beats.length;
        const clamped = total > 0 ? Math.max(0, Math.min(total - 1, data.playheadIndex)) : 0;
        data.emitIndex = Math.max(0, clamped - 1);
        return next.stay();
      },
      playToggled(_st, _ev, next) {
        return next.stay();
      },
      nextClicked(_st, _ev, next, data) {
        const total = data.beats.length;
        const clamped = total > 0 ? Math.max(0, Math.min(total - 1, data.playheadIndex)) : 0;
        data.emitIndex = total > 0 ? Math.min(total - 1, clamped + 1) : 0;
        return next.stay();
      },
      speedCycled(_st, _ev, next, data) {
        const idx = SPEEDS.indexOf(data.playbackSpeed as HistoryReelPlaybackSpeed);
        data.emitSpeed = SPEEDS[(idx + 1) % SPEEDS.length] ?? 1;
        return next.stay();
      },
      tickClicked(_st, ev, next, data) {
        const total = data.beats.length;
        data.emitIndex = total > 0 ? Math.max(0, Math.min(total - 1, Math.round(ev.seekIndex))) : 0;
        return next.stay();
      },
      sliderChanged(_st, ev, next, data) {
        const total = data.beats.length;
        const parsed = Number(ev.value);
        data.emitIndex =
          total > 0 && Number.isFinite(parsed)
            ? Math.max(0, Math.min(total - 1, Math.round(parsed)))
            : data.playheadIndex;
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const total = data.beats.length;
      const clampedIdx = total > 0 ? Math.max(0, Math.min(total - 1, data.playheadIndex)) : 0;
      const activeBeat = total > 0 ? data.beats[clampedIdx] ?? null : null;
      const isAtLiveMainTip =
        !data.elementScopeActive &&
        data.activeRef === 'main' &&
        activeBeat !== null &&
        activeBeat.id === data.liveBeatId;
      return {
        errorText: data.error ?? '',
        counterText: total > 0 ? `${clampedIdx + 1} / ${total}` : '0 / 0',
        beatLabel: data.loading
          ? 'Loading change reel…'
          : activeBeat
            ? activeBeat.label
            : 'No revisions yet',
        authorText: activeBeat
          ? `${activeBeat.author}${activeBeat.id === data.liveBeatId ? ' · live' : ''}`
          : '',
        changedText: data.changedCount > 0 ? `${data.changedCount} changed` : '',
        bookmarkGlyph: activeBeat?.bookmarked ? '★' : '☆',
        bookmarkTitle: activeBeat?.bookmarked ? 'Remove bookmark' : 'Bookmark this revision',
        blinkLabel: data.blinkCommitted ? 'Viewing Live' : 'Compare Live',
        prepareLabel: data.preparing
          ? 'Preparing…'
          : data.elementScopeActive
            ? 'Prepare Element Commit…'
            : 'Prepare Commit…',
        prepareTitle: isAtLiveMainTip
          ? 'Already at live committed state'
          : 'Inspect blast radius and commit this state onto live',
        speedText: `${data.playbackSpeed}×`,
        sliderMax: String(Math.max(0, total - 1)),
        sliderValue: String(clampedIdx),
        hasError: Boolean(data.error),
        hasActiveBeat: activeBeat !== null,
        hasChanged: data.changedCount > 0 && !data.blinkCommitted,
        bookmarked: Boolean(activeBeat?.bookmarked),
        blinkCommitted: data.blinkCommitted,
        playing: data.playing,
        disableBookmark: !activeBeat || data.loading,
        disableBlink: total === 0 || data.loading,
        disablePrepare: data.loading || data.preparing || !activeBeat || isAtLiveMainTip,
        disablePrev: clampedIdx <= 0 || data.loading,
        disablePlay: total <= 1 || data.loading,
        disableNext: clampedIdx >= total - 1 || data.loading,
        disableSpeed: total <= 1,
        disableSlider: total <= 1 || data.loading,
        ticks: buildTicks(data.beats, clampedIdx, data.liveBeatId),
      };
    },
  },
});
