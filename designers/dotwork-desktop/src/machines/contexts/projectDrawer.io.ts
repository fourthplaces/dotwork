import { defineProjectDrawerIo, type ProjectDrawerPorts } from './projectDrawer.gen.ts';
import type { ProjectDrawerHostCommand } from './types.gen.ts';

export interface ProjectDrawerHostPort {
  mount(emitFact: (event: ProjectDrawerHostCommand) => void): () => void;
  handleEvent(event: ProjectDrawerHostCommand): void | Promise<void>;
}

export interface ProjectDrawerIoPorts extends ProjectDrawerPorts {
  readonly drawerHost: ProjectDrawerHostPort;
}

export const projectDrawerIo = defineProjectDrawerIo<ProjectDrawerIoPorts>({
  effects: {
    async runCommand(input, { drawerHost, ok, fail }) {
      try {
        await drawerHost.handleEvent(input.event);
        return ok();
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
  },
  resources: {
    hostBridge(_item, { drawerHost, emit }) {
      return drawerHost.mount((event) => emit.fact(event));
    },
  },
});
