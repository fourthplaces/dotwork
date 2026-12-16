import { defineEditCommitPure, type EditCommitQueueData, type PendingCommitItem } from './editCommit.gen.ts';
import type { InspectorControlValue } from './types.gen.ts';

function recordPending(
  data: EditCommitQueueData,
  ev: {
    readonly key: string;
    readonly targetId: string | null;
    readonly controlId: string;
    readonly value: InspectorControlValue;
  },
): void {
  data.nextSeq += 1;
  const item: PendingCommitItem = {
    key: ev.key,
    targetId: ev.targetId,
    controlId: ev.controlId,
    value: ev.value,
    seq: data.nextSeq,
  };
  data.pending = { ...data.pending, [ev.key]: item };
  if (!data.pendingKeys.includes(ev.key)) {
    data.pendingKeys = [...data.pendingKeys, ev.key];
  }
}

function takePendingBatchCount(data: EditCommitQueueData): number {
  const count = data.pendingKeys.length;
  data.pending = {};
  data.pendingKeys = [];
  return count;
}

export const editCommitPure = defineEditCommitPure({
  idle: {
    enqueued(_st, ev, next, data) {
      data.lastError = null;
      data.pendingDrain = 'none';
      recordPending(data, ev);
      return next.debouncing();
    },
    flushRequested() {},
    undoDrainRequested() {},
    exportDrainRequested() {},
    resetRequested(_st, _ev, data) {
      data.generation += 1;
      data.pending = {};
      data.pendingKeys = [];
      data.pendingDrain = 'none';
      data.lastError = null;
    },
  },
  debouncing: {
    'after:48ms'(_st, _ev, next, data) {
      takePendingBatchCount(data);
      return next.committing();
    },
    enqueued(_st, ev, next, data) {
      recordPending(data, ev);
      return next.debouncing();
    },
    flushRequested(_st, _ev, next, data) {
      takePendingBatchCount(data);
      return next.committing();
    },
    undoDrainRequested(_st, _ev, next, data) {
      takePendingBatchCount(data);
      data.pendingDrain = 'undo';
      return next['committing.drainingForUndo']();
    },
    exportDrainRequested(_st, _ev, next, data) {
      takePendingBatchCount(data);
      data.pendingDrain = 'export';
      return next['committing.drainingForExport']();
    },
    resetRequested(_st, _ev, next, data) {
      data.generation += 1;
      data.pending = {};
      data.pendingKeys = [];
      data.pendingDrain = 'none';
      data.lastError = null;
      return next['idle.ready']();
    },
  },
  committing: {
    enqueued(_st, ev, data) {
      recordPending(data, ev);
    },
    flushRequested() {},
    resetRequested(_st, _ev, next, data) {
      data.generation += 1;
      data.pending = {};
      data.pendingKeys = [];
      data.pendingDrain = 'none';
      data.lastError = null;
      return next['idle.ready']();
    },
    'commit.ok'(_st, ev, next, data) {
      data.committedCount += ev.committed;
      if (data.pendingKeys.length > 0) {
        takePendingBatchCount(data);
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
