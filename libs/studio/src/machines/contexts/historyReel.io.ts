import { defineHistoryReelIo, type HistoryReelPorts } from './historyReel.gen.ts';
import type {
  ElementTimeMachineScope,
  GraftStrategy,
  HistoryBeat,
  PatchTapeWindow,
  PreparedHistoryCommit,
} from './types.gen.ts';

export interface HistoryReelLoadedPayload {
  readonly canvasPath: string | null;
  readonly beats: HistoryBeat[];
  readonly refs: Record<string, string>;
  readonly activeRef: string;
  readonly liveBeatId: string | null;
  readonly timelineBeatIds: string[];
  readonly tape: PatchTapeWindow | null;
  readonly playheadIndex: number;
}

export interface HistoryReelPort {
  loadReel(
    opts: {
      canvasPath: string | null;
      activeRef: string;
      elementScope: ElementTimeMachineScope | null;
    },
    signal: AbortSignal,
  ): Promise<HistoryReelLoadedPayload>;
  prepareCommit(
    opts: {
      playheadIndex: number;
      timelineBeatIds: readonly string[];
      activeRef: string;
      strategy: GraftStrategy | null;
      fullGraph: boolean;
    },
    signal: AbortSignal,
  ): Promise<PreparedHistoryCommit>;
  applyPrepared(
    opts: {
      prepared: PreparedHistoryCommit | null;
      strategy: GraftStrategy | null;
      allowWarnings: boolean;
    },
    signal: AbortSignal,
  ): Promise<void>;
}

export interface HistoryReelIoPorts extends HistoryReelPorts {
  readonly historyPort: HistoryReelPort;
}

export const historyReelIo = defineHistoryReelIo<HistoryReelIoPorts>({
  effects: {
    async loadReel(_input, { historyPort, signal, data, ok, fail }) {
      try {
        const loaded = await historyPort.loadReel(
          {
            canvasPath: data.canvasPath,
            activeRef: data.activeRef,
            elementScope: data.elementScope,
          },
          signal,
        );
        return ok(
          loaded.canvasPath,
          loaded.beats,
          loaded.refs,
          loaded.activeRef,
          loaded.liveBeatId,
          loaded.timelineBeatIds,
          loaded.tape,
          loaded.playheadIndex,
        );
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
    async prepareCommit(_input, { historyPort, signal, data, ok, fail }) {
      try {
        const prepared = await historyPort.prepareCommit(
          {
            playheadIndex: data.playheadIndex,
            timelineBeatIds: data.timelineBeatIds,
            activeRef: data.activeRef,
            strategy: data.prepareStrategy,
            fullGraph: data.pendingFullGraph,
          },
          signal,
        );
        return ok(prepared);
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
    async applyPrepared(_input, { historyPort, signal, data, ok, fail }) {
      try {
        await historyPort.applyPrepared(
          {
            prepared: data.prepared,
            strategy: data.prepareStrategy,
            allowWarnings: data.pendingAllowWarnings,
          },
          signal,
        );
        return ok();
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },
  },
});
