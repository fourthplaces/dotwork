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
  onRoomCreateThread?: (req: {
    id: string;
    anchor: ThreadAnchor | null;
    text: string;
    messageId: string;
  }) => Promise<void>;
  onRoomPostMessage?: (req: {
    threadId: string;
    text: string;
    messageId: string;
  }) => Promise<void>;
  onRoomResolveThread?: (req: {
    threadId: string;
    resolved: boolean;
  }) => Promise<void>;
  onRoomCancelThread?: (threadId: string) => Promise<void>;
  onRoomRevertTx?: (req: {
    txId: string;
    txGroupId?: string | null;
  }) => Promise<void>;
  onRoomTyping?: (req: {
    threadId: string;
    typing: boolean;
  }) => Promise<void>;
  onRoomAnswerPrompt?: (req: {
    entryId: string;
    promptId: string;
    selectedIds?: string[];
    value?: number | null;
    note?: string | null;
  }) => Promise<void>;
  onRoomSelectGallery?: (req: {
    entryId: string;
    galleryId: string;
    itemId: string;
  }) => Promise<void>;
  onRoomReact?: (req: {
    entryId: string;
    emoji: string;
  }) => Promise<void>;
  onRoomMarkRead?: (req: {
    threadId: string;
    lastEntryId: string;
  }) => Promise<void>;
  onThreadUploadFile?: (req: {
    threadId: string;
    file: File;
  }) => Promise<void>;
  onDoodleLiveStroke?: (stroke: LiveDoodleStroke | null) => void;
  onDoodleStrokeCommit?: (req: {
    kind: DoodleStrokeKind;
    points: Array<[number, number]>;
    pointTimesMs?: number[];
    durationMs?: number;
    targetId?: string;
    targetLabel?: string;
    color?: string;
    width?: number;
    document?: string;
  }) => Promise<void>;
  onDoodleEraseStroke?: (strokeId: string) => Promise<void>;
  onDoodleClear?: (document?: string) => Promise<void>;
};

export function createNotesHostPort(opts: NotesHostOptions): RoomHostPort {
  const client = opts.sessionClient ?? null;
  return {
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
    async sendTyping(threadId, typing) {
      await opts.onRoomTyping?.({ threadId, typing });
    },
    async createThread(req) {
      await opts.onRoomCreateThread?.(req);
    },
    async postMessage(req) {
      await opts.onRoomPostMessage?.(req);
    },
    async resolveThread(req) {
      await opts.onRoomResolveThread?.(req);
    },
    async cancelThread(threadId) {
      await opts.onRoomCancelThread?.(threadId);
    },
    async revertTx(req) {
      await opts.onRoomRevertTx?.({ txId: req.txId, txGroupId: req.txGroupId });
    },
    async answerPrompt(req) {
      await opts.onRoomAnswerPrompt?.({
        entryId: req.entryId,
        promptId: req.promptId,
        selectedIds: req.selectedIds ? [...req.selectedIds] : undefined,
        value: req.value,
        note: req.note,
      });
    },
    async selectGallery(req) {
      await opts.onRoomSelectGallery?.(req);
    },
    async reactEntry(req) {
      await opts.onRoomReact?.(req);
    },
    async markRead(req) {
      await opts.onRoomMarkRead?.(req);
    },
    async uploadFile(req) {
      await opts.onThreadUploadFile?.({ threadId: req.threadId, file: req.file as File });
    },
    publishLiveStroke(stroke) {
      opts.onDoodleLiveStroke?.(stroke);
    },
    async commitDoodleStroke(req) {
      const points: Array<[number, number]> = req.points.map((pt) => [pt[0], pt[1]]);
      await opts.onDoodleStrokeCommit?.({
        kind: req.kind,
        points,
        pointTimesMs: req.pointTimesMs ? [...req.pointTimesMs] : undefined,
        durationMs: req.durationMs ?? undefined,
        targetId: req.targetId ?? undefined,
        targetLabel: req.targetLabel ?? undefined,
        color: req.color ?? undefined,
        width: req.width ?? undefined,
        document: req.docPath ?? undefined,
      });
    },
    async eraseDoodleStroke(strokeId) {
      await opts.onDoodleEraseStroke?.(strokeId);
    },
    async clearDoodle(docPath) {
      await opts.onDoodleClear?.(docPath ?? undefined);
    },
  };
}
