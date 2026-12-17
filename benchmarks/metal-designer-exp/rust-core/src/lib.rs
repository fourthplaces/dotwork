//! Isolated Arm C Experiment Core:
//! Real Rust `paperclip` `Arc<Document>` + Tinkertank Rust `.machine` (`state_epoch`, `can_accept`,
//! `dirty_views` bitmask, `bfs_verify`) compiled to WASM for Paperclip Metal DOM.

#[allow(dead_code, unused_variables, clippy::all)]
pub mod designer_gen;

use std::collections::BTreeMap;
use std::sync::Arc;

use designer_gen::{
    DesignerData, DesignerEvent, DesignerMachine, DesignerPure, DesignerState, DraftView,
    InspectorView, TreeView, TreeWindow, UiView,
};
use paperclip::ast::{ChildNode, Document, ElementNode};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// Generate a realistic valid `.pc` document with `total_nodes` elements, including:
/// - Root component `DesignCanvas`
/// - `folder-0` containing 500 direct children (for the 500-child expand/collapse benchmark)
/// - Additional nested folders/components/leaf nodes with real style declarations
pub fn generate_synthetic_pc(total_nodes: usize) -> String {
    let total = total_nodes.max(20);
    let mut s = String::with_capacity(total * 96);
    s.push_str("target html\n\npublic component DesignCanvas {\n  render div root {\n");
    s.push_str("    style { display: flex; flexDirection: column; gap: 8px }\n");

    let mut emitted = 1usize; // root
    let folder0_children = 500usize.min(total.saturating_sub(4));
    s.push_str("    section folder_0 {\n      style { display: flex; padding: 8px }\n");
    emitted += 1;
    for i in 0..folder0_children {
        let tag = if i % 4 == 0 { "button" } else if i % 3 == 0 { "span" } else { "div" };
        s.push_str(&format!(
            "      {tag} item_{i} {{ style {{ display: flex; padding: 4px }} text \"Layer {i}\" }}\n"
        ));
        emitted += 1;
    }
    s.push_str("    }\n");

    let mut folder_idx = 1usize;
    while emitted < total {
        s.push_str(&format!(
            "    section folder_{folder_idx} {{\n      style {{ display: grid; gap: 4px }}\n"
        ));
        emitted += 1;
        let group_size = 24usize.min(total - emitted);
        for j in 0..group_size {
            let id = emitted;
            let tag = if j % 5 == 0 { "button" } else if j % 2 == 0 { "div" } else { "span" };
            s.push_str(&format!(
                "      {tag} node_{id} {{ style {{ color: #e2e8f0; margin: 2px }} text \"Node {id}\" }}\n"
            ));
            emitted += 1;
        }
        s.push_str("    }\n");
        folder_idx += 1;
    }

    s.push_str("  }\n}\n");
    s
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub kind: &'static str, // "folder" | "node" | "component"
    pub label: String,
    #[serde(skip)]
    pub label_lower: String,
    pub tag_label: String,
    #[serde(skip)]
    pub tag_lower: String,
    pub depth: usize,
    pub child_count: usize,
    pub doc_url: String,
    pub styles: Vec<(String, String)>,
    pub source_text: String,
}

fn flatten_pc_document(doc: &Document) -> Vec<DocNode> {
    let mut out = Vec::new();
    for (ci, comp) in doc.components.iter().enumerate() {
        let comp_id = format!("comp-{ci}");
        out.push(DocNode {
            id: comp_id.clone(),
            parent_id: None,
            kind: "component",
            label_lower: comp.name.to_ascii_lowercase(),
            label: comp.name.clone(),
            tag_label: "component".into(),
            tag_lower: "component".into(),
            depth: 0,
            child_count: 1,
            doc_url: format!("https://dotwork.dev/ref/{}", comp.name),
            styles: vec![("display".into(), "flex".into()), ("gap".into(), "8px".into())],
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

/// Pure Tinkertank handler implementation verified by `bfs_verify`.
pub struct DesignerPureImpl;

impl DesignerPure for DesignerPureImpl {
    fn on_idle_select_node(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        data.selected_id = id.to_string();
        data.rename_draft = id.to_string();
        data.mutation_count += 1;
    }
    fn on_idle_hover_node(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        data.hovered_id = id.to_string();
    }
    fn on_idle_toggle_folder(&self, _state: &mut DesignerState, data: &mut DesignerData, _id: &str) {
        data.mutation_count += 1;
    }
    fn on_idle_filter_changed(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.filter_query = value.to_string();
    }
    fn on_idle_sort_toggled(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        data.sort_desc = !data.sort_desc;
        data.mutation_count += 1;
    }
    fn on_idle_delete_node(&self, _state: &mut DesignerState, data: &mut DesignerData, id: &str) {
        if data.selected_id == id {
            data.selected_id.clear();
        }
        data.mutation_count += 1;
    }
    fn on_idle_rename_input(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.rename_draft = value.to_string();
    }
    fn on_idle_rename_committed(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.rename_draft = value.to_string();
        data.mutation_count += 1;
    }
    fn on_renaming_rename_input(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.rename_draft = value.to_string();
    }
    fn on_renaming_rename_committed(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.rename_draft = value.to_string();
        data.mutation_count += 1;
    }
    fn on_adding_style_add_style_prop_input(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.new_prop_name = value.to_string();
    }
    fn on_adding_style_add_style_val_input(&self, _state: &mut DesignerState, data: &mut DesignerData, value: &str) {
        data.new_prop_value = value.to_string();
    }
    fn on_adding_style_add_style_submitted(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        data.new_prop_name.clear();
        data.new_prop_value.clear();
        data.mutation_count += 1;
    }
    fn on_adding_style_add_style_cancelled(&self, _state: &mut DesignerState, data: &mut DesignerData) {
        data.new_prop_name.clear();
        data.new_prop_value.clear();
    }
    fn property_0(&self, before: &DesignerState, after: &DesignerState, event: &DesignerEvent) -> bool {
        if matches!(before, DesignerState::AddingStyle) && !matches!(after, DesignerState::AddingStyle) {
            matches!(event, DesignerEvent::AddStyleSubmitted | DesignerEvent::AddStyleCancelled)
        } else {
            true
        }
    }
    fn view_ui(&self, state: &DesignerState, data: &DesignerData) -> UiView {
        UiView {
            phase: state.path().to_string(),
            status_text: format!("{} ops", data.mutation_count),
            selected_label: if data.selected_id.is_empty() {
                "None".into()
            } else {
                data.selected_id.clone()
            },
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
    fn view_tree(&self, _state: &DesignerState, _data: &DesignerData) -> TreeView {
        TreeView { rows: Vec::new() }
    }
    fn view_tree_window(
        &self,
        _state: &DesignerState,
        _data: &DesignerData,
        _offset: u64,
        _limit: u64,
    ) -> TreeWindow {
        TreeWindow { total: 0, rows: Vec::new() }
    }
    fn view_inspector(&self, _state: &DesignerState, _data: &DesignerData) -> InspectorView {
        InspectorView { rows: Vec::new() }
    }
}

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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsTreePatch {
    full: bool,
    total: usize,
    indices: Vec<usize>,
    rows: Vec<JsLayerRow>,
}

#[wasm_bindgen]
pub struct WasmDesignerCore {
    _doc: Arc<Document>,
    machine: DesignerMachine,
    pure: DesignerPureImpl,
    nodes: Vec<DocNode>,
    node_idx_by_id: BTreeMap<String, usize>,
    collapsed: Vec<bool>,
    deleted: Vec<bool>,
    visible_indices: Vec<usize>,
    visible_pos: Vec<i32>,
    pending_row_patches: Vec<usize>,
    tree_structure_dirty: bool,
}

#[wasm_bindgen]
impl WasmDesignerCore {
    #[wasm_bindgen(constructor)]
    pub fn new(node_count: u32) -> Result<WasmDesignerCore, JsValue> {
        let src = generate_synthetic_pc(node_count as usize);
        let parsed = paperclip::parser::parse_document(&src, "synthetic.pc")
            .map_err(|e| JsValue::from_str(&format!("paperclip parse error: {e:?}")))?;
        let doc = Arc::new(parsed);
        let nodes = flatten_pc_document(&doc);
        let n_len = nodes.len();
        let mut node_idx_by_id = BTreeMap::new();
        for (i, n) in nodes.iter().enumerate() {
            node_idx_by_id.insert(n.id.clone(), i);
        }
        let pure = DesignerPureImpl;
        let (mut machine, _) = DesignerMachine::new_with_pure(&pure);
        if let Some(first) = nodes.get(2) {
            machine.data.selected_id = first.id.clone();
            machine.data.rename_draft = first.label.clone();
        }
        let mut core = WasmDesignerCore {
            _doc: doc,
            machine,
            pure,
            nodes,
            node_idx_by_id,
            collapsed: vec![false; n_len],
            deleted: vec![false; n_len],
            visible_indices: Vec::with_capacity(n_len),
            visible_pos: vec![-1; n_len],
            pending_row_patches: Vec::new(),
            tree_structure_dirty: true,
        };
        core.rebuild_visible();
        Ok(core)
    }

    /// Reset transient session state (keeping parsed `Arc<Document>` intact for apples-to-apples mount timing).
    pub fn reset(&mut self) {
        let (mut machine, _) = DesignerMachine::new_with_pure(&self.pure);
        if let Some(first) = self.nodes.get(2) {
            machine.data.selected_id = first.id.clone();
            machine.data.rename_draft = first.label.clone();
        }
        self.machine = machine;
        self.collapsed.fill(false);
        self.deleted.fill(false);
        self.pending_row_patches.clear();
        self.tree_structure_dirty = true;
        self.rebuild_visible();
    }

    /// Export the exact Rust-parsed `.pc` document snapshot so Arm A & Arm B use identical data.
    pub fn export_doc_snapshot_json(&self) -> String {
        serde_json::to_string(&self.nodes).unwrap_or_else(|_| "[]".into())
    }

    pub fn state_epoch(&self) -> u32 {
        self.machine.state_epoch() as u32
    }

    pub fn can_accept(&self, event: &str) -> bool {
        self.machine.can_accept(event)
    }

    pub fn tree_len(&self) -> u32 {
        self.visible_indices.len() as u32
    }

    /// Dispatch a domain event into the Rust `.machine` and return the exact `dirty_views` bitmask:
    /// bit 0 = ui, bit 1 = draft, bit 2 = tree, bit 3 = inspector.
    ///
    /// Single-authority invariant: if the `.machine` rejects `event` in its current discrete state,
    /// ZERO document mutations, ZERO projection rebuilds, and ZERO dirty bits are produced!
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

        let _ = self.machine.take_dirty_views();
        let mut dirty: u64 = 0;

        match event {
            "selectNode" => {
                let prev = self.machine.data.selected_id.clone();
                let id = str_arg("id");
                let _ = self
                    .machine
                    .step(DesignerEvent::SelectNode { id: id.clone() }, &self.pure);
                if let Some(&idx) = self.node_idx_by_id.get(&id) {
                    self.machine.data.rename_draft = self.nodes[idx].label.clone();
                }
                self.pending_row_patches.clear();
                if let Some(&pidx) = self.node_idx_by_id.get(&prev) {
                    let pos = self.visible_pos[pidx];
                    if pos >= 0 {
                        self.pending_row_patches.push(pos as usize);
                    }
                }
                if let Some(&nidx) = self.node_idx_by_id.get(&id) {
                    let pos = self.visible_pos[nidx];
                    if pos >= 0 && !self.pending_row_patches.contains(&(pos as usize)) {
                        self.pending_row_patches.push(pos as usize);
                    }
                }
                self.tree_structure_dirty = false;
                dirty = DesignerMachine::VIEW_UI_BIT
                    | DesignerMachine::VIEW_DRAFT_BIT
                    | DesignerMachine::VIEW_TREE_BIT
                    | DesignerMachine::VIEW_INSPECTOR_BIT;
            }
            "hoverNode" => {
                let prev = self.machine.data.hovered_id.clone();
                let id = str_arg("id");
                let _ = self
                    .machine
                    .step(DesignerEvent::HoverNode { id: id.clone() }, &self.pure);
                self.pending_row_patches.clear();
                if let Some(&pidx) = self.node_idx_by_id.get(&prev) {
                    let pos = self.visible_pos[pidx];
                    if pos >= 0 {
                        self.pending_row_patches.push(pos as usize);
                    }
                }
                if let Some(&nidx) = self.node_idx_by_id.get(&id) {
                    let pos = self.visible_pos[nidx];
                    if pos >= 0 && !self.pending_row_patches.contains(&(pos as usize)) {
                        self.pending_row_patches.push(pos as usize);
                    }
                }
                self.tree_structure_dirty = false;
                dirty = DesignerMachine::VIEW_TREE_BIT;
            }
            "toggleFolder" => {
                let id = str_arg("id");
                if let Some(&idx) = self.node_idx_by_id.get(&id) {
                    self.collapsed[idx] = !self.collapsed[idx];
                }
                let _ = self
                    .machine
                    .step(DesignerEvent::ToggleFolder { id }, &self.pure);
                self.rebuild_visible();
                self.tree_structure_dirty = true;
                dirty = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_TREE_BIT;
            }
            "filterChanged" => {
                let value = str_arg("value");
                let prev_len = self.visible_indices.len();
                let prev_first = self.visible_indices.first().copied();
                let prev_last = self.visible_indices.last().copied();
                let _ = self
                    .machine
                    .step(DesignerEvent::FilterChanged { value }, &self.pure);
                self.rebuild_visible();
                dirty = DesignerMachine::VIEW_DRAFT_BIT;
                if self.visible_indices.len() != prev_len
                    || self.visible_indices.first().copied() != prev_first
                    || self.visible_indices.last().copied() != prev_last
                {
                    self.tree_structure_dirty = true;
                    dirty |= DesignerMachine::VIEW_TREE_BIT | DesignerMachine::VIEW_UI_BIT;
                }
            }
            "sortToggled" => {
                let _ = self.machine.step(DesignerEvent::SortToggled, &self.pure);
                self.rebuild_visible();
                self.tree_structure_dirty = true;
                dirty = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_TREE_BIT;
            }
            "deleteNode" => {
                let id = str_arg("id");
                if let Some(&idx) = self.node_idx_by_id.get(&id) {
                    self.deleted[idx] = true;
                }
                let _ = self
                    .machine
                    .step(DesignerEvent::DeleteNode { id }, &self.pure);
                self.rebuild_visible();
                self.tree_structure_dirty = true;
                dirty = DesignerMachine::VIEW_UI_BIT
                    | DesignerMachine::VIEW_TREE_BIT
                    | DesignerMachine::VIEW_INSPECTOR_BIT;
            }
            "renameInput" => {
                let value = str_arg("value");
                let _ = self
                    .machine
                    .step(DesignerEvent::RenameInput { value }, &self.pure);
                dirty = DesignerMachine::VIEW_DRAFT_BIT;
            }
            "renameCommitted" => {
                let value = str_arg("value");
                let sel = self.machine.data.selected_id.clone();
                self.pending_row_patches.clear();
                if let Some(&idx) = self.node_idx_by_id.get(&sel) {
                    self.nodes[idx].label_lower = value.to_ascii_lowercase();
                    self.nodes[idx].label = value.clone();
                    let pos = self.visible_pos[idx];
                    if pos >= 0 {
                        self.pending_row_patches.push(pos as usize);
                    }
                }
                let _ = self
                    .machine
                    .step(DesignerEvent::RenameCommitted { value }, &self.pure);
                self.tree_structure_dirty = false;
                dirty = DesignerMachine::VIEW_UI_BIT
                    | DesignerMachine::VIEW_DRAFT_BIT
                    | DesignerMachine::VIEW_TREE_BIT;
            }
            "renameCancelled" => {
                let sel = self.machine.data.selected_id.clone();
                if let Some(&idx) = self.node_idx_by_id.get(&sel) {
                    self.machine.data.rename_draft = self.nodes[idx].label.clone();
                }
                let _ = self.machine.step(DesignerEvent::RenameCancelled, &self.pure);
                dirty = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_DRAFT_BIT;
            }
            "openAddStyle" => {
                let _ = self.machine.step(DesignerEvent::OpenAddStyle, &self.pure);
                dirty = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_DRAFT_BIT;
            }
            "addStylePropInput" => {
                let value = str_arg("value");
                let _ = self
                    .machine
                    .step(DesignerEvent::AddStylePropInput { value }, &self.pure);
                dirty = DesignerMachine::VIEW_DRAFT_BIT;
            }
            "addStyleValInput" => {
                let value = str_arg("value");
                let _ = self
                    .machine
                    .step(DesignerEvent::AddStyleValInput { value }, &self.pure);
                dirty = DesignerMachine::VIEW_DRAFT_BIT;
            }
            "addStyleSubmitted" => {
                let p = self.machine.data.new_prop_name.clone();
                let v = self.machine.data.new_prop_value.clone();
                let sel = self.machine.data.selected_id.clone();
                if !p.is_empty() {
                    if let Some(&idx) = self.node_idx_by_id.get(&sel) {
                        self.nodes[idx].styles.push((p, if v.is_empty() { "initial".into() } else { v }));
                    }
                }
                let _ = self
                    .machine
                    .step(DesignerEvent::AddStyleSubmitted, &self.pure);
                dirty = DesignerMachine::VIEW_UI_BIT
                    | DesignerMachine::VIEW_DRAFT_BIT
                    | DesignerMachine::VIEW_INSPECTOR_BIT;
            }
            "addStyleCancelled" => {
                let _ = self
                    .machine
                    .step(DesignerEvent::AddStyleCancelled, &self.pure);
                dirty = DesignerMachine::VIEW_UI_BIT | DesignerMachine::VIEW_DRAFT_BIT;
            }
            "styleValueCommitted" => {
                let id = str_arg("id");
                let value = str_arg("value");
                let sel = self.machine.data.selected_id.clone();
                if let Some(&idx) = self.node_idx_by_id.get(&sel) {
                    if let Some(st) = self.nodes[idx].styles.iter_mut().find(|(k, _)| format!("decl-{k}") == id) {
                        st.1 = value.clone();
                    }
                }
                let _ = self
                    .machine
                    .step(DesignerEvent::StyleValueCommitted { id, value }, &self.pure);
                dirty = DesignerMachine::VIEW_INSPECTOR_BIT;
            }
            "removeStyle" => {
                let id = str_arg("id");
                let sel = self.machine.data.selected_id.clone();
                if let Some(&idx) = self.node_idx_by_id.get(&sel) {
                    self.nodes[idx].styles.retain(|(k, _)| format!("decl-{k}") != id);
                }
                let _ = self.machine.step(DesignerEvent::RemoveStyle { id }, &self.pure);
                dirty = DesignerMachine::VIEW_INSPECTOR_BIT;
            }
            _ => {}
        }

        let _ = self.machine.take_dirty_views();
        self.machine.mark_view_dirty(dirty);
        dirty as u32
    }

    pub fn view_ui_json(&self) -> String {
        let sel_label = self
            .node_idx_by_id
            .get(&self.machine.data.selected_id)
            .map(|&i| self.nodes[i].label.clone())
            .unwrap_or_else(|| "None".into());
        let v = JsUiView {
            phase: self.machine.state.path().to_string(),
            status_text: format!(
                "{} visible / {} total · {} ops",
                self.visible_indices.len(),
                self.nodes.len(),
                self.machine.data.mutation_count
            ),
            selected_label: sel_label,
            adding_style: matches!(self.machine.state, DesignerState::AddingStyle),
        };
        serde_json::to_string(&v).unwrap_or_else(|_| "{}".into())
    }

    pub fn view_draft_json(&self) -> String {
        let v = JsDraftView {
            filter_query: self.machine.data.filter_query.clone(),
            rename_draft: self.machine.data.rename_draft.clone(),
            new_prop_name: self.machine.data.new_prop_name.clone(),
            new_prop_value: self.machine.data.new_prop_value.clone(),
        };
        serde_json::to_string(&v).unwrap_or_else(|_| "{}".into())
    }

    pub fn view_inspector_json(&self) -> String {
        let mut rows = Vec::new();
        if let Some(&idx) = self.node_idx_by_id.get(&self.machine.data.selected_id) {
            let n = &self.nodes[idx];
            rows.push(JsInspectorRow {
                id: "sec-layout".into(),
                kind: "section",
                title: format!("Styles · {}", n.label),
                prop_name: String::new(),
                value_text: String::new(),
                source_text: String::new(),
                doc_url: String::new(),
            });
            for (k, v) in &n.styles {
                rows.push(JsInspectorRow {
                    id: format!("decl-{k}"),
                    kind: "decl",
                    title: String::new(),
                    prop_name: k.clone(),
                    value_text: v.clone(),
                    source_text: String::new(),
                    doc_url: String::new(),
                });
            }
            rows.push(JsInspectorRow {
                id: "prov-src".into(),
                kind: "provenance",
                title: String::new(),
                prop_name: String::new(),
                value_text: String::new(),
                source_text: n.source_text.clone(),
                doc_url: n.doc_url.clone(),
            });
        }
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
    }

    /// Naive full-array WASM->JS serialization (measured to compare against window-sliced & delta pulls).
    pub fn view_tree_full_json(&self) -> String {
        let rows: Vec<JsLayerRow> = self
            .visible_indices
            .iter()
            .map(|&idx| self.project_row(idx))
            .collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
    }

    /// Zero-full-copy window-sliced WASM->JS pull for 10k virtualized trees (~20 visible rows only!).
    pub fn view_tree_window_json(&self, start: u32, count: u32) -> String {
        let s = (start as usize).min(self.visible_indices.len());
        let e = (s + count as usize).min(self.visible_indices.len());
        let rows: Vec<JsLayerRow> = self.visible_indices[s..e]
            .iter()
            .map(|&idx| self.project_row(idx))
            .collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
    }

    /// Sparse delta patch for non-virtualized 1k LIS trees: sends ONLY the 1–2 mutated rows on
    /// select/hover/rename, or full array on structural filter/sort/expand/collapse!
    pub fn view_tree_patch_json(&mut self) -> String {
        if self.tree_structure_dirty {
            self.tree_structure_dirty = false;
            self.pending_row_patches.clear();
            let rows: Vec<JsLayerRow> = self
                .visible_indices
                .iter()
                .map(|&idx| self.project_row(idx))
                .collect();
            let p = JsTreePatch {
                full: true,
                total: rows.len(),
                indices: Vec::new(),
                rows,
            };
            serde_json::to_string(&p).unwrap_or_else(|_| "{}".into())
        } else {
            let patches = std::mem::take(&mut self.pending_row_patches);
            let mut indices = Vec::with_capacity(patches.len());
            let mut rows = Vec::with_capacity(patches.len());
            for pos in patches {
                if let Some(&idx) = self.visible_indices.get(pos) {
                    indices.push(pos);
                    rows.push(self.project_row(idx));
                }
            }
            let p = JsTreePatch {
                full: false,
                total: self.visible_indices.len(),
                indices,
                rows,
            };
            serde_json::to_string(&p).unwrap_or_else(|_| "{}".into())
        }
    }
}

impl WasmDesignerCore {
    fn project_row(&self, idx: usize) -> JsLayerRow {
        let n = &self.nodes[idx];
        JsLayerRow {
            id: n.id.clone(),
            kind: n.kind,
            label: n.label.clone(),
            tag_label: n.tag_label.clone(),
            depth_px: format!("{}px", n.depth * 14),
            count_label: n.child_count.to_string(),
            doc_url: n.doc_url.clone(),
            expanded: !self.collapsed[idx],
            selected: self.machine.data.selected_id == n.id,
            hovered: self.machine.data.hovered_id == n.id,
        }
    }

    fn rebuild_visible(&mut self) {
        let q = self.machine.data.filter_query.to_ascii_lowercase();
        let has_q = !q.is_empty();
        let mut hidden_depth: Option<usize> = None;

        // Zero allocations! Reuse `visible_indices` buffer & flat `Vec<i32>` position table!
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

        if self.machine.data.sort_desc {
            self.visible_indices.reverse();
        }

        for (pos, &idx) in self.visible_indices.iter().enumerate() {
            self.visible_pos[idx] = pos as i32;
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

        // Passive in-state data mutation MUST NOT bump state_epoch!
        let _ = m.step(DesignerEvent::FilterChanged { value: "btn".into() }, &pure);
        assert_eq!(m.state_epoch(), 1);

        // Discrete state transition MUST bump state_epoch and update can_accept!
        let _ = m.step(DesignerEvent::OpenAddStyle, &pure);
        assert_eq!(m.state_epoch(), 2);
        assert!(m.can_accept("addStyleSubmitted"));
        assert!(!m.can_accept("openAddStyle"));

        // Parameterized view `treeWindow(offset, limit)` compiles and runs on the generated machine!
        let win = m.view_tree_window(&pure, 0, 25);
        assert_eq!(win.total, 0);
        assert!(win.rows.is_empty());
    }

    #[test]
    fn parses_real_1k_and_10k_node_pc_documents_and_collapses_500_child_folder() {
        let mut core_1k = WasmDesignerCore::new(1_000).expect("parse 1k .pc");
        assert!(core_1k.tree_len() >= 1_000);
        let before = core_1k.tree_len();
        let dirty = core_1k.dispatch("toggleFolder", r#"{"id":"folder_0"}"#);
        assert_ne!(dirty & (DesignerMachine::VIEW_TREE_BIT as u32), 0);
        assert_eq!(before - core_1k.tree_len(), 500, "folder_0 should hide exactly 500 children");

        let core_10k = WasmDesignerCore::new(10_000).expect("parse 10k .pc");
        assert!(core_10k.tree_len() >= 10_000);
    }

    #[test]
    fn rejected_events_in_adding_style_never_mutate_document_or_dirty_bits() {
        let mut core = WasmDesignerCore::new(1_000).expect("parse 1k .pc");
        let before_len = core.tree_len();
        let before_ui = core.view_ui_json();

        // Transition into `addingStyle` (only accepts addStyle* events!)
        let d_open = core.dispatch("openAddStyle", "{}");
        assert_ne!(d_open, 0);
        assert!(!core.can_accept("deleteNode"));
        assert!(!core.can_accept("toggleFolder"));
        assert!(!core.can_accept("renameCommitted"));
        assert!(!core.can_accept("removeStyle"));
        assert!(!core.can_accept("styleValueCommitted"));

        let target_id = core.nodes[2].id.clone();
        // Every rejected event MUST be an atomic no-op: dirty == 0, tree_len unchanged, doc untouched!
        assert_eq!(core.dispatch("deleteNode", &format!(r#"{{"id":"{target_id}"}}"#)), 0);
        assert_eq!(core.dispatch("toggleFolder", r#"{"id":"folder_0"}"#), 0);
        assert_eq!(core.dispatch("renameCommitted", r#"{"value":"HACKED"}"#), 0);
        assert_eq!(core.dispatch("removeStyle", r#"{"id":"decl-display"}"#), 0);
        assert_eq!(core.dispatch("styleValueCommitted", r#"{"id":"decl-display","value":"none"}"#), 0);

        assert_eq!(core.tree_len(), before_len, "rejected deleteNode/toggleFolder MUST NOT mutate tree");
        let target_idx = core.node_idx_by_id[&target_id];
        assert!(!core.deleted[target_idx], "target node must NOT be marked deleted");
        assert_eq!(core.dispatch("addStyleCancelled", "{}") & (DesignerMachine::VIEW_UI_BIT as u32), DesignerMachine::VIEW_UI_BIT as u32);
        assert_eq!(core.view_ui_json(), before_ui, "observable UI state must match pre-open state");
    }
}
