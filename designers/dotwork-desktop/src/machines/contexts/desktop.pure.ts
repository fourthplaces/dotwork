import type {
  DesktopState,
  ExportFormState,
  OpenedTab,
  StudioExportProgress,
} from './types.gen.ts';
import {
  defineDesktopPure,
  type DesktopTabsData,
} from './desktop.gen.ts';

function parseDeepLink(
  rawUrl: string,
): { readonly sessionId: string; readonly hasTargetParams: boolean; readonly url: string } | null {
  const trimmed = rawUrl.trim();
  if (!trimmed.toLowerCase().startsWith('dotwork://')) return null;
  const withoutScheme = trimmed.slice('dotwork://'.length);
  const queryIdx = withoutScheme.indexOf('?');
  const pathPart = (queryIdx >= 0 ? withoutScheme.slice(0, queryIdx) : withoutScheme).replace(
    /^\/+|\/+$/g,
    '',
  );
  const queryPart = queryIdx >= 0 ? withoutScheme.slice(queryIdx + 1) : '';
  const segments = pathPart.split('/').filter((seg) => seg.length > 0);
  if (segments.length === 0) return null;
  let sessionId: string | null = null;
  if (segments[0] === 'session' && segments[1]) {
    sessionId = decodeURIComponent(segments[1]);
  } else if (segments[0] === 'active') {
    sessionId = 'active';
  } else if (segments[0] === 'open') {
    sessionId = 'active';
  } else {
    sessionId = decodeURIComponent(segments[0]!);
  }
  if (!sessionId) return null;
  const hasTargetParams =
    queryPart.includes('select=') ||
    queryPart.includes('node=') ||
    queryPart.includes('thread=') ||
    queryPart.includes('note=') ||
    queryPart.includes('focus=') ||
    queryPart.includes('canvas=') ||
    queryPart.includes('file=') ||
    queryPart.includes('pc=') ||
    queryPart.includes('follow=');
  return { sessionId, hasTargetParams, url: trimmed };
}

const DEFAULT_EXPORT_FORM: ExportFormState = Object.freeze({
  format: 'portable-html',
  duration: 3,
  fps: 24,
  loopEnabled: true,
  loopKind: 'crossfade',
  includeControls: true,
  glyphThreshold: 0.45,
});

function normalizeTab(tab: OpenedTab, sessionId: string): OpenedTab {
  if (tab && typeof tab.sessionId === 'string' && tab.sessionId === sessionId) {
    return tab;
  }
  return { ...tab, sessionId };
}

function deleteSessionEntries(data: DesktopTabsData, sessionId: string): void {
  const dirty = { ...data.dirtyByTab };
  delete dirty[sessionId];
  data.dirtyByTab = dirty;

  const right = { ...data.rightTabByTab };
  delete right[sessionId];
  data.rightTabByTab = right;

  const plugins = { ...data.customPluginsBySession };
  delete plugins[sessionId];
  data.customPluginsBySession = plugins;
}

function upsertTab(data: DesktopTabsData, rawTab: OpenedTab, sessionId: string): OpenedTab {
  const tab = normalizeTab(rawTab, sessionId);
  const existingIdx = data.tabs.findIndex(
    (t) =>
      t.sessionId === sessionId ||
      (typeof tab.path === 'string' && tab.path.length > 0 && t.path === tab.path),
  );
  if (existingIdx >= 0) {
    const prev = data.tabs[existingIdx]!;
    const merged: OpenedTab = { ...prev, ...tab, sessionId };
    if (prev.sessionId !== sessionId) {
      deleteSessionEntries(data, prev.sessionId);
    }
    const nextTabs = data.tabs.slice();
    nextTabs[existingIdx] = merged;
    data.tabs = nextTabs;
    return merged;
  }
  data.tabs = [...data.tabs, tab];
  return tab;
}

function mergeExportProgress(
  prevExportId: string | null,
  prevJob: StudioExportProgress | null,
  exportId: string,
  phase: 'preparing' | 'rendering' | 'encoding' | 'done' | 'error',
  incoming: StudioExportProgress,
): StudioExportProgress {
  const sameJob = prevExportId === exportId && prevJob !== null;
  return {
    ...incoming,
    exportId,
    phase,
    filename: incoming.filename ?? (sameJob ? prevJob.filename : undefined),
    path: incoming.path ?? (sameJob ? prevJob.path : undefined),
  };
}

function isProjectFilePath(path: string): boolean {
  const lower = path.toLowerCase();
  return lower.endsWith('.dotproj') || lower.endsWith('.pc');
}

export const desktopPure = defineDesktopPure({
  lifecycle: {},

  gallery: {
    root: {
      navFilterSelected(_s, ev, data) {
        data.navFilter = ev.filter;
      },
      searchChanged(_s, ev, data) {
        data.search = ev.query;
      },
      dragStateChanged(_s, ev, data) {
        if (ev.target === 'gallery') data.draggingOverGallery = ev.dragging;
        else data.draggingOverBlank = ev.dragging;
      },
      'nativeEvents.nativeDragHover'(_s, ev, data) {
        if (!ev.active) {
          data.draggingOverGallery = false;
          data.draggingOverBlank = false;
        }
      },
      'nativeEvents.nativeFilesDropped'(_s, _ev, data) {
        data.draggingOverGallery = false;
        data.draggingOverBlank = false;
      },
      archiveProjectRequested(_s, ev, data) {
        data.pendingAction = { kind: 'archive', path: ev.path, title: ev.title };
      },
      restoreProjectRequested(_s, ev, data) {
        data.pendingAction = { kind: 'restore', path: ev.path, title: ev.title };
      },
      deleteProjectPermanentRequested(_s, ev, data) {
        data.pendingAction = { kind: 'deletePermanent', path: ev.path, title: ev.title };
      },
      emptyArchiveRequested(_s, _ev, data) {
        const archivedPaths = data.projects
          .filter((p) => p.isArchived)
          .map((p) => p.path);
        data.pendingAction =
          archivedPaths.length > 0 ? { kind: 'emptyArchive', paths: archivedPaths } : null;
      },
      revealInFinderRequested(_s, ev, data) {
        data.pendingAction = { kind: 'revealInFinder', path: ev.path };
      },
      'runGalleryAction.ok'(_s, _ev, next, data) {
        data.pendingAction = null;
        return next.loading();
      },
      'runGalleryAction.fail'(_s, _ev, data) {
        data.pendingAction = null;
      },
    },

    idle: {
      'loadGallery.ok'(_s, ev, next, data) {
        data.info = ev.info;
        data.projects = ev.projects;
        if (!data.didBootLaunch) {
          data.didBootLaunch = true;
          data.pendingBootOpenPath = ev.initialOpenPath;
          data.pendingBootDeepLink = ev.initialDeepLink;
        } else {
          data.pendingBootOpenPath = null;
          data.pendingBootDeepLink = null;
        }
        return next.ready();
      },
    },

    loading: {
      booted() {},
      galleryRefreshRequested(_s, _ev, next) {
        return next.loading();
      },
      'nativeEvents.windowFocused'(_s, _ev, next) {
        return next.loading();
      },
      'loadGallery.ok'(_s, ev, next, data) {
        data.info = ev.info;
        data.projects = ev.projects;
        if (!data.didBootLaunch) {
          data.didBootLaunch = true;
          data.pendingBootOpenPath = ev.initialOpenPath;
          data.pendingBootDeepLink = ev.initialDeepLink;
        } else {
          data.pendingBootOpenPath = null;
          data.pendingBootDeepLink = null;
        }
        return next.ready();
      },
    },

    ready: {
      'openProject.ok'(_s, ev, next) {
        return ev.opened && ev.sessionId ? next.loading() : next.stay();
      },
      'saveTab.ok'(_s, ev, next) {
        return ev.saved ? next.loading() : next.stay();
      },
      'loadGallery.ok'(_s, ev, data) {
        data.info = ev.info;
        data.projects = ev.projects;
        data.pendingBootOpenPath = null;
        data.pendingBootDeepLink = null;
      },
      'loadGallery.fail'() {},
    },

    properties: {
      'archive filter keeps navFilter valid and loadGallery populates ready state'(
        _before,
        after,
        ev,
      ) {
        if (ev.type === 'loadGallery.ok' && after.gallery.state !== 'ready') {
          return false;
        }
        return (
          after.galleryData.navFilter === 'all' ||
          after.galleryData.navFilter === 'recents' ||
          after.galleryData.navFilter === 'local' ||
          after.galleryData.navFilter === 'archive'
        );
      },
    },
  },

  bootLaunch: {
    pending: {
      'loadGallery.ok'(_s, ev, next) {
        if (ev.initialOpenPath || ev.initialDeepLink) {
          return next.launching({
            openPath: ev.initialOpenPath,
            deepLink: ev.initialDeepLink,
          });
        }
        return next.done();
      },
    },
  },

  tabs: {
    root: {
      tabDirtyMarked(_s, ev, data) {
        data.dirtyByTab = { ...data.dirtyByTab, [ev.sessionId]: true };
      },
      tabRightTabChanged(_s, ev, data) {
        data.rightTabByTab = { ...data.rightTabByTab, [ev.sessionId]: ev.tab };
      },
      tabReloadRequested(_s, ev, data) {
        data.tabs = data.tabs.map((t) =>
          t.sessionId === ev.sessionId ? { ...t, reloadNonce: (t.reloadNonce ?? 0) + 1 } : t,
        );
      },
      tabStyleApplied(_s, ev, next, data) {
        if (!ev.sessionId) return next.stay();
        upsertTab(data, ev.updated, ev.sessionId);
        data.tabs = data.tabs.map((t) =>
          t.sessionId === ev.sessionId ? { ...t, reloadNonce: (t.reloadNonce ?? 0) + 1 } : t,
        );
        data.activeSessionId = ev.sessionId;
        return next.viewingTab({ sessionId: ev.sessionId });
      },
      tabSaveRequested() {},
      'saveTab.ok'(_s, ev, data) {
        if (!ev.saved || !ev.sessionId) return;
        const dirty = { ...data.dirtyByTab };
        delete dirty[ev.sessionId];
        data.dirtyByTab = dirty;
      },
      'saveTab.fail'() {},
      tabTargetSwitchRequested() {},
      'switchTabTarget.ok'(_s, ev, data) {
        data.tabs = data.tabs.map((t) =>
          t.sessionId === ev.sessionId
            ? { ...t, ...ev.updated, sessionId: ev.sessionId, reloadNonce: (t.reloadNonce ?? 0) + 1 }
            : t,
        );
        data.drawerRefreshToken += 1;
      },
      'switchTabTarget.fail'() {},
      sessionMutated() {},
      'syncSessionMutation.ok'(_s, ev, data) {
        if (ev.updated) {
          data.tabs = data.tabs.map((t) =>
            t.sessionId === ev.sessionId
              ? {
                  ...t,
                  ...ev.updated,
                  sessionId: ev.sessionId,
                  reloadNonce: ev.bumpReload ? (t.reloadNonce ?? 0) + 1 : t.reloadNonce,
                }
              : t,
          );
        }
        if (ev.saved) {
          const dirty = { ...data.dirtyByTab };
          delete dirty[ev.sessionId];
          data.dirtyByTab = dirty;
        }
        data.drawerRefreshToken += 1;
      },
      'syncSessionMutation.fail'() {},
      'executeStudioCommand.ok'() {},
      'executeStudioCommand.fail'() {},
      'desktopMedia/tabReady'(_s, ev, next, data) {
        upsertTab(data, ev.updated, ev.sessionId);
        if (ev.setChatTab) {
          data.rightTabByTab = { ...data.rightTabByTab, [ev.sessionId]: 'chat' };
        }
        if (ev.bumpDrawer) {
          data.drawerRefreshToken += 1;
        }
        data.activeSessionId = ev.sessionId;
        return next.viewingTab({ sessionId: ev.sessionId });
      },
      'desktopMedia/tabBlankFallback'(_s, ev, next, data) {
        if (!ev.sessionId) return next.stay();
        const exists = data.tabs.some((t) => t.sessionId === ev.sessionId);
        if (exists) return next.stay();
        upsertTab(data, { ...ev.opened, isBlank: true }, ev.sessionId);
        data.activeSessionId = ev.sessionId;
        return next.viewingTab({ sessionId: ev.sessionId });
      },
      'desktopMedia/tabSynthesized'(_s, ev, data) {
        data.tabs = data.tabs.map((t) =>
          t.sessionId === ev.sessionId
            ? { ...t, isBlank: false, reloadNonce: (t.reloadNonce ?? 0) + 1 }
            : t,
        );
        data.drawerRefreshToken += 1;
      },
      'desktopMedia/drawerRefreshed'(_s, _ev, data) {
        data.drawerRefreshToken += 1;
      },
      'launchInitial.ok'(_s, ev, next, data) {
        if (ev.opened && ev.sessionId) {
          upsertTab(data, ev.opened, ev.sessionId);
          data.activeSessionId = ev.sessionId;
          return next.viewingTab({ sessionId: ev.sessionId });
        }
        return next.stay();
      },
      'openProject.ok'(_s, ev, next, data) {
        data.pendingOpen = null;
        if (ev.opened && ev.sessionId) {
          upsertTab(data, ev.opened, ev.sessionId);
          data.activeSessionId = ev.sessionId;
          return next.viewingTab({ sessionId: ev.sessionId });
        }
        return next.stay();
      },
      'openProject.fail'(_s, _ev, data) {
        data.pendingOpen = null;
      },
      projectOpenRequested(_s, ev, next, data) {
        const existing = data.tabs.find((t) => t.path === ev.path);
        if (existing) {
          data.pendingOpen = null;
          data.activeSessionId = existing.sessionId;
          return next.viewingTab({ sessionId: existing.sessionId });
        }
        data.pendingOpen = { kind: 'openPath', path: ev.path };
        return next.stay();
      },
      openFromDiskRequested(_s, _ev, data) {
        data.pendingOpen = { kind: 'openFromDisk' };
      },
      importDotworkRequested(_s, _ev, data) {
        data.pendingOpen = { kind: 'importDotwork' };
      },
      projectCreateRequested(_s, ev, data) {
        data.pendingOpen = { kind: 'create', title: ev.title, starter: ev.starter };
      },
      droppedDotworkReceived(_s, ev, data) {
        data.pendingOpen = { kind: 'fromDotworkFile', file: ev.file };
      },
      'nativeEvents.openFileReceived'(_s, ev, data) {
        data.pendingOpen = { kind: 'openPath', path: ev.path };
      },
      'nativeEvents.deepLinkReceived'(s, ev, next, data) {
        const parsed = parseDeepLink(ev.url);
        if (!parsed) {
          data.pendingOpen = null;
          return next.stay();
        }
        const activeSid = s.state === 'viewingTab' ? s.sessionId : null;
        const existing =
          data.tabs.find((t) => t.sessionId === parsed.sessionId) ??
          (parsed.sessionId === 'active' && activeSid
            ? data.tabs.find((t) => t.sessionId === activeSid)
            : undefined);
        if (existing) {
          data.pendingOpen = null;
          data.activeSessionId = existing.sessionId;
          return next.viewingTab({ sessionId: existing.sessionId });
        }
        data.pendingOpen = { kind: 'deepLink', rawUrl: ev.url };
        return next.stay();
      },
      'nativeEvents.nativeFilesDropped'(s, ev, next, data) {
        if (
          s.state === 'home' &&
          ev.paths.length === 1 &&
          isProjectFilePath(ev.paths[0] ?? '')
        ) {
          const targetPath = ev.paths[0]!;
          const existing = data.tabs.find((t) => t.path === targetPath);
          if (existing) {
            data.pendingOpen = null;
            data.activeSessionId = existing.sessionId;
            return next.viewingTab({ sessionId: existing.sessionId });
          }
          data.pendingOpen = { kind: 'openPath', path: targetPath };
          return next.stay();
        }
        data.pendingOpen = null;
        return next.stay();
      },
      tabCloseRequested() {},
      'closeTab.ok'(s, ev, next, data) {
        if (!ev.sessionId) {
          return s.state === 'viewingTab' && data.tabs.some((t) => t.sessionId === s.sessionId)
            ? next.viewingTab({ sessionId: s.sessionId })
            : next.home();
        }
        data.tabs = data.tabs.filter((t) => t.sessionId !== ev.sessionId);
        deleteSessionEntries(data, ev.sessionId);
        if (s.state === 'viewingTab' && s.sessionId !== ev.sessionId) {
          if (data.tabs.some((t) => t.sessionId === s.sessionId)) {
            return next.viewingTab({ sessionId: s.sessionId });
          }
        }
        const fallback = data.tabs[data.tabs.length - 1];
        if (fallback) {
          data.activeSessionId = fallback.sessionId;
          return next.viewingTab({ sessionId: fallback.sessionId });
        }
        data.activeSessionId = null;
        return next.home();
      },
      'closeTab.fail'() {},
      'runGalleryAction.ok'(s, ev, next, data) {
        if (ev.closedPaths.length > 0) {
          const closedSet = new Set(ev.closedPaths);
          const removed = data.tabs.filter((t) => closedSet.has(t.path));
          if (removed.length > 0) {
            data.tabs = data.tabs.filter((t) => !closedSet.has(t.path));
            for (const rem of removed) {
              deleteSessionEntries(data, rem.sessionId);
            }
          }
        }
        if (s.state === 'viewingTab' && data.tabs.some((t) => t.sessionId === s.sessionId)) {
          return next.viewingTab({ sessionId: s.sessionId });
        }
        const fallback = data.tabs[data.tabs.length - 1];
        if (fallback) {
          data.activeSessionId = fallback.sessionId;
          return next.viewingTab({ sessionId: fallback.sessionId });
        }
        data.activeSessionId = null;
        return next.home();
      },
      'nativeEvents.menuAction'(_s, ev, next, data) {
        if (ev.action === 'view.home') {
          data.pendingOpen = null;
          data.activeSessionId = null;
          return next.home();
        }
        if (ev.action === 'file.new') {
          data.pendingOpen = {
            kind: 'create',
            title: `Untitled ${data.tabs.length + 1}`,
            starter: 'blank',
          };
          return next.stay();
        }
        if (ev.action === 'file.open') {
          data.pendingOpen = { kind: 'openFromDisk' };
          return next.stay();
        }
        if (ev.action === 'file.import_dotwork') {
          data.pendingOpen = { kind: 'importDotwork' };
          return next.stay();
        }
        data.pendingOpen = null;
        return next.stay();
      },
    },

    home: {
      tabSelected(_s, ev, next, data) {
        const match = data.tabs.find((t) => t.sessionId === ev.tabId);
        if (!match) return next.stay();
        data.activeSessionId = match.sessionId;
        return next.viewingTab({ sessionId: match.sessionId });
      },
    },

    viewingTab: {
      tabSelected(_s, ev, next, data) {
        if (ev.tabId === 'home') {
          data.activeSessionId = null;
          return next.home();
        }
        const match = data.tabs.find((t) => t.sessionId === ev.tabId);
        if (!match) return next.stay();
        data.activeSessionId = match.sessionId;
        return next.viewingTab({ sessionId: match.sessionId });
      },
      'loadCustomPlugins.ok'(_s, ev, data) {
        if (!ev.sessionId) return;
        if (!data.tabs.some((t) => t.sessionId === ev.sessionId)) return;
        data.customPluginsBySession = {
          ...data.customPluginsBySession,
          [ev.sessionId]: ev.plugins,
        };
      },
      'loadCustomPlugins.fail'() {},
    },

    properties: {
      'viewingTab sessionId always exists in tabs and closed tabs leak no session maps'(
        _before,
        after,
        ev,
      ) {
        const tabState = after.tabs;
        if (
          tabState.state === 'viewingTab' &&
          !after.tabsData.tabs.some((t) => t.sessionId === tabState.sessionId)
        ) {
          return false;
        }
        if (ev.type === 'closeTab.ok' && ev.sessionId) {
          if (
            ev.sessionId in after.tabsData.dirtyByTab ||
            ev.sessionId in after.tabsData.rightTabByTab ||
            ev.sessionId in after.tabsData.customPluginsBySession
          ) {
            return false;
          }
        }
        return true;
      },
    },
  },

  deepLinkDispatch: {
    idle: {
      'nativeEvents.deepLinkReceived'(_s, ev, next) {
        const parsed = parseDeepLink(ev.url);
        if (!parsed || !parsed.hasTargetParams) return next.stay();
        return next.firing({ url: parsed.url, sessionId: parsed.sessionId });
      },
      'openProject.ok'(_s, ev, next) {
        if (ev.deepLinkUrl && ev.sessionId) {
          return next.scheduled({ url: ev.deepLinkUrl, sessionId: ev.sessionId });
        }
        return next.stay();
      },
      'launchInitial.ok'(_s, ev, next) {
        if (ev.deepLinkUrl && ev.deepLinkSessionId) {
          return next.scheduled({ url: ev.deepLinkUrl, sessionId: ev.deepLinkSessionId });
        }
        return next.stay();
      },
    },

    scheduled: {
      'nativeEvents.deepLinkReceived'(_s, ev, next) {
        const parsed = parseDeepLink(ev.url);
        if (!parsed || !parsed.hasTargetParams) return next.stay();
        return next.firing({ url: parsed.url, sessionId: parsed.sessionId });
      },
      'openProject.ok'(_s, ev, next) {
        if (ev.deepLinkUrl && ev.sessionId) {
          return next.scheduled({ url: ev.deepLinkUrl, sessionId: ev.sessionId });
        }
        return next.stay();
      },
    },
  },

  overlays: {
    root: {
      exportFormUpdated(_s, ev, data) {
        const cur = data.exportForm ?? DEFAULT_EXPORT_FORM;
        data.exportForm = { ...cur, ...ev.patch };
      },
      errorReported(_s, ev, data) {
        data.error = ev.text;
      },
      'desktopMedia/errorEmitted'(_s, ev, data) {
        data.error = ev.msg;
      },
      'desktopMedia/errorCleared'(_s, _ev, data) {
        data.error = null;
      },
      booted(_s, _ev, data) {
        data.error = null;
      },
      projectOpenRequested(_s, _ev, data) {
        data.error = null;
      },
      openFromDiskRequested(_s, _ev, data) {
        data.error = null;
      },
      importDotworkRequested(_s, _ev, data) {
        data.error = null;
      },
      projectCreateRequested(_s, _ev, data) {
        data.error = null;
      },
      droppedDotworkReceived(_s, _ev, data) {
        data.error = null;
      },
      tabTargetSwitchRequested(_s, _ev, data) {
        data.error = null;
      },
      exportRunRequested(_s, _ev, next, data) {
        data.error = null;
        return next.stay();
      },
      emptyArchiveRequested(_s, _ev, data) {
        data.error = null;
      },
      'loadGallery.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'openProject.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'launchInitial.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'saveTab.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'switchTabTarget.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'syncSessionMutation.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'runGalleryAction.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'startExport.ok'(_s, ev, next) {
        return ev.started ? next.none() : next.stay();
      },
      'startExport.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      'saveDotworkBundle.fail'(_s, ev, data) {
        data.error = ev.msg;
      },
      tabStyleApplied(s, _ev, next) {
        return s.state === 'drawer' ? next.none() : next.stay();
      },
      'closeTab.ok'(s, _ev, next) {
        return s.state === 'drawer' || s.state === 'exportPopover' ? next.none() : next.stay();
      },
      tabSelected(s, ev, next) {
        if (ev.tabId === 'home' && (s.state === 'drawer' || s.state === 'exportPopover')) {
          return next.none();
        }
        return next.stay();
      },
      'nativeEvents.menuAction'(s, ev, next) {
        if (ev.action === 'file.export') {
          return s.state === 'exportPopover' ? next.none() : next.exportPopover();
        }
        if (ev.action === 'view.home') {
          return next.none();
        }
        return next.stay();
      },
    },

    none: {
      projectDrawerToggled(_s, ev, next) {
        return ev.open === false ? next.stay() : next.drawer();
      },
      exportPopoverToggled(_s, ev, next) {
        return ev.open === false ? next.stay() : next.exportPopover();
      },
    },

    drawer: {
      projectDrawerToggled(_s, ev, next) {
        return ev.open === true ? next.stay() : next.none();
      },
      exportPopoverToggled(_s, ev, next) {
        return ev.open === false ? next.stay() : next.exportPopover();
      },
    },

    exportPopover: {
      projectDrawerToggled(_s, ev, next) {
        return ev.open === false ? next.stay() : next.drawer();
      },
      exportPopoverToggled(_s, ev, next) {
        return ev.open === true ? next.stay() : next.none();
      },
    },

    contextMenu: {
      projectDrawerToggled(_s, ev, next) {
        return ev.open === false ? next.stay() : next.drawer();
      },
      exportPopoverToggled(_s, ev, next) {
        return ev.open === false ? next.stay() : next.exportPopover();
      },
    },

    properties: {
      'contextMenuClosed always returns contextMenu to none and archive actions close contextMenu'(
        before,
        after,
        ev,
      ) {
        if (before.overlays.state === 'contextMenu') {
          if (
            ev.type === 'contextMenuClosed' ||
            ev.type === 'archiveProjectRequested' ||
            ev.type === 'restoreProjectRequested' ||
            ev.type === 'deleteProjectPermanentRequested' ||
            ev.type === 'emptyArchiveRequested'
          ) {
            return after.overlays.state === 'none';
          }
        }
        return true;
      },
    },
  },

  notice: {
    idle: {
      'desktopMedia/noticeEmitted'(_s, ev, next) {
        return next.showing({ text: ev.notice });
      },
      'saveTab.ok'(_s, ev, next) {
        return ev.saved && ev.filename ? next.showing({ text: `Saved ${ev.filename}` }) : next.stay();
      },
      'openProject.ok'(_s, ev, next) {
        return ev.notice ? next.showing({ text: ev.notice }) : next.stay();
      },
      'runGalleryAction.ok'(_s, ev, next) {
        return ev.notice ? next.showing({ text: ev.notice }) : next.stay();
      },
      'saveDotworkBundle.ok'(_s, ev, next) {
        return ev.notice ? next.showing({ text: ev.notice }) : next.stay();
      },
      'desktopMedia/tabSynthesized'(_s, ev, next) {
        return next.showing({ text: ev.notice });
      },
    },

    showing: {
      'desktopMedia/noticeEmitted'(_s, ev, next) {
        return next.showing({ text: ev.notice });
      },
      'saveTab.ok'(_s, ev, next) {
        return ev.saved && ev.filename ? next.showing({ text: `Saved ${ev.filename}` }) : next.stay();
      },
      'openProject.ok'(_s, ev, next) {
        return ev.notice ? next.showing({ text: ev.notice }) : next.stay();
      },
      'runGalleryAction.ok'(_s, ev, next) {
        return ev.notice ? next.showing({ text: ev.notice }) : next.stay();
      },
      'saveDotworkBundle.ok'(_s, ev, next) {
        return ev.notice ? next.showing({ text: ev.notice }) : next.stay();
      },
      'desktopMedia/tabSynthesized'(_s, ev, next) {
        return next.showing({ text: ev.notice });
      },
    },
  },

  exportJob: {
    idle: {
      exportProgressReported(_s, ev, next) {
        const job = mergeExportProgress(null, null, ev.exportId, ev.phase, ev.progress);
        return ev.phase === 'done' || ev.phase === 'error'
          ? next.finished({ exportId: ev.exportId, job })
          : next.running({ exportId: ev.exportId, job });
      },
      'startExport.ok'(_s, ev, next) {
        if (!ev.started || !ev.exportId || !ev.progress) return next.stay();
        return next.running({ exportId: ev.exportId, job: ev.progress });
      },
    },

    running: {
      exportProgressReported(s, ev, next) {
        const job = mergeExportProgress(s.exportId, s.job, ev.exportId, ev.phase, ev.progress);
        return ev.phase === 'done' || ev.phase === 'error'
          ? next.finished({ exportId: ev.exportId, job })
          : next.running({ exportId: ev.exportId, job });
      },
      'startExport.ok'(_s, ev, next) {
        if (!ev.started || !ev.exportId || !ev.progress) return next.stay();
        return next.running({ exportId: ev.exportId, job: ev.progress });
      },
    },

    finished: {
      exportProgressReported(s, ev, next) {
        const job = mergeExportProgress(s.exportId, s.job, ev.exportId, ev.phase, ev.progress);
        return ev.phase === 'done' || ev.phase === 'error'
          ? next.finished({ exportId: ev.exportId, job })
          : next.running({ exportId: ev.exportId, job });
      },
      'startExport.ok'(_s, ev, next) {
        if (!ev.started || !ev.exportId || !ev.progress) return next.stay();
        return next.running({ exportId: ev.exportId, job: ev.progress });
      },
    },

    properties: {
      'exportJobDismissed always returns exportJob to idle'(_before, after, ev) {
        if (ev.type === 'exportJobDismissed') {
          return after.exportJob.state === 'idle';
        }
        return true;
      },
    },
  },

  views: {
    nativeEventKeys(state): readonly string[] {
      return state.state === 'active' ? ['native'] : [];
    },

    state(reads): DesktopState {
      const media = reads['desktopMedia/ui'];
      return {
        info: reads.gallery.data.info,
        projects: reads.gallery.data.projects,
        tabs: reads.tabs.data.tabs,
        activeTabId: reads.tabs.state.state === 'viewingTab' ? reads.tabs.state.sessionId : 'home',
        navFilter: reads.gallery.data.navFilter,
        search: reads.gallery.data.search,
        contextMenu:
          reads.overlays.state.state === 'contextMenu' ? reads.overlays.state.menu : null,
        dirtyByTab: reads.tabs.data.dirtyByTab,
        rightTabByTab: reads.tabs.data.rightTabByTab,
        customPluginsBySession: reads.tabs.data.customPluginsBySession,
        exportOpen: reads.overlays.state.state === 'exportPopover',
        exportForm: reads.overlays.data.exportForm ?? DEFAULT_EXPORT_FORM,
        exportJob:
          reads.exportJob.state.state === 'idle' ? null : reads.exportJob.state.job,
        projectDrawerOpen: reads.overlays.state.state === 'drawer',
        drawerRefreshToken: reads.tabs.data.drawerRefreshToken,
        ingestingMedia: media.ingestingLabel ? { label: media.ingestingLabel } : null,
        pendingMedia: media.pendingMedia,
        synthesisProgress: media.synthesisProgress,
        mediaBusy: media.mediaBusy,
        pendingDropAction: media.pendingDropAction,
        pipelineRun: media.pipelineRun,
        draggingOverGallery: reads.gallery.data.draggingOverGallery,
        draggingOverBlank: reads.gallery.data.draggingOverBlank,
        notice: reads.notice.state.state === 'showing' ? reads.notice.state.text : null,
        error: reads.overlays.data.error,
      };
    },

    activeTab(state, data): OpenedTab | null {
      if (state.state !== 'viewingTab') return null;
      return data.tabs.find((t) => t.sessionId === state.sessionId) ?? null;
    },

    exportRunning(state): boolean {
      return state.state === 'running';
    },
  },
});
