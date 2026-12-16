// Session domain engine — thin `.machine` bridge backed 100% by `session.machine`
// (LiveView `stagingStream` + keyed `pcTreeStream` resources, `latest`-fenced `refreshPcPages`,
// dynamic `after syncDelayMs` presence/eyes sync, and Follow Mode cross-file switching).
// Zero manual `syncTimer`, `initialPresenceTimer`, `activeTreeEntry`, or `unsubPcTree`.

import { watchLiveView } from '../../session/liveViews.ts';
import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import type { StudioFocus } from '../../session/types.ts';
import { studioSessionKernel } from '../../machines/kernels.ts';
import { createSessionContext } from '../../machines/contexts/session.gen.ts';
import { sessionIo, type SessionHostPort } from '../../machines/contexts/session.io.ts';
import { sessionPure } from '../../machines/contexts/session.pure.ts';

export type SessionEngineDeps = {
  sessionClient?: DotworkSessionClient | null;
  getFallbackPcPath?: () => string | null;
  buildFocusContext?: (state: DotworkState, opts?: { includeLiveUi?: boolean }) => StudioFocus;
  capturePresencePng?: (state: DotworkState) => Promise<string | null> | string | null;
  registerPresenceSync?: (fn: ((forcePreview?: boolean) => void) | null) => void;
  onFollowSwitchPcPage?: (path: string, targetNodeId?: string) => void;
};

export const sessionEngine: EngineCreator<DotworkState, DotworkEvent, SessionEngineDeps> = (
  { dispatch, getState },
  deps,
) => {
  const client = deps.sessionClient ?? null;
  if (!client) {
    return {};
  }

  const makeTopicSignalStream = (topics: readonly ('pc' | 'staging' | 'room')[]) =>
    typeof client.onLiveSignal === 'function'
      ? (notify: () => void) => client.onLiveSignal(notify, topics)
      : undefined;

  const sessionHost: SessionHostPort = {
    subscribeStaging(onStaging) {
      return watchLiveView(client.stagingLiveView(), {}, {
        signalStream: makeTopicSignalStream(['staging']),
        onSnapshot: (snap) => {
          const val = snap.value;
          onStaging({
            proposals: Array.isArray(val?.proposals) ? val.proposals : [],
            previewingId: val?.previewingId ?? null,
          });
        },
      });
    },
    subscribePcTree(entryKey, onTree) {
      const entry = entryKey === '__default__' ? undefined : entryKey;
      return watchLiveView(
        client.pcTreeLiveView(),
        entry ? { entry } : {},
        {
          signalStream: makeTopicSignalStream(['pc']),
          onSnapshot: (snap) => {
            onTree(snap.value ?? null);
          },
        },
      );
    },
    async refreshPcPages() {
      const listing = await client.listPcFiles({ includeFiles: false });
      if (!listing) return null;
      return {
        entries: listing.entries,
        index: listing.index ?? null,
      };
    },
    async syncPresence(forcePreview, lastPreviewAtMs, signal) {
      if (!deps.buildFocusContext) return { didPreview: false };
      const st = getState();
      const focus = deps.buildFocusContext(st, { includeLiveUi: forcePreview });
      const now = Date.now();
      const wantPreview = forcePreview && now - lastPreviewAtMs > 250;
      if (!wantPreview || !deps.capturePresencePng) {
        await client.syncContext(focus, null);
        return { didPreview: false };
      }
      const png = await Promise.resolve(deps.capturePresencePng(st));
      if (signal.aborted) return { didPreview: false };
      await client.syncContext(focus, png ?? null);
      return { didPreview: Boolean(png) };
    },
    syncFollowTarget() {},
    switchFollowPcPage(path, targetNodeId) {
      deps.onFollowSwitchPcPage?.(path, targetNodeId);
    },
    connectWorkspaceChannel() {
      return () => {};
    },
  };

  const ctx = createSessionContext({
    pure: sessionPure,
    kernels: { sessionKernel: studioSessionKernel },
    io: sessionIo,
    ports: { sessionHost },
    onEvent(ev) {
      if (ev.type === 'stagingStream.updated') {
        dispatch({ type: 'session/stagingUpdated', staging: ev.staging });
      } else if (ev.type === 'pcTreeStream.updated') {
        dispatch({ type: 'session/pcTreeUpdated', tree: ev.tree });
      } else if (ev.type === 'refreshPcPages.ok') {
        if (ev.entries.length > 0 || ev.index) {
          dispatch({
            type: 'session/pcPagesLoaded',
            entries: [...ev.entries],
            index: ev.index,
          });
        }
      }
    },
  });

  const schedulePresenceSync = (forcePreview = false, delayMs = 160) => {
    if (!deps.buildFocusContext) return;
    ctx.in.presenceSyncScheduled({ forcePreview, delayMs });
  };

  deps.registerPresenceSync?.(schedulePresenceSync);

  const resolveActivePcPath = (state: DotworkState) =>
    state.session.activePcPath ?? deps.getFallbackPcPath?.() ?? null;

  ctx.in.started({
    hasClient: true,
    hasChannel: false,
    initialPcPath: resolveActivePcPath(getState()),
    enableInitialPresence: Boolean(deps.buildFocusContext),
  });

  const syncFollowMode = (state: DotworkState) => {
    const fid = state.session.followingPeerId;
    if (!fid) {
      ctx.in.followPageSwitchEvaluated({
        peerId: null,
        peerPath: null,
        activePcPath: state.session.activePcPath,
        targetNodeId: null,
      });
      return;
    }
    const peer = state.session.collaborators.find((p) => p.id === fid);
    const peerPath = peer?.focus?.activePcPath
      ? peer.focus.activePcPath.replace(/^\/+/, '').replace(/^pc\//, '')
      : null;
    const target = peer?.focus?.selectedEntityId ?? peer?.focus?.selectedLayerId ?? null;
    ctx.in.followPageSwitchEvaluated({
      peerId: fid,
      peerPath,
      activePcPath: state.session.activePcPath,
      targetNodeId: target,
    });
  };

  return {
    handleEvent(event, state) {
      switch (event.type) {
        case 'session/activePcPathChanged':
          ctx.in.activePcPathChanged({ path: resolveActivePcPath(state) });
          schedulePresenceSync(false, 120);
          return;
        case 'session/pcPagesLoaded':
          ctx.in.activePcPathChanged({ path: resolveActivePcPath(state) });
          return;
        case 'session/pcPagesRefreshRequested':
        case 'session/previewRevisionBumped':
          ctx.in.pcPagesRefreshRequested();
          return;
        case 'session/collaboratorsUpdated':
        case 'session/followPeerToggled':
          syncFollowMode(state);
          return;
        case 'ui/entitySelected':
        case 'ui/entitySelectionRemoved':
          schedulePresenceSync(false, 40);
          return;
        case 'ui/messageSubmitted':
        case 'ui/pinSubmitted':
          if (deps.buildFocusContext) {
            ctx.in.presenceSyncFlushed({ forcePreview: true });
          }
          return;
        case 'ui/canvasPanned':
        case 'ui/canvasZoomStepped':
        case 'ui/canvasZoomReset':
        case 'canvas/transformSet':
          if (state.session.collaborators.length > 0) {
            schedulePresenceSync(false, 450);
          }
          return;
        case 'ui/canvasSelected':
        case 'ui/projectOpened':
        case 'stage/boardSynced':
        case 'ui/docVariantToggled':
        case 'stage/playtestSynced':
        case 'ui/rightTabSelected':
        case 'ui/previewToggled':
        case 'ui/playToggled':
        case 'ui/doodleStrokeCommitted':
        case 'session/doodleStrokeErased':
        case 'session/doodleCleared':
        case 'ui/pinSelected':
          schedulePresenceSync(false, 160);
          return;
        default:
          return;
      }
    },
    dispose() {
      deps.registerPresenceSync?.(null);
      ctx.dispose();
    },
  };
};
