// Pure, zero-React Wall-25b DOM Pin Overlay Layer widget (`@dotwork/ui/PinOverlay`).
// Renders world-space comment pins (`stage-pin-marker-*`), live activity badges,
// draft pin composer (`pin-context-chips`), and open pin thread popover (`stage-pin-popover-*`).
// Zero React, zero `.machine` imports, zero Studio state sidecars.

import type { PinOverlayData, StagePinItem } from '../models.ts';

export type MountPinThreadFn = (
  hostEl: Element,
  pin: StagePinItem,
) => {
  update?: (pin: StagePinItem) => void;
  destroy(): void;
};

export interface PinOverlayWidgetOptions {
  data: PinOverlayData;
  mountPinThread?: MountPinThreadFn;
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  styles?: Partial<CSSStyleDeclaration>,
  attrs?: Record<string, string>,
): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (styles) Object.assign(n.style, styles);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  }
  return n;
}

function pinScreenPos(
  pin: { x: number; y: number; worldX?: number; worldY?: number },
  data: PinOverlayData,
): { left: number; top: number } {
  const wx = typeof pin.worldX === 'number' ? pin.worldX : pin.x * data.stageSize.width;
  const wy = typeof pin.worldY === 'number' ? pin.worldY : pin.y * data.stageSize.height;
  return {
    left: data.transform.x + wx * data.transform.z,
    top: data.transform.y + wy * data.transform.z,
  };
}

export function createPinOverlayWidget(initial: PinOverlayWidgetOptions) {
  let opts = initial;
  let draftText = '';
  let activeThreadMount: { pinId: string; handle: { update?: (pin: StagePinItem) => void; destroy(): void }; container: HTMLDivElement } | null = null;

  const root = el('div', {
    position: 'absolute',
    inset: '0',
    pointerEvents: 'none',
    zIndex: '25',
  });

  const markersLayer = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none' });
  const draftLayer = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none' });
  const popoverLayer = el('div', { position: 'absolute', inset: '0', pointerEvents: 'none' });
  root.append(markersLayer, draftLayer, popoverLayer);

  const teardownThread = () => {
    if (activeThreadMount) {
      activeThreadMount.handle.destroy();
      activeThreadMount.container.remove();
      activeThreadMount = null;
    }
  };

  let hadPinsOrOverlay = false;

  const render = () => {
    const data = opts.data;
    const isEmpty =
      data.pins.length === 0 &&
      !data.draftPin &&
      !activeThreadMount;
    if (isEmpty && !hadPinsOrOverlay) return;
    if (isEmpty) {
      hadPinsOrOverlay = false;
      markersLayer.replaceChildren();
      draftLayer.replaceChildren();
      popoverLayer.replaceChildren();
      return;
    }
    hadPinsOrOverlay = true;

    // 1. Render pin markers
    const mFrag = document.createDocumentFragment();
    let activePin: StagePinItem | null = null;
    for (const pin of data.pins) {
      if (pin.active) activePin = pin;
      const pos = pinScreenPos(pin, data);
      const wrap = el('div', {
        position: 'absolute',
        left: `${pos.left}px`,
        top: `${pos.top}px`,
        transform: 'translate(-50%, -100%)',
        display: 'inline-flex',
        alignItems: 'center',
        gap: '5px',
        pointerEvents: 'auto',
      });

      const marker = el(
        'button',
        {
          minWidth: '24px',
          height: '24px',
          padding: '0 6px',
          borderRadius: '999px',
          border: `1.5px solid ${pin.active ? 'var(--dw-accent, #85aed1)' : 'var(--dw-border, rgba(255,255,255,0.22))'}`,
          background: pin.resolved
            ? 'var(--dw-bgWell, rgba(24,26,32,0.86))'
            : pin.active
              ? 'var(--dw-accent, #85aed1)'
              : 'var(--dw-bgPanel, #181a20)',
          color: pin.active && !pin.resolved ? 'var(--dw-bgCanvas, #0f1216)' : 'var(--dw-inkPrimary, #eef2f6)',
          fontSize: '11px',
          fontWeight: '700',
          cursor: 'pointer',
          boxShadow: '0 4px 14px rgba(0,0,0,0.35)',
        },
        {
          type: 'button',
          'data-testid': `stage-pin-marker-${pin.id}`,
          title: pin.label || `Pin #${pin.index}`,
        },
      );
      marker.textContent = pin.resolved ? '✓' : String(pin.index);
      marker.addEventListener('pointerdown', (e) => e.stopPropagation());
      marker.addEventListener('click', (e) => {
        e.stopPropagation();
        data.onPinClick(pin.id);
      });
      wrap.appendChild(marker);

      if (pin.activityLabel) {
        const pill = el(
          'span',
          {
            padding: '2px 7px',
            borderRadius: '999px',
            background: 'var(--dw-bgPanel, #181a20)',
            border: '1px solid var(--dw-accent, #85aed1)',
            color: 'var(--dw-inkPrimary, #eef2f6)',
            fontSize: '10px',
            whiteSpace: 'nowrap',
            boxShadow: '0 4px 12px rgba(0,0,0,0.3)',
          },
          { 'data-testid': `stage-pin-activity-${pin.id}` },
        );
        pill.textContent = pin.activityLabel;
        wrap.appendChild(pill);
      }

      mFrag.appendChild(wrap);
    }
    markersLayer.replaceChildren(mFrag);

    // 2. Render draft pin bubble
    if (!data.draftPin) {
      draftText = '';
      draftLayer.replaceChildren();
    } else if (draftLayer.childElementCount === 0) {
      const dp = data.draftPin;
      const pos = pinScreenPos(dp, data);
      const card = el('div', {
        position: 'absolute',
        left: `${Math.max(12, Math.min(pos.left + 12, Math.max(12, data.stageSize.width - 280)))}px`,
        top: `${Math.max(12, Math.min(pos.top - 12, Math.max(12, data.stageSize.height - 180)))}px`,
        width: '264px',
        padding: '10px',
        borderRadius: '10px',
        background: 'var(--dw-bgPanel, #151920)',
        border: '1px solid var(--dw-border, rgba(255,255,255,0.14))',
        boxShadow: '0 14px 36px rgba(0,0,0,0.45)',
        display: 'flex',
        flexDirection: 'column',
        gap: '8px',
        color: 'var(--dw-inkPrimary, #eef2f6)',
        pointerEvents: 'auto',
      });
      card.addEventListener('pointerdown', (e) => e.stopPropagation());

      // Context chips / breadcrumbs
      const chips = el('div', { display: 'flex', flexWrap: 'wrap', gap: '4px', alignItems: 'center' }, { 'data-testid': 'pin-context-chips' });
      if (dp.breadcrumbs && dp.breadcrumbs.length > 0) {
        dp.breadcrumbs.forEach((bc, idx) => {
          if (idx > 0) {
            const sep = el('span', { fontSize: '10px', color: 'var(--dw-inkMuted)' });
            sep.textContent = '›';
            chips.appendChild(sep);
          }
          const b = el('button', { border: 'none', background: 'var(--dw-bgWell)', color: 'var(--dw-inkPrimary)', borderRadius: '4px', padding: '1px 5px', fontSize: '10px', cursor: 'pointer' }, { type: 'button' });
          b.textContent = bc.label;
          b.addEventListener('click', () => bc.onSelect());
          chips.appendChild(b);
        });
      } else if (dp.entityName) {
        const badge = el('span', { padding: '1px 6px', borderRadius: '4px', background: 'var(--dw-bgWell)', fontSize: '10px', color: 'var(--dw-inkMuted)' });
        badge.textContent = dp.entityName;
        chips.appendChild(badge);
      }
      if ((data.activeSketchCount ?? 0) > 0) {
        const sk = el('span', { padding: '1px 6px', borderRadius: '4px', background: 'var(--dw-accentSoft)', fontSize: '10px', color: 'var(--dw-accent)' });
        sk.textContent = `${data.activeSketchCount} sketch`;
        chips.appendChild(sk);
      }
      if (chips.childElementCount > 0) card.appendChild(chips);

      const ta = el('textarea', {
        width: '100%',
        minHeight: '56px',
        padding: '6px 8px',
        borderRadius: '6px',
        border: '1px solid var(--dw-border)',
        background: 'var(--dw-bgWell)',
        color: 'var(--dw-inkPrimary)',
        fontFamily: 'inherit',
        fontSize: '12px',
        boxSizing: 'border-box',
        outline: 'none',
        resize: 'none',
      }, { placeholder: 'Leave a comment or request…' });
      ta.value = draftText;
      ta.addEventListener('input', () => { draftText = ta.value; });
      const submit = () => {
        const clean = draftText.trim();
        if (!clean) return;
        draftText = '';
        opts.data.onDraftPinSubmit(clean, false);
      };
      ta.addEventListener('keydown', (e) => {
        if (e.key === 'Escape') {
          e.stopPropagation();
          opts.data.onDraftPinDismiss();
        } else if (e.key === 'Enter' && !e.shiftKey) {
          e.preventDefault();
          submit();
        }
      });
      card.appendChild(ta);

      const foot = el('div', { display: 'flex', justifyContent: 'flex-end', gap: '6px' });
      const cancelBtn = el('button', { height: '24px', padding: '0 8px', borderRadius: '5px', border: '1px solid var(--dw-border)', background: 'transparent', color: 'var(--dw-inkMuted)', fontSize: '11px', cursor: 'pointer' }, { type: 'button' });
      cancelBtn.textContent = 'Cancel';
      cancelBtn.addEventListener('click', () => opts.data.onDraftPinDismiss());
      const subBtn = el('button', { height: '24px', padding: '0 10px', borderRadius: '5px', border: 'none', background: 'var(--dw-accent)', color: 'var(--dw-bgCanvas)', fontSize: '11px', fontWeight: '600', cursor: 'pointer' }, { type: 'button' });
      subBtn.textContent = dp.submitLabel || 'Pin';
      subBtn.addEventListener('click', submit);
      foot.append(cancelBtn, subBtn);
      card.appendChild(foot);

      draftLayer.replaceChildren(card);
      queueMicrotask(() => ta.focus());
    }

    // 3. Render open pin thread popover (reusing mounted threadView instance across updates!)
    if (!activePin) {
      teardownThread();
      return;
    }

    const pos = pinScreenPos(activePin, data);
    const popLeft = Math.max(12, Math.min(pos.left + 16, Math.max(12, data.stageSize.width - 332)));
    const popTop = Math.max(12, Math.min(pos.top - 24, Math.max(12, data.stageSize.height - 340)));

    if (activeThreadMount && activeThreadMount.pinId === activePin.id) {
      activeThreadMount.container.style.left = `${popLeft}px`;
      activeThreadMount.container.style.top = `${popTop}px`;
      activeThreadMount.handle.update?.(activePin);
      return;
    }

    teardownThread();
    const container = el(
      'div',
      {
        position: 'absolute',
        left: `${popLeft}px`,
        top: `${popTop}px`,
        width: '316px',
        maxHeight: '380px',
        zIndex: '32',
        pointerEvents: 'auto',
      },
      { 'data-testid': `stage-pin-popover-${activePin.id}` },
    );
    container.addEventListener('pointerdown', (e) => e.stopPropagation());
    popoverLayer.appendChild(container);

    if (opts.mountPinThread) {
      const handle = opts.mountPinThread(container, activePin);
      activeThreadMount = { pinId: activePin.id, handle, container };
    } else {
      const fallback = el('div', {
        padding: '10px',
        borderRadius: '10px',
        background: 'var(--dw-bgPanel, #151920)',
        border: '1px solid var(--dw-border)',
        color: 'var(--dw-inkPrimary)',
        fontSize: '12px',
      });
      fallback.textContent = activePin.label;
      container.appendChild(fallback);
      activeThreadMount = {
        pinId: activePin.id,
        handle: { destroy: () => fallback.remove() },
        container,
      };
    }
  };

  render();

  return {
    root,
    update(next: PinOverlayWidgetOptions) {
      opts = next;
      render();
    },
    destroy() {
      teardownThread();
      root.remove();
    },
  };
}

export interface PinOverlayStandaloneCtx {
  getOptions(): PinOverlayWidgetOptions;
  subscribe(fn: () => void): () => void;
}

export function mountPinOverlayStandalone(
  rootEl: Element,
  ctx: PinOverlayStandaloneCtx,
): { destroy(): void } {
  const w = createPinOverlayWidget(ctx.getOptions());
  rootEl.appendChild(w.root);
  const unsub = ctx.subscribe(() => w.update(ctx.getOptions()));
  return {
    destroy() {
      unsub();
      w.destroy();
    },
  };
}
