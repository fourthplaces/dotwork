import type { PcDomHandle, SlotHandle } from "./targets.ts";
import { focusAutofocus, scrollIntoViewNearest } from "./interaction.ts";

// ---------------------------------------------------------------------------
// 5. Keyed LIS Reconciler + 1 Shadow-DOM-Safe Delegated Listener Per List
// ---------------------------------------------------------------------------

export type RowSignalSpec<T> = Array<{
  tag?: string;
  signal: string;
  handler: (item: T, payload: unknown, handle: PcDomHandle) => void;
}>;

export interface KeyedListOptions<T> {
  key: (item: T) => string | number;
  tag?: (item: T) => string;
  create: (item: T, tag: string) => PcDomHandle;
  update: (handle: PcDomHandle, item: T, prevItem: T | undefined) => void;
  delegates?: Record<
    string,
    Array<{ tag?: string; port?: string; handler: (item: T, event: Event, handle: PcDomHandle) => void }>
  >;
  signals?: RowSignalSpec<T>;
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

export type DelegateSpec<T> = Record<
  string,
  Array<{ tag?: string; port?: string; handler: (item: T, event: Event, handle: PcDomHandle) => void }>
>;

interface DelegateRecord<T> {
  key?: string | number;
  tag: string;
  item: T;
  handle: PcDomHandle;
}

function matchAndDispatchDelegate<T>(
  ev: Event,
  parentEl: Node,
  handlers: Array<{ tag?: string; port?: string; handler: (item: T, event: Event, handle: PcDomHandle) => void }>,
  lookup: (el: Element) => DelegateRecord<T> | undefined,
): boolean {
  const path = typeof ev.composedPath === "function" ? ev.composedPath() : [ev.target];
  let matchedRec: DelegateRecord<T> | undefined;
  let hitIdx = -1;
  for (let i = 0; i < path.length; i++) {
    const n = path[i];
    if (n instanceof Element) {
      const rec = lookup(n);
      if (rec) {
        matchedRec = rec;
        hitIdx = i;
        break;
      }
    }
    if (n === parentEl) break;
  }
  if (!matchedRec) return false;
  // Innermost-first dispatch: when a nested control (e.g. a `+` action button) sits inside a
  // clickable row, only dispatch the closest matching port(s) so clicking `+` never also fires
  // the outer row click!
  let bestDepth = hitIdx + 1;
  const matched: Array<{ handler: (item: T, event: Event, handle: PcDomHandle) => void }> = [];
  for (let h = 0; h < handlers.length; h++) {
    const spec = handlers[h];
    if (spec.tag && spec.tag !== matchedRec.tag) continue;
    let depth = -1;
    if (!spec.port) {
      depth = hitIdx;
    } else {
      const portEl = matchedRec.handle.nodes[spec.port];
      if (!portEl) continue;
      for (let i = 0; i <= hitIdx; i++) {
        if (path[i] === portEl) {
          depth = i;
          break;
        }
      }
    }
    if (depth === -1) continue;
    if (depth < bestDepth) {
      bestDepth = depth;
      matched.length = 0;
      matched.push(spec);
    } else if (depth === bestDepth) {
      matched.push(spec);
    }
  }
  for (let i = 0; i < matched.length; i++) {
    matched[i].handler(matchedRec.item, ev, matchedRec.handle);
  }
  return matched.length > 0;
}

export function attachDelegates<T>(
  parentEl: Node | null,
  delegates: DelegateSpec<T> | undefined,
  lookup: (el: Element) => DelegateRecord<T> | undefined,
  cleanups: Array<() => void>,
): void {
  if (!delegates || !parentEl) return;
  const commitHandlers = delegates.commit;
  const cancelHandlers = delegates.cancel;

  for (const [eventType, handlers] of Object.entries(delegates)) {
    if (eventType === "commit" || eventType === "cancel") continue;
    if (eventType === "pointerover" || eventType === "mouseover") {
      // Deduplicate row hover by logical row identity (safe across virtual row recycling and list whitespace).
      let lastHoveredId: unknown = null;
      const listener = (ev: Event) => {
        const path = typeof ev.composedPath === "function" ? ev.composedPath() : [ev.target];
        let hitId: unknown = null;
        for (let i = 0; i < path.length; i++) {
          const n = path[i];
          if (n instanceof Element) {
            const rec = lookup(n);
            if (rec) {
              hitId = rec.key !== undefined ? rec.key : rec.item;
              break;
            }
          }
          if (n === parentEl) break;
        }
        if (hitId === null) {
          lastHoveredId = null;
          return;
        }
        if (hitId === lastHoveredId) return;
        lastHoveredId = hitId;
        matchAndDispatchDelegate(ev, parentEl, handlers, lookup);
      };
      const onLeave = () => {
        lastHoveredId = null;
      };
      parentEl.addEventListener(eventType, listener);
      parentEl.addEventListener("pointerleave", onLeave);
      cleanups.push(() => {
        parentEl.removeEventListener(eventType, listener);
        parentEl.removeEventListener("pointerleave", onLeave);
      });
      continue;
    }
    const listener = (ev: Event) => {
      matchAndDispatchDelegate(ev, parentEl, handlers, lookup);
    };
    parentEl.addEventListener(eventType, listener);
    cleanups.push(() => parentEl.removeEventListener(eventType, listener));
  }

  // Unified IME-safe delegated `commit` (Enter / dirty blur / change) & `cancel` (Escape revert)
  // for inline editors inside `each` lists — 1 listener per list, zero per-row allocations!
  if (commitHandlers || cancelHandlers) {
    let composingEl: EventTarget | null = null;
    const baseline = new WeakMap<Element, string>();

    const getVal = (el: EventTarget | null): string | null =>
      el && typeof (el as HTMLInputElement).value === "string"
        ? (el as HTMLInputElement).value
        : null;

    const onCompStart = (ev: Event) => {
      composingEl = ev.target;
    };
    const onCompEnd = (ev: Event) => {
      if (composingEl === ev.target) composingEl = null;
    };
    const onFocusIn = (ev: Event) => {
      if (ev.target instanceof Element) {
        const v = getVal(ev.target);
        if (v !== null) baseline.set(ev.target, v);
      }
    };
    const onKeyDown = (ev: Event) => {
      const ke = ev as KeyboardEvent;
      const t = ev.target;
      if (!(t instanceof Element) || composingEl === t || ke.isComposing) return;
      const val = getVal(t);
      if (val === null) return;
      if (ke.key === "Enter" && commitHandlers) {
        baseline.set(t, val);
        matchAndDispatchDelegate(ev, parentEl, commitHandlers, lookup);
      } else if (ke.key === "Escape") {
        const prev = baseline.get(t) ?? (t as HTMLInputElement).defaultValue ?? "";
        (t as HTMLInputElement).value = prev;
        baseline.set(t, prev);
        if (cancelHandlers) {
          matchAndDispatchDelegate(ev, parentEl, cancelHandlers, lookup);
        }
      }
    };
    const onFocusOut = (ev: Event) => {
      if (!commitHandlers) return;
      const t = ev.target;
      if (!(t instanceof Element) || composingEl === t) return;
      const val = getVal(t);
      if (val === null) return;
      const prev = baseline.get(t) ?? (t as HTMLInputElement).defaultValue ?? "";
      if (val !== prev) {
        baseline.set(t, val);
        matchAndDispatchDelegate(ev, parentEl, commitHandlers, lookup);
      }
    };
    const onChange = (ev: Event) => {
      if (!commitHandlers) return;
      const t = ev.target;
      if (!(t instanceof Element) || composingEl === t) return;
      const val = getVal(t);
      if (val === null) return;
      if (baseline.get(t) !== val) {
        baseline.set(t, val);
        matchAndDispatchDelegate(ev, parentEl, commitHandlers, lookup);
      }
    };

    parentEl.addEventListener("compositionstart", onCompStart);
    parentEl.addEventListener("compositionend", onCompEnd);
    parentEl.addEventListener("focusin", onFocusIn);
    parentEl.addEventListener("keydown", onKeyDown);
    parentEl.addEventListener("focusout", onFocusOut);
    parentEl.addEventListener("change", onChange);
    cleanups.push(() => {
      parentEl.removeEventListener("compositionstart", onCompStart);
      parentEl.removeEventListener("compositionend", onCompEnd);
      parentEl.removeEventListener("focusin", onFocusIn);
      parentEl.removeEventListener("keydown", onKeyDown);
      parentEl.removeEventListener("focusout", onFocusOut);
      parentEl.removeEventListener("change", onChange);
    });
  }
}

export function attachRowSignals<T>(
  rec: { tag: string; item: T; handle: PcDomHandle; visible?: boolean },
  signals: RowSignalSpec<T> | undefined,
): void {
  if (!signals || typeof rec.handle.onSignal !== "function") return;
  for (let i = 0; i < signals.length; i++) {
    const spec = signals[i];
    if (spec.tag && spec.tag !== rec.tag) continue;
    rec.handle.onSignal(spec.signal, (payload) => {
      if (rec.visible === false) return;
      spec.handler(rec.item, payload, rec.handle);
    });
  }
}

export function reconcileKeyed<T>(
  slot: SlotHandle,
  opts: KeyedListOptions<T>,
): KeyedListHandle<T> {
  let records: RowRecord<T>[] = [];
  const rootToRecord = new WeakMap<Element, RowRecord<T>>();
  const cleanups: Array<() => void> = [];

  attachDelegates(slot.parent, opts.delegates, (el) => rootToRecord.get(el), cleanups);

  function mountRow(item: T, tag: string): RowRecord<T> {
    const handle = opts.create(item, tag);
    opts.update(handle, item, undefined);
    const rec: RowRecord<T> = { key: opts.key(item), tag, item, handle };
    attachRowSignals(rec, opts.signals);
    rootToRecord.set(handle.root, rec);
    return rec;
  }

  function destroyRow(rec: RowRecord<T>) {
    rootToRecord.delete(rec.handle.root);
    rec.handle.destroy();
  }

  function updateRow(rec: RowRecord<T>, nextItem: T) {
    const wasSelected = rec.handle.root.getAttribute?.("aria-selected") === "true";
    opts.update(rec.handle, nextItem, rec.item);
    rec.item = nextItem;
    if (!wasSelected && rec.handle.root.getAttribute?.("aria-selected") === "true") {
      scrollIntoViewNearest(rec.handle.root);
    }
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
      for (let i = 0; i < nextRecs.length; i++) {
        if (focusAutofocus(nextRecs[i].handle.root)) break;
      }
      for (let i = 0; i < nextRecs.length; i++) {
        if (nextRecs[i].handle.root.getAttribute?.("aria-selected") === "true") {
          scrollIntoViewNearest(nextRecs[i].handle.root);
          break;
        }
      }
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
        updateRow(prevRec, nextItem);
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
        updateRow(prevRec, nextItem);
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
        for (let i = 0; i < inserted.length; i++) {
          if (focusAutofocus(inserted[i].handle.root)) break;
        }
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
            updateRow(oldRec, nextItem);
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
    let newlyFocused = false;
    for (let rel = midLen - 1; rel >= 0; rel--) {
      const item = items[start + rel];
      let rec = nextMid[rel];
      if (!rec) {
        const tag = opts.tag ? opts.tag(item) : "";
        rec = mountRow(item, tag);
        parent.insertBefore(rec.handle.root, nextSiblingAnchor);
        if (!newlyFocused && focusAutofocus(rec.handle.root)) {
          newlyFocused = true;
        }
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
