// Zero-React DesktopOverlays mounted on compiled Paperclip `desktop-shell.pc.dom.ts`
// and `desktop-media-panels.pc.dom.ts`.

import type { StudioSessionSnapshot } from '@dotwork/studio/metal';
import {
  createDesktopContextMenu,
  createDesktopContextMenuDivider,
  createDesktopContextMenuRow,
  createDesktopExportProgressToast,
  createDesktopIngestModal,
  type PcDomHandle,
} from '@dotwork/ui/metal';
import {
  mountMediaStylePickerModal,
  mountProjectContextDrawer,
} from '../ProjectMediaPanels.ts';
import type { DesktopMachineHandle } from '../machine/desktopRuntime.ts';
import { buildRegistryForSession } from '../machine/registry.ts';
import { selectActiveTab } from '../machine/state.ts';

export function mountDesktopOverlays(
  hostEl: HTMLElement,
  machine: DesktopMachineHandle,
): { sync(): void; destroy(): void } {
  const { desktop, media } = machine;

  const ctxSlot = document.createElement('div');
  const ingestSlot = document.createElement('div');
  const mediaSlot = document.createElement('div');
  const drawerSlot = document.createElement('div');
  const toastSlot = document.createElement('div');
  hostEl.replaceChildren(ctxSlot, ingestSlot, mediaSlot, drawerSlot, toastSlot);

  // Context menu state
  let ctxKey = '';
  let ctxHandle: PcDomHandle | null = null;
  let ctxCleanups: Array<() => void> = [];
  let ctxItems: PcDomHandle[] = [];

  // Ingest loader state
  let ingestHandle: PcDomHandle | null = null;

  // Media style picker modal state
  let mediaPicker: ReturnType<typeof mountMediaStylePickerModal> | null = null;

  // Project drawer state
  let drawerSessionId: string | null = null;
  let projectDrawer: ReturnType<typeof mountProjectContextDrawer> | null = null;

  // Export progress toast state
  let toastHandle: PcDomHandle | null = null;
  let toastCleanups: Array<() => void> = [];

  const teardownCtx = () => {
    for (const c of ctxCleanups) c();
    ctxCleanups = [];
    for (const i of ctxItems) i.destroy();
    ctxItems = [];
    ctxHandle?.destroy();
    ctxHandle = null;
    ctxSlot.replaceChildren();
    ctxKey = '';
  };

  const teardownIngest = () => {
    ingestHandle?.destroy();
    ingestHandle = null;
    ingestSlot.replaceChildren();
  };

  const teardownMediaPicker = () => {
    mediaPicker?.destroy();
    mediaPicker = null;
    mediaSlot.replaceChildren();
  };

  const teardownDrawer = () => {
    projectDrawer?.destroy();
    projectDrawer = null;
    drawerSessionId = null;
    drawerSlot.replaceChildren();
  };

  const teardownToast = () => {
    for (const c of toastCleanups) c();
    toastCleanups = [];
    toastHandle?.destroy();
    toastHandle = null;
    toastSlot.replaceChildren();
  };

  const sync = () => {
    const s = machine.getState();
    const activeTab = selectActiveTab(s);
    const selectedStyleId = media.views.ui().selectedStyleId;

    // 1. Project context menu
    if (!s.contextMenu) {
      if (ctxHandle) teardownCtx();
    } else {
      const nextKey = `${s.contextMenu.project.path}:${s.contextMenu.x}:${s.contextMenu.y}:${s.contextMenu.project.isArchived ? 1 : 0}`;
      if (nextKey !== ctxKey) {
        teardownCtx();
        ctxKey = nextKey;
        const cm = s.contextMenu;
        ctxHandle = createDesktopContextMenu({ leftPx: cm.x, topPx: cm.y });
        const menuEl = ctxHandle.nodes.menu as HTMLDivElement;
        const scrimEl = ctxHandle.nodes.scrim as HTMLDivElement;

        const onScrimDown = () => desktop.in.contextMenuClosed();
        scrimEl.addEventListener('mousedown', onScrimDown);
        ctxCleanups.push(() => scrimEl.removeEventListener('mousedown', onScrimDown));

        const onMenuKey = (e: KeyboardEvent) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            desktop.in.contextMenuClosed();
          }
        };
        menuEl.addEventListener('keydown', onMenuKey);
        ctxCleanups.push(() => menuEl.removeEventListener('keydown', onMenuKey));

        const addRow = (label: string, onClick: () => void, danger = false) => {
          const row = createDesktopContextMenuRow({ label, danger });
          const u = row.onSignal?.('clicked', onClick);
          if (u) ctxCleanups.push(u);
          ctxItems.push(row);
          menuEl.appendChild(row.root);
        };
        const addDivider = () => {
          const div = createDesktopContextMenuDivider();
          ctxItems.push(div);
          menuEl.appendChild(div.root);
        };

        if (cm.project.isArchived) {
          addRow('Restore to Projects', () =>
            desktop.in.restoreProjectRequested({
              queueKey: 'gallery',
              kind: 'restore',
              project: cm.project,
              path: cm.project.path,
              title: cm.project.title,
            }),
          );
          addRow('Reveal in Finder', () => {
            desktop.in.contextMenuClosed();
            desktop.in.revealInFinderRequested({
              queueKey: 'gallery',
              kind: 'revealInFinder',
              path: cm.project.path,
            });
          });
          addDivider();
          addRow(
            'Delete Permanently',
            () =>
              desktop.in.deleteProjectPermanentRequested({
                queueKey: 'gallery',
                kind: 'deletePermanent',
                project: cm.project,
                path: cm.project.path,
                title: cm.project.title,
              }),
            true,
          );
        } else {
          addRow('Open', () => {
            desktop.in.contextMenuClosed();
            desktop.in.projectOpenRequested({ path: cm.project.path });
          });
          addRow('Reveal in Finder', () => {
            desktop.in.contextMenuClosed();
            desktop.in.revealInFinderRequested({
              queueKey: 'gallery',
              kind: 'revealInFinder',
              path: cm.project.path,
            });
          });
          addDivider();
          addRow('Archive', () =>
            desktop.in.archiveProjectRequested({
              queueKey: 'gallery',
              kind: 'archive',
              project: cm.project,
              path: cm.project.path,
              title: cm.project.title,
            }),
          );
          addRow(
            'Delete Permanently',
            () =>
              desktop.in.deleteProjectPermanentRequested({
                queueKey: 'gallery',
                kind: 'deletePermanent',
                project: cm.project,
                path: cm.project.path,
                title: cm.project.title,
              }),
            true,
          );
        }

        ctxSlot.replaceChildren(ctxHandle.root);
        queueMicrotask(() => menuEl.focus());
      }
    }

    // 2. Centered media ingest modal
    if (s.ingestingMedia && !s.pendingMedia && (!activeTab || !activeTab.isBlank)) {
      if (!ingestHandle) {
        ingestHandle = createDesktopIngestModal({ title: `Reading ${s.ingestingMedia.label}…` });
        ingestSlot.replaceChildren(ingestHandle.root);
      } else {
        ingestHandle.update({ title: `Reading ${s.ingestingMedia.label}…` });
      }
    } else if (ingestHandle) {
      teardownIngest();
    }

    // 3. Media style picker / synthesis progress modal
    if (s.pendingMedia) {
      const pickerArgs = {
        pending: s.pendingMedia,
        selectedStyleId,
        busy: s.mediaBusy,
        synthesisProgress: s.synthesisProgress,
        onSelectStyle: (styleId: string) => media.in.pendingStyleSelected({ styleId }),
        onApplyStyle: (styleId: string) =>
          media.in.pendingStyleApplyRequested({ styleId, artDirection: null }),
        onBack: () => media.in.pendingMediaClosed(),
        onClose: () => media.in.pendingMediaClosed(),
      };
      if (!mediaPicker) {
        mediaPicker = mountMediaStylePickerModal(mediaSlot, pickerArgs);
      } else {
        mediaPicker.update(pickerArgs);
      }
    } else if (mediaPicker) {
      teardownMediaPicker();
    }

    // 4. Project Context Drawer
    if (s.projectDrawerOpen && activeTab) {
      const drawerArgs = {
        tab: activeTab,
        engines: buildRegistryForSession(s.customPluginsBySession, activeTab.sessionId).capabilities(),
        customPlugins: s.customPluginsBySession[activeTab.sessionId] ?? [],
        refreshToken: s.drawerRefreshToken,
        onStyleApplied: (updated: typeof activeTab) =>
          desktop.in.tabStyleApplied({ updated, sessionId: updated.sessionId }),
        onHistoryRestored: (snap: Record<string, unknown>) =>
          desktop.in.sessionMutated({
            tab: activeTab,
            sessionId: activeTab.sessionId,
            snapshot: snap as unknown as StudioSessionSnapshot,
            reason: 'restored',
          }),
        onPcHotReloaded: () => desktop.in.tabReloadRequested({ sessionId: activeTab.sessionId }),
        onNotify: (text: string) => desktop.in.noticeReported({ text }),
        onError: (text: string) => desktop.in.errorReported({ text }),
        onClose: () => desktop.in.projectDrawerToggled({ open: false }),
      };
      if (!projectDrawer || drawerSessionId !== activeTab.sessionId) {
        teardownDrawer();
        drawerSessionId = activeTab.sessionId;
        projectDrawer = mountProjectContextDrawer(drawerSlot, drawerArgs);
      } else {
        projectDrawer.update(drawerArgs);
      }
    } else if (projectDrawer) {
      teardownDrawer();
    }

    // 5. Export progress toast
    if (s.exportJob) {
      if (!toastHandle) {
        toastHandle = createDesktopExportProgressToast();
        const uReveal = toastHandle.onSignal?.('revealClicked', () => {
          const p = machine.getState().exportJob?.path;
          if (p) {
            desktop.in.revealInFinderRequested({
              queueKey: 'gallery',
              kind: 'revealInFinder',
              path: p,
            });
          }
        });
        const uDismiss = toastHandle.onSignal?.('dismissClicked', () =>
          desktop.in.exportJobDismissed(),
        );
        if (uReveal) toastCleanups.push(uReveal);
        if (uDismiss) toastCleanups.push(uDismiss);
        toastSlot.replaceChildren(toastHandle.root);
      }
      const job = s.exportJob;
      toastHandle.update({
        filename: job.filename ?? 'Export',
        pctText: `${Math.round(Math.max(0, Math.min(1, job.progress)) * 100)}%`,
        message: job.message,
        isDone: job.phase === 'done',
        isError: job.phase === 'error',
        showReveal: job.phase === 'done' && Boolean(job.path),
      });
      const fill = toastHandle.nodes.fill as HTMLDivElement;
      fill.style.width = `${Math.round(Math.max(0.03, Math.min(1, job.progress)) * 100)}%`;
    } else if (toastHandle) {
      teardownToast();
    }
  };

  sync();

  return {
    sync,
    destroy() {
      teardownCtx();
      teardownIngest();
      teardownMediaPicker();
      teardownDrawer();
      teardownToast();
      hostEl.replaceChildren();
    },
  };
}
