// Pure, zero-React Wall-25b DOM Pin Overlay Layer widget (`@dotwork/ui/PinOverlay`).
// Markup and tokens live 100% in `pin-overlay.pc` (compiled to `pin-overlay.pc.dom.ts`);
// this thin spatial controller owns only world->screen projection, keyed marker reuse,
// draft composer submission, and open thread slot lifecycle.
// Zero React, zero `.machine` imports, zero Studio state sidecars, zero inline UI CSS.

import type { PinOverlayData, StagePinItem } from '../models.ts';
import {
  createPinContextChip,
  createPinContextSep,
  createPinDraftCard,
  createPinEntityBadge,
  createPinFallbackBody,
  createPinMarkerChip,
  createPinOverlayRoot,
  createPinPopoverFrame,
  createPinSketchBadge,
  type PcDomHandle,
} from '../studio-ui.dotproj/pc/pin-overlay.pc.dom.ts';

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
  let hadPinsOrOverlay = false;

  const rootHandle = createPinOverlayRoot();
  const root = rootHandle.root as HTMLDivElement;
  const markersLayer = rootHandle.nodes.markersLayer as HTMLDivElement;
  const draftLayer = rootHandle.nodes.draftLayer as HTMLDivElement;
  const popoverLayer = rootHandle.nodes.popoverLayer as HTMLDivElement;

  const markerHandles = new Map<string, { handle: PcDomHandle; unsub: () => void }>();
  let draftMount: {
    card: PcDomHandle;
    chips: PcDomHandle[];
    chipUnsubs: Array<() => void>;
    chipsSig: string;
    unsubs: Array<() => void>;
  } | null = null;
  let activeThreadMount: {
    pinId: string;
    frame: PcDomHandle;
    handle: { update?: (pin: StagePinItem) => void; destroy(): void };
  } | null = null;

  const teardownMarkers = () => {
    for (const entry of markerHandles.values()) {
      entry.unsub();
      entry.handle.destroy();
    }
    markerHandles.clear();
    markersLayer.replaceChildren();
  };

  const teardownDraft = () => {
    if (!draftMount) return;
    for (const u of draftMount.chipUnsubs) u();
    for (const u of draftMount.unsubs) u();
    for (const c of draftMount.chips) c.destroy();
    draftMount.card.destroy();
    draftMount = null;
    draftLayer.replaceChildren();
  };

  const teardownThread = () => {
    if (!activeThreadMount) return;
    activeThreadMount.handle.destroy();
    activeThreadMount.frame.destroy();
    activeThreadMount = null;
    popoverLayer.replaceChildren();
  };

  const render = () => {
    const data = opts.data;
    const isEmpty = data.pins.length === 0 && !data.draftPin && !activeThreadMount;
    if (isEmpty && !hadPinsOrOverlay) return;
    if (isEmpty) {
      hadPinsOrOverlay = false;
      teardownMarkers();
      teardownDraft();
      teardownThread();
      return;
    }
    hadPinsOrOverlay = true;

    // 1. Keyed pin markers (in-place position & variant updates on pan/zoom)
    const seenIds = new Set<string>();
    let activePin: StagePinItem | null = null;
    for (const pin of data.pins) {
      seenIds.add(pin.id);
      if (pin.active) activePin = pin;
      const pos = pinScreenPos(pin, data);
      const props = {
        leftPx: pos.left,
        topPx: pos.top,
        badgeText: String(pin.index),
        markerTestId: `stage-pin-marker-${pin.id}`,
        markerTitle: pin.label || `Pin #${pin.index}`,
        activityLabel: pin.activityLabel ?? '',
        activityTestId: `stage-pin-activity-${pin.id}`,
        active: Boolean(pin.active),
        resolved: Boolean(pin.resolved),
        hasActivity: Boolean(pin.activityLabel),
      };
      const existing = markerHandles.get(pin.id);
      if (existing) {
        existing.handle.update(props);
      } else {
        const handle = createPinMarkerChip(props);
        const pinId = pin.id;
        const markerBtn = handle.nodes.marker;
        const onPointerDown = (e: Event) => e.stopPropagation();
        markerBtn?.addEventListener('pointerdown', onPointerDown);
        const unsubClick =
          handle.onSignal?.('clicked', () => {
            opts.data.onPinClick(pinId);
          }) ?? (() => {});
        const onClickStop = (e: Event) => e.stopPropagation();
        markerBtn?.addEventListener('click', onClickStop);
        markerHandles.set(pinId, {
          handle,
          unsub: () => {
            unsubClick();
            markerBtn?.removeEventListener('pointerdown', onPointerDown);
            markerBtn?.removeEventListener('click', onClickStop);
          },
        });
        markersLayer.appendChild(handle.root);
      }
    }
    for (const [id, entry] of markerHandles) {
      if (!seenIds.has(id)) {
        entry.unsub();
        entry.handle.destroy();
        markerHandles.delete(id);
      }
    }

    // 2. Draft pin composer bubble
    if (!data.draftPin) {
      draftText = '';
      teardownDraft();
    } else {
      const dp = data.draftPin;
      const pos = pinScreenPos(dp, data);
      const leftPx = Math.max(12, Math.min(pos.left + 12, Math.max(12, data.stageSize.width - 280)));
      const topPx = Math.max(12, Math.min(pos.top - 12, Math.max(12, data.stageSize.height - 180)));
      const chipsSig = JSON.stringify({
        breadcrumbs: (dp.breadcrumbs ?? []).map((b) => b.label),
        entityName: dp.entityName ?? '',
        sketchCount: data.activeSketchCount ?? 0,
        headerActionLabel: dp.headerActionLabel ?? '',
      });

      const buildDraftChips = () => {
        const chips: PcDomHandle[] = [];
        const chipUnsubs: Array<() => void> = [];
        if (dp.breadcrumbs && dp.breadcrumbs.length > 0) {
          dp.breadcrumbs.forEach((bc, idx) => {
            if (idx > 0) chips.push(createPinContextSep());
            const chip = createPinContextChip({ label: bc.label });
            const u = chip.onSignal?.('clicked', () => bc.onSelect());
            if (u) chipUnsubs.push(u);
            chips.push(chip);
          });
        } else if (dp.entityName) {
          chips.push(createPinEntityBadge({ label: dp.entityName }));
        }
        if ((data.activeSketchCount ?? 0) > 0) {
          chips.push(createPinSketchBadge({ label: `${data.activeSketchCount} sketch` }));
        }
        if (dp.headerActionLabel && dp.onHeaderAction) {
          const actionChip = createPinContextChip({ label: `${dp.headerActionLabel} ↗` });
          const u = actionChip.onSignal?.('clicked', () => dp.onHeaderAction?.());
          if (u) chipUnsubs.push(u);
          chips.push(actionChip);
        }
        return { chips, chipUnsubs };
      };

      if (!draftMount) {
        const { chips, chipUnsubs } = buildDraftChips();
        const unsubs: Array<() => void> = [];

        const card = createPinDraftCard({
          leftPx,
          topPx,
          submitLabel: dp.submitLabel || 'Pin',
          hasChips: chips.length > 0,
        });
        const onPointerDown = (e: Event) => e.stopPropagation();
        card.root.addEventListener('pointerdown', onPointerDown);
        unsubs.push(() => card.root.removeEventListener('pointerdown', onPointerDown));

        const chipsHost = card.nodes.chips;
        if (chipsHost) {
          for (const c of chips) chipsHost.appendChild(c.root);
        }

        const ta = card.nodes.input as HTMLTextAreaElement | undefined;
        const submit = () => {
          const clean = draftText.trim();
          if (!clean) return;
          draftText = '';
          opts.data.onDraftPinSubmit(clean, false);
        };
        if (ta) {
          ta.value = draftText;
          const onInput = () => {
            draftText = ta.value;
          };
          const onKeyDown = (e: KeyboardEvent) => {
            if (e.key === 'Escape') {
              e.stopPropagation();
              opts.data.onDraftPinDismiss();
            } else if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault();
              submit();
            }
          };
          ta.addEventListener('input', onInput);
          ta.addEventListener('keydown', onKeyDown);
          unsubs.push(() => {
            ta.removeEventListener('input', onInput);
            ta.removeEventListener('keydown', onKeyDown);
          });
        }

        const unsubCancel = card.onSignal?.('cancelClicked', () => opts.data.onDraftPinDismiss());
        const unsubSubmit = card.onSignal?.('submitClicked', submit);
        if (unsubCancel) unsubs.push(unsubCancel);
        if (unsubSubmit) unsubs.push(unsubSubmit);

        draftLayer.replaceChildren(card.root);
        draftMount = { card, chips, chipUnsubs, chipsSig, unsubs };
        if (ta) queueMicrotask(() => ta.focus());
      } else {
        // Update position and target chips in-place without losing user's typed draft text or focus.
        let hasChips = draftMount.chips.length > 0;
        if (draftMount.chipsSig !== chipsSig) {
          for (const u of draftMount.chipUnsubs) u();
          for (const c of draftMount.chips) c.destroy();
          const { chips, chipUnsubs } = buildDraftChips();
          const chipsHost = draftMount.card.nodes.chips;
          if (chipsHost) {
            chipsHost.replaceChildren();
            for (const c of chips) chipsHost.appendChild(c.root);
          }
          draftMount.chips = chips;
          draftMount.chipUnsubs = chipUnsubs;
          draftMount.chipsSig = chipsSig;
          hasChips = chips.length > 0;
        }
        draftMount.card.update({
          leftPx,
          topPx,
          submitLabel: dp.submitLabel || 'Pin',
          hasChips,
        });
      }
    }

    // 3. Open pin thread popover (reuses mounted ThreadView across updates)
    if (!activePin) {
      teardownThread();
      return;
    }

    const pos = pinScreenPos(activePin, data);
    const popLeft = Math.max(12, Math.min(pos.left + 16, Math.max(12, data.stageSize.width - 332)));
    const popTop = Math.max(12, Math.min(pos.top - 24, Math.max(12, data.stageSize.height - 340)));

    if (activeThreadMount && activeThreadMount.pinId === activePin.id) {
      activeThreadMount.frame.update({ leftPx: popLeft, topPx: popTop });
      activeThreadMount.handle.update?.(activePin);
      return;
    }

    teardownThread();
    const frame = createPinPopoverFrame({
      leftPx: popLeft,
      topPx: popTop,
      testId: `stage-pin-popover-${activePin.id}`,
    });
    const onStopPointer = (e: Event) => e.stopPropagation();
    frame.root.addEventListener('pointerdown', onStopPointer);
    popoverLayer.appendChild(frame.root);

    if (opts.mountPinThread) {
      const handle = opts.mountPinThread(frame.root, activePin);
      activeThreadMount = {
        pinId: activePin.id,
        frame,
        handle: {
          update: handle.update,
          destroy: () => {
            frame.root.removeEventListener('pointerdown', onStopPointer);
            handle.destroy();
          },
        },
      };
    } else {
      const fallback = createPinFallbackBody({ label: activePin.label });
      frame.root.appendChild(fallback.root);
      activeThreadMount = {
        pinId: activePin.id,
        frame,
        handle: {
          update: (nextPin) => fallback.update({ label: nextPin.label }),
          destroy: () => {
            frame.root.removeEventListener('pointerdown', onStopPointer);
            fallback.destroy();
          },
        },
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
      teardownMarkers();
      teardownDraft();
      teardownThread();
      rootHandle.destroy();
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
