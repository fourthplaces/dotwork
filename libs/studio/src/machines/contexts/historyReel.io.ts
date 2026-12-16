import { defineHistoryReelIo, type HistoryReelPorts } from './historyReel.gen.ts';
import type {
  ActiveHistoryTakeSummary,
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
  readonly elementScope: ElementTimeMachineScope | null;
}

export interface HistoryReelPort {
  loadReel(
    opts: {
      canvasPath: string | null;
      activeRef: string;
      elementScope: ElementTimeMachineScope | null;
      existingBeats: readonly HistoryBeat[];
      existingRefs: Readonly<Record<string, string>>;
      existingLiveBeatId: string | null;
    },
    signal: AbortSignal,
  ): Promise<HistoryReelLoadedPayload>;
  renderPlayhead(
    opts: {
      canvasPath: string | null;
      activeRef: string;
      liveBeatId: string | null;
      timelineBeatIds: readonly string[];
      tape: PatchTapeWindow | null;
      playheadIndex: number;
      blinkCommitted: boolean;
      elementScope: ElementTimeMachineScope | null;
      liveUpdatesBehind: number;
    },
    signal: AbortSignal,
  ): Promise<readonly string[]>;
  hydrateLive(canvasPath: string | null, signal: AbortSignal): Promise<void>;
  prepareCommit(
    opts: {
      canvasPath: string | null;
      elementScope: ElementTimeMachineScope | null;
      playheadIndex: number;
      timelineBeatIds: readonly string[];
      activeRef: string;
      strategy: GraftStrategy | null;
      fullGraph: boolean;
    },
    signal: AbortSignal,
  ): Promise<PreparedHistoryCommit>;
  readonly applyPrepared: (
    opts: {
      canvasPath: string | null;
      elementScope: ElementTimeMachineScope | null;
      beats: readonly HistoryBeat[];
      playheadIndex: number;
      timelineBeatIds: readonly string[];
      prepared: PreparedHistoryCommit | null;
      strategy: GraftStrategy | null;
      fullGraph: boolean;
      allowWarnings: boolean;
    },
    signal: AbortSignal,
  ) => Promise<void>;
  readonly bookmarkBeat?: (
    beatId: string,
    bookmarked: boolean,
    signal: AbortSignal,
  ) => Promise<void>;
  readonly addBeatNote?: (
    req: {
      readonly beatId: string;
      readonly text: string;
      readonly sourceId: string | null;
      readonly path: string | null;
    },
    signal: AbortSignal,
  ) => Promise<void>;
  readonly createTake?: (
    refName: string,
    fromBeatId: string | undefined,
    signal: AbortSignal,
  ) => Promise<{ readonly refName: string; readonly refs: Record<string, string> }>;
  readonly deleteTake?: (
    refName: string,
    signal: AbortSignal,
  ) => Promise<{ readonly refs: Record<string, string> }>;
  readonly seedTakes?: (signal: AbortSignal) => Promise<{
    readonly takes: ReadonlyArray<ActiveHistoryTakeSummary>;
    readonly refs: Record<string, string>;
  }>;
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
            existingBeats: data.beats,
            existingRefs: data.refs,
            existingLiveBeatId: data.liveBeatId,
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
          loaded.elementScope,
        );
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },

    async renderPlayhead(_input, { historyPort, signal, data, ok, fail }) {
      try {
        const changedVirtIds = await historyPort.renderPlayhead(
          {
            canvasPath: data.canvasPath,
            activeRef: data.activeRef,
            liveBeatId: data.liveBeatId,
            timelineBeatIds: data.timelineBeatIds,
            tape: data.tape,
            playheadIndex: data.playheadIndex,
            blinkCommitted: data.blinkCommitted,
            elementScope: data.elementScope,
            liveUpdatesBehind: data.liveUpdatesBehind,
          },
          signal,
        );
        return ok(changedVirtIds);
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },

    async hydrateLive(_input, { historyPort, signal, data, ok, fail }) {
      if (!data.needsLiveHydrate) return ok();
      try {
        await historyPort.hydrateLive(data.canvasPath, signal);
        return ok();
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },

    async prepareCommit(_input, { historyPort, signal, data, ok, fail }) {
      try {
        const prepared = await historyPort.prepareCommit(
          {
            canvasPath: data.canvasPath,
            elementScope: data.elementScope,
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
            canvasPath: data.canvasPath,
            elementScope: data.elementScope,
            beats: data.beats,
            playheadIndex: data.playheadIndex,
            timelineBeatIds: data.timelineBeatIds,
            prepared: data.prepared,
            strategy: data.prepareStrategy,
            fullGraph: data.pendingFullGraph,
            allowWarnings: data.pendingAllowWarnings,
          },
          signal,
        );
        return ok();
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },

    async bookmarkBeat(input, { historyPort, signal, data, ok, fail }) {
      const targetId = input.beatId ?? data.timelineBeatIds[data.playheadIndex] ?? null;
      if (!targetId || !historyPort.bookmarkBeat) return fail('No target beat.');
      const existing = data.beats.find((b) => b.id === targetId);
      const nextBookmarked = !existing?.bookmarked;
      try {
        await historyPort.bookmarkBeat(targetId, nextBookmarked, signal);
        return ok(targetId, nextBookmarked);
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },

    async addBeatNote(input, { historyPort, signal, data, ok, fail }) {
      const targetId = input.beatId ?? data.timelineBeatIds[data.playheadIndex] ?? null;
      const trimmed = input.text.trim();
      if (!targetId || !trimmed || !historyPort.addBeatNote) return ok();
      try {
        await historyPort.addBeatNote(
          {
            beatId: targetId,
            text: trimmed,
            sourceId: input.sourceId,
            path: input.path ?? data.canvasPath,
          },
          signal,
        );
        return ok();
      } catch (err) {
        return fail(err instanceof Error ? err.message : String(err));
      }
    },

    async createTake(input, { historyPort, signal, ok, fail }) {
      if (!historyPort.createTake) return fail('No active session.');
      try {
        const res = await historyPort.createTake(
          input.refName,
          input.fromBeatId ?? undefined,
          signal,
        );
        return ok(res.refName, res.refs);
      } catch (err) {
        return fail(err instanceof Error ? err.message : 'Failed to create take.');
      }
    },

    async deleteTake(input, { historyPort, signal, ok, fail }) {
      if (!historyPort.deleteTake || input.refName === 'main') return fail('Cannot delete main take.');
      try {
        const res = await historyPort.deleteTake(input.refName, signal);
        return ok(input.refName, res.refs);
      } catch (err) {
        return fail(err instanceof Error ? err.message : 'Failed to delete take.');
      }
    },

    async seedTakes(_input, { historyPort, signal, ok, fail }) {
      if (!historyPort.seedTakes) return ok([], {});
      try {
        const res = await historyPort.seedTakes(signal);
        return ok(res.takes, res.refs);
      } catch {
        return fail();
      }
    },
  },
});
