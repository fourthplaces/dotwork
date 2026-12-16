import { defineDesktopIo, type DesktopPorts } from './desktop.gen.ts';
import type { DesktopHostCommand } from './types.gen.ts';

export interface DesktopHostPort {
  mount(emitFact: (event: DesktopHostCommand) => void): () => void;
  handleEvent(event: DesktopHostCommand): void | Promise<void>;
}

export interface DesktopIoPorts extends DesktopPorts {
  readonly desktopHost: DesktopHostPort;
}

export const desktopIo = defineDesktopIo<DesktopIoPorts>({
  effects: {
    async runCommand(input, { desktopHost, ok, fail }) {
      try {
        await desktopHost.handleEvent(input.event);
        return ok();
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
  },
  resources: {
    hostBridge(_item, { desktopHost, emit }) {
      return desktopHost.mount((event) => emit.fact(event));
    },
  },
});
