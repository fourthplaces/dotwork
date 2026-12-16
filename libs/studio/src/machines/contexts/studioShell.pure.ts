import {
  defineStudioShellPure,
  type StudioShellShellData,
  type StudioShellSnapshot,
} from './studioShell.gen.ts';
import type { DesignPopoverId, WorkspaceAiStandardsConfig } from './types.gen.ts';

export interface WorkspaceKernel {
  readonly formatStandardsToml: (cfg: WorkspaceAiStandardsConfig) => string;
  readonly minSidebarWidth: number;
  readonly maxSidebarWidth: number;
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

function applyCommonShellHandlers(isHome: boolean) {
  return {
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
    quickFindOpened(_st: unknown, _ev: unknown, data: StudioShellShellData) {
      data.quickFindOpen = true;
    },
    quickFindClosed(_st: unknown, _ev: unknown, data: StudioShellShellData) {
      data.quickFindOpen = false;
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
      'persistNotes.ok'() {},
      'persistNotes.fail'(_st, ev, data) {
        data.notice = { kind: 'error', text: ev.said };
      },
      'saveDoodle.ok'() {},
      'saveDoodle.fail'(_st, ev, data) {
        data.notice = { kind: 'error', text: ev.said };
      },
      'saveEscalation.ok'() {},
      'saveEscalation.fail'(_st, ev, data) {
        data.notice = { kind: 'error', text: ev.said };
      },
    },
    home: {
      appOpened(_st, ev, next, data) {
        data.now = ev.now;
        data.designPopover = null;
        if (ev.projectId) {
          data.openProjectId = ev.projectId;
          return next.workspace();
        }
        data.openProjectId = null;
        return next.stay();
      },
      projectOpened(_st, ev, next, data) {
        data.openProjectId = ev.projectId;
        data.designPopover = null;
        data.now = ev.now;
        return next.workspace();
      },
      ...applyCommonShellHandlers(true),
    },
    workspace: {
      appOpened(_st, ev, next, data) {
        data.now = ev.now;
        data.designPopover = null;
        if (ev.projectId) {
          data.openProjectId = ev.projectId;
          return next.workspace();
        }
        data.openProjectId = null;
        return next.home();
      },
      projectOpened(_st, ev, next, data) {
        data.openProjectId = ev.projectId;
        data.designPopover = null;
        data.now = ev.now;
        return next.stay();
      },
      homePressed(_st, ev, next, data) {
        data.designPopover = null;
        data.now = ev.now;
        return next.home();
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
    unhydrated: {
      appOpened(_st, ev, next) {
        return ev.storeEnabled ? next.hydrating() : next.ready();
      },
    },
    hydrating: {
      'after:15s'(_st, _ev, next) {
        return next.ready();
      },
      'hydrateStore.ok'(_st, ev, next, data) {
        data.lastHydratedOverrides = ev.overridesByProject;
        data.lastHydratedCustomProjects = [...ev.customProjects];
        data.lastHydratedRenderBoards = ev.renderBoardsByProject;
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
      const pers = reads.persistence.state.state;
      return {
        screen: reads.shell.state.state === 'workspace' ? 'workspace' : 'home',
        openProjectId: s.openProjectId,
        leftPanelOpen: previewing ? false : s.leftPanelOpen,
        rightPanelOpen: previewing ? false : s.rightPanelOpen,
        leftPanelWidth: s.leftPanelWidth,
        rightPanelWidth: s.rightPanelWidth,
        viewportWidth: s.viewportWidth,
        rightPanelTab: s.rightPanelTab,
        designPopover: previewing ? null : s.designPopover,
        previewMode: previewing,
        previewViewport: s.previewViewport,
        studioTheme: s.studioTheme,
        studioDensity: s.studioDensity,
        aiStandardsConfig: ai.config,
        aiStandardsToml: ai.tomlSnippet,
        aiStandardsSaving: reads.aiStandards.state.state === 'saving',
        aiStandardsSynced: ai.syncedToDisk,
        hydrated: pers.startsWith('ready'),
        notice: s.notice,
      };
    },
  },
});
