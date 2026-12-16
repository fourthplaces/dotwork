import { defineNotesPure, type NotesRoomData, type NotesSnapshot } from './notes.gen.ts';
import type {
  AttachmentRef,
  NoteItem,
  NoteReply,
  RoomMessage,
  RoomThread,
  SeedProjectInfo,
  ThreadAnchor,
} from './types.gen.ts';

export interface NotesKernel {
  readonly ensureSeed: (
    items: ReadonlyArray<NoteItem>,
    proj: SeedProjectInfo | null,
    at: string,
  ) => NoteItem[];
  readonly mergeLoaded: (
    prevItems: ReadonlyArray<NoteItem>,
    incoming: ReadonlyArray<NoteItem>,
    activeProject: SeedProjectInfo | null,
    at: string,
  ) => NoteItem[];
  readonly pickVariation: (
    items: ReadonlyArray<NoteItem>,
    noteId: string,
    replyId: string,
    choiceId: string,
    isCraftedCanvas: boolean,
  ) => NoteItem[];
  readonly reconcileRoom: (
    prevItems: ReadonlyArray<NoteItem>,
    projectId: string,
    threads: ReadonlyArray<RoomThread>,
    messages: ReadonlyArray<RoomMessage>,
    activeProject: SeedProjectInfo | null,
    at: string,
  ) => NoteItem[];
  readonly patchRoomEntry: (items: ReadonlyArray<NoteItem>, message: RoomMessage) => NoteItem[];
  readonly appendPin: (
    items: ReadonlyArray<NoteItem>,
    ev: {
      readonly id: string;
      readonly projectId: string;
      readonly entityId: string | null;
      readonly x: number;
      readonly y: number;
      readonly anchor: ThreadAnchor | null;
      readonly isRule: boolean;
      readonly text: string;
      readonly at: string;
    },
  ) => NoteItem[];
  readonly setPinResolved: (
    items: ReadonlyArray<NoteItem>,
    threadId: string,
    resolved: boolean,
  ) => NoteItem[];
  readonly appendMessage: (
    items: ReadonlyArray<NoteItem>,
    ev: {
      readonly id: string;
      readonly projectId: string;
      readonly entityId: string | null;
      readonly pinId: string | null;
      readonly isRule: boolean;
      readonly text: string;
      readonly attachments: ReadonlyArray<AttachmentRef>;
      readonly at: string;
    },
  ) => NoteItem[];
  readonly applyChatDelta: (
    items: ReadonlyArray<NoteItem>,
    ev: {
      readonly projectId: string | null;
      readonly turnId: string;
      readonly threadId: string | null;
      readonly text: string;
      readonly streaming: boolean;
      readonly at: string;
    },
  ) => NoteItem[];
  readonly mergeTurnReply: (
    items: ReadonlyArray<NoteItem>,
    noteId: string,
    reply: NoteReply,
  ) => NoteItem[];
}

function recordErr(_st: unknown, ev: { readonly said: string }, data: NotesRoomData) {
  data.lastError = ev.said;
}

function clearErr(_st: unknown, _ev: unknown, data: NotesRoomData) {
  data.lastError = null;
}

export const notesPure = defineNotesPure<{ readonly notesKernel: NotesKernel }>({
  room: {
    root: {
      seedEnsured(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.ensureSeed(data.items, ev.project, ev.at);
      },
      notesLoaded(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.mergeLoaded(data.items, ev.items, ev.activeProject, ev.at);
      },
      attachmentAdded(_st, ev, data) {
        data.attachments = [
          ...data.attachments,
          {
            id: `att-${ev.id}`,
            name: ev.name,
            url: ev.url,
            ...(ev.kind !== null ? { kind: ev.kind } : {}),
          },
        ];
      },
      attachmentRemoved(_st, ev, data) {
        data.attachments = data.attachments.filter((a) => a.id !== ev.attachmentId);
      },
      attachmentsCleared(_st, _ev, data) {
        data.attachments = [];
      },
      variationPicked(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.pickVariation(
          data.items,
          ev.noteId,
          ev.replyId,
          ev.choiceId,
          ev.isCraftedCanvas,
        );
      },
      roomSynced(_st, ev, data, kernels) {
        data.threads = [...ev.threads];
        data.messages = [...ev.messages];
        data.items = kernels.notesKernel.reconcileRoom(
          data.items,
          ev.projectId,
          ev.threads,
          ev.messages,
          ev.activeProject,
          ev.at,
        );
      },
      roomEntryUpdated(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.patchRoomEntry(data.items, ev.message);
      },
      pinSubmitted(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.appendPin(data.items, ev);
      },
      pinResolved(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.setPinResolved(data.items, ev.threadId, ev.resolved);
      },
      messageCommitted(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.appendMessage(data.items, ev);
        if (ev.clearAttachments) data.attachments = [];
      },
      chatDeltaReceived(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.applyChatDelta(data.items, ev);
      },
      turnReplyMerged(_st, ev, data, kernels) {
        data.items = kernels.notesKernel.mergeTurnReply(data.items, ev.noteId, ev.reply);
      },
      'createThread.ok': clearErr,
      'createThread.fail': recordErr,
      'postMessage.ok': clearErr,
      'postMessage.fail': recordErr,
      'resolveThread.ok': clearErr,
      'resolveThread.fail': recordErr,
      'cancelThread.ok': clearErr,
      'cancelThread.fail': recordErr,
      'revertTx.ok': clearErr,
      'revertTx.fail': recordErr,
      'answerPrompt.ok': clearErr,
      'answerPrompt.fail': recordErr,
      'selectGallery.ok': clearErr,
      'selectGallery.fail': recordErr,
      'reactEntry.ok': clearErr,
      'reactEntry.fail': recordErr,
      'markRead.ok': clearErr,
      'markRead.fail': recordErr,
      'uploadFile.ok': clearErr,
      'uploadFile.fail': recordErr,
      'publishLiveStroke.ok': clearErr,
      'publishLiveStroke.fail': recordErr,
      'commitDoodleStroke.ok': clearErr,
      'commitDoodleStroke.fail': recordErr,
      'eraseDoodleStroke.ok': clearErr,
      'eraseDoodleStroke.fail': recordErr,
      'clearDoodle.ok': clearErr,
      'clearDoodle.fail': recordErr,
    },
    disconnected: {
      started(_st, ev, next) {
        return ev.hasClient ? next.active() : next.stay();
      },
    },
    active: {
      'roomLiveViews.synced'(_st, ev, data) {
        data.threads = [...ev.threads];
        data.messages = [...ev.messages];
      },
    },
    properties: {
      'started with hasClient=true activates room streams'(
        _before,
        after: NotesSnapshot,
        ev,
      ) {
        if (ev.type === 'started' && ev.hasClient) {
          return after.room.state === 'active';
        }
        return true;
      },
    },
  },
  typing: {
    idle: {
      typingChanged(_st, ev, next) {
        if (!ev.typing) return next.clearing();
        return next.pulsing({ lastSentAt: ev.$at });
      },
    },
    pulsing: {
      'after:2600ms'(_st, _ev, next) {
        return next.clearing();
      },
      typingChanged(st, ev, next) {
        if (!ev.typing) return next.clearing();
        if (ev.$at - st.lastSentAt >= 2000) {
          return next.pulsing({ lastSentAt: ev.$at });
        }
        return next.cooling({ lastSentAt: st.lastSentAt });
      },
      'sendTypingTrue.ok'(st, _ev, next) {
        return next.cooling({ lastSentAt: st.lastSentAt });
      },
      'sendTypingTrue.fail'(st, _ev, next) {
        return next.cooling({ lastSentAt: st.lastSentAt });
      },
    },
    cooling: {
      'after:2600ms'(_st, _ev, next) {
        return next.clearing();
      },
      typingChanged(st, ev, next) {
        if (!ev.typing) return next.clearing();
        if (ev.$at - st.lastSentAt >= 2000) {
          return next.pulsing({ lastSentAt: ev.$at });
        }
        return next.cooling({ lastSentAt: st.lastSentAt });
      },
    },
    clearing: {
      'after:5s'(_st, _ev, next) {
        return next.idle();
      },
      typingChanged(_st, ev, next) {
        if (ev.typing) return next.pulsing({ lastSentAt: ev.$at });
        return next.stay();
      },
      'sendTypingFalse.ok'(_st, _ev, next) {
        return next.idle();
      },
      'sendTypingFalse.fail'(_st, _ev, next) {
        return next.idle();
      },
    },
    properties: {
      'typingChanged with typing=false exits active typing into clearing or idle'(
        _before,
        after: NotesSnapshot,
        ev,
      ) {
        if (ev.type !== 'typingChanged' || ev.typing) return true;
        const entry = after.typing[ev.threadId];
        return entry === undefined || entry.state === 'clearing' || entry.state === 'idle';
      },
    },
  },
  views: {
    ui(reads) {
      const activeTypingThreads: string[] = [];
      for (const [tid, st] of Object.entries(reads.typing.state)) {
        if (st.state === 'pulsing' || st.state === 'cooling') {
          activeTypingThreads.push(tid);
        }
      }
      return {
        connected: reads.room.state.state === 'active',
        threadCount: reads.room.data.threads.length,
        messageCount: reads.room.data.messages.length,
        activeTypingThreads,
        lastError: reads.room.data.lastError,
      };
    },
    slice(_st, data) {
      return {
        items: data.items,
        showCompleted: data.showCompleted,
        attachments: data.attachments,
      };
    },
  },
});
