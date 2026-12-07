//! Tier 2 On-Demand Designer Node Inspector (`paperclip::inspect`).
//!
//! Built directly on [`crate::expand`] (`make_virt_id`, `partition_instance_slots`,
//! `resolve_instance_component`, `CycleStack`, `SlotState`) and [`crate::eval`]'s
//! provenance engine so every `virt_id` from `DesignerTree` / `paperclip-html` resolves
//! deterministically to its exact styles, provenance, props, text, per-instance variants,
//! slot state, read-only boundary, and node-scoped warnings.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::*;
use crate::eval::{
    apply_style_block_with_provenance, best_matching_combo, build_prop_bindings,
    eval_expr_with_meta, substitute_expr, EvaluatedValue, PropBinding, PropertyOrigin,
};
use crate::expand::{
    make_virt_id, partition_instance_slots, resolve_instance_component, CycleStack,
    SlotFillWarning, SlotState,
};
use crate::semantic::PcGraph;
use crate::tree::PcLayerKind;

/// Slot context metadata attached when inspecting an `InstanceSlot` or a fallback preview child.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedSlotInfo {
    pub slot_name: String,
    pub slot_def_id: String,
    pub state: SlotState,
    pub owner_instance_virt_id: String,
    pub owner_instance_source_id: String,
    pub owner_component_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explicit_insert_id: Option<String>,
    /// True when this slot currently renders default fallback content and can be
    /// copy-on-write overridden in this instance (`overrideSlotWithFallback`).
    pub can_override_in_instance: bool,
    /// True when this slot currently has caller-supplied content and can be reset to default.
    pub can_clear_slot: bool,
}

/// Complete Tier 2 inspection payload for a single selected `virt_id` at graph `revision`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedNode {
    pub virt_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub source_file: String,
    pub kind: PcLayerKind,
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub is_read_only: bool,
    #[serde(default)]
    pub is_fallback_preview: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_instance_virt_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_instance_source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_info: Option<InspectedSlotInfo>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, EvaluatedValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<String, EvaluatedValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<EvaluatedValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_variants: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_tokens: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<SlotFillWarning>,
}

#[derive(Clone)]
struct ScopeCtx<'a> {
    file: &'a str,
    instance_stack: Vec<String>,
    active_variants: BTreeSet<String>,
    bindings: BTreeMap<String, PropBinding>,
    overrides: Vec<OverrideNode>,
    name_path: Vec<String>,
    is_read_only: bool,
    is_fallback_preview: bool,
    owner_instance_virt_id: Option<String>,
    owner_instance_source_id: Option<String>,
    enclosing_slot_info: Option<InspectedSlotInfo>,
}

/// Inspect a single node by canonical `virt_id` (or `frame:N` top-level alias, or component
/// `source_id` fallback) across `graph.entry` under `global_active_variants`.
pub fn inspect_node(
    graph: &PcGraph,
    virt_id: &str,
    global_active_variants: &BTreeSet<String>,
) -> Result<InspectedNode, String> {
    let doc = graph.entry_doc()?;

    // Support top-level `frame:N` shorthand matching `tree.rs` & `paperclip-html` ordering
    let target_virt_id: String = if let Some(idx_str) = virt_id.strip_prefix("frame:") {
        if let Ok(idx) = idx_str.parse::<usize>() {
            let mut roots: Vec<String> = doc
                .components
                .iter()
                .map(|c| {
                    c.render
                        .as_ref()
                        .map(|r| r.id.clone())
                        .unwrap_or_else(|| c.id.clone())
                })
                .collect();
            for frame in &doc.frames {
                roots.push(frame.id.clone());
            }
            roots
                .get(idx)
                .cloned()
                .ok_or_else(|| format!("frame index `{virt_id}` out of range in `{}`", graph.entry))?
        } else {
            virt_id.to_string()
        }
    } else {
        virt_id.to_string()
    };

    let mut cycles = CycleStack::new();

    for comp in &doc.components {
        let comp_virt = comp
            .render
            .as_ref()
            .map(|r| r.id.clone())
            .unwrap_or_else(|| comp.id.clone());
        let bindings = build_prop_bindings(comp, &BTreeMap::new());
        let ctx = ScopeCtx {
            file: &graph.entry,
            instance_stack: Vec::new(),
            active_variants: global_active_variants.clone(),
            bindings,
            overrides: Vec::new(),
            name_path: Vec::new(),
            is_read_only: false,
            is_fallback_preview: false,
            owner_instance_virt_id: None,
            owner_instance_source_id: None,
            enclosing_slot_info: None,
        };

        // Direct hit on component definition (`render.id`, `comp.id`, or component name)
        if target_virt_id == comp_virt || target_virt_id == comp.id || target_virt_id == comp.name {
            if let Some(ref root) = comp.render {
                let mut node = eval_single_element(graph, root, &ctx, PcLayerKind::Component);
                node.virt_id = comp_virt;
                node.name = Some(comp.name.clone());
                return Ok(node);
            }
            return Ok(InspectedNode {
                virt_id: comp.id.clone(),
                source_id: Some(comp.id.clone()),
                source_file: graph.entry.clone(),
                kind: PcLayerKind::Component,
                tag: comp.name.clone(),
                name: Some(comp.name.clone()),
                revision: 0,
                is_read_only: false,
                is_fallback_preview: false,
                owner_instance_virt_id: None,
                owner_instance_source_id: None,
                component_ref: None,
                component_file: None,
                slot_info: None,
                args: BTreeMap::new(),
                styles: BTreeMap::new(),
                text: None,
                active_variants: global_active_variants.iter().cloned().collect(),
                resolved_tokens: BTreeMap::new(),
                warnings: Vec::new(),
            });
        }

        if let Some(ref root) = comp.render {
            if !cycles.enter(&graph.entry, &comp.name) {
                continue;
            }
            let found = search_element(graph, root, &ctx, &target_virt_id, &mut cycles);
            cycles.exit();
            if let Some(hit) = found {
                return Ok(hit);
            }
        }
    }

    for frame in &doc.frames {
        let ctx = ScopeCtx {
            file: &graph.entry,
            instance_stack: Vec::new(),
            active_variants: global_active_variants.clone(),
            bindings: BTreeMap::new(),
            overrides: Vec::new(),
            name_path: Vec::new(),
            is_read_only: false,
            is_fallback_preview: false,
            owner_instance_virt_id: None,
            owner_instance_source_id: None,
            enclosing_slot_info: None,
        };
        if let Some(hit) = search_element(graph, frame, &ctx, &target_virt_id, &mut cycles) {
            return Ok(hit);
        }
    }

    Err(format!(
        "node `{virt_id}` not found in expanded `{}`",
        graph.entry
    ))
}

fn search_element(
    graph: &PcGraph,
    el: &ElementNode,
    ctx: &ScopeCtx<'_>,
    target_virt_id: &str,
    cycles: &mut CycleStack,
) -> Option<InspectedNode> {
    let el_virt = make_virt_id(&el.id, &ctx.instance_stack);
    let resolved_comp = resolve_instance_component(graph, ctx.file, el);
    let kind = if resolved_comp.is_some() {
        PcLayerKind::Instance
    } else if el.tag == "Scene" {
        PcLayerKind::Scene
    } else {
        PcLayerKind::Element
    };

    // 1. Direct match on this element or component instance
    if el_virt == target_virt_id {
        if let Some((ref target_file, target_comp)) = resolved_comp {
            return Some(eval_instance_node(
                graph,
                el,
                ctx,
                target_file,
                target_comp,
                el_virt,
            ));
        }
        return Some(eval_single_element(graph, el, ctx, kind));
    }

    // 2. If this element is a component instance, search its exposed slots, caller fills,
    //    fallback previews, AND shadow descendants using canonical `paperclip::expand` rules!
    if let Some((target_file, target_comp)) = resolved_comp {
        let partition = partition_instance_slots(el, target_comp, &ctx.instance_stack);
        let (inst_bindings, inst_variants) =
            build_instance_scope(graph, ctx, el, target_comp);

        let inner_ctx = ScopeCtx {
            file: &target_file,
            instance_stack: partition.inner_instance_stack.clone(),
            active_variants: inst_variants.clone(),
            bindings: inst_bindings,
            overrides: el.overrides.clone(),
            name_path: Vec::new(),
            is_read_only: true,
            is_fallback_preview: false,
            owner_instance_virt_id: Some(el_virt.clone()),
            owner_instance_source_id: Some(el.id.clone()),
            enclosing_slot_info: None,
        };

        // 2a. Check exposed InstanceSlots (`{inst_virt}.{slot_def_id}`), their caller fills, and fallback previews
        for slot in &partition.slots {
            let slot_info = InspectedSlotInfo {
                slot_name: slot.slot_name.to_string(),
                slot_def_id: slot.slot_def_id.to_string(),
                state: slot.state,
                owner_instance_virt_id: el_virt.clone(),
                owner_instance_source_id: el.id.clone(),
                owner_component_name: target_comp.name.clone(),
                explicit_insert_id: slot.explicit_insert_id.map(str::to_string),
                can_override_in_instance: !ctx.is_read_only
                    && matches!(slot.state, SlotState::Fallback | SlotState::Empty),
                can_clear_slot: !ctx.is_read_only
                    && slot.state == SlotState::Filled
                    && slot.explicit_insert_id.is_some(),
            };

            if slot.virt_id == target_virt_id {
                let slot_warnings: Vec<SlotFillWarning> = partition
                    .warnings
                    .iter()
                    .filter(|w| match w {
                        SlotFillWarning::DuplicateInsert { slot_name, .. }
                        | SlotFillWarning::UnknownSlot { slot_name, .. } => {
                            slot_name == slot.slot_name
                        }
                        SlotFillWarning::ShadowedDirectChildren { .. } => {
                            slot.slot_name == "children"
                        }
                    })
                    .cloned()
                    .collect();

                return Some(InspectedNode {
                    virt_id: slot.virt_id.clone(),
                    source_id: slot.explicit_insert_id.map(str::to_string),
                    source_file: if slot.explicit_insert_id.is_some() {
                        ctx.file.to_string()
                    } else {
                        target_file.clone()
                    },
                    kind: PcLayerKind::Insert,
                    tag: "slot".to_string(),
                    name: Some(slot.slot_name.to_string()),
                    revision: 0,
                    is_read_only: ctx.is_read_only || slot.state != SlotState::Filled,
                    is_fallback_preview: false,
                    owner_instance_virt_id: Some(el_virt.clone()),
                    owner_instance_source_id: Some(el.id.clone()),
                    component_ref: Some(target_comp.name.clone()),
                    component_file: Some(target_file.clone()),
                    slot_info: Some(slot_info),
                    args: BTreeMap::new(),
                    styles: BTreeMap::new(),
                    text: None,
                    active_variants: inst_variants.iter().cloned().collect(),
                    resolved_tokens: BTreeMap::new(),
                    warnings: slot_warnings,
                });
            }

            // Search caller-inserted children in CALLER scope (not inner component scope!)
            if slot.state == SlotState::Filled {
                for ch in &slot.inserted_children {
                    if let Some(hit) = search_child(graph, ch, ctx, target_virt_id, cycles) {
                        return Some(hit);
                    }
                }
            }

            // Search rendered fallback preview children in DEFINING COMPONENT scope (`is_fallback_preview = true`)
            if slot.state == SlotState::Fallback && cycles.enter(&target_file, &target_comp.name) {
                let fb_ctx = ScopeCtx {
                    is_read_only: true,
                    is_fallback_preview: true,
                    enclosing_slot_info: Some(slot_info),
                    ..inner_ctx.clone()
                };
                for ch in slot.fallback_children {
                    if let Some(hit) = search_child(graph, ch, &fb_ctx, target_virt_id, cycles) {
                        cycles.exit();
                        return Some(hit);
                    }
                }
                cycles.exit();
            }
        }

        // 2b. Check unmatched caller children (e.g. unknown inserts) in caller scope
        for um in &partition.unmatched {
            match um {
                crate::expand::UnmatchedInstanceChild::UnknownInsert { id, name, children } => {
                    let um_virt = make_virt_id(id, &ctx.instance_stack);
                    if um_virt == target_virt_id {
                        return Some(InspectedNode {
                            virt_id: um_virt,
                            source_id: Some((*id).to_string()),
                            source_file: ctx.file.to_string(),
                            kind: PcLayerKind::Insert,
                            tag: "insert".to_string(),
                            name: Some((*name).to_string()),
                            revision: 0,
                            is_read_only: ctx.is_read_only,
                            is_fallback_preview: false,
                            owner_instance_virt_id: Some(el_virt.clone()),
                            owner_instance_source_id: Some(el.id.clone()),
                            component_ref: Some(target_comp.name.clone()),
                            component_file: Some(target_file.clone()),
                            slot_info: None,
                            args: BTreeMap::new(),
                            styles: BTreeMap::new(),
                            text: None,
                            active_variants: ctx.active_variants.iter().cloned().collect(),
                            resolved_tokens: BTreeMap::new(),
                            warnings: partition
                                .warnings
                                .iter()
                                .filter(|w| matches!(w, SlotFillWarning::UnknownSlot { insert_id, .. } if insert_id == id))
                                .cloned()
                                .collect(),
                        });
                    }
                    for ch in *children {
                        if let Some(hit) = search_child(graph, ch, ctx, target_virt_id, cycles) {
                            return Some(hit);
                        }
                    }
                }
                crate::expand::UnmatchedInstanceChild::OrphanChild(ch) => {
                    if let Some(hit) = search_child(graph, ch, ctx, target_virt_id, cycles) {
                        return Some(hit);
                    }
                }
            }
        }

        // 2c. Drilled-in shadow descendants inside the defining component's render tree
        if let Some(ref def_root) = target_comp.render {
            if cycles.enter(&target_file, &target_comp.name) {
                let mut shadow_root_ctx = inner_ctx;
                if let Some(ref root_name) = def_root.name {
                    shadow_root_ctx.name_path.push(root_name.clone());
                }
                for ch in &def_root.children {
                    if let Some(hit) =
                        search_child(graph, ch, &shadow_root_ctx, target_virt_id, cycles)
                    {
                        cycles.exit();
                        return Some(hit);
                    }
                }
                cycles.exit();
            }
        }
        return None;
    }

    // 3. Regular element (div, span, Scene, Book, etc.): search its children with updated `name_path`
    let mut child_ctx = ctx.clone();
    if let Some(ref n) = el.name {
        child_ctx.name_path.push(n.clone());
    }
    for ch in &el.children {
        if let Some(hit) = search_child(graph, ch, &child_ctx, target_virt_id, cycles) {
            return Some(hit);
        }
    }
    None
}

fn search_child(
    graph: &PcGraph,
    child: &ChildNode,
    ctx: &ScopeCtx<'_>,
    target_virt_id: &str,
    cycles: &mut CycleStack,
) -> Option<InspectedNode> {
    match child {
        ChildNode::Element(ce) => search_element(graph, ce, ctx, target_virt_id, cycles),
        ChildNode::Text {
            id,
            name,
            value,
            styles,
            ..
        } => {
            let text_virt = make_virt_id(id, &ctx.instance_stack);
            if text_virt == target_virt_id {
                return Some(eval_text_node(graph, id, name, value, styles, ctx, text_virt));
            }
            None
        }
        ChildNode::Slot {
            id,
            name,
            children,
            ..
        } => {
            let slot_virt = make_virt_id(id, &ctx.instance_stack);
            if slot_virt == target_virt_id {
                return Some(InspectedNode {
                    virt_id: slot_virt,
                    source_id: Some(id.clone()),
                    source_file: ctx.file.to_string(),
                    kind: PcLayerKind::Slot,
                    tag: "slot".to_string(),
                    name: Some(name.clone()),
                    revision: 0,
                    is_read_only: ctx.is_read_only,
                    is_fallback_preview: ctx.is_fallback_preview,
                    owner_instance_virt_id: ctx.owner_instance_virt_id.clone(),
                    owner_instance_source_id: ctx.owner_instance_source_id.clone(),
                    component_ref: None,
                    component_file: None,
                    slot_info: ctx.enclosing_slot_info.clone(),
                    args: BTreeMap::new(),
                    styles: BTreeMap::new(),
                    text: None,
                    active_variants: ctx.active_variants.iter().cloned().collect(),
                    resolved_tokens: BTreeMap::new(),
                    warnings: Vec::new(),
                });
            }
            for sub in children {
                if let Some(hit) = search_child(graph, sub, ctx, target_virt_id, cycles) {
                    return Some(hit);
                }
            }
            None
        }
        ChildNode::Insert {
            id,
            name,
            children,
            ..
        } => {
            let ins_virt = make_virt_id(id, &ctx.instance_stack);
            if ins_virt == target_virt_id {
                return Some(InspectedNode {
                    virt_id: ins_virt,
                    source_id: Some(id.clone()),
                    source_file: ctx.file.to_string(),
                    kind: PcLayerKind::Insert,
                    tag: "insert".to_string(),
                    name: Some(name.clone()),
                    revision: 0,
                    is_read_only: ctx.is_read_only,
                    is_fallback_preview: ctx.is_fallback_preview,
                    owner_instance_virt_id: ctx.owner_instance_virt_id.clone(),
                    owner_instance_source_id: ctx.owner_instance_source_id.clone(),
                    component_ref: None,
                    component_file: None,
                    slot_info: ctx.enclosing_slot_info.clone(),
                    args: BTreeMap::new(),
                    styles: BTreeMap::new(),
                    text: None,
                    active_variants: ctx.active_variants.iter().cloned().collect(),
                    resolved_tokens: BTreeMap::new(),
                    warnings: Vec::new(),
                });
            }
            for sub in children {
                if let Some(hit) = search_child(graph, sub, ctx, target_virt_id, cycles) {
                    return Some(hit);
                }
            }
            None
        }
    }
}

/// Build the inner `(PropBindings, ActiveVariants)` for a component instance, matching
/// `paperclip-html/src/css.rs` per-instance boolean & exclusive variant rules!
fn build_instance_scope(
    graph: &PcGraph,
    caller_ctx: &ScopeCtx<'_>,
    instance: &ElementNode,
    target_comp: &ComponentDecl,
) -> (BTreeMap<String, PropBinding>, BTreeSet<String>) {
    let mut inst_args = BTreeMap::new();
    for (k, v) in &instance.args {
        let subst = substitute_expr(graph, caller_ctx.file, v, &caller_ctx.bindings, 0);
        inst_args.insert(k.clone(), subst);
    }
    let inst_bindings = build_prop_bindings(target_comp, &inst_args);

    // Start from global/caller document variants, then layer per-instance component variants
    let mut inst_variants = caller_ctx.active_variants.clone();
    for v in &target_comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                if let Some(val) = inst_args.get(name) {
                    let resolved = graph.resolve_expr(caller_ctx.file, val);
                    if matches!(resolved, Expr::Bool(true)) {
                        inst_variants.insert(name.clone());
                    } else if matches!(resolved, Expr::Bool(false)) {
                        inst_variants.remove(name);
                    }
                }
            }
            VariantKind::Exclusive { group, states, .. } => {
                if let Some(val) = inst_args.get(group) {
                    let resolved = graph.resolve_expr(caller_ctx.file, val);
                    let chosen = expr_to_variant_name(&resolved);
                    if let Some(ch) = chosen {
                        if states.iter().any(|s| s == &ch) {
                            for st in states {
                                inst_variants.remove(st);
                            }
                            inst_variants.insert(ch);
                        }
                    }
                }
                for st in states {
                    if let Some(val) = inst_args.get(st) {
                        if matches!(graph.resolve_expr(caller_ctx.file, val), Expr::Bool(true)) {
                            for other in states {
                                inst_variants.remove(other);
                            }
                            inst_variants.insert(st.clone());
                        }
                    }
                }
            }
        }
    }

    (inst_bindings, inst_variants)
}

fn expr_to_variant_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Str(s) => Some(s.clone()),
        Expr::Var(p) => Some(p.display()),
        _ => None,
    }
}

/// Evaluate a component instance node by merging:
/// 1. The defining component's `render` root styles (evaluated under per-instance active variants + props),
/// 2. The instance's own `style {}` declarations layered on top (base -> variant combos),
/// 3. The instance's own arguments + any external overrides matching this instance's `name_path`.
fn eval_instance_node(
    graph: &PcGraph,
    instance: &ElementNode,
    caller_ctx: &ScopeCtx<'_>,
    target_file: &str,
    target_comp: &ComponentDecl,
    virt_id: String,
) -> InspectedNode {
    let partition = partition_instance_slots(instance, target_comp, &caller_ctx.instance_stack);
    let (inst_bindings, inst_variants) =
        build_instance_scope(graph, caller_ctx, instance, target_comp);
    let mut resolved_tokens = BTreeMap::new();
    let mut styles = BTreeMap::new();

    // 1. Defining component's root styles under per-instance variants + prop bindings
    if let Some(ref def_root) = target_comp.render {
        eval_element_styles(
            graph,
            target_file,
            &def_root.styles,
            &inst_variants,
            &inst_bindings,
            &mut styles,
            &mut resolved_tokens,
        );
    }

    // 2. Instance's own `style {}` block layered on top (caller scope)
    eval_element_styles(
        graph,
        caller_ctx.file,
        &instance.styles,
        &caller_ctx.active_variants,
        &caller_ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );

    // 3. Instance's own args (caller scope) + external overrides targeting this instance
    let mut args = eval_element_args(
        graph,
        caller_ctx.file,
        &instance.args,
        &caller_ctx.bindings,
        &mut resolved_tokens,
    );
    let mut cur_path = caller_ctx.name_path.clone();
    if let Some(ref n) = instance.name {
        cur_path.push(n.clone());
    }
    let text_override = apply_external_overrides(
        graph,
        caller_ctx.file,
        &caller_ctx.overrides,
        &cur_path,
        &caller_ctx.active_variants,
        &caller_ctx.bindings,
        &mut args,
        &mut styles,
        &mut resolved_tokens,
    );

    InspectedNode {
        virt_id,
        source_id: Some(instance.id.clone()),
        source_file: caller_ctx.file.to_string(),
        kind: PcLayerKind::Instance,
        tag: instance.tag.clone(),
        name: instance.name.clone(),
        revision: 0,
        is_read_only: caller_ctx.is_read_only,
        is_fallback_preview: caller_ctx.is_fallback_preview,
        owner_instance_virt_id: caller_ctx.owner_instance_virt_id.clone(),
        owner_instance_source_id: caller_ctx.owner_instance_source_id.clone(),
        component_ref: Some(target_comp.name.clone()),
        component_file: Some(target_file.to_string()),
        slot_info: caller_ctx.enclosing_slot_info.clone(),
        args,
        styles,
        text: text_override,
        active_variants: inst_variants.into_iter().collect(),
        resolved_tokens,
        warnings: partition.warnings,
    }
}

fn eval_single_element(
    graph: &PcGraph,
    el: &ElementNode,
    ctx: &ScopeCtx<'_>,
    kind: PcLayerKind,
) -> InspectedNode {
    let virt_id = make_virt_id(&el.id, &ctx.instance_stack);
    let mut resolved_tokens = BTreeMap::new();
    let mut args = eval_element_args(
        graph,
        ctx.file,
        &el.args,
        &ctx.bindings,
        &mut resolved_tokens,
    );
    let mut styles = BTreeMap::new();
    eval_element_styles(
        graph,
        ctx.file,
        &el.styles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );

    let mut cur_path = ctx.name_path.clone();
    if let Some(ref n) = el.name {
        cur_path.push(n.clone());
    }
    let text_override = apply_external_overrides(
        graph,
        ctx.file,
        &ctx.overrides,
        &cur_path,
        &ctx.active_variants,
        &ctx.bindings,
        &mut args,
        &mut styles,
        &mut resolved_tokens,
    );

    InspectedNode {
        virt_id,
        source_id: Some(el.id.clone()),
        source_file: ctx.file.to_string(),
        kind,
        tag: el.tag.clone(),
        name: el.name.clone(),
        revision: 0,
        is_read_only: ctx.is_read_only,
        is_fallback_preview: ctx.is_fallback_preview,
        owner_instance_virt_id: ctx.owner_instance_virt_id.clone(),
        owner_instance_source_id: ctx.owner_instance_source_id.clone(),
        component_ref: None,
        component_file: None,
        slot_info: ctx.enclosing_slot_info.clone(),
        args,
        styles,
        text: text_override,
        active_variants: ctx.active_variants.iter().cloned().collect(),
        resolved_tokens,
        warnings: Vec::new(),
    }
}

fn eval_text_node(
    graph: &PcGraph,
    id: &str,
    name: &Option<String>,
    value: &Expr,
    tstyles: &[StyleBlock],
    ctx: &ScopeCtx<'_>,
    virt_id: String,
) -> InspectedNode {
    let mut resolved_tokens = BTreeMap::new();
    let (val, tok_ref, prop_ref, from_inst) =
        eval_expr_with_meta(graph, ctx.file, value, &ctx.bindings, &mut resolved_tokens);
    let origin = if from_inst {
        PropertyOrigin::InstanceArg {
            arg_name: prop_ref.clone().unwrap_or_else(|| "text".to_string()),
        }
    } else if let Some(ref pname) = prop_ref {
        PropertyOrigin::PropDefault {
            prop_name: pname.clone(),
        }
    } else {
        PropertyOrigin::ElementArg {
            arg_name: "text".to_string(),
        }
    };
    let mut styles = BTreeMap::new();
    eval_element_styles(
        graph,
        ctx.file,
        tstyles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );

    let mut args = BTreeMap::new();
    let mut cur_path = ctx.name_path.clone();
    if let Some(ref n) = name {
        cur_path.push(n.clone());
    }
    let text_override = apply_external_overrides(
        graph,
        ctx.file,
        &ctx.overrides,
        &cur_path,
        &ctx.active_variants,
        &ctx.bindings,
        &mut args,
        &mut styles,
        &mut resolved_tokens,
    );

    InspectedNode {
        virt_id,
        source_id: Some(id.to_string()),
        source_file: ctx.file.to_string(),
        kind: PcLayerKind::Text,
        tag: "text".to_string(),
        name: name.clone(),
        revision: 0,
        is_read_only: ctx.is_read_only,
        is_fallback_preview: ctx.is_fallback_preview,
        owner_instance_virt_id: ctx.owner_instance_virt_id.clone(),
        owner_instance_source_id: ctx.owner_instance_source_id.clone(),
        component_ref: None,
        component_file: None,
        slot_info: ctx.enclosing_slot_info.clone(),
        args,
        styles,
        text: text_override.or(Some(EvaluatedValue {
            value: val,
            origin,
            token_ref: tok_ref,
            prop_ref,
        })),
        active_variants: ctx.active_variants.iter().cloned().collect(),
        resolved_tokens,
        warnings: Vec::new(),
    }
}

fn eval_element_args(
    graph: &PcGraph,
    file: &str,
    raw_args: &[(String, Expr)],
    bindings: &BTreeMap<String, PropBinding>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) -> BTreeMap<String, EvaluatedValue> {
    let mut args = BTreeMap::new();
    for (k, raw) in raw_args {
        let (val, tok_ref, prop_ref, from_inst) =
            eval_expr_with_meta(graph, file, raw, bindings, resolved_tokens);
        let origin = if from_inst {
            PropertyOrigin::InstanceArg {
                arg_name: prop_ref.clone().unwrap_or_else(|| k.clone()),
            }
        } else if let Some(ref pname) = prop_ref {
            PropertyOrigin::PropDefault {
                prop_name: pname.clone(),
            }
        } else {
            PropertyOrigin::ElementArg {
                arg_name: k.clone(),
            }
        };
        args.insert(
            k.clone(),
            EvaluatedValue {
                value: val,
                origin,
                token_ref: tok_ref,
                prop_ref,
            },
        );
    }
    args
}

#[allow(clippy::too_many_arguments)]
fn eval_element_styles(
    graph: &PcGraph,
    file: &str,
    raw_styles: &[StyleBlock],
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    out: &mut BTreeMap<String, EvaluatedValue>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) {
    let mut matched: Vec<(usize, Option<Vec<String>>, &StyleBlock)> = Vec::new();
    for st in raw_styles {
        if st.pseudo.is_some() {
            continue;
        }
        if st.variant_combos.is_empty() {
            matched.push((0, None, st));
        } else if let Some(best_combo) = best_matching_combo(&st.variant_combos, active_variants) {
            matched.push((best_combo.len(), Some(best_combo), st));
        }
    }
    matched.sort_by_key(|(spec, _, _)| *spec);
    for (_spec, combo, st) in matched {
        apply_style_block_with_provenance(
            graph,
            file,
            st,
            combo.as_deref(),
            bindings,
            out,
            resolved_tokens,
            &mut BTreeSet::new(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_external_overrides(
    graph: &PcGraph,
    file: &str,
    overrides: &[OverrideNode],
    cur_path: &[String],
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    args: &mut BTreeMap<String, EvaluatedValue>,
    styles: &mut BTreeMap<String, EvaluatedValue>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) -> Option<EvaluatedValue> {
    if cur_path.is_empty() {
        return None;
    }
    let mut text_override: Option<EvaluatedValue> = None;
    for ov in overrides {
        if ov.path != cur_path {
            continue;
        }
        for (k, raw) in &ov.attrs {
            let (val, tok_ref, prop_ref, _) =
                eval_expr_with_meta(graph, file, raw, bindings, resolved_tokens);
            args.insert(
                k.clone(),
                EvaluatedValue {
                    value: val,
                    origin: PropertyOrigin::Override {
                        path: ov.path.clone(),
                        override_id: ov.id.clone(),
                    },
                    token_ref: tok_ref,
                    prop_ref,
                },
            );
        }
        for st in &ov.styles {
            if st.variant_combos.is_empty()
                || best_matching_combo(&st.variant_combos, active_variants).is_some()
            {
                for decl in &st.declarations {
                    let (val, tok_ref, prop_ref, _) =
                        eval_expr_with_meta(graph, file, &decl.value, bindings, resolved_tokens);
                    styles.insert(
                        decl.name.clone(),
                        EvaluatedValue {
                            value: val,
                            origin: PropertyOrigin::Override {
                                path: ov.path.clone(),
                                override_id: ov.id.clone(),
                            },
                            token_ref: tok_ref,
                            prop_ref,
                        },
                    );
                }
            }
        }
        if let Some(ref txt) = ov.text {
            let (val, tok_ref, prop_ref, _) =
                eval_expr_with_meta(graph, file, txt, bindings, resolved_tokens);
            text_override = Some(EvaluatedValue {
                value: val,
                origin: PropertyOrigin::Override {
                    path: ov.path.clone(),
                    override_id: ov.id.clone(),
                },
                token_ref: tok_ref,
                prop_ref,
            });
        }
    }
    text_override
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;
    use crate::tree::project_layer_tree;

    #[test]
    fn inspects_instance_per_instance_variants_and_merged_root_styles() {
        let src = r#"
target html

public component Pill {
  variant active
  variant size = sm | lg
  render button root {
    style {
      padding: 6px
      background: #222
    }
    style variant active {
      background: #4f46e5
    }
    style variant lg {
      padding: 14px
    }
    slot label {
      text "Default"
    }
  }
}

public component Demo {
  render div host {
    Pill offPill {
      text "Off"
    }
    Pill onPill(active: true, size: "lg") {
      style {
        borderRadius: 99px
      }
      insert label {
        text "Active!"
      }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("demo.pc", src);
        let graph = PcGraph::load("demo.pc", &loader).expect("graph loads");
        let tree = project_layer_tree(&graph);
        let demo = &tree.nodes[1];
        let off_pill = &demo.children[0];
        let on_pill = &demo.children[1];

        let off_insp = inspect_node(&graph, &off_pill.virt_id, &BTreeSet::new()).unwrap();
        assert_eq!(off_insp.kind, PcLayerKind::Instance);
        assert_eq!(off_insp.styles["background"].value, serde_json::json!("#222"));
        assert_eq!(off_insp.styles["padding"].value, serde_json::json!(6));

        let on_insp = inspect_node(&graph, &on_pill.virt_id, &BTreeSet::new()).unwrap();
        assert_eq!(on_insp.kind, PcLayerKind::Instance);
        assert!(on_insp.active_variants.contains(&"active".to_string()));
        assert!(on_insp.active_variants.contains(&"lg".to_string()));
        assert_eq!(on_insp.styles["background"].value, serde_json::json!("#4f46e5"));
        assert_eq!(on_insp.styles["padding"].value, serde_json::json!(14));
        assert_eq!(on_insp.styles["borderRadius"].value, serde_json::json!(99));

        // Inspect unfilled fallback slot on offPill (`label`) and its fallback text child!
        let off_label_slot = off_pill
            .children
            .iter()
            .find(|c| c.slot_name.as_deref() == Some("label"))
            .unwrap();
        let slot_insp = inspect_node(&graph, &off_label_slot.virt_id, &BTreeSet::new()).unwrap();
        assert_eq!(slot_insp.kind, PcLayerKind::Insert);
        assert!(slot_insp.is_read_only);
        let sinfo = slot_insp.slot_info.as_ref().unwrap();
        assert_eq!(sinfo.state, SlotState::Fallback);
        assert!(sinfo.can_override_in_instance);
        assert!(!sinfo.can_clear_slot);

        let fb_text = &off_label_slot.children[0];
        let fb_insp = inspect_node(&graph, &fb_text.virt_id, &BTreeSet::new()).unwrap();
        assert_eq!(fb_insp.kind, PcLayerKind::Text);
        assert!(fb_insp.is_read_only);
        assert!(fb_insp.is_fallback_preview);
        assert_eq!(fb_insp.text.unwrap().value, serde_json::json!("Default"));
        assert!(fb_insp.slot_info.as_ref().unwrap().can_override_in_instance);

        // Inspect filled slot + caller-inserted text on onPill!
        let on_label_slot = on_pill
            .children
            .iter()
            .find(|c| c.slot_name.as_deref() == Some("label"))
            .unwrap();
        let filled_slot_insp =
            inspect_node(&graph, &on_label_slot.virt_id, &BTreeSet::new()).unwrap();
        assert!(!filled_slot_insp.is_read_only);
        assert_eq!(
            filled_slot_insp.slot_info.as_ref().unwrap().state,
            SlotState::Filled
        );
        assert!(filled_slot_insp.slot_info.as_ref().unwrap().can_clear_slot);

        let caller_text = &on_label_slot.children[0];
        let caller_text_insp =
            inspect_node(&graph, &caller_text.virt_id, &BTreeSet::new()).unwrap();
        assert_eq!(caller_text_insp.kind, PcLayerKind::Text);
        assert!(!caller_text_insp.is_read_only);
        assert!(!caller_text_insp.is_fallback_preview);
        assert_eq!(
            caller_text_insp.text.unwrap().value,
            serde_json::json!("Active!")
        );
    }

    #[test]
    fn inspects_frame_index_shorthand_and_component_root() {
        let src = r#"
target html

public component Card {
  render div cardRoot {
    style { display: flex }
    text "Hello"
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("card.pc", src);
        let graph = PcGraph::load("card.pc", &loader).unwrap();
        let insp = inspect_node(&graph, "frame:0", &BTreeSet::new()).unwrap();
        assert_eq!(insp.kind, PcLayerKind::Component);
        assert_eq!(insp.name.as_deref(), Some("Card"));
        assert_eq!(insp.styles["display"].value, serde_json::json!("flex"));
    }
}
