// Pure zero-React Wall-25b stage overlay widgets (Canvas Context Menu + Dock Trays).
// Strictly UI rendering — zero `.machine` / `@dotwork/studio` imports, zero sidecars.

export interface StageContextMenuItem {
  readonly kind: 'item';
  readonly label: string;
  readonly testId: string;
  readonly shortcut?: string;
  readonly danger?: boolean;
  readonly onClick: () => void;
}

export interface StageContextMenuDivider {
  readonly kind: 'divider';
}

export type StageContextMenuEntry = StageContextMenuItem | StageContextMenuDivider;

export interface StageContextMenuSpec {
  readonly x: number;
  readonly y: number;
  readonly items: readonly StageContextMenuEntry[];
  readonly onClose: () => void;
}

export function renderStageContextMenu(hostEl: HTMLElement, spec: StageContextMenuSpec): void {
  const frag = document.createDocumentFragment();
  const scrim = document.createElement('div');
  scrim.style.cssText = 'position:fixed;inset:0;z-index:59;pointer-events:auto;';
  const dismissScrim = (e: Event) => {
    e.preventDefault();
    e.stopPropagation();
    spec.onClose();
  };
  scrim.addEventListener('pointerdown', dismissScrim);
  scrim.addEventListener('mousedown', dismissScrim);
  scrim.addEventListener('click', dismissScrim);
  scrim.addEventListener('contextmenu', dismissScrim);
  frag.appendChild(scrim);

  const menu = document.createElement('div');
  menu.className = 'dw-popover-surface';
  menu.setAttribute('role', 'menu');
  menu.setAttribute('tabindex', '-1');
  menu.setAttribute('data-testid', 'canvas-context-menu');
  menu.style.cssText = `position:fixed;left:${spec.x}px;top:${spec.y}px;width:max-content;min-width:240px;max-width:340px;z-index:60;pointer-events:auto;outline:none;background:var(--dw-panel,#16181f);border:1px solid var(--dw-border,rgba(255,255,255,0.1));border-radius:10px;padding:4px;box-shadow:0 16px 40px rgba(0,0,0,0.45);display:flex;flex-direction:column;gap:2px;`;
  menu.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      spec.onClose();
    }
  });
  for (const evName of ['pointerdown', 'pointerup', 'mousedown', 'click', 'dblclick']) {
    menu.addEventListener(evName, (e) => e.stopPropagation());
  }

  for (const entry of spec.items) {
    if (entry.kind === 'divider') {
      const div = document.createElement('div');
      div.style.cssText = 'height:1px;background:var(--dw-border,rgba(255,255,255,0.08));margin:3px 0;';
      menu.appendChild(div);
      continue;
    }
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.setAttribute('role', 'menuitem');
    btn.setAttribute('data-testid', entry.testId);
    btn.style.cssText = `display:flex;align-items:center;justify-content:space-between;gap:12px;width:100%;padding:6px 10px;border:none;border-radius:6px;background:transparent;color:${entry.danger ? 'var(--dw-danger,#f87171)' : 'var(--dw-ink,#f3f4f6)'};font-size:12px;cursor:pointer;text-align:left;`;
    const lbl = document.createElement('span');
    lbl.textContent = entry.label;
    btn.appendChild(lbl);
    if (entry.shortcut) {
      const meta = document.createElement('span');
      meta.textContent = entry.shortcut;
      meta.style.cssText = 'font-size:10px;opacity:0.65;font-family:var(--dw-font-mono,monospace);';
      btn.appendChild(meta);
    }
    btn.addEventListener('click', () => {
      entry.onClick();
      spec.onClose();
    });
    menu.appendChild(btn);
  }

  frag.appendChild(menu);
  hostEl.replaceChildren(frag);
  menu.focus();
}

export interface StageDockProgressSpec {
  readonly label: string;
  readonly stepIndex: number;
  readonly totalSteps: number;
  readonly targetId: string;
  readonly detail?: string | null;
  readonly fraction: number;
  readonly onDismiss: () => void;
}

export interface StageDockProposalItem {
  readonly id: string;
  readonly label: string;
  readonly rationale?: string | null;
  readonly active: boolean;
  readonly onHover: () => void;
  readonly onClick: () => void;
  readonly onDismiss: () => void;
}

export interface StageDockTraysSpec {
  readonly progress?: StageDockProgressSpec | null;
  readonly proposals: readonly StageDockProposalItem[];
  readonly showKeep: boolean;
  readonly onKeep?: () => void;
  readonly onDismissAll?: () => void;
}

export function renderStageDockTrays(hostEl: HTMLElement, spec: StageDockTraysSpec): void {
  if (!spec.progress && spec.proposals.length === 0) {
    if (hostEl.childNodes.length > 0) hostEl.replaceChildren();
    return;
  }

  const stack = document.createElement('div');
  stack.className = 'dw-dock-tray-stack';

  if (spec.progress) {
    const p = spec.progress;
    const tray = document.createElement('div');
    tray.className = 'dw-dock-tray dw-dock-tray--progress';
    tray.setAttribute('data-testid', 'live-pipeline-progress');
    tray.setAttribute('role', 'status');
    tray.setAttribute('aria-live', 'polite');

    const head = document.createElement('div');
    head.className = 'dw-dock-progress-head';
    const title = document.createElement('span');
    title.className = 'dw-dock-progress-title';
    title.textContent =
      p.label +
      (p.totalSteps > 1 ? ` (${Math.min(p.stepIndex + 1, p.totalSteps)}/${p.totalSteps})` : '');
    const meta = document.createElement('span');
    meta.className = 'dw-dock-progress-meta';
    const tid = document.createElement('span');
    tid.textContent = p.targetId;
    const dismissBtn = document.createElement('button');
    dismissBtn.type = 'button';
    dismissBtn.className = 'dw-staging-dismiss';
    dismissBtn.setAttribute('aria-label', 'Dismiss pipeline progress');
    dismissBtn.textContent = '✕';
    dismissBtn.addEventListener('click', p.onDismiss);
    meta.append(tid, dismissBtn);
    head.append(title, meta);
    tray.appendChild(head);

    if (p.detail) {
      const det = document.createElement('div');
      det.className = 'dw-dock-progress-detail';
      det.textContent = p.detail;
      tray.appendChild(det);
    }

    const track = document.createElement('div');
    track.className = 'dw-dock-progress-track';
    const fill = document.createElement('div');
    fill.className = 'dw-dock-progress-fill';
    fill.style.width = `${Math.round(Math.max(0, Math.min(1, p.fraction)) * 100)}%`;
    fill.style.background = p.fraction >= 1 ? '#6ee7b7' : '#7dd3fc';
    track.appendChild(fill);
    tray.appendChild(track);
    stack.appendChild(tray);
  }

  if (spec.proposals.length > 0) {
    const tray = document.createElement('div');
    tray.className = 'dw-dock-tray dw-staging-tray';
    tray.setAttribute('role', 'region');
    tray.setAttribute('aria-label', 'AI proposed variations');

    const lbl = document.createElement('span');
    lbl.className = 'dw-staging-label';
    lbl.textContent = 'AI Variations';
    tray.appendChild(lbl);

    const chips = document.createElement('div');
    chips.className = 'dw-staging-chips';
    spec.proposals.forEach((prop, idx) => {
      const wrap = document.createElement('span');
      wrap.style.cssText = 'display:inline-flex;align-items:center;gap:2px;';

      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `dw-staging-chip${prop.active ? ' dw-staging-chip--active' : ''}`;
      btn.title = prop.rationale || prop.label;
      btn.textContent = `${idx + 1}. ${prop.label}`;
      btn.addEventListener('mouseenter', prop.onHover);
      btn.addEventListener('click', prop.onClick);

      const delBtn = document.createElement('button');
      delBtn.type = 'button';
      delBtn.className = 'dw-staging-dismiss';
      delBtn.title = `Dismiss "${prop.label}" (logged to taste feed)`;
      delBtn.setAttribute('aria-label', `Dismiss ${prop.label}`);
      delBtn.textContent = '×';
      delBtn.addEventListener('click', prop.onDismiss);

      wrap.append(btn, delBtn);
      chips.appendChild(wrap);
    });
    tray.appendChild(chips);

    if (spec.showKeep && spec.onKeep) {
      const keepBtn = document.createElement('button');
      keepBtn.type = 'button';
      keepBtn.className = 'dw-staging-apply';
      keepBtn.textContent = 'Keep';
      keepBtn.addEventListener('click', spec.onKeep);
      tray.appendChild(keepBtn);
    }

    if (spec.onDismissAll) {
      const dismissAll = document.createElement('button');
      dismissAll.type = 'button';
      dismissAll.className = 'dw-staging-dismiss';
      dismissAll.title = 'Dismiss proposed variations';
      dismissAll.setAttribute('aria-label', 'Dismiss proposed variations');
      dismissAll.textContent = '×';
      dismissAll.addEventListener('click', spec.onDismissAll);
      tray.appendChild(dismissAll);
    }
    stack.appendChild(tray);
  }

  hostEl.replaceChildren(stack);
}
