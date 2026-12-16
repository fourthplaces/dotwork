// Session domain engine — owns all session-scoped LiveViews (staging, Paperclip layer tree),
// multi-file `.pc` pages index refresh, debounced Studio -> Server presence/eyes sync,
// and cross-file Follow Mode coordination. Dispatches ONLY `session/*` events (Wall 12).

import { watchLiveView } from '../../session/liveViews.ts';
import type { EngineCreator } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import type { StudioFocus } from '../../session/types.ts';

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

  let disposed = false;
  let activeTreeEntry: string | undefined = undefined;
  let unsubPcTree: (() => void) | null = null;
  let syncTimer: ReturnType<typeof setTimeout> | null = null;
  let initialPresenceTimer: ReturnType<typeof setTimeout> | null = null;
  let lastPreviewAt = 0;
  let lastFollowedKey = '';

  const logSessionWarn = (label: string, err: unknown) => {
    if (typeof console !== 'undefined' && console.warn) {
      console.warn(`[sessionEngine] ${label}`, err);
    }
  };

  const makeTopicSignalStream = (topics: readonly ('pc' | 'staging' | 'room')[]) =>
    typeof client.onLiveSignal === 'function'
      ? (notify: () => void) => client.onLiveSignal(notify, topics)
      : undefined;

  // 1. LiveView: Staging proposals stream (wakes ONLY on staging/variation events)
  const unsubStaging = watchLiveView(client.stagingLiveView(), {}, {
    signalStream: makeTopicSignalStream(['staging']),
    onSnapshot: (snap) => {
      if (disposed) return;
      const val = snap.value;
      dispatch({
        type: 'session/stagingUpdated',
        staging: {
          proposals: Array.isArray(val?.proposals) ? val.proposals : [],
          previewingId: val?.previewingId ?? null,
        },
      });
    },
  });

  // 2. LiveView: Paperclip Layer Tree stream (wakes ONLY on committed pc/reconcile events)
  const syncPcTreeSubscription = (state: DotworkState) => {
    if (disposed) return;
    const entry = state.session.activePcPath ?? deps.getFallbackPcPath?.() ?? undefined;
    if (unsubPcTree && entry === activeTreeEntry) return;
    unsubPcTree?.();
    unsubPcTree = null;
    activeTreeEntry = entry;
    unsubPcTree = watchLiveView(
      client.pcTreeLiveView(),
      entry ? { entry } : {},
      {
        signalStream: makeTopicSignalStream(['pc']),
        onSnapshot: (snap) => {
          if (disposed) return;
          dispatch({
            type: 'session/pcTreeUpdated',
            tree: snap.value ?? null,
          });
        },
      },
    );
  };

  // 3. Multi-file `.pc` pages & project index refresh (metadata only — omit raw file text)
  const refreshPcPages = () => {
    void client
      .listPcFiles({ includeFiles: false })
      .then((listing) => {
        if (disposed || !listing) return;
        dispatch({
          type: 'session/pcPagesLoaded',
          entries: listing.entries,
          index: listing.index ?? null,
        });
      })
      .catch((err) => logSessionWarn('listPcFiles failed', err));
  };

  // 4. Studio -> Server eyes & presence sync (debounced on high-frequency churn, non-blocking async PNG)
  const flushPresenceSync = (forcePreview = false) => {
    if (disposed || !deps.buildFocusContext) return;
    if (syncTimer) {
      clearTimeout(syncTimer);
      syncTimer = null;
    }
    const st = getState();
    const focus = deps.buildFocusContext(st, { includeLiveUi: forcePreview });
    const now = Date.now();
    // Only perform expensive canvas PNG readback on explicit preview/prompt captures (or periodic
    // non-cursor syncs when forced), never during pointer moves or 120Hz camera pans/zooms.
    const wantPreview = forcePreview && now - lastPreviewAt > 250;
    if (!wantPreview || !deps.capturePresencePng) {
      void client
        .syncContext(focus, null)
        .catch((err) => logSessionWarn('syncContext failed', err));
      return;
    }
    const captured = deps.capturePresencePng(st);
    if (captured && typeof (captured as Promise<string | null>).then === 'function') {
      void (captured as Promise<string | null>)
        .then((png) => {
          if (disposed) return;
          if (png) lastPreviewAt = Date.now();
          return client.syncContext(focus, png);
        })
        .catch((err) => logSessionWarn('syncContext failed', err));
      return;
    }
    const syncPng = (captured as string | null) ?? null;
    if (syncPng) lastPreviewAt = now;
    void client
      .syncContext(focus, syncPng)
      .catch((err) => logSessionWarn('syncContext failed', err));
  };

  const schedulePresenceSync = (forcePreview = false, delayMs = 160) => {
    if (disposed || !deps.buildFocusContext) return;
    if (syncTimer) clearTimeout(syncTimer);
    syncTimer = setTimeout(() => {
      syncTimer = null;
      flushPresenceSync(forcePreview);
    }, delayMs);
  };

  deps.registerPresenceSync?.(schedulePresenceSync);

  // 5. Cross-file Follow Mode check
  const syncFollowMode = (state: DotworkState) => {
    const fid = state.session.followingPeerId;
    if (!fid) {
      lastFollowedKey = '';
      return;
    }
    const peer = state.session.collaborators.find((p) => p.id === fid);
    const peerPath = peer?.focus?.activePcPath
      ? peer.focus.activePcPath.replace(/^\/+/, '').replace(/^pc\//, '')
      : null;
    if (!peerPath) return;
    const target = peer?.focus?.selectedEntityId ?? peer?.focus?.selectedLayerId ?? undefined;
    const key = `${fid}:${peerPath}`;
    if (peerPath !== state.session.activePcPath && key !== lastFollowedKey) {
      lastFollowedKey = key;
      deps.onFollowSwitchPcPage?.(peerPath, target);
    }
  };

  // Boot subscriptions & initial fetch
  syncPcTreeSubscription(getState());
  refreshPcPages();
  initialPresenceTimer = setTimeout(() => schedulePresenceSync(true), 1200);

  return {
    handleEvent(event, state) {
      if (disposed) return;

      switch (event.type) {
        case 'session/activePcPathChanged':
          syncPcTreeSubscription(state);
          schedulePresenceSync(false, 120);
          return;
        case 'session/pcPagesLoaded':
          syncPcTreeSubscription(state);
          return;
        case 'session/pcPagesRefreshRequested':
        case 'session/previewRevisionBumped':
          refreshPcPages();
          return;
        case 'session/collaboratorsUpdated':
        case 'session/followPeerToggled':
          syncFollowMode(state);
          return;
        case 'ui/entitySelected':
        case 'ui/entitySelectionRemoved':
          // Defer out of the click frame so element selection paints in <16ms without waiting on focus serialization.
          schedulePresenceSync(false, 40);
          return;
        case 'ui/messageSubmitted':
        case 'ui/pinSubmitted':
          flushPresenceSync(true);
          return;
        case 'ui/canvasPanned':
        case 'ui/canvasZoomStepped':
        case 'ui/canvasZoomReset':
        case 'canvas/transformSet':
          // Sync settled viewport only when collaborators are present (for Follow Mode) and only after motion stops.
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
      disposed = true;
      deps.registerPresenceSync?.(null);
      unsubStaging();
      unsubPcTree?.();
      unsubPcTree = null;
      if (syncTimer) clearTimeout(syncTimer);
      if (initialPresenceTimer) clearTimeout(initialPresenceTimer);
    },
  };
};
