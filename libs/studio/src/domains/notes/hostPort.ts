// Room & Doodle host port adapter for `notes.machine` (`reaches: [roomHost]`).

import type { DotworkSessionClient } from '../../session/client.ts';
import { watchLiveView } from '../../session/liveViews.ts';
import type {
  DoodleStrokeKind,
  LiveDoodleStroke,
  RoomMessage,
  RoomThread,
  ThreadAnchor,
} from '../../session/types.ts';
import type { RoomHostPort } from '../../machines/contexts/notes.io.ts';

export type NotesHostOptions = {
  sessionClient?: DotworkSessionClient | null;
  getProjectId?: () => string;
  scheduleDeadline?: (ms: number, onTimeout: () => void) => () => void;
  onRoomCreateThread?: (
    req: {
      id: string;
      anchor: ThreadAnchor | null;
      text: string;
      messageId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomPostMessage?: (
    req: {
      threadId: string;
      text: string;
      messageId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomResolveThread?: (
    req: {
      threadId: string;
      resolved: boolean;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomCancelThread?: (threadId: string, signal?: AbortSignal) => Promise<void>;
  onRoomRevertTx?: (
    req: {
      txId: string;
      txGroupId?: string | null;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomTyping?: (
    req: {
      threadId: string;
      typing: boolean;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomAnswerPrompt?: (
    req: {
      entryId: string;
      promptId: string;
      selectedIds?: string[];
      value?: number | null;
      note?: string | null;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomSelectGallery?: (
    req: {
      entryId: string;
      galleryId: string;
      itemId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomReact?: (
    req: {
      entryId: string;
      emoji: string;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onRoomMarkRead?: (
    req: {
      threadId: string;
      lastEntryId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onThreadUploadFile?: (
    req: {
      threadId: string;
      file: File;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onDoodleLiveStroke?: (stroke: LiveDoodleStroke | null) => void;
  onDoodleStrokeCommit?: (
    req: {
      kind: DoodleStrokeKind;
      points: Array<[number, number]>;
      pointTimesMs?: number[];
      durationMs?: number;
      targetId?: string;
      targetLabel?: string;
      color?: string;
      width?: number;
      document?: string;
    },
    signal?: AbortSignal,
  ) => Promise<void>;
  onDoodleEraseStroke?: (strokeId: string, signal?: AbortSignal) => Promise<void>;
  onDoodleClear?: (document?: string, signal?: AbortSignal) => Promise<void>;
};

export function createNotesHostPort(opts: NotesHostOptions): RoomHostPort {
  const client = opts.sessionClient ?? null;
  return {
    scheduleDeadline(ms, onTimeout) {
      if (opts.scheduleDeadline) return opts.scheduleDeadline(ms, onTimeout);
      // @wall-allow: scheduler
      const timer = setTimeout(onTimeout, ms);
      return () => clearTimeout(timer);
    },
    subscribeRoomLiveViews(onSynced) {
      if (
        !client ||
        typeof client.roomThreadsLiveView !== 'function' ||
        typeof client.roomMessagesLiveView !== 'function'
      ) {
        return () => {};
      }
      // @wall-allow-block: io-handle
      let latestThreads: RoomThread[] = [];
      let latestMessages: RoomMessage[] = [];
      const signalStream =
        typeof client.onLiveSignal === 'function'
          ? (notify: () => void) => client.onLiveSignal(notify, ['room'])
          : undefined;
      const unsubThreads = watchLiveView(client.roomThreadsLiveView(), {}, {
        signalStream,
        onSnapshot: (snap) => {
          latestThreads = Array.isArray(snap.value) ? snap.value : [];
          onSynced(latestThreads, latestMessages);
        },
      });
      const unsubMessages = watchLiveView(client.roomMessagesLiveView(), {}, {
        signalStream,
        onSnapshot: (snap) => {
          latestMessages = Array.isArray(snap.value) ? snap.value : [];
          onSynced(latestThreads, latestMessages);
        },
      });
      return () => {
        unsubThreads();
        unsubMessages();
      };
    },
    async sendTyping(threadId, typing, signal) {
      if (signal?.aborted) return;
      await opts.onRoomTyping?.({ threadId, typing }, signal);
    },
    async createThread(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomCreateThread?.(req, signal);
    },
    async postMessage(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomPostMessage?.(req, signal);
    },
    async resolveThread(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomResolveThread?.(req, signal);
    },
    async cancelThread(threadId, signal) {
      if (signal?.aborted) return;
      await opts.onRoomCancelThread?.(threadId, signal);
    },
    async revertTx(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomRevertTx?.({ txId: req.txId, txGroupId: req.txGroupId }, signal);
    },
    async answerPrompt(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomAnswerPrompt?.(
        {
          entryId: req.entryId,
          promptId: req.promptId,
          selectedIds: req.selectedIds ? [...req.selectedIds] : undefined,
          value: req.value,
          note: req.note,
        },
        signal,
      );
    },
    async selectGallery(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomSelectGallery?.(req, signal);
    },
    async reactEntry(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomReact?.(req, signal);
    },
    async markRead(req, signal) {
      if (signal?.aborted) return;
      await opts.onRoomMarkRead?.(req, signal);
    },
    async uploadFile(req, signal) {
      if (signal?.aborted) return;
      await opts.onThreadUploadFile?.({ threadId: req.threadId, file: req.file as File }, signal);
    },
    publishLiveStroke(stroke) {
      opts.onDoodleLiveStroke?.(stroke);
    },
    async commitDoodleStroke(req, signal) {
      if (signal?.aborted) return;
      const points: Array<[number, number]> = req.points.map((pt) => [pt[0], pt[1]]);
      await opts.onDoodleStrokeCommit?.(
        {
          kind: req.kind,
          points,
          pointTimesMs: req.pointTimesMs ? [...req.pointTimesMs] : undefined,
          durationMs: req.durationMs ?? undefined,
          targetId: req.targetId ?? undefined,
          targetLabel: req.targetLabel ?? undefined,
          color: req.color ?? undefined,
          width: req.width ?? undefined,
          document: req.docPath ?? undefined,
        },
        signal,
      );
    },
    async eraseDoodleStroke(strokeId, signal) {
      if (signal?.aborted) return;
      await opts.onDoodleEraseStroke?.(strokeId, signal);
    },
    async clearDoodle(docPath, signal) {
      if (signal?.aborted) return;
      await opts.onDoodleClear?.(docPath ?? undefined, signal);
    },
  };
}
