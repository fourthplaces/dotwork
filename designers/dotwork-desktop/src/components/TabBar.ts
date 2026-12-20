// Zero-React Desktop TabBar mounted on compiled Paperclip `desktop-shell.pc.dom.ts`.

import {
  createDesktopDocTabItem,
  createDesktopTabStrip,
  type PcDomHandle,
} from '@dotwork/ui/metal';
import type { DesktopMachineHandle } from '../machine/desktopRuntime.ts';
import { selectActiveTab, selectExportRunning } from '../machine/state.ts';

export function mountTabBar(
  hostEl: HTMLElement,
  machine: DesktopMachineHandle,
): { sync(): void; destroy(): void } {
  const { desktop } = machine;
  const strip = createDesktopTabStrip();
  const tabsHost = strip.nodes.tabsHost as HTMLDivElement;
  const homeBtn = strip.nodes.homeBtn as HTMLButtonElement;
  const exportBtn = strip.nodes.exportBtn as HTMLButtonElement;

  const cleanups: Array<() => void> = [];
  const docTabs = new Map<string, { handle: PcDomHandle; unsubs: Array<() => void> }>();

  const onSig = (name: string, fn: () => void) => {
    const u = strip.onSignal?.(name, fn);
    if (u) cleanups.push(u);
  };
  onSig('homeClicked', () => desktop.in.tabSelected({ tabId: 'home' }));
  onSig('addClicked', () => {
    const count = machine.getState().projects.length;
    desktop.in.projectCreateRequested({ title: `Untitled ${count + 1}`, starter: 'blank' });
  });
  onSig('exportClicked', () => desktop.in.exportPopoverToggled({ open: null }));

  hostEl.replaceChildren(strip.root);

  const sync = () => {
    const s = machine.getState();
    const activeTab = selectActiveTab(s);
    const exportRunning = selectExportRunning(s);

    homeBtn.style.background = s.activeTabId === 'home' ? 'var(--dw-bg)' : '';
    homeBtn.style.color = s.activeTabId === 'home' ? 'var(--dw-ink)' : '';
    exportBtn.setAttribute('aria-expanded', String(s.exportOpen));

    strip.update({
      showExport: Boolean(activeTab && exportRunning),
      exportOpen: s.exportOpen,
      exportPctText: `${Math.round((s.exportJob?.progress ?? 0) * 100)}%`,
    });

    const seen = new Set<string>();
    for (const tab of s.tabs) {
      seen.add(tab.sessionId);
      const isDirty = Boolean(s.dirtyByTab[tab.sessionId]);
      const isActive = s.activeTabId === tab.sessionId;
      const props = {
        title: tab.title,
        active: isActive,
        dirty: isDirty,
        closeTitle: isDirty
          ? 'Unsaved changes (⌘S to save) · Click to close (⌘W)'
          : 'Close Tab (⌘W)',
        closeAria: `Close ${tab.title}`,
      };
      const existing = docTabs.get(tab.sessionId);
      if (existing) {
        existing.handle.update(props);
        existing.handle.root.setAttribute('aria-selected', String(isActive));
      } else {
        const handle = createDesktopDocTabItem(props);
        handle.root.setAttribute('aria-selected', String(isActive));
        const sid = tab.sessionId;
        const unsubs: Array<() => void> = [];
        const closeBtn = handle.nodes.closeBtn;
        const stopClose = (e: Event) => e.stopPropagation();
        closeBtn?.addEventListener('click', stopClose);
        unsubs.push(() => closeBtn?.removeEventListener('click', stopClose));
        const u1 = handle.onSignal?.('selected', () => desktop.in.tabSelected({ tabId: sid }));
        const u2 = handle.onSignal?.('closeClicked', () =>
          desktop.in.tabCloseRequested({ sessionId: sid }),
        );
        if (u1) unsubs.push(u1);
        if (u2) unsubs.push(u2);
        docTabs.set(sid, { handle, unsubs });
        tabsHost.appendChild(handle.root);
      }
    }
    for (const [sid, entry] of docTabs) {
      if (!seen.has(sid)) {
        for (const u of entry.unsubs) u();
        entry.handle.destroy();
        docTabs.delete(sid);
      }
    }
  };

  sync();

  return {
    sync,
    destroy() {
      for (const c of cleanups) c();
      for (const entry of docTabs.values()) {
        for (const u of entry.unsubs) u();
        entry.handle.destroy();
      }
      docTabs.clear();
      strip.destroy();
    },
  };
}
