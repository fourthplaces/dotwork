import {
  defineEditCommitIo,
  type EditCommitPorts,
  type PendingCommitItem,
} from './editCommit.gen.ts';

export interface EditCommitPort {
  flushBatch(
    batch: readonly PendingCommitItem[],
    generation: number,
    signal: AbortSignal,
  ): Promise<number>;
  abortInFlight(): void;
}

export interface EditCommitIoPorts extends EditCommitPorts {
  readonly commitPort: EditCommitPort;
}

export const editCommitIo = defineEditCommitIo<EditCommitIoPorts>({
  effects: {
    async commit(_input, { commitPort, signal, data, ok, fail }) {
      try {
        const committed = await commitPort.flushBatch(data.activeBatch, data.generation, signal);
        return ok(committed);
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },

    async abortInFlight(_input, { commitPort, ok, fail }) {
      try {
        commitPort.abortInFlight();
        return ok();
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
  },
});
