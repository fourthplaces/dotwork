// Zero-React Desktop GalleryView mounted on compiled Paperclip `desktop-shell.pc.dom.ts`.

import {
  createDesktopGalleryShell,
  createDesktopProjectCard,
  createDesktopStarterBtn,
  type PcDomHandle,
} from '@dotwork/ui/metal';
import type { DesktopMachineHandle } from '../machine/desktopRuntime.ts';
import {
  selectActiveProjects,
  selectArchivedProjects,
  selectFilteredProjects,
} from '../machine/state.ts';

export function mountGalleryView(
  hostEl: HTMLElement,
  machine: DesktopMachineHandle,
  isTauriEnv: boolean,
): { sync(): void; destroy(): void } {
  const { desktop, media } = machine;
  const shell = createDesktopGalleryShell();
  const root = shell.root as HTMLDivElement;
  const searchInp = shell.nodes.searchInput as HTMLInputElement;
  const startersHost = shell.nodes.startersHost as HTMLDivElement;
  const cardsGrid = shell.nodes.cardsGrid as HTMLDivElement;

  const cleanups: Array<() => void> = [];
  let starterHandles: Array<{ handle: PcDomHandle; unsub: () => void }> = [];
  let cardHandles: Array<{ handle: PcDomHandle; unsubs: Array<() => void> }> = [];
  let lastStartersSig = '';
  let lastCardsSig = '';

  const onSig = (name: string, fn: () => void) => {
    const u = shell.onSignal?.(name, fn);
    if (u) cleanups.push(u);
  };
  onSig('filterAllClicked', () => desktop.in.navFilterSelected({ filter: 'all' }));
  onSig('filterRecentsClicked', () => desktop.in.navFilterSelected({ filter: 'recents' }));
  onSig('filterLocalClicked', () => desktop.in.navFilterSelected({ filter: 'local' }));
  onSig('filterArchiveClicked', () => desktop.in.navFilterSelected({ filter: 'archive' }));
  onSig('fromMediaClicked', () => media.in.createFromMediaDialogRequested());
  onSig('openClicked', () => desktop.in.openFromDiskRequested());
  onSig('importClicked', () => desktop.in.importDotworkRequested());
  onSig('emptyArchiveClicked', () =>
    desktop.in.emptyArchiveRequested({ queueKey: 'gallery', kind: 'emptyArchive' }),
  );
  onSig('newProjectClicked', () => {
    const count = machine.getState().projects.length;
    desktop.in.projectCreateRequested({ title: `Untitled ${count + 1}`, starter: 'blank' });
  });

  const onSearchInput = () => desktop.in.searchChanged({ query: searchInp.value });
  searchInp.addEventListener('input', onSearchInput);
  cleanups.push(() => searchInp.removeEventListener('input', onSearchInput));

  const onDragOver = (e: DragEvent) => {
    e.preventDefault();
    desktop.in.dragStateChanged({ target: 'gallery', dragging: true });
  };
  const onDragLeave = (e: DragEvent) => {
    if (e.currentTarget === e.target) {
      desktop.in.dragStateChanged({ target: 'gallery', dragging: false });
    }
  };
  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    desktop.in.dragStateChanged({ target: 'gallery', dragging: false });
    if (isTauriEnv) return;
    const dropped = Array.from(e.dataTransfer?.files ?? []);
    if (dropped.length > 0) media.in.droppedMediaReceived({ files: dropped });
  };
  root.addEventListener('dragover', onDragOver);
  root.addEventListener('dragleave', onDragLeave);
  root.addEventListener('drop', onDrop);
  cleanups.push(() => {
    root.removeEventListener('dragover', onDragOver);
    root.removeEventListener('dragleave', onDragLeave);
    root.removeEventListener('drop', onDrop);
  });

  hostEl.replaceChildren(root);

  const clearStarters = () => {
    for (const s of starterHandles) {
      s.unsub();
      s.handle.destroy();
    }
    starterHandles = [];
  };

  const clearCards = () => {
    for (const c of cardHandles) {
      for (const u of c.unsubs) u();
      c.handle.destroy();
    }
    cardHandles = [];
  };

  const sync = () => {
    const s = machine.getState();
    const activeProjects = selectActiveProjects(s);
    const archivedProjects = selectArchivedProjects(s);
    const filteredProjects = selectFilteredProjects(s);
    const info = s.info;

    const heading =
      s.navFilter === 'recents'
        ? 'Recents'
        : s.navFilter === 'local'
          ? 'Local Folder'
          : s.navFilter === 'archive'
            ? 'Archive'
            : 'Projects';

    shell.update({
      heading,
      allCount: String(activeProjects.length),
      recentsCount: String(activeProjects.filter((p) => p.isRecent).length),
      localCount: String(activeProjects.filter((p) => p.isLocal).length),
      archiveCount: String(archivedProjects.length),
      engineMeta: info?.capabilities.vision.coremlAvailable ? 'CoreML' : 'Ready',
      engineTitle: info
        ? `WS: ${info.wsUrl}\nMCP: ${info.mcpUrl}\nVision: ${info.capabilities.vision.coremlAvailable ? 'CoreML' : info.capabilities.vision.provider}\nLLM: ${info.capabilities.designer.ready ? info.capabilities.designer.provider : 'Not configured'}`
        : '',
      emptyText:
        s.navFilter === 'archive'
          ? 'No archived projects. Right-click any project to archive it.'
          : 'No matching projects.',
      dragging: s.draggingOverGallery,
      filterAll: s.navFilter === 'all',
      filterRecents: s.navFilter === 'recents',
      filterLocal: s.navFilter === 'local',
      filterArchive: s.navFilter === 'archive',
      hasEngineInfo: Boolean(info),
      showEmptyArchive: s.navFilter === 'archive' && archivedProjects.length > 0,
      isEmpty: filteredProjects.length === 0,
    });

    if (document.activeElement !== searchInp && searchInp.value !== s.search) {
      searchInp.value = s.search;
    }

    const starters = info?.appStarters ?? [];
    const startersSig = starters.map((st) => `${st.id}:${st.shortLabel}`).join('|');
    if (startersSig !== lastStartersSig) {
      lastStartersSig = startersSig;
      clearStarters();
      startersHost.replaceChildren();
      for (const starter of starters) {
        const btn = createDesktopStarterBtn({
          label: starter.shortLabel,
          titleText: starter.description,
          testId: `gallery-starter-${starter.id}`,
        });
        const unsub =
          btn.onSignal?.('clicked', () => {
            const count = machine.getState().projects.length;
            desktop.in.projectCreateRequested({
              title: `${starter.categoryBadge} App ${count + 1}`,
              starter: starter.id,
            });
          }) ?? (() => {});
        startersHost.appendChild(btn.root);
        starterHandles.push({ handle: btn, unsub });
      }
    }

    const openPaths = new Set(s.tabs.map((t) => t.path));
    const cardsSig = filteredProjects
      .map((p) => `${p.path}:${p.title}:${p.displayDir}:${p.isArchived ? 1 : 0}:${openPaths.has(p.path) ? 1 : 0}:${p.previewDataUrl ? 1 : 0}`)
      .join('|');
    if (cardsSig !== lastCardsSig) {
      lastCardsSig = cardsSig;
      clearCards();
      cardsGrid.replaceChildren();
      for (const proj of filteredProjects) {
        const card = createDesktopProjectCard({
          title: proj.title,
          displayDir: proj.displayDir,
          previewUrl: proj.previewDataUrl ?? '',
          hasPreview: Boolean(proj.previewDataUrl),
          isOpen: openPaths.has(proj.path),
          archived: Boolean(proj.isArchived),
        });
        const unsubs: Array<() => void> = [];
        const uClick = card.onSignal?.('clicked', () => {
          if (!proj.isArchived) desktop.in.projectOpenRequested({ path: proj.path });
        });
        if (uClick) unsubs.push(uClick);
        const onCtx = (e: MouseEvent) => {
          e.preventDefault();
          const menuW = 210;
          const menuH = proj.isArchived ? 148 : 184;
          const x = Math.min(e.clientX, window.innerWidth - menuW - 12);
          const y = Math.min(e.clientY, window.innerHeight - menuH - 12);
          desktop.in.contextMenuOpened({
            menu: { project: proj, x: Math.max(8, x), y: Math.max(8, y) },
          });
        };
        const cardEl = card.root as HTMLElement;
        cardEl.addEventListener('contextmenu', onCtx);
        unsubs.push(() => cardEl.removeEventListener('contextmenu', onCtx));
        cardsGrid.appendChild(card.root);
        cardHandles.push({ handle: card, unsubs });
      }
    }
  };

  sync();

  return {
    sync,
    destroy() {
      for (const c of cleanups) c();
      clearStarters();
      clearCards();
      shell.destroy();
    },
  };
}
