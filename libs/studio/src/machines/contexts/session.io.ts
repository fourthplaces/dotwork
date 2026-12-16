import { defineSessionIo } from './session.gen.ts';
import type {
  DoodleStroke,
  ParticipantPresence,
  PcEntryInfo,
  PcLayerTree,
  PcProjectIndex,
  RoomMessage,
  SessionFilmstripFrame,
  SessionPendingArtboard,
  SessionSynthesisProgress,
  StagingSet,
} from './types.gen.ts';

export interface SessionHostPort {
  readonly subscribeStaging: (onStaging: (staging: StagingSet) => void) => () => void;
  readonly subscribePcTree: (
    entryKey: string,
    onTree: (tree: PcLayerTree | null) => void,
  ) => () => void;
  readonly refreshPcPages: (signal: AbortSignal) => Promise<{
    readonly entries: ReadonlyArray<PcEntryInfo>;
    readonly index: PcProjectIndex | null;
  } | null>;
  readonly syncPresence: (
    forcePreview: boolean,
    lastPreviewAtMs: number,
    signal: AbortSignal,
  ) => Promise<{ readonly didPreview: boolean }>;
  readonly syncFollowTarget: (
    peerId: string | null,
    signal: AbortSignal,
  ) => Promise<boolean> | boolean;
  readonly switchFollowPcPage: (path: string, targetNodeId?: string) => void;
  readonly captureFilmstrip?: (
    signal: AbortSignal,
  ) => Promise<ReadonlyArray<SessionFilmstripFrame>>;
  readonly connectWorkspaceChannel: (emit: {
    readonly welcome: () => void;
    readonly collaboratorsUpdated: (collaborators: ReadonlyArray<ParticipantPresence>) => void;
    readonly doodleStrokesReplaced: (strokes: ReadonlyArray<DoodleStroke>) => void;
    readonly doodleStrokeUpserted: (stroke: DoodleStroke) => void;
    readonly doodleStrokeErased: (strokeId: string) => void;
    readonly doodleCleared: (docPath: string | null) => void;
    readonly pendingArtboardUpserted: (artboard: SessionPendingArtboard) => void;
    readonly pendingArtboardSettled: (id: string) => void;
    readonly synthesisProgressReceived: (progress: SessionSynthesisProgress) => void;
    readonly readCursorsUpdated: (
      threadId: string,
      cursors: Readonly<Record<string, string>>,
    ) => void;
    readonly workspaceCommitted: () => void;
    readonly roomEntryUpdated: (message: RoomMessage) => void;
    readonly resyncRequired: () => void;
  }) => () => void;
}

export const sessionIo = defineSessionIo<{ readonly sessionHost: SessionHostPort }>({
  effects: {
    async refreshPcPages(_input, ctx) {
      try {
        const res = await ctx.sessionHost.refreshPcPages(ctx.signal);
        if (!res) return ctx.ok([], null);
        return ctx.ok(res.entries, res.index);
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Failed to refresh Paperclip pages.',
        );
      }
    },
    async syncPresence(input, ctx) {
      try {
        const res = await ctx.sessionHost.syncPresence(
          input.forcePreview,
          ctx.data.lastPreviewAtMs,
          ctx.signal,
        );
        return ctx.ok(res.didPreview);
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Failed to sync session presence.',
        );
      }
    },
    async syncFollowTarget(_input, ctx) {
      const target = ctx.data.channel.desiredFollowTarget;
      const ack = ctx.data.channel.acknowledgedFollowTarget;
      const ready = ctx.data.channel.channelReady;
      if (!ready) return ctx.fail();
      if (target === ack) return ctx.ok(target);
      try {
        const sent = await ctx.sessionHost.syncFollowTarget(target, ctx.signal);
        return sent ? ctx.ok(target) : ctx.fail();
      } catch {
        return ctx.fail();
      }
    },
    async switchFollowPcPage(_input, ctx) {
      const nextPath = ctx.data.channel.pendingSwitchPath;
      if (!nextPath) return ctx.ok();
      try {
        ctx.sessionHost.switchFollowPcPage(
          nextPath,
          ctx.data.channel.pendingSwitchTarget ?? undefined,
        );
        return ctx.ok();
      } catch {
        return ctx.fail();
      }
    },
    async captureFilmstrip(_input, ctx) {
      if (!ctx.sessionHost.captureFilmstrip) return ctx.fail();
      try {
        const frames = await ctx.sessionHost.captureFilmstrip(ctx.signal);
        return ctx.ok(frames);
      } catch {
        return ctx.fail();
      }
    },
  },
  resources: {
    stagingStream(_item, ctx) {
      return ctx.sessionHost.subscribeStaging((staging) => {
        if (!ctx.signal.aborted) {
          ctx.emit.updated(staging);
        }
      });
    },
    pcTreeStream(entryKey, ctx) {
      return ctx.sessionHost.subscribePcTree(entryKey, (tree) => {
        if (!ctx.signal.aborted) {
          ctx.emit.updated(tree);
        }
      });
    },
    workspaceChannel(_item, ctx) {
      return ctx.sessionHost.connectWorkspaceChannel({
        welcome: () => {
          if (!ctx.signal.aborted) ctx.emit.welcome();
        },
        collaboratorsUpdated: (c) => {
          if (!ctx.signal.aborted) ctx.emit.collaboratorsUpdated(c);
        },
        doodleStrokesReplaced: (s) => {
          if (!ctx.signal.aborted) ctx.emit.doodleStrokesReplaced(s);
        },
        doodleStrokeUpserted: (s) => {
          if (!ctx.signal.aborted) ctx.emit.doodleStrokeUpserted(s);
        },
        doodleStrokeErased: (id) => {
          if (!ctx.signal.aborted) ctx.emit.doodleStrokeErased(id);
        },
        doodleCleared: (docPath) => {
          if (!ctx.signal.aborted) ctx.emit.doodleCleared(docPath);
        },
        pendingArtboardUpserted: (artboard) => {
          if (!ctx.signal.aborted) ctx.emit.pendingArtboardUpserted(artboard.id, artboard);
        },
        pendingArtboardSettled: (id) => {
          if (!ctx.signal.aborted) ctx.emit.pendingArtboardSettled(id);
        },
        synthesisProgressReceived: (progress) => {
          if (!ctx.signal.aborted) ctx.emit.synthesisProgressReceived(progress);
        },
        readCursorsUpdated: (threadId, cursors) => {
          if (!ctx.signal.aborted) ctx.emit.readCursorsUpdated(threadId, cursors);
        },
        workspaceCommitted: () => {
          if (!ctx.signal.aborted) ctx.emit.workspaceCommitted();
        },
        roomEntryUpdated: (message) => {
          if (!ctx.signal.aborted) ctx.emit.roomEntryUpdated(message);
        },
        resyncRequired: () => {
          if (!ctx.signal.aborted) ctx.emit.resyncRequired();
        },
      });
    },
  },
});
