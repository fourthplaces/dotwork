import { definePipelineIo } from './pipeline.gen.ts';
import type { LayerProviderStatus, PlaybookEntry } from './types.gen.ts';

export interface PipelineHostPort {
  readonly loadInitial: (signal: AbortSignal) => Promise<{
    readonly status: LayerProviderStatus | null;
    readonly entries: readonly PlaybookEntry[] | null;
  }>;
  readonly savePlaybook: (
    req: {
      readonly projectTitle: string;
      readonly layerId: string;
      readonly entry: PlaybookEntry;
    },
    signal: AbortSignal,
  ) => Promise<readonly PlaybookEntry[]>;
  readonly rechoreograph: (
    req: { readonly cacheKey: string; readonly label: string },
    signal: AbortSignal,
  ) => Promise<void>;
}

export const pipelineIo = definePipelineIo<{ readonly pipelineHost: PipelineHostPort }>({
  effects: {
    async loadInitial(_input, ctx) {
      try {
        const res = await ctx.pipelineHost.loadInitial(ctx.signal);
        return ctx.ok(res.status, res.entries);
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Unable to reach pipeline backend.',
        );
      }
    },
    async savePlaybook(_input, ctx) {
      const entry = ctx.data.pendingEntry;
      if (!entry) {
        return ctx.fail('Missing Playbook entry payload.');
      }
      try {
        const entries = await ctx.pipelineHost.savePlaybook(
          {
            projectTitle: ctx.data.pendingProjectTitle,
            layerId: ctx.data.pendingLayerId,
            entry,
          },
          ctx.signal,
        );
        return ctx.ok(entries);
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Failed to save Playbook entry.',
        );
      }
    },
    async runRechoreograph(_input, ctx) {
      try {
        await ctx.pipelineHost.rechoreograph(
          {
            cacheKey: ctx.data.pendingCacheKey,
            label: ctx.data.pendingLabel,
          },
          ctx.signal,
        );
        return ctx.ok();
      } catch (err) {
        return ctx.fail(
          err instanceof Error ? err.message : 'Failed to re-direct layers.',
        );
      }
    },
  },
});
