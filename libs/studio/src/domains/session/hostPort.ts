// Unified Session & WorkspaceChannel host port adapter for `session.machine` (`reaches: [sessionHost]`).
// Owns LiveView subscriptions (staging, keyed pcTree), `/pc/files` listing, presence sync,
// and Two-Lane WorkspaceChannel WebSocket in ONE port for the ONE `session` context.

import type { StageHost } from '@dotwork/stage-protocol';
import { buildFilmstripTimes } from '../../session/motionChoreography.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkSessionClient } from '../../session/client.ts';
import {
  applyVolatileFrameToPresence,
  projectChannelSessionToPresence,
  WorkspaceChannelClient,
  type WorkspaceChannelClientOptions,
} from '../../session/channelClient.ts';
import { watchLiveView } from '../../session/liveViews.ts';
import type {
  DoodleStroke,
  ParticipantPresence,
  RoomMessage,
  StudioFocus,
} from '../../session/types.ts';
import type { SessionHostPort } from '../../machines/contexts/session.io.ts';

export type SessionHostOptions = {
  sessionClient?: DotworkSessionClient | null;
  getStageHost?: () => StageHost | null;
  getFallbackPcPath?: () => string | null;
  buildFocusContext?: (state: DotworkState, opts?: { includeLiveUi?: boolean }) => StudioFocus;
  capturePresencePng?: (state: DotworkState) => Promise<string | null> | string | null;
  registerPresenceSync?: (fn: ((forcePreview?: boolean) => void) | null) => void;
  onFollowSwitchPcPage?: (path: string, targetNodeId?: string) => void;
  channelName?: string;
  windowId?: string | null;
  windowBound?: boolean;
  createChannelClient?: (opts: WorkspaceChannelClientOptions) => WorkspaceChannelClient;
  onChannelClientChanged?: (client: WorkspaceChannelClient | null) => void;
  onPresenceChange?: (participants: ParticipantPresence[]) => void;
  onRoomEntryUpdated?: (message: RoomMessage) => void;
  onSnapshotRefreshRequested?: () => void;
};

export function createSessionHostPort(
  getState: () => DotworkState,
  opts: SessionHostOptions,
): { port: SessionHostPort; hasClient: boolean; hasChannel: boolean } {
  const client = opts.sessionClient ?? null;
  const channelUrl = client?.workspaceChannelUrl?.() ?? null;
  const workspaceId = client?.workspaceId?.() ?? null;
  const hasChannel = Boolean(client && channelUrl && workspaceId);

  let channel: WorkspaceChannelClient | null = null; // @wall-allow: io-handle
  const selfWindowId = opts.windowId?.trim() || null;

  const isSelfParticipant = (p: ParticipantPresence): boolean => {
    const selfId = channel?.currentSessionId ?? null;
    if (selfId && p.id === selfId) return true;
    if (p.id === 'human:local' || p.id === 'human:designer') return true;
    if (selfWindowId && p.windowId && p.windowId === selfWindowId) return true;
    return false;
  };

  const makeTopicSignalStream = (topics: readonly ('pc' | 'staging' | 'room')[]) =>
    client && typeof client.onLiveSignal === 'function'
      ? (notify: () => void) => client.onLiveSignal(notify, topics)
      : undefined;

  const port: SessionHostPort = {
    subscribeStaging(onStaging) {
      if (!client || typeof client.stagingLiveView !== 'function') return () => {};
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
      if (!client || typeof client.pcTreeLiveView !== 'function') return () => {};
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
      if (!client || typeof client.listPcFiles !== 'function') return null;
      const listing = await client.listPcFiles({ includeFiles: false });
      if (!listing) return null;
      return {
        entries: listing.entries,
        index: listing.index ?? null,
      };
    },
    async syncPresence(forcePreview, lastPreviewAtMs, signal) {
      if (!client || typeof client.syncContext !== 'function' || !opts.buildFocusContext) {
        return { didPreview: false };
      }
      const st = getState();
      const focus = opts.buildFocusContext(st, { includeLiveUi: forcePreview });
      const now = Date.now();
      const wantPreview = forcePreview && now - lastPreviewAtMs > 250;
      if (!wantPreview || !opts.capturePresencePng) {
        await client.syncContext(focus, null);
        return { didPreview: false };
      }
      const png = await Promise.resolve(opts.capturePresencePng(st));
      if (signal.aborted) return { didPreview: false };
      await client.syncContext(focus, png ?? null);
      return { didPreview: Boolean(png) };
    },
    async syncFollowTarget(target, signal) {
      if (signal.aborted || !channel?.currentSessionId) return false;
      await channel.follow(target);
      return !signal.aborted;
    },
    switchFollowPcPage(path, targetNodeId) {
      opts.onFollowSwitchPcPage?.(path, targetNodeId);
    },
    captureFilmstrip(signal) {
      const host = opts.getStageHost?.() ?? null;
      if (!host || signal.aborted) return Promise.reject(new Error('No active StageHost'));
      const times = buildFilmstripTimes(2.4, 6);
      const reqId = `filmstrip-${Date.now()}`;
      return new Promise((resolve, reject) => {
        const unsub = host.subscribe((fact) => {
          if (fact.kind === 'framesCaptured' && fact.requestId === reqId) {
            signal.removeEventListener('abort', onAbort);
            unsub();
            resolve(
              fact.frames.map((url, idx) => ({
                time: times[idx] ?? idx * 0.4,
                url,
              })),
            );
          } else if (fact.kind === 'exportFailed' && fact.requestId === reqId) {
            signal.removeEventListener('abort', onAbort);
            unsub();
            reject(new Error('Filmstrip capture failed'));
          }
        });
        const onAbort = () => {
          unsub();
          reject(new Error('Filmstrip capture aborted'));
        };
        signal.addEventListener('abort', onAbort, { once: true });
        host.send({ kind: 'captureFrames', requestId: reqId, times });
      });
    },
    connectWorkspaceChannel(emit) {
      if (!client || !channelUrl || !workspaceId) return () => {};
      // @wall-allow-block: io-handle
      const peerMap = new Map<string, ParticipantPresence>();
      const latestVolatileBySid = new Map<
        string,
        { frame: Record<string, unknown>; seenAtMs: number }
      >();
      let volatileSyncRaf: number | null = null; // @wall-allow: scheduler
      let closed = false; // @wall-allow: subscription-cleanup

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
        opts.onPresenceChange?.(peers);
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

      const factory = opts.createChannelClient ?? ((cOpts) => new WorkspaceChannelClient(cOpts));
      const chClient = factory({
        url: channelUrl,
        workspaceId,
        name: opts.channelName ?? 'Designer',
        windowId: opts.windowId ?? null,
        windowBound: Boolean(opts.windowBound),
        topics: ['docs', 'threads', 'presence', 'staging'],
        onWelcome: (welcome) => {
          if (Array.isArray(welcome.roster)) {
            replaceRoster(welcome.roster);
          }
          if (Array.isArray(welcome.doodleStrokes)) {
            emit.doodleStrokesReplaced(welcome.doodleStrokes);
          }
          emit.welcome();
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
            sid === chClient.currentSessionId ||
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

      channel = chClient;
      opts.onChannelClientChanged?.(chClient);
      const unbindChannel =
        typeof client.bindChannel === 'function' ? client.bindChannel(chClient) : () => {};
      chClient.connect();

      return () => {
        closed = true;
        cancelVolatileSync();
        unbindChannel();
        chClient.dispose();
        if (channel === chClient) channel = null;
        opts.onChannelClientChanged?.(null);
      };
    },
  };

  return { port, hasClient: Boolean(client), hasChannel };
}
