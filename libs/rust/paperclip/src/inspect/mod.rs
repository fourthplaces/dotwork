//! Tier 2 On-Demand Designer Node Inspector (`paperclip::inspect`).
//!
//! Built directly on [`crate::expand`] (`make_virt_id`, `partition_instance_slots`,
//! `resolve_instance_component`, `CycleStack`, `SlotState`) and [`crate::eval`]'s
//! provenance engine so every `virt_id` from `DesignerTree` / `paperclip-html` resolves
//! deterministically to its exact styles, provenance, props, text, per-instance variants,
//! slot state, read-only boundary, and node-scoped warnings.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::*;
use crate::eval::{apply_derived_variants_from_bindings, build_prop_bindings, EvaluatedValue, PropBinding};
use crate::expand::{resolve_instance_component, CycleStack, SlotFillWarning, SlotState};
use crate::overrides::ScopedOverride;
use crate::provenance::{
    Appearance, EnvironmentContext, OriginCause, PropHop, PropertyLayer, PropertyStack,
    StyleModelRegistry, TargetStyleModel,
};
use crate::schema::{Diagnostic, TargetSchemaRegistry};
use crate::semantic::PcGraph;
use crate::tree::PcLayerKind;

mod eval_node;
mod inheritance;
mod materialize;
mod search;
mod styles;

#[cfg(test)]
mod tests;

pub use materialize::{inspect_style_mixin, materialize_slot_fallback, InspectedStyleMixin};

use eval_node::{eval_instance_node, eval_single_element};
use search::{search_element, structural_element_contains};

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
    /// True when this node is an external declaration-only component (`render: None` + `script(...)`)
    /// whose visual internals are owned by an external package/library rather than a Paperclip render tree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_external: bool,
    /// External package/module specifier (`script(src: "...")`) owning this component's internals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_source: Option<String>,
    /// Allowed wrapper style groups from `@editableStyleGroups(...)` (empty means unrestricted).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub editable_style_groups: Vec<String>,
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
    /// Effective target ID for this node's defining file (`"html"`, `"swiftui"`, `"compose"`, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Resolved preview environment context used to compute platform baselines & viewport triggers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<EnvironmentContext>,
    /// Complete ordered assignment stacks (platform baseline → ancestor inherited → mixins →
    /// component → base/variant → multi-hop override path) + dormant/inactive assignments per property.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub property_stacks: BTreeMap<String, PropertyStack>,
    /// Isolated per-pseudo-element property stacks (`"::before"`, `"::after"`, `"::placeholder"`, `":hover"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pseudo_property_stacks: BTreeMap<String, BTreeMap<String, PropertyStack>>,
}

/// Optional configuration for [`inspect_node_with_options`].
#[derive(Clone, Default)]
pub struct InspectOptions<'a> {
    pub registry: Option<&'a TargetSchemaRegistry>,
    pub style_models: Option<&'a StyleModelRegistry>,
    pub environment: EnvironmentContext,
    /// Optional precomputed graph diagnostics (`validate_graph(graph, registry)`) so repeated
    /// inspections on the same graph revision never re-run full graph validation.
    pub precomputed_diagnostics: Option<&'a [Diagnostic]>,
}

#[derive(Clone)]
struct ScopeCtx<'a> {
    file: &'a str,
    registry: Option<&'a TargetSchemaRegistry>,
    style_models: Option<&'a StyleModelRegistry>,
    precomputed_diagnostics: Option<&'a [Diagnostic]>,
    environment: EnvironmentContext,
    enclosing_component: Option<String>,
    instance_stack: Vec<String>,
    active_variants: BTreeSet<String>,
    bindings: BTreeMap<String, PropBinding>,
    overrides: Vec<ScopedOverride>,
    caller_depth: usize,
    variant_causes: BTreeMap<String, OriginCause>,
    prop_hops: BTreeMap<String, Vec<PropHop>>,
    inherited_env: BTreeMap<String, Vec<PropertyLayer>>,
    ancestor_all_styles: BTreeMap<String, PropertyLayer>,
    inherited_vars: BTreeMap<String, Value>,
    parent_resolved_props: BTreeMap<String, Value>,
    enclosing_modes: Vec<(String, String)>,
    name_path: Vec<String>,
    is_read_only: bool,
    is_fallback_preview: bool,
    owner_instance_virt_id: Option<String>,
    owner_instance_source_id: Option<String>,
    enclosing_slot_info: Option<InspectedSlotInfo>,
}

impl<'a> ScopeCtx<'a> {
    fn resolve_style_model(&self, graph: &PcGraph, file: &str) -> Option<Arc<dyn TargetStyleModel>> {
        let target = graph
            .documents
            .get(file)
            .map(|d| d.effective_target())
            .unwrap_or("any");
        if let Some(sm) = self.style_models {
            return sm.resolve(target, self.registry);
        }
        self.registry
            .and_then(|reg| reg.get(target))
            .map(|schema| {
                Arc::new(crate::provenance::SchemaStyleModel::new(schema.clone()))
                    as Arc<dyn TargetStyleModel>
            })
    }

    fn effective_environment(&self) -> EnvironmentContext {
        let mut env = self.environment.clone();
        if self.active_variants.iter().any(|v| {
            let last = v.rsplit(['.', ':']).next().unwrap_or(v);
            last.eq_ignore_ascii_case("dark")
        }) {
            env.appearance = Appearance::Dark;
        } else if self.active_variants.iter().any(|v| {
            let last = v.rsplit(['.', ':']).next().unwrap_or(v);
            last.eq_ignore_ascii_case("light")
        }) {
            env.appearance = Appearance::Light;
        }
        if self.active_variants.iter().any(|v| {
            let last = v.rsplit(['.', ':']).next().unwrap_or(v);
            last.eq_ignore_ascii_case("highContrast")
        }) {
            env.contrast = crate::provenance::ContrastLevel::Increased;
        }
        if self.active_variants.iter().any(|v| {
            let last = v.rsplit(['.', ':']).next().unwrap_or(v);
            last.eq_ignore_ascii_case("reducedMotion")
        }) {
            env.reduced_motion = true;
        }
        if self.active_variants.iter().any(|v| {
            let last = v.rsplit(['.', ':']).next().unwrap_or(v);
            last.eq_ignore_ascii_case("reducedTransparency")
        }) {
            env.reduced_transparency = true;
        }
        if self.active_variants.iter().any(|v| {
            let last = v.rsplit(['.', ':']).next().unwrap_or(v);
            last.eq_ignore_ascii_case("rtl")
        }) {
            env.layout_direction = crate::provenance::LayoutDir::Rtl;
        }
        env
    }
}

/// Inspect a single node by canonical `virt_id` (or `frame:N` top-level alias, or component
/// `source_id` fallback) across `graph.entry` under `global_active_variants`.
pub fn inspect_node(
    graph: &PcGraph,
    virt_id: &str,
    global_active_variants: &BTreeSet<String>,
) -> Result<InspectedNode, String> {
    inspect_node_with_options(graph, virt_id, global_active_variants, &InspectOptions::default())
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
    inspect_node_with_options(
        graph,
        virt_id,
        global_active_variants,
        &InspectOptions {
            registry,
            ..InspectOptions::default()
        },
    )
}

/// Inspect a single node with full [`InspectOptions`] (target schemas, target-owned
/// [`StyleModelRegistry`], and [`EnvironmentContext`]).
pub fn inspect_node_with_options(
    graph: &PcGraph,
    virt_id: &str,
    global_active_variants: &BTreeSet<String>,
    opts: &InspectOptions<'_>,
) -> Result<InspectedNode, String> {
    let doc = graph.entry_doc()?;
    let registry = opts.registry;
    let style_models = opts.style_models;
    let precomputed_diagnostics = opts.precomputed_diagnostics;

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
        let is_direct_comp_hit =
            target_virt_id == comp_virt || target_virt_id == comp.id || target_virt_id == comp.name;
        if !is_direct_comp_hit {
            let Some(ref root) = comp.render else {
                continue;
            };
            if !cycles.enter(&graph.entry, &comp.name) {
                continue;
            }
            let has_target = structural_element_contains(
                graph,
                &graph.entry,
                root,
                &[],
                &target_virt_id,
                &mut cycles,
            );
            cycles.exit();
            if !has_target {
                continue;
            }
        }
        let bindings = build_prop_bindings(comp, &BTreeMap::new());
        let mut comp_variants = global_active_variants.clone();
        let mut comp_env = opts.environment.clone();
        if comp_env.viewport_size.is_none() {
            if let Some((_, _, fw, fh)) = comp.doc.as_ref().and_then(|d| d.frame_bounds()) {
                comp_env.viewport_size = Some((fw, fh));
            }
        }
        if let Some((fw, fh)) = comp_env.viewport_size {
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
            style_models,
            precomputed_diagnostics,
            environment: comp_env.clone(),
            enclosing_component: Some(comp.name.clone()),
            instance_stack: Vec::new(),
            active_variants: comp_variants,
            bindings,
            overrides: Vec::new(),
            caller_depth: 0,
            variant_causes: BTreeMap::new(),
            prop_hops: BTreeMap::new(),
            inherited_env: BTreeMap::new(),
            ancestor_all_styles: BTreeMap::new(),
            inherited_vars: BTreeMap::new(),
            parent_resolved_props: BTreeMap::new(),
            enclosing_modes: Vec::new(),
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
                let modes = extract_element_modes(root);
                for m in modes {
                    root_ctx.enclosing_modes.push((m, comp_virt.clone()));
                }
                let mut node = if let Some((target_file, target_comp)) =
                    resolve_instance_component(graph, &graph.entry, root)
                {
                    let mut inst_node = eval_instance_node(
                        graph,
                        root,
                        &root_ctx,
                        &target_file,
                        target_comp,
                        comp_virt.clone(),
                    );
                    inst_node.kind = PcLayerKind::Component;
                    inst_node
                } else {
                    eval_single_element(graph, root, &root_ctx, PcLayerKind::Component)
                };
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
                is_read_only: comp.is_external(),
                is_fallback_preview: false,
                is_external: comp.is_external(),
                external_source: comp.external_source().map(str::to_string),
                editable_style_groups: comp.editable_style_groups(),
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
                target: Some(doc.effective_target().to_string()),
                environment: Some(ctx.effective_environment()),
                property_stacks: BTreeMap::new(),
                pseudo_property_stacks: BTreeMap::new(),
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
        if !structural_element_contains(
            graph,
            &graph.entry,
            frame,
            &[],
            &target_virt_id,
            &mut cycles,
        ) {
            continue;
        }
        let mut frame_variants = global_active_variants.clone();
        let mut frame_env = opts.environment.clone();
        if frame_env.viewport_size.is_none() {
            if let Some((_, _, fw, fh)) = frame.doc.as_ref().and_then(|d| d.frame_bounds()) {
                frame_env.viewport_size = Some((fw, fh));
            }
        }
        if let Some((fw, fh)) = frame_env.viewport_size {
            apply_viewport_variants(graph, None, fw, fh, &mut frame_variants);
        }
        let ctx = ScopeCtx {
            file: &graph.entry,
            registry,
            style_models,
            precomputed_diagnostics,
            environment: frame_env,
            enclosing_component: None,
            instance_stack: Vec::new(),
            active_variants: frame_variants,
            bindings: BTreeMap::new(),
            overrides: Vec::new(),
            caller_depth: 0,
            variant_causes: BTreeMap::new(),
            prop_hops: BTreeMap::new(),
            inherited_env: BTreeMap::new(),
            ancestor_all_styles: BTreeMap::new(),
            inherited_vars: BTreeMap::new(),
            parent_resolved_props: BTreeMap::new(),
            enclosing_modes: Vec::new(),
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
    let token_backed = graph.cached_token_backed_variants();
    let mut out = Vec::new();
    for (ref_path, owner_file, dv) in graph.collect_visible_doc_variants(file) {
        if !dv.triggers.is_empty() {
            continue;
        }
        let is_backed = token_backed.contains(&(owner_file.clone(), dv.name.clone()));
        // Also allow default sibling variants (e.g. `pageCoconut` / `accentCoconut`) when their
        // file owns at least one `token variant` block.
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

