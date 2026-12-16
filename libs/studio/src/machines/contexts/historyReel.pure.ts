import {
  defineHistoryReelPure,
  type HistoryReelReelData,
} from './historyReel.gen.ts';
import type { GraftStrategy, HistoryPlaybackSpeed, HistoryReelState } from './types.gen.ts';

const DEFAULT_STRATEGY: GraftStrategy = Object.freeze({ kind: 'detach', preserveHeadProps: true });

function parsePlaybackSpeed(raw: '0.5' | '1' | '2' | '5' | '10'): HistoryPlaybackSpeed {
  if (raw === '0.5') return 0.5;
  if (raw === '2') return 2;
  if (raw === '5') return 5;
  if (raw === '10') return 10;
  return 1;
}

function clampPlayhead(index: number, count: number): number {
  if (count <= 0) return 0;
  if (index < 0) return 0;
  if (index >= count) return count - 1;
  return index;
}

function stepDelayMs(speed: HistoryPlaybackSpeed, prevAtMs?: number, nextAtMs?: number): number {
  const baseMs = 360;
  if (typeof prevAtMs === 'number' && typeof nextAtMs === 'number' && nextAtMs > prevAtMs) {
    const clamped = Math.min(2000, Math.max(90, nextAtMs - prevAtMs));
    return Math.max(40, Math.round(clamped / speed));
  }
  return Math.max(40, Math.round(baseMs / speed));
}

function clearReelMemory(data: HistoryReelReelData, needsLiveHydrate: boolean): void {
  data.beats = [];
  data.timelineBeatIds = [];
  data.tape = null;
  data.playheadIndex = 0;
  data.prepared = null;
  data.changedVirtIds = [];
  data.liveUpdatesBehind = 0;
  data.blinkCommitted = false;
  data.elementScope = null;
  data.error = null;
  data.needsLiveHydrate = needsLiveHydrate;
}

function beginReload(
  data: HistoryReelReelData,
  ev: {
    readonly canvasPath: string | null;
    readonly refName: string | null;
    readonly elementScope: HistoryReelReelData['elementScope'];
  },
): void {
  data.canvasPath = ev.canvasPath;
  if (ev.refName !== null) data.activeRef = ev.refName;
  data.elementScope = ev.elementScope;
  data.prepared = null;
  data.liveUpdatesBehind = 0;
  data.blinkCommitted = false;
  data.error = null;
  data.needsLiveHydrate = false;
}

export const historyReelPure = defineHistoryReelPure({
  reel: {
    inactive: {
    enterRequested(_st, ev, next, data) {
      beginReload(data, ev);
      return next.loading();
    },
    liveUpdated() {},
    refsUpdated(_st, ev, data) {
      data.refs = ev.refs;
      if (ev.activeRef !== null) data.activeRef = ev.activeRef;
    },
    beatBookmarkToggled(_st, ev, data) {
      data.beats = data.beats.map((b) =>
        b.id === ev.beatId ? { ...b, bookmarked: ev.bookmarked } : b,
      );
    },
    speedSet(_st, ev, data) {
      data.playbackSpeed = ev.speed;
    },
    blinkToggled(_st, _ev, data) {
      data.blinkCommitted = !data.blinkCommitted;
    },
    prepareStrategySet(_st, ev, data) {
      data.prepareStrategy = ev.strategy;
    },
    errorReported(_st, ev, data) {
      data.error = ev.msg;
    },
    'hydrateLive.ok'(_st, _ev, data) {
      data.needsLiveHydrate = false;
    },
    'hydrateLive.fail'(_st, _ev, data) {
      data.needsLiveHydrate = false;
    },
  },

  loading: {
    'after:30s'(_st, _ev, next, data) {
      clearReelMemory(data, true);
      data.error = 'History load timed out.';
      return next.inactive();
    },
    exitRequested(_st, _ev, next, data) {
      clearReelMemory(data, true);
      return next.inactive();
    },
    enterRequested(_st, ev, next, data) {
      beginReload(data, ev);
      return next.loading();
    },
    refSelected(_st, ev, next, data) {
      data.activeRef = ev.refName;
      data.elementScope = null;
      data.prepared = null;
      data.liveUpdatesBehind = 0;
      data.error = null;
      return next.loading();
    },
    elementScopeSet(_st, ev, next, data) {
      data.elementScope = ev.scope;
      data.prepared = null;
      data.liveUpdatesBehind = 0;
      data.error = null;
      return next.loading();
    },
    speedSet(_st, ev, data) {
      data.playbackSpeed = ev.speed;
    },
    prepareStrategySet(_st, ev, data) {
      data.prepareStrategy = ev.strategy;
    },
    blinkToggled(_st, _ev, data) {
      data.blinkCommitted = !data.blinkCommitted;
    },
    liveUpdated(_st, _ev, data) {
      data.liveUpdatesBehind += 1;
    },
    refsUpdated(_st, ev, data) {
      data.refs = ev.refs;
      if (ev.activeRef !== null) data.activeRef = ev.activeRef;
    },
    beatBookmarkToggled(_st, ev, data) {
      data.beats = data.beats.map((b) =>
        b.id === ev.beatId ? { ...b, bookmarked: ev.bookmarked } : b,
      );
    },
    errorReported(_st, ev, data) {
      data.error = ev.msg;
    },
    'loadReel.ok'(_st, ev, next, data) {
      data.canvasPath = ev.canvasPath;
      data.beats = ev.beats;
      data.refs = ev.refs;
      data.activeRef = ev.activeRef;
      data.liveBeatId = ev.liveBeatId;
      data.timelineBeatIds = ev.timelineBeatIds;
      data.tape = ev.tape;
      data.playheadIndex = clampPlayhead(ev.playheadIndex, ev.timelineBeatIds.length);
      data.elementScope = ev.elementScope;
      data.blinkCommitted = false;
      data.changedVirtIds = [];
      data.prepared = null;
      data.error = null;
      data.liveUpdatesBehind = 0;
      data.needsLiveHydrate = false;
      return next['active.scrubbing']();
    },
    'loadReel.fail'(_st, ev, next, data) {
      clearReelMemory(data, false);
      data.error = ev.msg;
      return next.inactive();
    },
  },

  active: {
    liveUpdated(_st, _ev, data) {
      data.liveUpdatesBehind += 1;
    },
    refsUpdated(_st, ev, data) {
      data.refs = ev.refs;
      if (ev.activeRef !== null) data.activeRef = ev.activeRef;
    },
    beatBookmarkToggled(_st, ev, data) {
      data.beats = data.beats.map((b) =>
        b.id === ev.beatId ? { ...b, bookmarked: ev.bookmarked } : b,
      );
    },
    errorReported(_st, ev, data) {
      data.error = ev.msg;
    },
    'renderPlayhead.ok'(_st, ev, data) {
      data.changedVirtIds = ev.changedVirtIds;
    },
    'renderPlayhead.fail'(_st, ev, data) {
      data.error = ev.msg;
    },
  },

  'active.scrubbing': {
    exitRequested(_st, _ev, next, data) {
      clearReelMemory(data, true);
      return next.inactive();
    },
    enterRequested(_st, ev, next, data) {
      beginReload(data, ev);
      return next.loading();
    },
    refSelected(_st, ev, next, data) {
      data.activeRef = ev.refName;
      data.elementScope = null;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    elementScopeSet(_st, ev, next, data) {
      data.elementScope = ev.scope;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    playToggled(_st, _ev, next, data) {
      if (data.timelineBeatIds.length <= 1) return next.stay();
      if (data.playheadIndex >= data.timelineBeatIds.length - 1) {
        data.playheadIndex = 0;
      }
      data.blinkCommitted = false;
      return next.playing();
    },
    seeked(_st, ev, data) {
      data.playheadIndex = clampPlayhead(ev.index, data.timelineBeatIds.length);
      data.blinkCommitted = false;
      data.prepared = null;
      data.error = null;
    },
    blinkToggled(_st, _ev, data) {
      data.blinkCommitted = !data.blinkCommitted;
    },
    speedSet(_st, ev, data) {
      data.playbackSpeed = ev.speed;
    },
    prepareRequested(_st, ev, next, data) {
      if (ev.strategy !== null) data.prepareStrategy = ev.strategy;
      data.pendingFullGraph = ev.fullGraph;
      data.error = null;
      return next.preparing();
    },
    prepareStrategySet(_st, ev, data) {
      data.prepareStrategy = ev.strategy;
    },
  },

  'active.playing': {
    'after:nextBeatDelayMs'(_st, _ev, next, data) {
      if (data.playheadIndex + 1 >= data.timelineBeatIds.length) {
        return next.scrubbing();
      }
      data.playheadIndex += 1;
      if (data.playheadIndex >= data.timelineBeatIds.length - 1) {
        return next.scrubbing();
      }
      return next.playing();
    },
    exitRequested(_st, _ev, next, data) {
      clearReelMemory(data, true);
      return next.inactive();
    },
    enterRequested(_st, ev, next, data) {
      beginReload(data, ev);
      return next.loading();
    },
    refSelected(_st, ev, next, data) {
      data.activeRef = ev.refName;
      data.elementScope = null;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    elementScopeSet(_st, ev, next, data) {
      data.elementScope = ev.scope;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    playToggled: (_st, _ev, next) => next.scrubbing(),
    blinkToggled(_st, _ev, next, data) {
      data.blinkCommitted = !data.blinkCommitted;
      return next.scrubbing();
    },
    seeked(_st, ev, next, data) {
      data.playheadIndex = clampPlayhead(ev.index, data.timelineBeatIds.length);
      data.blinkCommitted = false;
      data.prepared = null;
      return next.scrubbing();
    },
    speedSet(_st, ev, next, data) {
      data.playbackSpeed = ev.speed;
      // External self-transition reschedules `after nextBeatDelayMs` immediately at the new speed!
      return next.playing();
    },
    prepareRequested(_st, ev, next, data) {
      if (ev.strategy !== null) data.prepareStrategy = ev.strategy;
      data.pendingFullGraph = ev.fullGraph;
      data.error = null;
      return next.preparing();
    },
    prepareStrategySet(_st, ev, data) {
      data.prepareStrategy = ev.strategy;
    },
  },

  'active.preparing': {
    exitRequested(_st, _ev, next, data) {
      clearReelMemory(data, true);
      return next.inactive();
    },
    enterRequested(_st, ev, next, data) {
      beginReload(data, ev);
      return next.loading();
    },
    refSelected(_st, ev, next, data) {
      data.activeRef = ev.refName;
      data.elementScope = null;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    elementScopeSet(_st, ev, next, data) {
      data.elementScope = ev.scope;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    preparedDismissed(_st, _ev, next, data) {
      data.prepared = null;
      return next.scrubbing();
    },
    seeked(_st, ev, next, data) {
      data.playheadIndex = clampPlayhead(ev.index, data.timelineBeatIds.length);
      data.blinkCommitted = false;
      data.prepared = null;
      return next.scrubbing();
    },
    blinkToggled(_st, _ev, data) {
      data.blinkCommitted = !data.blinkCommitted;
    },
    speedSet(_st, ev, data) {
      data.playbackSpeed = ev.speed;
    },
    prepareRequested(_st, ev, next, data) {
      if (ev.strategy !== null) data.prepareStrategy = ev.strategy;
      data.pendingFullGraph = ev.fullGraph;
      data.error = null;
      return next.preparing();
    },
    prepareStrategySet(_st, ev, next, data) {
      data.prepareStrategy = ev.strategy;
      return next.preparing();
    },
    'prepareCommit.ok'(_st, ev, next, data) {
      data.prepared = ev.prepared;
      data.error = null;
      return next.prepared();
    },
    'prepareCommit.fail'(_st, ev, next, data) {
      data.prepared = null;
      data.error = ev.msg;
      return next.scrubbing();
    },
  },

  'active.prepared': {
    exitRequested(_st, _ev, next, data) {
      clearReelMemory(data, true);
      return next.inactive();
    },
    enterRequested(_st, ev, next, data) {
      beginReload(data, ev);
      return next.loading();
    },
    refSelected(_st, ev, next, data) {
      data.activeRef = ev.refName;
      data.elementScope = null;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    elementScopeSet(_st, ev, next, data) {
      data.elementScope = ev.scope;
      data.prepared = null;
      data.error = null;
      return next.loading();
    },
    preparedDismissed(_st, _ev, next, data) {
      data.prepared = null;
      return next.scrubbing();
    },
    seeked(_st, ev, next, data) {
      data.playheadIndex = clampPlayhead(ev.index, data.timelineBeatIds.length);
      data.blinkCommitted = false;
      data.prepared = null;
      return next.scrubbing();
    },
    blinkToggled(_st, _ev, data) {
      data.blinkCommitted = !data.blinkCommitted;
    },
    speedSet(_st, ev, data) {
      data.playbackSpeed = ev.speed;
    },
    applyRequested(_st, ev, next, data) {
      data.pendingAllowWarnings = ev.allowWarnings;
      data.error = null;
      return next.applying();
    },
    prepareRequested(_st, ev, next, data) {
      if (ev.strategy !== null) data.prepareStrategy = ev.strategy;
      data.pendingFullGraph = ev.fullGraph;
      data.error = null;
      return next.preparing();
    },
    prepareStrategySet(_st, ev, next, data) {
      data.prepareStrategy = ev.strategy;
      return next.preparing();
    },
  },

  'active.applying': {
    'after:30s'(_st, _ev, next, data) {
      data.error = 'History apply timed out.';
      return next.prepared();
    },
    blinkToggled(_st, _ev, data) {
      data.blinkCommitted = !data.blinkCommitted;
    },
    speedSet(_st, ev, data) {
      data.playbackSpeed = ev.speed;
    },
    'applyPrepared.ok'(_st, _ev, next, data) {
      clearReelMemory(data, false);
      return next.inactive();
    },
    'applyPrepared.fail'(_st, ev, next, data) {
      data.error = ev.msg;
      return next.prepared();
    },
  },

  timers: {
    nextBeatDelayMs(_st, data) {
      const speed = parsePlaybackSpeed(data.playbackSpeed);
      const curId = data.timelineBeatIds[data.playheadIndex];
      const nextId = data.timelineBeatIds[data.playheadIndex + 1];
      const curBeat = data.beats.find((b) => b.id === curId);
      const nextBeat = data.beats.find((b) => b.id === nextId);
      return stepDelayMs(speed, curBeat?.atMs, nextBeat?.atMs);
    },
  },

  properties: {
    'inactive clears tape and prepared, playing implies timeline has beats, and playheadIndex stays bounded'(
      _before,
      after,
    ) {
      const s = after.reel.state;
      if (s === 'inactive') {
        if (after.reelData.prepared !== null) return false;
        if (after.reelData.tape !== null) return false;
        if (after.reelData.timelineBeatIds.length !== 0) return false;
      }
      if (s === 'active.playing' && after.reelData.timelineBeatIds.length <= 1) {
        return false;
      }
      if (
        after.reelData.timelineBeatIds.length > 0 &&
        after.reelData.playheadIndex >= after.reelData.timelineBeatIds.length
      ) {
        return false;
      }
      if (after.reelData.timelineBeatIds.length === 0 && after.reelData.playheadIndex !== 0) {
        return false;
      }
      return true;
    },
  },
  },

  views: {
    state(st, data): HistoryReelState {
      return {
        active: st.state.startsWith('active') || st.state === 'loading',
        loading: st.state === 'loading',
        canvasPath: data.canvasPath,
        beats: data.beats.slice(),
        refs: { ...data.refs },
        activeRef: data.activeRef,
        liveBeatId: data.liveBeatId,
        timelineBeatIds: data.timelineBeatIds.slice(),
        tape: data.tape,
        playheadIndex: data.playheadIndex,
        playing: st.state === 'active.playing',
        playbackSpeed: parsePlaybackSpeed(data.playbackSpeed),
        blinkCommitted: data.blinkCommitted,
        elementScope: data.elementScope,
        changedVirtIds: data.changedVirtIds.slice(),
        liveUpdatesBehind: data.liveUpdatesBehind,
        prepareStrategy: data.prepareStrategy ?? DEFAULT_STRATEGY,
        prepared: data.prepared,
        preparing: st.state === 'active.preparing',
        applying: st.state === 'active.applying',
        error: data.error,
      };
    },
    isActive: (st) => st.state.startsWith('active') || st.state === 'loading',
  },
});
