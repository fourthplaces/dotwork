// Session domain engine — owns all session-scoped LiveViews (staging, Paperclip layer tree),
// multi-file `.pc` pages index refresh, debounced Studio -> Server presence/eyes sync,
// and cross-file Follow Mode coordination. Dispatches ONLY `session/*` events (Wall 12).

import { watchLiveView } from '../../session/liveViews.ts';
import type { EngineCreator } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import type { StudioFocus } from '../../session/types.ts';

export type SessionEngineDeps = {
  sessionClient?: DotworkSessionClient | null;
  getFallbackPcPath?: () => string | null;
  buildFocusContext?: (state: DotworkState) => StudioFocus;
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

  const signalStream =
    typeof client.onLiveSignal === 'function'
      ? (notify: () => void) => client.onLiveSignal(notify)
      : undefined;

  // 1. LiveView: Staging proposals stream
  const unsubStaging = watchLiveView(client.stagingLiveView(), {}, {
    signalStream,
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

  // 2. LiveView: Paperclip Layer Tree stream (auto-resubscribes when activePcPath changes)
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
        signalStream,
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

  // 3. Multi-file `.pc` pages & project index refresh
  const refreshPcPages = () => {
    void client
      .listPcFiles()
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
    const focus = deps.buildFocusContext(st);
    const now = Date.now();
    const wantPreview = forcePreview || now - lastPreviewAt > 2500;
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
        case 'session/pcPagesLoaded':
          syncPcTreeSubscription(state);
          break;
        case 'session/pcPagesRefreshRequested':
        case 'session/previewRevisionBumped':
          refreshPcPages();
          break;
        case 'session/collaboratorsUpdated':
        case 'session/followPeerToggled':
          syncFollowMode(state);
          break;
        case 'ui/entitySelected':
        case 'ui/entitySelectionRemoved':
          // Defer out of the click frame so element selection paints in <16ms without waiting on focus serialization.
          schedulePresenceSync(false, 40);
          return;
        case 'ui/typingChanged':
          // Typing presence is routed via roomEngine; never rebuild full StudioFocus per typing pulse.
          return;
        case 'ui/messageSubmitted':
        case 'ui/pinSubmitted':
          flushPresenceSync(true);
          return;
        default:
          break;
      }

      schedulePresenceSync(false);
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
