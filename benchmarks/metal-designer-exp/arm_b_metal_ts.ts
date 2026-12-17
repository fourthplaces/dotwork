import { createDesignerContext, defineDesignerPure } from "./gen/designer.gen.ts";
import { mountApp } from "./mounts/designer_exp.metal.mjs";
import {
  createComponentRow,
  createDesignerWorkbench,
  createFolderRow,
  createNodeRow,
} from "./mounts/designer.pc.dom.mjs";
import { createScheduler, reconcileVirtual, type PcDomHandle } from "../../libs/pc-metal/src/index.ts";
import type { DocNode } from "./arm_a_react.tsx";

export function mountArmB(rootEl: HTMLElement, snapshot: DocNode[], virtualized = false) {
  const nodes = snapshot.map((n) => ({ ...n, styles: n.styles.map((s) => [s[0], s[1]] as [string, string]) }));
  const byId = new Map<string, DocNode>();
  for (const n of nodes) byId.set(n.id, n);

  const collapsed = new Set<string>();
  const deleted = new Set<string>();

  // Structural cache preserving row object identity (`prevRow === nextRow`) for unmodified rows!
  let cachedRows: any[] = [];
  let cachedIdxById = new Map<string, number>();
  let lastFilter = "__INIT__";
  let lastSort = false;
  let lastStructureVer = -1;
  let structureVer = 0;
  let lastSelectedId = "";
  let lastHoveredId = "";

  function makeRowObj(n: DocNode, sel: string, hov: string) {
    return {
      id: n.id,
      kind: n.kind,
      label: n.label,
      tagLabel: n.tagLabel,
      depthPx: `${n.depth * 14}px`,
      countLabel: String(n.childCount),
      docUrl: n.docUrl,
      expanded: !collapsed.has(n.id),
      selected: sel === n.id,
      hovered: hov === n.id,
    };
  }

  function projectTree(filterQuery: string, sortDesc: boolean, sel: string, hov: string) {
    if (filterQuery !== lastFilter || sortDesc !== lastSort || structureVer !== lastStructureVer) {
      lastFilter = filterQuery;
      lastSort = sortDesc;
      lastStructureVer = structureVer;
      lastSelectedId = sel;
      lastHoveredId = hov;
      const q = filterQuery.toLowerCase();
      let hiddenDepth = -1;
      const out: any[] = [];
      for (let i = 0; i < nodes.length; i++) {
        const n = nodes[i];
        if (deleted.has(n.id)) continue;
        if (hiddenDepth !== -1) {
          if (n.depth > hiddenDepth) continue;
          hiddenDepth = -1;
        }
        if (q && !n.label.toLowerCase().includes(q) && !n.tagLabel.toLowerCase().includes(q)) continue;
        out.push(makeRowObj(n, sel, hov));
        if (!q && n.kind === "folder" && collapsed.has(n.id)) hiddenDepth = n.depth;
      }
      if (sortDesc) out.reverse();
      cachedIdxById = new Map();
      for (let i = 0; i < out.length; i++) cachedIdxById.set(out[i].id, i);
      cachedRows = out;
      return cachedRows;
    }

    // O(1) sparse copy-on-write for selection/hover/rename — 998/1000 rows keep exact reference identity!
    if (sel !== lastSelectedId || hov !== lastHoveredId) {
      const next = cachedRows.slice();
      for (const id of [lastSelectedId, sel, lastHoveredId, hov]) {
        if (!id) continue;
        const pos = cachedIdxById.get(id);
        const n = byId.get(id);
        if (pos !== undefined && n) {
          next[pos] = makeRowObj(n, sel, hov);
        }
      }
      lastSelectedId = sel;
      lastHoveredId = hov;
      cachedRows = next;
    }
    return cachedRows;
  }

  const pure = defineDesignerPure({
    flow: {
      idle: {
        selectNode: (_s, ev, data) => {
          data.selectedId = ev.id;
          data.renameDraft = byId.get(ev.id)?.label ?? "";
          data.mutationCount++;
        },
        hoverNode: (_s, ev, data) => {
          data.hoveredId = ev.id;
        },
        toggleFolder: (_s, ev, data) => {
          if (collapsed.has(ev.id)) collapsed.delete(ev.id);
          else collapsed.add(ev.id);
          structureVer++;
          data.mutationCount++;
        },
        filterChanged: (_s, ev, data) => {
          data.filterQuery = ev.value;
        },
        sortToggled: (_s, _ev, data) => {
          data.sortDesc = !data.sortDesc;
          data.mutationCount++;
        },
        deleteNode: (_s, ev, data) => {
          deleted.add(ev.id);
          structureVer++;
          if (data.selectedId === ev.id) data.selectedId = "";
          data.mutationCount++;
        },
        styleValueCommitted: (_s, ev, data) => {
          const n = byId.get(data.selectedId);
          const pair = n?.styles.find(([k]) => `decl-${k}` === ev.id);
          if (pair) pair[1] = ev.value;
          data.mutationCount++;
        },
        removeStyle: (_s, ev, data) => {
          const n = byId.get(data.selectedId);
          if (n) n.styles = n.styles.filter(([k]) => `decl-${k}` !== ev.id);
          data.mutationCount++;
        },
        renameInput: (_s, ev, data) => {
          data.renameDraft = ev.value;
        },
        renameCommitted: (_s, ev, data) => {
          const n = byId.get(data.selectedId);
          if (n) {
            n.label = ev.value;
            const pos = cachedIdxById.get(n.id);
            if (pos !== undefined) {
              const next = cachedRows.slice();
              next[pos] = makeRowObj(n, data.selectedId, data.hoveredId);
              cachedRows = next;
            }
          }
          data.renameDraft = ev.value;
          data.mutationCount++;
        },
        renameCancelled: (_s, _ev, data) => {
          data.renameDraft = byId.get(data.selectedId)?.label ?? "";
        },
        startRename: (_s, _ev, next) => next.renaming(),
        openAddStyle: (_s, _ev, next) => next.addingStyle(),
      },
      renaming: {
        renameInput: (_s, ev, data) => {
          data.renameDraft = ev.value;
        },
        renameCommitted: (_s, ev, next, data) => {
          const n = byId.get(data.selectedId);
          if (n) n.label = ev.value;
          data.renameDraft = ev.value;
          data.mutationCount++;
          return next.idle();
        },
        renameCancelled: (_s, _ev, next, data) => {
          data.renameDraft = byId.get(data.selectedId)?.label ?? "";
          return next.idle();
        },
      },
      addingStyle: {
        addStylePropInput: (_s, ev, data) => {
          data.newPropName = ev.value;
        },
        addStyleValInput: (_s, ev, data) => {
          data.newPropValue = ev.value;
        },
        addStyleSubmitted: (_s, _ev, next, data) => {
          const n = byId.get(data.selectedId);
          if (n && data.newPropName) {
            n.styles.push([data.newPropName, data.newPropValue || "initial"]);
          }
          data.newPropName = "";
          data.newPropValue = "";
          data.mutationCount++;
          return next.idle();
        },
        addStyleCancelled: (_s, _ev, next, data) => {
          data.newPropName = "";
          data.newPropValue = "";
          return next.idle();
        },
      },
      properties: {
        "addingStyle only exits on submit or cancel": (before, after, ev) => {
          if (before.flow.state === "addingStyle" && after.flow.state !== "addingStyle") {
            return ev.type === "addStyleSubmitted" || ev.type === "addStyleCancelled";
          }
          return true;
        },
      },
    },
    views: {
      ui: (state, data) => ({
        phase: state.state,
        statusText: `${cachedRows.length} visible / ${nodes.length} total · ${data.mutationCount} ops`,
        selectedLabel: byId.get(data.selectedId)?.label ?? "None",
        addingStyle: state.state === "addingStyle",
      }),
      draft: (_state, data) => ({
        filterQuery: data.filterQuery,
        renameDraft: data.renameDraft,
        newPropName: data.newPropName,
        newPropValue: data.newPropValue,
      }),
      tree: (_state, data) => ({
        rows: projectTree(data.filterQuery, data.sortDesc, data.selectedId, data.hoveredId),
      }),
      inspector: (_state, data) => {
        const sel = byId.get(data.selectedId);
        if (!sel) return { rows: [] };
        return {
          rows: [
            { id: "sec-layout", kind: "section" as const, title: `Styles · ${sel.label}`, propName: "", valueText: "", sourceText: "", docUrl: "" },
            ...sel.styles.map(([k, v]) => ({ id: `decl-${k}`, kind: "decl" as const, title: "", propName: k, valueText: v, sourceText: "", docUrl: "" })),
            { id: "prov-src", kind: "provenance" as const, title: "", propName: "", valueText: "", sourceText: sel.sourceText, docUrl: sel.docUrl },
          ],
        };
      },
    },
  });

  const ctx = createDesignerContext({
    pure,
    initialData: {
      flow: {
        selectedId: nodes[2]?.id ?? "",
        renameDraft: nodes[2]?.label ?? "",
      },
    },
  });

  if (!virtualized) {
    const mounted = mountApp(rootEl, ctx);
    return {
      ctx,
      dispatch(ev: string, payload: any = {}) {
        (ctx.in as any)[ev]?.(payload);
        mounted.flushSync();
      },
      destroy() {
        mounted.destroy();
        ctx.dispose();
      },
    };
  }

  // 10k Pooled Virtualized Mode using `@dotwork/pc-metal`'s `reconcileVirtual`!
  const scheduler = createScheduler();
  const wb = createDesignerWorkbench();
  rootEl.appendChild(wb.root);
  const scroller = wb.nodes.treeScroll as HTMLElement;
  scroller.style.height = "420px";

  const vlist = reconcileVirtual<any>(wb.slots.layerTree, {
    scrollContainer: scroller,
    itemHeight: 28,
    overscan: 4,
    create: () => createNodeRow() as PcDomHandle,
    update: (h, row) => h.update({ label: row.label, tagLabel: row.tagLabel, depthPx: row.depthPx, selected: row.selected, hovered: row.hovered }),
  });

  const flush = () => {
    const ui = ctx.views.ui();
    const tr = ctx.views.tree();
    wb.update({ phase: ui.phase, statusText: ui.statusText, selectedLabel: ui.selectedLabel });
    vlist.reconcile(tr.rows);
  };
  const unsub = ctx.subscribe(flush);
  flush();

  return {
    ctx,
    get poolSize() {
      return vlist.poolSize;
    },
    dispatch(ev: string, payload: any = {}) {
      if (ev === "scroll") {
        scroller.scrollTop = payload.scrollTop ?? 0;
        scroller.dispatchEvent(new Event("scroll"));
        return;
      }
      (ctx.in as any)[ev]?.(payload);
      scheduler.flushSync();
    },
    destroy() {
      unsub();
      vlist.destroy();
      wb.destroy();
      ctx.dispose();
    },
  };
}
