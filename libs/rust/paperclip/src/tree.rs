//! Figma-style Paperclip Layers / Designer tree projection (`paperclip::tree`).
//!
//! Projects any multi-file [`PcGraph`] into a target-agnostic Tier 1 tree built directly on
//! [`crate::expand`] so every `virt_id`, slot boundary, fallback preview, and cycle guard
//! matches `paperclip-html` 1:1:
//! - `Component` definitions (`virt_id = render.id` matching canvas root, `source_id = comp.id`),
//! - `Instance` nodes exposing ONLY the defining component's directly declared slots as `Insert`
//!   (`InstanceSlot`) rows (`virt_id = "{inst_virt}.{slot_id}"`, `source_id = Some(insert.id)`
//!   for explicit inserts or `None` — never colliding with `instance.id`),
//! - `SlotState::Fallback` rows exposing their rendered fallback preview children with canonical
//!   `{inst_virt}.{child_id}` `virt_id`s and `is_fallback_preview: true`,
//! - `Slot` definitions (`slot header { ... }`), `Scene`, `Element`, and `Text` nodes.

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::expand::{
    make_virt_id, partition_instance_slots, resolve_instance_component, CycleStack,
    SlotFillWarning, SlotState, UnmatchedInstanceChild,
};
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
    /// Canonical opaque virtual ID matching the live renderer (`make_virt_id`).
    pub virt_id: String,
    /// Underlying AST `source_id`. `None` for unfilled/implicit `InstanceSlot` rows (never `instance.id`!).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// Owning `.pc` file path for `source_id` (differs from entry file for imported fallback previews).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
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
    /// For `Insert` (`InstanceSlot`): owning instance's canonical `virt_id` (never bare `source_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    /// For `Slot` and `Insert`: the slot name (`"children"`, `"header"`, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    /// For `Insert`: the defining component's `slot` AST node ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_def_id: Option<String>,
    /// For `Insert`: lifecycle state (`filled | fallback | empty | unrendered`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_state: Option<SlotState>,
    /// True when this node is a read-only rendered fallback preview inside an unfilled `InstanceSlot`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_fallback_preview: bool,
    /// True when expansion stopped here due to component recursion / max depth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_cycle: bool,
    /// Non-fatal slot-fill diagnostics attached to this instance (`duplicateInsert`, `shadowedDirectChildren`, `unknownSlot`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<SlotFillWarning>,
    /// True when this node lives inside a Component definition (enables "Convert to Slot").
    #[serde(default)]
    pub in_component: bool,
    /// True when a Component declares a `script(...)` attachment.
    #[serde(default)]
    pub has_script: bool,
    /// True when this component or instance is backed by an external declaration-only component (`render: None` + `script(...)`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_external: bool,
    /// True when a Component is exported (`public component`).
    #[serde(default)]
    pub is_public: bool,
    /// True when this component's root element is declared with `ElementRole::Document` in its target schema.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_document_root: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<PcLayerNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcLayerTree {
    pub entry: String,
    #[serde(default)]
    pub target: String,
    /// Shared graph revision stamped by the host/server so clients drop stale updates.
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub nodes: Vec<PcLayerNode>,
}

/// Project the active entry file of `graph` into a canonical Tier 1 Designer / Layers tree.
pub fn project_layer_tree(graph: &PcGraph) -> PcLayerTree {
    project_layer_tree_inner(graph, None)
}

/// Same as [`project_layer_tree`], plus stamps `is_document_root` from the registered target's `TargetSchema`.
pub fn project_layer_tree_with_schemas(
    graph: &PcGraph,
    schemas: &crate::schema::TargetSchemaRegistry,
) -> PcLayerTree {
    project_layer_tree_inner(graph, Some(schemas))
}

fn project_layer_tree_inner(
    graph: &PcGraph,
    schemas: Option<&crate::schema::TargetSchemaRegistry>,
) -> PcLayerTree {
    let Ok(doc) = graph.entry_doc() else {
        return PcLayerTree {
            entry: graph.entry.clone(),
            target: String::new(),
            revision: 0,
            nodes: Vec::new(),
        };
    };

    let target_id = doc.effective_target().to_string();
    let mut nodes = Vec::new();
    let mut scene_counter = 0usize;
    let mut cycles = CycleStack::new();
    let root_stack: Vec<String> = Vec::new();

    for comp in &doc.components {
        let mut node = project_component(
            graph,
            &graph.entry,
            comp,
            schemas,
            &mut scene_counter,
            &mut cycles,
        );
        if let Some(reg) = schemas {
            if let Some(ref tag) = node.tag_type {
                node.is_document_root = reg.is_document_root(&target_id, tag);
            }
        }
        nodes.push(node);
    }
    for frame in &doc.frames {
        nodes.push(project_element(
            graph,
            &graph.entry,
            frame,
            schemas,
            &root_stack,
            false,
            false,
            &mut scene_counter,
            &mut cycles,
        ));
    }

    PcLayerTree {
        entry: graph.entry.clone(),
        target: doc.target.clone().unwrap_or_default(),
        revision: 0,
        nodes,
    }
}

fn project_component(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    schemas: Option<&crate::schema::TargetSchemaRegistry>,
    scene_counter: &mut usize,
    cycles: &mut CycleStack,
) -> PcLayerNode {
    let render_el = comp.render.as_ref();
    let tag_type = render_el.map(|el| {
        if let Some(ref ns) = el.namespace {
            format!("{ns}.{}", el.tag)
        } else {
            el.tag.clone()
        }
    });

    let root_stack: Vec<String> = Vec::new();
    let mut warnings = Vec::new();
    let mut is_cycle = false;

    let entered = cycles.enter(file, &comp.name);
    let children = if entered {
        let ch = match render_el {
            Some(el) => {
                if let Some((target_file, target_comp)) =
                    resolve_instance_component(graph, file, el)
                {
                    let (inst_children, inst_warnings, inst_cycle) = project_instance_children(
                        graph,
                        file,
                        el,
                        &target_file,
                        target_comp,
                        schemas,
                        &root_stack,
                        true,
                        false,
                        scene_counter,
                        cycles,
                    );
                    warnings = inst_warnings;
                    is_cycle = inst_cycle;
                    inst_children
                } else {
                    el.children
                        .iter()
                        .map(|c| {
                            project_child(
                                graph,
                                file,
                                c,
                                schemas,
                                &root_stack,
                                true,
                                false,
                                scene_counter,
                                cycles,
                            )
                        })
                        .collect()
                }
            }
            None => Vec::new(),
        };
        cycles.exit();
        ch
    } else {
        is_cycle = true;
        Vec::new()
    };

    let render_ref = render_el.and_then(|el| {
        resolve_instance_component(graph, file, el)
            .map(|(_, target)| (target.name.clone(), target.id.clone(), target.is_external()))
    });
    let render_is_external = render_ref.as_ref().is_some_and(|(_, _, ext)| *ext);

    // Align Component row's `virt_id` with its rendered canvas root (`render.id`) so clicking
    // any component root on canvas highlights the Component row directly, while keeping
    // `source_id = Some(comp.id)` for AST mutations (`DeleteNode`, `RenameNode`, `Go to Main`).
    let virt_id = render_el
        .map(|el| el.id.clone())
        .unwrap_or_else(|| comp.id.clone());

    PcLayerNode {
        virt_id,
        source_id: Some(comp.id.clone()),
        source_file: Some(file.to_string()),
        kind: PcLayerKind::Component,
        label: comp.name.clone(),
        tag_type,
        scene_index: None,
        component_ref: render_ref.as_ref().map(|(n, _, _)| n.clone()),
        component_source_id: render_ref.map(|(_, id, _)| id),
        instance_id: None,
        slot_name: None,
        slot_def_id: None,
        slot_state: None,
        is_fallback_preview: false,
        is_cycle,
        warnings,
        in_component: false,
        has_script: !comp.scripts.is_empty(),
        is_external: comp.is_external() || render_is_external,
        is_public: comp.is_public,
        is_document_root: false,
        children,
    }
}

#[allow(clippy::too_many_arguments)]
fn project_child(
    graph: &PcGraph,
    file: &str,
    child: &ChildNode,
    schemas: Option<&crate::schema::TargetSchemaRegistry>,
    instance_stack: &[String],
    in_component: bool,
    is_fallback_preview: bool,
    scene_counter: &mut usize,
    cycles: &mut CycleStack,
) -> PcLayerNode {
    match child {
        ChildNode::Element(el) => project_element(
            graph,
            file,
            el,
            schemas,
            instance_stack,
            in_component,
            is_fallback_preview,
            scene_counter,
            cycles,
        ),
        ChildNode::Text {
            id, name, value, ..
        } => {
            let preview = format_text_preview(value);
            let label = name.clone().unwrap_or_else(|| preview.clone());
            PcLayerNode {
                virt_id: make_virt_id(id, instance_stack),
                source_id: Some(id.clone()),
                source_file: Some(file.to_string()),
                kind: PcLayerKind::Text,
                label,
                tag_type: name.as_ref().map(|_| preview),
                scene_index: None,
                component_ref: None,
                component_source_id: None,
                instance_id: None,
                slot_name: None,
                slot_def_id: None,
                slot_state: None,
                is_fallback_preview,
                is_cycle: false,
                warnings: Vec::new(),
                in_component,
                has_script: false,
                is_external: false,
                is_public: false,
        is_document_root: false,
                children: Vec::new(),
            }
        }
        ChildNode::Slot {
            id, name, children, ..
        } => PcLayerNode {
            virt_id: make_virt_id(id, instance_stack),
            source_id: Some(id.clone()),
            source_file: Some(file.to_string()),
            kind: PcLayerKind::Slot,
            label: name.clone(),
            tag_type: Some("slot".to_string()),
            scene_index: None,
            component_ref: None,
            component_source_id: None,
            instance_id: None,
            slot_name: Some(name.clone()),
            slot_def_id: Some(id.clone()),
            slot_state: None,
            is_fallback_preview,
            is_cycle: false,
            warnings: Vec::new(),
            in_component,
            has_script: false,
            is_external: false,
            is_public: false,
        is_document_root: false,
            children: children
                .iter()
                .map(|c| {
                    project_child(
                        graph,
                        file,
                        c,
                        schemas,
                        instance_stack,
                        in_component,
                        is_fallback_preview,
                        scene_counter,
                        cycles,
                    )
                })
                .collect(),
        },
        ChildNode::Insert {
            id, name, children, ..
        } => PcLayerNode {
            virt_id: make_virt_id(id, instance_stack),
            source_id: Some(id.clone()),
            source_file: Some(file.to_string()),
            kind: PcLayerKind::Insert,
            label: name.clone(),
            tag_type: Some("insert".to_string()),
            scene_index: None,
            component_ref: None,
            component_source_id: None,
            instance_id: None,
            slot_name: Some(name.clone()),
            slot_def_id: None,
            slot_state: Some(SlotState::Filled),
            is_fallback_preview,
            is_cycle: false,
            warnings: Vec::new(),
            in_component,
            has_script: false,
            is_external: false,
            is_public: false,
        is_document_root: false,
            children: children
                .iter()
                .map(|c| {
                    project_child(
                        graph,
                        file,
                        c,
                        schemas,
                        instance_stack,
                        in_component,
                        is_fallback_preview,
                        scene_counter,
                        cycles,
                    )
                })
                .collect(),
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn project_element(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    schemas: Option<&crate::schema::TargetSchemaRegistry>,
    instance_stack: &[String],
    in_component: bool,
    is_fallback_preview: bool,
    scene_counter: &mut usize,
    cycles: &mut CycleStack,
) -> PcLayerNode {
    if let Some((target_file, target_comp)) = resolve_instance_component(graph, file, el) {
        let comp_display = match &el.namespace {
            Some(ns) => format!("{ns}.{}", el.tag),
            None => target_comp.name.clone(),
        };
        let label = el.name.clone().unwrap_or_else(|| target_comp.name.clone());
        let (children, warnings, is_cycle) = project_instance_children(
            graph,
            file,
            el,
            &target_file,
            target_comp,
            schemas,
            instance_stack,
            in_component,
            is_fallback_preview,
            scene_counter,
            cycles,
        );
        return PcLayerNode {
            virt_id: make_virt_id(&el.id, instance_stack),
            source_id: Some(el.id.clone()),
            source_file: Some(file.to_string()),
            kind: PcLayerKind::Instance,
            label,
            tag_type: Some(comp_display.clone()),
            scene_index: None,
            component_ref: Some(comp_display),
            component_source_id: Some(target_comp.id.clone()),
            instance_id: None,
            slot_name: None,
            slot_def_id: None,
            slot_state: None,
            is_fallback_preview,
            is_cycle,
            warnings,
            in_component,
            has_script: false,
            is_external: target_comp.is_external(),
            is_public: false,
        is_document_root: false,
            children,
        };
    }

    let is_scene = el.namespace.is_none() && {
        let target = graph
            .documents
            .get(file)
            .map(|d| d.effective_target())
            .unwrap_or("html");
        match schemas.and_then(|reg| reg.get(target)) {
            Some(schema) => schema
                .elements
                .iter()
                .any(|s| s.tag == el.tag && s.role == crate::schema::ElementRole::Scene),
            None => el.tag.eq_ignore_ascii_case("scene"),
        }
    };
    let scene_index = if is_scene && !is_fallback_preview {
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
        virt_id: make_virt_id(&el.id, instance_stack),
        source_id: Some(el.id.clone()),
        source_file: Some(file.to_string()),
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
        slot_def_id: None,
        slot_state: None,
        is_fallback_preview,
        is_cycle: false,
        warnings: Vec::new(),
        in_component,
        has_script: false,
        is_external: false,
        is_public: false,
        is_document_root: false,
        children: el
            .children
            .iter()
            .map(|c| {
                project_child(
                    graph,
                    file,
                    c,
                    schemas,
                    instance_stack,
                    in_component,
                    is_fallback_preview,
                    scene_counter,
                    cycles,
                )
            })
            .collect(),
    }
}

/// Canonical `InstanceChildren` projection powered by [`partition_instance_slots`].
///
/// - Exposes ONLY the defining component's directly declared slots (zero phantom leaks).
/// - Uses `virt_id = "{inst_virt}.{slot_def_id}"` matching `paperclip-html` comment anchors 1:1.
/// - Leaves `source_id = None` for unfilled/implicit slots (never colliding with `instance.id`).
/// - Populates `SlotState::Fallback` rows with rendered fallback preview children (`is_fallback_preview: true`,
///   `virt_id = "{inst_virt}.{child_id}"`) so the designer can see & inspect what is rendered inside every slot.
#[allow(clippy::too_many_arguments)]
fn project_instance_children(
    graph: &PcGraph,
    caller_file: &str,
    instance: &ElementNode,
    def_file: &str,
    def_comp: &ComponentDecl,
    schemas: Option<&crate::schema::TargetSchemaRegistry>,
    caller_stack: &[String],
    in_component: bool,
    is_fallback_preview: bool,
    scene_counter: &mut usize,
    cycles: &mut CycleStack,
) -> (Vec<PcLayerNode>, Vec<SlotFillWarning>, bool) {
    let partition = partition_instance_slots(instance, def_comp, caller_stack);
    let owner_virt = partition.owner_instance_virt_id;
    let inner_stack = partition.inner_instance_stack;
    let warnings = partition.warnings;

    // Caller-authored children (`instance.children` / `SlotState::Filled`) live in the finite
    // caller AST — NEVER guard them with `cycles.enter(def_file, def_comp.name)` or nested
    // container calls like `Stack { Card { Stack { Button } } }` would falsely trip cycle guards!
    // Match `inspect.rs` 1:1 by entering `CycleStack` strictly when expanding `def_comp`'s own
    // `SlotState::Fallback` children.
    if partition.slots.is_empty() {
        let out = instance
            .children
            .iter()
            .map(|c| {
                project_child(
                    graph,
                    caller_file,
                    c,
                    schemas,
                    caller_stack,
                    in_component,
                    is_fallback_preview,
                    scene_counter,
                    cycles,
                )
            })
            .collect();
        return (out, warnings, false);
    }

    let mut out = Vec::with_capacity(partition.slots.len() + partition.unmatched.len());
    let mut any_cycle = false;

    for slot in partition.slots {
        let children = match slot.state {
            SlotState::Filled => slot
                .inserted_children
                .into_iter()
                .map(|c| {
                    project_child(
                        graph,
                        caller_file,
                        c,
                        schemas,
                        caller_stack,
                        in_component,
                        is_fallback_preview,
                        scene_counter,
                        cycles,
                    )
                })
                .collect(),
            SlotState::Fallback => {
                if cycles.enter(def_file, &def_comp.name) {
                    let fb = slot
                        .fallback_children
                        .iter()
                        .map(|c| {
                            project_child(
                                graph,
                                def_file,
                                c,
                                schemas,
                                &inner_stack,
                                false,
                                true,
                                scene_counter,
                                cycles,
                            )
                        })
                        .collect();
                    cycles.exit();
                    fb
                } else {
                    any_cycle = true;
                    Vec::new()
                }
            }
            SlotState::Empty | SlotState::Unrendered => Vec::new(),
        };

        out.push(PcLayerNode {
            virt_id: slot.virt_id,
            source_id: slot.explicit_insert_id.map(str::to_string),
            source_file: Some(if slot.explicit_insert_id.is_some() {
                caller_file.to_string()
            } else {
                def_file.to_string()
            }),
            kind: PcLayerKind::Insert,
            label: slot.slot_name.to_string(),
            tag_type: Some("slot".to_string()),
            scene_index: None,
            component_ref: None,
            component_source_id: None,
            instance_id: Some(owner_virt.clone()),
            slot_name: Some(slot.slot_name.to_string()),
            slot_def_id: Some(slot.slot_def_id.to_string()),
            slot_state: Some(slot.state),
            is_fallback_preview,
            is_cycle: false,
            warnings: Vec::new(),
            in_component,
            has_script: false,
            is_external: false,
            is_public: false,
        is_document_root: false,
            children,
        });
    }

    for extra in partition.unmatched {
        match extra {
            UnmatchedInstanceChild::UnknownInsert { id, name, children } => {
                let projected = children
                    .iter()
                    .map(|c| {
                        project_child(
                            graph,
                            caller_file,
                            c,
                            schemas,
                            caller_stack,
                            in_component,
                            is_fallback_preview,
                            scene_counter,
                            cycles,
                        )
                    })
                    .collect();
                out.push(PcLayerNode {
                    virt_id: format!("{owner_virt}.insert:{name}"),
                    source_id: Some(id.to_string()),
                    source_file: Some(caller_file.to_string()),
                    kind: PcLayerKind::Insert,
                    label: name.to_string(),
                    tag_type: Some("insert".to_string()),
                    scene_index: None,
                    component_ref: None,
                    component_source_id: None,
                    instance_id: Some(owner_virt.clone()),
                    slot_name: Some(name.to_string()),
                    slot_def_id: None,
                    slot_state: Some(SlotState::Unrendered),
                    is_fallback_preview,
                    is_cycle: false,
                    warnings: Vec::new(),
                    in_component,
                    has_script: false,
                    is_external: false,
                    is_public: false,
        is_document_root: false,
                    children: projected,
                });
            }
            UnmatchedInstanceChild::OrphanChild(ch) => {
                let mut orphan = project_child(
                    graph,
                    caller_file,
                    ch,
                    schemas,
                    caller_stack,
                    in_component,
                    is_fallback_preview,
                    scene_counter,
                    cycles,
                );
                orphan.slot_state = Some(SlotState::Unrendered);
                out.push(orphan);
            }
        }
    }

    (out, warnings, any_cycle)
}

fn format_text_preview(expr: &Expr) -> String {
    let raw = match expr {
        Expr::Str(s) => s.clone(),
        Expr::Reference(r) => format!("{{{}}}", r.display()),
        Expr::Keyword(k) => format!("{{{k}}}"),
        Expr::Var(r) => format!("var({})", r.display()),
        other => crate::serialize::format_expr(other),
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
