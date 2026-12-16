import { defineNotesIo } from './notes.gen.ts';
import type {
  DoodleStrokeKind,
  DoodleStrokePoints,
  LiveDoodleStroke,
  RoomMessage,
  RoomThread,
  ThreadAnchor,
  UploadBlobInput,
} from './types.gen.ts';

export interface RoomHostPort {
  readonly subscribeRoomLiveViews: (
    onSynced: (threads: ReadonlyArray<RoomThread>, messages: ReadonlyArray<RoomMessage>) => void,
  ) => () => void;
  readonly sendTyping: (threadId: string, typing: boolean) => Promise<void> | void;
  readonly createThread: (req: {
    readonly id: string;
    readonly anchor: ThreadAnchor | null;
    readonly text: string;
    readonly messageId: string;
  }) => Promise<void> | void;
  readonly postMessage: (req: {
    readonly threadId: string;
    readonly text: string;
    readonly messageId: string;
  }) => Promise<void> | void;
  readonly resolveThread: (req: {
    readonly threadId: string;
    readonly resolved: boolean;
  }) => Promise<void> | void;
  readonly cancelThread: (threadId: string) => Promise<void> | void;
  readonly revertTx: (req: {
    readonly txId: string;
    readonly txGroupId: string | null;
  }) => Promise<void> | void;
  readonly answerPrompt: (req: {
    readonly entryId: string;
    readonly promptId: string;
    readonly selectedIds?: readonly string[];
    readonly value?: number | null;
    readonly note?: string | null;
  }) => Promise<void> | void;
  readonly selectGallery: (req: {
    readonly entryId: string;
    readonly galleryId: string;
    readonly itemId: string;
  }) => Promise<void> | void;
  readonly reactEntry: (req: {
    readonly entryId: string;
    readonly emoji: string;
  }) => Promise<void> | void;
  readonly markRead: (req: {
    readonly threadId: string;
    readonly lastEntryId: string;
  }) => Promise<void> | void;
  readonly uploadFile: (req: {
    readonly threadId: string;
    readonly file: UploadBlobInput;
  }) => Promise<void> | void;
  readonly publishLiveStroke: (stroke: LiveDoodleStroke | null) => Promise<void> | void;
  readonly commitDoodleStroke: (req: {
    readonly kind: DoodleStrokeKind;
    readonly points: DoodleStrokePoints;
    readonly pointTimesMs: readonly number[] | null;
    readonly durationMs: number | null;
    readonly targetId: string | null;
    readonly targetLabel: string | null;
    readonly color: string | null;
    readonly width: number | null;
    readonly docPath: string | null;
  }) => Promise<void> | void;
  readonly eraseDoodleStroke: (strokeId: string) => Promise<void> | void;
  readonly clearDoodle: (docPath: string | null) => Promise<void> | void;
}

function errMsg(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

export const notesIo = defineNotesIo<{ readonly roomHost: RoomHostPort }>({
  effects: {
    async sendTypingTrue(input, ctx) {
      try {
        await ctx.roomHost.sendTyping(input.threadId, true);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'typing failed'));
      }
    },
    async sendTypingFalse(input, ctx) {
      try {
        await ctx.roomHost.sendTyping(input.threadId, false);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'typing clear failed'));
      }
    },
    async createThread(input, ctx) {
      try {
        await ctx.roomHost.createThread(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'createThread failed'));
      }
    },
    async postMessage(input, ctx) {
      try {
        await ctx.roomHost.postMessage(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'postMessage failed'));
      }
    },
    async resolveThread(input, ctx) {
      try {
        await ctx.roomHost.resolveThread(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'resolveThread failed'));
      }
    },
    async cancelThread(input, ctx) {
      try {
        await ctx.roomHost.cancelThread(input.threadId);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'cancelThread failed'));
      }
    },
    async revertTx(input, ctx) {
      try {
        await ctx.roomHost.revertTx(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'revertTx failed'));
      }
    },
    async answerPrompt(input, ctx) {
      try {
        await ctx.roomHost.answerPrompt({
          entryId: input.entryId,
          promptId: input.promptId,
          selectedIds: input.selectedIds ?? undefined,
          value: input.value,
          note: input.note,
        });
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'answerPrompt failed'));
      }
    },
    async selectGallery(input, ctx) {
      try {
        await ctx.roomHost.selectGallery(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'selectGallery failed'));
      }
    },
    async reactEntry(input, ctx) {
      try {
        await ctx.roomHost.reactEntry(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'reactEntry failed'));
      }
    },
    async markRead(input, ctx) {
      try {
        await ctx.roomHost.markRead(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'markRead failed'));
      }
    },
    async uploadFile(input, ctx) {
      try {
        await ctx.roomHost.uploadFile(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'uploadFile failed'));
      }
    },
    async publishLiveStroke(input, ctx) {
      try {
        await ctx.roomHost.publishLiveStroke(input.stroke);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'publishLiveStroke failed'));
      }
    },
    async commitDoodleStroke(input, ctx) {
      try {
        await ctx.roomHost.commitDoodleStroke(input);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'commitDoodleStroke failed'));
      }
    },
    async eraseDoodleStroke(input, ctx) {
      try {
        await ctx.roomHost.eraseDoodleStroke(input.strokeId);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'eraseDoodleStroke failed'));
      }
    },
    async clearDoodle(input, ctx) {
      try {
        await ctx.roomHost.clearDoodle(input.docPath);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'clearDoodle failed'));
      }
    },
  },
  resources: {
    roomLiveViews(_item, ctx) {
      return ctx.roomHost.subscribeRoomLiveViews((threads, messages) => {
        if (!ctx.signal.aborted) {
          ctx.emit.synced(threads, messages);
        }
      });
    },
  },
});
