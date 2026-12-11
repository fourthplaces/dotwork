import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { createPortal } from 'react-dom';

export type AnchoredPopoverPlacement = 'left-of-sidebar' | 'left' | 'right' | 'top' | 'bottom';

export type AnchoredPopoverProps = {
  open: boolean;
  anchorEl: HTMLElement | null;
  onClose: () => void;
  /** Default `'left-of-sidebar'` hovers cleanly to the left of the enclosing right sidebar, Figma-style. */
  placement?: AnchoredPopoverPlacement;
  /** Gap in pixels between the sidebar (or anchor) and the popover HUD. Defaults to `12`. */
  gap?: number;
  /** Minimum margin from viewport edges in pixels. Defaults to `12`. */
  viewportPadding?: number;
  /** Optional explicit z-index for the portal container. Defaults to `1200`. */
  zIndex?: number;
  /** Optional aria-label on the dialog container. */
  ariaLabel?: string;
  /** Optional data-testid on the portal wrapper. */
  testId?: string;
  children: ReactNode;
};

type Coords = {
  left: number;
  top: number;
  ready: boolean;
};

/**
 * Reusable portal-based floating HUD popover.
 * Computes the best viewport-clamped position next to `anchorEl` — by default hovering
 * cleanly to the left of the enclosing right sidebar (`[data-floating-panel="right"]`)
 * vertically aligned with the active row, just like Figma.
 */
export function AnchoredPopover(props: AnchoredPopoverProps) {
  const {
    open,
    anchorEl,
    onClose,
    placement = 'left-of-sidebar',
    gap = 12,
    viewportPadding = 12,
    zIndex = 1200,
    ariaLabel,
    testId,
    children,
  } = props;

  const popoverRef = useRef<HTMLDivElement | null>(null);
  const [coords, setCoords] = useState<Coords>({ left: -9999, top: -9999, ready: false });

  const recompute = useCallback(() => {
    if (!open || !anchorEl || typeof window === 'undefined') return;
    const popEl = popoverRef.current;
    if (!popEl) return;

    const anchorRect = anchorEl.getBoundingClientRect();
    const popRect = popEl.getBoundingClientRect();
    const popW = popRect.width || 248;
    const popH = popRect.height || 360;
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    let left: number;
    let top: number;

    if (placement === 'left-of-sidebar') {
      const sidebar = anchorEl.closest(
        '[data-floating-panel="right"], .dw-floating-panel--right, aside',
      ) as HTMLElement | null;
      const railRect = sidebar ? sidebar.getBoundingClientRect() : anchorRect;
      const preferredLeft = railRect.left - gap - popW;
      if (preferredLeft >= viewportPadding) {
        left = preferredLeft;
      } else {
        const rightFallback = railRect.right + gap;
        left =
          rightFallback + popW <= vw - viewportPadding
            ? rightFallback
            : Math.max(viewportPadding, Math.min(vw - popW - viewportPadding, preferredLeft));
      }
      // Align popover top slightly above the color row so the row sits cleanly beside the picker body
      const idealTop = anchorRect.top - 12;
      top = Math.max(viewportPadding, Math.min(vh - popH - viewportPadding, idealTop));
    } else if (placement === 'left') {
      const preferredLeft = anchorRect.left - gap - popW;
      left =
        preferredLeft >= viewportPadding
          ? preferredLeft
          : Math.min(vw - popW - viewportPadding, anchorRect.right + gap);
      top = Math.max(viewportPadding, Math.min(vh - popH - viewportPadding, anchorRect.top - 8));
    } else if (placement === 'right') {
      const preferredLeft = anchorRect.right + gap;
      left =
        preferredLeft + popW <= vw - viewportPadding
          ? preferredLeft
          : Math.max(viewportPadding, anchorRect.left - gap - popW);
      top = Math.max(viewportPadding, Math.min(vh - popH - viewportPadding, anchorRect.top - 8));
    } else if (placement === 'top') {
      const idealLeft = anchorRect.left + anchorRect.width / 2 - popW / 2;
      left = Math.max(viewportPadding, Math.min(vw - popW - viewportPadding, idealLeft));
      const aboveTop = anchorRect.top - gap - popH;
      top =
        aboveTop >= viewportPadding
          ? aboveTop
          : Math.min(vh - popH - viewportPadding, anchorRect.bottom + gap);
    } else {
      left = Math.max(viewportPadding, Math.min(vw - popW - viewportPadding, anchorRect.left));
      const belowTop = anchorRect.bottom + gap;
      top =
        belowTop + popH <= vh - viewportPadding
          ? belowTop
          : Math.max(viewportPadding, anchorRect.top - gap - popH);
    }

    setCoords((prev) =>
      prev.ready && Math.abs(prev.left - left) < 0.5 && Math.abs(prev.top - top) < 0.5
        ? prev
        : { left: Math.round(left), top: Math.round(top), ready: true },
    );
  }, [open, anchorEl, placement, gap, viewportPadding]);

  useLayoutEffect(() => {
    if (!open) return;
    recompute();
    const raf = window.requestAnimationFrame(recompute);
    return () => window.cancelAnimationFrame(raf);
  }, [open, recompute]);

  useEffect(() => {
    if (!open) return;
    const onResizeOrScroll = () => recompute();
    window.addEventListener('resize', onResizeOrScroll);
    window.addEventListener('scroll', onResizeOrScroll, true);

    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined' && popoverRef.current) {
      ro = new ResizeObserver(() => recompute());
      ro.observe(popoverRef.current);
    }

    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (popoverRef.current?.contains(target)) return;
      if (anchorEl?.contains(target)) return;
      onClose();
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      }
    };

    document.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown, true);

    return () => {
      window.removeEventListener('resize', onResizeOrScroll);
      window.removeEventListener('scroll', onResizeOrScroll, true);
      ro?.disconnect();
      document.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [open, anchorEl, onClose, recompute]);

  if (!open || !anchorEl || typeof document === 'undefined') return null;

  return createPortal(
    <div
      ref={popoverRef}
      role="dialog"
      aria-label={ariaLabel}
      data-testid={testId}
      style={{
        position: 'fixed',
        left: coords.left,
        top: coords.top,
        zIndex,
        visibility: coords.ready ? 'visible' : 'hidden',
        pointerEvents: 'auto',
      }}
    >
      {children}
    </div>,
    document.body,
  );
}

/**
 * Audited DOM keyboard listener boundary so pure modal/view components can respond
 * to global shortcuts (e.g. `⌘/` Spotlight) without owning raw `useEffect` hooks.
 */
export function GlobalKeyListener(props: {
  onKeyDown: (event: KeyboardEvent) => void;
  capture?: boolean;
}) {
  const cbRef = useRef(props.onKeyDown);
  cbRef.current = props.onKeyDown;
  const capture = props.capture ?? true;

  useEffect(() => {
    const handler = (ev: KeyboardEvent) => cbRef.current(ev);
    window.addEventListener('keydown', handler, capture);
    return () => window.removeEventListener('keydown', handler, capture);
  }, [capture]);

  return null;
}
