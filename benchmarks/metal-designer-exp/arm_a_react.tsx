import React, { useMemo } from "react";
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

export interface ArmAState {
  nodes: DocNode[];
  collapsed: Set<string>;
  deleted: Set<string>;
  selectedId: string;
  hoveredId: string;
  filterQuery: string;
  renameDraft: string;
  newPropName: string;
  newPropValue: string;
  sortDesc: boolean;
  addingStyle: boolean;
  mutationCount: number;
  scrollTop: number;
  virtualized: boolean;
}

export function createArmAStore(snapshot: DocNode[], virtualized: boolean) {
  const nodes = snapshot.map((n) => ({ ...n, styles: n.styles.map((s) => [s[0], s[1]] as [string, string]) }));
  const byId = new Map<string, DocNode>();
  for (const n of nodes) byId.set(n.id, n);

  const state: ArmAState = {
    nodes,
    collapsed: new Set(),
    deleted: new Set(),
    selectedId: nodes[2]?.id ?? "",
    hoveredId: "",
    filterQuery: "",
    renameDraft: nodes[2]?.label ?? "",
    newPropName: "",
    newPropValue: "",
    sortDesc: false,
    addingStyle: false,
    mutationCount: 0,
    scrollTop: 0,
    virtualized,
  };

  function projectVisible() {
    const q = state.filterQuery.toLowerCase();
    let hiddenDepth = -1;
    const rows: Array<{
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
    }> = [];
    for (let i = 0; i < state.nodes.length; i++) {
      const n = state.nodes[i];
      if (state.deleted.has(n.id)) continue;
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
        expanded: !state.collapsed.has(n.id),
        selected: state.selectedId === n.id,
        hovered: state.hoveredId === n.id,
      });
      if (!q && n.kind === "folder" && state.collapsed.has(n.id)) {
        hiddenDepth = n.depth;
      }
    }
    if (state.sortDesc) rows.reverse();
    return rows;
  }

  function projectInspector() {
    const sel = byId.get(state.selectedId);
    if (!sel) return [];
    return [
      { id: "sec-layout", kind: "section" as const, title: `Styles · ${sel.label}` },
      ...sel.styles.map(([k, v]) => ({ id: `decl-${k}`, kind: "decl" as const, propName: k, valueText: v })),
      { id: "prov-src", kind: "provenance" as const, sourceText: sel.sourceText, docUrl: sel.docUrl },
    ];
  }

  return { state, byId, projectVisible, projectInspector };
}

function WorkbenchReactView({
  state,
  visibleRows,
  inspectorRows,
  onDispatch,
}: {
  state: ArmAState;
  visibleRows: ReturnType<ReturnType<typeof createArmAStore>["projectVisible"]>;
  inspectorRows: ReturnType<ReturnType<typeof createArmAStore>["projectInspector"]>;
  onDispatch: (ev: string, payload?: any) => void;
}) {
  const rowH = 28;
  const viewH = 420;
  const overscan = 4;
  const slice = useMemo(() => {
    if (!state.virtualized) return visibleRows;
    const start = Math.max(0, Math.floor(state.scrollTop / rowH) - overscan);
    const end = Math.min(visibleRows.length, Math.ceil((state.scrollTop + viewH) / rowH) + overscan);
    return visibleRows.slice(start, end);
  }, [visibleRows, state.virtualized, state.scrollTop]);

  const treeNodes = slice.map((r) => {
    if (r.kind === "folder") {
      return (
        <FolderRow
          key={r.id}
          label={r.label}
          depthPx={r.depthPx}
          countLabel={r.countLabel}
          expanded={r.expanded}
          selected={r.selected}
          hovered={r.hovered}
          toggleBtn={{ onClick: () => onDispatch("toggleFolder", { id: r.id }) }}
          selectBtn={{ onClick: () => onDispatch("selectNode", { id: r.id }) }}
          deleteBtn={{ onClick: () => onDispatch("deleteNode", { id: r.id }) }}
        />
      );
    }
    if (r.kind === "component") {
      return (
        <ComponentRow
          key={r.id}
          label={r.label}
          depthPx={r.depthPx}
          selected={r.selected}
          hovered={r.hovered}
          selectBtn={{ onClick: () => onDispatch("selectNode", { id: r.id }) }}
          deleteBtn={{ onClick: () => onDispatch("deleteNode", { id: r.id }) }}
        />
      );
    }
    return (
      <NodeRow
        key={r.id}
        label={r.label}
        tagLabel={r.tagLabel}
        depthPx={r.depthPx}
        docUrl={r.docUrl}
        selected={r.selected}
        hovered={r.hovered}
        selectBtn={{ onClick: () => onDispatch("selectNode", { id: r.id }) }}
        deleteBtn={{ onClick: () => onDispatch("deleteNode", { id: r.id }) }}
      />
    );
  });

  const inspNodes = inspectorRows.map((r) => {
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
  });

  return (
    <DesignerWorkbench
      phase={state.addingStyle ? "addingStyle" : "idle"}
      statusText={`${visibleRows.length} visible / ${state.nodes.length} total · ${state.mutationCount} ops`}
      selectedLabel={state.selectedId || "None"}
      filterIn={{
        value: state.filterQuery,
        onChange: (e: any) => onDispatch("filterChanged", { value: e.target.value }),
      }}
      renameIn={{
        value: state.renameDraft,
        onChange: (e: any) => onDispatch("renameInput", { value: e.target.value }),
      }}
      sortBtn={{ onClick: () => onDispatch("sortToggled") }}
      openAddStyleBtn={{
        disabled: state.addingStyle,
        onClick: () => onDispatch("openAddStyle"),
      }}
      addStyleSlot={
        state.addingStyle ? (
          <AddStyleForm
            propNameIn={{ value: state.newPropName, onChange: (e: any) => onDispatch("addStylePropInput", { value: e.target.value }) }}
            propValIn={{ value: state.newPropValue, onChange: (e: any) => onDispatch("addStyleValInput", { value: e.target.value }) }}
            cancelAddBtn={{ onClick: () => onDispatch("addStyleCancelled") }}
            confirmAddBtn={{ onClick: () => onDispatch("addStyleSubmitted") }}
          />
        ) : undefined
      }
      layerTree={treeNodes.length > 0 ? treeNodes : undefined}
      inspectorRows={inspNodes.length > 0 ? inspNodes : undefined}
    />
  );
}

export function mountArmA(rootEl: HTMLElement, snapshot: DocNode[], virtualized = false) {
  const store = createArmAStore(snapshot, virtualized);
  const root: Root = createRoot(rootEl);

  function dispatch(ev: string, payload?: any) {
    const s = store.state;
    switch (ev) {
      case "selectNode":
        s.selectedId = payload.id;
        s.renameDraft = store.byId.get(payload.id)?.label ?? "";
        s.mutationCount++;
        break;
      case "toggleFolder":
        if (s.collapsed.has(payload.id)) s.collapsed.delete(payload.id);
        else s.collapsed.add(payload.id);
        s.mutationCount++;
        break;
      case "filterChanged":
        s.filterQuery = payload.value ?? "";
        break;
      case "sortToggled":
        s.sortDesc = !s.sortDesc;
        s.mutationCount++;
        break;
      case "deleteNode":
        s.deleted.add(payload.id);
        s.mutationCount++;
        break;
      case "openAddStyle":
        s.addingStyle = true;
        break;
      case "addStyleCancelled":
      case "addStyleSubmitted":
        s.addingStyle = false;
        break;
      case "renameInput":
        s.renameDraft = payload.value ?? "";
        break;
      case "scroll":
        s.scrollTop = payload.scrollTop ?? 0;
        break;
    }
    render();
  }

  function render() {
    const vis = store.projectVisible();
    const insp = store.projectInspector();
    flushSync(() => {
      root.render(
        <WorkbenchReactView
          state={{ ...store.state }}
          visibleRows={vis}
          inspectorRows={insp}
          onDispatch={dispatch}
        />,
      );
    });
  }

  render();
  return {
    dispatch,
    destroy() {
      flushSync(() => root.unmount());
    },
  };
}
