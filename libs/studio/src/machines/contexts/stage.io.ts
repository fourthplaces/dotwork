import { defineStageIo } from './stage.gen.ts';
import type {
  CutoutAssetApply,
  FilteredAiHostCommand,
  PcEnvironmentContext,
  PcInspectedNode,
  PcInspectedStyleMixin,
  PcGraphInterface,
  StudioSessionSnapshot,
} from './types.gen.ts';

export interface StageAsyncHostPort {
  readonly checkCapabilities: (signal: AbortSignal) => Promise<boolean>;
  readonly applyAiHostCommand?: (cmd: FilteredAiHostCommand) => Promise<void> | void;
  readonly applyCutoutAssets?: (assets: CutoutAssetApply) => Promise<void> | void;
  readonly runCutout: (
    req: {
      readonly dataUrl: string;
      readonly projectId: string | null;
      readonly hostGeneration: number;
      readonly docRevision: number;
    },
    signal: AbortSignal,
  ) => Promise<{
    readonly ok: boolean;
    readonly text: string;
    readonly projectId: string | null;
    readonly hostGeneration: number;
    readonly docRevision: number;
    readonly maskDataUrl: string | null;
    readonly cutoutDataUrl: string | null;
  }>;
  readonly runExport: (
    req: {
      readonly bundleJson: string;
      readonly filename: string;
      readonly destination: 'download' | 'embed';
    },
    signal: AbortSignal,
  ) => Promise<{ readonly ok: boolean; readonly text: string }>;
  readonly runHistoryOp: (
    kind: 'undo' | 'redo' | 'restore',
    cursor: number,
    signal: AbortSignal,
  ) => Promise<void>;
  readonly loadInitialSnapshot: (signal: AbortSignal) => Promise<StudioSessionSnapshot>;
  readonly fetchPcInterface: (
    entry: string | null,
    signal: AbortSignal,
  ) => Promise<PcGraphInterface | null>;
  readonly inspectPcNode: (
    req: {
      readonly entry: string;
      readonly virtId: string;
      readonly activeVariants: ReadonlyArray<string>;
      readonly environment: PcEnvironmentContext | null;
    },
    signal: AbortSignal,
  ) => Promise<PcInspectedNode | null>;
  readonly inspectPcStyleMixin: (
    req: {
      readonly entry: string | null;
      readonly file: string;
      readonly name: string;
      readonly activeVariants: ReadonlyArray<string>;
    },
    signal: AbortSignal,
  ) => Promise<PcInspectedStyleMixin | null>;
}

export const stageIo = defineStageIo<{ readonly stageHost: StageAsyncHostPort }>({
  effects: {
    async checkCapabilities(_input, ctx) {
      try {
        const available = await ctx.stageHost.checkCapabilities(ctx.signal);
        return ctx.ok(available);
      } catch {
        return ctx.fail();
      }
    },
    async applyAiHostCommand(input, ctx) {
      try {
        await ctx.stageHost.applyAiHostCommand?.(input.cmd);
        return ctx.ok();
      } catch {
        return ctx.fail();
      }
    },
    async applyCutoutAssets(input, ctx) {
      try {
        await ctx.stageHost.applyCutoutAssets?.(input.assets);
        return ctx.ok();
      } catch {
        return ctx.fail();
      }
    },
    async runCutout(_input, ctx) {
      try {
        const res = await ctx.stageHost.runCutout(
          {
            dataUrl: ctx.data.pendingDataUrl,
            projectId: ctx.data.pendingProjectId,
            hostGeneration: ctx.data.pendingHostGeneration,
            docRevision: ctx.data.pendingDocRevision,
          },
          ctx.signal,
        );
        return res.ok
          ? ctx.ok(
              res.projectId,
              res.hostGeneration,
              res.docRevision,
              res.text,
              res.maskDataUrl,
              res.cutoutDataUrl,
            )
          : ctx.fail(res.text);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : 'Vision cutout failed.');
      }
    },
    async runExport(_input, ctx) {
      try {
        const res = await ctx.stageHost.runExport(
          {
            bundleJson: ctx.data.pendingBundleJson,
            filename: ctx.data.pendingFilename,
            destination: ctx.data.pendingDestination,
          },
          ctx.signal,
        );
        return res.ok ? ctx.ok(res.text) : ctx.fail(res.text);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : 'Bundle export failed.');
      }
    },
    async runHistoryOp(_input, ctx) {
      try {
        await ctx.stageHost.runHistoryOp(ctx.data.opKind, ctx.data.targetCursor, ctx.signal);
        return ctx.ok();
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : 'History operation failed.');
      }
    },
    async loadInitialSnapshot(_input, ctx) {
      try {
        const snap = await ctx.stageHost.loadInitialSnapshot(ctx.signal);
        return ctx.ok(snap);
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Failed to load initial session snapshot.',
        );
      }
    },
    async fetchPcInterface(input, ctx) {
      try {
        const iface = await ctx.stageHost.fetchPcInterface(input.entry, ctx.signal);
        return ctx.ok(iface);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : 'getPcInterface failed.');
      }
    },
    async inspectPcNode(_input, ctx) {
      try {
        const inspected = await ctx.stageHost.inspectPcNode(
          {
            entry: ctx.data.pendingEntry,
            virtId: ctx.data.pendingVirtId,
            activeVariants: ctx.data.pendingVariants,
            environment: ctx.data.pendingEnvironment,
          },
          ctx.signal,
        );
        return ctx.ok(inspected);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : 'inspectPcNode failed.');
      }
    },
    async inspectPcStyleMixin(_input, ctx) {
      try {
        const inspected = await ctx.stageHost.inspectPcStyleMixin(
          {
            entry: ctx.data.pendingEntry,
            file: ctx.data.pendingFile,
            name: ctx.data.pendingName,
            activeVariants: ctx.data.pendingVariants,
          },
          ctx.signal,
        );
        return ctx.ok(inspected);
      } catch (err) {
        return ctx.fail(err instanceof Error ? err.message : 'inspectPcStyleMixin failed.');
      }
    },
  },
});
