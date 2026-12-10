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
    apply_derived_variants_from_bindings, apply_style_block_with_provenance, best_matching_combo,
    build_prop_bindings, eval_expr_with_meta, substitute_expr, EvaluatedValue, PropBinding,
    PropertyOrigin,
};
use crate::expand::{
    collect_declared_slots, make_virt_id, partition_instance_slots, resolve_instance_component,
    CycleStack, SlotFillWarning, SlotState,
};
use crate::schema::{validate_graph, Diagnostic, TargetSchema, TargetSchemaRegistry};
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

/// Available `mode:` option backed by a `public variant` with at least one `token variant` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableModeOption {
    /// Paperclip reference path valid in the inspected node's file (e.g. `"t.block"`, `"t.dark"`).
    pub ref_path: String,
    /// Unqualified variant identifier (e.g. `"block"`, `"dark"`).
    pub name: String,
    /// Human-readable display label (e.g. `"Block"`, `"Dark"`).
    pub label: String,
    /// Defining token/document file path.
    pub file: String,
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
    /// Shared `public type ...Props` contract implemented by this component (when inspecting a component root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implements_contract: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_info: Option<InspectedSlotInfo>,
    /// Active frame/element modes declared via `mode: t.block` or `mode: [t.dark, t.block]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<String>,
    /// All `public variant`s backed by `token variant` blocks reachable from this file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub available_modes: Vec<AvailableModeOption>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, EvaluatedValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<String, EvaluatedValue>,
    /// Evaluated element-local pseudo-element / pseudo-class styles (e.g. `":hover"`, `"::placeholder"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pseudo_styles: BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    /// Evaluated explicit `style global "<target>"` rules on this node (e.g. `"h1, h2"` on HTML, `"Button"` on SwiftUI).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub global_styles: BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    /// Ordered list of active `style extends <mixin>` names declared directly on this node
    /// (preserving non-typography mixins when switching or detaching a Text Style).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_extends: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<EvaluatedValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_variants: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_tokens: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<SlotFillWarning>,
    /// Graph/validator diagnostics scoped strictly to this node's own source lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone)]
struct ScopeCtx<'a> {
    file: &'a str,
    registry: Option<&'a TargetSchemaRegistry>,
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
    inspect_node_with_registry(graph, virt_id, global_active_variants, None)
}

/// Inspect a single node with an optional [`TargetSchemaRegistry`] for full target-specific
/// diagnostic validation (e.g. HTML + Dotwork target schemas). When `registry` is `None`,
/// graph-level diagnostics (unresolved tokens, unknown slots/overrides/variants/components)
/// still run via a permissive per-target schema.
pub fn inspect_node_with_registry(
    graph: &PcGraph,
    virt_id: &str,
    global_active_variants: &BTreeSet<String>,
    registry: Option<&TargetSchemaRegistry>,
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
        let mut comp_variants = global_active_variants.clone();
        if let Some((_, _, fw, fh)) = comp.doc.as_ref().and_then(|d| d.frame_bounds()) {
            apply_viewport_variants(graph, Some(comp), fw, fh, &mut comp_variants);
        }
        apply_derived_variants_from_bindings(
            graph,
            &graph.entry,
            comp,
            &bindings,
            &mut comp_variants,
        );
        let ctx = ScopeCtx {
            file: &graph.entry,
            registry,
            instance_stack: Vec::new(),
            active_variants: comp_variants,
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
            let impl_contract = comp.implements.as_ref().map(|r| r.segments.join("."));
            if let Some(ref root) = comp.render {
                let mut root_ctx = ctx.clone();
                apply_element_mode_variants(graph, &graph.entry, root, &mut root_ctx.active_variants);
                let mut node = eval_single_element(graph, root, &root_ctx, PcLayerKind::Component);
                node.virt_id = comp_virt;
                node.name = Some(comp.name.clone());
                node.implements_contract = impl_contract;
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
                implements_contract: impl_contract,
                slot_info: None,
                modes: Vec::new(),
                available_modes: collect_available_modes(graph, &graph.entry),
                args: BTreeMap::new(),
                styles: BTreeMap::new(),
                pseudo_styles: BTreeMap::new(),
                global_styles: BTreeMap::new(),
                style_extends: Vec::new(),
                text: None,
                active_variants: global_active_variants.iter().cloned().collect(),
                resolved_tokens: BTreeMap::new(),
                warnings: Vec::new(),
                diagnostics: Vec::new(),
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
            registry,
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

fn eval_viewport_cmp(lhs: f64, op: &str, rhs: f64) -> bool {
    match op {
        "<" => lhs < rhs,
        "<=" => lhs <= rhs,
        ">" => lhs > rhs,
        ">=" => lhs >= rhs,
        "==" => (lhs - rhs).abs() < 1e-6,
        "!=" => (lhs - rhs).abs() >= 1e-6,
        _ => false,
    }
}

fn eval_viewport_trigger_combos(combos: &[Vec<TriggerAtom>], width: f64, height: f64) -> bool {
    combos.iter().any(|group| {
        !group.is_empty()
            && group.iter().all(|atom| match crate::ast::parse_universal_query_atom(atom) {
                Some(crate::ast::UniversalQuery::ViewportWidth { op, value_px }) => {
                    eval_viewport_cmp(width, &op, value_px)
                }
                Some(crate::ast::UniversalQuery::ViewportHeight { op, value_px }) => {
                    eval_viewport_cmp(height, &op, value_px)
                }
                Some(crate::ast::UniversalQuery::ViewportOrientation(o)) => {
                    if o == "landscape" {
                        width > height
                    } else {
                        height >= width
                    }
                }
                _ => false,
            })
    })
}

fn apply_viewport_variants(
    graph: &PcGraph,
    comp: Option<&ComponentDecl>,
    width: f64,
    height: f64,
    active_variants: &mut BTreeSet<String>,
) {
    for (file, doc) in &graph.documents {
        for dv in &doc.variants {
            if !dv.triggers.is_empty() && eval_viewport_trigger_combos(&dv.triggers, width, height) {
                let canonical = graph.canonical_doc_variant_id(file, &[], &dv.name);
                active_variants.insert(canonical);
                active_variants.insert(dv.name.clone());
            }
        }
    }
    if let Some(c) = comp {
        for v in &c.variants {
            if let VariantKind::Boolean { name, triggers } = &v.kind {
                if !triggers.is_empty() && eval_viewport_trigger_combos(triggers, width, height) {
                    active_variants.insert(name.clone());
                }
            }
        }
    }
}

fn apply_element_mode_variants(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    active_variants: &mut BTreeSet<String>,
) {
    if let Some((_, mode_expr)) = el.args.iter().find(|(k, _)| k == "mode") {
        for res in graph.resolve_mode_arg(file, mode_expr) {
            if let Ok((canonical, raw_name)) = res {
                active_variants.insert(canonical);
                active_variants.insert(raw_name);
            }
        }
    }
}

fn extract_element_modes(el: &ElementNode) -> Vec<String> {
    let Some((_, mode_expr)) = el.args.iter().find(|(k, _)| k == "mode") else {
        return Vec::new();
    };
    fn push_expr(expr: &Expr, out: &mut Vec<String>) {
        match expr {
            Expr::List(items) => {
                for item in items {
                    push_expr(item, out);
                }
            }
            Expr::Var(path) | Expr::Reference(path) => {
                if !path.segments.is_empty() {
                    out.push(path.segments.join("."));
                }
            }
            Expr::Keyword(k) | Expr::Str(k) | Expr::Raw(k) => {
                let s = k.trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    push_expr(mode_expr, &mut out);
    out
}

fn format_mode_label(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (i, ch) in name.chars().enumerate() {
        if i == 0 {
            for uc in ch.to_uppercase() {
                out.push(uc);
            }
        } else if ch.is_uppercase() {
            out.push(' ');
            out.push(ch);
        } else {
            out.push(ch);
        }
    }
    out
}

fn collect_available_modes(graph: &PcGraph, file: &str) -> Vec<AvailableModeOption> {
    let mut token_backed: BTreeSet<(String, String)> = BTreeSet::new();
    for (owner_file, tv) in graph.collect_all_token_variants() {
        for combo in &tv.variant_combos {
            for vpath in combo {
                if let Some(last) = vpath.segments.last() {
                    token_backed.insert((owner_file.clone(), last.clone()));
                }
            }
        }
    }
    let mut out = Vec::new();
    for (ref_path, owner_file, dv) in graph.collect_graph_doc_variants(file) {
        if dv.is_exclusive() {
            for st in &dv.states {
                let state_ref = format!("{ref_path}.{st}");
                let canonical = graph.canonical_doc_variant_state_id(&owner_file, &[], &dv.name, st);
                out.push(AvailableModeOption {
                    ref_path: state_ref,
                    name: canonical,
                    label: format!("{}: {}", format_mode_label(&dv.name), format_mode_label(st)),
                    file: owner_file.clone(),
                });
            }
            continue;
        }
        if !dv.triggers.is_empty() {
            continue;
        }
        let is_backed = token_backed.contains(&(owner_file.clone(), dv.name.clone()));
        // Legacy fallback for flat boolean sibling variants (e.g. `pageCoconut` / `accentCoconut`).
        let file_has_token_variants = token_backed.iter().any(|(f, _)| f == &owner_file);
        if is_backed || (file_has_token_variants && (dv.name.starts_with("page") || dv.name.starts_with("accent"))) {
            out.push(AvailableModeOption {
                ref_path,
                name: dv.name.clone(),
                label: format_mode_label(&dv.name),
                file: owner_file,
            });
        }
    }
    out
}

fn search_element(
    graph: &PcGraph,
    el: &ElementNode,
    ctx: &ScopeCtx<'_>,
    target_virt_id: &str,
    cycles: &mut CycleStack,
) -> Option<InspectedNode> {
    // Propagate typed `mode: t.block` / `mode: [t.dark, t.block]` into active variants for this
    // element and its entire subtree so Studio Inspector displays live remapped token values!
    let mut mode_ctx_owned: Option<ScopeCtx<'_>> = None;
    if el.args.iter().any(|(k, _)| k == "mode") {
        let mut next = ctx.clone();
        apply_element_mode_variants(graph, ctx.file, el, &mut next.active_variants);
        mode_ctx_owned = Some(next);
    }
    let ctx = mode_ctx_owned.as_ref().unwrap_or(ctx);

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
            build_instance_scope(graph, ctx, el, &target_file, target_comp);

        let inner_ctx = ScopeCtx {
            file: &target_file,
            registry: ctx.registry,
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
                    is_fallback_preview: ctx.is_fallback_preview,
                    owner_instance_virt_id: Some(el_virt.clone()),
                    owner_instance_source_id: Some(el.id.clone()),
                    component_ref: Some(target_comp.name.clone()),
                    component_file: Some(target_file.clone()),
                    implements_contract: None,
                    slot_info: Some(slot_info),
                    modes: Vec::new(),
                    available_modes: Vec::new(),
                    args: BTreeMap::new(),
                    styles: BTreeMap::new(),
                    pseudo_styles: BTreeMap::new(),
                    global_styles: BTreeMap::new(),
                    style_extends: Vec::new(),
                    text: None,
                    active_variants: inst_variants.iter().cloned().collect(),
                    resolved_tokens: BTreeMap::new(),
                    warnings: slot_warnings,
                    diagnostics: Vec::new(),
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
                            implements_contract: None,
                            slot_info: None,
                            modes: Vec::new(),
                            available_modes: Vec::new(),
                            args: BTreeMap::new(),
                            styles: BTreeMap::new(),
                            pseudo_styles: BTreeMap::new(),
                            global_styles: BTreeMap::new(),
                            style_extends: Vec::new(),
                            text: None,
                            active_variants: ctx.active_variants.iter().cloned().collect(),
                            resolved_tokens: BTreeMap::new(),
                            warnings: partition
                                .warnings
                                .iter()
                                .filter(|w| matches!(w, SlotFillWarning::UnknownSlot { insert_id, .. } if insert_id == id))
                                .cloned()
                                .collect(),
                            diagnostics: Vec::new(),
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
            span,
            ..
        } => {
            let text_virt = make_virt_id(id, &ctx.instance_stack);
            if text_virt == target_virt_id {
                return Some(eval_text_node(
                    graph,
                    id,
                    name,
                    value,
                    styles,
                    span,
                    ctx,
                    text_virt,
                ));
            }
            None
        }
        ChildNode::Slot {
            id,
            name,
            styles: slot_styles,
            children,
            span,
        } => {
            let slot_virt = make_virt_id(id, &ctx.instance_stack);
            if slot_virt == target_virt_id {
                let mut resolved_tokens = BTreeMap::new();
                let mut styles = BTreeMap::new();
                let mut pseudo_styles = BTreeMap::new();
                let mut global_styles = BTreeMap::new();
                eval_element_styles(
                    graph,
                    ctx.file,
                    slot_styles,
                    &ctx.active_variants,
                    &ctx.bindings,
                    &mut styles,
                    &mut resolved_tokens,
                );
                eval_pseudo_styles(
                    graph,
                    ctx.file,
                    slot_styles,
                    &ctx.active_variants,
                    &ctx.bindings,
                    &mut pseudo_styles,
                    &mut resolved_tokens,
                );
                eval_global_styles(
                    graph,
                    ctx.file,
                    slot_styles,
                    &ctx.active_variants,
                    &ctx.bindings,
                    &mut global_styles,
                    &mut resolved_tokens,
                );
                let style_extends =
                    collect_active_style_extends(slot_styles, &ctx.active_variants);
                let lines = collect_element_lines(span, slot_styles);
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
                    implements_contract: None,
                    slot_info: ctx.enclosing_slot_info.clone(),
                    modes: Vec::new(),
                    available_modes: Vec::new(),
                    args: BTreeMap::new(),
                    styles,
                    pseudo_styles,
                    global_styles,
                    style_extends,
                    text: None,
                    active_variants: ctx.active_variants.iter().cloned().collect(),
                    resolved_tokens,
                    warnings: Vec::new(),
                    diagnostics: collect_node_diagnostics(graph, ctx.file, &lines, ctx.registry),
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
            span,
            ..
        } => {
            let ins_virt = make_virt_id(id, &ctx.instance_stack);
            if ins_virt == target_virt_id {
                let mut lines = BTreeSet::new();
                if span.line > 0 {
                    lines.insert(span.line);
                }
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
                    implements_contract: None,
                    slot_info: ctx.enclosing_slot_info.clone(),
                    modes: Vec::new(),
                    available_modes: Vec::new(),
                    args: BTreeMap::new(),
                    styles: BTreeMap::new(),
                    pseudo_styles: BTreeMap::new(),
                    global_styles: BTreeMap::new(),
                    style_extends: Vec::new(),
                    text: None,
                    active_variants: ctx.active_variants.iter().cloned().collect(),
                    resolved_tokens: BTreeMap::new(),
                    warnings: Vec::new(),
                    diagnostics: collect_node_diagnostics(graph, ctx.file, &lines, ctx.registry),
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
    target_file: &str,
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
                if crate::typecheck::is_prop_derived_variant(target_comp, v) {
                    continue;
                }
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

    // Apply any caller `override <instanceName> { variant foo }` variant overrides targeting this instance
    let mut inst_cur_path = caller_ctx.name_path.clone();
    if let Some(ref n) = instance.name {
        inst_cur_path.push(n.clone());
    }
    for ov in &caller_ctx.overrides {
        if crate::eval::override_path_matches(&ov.path, &inst_cur_path) {
            for vname in &ov.variants {
                // If `vname` belongs to an exclusive variant group on `target_comp`, clear sibling states first
                for v in &target_comp.variants {
                    if let VariantKind::Exclusive { states, .. } = &v.kind {
                        if states.iter().any(|s| s == vname) {
                            for other in states {
                                inst_variants.remove(other);
                            }
                        }
                    }
                }
                inst_variants.insert(vname.clone());
            }
        }
    }

    apply_derived_variants_from_bindings(
        graph,
        target_file,
        target_comp,
        &inst_bindings,
        &mut inst_variants,
    );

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
        build_instance_scope(graph, caller_ctx, instance, target_file, target_comp);
    let mut resolved_tokens = BTreeMap::new();
    let mut styles = BTreeMap::new();
    let mut pseudo_styles = BTreeMap::new();
    let mut global_styles = BTreeMap::new();

    // 1. Defining component's root styles under per-instance variants + prop bindings,
    //    explicitly tagged as `InheritedComponentStyle` so Studio never treats them as removable local decls!
    if let Some(ref def_root) = target_comp.render {
        let mut comp_root_styles = BTreeMap::new();
        eval_element_styles(
            graph,
            target_file,
            &def_root.styles,
            &inst_variants,
            &inst_bindings,
            &mut comp_root_styles,
            &mut resolved_tokens,
        );
        tag_inherited_component_styles(&mut comp_root_styles, &target_comp.name);
        styles.extend(comp_root_styles);

        let mut comp_root_pseudo = BTreeMap::new();
        eval_pseudo_styles(
            graph,
            target_file,
            &def_root.styles,
            &inst_variants,
            &inst_bindings,
            &mut comp_root_pseudo,
            &mut resolved_tokens,
        );
        for decls in comp_root_pseudo.values_mut() {
            tag_inherited_component_styles(decls, &target_comp.name);
        }
        pseudo_styles = comp_root_pseudo;

        let mut comp_root_global = BTreeMap::new();
        eval_global_styles(
            graph,
            target_file,
            &def_root.styles,
            &inst_variants,
            &inst_bindings,
            &mut comp_root_global,
            &mut resolved_tokens,
        );
        for decls in comp_root_global.values_mut() {
            tag_inherited_component_styles(decls, &target_comp.name);
        }
        global_styles = comp_root_global;
    }

    // 2. Instance's own `style {}` block layered on top (caller scope — local & removable!)
    eval_element_styles(
        graph,
        caller_ctx.file,
        &instance.styles,
        &caller_ctx.active_variants,
        &caller_ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );
    eval_pseudo_styles(
        graph,
        caller_ctx.file,
        &instance.styles,
        &caller_ctx.active_variants,
        &caller_ctx.bindings,
        &mut pseudo_styles,
        &mut resolved_tokens,
    );
    eval_global_styles(
        graph,
        caller_ctx.file,
        &instance.styles,
        &caller_ctx.active_variants,
        &caller_ctx.bindings,
        &mut global_styles,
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
    let style_extends = collect_active_style_extends(&instance.styles, &caller_ctx.active_variants);
    let node_lines = collect_element_lines(&instance.span, &instance.styles);
    let diagnostics = collect_node_diagnostics(graph, caller_ctx.file, &node_lines, caller_ctx.registry);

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
        implements_contract: target_comp.implements.as_ref().map(|r| r.segments.join(".")),
        slot_info: caller_ctx.enclosing_slot_info.clone(),
        modes: extract_element_modes(instance),
        available_modes: collect_available_modes(graph, caller_ctx.file),
        args,
        styles,
        pseudo_styles,
        global_styles,
        style_extends,
        text: text_override,
        active_variants: inst_variants.into_iter().collect(),
        resolved_tokens,
        warnings: partition.warnings,
        diagnostics,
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
    let mut pseudo_styles = BTreeMap::new();
    let mut global_styles = BTreeMap::new();
    eval_element_styles(
        graph,
        ctx.file,
        &el.styles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );
    eval_pseudo_styles(
        graph,
        ctx.file,
        &el.styles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut pseudo_styles,
        &mut resolved_tokens,
    );
    eval_global_styles(
        graph,
        ctx.file,
        &el.styles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut global_styles,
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
    let style_extends = collect_active_style_extends(&el.styles, &ctx.active_variants);
    let node_lines = collect_element_lines(&el.span, &el.styles);
    let diagnostics = collect_node_diagnostics(graph, ctx.file, &node_lines, ctx.registry);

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
        implements_contract: None,
        slot_info: ctx.enclosing_slot_info.clone(),
        modes: extract_element_modes(el),
        available_modes: collect_available_modes(graph, ctx.file),
        args,
        styles,
        pseudo_styles,
        global_styles,
        style_extends,
        text: text_override,
        active_variants: ctx.active_variants.iter().cloned().collect(),
        resolved_tokens,
        warnings: Vec::new(),
        diagnostics,
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_text_node(
    graph: &PcGraph,
    id: &str,
    name: &Option<String>,
    value: &Expr,
    tstyles: &[StyleBlock],
    span: &Span,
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
    let mut pseudo_styles = BTreeMap::new();
    let mut global_styles = BTreeMap::new();
    eval_element_styles(
        graph,
        ctx.file,
        tstyles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );
    eval_pseudo_styles(
        graph,
        ctx.file,
        tstyles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut pseudo_styles,
        &mut resolved_tokens,
    );
    eval_global_styles(
        graph,
        ctx.file,
        tstyles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut global_styles,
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
    let style_extends = collect_active_style_extends(tstyles, &ctx.active_variants);
    let node_lines = collect_element_lines(span, tstyles);
    let diagnostics = collect_node_diagnostics(graph, ctx.file, &node_lines, ctx.registry);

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
        implements_contract: None,
        slot_info: ctx.enclosing_slot_info.clone(),
        modes: Vec::new(),
        available_modes: Vec::new(),
        args,
        styles,
        pseudo_styles,
        global_styles,
        style_extends,
        text: text_override.or(Some(EvaluatedValue {
            value: val,
            origin,
            token_ref: tok_ref,
            prop_ref,
        })),
        active_variants: ctx.active_variants.iter().cloned().collect(),
        resolved_tokens,
        warnings: Vec::new(),
        diagnostics,
    }
}

fn collect_active_style_extends(
    styles: &[StyleBlock],
    active_variants: &BTreeSet<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for sb in styles {
        if sb.pseudo.is_some() || sb.global_target.is_some() {
            continue;
        }
        let matches_active = sb.variant_combos.is_empty()
            || sb
                .variant_combos
                .iter()
                .any(|combo| combo.iter().all(|v| active_variants.contains(v)));
        if !matches_active {
            continue;
        }
        for ext in &sb.extends {
            let disp = ext.display();
            if !out.contains(&disp) {
                out.push(disp);
            }
        }
    }
    out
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
        if st.pseudo.is_some() || st.global_target.is_some() {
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
            active_variants,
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
        if !crate::eval::override_path_matches(&ov.path, cur_path) {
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

/// Tag styles originating from the defining component's `render` root as
/// `InheritedComponentStyle` so Studio displays them as inherited and non-removable on instances.
fn tag_inherited_component_styles(
    decls: &mut BTreeMap<String, EvaluatedValue>,
    component_name: &str,
) {
    for ev in decls.values_mut() {
        ev.origin = match &ev.origin {
            PropertyOrigin::BaseStyle { style_id }
            | PropertyOrigin::VariantStyle { style_id, .. } => {
                PropertyOrigin::InheritedComponentStyle {
                    component: component_name.to_string(),
                    style_id: style_id.clone(),
                }
            }
            PropertyOrigin::Mixin { mixin_path } => PropertyOrigin::InheritedComponentStyle {
                component: component_name.to_string(),
                style_id: format!("mixin:{mixin_path}"),
            },
            other => other.clone(),
        };
    }
}

/// Evaluate self-targeting pseudo-element / pseudo-class style blocks (`style ":hover"`,
/// `style "::placeholder"`, etc.) under the current active variants and prop bindings.
#[allow(clippy::too_many_arguments)]
fn eval_pseudo_styles(
    graph: &PcGraph,
    file: &str,
    raw_styles: &[StyleBlock],
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    out: &mut BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) {
    type PseudoStyleEntry<'a> = (usize, Option<Vec<String>>, &'a StyleBlock);
    let mut by_pseudo: BTreeMap<String, Vec<PseudoStyleEntry<'_>>> = BTreeMap::new();
    for st in raw_styles {
        if st.global_target.is_some() {
            continue;
        }
        let Some(ref pseudo) = st.pseudo else {
            continue;
        };
        if st.variant_combos.is_empty() {
            by_pseudo
                .entry(pseudo.clone())
                .or_default()
                .push((0, None, st));
        } else if let Some(best_combo) = best_matching_combo(&st.variant_combos, active_variants) {
            by_pseudo
                .entry(pseudo.clone())
                .or_default()
                .push((best_combo.len(), Some(best_combo), st));
        }
    }
    for (pseudo, mut matched) in by_pseudo {
        matched.sort_by_key(|(spec, _, _)| *spec);
        let entry = out.entry(pseudo.clone()).or_default();
        for (_spec, combo, st) in matched {
            apply_style_block_with_provenance(
                graph,
                file,
                st,
                combo.as_deref(),
                active_variants,
                bindings,
                entry,
                resolved_tokens,
                &mut BTreeSet::new(),
            );
        }
        if entry.is_empty() {
            out.remove(&pseudo);
        }
    }
}

/// Evaluate explicit `style global "<target>"` blocks under the current active variants and prop bindings.
#[allow(clippy::too_many_arguments)]
fn eval_global_styles(
    graph: &PcGraph,
    file: &str,
    raw_styles: &[StyleBlock],
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    out: &mut BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) {
    type GlobalStyleEntry<'a> = (usize, Option<Vec<String>>, &'a StyleBlock);
    let mut by_target: BTreeMap<String, Vec<GlobalStyleEntry<'_>>> = BTreeMap::new();
    for st in raw_styles {
        let Some(ref gt) = st.global_target else {
            continue;
        };
        if st.variant_combos.is_empty() {
            by_target.entry(gt.clone()).or_default().push((0, None, st));
        } else if let Some(best_combo) = best_matching_combo(&st.variant_combos, active_variants) {
            by_target
                .entry(gt.clone())
                .or_default()
                .push((best_combo.len(), Some(best_combo), st));
        }
    }
    for (target, mut matched) in by_target {
        matched.sort_by_key(|(spec, _, _)| *spec);
        let entry = out.entry(target.clone()).or_default();
        for (_spec, combo, st) in matched {
            apply_style_block_with_provenance(
                graph,
                file,
                st,
                combo.as_deref(),
                active_variants,
                bindings,
                entry,
                resolved_tokens,
                &mut BTreeSet::new(),
            );
        }
        if entry.is_empty() {
            out.remove(&target);
        }
    }
}

/// Evaluated inspection snapshot for a named top-level `style` / `public style` block,
/// including its 1-level nested `style variant ...`, `style "::..."`, and `style global "..."` states.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedStyleMixin {
    pub id: String,
    pub name: String,
    pub is_public: bool,
    pub source_file: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extends: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<String, EvaluatedValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pseudo_styles: BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub global_styles: BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nested_variants: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_tokens: BTreeMap<String, Value>,
}

/// Inspect a top-level named `style` / `public style` block under `active_variants`.
pub fn inspect_style_mixin(
    graph: &PcGraph,
    file: &str,
    mixin_name: &str,
    active_variants: &BTreeSet<String>,
) -> Option<InspectedStyleMixin> {
    let doc = graph.documents.get(file)?;
    let st = doc
        .styles
        .iter()
        .find(|s| s.name.as_deref() == Some(mixin_name))?;
    let bindings = BTreeMap::new();
    let mut resolved_tokens = BTreeMap::new();
    let mut styles = BTreeMap::new();
    let mut pseudo_styles = BTreeMap::new();
    let mut global_styles = BTreeMap::new();

    apply_style_block_with_provenance(
        graph,
        file,
        st,
        None,
        active_variants,
        &bindings,
        &mut styles,
        &mut resolved_tokens,
        &mut BTreeSet::new(),
    );
    eval_element_styles(
        graph,
        file,
        &st.nested_styles,
        active_variants,
        &bindings,
        &mut styles,
        &mut resolved_tokens,
    );
    eval_pseudo_styles(
        graph,
        file,
        &st.nested_styles,
        active_variants,
        &bindings,
        &mut pseudo_styles,
        &mut resolved_tokens,
    );
    eval_global_styles(
        graph,
        file,
        &st.nested_styles,
        active_variants,
        &bindings,
        &mut global_styles,
        &mut resolved_tokens,
    );

    let mut nested_variants = Vec::new();
    for ns in &st.nested_styles {
        if ns.pseudo.is_none() && ns.global_target.is_none() {
            for combo in &ns.variant_combos {
                if !nested_variants.contains(combo) {
                    nested_variants.push(combo.clone());
                }
            }
        }
    }

    Some(InspectedStyleMixin {
        id: st.id.clone(),
        name: mixin_name.to_string(),
        is_public: st.is_public,
        source_file: file.to_string(),
        extends: st.extends.iter().map(|p| p.display()).collect(),
        styles,
        pseudo_styles,
        global_styles,
        nested_variants,
        resolved_tokens,
    })
}

/// Collect exact 1-based source line numbers belonging directly to a node (its own tag/text span
/// plus its own `style {}` blocks and declarations — never child elements) for precise diagnostic scoping.
fn collect_element_lines(span: &Span, styles: &[StyleBlock]) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    if span.line > 0 {
        lines.insert(span.line);
    }
    for st in styles {
        if st.span.line > 0 {
            lines.insert(st.span.line);
        }
        for d in &st.declarations {
            if d.span.line > 0 {
                lines.insert(d.span.line);
            }
        }
    }
    lines
}

/// Build a permissive fallback registry for every target present in `graph` so graph-level
/// rules (unresolved tokens, unknown slots/overrides/components/variants) run even when no
/// external target schema adapter is supplied.
fn build_permissive_registry(graph: &PcGraph) -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::new();
    for doc in graph.documents.values() {
        if let Some(ref target) = doc.target {
            if reg.get(target).is_none() {
                reg.register(TargetSchema {
                    id: target.clone(),
                    label: target.clone(),
                    description: String::new(),
                    allow_unknown_elements: true,
                    supports_child_mounts: true,
                    elements: Vec::new(),
                    triggers: Vec::new(),
                    reserved_props: Vec::new(),
                    ..Default::default()
                });
            }
        }
    }
    reg
}

/// Collect graph validation diagnostics scoped strictly to `file` and `lines`.
fn collect_node_diagnostics(
    graph: &PcGraph,
    file: &str,
    lines: &BTreeSet<usize>,
    registry: Option<&TargetSchemaRegistry>,
) -> Vec<Diagnostic> {
    if lines.is_empty() {
        return Vec::new();
    }
    let fallback;
    let reg = match registry {
        Some(r) => r,
        None => {
            fallback = build_permissive_registry(graph);
            &fallback
        }
    };
    validate_graph(graph, reg)
        .into_iter()
        .filter(|d| d.file == file && lines.contains(&d.line))
        .collect()
}

/// Materialize a declared slot's fallback children for Copy-on-Write insertion (`OverrideSlot`)
/// into `caller_file` on `inst_el`:
/// - Substitutes component prop references (`prop` defaults and `inst_el.args`) so no unbound
///   component-local prop identifiers leak into the caller document,
/// - Rewrites cross-file `var(...)` token references to the caller's import alias when imported,
///   or inlines the resolved literal value when the token's file isn't imported by `caller_file`,
/// - Rewrites cross-file component tags & `style extends` mixins to caller-visible namespaces
///   (flattening unreachable cross-file mixins into explicit declarations),
/// - Clears AST `id`s and spans so the parser/mutator stamps clean canonical caller-file IDs.
pub fn materialize_slot_fallback(
    graph: &PcGraph,
    caller_file: &str,
    inst_el: &ElementNode,
    def_file: &str,
    def_comp: &ComponentDecl,
    slot_name: &str,
) -> Result<Vec<ChildNode>, String> {
    let declared = collect_declared_slots(def_comp);
    let slot_decl = declared
        .into_iter()
        .find(|s| s.name == slot_name)
        .ok_or_else(|| format!("component `{}` has no slot `{slot_name}`", def_comp.name))?;

    let mut inst_args = BTreeMap::new();
    for (k, v) in &inst_el.args {
        inst_args.insert(k.clone(), v.clone());
    }
    let bindings = build_prop_bindings(def_comp, &inst_args);

    Ok(slot_decl
        .fallback_children
        .iter()
        .map(|ch| materialize_child(graph, caller_file, def_file, ch, &bindings))
        .collect())
}

fn find_caller_import_alias(graph: &PcGraph, caller_file: &str, target_file: &str) -> Option<String> {
    let caller_doc = graph.documents.get(caller_file)?;
    for imp in &caller_doc.imports {
        if let Some((resolved_file, _)) = graph.resolve_import_doc(caller_file, &imp.namespace) {
            if resolved_file == target_file {
                return Some(imp.namespace.clone());
            }
        }
    }
    None
}

fn substitute_props_only(
    expr: &Expr,
    bindings: &BTreeMap<String, PropBinding>,
    depth: usize,
) -> Expr {
    if depth > 16 {
        return expr.clone();
    }
    match expr {
        Expr::Reference(path) => {
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                substitute_props_only(&pb.expr, bindings, depth + 1)
            } else {
                expr.clone()
            }
        }
        Expr::Var(path) => {
            // Only substitute if it matches a component prop binding; preserve token `var(...)` intact!
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                substitute_props_only(&pb.expr, bindings, depth + 1)
            } else {
                expr.clone()
            }
        }
        Expr::Keyword(word) => {
            let key = word.strip_prefix('$').unwrap_or(word);
            if let Some(pb) = bindings.get(key) {
                substitute_props_only(&pb.expr, bindings, depth + 1)
            } else {
                expr.clone()
            }
        }
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: substitute_props_only(&a.value, bindings, depth + 1),
                })
                .collect(),
        },
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| substitute_props_only(i, bindings, depth + 1))
                .collect(),
        ),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), substitute_props_only(v, bindings, depth + 1)))
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| substitute_props_only(i, bindings, depth + 1))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| substitute_props_only(i, bindings, depth + 1))
                .collect(),
        ),
        Expr::Range { min, max } => Expr::Range {
            min: Box::new(substitute_props_only(min, bindings, depth + 1)),
            max: Box::new(substitute_props_only(max, bindings, depth + 1)),
        },
        _ => expr.clone(),
    }
}

fn materialize_expr(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    expr: &Expr,
    bindings: &BTreeMap<String, PropBinding>,
) -> Expr {
    let substituted = substitute_props_only(expr, bindings, 0);
    if caller_file == def_file {
        return substituted;
    }
    rewrite_expr_for_caller(graph, caller_file, def_file, &substituted)
}

fn rewrite_expr_for_caller(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    expr: &Expr,
) -> Expr {
    match expr {
        Expr::Var(path) => {
            if let Some((owner_file, tok)) = graph.resolve_token(def_file, path) {
                if owner_file == caller_file {
                    // Strip leading import alias if `def_file` referenced `caller_file` via import
                    let local_segs = if path.segments.len() >= 2
                        && graph
                            .resolve_import_doc(def_file, &path.segments[0])
                            .is_some_and(|(f, _)| f == caller_file)
                    {
                        path.segments[1..].to_vec()
                    } else {
                        path.segments.clone()
                    };
                    return Expr::Var(RefPath {
                        segments: local_segs,
                    });
                }
                if let Some(caller_ns) = find_caller_import_alias(graph, caller_file, &owner_file) {
                    let inner_segs = if path.segments.len() >= 2
                        && graph
                            .resolve_import_doc(def_file, &path.segments[0])
                            .is_some_and(|(f, _)| f == owner_file)
                    {
                        path.segments[1..].to_vec()
                    } else {
                        path.segments.clone()
                    };
                    let mut out_segs = Vec::with_capacity(inner_segs.len() + 1);
                    out_segs.push(caller_ns);
                    out_segs.extend(inner_segs);
                    return Expr::Var(RefPath { segments: out_segs });
                }
                // Token owner file isn't imported by caller: inline its resolved value so we never emit a broken ref.
                return graph.resolve_expr(&owner_file, &tok.value);
            }
            expr.clone()
        }
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: rewrite_expr_for_caller(graph, caller_file, def_file, &a.value),
                })
                .collect(),
        },
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| rewrite_expr_for_caller(graph, caller_file, def_file, i))
                .collect(),
        ),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        rewrite_expr_for_caller(graph, caller_file, def_file, v),
                    )
                })
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| rewrite_expr_for_caller(graph, caller_file, def_file, i))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| rewrite_expr_for_caller(graph, caller_file, def_file, i))
                .collect(),
        ),
        Expr::Range { min, max } => Expr::Range {
            min: Box::new(rewrite_expr_for_caller(graph, caller_file, def_file, min)),
            max: Box::new(rewrite_expr_for_caller(graph, caller_file, def_file, max)),
        },
        _ => expr.clone(),
    }
}

fn materialize_style_block(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    st: &StyleBlock,
    bindings: &BTreeMap<String, PropBinding>,
) -> StyleBlock {
    let mut extends = Vec::new();
    let mut flattened_decls: Vec<Decl> = Vec::new();

    for ext in &st.extends {
        if caller_file == def_file {
            extends.push(ext.clone());
            continue;
        }
        if let Some((owner_file, mixin_block)) = graph.resolve_style_mixin(def_file, ext) {
            if owner_file == caller_file {
                let segs = if ext.segments.len() >= 2
                    && graph
                        .resolve_import_doc(def_file, &ext.segments[0])
                        .is_some_and(|(f, _)| f == caller_file)
                {
                    ext.segments[1..].to_vec()
                } else {
                    ext.segments.clone()
                };
                extends.push(RefPath { segments: segs });
            } else if let Some(caller_ns) =
                find_caller_import_alias(graph, caller_file, &owner_file)
            {
                let inner = if ext.segments.len() >= 2
                    && graph
                        .resolve_import_doc(def_file, &ext.segments[0])
                        .is_some_and(|(f, _)| f == owner_file)
                {
                    ext.segments[1..].to_vec()
                } else {
                    ext.segments.clone()
                };
                let mut segs = Vec::with_capacity(inner.len() + 1);
                segs.push(caller_ns);
                segs.extend(inner);
                extends.push(RefPath { segments: segs });
            } else {
                // Mixin owner isn't imported by caller: inline its declarations directly!
                for d in &mixin_block.declarations {
                    flattened_decls.push(Decl {
                        id: String::new(),
                        name: d.name.clone(),
                        value: materialize_expr(graph, caller_file, &owner_file, &d.value, bindings),
                        span: Span::default(),
                    });
                }
            }
        }
    }

    let mut declarations = flattened_decls;
    for d in &st.declarations {
        declarations.push(Decl {
            id: String::new(),
            name: d.name.clone(),
            value: materialize_expr(graph, caller_file, def_file, &d.value, bindings),
            span: Span::default(),
        });
    }

    StyleBlock {
        id: String::new(),
        is_public: false,
        name: st.name.clone(),
        variant_combos: st.variant_combos.clone(),
        pseudo: st.pseudo.clone(),
        global_target: st.global_target.clone(),
        extends,
        declarations,
        nested_styles: st
            .nested_styles
            .iter()
            .map(|n| materialize_style_block(graph, caller_file, def_file, n, bindings))
            .collect(),
        span: Span::default(),
    }
}

fn materialize_element(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    el: &ElementNode,
    bindings: &BTreeMap<String, PropBinding>,
) -> ElementNode {
    let mut namespace = el.namespace.clone();
    let mut tag = el.tag.clone();
    if caller_file != def_file {
        if let Some((comp_file, comp_decl)) = resolve_instance_component(graph, def_file, el) {
            if comp_file == caller_file {
                namespace = None;
                tag = comp_decl.name.clone();
            } else if let Some(caller_ns) = find_caller_import_alias(graph, caller_file, &comp_file)
            {
                namespace = Some(caller_ns);
                tag = comp_decl.name.clone();
            }
        }
    }

    ElementNode {
        id: String::new(),
        namespace,
        tag,
        name: el.name.clone(),
        extends: el.extends.clone(),
        args: el
            .args
            .iter()
            .map(|(k, v)| (k.clone(), materialize_expr(graph, caller_file, def_file, v, bindings)))
            .collect(),
        styles: el
            .styles
            .iter()
            .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
            .collect(),
        overrides: el
            .overrides
            .iter()
            .map(|ov| OverrideNode {
                id: String::new(),
                path: ov.path.clone(),
                attrs: ov
                    .attrs
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            materialize_expr(graph, caller_file, def_file, v, bindings),
                        )
                    })
                    .collect(),
                styles: ov
                    .styles
                    .iter()
                    .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
                    .collect(),
                variants: ov.variants.clone(),
                text: ov
                    .text
                    .as_ref()
                    .map(|t| materialize_expr(graph, caller_file, def_file, t, bindings)),
                span: Span::default(),
            })
            .collect(),
        children: el
            .children
            .iter()
            .map(|ch| materialize_child(graph, caller_file, def_file, ch, bindings))
            .collect(),
        doc: None,
        span: Span::default(),
    }
}

fn materialize_child(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    child: &ChildNode,
    bindings: &BTreeMap<String, PropBinding>,
) -> ChildNode {
    match child {
        ChildNode::Element(el) => {
            ChildNode::Element(materialize_element(graph, caller_file, def_file, el, bindings))
        }
        ChildNode::Text {
            name,
            value,
            styles,
            ..
        } => ChildNode::Text {
            id: String::new(),
            name: name.clone(),
            value: materialize_expr(graph, caller_file, def_file, value, bindings),
            styles: styles
                .iter()
                .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
                .collect(),
            span: Span::default(),
        },
        ChildNode::Slot {
            name,
            styles,
            children,
            ..
        } => ChildNode::Slot {
            id: String::new(),
            name: name.clone(),
            styles: styles
                .iter()
                .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
                .collect(),
            children: children
                .iter()
                .map(|ch| materialize_child(graph, caller_file, def_file, ch, bindings))
                .collect(),
            span: Span::default(),
        },
        ChildNode::Insert { name, children, .. } => ChildNode::Insert {
            id: String::new(),
            name: name.clone(),
            children: children
                .iter()
                .map(|ch| materialize_child(graph, caller_file, def_file, ch, bindings))
                .collect(),
            span: Span::default(),
        },
    }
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
        assert!(matches!(
            on_insp.styles["background"].origin,
            PropertyOrigin::InheritedComponentStyle { ref component, .. } if component == "Pill"
        ));
        assert_eq!(on_insp.styles["padding"].value, serde_json::json!(14));
        assert!(matches!(
            on_insp.styles["padding"].origin,
            PropertyOrigin::InheritedComponentStyle { ref component, .. } if component == "Pill"
        ));
        assert_eq!(on_insp.styles["borderRadius"].value, serde_json::json!(99));
        assert!(matches!(
            on_insp.styles["borderRadius"].origin,
            PropertyOrigin::BaseStyle { .. }
        ));
        // Wire JSON contract: struct-variant fields serialize in camelCase (`styleId`, not `style_id`)!
        let wire_json = serde_json::to_value(&on_insp).unwrap();
        assert!(wire_json["styles"]["background"]["origin"]["styleId"].is_string());
        assert!(wire_json["styles"]["background"]["origin"]["style_id"].is_null());
        assert_eq!(wire_json["styles"]["background"]["origin"]["component"], "Pill");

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

    #[test]
    fn inspects_pseudo_styles_and_node_scoped_diagnostics() {
        let src = r#"
target html

public component InputField {
  render div wrap {
    input field {
      style {
        color: #fff
      }
      style "::placeholder" {
        color: #888
      }
      style ":hover" {
        borderColor: #4f46e5
      }
    }
    div brokenSibling {
      style {
        background: var(doesNotExistToken)
      }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("input.pc", src);
        let graph = PcGraph::load("input.pc", &loader).unwrap();
        let tree = project_layer_tree(&graph);
        let wrap = &tree.nodes[0];
        let field = &wrap.children[0];
        let broken = &wrap.children[1];

        let field_insp = inspect_node(&graph, &field.virt_id, &BTreeSet::new()).unwrap();
        assert_eq!(
            field_insp.pseudo_styles["::placeholder"]["color"].value,
            serde_json::json!("#888")
        );
        assert_eq!(
            field_insp.pseudo_styles[":hover"]["borderColor"].value,
            serde_json::json!("#4f46e5")
        );
        assert!(
            field_insp.diagnostics.is_empty(),
            "healthy sibling must not receive diagnostics from brokenSibling: {:?}",
            field_insp.diagnostics
        );

        let broken_insp = inspect_node(&graph, &broken.virt_id, &BTreeSet::new()).unwrap();
        assert!(
            !broken_insp.diagnostics.is_empty(),
            "brokenSibling must surface its own unresolved token diagnostic"
        );
    }

    #[test]
    fn materialize_slot_fallback_substitutes_props_cross_file_tokens_and_components_and_roundtrips_undo() {
        use crate::mutate::{apply_mutation_with_inverse, MutationOp};
        use crate::serialize::serialize_document;

        let tokens_src = r#"
target html
public token accent #4f46e5
"#;
        let private_tokens_src = r#"
target html
public token secretTint #ff00aa
public style secretPill {
  borderRadius: 12px
}
"#;
        let card_src = r#"
target html
import "./tokens.pc" as tok
import "./private-tokens.pc" as priv

public component Badge {
  render span badgeRoot {
    text "B"
  }
}

public component Card {
  prop heading = "Fallback Heading"
  render div root {
    slot header {
      div headerBox {
        style extends priv.secretPill {
          color: var(tok.accent)
          background: var(priv.secretTint)
        }
        Badge icon {}
        text heading
      }
    }
  }
}
"#;
        let page_src = r#"
target html
import "./tokens.pc" as theme
import "./card.pc" as ui

public component Page {
  render div host {
    ui.Card hero(heading: "Custom Title") {}
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens_src)
            .with_file("private-tokens.pc", private_tokens_src)
            .with_file("card.pc", card_src)
            .with_file("page.pc", page_src);
        let graph = PcGraph::load("page.pc", &loader).unwrap();
        let page_doc = graph.documents.get("page.pc").unwrap().clone();
        let card_doc = graph.documents.get("card.pc").unwrap();
        let card_comp = &card_doc.components[1];
        let hero_el = match &page_doc.components[0].render.as_ref().unwrap().children[0] {
            ChildNode::Element(el) => el,
            _ => panic!("expected hero element"),
        };

        let materialized = materialize_slot_fallback(
            &graph,
            "page.pc",
            hero_el,
            "card.pc",
            card_comp,
            "header",
        )
        .expect("materialize succeeds");

        // Apply MutationOp::OverrideSlot and verify serialized output + zero validation errors + algebraic undo!
        let mut mutated = page_doc.clone();
        let inverse = apply_mutation_with_inverse(
            &mut mutated,
            &MutationOp::OverrideSlot {
                instance_id: hero_el.id.clone(),
                slot_name: "header".to_string(),
                children: materialized,
            },
        )
        .expect("OverrideSlot succeeds");

        let serialized = serialize_document(&mutated);
        assert!(
            serialized.contains("insert header"),
            "must emit insert header: {serialized}"
        );
        assert!(
            serialized.contains("\"Custom Title\""),
            "must substitute instance prop `heading`: {serialized}"
        );
        assert!(
            serialized.contains("var(theme.accent)"),
            "must rewrite imported token to caller alias `theme.accent`: {serialized}"
        );
        assert!(
            serialized.contains("#ff00aa"),
            "must inline unimported token `priv.secretTint` as literal: {serialized}"
        );
        assert!(
            serialized.contains("borderRadius: 12px"),
            "must flatten unimported mixin `priv.secretPill`: {serialized}"
        );
        assert!(
            serialized.contains("ui.Badge"),
            "must qualify cross-file component `Badge` as `ui.Badge`: {serialized}"
        );

        // Reload full graph with mutated page.pc and verify ZERO validation diagnostics!
        let updated_loader = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens_src)
            .with_file("private-tokens.pc", private_tokens_src)
            .with_file("card.pc", card_src)
            .with_file("page.pc", &serialized);
        let updated_graph = PcGraph::load("page.pc", &updated_loader).expect("updated graph parses");
        let reg = build_permissive_registry(&updated_graph);
        let diags = validate_graph(&updated_graph, &reg);
        assert!(
            diags.is_empty(),
            "materialized page.pc must have 0 diagnostics, got: {diags:?}"
        );

        // Apply algebraic inverse (undo) and confirm page.pc returns to its exact original serialized form!
        apply_mutation_with_inverse(&mut mutated, &inverse).expect("inverse undo succeeds");
        assert_eq!(
            serialize_document(&mutated),
            serialize_document(&page_doc),
            "undoing OverrideSlot must restore exact original document"
        );
    }

    #[test]
    fn inspects_and_validates_nested_override_paths_target_variants_and_override_variants() {
        let src = r##"
target html

public component Badge {
    variant active
    render span badgeRoot {
        style {
            color: #999999
        }
        style variant active {
            color: #00ffaa
        }
        text "New"
    }
}

public component HeroCard {
    variant hovered
    render article root {
        div body {
            h2 heading {
                style {
                    color: #ffffff
                }
                text "Title"
            }
            Badge tag
        }
    }
}

HeroCard() {
    override body.heading {
        style {
            color: #ff4488
        }
        style variant hovered {
            opacity: 0.7
        }
    }
    override body.tag {
        variant active
    }
}
"##;
        let loader = MemoryFileLoader::default().with_file("card.pc", src);
        let graph = PcGraph::load("card.pc", &loader).expect("load card.pc");
        let reg = build_permissive_registry(&graph);

        // 1. Validation: `style variant hovered` inside `override body.heading` must validate against HeroCard's variants (0 errors!)
        let diags = validate_graph(&graph, &reg);
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == crate::DiagnosticSeverity::Error)
            .collect();
        assert!(errors.is_empty(), "expected 0 schema errors, got: {errors:?}");

        // 2. Inspect `body.heading` inside the top-level `HeroCard()` instance -> must see `PropertyOrigin::Override`!
        let doc = graph.documents.get("card.pc").unwrap();
        let inst_id = &doc.frames[0].id;
        let hero_body = match &doc.components[1].render.as_ref().unwrap().children[0] {
            ChildNode::Element(el) => el,
            _ => panic!("expected body div"),
        };
        let heading_id = match &hero_body.children[0] {
            ChildNode::Element(el) => &el.id,
            _ => panic!("expected heading h2"),
        };
        let tag_id = match &hero_body.children[1] {
            ChildNode::Element(el) => &el.id,
            _ => panic!("expected Badge tag"),
        };

        let heading_virt = format!("{inst_id}.{heading_id}");
        let mut hovered_set = BTreeSet::new();
        hovered_set.insert("hovered".to_string());
        let inspected_heading = inspect_node(&graph, &heading_virt, &hovered_set)
            .expect("inspect overridden heading");
        let color = inspected_heading.styles.get("color").expect("color style");
        assert_eq!(color.value, serde_json::json!("#ff4488"));
        assert!(
            matches!(color.origin, PropertyOrigin::Override { ref path, .. } if path == &vec!["body".to_string(), "heading".to_string()]),
            "expected Override origin on body.heading, got {:?}",
            color.origin
        );
        let opacity = inspected_heading.styles.get("opacity").expect("variant override opacity");
        assert_eq!(opacity.value, serde_json::json!(0.7));

        // 3. Inspect `Badge tag` inside `HeroCard()` -> `override body.tag { variant active }` activates `active`!
        let tag_virt = format!("{inst_id}.{tag_id}");
        let empty_variants = BTreeSet::new();
        let inspected_tag = inspect_node(&graph, &tag_virt, &empty_variants)
            .expect("inspect overridden Badge tag");
        assert!(
            inspected_tag.active_variants.iter().any(|v| v == "active"),
            "override variant `active` should activate on Badge tag, got {:?}",
            inspected_tag.active_variants
        );
        let tag_color = inspected_tag.styles.get("color").expect("tag color");
        assert_eq!(tag_color.value, serde_json::json!("#00ffaa"));
    }
}
