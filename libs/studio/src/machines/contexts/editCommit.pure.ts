import { defineEditCommitPure, type EditCommitQueueData, type PendingCommitItem } from './editCommit.gen.ts';
import type { InspectorControlValue } from './types.gen.ts';

function recordPending(
  data: EditCommitQueueData,
  ev: {
    readonly key: string;
    readonly targetId: string | null;
    readonly controlId: string;
    readonly value: InspectorControlValue;
    readonly clientSeq: number | null;
  },
): void {
  data.nextSeq += 1;
  const item: PendingCommitItem = {
    key: ev.key,
    targetId: ev.targetId,
    controlId: ev.controlId,
    value: ev.value,
    clientSeq: ev.clientSeq,
    seq: data.nextSeq,
  };
  data.pending = { ...data.pending, [ev.key]: item };
  if (!data.pendingKeys.includes(ev.key)) {
    data.pendingKeys = [...data.pendingKeys, ev.key];
  }
}

function promotePendingToActiveBatch(data: EditCommitQueueData): void {
  const batch: PendingCommitItem[] = [];
  for (const key of data.pendingKeys) {
    const item = data.pending[key];
    if (item) batch.push(item);
  }
  data.activeBatch = batch;
  data.pending = {};
  data.pendingKeys = [];
}

function clearQueue(data: EditCommitQueueData): void {
  data.generation += 1;
  data.pending = {};
  data.pendingKeys = [];
  data.activeBatch = [];
  data.pendingDrain = 'none';
  data.lastError = null;
}

export const editCommitPure = defineEditCommitPure({
  idle: {
    enqueued(_st, ev, next, data) {
      data.lastError = null;
      data.pendingDrain = 'none';
      recordPending(data, ev);
      if (ev.mode === 'immediate') {
        promotePendingToActiveBatch(data);
        return next.committing();
      }
      if (ev.mode === 'buffer') return next.buffering();
      return next.debouncing();
    },
    flushRequested() {},
    undoDrainRequested() {},
    exportDrainRequested() {},
    resetRequested(_st, _ev, data) {
      clearQueue(data);
    },
  },
  buffering: {
    enqueued(_st, ev, next, data) {
      recordPending(data, ev);
      if (ev.mode === 'immediate') {
        promotePendingToActiveBatch(data);
        return next.committing();
      }
      if (ev.mode === 'debounce') return next.debouncing();
      return next.buffering();
    },
    flushRequested(_st, _ev, next, data) {
      promotePendingToActiveBatch(data);
      return next.committing();
    },
    undoDrainRequested(_st, _ev, next, data) {
      promotePendingToActiveBatch(data);
      data.pendingDrain = 'undo';
      return next['committing.drainingForUndo']();
    },
    exportDrainRequested(_st, _ev, next, data) {
      promotePendingToActiveBatch(data);
      data.pendingDrain = 'export';
      return next['committing.drainingForExport']();
    },
    resetRequested(_st, _ev, next, data) {
      clearQueue(data);
      return next['idle.ready']();
    },
  },
  debouncing: {
    'after:140ms'(_st, _ev, next, data) {
      promotePendingToActiveBatch(data);
      return next.committing();
    },
    enqueued(_st, ev, next, data) {
      recordPending(data, ev);
      if (ev.mode === 'immediate') {
        promotePendingToActiveBatch(data);
        return next.committing();
      }
      if (ev.mode === 'buffer') return next.buffering();
      return next.debouncing();
    },
    flushRequested(_st, _ev, next, data) {
      promotePendingToActiveBatch(data);
      return next.committing();
    },
    undoDrainRequested(_st, _ev, next, data) {
      promotePendingToActiveBatch(data);
      data.pendingDrain = 'undo';
      return next['committing.drainingForUndo']();
    },
    exportDrainRequested(_st, _ev, next, data) {
      promotePendingToActiveBatch(data);
      data.pendingDrain = 'export';
      return next['committing.drainingForExport']();
    },
    resetRequested(_st, _ev, next, data) {
      clearQueue(data);
      return next['idle.ready']();
    },
  },
  committing: {
    enqueued(_st, ev, data) {
      recordPending(data, ev);
    },
    flushRequested() {},
    resetRequested(_st, _ev, next, data) {
      clearQueue(data);
      return next['idle.ready']();
    },
    'commit.ok'(_st, ev, next, data) {
      data.committedCount += ev.committed;
      data.activeBatch = [];
      if (data.pendingKeys.length > 0) {
        promotePendingToActiveBatch(data);
        return next.committing();
      }
      const drain = data.pendingDrain;
      data.pendingDrain = 'none';
      if (drain === 'undo') return next['idle.drainedUndo']();
      if (drain === 'export') return next['idle.drainedExport']();
      return next['idle.ready']();
    },
    'commit.fail'(_st, ev, next, data) {
      data.pending = {};
      data.pendingKeys = [];
      data.activeBatch = [];
      data.pendingDrain = 'none';
      data.lastError = ev.msg;
      return next['idle.ready']();
    },
  },
  'committing.normal': {
    undoDrainRequested(_st, _ev, next, data) {
      data.pendingDrain = 'undo';
      return next.drainingForUndo();
    },
    exportDrainRequested(_st, _ev, next, data) {
      data.pendingDrain = 'export';
      return next.drainingForExport();
    },
  },
  'committing.drainingForUndo': {
    exportDrainRequested(_st, _ev, next, data) {
      data.pendingDrain = 'export';
      return next.drainingForExport();
    },
  },
  'committing.drainingForExport': {
    undoDrainRequested(_st, _ev, next, data) {
      data.pendingDrain = 'undo';
      return next.drainingForUndo();
    },
  },
  properties: {
    'idle never has pending items and generation is monotonic'(before, after, ev) {
      if (after.data.generation < before.data.generation) return false;
      if (after.queue.state.startsWith('idle') && after.data.pendingKeys.length !== 0) return false;
      if (after.queue.state.startsWith('idle') && after.data.activeBatch.length !== 0) return false;
      if (ev.type === 'resetRequested' && !after.queue.state.startsWith('idle')) return false;
      return true;
    },
  },
  views: {
    isIdle: (st) => st.state.startsWith('idle'),
    isCommitting: (st) => st.state.startsWith('committing'),
    pendingCount: (_st, data) => data.pendingKeys.length,
    generation: (_st, data) => data.generation,
  },
});
