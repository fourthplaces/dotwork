// OffscreenCanvas Web Worker StageHost implementing the exact same StageHost seam as MainStageHost.

import type { RendererCommand, RendererFact, StageHost } from './protocol.ts';

type WorkerOutbound = RendererFact | { kind: 'workerReady' };

export function createWorkerStageHost(canvas: HTMLCanvasElement): StageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const offscreen = canvas.transferControlToOffscreen();
  const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });

  let ready = false;
  let disposed = false;
  const queued: RendererCommand[] = [];

  const emitFact = (fact: RendererFact) => {
    for (const listener of [...listeners]) listener(fact);
  };

  const safePost = (payload: unknown, transfer?: Transferable[]) => {
    if (disposed) return;
    try {
      if (transfer) worker.postMessage(payload, transfer);
      else worker.postMessage(payload);
    } catch (err) {
      emitFact({
        kind: 'loadFailed',
        message: err instanceof Error ? err.message : 'Failed to send command to particle worker.',
      });
    }
  };

  const flushInit = () => {
    const rect = canvas.getBoundingClientRect();
    safePost(
      {
        kind: 'init',
        canvas: offscreen,
        width: Math.max(320, rect.width || 1280),
        height: Math.max(240, rect.height || 800),
        dpr: globalThis.devicePixelRatio || 1,
      },
      [offscreen],
    );
    while (queued.length > 0) {
      safePost({ kind: 'cmd', command: queued.shift()! });
    }
  };

  worker.onmessage = (event: MessageEvent<WorkerOutbound>) => {
    const msg = event.data;
    if (msg.kind === 'workerReady') {
      if (!ready) {
        ready = true;
        flushInit();
      }
      return;
    }
    emitFact(msg);
  };

  worker.onerror = (err) => {
    emitFact({
      kind: 'loadFailed',
      message: err.message || 'Particle worker encountered an error.',
    });
  };

  return {
    send(command: RendererCommand) {
      if (disposed) return;
      if (!ready) {
        queued.push(command);
        return;
      }
      safePost({ kind: 'cmd', command });
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    dispose() {
      disposed = true;
      queued.length = 0;
      if (ready) {
        try {
          worker.postMessage({ kind: 'cmd', command: { kind: 'dispose' } });
        } catch {
          // worker already terminating
        }
      }
      worker.terminate();
      listeners.clear();
    },
  };
}
