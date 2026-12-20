// Zero-React Dotwork Desktop Shell & Embed router.
// Mounts `mountEmbedStudioView` in browser fallback mode, or the full Tauri Desktop
// shell (`DesktopShellRoot` + `TabBar` + `GalleryView` + keyed `mountDotworkStudio` panes +
// `ExportPopover` + `DesktopOverlays`) with 0 bytes of React.

import {
  mountDotworkStudio,
  type DotworkStudioHandle,
  type MountedDotworkStudio,
} from '@dotwork/studio/metal';
import {
  createDesktopBlankCanvas,
  createDesktopDropActionBar,
  createDesktopDropActionItem,
  createDesktopPipelineBar,
  createDesktopPipelineStepChip,
  createDesktopShellRoot,
  createDesktopTabPane,
  type PcDomHandle,
} from '@dotwork/ui/metal';
import { mountDesktopOverlays } from './components/DesktopOverlays.ts';
import { mountEmbedStudioView } from './components/EmbedStudioView.ts';
import { mountExportPopover } from './components/ExportPopover.ts';
import { mountGalleryView } from './components/GalleryView.ts';
import { mountTabBar } from './components/TabBar.ts';
import { isStudioSelfHostPath, parseEmbedParams, resolveBrowserWindowIdentity } from './embedParams.ts';
import { createTauriDesktopHostPort } from './machine/desktopHost.ts';
import { createDesktopMachine, type DesktopMachineHandle } from './machine/desktopRuntime.ts';
import { buildRegistryForSession, resolveTargetId, toStudioProject } from './machine/registry.ts';
import type { OpenedTab } from './machine/types.ts';

const isTauri = (): boolean => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

interface TabPaneEntry {
  pane: PcDomHandle;
  studioHost: HTMLDivElement;
  overlaySlot: HTMLDivElement;
  studioMount: MountedDotworkStudio | null;
  studioMountKey: string;
  blankHandle: PcDomHandle | null;
  blankUnsub: (() => void) | null;
  dropBarHandle: PcDomHandle | null;
  dropBarCleanups: Array<() => void>;
  dropBarItems: PcDomHandle[];
  lastDropSig: string;
  pipelineHandle: PcDomHandle | null;
  pipelineItems: PcDomHandle[];
  lastPipelineSig: string;
  paneCleanups: Array<() => void>;
  currentTab: OpenedTab;
}

function mountDesktopShell(hostEl: HTMLElement): { destroy(): void } {
  const isTauriEnv = true;
  const studioHandles: Record<string, DotworkStudioHandle | null> = {};
  const search = typeof window !== 'undefined' ? window.location.search : '';
  const parsed = parseEmbedParams(search, null);
  const windowIdentity = resolveBrowserWindowIdentity(parsed.windowId, 'dw_desktop_window_id');

  let machine: DesktopMachineHandle | null = null;
  const created = createDesktopMachine({
    host: createTauriDesktopHostPort({
      isTauri,
      getStudioHandle: (sessionId) => studioHandles[sessionId] ?? null,
      clearStudioHandle: (sessionId) => {
        delete studioHandles[sessionId];
      },
      getCustomPluginsBySession: () => machine?.getState().customPluginsBySession ?? {},
      isViewingHome: () => machine?.getState().activeTabId === 'home',
    }),
  });
  machine = created;
  const { desktop, media } = created;

  const shell = createDesktopShellRoot();
  const tabBarSlot = shell.nodes.tabBarSlot as HTMLDivElement;
  const workspaceSlot = shell.nodes.workspaceSlot as HTMLDivElement;
  const popoversSlot = shell.nodes.popoversSlot as HTMLDivElement;
  const overlaysSlot = shell.nodes.overlaysSlot as HTMLDivElement;

  const galleryHost = document.createElement('div');
  galleryHost.style.cssText = 'display:flex;flex:1;min-height:0;width:100%;height:100%;';
  const panesHost = document.createElement('div');
  panesHost.style.cssText = 'display:contents;';
  workspaceSlot.replaceChildren(galleryHost, panesHost);

  hostEl.replaceChildren(shell.root);

  const tabBar = mountTabBar(tabBarSlot, created);
  const exportPopover = mountExportPopover(popoversSlot, created);
  const overlays = mountDesktopOverlays(overlaysSlot, created);
  let galleryMount: ReturnType<typeof mountGalleryView> | null = null;
  const tabPanes = new Map<string, TabPaneEntry>();

  const teardownDropBar = (entry: TabPaneEntry) => {
    for (const c of entry.dropBarCleanups) c();
    entry.dropBarCleanups = [];
    for (const i of entry.dropBarItems) i.destroy();
    entry.dropBarItems = [];
    entry.dropBarHandle?.destroy();
    entry.dropBarHandle = null;
    entry.lastDropSig = '';
  };

  const teardownPipeline = (entry: TabPaneEntry) => {
    for (const i of entry.pipelineItems) i.destroy();
    entry.pipelineItems = [];
    entry.pipelineHandle?.destroy();
    entry.pipelineHandle = null;
    entry.lastPipelineSig = '';
  };

  const teardownTabPane = (sid: string, entry: TabPaneEntry) => {
    teardownDropBar(entry);
    teardownPipeline(entry);
    entry.blankUnsub?.();
    entry.blankHandle?.destroy();
    entry.studioMount?.dispose();
    delete studioHandles[sid];
    for (const c of entry.paneCleanups) c();
    entry.pane.destroy();
  };

  const syncWorkspace = () => {
    const s = created.getState();

    // Gallery view
    if (s.activeTabId === 'home') {
      galleryHost.style.display = 'flex';
      if (!galleryMount) {
        galleryMount = mountGalleryView(galleryHost, created, isTauriEnv);
      } else {
        galleryMount.sync();
      }
    } else {
      galleryHost.style.display = 'none';
      if (galleryMount) {
        galleryMount.destroy();
        galleryMount = null;
        galleryHost.replaceChildren();
      }
    }

    // Keyed tab panes
    const seen = new Set<string>();
    for (const tab of s.tabs) {
      seen.add(tab.sessionId);
      const isVisible = s.activeTabId === tab.sessionId;
      let entry = tabPanes.get(tab.sessionId);
      if (!entry) {
        const pane = createDesktopTabPane({ visible: isVisible });
        const paneRoot = pane.root as HTMLDivElement;
        const studioHost = pane.nodes.studioHost as HTMLDivElement;
        const overlaySlot = pane.nodes.overlaySlot as HTMLDivElement;
        const paneCleanups: Array<() => void> = [];

        const createdEntry: TabPaneEntry = {
          pane,
          studioHost,
          overlaySlot,
          studioMount: null,
          studioMountKey: '',
          blankHandle: null,
          blankUnsub: null,
          dropBarHandle: null,
          dropBarCleanups: [],
          dropBarItems: [],
          lastDropSig: '',
          pipelineHandle: null,
          pipelineItems: [],
          lastPipelineSig: '',
          paneCleanups,
          currentTab: tab,
        };

        const onDragOver = (e: DragEvent) => {
          if (e.dataTransfer?.types.includes('Files')) {
            e.preventDefault();
            if (createdEntry.currentTab.isBlank) {
              desktop.in.dragStateChanged({ target: 'blank', dragging: true });
            }
          }
        };
        const onDragLeave = (e: DragEvent) => {
          if (e.currentTarget === e.target) {
            desktop.in.dragStateChanged({ target: 'blank', dragging: false });
          }
        };
        const onDrop = (e: DragEvent) => {
          desktop.in.dragStateChanged({ target: 'blank', dragging: false });
          if (isTauriEnv) return;
          const dropped = Array.from(e.dataTransfer?.files ?? []);
          const nonDotwork = dropped.filter((f) => !f.name.toLowerCase().endsWith('.dotwork'));
          if (nonDotwork.length > 0) {
            e.preventDefault();
            media.in.tabFilesDropped({ tab: createdEntry.currentTab, files: nonDotwork });
          }
        };
        paneRoot.addEventListener('dragover', onDragOver);
        paneRoot.addEventListener('dragleave', onDragLeave);
        paneRoot.addEventListener('drop', onDrop);
        paneCleanups.push(() => {
          paneRoot.removeEventListener('dragover', onDragOver);
          paneRoot.removeEventListener('dragleave', onDragLeave);
          paneRoot.removeEventListener('drop', onDrop);
        });

        panesHost.appendChild(paneRoot);
        tabPanes.set(tab.sessionId, createdEntry);
        entry = createdEntry;
      }

      entry.currentTab = tab;
      entry.pane.update({ visible: isVisible });

      if (tab.isBlank) {
        if (entry.studioMount) {
          entry.studioMount.dispose();
          entry.studioMount = null;
          entry.studioMountKey = '';
          delete studioHandles[tab.sessionId];
          entry.studioHost.replaceChildren();
        }
        teardownDropBar(entry);
        teardownPipeline(entry);
        if (!entry.blankHandle) {
          entry.blankHandle = createDesktopBlankCanvas();
          entry.blankUnsub =
            entry.blankHandle.onSignal?.('pickClicked', () =>
              media.in.tabMediaPickRequested({ tab: entry!.currentTab }),
            ) ?? null;
          entry.studioHost.replaceChildren(entry.blankHandle.root);
        }
        entry.blankHandle.update({
          dragging: s.draggingOverBlank,
          ingesting: Boolean(s.ingestingMedia),
          loaderTitle: s.ingestingMedia ? `Reading ${s.ingestingMedia.label}…` : 'Reading media…',
        });
      } else {
        if (entry.blankHandle) {
          entry.blankUnsub?.();
          entry.blankUnsub = null;
          entry.blankHandle.destroy();
          entry.blankHandle = null;
          entry.studioHost.replaceChildren();
        }

        const tabRegistry = buildRegistryForSession(s.customPluginsBySession, tab.sessionId);
        const projectEntry = toStudioProject(tab, tabRegistry);
        const registeredEngines = tabRegistry.list();
        const currentTargetId = resolveTargetId(tab, tabRegistry);
        const mountKey = `${tab.sessionId}:${tab.reloadNonce ?? 0}`;

        const studioProps = {
          isActive: isVisible,
          project: projectEntry,
          sessionId: tab.sessionId,
          endpoint: tab.endpoint,
          windowId: windowIdentity.windowId,
          windowBound: windowIdentity.windowBound,
          layout: 'full' as const,
          enginePlugins: s.customPluginsBySession[tab.sessionId],
          engines: registeredEngines.map((eng) => ({
            id: eng.targetId,
            label: eng.capabilities.label,
          })),
          activeEngineId: currentTargetId,
          onSelectEngine: (targetId: string) => {
            if (targetId !== currentTargetId) {
              desktop.in.tabTargetSwitchRequested({
                tab: entry!.currentTab,
                sessionId: tab.sessionId,
                targetId,
              });
            }
          },
          initialRightTab: s.rightTabByTab[tab.sessionId],
          enableSelfHostHmr: isStudioSelfHostPath(tab.path),
          onRightTabChange: (nextTab: 'design' | 'properties' | 'chat') =>
            desktop.in.tabRightTabChanged({ sessionId: tab.sessionId, tab: nextTab }),
          onDirty: () => desktop.in.tabDirtyMarked({ sessionId: tab.sessionId }),
          onExportDotwork: (result: Parameters<typeof desktop.in.dotworkBundleExported>[0]['result']) =>
            desktop.in.dotworkBundleExported({ result }),
          onExportProgress: (progress: Parameters<typeof desktop.in.exportProgressReported>[0]['progress']) => {
            const rawPhase = progress.phase;
            const phase: 'preparing' | 'rendering' | 'encoding' | 'done' | 'error' =
              rawPhase === 'preparing' ||
              rawPhase === 'rendering' ||
              rawPhase === 'encoding' ||
              rawPhase === 'done' ||
              rawPhase === 'error'
                ? rawPhase
                : 'preparing';
            desktop.in.exportProgressReported({
              exportId: progress.exportId,
              phase,
              progress,
            });
          },
          onImportDotworkFile: (file: File) => desktop.in.droppedDotworkReceived({ file }),
          onSessionMutated: (
            snapshot: Parameters<typeof desktop.in.sessionMutated>[0]['snapshot'],
            reason: Parameters<typeof desktop.in.sessionMutated>[0]['reason'],
          ) =>
            desktop.in.sessionMutated({
              tab: entry!.currentTab,
              sessionId: tab.sessionId,
              snapshot,
              reason,
            }),
        };

        if (!entry.studioMount || entry.studioMountKey !== mountKey) {
          entry.studioMount?.dispose();
          entry.studioHost.replaceChildren();
          const mounted = mountDotworkStudio(entry.studioHost, studioProps);
          entry.studioMount = mounted;
          entry.studioMountKey = mountKey;
          studioHandles[tab.sessionId] = mounted;
        } else {
          entry.studioMount.update(studioProps);
        }

        // Drop action prompt
        const activeDropPrompt =
          s.pendingDropAction?.sessionId === tab.sessionId ? s.pendingDropAction : null;
        if (!activeDropPrompt) {
          if (entry.dropBarHandle) teardownDropBar(entry);
        } else {
          const dropSig = `${activeDropPrompt.filename}:${activeDropPrompt.actions.map((a) => a.id).join('|')}`;
          if (dropSig !== entry.lastDropSig) {
            teardownDropBar(entry);
            entry.lastDropSig = dropSig;
            const bar = createDesktopDropActionBar({
              headingText: `Dropped ${activeDropPrompt.filename} (${activeDropPrompt.kind})`,
            });
            const uDismiss = bar.onSignal?.('dismissClicked', () => media.in.dropActionDismissed());
            if (uDismiss) entry.dropBarCleanups.push(uDismiss);
            const row = bar.nodes.actionsRow as HTMLDivElement;
            for (const act of activeDropPrompt.actions) {
              const btn = createDesktopDropActionItem({
                label: act.label,
                description: act.description ?? '',
                primary: Boolean(act.defaultAction),
                hasDesc: Boolean(act.description),
              });
              const uAct = btn.onSignal?.('clicked', () =>
                media.in.dropActionExecuted({
                  tab: entry!.currentTab,
                  sessionId: tab.sessionId,
                  action: act,
                  label: act.label,
                  stages: act.pipelineStages ?? [],
                }),
              );
              if (uAct) entry.dropBarCleanups.push(uAct);
              entry.dropBarItems.push(btn);
              row.appendChild(btn.root);
            }
            entry.dropBarHandle = bar;
            entry.overlaySlot.appendChild(bar.root);
          }
        }

        // Pipeline overlay
        const activePipeline = s.pipelineRun?.sessionId === tab.sessionId ? s.pipelineRun : null;
        if (!activePipeline) {
          if (entry.pipelineHandle) teardownPipeline(entry);
        } else {
          const pipeSig = `${activePipeline.stages.join('|')}::${activePipeline.activeIdx}`;
          if (pipeSig !== entry.lastPipelineSig) {
            teardownPipeline(entry);
            entry.lastPipelineSig = pipeSig;
            const bar = createDesktopPipelineBar();
            activePipeline.stages.forEach((stage, idx) => {
              const done = idx < activePipeline.activeIdx;
              const active = idx === activePipeline.activeIdx;
              const prefix = done ? '✓' : active ? '●' : '○';
              const suffix = idx < activePipeline.stages.length - 1 ? ' →' : '';
              const step = createDesktopPipelineStepChip({
                label: `${prefix} ${stage}${suffix}`,
                done,
                active,
              });
              entry.pipelineItems.push(step);
              bar.root.appendChild(step.root);
            });
            entry.pipelineHandle = bar;
            entry.overlaySlot.appendChild(bar.root);
          }
        }
      }
    }

    for (const [sid, entry] of tabPanes) {
      if (!seen.has(sid)) {
        teardownTabPane(sid, entry);
        tabPanes.delete(sid);
      }
    }
  };

  const syncAll = () => {
    tabBar.sync();
    exportPopover.sync();
    overlays.sync();
    syncWorkspace();
  };

  const unsubDesktop = created.subscribe(syncAll);
  const unsubMedia = created.media.subscribe(syncAll);
  desktop.in.booted();
  syncAll();

  return {
    destroy() {
      unsubDesktop();
      unsubMedia();
      galleryMount?.destroy();
      for (const [sid, entry] of tabPanes) teardownTabPane(sid, entry);
      tabPanes.clear();
      tabBar.destroy();
      exportPopover.destroy();
      overlays.destroy();
      shell.destroy();
      created.dispose();
    },
  };
}

export function mountDesktopApp(hostEl: HTMLElement): { destroy(): void } {
  if (!isTauri()) {
    return mountEmbedStudioView(hostEl);
  }
  return mountDesktopShell(hostEl);
}
