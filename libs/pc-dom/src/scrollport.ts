import type { SlotHandle } from "./targets.ts";
import { parentHtmlElement } from "./interaction.ts";
import {
  pcmIsSelected,
  type PcmDomHandle,
  type PcmDomPostHook,
  type PcmDomRuntime,
  type PcmDomSlot,
} from "./pcmRuntime.ts";
// ---------------------------------------------------------------------------
// 8. Craft #5: Declarative Scrollport (`pcmCreateScrollport`) — 3-Phase FastDOM
// ---------------------------------------------------------------------------

const STICKY_REPIN_THRESHOLD_PX = 16;
const STICKY_AWAY_THRESHOLD_PX = 120;

export interface PcmDomScrollportOptions {
  readonly pin?: "bottom";
  readonly reveal?: "selected";
  readonly onAway?: (away: boolean) => void;
}

export interface PcmDomScrollportSyncInput {
  readonly scope?: unknown;
  readonly snap?: unknown;
  readonly smooth?: unknown;
  readonly anchor?: boolean;
  readonly reset?: unknown;
  readonly changed?: boolean;
}

export interface PcmDomScrollport {
  sync(input: PcmDomScrollportSyncInput): void;
  destroy(): void;
}

function resolveScrollportViewport(content: HTMLElement, preferHorizontal: boolean): HTMLElement {
  let cur: HTMLElement | null = content;
  const gcs = typeof getComputedStyle === "function" ? getComputedStyle : null;
  while (cur) {
    const style = gcs ? gcs(cur) : cur.style;
    const oy = style?.overflowY ?? "";
    const ox = style?.overflowX ?? "";
    if (preferHorizontal) {
      if (ox === "auto" || ox === "scroll" || ox === "overlay" || cur.getAttribute?.("role") === "tablist") {
        return cur;
      }
    } else if (oy === "auto" || oy === "scroll" || oy === "overlay") {
      return cur;
    }
    cur = parentHtmlElement(cur);
  }
  return content;
}

function hasScrollableDescendantUp(target: EventTarget | null, boundary: HTMLElement, win: Window | null): boolean {
  let el: HTMLElement | null =
    target && typeof (target as HTMLElement).scrollHeight === "number"
      ? (target as HTMLElement)
      : parentHtmlElement(target as Node | null);
  while (el && el !== boundary) {
    if (el.scrollTop > 0 && el.scrollHeight > el.clientHeight + 1) {
      const oy = win && typeof win.getComputedStyle === "function" ? win.getComputedStyle(el).overflowY : el.style?.overflowY ?? "";
      if (oy === "auto" || oy === "scroll" || oy === "overlay") return true;
    }
    el = parentHtmlElement(el);
  }
  return false;
}

function findFirstVisibleChild(content: HTMLElement, viewportTop: number): { el: HTMLElement; offset: number } | null {
  const children = content.children;
  const len = children?.length ?? 0;
  if (len === 0) return null;
  // O(log N) binary search over monotonically ordered vertical flow children.
  let lo = 0;
  let hi = len - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const el = children[mid] as HTMLElement | undefined;
    if (!el || typeof el.getBoundingClientRect !== "function") break;
    const rect = el.getBoundingClientRect();
    if (rect.height === 0 && rect.width === 0) {
      // Skip hidden elements linearly around mid without breaking O(log N) for visible rows.
      lo = mid + 1;
      continue;
    }
    if (rect.bottom > viewportTop) {
      found = mid;
      hi = mid - 1;
    } else {
      lo = mid + 1;
    }
  }
  if (found < 0) return null;
  const el = children[found] as HTMLElement;
  return { el, offset: el.getBoundingClientRect().top - viewportTop };
}

/**
 * Craft #5: Per-instance, zero-querySelector scrollport bound directly to a compiled `.pc` slot.
 * Schedules all DOM reads and writes through `FlushScheduler`'s 3-phase FastDOM loop so M
 * concurrent streaming panes incur at most 1 browser layout total per frame.
 */
export function pcmCreateScrollport(
  handle: PcmDomHandle,
  slot: string,
  rt: PcmDomRuntime,
  opts: PcmDomScrollportOptions,
): PcmDomScrollport {
  const sh = handle.slots?.[slot] as (SlotHandle & PcmDomSlot) | undefined;
  const content = (sh?.parent as HTMLElement | null | undefined) ?? null;
  const hasRealDom = Boolean(
    content &&
    typeof content.addEventListener === "function",
  );
  if (!hasRealDom || !content) {
    return {
      sync() {},
      destroy() {},
    };
  }

  const viewport = resolveScrollportViewport(content, opts.reveal === "selected" && opts.pin !== "bottom");
  const win = viewport.ownerDocument?.defaultView ?? (typeof window !== "undefined" ? window : null);

  let destroyed = false;
  let initialized = false;
  let pinned = opts.pin === "bottom";
  let away = false;
  let lastScope: unknown = undefined;
  let lastSnap: unknown = undefined;
  let lastSmooth: unknown = undefined;
  let lastAnchor = false;
  let lastReset: unknown = undefined;

  let lastScrollTop = 0;
  let lastScrollHeight = 0;
  let lastClientHeight = 0;
  let smoothActive = false;
  let programmaticFlush = false;
  let upwardGesture = false;
  let pointerDown = false;
  let lastTouchY: number | null = null;
  let anchorRecord: { el: HTMLElement; offset: number } | null = null;

  // Pending Phase-3 flags coalesced across one flush / ResizeObserver batch.
  let pendingSnap = false;
  let pendingSmooth = false;
  let pendingResize = false;
  let pendingCaptureAnchor = false;
  let pendingRestoreAnchor = false;
  let pendingReset = false;
  let pendingReveal = false;

  // Snapshot measured during Phase 3a (`read`) and applied during Phase 3b (`write`).
  let readScrollHeight = 0;
  let readClientHeight = 0;
  let readScrollTop = 0;
  let readAnchorDelta = 0;
  let readRevealDx = 0;
  let readRevealDy = 0;

  const emitAway = (next: boolean) => {
    if (next === away) return;
    away = next;
    opts.onAway?.(next);
  };

  const computeAway = (scrollHeight: number, clientHeight: number, distFromBottom: number): boolean =>
    !pinned && scrollHeight > clientHeight + STICKY_AWAY_THRESHOLD_PX && distFromBottom > STICKY_AWAY_THRESHOLD_PX;

  const postHook: PcmDomPostHook = {
    read() {
      if (destroyed) return;
      readScrollHeight = viewport.scrollHeight;
      readClientHeight = viewport.clientHeight;
      readScrollTop = viewport.scrollTop;
      readAnchorDelta = 0;
      readRevealDx = 0;
      readRevealDy = 0;

      if (pendingCaptureAnchor && typeof viewport.getBoundingClientRect === "function") {
        anchorRecord = findFirstVisibleChild(content, viewport.getBoundingClientRect().top);
      }
      if (pendingRestoreAnchor && anchorRecord && !pinned && anchorRecord.el.isConnected &&
          typeof viewport.getBoundingClientRect === "function" &&
          typeof anchorRecord.el.getBoundingClientRect === "function") {
        readAnchorDelta =
          anchorRecord.el.getBoundingClientRect().top -
          viewport.getBoundingClientRect().top -
          anchorRecord.offset;
      }
      if (pendingReveal && typeof viewport.getBoundingClientRect === "function") {
        const children = content.children;
        let selected: HTMLElement | null = null;
        for (let i = 0; i < (children?.length ?? 0); i += 1) {
          const ch = children[i] as HTMLElement;
          if (pcmIsSelected(ch)) {
            selected = ch;
            break;
          }
        }
        if (selected && typeof selected.getBoundingClientRect === "function") {
          const item = selected.getBoundingClientRect();
          const bounds = viewport.getBoundingClientRect();
          if (viewport.clientWidth > 0 && viewport.scrollWidth > viewport.clientWidth + 1) {
            if (item.left < bounds.left) readRevealDx = -Math.ceil(bounds.left - item.left);
            else if (item.right > bounds.right) readRevealDx = Math.ceil(item.right - bounds.right);
          }
          if (viewport.clientHeight > 0 && viewport.scrollHeight > viewport.clientHeight + 1) {
            if (item.top < bounds.top) readRevealDy = -Math.ceil(bounds.top - item.top);
            else if (item.bottom > bounds.bottom) readRevealDy = Math.ceil(item.bottom - bounds.bottom);
          }
        }
      }
    },
    write() {
      if (destroyed) return;
      const doReset = pendingReset;
      const doRestoreAnchor = pendingRestoreAnchor;
      const doSmooth = pendingSmooth;
      const doSnap = pendingSnap;
      const doResize = pendingResize;
      const doReveal = pendingReveal;
      pendingReset = false;
      pendingCaptureAnchor = false;
      pendingRestoreAnchor = false;
      pendingSmooth = false;
      pendingSnap = false;
      pendingResize = false;
      pendingReveal = false;

      if (doReset) {
        viewport.scrollTop = 0;
        lastScrollTop = 0;
      }

      if (doReveal) {
        if (readRevealDx !== 0) viewport.scrollLeft += readRevealDx;
        if (readRevealDy !== 0) viewport.scrollTop += readRevealDy;
      }

      if (opts.pin !== "bottom") return;

      const maxScroll = Math.max(0, readScrollHeight - readClientHeight);
      const clampedTop = Math.max(0, Math.min(readScrollTop, maxScroll));
      const distFromBottom = Math.max(0, maxScroll - clampedTop);

      if (doRestoreAnchor) {
        anchorRecord = null;
        if (!pinned && readAnchorDelta !== 0) {
          programmaticFlush = true;
          viewport.scrollTop = Math.max(0, readScrollTop + readAnchorDelta);
          const nextTop = Math.max(0, Math.min(viewport.scrollTop, maxScroll));
          lastScrollTop = nextTop;
          lastScrollHeight = readScrollHeight;
          lastClientHeight = readClientHeight;
          emitAway(computeAway(readScrollHeight, readClientHeight, Math.max(0, maxScroll - nextTop)));
          queueMicrotask(() => {
            programmaticFlush = false;
          });
          return;
        }
      }

      if (doSmooth && typeof viewport.scrollTo === "function") {
        pinned = true;
        upwardGesture = false;
        smoothActive = true;
        emitAway(false);
        viewport.scrollTo({ top: readScrollHeight, behavior: "smooth" });
        return;
      }

      if (pinned && (doSnap || (doResize && distFromBottom > 1))) {
        smoothActive = false;
        upwardGesture = false;
        if (distFromBottom > 1 || doSnap) {
          programmaticFlush = true;
          viewport.scrollTop = readScrollHeight;
          lastScrollTop = maxScroll;
          lastScrollHeight = readScrollHeight;
          lastClientHeight = readClientHeight;
          emitAway(false);
          queueMicrotask(() => {
            programmaticFlush = false;
          });
          return;
        }
      }

      lastScrollTop = clampedTop;
      lastScrollHeight = readScrollHeight;
      lastClientHeight = readClientHeight;
      emitAway(computeAway(readScrollHeight, readClientHeight, distFromBottom));
    },
  };

  const schedulePost = () => {
    if (destroyed) return;
    if (typeof rt.scheduler?.schedulePost === "function") {
      rt.scheduler.schedulePost(postHook);
    } else {
      postHook.read?.();
      postHook.write?.();
    }
  };

  const onScroll = () => {
    if (destroyed || opts.pin !== "bottom") return;
    const scrollHeight = viewport.scrollHeight;
    const clientHeight = viewport.clientHeight;
    const maxScroll = Math.max(0, scrollHeight - clientHeight);
    const clampedTop = Math.max(0, Math.min(viewport.scrollTop, maxScroll));
    const distFromBottom = Math.max(0, maxScroll - clampedTop);

    if (smoothActive && distFromBottom <= 1) {
      smoothActive = false;
    }

    const userUpActive = pointerDown || upwardGesture;
    const layoutChanged =
      (lastScrollHeight > 0 && scrollHeight !== lastScrollHeight) ||
      (lastClientHeight > 0 && clientHeight !== lastClientHeight);
    const movedUp = clampedTop < lastScrollTop - 1;
    const movedDown = clampedTop > lastScrollTop + 1;

    if (pinned && (programmaticFlush || smoothActive) && !userUpActive) {
      // Programmatic writes/smooth scroll animations never unpin.
    } else if (pinned && layoutChanged && !userUpActive) {
      // Layout-induced clamping (status collapse, composer resize) never unpins without user gesture.
    } else if (movedUp && distFromBottom > 1) {
      pinned = false;
      smoothActive = false;
    } else if (
      distFromBottom <= STICKY_REPIN_THRESHOLD_PX &&
      (movedDown || distFromBottom <= 1 || scrollHeight <= clientHeight + 2)
    ) {
      pinned = true;
      upwardGesture = false;
    }

    if (!pointerDown && movedUp) {
      upwardGesture = false;
    }

    lastScrollTop = clampedTop;
    lastScrollHeight = scrollHeight;
    lastClientHeight = clientHeight;
    emitAway(computeAway(scrollHeight, clientHeight, distFromBottom));

    if (lastAnchor && !pinned && typeof viewport.getBoundingClientRect === "function") {
      anchorRecord = findFirstVisibleChild(content, viewport.getBoundingClientRect().top);
    }
  };

  const onWheel = (event: WheelEvent) => {
    if (destroyed || opts.pin !== "bottom") return;
    if (event.deltaY === 0 || Math.abs(event.deltaY) < Math.abs(event.deltaX)) return;
    if (event.deltaY < 0 && hasScrollableDescendantUp(event.target, viewport, win)) return;
    if (event.deltaY < 0 && viewport.scrollHeight > viewport.clientHeight) {
      upwardGesture = true;
      pinned = false;
      smoothActive = false;
      pendingSnap = false;
      pendingSmooth = false;
    } else if (event.deltaY > 0) {
      upwardGesture = false;
    }
  };

  const onTouchStart = (event: TouchEvent) => {
    lastTouchY = event.touches?.[0]?.clientY ?? null;
  };

  const onTouchMove = (event: TouchEvent) => {
    if (destroyed || opts.pin !== "bottom") return;
    const y = event.touches?.[0]?.clientY;
    if (typeof y === "number" && lastTouchY !== null) {
      if (y > lastTouchY + 2 && viewport.scrollHeight > viewport.clientHeight &&
          !hasScrollableDescendantUp(event.target, viewport, win)) {
        upwardGesture = true;
        pinned = false;
        smoothActive = false;
        pendingSnap = false;
        pendingSmooth = false;
      } else if (y < lastTouchY - 2) {
        upwardGesture = false;
      }
      lastTouchY = y;
    }
  };

  const onTouchEnd = () => {
    lastTouchY = null;
  };

  const onPointerStart = () => {
    pointerDown = true;
  };

  const onPointerEnd = () => {
    pointerDown = false;
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (destroyed || opts.pin !== "bottom") return;
    const target = event.target as HTMLElement | null;
    if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)) return;
    if (target && target !== viewport.ownerDocument?.body && !viewport.contains(target)) return;
    if (event.key === "ArrowUp" || event.key === "PageUp" || event.key === "Home" ||
        (event.key === " " && event.shiftKey)) {
      upwardGesture = true;
    }
  };

  if (opts.pin === "bottom") {
    viewport.addEventListener("scroll", onScroll, { passive: true });
    viewport.addEventListener("wheel", onWheel, { passive: true });
    viewport.addEventListener("touchstart", onTouchStart, { passive: true });
    viewport.addEventListener("touchmove", onTouchMove, { passive: true });
    viewport.addEventListener("touchend", onTouchEnd, { passive: true });
    viewport.addEventListener("mousedown", onPointerStart, { passive: true });
    viewport.addEventListener("pointerdown", onPointerStart, { passive: true });
    win?.addEventListener("mouseup", onPointerEnd, { passive: true });
    win?.addEventListener("pointerup", onPointerEnd, { passive: true });
    win?.addEventListener("pointercancel", onPointerEnd, { passive: true });
    win?.addEventListener("keydown", onKeyDown, { passive: true });
  }

  let ro: ResizeObserver | null = null;
  if (typeof ResizeObserver !== "undefined" && (opts.pin === "bottom" || opts.reveal === "selected")) {
    ro = new ResizeObserver(() => {
      if (destroyed) return;
      if (opts.pin === "bottom") pendingResize = true;
      if (opts.reveal === "selected") pendingReveal = true;
      schedulePost();
    });
    ro.observe(viewport);
    if (content !== viewport) ro.observe(content);
  }

  return {
    sync(input) {
      if (destroyed) return;
      let dirty = false;

      if (!initialized) {
        initialized = true;
        lastScope = input.scope;
        lastSnap = input.snap;
        lastSmooth = input.smooth;
        lastAnchor = Boolean(input.anchor);
        lastReset = input.reset;
        if (opts.pin === "bottom") {
          pinned = true;
          pendingSnap = true;
          dirty = true;
        }
        if (opts.reveal === "selected") {
          pendingReveal = true;
          dirty = true;
        }
        if (dirty) schedulePost();
        return;
      }

      if (input.reset !== undefined && input.reset !== lastReset) {
        lastReset = input.reset;
        pendingReset = true;
        dirty = true;
      }

      if (opts.reveal === "selected" && input.changed) {
        pendingReveal = true;
        dirty = true;
      }

      if (opts.pin === "bottom") {
        let scopeChanged = false;
        if (input.scope !== undefined && input.scope !== lastScope) {
          lastScope = input.scope;
          scopeChanged = true;
          pinned = true;
          upwardGesture = false;
          smoothActive = false;
          anchorRecord = null;
          lastAnchor = false;
          lastScrollTop = 0;
          lastScrollHeight = 0;
          lastClientHeight = 0;
          pendingSnap = true;
          emitAway(false);
          dirty = true;
        }

        if (input.snap !== undefined && input.snap !== lastSnap) {
          lastSnap = input.snap;
          pinned = true;
          upwardGesture = false;
          smoothActive = false;
          pendingSnap = true;
          emitAway(false);
          dirty = true;
        }

        if (input.smooth !== undefined && input.smooth !== lastSmooth) {
          lastSmooth = input.smooth;
          pinned = true;
          upwardGesture = false;
          pendingSmooth = true;
          emitAway(false);
          dirty = true;
        }

        const nextAnchor = Boolean(input.anchor);
        const wasAnchor = lastAnchor;
        if (nextAnchor !== lastAnchor) {
          lastAnchor = nextAnchor;
          if (nextAnchor) {
            pinned = false;
            pendingCaptureAnchor = true;
            dirty = true;
          } else if (anchorRecord) {
            pendingRestoreAnchor = true;
            dirty = true;
          }
        }

        if (!scopeChanged && !wasAnchor && !nextAnchor && input.changed) {
          if (pinned) {
            pendingSnap = true;
            dirty = true;
          } else if (lastClientHeight > 0 && !upwardGesture) {
            // Re-pin if user was already sitting idle at the bottom before the new content arrived
            // (pure in-memory check using pre-mutation metrics — zero DOM reads during Phase 2).
            const prevMaxScroll = Math.max(0, lastScrollHeight - lastClientHeight);
            if (prevMaxScroll - lastScrollTop <= STICKY_REPIN_THRESHOLD_PX) {
              pinned = true;
              pendingSnap = true;
              dirty = true;
            }
          }
        }
      }

      if (dirty) schedulePost();
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      ro?.disconnect();
      ro = null;
      if (opts.pin === "bottom") {
        viewport.removeEventListener("scroll", onScroll);
        viewport.removeEventListener("wheel", onWheel);
        viewport.removeEventListener("touchstart", onTouchStart);
        viewport.removeEventListener("touchmove", onTouchMove);
        viewport.removeEventListener("touchend", onTouchEnd);
        viewport.removeEventListener("mousedown", onPointerStart);
        viewport.removeEventListener("pointerdown", onPointerStart);
        win?.removeEventListener("mouseup", onPointerEnd);
        win?.removeEventListener("pointerup", onPointerEnd);
        win?.removeEventListener("pointercancel", onPointerEnd);
        win?.removeEventListener("keydown", onKeyDown);
      }
      anchorRecord = null;
    },
  };
}
