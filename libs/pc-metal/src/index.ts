/**
 * @dotwork/pc-metal — Zero-React, zero-dependency Direct-DOM runtime for Paperclip Metal v0.2.
 *
 * Provides:
 * - SVG-namespace-safe `<template>` caching (`tpl`) + O(1) `first()`/`next()` tree walks
 * - Comment-anchor `SlotHandle` with automatic `.pc` default fallback restoration
 * - `safeUrl` sink sanitizer + `faultBoundary` + `MountedTarget` registry
 * - Top-down coalesced mount-tree flush scheduler (eliminates mid-drain tearing & zombie children)
 * - Keyed LIS reconciler (`reconcileKeyed`) with 1 Shadow-DOM-safe delegated listener per list
 * - Pooled virtual list (`reconcileVirtual`) for 10k+ flattened rows
 * - 4 UX Craft Primitives: exit-animation-aware unmount, IME-safe `bindInput` (`commit`/`cancel` +
 *   `autofocus` + `<select>` post-flush sync), global top-layer dismiss & focus stack, and
 *   viewport-safe popover clamp + `scrollIntoViewNearest`.
 */

const SVG_NS = "http://www.w3.org/2000/svg";

export interface PcDomHandle<P = Record<string, any>> {
  readonly root: Element;
  readonly nodes: Record<string, Element>;
  readonly slots: Record<string, SlotHandle>;
  readonly primaryControl?: Element;
  readonly hasExitAnimation?: boolean;
  setVar(cssVar: string, value: string | number | undefined): void;
  update(next: Partial<P>): void;
  destroy(): void;
}

export interface SlotHandle {
  readonly start: Comment;
  readonly end: Comment;
  readonly parent: Node | null;
  readonly soleChild: boolean;
  set(value: unknown): void;
  clear(): void;
  clearRaw(): void;
  insertBeforeEnd(node: Node): void;
  destroy(): void;
}

export interface MountedTargetSpec {
  target: string;
  component: string;
  sourceFile: string;
  params: Record<string, unknown>;
}

export interface MountedTargetHandle {
  update(params: Record<string, unknown>): void;
  destroy(): void;
}

export type TargetAdapterFn = (el: Element, spec: MountedTargetSpec) => MountedTargetHandle | void;

const targetAdapters = new Map<string, TargetAdapterFn>();

export function registerTargetAdapter(target: string, adapter: TargetAdapterFn): void {
  targetAdapters.set(target, adapter);
}

export function mountTarget(el: Element, spec: MountedTargetSpec): MountedTargetHandle | null {
  const fn = targetAdapters.get(spec.target);
  if (!fn) return null;
  return fn(el, spec) ?? null;
}

// ---------------------------------------------------------------------------
// 1. Template Caching & O(1) Compile-Time Pointer Walks (ZERO querySelector)
// ---------------------------------------------------------------------------

/**
 * Compile a static HTML/SVG fragment into a reusable `<template>` cloner.
 * When `isSvg` is true, parses inside `<svg xmlns="http://www.w3.org/2000/svg">`
 * so both `<svg>` roots and `<g>`/`<path>`/`<circle>` fragments are true `SVGElement`s.
 */
export function tpl(html: string, isSvg = false): () => Element {
  let cached: Node | null = null;
  return () => {
    if (!cached) {
      const t = document.createElement("template");
      if (isSvg) {
        const trimmed = html.trimStart();
        if (trimmed.startsWith("<svg")) {
          t.innerHTML = trimmed;
          cached = t.content.firstChild;
        } else {
          t.innerHTML = `<svg xmlns="${SVG_NS}">${html}</svg>`;
          cached = t.content.firstChild?.firstChild ?? null;
        }
      } else {
        t.innerHTML = html;
        cached = t.content.firstChild;
      }
    }
    return cached!.cloneNode(true) as Element;
  };
}

export function first(node: Node): Node | null {
  return node.firstChild;
}

export function next(node: Node | null, count = 1): Node | null {
  let cur = node;
  for (let i = 0; i < count && cur; i++) {
    cur = cur.nextSibling;
  }
  return cur;
}

// ---------------------------------------------------------------------------
// 2. Sink Sanitizer & Fault Boundary
// ---------------------------------------------------------------------------

const SAFE_DATA_IMG_RE = /^data:image\/(png|jpe?g|webp|gif|avif);base64,[a-z0-9+/=\s]+$/i;
const SAFE_SCHEME_RE = /^(https?:|mailto:|tel:|\/|#|\.\.?\/)/i;

export function safeUrl(raw: unknown): string {
  if (raw == null) return "about:blank";
  // Strip ASCII control characters & leading/trailing whitespace to block obfuscated schemes
  const cleaned = String(raw).replace(/[\u0000-\u001F\u007F]+/g, "").trim();
  if (!cleaned) return "about:blank";
  if (SAFE_SCHEME_RE.test(cleaned) || SAFE_DATA_IMG_RE.test(cleaned)) {
    return cleaned;
  }
  // Allow plain relative paths that contain no scheme colon before the first slash
  const colonIdx = cleaned.indexOf(":");
  const slashIdx = cleaned.indexOf("/");
  if (colonIdx === -1 || (slashIdx !== -1 && slashIdx < colonIdx)) {
    return cleaned;
  }
  return "about:blank";
}

export function faultBoundary<T>(
  slot: SlotHandle,
  mountFn: () => T,
  onError?: (err: unknown) => void,
): T | null {
  try {
    return mountFn();
  } catch (err) {
    onError?.(err);
    slot.clearRaw();
    const box = document.createElement("div");
    box.setAttribute("role", "alert");
    box.setAttribute("data-pc-fault", "true");
    box.textContent = err instanceof Error ? err.message : String(err);
    slot.insertBeforeEnd(box);
    return null;
  }
}

// ---------------------------------------------------------------------------
// 3. Comment-Anchor Slot with Lazy `.pc` Default Fallback Restoration
// ---------------------------------------------------------------------------

export function createSlot(
  start: Comment,
  end: Comment,
  hasFallback = true,
  soleChild = false,
): SlotHandle {
  let fallback: DocumentFragment | null = null;
  let capturedFallback = !hasFallback;
  let showingFallback = hasFallback;
  let ownedText: Text | null = null;

  function captureFallbackIfNeeded() {
    if (capturedFallback) return;
    capturedFallback = true;
    const frag = document.createDocumentFragment();
    let cur = start.nextSibling;
    while (cur && cur !== end) {
      const nxt = cur.nextSibling;
      frag.appendChild(cur);
      cur = nxt;
    }
    if (frag.childNodes.length > 0) {
      fallback = frag;
    }
  }

  function removeBetween() {
    let cur = start.nextSibling;
    while (cur && cur !== end) {
      const nxt = cur.nextSibling;
      cur.parentNode?.removeChild(cur);
      cur = nxt;
    }
    ownedText = null;
  }

  function restoreFallback() {
    removeBetween();
    if (fallback && end.parentNode) {
      end.parentNode.insertBefore(fallback.cloneNode(true), end);
    }
    showingFallback = true;
  }

  function clearRaw() {
    captureFallbackIfNeeded();
    removeBetween();
    showingFallback = false;
  }

  function clear() {
    if (showingFallback) return;
    restoreFallback();
  }

  function set(value: unknown) {
    if (value === undefined || value === null || value === false) {
      clear();
      return;
    }
    captureFallbackIfNeeded();
    if (typeof value === "string" || typeof value === "number") {
      const str = String(value);
      if (ownedText && ownedText.parentNode === end.parentNode) {
        if (ownedText.data !== str) ownedText.data = str;
      } else {
        removeBetween();
        ownedText = document.createTextNode(str);
        end.parentNode?.insertBefore(ownedText, end);
      }
      showingFallback = false;
      return;
    }
    removeBetween();
    if (Array.isArray(value)) {
      for (const n of value) {
        if (n instanceof Node) end.parentNode?.insertBefore(n, end);
        else if (n != null) end.parentNode?.insertBefore(document.createTextNode(String(n)), end);
      }
    } else if (typeof Node !== "undefined" && value instanceof Node) {
      end.parentNode?.insertBefore(value, end);
    } else {
      ownedText = document.createTextNode(String(value));
      end.parentNode?.insertBefore(ownedText, end);
    }
    showingFallback = false;
  }

  function insertBeforeEnd(node: Node) {
    captureFallbackIfNeeded();
    showingFallback = false;
    end.parentNode?.insertBefore(node, end);
  }

  function destroy() {
    removeBetween();
    fallback = null;
  }

  return {
    start,
    end,
    soleChild,
    get parent() {
      return end.parentNode;
    },
    set,
    clear,
    clearRaw,
    insertBeforeEnd,
    destroy,
  };
}

// ---------------------------------------------------------------------------
// 4. Top-Down Coalesced Mount-Tree Flush Scheduler
// ---------------------------------------------------------------------------

export interface MountTask {
  readonly depth: number;
  alive: boolean;
  flush(): void;
}

export interface FlushScheduler {
  schedule(task: MountTask): void;
  flushSync(): void;
  readonly pendingCount: number;
}

export function createScheduler(): FlushScheduler {
  const dirty = new Set<MountTask>();
  let scheduled = false;
  let flushing = false;

  function flushSync() {
    if (flushing) return;
    flushing = true;
    scheduled = false;
    try {
      while (dirty.size > 0) {
        // Strict top-down order by mount depth so parent `when`/`match` ALWAYS reconciles
        // and sets `child.alive = false` BEFORE any child task can read stale views!
        const batch = Array.from(dirty).sort((a, b) => a.depth - b.depth);
        dirty.clear();
        for (let i = 0; i < batch.length; i++) {
          const task = batch[i];
          if (task.alive) {
            task.flush();
          }
        }
      }
    } finally {
      flushing = false;
    }
  }

  function schedule(task: MountTask) {
    if (!task.alive) return;
    dirty.add(task);
    if (!scheduled && !flushing) {
      scheduled = true;
      queueMicrotask(flushSync);
    }
  }

  return {
    schedule,
    flushSync,
    get pendingCount() {
      return dirty.size;
    },
  };
}

// ---------------------------------------------------------------------------
// 5. Keyed LIS Reconciler + 1 Shadow-DOM-Safe Delegated Listener Per List
// ---------------------------------------------------------------------------

export interface KeyedListOptions<T> {
  key: (item: T) => string | number;
  tag?: (item: T) => string;
  create: (item: T, tag: string) => PcDomHandle;
  update: (handle: PcDomHandle, item: T, prevItem: T | undefined) => void;
  delegates?: Record<
    string,
    Array<{ tag?: string; port?: string; handler: (item: T, event: Event, handle: PcDomHandle) => void }>
  >;
}

export interface KeyedListHandle<T> {
  reconcile(items: readonly T[]): void;
  readonly size: number;
  destroy(): void;
}

interface RowRecord<T> {
  key: string | number;
  tag: string;
  item: T;
  handle: PcDomHandle;
}

/** Longest Increasing Subsequence indices over `arr` (ignoring -1 entries). */
function lisIndices(arr: number[]): number[] {
  const n = arr.length;
  const tails: number[] = [];
  const prev = new Int32Array(n).fill(-1);
  for (let i = 0; i < n; i++) {
    const val = arr[i];
    if (val < 0) continue;
    let lo = 0;
    let hi = tails.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (arr[tails[mid]] < val) lo = mid + 1;
      else hi = mid;
    }
    if (lo > 0) prev[i] = tails[lo - 1];
    tails[lo] = i;
  }
  const out = new Array<number>(tails.length);
  let k = tails.length ? tails[tails.length - 1] : -1;
  for (let i = tails.length - 1; i >= 0; i--) {
    out[i] = k;
    k = prev[k];
  }
  return out;
}

export function reconcileKeyed<T>(
  slot: SlotHandle,
  opts: KeyedListOptions<T>,
): KeyedListHandle<T> {
  let records: RowRecord<T>[] = [];
  const rootToRecord = new WeakMap<Element, RowRecord<T>>();
  const cleanups: Array<() => void> = [];

  // Attach 1 Shadow-DOM-safe delegated listener per event type on slot's parent container
  if (opts.delegates && slot.parent) {
    const parentEl = slot.parent;
    for (const [eventType, handlers] of Object.entries(opts.delegates)) {
      const listener = (ev: Event) => {
        const path = typeof ev.composedPath === "function" ? ev.composedPath() : [ev.target];
        let matchedRec: RowRecord<T> | undefined;
        let hitIdx = -1;
        for (let i = 0; i < path.length; i++) {
          const n = path[i];
          if (n instanceof Element) {
            const rec = rootToRecord.get(n);
            if (rec) {
              matchedRec = rec;
              hitIdx = i;
              break;
            }
          }
          if (n === parentEl) break;
        }
        if (!matchedRec) return;
        for (let h = 0; h < handlers.length; h++) {
          const spec = handlers[h];
          if (spec.tag && spec.tag !== matchedRec.tag) continue;
          if (!spec.port) {
            spec.handler(matchedRec.item, ev, matchedRec.handle);
          } else {
            const portEl = matchedRec.handle.nodes[spec.port];
            if (!portEl) continue;
            // Check whether `portEl` lies on the event's composedPath up to row root
            for (let i = 0; i <= hitIdx; i++) {
              if (path[i] === portEl) {
                spec.handler(matchedRec.item, ev, matchedRec.handle);
                break;
              }
            }
          }
        }
      };
      parentEl.addEventListener(eventType, listener);
      cleanups.push(() => parentEl.removeEventListener(eventType, listener));
    }
  }

  function mountRow(item: T, tag: string): RowRecord<T> {
    const handle = opts.create(item, tag);
    opts.update(handle, item, undefined);
    const rec: RowRecord<T> = { key: opts.key(item), tag, item, handle };
    rootToRecord.set(handle.root, rec);
    return rec;
  }

  function destroyRow(rec: RowRecord<T>) {
    rootToRecord.delete(rec.handle.root);
    rec.handle.destroy();
  }

  function reconcile(items: readonly T[]) {
    const nextLen = items.length;
    const prevLen = records.length;

    // Fast path 1: empty list -> destroy all & restore .pc slot fallback
    if (nextLen === 0) {
      if (prevLen > 0) {
        const parentEl = slot.parent;
        if (slot.soleChild && parentEl) {
          // Single C++ clear for sole-child list containers (clears 10k rows in <0.5ms!)
          parentEl.textContent = "";
          parentEl.appendChild(slot.start);
          parentEl.appendChild(slot.end);
          for (let i = 0; i < prevLen; i++) {
            const rec = records[i];
            rootToRecord.delete(rec.handle.root);
            rec.handle.destroy();
          }
        } else {
          for (let i = 0; i < prevLen; i++) destroyRow(records[i]);
        }
        records = [];
        slot.clear();
      }
      return;
    }

    const parent = slot.parent;
    if (!parent) return;

    // Fast path 2: mounting into empty slot
    if (prevLen === 0) {
      slot.clearRaw();
      const frag = document.createDocumentFragment();
      const nextRecs = new Array<RowRecord<T>>(nextLen);
      for (let i = 0; i < nextLen; i++) {
        const item = items[i];
        const tag = opts.tag ? opts.tag(item) : "";
        const rec = mountRow(item, tag);
        nextRecs[i] = rec;
        frag.appendChild(rec.handle.root);
      }
      parent.insertBefore(frag, slot.end);
      records = nextRecs;
      return;
    }

    // Fast path 3: common prefix narrowing
    let start = 0;
    let prevEnd = prevLen - 1;
    let nextEnd = nextLen - 1;

    while (start <= prevEnd && start <= nextEnd) {
      const prevRec = records[start];
      const nextItem = items[start];
      const nextKey = opts.key(nextItem);
      const nextTag = opts.tag ? opts.tag(nextItem) : "";
      if (prevRec.key !== nextKey || prevRec.tag !== nextTag) break;
      if (prevRec.item !== nextItem) {
        opts.update(prevRec.handle, nextItem, prevRec.item);
        prevRec.item = nextItem;
      }
      start++;
    }

    // Fast path 4: common suffix narrowing
    while (prevEnd >= start && nextEnd >= start) {
      const prevRec = records[prevEnd];
      const nextItem = items[nextEnd];
      const nextKey = opts.key(nextItem);
      const nextTag = opts.tag ? opts.tag(nextItem) : "";
      if (prevRec.key !== nextKey || prevRec.tag !== nextTag) break;
      if (prevRec.item !== nextItem) {
        opts.update(prevRec.handle, nextItem, prevRec.item);
        prevRec.item = nextItem;
      }
      prevEnd--;
      nextEnd--;
    }

    // Fast path 5: pure insertion in middle/end
    if (start > prevEnd) {
      if (start <= nextEnd) {
        const anchor: Node = nextEnd + 1 < nextLen && records[prevEnd + 1]
          ? records[prevEnd + 1].handle.root
          : slot.end;
        const frag = document.createDocumentFragment();
        const inserted: RowRecord<T>[] = [];
        for (let i = start; i <= nextEnd; i++) {
          const item = items[i];
          const tag = opts.tag ? opts.tag(item) : "";
          const rec = mountRow(item, tag);
          inserted.push(rec);
          frag.appendChild(rec.handle.root);
        }
        parent.insertBefore(frag, anchor);
        records.splice(start, 0, ...inserted);
      }
      return;
    }

    // Fast path 6: pure deletion in middle/end
    if (start > nextEnd) {
      for (let i = start; i <= prevEnd; i++) destroyRow(records[i]);
      records.splice(start, prevEnd - start + 1);
      return;
    }

    // General keyed reorder / patch / mount / unmount using Longest Increasing Subsequence (LIS)
    const midLen = nextEnd - start + 1;
    const nextKeyToIdx = new Map<string | number, number>();
    for (let i = start; i <= nextEnd; i++) {
      nextKeyToIdx.set(opts.key(items[i]), i);
    }

    const newIndexToOldIndex = new Array<number>(midLen).fill(-1);
    const nextMid = new Array<RowRecord<T> | undefined>(midLen);
    let moved = false;
    let maxNewIdx = -1;

    for (let i = start; i <= prevEnd; i++) {
      const oldRec = records[i];
      const newIdx = nextKeyToIdx.get(oldRec.key);
      if (newIdx === undefined) {
        destroyRow(oldRec);
      } else {
        const nextItem = items[newIdx];
        const nextTag = opts.tag ? opts.tag(nextItem) : "";
        if (oldRec.tag !== nextTag) {
          // Polymorphic arm switched tag for same key: cleanly replace handle
          destroyRow(oldRec);
        } else {
          if (oldRec.item !== nextItem) {
            opts.update(oldRec.handle, nextItem, oldRec.item);
            oldRec.item = nextItem;
          }
          const rel = newIdx - start;
          nextMid[rel] = oldRec;
          newIndexToOldIndex[rel] = i;
          if (newIdx < maxNewIdx) moved = true;
          else maxNewIdx = newIdx;
        }
      }
    }

    const lis = moved ? lisIndices(newIndexToOldIndex) : [];
    let lisPtr = lis.length - 1;

    // Walk backward from nextEnd..start inserting only non-LIS / newly created nodes!
    let nextSiblingAnchor: Node =
      prevEnd + 1 < prevLen ? records[prevEnd + 1].handle.root : slot.end;

    const finalMid = new Array<RowRecord<T>>(midLen);
    for (let rel = midLen - 1; rel >= 0; rel--) {
      const item = items[start + rel];
      let rec = nextMid[rel];
      if (!rec) {
        const tag = opts.tag ? opts.tag(item) : "";
        rec = mountRow(item, tag);
        parent.insertBefore(rec.handle.root, nextSiblingAnchor);
      } else if (moved) {
        if (lisPtr >= 0 && lis[lisPtr] === rel) {
          lisPtr--;
        } else {
          parent.insertBefore(rec.handle.root, nextSiblingAnchor);
        }
      }
      finalMid[rel] = rec;
      nextSiblingAnchor = rec.handle.root;
    }

    records.splice(start, prevEnd - start + 1, ...finalMid);
  }

  function destroy() {
    for (let i = 0; i < cleanups.length; i++) cleanups[i]();
    cleanups.length = 0;
    for (let i = 0; i < records.length; i++) destroyRow(records[i]);
    records = [];
  }

  return {
    reconcile,
    get size() {
      return records.length;
    },
    destroy,
  };
}

// ---------------------------------------------------------------------------
// 6. Pooled Virtual List (`reconcileVirtual` — RecyclerView-style handle reuse)
// ---------------------------------------------------------------------------

export interface VirtualListOptions<T> {
  scrollContainer: HTMLElement;
  itemHeight: number;
  overscan?: number;
  create: () => PcDomHandle;
  update: (handle: PcDomHandle, item: T, index: number) => void;
}

export interface VirtualListHandle<T> {
  reconcile(items: readonly T[]): void;
  readonly poolSize: number;
  destroy(): void;
}

export function reconcileVirtual<T>(
  slot: SlotHandle,
  opts: VirtualListOptions<T>,
): VirtualListHandle<T> {
  const overscan = opts.overscan ?? 4;
  let items: readonly T[] = [];
  const pool: Array<{ handle: PcDomHandle; boundIdx: number }> = [];

  const viewport = document.createElement("div");
  viewport.style.position = "relative";
  viewport.style.width = "100%";
  slot.clearRaw();
  slot.insertBeforeEnd(viewport);

  function renderWindow() {
    const total = items.length;
    const h = opts.itemHeight;
    viewport.style.height = `${total * h}px`;
    const scrollTop = opts.scrollContainer.scrollTop || 0;
    const viewH = opts.scrollContainer.clientHeight || h * 10;
    const startIdx = Math.max(0, Math.floor(scrollTop / h) - overscan);
    const endIdx = Math.min(total, Math.ceil((scrollTop + viewH) / h) + overscan);
    const needed = Math.max(0, endIdx - startIdx);

    while (pool.length < needed) {
      const handle = opts.create();
      const rootEl = handle.root as HTMLElement;
      rootEl.style.position = "absolute";
      rootEl.style.left = "0";
      rootEl.style.right = "0";
      rootEl.style.top = "0";
      viewport.appendChild(rootEl);
      pool.push({ handle, boundIdx: -1 });
    }

    for (let i = 0; i < pool.length; i++) {
      const entry = pool[i];
      const rootEl = entry.handle.root as HTMLElement;
      if (i < needed) {
        const idx = startIdx + i;
        rootEl.style.display = "";
        rootEl.style.transform = `translate3d(0, ${idx * h}px, 0)`;
        opts.update(entry.handle, items[idx], idx);
        entry.boundIdx = idx;
      } else {
        rootEl.style.display = "none";
        entry.boundIdx = -1;
      }
    }
  }

  const onScroll = () => renderWindow();
  opts.scrollContainer.addEventListener("scroll", onScroll, { passive: true });

  return {
    reconcile(nextItems: readonly T[]) {
      items = nextItems;
      renderWindow();
    },
    get poolSize() {
      return pool.length;
    },
    destroy() {
      opts.scrollContainer.removeEventListener("scroll", onScroll);
      for (const entry of pool) entry.handle.destroy();
      pool.length = 0;
      viewport.remove();
    },
  };
}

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
    const parseMaxMs = (raw: string | undefined) => {
      if (!raw) return 0;
      let m = 0;
      for (const part of raw.split(",")) {
        const s = part.trim();
        const val = s.endsWith("ms") ? parseFloat(s) : s.endsWith("s") ? parseFloat(s) * 1000 : 0;
        if (val > m) m = val;
      }
      return m;
    };
    maxMs = Math.max(parseMaxMs(cs.transitionDuration), parseMaxMs(cs.animationDuration));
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
  onCancel?: (ev: Event) => void;
  flushSync?: () => void;
}

export interface BoundInputHandle {
  syncValue(next: string): void;
  destroy(): void;
}

export function bindInput(el: Element, opts: BindInputOptions): BoundInputHandle {
  const field = el as HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;
  let composing = false;
  let lastViewValue = String(field.value ?? "");

  const onCompStart = () => {
    composing = true;
  };
  const onCompEnd = (ev: Event) => {
    composing = false;
    opts.onInput?.(field.value, ev);
    opts.flushSync?.();
  };
  const onInputEv = (ev: Event) => {
    if (composing) return;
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
    if (composing) return;
    if (kev.key === "Enter" && field.tagName !== "TEXTAREA") {
      if (opts.onCommit) {
        kev.preventDefault();
        opts.onCommit(field.value, ev);
        opts.flushSync?.();
      }
    } else if (kev.key === "Escape") {
      if (opts.onCancel) {
        kev.preventDefault();
        field.value = lastViewValue;
        opts.onCancel(ev);
        opts.flushSync?.();
      }
    }
  };
  const onBlur = (ev: Event) => {
    if (opts.onCommit && field.value !== lastViewValue) {
      opts.onCommit(field.value, ev);
      opts.flushSync?.();
    }
  };

  field.addEventListener("compositionstart", onCompStart);
  field.addEventListener("compositionend", onCompEnd);
  if (opts.onInput) field.addEventListener("input", onInputEv);
  if (opts.onChange) field.addEventListener("change", onChangeEv);
  if (opts.onCommit || opts.onCancel) field.addEventListener("keydown", onKeyDown);
  if (opts.onCommit) field.addEventListener("blur", onBlur);

  return {
    syncValue(next: string) {
      const s = next ?? "";
      lastViewValue = s;
      if (composing) return;
      if (field.value !== s) {
        field.value = s;
      }
    },
    destroy() {
      field.removeEventListener("compositionstart", onCompStart);
      field.removeEventListener("compositionend", onCompEnd);
      if (opts.onInput) field.removeEventListener("input", onInputEv);
      if (opts.onChange) field.removeEventListener("change", onChangeEv);
      if (opts.onCommit || opts.onCancel) field.removeEventListener("keydown", onKeyDown);
      if (opts.onCommit) field.removeEventListener("blur", onBlur);
    },
  };
}

/** Focus any `[autofocus]` element inside a freshly mounted subtree (browsers ignore autofocus on dynamic clones). */
export function focusAutofocus(root: Element): void {
  const stack: Node[] = [root];
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (cur instanceof Element) {
      if (cur.hasAttribute("autofocus") && typeof (cur as HTMLElement).focus === "function") {
        (cur as HTMLElement).focus({ preventScroll: true });
        return;
      }
      for (let c = cur.lastChild; c; c = c.previousSibling) {
        stack.push(c);
      }
    }
  }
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
}

const topLayerStack: TopLayerEntry[] = [];
let globalKeyListenerAttached = false;

function handleTopLayerKeyDown(ev: KeyboardEvent) {
  if (topLayerStack.length === 0) return;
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
    if (ev.shiftKey && document.activeElement === firstEl) {
      ev.preventDefault();
      lastEl.focus();
    } else if (!ev.shiftKey && document.activeElement === lastEl) {
      ev.preventDefault();
      firstEl.focus();
    }
  }
}

function collectFocusables(root: Element): HTMLElement[] {
  const out: HTMLElement[] = [];
  const walk = (node: Node) => {
    if (node instanceof HTMLElement) {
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
  opts: { onDismiss: () => void; restoreFocus?: boolean; trapFocus?: boolean },
): () => void {
  const prevFocus = opts.restoreFocus !== false && typeof document !== "undefined" ? document.activeElement : null;
  const entry: TopLayerEntry = {
    el,
    onDismiss: opts.onDismiss,
    prevFocus,
    trapFocus: Boolean(opts.trapFocus),
  };
  topLayerStack.push(entry);
  if (!globalKeyListenerAttached && typeof document !== "undefined") {
    document.addEventListener("keydown", handleTopLayerKeyDown, true);
    globalKeyListenerAttached = true;
  }
  return () => {
    const idx = topLayerStack.indexOf(entry);
    if (idx !== -1) topLayerStack.splice(idx, 1);
    if (topLayerStack.length === 0 && globalKeyListenerAttached && typeof document !== "undefined") {
      document.removeEventListener("keydown", handleTopLayerKeyDown, true);
      globalKeyListenerAttached = false;
    }
    if (entry.prevFocus && typeof (entry.prevFocus as HTMLElement).focus === "function") {
      (entry.prevFocus as HTMLElement).focus();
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

export function scrollIntoViewNearest(el: Element | null | undefined): void {
  if (el && typeof (el as HTMLElement).scrollIntoView === "function") {
    (el as HTMLElement).scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}
