// Zero-React Desktop ExportPopover mounted on compiled Paperclip `desktop-shell.pc.dom.ts`.

import {
  createDesktopExportGroup,
  createDesktopExportPopover,
  createDesktopFormatChip,
  createDesktopMiniPill,
  type PcDomHandle,
} from '@dotwork/ui/metal';
import type { DesktopMachineHandle } from '../machine/desktopRuntime.ts';
import { selectActiveTab, selectExportRunning } from '../machine/state.ts';
import { EXPORT_FORMATS } from '../machine/types.ts';

const GROUPS = ['Portable', 'Motion', 'Still'] as const;
const DURATIONS = [2, 3, 4, 6] as const;
const FPS_LIST = [15, 24, 30, 60] as const;
const LOOP_KINDS = [
  ['crossfade', 'Seamless'],
  ['ping-pong', 'Ping-Pong'],
  ['native', 'Native'],
] as const;

export function mountExportPopover(
  hostEl: HTMLElement,
  machine: DesktopMachineHandle,
): { sync(): void; destroy(): void } {
  const { desktop } = machine;
  let popover: PcDomHandle | null = null;
  let cleanups: Array<() => void> = [];
  let childHandles: PcDomHandle[] = [];
  const fmtChips = new Map<string, PcDomHandle>();
  const durPills = new Map<number, PcDomHandle>();
  const fpsPills = new Map<number, PcDomHandle>();
  const loopPills = new Map<string, PcDomHandle>();

  const teardown = () => {
    for (const c of cleanups) c();
    cleanups = [];
    for (const h of childHandles) h.destroy();
    childHandles = [];
    fmtChips.clear();
    durPills.clear();
    fpsPills.clear();
    loopPills.clear();
    popover?.destroy();
    popover = null;
    hostEl.replaceChildren();
  };

  const mount = () => {
    popover = createDesktopExportPopover();
    const card = popover.nodes.card as HTMLDivElement;
    const stopProp = (e: Event) => e.stopPropagation();
    card.addEventListener('click', stopProp);
    cleanups.push(() => card.removeEventListener('click', stopProp));

    const onSig = (name: string, fn: () => void) => {
      const u = popover?.onSignal?.(name, fn);
      if (u) cleanups.push(u);
    };
    onSig('backdropClicked', () => desktop.in.exportPopoverToggled({ open: false }));
    onSig('loopToggled', () => {
      const form = machine.getState().exportForm;
      desktop.in.exportFormUpdated({ patch: { ...form, loopEnabled: !form.loopEnabled } });
    });
    onSig('controlsToggled', () => {
      const form = machine.getState().exportForm;
      desktop.in.exportFormUpdated({ patch: { ...form, includeControls: !form.includeControls } });
    });
    onSig('runClicked', () => {
      if (!selectExportRunning(machine.getState())) desktop.in.exportRunRequested();
    });

    const groupsHost = popover.nodes.groupsHost as HTMLDivElement;
    for (const groupName of GROUPS) {
      const grp = createDesktopExportGroup({ label: groupName });
      const grid = grp.nodes.grid as HTMLDivElement;
      for (const fmt of EXPORT_FORMATS.filter((f) => f.group === groupName)) {
        const chip = createDesktopFormatChip({ label: fmt.label, titleText: fmt.hint });
        const u = chip.onSignal?.('clicked', () => {
          const form = machine.getState().exportForm;
          desktop.in.exportFormUpdated({ patch: { ...form, format: fmt.id } });
        });
        if (u) cleanups.push(u);
        grid.appendChild(chip.root);
        childHandles.push(chip);
        fmtChips.set(fmt.id, chip);
      }
      groupsHost.appendChild(grp.root);
      childHandles.push(grp);
    }

    const durHost = popover.nodes.durPills as HTMLDivElement;
    for (const sec of DURATIONS) {
      const pill = createDesktopMiniPill({ label: `${sec}s` });
      const u = pill.onSignal?.('clicked', () => {
        const form = machine.getState().exportForm;
        desktop.in.exportFormUpdated({ patch: { ...form, duration: sec } });
      });
      if (u) cleanups.push(u);
      durHost.appendChild(pill.root);
      childHandles.push(pill);
      durPills.set(sec, pill);
    }

    const fpsHost = popover.nodes.fpsPills as HTMLDivElement;
    for (const fps of FPS_LIST) {
      const pill = createDesktopMiniPill({ label: String(fps) });
      const u = pill.onSignal?.('clicked', () => {
        const form = machine.getState().exportForm;
        desktop.in.exportFormUpdated({ patch: { ...form, fps } });
      });
      if (u) cleanups.push(u);
      fpsHost.appendChild(pill.root);
      childHandles.push(pill);
      fpsPills.set(fps, pill);
    }

    const loopHost = popover.nodes.loopKindPills as HTMLDivElement;
    for (const [id, lbl] of LOOP_KINDS) {
      const pill = createDesktopMiniPill({ label: lbl });
      const u = pill.onSignal?.('clicked', () => {
        const form = machine.getState().exportForm;
        desktop.in.exportFormUpdated({ patch: { ...form, loopKind: id } });
      });
      if (u) cleanups.push(u);
      loopHost.appendChild(pill.root);
      childHandles.push(pill);
      loopPills.set(id, pill);
    }

    const slider = popover.nodes.glyphSlider as HTMLInputElement;
    const onSlider = () => {
      const form = machine.getState().exportForm;
      desktop.in.exportFormUpdated({ patch: { ...form, glyphThreshold: Number(slider.value) } });
    };
    slider.addEventListener('input', onSlider);
    cleanups.push(() => slider.removeEventListener('input', onSlider));

    hostEl.replaceChildren(popover.root);
  };

  const sync = () => {
    const s = machine.getState();
    const activeTab = selectActiveTab(s);
    if (!s.exportOpen || !activeTab) {
      if (popover) teardown();
      return;
    }
    if (!popover) mount();
    if (!popover) return;

    const form = s.exportForm;
    const exportRunning = selectExportRunning(s);
    const activeFmt = EXPORT_FORMATS.find((f) => f.id === form.format);
    const isMotion =
      form.format === 'mov' ||
      form.format === 'mp4' ||
      form.format === 'gif' ||
      form.format === 'sprite-sheet';

    popover.update({
      tabTitle: activeTab.title,
      hintText: activeFmt?.hint ?? '',
      runLabel: exportRunning ? 'Export in progress…' : `Export ${activeFmt?.label ?? ''}`,
      showMotionOpts: isMotion,
      loopEnabled: form.loopEnabled,
      showHtmlOpts: form.format === 'portable-html',
      includeControls: form.includeControls,
      showGlyphOpts: form.format === 'svg-glyph',
      running: exportRunning,
    });

    (popover.nodes.loopToggle as HTMLButtonElement).setAttribute(
      'aria-checked',
      String(form.loopEnabled),
    );
    (popover.nodes.ctrlToggle as HTMLButtonElement).setAttribute(
      'aria-checked',
      String(form.includeControls),
    );
    (popover.nodes.goBtn as HTMLButtonElement).disabled = exportRunning;
    const slider = popover.nodes.glyphSlider as HTMLInputElement;
    if (document.activeElement !== slider) slider.value = String(form.glyphThreshold);

    for (const [id, chip] of fmtChips) chip.update({ active: form.format === id });
    for (const [sec, pill] of durPills) pill.update({ active: form.duration === sec });
    for (const [fps, pill] of fpsPills) pill.update({ active: form.fps === fps });
    for (const [id, pill] of loopPills) pill.update({ active: form.loopKind === id });
  };

  sync();

  return {
    sync,
    destroy: teardown,
  };
}
