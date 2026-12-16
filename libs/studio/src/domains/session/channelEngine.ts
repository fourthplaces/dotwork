// Channel domain engine — thin `.machine` bridge backed 100% by `session.machine`
// (`workspaceChannel` resource + ephemeral keyed `pendingArtboard` 380ms settle machine +
// `syncFollowTarget` effect). Zero manual `settleTimers` map or timer leaks on dispose.

import type { EngineCreator } from '../../app/machineTypes.ts';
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
import { studioSessionKernel } from '../../machines/kernels.ts';
import { createSessionContext } from '../../machines/contexts/session.gen.ts';
import { sessionIo, type SessionHostPort } from '../../machines/contexts/session.io.ts';
import { sessionPure } from '../../machines/contexts/session.pure.ts';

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

  let channel: WorkspaceChannelClient | null = null;
  let lastSentFollowTarget: string | null = null;
  const selfWindowId = deps.windowId?.trim() || null;

  const isSelfParticipant = (p: ParticipantPresence): boolean => {
    const selfId = channel?.currentSessionId ?? null;
    if (selfId && p.id === selfId) return true;
    if (p.id === 'human:local' || p.id === 'human:designer') return true;
    if (selfWindowId && p.windowId && p.windowId === selfWindowId) return true;
    return false;
  };

  const sessionHost: SessionHostPort = {
    subscribeStaging() {
      return () => {};
    },
    subscribePcTree() {
      return () => {};
    },
    async refreshPcPages() {
      return null;
    },
    async syncPresence() {
      return { didPreview: false };
    },
    async syncFollowTarget(target) {
      if (target === lastSentFollowTarget) return;
      lastSentFollowTarget = target;
      if (channel?.currentSessionId) {
        await channel.follow(target);
      }
    },
    switchFollowPcPage() {},
    connectWorkspaceChannel(emit) {
      const peerMap = new Map<string, ParticipantPresence>();
      const latestVolatileBySid = new Map<
        string,
        { frame: Record<string, unknown>; seenAtMs: number }
      >();
      let volatileSyncRaf: number | null = null;
      let closed = false;

      const cancelVolatileSync = () => {
        if (volatileSyncRaf !== null && typeof cancelAnimationFrame === 'function') {
          cancelAnimationFrame(volatileSyncRaf);
          volatileSyncRaf = null;
        }
      };

      const emitPeers = () => {
        if (closed) return;
        cancelVolatileSync();
        const peers = Array.from(peerMap.values()).filter(
          (p) => !isSelfParticipant(p) && !(p.kind === 'agent' && p.activity?.status === 'idle'),
        );
        emit.collaboratorsUpdated(peers);
      };

      const scheduleVolatilePeerSync = () => {
        if (closed) return;
        if (typeof requestAnimationFrame !== 'function') {
          emitPeers();
          return;
        }
        if (volatileSyncRaf !== null) return;
        volatileSyncRaf = requestAnimationFrame(() => {
          volatileSyncRaf = null;
          emitPeers();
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
        emitPeers();
      };

      const factory = deps.createChannelClient ?? ((opts) => new WorkspaceChannelClient(opts));
      const client = factory({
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
            emit.doodleStrokesReplaced(welcome.doodleStrokes);
          }
          if (lastSentFollowTarget && client.currentSessionId) {
            void client.follow(lastSentFollowTarget).catch((err) => {
              console.debug('[dotwork:channel] presence.follow skipped:', err);
            });
          }
        },
        onResyncRequired: () => {
          emit.resyncRequired();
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
              emit.doodleStrokeUpserted(stroke as DoodleStroke);
            }
            return;
          }
          if (ev.eventType === 'doodle_stroke_erased') {
            const strokeId = typeof ev.payload.strokeId === 'string' ? ev.payload.strokeId : '';
            if (strokeId) emit.doodleStrokeErased(strokeId);
            return;
          }
          if (ev.eventType === 'doodle_cleared') {
            const docPath = typeof ev.payload.document === 'string' ? ev.payload.document : null;
            emit.doodleCleared(docPath);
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
                ? [
                    rawFrame[0] as number,
                    rawFrame[1] as number,
                    rawFrame[2] as number,
                    rawFrame[3] as number,
                  ]
                : null;
            if ((id || name) && frame) {
              emit.pendingArtboardUpserted({
                id: id || name,
                name: name || id,
                file,
                frame,
                agentName,
                model,
                label,
                phase: 'loading',
                startedAtMs: Date.now(),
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
            if (id) emit.pendingArtboardSettled(id);
            return;
          }
          if (ev.eventType === 'shotgun_slice_ready') {
            const p = ev.payload;
            const runId = typeof p.runId === 'string' ? p.runId : '';
            const workerId = typeof p.workerId === 'string' ? p.workerId : '';
            const name = typeof p.name === 'string' ? p.name : workerId;
            if (runId && (workerId || name)) {
              emit.pendingArtboardSettled(`${runId}:${workerId || name}`);
            }
            return;
          }
          if (ev.eventType === 'synthesis_progress') {
            const p = ev.payload;
            if (p && typeof p.label === 'string') {
              emit.synthesisProgressReceived({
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
            if (cursors) emit.readCursorsUpdated(threadId, cursors);
            return;
          }
          if (ev.eventType === 'reconcile_committed' || ev.eventType === 'style_synthesized') {
            emit.workspaceCommitted();
          }
          if (ev.eventType === 'room_entry_updated') {
            const rawMsg = ev.payload.message;
            if (rawMsg && typeof rawMsg === 'object') {
              emit.roomEntryUpdated(rawMsg as RoomMessage);
            }
            return;
          }
          if (
            ev.eventType === 'reconcile_committed' ||
            ev.eventType === 'undo' ||
            ev.eventType === 'redo'
          ) {
            emit.resyncRequired();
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
            sid === client.currentSessionId ||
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

      channel = client;
      deps.onChannelClientChanged?.(client);
      const unbindChannel = sessionClient.bindChannel(client);
      client.connect();

      return () => {
        closed = true;
        cancelVolatileSync();
        unbindChannel();
        client.dispose();
        if (channel === client) channel = null;
        deps.onChannelClientChanged?.(null);
      };
    },
  };

  const ctx = createSessionContext({
    pure: sessionPure,
    kernels: { sessionKernel: studioSessionKernel },
    io: sessionIo,
    ports: { sessionHost },
    onEvent(ev) {
      if (ev.type === 'workspaceChannel.collaboratorsUpdated') {
        const peers = [...ev.collaborators];
        dispatch({ type: 'session/collaboratorsUpdated', collaborators: peers });
        deps.onPresenceChange?.(peers);
      } else if (ev.type === 'workspaceChannel.doodleStrokesReplaced') {
        dispatch({ type: 'session/doodleStrokesReplaced', strokes: [...ev.strokes] });
      } else if (ev.type === 'workspaceChannel.doodleStrokeUpserted') {
        dispatch({ type: 'session/doodleStrokeUpserted', stroke: ev.stroke });
      } else if (ev.type === 'workspaceChannel.doodleStrokeErased') {
        dispatch({ type: 'session/doodleStrokeErased', strokeId: ev.strokeId });
      } else if (ev.type === 'workspaceChannel.doodleCleared') {
        dispatch({ type: 'session/doodleCleared', docPath: ev.docPath });
      } else if (ev.type === 'workspaceChannel.pendingArtboardUpserted') {
        ctx.in.pendingArtboardUpserted({ id: ev.artboard.id, artboard: ev.artboard });
        dispatch({ type: 'session/pendingArtboardUpserted', artboard: ev.artboard });
      } else if (ev.type === 'workspaceChannel.pendingArtboardSettled') {
        ctx.in.pendingArtboardSettled({ id: ev.id });
        dispatch({ type: 'session/pendingArtboardSettled', id: ev.id });
      } else if (ev.type === 'after:380ms') {
        dispatch({ type: 'session/pendingArtboardRemoved', id: ev.id });
      } else if (ev.type === 'workspaceChannel.synthesisProgressReceived') {
        dispatch({ type: 'session/synthesisProgressReceived', progress: ev.progress });
      } else if (ev.type === 'workspaceChannel.readCursorsUpdated') {
        dispatch({
          type: 'session/readCursorsUpdated',
          threadId: ev.threadId,
          cursors: { ...ev.cursors },
        });
      } else if (ev.type === 'workspaceChannel.workspaceCommitted') {
        dispatch({ type: 'session/workspaceCommitted' });
      } else if (ev.type === 'workspaceChannel.roomEntryUpdated') {
        deps.onRoomEntryUpdated?.(ev.message);
      } else if (ev.type === 'workspaceChannel.resyncRequired') {
        deps.onSnapshotRefreshRequested?.();
      }
    },
  });

  ctx.in.started({
    hasClient: false,
    hasChannel: true,
    initialPcPath: null,
    enableInitialPresence: false,
  });

  return {
    handleEvent(event, state) {
      if (event.type === 'session/pendingArtboardSettled') {
        ctx.in.pendingArtboardSettled({ id: event.id });
      } else if (event.type === 'session/pcTreeUpdated') {
        for (const item of state.session.pendingArtboards) {
          if (item.phase === 'settling') {
            ctx.in.pendingArtboardSettled({ id: item.id });
          }
        }
      } else if (event.type === 'session/pendingArtboardRemoved') {
        ctx.in.pendingArtboardRemoved({ id: event.id });
      }
      const fm = state.session.followMode;
      const desired = fm.kind === 'peer' && !fm.paused ? fm.peerId : null;
      if (desired !== ctx.getSnapshot().channelData.lastSentFollowTarget) {
        ctx.in.followTargetUpdated({ peerId: desired });
      }
    },
    dispose() {
      ctx.dispose();
    },
  };
};
