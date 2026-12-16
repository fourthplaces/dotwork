import {
  defineStudioShellPure,
  type StudioShellModalsData,
  type StudioShellPersistenceData,
  type StudioShellShellData,
  type StudioShellSnapshot,
} from './studioShell.gen.ts';
import type {
  DesignPopoverId,
  ProjectSummary,
  SourceItem,
  WorkspaceAiStandardsConfig,
} from './types.gen.ts';

export interface WorkspaceKernel {
  readonly formatStandardsToml: (cfg: WorkspaceAiStandardsConfig) => string;
  readonly minSidebarWidth: number;
  readonly maxSidebarWidth: number;
  readonly defaultAiStandards: WorkspaceAiStandardsConfig;
}

function mergeUniqueProjects(
  base: ReadonlyArray<ProjectSummary>,
  customProjects: ReadonlyArray<ProjectSummary>,
): ReadonlyArray<ProjectSummary> {
  if (customProjects.length === 0) return base;
  let merged: ProjectSummary[] | null = null;
  for (const cp of customProjects) {
    const target = merged ?? base;
    if (!target.some((p) => p.id === cp.id)) {
      if (!merged) merged = [...base];
      merged.unshift(cp);
    }
  }
  return merged ?? base;
}

function upsertSourceItem(items: ReadonlyArray<SourceItem>, source: SourceItem): SourceItem[] {
  const idx = items.findIndex((s) => s.id === source.id);
  if (idx >= 0) {
    const next = [...items];
    next[idx] = source;
    return next;
  }
  return [source, ...items];
}

function removePending(
  pending: Record<string, { readonly what: string; readonly label: string | null }>,
  callId: string,
): Record<string, { readonly what: string; readonly label: string | null }> {
  if (!(callId in pending)) return pending;
  const next = { ...pending };
  delete next[callId];
  return next;
}

function anyModalOpen(m: StudioShellModalsData): boolean {
  return m.doodle || m.newProject || m.quickFind || m.shortcuts;
}

function clearAllModals(m: StudioShellModalsData) {
  m.doodle = false;
  m.newProject = false;
  m.quickFind = false;
  m.quickFindInitialQuery = '';
  m.shortcuts = false;
}

function applyPanelResize(
  data: StudioShellShellData,
  side: 'left' | 'right',
  width: number,
  kernels: { readonly workspaceKernel: WorkspaceKernel },
) {
  if (!Number.isFinite(width)) return;
  const minW = kernels.workspaceKernel.minSidebarWidth;
  const maxW = kernels.workspaceKernel.maxSidebarWidth;
  const otherWidth =
    side === 'left'
      ? data.rightPanelOpen
        ? data.rightPanelWidth
        : 0
      : data.leftPanelOpen
        ? data.leftPanelWidth
        : 0;
  const viewportCap = Math.max(minW, data.viewportWidth - otherWidth - 260);
  const clampedMax = Math.min(maxW, viewportCap);
  const nextWidth = Math.round(Math.max(minW, Math.min(clampedMax, width)));
  if (side === 'left') {
    data.leftPanelWidth = nextWidth;
  } else {
    data.rightPanelWidth = nextWidth;
  }
}

function applyCanvasResize(data: StudioShellShellData, nextWidth: number) {
  const prevWidth = data.viewportWidth;
  data.viewportWidth = nextWidth;
  if (prevWidth >= 560 && nextWidth < 560) {
    data.leftPanelOpen = false;
    data.rightPanelOpen = false;
  } else if (prevWidth >= 900 && nextWidth < 900) {
    data.leftPanelOpen = false;
    data.rightPanelOpen = true;
  }
}

function applyPanelToggle(data: StudioShellShellData, side: 'left' | 'right') {
  const narrow = data.viewportWidth < 900;
  if (side === 'left') {
    data.leftPanelOpen = !data.leftPanelOpen;
    if (narrow && data.leftPanelOpen) data.rightPanelOpen = false;
  } else {
    data.rightPanelOpen = !data.rightPanelOpen;
    if (!data.rightPanelOpen) data.designPopover = null;
    if (narrow && data.rightPanelOpen) data.leftPanelOpen = false;
  }
}

function applyPanelsAllToggle(data: StudioShellShellData) {
  if (data.leftPanelOpen || data.rightPanelOpen) {
    data.leftPanelOpen = false;
    data.rightPanelOpen = false;
    data.designPopover = null;
  } else {
    const narrow = data.viewportWidth < 900;
    data.leftPanelOpen = !narrow;
    data.rightPanelOpen = true;
  }
}

function applyDesignPopoverToggle(data: StudioShellShellData, popover: DesignPopoverId | null) {
  if (popover === null) {
    data.designPopover = null;
  } else {
    data.designPopover = data.designPopover === popover ? null : popover;
    data.rightPanelTab = 'design';
    data.rightPanelOpen = true;
  }
}

function applyNewProject(
  data: StudioShellShellData,
  ev: { readonly id: string; readonly title: string; readonly imageDataUrl: string | null; readonly now: string },
) {
  const id = `custom-${ev.id}`;
  const project: ProjectSummary = {
    id,
    title: ev.title.trim() || 'Untitled Study',
    collectionTitle: 'Custom Study',
    bookId: null,
    sceneIndex: 0,
    defaultLook: 'brushed',
    isDrawingsOnly: !ev.imageDataUrl,
    isCustom: true,
    pipeline: {
      sketch: ev.imageDataUrl || null,
      illustration: ev.imageDataUrl || null,
      canvas: false,
    },
  };
  data.projects = [project, ...data.projects];
  data.openProjectId = id;
  data.designPopover = null;
  data.now = ev.now;
}

function applyCommonShellHandlers(isHome: boolean) {
  return {
    thumbnailReady(
      _st: unknown,
      ev: { readonly projectId: string; readonly url: string },
      data: StudioShellShellData,
    ) {
      data.thumbnails = { ...data.thumbnails, [ev.projectId]: ev.url };
    },
    doodleSaved(_st: unknown, ev: { readonly callId: string }, data: StudioShellShellData) {
      data.rightPanelOpen = true;
      data.rightPanelTab = 'chat';
      data.designPopover = null;
      if (data.viewportWidth < 900) data.leftPanelOpen = false;
      data.pending = {
        ...data.pending,
        [ev.callId]: { what: 'ui/doodleSaved', label: null },
      };
      data.notice = null;
    },
    focusDirectPromptRequested(_st: unknown, _ev: unknown, data: StudioShellShellData) {
      data.directPromptFocusNonce += 1;
    },
    appearanceHydrated(
      _st: unknown,
      ev: { readonly theme: 'dark' | 'light' | 'atelier'; readonly density: 'default' | 'compact' },
      data: StudioShellShellData,
    ) {
      data.studioTheme = ev.theme;
      data.studioDensity = ev.density;
    },
    themeSelected(
      _st: unknown,
      ev: { readonly theme: 'dark' | 'light' | 'atelier' },
      data: StudioShellShellData,
    ) {
      data.studioTheme = ev.theme;
    },
    densitySelected(
      _st: unknown,
      ev: { readonly density: 'default' | 'compact' },
      data: StudioShellShellData,
    ) {
      data.studioDensity = ev.density;
    },
    docVariantsUpdated(
      _st: unknown,
      ev: { readonly variants: ReadonlyArray<string> },
      data: StudioShellShellData,
    ) {
      data.docVariants = [...ev.variants];
    },
    previewViewportChanged(
      _st: unknown,
      ev: { readonly viewport: 'fill' | '16:9' | 'desktop' | 'mobile' },
      data: StudioShellShellData,
    ) {
      data.previewViewport = ev.viewport;
    },
    rightTabSelected(
      _st: unknown,
      ev: { readonly tab: 'design' | 'properties' | 'chat' },
      data: StudioShellShellData,
    ) {
      data.rightPanelTab = ev.tab;
      data.rightPanelOpen = true;
      if (ev.tab !== 'design' || isHome) data.designPopover = null;
    },
    designPopoverToggled(
      _st: unknown,
      ev: { readonly popover: DesignPopoverId | null },
      data: StudioShellShellData,
    ) {
      if (isHome) {
        data.designPopover = null;
        return;
      }
      applyDesignPopoverToggle(data, ev.popover);
    },
    designPopoverClosed(_st: unknown, _ev: unknown, data: StudioShellShellData) {
      data.designPopover = null;
    },
    panelToggled(
      _st: unknown,
      ev: { readonly side: 'left' | 'right' },
      data: StudioShellShellData,
    ) {
      applyPanelToggle(data, ev.side);
    },
    panelResized(
      _st: unknown,
      ev: { readonly side: 'left' | 'right'; readonly width: number },
      data: StudioShellShellData,
      kernels: { readonly workspaceKernel: WorkspaceKernel },
    ) {
      applyPanelResize(data, ev.side, ev.width, kernels);
    },
    panelsAllToggled(_st: unknown, _ev: unknown, data: StudioShellShellData) {
      applyPanelsAllToggle(data);
    },
    canvasResized(_st: unknown, ev: { readonly width: number }, data: StudioShellShellData) {
      applyCanvasResize(data, ev.width);
    },
    sourceSaved(
      _st: unknown,
      ev: { readonly source: SourceItem; readonly callId: string | null },
      data: StudioShellShellData,
    ) {
      if (ev.callId) {
        data.pending = removePending(data.pending, ev.callId);
      }
    },
    pendingStarted(
      _st: unknown,
      ev: { readonly callId: string; readonly what: string },
      data: StudioShellShellData,
    ) {
      data.pending = {
        ...data.pending,
        [ev.callId]: { what: ev.what, label: null },
      };
      data.notice = null;
    },
    pendingCleared(_st: unknown, ev: { readonly callId: string }, data: StudioShellShellData) {
      data.pending = removePending(data.pending, ev.callId);
    },
    pendingFailed(
      _st: unknown,
      ev: { readonly callId: string; readonly said: string },
      data: StudioShellShellData,
    ) {
      data.pending = removePending(data.pending, ev.callId);
      data.notice = { kind: 'error', text: ev.said };
    },
    noticeShown(
      _st: unknown,
      ev: { readonly kind: 'info' | 'error'; readonly text: string },
      data: StudioShellShellData,
    ) {
      data.notice = { kind: ev.kind, text: ev.text };
    },
    noticeCleared(_st: unknown, _ev: unknown, data: StudioShellShellData) {
      data.notice = null;
    },
  };
}

function applyPersistenceSourcesHandlers() {
  return {
    sourcesLoaded(
      _st: unknown,
      ev: { readonly items: ReadonlyArray<SourceItem> },
      data: StudioShellPersistenceData,
    ) {
      data.sourceItems = [...ev.items];
    },
    sourceSaved(
      _st: unknown,
      ev: { readonly source: SourceItem; readonly callId: string | null },
      data: StudioShellPersistenceData,
    ) {
      data.sourceItems = upsertSourceItem(data.sourceItems, ev.source);
    },
    'saveDoodle.ok'(
      _st: unknown,
      ev: { readonly callId: string; readonly source: SourceItem },
      data: StudioShellPersistenceData,
    ) {
      data.sourceItems = upsertSourceItem(data.sourceItems, ev.source);
    },
  };
}

export const studioShellPure = defineStudioShellPure<{
  readonly workspaceKernel: WorkspaceKernel;
}>({
  shell: {
    root: {
      'appearanceSync.hydrated'(_st, ev, data) {
        data.studioTheme = ev.theme;
        data.studioDensity = ev.density;
      },
      'copyText.ok'() {},
      'copyText.fail'() {},
      'persistNotes.ok'(_st, ev, data) {
        data.pending = removePending(data.pending, ev.callId);
      },
      'persistNotes.fail'(_st, ev, data) {
        data.pending = removePending(data.pending, ev.callId);
        data.notice = { kind: 'error', text: ev.said };
      },
      'saveDoodle.ok'(_st, ev, data) {
        data.pending = removePending(data.pending, ev.callId);
      },
      'saveDoodle.fail'(_st, ev, data) {
        data.pending = removePending(data.pending, ev.callId);
        data.notice = { kind: 'error', text: ev.said };
      },
      'saveEscalation.ok'(_st, ev, data) {
        data.pending = removePending(data.pending, ev.callId);
      },
      'saveEscalation.fail'(_st, ev, data) {
        data.pending = removePending(data.pending, ev.callId);
        data.notice = { kind: 'error', text: ev.said };
      },
    },
    home: {
      layoutSeeded(_st, ev, next, data) {
        data.projects = [...ev.projects];
        data.leftPanelOpen = ev.leftPanelOpen;
        data.rightPanelOpen = ev.rightPanelOpen;
        data.designPopover = null;
        if (ev.openProjectId) {
          data.openProjectId = ev.openProjectId;
          return next.workspace();
        }
        data.openProjectId = null;
        return next.stay();
      },
      appOpened(_st, ev, next, data) {
        data.now = ev.now;
        data.projects = [...ev.projects];
        data.designPopover = null;
        const openProj = ev.projectId
          ? ev.projects.find((p) => p.id === ev.projectId) ?? null
          : null;
        if (openProj) {
          data.openProjectId = openProj.id;
          if (openProj.engine === 'render-module') data.rightPanelTab = 'design';
          return next.workspace();
        }
        if (ev.projectId && ev.projects.length === 0) {
          data.openProjectId = ev.projectId;
          return next.workspace();
        }
        data.openProjectId = null;
        return next.stay();
      },
      projectOpened(_st, ev, next, data) {
        const openProj =
          data.projects.length > 0 ? data.projects.find((p) => p.id === ev.projectId) ?? null : null;
        if (data.projects.length > 0 && !openProj) {
          return next.stay();
        }
        data.openProjectId = ev.projectId;
        data.designPopover = null;
        data.notice = null;
        data.now = ev.now;
        if (openProj?.engine === 'render-module') data.rightPanelTab = 'design';
        return next.workspace();
      },
      newProjectSubmitted(_st, ev, next, data) {
        applyNewProject(data, ev);
        return next.workspace();
      },
      storeHydrated(_st, ev, next, data) {
        data.projects = mergeUniqueProjects(data.projects, ev.customProjects);
        return next.stay();
      },
      ...applyCommonShellHandlers(true),
    },
    workspace: {
      layoutSeeded(_st, ev, next, data) {
        data.projects = [...ev.projects];
        data.leftPanelOpen = ev.leftPanelOpen;
        data.rightPanelOpen = ev.rightPanelOpen;
        data.designPopover = null;
        if (ev.openProjectId) {
          data.openProjectId = ev.openProjectId;
          return next.workspace();
        }
        data.openProjectId = null;
        return next.home();
      },
      appOpened(_st, ev, next, data) {
        data.now = ev.now;
        data.projects = [...ev.projects];
        data.designPopover = null;
        const openProj = ev.projectId
          ? ev.projects.find((p) => p.id === ev.projectId) ?? null
          : null;
        if (openProj) {
          data.openProjectId = openProj.id;
          if (openProj.engine === 'render-module') data.rightPanelTab = 'design';
          return next.workspace();
        }
        if (ev.projectId && ev.projects.length === 0) {
          data.openProjectId = ev.projectId;
          return next.workspace();
        }
        data.openProjectId = null;
        return next.home();
      },
      projectOpened(_st, ev, next, data) {
        const openProj =
          data.projects.length > 0 ? data.projects.find((p) => p.id === ev.projectId) ?? null : null;
        if (data.projects.length > 0 && !openProj) {
          return next.stay();
        }
        data.openProjectId = ev.projectId;
        data.designPopover = null;
        data.notice = null;
        data.now = ev.now;
        if (openProj?.engine === 'render-module') data.rightPanelTab = 'design';
        return next.stay();
      },
      homePressed(_st, ev, next, data) {
        data.designPopover = null;
        data.now = ev.now;
        return next.home();
      },
      newProjectSubmitted(_st, ev, next, data) {
        applyNewProject(data, ev);
        return next.stay();
      },
      storeHydrated(_st, ev, next, data) {
        data.projects = mergeUniqueProjects(data.projects, ev.customProjects);
        if (data.openProjectId && !data.projects.some((p) => p.id === data.openProjectId)) {
          data.openProjectId = null;
          data.designPopover = null;
          return next.home();
        }
        return next.workspace();
      },
      ...applyCommonShellHandlers(false),
    },
    properties: {
      'home screen always clears designPopover'(_before, after: StudioShellSnapshot) {
        if (after.shell.state !== 'home') return true;
        return after.shellData.designPopover === null;
      },
    },
  },
  preview: {
    editing: {
      previewToggled(_st, ev, next) {
        if (ev.active === false) return next.stay();
        return next.previewing();
      },
    },
    previewing: {
      previewToggled(_st, ev, next) {
        if (ev.active === true) return next.stay();
        return next.editing();
      },
      previewExited(_st, _ev, next) {
        return next.editing();
      },
      homePressed(_st, _ev, next) {
        return next.editing();
      },
    },
    properties: {
      'previewExited always returns preview to editing'(_before, after: StudioShellSnapshot, ev) {
        if (ev.type !== 'previewExited') return true;
        return after.preview.state === 'editing';
      },
    },
  },
  modals: {
    closed: {
      modalOpened(_st, ev, next, data) {
        data[ev.modal] = true;
        if (ev.modal === 'quickFind') data.quickFindInitialQuery = '';
        return next.open();
      },
      shortcutsToggled(_st, _ev, next, data) {
        data.shortcuts = true;
        return next.open();
      },
      quickFindOpened(_st, ev, next, data) {
        data.quickFind = true;
        data.quickFindInitialQuery = ev.initialQuery;
        return next.open();
      },
      quickFindToggled(_st, ev, next, data) {
        data.quickFind = true;
        data.quickFindInitialQuery = ev.initialQuery ?? '';
        return next.open();
      },
    },
    open: {
      modalOpened(_st, ev, next, data) {
        data[ev.modal] = true;
        if (ev.modal === 'quickFind') data.quickFindInitialQuery = '';
        return next.stay();
      },
      modalClosed(_st, ev, next, data) {
        data[ev.modal] = false;
        if (ev.modal === 'quickFind') data.quickFindInitialQuery = '';
        return anyModalOpen(data) ? next.open() : next.closed();
      },
      shortcutsToggled(_st, _ev, next, data) {
        data.shortcuts = !data.shortcuts;
        return anyModalOpen(data) ? next.open() : next.closed();
      },
      quickFindOpened(_st, ev, next, data) {
        data.quickFind = true;
        data.quickFindInitialQuery = ev.initialQuery;
        return next.stay();
      },
      quickFindClosed(_st, _ev, next, data) {
        data.quickFind = false;
        data.quickFindInitialQuery = '';
        return anyModalOpen(data) ? next.open() : next.closed();
      },
      quickFindToggled(_st, ev, next, data) {
        const targetQuery = ev.initialQuery?.trim() ?? '';
        if (targetQuery) {
          if (
            data.quickFind &&
            data.quickFindInitialQuery.trim().toLowerCase() === targetQuery.toLowerCase()
          ) {
            data.quickFind = false;
            data.quickFindInitialQuery = '';
          } else {
            data.quickFind = true;
            data.quickFindInitialQuery = ev.initialQuery ?? '';
          }
        } else {
          data.quickFind = !data.quickFind;
          data.quickFindInitialQuery = '';
        }
        return anyModalOpen(data) ? next.open() : next.closed();
      },
      doodleSaved(_st, _ev, next, data) {
        data.doodle = false;
        return anyModalOpen(data) ? next.open() : next.closed();
      },
      blockingModalsClosed(_st, _ev, next, data) {
        data.doodle = false;
        data.newProject = false;
        data.quickFind = false;
        data.quickFindInitialQuery = '';
        return anyModalOpen(data) ? next.open() : next.closed();
      },
      shortcutsModalClosed(_st, _ev, next, data) {
        data.shortcuts = false;
        return anyModalOpen(data) ? next.open() : next.closed();
      },
      newProjectSubmitted(_st, _ev, next, data) {
        clearAllModals(data);
        return next.closed();
      },
      projectOpened(_st, _ev, next, data) {
        clearAllModals(data);
        return next.closed();
      },
      homePressed(_st, _ev, next, data) {
        clearAllModals(data);
        return next.closed();
      },
    },
    properties: {
      'modals closed state iff all modal flags are false'(_before, after: StudioShellSnapshot) {
        const open = anyModalOpen(after.modalsData);
        return after.modals.state === 'closed' ? !open : open;
      },
    },
  },
  aiStandards: {
    idle: {
      aiStandardsRefreshRequested(_st, _ev, next) {
        return next.loading();
      },
      quickFindOpened(_st, _ev, next) {
        return next.loading();
      },
      aiStandardsChanged(_st, ev, next, data, kernels) {
        data.config = ev.standards;
        data.pendingSave = ev.standards;
        data.tomlSnippet = kernels.workspaceKernel.formatStandardsToml(ev.standards);
        return next.saving();
      },
    },
    loading: {
      'after:15s'(_st, _ev, next, data) {
        data.syncedToDisk = false;
        return next.idle();
      },
      aiStandardsRefreshRequested(_st, _ev, next) {
        return next.loading();
      },
      quickFindOpened(_st, _ev, next) {
        return next.loading();
      },
      aiStandardsChanged(_st, ev, next, data, kernels) {
        data.config = ev.standards;
        data.pendingSave = ev.standards;
        data.tomlSnippet = kernels.workspaceKernel.formatStandardsToml(ev.standards);
        return next.saving();
      },
      'fetchStandards.ok'(_st, ev, next, data) {
        if (ev.standards) data.config = ev.standards;
        if (ev.tomlSnippet !== null) data.tomlSnippet = ev.tomlSnippet;
        data.syncedToDisk = ev.syncedToDisk;
        return next.idle();
      },
      'fetchStandards.fail'(_st, _ev, next, data) {
        data.syncedToDisk = false;
        return next.idle();
      },
    },
    saving: {
      'after:15s'(_st, _ev, next) {
        return next.idle();
      },
      aiStandardsChanged(_st, ev, next, data, kernels) {
        data.config = ev.standards;
        data.pendingSave = ev.standards;
        data.tomlSnippet = kernels.workspaceKernel.formatStandardsToml(ev.standards);
        return next.saving();
      },
      'saveStandards.ok'(_st, ev, next, data) {
        if (ev.tomlSnippet !== null) data.tomlSnippet = ev.tomlSnippet;
        data.syncedToDisk = ev.syncedToDisk;
        return next.idle();
      },
      'saveStandards.fail'(_st, _ev, next) {
        return next.idle();
      },
    },
    properties: {
      'aiStandardsSaving is true iff aiStandards is in saving state'(
        _before,
        after: StudioShellSnapshot,
        ev,
      ) {
        if (ev.type === 'saveStandards.ok' || ev.type === 'saveStandards.fail') {
          return after.aiStandards.state === 'idle';
        }
        if (ev.type === 'aiStandardsChanged') {
          return after.aiStandards.state === 'saving';
        }
        return true;
      },
    },
  },
  persistence: {
    root: {
      ...applyPersistenceSourcesHandlers(),
    },
    unhydrated: {
      appOpened(_st, ev, next) {
        return ev.storeEnabled ? next.hydrating() : next.ready();
      },
      storeHydrated(_st, ev, next, data) {
        data.lastHydratedCustomProjects = [...ev.customProjects];
        return next.ready();
      },
    },
    hydrating: {
      'after:15s'(_st, _ev, next) {
        return next.ready();
      },
      storeHydrated(_st, ev, next, data) {
        data.lastHydratedCustomProjects = [...ev.customProjects];
        return next.ready();
      },
      'hydrateStore.ok'(_st, ev, next, data) {
        data.lastHydratedOverrides = ev.overridesByProject;
        data.lastHydratedCustomProjects = [...ev.customProjects];
        data.lastHydratedRenderBoards = ev.renderBoardsByProject;
        if (ev.sources) data.sourceItems = [...ev.sources];
        data.lastErrorCallId = null;
        data.lastErrorText = null;
        return next.ready();
      },
      'hydrateStore.fail'(_st, ev, next, data) {
        data.lastErrorCallId = 'hydrate';
        data.lastErrorText = ev.said;
        return next.ready();
      },
    },
    'ready.clean': {
      storeHydrated(_st, ev, data) {
        data.lastHydratedCustomProjects = [...ev.customProjects];
      },
      studioStateDirtied(_st, ev, next, data) {
        data.pendingOverrides = ev.overrides;
        data.pendingCustomProjects = [...ev.customProjects];
        data.pendingRenderBoards = ev.renderBoards;
        return next.dirty();
      },
    },
    'ready.dirty': {
      'after:220ms'(_st, _ev, next) {
        return next.flushing();
      },
      storeHydrated(_st, ev, data) {
        data.lastHydratedCustomProjects = [...ev.customProjects];
      },
      studioStateDirtied(_st, ev, next, data) {
        data.pendingOverrides = ev.overrides;
        data.pendingCustomProjects = [...ev.customProjects];
        data.pendingRenderBoards = ev.renderBoards;
        return next.dirty();
      },
    },
    'ready.flushing': {
      'after:15s'(_st, _ev, next) {
        return next.clean();
      },
      storeHydrated(_st, ev, data) {
        data.lastHydratedCustomProjects = [...ev.customProjects];
      },
      studioStateDirtied(_st, ev, next, data) {
        data.pendingOverrides = ev.overrides;
        data.pendingCustomProjects = [...ev.customProjects];
        data.pendingRenderBoards = ev.renderBoards;
        return next.dirty();
      },
      'flushStudioState.ok'(_st, _ev, next, data) {
        data.lastErrorCallId = null;
        data.lastErrorText = null;
        return next.clean();
      },
      'flushStudioState.fail'(_st, ev, next, data) {
        data.lastErrorCallId = 'persist-state';
        data.lastErrorText = ev.said;
        return next.clean();
      },
    },
    properties: {
      'persistence never enters dirty or flushing while unhydrated'(
        before: StudioShellSnapshot,
        after: StudioShellSnapshot,
      ) {
        if (before.persistence.state === 'unhydrated') {
          return (
            after.persistence.state === 'unhydrated' ||
            after.persistence.state === 'hydrating' ||
            after.persistence.state === 'ready.clean'
          );
        }
        return true;
      },
    },
  },
  views: {
    appearanceKeys(_st, data) {
      const variants = data.docVariants.join(',');
      return [`${data.studioTheme}|${data.studioDensity}|${variants}`];
    },
    ui(reads) {
      const s = reads.shell.data;
      const previewing = reads.preview.state.state === 'previewing';
      const ai = reads.aiStandards.data;
      const persState = reads.persistence.state.state;
      const persData = reads.persistence.data;
      const projects = mergeUniqueProjects(s.projects, persData.lastHydratedCustomProjects);
      return {
        screen: reads.shell.state.state === 'workspace' ? 'workspace' : 'home',
        openProjectId: s.openProjectId,
        projects,
        thumbnails: s.thumbnails,
        leftPanelOpen: previewing ? false : s.leftPanelOpen,
        rightPanelOpen: previewing ? false : s.rightPanelOpen,
        leftPanelWidth: s.leftPanelWidth,
        rightPanelWidth: s.rightPanelWidth,
        viewportWidth: s.viewportWidth,
        rightPanelTab: s.rightPanelTab,
        designPopover: previewing ? null : s.designPopover,
        previewMode: previewing,
        prePreviewPanels: previewing
          ? { left: s.leftPanelOpen, right: s.rightPanelOpen }
          : null,
        previewViewport: s.previewViewport,
        studioTheme: s.studioTheme,
        studioDensity: s.studioDensity,
        aiStandardsConfig: ai.config,
        aiStandardsToml: ai.tomlSnippet,
        aiStandardsSaving: reads.aiStandards.state.state === 'saving',
        aiStandardsSynced: ai.syncedToDisk,
        directPromptFocusNonce: s.directPromptFocusNonce,
        now: s.now,
        hydrated: persState.startsWith('ready'),
        pending: s.pending,
        notice: s.notice,
      };
    },
    modalsUi(_st, m) {
      return {
        doodle: m.doodle,
        newProject: m.newProject,
        quickFind: m.quickFind,
        quickFindInitialQuery: m.quickFindInitialQuery,
        shortcuts: m.shortcuts,
      };
    },
    sourcesUi(_st, data) {
      return {
        items: data.sourceItems,
      };
    },
    storeUi(reads) {
      return {
        hydrated: reads.persistence.state.state.startsWith('ready'),
        pending: reads.shell.data.pending,
        notice: reads.shell.data.notice,
      };
    },
  },
});
