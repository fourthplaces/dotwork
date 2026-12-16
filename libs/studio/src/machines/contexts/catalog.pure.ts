import {
  defineCatalogPure,
  type CatalogBookLoadData,
  type CatalogBookLoadLoadingState,
  type CatalogBookLoadState,
  type CatalogBranchRef,
  type CatalogSnapshot,
  type CatalogThumbnailsState,
} from './catalog.gen.ts';
import type { ProjectSummary } from './types.gen.ts';

function startBookLoad(
  ev: {
    readonly requestKey: string;
    readonly project: ProjectSummary;
    readonly branch: CatalogBranchRef;
    readonly layerModes: Readonly<Record<string, string>> | null;
    readonly force: boolean;
  },
  data: CatalogBookLoadData,
) {
  const projectId = ev.project?.id || 'project';
  const branchId = ev.branch?.id || 'default';
  const isAutoImage = ev.branch?.baseKind === 'auto-image';
  const label = isAutoImage ? ev.branch?.label || projectId : ev.project?.title || projectId;
  data.lastRequestKey = ev.requestKey;
  data.pendingProject = ev.project;
  data.pendingBranch = ev.branch;
  data.pendingLayerModes = ev.layerModes;
  data.pendingForce = ev.force;
  return {
    projectId,
    branchId,
    requestKey: ev.requestKey,
    progressText: isAutoImage ? `Translating ${label}` : `Opening ${label}`,
    progressDetail: isAutoImage ? 'Analyzing illustration into 3D layers…' : 'Loading scene data…',
    progressValue: isAutoImage ? null : 0.14,
  };
}

function shouldReload(
  ev: { readonly requestKey: string; readonly force: boolean },
  data: CatalogBookLoadData,
): boolean {
  if (!ev.requestKey) return false;
  return ev.force || ev.requestKey !== data.lastRequestKey;
}

export const catalogPure = defineCatalogPure({
  bookLoad: {
    idle: {
      bookRequested(_st, ev, next, data) {
        if (!shouldReload(ev, data)) return next.stay();
        return next.loading(startBookLoad(ev, data));
      },
      homeEntered(_st, _ev, data) {
        data.lastRequestKey = '';
      },
    },
    loading: {
      'after:60s'(st, _ev, next) {
        return next.failed({
          projectId: st.projectId,
          requestKey: st.requestKey,
          error: 'Timed out loading particle book.',
        });
      },
      bookRequested(_st, ev, next, data) {
        if (!shouldReload(ev, data)) return next.stay();
        return next.loading(startBookLoad(ev, data));
      },
      homeEntered(_st, _ev, next, data) {
        data.lastRequestKey = '';
        return next.idle();
      },
      'loadBook.progress'(st: CatalogBookLoadLoadingState, ev) {
        st.progressDetail = ev.detail;
        st.progressValue = ev.value;
      },
      'loadBook.ok'(st, ev, next) {
        return next.ready({
          projectId: ev.projectId || st.projectId,
          branchId: ev.branchId || st.branchId,
          requestKey: st.requestKey,
        });
      },
      'loadBook.fail'(st, ev, next) {
        return next.failed({
          projectId: ev.projectId || st.projectId,
          requestKey: st.requestKey,
          error: ev.said,
        });
      },
    },
    ready: {
      bookRequested(_st, ev, next, data) {
        if (!shouldReload(ev, data)) return next.stay();
        return next.loading(startBookLoad(ev, data));
      },
      homeEntered(_st, _ev, next, data) {
        data.lastRequestKey = '';
        return next.idle();
      },
    },
    failed: {
      bookRequested(_st, ev, next, data) {
        if (!shouldReload(ev, data)) return next.stay();
        return next.loading(startBookLoad(ev, data));
      },
      homeEntered(_st, _ev, next, data) {
        data.lastRequestKey = '';
        return next.idle();
      },
    },
    properties: {
      'loading always tracks non-empty projectId and requestKey'(_before, after: CatalogSnapshot) {
        if (after.bookLoad.state !== 'loading') return true;
        return (
          after.bookLoad.projectId.length > 0 &&
          after.bookLoad.requestKey.length > 0 &&
          after.bookLoad.requestKey === after.bookLoadData.lastRequestKey
        );
      },
      'homeEntered always returns bookLoad to idle'(_before, after: CatalogSnapshot, ev) {
        if (ev.type !== 'homeEntered') return true;
        return after.bookLoad.state === 'idle' && after.bookLoadData.lastRequestKey === '';
      },
    },
  },
  thumbnails: {
    paused: {
      homeEntered(_st, ev, next, data) {
        if (!ev.bookIdsKey || ev.bookIds.length === 0) return next.stay();
        data.bookIds = [...ev.bookIds];
        return next.active({ requestedKey: ev.bookIdsKey });
      },
    },
    active: {
      homeEntered(st, ev, next, data) {
        if (!ev.bookIdsKey || ev.bookIds.length === 0 || ev.bookIdsKey === st.requestedKey) {
          return next.stay();
        }
        data.bookIds = [...ev.bookIds];
        return next.active({ requestedKey: ev.bookIdsKey });
      },
      workspaceEntered(_st, _ev, next) {
        return next.paused();
      },
      'thumbStream.ready'() {
        // Handled via event listener / host projection
      },
    },
    properties: {
      'workspaceEntered always pauses thumbnails'(_before, after: CatalogSnapshot, ev) {
        if (ev.type !== 'workspaceEntered') return true;
        return after.thumbnails.state === 'paused';
      },
    },
  },
  views: {
    thumbStreamKeys(st: CatalogThumbnailsState) {
      if (st.state !== 'active' || !st.requestedKey) return [];
      return [st.requestedKey];
    },
    bookLoadUi(st: CatalogBookLoadState) {
      if (st.state === 'loading') {
        return {
          status: 'loading',
          projectId: st.projectId,
          branchId: st.branchId,
          requestKey: st.requestKey,
          progressText: st.progressText,
          progressDetail: st.progressDetail,
          progressValue: st.progressValue,
          error: null,
        };
      }
      if (st.state === 'ready') {
        return {
          status: 'ready',
          projectId: st.projectId,
          branchId: st.branchId,
          requestKey: st.requestKey,
          progressText: '',
          progressDetail: '',
          progressValue: null,
          error: null,
        };
      }
      if (st.state === 'failed') {
        return {
          status: 'failed',
          projectId: st.projectId,
          branchId: null,
          requestKey: st.requestKey,
          progressText: '',
          progressDetail: '',
          progressValue: null,
          error: st.error,
        };
      }
      return {
        status: 'idle',
        projectId: null,
        branchId: null,
        requestKey: '',
        progressText: '',
        progressDetail: '',
        progressValue: null,
        error: null,
      };
    },
    thumbnailsUi(st: CatalogThumbnailsState) {
      return {
        active: st.state === 'active',
        requestedKey: st.state === 'active' ? st.requestedKey : '',
      };
    },
  },
});
