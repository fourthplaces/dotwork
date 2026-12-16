// Catalog domain engine — thin `.machine` bridge backed 100% by `catalog.machine`
// (`concurrency: latest` launch-fenced book loader + screen-gated `thumbStream` resource).
// Zero hand-rolled `loadSeq`, `lastRequestedKey`, or `thumbsRequested` state.

import type { EngineCreator } from '../../app/machineTypes.ts';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { selectActiveBranch, selectActiveProject } from '../../app/selectors.ts';
import { createCatalogContext } from '../../machines/contexts/catalog.gen.ts';
import { catalogIo, type CatalogHostPort } from '../../machines/contexts/catalog.io.ts';
import { catalogPure } from '../../machines/contexts/catalog.pure.ts';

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

export type CatalogEngineDeps = {
  loadBook: BookLoader;
  requestThumbnails?: (
    bookIds: string[],
    onThumb: (projectId: string, url: string) => void,
  ) => void;
  pauseThumbnails?: (paused: boolean) => void;
};

export const catalogEngine: EngineCreator<DotworkState, DotworkEvent, CatalogEngineDeps> = (
  { dispatch },
  deps,
) => {
  const catalogHost: CatalogHostPort = {
    async loadBook(project, branch, onProgress, opts) {
      return deps.loadBook(
        project,
        {
          id: branch.id,
          label: branch.label,
          baseKind: branch.baseKind as VariationBranch['baseKind'],
          sourceImageUrl: branch.sourceImageUrl,
        },
        onProgress,
        {
          layerModes: opts.layerModes as Record<string, 'plane' | 'particles'> | undefined,
          force: opts.force,
        },
      );
    },
    subscribeThumbnails(key, onReady) {
      deps.pauseThumbnails?.(false);
      const bookIds = key ? key.split(',').filter(Boolean) : [];
      if (bookIds.length > 0) {
        deps.requestThumbnails?.(bookIds, onReady);
      }
      return () => {
        deps.pauseThumbnails?.(true);
      };
    },
  };

  let prevBookLoadState = 'idle';
  let prevRequestKey = '';

  const ctx = createCatalogContext({
    pure: catalogPure,
    io: catalogIo,
    ports: { catalogHost },
    onEvent(ev, snap) {
      if (
        snap.bookLoad.state === 'loading' &&
        (prevBookLoadState !== 'loading' || snap.bookLoad.requestKey !== prevRequestKey)
      ) {
        dispatch({
          type: 'catalog/bookLoadStarted',
          projectId: snap.bookLoad.projectId,
          branchId: snap.bookLoad.branchId,
          progressText: snap.bookLoad.progressText,
          progressDetail: snap.bookLoad.progressDetail,
          progressValue: snap.bookLoad.progressValue,
        });
      }
      prevBookLoadState = snap.bookLoad.state;
      prevRequestKey = snap.bookLoad.state === 'loading' ? snap.bookLoad.requestKey : '';

      if (ev.type === 'loadBook.progress') {
        dispatch({
          type: 'catalog/bookLoadProgress',
          projectId: ev.projectId,
          detail: ev.detail,
          value: ev.value,
        });
      } else if (ev.type === 'loadBook.ok') {
        dispatch({
          type: 'catalog/bookLoaded',
          projectId: ev.projectId,
          branchId: ev.branchId,
          book: ev.book,
          sceneIndex: ev.sceneIndex,
        });
      } else if (ev.type === 'loadBook.fail') {
        dispatch({
          type: 'catalog/bookLoadFailed',
          projectId: ev.projectId,
          said: ev.said,
        });
      } else if (ev.type === 'thumbStream.ready') {
        dispatch({
          type: 'catalog/thumbnailReady',
          projectId: ev.projectId,
          url: ev.url,
        });
      }
    },
  });

  return {
    handleEvent(_event, state, before) {
      if (state.workspace.screen === 'home' && state.workspace.projects.length > 0) {
        const bookIds = [
          ...new Set(
            state.workspace.projects
              .filter((p) => p.engine !== 'render-module')
              .map((p) => p.bookId)
              .filter((id): id is string => Boolean(id)),
          ),
        ];
        ctx.in.homeEntered({
          bookIdsKey: bookIds.join(','),
          bookIds,
        });
      } else if (
        state.workspace.screen !== 'home' &&
        before.workspace.screen !== state.workspace.screen
      ) {
        ctx.in.workspaceEntered();
      }

      if (state.workspace.openProjectId && state.workspace.screen === 'workspace') {
        const proj = selectActiveProject(state);
        const branch = selectActiveBranch(state);
        if (
          proj &&
          proj.surfaceKind !== 'dom' &&
          proj.engine !== 'render-module' &&
          proj.engine !== 'custom' &&
          !proj.isCustom &&
          !proj.renderModuleId
        ) {
          const modeMap = state.pipeline.layerModesByKey[`${proj.id}::${branch.id}`];
          const modeSig = modeMap
            ? Object.keys(modeMap)
                .sort()
                .map((k) => `${k}:${modeMap[k]}`)
                .join(',')
            : '';
          const requestKey = `${proj.id}::${branch.id}::${branch.baseKind}::${branch.sourceImageUrl ?? ''}::${modeSig}::${state.pipeline.reloadNonce}`;
          const prevKey = ctx.getSnapshot().bookLoadData.lastRequestKey;
          const force = state.pipeline.reloadNonce > 0 && prevKey !== '' && requestKey !== prevKey;
          ctx.in.bookRequested({
            requestKey,
            project: proj,
            branch: {
              id: branch.id,
              label: branch.label,
              baseKind: branch.baseKind,
              sourceImageUrl: branch.sourceImageUrl ?? null,
            },
            layerModes: modeMap ?? null,
            force,
          });
        }
      }
    },
    dispose() {
      ctx.dispose();
    },
  };
};
