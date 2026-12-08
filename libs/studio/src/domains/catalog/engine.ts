// Catalog domain engine — single responsibility: load BookDocuments for the active project
// and dispatch ONLY catalog/* facts.

import type { EngineCreator } from '@fourthplaces/machine';
import type { BookDocument } from '@dotwork/particle-host/protocol';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { selectActiveBranch, selectActiveProject } from '../../app/selectors.ts';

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
) => Promise<{ book: BookDocument; sceneIndex: number; suggestedLook?: string | null } | null>;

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
  let loadSeq = 0;
  let lastRequestedKey = '';
  let thumbsRequested = false;

  function ensureHomeThumbnails(state: DotworkState) {
    deps.pauseThumbnails?.(false);
    if (thumbsRequested) return;
    const bookIds = [
      ...new Set(
        state.workspace.projects
          .filter((p) => p.engine !== 'render-module')
          .map((p) => p.bookId)
          .filter((id): id is string => Boolean(id)),
      ),
    ];
    if (bookIds.length === 0) return;
    thumbsRequested = true;
    deps.requestThumbnails?.(bookIds, (projectId, url) => {
      dispatch({ type: 'catalog/thumbnailReady', projectId, url });
    });
  }

  async function loadProjectBook(
    project: ProjectSummary,
    branch: Pick<VariationBranch, 'id' | 'label' | 'baseKind' | 'sourceImageUrl'>,
    opts?: { layerModes?: Record<string, 'plane' | 'particles'>; force?: boolean },
  ) {
    const seq = ++loadSeq;
    const isAutoImage = branch.baseKind === 'auto-image';
    const label = isAutoImage ? branch.label : project.title;
    dispatch({
      type: 'catalog/bookLoadStarted',
      projectId: project.id,
      branchId: branch.id,
      progressText: isAutoImage ? `Translating ${label}` : `Opening ${label}`,
      progressDetail: isAutoImage ? 'Analyzing illustration into 3D layers…' : 'Loading scene data…',
      progressValue: isAutoImage ? null : 0.14,
    });
    const onProgress: BookLoadProgress = (step) => {
      if (seq !== loadSeq) return;
      dispatch({
        type: 'catalog/bookLoadProgress',
        projectId: project.id,
        detail: step.detail,
        value: step.value,
      });
    };
    try {
      const loaded = await deps.loadBook(project, branch, onProgress, opts);
      if (seq !== loadSeq) return;
      if (!loaded) {
        dispatch({
          type: 'catalog/bookLoadFailed',
          projectId: project.id,
          said: `No particle scene available for ${label}.`,
        });
        return;
      }
      dispatch({
        type: 'catalog/bookLoaded',
        projectId: project.id,
        branchId: branch.id,
        book: loaded.book,
        sceneIndex: loaded.sceneIndex,
        suggestedLook: loaded.suggestedLook ?? null,
      });
    } catch (err) {
      if (seq !== loadSeq) return;
      dispatch({
        type: 'catalog/bookLoadFailed',
        projectId: project.id,
        said: err instanceof Error ? err.message : 'Failed to load particle book.',
      });
    }
  }

  return {
    handleEvent(_event, state, before) {
      if (state.workspace.screen === 'home' && state.workspace.projects.length > 0) {
        lastRequestedKey = '';
        if (before.workspace.screen !== 'home' || before.workspace.projects.length === 0) {
          ensureHomeThumbnails(state);
        }
      } else if (state.workspace.screen !== 'home' && before.workspace.screen !== state.workspace.screen) {
        deps.pauseThumbnails?.(true);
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
            ? Object.keys(modeMap).sort().map((k) => `${k}:${modeMap[k]}`).join(',')
            : '';
          const wantKey = `${proj.id}::${branch.id}::${branch.baseKind}::${branch.sourceImageUrl ?? ''}::${modeSig}::${state.pipeline.reloadNonce}`;
          if (wantKey !== lastRequestedKey) {
            const forceReload = state.pipeline.reloadNonce > 0 && lastRequestedKey !== '';
            lastRequestedKey = wantKey;
            void loadProjectBook(proj, branch, { layerModes: modeMap, force: forceReload });
          }
        }
      }
    },
  };
};
