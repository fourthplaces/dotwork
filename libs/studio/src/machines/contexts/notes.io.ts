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
  readonly scheduleDeadline?: (ms: number, onTimeout: () => void) => () => void;
  readonly subscribeRoomLiveViews: (
    onSynced: (threads: ReadonlyArray<RoomThread>, messages: ReadonlyArray<RoomMessage>) => void,
  ) => () => void;
  readonly sendTyping: (
    threadId: string,
    typing: boolean,
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly createThread: (
    req: {
      readonly id: string;
      readonly anchor: ThreadAnchor | null;
      readonly text: string;
      readonly messageId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly postMessage: (
    req: {
      readonly threadId: string;
      readonly text: string;
      readonly messageId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly resolveThread: (
    req: {
      readonly threadId: string;
      readonly resolved: boolean;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly cancelThread: (threadId: string, signal?: AbortSignal) => Promise<void> | void;
  readonly revertTx: (
    req: {
      readonly txId: string;
      readonly txGroupId: string | null;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly answerPrompt: (
    req: {
      readonly entryId: string;
      readonly promptId: string;
      readonly selectedIds?: readonly string[];
      readonly value?: number | null;
      readonly note?: string | null;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly selectGallery: (
    req: {
      readonly entryId: string;
      readonly galleryId: string;
      readonly itemId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly reactEntry: (
    req: {
      readonly entryId: string;
      readonly emoji: string;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly markRead: (
    req: {
      readonly threadId: string;
      readonly lastEntryId: string;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly uploadFile: (
    req: {
      readonly threadId: string;
      readonly file: UploadBlobInput;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly publishLiveStroke: (
    stroke: LiveDoodleStroke | null,
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly commitDoodleStroke: (
    req: {
      readonly kind: DoodleStrokeKind;
      readonly points: DoodleStrokePoints;
      readonly pointTimesMs: readonly number[] | null;
      readonly durationMs: number | null;
      readonly targetId: string | null;
      readonly targetLabel: string | null;
      readonly color: string | null;
      readonly width: number | null;
      readonly docPath: string | null;
    },
    signal?: AbortSignal,
  ) => Promise<void> | void;
  readonly eraseDoodleStroke: (strokeId: string, signal?: AbortSignal) => Promise<void> | void;
  readonly clearDoodle: (docPath: string | null, signal?: AbortSignal) => Promise<void> | void;
}

const DEFAULT_EFFECT_DEADLINE_MS = 30_000;

function errMsg(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

/**
 * Ensures every unscoped `queue_by`/`latest` room effect has a real, clearable deadline
 * (via `roomHost.scheduleDeadline`, independent of `AbortSignal.timeout`/`AbortSignal.any`)
 * and honors `ctx.signal` so a never-settling host promise can never wedge a queue key.
 */
async function withBoundedSignal(
  roomHost: RoomHostPort,
  run: (signal: AbortSignal) => Promise<void> | void,
  parentSignal: AbortSignal,
  label: string,
  deadlineMs = DEFAULT_EFFECT_DEADLINE_MS,
): Promise<void> {
  if (parentSignal.aborted) throw new Error(`${label} cancelled`);
  const ctl = new AbortController();
  let timedOut = false; // @wall-allow: scheduler
  const onParentAbort = () => ctl.abort();
  parentSignal.addEventListener('abort', onParentAbort, { once: true });
  const onTimeoutAbort = () => {
    timedOut = true;
    ctl.abort();
  };
  let cancelDeadline: (() => void) | null = null; // @wall-allow: scheduler
  let timeoutSig: AbortSignal | null = null; // @wall-allow: scheduler
  if (typeof roomHost.scheduleDeadline === 'function') {
    cancelDeadline = roomHost.scheduleDeadline(deadlineMs, onTimeoutAbort);
  } else if (typeof AbortSignal !== 'undefined' && typeof AbortSignal.timeout === 'function') {
    timeoutSig = AbortSignal.timeout(deadlineMs);
    timeoutSig.addEventListener('abort', onTimeoutAbort, { once: true });
  }
  const cleanup = () => {
    parentSignal.removeEventListener('abort', onParentAbort);
    cancelDeadline?.();
    if (timeoutSig) timeoutSig.removeEventListener('abort', onTimeoutAbort);
  };
  try {
    const result = run(ctl.signal);
    if (!result || typeof (result as Promise<void>).then !== 'function') {
      return;
    }
    await new Promise<void>((resolve, reject) => {
      const onAbort = () => {
        reject(
          new Error(
            timedOut ? `${label} timed out after ${deadlineMs}ms` : `${label} cancelled`,
          ),
        );
      };
      if (ctl.signal.aborted) {
        onAbort();
        return;
      }
      ctl.signal.addEventListener('abort', onAbort, { once: true });
      Promise.resolve(result).then(
        () => {
          ctl.signal.removeEventListener('abort', onAbort);
          resolve();
        },
        (err) => {
          ctl.signal.removeEventListener('abort', onAbort);
          reject(err);
        },
      );
    });
  } finally {
    cleanup();
  }
}

export const notesIo = defineNotesIo<{ readonly roomHost: RoomHostPort }>({
  effects: {
    async sendTypingTrue(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.sendTyping(input.threadId, true, sig),
          ctx.signal,
          'sendTyping',
          10_000,
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'typing failed'));
      }
    },
    async sendTypingFalse(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.sendTyping(input.threadId, false, sig),
          ctx.signal,
          'sendTyping',
          10_000,
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'typing clear failed'));
      }
    },
    async createThread(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.createThread(input, sig),
          ctx.signal,
          'createThread',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'createThread failed'));
      }
    },
    async postMessage(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.postMessage(input, sig),
          ctx.signal,
          'postMessage',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'postMessage failed'));
      }
    },
    async resolveThread(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.resolveThread(input, sig),
          ctx.signal,
          'resolveThread',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'resolveThread failed'));
      }
    },
    async cancelThread(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.cancelThread(input.threadId, sig),
          ctx.signal,
          'cancelThread',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'cancelThread failed'));
      }
    },
    async revertTx(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.revertTx(input, sig),
          ctx.signal,
          'revertTx',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'revertTx failed'));
      }
    },
    async answerPrompt(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) =>
            ctx.roomHost.answerPrompt(
              {
                entryId: input.entryId,
                promptId: input.promptId,
                selectedIds: input.selectedIds ?? undefined,
                value: input.value,
                note: input.note,
              },
              sig,
            ),
          ctx.signal,
          'answerPrompt',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'answerPrompt failed'));
      }
    },
    async selectGallery(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.selectGallery(input, sig),
          ctx.signal,
          'selectGallery',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'selectGallery failed'));
      }
    },
    async reactEntry(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.reactEntry(input, sig),
          ctx.signal,
          'reactEntry',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'reactEntry failed'));
      }
    },
    async markRead(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.markRead(input, sig),
          ctx.signal,
          'markRead',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'markRead failed'));
      }
    },
    async uploadFile(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.uploadFile(input, sig),
          ctx.signal,
          'uploadFile',
          60_000,
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'uploadFile failed'));
      }
    },
    async publishLiveStroke(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.publishLiveStroke(input.stroke, sig),
          ctx.signal,
          'publishLiveStroke',
          10_000,
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'publishLiveStroke failed'));
      }
    },
    async commitDoodleStroke(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.commitDoodleStroke(input, sig),
          ctx.signal,
          'commitDoodleStroke',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'commitDoodleStroke failed'));
      }
    },
    async eraseDoodleStroke(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.eraseDoodleStroke(input.strokeId, sig),
          ctx.signal,
          'eraseDoodleStroke',
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(errMsg(err, 'eraseDoodleStroke failed'));
      }
    },
    async clearDoodle(input, ctx) {
      try {
        await withBoundedSignal(
          ctx.roomHost,
          (sig) => ctx.roomHost.clearDoodle(input.docPath, sig),
          ctx.signal,
          'clearDoodle',
        );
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
