import type { PcDomHandle, SlotHandle } from "./targets.ts";
import { focusAutofocus } from "./interaction.ts";
import {
  attachDelegates,
  attachRowSignals,
  type DelegateSpec,
  type RowSignalSpec,
} from "./keyedList.ts";
import {
  pcmCheckedKey,
  pcmClearSlot,
  pcmCommitSlotList,
  pcmFocusAutofocus,
  pcmIsSelected,
  pcmScrollNearest,
  type PcmDomHandle,
  type PcmDomRuntime,
  type PcmDomSlot,
} from "./pcmRuntime.ts";
// ---------------------------------------------------------------------------
// 6. Pooled Virtual List (`reconcileVirtual` — Polymorphic + Windowed + Delegated)
// ---------------------------------------------------------------------------

export interface VirtualWindowSource<T> {
  total: () => number;
  slice: (start: number, count: number) => readonly T[];
  /** Optional revision token for revision-consistent reads across `total`/`slice`/`indexOfKey`. */
  revision?: () => number;
  /** Optional O(1) key-to-index lookup in the same revision as `total()`/`slice()`. */
  indexOfKey?: (key: string) => number;
}

export interface VirtualListOptions<T> {
  scrollContainer: HTMLElement;
  /** Default uniform row height in logical px (used when `itemHeightFor` is omitted). */
  itemHeight: number;
  /** Optional inter-row gap in logical px (preserves `.pc` flex gap geometry in virtualized lists). */
  gap?: number;
  /** Optional per-item logical height resolver (enables exact mixed-height prefix-sum geometry). */
  itemHeightFor?: (item: T, index: number) => number;
  /** Optional stable logical row key (enables keyed visible rows + pinned-editor node identity). */
  key?: (item: T) => string;
  /** Optional predicate to pin stateful/editing rows across offscreen scrolling (bounded set). */
  isPinned?: (item: T, key: string) => boolean;
  /** Auto-correct per-tag height estimates from rendered DOM `getBoundingClientRect().height` (default true). */
  measureHeights?: boolean;
  overscan?: number;
  tag?: (item: T) => string;
  create: (item: T, tag: string) => PcDomHandle;
  update: (handle: PcDomHandle, item: T, prevItem: T | undefined) => void;
  delegates?: DelegateSpec<T>;
  signals?: RowSignalSpec<T>;
  window?: VirtualWindowSource<T>;
}

export interface VirtualListHandle<T> {
  reconcile(items?: readonly T[], forceUpdate?: boolean): void;
  /** Reveal an item by stable key (using prefix-sum offset) and re-render the visible window. */
  scrollToKey(key: string): boolean;
  readonly poolSize: number;
  /** Number of currently mounted visible + pinned row handles (bounded independent of total list size). */
  readonly liveCount: number;
  destroy(): void;
}

interface VirtualSlot<T> {
  handle: PcDomHandle;
  key: string | undefined;
  tag: string;
  item: T;
  visible: boolean;
  pinned: boolean;
  autofocused: boolean;
}

function getActiveElementInRoot(el: Element): Element | null {
  try {
    const root = el.getRootNode?.();
    if (root && "activeElement" in root) {
      return (root as Document | ShadowRoot).activeElement;
    }
  } catch {
    // ignore
  }
  return typeof document !== "undefined" ? document.activeElement : null;
}

function slotHasActiveFocus(rootEl: Element): boolean {
  const act = getActiveElementInRoot(rootEl);
  if (!act) return false;
  return act === rootEl || Boolean(rootEl.contains?.(act));
}

export function reconcileVirtual<T>(
  slot: SlotHandle,
  opts: VirtualListOptions<T>,
): VirtualListHandle<T> {
  const overscan = opts.overscan ?? 4;
  const gap = opts.gap ?? 0;
  const keyedMode = typeof opts.key === "function";
  const measureHeights = opts.measureHeights !== false;
  let items: readonly T[] = [];
  let destroyed = false;
  let measurePending = false;
  const measuredByTag = new Map<string, number>();
  const active: Array<VirtualSlot<T> | undefined> = [];
  const keyedSlots = new Map<string, VirtualSlot<T>>();
  const freeByTag = new Map<string, Array<VirtualSlot<T>>>();
  const allSlots: Array<VirtualSlot<T>> = [];
  const rootToSlot = new WeakMap<Element, VirtualSlot<T>>();
  const cleanups: Array<() => void> = [];

  // Cached mixed-height prefix-sum table (rebuilt only when total or items reference changes)
  let prefixSourceItems: readonly T[] | null = null;
  let prefixTotal = 0;
  let prefixOffsets: Float64Array | null = null;
  let prefixHeights: Float64Array | null = null;
  let totalHeightCache = 0;

  const viewport = document.createElement("div");
  viewport.style.position = "relative";
  viewport.style.width = "100%";
  viewport.style.flexShrink = "0";
  slot.clearRaw();
  slot.insertBeforeEnd(viewport);

  attachDelegates(viewport, opts.delegates, (el) => {
    const s = rootToSlot.get(el);
    return s && (s.visible || s.pinned) ? s : undefined;
  }, cleanups);

  function ensureGeometry(total: number) {
    const hasDynamicHeights = Boolean(opts.itemHeightFor) || measuredByTag.size > 0;
    if (!hasDynamicHeights) {
      prefixOffsets = null;
      prefixHeights = null;
      const stride = opts.itemHeight + gap;
      totalHeightCache = total > 0 ? total * stride - gap : 0;
      return;
    }
    if (!opts.window && prefixSourceItems === items && prefixTotal === total && prefixOffsets && prefixHeights) {
      return;
    }
    prefixSourceItems = opts.window ? null : items;
    prefixTotal = total;
    const offsets = new Float64Array(total + 1);
    const heights = new Float64Array(total);
    let y = 0;
    const allSlice = opts.window ? opts.window.slice(0, total) : items;
    for (let i = 0; i < total; i++) {
      const it = allSlice[i];
      let h = opts.itemHeight;
      if (it !== undefined) {
        const t = opts.tag ? opts.tag(it) : "";
        const measured = measuredByTag.get(t);
        h = measured !== undefined ? measured : (opts.itemHeightFor ? opts.itemHeightFor(it, i) : opts.itemHeight);
      }
      offsets[i] = y;
      heights[i] = h;
      y += h + (i + 1 < total ? gap : 0);
    }
    offsets[total] = y;
    prefixOffsets = offsets;
    prefixHeights = heights;
    totalHeightCache = y;
  }

  function maybeMeasureRow(rootEl: HTMLElement, item: T, idx: number, tag: string) {
    if (!measureHeights || destroyed || !rootEl.isConnected || typeof rootEl.getBoundingClientRect !== "function") {
      return;
    }
    const rectH = rootEl.getBoundingClientRect().height;
    if (!(rectH > 0) || !Number.isFinite(rectH)) return;
    const rounded = Math.round(rectH * 2) / 2;
    const assumed = measuredByTag.get(tag) ?? (opts.itemHeightFor ? opts.itemHeightFor(item, idx) : opts.itemHeight);
    if (Math.abs(rounded - assumed) >= 1) {
      measuredByTag.set(tag, rounded);
      prefixSourceItems = null;
      if (!measurePending) {
        measurePending = true;
        queueMicrotask(() => {
          measurePending = false;
          if (!destroyed) renderWindow(false);
        });
      }
    }
  }

  function offsetOfIndex(idx: number): number {
    if (prefixOffsets && idx >= 0 && idx < prefixOffsets.length) {
      return prefixOffsets[idx];
    }
    return idx * (opts.itemHeight + gap);
  }

  function findFirstIndexAtOrAfter(y: number, total: number): number {
    if (total === 0) return 0;
    if (!prefixOffsets || !prefixHeights) {
      const stride = Math.max(1, opts.itemHeight + gap);
      return Math.max(0, Math.min(total - 1, Math.floor(y / stride)));
    }
    let lo = 0;
    let hi = total - 1;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (prefixOffsets[mid] + prefixHeights[mid] <= y) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }

  function findLastIndexBefore(yEnd: number, total: number): number {
    if (total === 0) return 0;
    if (!prefixOffsets) {
      const stride = Math.max(1, opts.itemHeight + gap);
      return Math.min(total, Math.ceil(yEnd / stride));
    }
    let lo = 0;
    let hi = total;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (prefixOffsets[mid] < yEnd) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }

  function releaseSlot(s: VirtualSlot<T>) {
    s.visible = false;
    s.pinned = false;
    s.key = undefined;
    s.autofocused = false;
    (s.handle.root as HTMLElement).style.display = "none";
    let bucket = freeByTag.get(s.tag);
    if (!bucket) {
      bucket = [];
      freeByTag.set(s.tag, bucket);
    }
    bucket.push(s);
  }

  function acquireSlot(item: T, tag: string, key: string | undefined): VirtualSlot<T> {
    const bucket = freeByTag.get(tag);
    if (bucket && bucket.length > 0) {
      const s = bucket.pop()!;
      s.visible = true;
      s.pinned = false;
      s.key = key;
      s.autofocused = false;
      (s.handle.root as HTMLElement).style.display = "";
      return s;
    }
    const handle = opts.create(item, tag);
    const rootEl = handle.root as HTMLElement;
    rootEl.style.position = "absolute";
    rootEl.style.left = "0";
    rootEl.style.right = "0";
    rootEl.style.top = "0";
    viewport.appendChild(rootEl);
    const s: VirtualSlot<T> = { handle, key, tag, item, visible: true, pinned: false, autofocused: false };
    attachRowSignals(s, opts.signals);
    allSlots.push(s);
    rootToSlot.set(handle.root, s);
    return s;
  }

  function renderWindow(forceUpdate = false) {
    if (destroyed) return;
    const total = opts.window ? opts.window.total() : items.length;
    if (total === 0) {
      if (keyedMode) {
        for (const s of keyedSlots.values()) releaseSlot(s);
        keyedSlots.clear();
      } else {
        for (let i = 0; i < active.length; i++) {
          const cur = active[i];
          if (cur) {
            releaseSlot(cur);
            active[i] = undefined;
          }
        }
        active.length = 0;
      }
      viewport.style.height = "0px";
      if (viewport.parentNode) viewport.remove();
      slot.clear();
      return;
    }
    if (!viewport.parentNode) {
      slot.clearRaw();
      slot.insertBeforeEnd(viewport);
    }
    ensureGeometry(total);
    const totalHeight = totalHeightCache;
    viewport.style.height = `${totalHeight}px`;
    const viewH = opts.scrollContainer.clientHeight || (opts.itemHeight + gap) * 10;
    const maxScroll = Math.max(0, totalHeight - viewH);
    let scrollTop = opts.scrollContainer.scrollTop || 0;
    if (scrollTop > maxScroll) {
      scrollTop = maxScroll;
      opts.scrollContainer.scrollTop = maxScroll;
    }
    const firstVis = findFirstIndexAtOrAfter(scrollTop, total);
    const lastVis = findLastIndexBefore(scrollTop + viewH, total);
    const startIdx = Math.max(0, firstVis - overscan);
    const endIdx = Math.min(total, lastVis + overscan);
    const needed = Math.max(0, endIdx - startIdx);
    const slice = opts.window ? opts.window.slice(startIdx, needed) : null;

    if (!keyedMode) {
      for (let i = needed; i < active.length; i++) {
        const cur = active[i];
        if (cur) {
          releaseSlot(cur);
          active[i] = undefined;
        }
      }
      active.length = needed;

      for (let i = 0; i < needed; i++) {
        const idx = startIdx + i;
        const item = slice ? slice[i] : items[idx];
        if (item === undefined) continue;
        const tag = opts.tag ? opts.tag(item) : "";
        let s = active[i];
        let prevItem: T | undefined;
        if (!s || s.tag !== tag) {
          if (s) releaseSlot(s);
          s = acquireSlot(item, tag, undefined);
          active[i] = s;
        } else {
          prevItem = s.item;
        }
        const rootEl = s.handle.root as HTMLElement;
        rootEl.style.transform = `translate3d(0, ${offsetOfIndex(idx)}px, 0)`;
        if (forceUpdate || prevItem !== item) {
          s.item = item;
          opts.update(s.handle, item, prevItem);
        }
        maybeMeasureRow(rootEl, item, idx, tag);
      }
      return;
    }

    const getKey = opts.key!;
    const wantedVisible = new Map<string, { idx: number; item: T; tag: string }>();
    for (let i = 0; i < needed; i++) {
      const idx = startIdx + i;
      const item = slice ? slice[i] : items[idx];
      if (item === undefined) continue;
      const k = getKey(item);
      const tag = opts.tag ? opts.tag(item) : "";
      wantedVisible.set(k, { idx, item, tag });
    }

    const pinnedKeep = new Map<string, { idx: number; item: T; tag: string }>();
    let keyIndexMap: Map<string, number> | null = null;
    const resolveKeyIndex = (k: string): number => {
      if (opts.window?.indexOfKey) return opts.window.indexOfKey(k);
      if (!opts.window) {
        if (!keyIndexMap) {
          keyIndexMap = new Map<string, number>();
          for (let i = 0; i < items.length; i++) {
            keyIndexMap.set(getKey(items[i]), i);
          }
        }
        return keyIndexMap.get(k) ?? -1;
      }
      return -1;
    };

    for (const [k, existing] of keyedSlots.entries()) {
      if (wantedVisible.has(k)) continue;
      const hasFocus = slotHasActiveFocus(existing.handle.root);
      const explicitPin = opts.isPinned ? opts.isPinned(existing.item, k) : false;
      if (!hasFocus && !explicitPin) continue;
      const idx = resolveKeyIndex(k);
      if (idx < 0 || idx >= total) {
        continue;
      }
      const freshItem = opts.window ? opts.window.slice(idx, 1)[0] : items[idx];
      if (freshItem === undefined) continue;
      const freshTag = opts.tag ? opts.tag(freshItem) : "";
      if (freshTag !== existing.tag) {
        if (opts.isPinned?.(freshItem, k)) {
          pinnedKeep.set(k, { idx, item: freshItem, tag: freshTag });
        }
        continue;
      }
      if (hasFocus || opts.isPinned?.(freshItem, k)) {
        pinnedKeep.set(k, { idx, item: freshItem, tag: freshTag });
      }
    }

    for (const [k, existing] of Array.from(keyedSlots.entries())) {
      const target = wantedVisible.get(k) ?? pinnedKeep.get(k);
      if (!target || target.tag !== existing.tag) {
        keyedSlots.delete(k);
        releaseSlot(existing);
      }
    }

    const applyRow = (k: string, idx: number, item: T, tag: string, isVis: boolean) => {
      let s = keyedSlots.get(k);
      let prevItem: T | undefined;
      let isFresh = false;
      if (!s) {
        s = acquireSlot(item, tag, k);
        keyedSlots.set(k, s);
        isFresh = true;
      } else {
        prevItem = s.item;
        s.visible = isVis;
        s.pinned = !isVis;
      }
      const rootEl = s.handle.root as HTMLElement;
      rootEl.style.transform = `translate3d(0, ${offsetOfIndex(idx)}px, 0)`;
      if (isFresh || forceUpdate || prevItem !== item) {
        s.item = item;
        opts.update(s.handle, item, prevItem);
      }
      if (isVis) {
        maybeMeasureRow(rootEl, item, idx, tag);
      }
      if (isFresh && !s.autofocused && isVis) {
        s.autofocused = focusAutofocus(rootEl);
      }
    };

    for (const [k, info] of wantedVisible.entries()) {
      applyRow(k, info.idx, info.item, info.tag, true);
    }
    for (const [k, info] of pinnedKeep.entries()) {
      applyRow(k, info.idx, info.item, info.tag, false);
    }
  }

  const onScroll = () => renderWindow();
  opts.scrollContainer.addEventListener("scroll", onScroll, { passive: true });
  cleanups.push(() => opts.scrollContainer.removeEventListener("scroll", onScroll));
  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => renderWindow());
    ro.observe(opts.scrollContainer);
    cleanups.push(() => ro.disconnect());
  }

  return {
    reconcile(nextItems?: readonly T[], forceUpdate = false) {
      if (nextItems !== undefined) items = nextItems;
      renderWindow(forceUpdate);
    },
    scrollToKey(key: string): boolean {
      const total = opts.window ? opts.window.total() : items.length;
      if (total === 0) return false;
      ensureGeometry(total);
      let idx = -1;
      if (opts.window?.indexOfKey) {
        idx = opts.window.indexOfKey(key);
      } else if (opts.key && !opts.window) {
        for (let i = 0; i < items.length; i++) {
          if (opts.key(items[i]) === key) {
            idx = i;
            break;
          }
        }
      }
      if (idx < 0 || idx >= total) return false;
      const y = offsetOfIndex(idx);
      const viewH = opts.scrollContainer.clientHeight || (opts.itemHeight + gap) * 10;
      const rowH = prefixHeights ? prefixHeights[idx] : opts.itemHeight;
      const curTop = opts.scrollContainer.scrollTop || 0;
      if (y < curTop) {
        opts.scrollContainer.scrollTop = y;
      } else if (y + rowH > curTop + viewH) {
        opts.scrollContainer.scrollTop = Math.max(0, y + rowH - viewH);
      }
      renderWindow();
      return true;
    },
    get poolSize() {
      return allSlots.length;
    },
    get liveCount() {
      if (keyedMode) return keyedSlots.size;
      let n = 0;
      for (let i = 0; i < active.length; i++) {
        if (active[i]?.visible) n++;
      }
      return n;
    },
    destroy() {
      destroyed = true;
      for (let i = 0; i < cleanups.length; i++) cleanups[i]();
      cleanups.length = 0;
      for (let i = 0; i < allSlots.length; i++) allSlots[i].handle.destroy();
      allSlots.length = 0;
      active.length = 0;
      keyedSlots.clear();
      freeByTag.clear();
      viewport.remove();
    },
  };
}

export interface PcmDomVirtualChild {
  readonly variant: string;
  readonly handle: PcmDomHandle;
  sync(views: Readonly<Record<string, unknown>>, item?: Readonly<Record<string, unknown>>): void;
  dispose(): void;
}

export interface PcmDomVirtualListOptions {
  readonly keyField: string;
  readonly tagOf: (row: Readonly<Record<string, unknown>>) => string;
  readonly compOf: (tag: string) => string;
  readonly isPinned?: (row: Readonly<Record<string, unknown>>, tag: string) => boolean;
  readonly createRow: (row: Readonly<Record<string, unknown>>, tag: string) => PcmDomVirtualChild;
  readonly rt: PcmDomRuntime;
}

export interface PcmDomVirtualList {
  sync(
    views: Readonly<Record<string, unknown>>,
    col: ReadonlyArray<Readonly<Record<string, unknown>>>,
    patch: Record<string, unknown>,
  ): void;
  destroy(): void;
}

function resolveVirtualScrollContainer(parent: HTMLElement): HTMLElement {
  let cur: HTMLElement | null = parent;
  const gcs = typeof getComputedStyle === "function" ? getComputedStyle : null;
  while (cur) {
    const inlineOy = cur.style?.overflowY;
    if (inlineOy === "auto" || inlineOy === "scroll") return cur;
    if (gcs) {
      try {
        const oy = gcs(cur).overflowY;
        if (oy === "auto" || oy === "scroll") return cur;
      } catch {
        // ignore synthetic/detached nodes
      }
    }
    cur = cur.parentElement;
  }
  return parent;
}

/**
 * `.pcm`-target virtualized keyed list backed by `reconcileVirtual`, deriving per-arm heights
 * from compiled `.pc` `intrinsicHeight` + container `slotGaps` (zero hardcoded pixels in `.pcm`)
 * with automatic DOM measurement correction and recursive `_PcmChildInstance` disposal.
 */
export function pcmCreateVirtualList(
  handle: PcmDomHandle,
  slot: string,
  opts: PcmDomVirtualListOptions,
): PcmDomVirtualList {
  const sh = handle.slots?.[slot] as (SlotHandle & PcmDomSlot) | undefined;
  const hasRealDom = Boolean(
    sh
    && typeof sh.insertBeforeEnd === "function"
    && sh.parent
    && typeof document !== "undefined"
    && typeof (sh.parent as HTMLElement).addEventListener === "function",
  );

  if (!hasRealDom) {
    const list = new Map<string, PcmDomVirtualChild>();
    let mounted = false;
    return {
      sync(views, col, patch) {
        const seen = new Set<string>();
        const roots: unknown[] = [];
        const newRoots: unknown[] = [];
        let scrollRoot: unknown = null;
        for (let i = 0; i < col.length; i += 1) {
          const row = col[i];
          const key = pcmCheckedKey(row, opts.keyField, slot, seen);
          const tag = opts.tagOf(row);
          let entry = list.get(key);
          if (entry && entry.variant !== tag) {
            entry.dispose();
            list.delete(key);
            entry = undefined;
          }
          if (!entry) {
            entry = opts.createRow(row, tag);
            try {
              entry.sync(views, row);
            } catch (err) {
              entry.dispose();
              throw err;
            }
            list.set(key, entry);
            newRoots.push(entry.handle.root);
            if (!scrollRoot && pcmIsSelected(entry.handle.root)) scrollRoot = entry.handle.root;
          } else {
            const wasSel = pcmIsSelected(entry.handle.root);
            entry.sync(views, row);
            if (!wasSel && !scrollRoot && pcmIsSelected(entry.handle.root)) scrollRoot = entry.handle.root;
          }
          roots.push(entry.handle.root);
        }
        for (const [oldKey, oldEntry] of Array.from(list.entries())) {
          if (!seen.has(oldKey)) {
            oldEntry.dispose();
            list.delete(oldKey);
          }
        }
        mounted = pcmCommitSlotList(handle, slot, roots, patch, mounted);
        for (let i = 0; i < newRoots.length; i += 1) {
          if (pcmFocusAutofocus(newRoots[i])) break;
        }
        if (scrollRoot) pcmScrollNearest(scrollRoot);
      },
      destroy() {
        for (const entry of list.values()) entry.dispose();
        list.clear();
        mounted = false;
        pcmClearSlot(handle, slot);
      },
    };
  }

  const slotHandle = sh!;
  const scrollContainer = resolveVirtualScrollContainer(slotHandle.parent as HTMLElement);
  const gap = handle.slotGaps?.[slot] ?? 0;

  let defaultHeight = 28;
  const comps = opts.rt.components;
  if (comps) {
    for (const factory of Object.values(comps)) {
      if (typeof factory?.intrinsicHeight === "number" && factory.intrinsicHeight > 0) {
        defaultHeight = factory.intrinsicHeight;
        break;
      }
    }
  }

  const heightForTag = (tag: string): number => {
    const compName = opts.compOf(tag);
    const h = opts.rt.components?.[compName]?.intrinsicHeight;
    return typeof h === "number" && h > 0 ? h : defaultHeight;
  };

  let curViews: Readonly<Record<string, unknown>> = {};
  let prevCol: ReadonlyArray<Readonly<Record<string, unknown>>> | null = null;
  let prevSelectedKey: string | null = null;
  let pendingRevealKey: string | null = null;
  let destroyed = false;
  const handleToChild = new WeakMap<object, PcmDomVirtualChild>();

  const vl = reconcileVirtual<Readonly<Record<string, unknown>>>(slotHandle, {
    scrollContainer,
    itemHeight: defaultHeight,
    gap,
    itemHeightFor: (row) => heightForTag(opts.tagOf(row)),
    key: (row) => String(row[opts.keyField]),
    tag: opts.tagOf,
    isPinned: opts.isPinned ? (row) => opts.isPinned!(row, opts.tagOf(row)) : undefined,
    create(row, tag) {
      const child = opts.createRow(row, tag);
      const wrapped: PcDomHandle = {
        root: child.handle.root as Element,
        nodes: {},
        slots: {},
        setVar() {},
        update() {},
        destroy() {
          child.dispose();
        },
      };
      handleToChild.set(wrapped, child);
      return wrapped;
    },
    update(wrapped, row) {
      const child = handleToChild.get(wrapped);
      if (child) child.sync(curViews, row);
    },
  });

  // If the initial active row was requested before the panel was connected/laid out, reveal once attached!
  let revealRo: ResizeObserver | null = null;
  if (typeof ResizeObserver !== "undefined") {
    revealRo = new ResizeObserver(() => {
      if (destroyed || !pendingRevealKey) return;
      if (scrollContainer.isConnected && scrollContainer.clientHeight > 0) {
        const k = pendingRevealKey;
        pendingRevealKey = null;
        vl.scrollToKey(k);
      }
    });
    revealRo.observe(scrollContainer);
  }

  return {
    sync(views, col, _patch) {
      if (destroyed) return;
      const viewsChanged = views !== curViews;
      curViews = views;
      let selectedKey: string | null = null;
      if (col !== prevCol) {
        const seen = new Set<string>();
        for (let i = 0; i < col.length; i += 1) {
          const row = col[i];
          const k = pcmCheckedKey(row, opts.keyField, slot, seen);
          if (!selectedKey && (row["active"] === true || row["selected"] === true)) {
            selectedKey = k;
          }
        }
        prevCol = col;
      }
      vl.reconcile(col, viewsChanged);
      if (selectedKey && selectedKey !== prevSelectedKey) {
        prevSelectedKey = selectedKey;
        if (scrollContainer.isConnected && scrollContainer.clientHeight > 0) {
          pendingRevealKey = null;
          vl.scrollToKey(selectedKey);
        } else {
          pendingRevealKey = selectedKey;
          queueMicrotask(() => {
            if (!destroyed && pendingRevealKey && scrollContainer.isConnected && scrollContainer.clientHeight > 0) {
              const k = pendingRevealKey;
              pendingRevealKey = null;
              vl.scrollToKey(k);
            }
          });
        }
      } else if (!selectedKey && col.length === 0) {
        prevSelectedKey = null;
        pendingRevealKey = null;
      }
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      if (revealRo) {
        revealRo.disconnect();
        revealRo = null;
      }
      vl.destroy();
      pcmClearSlot(handle, slot);
    },
  };
}
