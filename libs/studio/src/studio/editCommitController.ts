import type { InspectorControlValue, NodeRef } from '@dotwork/stage-protocol';
import {
  createEditCommitContext,
  type EditCommitContextHandle,
  type PendingCommitItem,
} from '../machines/contexts/editCommit.gen.ts';
import { editCommitIo } from '../machines/contexts/editCommit.io.ts';
import { editCommitPure } from '../machines/contexts/editCommit.pure.ts';
import { studioEditCommitKernel } from '../machines/kernels.ts';
import { type ClockPort, createMachineGroup } from '../machines/runtime.ts';

export type EditCommitExecutor = (
  item: PendingCommitItem,
  signal: AbortSignal,
  generation: number,
) => Promise<void>;

export interface EditCommitController {
  readonly context: EditCommitContextHandle;
  setExecutor(executor: EditCommitExecutor | null): void;
  enqueue(item: {
    key: string;
    targetId: string | null;
    controlId: string;
    value: InspectorControlValue;
    seq?: number;
    mode: 'buffer' | 'debounce' | 'immediate';
  }): Promise<void>;
  hasPending(): boolean;
  isCommitting(): boolean;
  isDraggingControl(controlId: string): boolean;
  draggingControls(): ReadonlySet<string>;
  beginControlDrag(controlId: string, docGeneration: number, target: NodeRef): void;
  previewControlDrag(docGeneration: number, controlId: string, value: InspectorControlValue): void;
  endControlDrag(controlId: string, docGeneration: number): Promise<void>;
  flush(): Promise<void>;
  drainForExport(): Promise<void>;
  cancelPendingAndAwaitIdle(): Promise<void>;
  dispose(): void;
}

/**
 * `.machine`-backed coalesced PC inspector commit controller.
 * Single-flight commits, mixed-mode buffering/debouncing, and cancellation fencing
 * (`busy.committing -> busy.cancelling -> idle`) all live inside `editCommit.machine`
 * with zero parallel `inFlightPromise` state outside the machine.
 */
export function createEditCommitController(opts?: {
  clock?: ClockPort;
  enforceProperties?: boolean;
}): EditCommitController {
  const group = createMachineGroup({ clock: opts?.clock });
  // @wall-allow-block: io-handle
  let executor: EditCommitExecutor | null = null;
  let activeAbortController: AbortController | null = null;
  const idleWaiters = new Set<() => void>(); // @wall-allow: scheduler

  const notifyIdleWaiters = () => {
    for (const resolve of Array.from(idleWaiters)) {
      idleWaiters.delete(resolve);
      resolve();
    }
  };

  const context = createEditCommitContext({
    pure: editCommitPure,
    io: editCommitIo,
    kernels: { editCommitKernel: studioEditCommitKernel },
    group,
    enforceProperties:
      opts?.enforceProperties ??
      (typeof process === 'undefined' || process.env?.NODE_ENV !== 'production'),
    ports: {
      commitPort: {
        async flushBatch(batch, generation, signal) {
          const exec = executor;
          if (!exec || batch.length === 0) return 0;
          const ctl = new AbortController();
          activeAbortController = ctl;
          const onOuterAbort = () => ctl.abort();
          if (signal.aborted) {
            ctl.abort();
          } else {
            signal.addEventListener('abort', onOuterAbort, { once: true });
          }
          let committed = 0;
          try {
            for (const item of batch) {
              if (ctl.signal.aborted || context.views.generation() !== generation) break;
              await exec(item, ctl.signal, generation);
              if (ctl.signal.aborted || context.views.generation() !== generation) break;
              committed += 1;
            }
            return committed;
          } finally {
            signal.removeEventListener('abort', onOuterAbort);
            if (activeAbortController === ctl) activeAbortController = null;
          }
        },
        abortInFlight() {
          activeAbortController?.abort();
        },
      },
    },
  });

  const unsubIdle = context.subscribeView('isIdle', () => {
    if (context.views.isIdle()) {
      notifyIdleWaiters();
    }
  });

  const awaitIdle = (): Promise<void> => {
    if (context.views.isIdle()) return Promise.resolve();
    return new Promise<void>((resolve) => {
      idleWaiters.add(resolve);
    });
  };

  // @wall-allow-block: derived-memo
  let lastDraggingList: ReadonlyArray<string> | null = null;
  let lastDraggingSet: ReadonlySet<string> = new Set();

  const getDraggingSet = (): ReadonlySet<string> => {
    const list = context.views.draggingControls();
    if (list !== lastDraggingList) {
      lastDraggingList = list;
      lastDraggingSet = new Set(list);
    }
    return lastDraggingSet;
  };

  return {
    context,
    setExecutor(next) {
      executor = next;
    },
    enqueue(item) {
      context.in.enqueued({
        key: item.key,
        targetId: item.targetId,
        controlId: item.controlId,
        value: item.value,
        clientSeq: typeof item.seq === 'number' ? item.seq : null,
        mode: item.mode,
      });
      return item.mode === 'immediate' ? awaitIdle() : Promise.resolve();
    },
    hasPending() {
      return context.views.pendingCount() > 0;
    },
    isCommitting() {
      return context.views.isCommitting();
    },
    isDraggingControl(controlId) {
      return context.views.draggingControls().includes(controlId);
    },
    draggingControls() {
      return getDraggingSet();
    },
    beginControlDrag(controlId, docGeneration, target) {
      context.in.controlDragBegan({ controlId, docGeneration, target });
    },
    previewControlDrag(docGeneration, controlId, value) {
      context.in.controlDragPreviewed({ docGeneration, controlId, value });
    },
    endControlDrag(controlId, docGeneration) {
      context.in.controlDragEnded({ controlId, docGeneration });
      return awaitIdle();
    },
    flush() {
      if (context.views.isIdle()) return Promise.resolve();
      context.in.flushRequested();
      return awaitIdle();
    },
    drainForExport() {
      if (context.views.isIdle()) return Promise.resolve();
      context.in.flushRequested();
      return awaitIdle();
    },
    cancelPendingAndAwaitIdle() {
      context.in.resetRequested();
      return awaitIdle();
    },
    dispose() {
      unsubIdle();
      activeAbortController?.abort();
      group.dispose();
      notifyIdleWaiters();
    },
  };
}
