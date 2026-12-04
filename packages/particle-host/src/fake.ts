// Pure in-memory FakeStageHost for standalone tests and swap proofs (Unplug bones.md Rule 8).

import type { RendererCommand, RendererFact, StageHost } from './protocol.ts';

export type FakeStageHost = StageHost & {
  readonly commands: RendererCommand[];
  emit: (fact: RendererFact) => void;
  readonly disposed: boolean;
};

export function createFakeStageHost(): FakeStageHost {
  const listeners = new Set<(fact: RendererFact) => void>();
  const commands: RendererCommand[] = [];
  let disposed = false;

  return {
    get commands() {
      return commands;
    },
    get disposed() {
      return disposed;
    },
    send(command) {
      if (disposed) return;
      commands.push(command);
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    emit(fact) {
      if (disposed) return;
      for (const listener of [...listeners]) listener(fact);
    },
    dispose() {
      disposed = true;
      listeners.clear();
    },
  };
}
