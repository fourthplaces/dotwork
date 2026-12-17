//! Isolated Arm C/D Experiment Core:
//! Real Rust `paperclip` `Arc<Document>` + Tinkertank Rust `.machine` (`state_epoch`, `can_accept`,
//! `dirty_views` bitmask, parameterized `view_tree_window(offset, limit)`, `bfs_verify`) compiled
//! to WASM for Paperclip Direct-DOM.
//!
//! Single State Authority: ALL mutable document state (`DocIndex`) lives inside `DesignerData.doc`
//! and is mutated EXCLUSIVELY inside accepted `DesignerPure` transitions. Every view projection
//! (`ui`, `draft`, `tree`, `treeWindow`, `inspector`) is served directly by `DesignerMachine::view_*`.

#[allow(dead_code, unused_variables, clippy::all)]
pub mod designer_gen;

use std::collections::BTreeMap;
use std::sync::Arc;

use designer_gen::{
    DesignerData, DesignerEvent, DesignerMachine, DesignerPure, DesignerState, DraftView,
    InspectorKind, InspectorRow, InspectorView, LayerKind, LayerRow, TreeView, TreeWindow, UiView,
};
use paperclip::ast::{ChildNode, Document, ElementNode};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// Generate a realistic valid `.pc` document with `total_nodes` elements, including:
/// - Root component `DesignCanvas`
/// - `folder_0` containing 500 direct children (for the 500-child expand/collapse benchmark)
/// - Additional nested folders/components/leaf nodes with real style declarations
pub fn generate_synthetic_pc(total_nodes: usize) -> String {
    let total = total_nodes.max(20);
    let mut s = String::with_capacity(total * 96);
    s.push_str("target html\n\npublic component DesignCanvas {\n  render div root {\n    style { display: flex; flexDirection: column; gap: 8px }\n");

    let mut count = 2usize; // DesignCanvas + root
    let folder0_children = 500usize.min(total.saturating_sub(count + 1));
    s.push_str("    div folder_0 {\n      style { display: flex; flexDirection: column; padding: 8px }\n");
    count += 1;
    for i in 0..folder0_children {
        s.push_str(&format!(
            "      div item_{i} {{ style {{ padding: 4px; color: #f1f5f9 }} text \"Item {i}\" }}\n"
        ));
        count += 1;
    }
    s.push_str("    }\n");

    let mut folder_id = 1usize;
    while count < total {
        s.push_str(&format!(
            "    div folder_{folder_id} {{\n      style {{ display: flex; gap: 4px }}\n"
        ));
        count += 1;
        let chunk = 24usize.min(total.saturating_sub(count));
        for j in 0..chunk {
            let tag = match j % 3 {
                0 => "button",
                1 => "span",
                _ => "div",
            };
            s.push_str(&format!(
                "      {tag} node_{count} {{ style {{ fontSize: 12px; padding: 2px }} text \"Node {count}\" }}\n"
            ));
            count += 1;
        }
        s.push_str("    }\n");
        folder_id += 1;
    }

    s.push_str("  }\n}\n");
    s
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub kind: &'static str,
    pub label: String,
    #[serde(skip_serializing)]
    pub label_lower: String,
    pub tag_label: String,
    #[serde(skip_serializing)]
    pub tag_lower: String,
    pub depth: usize,
    pub child_count: usize,
    pub doc_url: String,
    pub styles: Vec<(String, String)>,
    pub source_text: String,
}

/// Pure, zero-I/O indexed document state owned inside `DesignerData.doc`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DocIndex {
    pub nodes: Vec<DocNode>,
    pub node_idx_by_id: BTreeMap<String, usize>,
    pub collapsed: Vec<bool>,
    pub deleted: Vec<bool>,
    pub visible_indices: Vec<usize>,
    pub visible_pos: Vec<i32>,
    pub pending_row_patches: Vec<usize>,
    pub tree_structure_dirty: bool,
    pub last_dirty_views: u64,
}

impl DocIndex {
    pub fn from_document(doc: &Document) -> Self {
        let nodes = flatten_pc_document(doc);
        let n_len = nodes.len();
        let mut node_idx_by_id = BTreeMap::new();
        for (i, n) in nodes.iter().enumerate() {
            node_idx_by_id.insert(n.id.clone(), i);
        }
        let mut idx = Self {
            nodes,
            node_idx_by_id,
            collapsed: vec![false; n_len],
            deleted: vec![false; n_len],
            visible_indices: Vec::with_capacity(n_len),
            visible_pos: vec![-1; n_len],
            pending_row_patches: Vec::new(),
            tree_structure_dirty: true,
            last_dirty_views: 0,
        };
        idx.rebuild_visible("", false);
        idx
    }

    pub fn reset_session(&mut self) {
        self.collapsed.fill(false);
        self.deleted.fill(false);
        self.pending_row_patches.clear();
        self.tree_structure_dirty = true;
        self.last_dirty_views = 0;
        self.rebuild_visible("", false);
    }

    fn rebuild_visible(&mut self, filter_query: &str, sort_desc: bool) {
        let q = filter_query.to_ascii_lowercase();
        let has_q = !q.is_empty();
        let mut hidden_depth: Option<usize> = None;

        self.visible_indices.clear();
        self.visible_pos.fill(-1);

        for (i, n) in self.nodes.iter().enumerate() {
            if self.deleted[i] {
                continue;
            }
            if let Some(hd) = hidden_depth {
                if n.depth > hd {
                    continue;
                } else {
                    hidden_depth = None;
                }
            }
            if has_q && !n.label_lower.contains(&q) && !n.tag_lower.contains(&q) {
                continue;
            }
            self.visible_indices.push(i);
            if !has_q && n.kind == "folder" && self.collapsed[i] {
                hidden_depth = Some(n.depth);
            }
        }

        if sort_desc {
            self.visible_indices.reverse();
        }

        for (pos, &idx) in self.visible_indices.iter().enumerate() {
            self.visible_pos[idx] = pos as i32;
        }
    }

    fn project_layer_row(&self, idx: usize, selected_id: &str, hovered_id: &str) -> LayerRow {
        let n = &self.nodes[idx];
        LayerRow {
            id: n.id.clone(),
            kind: match n.kind {
                "folder" => LayerKind::Folder,
                "component" => LayerKind::Component,
                _ => LayerKind::Node,
            },
            label: n.label.clone(),
            tag_label: n.tag_label.clone(),
            depth_px: format!("{}px", n.depth * 14),
            count_label: n.child_count.to_string(),
            doc_url: n.doc_url.clone(),
            expanded: !self.collapsed[idx],
            selected: selected_id == n.id,
            hovered: hovered_id == n.id,
        }
    }
}

fn flatten_pc_document(doc: &Document) -> Vec<DocNode> {
    let mut out = Vec::new();
    for comp in &doc.components {
        let comp_id = comp.name.clone();
        out.push(DocNode {
            id: comp_id.clone(),
            parent_id: None,
            kind: "component",
            label_lower: comp_id.to_ascii_lowercase(),
            label: comp_id.clone(),
            tag_lower: "component".into(),
            tag_label: "component".into(),
            depth: 0,
            child_count: 1,
            doc_url: format!("https://dotwork.dev/component/{comp_id}"),
            styles: vec![("display".into(), "flex".into())],
            source_text: format!("synthetic.pc:{}", comp.span.start),
        });
        if let Some(root) = &comp.render {
            walk_el(root, Some(&comp_id), 1, &mut out);
        }
    }
    out
}

fn walk_el(el: &ElementNode, parent_id: Option<&str>, depth: usize, out: &mut Vec<DocNode>) {
    let el_children: Vec<&ElementNode> = el
        .children
        .iter()
        .filter_map(|c| match c {
            ChildNode::Element(sub) => Some(sub),
            _ => None,
        })
        .collect();
    let id = el
        .name
        .clone()
        .unwrap_or_else(|| format!("el-{}", out.len()));
    let kind = if !el_children.is_empty() || el.tag == "section" {
        "folder"
    } else {
        "node"
    };
    let mut styles = Vec::new();
    for sb in &el.styles {
        for decl in &sb.declarations {
            styles.push((decl.name.clone(), format!("{:?}", decl.value)));
        }
    }
    if styles.is_empty() {
        styles.push(("display".into(), "flex".into()));
        styles.push(("padding".into(), "4px".into()));
    }
    out.push(DocNode {
        id: id.clone(),
        parent_id: parent_id.map(String::from),
        kind,
        label_lower: id.to_ascii_lowercase(),
        label: id.clone(),
        tag_lower: el.tag.to_ascii_lowercase(),
        tag_label: el.tag.clone(),
        depth,
        child_count: el_children.len(),
        doc_url: format!("https://dotwork.dev/node/{id}"),
        styles,
        source_text: format!("synthetic.pc:{}", el.span.start),
    });
    for sub in el_children {
        walk_el(sub, Some(&id), depth + 1, out);
    }
}

/// Pure Tinkertank handler implementation — SINGLE source of truth for EVERY mutation & view,
/// verified by `bfs_verify`.
pub struct DesignerPureImpl;

impl DesignerPureImpl {
    fn apply_rename_commit(data: &mut DesignerData, value: &str) {
        data.rename_draft = value.to_string();
        data.mutation_count += 1;
        let sel = data.selected_id.clone();
        if let Some(doc) = data.doc.as_mut() {
            doc.pending_row_patches.clear();
            if let Some(&idx) = doc.node_idx_by_id.get(&sel) {
                doc.nodes[idx].label_lower = value.to_ascii_lowercase();
                doc.nodes[idx].label = value.to_string();
                let pos = doc.visible_pos[idx];
                if pos >= 0 {
                    doc.pending_row_patches.push(pos as usize);
                }
            }
            doc.tree_structure_dirty = false;
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT
                | DesignerMachine::VIEW_DRAFT_BIT
                | DesignerMachine::VIEW_TREE_BIT;
        }
    }

    fn apply_rename_cancel(data: &mut DesignerData) {
        let sel = data.selected_id.clone();
        if let Some(doc) = data.doc.as_mut() {
            if let Some(&idx) = doc.node_idx_by_id.get(&sel) {
                data.rename_draft = doc.nodes[idx].label.clone();
            }
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_DRAFT_BIT;
        }
    }
}

impl DesignerPure for DesignerPureImpl {
    fn on_idle_select_node(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        let prev = data.selected_id.clone();
        data.selected_id = id.to_string();
        data.mutation_count += 1;
        if let Some(doc) = data.doc.as_mut() {
            if let Some(&idx) = doc.node_idx_by_id.get(id) {
                data.rename_draft = doc.nodes[idx].label.clone();
            } else {
                data.rename_draft = id.to_string();
            }
            doc.pending_row_patches.clear();
            if let Some(&pidx) = doc.node_idx_by_id.get(&prev) {
                let pos = doc.visible_pos[pidx];
                if pos >= 0 {
                    doc.pending_row_patches.push(pos as usize);
                }
            }
            if let Some(&nidx) = doc.node_idx_by_id.get(id) {
                let pos = doc.visible_pos[nidx];
                if pos >= 0 && !doc.pending_row_patches.contains(&(pos as usize)) {
                    doc.pending_row_patches.push(pos as usize);
                }
            }
            doc.tree_structure_dirty = false;
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT
                | DesignerMachine::VIEW_DRAFT_BIT
                | DesignerMachine::VIEW_TREE_BIT
                | DesignerMachine::VIEW_INSPECTOR_BIT;
        } else {
            data.rename_draft = id.to_string();
        }
    }

    fn on_idle_hover_node(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        let prev = data.hovered_id.clone();
        data.hovered_id = id.to_string();
        if let Some(doc) = data.doc.as_mut() {
            doc.pending_row_patches.clear();
            if let Some(&pidx) = doc.node_idx_by_id.get(&prev) {
                let pos = doc.visible_pos[pidx];
                if pos >= 0 {
                    doc.pending_row_patches.push(pos as usize);
                }
            }
            if let Some(&nidx) = doc.node_idx_by_id.get(id) {
                let pos = doc.visible_pos[nidx];
                if pos >= 0 && !doc.pending_row_patches.contains(&(pos as usize)) {
                    doc.pending_row_patches.push(pos as usize);
                }
            }
            doc.tree_structure_dirty = false;
            doc.last_dirty_views = DesignerMachine::VIEW_TREE_BIT;
        }
    }

    fn on_idle_toggle_folder(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        data.mutation_count += 1;
        let q = data.filter_query.clone();
        let sort_desc = data.sort_desc;
        if let Some(doc) = data.doc.as_mut() {
            if let Some(&idx) = doc.node_idx_by_id.get(id) {
                doc.collapsed[idx] = !doc.collapsed[idx];
            }
            doc.rebuild_visible(&q, sort_desc);
            doc.tree_structure_dirty = true;
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_TREE_BIT;
        }
    }

    fn on_idle_filter_changed(
        &self,
        _state: &mut DesignerState,
        data: &mut DesignerData,
        value: &str,
    ) {
        data.filter_query = value.to_string();
        let sort_desc = data.sort_desc;
        if let Some(doc) = data.doc.as_mut() {
            let prev_len = doc.visible_indices.len();
            let prev_first = doc.visible_indices.first().copied();
            let prev_last = doc.visible_indices.last().copied();
            doc.rebuild_visible(value, sort_desc);
            let mut dirty = DesignerMachine::VIEW_DRAFT_BIT;
            if doc.visible_indices.len() != prev_len
                || doc.visible_indices.first().copied() != prev_first
                || doc.visible_indices.last().copied() != prev_last
            {
                doc.tree_structure_dirty = true;
                dirty |= DesignerMachine::VIEW_TREE_BIT | DesignerMachine::VIEW_UI_BIT;
            }
            doc.last_dirty_views = dirty;
        }
    }

    fn on_idle_sort_toggled(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        data.sort_desc = !data.sort_desc;
        data.mutation_count += 1;
        let q = data.filter_query.clone();
        let sort_desc = data.sort_desc;
        if let Some(doc) = data.doc.as_mut() {
            doc.rebuild_visible(&q, sort_desc);
            doc.tree_structure_dirty = true;
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_TREE_BIT;
        }
    }

    fn on_idle_delete_node(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        if data.selected_id == id {
            data.selected_id.clear();
        }
        data.mutation_count += 1;
        let q = data.filter_query.clone();
        let sort_desc = data.sort_desc;
        if let Some(doc) = data.doc.as_mut() {
            if let Some(&idx) = doc.node_idx_by_id.get(id) {
                doc.deleted[idx] = true;
            }
            doc.rebuild_visible(&q, sort_desc);
            doc.tree_structure_dirty = true;
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT
                | DesignerMachine::VIEW_TREE_BIT
                | DesignerMachine::VIEW_INSPECTOR_BIT;
        }
    }

    fn on_idle_style_value_committed(
        &self,
        _state: &mut DesignerState,
        data: &mut DesignerData,
        id: &str,
        value: &str,
    ) {
        let sel = data.selected_id.clone();
        if let Some(doc) = data.doc.as_mut() {
            if let Some(&idx) = doc.node_idx_by_id.get(&sel) {
                if let Some(st) = doc.nodes[idx]
                    .styles
                    .iter_mut()
                    .find(|(k, _)| format!("decl-{k}") == id)
                {
                    st.1 = value.to_string();
                }
            }
            doc.last_dirty_views = DesignerMachine::VIEW_INSPECTOR_BIT;
        }
    }

    fn on_idle_remove_style(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        let sel = data.selected_id.clone();
        if let Some(doc) = data.doc.as_mut() {
            if let Some(&idx) = doc.node_idx_by_id.get(&sel) {
                doc.nodes[idx]
                    .styles
                    .retain(|(k, _)| format!("decl-{k}") != id);
            }
            doc.last_dirty_views = DesignerMachine::VIEW_INSPECTOR_BIT;
        }
    }

    fn on_idle_rename_input(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.rename_draft = value.to_string();
        if let Some(doc) = data.doc.as_mut() {
            doc.last_dirty_views = DesignerMachine::VIEW_DRAFT_BIT;
        }
    }

    fn on_idle_rename_committed(
        &self,
        _state: &mut DesignerState,
        data: &mut DesignerData,
        value: &str,
    ) {
        Self::apply_rename_commit(data, value);
    }

    fn on_idle_rename_cancelled(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        Self::apply_rename_cancel(data);
    }

    fn on_idle_open_add_style(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        if let Some(doc) = data.doc.as_mut() {
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_DRAFT_BIT;
        }
    }

    fn on_renaming_rename_input(
        &self,
        _state: &mut DesignerState,
        data: &mut DesignerData,
        value: &str,
    ) {
        data.rename_draft = value.to_string();
        if let Some(doc) = data.doc.as_mut() {
            doc.last_dirty_views = DesignerMachine::VIEW_DRAFT_BIT;
        }
    }

    fn on_renaming_rename_committed(
        &self,
        _state: &mut DesignerState,
        data: &mut DesignerData,
        value: &str,
    ) {
        Self::apply_rename_commit(data, value);
    }

    fn on_renaming_rename_cancelled(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        Self::apply_rename_cancel(data);
    }

    fn on_adding_style_add_style_prop_input(
        &self,
        _state: &mut DesignerState,
        data: &mut DesignerData,
        value: &str,
    ) {
        data.new_prop_name = value.to_string();
        if let Some(doc) = data.doc.as_mut() {
            doc.last_dirty_views = DesignerMachine::VIEW_DRAFT_BIT;
        }
    }

    fn on_adding_style_add_style_val_input(
        &self,
        _state: &mut DesignerState,
        data: &mut DesignerData,
        value: &str,
    ) {
        data.new_prop_value = value.to_string();
        if let Some(doc) = data.doc.as_mut() {
            doc.last_dirty_views = DesignerMachine::VIEW_DRAFT_BIT;
        }
    }

    fn on_adding_style_add_style_submitted(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        let p = std::mem::take(&mut data.new_prop_name);
        let v = std::mem::take(&mut data.new_prop_value);
        let sel = data.selected_id.clone();
        data.mutation_count += 1;
        if let Some(doc) = data.doc.as_mut() {
            if !p.is_empty() {
                if let Some(&idx) = doc.node_idx_by_id.get(&sel) {
                    doc.nodes[idx]
                        .styles
                        .push((p, if v.is_empty() { "initial".into() } else { v }));
                }
            }
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT
                | DesignerMachine::VIEW_DRAFT_BIT
                | DesignerMachine::VIEW_INSPECTOR_BIT;
        }
    }

    fn on_adding_style_add_style_cancelled(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        data.new_prop_name.clear();
        data.new_prop_value.clear();
        if let Some(doc) = data.doc.as_mut() {
            doc.last_dirty_views = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_DRAFT_BIT;
        }
    }

    fn property_0(
        &self,
        before: &DesignerState,
        after: &DesignerState,
        event: &DesignerEvent,
    ) -> bool {
        if matches!(before, DesignerState::AddingStyle) && !matches!(after, DesignerState::AddingStyle)
        {
            matches!(
                event,
                DesignerEvent::AddStyleSubmitted | DesignerEvent::AddStyleCancelled
            )
        } else {
            true
        }
    }

    fn view_ui(&self, state: &DesignerState, data: &DesignerData) -> UiView {
        let (vis_len, total_len, sel_label) = if let Some(doc) = data.doc.as_ref() {
            let lbl = doc
                .node_idx_by_id
                .get(&data.selected_id)
                .map(|&idx| doc.nodes[idx].label.clone())
                .unwrap_or_else(|| "None".into());
            (doc.visible_indices.len(), doc.nodes.len(), lbl)
        } else {
            (
                0,
                0,
                if data.selected_id.is_empty() {
                    "None".into()
                } else {
                    data.selected_id.clone()
                },
            )
        };
        UiView {
            phase: state.path().to_string(),
            status_text: format!("{vis_len} visible / {total_len} total · {} ops", data.mutation_count),
            selected_label: sel_label,
            adding_style: matches!(state, DesignerState::AddingStyle),
        }
    }

    fn view_draft(&self, _state: &DesignerState, data: &DesignerData) -> DraftView {
        DraftView {
            filter_query: data.filter_query.clone(),
            rename_draft: data.rename_draft.clone(),
            new_prop_name: data.new_prop_name.clone(),
            new_prop_value: data.new_prop_value.clone(),
        }
    }

    fn view_tree(&self, _state: &DesignerState, data: &DesignerData) -> TreeView {
        let Some(doc) = data.doc.as_ref() else {
            return TreeView { rows: Vec::new() };
        };
        let rows = doc
            .visible_indices
            .iter()
            .map(|&idx| doc.project_layer_row(idx, &data.selected_id, &data.hovered_id))
            .collect();
        TreeView { rows }
    }

    fn view_tree_window(
        &self,
        _state: &DesignerState,
        data: &DesignerData,
        offset: u64,
        limit: u64,
    ) -> TreeWindow {
        let Some(doc) = data.doc.as_ref() else {
            return TreeWindow {
                total: 0,
                rows: Vec::new(),
            };
        };
        let total = doc.visible_indices.len();
        let s = (offset as usize).min(total);
        let e = (s + limit as usize).min(total);
        let rows = doc.visible_indices[s..e]
            .iter()
            .map(|&idx| doc.project_layer_row(idx, &data.selected_id, &data.hovered_id))
            .collect();
        TreeWindow {
            total: total as u64,
            rows,
        }
    }

    fn view_inspector(&self, _state: &DesignerState, data: &DesignerData) -> InspectorView {
        let Some(doc) = data.doc.as_ref() else {
            return InspectorView { rows: Vec::new() };
        };
        let mut rows = Vec::new();
        if let Some(&idx) = doc.node_idx_by_id.get(&data.selected_id) {
            let n = &doc.nodes[idx];
            rows.push(InspectorRow {
                id: "sec-layout".into(),
                kind: InspectorKind::Section,
                title: format!("Styles · {}", n.label),
                prop_name: String::new(),
                value_text: String::new(),
                source_text: String::new(),
                doc_url: String::new(),
            });
            for (k, v) in &n.styles {
                rows.push(InspectorRow {
                    id: format!("decl-{k}"),
                    kind: InspectorKind::Decl,
                    title: String::new(),
                    prop_name: k.clone(),
                    value_text: v.clone(),
                    source_text: String::new(),
                    doc_url: String::new(),
                });
            }
            rows.push(InspectorRow {
                id: "prov-src".into(),
                kind: InspectorKind::Provenance,
                title: String::new(),
                prop_name: String::new(),
                value_text: String::new(),
                source_text: n.source_text.clone(),
                doc_url: n.doc_url.clone(),
            });
        }
        InspectorView { rows }
    }
}

// ── Thin camelCase JSON Wire Structs (Zero Projection Logic!) ────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsUiView {
    phase: String,
    status_text: String,
    selected_label: String,
    adding_style: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsDraftView {
    filter_query: String,
    rename_draft: String,
    new_prop_name: String,
    new_prop_value: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsLayerRow {
    id: String,
    kind: &'static str,
    label: String,
    tag_label: String,
    depth_px: String,
    count_label: String,
    doc_url: String,
    expanded: bool,
    selected: bool,
    hovered: bool,
}

impl From<LayerRow> for JsLayerRow {
    fn from(r: LayerRow) -> Self {
        Self {
            id: r.id,
            kind: match r.kind {
                LayerKind::Folder => "folder",
                LayerKind::Component => "component",
                LayerKind::Node => "node",
            },
            label: r.label,
            tag_label: r.tag_label,
            depth_px: r.depth_px,
            count_label: r.count_label,
            doc_url: r.doc_url,
            expanded: r.expanded,
            selected: r.selected,
            hovered: r.hovered,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsInspectorRow {
    id: String,
    kind: &'static str,
    title: String,
    prop_name: String,
    value_text: String,
    source_text: String,
    doc_url: String,
}

impl From<InspectorRow> for JsInspectorRow {
    fn from(r: InspectorRow) -> Self {
        Self {
            id: r.id,
            kind: match r.kind {
                InspectorKind::Section => "section",
                InspectorKind::Decl => "decl",
                InspectorKind::Provenance => "provenance",
            },
            title: r.title,
            prop_name: r.prop_name,
            value_text: r.value_text,
            source_text: r.source_text,
            doc_url: r.doc_url,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsTreePatch {
    full: bool,
    total: usize,
    indices: Vec<usize>,
    rows: Vec<JsLayerRow>,
}

/// Thin WASM host wrapper over `DesignerMachine` — ZERO parallel mutable document state!
#[wasm_bindgen]
pub struct WasmDesignerCore {
    _doc: Arc<Document>,
    machine: DesignerMachine,
    pure: DesignerPureImpl,
}

#[wasm_bindgen]
impl WasmDesignerCore {
    #[wasm_bindgen(constructor)]
    pub fn new(node_count: u32) -> Result<WasmDesignerCore, JsValue> {
        let src = generate_synthetic_pc(node_count as usize);
        let parsed = paperclip::parser::parse_document(&src, "synthetic.pc")
            .map_err(|e| JsValue::from_str(&format!("paperclip parse error: {e:?}")))?;
        let doc = Arc::new(parsed);
        let doc_index = DocIndex::from_document(&doc);
        let pure = DesignerPureImpl;
        let (mut machine, _) = DesignerMachine::new_with_pure(&pure);
        if let Some(first) = doc_index.nodes.get(2) {
            machine.data.selected_id = first.id.clone();
            machine.data.rename_draft = first.label.clone();
        }
        machine.data.doc = Some(doc_index);
        Ok(WasmDesignerCore {
            _doc: doc,
            machine,
            pure,
        })
    }

    /// Reset transient session state while keeping the parsed `Arc<Document>` intact.
    pub fn reset(&mut self) {
        let mut doc_index = self.machine.data.doc.take().unwrap_or_else(|| DocIndex::from_document(&self._doc));
        doc_index.reset_session();
        let (mut machine, _) = DesignerMachine::new_with_pure(&self.pure);
        if let Some(first) = doc_index.nodes.get(2) {
            machine.data.selected_id = first.id.clone();
            machine.data.rename_draft = first.label.clone();
        }
        machine.data.doc = Some(doc_index);
        self.machine = machine;
    }

    pub fn export_doc_snapshot_json(&self) -> String {
        let nodes = self
            .machine
            .data
            .doc
            .as_ref()
            .map(|d| d.nodes.as_slice())
            .unwrap_or(&[]);
        serde_json::to_string(nodes).unwrap_or_else(|_| "[]".into())
    }

    pub fn state_epoch(&self) -> u32 {
        self.machine.state_epoch() as u32
    }

    pub fn can_accept(&self, event: &str) -> bool {
        self.machine.can_accept(event)
    }

    pub fn tree_len(&self) -> u32 {
        self.machine
            .data
            .doc
            .as_ref()
            .map(|d| d.visible_indices.len() as u32)
            .unwrap_or(0)
    }

    /// Pure JSON -> `DesignerEvent` bridge into `self.machine.step(...)`.
    /// Single state authority: rejected events NEVER invoke `DesignerPure` and produce dirty = 0!
    pub fn dispatch(&mut self, event: &str, payload_json: &str) -> u32 {
        if !self.machine.can_accept(event) {
            return 0;
        }
        let payload: serde_json::Value =
            serde_json::from_str(payload_json).unwrap_or(serde_json::Value::Null);
        let str_arg = |k: &str| {
            payload
                .get(k)
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string()
        };

        let ev = match event {
            "selectNode" => DesignerEvent::SelectNode { id: str_arg("id") },
            "hoverNode" => DesignerEvent::HoverNode { id: str_arg("id") },
            "toggleFolder" => DesignerEvent::ToggleFolder { id: str_arg("id") },
            "filterChanged" => DesignerEvent::FilterChanged { value: str_arg("value") },
            "sortToggled" => DesignerEvent::SortToggled,
            "deleteNode" => DesignerEvent::DeleteNode { id: str_arg("id") },
            "startRename" => DesignerEvent::StartRename,
            "renameInput" => DesignerEvent::RenameInput { value: str_arg("value") },
            "renameCommitted" => DesignerEvent::RenameCommitted { value: str_arg("value") },
            "renameCancelled" => DesignerEvent::RenameCancelled,
            "openAddStyle" => DesignerEvent::OpenAddStyle,
            "addStylePropInput" => DesignerEvent::AddStylePropInput { value: str_arg("value") },
            "addStyleValInput" => DesignerEvent::AddStyleValInput { value: str_arg("value") },
            "addStyleSubmitted" => DesignerEvent::AddStyleSubmitted,
            "addStyleCancelled" => DesignerEvent::AddStyleCancelled,
            "styleValueCommitted" => DesignerEvent::StyleValueCommitted {
                id: str_arg("id"),
                value: str_arg("value"),
            },
            "removeStyle" => DesignerEvent::RemoveStyle { id: str_arg("id") },
            _ => return 0,
        };

        if let Some(doc) = self.machine.data.doc.as_mut() {
            doc.last_dirty_views = 0;
        }
        let _ = self.machine.take_dirty_views();
        let _ = self.machine.step(ev, &self.pure);
        let dirty = self
            .machine
            .data
            .doc
            .as_ref()
            .map(|d| d.last_dirty_views)
            .unwrap_or(0);
        let _ = self.machine.take_dirty_views();
        self.machine.mark_view_dirty(dirty);
        dirty as u32
    }

    pub fn view_ui_json(&self) -> String {
        let v = self.machine.view_ui(&self.pure);
        serde_json::to_string(&JsUiView {
            phase: v.phase,
            status_text: v.status_text,
            selected_label: v.selected_label,
            adding_style: v.adding_style,
        })
        .unwrap_or_else(|_| "{}".into())
    }

    pub fn view_draft_json(&self) -> String {
        let v = self.machine.view_draft(&self.pure);
        serde_json::to_string(&JsDraftView {
            filter_query: v.filter_query,
            rename_draft: v.rename_draft,
            new_prop_name: v.new_prop_name,
            new_prop_value: v.new_prop_value,
        })
        .unwrap_or_else(|_| "{}".into())
    }

    pub fn view_inspector_json(&self) -> String {
        let v = self.machine.view_inspector(&self.pure);
        let rows: Vec<JsInspectorRow> = v.rows.into_iter().map(JsInspectorRow::from).collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
    }

    pub fn view_tree_full_json(&self) -> String {
        let v = self.machine.view_tree(&self.pure);
        let rows: Vec<JsLayerRow> = v.rows.into_iter().map(JsLayerRow::from).collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
    }

    /// Zero-full-copy window-sliced WASM->JS pull served DIRECTLY by Tinkertank's generated
    /// parameterized view `DesignerMachine::view_tree_window(offset, limit)`!
    pub fn view_tree_window_json(&self, start: u32, count: u32) -> String {
        let win = self.machine.view_tree_window(&self.pure, start as u64, count as u64);
        let rows: Vec<JsLayerRow> = win.rows.into_iter().map(JsLayerRow::from).collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
    }

    /// Sparse delta patch for non-virtualized 1k LIS trees: pulls full `view_tree` on structural
    /// changes, or ONLY the 1–2 dirty rows via `view_tree_window(pos, 1)` on select/hover/rename!
    pub fn view_tree_patch_json(&mut self) -> String {
        let is_full = self
            .machine
            .data
            .doc
            .as_ref()
            .map(|d| d.tree_structure_dirty)
            .unwrap_or(true);
        if is_full {
            if let Some(doc) = self.machine.data.doc.as_mut() {
                doc.tree_structure_dirty = false;
                doc.pending_row_patches.clear();
            }
            let rows: Vec<JsLayerRow> = self
                .machine
                .view_tree(&self.pure)
                .rows
                .into_iter()
                .map(JsLayerRow::from)
                .collect();
            let p = JsTreePatch {
                full: true,
                total: rows.len(),
                indices: Vec::new(),
                rows,
            };
            serde_json::to_string(&p).unwrap_or_else(|_| "{}".into())
        } else {
            let patches = self
                .machine
                .data
                .doc
                .as_mut()
                .map(|d| std::mem::take(&mut d.pending_row_patches))
                .unwrap_or_default();
            let mut indices = Vec::with_capacity(patches.len());
            let mut rows = Vec::with_capacity(patches.len());
            for pos in patches {
                let win = self.machine.view_tree_window(&self.pure, pos as u64, 1);
                if let Some(row) = win.rows.into_iter().next() {
                    indices.push(pos);
                    rows.push(JsLayerRow::from(row));
                }
            }
            let p = JsTreePatch {
                full: false,
                total: self.tree_len() as usize,
                indices,
                rows,
            };
            serde_json::to_string(&p).unwrap_or_else(|_| "{}".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bfs_verify_designer_machine_and_check_epoch_can_accept_dirty_views() {
        let pure = DesignerPureImpl;
        let report = designer_gen::bfs_verify(&pure, 6, 5_000)
            .expect("bfs_verify MUST pass with zero property counterexamples");
        assert!(report.explored_states >= 3, "explored: {:?}", report);

        let (mut m, _) = DesignerMachine::new_with_pure(&pure);
        assert_eq!(m.state_epoch(), 1);
        assert!(m.can_accept("openAddStyle"));
        assert!(!m.can_accept("addStyleSubmitted"));

        let _ = m.step(DesignerEvent::FilterChanged { value: "btn".into() }, &pure);
        assert_eq!(m.state_epoch(), 1);

        let _ = m.step(DesignerEvent::OpenAddStyle, &pure);
        assert_eq!(m.state_epoch(), 2);
        assert!(m.can_accept("addStyleSubmitted"));
        assert!(!m.can_accept("openAddStyle"));
    }

    #[test]
    fn parses_real_1k_and_10k_node_pc_documents_and_serves_live_view_tree_window() {
        let mut core_1k = WasmDesignerCore::new(1_000).expect("parse 1k .pc");
        assert!(core_1k.tree_len() >= 1_000);

        // Generated parameterized view `view_tree_window(offset, limit)` serves real live rows!
        let win = core_1k.machine.view_tree_window(&core_1k.pure, 5, 10);
        assert_eq!(win.total, core_1k.tree_len() as u64);
        assert_eq!(win.rows.len(), 10);
        assert_eq!(win.rows[0].id, "item_2");

        let before = core_1k.tree_len();
        let dirty = core_1k.dispatch("toggleFolder", r#"{"id":"folder_0"}"#);
        assert_ne!(dirty & (DesignerMachine::VIEW_TREE_BIT as u32), 0);
        assert_eq!(before - core_1k.tree_len(), 500, "folder_0 should hide exactly 500 children");

        let core_10k = WasmDesignerCore::new(10_000).expect("parse 10k .pc");
        assert!(core_10k.tree_len() >= 10_000);
        let deep = core_10k.machine.view_tree_window(&core_10k.pure, 5_000, 15);
        assert_eq!(deep.rows.len(), 15);
    }

    #[test]
    fn rejected_events_in_adding_style_never_mutate_document_or_dirty_bits() {
        let mut core = WasmDesignerCore::new(1_000).expect("parse 1k .pc");
        let before_len = core.tree_len();
        let before_ui = core.view_ui_json();

        let d_open = core.dispatch("openAddStyle", "{}");
        assert_ne!(d_open, 0);
        assert!(!core.can_accept("deleteNode"));
        assert!(!core.can_accept("toggleFolder"));
        assert!(!core.can_accept("renameCommitted"));
        assert!(!core.can_accept("removeStyle"));
        assert!(!core.can_accept("styleValueCommitted"));

        let target_id = core.machine.data.doc.as_ref().unwrap().nodes[2].id.clone();
        assert_eq!(core.dispatch("deleteNode", &format!(r#"{{"id":"{target_id}"}}"#)), 0);
        assert_eq!(core.dispatch("toggleFolder", r#"{"id":"folder_0"}"#), 0);
        assert_eq!(core.dispatch("renameCommitted", r#"{"value":"HACKED"}"#), 0);
        assert_eq!(core.dispatch("removeStyle", r#"{"id":"decl-display"}"#), 0);
        assert_eq!(core.dispatch("styleValueCommitted", r#"{"id":"decl-display","value":"none"}"#), 0);

        assert_eq!(core.tree_len(), before_len, "rejected deleteNode/toggleFolder MUST NOT mutate tree");
        let doc = core.machine.data.doc.as_ref().unwrap();
        let target_idx = doc.node_idx_by_id[&target_id];
        assert!(!doc.deleted[target_idx], "target node must NOT be marked deleted");
        assert_eq!(
            core.dispatch("addStyleCancelled", "{}") & (DesignerMachine::VIEW_UI_BIT as u32),
            DesignerMachine::VIEW_UI_BIT as u32
        );
        assert_eq!(core.view_ui_json(), before_ui, "observable UI state must match pre-open state");
    }
}
