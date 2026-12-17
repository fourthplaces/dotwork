// Platform adapter port (`SurfaceAttentionAdapter`) + Web/Desktop DOM implementation.
// Keeps `attentionController.ts` 100% platform-agnostic (zero `window`/`document`/DOM/rAF/BroadcastChannel)
// so a future native SwiftUI/Metal macOS or iPadOS shell implements the exact same 7-method port.

import type {
  SurfaceAttentionAdapter,
  SurfaceAttentionHostCallbacks,
} from './attentionTypes.ts';

export type { SurfaceAttentionAdapter, SurfaceAttentionHostCallbacks };

/** DOM event name used by Desktop/Web hosts to forward OS `dotwork://` deep links into Studio. */
export const DOTWORK_DEEP_LINK_EVENT = 'dotwork:deep-link';

/** Dispatch an OS or host `dotwork://` deep link to the matching mounted Studio session. */
export function dispatchStudioDeepLink(url: string, sessionId?: string | null): boolean {
  if (typeof window === 'undefined' || typeof CustomEvent === 'undefined') return false;
  const trimmed = url.trim();
  if (!trimmed) return false;
  return window.dispatchEvent(
    new CustomEvent(DOTWORK_DEEP_LINK_EVENT, {
      detail: { url: trimmed, sessionId: sessionId ?? null },
    }),
  );
}

function webPrefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
  try {
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  } catch {
    return false;
  }
}

function pulseDomElement(
  el: Element | null,
  accentColor: string,
  schedule: (fn: () => void, ms: number) => ReturnType<typeof setTimeout>,
  cancel: (id: ReturnType<typeof setTimeout>) => void,
  elementTimers: WeakMap<HTMLElement, ReturnType<typeof setTimeout>>,
): boolean {
  if (!el || !(el instanceof HTMLElement)) return false;
  try {
    el.scrollIntoView({
      block: 'nearest',
      behavior: 'instant',
    });
  } catch {
    // Ignore in headless/non-browser environments.
  }
  const prevTimer = elementTimers.get(el);
  if (prevTimer !== undefined) cancel(prevTimer);
  el.style.setProperty('--dw-attention-accent', accentColor);
  el.classList.remove('dw-attention-target-pulse');
  // Force reflow so repeat triggers replay the highlight pulse cleanly.
  void el.offsetWidth;
  el.classList.add('dw-attention-target-pulse');
  const timerId = schedule(() => {
    elementTimers.delete(el);
    el.classList.remove('dw-attention-target-pulse');
  }, 3600);
  elementTimers.set(el, timerId);
  return true;
}

function escapeSelectorAttr(value: string): string {
  if (typeof CSS !== 'undefined' && typeof CSS.escape === 'function') {
    return CSS.escape(value);
  }
  return value.replace(/["\\]/g, '\\$&');
}

export function createWebAttentionAdapter(options?: {
  workspaceId?: string | null;
}): SurfaceAttentionAdapter {
  const pendingTimers = new Set<ReturnType<typeof setTimeout>>();
  const elementTimers = new WeakMap<HTMLElement, ReturnType<typeof setTimeout>>();
  const schedule = (fn: () => void, ms: number): ReturnType<typeof setTimeout> => {
    const id = setTimeout(() => {
      pendingTimers.delete(id);
      fn();
    }, ms);
    pendingTimers.add(id);
    return id;
  };
  const cancel = (id: ReturnType<typeof setTimeout>) => {
    pendingTimers.delete(id);
    clearTimeout(id);
  };
  const clearAllTimers = () => {
    for (const id of pendingTimers) clearTimeout(id);
    pendingTimers.clear();
  };

  const pulseWithRetry = (findEl: () => Element | null, accentColor: string) => {
    if (typeof document === 'undefined') return;
    const attempt = () => pulseDomElement(findEl(), accentColor, schedule, cancel, elementTimers);
    if (!attempt()) {
      schedule(() => {
        if (!attempt()) {
          schedule(attempt, 120);
        }
      }, 60);
    }
  };

  return {
    prefersReducedMotion: webPrefersReducedMotion,

    isWindowVisibleAndFocused(): boolean {
      if (typeof document === 'undefined') return true;
      const vis = document.visibilityState === 'visible';
      const focused = typeof document.hasFocus === 'function' ? document.hasFocus() : true;
      return vis && focused;
    },

    isTextInputFocused(): boolean {
      if (typeof document === 'undefined') return false;
      const ae = document.activeElement;
      return (
        ae instanceof HTMLInputElement ||
        ae instanceof HTMLTextAreaElement ||
        (ae instanceof HTMLElement && ae.isContentEditable)
      );
    },

    pulseControlRow(candidateIds, accentColor) {
      pulseWithRetry(() => {
        for (const id of candidateIds) {
          const escaped = escapeSelectorAttr(id);
          const hit =
            document.querySelector(`[data-testid="inspector-row-${escaped}"]`) ??
            document.querySelector(`[data-testid="inspector-control-${escaped}"]`) ??
            document.querySelector(`[data-control-id="${escaped}"]`);
          if (hit) return hit;
        }
        return null;
      }, accentColor);
    },

    pulseLayerRow(layerId, accentColor) {
      const escaped = escapeSelectorAttr(layerId);
      pulseWithRetry(
        () =>
          document.querySelector(`[data-layer-id="${escaped}"]`) ??
          document.querySelector(`[data-entity-id="${escaped}"]`),
        accentColor,
      );
    },

    animateTransform(from, to, durationMs, onFrame) {
      if (
        webPrefersReducedMotion() ||
        typeof requestAnimationFrame !== 'function' ||
        durationMs <= 0
      ) {
        onFrame(to);
        return () => {};
      }
      let rafId: number | null = null;
      let cancelled = false;
      const startAt = performance.now();
      const tick = (now: number) => {
        if (cancelled) {
          rafId = null;
          return;
        }
        const rawT = Math.min(1, (now - startAt) / durationMs);
        const ease = 1 - Math.pow(1 - rawT, 3);
        onFrame({
          x: from.x + (to.x - from.x) * ease,
          y: from.y + (to.y - from.y) * ease,
          z: from.z + (to.z - from.z) * ease,
        });
        if (rawT < 1) {
          rafId = requestAnimationFrame(tick);
        } else {
          rafId = null;
        }
      };
      rafId = requestAnimationFrame(tick);
      return () => {
        cancelled = true;
        if (rafId !== null && typeof cancelAnimationFrame === 'function') {
          cancelAnimationFrame(rafId);
          rafId = null;
        }
      };
    },

    mount(callbacks) {
      if (typeof window === 'undefined' || typeof document === 'undefined') {
        return () => {};
      }

      const handleHashChange = () => {
        const raw = window.location.hash || '';
        if (raw.length >= 2) callbacks.onHashChange(raw);
      };

      const handleDocumentClick = (e: MouseEvent) => {
        const target = e.target;
        if (!(target instanceof Element)) return;
        const anchor = target.closest('a[href]');
        if (!anchor) return;
        const href = anchor.getAttribute('href') || '';
        if (!href) return;
        const isDotworkScheme = /^dotwork:\/\/session\//i.test(href);
        const isStudioHash = href.startsWith('#') || (href.includes('/studio/') && href.includes('#'));
        if (!isDotworkScheme && !isStudioHash) return;
        if (callbacks.onUrlNavigation(href)) {
          e.preventDefault();
        }
      };

      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.altKey && !e.metaKey && !e.ctrlKey && e.key === '[') {
          if (callbacks.onBackShortcut()) {
            e.preventDefault();
          }
          return;
        }
        if (!e.metaKey && !e.ctrlKey && !e.altKey) {
          if (e.key === 'ArrowRight' && callbacks.onTourStepShortcut(1)) {
            e.preventDefault();
          } else if (e.key === 'ArrowLeft' && callbacks.onTourStepShortcut(-1)) {
            e.preventDefault();
          }
        }
      };

      let bc: BroadcastChannel | null = null;
      const wsId = options?.workspaceId ?? null;
      if (wsId && typeof BroadcastChannel !== 'undefined') {
        try {
          bc = new BroadcastChannel(`dotwork-studio-focus:${wsId}`);
          bc.onmessage = (evt) => {
            const data = evt.data as { kind?: string; hash?: string } | null;
            if (data?.kind === 'handoff' && typeof data.hash === 'string') {
              bc?.postMessage({ kind: 'claimed' });
              callbacks.onTabHandoffHash(data.hash);
            }
          };
        } catch {
          bc = null;
        }
      }

      const handleDeepLinkEvent = (evt: Event) => {
        const detail = (evt as CustomEvent<{ url?: unknown; sessionId?: unknown }>).detail;
        const url = typeof detail?.url === 'string' ? detail.url : '';
        if (!url) return;
        const targetSid = typeof detail?.sessionId === 'string' ? detail.sessionId : null;
        if (targetSid && wsId && targetSid !== wsId) return;
        callbacks.onUrlNavigation(url);
      };

      window.addEventListener('hashchange', handleHashChange);
      window.addEventListener(DOTWORK_DEEP_LINK_EVENT, handleDeepLinkEvent);
      window.addEventListener('focus', callbacks.onWindowSeen);
      document.addEventListener('visibilitychange', callbacks.onWindowSeen);
      window.addEventListener('pointerdown', callbacks.onPointerDown, { passive: true });
      window.addEventListener('pointerup', callbacks.onPointerUp, { passive: true });
      window.addEventListener('wheel', callbacks.onWheel, { passive: true });
      window.addEventListener('keydown', handleKeyDown);
      document.addEventListener('click', handleDocumentClick, true);
      const initialHashTimer = setTimeout(handleHashChange, 350);

      return () => {
        clearTimeout(initialHashTimer);
        clearAllTimers();
        bc?.close();
        window.removeEventListener('hashchange', handleHashChange);
        window.removeEventListener(DOTWORK_DEEP_LINK_EVENT, handleDeepLinkEvent);
        window.removeEventListener('focus', callbacks.onWindowSeen);
        document.removeEventListener('visibilitychange', callbacks.onWindowSeen);
        window.removeEventListener('pointerdown', callbacks.onPointerDown);
        window.removeEventListener('pointerup', callbacks.onPointerUp);
        window.removeEventListener('wheel', callbacks.onWheel);
        window.removeEventListener('keydown', handleKeyDown);
        document.removeEventListener('click', handleDocumentClick, true);
      };
    },
  };
}
