use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::ast::*;
use crate::eval::{
    best_matching_combo, eval_expr_with_meta_in_variants, EvaluatedValue, PropBinding,
    PropertyOrigin,
};
use crate::overrides::ScopedOverride;
use crate::provenance::{
    normalize_prop_key, push_property_with_shorthands, split_important_value, EnvironmentContext,
    InactiveAssignment, InactiveReason, LayerMode, LayerOrigin, LayerStatus, OriginCause, PropHop,
    PropertyLayer, PropertyStack, TargetStyleModel, ValueFidelity,
};
use crate::semantic::PcGraph;
use crate::serialize::format_expr;

#[allow(unused_imports)]
use super::{
    eval_node::*, inheritance::*, materialize::*, search::*, InspectedNode, InspectedSlotInfo,
    ScopeCtx,
};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_external_overrides(
    graph: &PcGraph,
    file: &str,
    overrides: &[ScopedOverride],
    cur_path: &[String],
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    inherited_vars: &BTreeMap<String, Value>,
    ancestor_all_styles: &BTreeMap<String, PropertyLayer>,
    shorthand_map: &[(&str, &[&str])],
    args: &mut BTreeMap<String, EvaluatedValue>,
    styles: &mut BTreeMap<String, EvaluatedValue>,
    property_stacks: &mut BTreeMap<String, PropertyStack>,
    pseudo_property_stacks: &mut BTreeMap<String, BTreeMap<String, PropertyStack>>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) -> Option<EvaluatedValue> {
    if cur_path.is_empty() {
        return None;
    }
    let mut text_override: Option<EvaluatedValue> = None;
    let active_target = graph
        .documents
        .get(file)
        .map(|d| d.effective_target())
        .unwrap_or("any");

    for scoped in overrides {
        if !crate::eval::override_path_matches(&scoped.remaining_path, cur_path) {
            continue;
        }
        let ov = &scoped.node;
        let eval_file = scoped.author_file.as_str();
        for (k, raw) in &ov.attrs {
            let (val, tok_ref, prop_ref, _) = eval_expr_with_meta_in_variants(
                graph,
                eval_file,
                raw,
                active_variants,
                bindings,
                resolved_tokens,
            );
            args.insert(
                k.clone(),
                EvaluatedValue {
                    value: val,
                    origin: PropertyOrigin::Override {
                        path: scoped.original_path.clone(),
                        override_id: ov.id.clone(),
                    },
                    token_ref: tok_ref,
                    prop_ref,
                },
            );
        }

        // Evaluate override style blocks in deterministic specificity order (base -> single -> combo)
        let mut active_blocks: Vec<(usize, Vec<String>, &StyleBlock)> = Vec::new();
        for st in &ov.styles {
            if st.global_target.is_some() {
                continue;
            }
            if let Some(ref pseudo) = st.pseudo {
                let matched_combo = if st.variant_combos.is_empty() {
                    Some(Vec::new())
                } else {
                    best_matching_combo(&st.variant_combos, active_variants)
                };
                if let Some(combo) = matched_combo {
                    let pseudo_map = pseudo_property_stacks.entry(pseudo.clone()).or_default();
                    for decl in &st.declarations {
                        let layer = build_evaluated_layer(
                            graph,
                            eval_file,
                            &decl.name,
                            &decl.value,
                            active_variants,
                            bindings,
                            inherited_vars,
                            &[],
                            LayerOrigin::Override {
                                author_file: scoped.author_file.clone(),
                                author_component: scoped.author_component.clone(),
                                author_instance_virt_id: scoped.author_instance_virt_id.clone(),
                                author_instance_source_id: scoped.author_instance_source_id.clone(),
                                original_path: scoped.original_path.clone(),
                                override_id: ov.id.clone(),
                                variant_combo: combo.clone(),
                                caller_depth: scoped.caller_depth,
                            },
                            None,
                            resolved_tokens,
                        );
                        push_property_with_shorthands(pseudo_map, &decl.name, layer, shorthand_map);
                    }
                }
                continue;
            }
            if st.variant_combos.is_empty() {
                active_blocks.push((0, Vec::new(), st));
            } else if let Some(best_combo) = best_matching_combo(&st.variant_combos, active_variants)
            {
                active_blocks.push((best_combo.len(), best_combo, st));
            } else {
                // Dormant override variant block -> record in `inactive[]`!
                for decl in &st.declarations {
                    let norm = normalize_prop_key(&decl.name);
                    let (val, tok_ref, _, _) = eval_expr_with_meta_in_variants(
                        graph,
                        eval_file,
                        &decl.value,
                        active_variants,
                        bindings,
                        resolved_tokens,
                    );
                    property_stacks
                        .entry(norm)
                        .or_default()
                        .push_inactive(InactiveAssignment {
                            reason: InactiveReason::VariantOff {
                                combos: st.variant_combos.clone(),
                            },
                            value: val,
                            raw_expr: Some(format_expr(&decl.value)),
                            token_ref: tok_ref,
                            origin: LayerOrigin::Override {
                                author_file: scoped.author_file.clone(),
                                author_component: scoped.author_component.clone(),
                                author_instance_virt_id: scoped.author_instance_virt_id.clone(),
                                author_instance_source_id: scoped.author_instance_source_id.clone(),
                                original_path: scoped.original_path.clone(),
                                override_id: ov.id.clone(),
                                variant_combo: st
                                    .variant_combos
                                    .first()
                                    .cloned()
                                    .unwrap_or_default(),
                                caller_depth: scoped.caller_depth,
                            },
                        });
                }
            }
        }
        active_blocks.sort_by_key(|(spec, _, _)| *spec);
        for (_spec, combo, st) in active_blocks {
            // Apply any mixins extended by an override block too!
            for ext in &st.extends {
                if let Some((mixin_file, mixin)) = graph.resolve_style_mixin(eval_file, ext) {
                    apply_mixin_into_stacks(
                        graph,
                        &mixin_file,
                        &ext.display(),
                        mixin,
                        active_variants,
                        bindings,
                        inherited_vars,
                        &[],
                        ancestor_all_styles,
                        shorthand_map,
                        None,
                        &mut BTreeSet::new(),
                        property_stacks,
                        pseudo_property_stacks,
                        resolved_tokens,
                    );
                }
            }
            for decl in &st.declarations {
                let norm = normalize_prop_key(&decl.name);
                let origin = LayerOrigin::Override {
                    author_file: scoped.author_file.clone(),
                    author_component: scoped.author_component.clone(),
                    author_instance_virt_id: scoped.author_instance_virt_id.clone(),
                    author_instance_source_id: scoped.author_instance_source_id.clone(),
                    original_path: scoped.original_path.clone(),
                    override_id: ov.id.clone(),
                    variant_combo: combo.clone(),
                    caller_depth: scoped.caller_depth,
                };
                let layer = build_evaluated_layer(
                    graph,
                    eval_file,
                    &decl.name,
                    &decl.value,
                    active_variants,
                    bindings,
                    inherited_vars,
                    &[],
                    origin.clone(),
                    None,
                    resolved_tokens,
                );
                // Seed explicit `inherit` ancestor value if non-inheritable
                maybe_seed_explicit_inherit(
                    &norm,
                    &layer,
                    ancestor_all_styles,
                    property_stacks,
                );
                let winning_val = layer.value.clone();
                let tok_ref = layer.token_ref.clone();
                let prop_ref = layer.prop_ref.clone();
                push_property_with_shorthands(property_stacks, &decl.name, layer, shorthand_map);
                record_select_inactive_branches(
                    graph,
                    eval_file,
                    &norm,
                    &decl.value,
                    active_target,
                    active_variants,
                    bindings,
                    &origin,
                    property_stacks,
                    resolved_tokens,
                );
                styles.insert(
                    decl.name.clone(),
                    EvaluatedValue {
                        value: winning_val,
                        origin: PropertyOrigin::Override {
                            path: scoped.original_path.clone(),
                            override_id: ov.id.clone(),
                        },
                        token_ref: tok_ref,
                        prop_ref,
                    },
                );
            }
        }
        if let Some(ref txt) = ov.text {
            let (val, tok_ref, prop_ref, _) = eval_expr_with_meta_in_variants(
                graph,
                eval_file,
                txt,
                active_variants,
                bindings,
                resolved_tokens,
            );
            text_override = Some(EvaluatedValue {
                value: val,
                origin: PropertyOrigin::Override {
                    path: scoped.original_path.clone(),
                    override_id: ov.id.clone(),
                },
                token_ref: tok_ref,
                prop_ref,
            });
        }
    }
    text_override
}

pub(super) fn seed_baselines_and_inheritance(
    style_model: Option<&dyn TargetStyleModel>,
    tag: &str,
    args: &BTreeMap<String, Value>,
    env: &EnvironmentContext,
    inherited_env: &BTreeMap<String, Vec<PropertyLayer>>,
    shorthand_map: &[(&str, &[&str])],
    property_stacks: &mut BTreeMap<String, PropertyStack>,
) {
    if let Some(model) = style_model {
        for base in model.resolve_baseline_defaults(tag, args, env) {
            let layer = PropertyLayer {
                value: base.value,
                raw_expr: base.raw_expr,
                token_ref: None,
                token_mode: None,
                prop_ref: None,
                origin: LayerOrigin::PlatformDefault {
                    platform: base.platform,
                    label: base.label,
                    tag: Some(tag.to_string()),
                },
                status: LayerStatus::Active,
                channel: None,
                layer_mode: LayerMode::Replace,
                important: false,
                caused_by: None,
                fidelity: ValueFidelity::Baseline,
            };
            push_property_with_shorthands(property_stacks, &base.name, layer, shorthand_map);
        }
    }
    for (prop, layers) in inherited_env {
        for layer in layers {
            push_property_with_shorthands(property_stacks, prop, layer.clone(), shorthand_map);
        }
    }
}

pub(super) fn maybe_seed_explicit_inherit(
    norm_prop: &str,
    layer: &PropertyLayer,
    ancestor_all_styles: &BTreeMap<String, PropertyLayer>,
    property_stacks: &mut BTreeMap<String, PropertyStack>,
) {
    let is_explicit_inherit = layer
        .raw_expr
        .as_deref()
        .or_else(|| layer.value.as_str())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("inherit"));
    if !is_explicit_inherit {
        return;
    }
    let stack = property_stacks.entry(norm_prop.to_string()).or_default();
    let has_ancestor = stack.layers.iter().any(|l| {
        matches!(
            l.origin,
            LayerOrigin::AncestorInherited { .. } | LayerOrigin::SlotAmbient { .. }
        )
    });
    if !has_ancestor {
        if let Some(anc) = ancestor_all_styles.get(norm_prop) {
            stack.push_layer(anc.clone());
        }
    }
}

pub(super) fn resolve_css_custom_var_in_value(val: &Value, inherited_vars: &BTreeMap<String, Value>) -> Value {
    let Some(s) = val.as_str() else {
        return val.clone();
    };
    let trimmed = s.trim();
    if let Some(inner) = trimmed
        .strip_prefix("var(")
        .and_then(|r| r.strip_suffix(')'))
    {
        let mut parts = inner.splitn(2, ',');
        let var_name = parts.next().unwrap_or("").trim();
        let fallback = parts.next().map(str::trim);
        if var_name.starts_with("--") {
            if let Some(found) = inherited_vars.get(var_name) {
                return found.clone();
            }
            if let Some(fb) = fallback {
                return Value::String(fb.to_string());
            }
        }
    }
    val.clone()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_evaluated_layer(
    graph: &PcGraph,
    file: &str,
    _prop_name: &str,
    expr: &Expr,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    inherited_vars: &BTreeMap<String, Value>,
    enclosing_modes: &[(String, String)],
    origin: LayerOrigin,
    caused_by: Option<OriginCause>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) -> PropertyLayer {
    let raw_formatted = format_expr(expr);
    let (_, important) = split_important_value(&raw_formatted);
    let (mut val, tok_ref, prop_ref, _) = eval_expr_with_meta_in_variants(
        graph,
        file,
        expr,
        active_variants,
        bindings,
        resolved_tokens,
    );
    // Strip trailing `!important` from string value so value comparisons & display stay clean
    if important {
        if let Some(s) = val.as_str() {
            let (clean, _) = split_important_value(s);
            val = Value::String(clean.to_string());
        }
    }
    // Resolve cascading CSS custom properties (`var(--color)`) against enclosing ancestors!
    // Paperclip parses `var(--foo)` as `Expr::Var(RefPath { segments: ["--foo"] })` OR
    // `Expr::FunctionCall { name: "var", ... }` OR raw `"var(--foo)"` strings.
    val = resolve_css_custom_var_in_value(&val, inherited_vars);
    match expr {
        Expr::Var(path) => {
            let key = path.display();
            if key.starts_with("--") {
                if let Some(found) = inherited_vars.get(&key) {
                    val = found.clone();
                }
            }
        }
        Expr::FunctionCall { name, args } if name == "var" => {
            if let Some(first) = args.first() {
                let key = format_expr(&first.value);
                if key.starts_with("--") {
                    if let Some(found) = inherited_vars.get(&key) {
                        val = found.clone();
                    }
                }
            }
        }
        _ => {}
    }

    // Record enclosing `mode:` when a token was remapped under an active mode scope
    let token_mode = if tok_ref.is_some() {
        enclosing_modes.last().map(|(m, _)| m.clone())
    } else {
        None
    };

    PropertyLayer {
        value: val,
        raw_expr: Some(raw_formatted),
        token_ref: tok_ref,
        token_mode,
        prop_ref,
        origin,
        status: LayerStatus::Active,
        channel: None,
        layer_mode: LayerMode::Replace,
        important,
        caused_by,
        fidelity: ValueFidelity::Authored,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_select_inactive_branches(
    graph: &PcGraph,
    file: &str,
    norm_prop: &str,
    expr: &Expr,
    active_target: &str,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    origin: &LayerOrigin,
    property_stacks: &mut BTreeMap<String, PropertyStack>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) {
    if let Expr::FunctionCall { name, args } = expr {
        if name.eq_ignore_ascii_case("select") {
            for arg in args {
                let Some(ref platform) = arg.name else {
                    continue;
                };
                if platform.eq_ignore_ascii_case(active_target)
                    || platform.eq_ignore_ascii_case("fallback")
                    || platform.eq_ignore_ascii_case("default")
                {
                    continue;
                }
                let (val, tok_ref, _, _) = eval_expr_with_meta_in_variants(
                    graph,
                    file,
                    &arg.value,
                    active_variants,
                    bindings,
                    resolved_tokens,
                );
                property_stacks
                    .entry(norm_prop.to_string())
                    .or_default()
                    .push_inactive(InactiveAssignment {
                        reason: InactiveReason::PlatformBranch {
                            platform: platform.clone(),
                        },
                        value: val,
                        raw_expr: Some(format_expr(&arg.value)),
                        token_ref: tok_ref,
                        origin: origin.clone(),
                    });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_mixin_into_stacks(
    graph: &PcGraph,
    file: &str,
    mixin_path: &str,
    mixin: &StyleBlock,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    inherited_vars: &BTreeMap<String, Value>,
    enclosing_modes: &[(String, String)],
    ancestor_all_styles: &BTreeMap<String, PropertyLayer>,
    shorthand_map: &[(&str, &[&str])],
    inherited_component: Option<&str>,
    visited_mixins: &mut BTreeSet<String>,
    property_stacks: &mut BTreeMap<String, PropertyStack>,
    pseudo_property_stacks: &mut BTreeMap<String, BTreeMap<String, PropertyStack>>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) {
    let active_target = graph
        .documents
        .get(file)
        .map(|d| d.effective_target())
        .unwrap_or("any");
    for ext in &mixin.extends {
        let key = format!("{file}::{}", ext.display());
        if !visited_mixins.insert(key) {
            continue;
        }
        if let Some((target_file, parent)) = graph.resolve_style_mixin(file, ext) {
            apply_mixin_into_stacks(
                graph,
                &target_file,
                &ext.display(),
                parent,
                active_variants,
                bindings,
                inherited_vars,
                enclosing_modes,
                ancestor_all_styles,
                shorthand_map,
                inherited_component,
                visited_mixins,
                property_stacks,
                pseudo_property_stacks,
                resolved_tokens,
            );
        }
    }

    for decl in &mixin.declarations {
        let norm = normalize_prop_key(&decl.name);
        let origin = match inherited_component {
            Some(comp) => LayerOrigin::InheritedComponentStyle {
                component: comp.to_string(),
                file: file.to_string(),
                style_id: format!("mixin:{mixin_path}"),
                variant_combo: Vec::new(),
            },
            None => LayerOrigin::Mixin {
                mixin_path: mixin_path.to_string(),
                file: file.to_string(),
                style_id: mixin.id.clone(),
                variant_combo: Vec::new(),
            },
        };
        let layer = build_evaluated_layer(
            graph,
            file,
            &decl.name,
            &decl.value,
            active_variants,
            bindings,
            inherited_vars,
            enclosing_modes,
            origin.clone(),
            None,
            resolved_tokens,
        );
        maybe_seed_explicit_inherit(&norm, &layer, ancestor_all_styles, property_stacks);
        push_property_with_shorthands(property_stacks, &decl.name, layer, shorthand_map);
        record_select_inactive_branches(
            graph,
            file,
            &norm,
            &decl.value,
            active_target,
            active_variants,
            bindings,
            &origin,
            property_stacks,
            resolved_tokens,
        );
    }

    // Also inspect nested variant / pseudo blocks inside `public style` mixins!
    for nested in &mixin.nested_styles {
        if let Some(ref pseudo) = nested.pseudo {
            let pseudo_map = pseudo_property_stacks.entry(pseudo.clone()).or_default();
            for decl in &nested.declarations {
                let norm = normalize_prop_key(&decl.name);
                let origin = LayerOrigin::Mixin {
                    mixin_path: mixin_path.to_string(),
                    file: file.to_string(),
                    style_id: nested.id.clone(),
                    variant_combo: Vec::new(),
                };
                let layer = build_evaluated_layer(
                    graph,
                    file,
                    &decl.name,
                    &decl.value,
                    active_variants,
                    bindings,
                    inherited_vars,
                    enclosing_modes,
                    origin.clone(),
                    None,
                    resolved_tokens,
                );
                let val_clone = layer.value.clone();
                let raw_clone = layer.raw_expr.clone();
                let tok_clone = layer.token_ref.clone();
                push_property_with_shorthands(pseudo_map, &decl.name, layer, shorthand_map);
                property_stacks
                    .entry(norm)
                    .or_default()
                    .push_inactive(InactiveAssignment {
                        reason: InactiveReason::Pseudo {
                            pseudo: pseudo.clone(),
                        },
                        value: val_clone,
                        raw_expr: raw_clone,
                        token_ref: tok_clone,
                        origin,
                    });
            }
            continue;
        }
        if let Some(combo) = best_matching_combo(&nested.variant_combos, active_variants) {
            for decl in &nested.declarations {
                let norm = normalize_prop_key(&decl.name);
                let origin = LayerOrigin::Mixin {
                    mixin_path: mixin_path.to_string(),
                    file: file.to_string(),
                    style_id: nested.id.clone(),
                    variant_combo: combo.clone(),
                };
                let layer = build_evaluated_layer(
                    graph,
                    file,
                    &decl.name,
                    &decl.value,
                    active_variants,
                    bindings,
                    inherited_vars,
                    enclosing_modes,
                    origin,
                    None,
                    resolved_tokens,
                );
                maybe_seed_explicit_inherit(&norm, &layer, ancestor_all_styles, property_stacks);
                push_property_with_shorthands(property_stacks, &decl.name, layer, shorthand_map);
            }
        } else if !nested.variant_combos.is_empty() {
            for decl in &nested.declarations {
                let norm = normalize_prop_key(&decl.name);
                let (val, tok_ref, _, _) = eval_expr_with_meta_in_variants(
                    graph,
                    file,
                    &decl.value,
                    active_variants,
                    bindings,
                    resolved_tokens,
                );
                property_stacks
                    .entry(norm)
                    .or_default()
                    .push_inactive(InactiveAssignment {
                        reason: InactiveReason::VariantOff {
                            combos: nested.variant_combos.clone(),
                        },
                        value: val,
                        raw_expr: Some(format_expr(&decl.value)),
                        token_ref: tok_ref,
                        origin: LayerOrigin::Mixin {
                            mixin_path: mixin_path.to_string(),
                            file: file.to_string(),
                            style_id: nested.id.clone(),
                            variant_combo: nested
                                .variant_combos
                                .first()
                                .cloned()
                                .unwrap_or_default(),
                        },
                    });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_style_blocks_into_stacks(
    graph: &PcGraph,
    file: &str,
    raw_styles: &[StyleBlock],
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    variant_causes: &BTreeMap<String, OriginCause>,
    prop_hops: &BTreeMap<String, Vec<PropHop>>,
    inherited_vars: &BTreeMap<String, Value>,
    enclosing_modes: &[(String, String)],
    ancestor_all_styles: &BTreeMap<String, PropertyLayer>,
    shorthand_map: &[(&str, &[&str])],
    inherited_component: Option<&str>,
    _is_instance_local: bool,
    property_stacks: &mut BTreeMap<String, PropertyStack>,
    pseudo_property_stacks: &mut BTreeMap<String, BTreeMap<String, PropertyStack>>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) {
    let active_target = graph
        .documents
        .get(file)
        .map(|d| d.effective_target())
        .unwrap_or("any");

    let mut matched: Vec<(usize, Option<Vec<String>>, &StyleBlock)> = Vec::new();
    let mut local_vars = inherited_vars.clone();

    for st in raw_styles {
        if st.global_target.is_some() {
            continue;
        }
        // Strictly isolate pseudo-element / pseudo-class blocks into `pseudo_property_stacks`
        // (and record a compact dormant cue on the main property stack!).
        if let Some(ref pseudo) = st.pseudo {
            let matched_combo = if st.variant_combos.is_empty() {
                Some(Vec::new())
            } else {
                best_matching_combo(&st.variant_combos, active_variants)
            };
            if let Some(combo) = matched_combo {
                let pseudo_map = pseudo_property_stacks.entry(pseudo.clone()).or_default();
                for decl in &st.declarations {
                    let norm = normalize_prop_key(&decl.name);
                    let origin = match inherited_component {
                        Some(comp) => LayerOrigin::InheritedComponentStyle {
                            component: comp.to_string(),
                            file: file.to_string(),
                            style_id: st.id.clone(),
                            variant_combo: combo.clone(),
                        },
                        None if combo.is_empty() => LayerOrigin::BaseStyle {
                            file: file.to_string(),
                            style_id: st.id.clone(),
                        },
                        None => LayerOrigin::VariantStyle {
                            file: file.to_string(),
                            combo: combo.clone(),
                            style_id: st.id.clone(),
                        },
                    };
                    let layer = build_evaluated_layer(
                        graph,
                        file,
                        &decl.name,
                        &decl.value,
                        active_variants,
                        bindings,
                        &local_vars,
                        enclosing_modes,
                        origin.clone(),
                        None,
                        resolved_tokens,
                    );
                    let val_clone = layer.value.clone();
                    let raw_clone = layer.raw_expr.clone();
                    let tok_clone = layer.token_ref.clone();
                    push_property_with_shorthands(pseudo_map, &decl.name, layer, shorthand_map);
                    property_stacks
                        .entry(norm)
                        .or_default()
                        .push_inactive(InactiveAssignment {
                            reason: InactiveReason::Pseudo {
                                pseudo: pseudo.clone(),
                            },
                            value: val_clone,
                            raw_expr: raw_clone,
                            token_ref: tok_clone,
                            origin,
                        });
                }
            }
            continue;
        }

        if st.variant_combos.is_empty() {
            matched.push((0, None, st));
        } else if let Some(best_combo) = best_matching_combo(&st.variant_combos, active_variants) {
            matched.push((best_combo.len(), Some(best_combo), st));
        } else {
            // Dormant variant block -> record in `inactive[]` without shadowing active layers!
            for decl in &st.declarations {
                let norm = normalize_prop_key(&decl.name);
                let (val, tok_ref, _, _) = eval_expr_with_meta_in_variants(
                    graph,
                    file,
                    &decl.value,
                    active_variants,
                    bindings,
                    resolved_tokens,
                );
                let origin = match inherited_component {
                    Some(comp) => LayerOrigin::InheritedComponentStyle {
                        component: comp.to_string(),
                        file: file.to_string(),
                        style_id: st.id.clone(),
                        variant_combo: st.variant_combos.first().cloned().unwrap_or_default(),
                    },
                    None => LayerOrigin::VariantStyle {
                        file: file.to_string(),
                        combo: st.variant_combos.first().cloned().unwrap_or_default(),
                        style_id: st.id.clone(),
                    },
                };
                property_stacks
                    .entry(norm)
                    .or_default()
                    .push_inactive(InactiveAssignment {
                        reason: InactiveReason::VariantOff {
                            combos: st.variant_combos.clone(),
                        },
                        value: val,
                        raw_expr: Some(format_expr(&decl.value)),
                        token_ref: tok_ref,
                        origin,
                    });
            }
        }
    }

    matched.sort_by_key(|(spec, _, _)| *spec);
    for (_spec, combo, st) in matched {
        // 1. Mixin extends first (lower specificity than declarations inside `st`)
        let mut visited = BTreeSet::new();
        for ext in &st.extends {
            let key = format!("{file}::{}", ext.display());
            if !visited.insert(key) {
                continue;
            }
            if let Some((mixin_file, mixin)) = graph.resolve_style_mixin(file, ext) {
                apply_mixin_into_stacks(
                    graph,
                    &mixin_file,
                    &ext.display(),
                    mixin,
                    active_variants,
                    bindings,
                    &local_vars,
                    enclosing_modes,
                    ancestor_all_styles,
                    shorthand_map,
                    inherited_component,
                    &mut visited,
                    property_stacks,
                    pseudo_property_stacks,
                    resolved_tokens,
                );
            }
        }

        // Determine if any variant in this combo has an upstream cause (e.g. outer override flipped it!)
        let combo_cause = combo.as_ref().and_then(|c| {
            c.iter()
                .find_map(|v| variant_causes.get(v).cloned())
        });

        // 2. Local declarations in `st`
        for decl in &st.declarations {
            let norm = normalize_prop_key(&decl.name);
            let origin = match (inherited_component, &combo) {
                (Some(comp), Some(c)) => LayerOrigin::InheritedComponentStyle {
                    component: comp.to_string(),
                    file: file.to_string(),
                    style_id: st.id.clone(),
                    variant_combo: c.clone(),
                },
                (Some(comp), None) => LayerOrigin::InheritedComponentStyle {
                    component: comp.to_string(),
                    file: file.to_string(),
                    style_id: st.id.clone(),
                    variant_combo: Vec::new(),
                },
                (None, Some(c)) => LayerOrigin::VariantStyle {
                    file: file.to_string(),
                    combo: c.clone(),
                    style_id: st.id.clone(),
                },
                (None, None) => LayerOrigin::BaseStyle {
                    file: file.to_string(),
                    style_id: st.id.clone(),
                },
            };

            let mut layer = build_evaluated_layer(
                graph,
                file,
                &decl.name,
                &decl.value,
                active_variants,
                bindings,
                &local_vars,
                enclosing_modes,
                origin.clone(),
                combo_cause.clone(),
                resolved_tokens,
            );
            // Attach prop-forwarding chain if this declaration bound a forwarded component prop
            if layer.caused_by.is_none() {
                if let Some(ref pref) = layer.prop_ref {
                    if let Some(hops) = prop_hops.get(pref) {
                        layer.caused_by = Some(OriginCause::PropChain {
                            prop_name: pref.clone(),
                            hops: hops.clone(),
                        });
                    }
                }
            }
            if norm.starts_with("--") {
                local_vars.insert(norm.clone(), layer.value.clone());
            }
            maybe_seed_explicit_inherit(&norm, &layer, ancestor_all_styles, property_stacks);
            push_property_with_shorthands(property_stacks, &decl.name, layer, shorthand_map);
            record_select_inactive_branches(
                graph,
                file,
                &norm,
                &decl.value,
                active_target,
                active_variants,
                bindings,
                &origin,
                property_stacks,
                resolved_tokens,
            );
        }
    }
}

pub(super) fn mark_stacked_wrapper_layers(
    model: &dyn TargetStyleModel,
    property_stacks: &mut BTreeMap<String, PropertyStack>,
) {
    for (prop, stack) in property_stacks.iter_mut() {
        if !model.is_stacked_wrapper_prop(prop) {
            continue;
        }
        let has_comp_root = stack
            .layers
            .iter()
            .any(|l| matches!(l.origin, LayerOrigin::InheritedComponentStyle { .. }));
        if !has_comp_root {
            continue;
        }
        // If an instance's own local style wrapped a component root's same visual modifier
        // (e.g. SwiftUI `.background(...)`), mark the instance layer as `Wrap` and keep the
        // inner component root layer `Active` too!
        let mut wrapped_any = false;
        for layer in &mut stack.layers {
            if matches!(
                layer.origin,
                LayerOrigin::BaseStyle { .. } | LayerOrigin::VariantStyle { .. }
            ) {
                layer.layer_mode = LayerMode::Wrap;
                layer.status = LayerStatus::Active;
                wrapped_any = true;
            }
        }
        if wrapped_any {
            if let Some(comp_layer) = stack
                .layers
                .iter_mut()
                .rev()
                .find(|l| matches!(l.origin, LayerOrigin::InheritedComponentStyle { .. }))
            {
                comp_layer.status = LayerStatus::Active;
            }
        }
    }
}

pub(super) fn attach_ineffective_hints(
    style_model: Option<&dyn TargetStyleModel>,
    parent_props: &BTreeMap<String, Value>,
    property_stacks: &mut BTreeMap<String, PropertyStack>,
) {
    let Some(model) = style_model else {
        return;
    };
    let node_props: BTreeMap<String, Value> = property_stacks
        .iter()
        .filter_map(|(k, st)| st.effective_layer().map(|l| (k.clone(), l.value.clone())))
        .collect();
    for (prop, stack) in property_stacks.iter_mut() {
        let has_authored = stack
            .layers
            .iter()
            .any(|l| l.fidelity == ValueFidelity::Authored);
        if has_authored {
            stack.ineffective = model.check_ineffective(prop, &node_props, parent_props);
        }
    }
}

