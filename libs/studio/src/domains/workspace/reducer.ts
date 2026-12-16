import type { Stamped } from '../../app/machineTypes.ts';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import { buildEscapeContext, decideEscapeCore, type EscapeDecision } from '../../app/designerCore.ts';
import {
  formatWorkspaceStandardsToml,
  MAX_SIDEBAR_WIDTH,
  MIN_SIDEBAR_WIDTH,
} from './state.ts';

export const workspaceReducer = (
  draft: DotworkState,
  event: Stamped<DotworkEvent>,
  escapeDecision?: EscapeDecision,
): void => {
  const ws = draft.workspace;
  switch (event.type) {
    case 'ui/appOpened': {
      ws.now = event.at;
      ws.projects = event.projects;
      const openProj = event.projectId
        ? event.projects.find((p) => p.id === event.projectId) ?? null
        : null;
      if (openProj) {
        ws.openProjectId = openProj.id;
        ws.screen = 'workspace';
        if (openProj.engine === 'render-module') ws.rightPanelTab = 'design';
      } else {
        ws.screen = 'home';
        ws.openProjectId = null;
      }
      return;
    }
    case 'store/hydrated': {
      for (const cp of event.customProjects) {
        if (!ws.projects.some((p) => p.id === cp.id)) {
          ws.projects.unshift(cp);
        }
      }
      if (ws.openProjectId && !ws.projects.some((p) => p.id === ws.openProjectId)) {
        ws.openProjectId = null;
        ws.screen = 'home';
      }
      return;
    }
    case 'ui/projectOpened': {
      const openProj = ws.projects.find((p) => p.id === event.projectId);
      if (!openProj) return;
      ws.openProjectId = openProj.id;
      ws.screen = 'workspace';
      ws.designPopover = null;
      ws.now = event.at;
      if (openProj.engine === 'render-module') ws.rightPanelTab = 'design';
      return;
    }
    case 'ui/homePressed': {
      ws.screen = 'home';
      ws.designPopover = null;
      ws.now = event.at;
      return;
    }
    case 'catalog/thumbnailReady': {
      ws.thumbnails[event.projectId] = event.url;
      return;
    }
    case 'ui/doodleSaved': {
      ws.rightPanelOpen = true;
      ws.rightPanelTab = 'chat';
      ws.designPopover = null;
      if (ws.viewportWidth < 900) ws.leftPanelOpen = false;
      return;
    }
    case 'ui/rightTabSelected': {
      ws.rightPanelTab = event.tab;
      ws.rightPanelOpen = true;
      if (event.tab !== 'design') ws.designPopover = null;
      return;
    }
    case 'ui/designPopoverToggled': {
      if (event.popover === null) {
        ws.designPopover = null;
      } else {
        ws.designPopover = ws.designPopover === event.popover ? null : event.popover;
        ws.rightPanelTab = 'design';
        ws.rightPanelOpen = true;
      }
      return;
    }
    case 'ui/escapePressed': {
      const decision = escapeDecision ?? decideEscapeCore(buildEscapeContext(draft));
      if (decision.kind === 'exitPreviewMode') {
        ws.previewMode = false;
        if (ws.prePreviewPanels) {
          ws.leftPanelOpen = ws.prePreviewPanels.left;
          ws.rightPanelOpen = ws.prePreviewPanels.right;
          ws.prePreviewPanels = null;
        }
        return;
      }
      if (decision.kind === 'closeDesignPopover') {
        ws.designPopover = null;
      }
      return;
    }
    case 'ui/previewToggled': {
      const next = typeof event.active === 'boolean' ? event.active : !ws.previewMode;
      if (next === ws.previewMode) return;
      if (next) {
        ws.prePreviewPanels = { left: ws.leftPanelOpen, right: ws.rightPanelOpen };
        ws.previewMode = true;
        ws.leftPanelOpen = false;
        ws.rightPanelOpen = false;
        ws.designPopover = null;
      } else {
        ws.previewMode = false;
        if (ws.prePreviewPanels) {
          ws.leftPanelOpen = ws.prePreviewPanels.left;
          ws.rightPanelOpen = ws.prePreviewPanels.right;
          ws.prePreviewPanels = null;
        }
      }
      return;
    }
    case 'ui/previewViewportChanged': {
      ws.previewViewport = event.viewport;
      return;
    }
    case 'ui/studioThemeSelected': {
      ws.studioTheme = event.theme;
      return;
    }
    case 'ui/studioDensitySelected': {
      ws.studioDensity = event.density;
      return;
    }
    case 'workspace/appearanceHydrated': {
      ws.studioTheme = event.theme;
      ws.studioDensity = event.density;
      return;
    }
    case 'ui/aiStandardsChanged': {
      ws.aiStandards.config = event.standards;
      ws.aiStandards.tomlSnippet = formatWorkspaceStandardsToml(event.standards);
      return;
    }
    case 'workspace/aiStandardsLoaded': {
      ws.aiStandards.config = event.standards;
      if (typeof event.tomlSnippet === 'string') {
        ws.aiStandards.tomlSnippet = event.tomlSnippet;
      }
      if (typeof event.syncedToDisk === 'boolean') {
        ws.aiStandards.syncedToDisk = event.syncedToDisk;
      }
      return;
    }
    case 'workspace/aiStandardsLoadFailed': {
      ws.aiStandards.syncedToDisk = false;
      return;
    }
    case 'workspace/aiStandardsSaveStarted': {
      ws.aiStandards.saving = true;
      return;
    }
    case 'workspace/aiStandardsSaved': {
      ws.aiStandards.saving = false;
      if (typeof event.tomlSnippet === 'string') {
        ws.aiStandards.tomlSnippet = event.tomlSnippet;
      }
      if (typeof event.syncedToDisk === 'boolean') {
        ws.aiStandards.syncedToDisk = event.syncedToDisk;
      }
      return;
    }
    case 'workspace/aiStandardsSaveFailed': {
      ws.aiStandards.saving = false;
      return;
    }
    case 'ui/focusDirectPromptRequested': {
      ws.directPromptFocusNonce += 1;
      return;
    }
    case 'ui/canvasResized': {
      const prevWidth = ws.viewportWidth;
      const nextWidth = event.viewportWidth ?? event.size.width;
      ws.viewportWidth = nextWidth;
      if (prevWidth >= 560 && nextWidth < 560) {
        ws.leftPanelOpen = false;
        ws.rightPanelOpen = false;
      } else if (prevWidth >= 900 && nextWidth < 900) {
        // Splitscreen: tuck Entities into a 1-click corner icon, keep Chat visible beside the canvas
        ws.leftPanelOpen = false;
        ws.rightPanelOpen = true;
      }
      return;
    }
    case 'ui/panelToggled': {
      const narrow = ws.viewportWidth < 900;
      if (event.side === 'left') {
        ws.leftPanelOpen = !ws.leftPanelOpen;
        if (narrow && ws.leftPanelOpen) ws.rightPanelOpen = false;
      } else {
        ws.rightPanelOpen = !ws.rightPanelOpen;
        if (!ws.rightPanelOpen) ws.designPopover = null;
        if (narrow && ws.rightPanelOpen) ws.leftPanelOpen = false;
      }
      return;
    }
    case 'ui/panelResized': {
      if (!Number.isFinite(event.width)) return;
      const otherWidth =
        event.side === 'left'
          ? ws.rightPanelOpen
            ? ws.rightPanelWidth
            : 0
          : ws.leftPanelOpen
            ? ws.leftPanelWidth
            : 0;
      const viewportCap = Math.max(MIN_SIDEBAR_WIDTH, ws.viewportWidth - otherWidth - 260);
      const maxWidth = Math.min(MAX_SIDEBAR_WIDTH, viewportCap);
      const nextWidth = Math.round(Math.max(MIN_SIDEBAR_WIDTH, Math.min(maxWidth, event.width)));
      if (event.side === 'left') {
        ws.leftPanelWidth = nextWidth;
      } else {
        ws.rightPanelWidth = nextWidth;
      }
      return;
    }
    case 'ui/panelsAllToggled': {
      if (ws.leftPanelOpen || ws.rightPanelOpen) {
        ws.leftPanelOpen = false;
        ws.rightPanelOpen = false;
        ws.designPopover = null;
      } else {
        const narrow = ws.viewportWidth < 900;
        ws.leftPanelOpen = !narrow;
        ws.rightPanelOpen = true;
      }
      return;
    }
    case 'ui/newProjectSubmitted': {
      const id = `custom-${event.id}`;
      const project = {
        id,
        title: event.title.trim() || 'Untitled Study',
        collectionTitle: 'Custom Study',
        bookId: null,
        sceneIndex: 0,
        defaultLook: 'brushed',
        isDrawingsOnly: !event.imageDataUrl,
        isCustom: true,
        pipeline: {
          sketch: event.imageDataUrl || null,
          illustration: event.imageDataUrl || null,
          canvas: false,
        },
      };
      ws.projects.unshift(project);
      ws.openProjectId = id;
      ws.screen = 'workspace';
      ws.now = event.at;
      return;
    }
  }
};
