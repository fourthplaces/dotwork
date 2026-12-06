//! Figma-style Paperclip Layers tree projection (`paperclip::tree`).
//!
//! Projects any multi-file [`PcGraph`] into a clean, target-agnostic tree of:
//! - `Component` definitions (4-diamond master components, with root `tag_type` and `has_script`),
//! - `Instance` nodes whose children expose the defining component's declared **Slots** as
//!   explicit `Insert` rows (`virt_id = "{instance_id}.{slot_id}"`) — matching Paperclip Designer's
//!   `InstanceChildren` UX where empty slots remain visible drop targets,
//! - `Slot` nodes (`slot header { ... }`) expanding to their fallback children,
//! - `Insert` rows (`insert header { ... }`) expanding to caller-supplied children,
//! - Native `Element` and `Text` nodes.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::semantic::PcGraph;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PcLayerKind {
    Component,
    Instance,
    Slot,
    Insert,
    Scene,
    Element,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcLayerNode {
    /// Stable virtual ID: `source_id` for AST nodes, or `"{instance_id}.{slot_id}"` for Instance Insert rows.
    pub virt_id: String,
    /// Underlying AST `source_id` (or `{instance_id}` for empty virtual insert targets).
    pub source_id: String,
    pub kind: PcLayerKind,
    /// Primary display label (component name, element alias/tag, slot name, or text preview).
    pub label: String,
    /// Secondary muted type badge (`TagType`: root tag on Component, component name on Instance, tag on Element).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_type: Option<String>,
    /// For `Scene`: zero-based scene index within its parent `Book`/`Skin` render tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_index: Option<usize>,
    /// For `Instance`: resolved defining component name (`"Card"` or `"ui.Card"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_ref: Option<String>,
    /// For `Instance`: defining component's AST `source_id` (powers "Go to Main").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_source_id: Option<String>,
    /// For `Insert`: owning instance's AST `source_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    /// For `Slot` and `Insert`: the slot name (`"children"`, `"header"`, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    /// True when this node lives inside a Component definition (enables "Convert to Slot").
    #[serde(default)]
    pub in_component: bool,
    /// True when a Component declares a `script(...)` attachment.
    #[serde(default)]
    pub has_script: bool,
    /// True when a Component is exported (`public component`).
    #[serde(default)]
    pub is_public: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<PcLayerNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcLayerTree {
    pub entry: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub nodes: Vec<PcLayerNode>,
}

#[derive(Debug, Clone)]
struct SlotInfo {
    id: String,
    name: String,
}

/// Project the active entry file of `graph` into a Figma/Paperclip Layers tree.
pub fn project_layer_tree(graph: &PcGraph) -> PcLayerTree {
    let Ok(doc) = graph.entry_doc() else {
        return PcLayerTree {
            entry: graph.entry.clone(),
            target: String::new(),
            nodes: Vec::new(),
        };
    };

    let mut nodes = Vec::new();
    let mut scene_counter = 0usize;
    for comp in &doc.components {
        nodes.push(project_component(graph, &graph.entry, comp, &mut scene_counter));
    }
    for frame in &doc.frames {
        nodes.push(project_element(graph, &graph.entry, frame, false, &mut scene_counter));
    }

    PcLayerTree {
        entry: graph.entry.clone(),
        target: doc.target.clone().unwrap_or_default(),
        nodes,
    }
}

fn project_component(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    scene_counter: &mut usize,
) -> PcLayerNode {
    let render_el = comp.render.as_ref();
    let tag_type = render_el.map(|el| {
        if let Some(ref ns) = el.namespace {
            format!("{ns}.{}", el.tag)
        } else {
            el.tag.clone()
        }
    });

    let children = match render_el {
        Some(el) => {
            if let Some((target_file, target_comp)) = resolve_instance_component(graph, file, el) {
                project_instance_children(graph, file, el, &target_file, target_comp, true, scene_counter)
            } else {
                el.children
                    .iter()
                    .map(|c| project_child(graph, file, c, true, scene_counter))
                    .collect()
            }
        }
        None => Vec::new(),
    };

    let render_ref = render_el.and_then(|el| {
        resolve_instance_component(graph, file, el).map(|(_, target)| (target.name.clone(), target.id.clone()))
    });

    PcLayerNode {
        virt_id: comp.id.clone(),
        source_id: comp.id.clone(),
        kind: PcLayerKind::Component,
        label: comp.name.clone(),
        tag_type,
        scene_index: None,
        component_ref: render_ref.as_ref().map(|(n, _)| n.clone()),
        component_source_id: render_ref.map(|(_, id)| id),
        instance_id: None,
        slot_name: None,
        in_component: false,
        has_script: !comp.scripts.is_empty(),
        is_public: comp.is_public,
        children,
    }
}

fn project_child(
    graph: &PcGraph,
    file: &str,
    child: &ChildNode,
    in_component: bool,
    scene_counter: &mut usize,
) -> PcLayerNode {
    match child {
        ChildNode::Element(el) => project_element(graph, file, el, in_component, scene_counter),
        ChildNode::Text {
            id, name, value, ..
        } => {
            let preview = format_text_preview(value);
            let label = name.clone().unwrap_or_else(|| preview.clone());
            PcLayerNode {
                virt_id: id.clone(),
                source_id: id.clone(),
                kind: PcLayerKind::Text,
                label,
                tag_type: name.as_ref().map(|_| preview),
                scene_index: None,
                component_ref: None,
                component_source_id: None,
                instance_id: None,
                slot_name: None,
                in_component,
                has_script: false,
                is_public: false,
                children: Vec::new(),
            }
        }
        ChildNode::Slot {
            id, name, children, ..
        } => PcLayerNode {
            virt_id: id.clone(),
            source_id: id.clone(),
            kind: PcLayerKind::Slot,
            label: name.clone(),
            tag_type: Some("slot".to_string()),
            scene_index: None,
            component_ref: None,
            component_source_id: None,
            instance_id: None,
            slot_name: Some(name.clone()),
            in_component,
            has_script: false,
            is_public: false,
            children: children
                .iter()
                .map(|c| project_child(graph, file, c, in_component, scene_counter))
                .collect(),
        },
        ChildNode::Insert {
            id, name, children, ..
        } => PcLayerNode {
            virt_id: id.clone(),
            source_id: id.clone(),
            kind: PcLayerKind::Insert,
            label: name.clone(),
            tag_type: Some("insert".to_string()),
            scene_index: None,
            component_ref: None,
            component_source_id: None,
            instance_id: None,
            slot_name: Some(name.clone()),
            in_component,
            has_script: false,
            is_public: false,
            children: children
                .iter()
                .map(|c| project_child(graph, file, c, in_component, scene_counter))
                .collect(),
        },
    }
}

fn project_element(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    in_component: bool,
    scene_counter: &mut usize,
) -> PcLayerNode {
    if let Some((target_file, target_comp)) = resolve_instance_component(graph, file, el) {
        let comp_display = match &el.namespace {
            Some(ns) => format!("{ns}.{}", el.tag),
            None => target_comp.name.clone(),
        };
        let label = el.name.clone().unwrap_or_else(|| target_comp.name.clone());
        let children = project_instance_children(
            graph,
            file,
            el,
            &target_file,
            target_comp,
            in_component,
            scene_counter,
        );
        return PcLayerNode {
            virt_id: el.id.clone(),
            source_id: el.id.clone(),
            kind: PcLayerKind::Instance,
            label,
            tag_type: Some(comp_display.clone()),
            scene_index: None,
            component_ref: Some(comp_display),
            component_source_id: Some(target_comp.id.clone()),
            instance_id: None,
            slot_name: None,
            in_component,
            has_script: false,
            is_public: false,
            children,
        };
    }

    let is_scene = el.namespace.is_none() && el.tag.eq_ignore_ascii_case("scene");
    let scene_index = if is_scene {
        let idx = *scene_counter;
        *scene_counter += 1;
        Some(idx)
    } else {
        None
    };

    let scene_title_arg = if is_scene {
        el.args
            .iter()
            .find(|(k, _)| k == "title" || k == "label" || k == "name")
            .and_then(|(_, v)| v.as_str_like())
            .map(str::to_string)
    } else {
        None
    };
    let label = scene_title_arg
        .or_else(|| el.name.clone())
        .unwrap_or_else(|| el.tag.clone());
    let tag_type = if is_scene {
        Some("Scene".to_string())
    } else if el.name.is_some() {
        Some(el.tag.clone())
    } else {
        None
    };

    PcLayerNode {
        virt_id: el.id.clone(),
        source_id: el.id.clone(),
        kind: if is_scene {
            PcLayerKind::Scene
        } else {
            PcLayerKind::Element
        },
        label,
        tag_type,
        scene_index,
        component_ref: None,
        component_source_id: None,
        instance_id: None,
        slot_name: None,
        in_component,
        has_script: false,
        is_public: false,
        children: el
            .children
            .iter()
            .map(|c| project_child(graph, file, c, in_component, scene_counter))
            .collect(),
    }
}

/// Paperclip `InstanceChildren` projection:
/// Exposes every slot declared on the defining component as an `Insert` row (`{instance_id}.{slot_id}`)
/// so users see slot structure and can drop/insert directly into both filled and empty slots.
fn project_instance_children(
    graph: &PcGraph,
    caller_file: &str,
    instance: &ElementNode,
    def_file: &str,
    def_comp: &ComponentDecl,
    in_component: bool,
    scene_counter: &mut usize,
) -> Vec<PcLayerNode> {
    let mut visited = HashSet::new();
    let slots = collect_component_slots(graph, def_file, def_comp, &mut visited);

    if slots.is_empty() {
        // Component declares no explicit slots: still show any children/inserts written on the instance.
        return instance
            .children
            .iter()
            .map(|c| project_child(graph, caller_file, c, in_component, scene_counter))
            .collect();
    }

    let mut buckets: BTreeMap<String, (SlotInfo, Option<String>, Vec<PcLayerNode>)> =
        BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for slot in slots {
        if !buckets.contains_key(&slot.name) {
            order.push(slot.name.clone());
            buckets.insert(slot.name.clone(), (slot, None, Vec::new()));
        }
    }

    let mut extra_inserts: Vec<PcLayerNode> = Vec::new();

    for child in &instance.children {
        match child {
            ChildNode::Insert {
                id, name, children, ..
            } => {
                let projected: Vec<PcLayerNode> = children
                    .iter()
                    .map(|c| project_child(graph, caller_file, c, in_component, scene_counter))
                    .collect();
                if let Some((_, insert_source_id, list)) = buckets.get_mut(name) {
                    *insert_source_id = Some(id.clone());
                    list.extend(projected);
                } else {
                    extra_inserts.push(PcLayerNode {
                        virt_id: format!("{}.insert:{name}", instance.id),
                        source_id: id.clone(),
                        kind: PcLayerKind::Insert,
                        label: name.clone(),
                        tag_type: Some("insert".to_string()),
                        scene_index: None,
                        component_ref: None,
                        component_source_id: None,
                        instance_id: Some(instance.id.clone()),
                        slot_name: Some(name.clone()),
                        in_component,
                        has_script: false,
                        is_public: false,
                        children: projected,
                    });
                }
            }
            other => {
                let node = project_child(graph, caller_file, other, in_component, scene_counter);
                if let Some((_, _, list)) = buckets.get_mut("children") {
                    list.push(node);
                } else {
                    extra_inserts.push(node);
                }
            }
        }
    }

    let mut out = Vec::with_capacity(order.len() + extra_inserts.len());
    for slot_name in order {
        if let Some((slot_info, insert_source_id, children)) = buckets.remove(&slot_name) {
            out.push(PcLayerNode {
                virt_id: format!("{}.{}", instance.id, slot_info.id),
                source_id: insert_source_id.unwrap_or_else(|| instance.id.clone()),
                kind: PcLayerKind::Insert,
                label: slot_info.name.clone(),
                tag_type: Some("slot".to_string()),
                scene_index: None,
                component_ref: None,
                component_source_id: None,
                instance_id: Some(instance.id.clone()),
                slot_name: Some(slot_info.name),
                in_component,
                has_script: false,
                is_public: false,
                children,
            });
        }
    }
    out.extend(extra_inserts);
    out
}

fn collect_component_slots(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    visited: &mut HashSet<String>,
) -> Vec<SlotInfo> {
    let key = format!("{file}::{}", comp.name);
    if !visited.insert(key) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(ref render) = comp.render {
        collect_slots_in_element(graph, file, render, visited, &mut out);
    }
    out
}

fn collect_slots_in_element(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    visited: &mut HashSet<String>,
    out: &mut Vec<SlotInfo>,
) {
    // If this element is itself an instance and has no explicit inserts shadowing all slots,
    // inherit any exposed slots from the rendered root component if needed.
    if let Some((target_file, target_comp)) = resolve_instance_component(graph, file, el) {
        let filled: HashSet<&str> = el
            .children
            .iter()
            .filter_map(|c| match c {
                ChildNode::Insert { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        let has_direct_children = el
            .children
            .iter()
            .any(|c| !matches!(c, ChildNode::Insert { .. }));
        for slot in collect_component_slots(graph, &target_file, target_comp, visited) {
            if filled.contains(slot.name.as_str())
                || (slot.name == "children" && has_direct_children)
            {
                continue;
            }
            if !out.iter().any(|s| s.name == slot.name) {
                out.push(slot);
            }
        }
    }

    for child in &el.children {
        match child {
            ChildNode::Slot {
                id, name, children, ..
            } => {
                if !out.iter().any(|s| s.name == *name) {
                    out.push(SlotInfo {
                        id: id.clone(),
                        name: name.clone(),
                    });
                }
                for nested in children {
                    collect_slots_in_child(graph, file, nested, visited, out);
                }
            }
            other => collect_slots_in_child(graph, file, other, visited, out),
        }
    }
}

fn collect_slots_in_child(
    graph: &PcGraph,
    file: &str,
    child: &ChildNode,
    visited: &mut HashSet<String>,
    out: &mut Vec<SlotInfo>,
) {
    match child {
        ChildNode::Element(el) => collect_slots_in_element(graph, file, el, visited, out),
        ChildNode::Slot {
            id, name, children, ..
        } => {
            if !out.iter().any(|s| s.name == *name) {
                out.push(SlotInfo {
                    id: id.clone(),
                    name: name.clone(),
                });
            }
            for nested in children {
                collect_slots_in_child(graph, file, nested, visited, out);
            }
        }
        ChildNode::Insert { children, .. } => {
            for nested in children {
                collect_slots_in_child(graph, file, nested, visited, out);
            }
        }
        ChildNode::Text { .. } => {}
    }
}

fn resolve_instance_component<'a>(
    graph: &'a PcGraph,
    file: &str,
    el: &ElementNode,
) -> Option<(String, &'a ComponentDecl)> {
    let doc = graph.documents.get(file)?;
    if let Some(ref ns) = el.namespace {
        let imp = doc.imports.iter().find(|i| i.namespace == *ns)?;
        let target_path = resolve_import_path(file, &imp.path);
        let target_doc = graph.documents.get(&target_path)?;
        let comp = target_doc
            .components
            .iter()
            .find(|c| c.name == el.tag && c.is_public)?;
        return Some((target_path, comp));
    }
    doc.components
        .iter()
        .find(|c| c.name == el.tag)
        .map(|c| (file.to_string(), c))
}

fn resolve_import_path(from_file: &str, import_path: &str) -> String {
    if import_path.starts_with('/') {
        return import_path.trim_start_matches('/').to_string();
    }
    let dir = match from_file.rsplit_once('/') {
        Some((d, _)) => d,
        None => "",
    };
    let combined = if dir.is_empty() {
        import_path.to_string()
    } else {
        format!("{dir}/{import_path}")
    };
    let mut stack: Vec<&str> = Vec::new();
    for seg in combined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    stack.join("/")
}

fn format_text_preview(expr: &Expr) -> String {
    let raw = match expr {
        Expr::Str(s) => s.clone(),
        Expr::Reference(r) => format!("{{{}}}", r.display()),
        Expr::Var(r) => format!("var({})", r.display()),
        other => format!("{other:?}"),
    };
    let trimmed = raw.trim();
    if trimmed.chars().count() > 28 {
        let short: String = trimmed.chars().take(27).collect();
        format!("{short}…")
    } else if trimmed.is_empty() {
        "Text".to_string()
    } else {
        trimmed.to_string()
    }
}
