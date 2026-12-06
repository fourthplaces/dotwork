import { reducers, type Recipe } from '@fourthplaces/machine';
import type { DesktopEvent } from './events';
import type { DesktopState } from './state';
import type { OpenedTab } from './types';

function upsertTab(tabs: OpenedTab[], opened: OpenedTab): void {
  const idx = tabs.findIndex((t) => t.sessionId === opened.sessionId || t.path === opened.path);
  if (idx >= 0) {
    const existing = tabs[idx]!;
    tabs[idx] = {
      ...existing,
      ...opened,
      isBlank: opened.isBlank ?? false,
      reloadNonce: opened.reloadNonce ?? (existing.reloadNonce ?? 0) + 1,
    };
  } else {
    tabs.push(opened);
  }
}

const desktopRecipe: Recipe<DesktopState, DesktopEvent> = (draft, event) => {
  switch (event.type) {
    case 'ui/tabSelected':
      draft.activeTabId = event.tabId;
      return;

    case 'ui/navFilterSelected':
      draft.navFilter = event.filter;
      return;

    case 'ui/searchChanged':
      draft.search = event.query;
      return;

    case 'ui/contextMenuOpened':
      draft.contextMenu = event.menu;
      return;

    case 'ui/contextMenuClosed':
      draft.contextMenu = null;
      return;

    case 'ui/projectDrawerToggled': {
      const next = event.open ?? !draft.projectDrawerOpen;
      draft.projectDrawerOpen = next;
      if (next) draft.exportOpen = false;
      return;
    }

    case 'ui/exportPopoverToggled': {
      const next = event.open ?? !draft.exportOpen;
      draft.exportOpen = next;
      if (next) draft.projectDrawerOpen = false;
      return;
    }

    case 'ui/exportFormUpdated':
      draft.exportForm = { ...draft.exportForm, ...event.patch };
      return;

    case 'ui/toastDismissed':
      draft.notice = null;
      draft.error = null;
      return;

    case 'ui/exportJobDismissed':
      draft.exportJob = null;
      return;

    case 'ui/dragStateChanged':
      if (event.target === 'gallery') draft.draggingOverGallery = event.dragging;
      else draft.draggingOverBlank = event.dragging;
      return;

    case 'ui/dropActionDismissed':
      draft.pendingDropAction = null;
      return;

    case 'ui/tabDirtyMarked':
      draft.dirtyByTab[event.sessionId] = true;
      return;

    case 'ui/tabRightTabChanged':
      draft.rightTabByTab[event.sessionId] = event.tab;
      return;

    case 'ui/tabStyleApplied': {
      const { updated } = event;
      draft.rightTabByTab[updated.sessionId] = 'chat';
      const idx = draft.tabs.findIndex((t) => t.sessionId === updated.sessionId);
      if (idx >= 0) {
        const existing = draft.tabs[idx]!;
        draft.tabs[idx] = {
          ...updated,
          isBlank: false,
          reloadNonce: (existing.reloadNonce ?? 0) + 1,
        };
      }
      draft.drawerRefreshToken += 1;
      return;
    }

    case 'ui/tabReloadRequested': {
      const target = draft.tabs.find((t) => t.sessionId === event.sessionId);
      if (target) {
        target.reloadNonce = (target.reloadNonce ?? 0) + 1;
      }
      return;
    }

    case 'ui/exportProgressReported': {
      const prev = draft.exportJob;
      draft.exportJob = {
        ...event.progress,
        filename: event.progress.filename ?? prev?.filename ?? null,
        path: event.progress.path ?? prev?.path ?? null,
      };
      return;
    }

    case 'ui/noticeReported':
      draft.notice = event.text;
      return;

    case 'ui/errorReported':
      draft.error = event.text;
      return;

    case 'ui/archiveProjectRequested':
    case 'ui/restoreProjectRequested':
    case 'ui/deleteProjectPermanentRequested':
      draft.contextMenu = null;
      draft.error = null;
      return;

    case 'desktop/galleryLoaded':
      draft.info = event.info;
      draft.projects = event.projects;
      return;

    case 'desktop/tabOpened':
      upsertTab(draft.tabs, event.tab);
      draft.activeTabId = event.tab.sessionId;
      return;

    case 'desktop/tabUpdated': {
      const target = draft.tabs.find((t) => t.sessionId === event.sessionId);
      if (target) {
        Object.assign(target, event.patch);
        if (event.bumpReload) {
          target.reloadNonce = (target.reloadNonce ?? 0) + 1;
        }
      }
      return;
    }

    case 'desktop/tabClosed': {
      draft.tabs = draft.tabs.filter((t) => t.sessionId !== event.sessionId);
      delete draft.dirtyByTab[event.sessionId];
      if (draft.activeTabId === event.sessionId) {
        draft.activeTabId =
          draft.tabs.length > 0 ? draft.tabs[draft.tabs.length - 1]!.sessionId : 'home';
      }
      return;
    }

    case 'desktop/tabSaved':
      draft.dirtyByTab[event.sessionId] = false;
      return;

    case 'desktop/customPluginsLoaded':
      draft.customPluginsBySession[event.sessionId] = event.plugins;
      return;

    case 'desktop/drawerRefreshed':
      draft.drawerRefreshToken += 1;
      return;

    case 'desktop/ingestingChanged':
      draft.ingestingMedia = event.ingesting;
      return;

    case 'desktop/pendingMediaChanged':
      draft.pendingMedia = event.pending;
      return;

    case 'desktop/synthesisProgressChanged':
      draft.synthesisProgress = event.progress;
      return;

    case 'desktop/mediaBusyChanged':
      draft.mediaBusy = event.busy;
      return;

    case 'desktop/pendingDropActionChanged':
      draft.pendingDropAction = event.pending;
      return;

    case 'desktop/pipelineRunChanged':
      draft.pipelineRun = event.run;
      return;

    case 'desktop/exportJobExpired':
      if (draft.exportJob?.exportId === event.exportId) {
        draft.exportJob = null;
      }
      return;

    case 'desktop/noticeCleared':
      if (draft.notice === event.text) {
        draft.notice = null;
      }
      return;

    case 'desktop/errorCleared':
      draft.error = null;
      return;

    default:
      return;
  }
};

export const desktopReducer = reducers<DesktopState, DesktopEvent>(desktopRecipe);
