import { defineDesktopPure } from './desktop.gen.ts';
import type { DesktopState, ExportFormState, OpenedTab, RenderEnginePlugin } from './types.gen.ts';

const DEFAULT_EXPORT_FORM: ExportFormState = Object.freeze({
  format: 'portable-html',
  duration: 3,
  fps: 24,
  loopEnabled: true,
  loopKind: 'crossfade',
  includeControls: true,
  glyphThreshold: 0.45,
});

function upsertTab(tabs: readonly OpenedTab[], opened: OpenedTab): OpenedTab[] {
  const idx = tabs.findIndex((t) => t.sessionId === opened.sessionId || t.path === opened.path);
  if (idx >= 0) {
    const existing = tabs[idx]!;
    const next = tabs.slice();
    next[idx] = {
      ...existing,
      ...opened,
      isBlank: opened.isBlank ?? false,
      reloadNonce: opened.reloadNonce ?? (existing.reloadNonce ?? 0) + 1,
    };
    return next;
  }
  return [...tabs, opened];
}

export const desktopPure = defineDesktopPure({
  tabs: {
    ready: {
      tabSelected(_st, ev, data) {
        if (ev.tabId === 'home' || data.tabs.some((t) => t.sessionId === ev.tabId)) {
          data.activeTabId = ev.tabId;
        }
      },
      tabDirtyMarked(_st, ev, data) {
        data.dirtyByTab = { ...data.dirtyByTab, [ev.sessionId]: true };
      },
      tabRightTabChanged(_st, ev, data) {
        data.rightTabByTab = { ...data.rightTabByTab, [ev.sessionId]: ev.tab };
      },
      tabStyleApplied(_st, ev, data) {
        const updated = ev.updated;
        data.rightTabByTab = { ...data.rightTabByTab, [updated.sessionId]: 'chat' };
        const idx = data.tabs.findIndex((t) => t.sessionId === updated.sessionId);
        if (idx >= 0) {
          const existing = data.tabs[idx]!;
          const next = data.tabs.slice();
          next[idx] = {
            ...updated,
            isBlank: false,
            reloadNonce: (existing.reloadNonce ?? 0) + 1,
          };
          data.tabs = next;
        }
      },
      tabReloadRequested(_st, ev, data) {
        const idx = data.tabs.findIndex((t) => t.sessionId === ev.sessionId);
        if (idx >= 0) {
          const target = data.tabs[idx]!;
          const next = data.tabs.slice();
          next[idx] = { ...target, reloadNonce: (target.reloadNonce ?? 0) + 1 };
          data.tabs = next;
        }
      },
      tabOpened(_st, ev, data) {
        data.tabs = upsertTab(data.tabs, ev.tab);
        data.activeTabId = ev.tab.sessionId;
      },
      tabUpdated(_st, ev, data) {
        const idx = data.tabs.findIndex((t) => t.sessionId === ev.sessionId);
        if (idx >= 0) {
          const target = data.tabs[idx]!;
          const next = data.tabs.slice();
          next[idx] = {
            ...target,
            ...ev.patch,
            reloadNonce: ev.bumpReload ? (target.reloadNonce ?? 0) + 1 : target.reloadNonce,
          };
          data.tabs = next;
        }
      },
      tabClosed(_st, ev, data) {
        data.tabs = data.tabs.filter((t) => t.sessionId !== ev.sessionId);
        const nextDirty = { ...data.dirtyByTab };
        delete nextDirty[ev.sessionId];
        data.dirtyByTab = nextDirty;
        if (data.activeTabId === ev.sessionId) {
          data.activeTabId =
            data.tabs.length > 0 ? data.tabs[data.tabs.length - 1]!.sessionId : 'home';
        }
      },
      tabSaved(_st, ev, data) {
        data.dirtyByTab = { ...data.dirtyByTab, [ev.sessionId]: false };
      },
      customPluginsLoaded(_st, ev, data) {
        data.customPluginsBySession = {
          ...data.customPluginsBySession,
          [ev.sessionId]: ev.plugins,
        };
      },
      command() {},
      'hostBridge.fact'() {},
    },
    properties: {
      'activeTabId is home or an open tab sessionId'(_before, after) {
        const { activeTabId, tabs } = after.tabsData;
        return activeTabId === 'home' || tabs.some((t) => t.sessionId === activeTabId);
      },
    },
  },

  gallery: {
    ready: {
      navFilterSelected(_st, ev, data) {
        data.navFilter = ev.filter;
      },
      searchChanged(_st, ev, data) {
        data.search = ev.query;
      },
      dragStateChanged(_st, ev, data) {
        if (ev.target === 'gallery') data.draggingOverGallery = ev.dragging;
        else data.draggingOverBlank = ev.dragging;
      },
      galleryLoaded(_st, ev, data) {
        data.info = ev.info;
        data.projects = ev.projects;
      },
    },
  },

  overlays: {
    ready: {
      contextMenuOpened(_st, ev, data) {
        data.contextMenu = ev.menu;
      },
      contextMenuClosed(_st, _ev, data) {
        data.contextMenu = null;
      },
      projectDrawerToggled(_st, ev, data) {
        const next = ev.open !== null ? ev.open : !data.projectDrawerOpen;
        data.projectDrawerOpen = next;
        if (next) data.exportOpen = false;
      },
      exportPopoverToggled(_st, ev, data) {
        const next = ev.open !== null ? ev.open : !data.exportOpen;
        data.exportOpen = next;
        if (next) data.projectDrawerOpen = false;
      },
      exportFormUpdated(_st, ev, data) {
        data.exportForm = { ...(data.exportForm ?? DEFAULT_EXPORT_FORM), ...ev.patch };
      },
      dropActionDismissed(_st, _ev, data) {
        data.pendingDropAction = null;
      },
      tabStyleApplied(_st, _ev, data) {
        data.drawerRefreshToken += 1;
      },
      errorReported(_st, ev, data) {
        data.error = ev.text;
      },
      archiveContextCleared(_st, _ev, data) {
        data.contextMenu = null;
        data.error = null;
      },
      drawerRefreshed(_st, _ev, data) {
        data.drawerRefreshToken += 1;
      },
      ingestingChanged(_st, ev, data) {
        data.ingestingMedia = ev.ingesting;
      },
      pendingMediaChanged(_st, ev, data) {
        data.pendingMedia = ev.pending;
      },
      synthesisProgressChanged(_st, ev, data) {
        data.synthesisProgress = ev.progress;
      },
      mediaBusyChanged(_st, ev, data) {
        data.mediaBusy = ev.busy;
      },
      pendingDropActionChanged(_st, ev, data) {
        data.pendingDropAction = ev.pending;
      },
      pipelineRunChanged(_st, ev, data) {
        data.pipelineRun = ev.run;
      },
      errorCleared(_st, _ev, data) {
        data.error = null;
      },
      'runCommand.ok'() {},
      'runCommand.fail'(_st, ev, data) {
        data.error = ev.msg;
      },
    },
    properties: {
      'projectDrawerOpen and exportOpen are never both true'(_before, after) {
        return !(after.overlaysData.projectDrawerOpen && after.overlaysData.exportOpen);
      },
    },
  },

  notice: {
    idle: {
      noticeReported(_st, ev, next) {
        return next.showing({ text: ev.text });
      },
    },
    showing: {
      'after:2800ms'(_st, _ev, next) {
        return next.idle();
      },
      noticeReported(_st, ev, next) {
        return next.showing({ text: ev.text });
      },
      noticeCleared(st, ev, next) {
        return st.text === ev.text ? next.idle() : next.stay();
      },
    },
  },

  exportJob: {
    idle: {
      exportProgressReported(_st, ev, next, data) {
        const prev = data.job;
        data.job = {
          ...ev.progress,
          filename: ev.progress.filename ?? prev?.filename ?? null,
          path: ev.progress.path ?? prev?.path ?? null,
        };
        return ev.progress.phase === 'done' || ev.progress.phase === 'error'
          ? next.finished()
          : next.running();
      },
    },
    running: {
      exportProgressReported(_st, ev, next, data) {
        const prev = data.job;
        data.job = {
          ...ev.progress,
          filename: ev.progress.filename ?? prev?.filename ?? null,
          path: ev.progress.path ?? prev?.path ?? null,
        };
        return ev.progress.phase === 'done' || ev.progress.phase === 'error'
          ? next.finished()
          : next.running();
      },
      exportJobDismissed(_st, _ev, next, data) {
        data.job = null;
        return next.idle();
      },
      exportJobExpired(_st, ev, next, data) {
        if (data.job?.exportId === ev.exportId) {
          data.job = null;
          return next.idle();
        }
        return next.stay();
      },
    },
    finished: {
      'after:7s'(_st, _ev, next, data) {
        data.job = null;
        return next.idle();
      },
      exportProgressReported(_st, ev, next, data) {
        const prev = data.job;
        data.job = {
          ...ev.progress,
          filename: ev.progress.filename ?? prev?.filename ?? null,
          path: ev.progress.path ?? prev?.path ?? null,
        };
        return ev.progress.phase === 'done' || ev.progress.phase === 'error'
          ? next.finished()
          : next.running();
      },
      exportJobDismissed(_st, _ev, next, data) {
        data.job = null;
        return next.idle();
      },
      exportJobExpired(_st, ev, next, data) {
        if (data.job?.exportId === ev.exportId) {
          data.job = null;
          return next.idle();
        }
        return next.stay();
      },
    },
  },

  views: {
    state(reads): DesktopState {
      const t = reads.tabs.data;
      const g = reads.gallery.data;
      const o = reads.overlays.data;
      const n = reads.notice.state;
      const e = reads.exportJob;
      const customPluginsBySession: Record<string, RenderEnginePlugin[]> = {};
      for (const [k, v] of Object.entries(t.customPluginsBySession)) {
        customPluginsBySession[k] = v.slice();
      }
      return {
        info: g.info,
        projects: g.projects.slice(),
        tabs: t.tabs.slice(),
        activeTabId: t.activeTabId,
        navFilter: g.navFilter,
        search: g.search,
        contextMenu: o.contextMenu,
        dirtyByTab: { ...t.dirtyByTab },
        rightTabByTab: { ...t.rightTabByTab },
        customPluginsBySession,
        exportOpen: o.exportOpen,
        exportForm: o.exportForm ?? DEFAULT_EXPORT_FORM,
        exportJob: e.state.state === 'idle' ? null : e.data.job,
        projectDrawerOpen: o.projectDrawerOpen,
        drawerRefreshToken: o.drawerRefreshToken,
        ingestingMedia: o.ingestingMedia,
        pendingMedia: o.pendingMedia,
        synthesisProgress: o.synthesisProgress,
        mediaBusy: o.mediaBusy,
        pendingDropAction: o.pendingDropAction,
        pipelineRun: o.pipelineRun,
        draggingOverGallery: g.draggingOverGallery,
        draggingOverBlank: g.draggingOverBlank,
        notice: n.state === 'showing' ? n.text : null,
        error: o.error,
      };
    },
    activeTab(_st, data) {
      return data.tabs.find((t) => t.sessionId === data.activeTabId) ?? null;
    },
    exportRunning(st, data) {
      return (
        st.state === 'running' &&
        Boolean(data.job && data.job.phase !== 'done' && data.job.phase !== 'error')
      );
    },
  },
});
