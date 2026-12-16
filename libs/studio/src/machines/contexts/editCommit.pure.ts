import {
  defineEditCommitPure,
  type EditCommitQueueData,
  type PendingCommitItem,
} from './editCommit.gen.ts';
import type { InspectorControlValue } from './types.gen.ts';

function recordPending(
  data: EditCommitQueueData,
  ev: {
    readonly key: string;
    readonly targetId: string | null;
    readonly controlId: string;
    readonly value: InspectorControlValue;
    readonly clientSeq: number | null;
    readonly mode: 'buffer' | 'debounce' | 'immediate';
  },
): void {
  data.nextSeq += 1;
  const item: PendingCommitItem = {
    key: ev.key,
    targetId: ev.targetId,
    controlId: ev.controlId,
    value: ev.value,
    clientSeq: ev.clientSeq,
    mode: ev.mode,
    seq: data.nextSeq,
  };
  data.pending = { ...data.pending, [ev.key]: item };
  if (!data.pendingKeys.includes(ev.key)) {
    data.pendingKeys = [...data.pendingKeys, ev.key];
  }
}

function promoteAllPendingToActiveBatch(data: EditCommitQueueData): void {
  const batch: PendingCommitItem[] = [];
  for (const key of data.pendingKeys) {
    const item = data.pending[key];
    if (item) batch.push(item);
  }
  data.activeBatch = batch;
  data.pending = {};
  data.pendingKeys = [];
  data.pendingFlush = false;
}

function promoteMatchingPendingToActiveBatch(
  data: EditCommitQueueData,
  predicate: (item: PendingCommitItem) => boolean,
): number {
  const batch: PendingCommitItem[] = [];
  const nextPending: Record<string, PendingCommitItem> = {};
  const nextKeys: string[] = [];
  for (const key of data.pendingKeys) {
    const item = data.pending[key];
    if (!item) continue;
    if (predicate(item)) {
      batch.push(item);
    } else {
      nextPending[key] = item;
      nextKeys.push(key);
    }
  }
  data.activeBatch = batch;
  data.pending = nextPending;
  data.pendingKeys = nextKeys;
  return batch.length;
}

function hasPendingMode(
  data: EditCommitQueueData,
  mode: 'buffer' | 'debounce' | 'immediate',
): boolean {
  for (const key of data.pendingKeys) {
    if (data.pending[key]?.mode === mode) return true;
  }
  return false;
}

function clearPending(data: EditCommitQueueData): void {
  data.generation += 1;
  data.pending = {};
  data.pendingKeys = [];
  data.pendingFlush = false;
  data.lastError = null;
}

export const editCommitPure = defineEditCommitPure({
  queue: {
    idle: {
    enqueued(_st, ev, next, data) {
      data.lastError = null;
      data.pendingFlush = false;
      recordPending(data, ev);
      if (ev.mode === 'immediate') {
        promoteAllPendingToActiveBatch(data);
        return next['busy.committing']();
      }
      if (ev.mode === 'buffer') return next.buffering();
      return next.debouncing();
    },
    flushRequested() {},
    resetRequested(_st, _ev, data) {
      clearPending(data);
      data.activeBatch = [];
    },
  },

  buffering: {
    enqueued(_st, ev, next, data) {
      recordPending(data, ev);
      if (ev.mode === 'immediate') {
        promoteMatchingPendingToActiveBatch(data, (i) => i.mode !== 'buffer');
        return next['busy.committing']();
      }
      if (ev.mode === 'debounce') return next.debouncing();
      return next.buffering();
    },
    flushRequested(_st, _ev, next, data) {
      promoteAllPendingToActiveBatch(data);
      return next['busy.committing']();
    },
    resetRequested(_st, _ev, next, data) {
      clearPending(data);
      data.activeBatch = [];
      return next.idle();
    },
  },

  debouncing: {
    'after:140ms'(_st, _ev, next, data) {
      const count = promoteMatchingPendingToActiveBatch(data, (i) => i.mode !== 'buffer');
      if (count > 0) return next['busy.committing']();
      if (data.pendingKeys.length > 0) return next.buffering();
      return next.idle();
    },
    enqueued(_st, ev, next, data) {
      recordPending(data, ev);
      if (ev.mode === 'immediate') {
        promoteMatchingPendingToActiveBatch(data, (i) => i.mode !== 'buffer');
        return next['busy.committing']();
      }
      // Keep the 140ms timer running for debounced controls even if a buffered live-CSS scrub arrives!
      return next.debouncing();
    },
    flushRequested(_st, _ev, next, data) {
      promoteAllPendingToActiveBatch(data);
      return next['busy.committing']();
    },
    resetRequested(_st, _ev, next, data) {
      clearPending(data);
      data.activeBatch = [];
      return next.idle();
    },
  },

  busy: {
    'commit.ok'(_st, ev, next, data) {
      data.committedCount += ev.committed;
      data.activeBatch = [];
      if (data.pendingKeys.length > 0) {
        if (data.pendingFlush) {
          promoteAllPendingToActiveBatch(data);
          return next['busy.committing']();
        }
        if (hasPendingMode(data, 'immediate')) {
          promoteMatchingPendingToActiveBatch(data, (i) => i.mode === 'immediate');
          return next['busy.committing']();
        }
        if (hasPendingMode(data, 'debounce')) {
          return next.debouncing();
        }
        return next.buffering();
      }
      data.pendingFlush = false;
      return next.idle();
    },
    'commit.fail'(_st, ev, next, data) {
      data.activeBatch = [];
      data.pendingFlush = false;
      data.lastError = ev.msg;
      // Preserve any unrelated pending edits queued while the failed batch was in flight.
      if (data.pendingKeys.length > 0) {
        if (hasPendingMode(data, 'debounce') || hasPendingMode(data, 'immediate')) {
          return next.debouncing();
        }
        return next.buffering();
      }
      return next.idle();
    },
  },

  'busy.committing': {
    'after:30s'(_st, _ev, next, data) {
      clearPending(data);
      data.activeBatch = [];
      data.pendingFlush = false;
      data.lastError = 'Edit commit timed out.';
      return next.idle();
    },
    enqueued(_st, ev, data) {
      recordPending(data, ev);
    },
    flushRequested(_st, _ev, data) {
      data.pendingFlush = true;
    },
    resetRequested(_st, _ev, next, data) {
      clearPending(data);
      return next.cancelling();
    },
  },

  'busy.cancelling': {
    'after:30s'(_st, _ev, next, data) {
      clearPending(data);
      data.activeBatch = [];
      return next.idle();
    },
    enqueued(_st, ev, data) {
      recordPending(data, ev);
    },
    flushRequested(_st, _ev, data) {
      data.pendingFlush = true;
    },
    resetRequested(_st, _ev, data) {
      clearPending(data);
    },
    'abortInFlight.ok'() {},
    'abortInFlight.fail'() {},
  },

  properties: {
    'idle never has pending items, pending map matches pendingKeys, and generation is monotonic'(
      before,
      after,
      ev,
    ) {
      if (after.queueData.generation < before.queueData.generation) return false;
      if (Object.keys(after.queueData.pending).length !== after.queueData.pendingKeys.length) return false;
      for (const k of after.queueData.pendingKeys) {
        if (!(k in after.queueData.pending)) return false;
      }
      if (after.queue.state === 'idle') {
        if (after.queueData.pendingKeys.length !== 0) return false;
        if (after.queueData.activeBatch.length !== 0) return false;
      }
      if (ev.type === 'resetRequested') {
        if (after.queueData.pendingKeys.length !== 0) return false;
        if (after.queue.state !== 'idle' && after.queue.state !== 'busy.cancelling') return false;
      }
      return true;
    },
  },
  },

  views: {
    isIdle: (st) => st.state === 'idle',
    isCommitting: (st) => st.state === 'busy.committing',
    isBusy: (st) => st.state === 'busy.committing' || st.state === 'busy.cancelling',
    pendingCount: (_st, data) => data.pendingKeys.length,
    generation: (_st, data) => data.generation,
  },
});
