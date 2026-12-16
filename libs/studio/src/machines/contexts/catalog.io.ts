import { defineCatalogIo, type CatalogBranchRef } from './catalog.gen.ts';
import type { BookDocument, ProjectSummary } from './types.gen.ts';

export interface CatalogHostPort {
  readonly loadBook: (
    project: ProjectSummary,
    branch: CatalogBranchRef,
    onProgress: (step: { readonly detail: string; readonly value: number | null }) => void,
    opts: {
      readonly layerModes?: Readonly<Record<string, string>>;
      readonly force?: boolean;
      readonly signal: AbortSignal;
    },
  ) => Promise<{ readonly book: BookDocument; readonly sceneIndex: number } | null>;
  readonly subscribeThumbnails: (
    key: string,
    onReady: (projectId: string, url: string) => void,
  ) => () => void;
}

export const catalogIo = defineCatalogIo<{ readonly catalogHost: CatalogHostPort }>({
  effects: {
    async loadBook(input, ctx) {
      const proj = ctx.data.pendingProject;
      const branch = ctx.data.pendingBranch;
      if (!proj || !branch) {
        return ctx.fail(input.projectId, 'Missing project or branch payload for book load.');
      }
      const isAutoImage = branch.baseKind === 'auto-image';
      const label = isAutoImage ? branch.label : proj.title;
      try {
        const loaded = await ctx.catalogHost.loadBook(
          proj,
          branch,
          (step) => {
            if (!ctx.signal.aborted) {
              ctx.emit.progress(proj.id, step.detail, step.value);
            }
          },
          {
            layerModes: ctx.data.pendingLayerModes ?? undefined,
            force: ctx.data.pendingForce,
            signal: ctx.signal,
          },
        );
        if (!loaded) {
          return ctx.fail(proj.id, `No particle scene available for ${label}.`);
        }
        return ctx.ok(proj.id, branch.id, loaded.book, loaded.sceneIndex);
      } catch (err) {
        return ctx.fail(
          proj.id,
          err instanceof Error ? err.message : 'Failed to load particle book.',
        );
      }
    },
  },
  resources: {
    thumbStream(key, ctx) {
      return ctx.catalogHost.subscribeThumbnails(key, (projectId, url) => {
        if (!ctx.signal.aborted) {
          ctx.emit.ready(projectId, url);
        }
      });
    },
  },
});
