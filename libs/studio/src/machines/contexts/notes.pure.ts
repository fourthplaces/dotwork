import { defineNotesPure, type NotesRoomData, type NotesSnapshot } from './notes.gen.ts';

function recordErr(_st: unknown, ev: { readonly said: string }, data: NotesRoomData) {
  data.lastError = ev.said;
}

function clearErr(_st: unknown, _ev: unknown, data: NotesRoomData) {
  data.lastError = null;
}

export const notesPure = defineNotesPure({
  room: {
    root: {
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
  },
});
