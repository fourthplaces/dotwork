// Catalog host port adapter for `catalog.machine` (`reaches: [catalogHost]`).

import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { CatalogHostPort } from '../../machines/contexts/catalog.io.ts';

type ProjectSummary = DotworkState['workspace']['projects'][number];
type VariationBranch = DotworkState['stage']['overridesByProject'][string] extends {
  branches?: Record<string, infer B>;
}
  ? B
  : never;

export type BookLoadProgress = (step: { detail: string; value: number | null }) => void;

export type BookLoader = (
  project: ProjectSummary,
  branch?: Pick<VariationBranch, 'id' | 'label' | 'baseKind' | 'sourceImageUrl'>,
  onProgress?: BookLoadProgress,
  opts?: { layerModes?: Record<string, 'plane' | 'particles'>; force?: boolean },
) => Promise<{ book: BookDocument; sceneIndex: number } | null>;

export type CatalogHostOptions = {
  loadBook?: BookLoader;
  requestThumbnails?: (
    bookIds: string[],
    onThumb: (projectId: string, url: string) => void,
  ) => void;
  pauseThumbnails?: (paused: boolean) => void;
};

export function createCatalogHostPort(opts: CatalogHostOptions): CatalogHostPort {
  return {
    async loadBook(project, branch, onProgress, loadOpts) {
      if (!opts.loadBook) return null;
      return opts.loadBook(
        project,
        {
          id: branch.id,
          label: branch.label,
          baseKind: branch.baseKind as VariationBranch['baseKind'],
          sourceImageUrl: branch.sourceImageUrl,
        },
        onProgress,
        {
          layerModes: loadOpts.layerModes as Record<string, 'plane' | 'particles'> | undefined,
          force: loadOpts.force,
        },
      );
    },
    subscribeThumbnails(key, onReady) {
      opts.pauseThumbnails?.(false);
      const bookIds = key ? key.split(',').filter(Boolean) : [];
      if (bookIds.length > 0) {
        opts.requestThumbnails?.(bookIds, onReady);
      }
      return () => {
        opts.pauseThumbnails?.(true);
      };
    },
  };
}
