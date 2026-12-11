import type { EngineCreator } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import {
  applyVolatileFrameToPresence,
  projectChannelSessionToPresence,
  WorkspaceChannelClient,
  type WorkspaceChannelClientOptions,
} from '../../session/channelClient.ts';
import type { DoodleStroke, ParticipantPresence, RoomMessage } from '../../session/types.ts';

export type ChannelEngineDeps = {
  sessionClient?: DotworkSessionClient | null;
  channelName?: string;
  windowId?: string | null;
  windowBound?: boolean;
  /** Optional factory override for headless unit testing without a live WebSocket. */
  createChannelClient?: (opts: WorkspaceChannelClientOptions) => WorkspaceChannelClient;
  onChannelClientChanged?: (client: WorkspaceChannelClient | null) => void;
  onPresenceChange?: (participants: ParticipantPresence[]) => void;
  onRoomEntryUpdated?: (message: RoomMessage) => void;
  onSnapshotRefreshRequested?: () => void;
};

/**
 * Pure `@fourthplaces/machine` engine owning the single canonical Two-Lane
 * `WorkspaceChannel` (`/api/dotwork/workspaces/{id}/channel`) lifecycle:
 * - Binds the channel onto `DotworkSessionClient` so durable events, 60Hz volatile
 *   presence, doodle strokes, read receipts, synthesis progress, and live capture
 *   share ONE socket.
 * - Dispatches strictly `session/*` domain events (Wall 12 truth-of-origin).
 * - Cleans up and disconnects deterministically on `dispose()`.
 */
export const channelEngine: EngineCreator<DotworkState, DotworkEvent, ChannelEngineDeps> = (
  { dispatch },
  deps,
) => {
  const sessionClient = deps.sessionClient ?? null;
  if (!sessionClient) {
    return { handleEvent() {}, dispose() {} };
  }

  const channelUrl = sessionClient.workspaceChannelUrl();
  const workspaceId = sessionClient.workspaceId();
  if (!channelUrl || !workspaceId) {
    return { handleEvent() {}, dispose() {} };
  }

  const peerMap = new Map<string, ParticipantPresence>();
  // Buffer newest volatile frame per sessionId so out-of-order Volatile-before-Durable
  // (`presence_volatile` arriving 1ms before `participant_joined`) never drops a pointer or cursor.
  const latestVolatileBySid = new Map<string, { frame: Record<string, unknown>; seenAtMs: number }>();
  const settleTimers = new Map<string, ReturnType<typeof setTimeout>>();
  const schedulePendingRemoval = (id: string) => {
    const prevTimer = settleTimers.get(id);
    if (prevTimer) clearTimeout(prevTimer);
    settleTimers.set(
      id,
      setTimeout(() => {
        settleTimers.delete(id);
        dispatch({ type: 'session/pendingArtboardRemoved', id });
      }, 380),
    );
  };
  let channel: WorkspaceChannelClient | null = null;
  let lastSentFollowTarget: string | null = null;
  let volatileSyncRaf: number | null = null;
  let disposed = false;

  const cancelVolatileSync = () => {
    if (volatileSyncRaf !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(volatileSyncRaf);
      volatileSyncRaf = null;
    }
  };

  const syncFollowTargetToServer = (target: string | null, force = false) => {
    if (!force && target === lastSentFollowTarget) return;
    lastSentFollowTarget = target;
    if (channel?.currentSessionId) {
      void channel.follow(target).catch((err) => {
        console.debug('[dotwork:channel] presence.follow skipped:', err);
      });
    }
  };

  const selfWindowId = deps.windowId?.trim() || null;

  const isSelfParticipant = (p: ParticipantPresence): boolean => {
    const selfId = channel?.currentSessionId ?? null;
    if (selfId && p.id === selfId) return true;
    // Legacy stateless HTTP fallback IDs are always local self — never a remote peer.
    if (p.id === 'human:local' || p.id === 'human:designer') return true;
    // Any sibling/reconnecting session sharing this exact browser window/tab is always self.
    if (selfWindowId && p.windowId && p.windowId === selfWindowId) return true;
    return false;
  };

  const syncPeersIntoMachine = () => {
    if (disposed) return;
    cancelVolatileSync();
    // Match `wsSessionSync.ts` filtering: exclude self (by sessionId, windowId, or legacy
    // local ID) and hide idle agents so an idle MCP peer does not linger in `collaborators`
    // and silently mute Studio's built-in Chat Designer.
    const peers = Array.from(peerMap.values()).filter(
      (p) => !isSelfParticipant(p) && !(p.kind === 'agent' && p.activity?.status === 'idle'),
    );
    dispatch({ type: 'session/collaboratorsUpdated', collaborators: peers });
    deps.onPresenceChange?.(peers);
  };

  const scheduleVolatilePeerSync = () => {
    if (disposed) return;
    // In headless Node unit tests (no rAF), apply synchronously so deterministic tests observe it immediately.
    if (typeof requestAnimationFrame !== 'function') {
      syncPeersIntoMachine();
      return;
    }
    if (volatileSyncRaf !== null) return;
    volatileSyncRaf = requestAnimationFrame(() => {
      volatileSyncRaf = null;
      syncPeersIntoMachine();
    });
  };

  const replaceRoster = (roster: Array<Record<string, unknown>>) => {
    const now = Date.now();
    peerMap.clear();
    const liveIds = new Set<string>();
    for (const entry of roster) {
      let projected = projectChannelSessionToPresence(entry);
      if (!projected) continue;
      liveIds.add(projected.id);
      const cached = latestVolatileBySid.get(projected.id);
      if (cached) {
        const cachedUpdated =
          typeof cached.frame.updatedAtMs === 'number' ? cached.frame.updatedAtMs : 0;
        if (cachedUpdated >= (projected.updatedAtMs ?? 0)) {
          projected = applyVolatileFrameToPresence(projected, cached.frame);
        }
      }
      peerMap.set(projected.id, projected);
    }
    for (const [sid, entry] of latestVolatileBySid) {
      if (!liveIds.has(sid) && now - entry.seenAtMs > 5_000) {
        latestVolatileBySid.delete(sid);
      }
    }
    syncPeersIntoMachine();
  };

  const factory = deps.createChannelClient ?? ((opts) => new WorkspaceChannelClient(opts));
  channel = factory({
    url: channelUrl,
    workspaceId,
    name: deps.channelName ?? 'Designer',
    windowId: deps.windowId ?? null,
    windowBound: Boolean(deps.windowBound),
    topics: ['docs', 'threads', 'presence', 'staging'],
    onWelcome: (welcome) => {
      if (Array.isArray(welcome.roster)) {
        replaceRoster(welcome.roster);
      }
      if (Array.isArray(welcome.doodleStrokes)) {
        dispatch({
          type: 'session/doodleStrokesReplaced',
          strokes: welcome.doodleStrokes,
        });
      }
      if (lastSentFollowTarget) {
        syncFollowTargetToServer(lastSentFollowTarget, true);
      }
    },
    onResyncRequired: () => {
      deps.onSnapshotRefreshRequested?.();
    },
    onDurableEvent: (ev) => {
      if (
        ev.eventType === 'participant_joined' ||
        ev.eventType === 'participant_resumed' ||
        ev.eventType === 'participant_suspended' ||
        ev.eventType === 'participant_left'
      ) {
        if (Array.isArray(ev.payload.roster)) {
          replaceRoster(ev.payload.roster as Array<Record<string, unknown>>);
        }
        return;
      }
      if (ev.eventType === 'doodle_stroke_upserted') {
        const stroke = ev.payload.stroke;
        if (stroke && typeof stroke === 'object') {
          dispatch({
            type: 'session/doodleStrokeUpserted',
            stroke: stroke as DoodleStroke,
          });
        }
        return;
      }
      if (ev.eventType === 'doodle_stroke_erased') {
        const strokeId = typeof ev.payload.strokeId === 'string' ? ev.payload.strokeId : '';
        if (strokeId) {
          dispatch({ type: 'session/doodleStrokeErased', strokeId });
        }
        return;
      }
      if (ev.eventType === 'doodle_cleared') {
        const docPath = typeof ev.payload.document === 'string' ? ev.payload.document : null;
        dispatch({ type: 'session/doodleCleared', docPath });
        return;
      }
      if (ev.eventType === 'agent_frame_started') {
        const p = ev.payload;
        const id = typeof p.id === 'string' ? p.id : '';
        const name = typeof p.name === 'string' ? p.name : id;
        const file = typeof p.file === 'string' ? p.file : null;
        const agentName = typeof p.agentName === 'string' ? p.agentName : 'AI Agent';
        const model = typeof p.model === 'string' ? p.model : null;
        const label = typeof p.label === 'string' ? p.label : null;
        const rawFrame = Array.isArray(p.frame) ? p.frame : null;
        const frame: [number, number, number, number] | null =
          rawFrame &&
          rawFrame.length === 4 &&
          rawFrame.every((n) => typeof n === 'number' && Number.isFinite(n))
            ? [rawFrame[0] as number, rawFrame[1] as number, rawFrame[2] as number, rawFrame[3] as number]
            : null;
        if ((id || name) && frame) {
          dispatch({
            type: 'session/pendingArtboardUpserted',
            artboard: {
              id: id || name,
              name: name || id,
              file,
              frame,
              agentName,
              model,
              label,
              phase: 'loading',
              startedAtMs: Date.now(),
            },
          });
        }
        return;
      }
      if (ev.eventType === 'agent_frame_settled') {
        const p = ev.payload;
        const id =
          typeof p.id === 'string' && p.id
            ? p.id
            : typeof p.name === 'string'
              ? p.name
              : '';
        if (id) {
          dispatch({ type: 'session/pendingArtboardSettled', id });
          schedulePendingRemoval(id);
        }
        return;
      }
      if (ev.eventType === 'shotgun_slice_ready') {
        const p = ev.payload;
        const runId = typeof p.runId === 'string' ? p.runId : '';
        const workerId = typeof p.workerId === 'string' ? p.workerId : '';
        const name = typeof p.name === 'string' ? p.name : workerId;
        if (runId && (workerId || name)) {
          const slotId = `${runId}:${workerId || name}`;
          dispatch({ type: 'session/pendingArtboardSettled', id: slotId });
          schedulePendingRemoval(slotId);
        }
        return;
      }
      if (ev.eventType === 'synthesis_progress') {
        const p = ev.payload;
        if (p && typeof p.label === 'string') {
          dispatch({
            type: 'session/synthesisProgressReceived',
            progress: {
              runId: typeof p.runId === 'string' ? p.runId : 'run',
              targetId: typeof p.targetId === 'string' ? p.targetId : 'engine',
              styleId: typeof p.styleId === 'string' ? p.styleId : '',
              styleLabel: typeof p.styleLabel === 'string' ? p.styleLabel : '',
              stepIndex: typeof p.stepIndex === 'number' ? p.stepIndex : 0,
              totalSteps: typeof p.totalSteps === 'number' ? p.totalSteps : 1,
              steps: Array.isArray(p.steps) ? (p.steps as string[]) : [],
              label: p.label,
              detail: typeof p.detail === 'string' ? p.detail : null,
              fraction: typeof p.fraction === 'number' ? p.fraction : 0,
            },
          });
        }
        return;
      }
      if (ev.eventType === 'room_read_updated') {
        const threadId = typeof ev.payload.threadId === 'string' ? ev.payload.threadId : 'main';
        const cursors =
          ev.payload.readCursors && typeof ev.payload.readCursors === 'object'
            ? (ev.payload.readCursors as Record<string, string>)
            : null;
        if (cursors) {
          dispatch({ type: 'session/readCursorsUpdated', threadId, cursors });
        }
        return;
      }
      if (ev.eventType === 'reconcile_committed' || ev.eventType === 'style_synthesized') {
        dispatch({ type: 'session/workspaceCommitted' });
      }
      if (ev.eventType === 'room_entry_updated') {
        const rawMsg = ev.payload.message;
        if (rawMsg && typeof rawMsg === 'object') {
          deps.onRoomEntryUpdated?.(rawMsg as RoomMessage);
        }
        return;
      }
      if (
        ev.eventType === 'reconcile_committed' ||
        ev.eventType === 'undo' ||
        ev.eventType === 'redo'
      ) {
        deps.onSnapshotRefreshRequested?.();
      }
    },
    onVolatileEvent: (ev) => {
      if (ev.eventType !== 'presence_volatile') return;
      const frame =
        ev.payload.frame && typeof ev.payload.frame === 'object'
          ? (ev.payload.frame as Record<string, unknown>)
          : null;
      const sid = typeof frame?.sessionId === 'string' ? frame.sessionId : '';
      if (
        !frame ||
        !sid ||
        sid === channel?.currentSessionId ||
        sid === 'human:local' ||
        sid === 'human:designer'
      ) {
        return;
      }
      latestVolatileBySid.set(sid, { frame, seenAtMs: Date.now() });
      const prev = peerMap.get(sid);
      if (!prev || isSelfParticipant(prev)) return;
      peerMap.set(sid, applyVolatileFrameToPresence(prev, frame));
      scheduleVolatilePeerSync();
    },
  });

  deps.onChannelClientChanged?.(channel);
  const unbindChannel = sessionClient.bindChannel(channel);
  channel.connect();

  return {
    handleEvent(event, state) {
      if (event.type === 'session/pendingArtboardSettled') {
        schedulePendingRemoval(event.id);
      } else if (event.type === 'session/pcTreeUpdated') {
        for (const item of state.session.pendingArtboards) {
          if (item.phase === 'settling') {
            schedulePendingRemoval(item.id);
          }
        }
      } else if (event.type === 'session/pendingArtboardRemoved') {
        const prevTimer = settleTimers.get(event.id);
        if (prevTimer) {
          clearTimeout(prevTimer);
          settleTimers.delete(event.id);
        }
      }
      const fm = state.session.followMode;
      const desired = fm.kind === 'peer' && !fm.paused ? fm.peerId : null;
      syncFollowTargetToServer(desired);
    },
    dispose() {
      disposed = true;
      cancelVolatileSync();
      for (const t of settleTimers.values()) clearTimeout(t);
      settleTimers.clear();
      unbindChannel();
      channel?.dispose();
      channel = null;
      deps.onChannelClientChanged?.(null);
    },
  };
};
