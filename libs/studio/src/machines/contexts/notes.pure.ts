import { defineNotesPure, type NotesSnapshot } from './notes.gen.ts';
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
    },
    disconnected: {
      started(_st, ev, next) {
        return ev.hasClient ? next.active() : next.stay();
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
      typingChanged(st, ev, next) {
        if (!ev.typing) return next.clearing();
        if (ev.$at - st.lastSentAt >= 2000) {
          return next.pulsing({ lastSentAt: ev.$at });
        }
        return next.cooling({ lastSentAt: st.lastSentAt });
      },
    },
    cooling: {
      typingChanged(st, ev, next) {
        if (!ev.typing) return next.clearing();
        if (ev.$at - st.lastSentAt >= 2000) {
          return next.pulsing({ lastSentAt: ev.$at });
        }
        return next.cooling({ lastSentAt: st.lastSentAt });
      },
    },
    clearing: {
      typingChanged(_st, ev, next) {
        if (ev.typing) return next.pulsing({ lastSentAt: ev.$at });
        return next.stay();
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
