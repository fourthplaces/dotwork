use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::ast::*;
use crate::eval::{
    apply_style_block_with_provenance, best_matching_combo, EvaluatedValue, PropBinding,
    PropertyOrigin,
};
use crate::overrides::ScopedOverride;
use crate::provenance::{
    LayerMode, LayerOrigin, LayerStatus, OriginCause, PropHop, PropertyLayer, PropertyStack,
    ValueFidelity,
};
use crate::semantic::PcGraph;

#[allow(unused_imports)]
use super::{
    apply_element_mode_variants, eval_node::*, extract_element_modes, materialize::*,
    search::*, styles::*, InspectedNode, InspectedSlotInfo, ScopeCtx,
};

/// Fast, zero-diagnostic style-stack evaluation used strictly for propagating ancestor
/// inheritance (`inherited_env`, `ancestor_all_styles`, `inherited_vars`, `parent_resolved_props`)
/// down to descendants without running `validate_graph` on intermediate ancestors.
pub(super) fn eval_ancestor_element_stacks(
    graph: &PcGraph,
    el: &ElementNode,
    ctx: &ScopeCtx<'_>,
    cur_path: &[String],
) -> BTreeMap<String, PropertyStack> {
    let mut property_stacks = BTreeMap::new();
    let mut pseudo_stacks = BTreeMap::new();
    let mut resolved_tokens = BTreeMap::new();
    let style_model = ctx.resolve_style_model(graph, ctx.file);
    let shorthand_map = style_model
        .as_deref()
        .map(|m| m.shorthand_map())
        .unwrap_or(&[]);

    if !el.styles.is_empty() {
        eval_style_blocks_into_stacks(
            graph,
            ctx.file,
            &el.styles,
            &ctx.active_variants,
            &ctx.bindings,
            &ctx.variant_causes,
            &ctx.prop_hops,
            &ctx.inherited_vars,
            &ctx.enclosing_modes,
            &ctx.ancestor_all_styles,
            shorthand_map,
            None,
            false,
            &mut property_stacks,
            &mut pseudo_stacks,
            &mut resolved_tokens,
        );
    }
    if !ctx.overrides.is_empty() && !cur_path.is_empty() {
        let mut dummy_args = BTreeMap::new();
        let mut dummy_styles = BTreeMap::new();
        let _ = apply_external_overrides(
            graph,
            ctx.file,
            &ctx.overrides,
            cur_path,
            &ctx.active_variants,
            &ctx.bindings,
            &ctx.inherited_vars,
            &ctx.ancestor_all_styles,
            shorthand_map,
            &mut dummy_args,
            &mut dummy_styles,
            &mut property_stacks,
            &mut pseudo_stacks,
            &mut resolved_tokens,
        );
    }
    property_stacks
}

/// Fast, zero-diagnostic style-stack evaluation for an intermediate component instance root
/// during shadow descent (skipping `validate_graph`, mode listing, and pseudo/global passes).
#[allow(clippy::too_many_arguments)]
pub(super) fn eval_ancestor_instance_stacks(
    graph: &PcGraph,
    instance: &ElementNode,
    caller_ctx: &ScopeCtx<'_>,
    target_file: &str,
    target_comp: &ComponentDecl,
    def_root: &ElementNode,
    inst_bindings: &BTreeMap<String, PropBinding>,
    inst_variants: &BTreeSet<String>,
    inst_variant_causes: &BTreeMap<String, OriginCause>,
    inst_prop_hops: &BTreeMap<String, Vec<PropHop>>,
    cur_path: &[String],
    def_root_path: &[String],
    inner_overrides: &[ScopedOverride],
) -> BTreeMap<String, PropertyStack> {
    let mut property_stacks = BTreeMap::new();
    let mut pseudo_stacks = BTreeMap::new();
    let mut resolved_tokens = BTreeMap::new();
    let style_model = caller_ctx.resolve_style_model(graph, target_file);
    let shorthand_map = style_model
        .as_deref()
        .map(|m| m.shorthand_map())
        .unwrap_or(&[]);

    if !def_root.styles.is_empty() {
        eval_style_blocks_into_stacks(
            graph,
            target_file,
            &def_root.styles,
            inst_variants,
            inst_bindings,
            inst_variant_causes,
            inst_prop_hops,
            &caller_ctx.inherited_vars,
            &caller_ctx.enclosing_modes,
            &caller_ctx.ancestor_all_styles,
            shorthand_map,
            Some(&target_comp.name),
            false,
            &mut property_stacks,
            &mut pseudo_stacks,
            &mut resolved_tokens,
        );
    }
    if !instance.styles.is_empty() {
        eval_style_blocks_into_stacks(
            graph,
            caller_ctx.file,
            &instance.styles,
            &caller_ctx.active_variants,
            &caller_ctx.bindings,
            &caller_ctx.variant_causes,
            &caller_ctx.prop_hops,
            &caller_ctx.inherited_vars,
            &caller_ctx.enclosing_modes,
            &caller_ctx.ancestor_all_styles,
            shorthand_map,
            None,
            true,
            &mut property_stacks,
            &mut pseudo_stacks,
            &mut resolved_tokens,
        );
    }
    let mut dummy_args = BTreeMap::new();
    let mut dummy_styles = BTreeMap::new();
    if !caller_ctx.overrides.is_empty() && !cur_path.is_empty() {
        let _ = apply_external_overrides(
            graph,
            caller_ctx.file,
            &caller_ctx.overrides,
            cur_path,
            &caller_ctx.active_variants,
            &caller_ctx.bindings,
            &caller_ctx.inherited_vars,
            &caller_ctx.ancestor_all_styles,
            shorthand_map,
            &mut dummy_args,
            &mut dummy_styles,
            &mut property_stacks,
            &mut pseudo_stacks,
            &mut resolved_tokens,
        );
    }
    if !inner_overrides.is_empty() && !def_root_path.is_empty() {
        let _ = apply_external_overrides(
            graph,
            target_file,
            inner_overrides,
            def_root_path,
            inst_variants,
            inst_bindings,
            &caller_ctx.inherited_vars,
            &caller_ctx.ancestor_all_styles,
            shorthand_map,
            &mut dummy_args,
            &mut dummy_styles,
            &mut property_stacks,
            &mut pseudo_stacks,
            &mut resolved_tokens,
        );
    }
    property_stacks
}

#[allow(clippy::too_many_arguments)]
pub(super) fn propagate_node_inheritance(
    graph: &PcGraph,
    file: &str,
    ancestor_virt_id: &str,
    ancestor_source_id: Option<&str>,
    ancestor_tag: &str,
    ancestor_name: Option<&str>,
    stacks: &BTreeMap<String, PropertyStack>,
    child_ctx: &mut ScopeCtx<'_>,
) {
    let style_model = child_ctx.resolve_style_model(graph, file);
    let (channel, inheritable) = style_model
        .as_deref()
        .map(|m| m.inheritable_properties())
        .unwrap_or(("Inherited", &[]));
    let cascades_custom_vars = style_model
        .as_deref()
        .is_some_and(|m| m.cascades_custom_vars());

    let mut parent_resolved = BTreeMap::new();
    for (prop, stack) in stacks {
        let Some(winner) = stack.effective_layer() else {
            continue;
        };
        parent_resolved.insert(prop.clone(), winner.value.clone());

        // Only propagate authored layers (not pure platform defaults of the parent) as inherited layers!
        if winner.fidelity != ValueFidelity::Authored {
            continue;
        }
        let style_id = match &winner.origin {
            LayerOrigin::BaseStyle { style_id, .. }
            | LayerOrigin::VariantStyle { style_id, .. }
            | LayerOrigin::Mixin { style_id, .. }
            | LayerOrigin::InheritedComponentStyle { style_id, .. } => Some(style_id.clone()),
            LayerOrigin::Override { override_id, .. } => Some(override_id.clone()),
            LayerOrigin::AncestorInherited { style_id, .. } => style_id.clone(),
            LayerOrigin::SlotAmbient { style_id, .. } => style_id.clone(),
            _ => None,
        };
        let inherited_layer = PropertyLayer {
            value: winner.value.clone(),
            raw_expr: winner.raw_expr.clone(),
            token_ref: winner.token_ref.clone(),
            token_mode: winner.token_mode.clone(),
            prop_ref: winner.prop_ref.clone(),
            origin: LayerOrigin::AncestorInherited {
                channel: channel.to_string(),
                ancestor_virt_id: ancestor_virt_id.to_string(),
                ancestor_source_id: ancestor_source_id.map(str::to_string),
                ancestor_file: file.to_string(),
                ancestor_tag: ancestor_tag.to_string(),
                ancestor_name: ancestor_name.map(str::to_string),
                style_id,
            },
            status: LayerStatus::Active,
            channel: None,
            layer_mode: LayerMode::Replace,
            important: false,
            caused_by: winner.caused_by.clone(),
            fidelity: ValueFidelity::Authored,
        };

        // Keep nearest ancestor winning value for ANY property (supports explicit `prop: inherit`)!
        child_ctx
            .ancestor_all_styles
            .insert(prop.clone(), inherited_layer.clone());

        if prop.starts_with("--") && cascades_custom_vars {
            child_ctx
                .inherited_vars
                .insert(prop.clone(), winner.value.clone());
            child_ctx
                .inherited_env
                .entry(prop.clone())
                .or_default()
                .push(inherited_layer);
        } else if inheritable.contains(&prop.as_str()) {
            child_ctx
                .inherited_env
                .entry(prop.clone())
                .or_default()
                .push(inherited_layer);
        }
    }
    child_ctx.parent_resolved_props = parent_resolved;
}

pub(super) fn find_slot_ambient_styles<'a>(
    comp: &'a ComponentDecl,
    slot_def_id: &str,
) -> Option<&'a [StyleBlock]> {
    fn walk<'a>(children: &'a [ChildNode], id: &str) -> Option<&'a [StyleBlock]> {
        for ch in children {
            match ch {
                ChildNode::Slot {
                    id: sid,
                    styles,
                    children: sub,
                    ..
                } => {
                    if sid == id {
                        return if styles.is_empty() {
                            None
                        } else {
                            Some(styles.as_slice())
                        };
                    }
                    if let Some(found) = walk(sub, id) {
                        return Some(found);
                    }
                }
                ChildNode::Element(el) => {
                    if let Some(found) = walk(&el.children, id) {
                        return Some(found);
                    }
                }
                ChildNode::Insert { children: sub, .. } => {
                    if let Some(found) = walk(sub, id) {
                        return Some(found);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }
    comp.render
        .as_ref()
        .and_then(|r| walk(&r.children, slot_def_id))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn propagate_slot_ambient_inheritance(
    graph: &PcGraph,
    slot_file: &str,
    slot_name: &str,
    slot_virt_id: &str,
    slot_styles: &[StyleBlock],
    slot_scope_ctx: &ScopeCtx<'_>,
    child_ctx: &mut ScopeCtx<'_>,
) {
    let mut tmp_stacks = BTreeMap::new();
    let mut tmp_pseudo = BTreeMap::new();
    let mut tmp_tokens = BTreeMap::new();
    let style_model = slot_scope_ctx.resolve_style_model(graph, slot_file);
    let shorthand_map = style_model
        .as_deref()
        .map(|m| m.shorthand_map())
        .unwrap_or(&[]);
    let inheritable = style_model
        .as_deref()
        .map(|m| m.inheritable_properties().1)
        .unwrap_or(&[]);

    eval_style_blocks_into_stacks(
        graph,
        slot_file,
        slot_styles,
        &slot_scope_ctx.active_variants,
        &slot_scope_ctx.bindings,
        &slot_scope_ctx.variant_causes,
        &slot_scope_ctx.prop_hops,
        &slot_scope_ctx.inherited_vars,
        &slot_scope_ctx.enclosing_modes,
        &slot_scope_ctx.ancestor_all_styles,
        shorthand_map,
        None,
        false,
        &mut tmp_stacks,
        &mut tmp_pseudo,
        &mut tmp_tokens,
    );

    for (prop, stack) in &tmp_stacks {
        let Some(winner) = stack.effective_layer() else {
            continue;
        };
        let style_id = match &winner.origin {
            LayerOrigin::BaseStyle { style_id, .. }
            | LayerOrigin::VariantStyle { style_id, .. }
            | LayerOrigin::Mixin { style_id, .. } => Some(style_id.clone()),
            _ => None,
        };
        let amb_layer = PropertyLayer {
            value: winner.value.clone(),
            raw_expr: winner.raw_expr.clone(),
            token_ref: winner.token_ref.clone(),
            token_mode: winner.token_mode.clone(),
            prop_ref: winner.prop_ref.clone(),
            origin: LayerOrigin::SlotAmbient {
                slot_name: slot_name.to_string(),
                slot_virt_id: slot_virt_id.to_string(),
                slot_file: slot_file.to_string(),
                style_id,
            },
            status: LayerStatus::Active,
            channel: None,
            layer_mode: LayerMode::Replace,
            important: false,
            caused_by: winner.caused_by.clone(),
            fidelity: ValueFidelity::Authored,
        };
        child_ctx
            .ancestor_all_styles
            .insert(prop.clone(), amb_layer.clone());
        if prop.starts_with("--") || inheritable.is_empty() || inheritable.contains(&prop.as_str())
        {
            child_ctx
                .inherited_env
                .entry(prop.clone())
                .or_default()
                .push(amb_layer);
        }
    }
}

/// Tag styles originating from the defining component's `render` root as
/// `InheritedComponentStyle` so Studio displays them as inherited and non-removable on instances.
pub(super) fn tag_inherited_component_styles(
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
pub(super) fn eval_pseudo_styles(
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
pub(super) fn eval_global_styles(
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

