import React, { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { flushSync } from "react-dom";
import {
  AddStyleForm,
  ComponentRow,
  DesignerWorkbench,
  FolderRow,
  NodeRow,
  ProvenanceRow,
  SectionHeader,
  StyleDeclRow,
} from "./designer.pc.tsx";

export interface DocNode {
  id: string;
  parentId: string | null;
  kind: "folder" | "node" | "component";
  label: string;
  tagLabel: string;
  depth: number;
  childCount: number;
  docUrl: string;
  styles: Array<[string, string]>;
  sourceText: string;
}

export interface ProjectedRow {
  id: string;
  kind: "folder" | "node" | "component";
  label: string;
  tagLabel: string;
  depthPx: string;
  countLabel: string;
  docUrl: string;
  expanded: boolean;
  selected: boolean;
  hovered: boolean;
}

export interface InspectorRowItem {
  id: string;
  kind: "section" | "decl" | "provenance";
  title?: string;
  propName?: string;
  valueText?: string;
  sourceText?: string;
  docUrl?: string;
}

export interface ArmReactViewModel {
  phase: string;
  statusText: string;
  selectedLabel: string;
  addingStyle: boolean;
  filterQuery: string;
  renameDraft: string;
  newPropName: string;
  newPropValue: string;
  totalRows: number;
  visibleRows: readonly ProjectedRow[];
  inspectorRows: readonly InspectorRowItem[];
  virtualized: boolean;
  scrollTop: number;
  /** Optional window-sliced reader (used by Arm C: Optimized React + Rust WASM!) */
  sliceWindow?: (start: number, count: number) => readonly ProjectedRow[];
}

type DispatchFn = (ev: string, payload?: any) => void;

const MemoFolderRow = memo(function MemoFolderRow({
  row,
  topPx,
  onDispatch,
}: {
  row: ProjectedRow;
  topPx?: number;
  onDispatch: DispatchFn;
}) {
  const onToggle = useCallback(() => onDispatch("toggleFolder", { id: row.id }), [onDispatch, row.id]);
  const onSelect = useCallback(() => onDispatch("selectNode", { id: row.id }), [onDispatch, row.id]);
  const onDelete = useCallback(() => onDispatch("deleteNode", { id: row.id }), [onDispatch, row.id]);
  const rootStyle =
    topPx !== undefined
      ? ({ position: "absolute", left: 0, right: 0, top: 0, transform: `translate3d(0, ${topPx}px, 0)` } as React.CSSProperties)
      : undefined;
  return (
    <FolderRow
      label={row.label}
      depthPx={row.depthPx}
      countLabel={row.countLabel}
      expanded={row.expanded}
      selected={row.selected}
      hovered={row.hovered}
      root={rootStyle ? { style: rootStyle } : undefined}
      toggleBtn={{ onClick: onToggle }}
      selectBtn={{ onClick: onSelect }}
      deleteBtn={{ onClick: onDelete }}
    />
  );
});

const MemoNodeRow = memo(function MemoNodeRow({
  row,
  topPx,
  onDispatch,
}: {
  row: ProjectedRow;
  topPx?: number;
  onDispatch: DispatchFn;
}) {
  const onSelect = useCallback(() => onDispatch("selectNode", { id: row.id }), [onDispatch, row.id]);
  const onDelete = useCallback(() => onDispatch("deleteNode", { id: row.id }), [onDispatch, row.id]);
  const rootStyle =
    topPx !== undefined
      ? ({ position: "absolute", left: 0, right: 0, top: 0, transform: `translate3d(0, ${topPx}px, 0)` } as React.CSSProperties)
      : undefined;
  return (
    <NodeRow
      label={row.label}
      tagLabel={row.tagLabel}
      depthPx={row.depthPx}
      docUrl={row.docUrl}
      selected={row.selected}
      hovered={row.hovered}
      root={rootStyle ? { style: rootStyle } : undefined}
      selectBtn={{ onClick: onSelect }}
      deleteBtn={{ onClick: onDelete }}
    />
  );
});

const MemoComponentRow = memo(function MemoComponentRow({
  row,
  topPx,
  onDispatch,
}: {
  row: ProjectedRow;
  topPx?: number;
  onDispatch: DispatchFn;
}) {
  const onSelect = useCallback(() => onDispatch("selectNode", { id: row.id }), [onDispatch, row.id]);
  const onDelete = useCallback(() => onDispatch("deleteNode", { id: row.id }), [onDispatch, row.id]);
  const rootStyle =
    topPx !== undefined
      ? ({ position: "absolute", left: 0, right: 0, top: 0, transform: `translate3d(0, ${topPx}px, 0)` } as React.CSSProperties)
      : undefined;
  return (
    <ComponentRow
      label={row.label}
      depthPx={row.depthPx}
      selected={row.selected}
      hovered={row.hovered}
      root={rootStyle ? { style: rootStyle } : undefined}
      selectBtn={{ onClick: onSelect }}
      deleteBtn={{ onClick: onDelete }}
    />
  );
});

const MemoInspectorList = memo(function MemoInspectorList({
  rows,
  onDispatch,
}: {
  rows: readonly InspectorRowItem[];
  onDispatch: DispatchFn;
}) {
  return (
    <>
      {rows.map((r) => {
        if (r.kind === "section") return <SectionHeader key={r.id} title={r.title} />;
        if (r.kind === "provenance") return <ProvenanceRow key={r.id} sourceText={r.sourceText} docUrl={r.docUrl} />;
        return (
          <StyleDeclRow
            key={r.id}
            propName={r.propName}
            valueText={r.valueText}
            removeStyleBtn={{ onClick: () => onDispatch("removeStyle", { id: r.id }) }}
          />
        );
      })}
    </>
  );
});

function OptimizedWorkbenchReactView({
  vm,
  onDispatch,
}: {
  vm: ArmReactViewModel;
  onDispatch: DispatchFn;
}) {
  const rowH = 28;
  const viewH = 420;
  const overscan = 4;
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const total = vm.totalRows;
  const totalHeight = total * rowH;
  const maxScroll = Math.max(0, totalHeight - viewH);
  const clampedScroll = Math.min(vm.scrollTop, maxScroll);

  useEffect(() => {
    if (vm.virtualized && scrollRef.current && scrollRef.current.scrollTop !== clampedScroll) {
      scrollRef.current.scrollTop = clampedScroll;
    }
  }, [vm.virtualized, clampedScroll]);

  const { startIdx, slice } = useMemo(() => {
    if (!vm.virtualized) return { startIdx: 0, slice: vm.visibleRows };
    const start = Math.max(0, Math.floor(clampedScroll / rowH) - overscan);
    const end = Math.min(total, Math.ceil((clampedScroll + viewH) / rowH) + overscan);
    const needed = Math.max(0, end - start);
    const rows = vm.sliceWindow ? vm.sliceWindow(start, needed) : vm.visibleRows.slice(start, end);
    return { startIdx: start, slice: rows };
  }, [vm.virtualized, vm.visibleRows, vm.sliceWindow, clampedScroll, total]);

  const rowEls = slice.map((r, i) => {
    const topPx = vm.virtualized ? (startIdx + i) * rowH : undefined;
    if (r.kind === "folder") return <MemoFolderRow key={r.id} row={r} topPx={topPx} onDispatch={onDispatch} />;
    if (r.kind === "component") return <MemoComponentRow key={r.id} row={r} topPx={topPx} onDispatch={onDispatch} />;
    return <MemoNodeRow key={r.id} row={r} topPx={topPx} onDispatch={onDispatch} />;
  });

  const layerTreeContent = vm.virtualized ? (
    total > 0 ? (
      <div style={{ position: "relative", width: "100%", height: `${totalHeight}px`, flexShrink: 0 }}>{rowEls}</div>
    ) : undefined
  ) : rowEls.length > 0 ? (
    rowEls
  ) : undefined;

  return (
    <DesignerWorkbench
      phase={vm.phase}
      statusText={vm.statusText}
      selectedLabel={vm.selectedLabel}
      treeScroll={
        vm.virtualized
          ? {
              ref: scrollRef as any,
              style: { height: `${viewH}px` },
              onScroll: (e: any) => onDispatch("scroll", { scrollTop: e.currentTarget.scrollTop }),
            }
          : undefined
      }
      filterIn={{
        value: vm.filterQuery,
        onChange: (e: any) => onDispatch("filterChanged", { value: e.target.value }),
      }}
      renameIn={{
        value: vm.renameDraft,
        onChange: (e: any) => onDispatch("renameInput", { value: e.target.value }),
      }}
      sortBtn={{ onClick: () => onDispatch("sortToggled") }}
      openAddStyleBtn={{
        disabled: vm.addingStyle,
        onClick: () => onDispatch("openAddStyle"),
      }}
      addStyleSlot={
        vm.addingStyle ? (
          <AddStyleForm
            propNameIn={{ value: vm.newPropName, onChange: (e: any) => onDispatch("addStylePropInput", { value: e.target.value }) }}
            propValIn={{ value: vm.newPropValue, onChange: (e: any) => onDispatch("addStyleValInput", { value: e.target.value }) }}
            cancelAddBtn={{ onClick: () => onDispatch("addStyleCancelled") }}
            confirmAddBtn={{ onClick: () => onDispatch("addStyleSubmitted") }}
          />
        ) : undefined
      }
      layerTree={layerTreeContent}
      inspectorRows={vm.inspectorRows.length > 0 ? <MemoInspectorList rows={vm.inspectorRows} onDispatch={onDispatch} /> : undefined}
    />
  );
}

/**
 * Arm A: Optimized React 19 + TS projection (uses the EXACT SAME structural-sharing row cache,
 * React.memo row components, stable callbacks, and virtual spacer geometry as Arm B!).
 */
export function mountArmA(rootEl: HTMLElement, snapshot: DocNode[], virtualized = false) {
  const nodes = snapshot.map((n) => ({ ...n, styles: n.styles.map((s) => [s[0], s[1]] as [string, string]) }));
  const byId = new Map<string, DocNode>();
  for (const n of nodes) byId.set(n.id, n);

  const collapsed = new Set<string>();
  const deleted = new Set<string>();
  let selectedId = nodes[2]?.id ?? "";
  let hoveredId = "";
  let filterQuery = "";
  let renameDraft = nodes[2]?.label ?? "";
  let newPropName = "";
  let newPropValue = "";
  let sortDesc = false;
  let addingStyle = false;
  let mutationCount = 0;
  let scrollTop = 0;

  let cachedKey = "";
  let cachedRows: ProjectedRow[] = [];
  let rowIndexById = new Map<string, number>();
  let cachedSelectedId = "";
  let cachedHoveredId = "";
  let cachedInspId = "";
  let cachedInspMut = -1;
  let cachedInsp: InspectorRowItem[] = [];

  function projectVisible(): ProjectedRow[] {
    const structKey = `${filterQuery}|${sortDesc ? 1 : 0}|${collapsed.size}|${deleted.size}`;
    if (structKey !== cachedKey) {
      cachedKey = structKey;
      const q = filterQuery.toLowerCase();
      let hiddenDepth = -1;
      const rows: ProjectedRow[] = [];
      for (let i = 0; i < nodes.length; i++) {
        const n = nodes[i];
        if (deleted.has(n.id)) continue;
        if (hiddenDepth !== -1) {
          if (n.depth > hiddenDepth) continue;
          hiddenDepth = -1;
        }
        if (q && !n.label.toLowerCase().includes(q) && !n.tagLabel.toLowerCase().includes(q)) continue;
        rows.push({
          id: n.id,
          kind: n.kind,
          label: n.label,
          tagLabel: n.tagLabel,
          depthPx: `${n.depth * 14}px`,
          countLabel: String(n.childCount),
          docUrl: n.docUrl,
          expanded: !collapsed.has(n.id),
          selected: selectedId === n.id,
          hovered: hoveredId === n.id,
        });
        if (!q && n.kind === "folder" && collapsed.has(n.id)) hiddenDepth = n.depth;
      }
      if (sortDesc) rows.reverse();
      rowIndexById = new Map();
      for (let i = 0; i < rows.length; i++) rowIndexById.set(rows[i].id, i);
      cachedRows = rows;
      cachedSelectedId = selectedId;
      cachedHoveredId = hoveredId;
      return cachedRows;
    }
    if (selectedId !== cachedSelectedId || hoveredId !== cachedHoveredId) {
      const next = cachedRows.slice();
      const touch = (id: string) => {
        const idx = rowIndexById.get(id);
        if (idx !== undefined) {
          const old = next[idx];
          next[idx] = { ...old, selected: selectedId === id, hovered: hoveredId === id };
        }
      };
      touch(cachedSelectedId);
      touch(selectedId);
      touch(cachedHoveredId);
      touch(hoveredId);
      cachedSelectedId = selectedId;
      cachedHoveredId = hoveredId;
      cachedRows = next;
    }
    return cachedRows;
  }

  function projectInspector(): InspectorRowItem[] {
    if (selectedId === cachedInspId && mutationCount === cachedInspMut) return cachedInsp;
    cachedInspId = selectedId;
    cachedInspMut = mutationCount;
    const sel = byId.get(selectedId);
    if (!sel) {
      cachedInsp = [];
      return cachedInsp;
    }
    cachedInsp = [
      { id: "sec-layout", kind: "section", title: `Styles · ${sel.label}` },
      ...sel.styles.map(([k, v]) => ({ id: `decl-${k}`, kind: "decl" as const, propName: k, valueText: v })),
      { id: "prov-src", kind: "provenance", sourceText: sel.sourceText, docUrl: sel.docUrl },
    ];
    return cachedInsp;
  }

  const root: Root = createRoot(rootEl);

  function render() {
    const vis = projectVisible();
    const insp = projectInspector();
    flushSync(() => {
      root.render(
        <OptimizedWorkbenchReactView
          vm={{
            phase: addingStyle ? "addingStyle" : "idle",
            statusText: `${vis.length} visible / ${nodes.length} total · ${mutationCount} ops`,
            selectedLabel: byId.get(selectedId)?.label ?? "None",
            addingStyle,
            filterQuery,
            renameDraft,
            newPropName,
            newPropValue,
            totalRows: vis.length,
            visibleRows: vis,
            inspectorRows: insp,
            virtualized,
            scrollTop,
          }}
          onDispatch={dispatch}
        />,
      );
    });
  }

  function dispatch(ev: string, payload?: any) {
    if (addingStyle && ev !== "addStylePropInput" && ev !== "addStyleValInput" && ev !== "addStyleSubmitted" && ev !== "addStyleCancelled" && ev !== "scroll") {
      return;
    }
    switch (ev) {
      case "selectNode":
        selectedId = payload.id;
        renameDraft = byId.get(payload.id)?.label ?? "";
        mutationCount++;
        break;
      case "toggleFolder":
        if (collapsed.has(payload.id)) collapsed.delete(payload.id);
        else collapsed.add(payload.id);
        cachedKey = "";
        mutationCount++;
        break;
      case "filterChanged":
        filterQuery = payload.value ?? "";
        break;
      case "sortToggled":
        sortDesc = !sortDesc;
        mutationCount++;
        break;
      case "deleteNode":
        deleted.add(payload.id);
        cachedKey = "";
        mutationCount++;
        break;
      case "openAddStyle":
        addingStyle = true;
        break;
      case "addStyleCancelled":
      case "addStyleSubmitted":
        addingStyle = false;
        break;
      case "renameInput":
        renameDraft = payload.value ?? "";
        break;
      case "scroll":
        scrollTop = payload.scrollTop ?? 0;
        break;
    }
    render();
  }

  render();
  return {
    dispatch,
    destroy() {
      flushSync(() => root.unmount());
    },
  };
}

/**
 * Arm C (Optimized React 19 + Rust WASM core — apples-to-apples against Arm D Direct-DOM + Rust WASM!).
 */
export function mountArmCReactWasm(rootEl: HTMLElement, core: any, virtualized = false) {
  const root: Root = createRoot(rootEl);
  let ui = JSON.parse(core.view_ui_json());
  let draft = JSON.parse(core.view_draft_json());
  let inspector: InspectorRowItem[] = JSON.parse(core.view_inspector_json());
  let rows: ProjectedRow[] = virtualized ? [] : JSON.parse(core.view_tree_full_json());
  let scrollTop = 0;

  const sliceWindow = virtualized
    ? (start: number, count: number) => JSON.parse(core.view_tree_window_json(start, count))
    : undefined;

  function render() {
    flushSync(() => {
      root.render(
        <OptimizedWorkbenchReactView
          vm={{
            phase: ui.phase,
            statusText: ui.statusText,
            selectedLabel: ui.selectedLabel,
            addingStyle: ui.addingStyle,
            filterQuery: draft.filterQuery,
            renameDraft: draft.renameDraft,
            newPropName: draft.newPropName,
            newPropValue: draft.newPropValue,
            totalRows: core.tree_len(),
            visibleRows: rows,
            inspectorRows: inspector,
            virtualized,
            scrollTop,
            sliceWindow,
          }}
          onDispatch={dispatch}
        />,
      );
    });
  }

  function dispatch(ev: string, payload: any = {}) {
    if (ev === "scroll") {
      scrollTop = payload.scrollTop ?? 0;
      render();
      return;
    }
    const mask = core.dispatch(ev, JSON.stringify(payload ?? {}));
    if (mask === 0) return;
    if (mask & 1) ui = JSON.parse(core.view_ui_json());
    if (mask & 2) draft = JSON.parse(core.view_draft_json());
    if (mask & 8) inspector = JSON.parse(core.view_inspector_json());
    if (!virtualized && (mask & 4)) {
      const p = JSON.parse(core.view_tree_patch_json());
      if (p.full) {
        rows = p.rows;
      } else if (p.indices.length > 0) {
        const next = rows.slice();
        for (let i = 0; i < p.indices.length; i++) next[p.indices[i]] = p.rows[i];
        rows = next;
      }
    }
    render();
  }

  render();
  return {
    dispatch,
    destroy() {
      flushSync(() => root.unmount());
    },
  };
}
