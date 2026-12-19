// Pure, zero-React Wall-25b DOM chrome widgets:
// 1. Pointer-capture panel resize grip (`@dotwork/ui/PanelResizeGrip`)
// 2. Nested `.pcm` panel host slot (`@dotwork/ui/NestedPanelSlot`)
// 3. Delegated Layer Tree interactions (`@dotwork/ui/LayerTreeInteractions`: right-click context menu,
//    drag-to-reorder `before`/`inside`/`after`, Shift-click modifier tracking, and scroll-into-view).

export function createPanelResizeGripExtern(
  side: 'left' | 'right',
  getHandlers: () => {
    width: number;
    minWidth?: number;
    maxWidth?: number;
    onResize?: (nextWidth: number) => void;
  },
) {
  return () => {
    const grip = document.createElement('div');
    grip.setAttribute('role', 'separator');
    grip.setAttribute('aria-orientation', 'vertical');
    grip.setAttribute('aria-label', side === 'left' ? 'Resize left panel' : 'Resize right panel');
    grip.setAttribute('data-testid', `panel-resize-${side}`);
    Object.assign(grip.style, {
      position: 'absolute',
      top: '0',
      bottom: '0',
      [side === 'left' ? 'right' : 'left']: '-3px',
      width: '6px',
      cursor: 'col-resize',
      zIndex: '20',
      touchAction: 'none',
    });

    let activePointerId: number | null = null;
    let startX = 0;
    let startWidth = 252;

    const onPointerDown = (e: PointerEvent) => {
      const h = getHandlers();
      if (!h.onResize) return;
      e.preventDefault();
      e.stopPropagation();
      activePointerId = e.pointerId;
      startX = e.clientX;
      startWidth = h.width;
      grip.setPointerCapture(e.pointerId);
    };

    const onPointerMove = (e: PointerEvent) => {
      if (activePointerId !== e.pointerId) return;
      const h = getHandlers();
      if (!h.onResize) return;
      const dx = e.clientX - startX;
      const delta = side === 'left' ? dx : -dx;
      const minW = h.minWidth ?? 200;
      const maxW = h.maxWidth ?? 520;
      const next = Math.max(minW, Math.min(maxW, Math.round(startWidth + delta)));
      h.onResize(next);
    };

    const onPointerUp = (e: PointerEvent) => {
      if (activePointerId !== e.pointerId) return;
      activePointerId = null;
      if (grip.hasPointerCapture(e.pointerId)) {
        grip.releasePointerCapture(e.pointerId);
      }
    };

    grip.addEventListener('pointerdown', onPointerDown);
    grip.addEventListener('pointermove', onPointerMove);
    grip.addEventListener('pointerup', onPointerUp);
    grip.addEventListener('pointercancel', onPointerUp);

    return {
      root: grip,
      update() {},
      destroy() {
        grip.removeEventListener('pointerdown', onPointerDown);
        grip.removeEventListener('pointermove', onPointerMove);
        grip.removeEventListener('pointerup', onPointerUp);
        grip.removeEventListener('pointercancel', onPointerUp);
        grip.remove();
      },
    };
  };
}

export function createNestedMountExtern(
  mountChild: (hostEl: HTMLElement) => { destroy(): void } | null,
) {
  return (initialVisible: unknown) => {
    const host = document.createElement('div');
    Object.assign(host.style, {
      flex: '1',
      minHeight: '0',
      display: initialVisible ? 'flex' : 'none',
      flexDirection: 'column',
      overflow: 'hidden',
    });
    let mounted: { destroy(): void } | null = null;
    const syncMount = (visible: boolean) => {
      host.style.display = visible ? 'flex' : 'none';
      if (visible && !mounted) {
        mounted = mountChild(host);
      } else if (!visible && mounted) {
        mounted.destroy();
        mounted = null;
      }
    };
    syncMount(Boolean(initialVisible));
    return {
      root: host,
      update(nextVisible: unknown) {
        syncMount(Boolean(nextVisible));
      },
      destroy() {
        if (mounted) {
          mounted.destroy();
          mounted = null;
        }
        host.remove();
      },
    };
  };
}

export interface LayerTreeInteractionsHandlers {
  onContextMenu: (frameId: string, layerId: string, x: number, y: number) => void;
  onShiftSelect: (frameId: string, layerId: string) => void;
  onSlotFillAnchor: (instanceId: string, slotName: string, x: number, y: number) => void;
  onDragStart: (frameId: string, layerId: string, sourceId: string) => void;
  onDragOver: (frameId: string, targetId: string, position: 'before' | 'inside' | 'after') => void;
  onDragLeave: (targetId: string) => void;
  onDrop: (frameId: string, targetId: string) => void;
  onDragEnd: () => void;
}

export function createLayerTreeInteractionsExtern(
  getHandlers: () => LayerTreeInteractionsHandlers,
) {
  return (initialSelectedSig: unknown) => {
    const sentinel = document.createElement('span');
    sentinel.style.display = 'none';
    sentinel.setAttribute('aria-hidden', 'true');
    let attachedParent: HTMLElement | null = null;
    let lastSelectedSig = String(initialSelectedSig ?? '');
    let draggedMeta: { frameId: string; layerId: string; sourceId: string } | null = null;

    const findRow = (target: EventTarget | null): HTMLElement | null => {
      if (!(target instanceof Element)) return null;
      return target.closest('[data-layer-id]') as HTMLElement | null;
    };

    const onContextMenu = (e: MouseEvent) => {
      const row = findRow(e.target);
      if (!row) return;
      const frameId = row.getAttribute('data-frame-id') ?? '';
      const layerId = row.getAttribute('data-layer-id') ?? '';
      if (!layerId) return;
      e.preventDefault();
      e.stopPropagation();
      const x = Math.max(8, Math.min(e.clientX, window.innerWidth - 220));
      const y = Math.max(8, Math.min(e.clientY, window.innerHeight - 260));
      getHandlers().onContextMenu(frameId, layerId, x, y);
    };

    const onClickCapture = (e: MouseEvent) => {
      const target = e.target instanceof Element ? e.target : null;
      const fillBtn = target?.closest('[data-slot-fill-instance]') as HTMLElement | null;
      if (fillBtn) {
        const instanceId = fillBtn.getAttribute('data-slot-fill-instance') ?? '';
        const slotName = fillBtn.getAttribute('data-slot-fill-name') ?? '';
        if (instanceId && slotName) {
          e.stopPropagation();
          const rect = fillBtn.getBoundingClientRect();
          const x = Math.min(rect.right + 6, window.innerWidth - 210);
          const y = Math.min(rect.top, window.innerHeight - 240);
          getHandlers().onSlotFillAnchor(instanceId, slotName, x, y);
        }
        return;
      }
      if (!e.shiftKey) return;
      const row = findRow(e.target);
      if (!row) return;
      const frameId = row.getAttribute('data-frame-id') ?? '';
      const layerId = row.getAttribute('data-layer-id') ?? '';
      if (!layerId) return;
      e.stopPropagation();
      e.preventDefault();
      getHandlers().onShiftSelect(frameId, layerId);
    };

    const onDragStart = (e: DragEvent) => {
      const row = findRow(e.target);
      if (!row || row.getAttribute('data-can-drag') !== 'true') return;
      const frameId = row.getAttribute('data-frame-id') ?? '';
      const layerId = row.getAttribute('data-layer-id') ?? '';
      const sourceId = row.getAttribute('data-source-id') ?? layerId;
      if (!layerId) return;
      draggedMeta = { frameId, layerId, sourceId };
      if (e.dataTransfer) {
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', sourceId);
      }
      getHandlers().onDragStart(frameId, layerId, sourceId);
    };

    const onDragOver = (e: DragEvent) => {
      if (!draggedMeta) return;
      const row = findRow(e.target);
      if (!row) return;
      const frameId = row.getAttribute('data-frame-id') ?? '';
      const targetId = row.getAttribute('data-layer-id') ?? '';
      const kind = row.getAttribute('data-layer-kind') ?? '';
      if (!targetId || frameId !== draggedMeta.frameId || targetId === draggedMeta.layerId) return;
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
      const rect = row.getBoundingClientRect();
      const relY = rect.height > 0 ? (e.clientY - rect.top) / rect.height : 0.5;
      const canInside =
        kind === 'insert' || kind === 'element' || kind === 'entity' || kind === 'scene' || kind === 'component' || kind === 'slot';
      let position: 'before' | 'inside' | 'after';
      if (kind === 'insert') position = 'inside';
      else if (relY < 0.25) position = 'before';
      else if (relY > 0.75) position = 'after';
      else if (canInside) position = 'inside';
      else position = relY < 0.5 ? 'before' : 'after';
      getHandlers().onDragOver(frameId, targetId, position);
    };

    const onDragLeave = (e: DragEvent) => {
      if (!draggedMeta) return;
      const row = findRow(e.target);
      const targetId = row?.getAttribute('data-layer-id') ?? '';
      if (targetId) getHandlers().onDragLeave(targetId);
    };

    const onDrop = (e: DragEvent) => {
      if (!draggedMeta) return;
      const row = findRow(e.target);
      e.preventDefault();
      const frameId = row?.getAttribute('data-frame-id') ?? draggedMeta.frameId;
      const targetId = row?.getAttribute('data-layer-id') ?? '';
      draggedMeta = null;
      if (targetId) getHandlers().onDrop(frameId, targetId);
      else getHandlers().onDragEnd();
    };

    const onDragEnd = () => {
      draggedMeta = null;
      getHandlers().onDragEnd();
    };

    const ensureAttached = () => {
      const parent = sentinel.parentElement;
      if (!parent || parent === attachedParent) return;
      if (attachedParent) detach();
      attachedParent = parent;
      parent.addEventListener('contextmenu', onContextMenu);
      parent.addEventListener('click', onClickCapture, true);
      parent.addEventListener('dragstart', onDragStart);
      parent.addEventListener('dragover', onDragOver);
      parent.addEventListener('dragleave', onDragLeave);
      parent.addEventListener('drop', onDrop);
      parent.addEventListener('dragend', onDragEnd);
    };

    const detach = () => {
      if (!attachedParent) return;
      attachedParent.removeEventListener('contextmenu', onContextMenu);
      attachedParent.removeEventListener('click', onClickCapture, true);
      attachedParent.removeEventListener('dragstart', onDragStart);
      attachedParent.removeEventListener('dragover', onDragOver);
      attachedParent.removeEventListener('dragleave', onDragLeave);
      attachedParent.removeEventListener('drop', onDrop);
      attachedParent.removeEventListener('dragend', onDragEnd);
      attachedParent = null;
    };

    const focusVisibleRenameInput = () => {
      if (!attachedParent) return;
      const inputs = attachedParent.querySelectorAll<HTMLInputElement>('input[type="text"]');
      for (const inp of inputs) {
        if (inp.offsetParent !== null) {
          if (document.activeElement !== inp) {
            inp.focus();
            inp.select();
          }
          break;
        }
      }
    };

    const scrollSelected = () => {
      if (!attachedParent) return;
      const selected = attachedParent.querySelector('[aria-selected="true"]');
      if (selected instanceof HTMLElement) {
        selected.scrollIntoView({ block: 'nearest', behavior: 'instant' });
      }
      focusVisibleRenameInput();
    };

    queueMicrotask(() => {
      ensureAttached();
      if (lastSelectedSig) scrollSelected();
      else focusVisibleRenameInput();
    });

    return {
      root: sentinel,
      update(nextSig: unknown) {
        ensureAttached();
        const sig = String(nextSig ?? '');
        if (sig && sig !== lastSelectedSig) {
          lastSelectedSig = sig;
          if (typeof requestAnimationFrame === 'function') {
            requestAnimationFrame(scrollSelected);
          } else {
            scrollSelected();
          }
        } else if (typeof requestAnimationFrame === 'function') {
          requestAnimationFrame(focusVisibleRenameInput);
        }
      },
      destroy() {
        detach();
        sentinel.remove();
      },
    };
  };
}

/** Create a lightweight SVG icon button for collapsed panel reveal pills (pure zero-React DOM). */
export function createRevealIconButton(opts: {
  title: string;
  icon: 'home' | 'panelLeft' | 'panelRight';
  onClick: () => void;
}): HTMLButtonElement {
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'dw-icon-btn';
  btn.title = opts.title;
  btn.setAttribute('aria-label', opts.title);
  btn.addEventListener('click', opts.onClick);

  const svgNs = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(svgNs, 'svg');
  svg.setAttribute('width', '14');
  svg.setAttribute('height', '14');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.75');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');

  if (opts.icon === 'home') {
    const p1 = document.createElementNS(svgNs, 'path');
    p1.setAttribute('d', 'M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8');
    const p2 = document.createElementNS(svgNs, 'path');
    p2.setAttribute(
      'd',
      'M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
    );
    svg.appendChild(p1);
    svg.appendChild(p2);
  } else {
    const rect = document.createElementNS(svgNs, 'rect');
    rect.setAttribute('x', '3');
    rect.setAttribute('y', '3');
    rect.setAttribute('width', '18');
    rect.setAttribute('height', '18');
    rect.setAttribute('rx', '2');
    const path = document.createElementNS(svgNs, 'path');
    path.setAttribute('d', opts.icon === 'panelLeft' ? 'M9 3v18' : 'M15 3v18');
    svg.appendChild(rect);
    svg.appendChild(path);
  }
  btn.appendChild(svg);
  return btn;
}
