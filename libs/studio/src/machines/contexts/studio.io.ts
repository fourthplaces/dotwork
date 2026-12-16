import { defineStudioIo, type StudioPorts } from './studio.gen.ts';

export interface StudioHostPort {
  mount(onReady: () => void): () => void;
}

export interface StudioIoPorts extends StudioPorts {
  readonly studioHost: StudioHostPort;
}

export const studioIo = defineStudioIo<StudioIoPorts>({
  resources: {
    hostBridge(_item, { studioHost, emit }) {
      return studioHost.mount(() => emit.ready());
    },
  },
});
