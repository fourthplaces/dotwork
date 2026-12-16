import type { InspectorControlValue } from '@dotwork/stage-protocol';
import {
  createEditCommitContext,
  type EditCommitContextHandle,
  type PendingCommitItem,
} from '../machines/contexts/editCommit.gen.ts';
import { editCommitIo } from '../machines/contexts/editCommit.io.ts';
import { editCommitPure } from '../machines/contexts/editCommit.pure.ts';
import { type ClockPort, createContextBus } from '../machines/runtime.ts';

export type EditCommitExecutor = (
  item: PendingCommitItem,
  signal: AbortSignal,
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
  flush(): Promise<void>;
  drainForExport(): Promise<void>;
  cancelPendingAndAwaitIdle(): Promise<void>;
  dispose(): void;
}

/**
 * `.machine`-backed coalesced PC inspector commit controller.
 * Replaces manual `PcScrubQueue` (`timer`, `inFlight`, `inFlightPromise`, `generation`, `pending`)
 * with launch-fenced `editCommit.machine` states and deterministic drain waiters.
 */
export function createEditCommitController(opts?: {
  clock?: ClockPort;
}): EditCommitController {
  const bus = createContextBus();
  let executor: EditCommitExecutor | null = null;
  let inFlightPromise: Promise<void> | null = null;
  const idleWaiters = new Set<() => void>();

  const notifyIdleWaiters = () => {
    for (const resolve of Array.from(idleWaiters)) {
      idleWaiters.delete(resolve);
      resolve();
    }
  };

  const context = createEditCommitContext({
    pure: editCommitPure,
    io: editCommitIo,
    bus,
    clock: opts?.clock,
    enforceProperties: false,
    ports: {
      commitPort: {
        async flushBatch(batch, generation, signal) {
          const exec = executor;
          if (!exec || batch.length === 0) return 0;
          let committed = 0;
          const run = (async () => {
            for (const item of batch) {
              if (signal.aborted || context.views.generation() !== generation) break;
              await exec(item, signal);
              committed += 1;
            }
          })();
          inFlightPromise = run;
          try {
            await run;
            return committed;
          } finally {
            if (inFlightPromise === run) inFlightPromise = null;
          }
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
    flush() {
      if (context.views.isIdle()) return Promise.resolve();
      context.in.flushRequested();
      return awaitIdle();
    },
    drainForExport() {
      if (context.views.isIdle()) return Promise.resolve();
      context.in.exportDrainRequested();
      return awaitIdle();
    },
    async cancelPendingAndAwaitIdle() {
      const running = inFlightPromise;
      context.in.resetRequested();
      if (running) {
        await running.catch(() => {});
      }
      notifyIdleWaiters();
    },
    dispose() {
      unsubIdle();
      context.dispose();
      notifyIdleWaiters();
    },
  };
}
