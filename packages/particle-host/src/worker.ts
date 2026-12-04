// Web Worker entrypoint running the EXACT same encapsulated createRendererCore on an OffscreenCanvas.

import type { RendererCommand, RendererFact } from './protocol.ts';
import { createRendererCore } from './rendererCore.ts';

type WorkerMessage =
  | { kind: 'init'; canvas: OffscreenCanvas; width: number; height: number; dpr: number }
  | { kind: 'cmd'; command: RendererCommand };

let core: ReturnType<typeof createRendererCore> | null = null;

self.onmessage = (event: MessageEvent<WorkerMessage>) => {
  try {
    const msg = event.data;
    if (msg.kind === 'init') {
      core = createRendererCore(msg.canvas, {
        emit: (fact: RendererFact) => {
          self.postMessage(fact);
        },
      });
      core.handleCommand({ kind: 'mount', width: msg.width, height: msg.height, dpr: msg.dpr });
      return;
    }
    if (msg.kind === 'cmd' && core) {
      core.handleCommand(msg.command);
    }
  } catch (err) {
    const fact: RendererFact = {
      kind: 'loadFailed',
      message: err instanceof Error ? err.message : String(err),
    };
    self.postMessage(fact);
  }
};

// Signal host that the module worker has finished evaluating and attached self.onmessage
self.postMessage({ kind: 'workerReady' });
