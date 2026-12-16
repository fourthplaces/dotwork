import type { EditSessionEvent, EditSessionTransitionResult } from '../../app/designerCore.ts';
import {
  defineEditCommitPure,
  type EditCommitQueueData,
  type PendingCommitItem,
} from './editCommit.gen.ts';
import type { EditSessionState, InspectorControlValue } from './types.gen.ts';

export interface EditCommitKernel {
  readonly createInitialEditSession: () => EditSessionState;
  readonly transitionEditSession: (
    state: EditSessionState,
    event: EditSessionEvent,
  ) => EditSessionTransitionResult;
}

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

function cancelActiveDragSession(
  data: EditCommitQueueData,
  kernel: EditCommitKernel,
): void {
  if (data.draggingControls.length > 0) {
    data.draggingControls = [];
  }
  if (data.editSession?.active) {
    data.editSession = kernel.transitionEditSession(data.editSession, { type: 'cancel' }).state;
  }
}

function finishControlDrag(
  data: EditCommitQueueData,
  controlId: string,
  docGeneration: number,
  isBusy: boolean,
  kernel: EditCommitKernel,
): boolean {
  if (data.draggingControls.includes(controlId)) {
    data.draggingControls = data.draggingControls.filter((id) => id !== controlId);
  }
  let shouldFlush = true;
  const curSession = data.editSession ?? kernel.createInitialEditSession();
  const activeEdit = curSession.active;
  if (activeEdit) {
    const commitRes = kernel.transitionEditSession(curSession, {
      type: 'commit',
      editId: activeEdit.editId,
      docGeneration,
    });
    if (commitRes.changed) {
      data.editSession = commitRes.state;
      shouldFlush = commitRes.effects.some((e) => e.kind === 'commitWorkspaceTransaction');
    } else {
      const cancelRes = kernel.transitionEditSession(curSession, {
        type: 'cancel',
        editId: activeEdit.editId,
      });
      data.editSession = cancelRes.state;
      shouldFlush = data.pendingKeys.length > 0 || isBusy;
    }
  }
  return shouldFlush;
}

export const editCommitPure = defineEditCommitPure<{
  readonly editCommitKernel: EditCommitKernel;
}>({
  queue: {
    root: {
      controlDragBegan(_st, ev, data, kernels) {
        if (!data.draggingControls.includes(ev.controlId)) {
          data.draggingControls = [...data.draggingControls, ev.controlId];
        }
        const curSession =
          data.editSession ?? kernels.editCommitKernel.createInitialEditSession();
        data.editSession = kernels.editCommitKernel.transitionEditSession(curSession, {
          type: 'begin',
          docGeneration: ev.docGeneration,
          surfaceId: 'main',
          target: ev.target,
          originValues: {},
        }).state;
      },
      controlDragPreviewed(_st, ev, data, kernels) {
        const curSession = data.editSession;
        const activeEdit = curSession?.active;
        if (!curSession || !activeEdit) return;
        data.editSession = kernels.editCommitKernel.transitionEditSession(curSession, {
          type: 'preview',
          editId: activeEdit.editId,
          docGeneration: ev.docGeneration,
          values: { [ev.controlId]: ev.value },
        }).state;
      },
    },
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
    resetRequested(_st, _ev, data, kernels) {
      clearPending(data);
      cancelActiveDragSession(data, kernels.editCommitKernel);
      data.activeBatch = [];
    },
    controlDragEnded(_st, ev, data, kernels) {
      finishControlDrag(data, ev.controlId, ev.docGeneration, false, kernels.editCommitKernel);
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
    resetRequested(_st, _ev, next, data, kernels) {
      clearPending(data);
      cancelActiveDragSession(data, kernels.editCommitKernel);
      data.activeBatch = [];
      return next.idle();
    },
    controlDragEnded(_st, ev, next, data, kernels) {
      const shouldFlush = finishControlDrag(
        data,
        ev.controlId,
        ev.docGeneration,
        false,
        kernels.editCommitKernel,
      );
      if (shouldFlush) {
        if (data.pendingKeys.length > 0) {
          promoteAllPendingToActiveBatch(data);
          return next['busy.committing']();
        }
        return next.idle();
      }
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
    resetRequested(_st, _ev, next, data, kernels) {
      clearPending(data);
      cancelActiveDragSession(data, kernels.editCommitKernel);
      data.activeBatch = [];
      return next.idle();
    },
    controlDragEnded(_st, ev, next, data, kernels) {
      const shouldFlush = finishControlDrag(
        data,
        ev.controlId,
        ev.docGeneration,
        false,
        kernels.editCommitKernel,
      );
      if (shouldFlush) {
        if (data.pendingKeys.length > 0) {
          promoteAllPendingToActiveBatch(data);
          return next['busy.committing']();
        }
        return next.idle();
      }
      clearPending(data);
      data.activeBatch = [];
      return next.idle();
    },
  },

  busy: {
    enqueued(_st, ev, data) {
      recordPending(data, ev);
    },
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
    resetRequested(_st, _ev, next, data, kernels) {
      clearPending(data);
      cancelActiveDragSession(data, kernels.editCommitKernel);
      return next.cancelling();
    },
    controlDragEnded(_st, ev, next, data, kernels) {
      const shouldFlush = finishControlDrag(
        data,
        ev.controlId,
        ev.docGeneration,
        true,
        kernels.editCommitKernel,
      );
      if (shouldFlush) {
        data.pendingFlush = true;
        return next.stay();
      }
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
    resetRequested(_st, _ev, data, kernels) {
      clearPending(data);
      cancelActiveDragSession(data, kernels.editCommitKernel);
    },
    controlDragEnded(_st, ev, data, kernels) {
      finishControlDrag(data, ev.controlId, ev.docGeneration, true, kernels.editCommitKernel);
    },
    'abortInFlight.ok'(_st, _ev, next, data) {
      clearPending(data);
      data.activeBatch = [];
      return next.idle();
    },
    'abortInFlight.fail'(_st, _ev, next, data) {
      clearPending(data);
      data.activeBatch = [];
      return next.idle();
    },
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
    draggingControls: (_st, data) => data.draggingControls,
  },
});
