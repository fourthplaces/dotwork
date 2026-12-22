use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::ast::*;
use crate::eval::{
    apply_style_block_with_provenance, best_matching_combo, eval_expr_with_meta,
    eval_expr_with_meta_in_variants, EvaluatedValue, PropBinding, PropertyOrigin,
};
use crate::expand::{make_virt_id, partition_instance_slots};
use crate::overrides::forward_scoped_overrides;
use crate::semantic::PcGraph;
use crate::tree::PcLayerKind;

#[allow(unused_imports)]
use super::{
    apply_element_mode_variants, collect_available_modes, extract_element_modes, inheritance::*,
    materialize::*, search::*, styles::*, InspectedNode, InspectedSlotInfo, ScopeCtx,
};

/// Evaluate a component instance node by merging:
/// 1. The defining component's `render` root styles (evaluated under per-instance active variants + props),
/// 2. The instance's own `style {}` declarations layered on top (base -> variant combos),
/// 3. The instance's own arguments + any external overrides matching this instance's `name_path`.
pub(super) fn eval_instance_node(
    graph: &PcGraph,
    instance: &ElementNode,
    caller_ctx: &ScopeCtx<'_>,
    target_file: &str,
    target_comp: &ComponentDecl,
    virt_id: String,
) -> InspectedNode {
    let partition = partition_instance_slots(instance, target_comp, &caller_ctx.instance_stack);
    let mut cur_path = caller_ctx.name_path.clone();
    if let Some(ref n) = instance.name {
        cur_path.push(n.clone());
    }
    let (direct_overrides, inner_overrides) = forward_scoped_overrides(
        &caller_ctx.overrides,
        &cur_path,
        &instance.overrides,
        caller_ctx.file,
        caller_ctx.enclosing_component.as_deref(),
        &virt_id,
        &instance.id,
        caller_ctx.caller_depth,
        &caller_ctx.active_variants,
    );
    // Also collect any inner overrides targeting `target_comp`'s own render root (e.g.
    // `Badge status { override pill { ... } }` or forwarded `override status.pill { ... }` where
    // `def_root.name == Some("pill")`), since an instance's rendered element IS its render root!
    let def_root_path: Vec<String> = target_comp
        .render
        .as_ref()
        .and_then(|r| r.name.clone())
        .into_iter()
        .collect();
    let mut all_root_direct_overrides = direct_overrides.clone();
    if !def_root_path.is_empty() {
        for ov in &inner_overrides {
            if crate::eval::override_path_matches(&ov.remaining_path, &def_root_path) {
                all_root_direct_overrides.push(ov.clone());
            }
        }
    }
    let (inst_bindings, inst_variants, inst_variant_causes, inst_prop_hops) = build_instance_scope(
        graph,
        caller_ctx,
        instance,
        &virt_id,
        target_file,
        target_comp,
        &all_root_direct_overrides,
    );
    let mut resolved_tokens = BTreeMap::new();
    let mut styles = BTreeMap::new();
    let mut pseudo_styles = BTreeMap::new();
    let mut global_styles = BTreeMap::new();
    let mut property_stacks = BTreeMap::new();
    let mut pseudo_property_stacks = BTreeMap::new();

    let style_model = caller_ctx.resolve_style_model(graph, target_file);
    let shorthand_map = style_model
        .as_deref()
        .map(|m| m.shorthand_map())
        .unwrap_or(&[]);
    let env = caller_ctx.effective_environment();

    // 0. Seed platform baselines (for the defining component's render root tag) + ancestor inheritance
    let mut args = eval_element_args(
        graph,
        caller_ctx.file,
        &instance.args,
        &caller_ctx.bindings,
        &mut resolved_tokens,
    );
    if let Some(ref def_root) = target_comp.render {
        let def_args: BTreeMap<String, Value> = def_root
            .args
            .iter()
            .map(|(k, v)| {
                let (val, _, _, _) = eval_expr_with_meta_in_variants(
                    graph,
                    target_file,
                    v,
                    &inst_variants,
                    &inst_bindings,
                    &mut resolved_tokens,
                );
                (k.clone(), val)
            })
            .collect();
        seed_baselines_and_inheritance(
            style_model.as_deref(),
            &def_root.tag,
            &def_args,
            &env,
            &caller_ctx.inherited_env,
            shorthand_map,
            &mut property_stacks,
        );
    }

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

        eval_style_blocks_into_stacks(
            graph,
            target_file,
            &def_root.styles,
            &inst_variants,
            &inst_bindings,
            &inst_variant_causes,
            &inst_prop_hops,
            &caller_ctx.inherited_vars,
            &caller_ctx.enclosing_modes,
            &caller_ctx.ancestor_all_styles,
            shorthand_map,
            Some(&target_comp.name),
            false,
            &mut property_stacks,
            &mut pseudo_property_stacks,
            &mut resolved_tokens,
        );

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
        &mut pseudo_property_stacks,
        &mut resolved_tokens,
    );
    // Mark stacked wrapper modifiers on targets like SwiftUI/Compose when an instance wraps a component root
    if let Some(ref model) = style_model {
        mark_stacked_wrapper_layers(model.as_ref(), &mut property_stacks);
    }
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

    // 3. Apply external overrides targeting this instance (both caller-scoped direct overrides
    //    matching `cur_path` AND inner/forwarded overrides targeting `def_root`'s own name, e.g.
    //    `MetricCard` `override pill` -> `DashboardHero` `override status.pill` -> `OverviewPage` `override primary.status.pill`!)
    let mut text_override = apply_external_overrides(
        graph,
        caller_ctx.file,
        &caller_ctx.overrides,
        &cur_path,
        &caller_ctx.active_variants,
        &caller_ctx.bindings,
        &caller_ctx.inherited_vars,
        &caller_ctx.ancestor_all_styles,
        shorthand_map,
        &mut args,
        &mut styles,
        &mut property_stacks,
        &mut pseudo_property_stacks,
        &mut resolved_tokens,
    );
    if !def_root_path.is_empty() {
        let root_text_ov = apply_external_overrides(
            graph,
            target_file,
            &inner_overrides,
            &def_root_path,
            &inst_variants,
            &inst_bindings,
            &caller_ctx.inherited_vars,
            &caller_ctx.ancestor_all_styles,
            shorthand_map,
            &mut args,
            &mut styles,
            &mut property_stacks,
            &mut pseudo_property_stacks,
            &mut resolved_tokens,
        );
        if root_text_ov.is_some() {
            text_override = root_text_ov;
        }
    }

    attach_ineffective_hints(
        style_model.as_deref(),
        &caller_ctx.parent_resolved_props,
        &mut property_stacks,
    );

    let style_extends = collect_active_style_extends(&instance.styles, &caller_ctx.active_variants);
    let node_lines = collect_element_lines(&instance.span, &instance.styles);
    let diagnostics =
        collect_node_diagnostics(
            graph,
            caller_ctx.file,
            &node_lines,
            caller_ctx.registry,
            caller_ctx.precomputed_diagnostics,
        );
    let target_id = graph
        .documents
        .get(target_file)
        .map(|d| d.effective_target().to_string());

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
        is_external: target_comp.is_external(),
        external_source: target_comp.external_source().map(str::to_string),
        editable_style_groups: target_comp.editable_style_groups(),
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
        target: target_id,
        environment: Some(env),
        property_stacks,
        pseudo_property_stacks,
    }
}

pub(super) fn eval_single_element(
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
    let mut property_stacks = BTreeMap::new();
    let mut pseudo_property_stacks = BTreeMap::new();

    let style_model = ctx.resolve_style_model(graph, ctx.file);
    let shorthand_map = style_model
        .as_deref()
        .map(|m| m.shorthand_map())
        .unwrap_or(&[]);
    let env = ctx.effective_environment();
    let arg_values: BTreeMap<String, Value> = args
        .iter()
        .map(|(k, v)| (k.clone(), v.value.clone()))
        .collect();

    seed_baselines_and_inheritance(
        style_model.as_deref(),
        &el.tag,
        &arg_values,
        &env,
        &ctx.inherited_env,
        shorthand_map,
        &mut property_stacks,
    );

    eval_element_styles(
        graph,
        ctx.file,
        &el.styles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );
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
        &mut pseudo_property_stacks,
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
        &ctx.inherited_vars,
        &ctx.ancestor_all_styles,
        shorthand_map,
        &mut args,
        &mut styles,
        &mut property_stacks,
        &mut pseudo_property_stacks,
        &mut resolved_tokens,
    );
    attach_ineffective_hints(
        style_model.as_deref(),
        &ctx.parent_resolved_props,
        &mut property_stacks,
    );

    let style_extends = collect_active_style_extends(&el.styles, &ctx.active_variants);
    let node_lines = collect_element_lines(&el.span, &el.styles);
    let diagnostics = collect_node_diagnostics(
        graph,
        ctx.file,
        &node_lines,
        ctx.registry,
        ctx.precomputed_diagnostics,
    );
    let target_id = graph
        .documents
        .get(ctx.file)
        .map(|d| d.effective_target().to_string());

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
        is_external: false,
        external_source: None,
        editable_style_groups: Vec::new(),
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
        target: target_id,
        environment: Some(env),
        property_stacks,
        pseudo_property_stacks,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_text_node(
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
    let mut property_stacks = BTreeMap::new();
    let mut pseudo_property_stacks = BTreeMap::new();
    let style_model = ctx.resolve_style_model(graph, ctx.file);
    let shorthand_map = style_model
        .as_deref()
        .map(|m| m.shorthand_map())
        .unwrap_or(&[]);
    let env = ctx.effective_environment();

    seed_baselines_and_inheritance(
        style_model.as_deref(),
        "text",
        &BTreeMap::new(),
        &env,
        &ctx.inherited_env,
        shorthand_map,
        &mut property_stacks,
    );

    eval_element_styles(
        graph,
        ctx.file,
        tstyles,
        &ctx.active_variants,
        &ctx.bindings,
        &mut styles,
        &mut resolved_tokens,
    );
    eval_style_blocks_into_stacks(
        graph,
        ctx.file,
        tstyles,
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
        &mut pseudo_property_stacks,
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
        &ctx.inherited_vars,
        &ctx.ancestor_all_styles,
        shorthand_map,
        &mut args,
        &mut styles,
        &mut property_stacks,
        &mut pseudo_property_stacks,
        &mut resolved_tokens,
    );
    attach_ineffective_hints(
        style_model.as_deref(),
        &ctx.parent_resolved_props,
        &mut property_stacks,
    );

    let style_extends = collect_active_style_extends(tstyles, &ctx.active_variants);
    let node_lines = collect_element_lines(span, tstyles);
    let diagnostics = collect_node_diagnostics(
        graph,
        ctx.file,
        &node_lines,
        ctx.registry,
        ctx.precomputed_diagnostics,
    );
    let target_id = graph
        .documents
        .get(ctx.file)
        .map(|d| d.effective_target().to_string());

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
        is_external: false,
        external_source: None,
        editable_style_groups: Vec::new(),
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
        target: target_id,
        environment: Some(env),
        property_stacks,
        pseudo_property_stacks,
    }
}

pub(super) fn collect_active_style_extends(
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

pub(super) fn eval_element_args(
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
pub(super) fn eval_element_styles(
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

