import {
  defineSessionPure,
  type SessionChannelData,
  type SessionSnapshot,
  type SessionStreamsData,
  type SessionStreamsState,
} from './session.gen.ts';

function applyFollowPageSwitch(
  ev: {
    readonly peerId: string | null;
    readonly peerPath: string | null;
    readonly activePcPath: string | null;
    readonly targetNodeId: string | null;
  },
  data: SessionChannelData,
) {
  if (!ev.peerId) {
    data.lastFollowedKey = '';
    data.pendingSwitchPath = null;
    data.pendingSwitchTarget = null;
    return;
  }
  if (!ev.peerPath) return;
  const key = `${ev.peerId}:${ev.peerPath}`;
  if (ev.peerPath !== ev.activePcPath && key !== data.lastFollowedKey) {
    data.lastFollowedKey = key;
    data.pendingSwitchPath = ev.peerPath;
    data.pendingSwitchTarget = ev.targetNodeId;
  } else {
    data.pendingSwitchPath = null;
    data.pendingSwitchTarget = null;
  }
}

export const sessionPure = defineSessionPure({
  streams: {
    inactive: {
      started(_st, ev, next, data) {
        data.activePcPath = ev.initialPcPath;
        return ev.hasClient ? next.active() : next.stay();
      },
      activePcPathChanged(_st, ev, data) {
        data.activePcPath = ev.path;
      },
    },
    active: {
      activePcPathChanged(_st, ev, data) {
        data.activePcPath = ev.path;
      },
      'stagingStream.updated'(_st, ev, data) {
        data.staging = ev.staging;
      },
      'pcTreeStream.updated'(_st, ev, data) {
        data.pcTree = ev.tree;
      },
    },
    properties: {
      'inactive streams never hold active staging or tree subscription'(
        _before,
        after: SessionSnapshot,
        ev,
      ) {
        if (ev.type === 'started' && ev.hasClient) {
          return after.streams.state === 'active';
        }
        if (after.streams.state === 'inactive') {
          return after.streamsData.staging === null && after.streamsData.pcTree === null;
        }
        return true;
      },
    },
  },
  pagesRefresh: {
    idle: {
      started(_st, ev, next) {
        return ev.hasClient ? next.refreshing() : next.stay();
      },
      pcPagesRefreshRequested(_st, _ev, next) {
        return next.refreshing();
      },
    },
    refreshing: {
      'after:15s'(_st, _ev, next, data) {
        data.lastError = 'Timed out refreshing Paperclip pages.';
        return next.idle();
      },
      pcPagesRefreshRequested(_st, _ev, next) {
        return next.refreshing();
      },
      'refreshPcPages.ok'(_st, ev, next, data) {
        data.entries = [...ev.entries];
        data.index = ev.index;
        data.lastError = null;
        return next.idle();
      },
      'refreshPcPages.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
        return next.idle();
      },
    },
    properties: {
      'refreshPcPages completion always returns pagesRefresh to idle'(
        _before,
        after: SessionSnapshot,
        ev,
      ) {
        if (ev.type === 'refreshPcPages.ok' || ev.type === 'refreshPcPages.fail') {
          return after.pagesRefresh.state === 'idle';
        }
        if (ev.type === 'pcPagesRefreshRequested') {
          return after.pagesRefresh.state === 'refreshing';
        }
        return true;
      },
    },
  },
  presenceSync: {
    idle: {
      started(_st, ev, next) {
        if (!ev.hasClient || !ev.enableInitialPresence) return next.stay();
        return next.scheduled({ forcePreview: true, delayMs: 1200 });
      },
      presenceSyncScheduled(_st, ev, next) {
        return next.scheduled({ forcePreview: ev.forcePreview, delayMs: ev.delayMs });
      },
      presenceSyncFlushed(_st, ev, next) {
        return next.syncing({ forcePreview: ev.forcePreview });
      },
    },
    scheduled: {
      'after:syncDelayMs'(st, _ev, next) {
        return next.syncing({ forcePreview: st.forcePreview });
      },
      presenceSyncScheduled(_st, ev, next) {
        return next.scheduled({ forcePreview: ev.forcePreview, delayMs: ev.delayMs });
      },
      presenceSyncFlushed(_st, ev, next) {
        return next.syncing({ forcePreview: ev.forcePreview });
      },
    },
    syncing: {
      'after:10s'(_st, _ev, next) {
        return next.idle();
      },
      presenceSyncScheduled(_st, ev, next) {
        return next.scheduled({ forcePreview: ev.forcePreview, delayMs: ev.delayMs });
      },
      presenceSyncFlushed(_st, ev, next) {
        return next.syncing({ forcePreview: ev.forcePreview });
      },
      'syncPresence.ok'(_st, ev, next, data) {
        if (ev.didPreview) data.lastPreviewAtMs = ev.$at;
        data.lastError = null;
        return next.idle();
      },
      'syncPresence.fail'(_st, ev, next, data) {
        data.lastError = ev.said;
        return next.idle();
      },
    },
    timers: {
      syncDelayMs(st) {
        return Math.max(0, Math.min(30_000, st.delayMs));
      },
    },
    properties: {
      'presenceSyncFlushed enters syncing and syncPresence settlement returns to idle'(
        _before,
        after: SessionSnapshot,
        ev,
      ) {
        if (ev.type === 'presenceSyncFlushed') {
          return after.presenceSync.state === 'syncing';
        }
        if (ev.type === 'syncPresence.ok' || ev.type === 'syncPresence.fail') {
          return after.presenceSync.state === 'idle';
        }
        return true;
      },
    },
  },
  channel: {
    root: {
      'syncFollowTarget.ok'() {},
      'syncFollowTarget.fail'() {},
      'switchFollowPcPage.ok'() {},
      'switchFollowPcPage.fail'() {},
    },
    disconnected: {
      started(_st, ev, next) {
        return ev.hasChannel ? next.active() : next.stay();
      },
      followTargetUpdated(_st, ev, data) {
        data.lastSentFollowTarget = ev.peerId;
      },
      followPageSwitchEvaluated(_st, ev, data) {
        applyFollowPageSwitch(ev, data);
      },
    },
    active: {
      followTargetUpdated(_st, ev, data) {
        data.lastSentFollowTarget = ev.peerId;
      },
      followPageSwitchEvaluated(_st, ev, data) {
        applyFollowPageSwitch(ev, data);
      },
      'workspaceChannel.collaboratorsUpdated'() {},
      'workspaceChannel.doodleStrokesReplaced'() {},
      'workspaceChannel.doodleStrokeUpserted'() {},
      'workspaceChannel.doodleStrokeErased'() {},
      'workspaceChannel.doodleCleared'() {},
      'workspaceChannel.pendingArtboardUpserted'() {},
      'workspaceChannel.pendingArtboardSettled'() {},
      'workspaceChannel.synthesisProgressReceived'() {},
      'workspaceChannel.readCursorsUpdated'() {},
      'workspaceChannel.workspaceCommitted'() {},
      'workspaceChannel.roomEntryUpdated'() {},
      'workspaceChannel.resyncRequired'() {},
    },
    properties: {
      'started with hasChannel=true activates workspace channel'(
        _before,
        after: SessionSnapshot,
        ev,
      ) {
        if (ev.type === 'started' && ev.hasChannel) {
          return after.channel.state === 'active';
        }
        return true;
      },
    },
  },
  pendingArtboard: {
    idle: {
      pendingArtboardUpserted(_st, _ev, next) {
        return next.loading();
      },
      pendingArtboardSettled(_st, _ev, next) {
        return next.settling();
      },
    },
    loading: {
      pendingArtboardUpserted(_st, _ev, next) {
        return next.stay();
      },
      pendingArtboardSettled(_st, _ev, next) {
        return next.settling();
      },
      pendingArtboardRemoved(_st, _ev, next) {
        return next.idle();
      },
    },
    settling: {
      'after:380ms'(_st, _ev, next) {
        return next.idle();
      },
      pendingArtboardSettled(_st, _ev, next) {
        return next.settling();
      },
      pendingArtboardRemoved(_st, _ev, next) {
        return next.idle();
      },
    },
    properties: {
      'pendingArtboardRemoved always returns instance to idle'(
        _before,
        after: SessionSnapshot,
        ev,
      ) {
        if (ev.type !== 'pendingArtboardRemoved') return true;
        const entry = after.pendingArtboard[ev.id];
        return entry === undefined || entry.state === 'idle';
      },
    },
  },
  views: {
    pcTreeKeys(st: SessionStreamsState, data: SessionStreamsData) {
      if (st.state !== 'active') return [];
      return [data.activePcPath ?? '__default__'];
    },
    ui(reads) {
      let settlingCount = 0;
      for (const item of Object.values(reads.pendingArtboard.state)) {
        if (item.state === 'settling') settlingCount += 1;
      }
      return {
        activePcPath: reads.streams.data.activePcPath,
        connected: reads.channel.state.state === 'active',
        refreshingPages: reads.pagesRefresh.state.state === 'refreshing',
        presenceState:
          reads.presenceSync.state.state === 'syncing'
            ? 'syncing'
            : reads.presenceSync.state.state === 'scheduled'
              ? 'scheduled'
              : 'idle',
        followingPeerId: reads.channel.data.lastSentFollowTarget,
        settlingCount,
      };
    },
  },
});
