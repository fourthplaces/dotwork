// Headless Desktop `.machine` composition root wiring `desktopMedia` (layer: domain)
// and `desktop` (layer: ui, allow: [desktopMedia]) on one shared `MachineGroup` + `ContextBus`.
// Zero `in command` escape hatch, zero `ctxRef` mount race, zero legacy engine glue.

import {
  createMachineGroup,
  type ClockPort,
  type ContextBus,
  type MachineGroup,
} from '@dotwork/studio/machine-runtime';
import {
  createDesktopContext,
  type DesktopContextHandle,
} from '../machines/contexts/desktop.gen.ts';
import { desktopIo, type DesktopHostPort } from '../machines/contexts/desktop.io.ts';
import { desktopPure } from '../machines/contexts/desktop.pure.ts';
import {
  createDesktopMediaContext,
  type DesktopMediaContextHandle,
} from '../machines/contexts/desktopMedia.gen.ts';
import {
  desktopMediaIo,
  type DesktopMediaHostPort,
} from '../machines/contexts/desktopMedia.io.ts';
import { desktopMediaPure } from '../machines/contexts/desktopMedia.pure.ts';
import type { DesktopEvent } from './events.ts';
import type { DesktopState } from './state.ts';

export type DesktopCombinedHostPort = DesktopHostPort & DesktopMediaHostPort;

export interface DesktopMachineHandle {
  readonly desktop: DesktopContextHandle;
  readonly media: DesktopMediaContextHandle;
  readonly group: MachineGroup;
  readonly bus: ContextBus;
  readonly getState: () => DesktopState;
  readonly subscribe: (listener: () => void) => () => void;
  readonly dispatch: (event: DesktopEvent) => void;
  readonly dispose: () => void;
}

export const noopDesktopHostPort: DesktopCombinedHostPort = {
  async loadGallery() {
    throw new Error('Desktop host unavailable');
  },
  async launchInitial() {
    return { opened: null, sessionId: null, deepLinkUrl: null, deepLinkSessionId: null };
  },
  async runGalleryAction() {
    return { closedPaths: [], notice: null };
  },
  async openProject() {
    return { opened: null, sessionId: null, notice: null, deepLinkUrl: null };
  },
  async closeTab() {},
  async saveTab() {
    return { saved: false, filename: null };
  },
  async loadCustomPlugins() {
    return [];
  },
  async switchTabTarget(tab) {
    return tab;
  },
  async syncSessionMutation() {
    return { updated: null, saved: false, bumpReload: false };
  },
  executeStudioCommand() {},
  dispatchDeepLink() {},
  async startExport() {
    return { started: false, exportId: null, progress: null };
  },
  async saveDotworkBundle() {
    return { notice: null };
  },
  subscribeNativeEvents() {
    return () => {};
  },
  async ingestMedia() {
    return { outcome: 'cancelled' };
  },
  async applyStyle({ pending }) {
    return { updated: pending.opened, sessionId: pending.opened.sessionId, notice: '' };
  },
  async clearPendingSources() {},
  async executeDropAction({ tab }) {
    return { sessionId: tab.sessionId, synthesized: false, notice: '' };
  },
  subscribeSynthesisStream() {
    return () => {};
  },
};

function isProjectFilePath(path: string): boolean {
  const lower = path.toLowerCase();
  return lower.endsWith('.dotproj') || lower.endsWith('.pc');
}

export function createDesktopMachine(opts?: {
  readonly host?: DesktopCombinedHostPort;
  readonly clock?: ClockPort;
  readonly enforceProperties?: boolean;
}): DesktopMachineHandle {
  const group = createMachineGroup({ clock: opts?.clock });
  const bus = group.bus;
  const host = opts?.host ?? noopDesktopHostPort;
  const enforce =
    opts?.enforceProperties ??
    (typeof process === 'undefined' || process.env?.NODE_ENV !== 'production');

  const media = createDesktopMediaContext({
    pure: desktopMediaPure,
    io: desktopMediaIo,
    ports: { desktopHost: host },
    group,
    enforceProperties: enforce,
  });

  const desktop = createDesktopContext({
    pure: desktopPure,
    io: desktopIo,
    ports: { desktopHost: host },
    group,
    enforceProperties: enforce,
    onEvent(ev, snap) {
      // Route OS-level native menu actions cleanly to their exact typed input
      // (preventing Cmd+Z / Cmd+S from triggering unrelated closeTab/openProject effects).
      if (ev.type === 'nativeEvents.menuAction') {
        const activeTab = desktop.views.activeTab();
        switch (ev.action) {
          case 'file.new':
            desktop.in.projectCreateRequested({
              title: `Untitled ${snap.tabsData.tabs.length + 1}`,
              starter: 'blank',
            });
            return;
          case 'file.new_from_media':
            media.in.createFromMediaDialogRequested();
            return;
          case 'file.open':
            desktop.in.openFromDiskRequested();
            return;
          case 'file.import_dotwork':
            desktop.in.importDotworkRequested();
            return;
          case 'file.save':
            if (activeTab) {
              desktop.in.tabSaveRequested({ tab: activeTab, sessionId: activeTab.sessionId });
            }
            return;
          case 'file.close_tab':
            if (activeTab) {
              desktop.in.tabCloseRequested({ sessionId: activeTab.sessionId });
            }
            return;
          case 'file.export':
            desktop.in.exportPopoverToggled({ open: null });
            return;
          case 'view.home':
            desktop.in.tabSelected({ tabId: 'home' });
            return;
          default:
            if (activeTab) {
              desktop.in.studioCommandRequested({ action: ev.action });
            }
            return;
        }
      } else if (ev.type === 'nativeEvents.nativeDragHover' && ev.active) {
        const mediaUi = media.views.ui();
        if (mediaUi.pendingMedia || mediaUi.mediaBusy) return;
        const activeTab = desktop.views.activeTab();
        if (snap.tabs.state === 'home') {
          desktop.in.dragStateChanged({ target: 'gallery', dragging: true });
        } else if (activeTab?.isBlank) {
          desktop.in.dragStateChanged({ target: 'blank', dragging: true });
        }
      } else if (ev.type === 'nativeEvents.nativeFilesDropped') {
        const mediaUi = media.views.ui();
        if (mediaUi.pendingMedia || mediaUi.mediaBusy || ev.paths.length === 0) return;
        const isHomeSingleProject =
          snap.tabs.state === 'home' &&
          ev.paths.length === 1 &&
          isProjectFilePath(ev.paths[0] ?? '');
        if (!isHomeSingleProject) {
          media.in.nativeFilesDropped({
            paths: ev.paths,
            activeTab: desktop.views.activeTab(),
          });
        }
      }
    },
  });

  const dispatch = (event: DesktopEvent): void => {
    switch (event.type) {
      case 'ui/booted':
        desktop.in.booted();
        return;
      case 'ui/galleryRefreshRequested':
        desktop.in.galleryRefreshRequested();
        return;
      case 'ui/tabSelected':
        desktop.in.tabSelected({ tabId: event.tabId });
        return;
      case 'ui/tabCloseRequested':
        desktop.in.tabCloseRequested({ sessionId: event.sessionId });
        return;
      case 'ui/navFilterSelected':
        desktop.in.navFilterSelected({ filter: event.filter });
        return;
      case 'ui/searchChanged':
        desktop.in.searchChanged({ query: event.query });
        return;
      case 'ui/contextMenuOpened':
        desktop.in.contextMenuOpened({ menu: event.menu });
        return;
      case 'ui/contextMenuClosed':
        desktop.in.contextMenuClosed();
        return;
      case 'ui/projectDrawerToggled':
        desktop.in.projectDrawerToggled({ open: event.open ?? null });
        return;
      case 'ui/exportPopoverToggled':
        desktop.in.exportPopoverToggled({ open: event.open ?? null });
        return;
      case 'ui/exportFormUpdated':
        desktop.in.exportFormUpdated({
          patch: { ...desktop.views.state().exportForm, ...event.patch },
        });
        return;
      case 'ui/exportRunRequested':
        desktop.in.exportRunRequested();
        return;
      case 'ui/dotworkBundleExported':
        desktop.in.dotworkBundleExported({ result: event.result });
        return;
      case 'ui/exportProgressReported': {
        const rawPhase = event.progress.phase;
        const phase: 'preparing' | 'rendering' | 'encoding' | 'done' | 'error' =
          rawPhase === 'preparing' ||
          rawPhase === 'rendering' ||
          rawPhase === 'encoding' ||
          rawPhase === 'done' ||
          rawPhase === 'error'
            ? rawPhase
            : 'preparing';
        desktop.in.exportProgressReported({
          exportId: event.progress.exportId,
          phase,
          progress: event.progress,
        });
        return;
      }
      case 'ui/exportJobDismissed':
        desktop.in.exportJobDismissed();
        return;
      case 'ui/dragStateChanged':
        desktop.in.dragStateChanged({ target: event.target, dragging: event.dragging });
        return;
      case 'ui/projectOpenRequested':
        desktop.in.projectOpenRequested({ path: event.path });
        return;
      case 'ui/openFromDiskRequested':
        desktop.in.openFromDiskRequested();
        return;
      case 'ui/importDotworkRequested':
        desktop.in.importDotworkRequested();
        return;
      case 'ui/projectCreateRequested':
        desktop.in.projectCreateRequested({ title: event.title, starter: event.starter });
        return;
      case 'ui/droppedDotworkReceived':
        desktop.in.droppedDotworkReceived({ file: event.file });
        return;
      case 'ui/tabSaveRequested':
        desktop.in.tabSaveRequested({ tab: event.tab, sessionId: event.tab.sessionId });
        return;
      case 'ui/tabTargetSwitchRequested':
        desktop.in.tabTargetSwitchRequested({
          tab: event.tab,
          sessionId: event.tab.sessionId,
          targetId: event.targetId,
        });
        return;
      case 'ui/archiveProjectRequested':
        desktop.in.archiveProjectRequested({
          queueKey: 'gallery',
          kind: 'archive',
          project: event.project,
          path: event.project.path,
          title: event.project.title,
        });
        return;
      case 'ui/restoreProjectRequested':
        desktop.in.restoreProjectRequested({
          queueKey: 'gallery',
          kind: 'restore',
          project: event.project,
          path: event.project.path,
          title: event.project.title,
        });
        return;
      case 'ui/deleteProjectPermanentRequested':
        desktop.in.deleteProjectPermanentRequested({
          queueKey: 'gallery',
          kind: 'deletePermanent',
          project: event.project,
          path: event.project.path,
          title: event.project.title,
        });
        return;
      case 'ui/emptyArchiveRequested':
        desktop.in.emptyArchiveRequested({ queueKey: 'gallery', kind: 'emptyArchive' });
        return;
      case 'ui/revealInFinderRequested':
        desktop.in.revealInFinderRequested({
          queueKey: 'gallery',
          kind: 'revealInFinder',
          path: event.path,
        });
        return;
      case 'ui/tabDirtyMarked':
        desktop.in.tabDirtyMarked({ sessionId: event.sessionId });
        return;
      case 'ui/tabRightTabChanged':
        desktop.in.tabRightTabChanged({ sessionId: event.sessionId, tab: event.tab });
        return;
      case 'ui/sessionMutated':
        desktop.in.sessionMutated({
          tab: event.tab,
          sessionId: event.tab.sessionId,
          snapshot: event.snapshot,
          reason: event.reason,
        });
        return;
      case 'ui/tabStyleApplied':
        desktop.in.tabStyleApplied({ updated: event.updated, sessionId: event.updated.sessionId });
        return;
      case 'ui/tabReloadRequested':
        desktop.in.tabReloadRequested({ sessionId: event.sessionId });
        return;
      case 'ui/noticeReported':
        desktop.in.noticeReported({ text: event.text });
        return;
      case 'ui/errorReported':
        desktop.in.errorReported({ text: event.text });
        return;
      case 'ui/createFromMediaDialogRequested':
        media.in.createFromMediaDialogRequested();
        return;
      case 'ui/droppedMediaReceived':
        media.in.droppedMediaReceived({ files: event.files });
        return;
      case 'ui/tabFilesDropped':
        media.in.tabFilesDropped({ tab: event.tab, files: event.files });
        return;
      case 'ui/tabMediaPickRequested':
        media.in.tabMediaPickRequested({ tab: event.tab });
        return;
      case 'ui/pendingStyleApplyRequested':
        media.in.pendingStyleApplyRequested({
          styleId: event.styleId,
          artDirection: event.artDirection ?? null,
        });
        return;
      case 'ui/pendingMediaClosed':
        media.in.pendingMediaClosed();
        return;
      case 'ui/dropActionExecuted':
        media.in.dropActionExecuted({
          tab: event.tab,
          sessionId: event.tab.sessionId,
          action: event.action,
          label: event.action.label,
          stages: event.action.pipelineStages ?? [],
        });
        return;
      case 'ui/dropActionDismissed':
        media.in.dropActionDismissed();
        return;
    }
  };

  return {
    desktop,
    media,
    group,
    bus,
    getState: () => desktop.views.state(),
    subscribe: (listener) => desktop.subscribeView('state', listener),
    dispatch,
    dispose: () => group.dispose(),
  };
}
