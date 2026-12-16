import {
  defineSessionPure,
  type SessionChannelData,
  type SessionSnapshot,
  type SessionStreamsData,
  type SessionStreamsState,
} from './session.gen.ts';
import type {
  DoodleStroke,
  FollowModeState,
  ParticipantPresence,
  PcLayerTree,
  SessionPendingArtboard,
  StagingSet,
} from './types.gen.ts';

export interface SessionKernel {
  readonly togglePeerFollow: (cur: FollowModeState, peerId: string) => FollowModeState;
  readonly toggleAutoFollow: (cur: FollowModeState) => FollowModeState;
  readonly resumeFollow: (cur: FollowModeState) => FollowModeState;
  readonly yieldFollowOnUserInput: (cur: FollowModeState) => FollowModeState;
  readonly reconcile: <T>(prev: T, next: T) => T;
  readonly reconcileKeyed: <T>(
    prev: ReadonlyArray<T>,
    next: ReadonlyArray<T>,
    keyOf: (item: T) => string,
  ) => T[];
}

const EMPTY_STAGING: StagingSet = Object.freeze({
  proposals: [],
  previewingId: null,
});

const OFF_FOLLOW_MODE: FollowModeState = Object.freeze({ kind: 'off' as const });

function emptyStaging(): StagingSet {
  return EMPTY_STAGING;
}

function offFollowMode(): FollowModeState {
  return OFF_FOLLOW_MODE;
}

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

function applyPcTreeUpdate(
  data: SessionStreamsData,
  next: PcLayerTree | null,
  reconcile: <T>(prev: T, next: T) => T,
) {
  const prevTree = data.pcTree;
  if (
    prevTree &&
    next &&
    prevTree.entry === next.entry &&
    typeof prevTree.revision === 'number' &&
    typeof next.revision === 'number' &&
    prevTree.revision > 0 &&
    next.revision > 0 &&
    next.revision < prevTree.revision
  ) {
    return;
  }
  data.pcTree = reconcile(prevTree, next);
}

function settlePendingArtboardsFromTree(data: SessionChannelData, tree: PcLayerTree | null) {
  if (!tree || data.pendingArtboards.length === 0 || !Array.isArray(tree.nodes)) return;
  const committedNames = new Set<string>();
  const collectLabels = (nodes: ReadonlyArray<PcLayerTree['nodes'][number]>) => {
    for (const n of nodes) {
      if (n.label) committedNames.add(n.label);
      if (n.componentRef) committedNames.add(n.componentRef);
      if (Array.isArray(n.children) && n.children.length > 0) {
        collectLabels(n.children);
      }
    }
  };
  collectLabels(tree.nodes);
  data.pendingArtboards = data.pendingArtboards.map((a) =>
    a.phase === 'loading' && committedNames.has(a.name)
      ? { ...a, phase: 'settling' as const }
      : a,
  );
}

function applyCollaboratorsUpdate(
  data: SessionChannelData,
  collaborators: ReadonlyArray<ParticipantPresence>,
  kernels: { readonly sessionKernel: SessionKernel },
) {
  data.collaborators = kernels.sessionKernel.reconcileKeyed(
    data.collaborators,
    collaborators,
    (p) => p.id,
  );
  if (data.followingPeerId && !collaborators.some((p) => p.id === data.followingPeerId)) {
    data.followingPeerId = null;
  }
  const fm = data.followMode ?? offFollowMode();
  if (fm.kind === 'peer' && !collaborators.some((p) => p.id === fm.peerId)) {
    data.followMode = offFollowMode();
  } else if (
    fm.kind === 'auto' &&
    fm.activePeerId &&
    !collaborators.some((p) => p.id === fm.activePeerId)
  ) {
    data.followMode = { ...fm, activePeerId: null, speakerLockedUntilMs: 0 };
  }
}

function applyDoodleUpsert(data: SessionChannelData, stroke: DoodleStroke) {
  const idx = data.doodleStrokes.findIndex((s) => s.id === stroke.id);
  if (idx >= 0) {
    const next = [...data.doodleStrokes];
    next[idx] = stroke;
    data.doodleStrokes = next;
  } else {
    data.doodleStrokes = [...data.doodleStrokes, stroke];
  }
  data.doodlesDimmed = false;
}

function applyDoodleErase(data: SessionChannelData, strokeId: string) {
  data.doodleStrokes = data.doodleStrokes.filter((s) => s.id !== strokeId);
  if (data.doodleStrokes.length === 0) data.doodlesDimmed = false;
}

function applyDoodleClear(data: SessionChannelData, docPath: string | null) {
  if (docPath) {
    const clean = docPath.replace(/^\/+/, '').replace(/^pc\//, '');
    data.doodleStrokes = data.doodleStrokes.filter(
      (s) => (s.document ?? '').replace(/^\/+/, '').replace(/^pc\//, '') !== clean,
    );
  } else {
    data.doodleStrokes = [];
  }
  data.doodlesDimmed = false;
}

function applyPendingArtboardUpsert(data: SessionChannelData, artboard: SessionPendingArtboard) {
  const idx = data.pendingArtboards.findIndex(
    (a) => a.id === artboard.id || a.name === artboard.name,
  );
  if (idx >= 0) {
    const next = [...data.pendingArtboards];
    next[idx] = { ...next[idx]!, ...artboard };
    data.pendingArtboards = next;
  } else {
    data.pendingArtboards = [...data.pendingArtboards, artboard];
  }
}

function applyPendingArtboardSettle(data: SessionChannelData, id: string) {
  data.pendingArtboards = data.pendingArtboards.map((a) =>
    a.id === id || a.name === id ? { ...a, phase: 'settling' as const } : a,
  );
}

export const sessionPure = defineSessionPure<{ readonly sessionKernel: SessionKernel }>({
  streams: {
    root: {
      stagingUpdated(_st, ev, data, kernels) {
        data.staging = kernels.sessionKernel.reconcile(data.staging ?? emptyStaging(), ev.staging);
      },
      stagingPreviewChanged(_st, ev, data) {
        const cur = data.staging ?? emptyStaging();
        data.staging = { ...cur, previewingId: ev.previewingId };
      },
      stagingCleared(_st, _ev, data) {
        const cur = data.staging ?? emptyStaging();
        if ((cur.proposals?.length ?? 0) > 0 || cur.previewingId !== null) {
          data.staging = { proposals: [], previewingId: null };
        }
      },
      pcTreeUpdated(_st, ev, data, kernels) {
        applyPcTreeUpdate(data, ev.tree, kernels.sessionKernel.reconcile);
      },
      previewRevisionBumped(_st, _ev, data) {
        data.previewRevision += 1;
      },
      recentEditRecorded(_st, ev, data) {
        const list = data.recentEdits;
        const prev = list[list.length - 1];
        if (
          prev &&
          prev.kind === ev.entry.kind &&
          prev.target === ev.entry.target &&
          ev.entry.at - prev.at < 1500
        ) {
          data.recentEdits = [...list.slice(0, -1), ev.entry];
        } else {
          const next = [...list, ev.entry];
          data.recentEdits = next.length > 24 ? next.slice(next.length - 24) : next;
        }
      },
    },
    inactive: {
      started(_st, ev, next, data) {
        data.activePcPath = ev.initialPcPath;
        return ev.hasClient ? next.active() : next.stay();
      },
    },
    active: {
      'stagingStream.updated'(_st, ev, data, kernels) {
        data.staging = kernels.sessionKernel.reconcile(data.staging ?? emptyStaging(), ev.staging);
      },
      'pcTreeStream.updated'(_st, ev, data, kernels) {
        applyPcTreeUpdate(data, ev.tree, kernels.sessionKernel.reconcile);
      },
    },
    properties: {
      'started with hasClient=true activates streams'(_before, after: SessionSnapshot, ev) {
        if (ev.type === 'started' && ev.hasClient) {
          return after.streams.state === 'active';
        }
        return true;
      },
    },
  },
  pagesRefresh: {
    root: {
      pcPagesLoaded(_st, ev, data, kernels) {
        data.entries = kernels.sessionKernel.reconcileKeyed(
          data.entries,
          ev.entries,
          (e) => e.path,
        );
        data.index = kernels.sessionKernel.reconcile(data.index, ev.index);
      },
      activePcPathChanged(_st, ev, data) {
        if (!ev.path) return;
        data.entries = data.entries.map((page) => {
          const isActive = page.path === ev.path;
          return page.active === isActive ? page : { ...page, active: isActive };
        });
      },
    },
    idle: {
      started(_st, ev, next) {
        return ev.hasClient ? next.refreshing() : next.stay();
      },
    },
    refreshing: {
      'refreshPcPages.ok'(_st, ev, next, data, kernels) {
        data.entries = kernels.sessionKernel.reconcileKeyed(
          data.entries,
          ev.entries,
          (e) => e.path,
        );
        data.index = kernels.sessionKernel.reconcile(data.index, ev.index);
        data.lastError = null;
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
    },
    syncing: {
      'syncPresence.ok'(_st, ev, next, data) {
        if (ev.didPreview) data.lastPreviewAtMs = ev.$at;
        data.lastError = null;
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
      followPageSwitchEvaluated(_st, ev, data) {
        applyFollowPageSwitch(ev, data);
      },
      collaboratorsUpdated(_st, ev, data, kernels) {
        applyCollaboratorsUpdate(data, ev.collaborators, kernels);
      },
      followPeerToggled(_st, ev, data, kernels) {
        const nextMode = kernels.sessionKernel.togglePeerFollow(
          data.followMode ?? offFollowMode(),
          ev.peerId,
        );
        data.followMode = nextMode;
        data.followingPeerId = nextMode.kind === 'peer' ? nextMode.peerId : null;
      },
      autoFollowToggled(_st, _ev, data, kernels) {
        data.followMode = kernels.sessionKernel.toggleAutoFollow(data.followMode ?? offFollowMode());
        data.followingPeerId = null;
      },
      followResumed(_st, _ev, data, kernels) {
        data.followMode = kernels.sessionKernel.resumeFollow(data.followMode ?? offFollowMode());
      },
      followModeUpdated(_st, ev, data) {
        data.followMode = ev.mode;
        data.followingPeerId =
          ev.mode.kind === 'peer' && !ev.mode.paused ? ev.mode.peerId : null;
      },
      followYielded(_st, _ev, data, kernels) {
        if (data.followingPeerId) data.followingPeerId = null;
        const cur = data.followMode ?? offFollowMode();
        const nextMode = kernels.sessionKernel.yieldFollowOnUserInput(cur);
        if (nextMode !== cur) data.followMode = nextMode;
      },
      followEscaped(_st, _ev, data, kernels) {
        if (data.followingPeerId) data.followingPeerId = null;
        const cur = data.followMode ?? offFollowMode();
        data.followMode =
          cur.kind !== 'off' && cur.paused
            ? offFollowMode()
            : kernels.sessionKernel.yieldFollowOnUserInput(cur);
      },
      attentionDismissed(_st, _ev, data) {
        if (data.activeBeacon) data.activeBeacon = null;
        if (data.attentionNudge) data.attentionNudge = null;
      },
      backSnapshotPushed(_st, ev, data) {
        data.backStack = [...data.backStack, ev.snapshot].slice(-8);
      },
      backSnapshotPopped(_st, _ev, data) {
        if (data.backStack.length > 0) {
          data.backStack = data.backStack.slice(0, -1);
        }
      },
      steeringPeerMuted(_st, ev, data) {
        if (!data.mutedSteeringPeers.includes(ev.peerId)) {
          data.mutedSteeringPeers = [...data.mutedSteeringPeers, ev.peerId];
        }
      },
      agentStepReceived(_st, ev, data) {
        data.liveAgentSteps = [
          ...data.liveAgentSteps.filter((s) => s.step !== ev.step.step),
          ev.step,
        ];
      },
      swarmStarted(_st, ev, data) {
        data.activeSwarm = { runId: ev.runId, mode: ev.mode, workers: [] };
      },
      swarmWorkerUpdated(_st, ev, data) {
        if (!data.activeSwarm || data.activeSwarm.runId !== ev.runId) {
          data.activeSwarm = {
            runId: ev.runId,
            mode: 'divide_and_conquer',
            workers: [ev.worker],
          };
          return;
        }
        const idx = data.activeSwarm.workers.findIndex((w) => w.workerId === ev.worker.workerId);
        const workers =
          idx >= 0
            ? data.activeSwarm.workers.map((w, i) => (i === idx ? { ...w, ...ev.worker } : w))
            : [...data.activeSwarm.workers, ev.worker];
        data.activeSwarm = { ...data.activeSwarm, workers };
      },
      swarmFinished(_st, ev, data) {
        if (data.activeSwarm?.runId === ev.runId) {
          data.activeSwarm = null;
        }
        data.pendingArtboards = data.pendingArtboards.filter((a) => a.runId !== ev.runId);
      },
      pendingArtboardUpserted(_st, ev, data) {
        applyPendingArtboardUpsert(data, ev.artboard);
      },
      pendingArtboardSettled(_st, ev, data) {
        applyPendingArtboardSettle(data, ev.id);
      },
      pendingArtboardRemoved(_st, ev, data) {
        data.pendingArtboards = data.pendingArtboards.filter(
          (a) => a.id !== ev.id && a.name !== ev.id,
        );
      },
      pcTreeUpdated(_st, ev, data) {
        settlePendingArtboardsFromTree(data, ev.tree);
      },
      doodleStrokeUpserted(_st, ev, data) {
        applyDoodleUpsert(data, ev.stroke);
      },
      doodleCleared(_st, ev, data) {
        applyDoodleClear(data, ev.docPath);
      },
      doodleModeChanged(_st, ev, data) {
        data.doodleMode = ev.mode;
        if (ev.mode !== 'off') data.doodlesDimmed = false;
      },
      doodlesDimmedToggled(_st, ev, data) {
        data.doodlesDimmed = ev.dimmed ?? !data.doodlesDimmed;
      },
      turnFinishedDimDoodles(_st, _ev, data) {
        if (data.doodleStrokes.length > 0) data.doodlesDimmed = true;
      },
      workspaceCommitted(_st, _ev, data) {
        if (data.doodleMode !== 'off') data.doodleMode = 'off';
      },
      roomThreadsReadCursorsSynced(_st, ev, data) {
        let next: Record<string, Record<string, string>> | null = null;
        for (const thread of ev.threads) {
          if (thread.readCursors && typeof thread.readCursors === 'object') {
            if (!next) next = { ...data.readCursorsByThread };
            next[thread.id] = { ...thread.readCursors };
          }
        }
        if (next) data.readCursorsByThread = next;
      },
      readCursorsUpdated(_st, ev, data) {
        data.readCursorsByThread = {
          ...data.readCursorsByThread,
          [ev.threadId]: { ...ev.cursors },
        };
      },
    },
    disconnected: {
      started(_st, ev, next) {
        return ev.hasChannel ? next.active() : next.stay();
      },
    },
    active: {
      'workspaceChannel.collaboratorsUpdated'(_st, ev, data, kernels) {
        applyCollaboratorsUpdate(data, ev.collaborators, kernels);
      },
      'workspaceChannel.doodleStrokesReplaced'(_st, ev, data, kernels) {
        data.doodleStrokes = kernels.sessionKernel.reconcileKeyed(
          data.doodleStrokes,
          ev.strokes,
          (s) => s.id,
        );
        if (ev.strokes.length === 0 && data.doodlesDimmed) data.doodlesDimmed = false;
      },
      'workspaceChannel.doodleStrokeUpserted'(_st, ev, data) {
        applyDoodleUpsert(data, ev.stroke);
      },
      'workspaceChannel.doodleStrokeErased'(_st, ev, data) {
        applyDoodleErase(data, ev.strokeId);
      },
      'workspaceChannel.doodleCleared'(_st, ev, data) {
        applyDoodleClear(data, ev.docPath);
      },
      'workspaceChannel.readCursorsUpdated'(_st, ev, data) {
        data.readCursorsByThread = {
          ...data.readCursorsByThread,
          [ev.threadId]: { ...ev.cursors },
        };
      },
      'workspaceChannel.workspaceCommitted'(_st, _ev, data) {
        if (data.doodleMode !== 'off') data.doodleMode = 'off';
      },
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
  filmstrip: {
    properties: {
      'filmstripCleared always clears frames and returns filmstrip to idle'(
        _before,
        after: SessionSnapshot,
        ev,
      ) {
        if (ev.type !== 'filmstripCleared') return true;
        return after.filmstrip.state === 'idle' && after.filmstripData.frames.length === 0;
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
        followingPeerId: reads.channel.data.desiredFollowTarget,
        settlingCount,
      };
    },
    slice(reads) {
      const s = reads.streams.data;
      const p = reads.pagesRefresh.data;
      const c = reads.channel.data;
      const resolvedActivePath =
        s.activePcPath ??
        (p.entries.length > 0 ? (p.entries.find((e) => e.active) ?? p.entries[0])?.path ?? null : null);
      return {
        staging: s.staging ?? emptyStaging(),
        pcTree: s.pcTree,
        activePcPath: resolvedActivePath,
        pcPages: p.entries,
        pcProjectIndex: p.index,
        previewRevision: s.previewRevision,
        collaborators: c.collaborators,
        followingPeerId: c.followingPeerId,
        followMode: c.followMode ?? offFollowMode(),
        activeBeacon: c.activeBeacon,
        attentionNudge: c.attentionNudge,
        backStack: c.backStack,
        mutedSteeringPeers: c.mutedSteeringPeers,
        liveAgentSteps: c.liveAgentSteps,
        activeSwarm: c.activeSwarm,
        pendingArtboards: c.pendingArtboards,
        filmstripFrames: reads.filmstrip.data.frames,
        filmstripLoading: reads.filmstrip.state.state === 'capturing',
        doodleStrokes: c.doodleStrokes,
        doodleMode: c.doodleMode,
        doodleColor: c.doodleColor,
        doodlesDimmed: c.doodlesDimmed,
        synthesisProgress: c.synthesisProgress,
        readCursorsByThread: c.readCursorsByThread,
        recentEdits: s.recentEdits,
      };
    },
  },
});
