import initWasm, { WasmDesignerCore } from "./pkg-wasm/designer_wasm.js";
import { mountApp } from "./mounts/designer_exp.metal.mjs";
import { createDesignerWorkbench, createNodeRow } from "./mounts/designer.pc.dom.mjs";
import { reconcileVirtual, type PcDomHandle } from "../../libs/pc-metal/src/index.ts";

export { initWasm, WasmDesignerCore };

const VIEW_UI_BIT = 1 << 0;
const VIEW_DRAFT_BIT = 1 << 1;
const VIEW_TREE_BIT = 1 << 2;
const VIEW_INSPECTOR_BIT = 1 << 3;

export interface ArmCOptions {
  virtualized?: boolean;
  /** When true, pull naive full `view_tree_full_json()` instead of sparse delta / window slice. */
  naiveFullCopy?: boolean;
}

/**
 * Arm C: Real Rust `paperclip` `Arc<Document>` + Rust `.machine` WASM core driving
 * compiled Paperclip Metal DOM via `dirty_views` bitmask, `state_epoch`, `can_accept`,
 * sparse delta patches (1k), and window-sliced pulls (10k).
 */
export function mountArmC(rootEl: HTMLElement, core: WasmDesignerCore, opts: ArmCOptions = {}) {
  const virtualized = Boolean(opts.virtualized);
  const naiveFullCopy = Boolean(opts.naiveFullCopy);

  let uiCache = JSON.parse(core.view_ui_json());
  let draftCache = JSON.parse(core.view_draft_json());
  let inspectorCache = { rows: JSON.parse(core.view_inspector_json()) };
  let treeRowsCache: any[] = virtualized ? [] : JSON.parse(core.view_tree_full_json());

  const viewSubs: Record<string, Set<() => void>> = {
    ui: new Set(),
    draft: new Set(),
    tree: new Set(),
    inspector: new Set(),
  };

  function pullDirtyViews(mask: number) {
    if (mask & VIEW_UI_BIT) {
      uiCache = JSON.parse(core.view_ui_json());
      for (const fn of viewSubs.ui) fn();
    }
    if (mask & VIEW_DRAFT_BIT) {
      draftCache = JSON.parse(core.view_draft_json());
      for (const fn of viewSubs.draft) fn();
    }
    if (mask & VIEW_INSPECTOR_BIT) {
      inspectorCache = { rows: JSON.parse(core.view_inspector_json()) };
      for (const fn of viewSubs.inspector) fn();
    }
    if (mask & VIEW_TREE_BIT && !virtualized) {
      if (naiveFullCopy) {
        treeRowsCache = JSON.parse(core.view_tree_full_json());
      } else {
        const patch = JSON.parse(core.view_tree_patch_json());
        if (patch.full) {
          treeRowsCache = patch.rows;
        } else if (patch.indices.length > 0) {
          const next = treeRowsCache.slice();
          for (let i = 0; i < patch.indices.length; i++) {
            next[patch.indices[i]] = patch.rows[i];
          }
          treeRowsCache = next;
        }
      }
      for (const fn of viewSubs.tree) fn();
    }
  }

  if (!virtualized) {
    const bridgeCtx = {
      views: {
        ui: () => uiCache,
        draft: () => draftCache,
        tree: () => ({ rows: treeRowsCache }),
        inspector: () => inspectorCache,
      },
      subscribeView(name: string, fn: () => void) {
        viewSubs[name]?.add(fn);
        return () => viewSubs[name]?.delete(fn);
      },
      send(fact: string, payload: any = {}) {
        const mask = core.dispatch(fact, JSON.stringify(payload ?? {}));
        pullDirtyViews(mask);
      },
      canAccept(ev: string) {
        return core.can_accept(ev);
      },
      getStateEpoch() {
        return core.state_epoch();
      },
    };

    const mounted = mountApp(rootEl, bridgeCtx);
    return {
      dispatch(ev: string, payload: any = {}) {
        bridgeCtx.send(ev, payload);
        mounted.flushSync();
      },
      destroy() {
        mounted.destroy();
      },
    };
  }

  // 10k Virtualized Arm C: ZERO full-10k-array WASM copy! Only pulls ~20 visible rows per frame!
  const wb = createDesignerWorkbench();
  rootEl.appendChild(wb.root);
  const scroller = wb.nodes.treeScroll as HTMLElement;
  scroller.style.height = "420px";
  const rowH = 28;
  const overscan = 4;

  // Lightweight virtual proxy array backed by `core.view_tree_window_json(start, count)`
  let totalLen = core.tree_len();
  let windowStart = 0;
  let windowRows: any[] = [];

  function refreshWindow() {
    totalLen = core.tree_len();
    const scrollTop = scroller.scrollTop || 0;
    const viewH = scroller.clientHeight || 420;
    windowStart = Math.max(0, Math.floor(scrollTop / rowH) - overscan);
    const endIdx = Math.min(totalLen, Math.ceil((scrollTop + viewH) / rowH) + overscan);
    const count = Math.max(0, endIdx - windowStart);
    if (naiveFullCopy) {
      const all = JSON.parse(core.view_tree_full_json());
      windowRows = all.slice(windowStart, windowStart + count);
    } else {
      windowRows = JSON.parse(core.view_tree_window_json(windowStart, count));
    }
    const proxy = new Proxy([] as any[], {
      get(_t, prop) {
        if (prop === "length") return totalLen;
        const idx = Number(prop);
        if (!Number.isNaN(idx)) return windowRows[idx - windowStart];
        return undefined;
      },
    });
    vlist.reconcile(proxy);
  }

  const vlist = reconcileVirtual<any>(wb.slots.layerTree, {
    scrollContainer: scroller,
    itemHeight: rowH,
    overscan,
    create: () => createNodeRow() as PcDomHandle,
    update: (h, row) => {
      if (!row) return;
      h.update({ label: row.label, tagLabel: row.tagLabel, depthPx: row.depthPx, selected: row.selected, hovered: row.hovered });
    },
  });

  const onScroll = () => refreshWindow();
  scroller.addEventListener("scroll", onScroll, { passive: true });
  wb.update({ phase: uiCache.phase, statusText: uiCache.statusText, selectedLabel: uiCache.selectedLabel });
  refreshWindow();

  return {
    get poolSize() {
      return vlist.poolSize;
    },
    dispatch(ev: string, payload: any = {}) {
      if (ev === "scroll") {
        scroller.scrollTop = payload.scrollTop ?? 0;
        refreshWindow();
        return;
      }
      const mask = core.dispatch(ev, JSON.stringify(payload ?? {}));
      if (mask & VIEW_UI_BIT) {
        uiCache = JSON.parse(core.view_ui_json());
        wb.update({ phase: uiCache.phase, statusText: uiCache.statusText, selectedLabel: uiCache.selectedLabel });
      }
      if (mask & VIEW_TREE_BIT) {
        refreshWindow();
      }
    },
    destroy() {
      scroller.removeEventListener("scroll", onScroll);
      vlist.destroy();
      wb.destroy();
    },
  };
}
