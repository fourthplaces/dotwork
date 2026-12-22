import type { PcDomHandle } from "./targets.ts";

// ---------------------------------------------------------------------------
// 7. Four UX Craft Primitives
// ---------------------------------------------------------------------------

/**
 * Craft #1: Exit-animation-aware `when` unmount.
 * Waits for CSS transition/animation when duration > 0; destroys synchronously when 0s.
 * Returns a `cancel()` handle in case `when` flips back `true` mid-exit.
 */
export function unmountWithExit(
  handle: PcDomHandle,
  onFinished?: () => void,
): { cancel: () => void } {
  // Fast path: compile-time `hasExitAnimation === false` skips `getComputedStyle(el)` completely,
  // avoiding forced synchronous style recalc across sibling DOM trees!
  if (handle.hasExitAnimation === false) {
    handle.destroy();
    onFinished?.();
    return { cancel() {} };
  }

  const el = handle.root as HTMLElement;
  let cancelled = false;
  let finished = false;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const finalize = () => {
    if (finished || cancelled) return;
    finished = true;
    el.removeEventListener("transitionend", onEnd);
    el.removeEventListener("animationend", onEnd);
    if (timer !== null) clearTimeout(timer);
    handle.destroy();
    onFinished?.();
  };

  const onEnd = (ev: Event) => {
    if (ev.target === el) finalize();
  };

  el.setAttribute("data-pc-exiting", "");
  el.classList.add("v-exiting");

  let maxMs = 0;
  if (typeof getComputedStyle === "function") {
    const cs = getComputedStyle(el);
    const parseList = (raw: string | undefined): number[] => {
      if (!raw) return [0];
      return raw.split(",").map((part) => {
        const s = part.trim();
        return s.endsWith("ms") ? parseFloat(s) || 0 : s.endsWith("s") ? (parseFloat(s) || 0) * 1000 : 0;
      });
    };
    const parseMaxCombined = (durRaw: string | undefined, delayRaw: string | undefined) => {
      const durs = parseList(durRaw);
      const delays = parseList(delayRaw);
      let m = 0;
      for (let i = 0; i < durs.length; i++) {
        const dur = durs[i];
        if (dur > 0) {
          const total = dur + Math.max(0, delays[i % delays.length] ?? 0);
          if (total > m) m = total;
        }
      }
      return m;
    };
    maxMs = Math.max(
      parseMaxCombined(cs.transitionDuration, cs.transitionDelay),
      parseMaxCombined(cs.animationDuration, cs.animationDelay),
    );
  }

  if (maxMs <= 0) {
    finalize();
  } else {
    el.addEventListener("transitionend", onEnd);
    el.addEventListener("animationend", onEnd);
    timer = setTimeout(finalize, maxMs + 50);
  }

  return {
    cancel() {
      cancelled = true;
      el.removeEventListener("transitionend", onEnd);
      el.removeEventListener("animationend", onEnd);
      if (timer !== null) clearTimeout(timer);
      el.removeAttribute("data-pc-exiting");
      el.classList.remove("v-exiting");
    },
  };
}

/**
 * Craft #2: Rock-solid IME-safe `bindInput` (`input`/`change`/`commit`/`cancel`,
 * `<select>` post-flush sync, `form.submit` preventDefault, and `autofocus` on mount).
 */
export interface BindInputOptions {
  onInput?: (value: string, ev: Event) => void;
  onChange?: (value: string, ev: Event) => void;
  onCommit?: (value: string, ev: Event) => void;
  /** Enter key without blur-commit (ideal for search/command boxes). */
  onEnter?: (value: string, ev: Event) => void;
  /** Cmd+Enter / Ctrl+Enter secondary submit action. */
  onAltEnter?: (value: string, ev: Event) => void;
  onCancel?: (ev: Event) => void;
  /** Blur without committing (ideal for cancel-on-blur inline rename inputs). */
  onBlur?: (ev: Event) => void;
  /** ArrowDown list navigation (IME-safe, calls preventDefault). */
  onMoveNext?: (ev: Event) => void;
  /** ArrowUp list navigation (IME-safe, calls preventDefault). */
  onMovePrev?: (ev: Event) => void;
  /** Tab semantic action (IME-safe, calls preventDefault; ignores Shift+Tab so reverse focus trap works). */
  onTab?: (ev: Event) => void;
  /** Cmd+, / Ctrl+, settings shortcut while input is focused. */
  onSettings?: (ev: Event) => void;
  flushSync?: () => void;
}

export interface BoundInputHandle {
  syncValue(next: string): void;
  destroy(): void;
}

export function bindInput(el: Element, opts: BindInputOptions): BoundInputHandle {
  const field = el as HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;
  let composing = false;
  let focused = false;
  let dirty = false;
  let settled = false;
  let committedValue = String(field.value ?? "");
  let lastEmittedValue: string | null = null;

  const onFocus = () => {
    focused = true;
    settled = false;
    lastEmittedValue = null;
  };
  const onCompStart = () => {
    composing = true;
    settled = false;
  };
  const onCompEnd = (ev: Event) => {
    composing = false;
    dirty = true;
    settled = false;
    lastEmittedValue = field.value;
    opts.onInput?.(field.value, ev);
    opts.flushSync?.();
  };
  const onInputEv = (ev: Event) => {
    if (composing) return;
    dirty = true;
    settled = false;
    lastEmittedValue = field.value;
    opts.onInput?.(field.value, ev);
    opts.flushSync?.();
  };
  const onChangeEv = (ev: Event) => {
    if (composing) return;
    opts.onChange?.(field.value, ev);
    opts.flushSync?.();
  };
  const onKeyDown = (ev: Event) => {
    const kev = ev as KeyboardEvent;
    // Guard active IME composition AND WebKit/Safari post-compositionend IME Enter (keyCode === 229).
    if (composing || kev.isComposing || kev.keyCode === 229) {
      return;
    }
    const isTextarea = field.tagName === "TEXTAREA";
    if (kev.key === "Enter" && (!isTextarea || !kev.shiftKey)) {
      if ((kev.metaKey || kev.ctrlKey) && opts.onAltEnter) {
        kev.preventDefault();
        kev.stopPropagation();
        settled = true;
        opts.onAltEnter(field.value, ev);
        opts.flushSync?.();
      } else if (opts.onEnter) {
        kev.preventDefault();
        kev.stopPropagation();
        settled = true;
        opts.onEnter(field.value, ev);
        opts.flushSync?.();
      } else if (!isTextarea && opts.onCommit) {
        kev.preventDefault();
        dirty = false;
        settled = true;
        committedValue = field.value;
        opts.onCommit(field.value, ev);
        opts.flushSync?.();
      }
    } else if (kev.key === "," && (kev.metaKey || kev.ctrlKey) && opts.onSettings) {
      kev.preventDefault();
      kev.stopPropagation();
      opts.onSettings(ev);
      opts.flushSync?.();
    } else if (kev.key === "ArrowDown" && opts.onMoveNext) {
      kev.preventDefault();
      opts.onMoveNext(ev);
      opts.flushSync?.();
    } else if (kev.key === "ArrowUp" && opts.onMovePrev) {
      kev.preventDefault();
      opts.onMovePrev(ev);
      opts.flushSync?.();
    } else if (kev.key === "Tab" && !kev.shiftKey && opts.onTab) {
      kev.preventDefault();
      kev.stopPropagation();
      opts.onTab(ev);
      opts.flushSync?.();
    } else if (kev.key === "Escape") {
      if (opts.onCancel) {
        kev.preventDefault();
        kev.stopPropagation();
        dirty = false;
        settled = true;
        field.value = committedValue;
        opts.onCancel(ev);
        opts.flushSync?.();
      }
    }
  };
  const onBlur = (ev: Event) => {
    focused = false;
    if (settled) {
      dirty = false;
      return;
    }
    if (opts.onCommit && dirty) {
      dirty = false;
      settled = true;
      committedValue = field.value;
      opts.onCommit(field.value, ev);
      opts.flushSync?.();
    } else if (opts.onBlur && !composing) {
      dirty = false;
      settled = true;
      opts.onBlur(ev);
      opts.flushSync?.();
    }
  };

  const needsKeyDown = Boolean(
    opts.onCommit || opts.onEnter || opts.onAltEnter || opts.onCancel || opts.onMoveNext || opts.onMovePrev || opts.onTab || opts.onSettings,
  );
  field.addEventListener("focus", onFocus);
  field.addEventListener("compositionstart", onCompStart);
  field.addEventListener("compositionend", onCompEnd);
  if (opts.onInput || opts.onCommit) field.addEventListener("input", onInputEv);
  if (opts.onChange) field.addEventListener("change", onChangeEv);
  if (needsKeyDown) field.addEventListener("keydown", onKeyDown);
  if (opts.onCommit || opts.onBlur) field.addEventListener("blur", onBlur);

  return {
    syncValue(next: string) {
      const s = next ?? "";
      if (!focused && !dirty) {
        committedValue = s;
      }
      if (composing) return;
      if (focused && lastEmittedValue !== null && s === lastEmittedValue && field.value !== s) {
        return;
      }
      if (field.value !== s) {
        field.value = s;
      }
    },
    destroy() {
      field.removeEventListener("focus", onFocus);
      field.removeEventListener("compositionstart", onCompStart);
      field.removeEventListener("compositionend", onCompEnd);
      if (opts.onInput || opts.onCommit) field.removeEventListener("input", onInputEv);
      if (opts.onChange) field.removeEventListener("change", onChangeEv);
      if (needsKeyDown) field.removeEventListener("keydown", onKeyDown);
      if (opts.onCommit || opts.onBlur) field.removeEventListener("blur", onBlur);
    },
  };
}

/** Focus any `[autofocus]` element inside a freshly mounted subtree (browsers ignore autofocus on dynamic clones). */
export function focusAutofocus(root: Element): boolean {
  const stack: Node[] = [root];
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (cur instanceof Element) {
      if (cur.hasAttribute("autofocus") && typeof (cur as HTMLElement).focus === "function") {
        (cur as HTMLElement).focus({ preventScroll: true });
        if (typeof (cur as HTMLInputElement).select === "function") {
          (cur as HTMLInputElement).select();
        }
        return true;
      }
      for (let c = cur.lastChild; c; c = c.previousSibling) {
        stack.push(c);
      }
    }
  }
  return false;
}

/**
 * Craft #3: Global Top-Layer Dismiss & Focus Stack.
 * `Escape` dismisses ONLY the topmost modal/popover; restores trigger focus on close.
 */
interface TopLayerEntry {
  el: Element;
  onDismiss: () => void;
  prevFocus: Element | null;
  trapFocus: boolean;
  dismissOnOutsidePointer: boolean;
  armed: boolean;
}

const topLayerStack: TopLayerEntry[] = [];
let globalKeyListenerAttached = false;

function nodeInside(container: Element, target: Node | null): boolean {
  if (!target) return false;
  if (typeof container.contains === "function") return container.contains(target);
  let cur: Node | null = target;
  while (cur) {
    if (cur === container) return true;
    cur = cur.parentNode;
  }
  return false;
}

function handleTopLayerPointerDown(ev: Event) {
  if (topLayerStack.length === 0) return;
  const top = topLayerStack[topLayerStack.length - 1];
  if (!top.dismissOnOutsidePointer || !top.armed) return;
  const target = (ev.target as Node | null) ?? null;
  if (target && !nodeInside(top.el, target)) {
    top.onDismiss();
  }
}

function handleTopLayerKeyDown(ev: KeyboardEvent) {
  if (topLayerStack.length === 0) return;
  if (ev.isComposing || ev.defaultPrevented) return;
  const top = topLayerStack[topLayerStack.length - 1];
  if (ev.key === "Escape") {
    ev.preventDefault();
    ev.stopPropagation();
    top.onDismiss();
  } else if (ev.key === "Tab" && top.trapFocus) {
    const focusables = collectFocusables(top.el);
    if (focusables.length === 0) return;
    const firstEl = focusables[0];
    const lastEl = focusables[focusables.length - 1];
    const rootNode = typeof top.el.getRootNode === "function" ? top.el.getRootNode() : null;
    const active = (rootNode && "activeElement" in rootNode
      ? (rootNode as Document | ShadowRoot).activeElement
      : null) ?? document.activeElement;
    const inside = nodeInside(top.el, active);
    if (!inside) {
      ev.preventDefault();
      ev.stopPropagation();
      (ev.shiftKey ? lastEl : firstEl).focus();
    } else if (ev.shiftKey && active === firstEl) {
      ev.preventDefault();
      ev.stopPropagation();
      lastEl.focus();
    } else if (!ev.shiftKey && active === lastEl) {
      ev.preventDefault();
      ev.stopPropagation();
      firstEl.focus();
    } else {
      ev.stopPropagation();
    }
  }
}

function isHiddenNode(el: HTMLElement): boolean {
  if (el.hidden || el.hasAttribute("inert")) return true;
  if (el.style?.display === "none" || el.style?.visibility === "hidden") return true;
  if (typeof getComputedStyle === "function") {
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility === "hidden") return true;
  }
  return false;
}

function collectFocusables(root: Element): HTMLElement[] {
  const out: HTMLElement[] = [];
  const walk = (node: Node) => {
    if (node instanceof HTMLElement) {
      if (isHiddenNode(node)) return;
      const tag = node.tagName;
      const disabled = (node as HTMLButtonElement).disabled;
      if (
        !disabled &&
        (tag === "BUTTON" ||
          tag === "INPUT" ||
          tag === "SELECT" ||
          tag === "TEXTAREA" ||
          (tag === "A" && node.hasAttribute("href")) ||
          node.tabIndex >= 0)
      ) {
        out.push(node);
      }
      for (let c = node.firstChild; c; c = c.nextSibling) walk(c);
    }
  };
  walk(root);
  return out;
}

export function pushTopLayer(
  el: Element,
  opts: { onDismiss: () => void; restoreFocus?: boolean; trapFocus?: boolean; dismissOnOutsidePointer?: boolean },
): () => void {
  const prevFocus = opts.restoreFocus !== false && typeof document !== "undefined" ? document.activeElement : null;
  const entry: TopLayerEntry = {
    el,
    onDismiss: opts.onDismiss,
    prevFocus,
    trapFocus: Boolean(opts.trapFocus),
    dismissOnOutsidePointer: Boolean(opts.dismissOnOutsidePointer),
    armed: false,
  };
  queueMicrotask(() => {
    entry.armed = true;
  });
  topLayerStack.push(entry);
  if (!globalKeyListenerAttached && typeof document !== "undefined") {
    document.addEventListener("keydown", handleTopLayerKeyDown, false);
    document.addEventListener("pointerdown", handleTopLayerPointerDown, false);
    globalKeyListenerAttached = true;
  }
  return () => {
    entry.armed = false;
    const idx = topLayerStack.indexOf(entry);
    const wasTop = idx === topLayerStack.length - 1;
    if (idx !== -1) topLayerStack.splice(idx, 1);
    if (topLayerStack.length === 0 && globalKeyListenerAttached && typeof document !== "undefined") {
      document.removeEventListener("keydown", handleTopLayerKeyDown, false);
      document.removeEventListener("pointerdown", handleTopLayerPointerDown, false);
      globalKeyListenerAttached = false;
    }
    const prev = entry.prevFocus as HTMLElement | null;
    if (wasTop && prev && prev.isConnected !== false && typeof prev.focus === "function") {
      prev.focus({ preventScroll: true });
    }
  };
}

/**
 * Craft #4: Viewport-safe popover clamp + `scrollIntoViewNearest`.
 */
export function positionPopover(popoverEl: HTMLElement, anchorEl: Element, gap = 6): void {
  const anchor = anchorEl.getBoundingClientRect();
  const pop = popoverEl.getBoundingClientRect();
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const margin = 8;

  let top = anchor.bottom + gap;
  if (top + pop.height > vh - margin && anchor.top - gap - pop.height >= margin) {
    top = anchor.top - gap - pop.height;
  }
  let left = anchor.left;
  if (left + pop.width > vw - margin) {
    left = Math.max(margin, vw - pop.width - margin);
  }
  left = Math.max(margin, left);
  top = Math.max(margin, top);

  popoverEl.style.position = "fixed";
  popoverEl.style.left = `${Math.round(left)}px`;
  popoverEl.style.top = `${Math.round(top)}px`;
}

export function parentHtmlElement(el: Node | null | undefined): HTMLElement | null {
  if (!el) return null;
  if ((el as HTMLElement).parentElement) return (el as HTMLElement).parentElement;
  const p = el.parentNode as HTMLElement | null | undefined;
  return p && (p.nodeType === 1 || typeof p.style === "object") ? p : null;
}

function scrollElementWithinNearestContainer(el: HTMLElement): boolean {
  if (typeof el.getBoundingClientRect !== "function") return false;
  const gcs = typeof getComputedStyle === "function" ? getComputedStyle : null;
  let cur = parentHtmlElement(el);
  while (cur) {
    const style = gcs ? gcs(cur) : cur.style;
    const oy = style?.overflowY ?? "";
    const ox = style?.overflowX ?? "";
    const canY =
      cur.clientHeight > 0 &&
      cur.scrollHeight > cur.clientHeight + 1 &&
      (oy === "auto" || oy === "scroll" || oy === "overlay");
    const canX =
      cur.clientWidth > 0 &&
      cur.scrollWidth > cur.clientWidth + 1 &&
      (ox === "auto" || ox === "scroll" || ox === "overlay" || cur.getAttribute?.("role") === "tablist");
    if (canY || canX) {
      if (typeof cur.getBoundingClientRect !== "function") return false;
      const box = el.getBoundingClientRect();
      const bounds = cur.getBoundingClientRect();
      if (canY) {
        if (box.top < bounds.top) cur.scrollTop -= Math.ceil(bounds.top - box.top);
        else if (box.bottom > bounds.bottom) cur.scrollTop += Math.ceil(box.bottom - bounds.bottom);
      }
      if (canX) {
        if (box.left < bounds.left) cur.scrollLeft -= Math.ceil(bounds.left - box.left);
        else if (box.right > bounds.right) cur.scrollLeft += Math.ceil(box.right - bounds.right);
      }
      return true;
    }
    cur = parentHtmlElement(cur);
  }
  return false;
}

export function scrollIntoViewNearest(el: Element | null | undefined): void {
  if (!el) return;
  const h = el as HTMLElement;
  const run = () => {
    if (h.isConnected === false) return;
    // Scroll only the nearest scrollable ancestor so outer split panes never shift.
    if (scrollElementWithinNearestContainer(h)) return;
    if (typeof h.scrollIntoView === "function") {
      h.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  };
  if (h.isConnected === false) {
    queueMicrotask(run);
    return;
  }
  run();
}
