//! Brushwork entity & form component lowering (`Entity`, `Thread`, `Bone`/`Joint`, `Flow`, `Arrow`).

use std::collections::BTreeMap;

use dotwork_brushwork::book::{BookEntity, ChangeTransition, NodeTransitionConfig};
use serde_json::{Map, Value};

use paperclip::ast::*;
use paperclip::eval::eval_expr_with_props;
use paperclip::semantic::PcGraph;

use super::transitions::{
    build_node_transition_config, hold_transition_json, parse_phase_from_decls, timed_prop_json,
};
use super::{eval_style_block_with_props, expand_palette_value, expr_to_json_value};

pub(super) fn is_brushwork_form_key(k: &str) -> bool {
    matches!(
        k,
        "painting"
            | "thread"
            | "only"
            | "body"
            | "spin"
            | "still"
            | "stroke"
            | "runs"
            | "solid"
            | "palette"
    )
}

pub(super) fn is_thread_prop_key(k: &str) -> bool {
    matches!(
        k,
        "palette"
            | "width"
            | "speed"
            | "shimmer"
            | "loop"
            | "sparks"
            | "sparkCount"
            | "dotMin"
            | "dotMax"
            | "alphaMin"
            | "alphaMax"
    )
}

/// Expands 3-digit `#rgb` hex color strings to canonical 6-digit `#rrggbb` so BOTH native Rust
/// and JS `particle-shapes` (which rejects 3-digit hex) accept authored Paperclip colors cleanly.
pub(super) fn normalize_hex_str(s: &str) -> String {
    let trimmed = s.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let b = hex.as_bytes();
            return format!(
                "#{}{}{}{}{}{}",
                b[0] as char,
                b[0] as char,
                b[1] as char,
                b[1] as char,
                b[2] as char,
                b[2] as char
            );
        }
    }
    trimmed.to_string()
}

pub(super) fn normalize_hex_value(val: Value) -> Value {
    match val {
        Value::String(s) => Value::String(normalize_hex_str(&s)),
        Value::Array(arr) => Value::Array(arr.into_iter().map(normalize_hex_value).collect()),
        other => other,
    }
}

/// Normalizes Paperclip `spin: { speed, axis }` shorthand into `{ duration, axis }` matching
/// JS `particle-shapes` (`transitions.ts:964-977`) so `spin.speed` never throws in Studio preview.
pub(super) fn normalize_spin_value(val: Value) -> Value {
    let Some(obj) = val.as_object() else {
        return val;
    };
    if obj.contains_key("duration") || !obj.contains_key("speed") {
        return val;
    }
    let duration = obj
        .get("speed")
        .and_then(Value::as_f64)
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| ((1.6 / s).clamp(4.0, 48.0) * 100.0).round() / 100.0)
        .unwrap_or(18.0);
    let mut out = Map::new();
    out.insert("duration".to_string(), Value::from(duration));
    if let Some(axis) = obj
        .get("axis")
        .filter(|a| a.as_array().is_some_and(|arr| arr.len() == 3))
    {
        out.insert("axis".to_string(), axis.clone());
    }
    Value::Object(out)
}

fn positive_int_dots(val: &Value) -> Option<u64> {
    val.as_u64().or_else(|| {
        val.as_f64()
            .filter(|f| f.is_finite() && *f >= 1.0)
            .map(|f| f.round() as u64)
    })
}

/// Single-source shorthand painting synthesizer shared across inline `Entity`, `Book`-level `Entity`,
/// legacy `kind:` component entities, and non-legacy component entities.
///
/// - Explicit `painting` wins immediately.
/// - Explicit `shape` canonicalizes aliases (`sphere` -> `ball`, `torus_knot` -> `torus knot`) while
///   preserving unknown shape names so typos still fail closed at export time.
/// - `kind` (without explicit `shape`) ONLY synthesizes a procedural painting when it names a known
///   procedural shape via [`dotwork_brushwork::canonical_procedural_shape`]; semantic kinds like
///   `"landscape"` or `"character"` return `None` instead of fabricating an invalid shape.
pub(super) fn synthesize_shorthand_painting(
    explicit_painting: Option<Value>,
    explicit_shape: Option<&str>,
    explicit_kind: Option<&str>,
    primary: &Map<String, Value>,
    fallback: &Map<String, Value>,
) -> Option<Value> {
    if let Some(p) = explicit_painting
        .or_else(|| primary.get("painting").cloned())
        .or_else(|| fallback.get("painting").cloned())
    {
        return Some(p);
    }

    let get_key = |k: &str| primary.get(k).or_else(|| fallback.get(k));

    let shape_str = explicit_shape
        .map(str::to_string)
        .or_else(|| get_key("shape").and_then(Value::as_str).map(str::to_string));

    let canonical_shape: String = if let Some(s) = shape_str {
        dotwork_brushwork::canonical_procedural_shape(&s)
            .map(str::to_string)
            .unwrap_or(s)
    } else {
        let k = explicit_kind
            .or_else(|| get_key("kind").and_then(Value::as_str))?;
        dotwork_brushwork::canonical_procedural_shape(k)?.to_string()
    };

    let mut painting_spec = Map::new();
    painting_spec.insert("shape".to_string(), Value::String(canonical_shape));

    if let Some(dots) = get_key("dots")
        .or_else(|| get_key("count"))
        .and_then(positive_int_dots)
    {
        painting_spec.insert("dots".to_string(), Value::from(dots));
    }

    if let Some(cols) = get_key("colours")
        .or_else(|| get_key("colors"))
        .or_else(|| get_key("palette"))
        .cloned()
    {
        painting_spec.insert("colours".to_string(), normalize_hex_value(cols));
    } else {
        let mut colours: Vec<Value> = Vec::new();
        for ck in ["color", "ink", "core"] {
            if let Some(s) = get_key(ck).and_then(Value::as_str) {
                let sv = Value::String(normalize_hex_str(s));
                if !colours.contains(&sv) {
                    colours.push(sv);
                }
            }
        }
        if !colours.is_empty() {
            painting_spec.insert("colours".to_string(), Value::Array(colours));
        }
    }

    for &pkey in dotwork_brushwork::ALL_PROCEDURAL_PARAM_KEYS {
        if let Some(val) = get_key(pkey).cloned() {
            painting_spec.insert(pkey.to_string(), val);
        }
    }

    Some(Value::Object(painting_spec))
}

/// Strips shorthand keys that have been consumed into canonical `forms.main.painting` so the
/// lowered `BookEntity` stays clean for closed-world native validation.
pub(super) fn strip_consumed_shorthand_keys(map: &mut Map<String, Value>) {
    for k in [
        "shape", "count", "painting", "color", "ink", "core", "colours", "colors",
    ] {
        map.remove(k);
    }
    for &pkey in dotwork_brushwork::ALL_PROCEDURAL_PARAM_KEYS {
        map.remove(pkey);
    }
}

pub(super) fn lower_entity_component_with_props(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    prop_overrides: &BTreeMap<String, Expr>,
    caller_file: &str,
    inst_overrides: &[OverrideNode],
) -> BookEntity {
    let mut ent = BookEntity::default();
    let mut transition_props: Vec<(String, Value)> = Vec::new();
    let is_legacy_kind = comp
        .render
        .as_ref()
        .is_some_and(|r| r.args.iter().any(|(k, _)| k == "kind"));
    let is_thread_elem = comp.render.as_ref().is_some_and(|r| r.tag == "Thread");

    // Resolve instance-scoped `override <path> { ... }` blocks by AST element id.
    let mut overrides_by_el_id: BTreeMap<String, paperclip::ResolvedNodeOverride> = BTreeMap::new();
    if !inst_overrides.is_empty() {
        let parts = paperclip::collect_overridable_parts(graph, file, comp);
        let resolved_ov = paperclip::resolve_instance_overrides(graph, file, comp, inst_overrides);
        for part in parts {
            if let Some(node_ov) = resolved_ov.elements.get(&part.field_name) {
                overrides_by_el_id.insert(part.element_id, node_ov.clone());
            }
        }
    }

    // Build effective prop bindings (`comp.all_props()` defaults overlaid with instance overrides).
    let mut prop_bindings: BTreeMap<String, Expr> = BTreeMap::new();
    let empty_props = BTreeMap::new();
    for (ns, prop) in comp.all_props() {
        let qname = match ns {
            Some(ns_name) => format!("{ns_name}.{}", prop.name),
            None => prop.name.clone(),
        };
        let bound_expr = prop_overrides
            .get(&qname)
            .or_else(|| prop_overrides.get(&prop.name))
            .cloned()
            .or_else(|| {
                prop.default
                    .as_ref()
                    .map(|d| eval_expr_with_props(graph, file, d, &empty_props))
            });
        if let Some(expr) = bound_expr {
            prop_bindings.insert(qname, expr.clone());
            prop_bindings.entry(prop.name.clone()).or_insert(expr.clone());
            // Legacy `kind:` entities (e.g. `voyage.pc`) may still carry direct prop defaults on BookEntity.
            if is_legacy_kind {
                ent.unknown
                    .insert(prop.name.clone(), expr_to_json_value(&expr));
            }
        }
    }

    if let Some(ref render) = comp.render {
        let mut base_form = Map::new();
        let mut base_thread = Map::new();
        let root_ov = overrides_by_el_id.get(&render.id);

        // Root element args (`label`, `dots`, or legacy `kind`, `painting`, `source`)
        let mut apply_root_arg = |k: &str, resolved: &Expr| {
            if k == "painting" {
                let pval = resolve_painting_expr(resolved);
                if is_legacy_kind {
                    ent.unknown.insert(k.to_string(), pval);
                } else {
                    base_form.insert(k.to_string(), pval);
                }
            } else if k == "palette" || k == "tint" {
                let pval = expand_palette_value(expr_to_json_value(resolved));
                if is_legacy_kind {
                    ent.unknown.insert("palette".to_string(), pval);
                } else {
                    base_form.insert("palette".to_string(), pval);
                }
            } else {
                ent.unknown.insert(k.to_string(), expr_to_json_value(resolved));
            }
        };
        for (k, v) in &render.args {
            let resolved = eval_expr_with_props(graph, file, v, &prop_bindings);
            apply_root_arg(k, &resolved);
        }
        if let Some(rov) = root_ov {
            for (k, v) in &rov.attrs {
                let resolved = eval_expr_with_props(graph, caller_file, v, &empty_props);
                apply_root_arg(k, &resolved);
            }
        }

        let mut root_styles: Vec<(&str, &StyleBlock, bool)> =
            render.styles.iter().map(|s| (file, s, true)).collect();
        if let Some(rov) = root_ov {
            for s in &rov.styles {
                root_styles.push((caller_file, s, false));
            }
        }

        // Base style -> entity properties + base form (or Thread) properties
        for (style_file, style, use_comp_props) in &root_styles {
            if style.variant_combos.is_empty() {
                let bindings_ref = if *use_comp_props { &prop_bindings } else { &empty_props };
                for (k, v) in eval_style_block_with_props(graph, style_file, style, bindings_ref) {
                    if matches!(k.as_str(), "enter" | "exit" | "change") {
                        let json = hold_transition_json(graph, style_file, &v, &v);
                        transition_props.push((k, json));
                    } else if is_thread_elem && is_thread_prop_key(&k) {
                        let val = if k == "palette" {
                            expand_palette_value(expr_to_json_value(&v))
                        } else {
                            expr_to_json_value(&v)
                        };
                        base_thread.insert(k, val);
                    } else if k == "painting" {
                        let pval = resolve_painting_expr(&v);
                        if is_legacy_kind {
                            ent.unknown.insert(k, pval);
                        } else {
                            base_form.insert(k, pval);
                        }
                    } else if k == "palette" || k == "tint" {
                        let pval = expand_palette_value(expr_to_json_value(&v));
                        if is_legacy_kind {
                            ent.unknown.insert("palette".to_string(), pval);
                        } else {
                            base_form.insert("palette".to_string(), pval);
                        }
                    } else if !is_legacy_kind && is_brushwork_form_key(&k) {
                        let jv = if k == "spin" {
                            normalize_spin_value(expr_to_json_value(&v))
                        } else {
                            expr_to_json_value(&v)
                        };
                        base_form.insert(k, jv);
                    } else {
                        ent.unknown.insert(k, expr_to_json_value(&v));
                    }
                }
            }
        }
        if is_thread_elem && !base_thread.is_empty() {
            base_form.insert("thread".to_string(), Value::Object(base_thread.clone()));
        }

        // Collect variant poses (`variant gliding`, `variant surge`, `variant form = a | b`) -> `forms`
        let mut variant_order: Vec<String> = Vec::new();
        let mut variant_forms: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for variant in &comp.variants {
            match &variant.kind {
                VariantKind::Exclusive {
                    group,
                    states,
                    initial,
                    ..
                } => {
                    if is_legacy_kind && group == "form" {
                        ent.unknown
                            .insert("defaultForm".to_string(), Value::String(initial.clone()));
                    }
                    for st in states {
                        if !variant_forms.contains_key(st) {
                            variant_order.push(st.clone());
                            variant_forms.insert(st.clone(), Map::new());
                        }
                        let form_obj = variant_forms.get_mut(st).unwrap();
                        let mut v_thread = if is_thread_elem {
                            base_thread.clone()
                        } else {
                            Map::new()
                        };
                        let mut touched_thread = false;
                        for (style_file, style, use_comp_props) in &root_styles {
                            if style
                                .variant_combos
                                .iter()
                                .any(|c| c.len() == 1 && c[0] == *st)
                            {
                                let bindings_ref =
                                    if *use_comp_props { &prop_bindings } else { &empty_props };
                                for (k, v) in eval_style_block_with_props(
                                    graph,
                                    style_file,
                                    style,
                                    bindings_ref,
                                ) {
                                    if is_thread_elem && is_thread_prop_key(&k) {
                                        let val = if k == "palette" {
                                            expand_palette_value(expr_to_json_value(&v))
                                        } else {
                                            expr_to_json_value(&v)
                                        };
                                        v_thread.insert(k, val);
                                        touched_thread = true;
                                    } else {
                                        let val = if k == "painting" {
                                            resolve_painting_expr(&v)
                                        } else if k == "palette" || k == "tint" {
                                            expand_palette_value(expr_to_json_value(&v))
                                        } else if k == "spin" {
                                            normalize_spin_value(expr_to_json_value(&v))
                                        } else {
                                            expr_to_json_value(&v)
                                        };
                                        let out_k = if k == "tint" { "palette".to_string() } else { k };
                                        form_obj.insert(out_k, val);
                                    }
                                }
                            }
                        }
                        if is_thread_elem && (touched_thread || !v_thread.is_empty()) {
                            form_obj.insert("thread".to_string(), Value::Object(v_thread));
                        }
                    }
                }
                VariantKind::Boolean { name, .. } => {
                    if !variant_forms.contains_key(name) {
                        variant_order.push(name.clone());
                        variant_forms.insert(name.clone(), Map::new());
                    }
                    let form_obj = variant_forms.get_mut(name).unwrap();
                    let mut v_thread = if is_thread_elem {
                        base_thread.clone()
                    } else {
                        Map::new()
                    };
                    let mut touched_thread = false;
                    for (style_file, style, use_comp_props) in &root_styles {
                        if style
                            .variant_combos
                            .iter()
                            .any(|c| c.len() == 1 && c[0] == *name)
                        {
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in
                                eval_style_block_with_props(graph, style_file, style, bindings_ref)
                            {
                                if is_thread_elem && is_thread_prop_key(&k) {
                                    let val = if k == "palette" {
                                        expand_palette_value(expr_to_json_value(&v))
                                    } else {
                                        expr_to_json_value(&v)
                                    };
                                    v_thread.insert(k, val);
                                    touched_thread = true;
                                } else {
                                    let val = if k == "painting" {
                                        resolve_painting_expr(&v)
                                    } else if k == "palette" || k == "tint" {
                                        expand_palette_value(expr_to_json_value(&v))
                                    } else if k == "spin" {
                                        normalize_spin_value(expr_to_json_value(&v))
                                    } else {
                                        expr_to_json_value(&v)
                                    };
                                    let out_k = if k == "tint" { "palette".to_string() } else { k };
                                    form_obj.insert(out_k, val);
                                }
                            }
                        }
                    }
                    if is_thread_elem && (touched_thread || !v_thread.is_empty()) {
                        form_obj.insert("thread".to_string(), Value::Object(v_thread));
                    }
                }
            }
        }

        // Child sub-parts inside an entity (`Flow`, `Arrow`, `Bone`/`Swing` + nested `Joint`)
        // Supports per-variant overrides cleanly via Paperclip's own `style variant <v> { ... }`!
        let mut base_flows = Vec::new();
        let mut base_arrows = Vec::new();
        let mut base_swings = Vec::new();
        let mut var_flows: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        let mut var_arrows: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        let mut var_swings: BTreeMap<String, Vec<Value>> = BTreeMap::new();

        for ch in &render.children {
            if let ChildNode::Element(ch_el) = ch {
                let ch_ov = overrides_by_el_id.get(&ch_el.id);
                // `Flow`, `Arrow`/`Path` and `Bone`/`Swing` timings lower to seconds like transitions.
                let is_timed_part =
                    matches!(ch_el.tag.as_str(), "Flow" | "Arrow" | "Path" | "Bone" | "Swing");
                let part_json = |k: &str, v: &Expr| {
                    if is_timed_part {
                        timed_prop_json(k, v)
                    } else {
                        expr_to_json_value(v)
                    }
                };
                let mut arg_obj = Map::new();
                if is_legacy_kind {
                    if let Some(ref el_name) = ch_el.name {
                        arg_obj.insert("id".to_string(), Value::String(el_name.clone()));
                    }
                }
                for (k, v) in &ch_el.args {
                    arg_obj.insert(
                        k.clone(),
                        part_json(k, &eval_expr_with_props(graph, file, v, &prop_bindings)),
                    );
                }
                if let Some(cov) = ch_ov {
                    for (k, v) in &cov.attrs {
                        arg_obj.insert(
                            k.clone(),
                            part_json(k, &eval_expr_with_props(graph, caller_file, v, &empty_props)),
                        );
                    }
                }

                // Collect nested `Joint` children on `Bone`/`Swing`
                let mut joints = Vec::new();
                if matches!(ch_el.tag.as_str(), "Bone" | "Swing") {
                    for jnode in &ch_el.children {
                        if let ChildNode::Element(j_el) = jnode {
                            if j_el.tag == "Joint" {
                                let j_ov = overrides_by_el_id.get(&j_el.id);
                                let mut jobj = Map::new();
                                for (jk, jv) in &j_el.args {
                                    jobj.insert(
                                        jk.clone(),
                                        expr_to_json_value(&eval_expr_with_props(
                                            graph,
                                            file,
                                            jv,
                                            &prop_bindings,
                                        )),
                                    );
                                }
                                if let Some(jov) = j_ov {
                                    for (jk, jv) in &jov.attrs {
                                        jobj.insert(
                                            jk.clone(),
                                            expr_to_json_value(&eval_expr_with_props(
                                                graph,
                                                caller_file,
                                                jv,
                                                &empty_props,
                                            )),
                                        );
                                    }
                                }
                                for js in &j_el.styles {
                                    if js.variant_combos.is_empty() {
                                        for (jk, jv) in
                                            eval_style_block_with_props(graph, file, js, &prop_bindings)
                                        {
                                            jobj.insert(jk, expr_to_json_value(&jv));
                                        }
                                    }
                                }
                                if let Some(jov) = j_ov {
                                    for js in &jov.styles {
                                        if js.variant_combos.is_empty() {
                                            for (jk, jv) in eval_style_block_with_props(
                                                graph,
                                                caller_file,
                                                js,
                                                &empty_props,
                                            ) {
                                                jobj.insert(jk, expr_to_json_value(&jv));
                                            }
                                        }
                                    }
                                }
                                joints.push(Value::Object(jobj));
                            }
                        }
                    }
                    if !joints.is_empty() {
                        arg_obj.insert("joints".to_string(), Value::Array(joints));
                    }
                    arg_obj.remove("id");
                }

                let mut ch_styles: Vec<(&str, &StyleBlock, bool)> =
                    ch_el.styles.iter().map(|s| (file, s, true)).collect();
                if let Some(cov) = ch_ov {
                    for s in &cov.styles {
                        ch_styles.push((caller_file, s, false));
                    }
                }

                let has_base_style = ch_styles.iter().any(|(_, s, _)| s.variant_combos.is_empty());
                let variant_styles: Vec<(&str, &StyleBlock, bool)> = ch_styles
                    .iter()
                    .copied()
                    .filter(|(_, s, _)| !s.variant_combos.is_empty())
                    .collect();

                let mut base_obj = arg_obj.clone();
                for (sf, s, use_comp_props) in &ch_styles {
                    if s.variant_combos.is_empty() {
                        let bindings_ref =
                            if *use_comp_props { &prop_bindings } else { &empty_props };
                        for (k, v) in eval_style_block_with_props(graph, sf, s, bindings_ref) {
                            let val = part_json(&k, &v);
                            base_obj.insert(k, val);
                        }
                    }
                }

                let include_in_base = variant_styles.is_empty() || has_base_style;
                match ch_el.tag.as_str() {
                    "Flow" => {
                        if include_in_base {
                            base_flows.push(Value::Object(base_obj.clone()));
                        }
                        for (sf, vs, use_comp_props) in &variant_styles {
                            let mut vobj = base_obj.clone();
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in eval_style_block_with_props(graph, sf, vs, bindings_ref) {
                                let val = part_json(&k, &v);
                                vobj.insert(k, val);
                            }
                            for combo in &vs.variant_combos {
                                if combo.len() == 1 {
                                    var_flows
                                        .entry(combo[0].clone())
                                        .or_default()
                                        .push(Value::Object(vobj.clone()));
                                }
                            }
                        }
                    }
                    "Arrow" | "Path" => {
                        if include_in_base {
                            base_arrows.push(Value::Object(base_obj.clone()));
                        }
                        for (sf, vs, use_comp_props) in &variant_styles {
                            let mut vobj = base_obj.clone();
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in eval_style_block_with_props(graph, sf, vs, bindings_ref) {
                                let val = part_json(&k, &v);
                                vobj.insert(k, val);
                            }
                            for combo in &vs.variant_combos {
                                if combo.len() == 1 {
                                    var_arrows
                                        .entry(combo[0].clone())
                                        .or_default()
                                        .push(Value::Object(vobj.clone()));
                                }
                            }
                        }
                    }
                    "Bone" | "Swing" => {
                        if include_in_base {
                            base_swings.push(Value::Object(base_obj.clone()));
                        }
                        for (sf, vs, use_comp_props) in &variant_styles {
                            let mut vobj = base_obj.clone();
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in eval_style_block_with_props(graph, sf, vs, bindings_ref) {
                                let val = part_json(&k, &v);
                                vobj.insert(k, val);
                            }
                            for combo in &vs.variant_combos {
                                if combo.len() == 1 {
                                    var_swings
                                        .entry(combo[0].clone())
                                        .or_default()
                                        .push(Value::Object(vobj.clone()));
                                }
                            }
                        }
                    }
                    other => {
                        ent.unknown
                            .insert(other.to_lowercase(), Value::Object(base_obj));
                    }
                }
            }
        }

        if is_legacy_kind {
            if !base_flows.is_empty() {
                ent.unknown
                    .insert("flows".to_string(), Value::Array(base_flows.clone()));
            }
            if !base_arrows.is_empty() {
                ent.unknown
                    .insert("arrows".to_string(), Value::Array(base_arrows.clone()));
            }
            if !base_swings.is_empty() {
                ent.unknown
                    .insert("swing".to_string(), Value::Array(base_swings.clone()));
            }
            let empty_map = Map::new();
            let mut forms_map = Map::new();
            // Synthesize canonical `forms.main` ONLY when this entity has a painting or a known
            // procedural shape; semantic kinds (`landscape`, `character`) remain JS shorthand
            // entities so export classifies them honestly as `brushwork-js` without inventing
            // invalid shapes.
            if let Some(painting_val) =
                synthesize_shorthand_painting(None, None, None, &ent.unknown, &empty_map)
            {
                let mut main_form = Map::new();
                main_form.insert("painting".to_string(), painting_val);
                for fkey in ["spin", "stroke", "runs", "palette"] {
                    if let Some(val) = ent.unknown.get(fkey).cloned() {
                        let norm = if fkey == "spin" {
                            normalize_spin_value(val)
                        } else {
                            val
                        };
                        main_form.insert(fkey.to_string(), norm);
                    }
                }
                if !base_flows.is_empty() {
                    main_form.insert("flows".to_string(), Value::Array(base_flows.clone()));
                }
                if !base_arrows.is_empty() {
                    main_form.insert("arrows".to_string(), Value::Array(base_arrows.clone()));
                }
                if !base_swings.is_empty() {
                    main_form.insert("swing".to_string(), Value::Array(base_swings.clone()));
                }
                forms_map.insert("main".to_string(), Value::Object(main_form));
                strip_consumed_shorthand_keys(&mut ent.unknown);
                for fkey in ["spin", "stroke", "runs", "arrows", "swing"] {
                    ent.unknown.remove(fkey);
                }
            }
            for vname in variant_order {
                if let Some(mut fm) = variant_forms.remove(&vname) {
                    if let Some(fl) = var_flows.remove(&vname) {
                        fm.insert("flows".to_string(), Value::Array(fl));
                    }
                    if let Some(ar) = var_arrows.remove(&vname) {
                        fm.insert("arrows".to_string(), Value::Array(ar));
                    }
                    if let Some(sw) = var_swings.remove(&vname) {
                        fm.insert("swing".to_string(), Value::Array(sw));
                    }
                    if !fm.is_empty() {
                        forms_map.insert(vname, Value::Object(fm));
                    }
                }
            }
            if !forms_map.is_empty() {
                ent.unknown
                    .insert("forms".to_string(), Value::Object(forms_map));
            }
        } else {
            // Synthesize canonical `base_form["painting"]` via the single shared helper.
            if !base_form.contains_key("painting")
                && !base_form.contains_key("thread")
                && !base_form.contains_key("body")
            {
                if let Some(painting_val) =
                    synthesize_shorthand_painting(None, None, None, &base_form, &ent.unknown)
                {
                    strip_consumed_shorthand_keys(&mut base_form);
                    strip_consumed_shorthand_keys(&mut ent.unknown);
                    base_form.remove("kind");
                    base_form.insert("painting".to_string(), painting_val);
                }
            }
            if !base_flows.is_empty() {
                base_form.insert("flows".to_string(), Value::Array(base_flows));
            }
            if !base_arrows.is_empty() {
                base_form.insert("arrows".to_string(), Value::Array(base_arrows));
            }
            if !base_swings.is_empty() {
                base_form.insert("swing".to_string(), Value::Array(base_swings));
            }
            let mut forms_map = Map::new();
            if !base_form.is_empty() {
                forms_map.insert("main".to_string(), Value::Object(base_form.clone()));
            }
            for vname in variant_order {
                if let Some(mut fm) = variant_forms.remove(&vname) {
                    if let Some(fl) = var_flows.remove(&vname) {
                        fm.insert("flows".to_string(), Value::Array(fl));
                    }
                    if let Some(ar) = var_arrows.remove(&vname) {
                        fm.insert("arrows".to_string(), Value::Array(ar));
                    }
                    if let Some(sw) = var_swings.remove(&vname) {
                        fm.insert("swing".to_string(), Value::Array(sw));
                    }
                    // Inherit `base_form` geometry & defaults into partial or newly-created variants so
                    // adding a variant (`+ Variant`) or overriding only paint/density/palette never drops
                    // `painting`/`body`/`thread`/`flows`/`arrows`/`swing` and breaks `said.js`.
                    let mut merged = base_form.clone();
                    let fm_has_painting = fm.contains_key("painting");
                    let fm_has_body = fm.contains_key("body");
                    let fm_has_thread = fm.contains_key("thread");
                    if fm_has_painting && !fm_has_body {
                        merged.remove("body");
                    }
                    if fm_has_body && !fm_has_painting {
                        merged.remove("painting");
                    }
                    if fm_has_thread && !fm_has_painting && !fm_has_body {
                        merged.remove("painting");
                        merged.remove("body");
                    }
                    for (k, v) in fm {
                        merged.insert(k, v);
                    }
                    if !merged.is_empty() {
                        forms_map.insert(vname, Value::Object(merged));
                    }
                }
            }
            if !forms_map.is_empty() {
                ent.unknown
                    .insert("forms".to_string(), Value::Object(forms_map));
            }
        }
    }

    // Component-level `transition` declarations -> `NodeTransitionConfig`
    for tr in &comp.transitions {
        // `transition * -> enter extends theme.motion.starlight { delay: 200ms }`: the preset's
        // props (resolved in the preset's own file) come first, then local overrides win.
        let base = tr.extends.as_ref().and_then(|p| graph.resolve_transition(file, p));
        let mut decls: Vec<(&str, &Decl)> = Vec::new();
        if let Some((base_file, base_tr)) = &base {
            decls.extend(base_tr.props.iter().map(|d| (base_file.as_str(), d)));
        }
        decls.extend(tr.props.iter().map(|d| (file, d)));
        if tr.from == "*" && (tr.to == "enter" || tr.to == "present") {
            if let Some(ov) = parse_phase_from_decls(graph, &decls) {
                ent.transition
                    .get_or_insert_with(NodeTransitionConfig::default)
                    .enter = Some(ov);
            }
        } else if tr.to == "exit" || tr.to == "absent" {
            if let Some(ov) = parse_phase_from_decls(graph, &decls) {
                ent.transition
                    .get_or_insert_with(NodeTransitionConfig::default)
                    .exit = Some(ov);
            }
        } else {
            let mut values = Map::new();
            let mut kind = "River".to_string();
            for &(file, d) in &decls {
                let resolved = graph.resolve_expr(file, &d.value);
                if d.name == "family" || d.name == "kind" {
                    if let Some(s) = resolved.as_str_like() {
                        kind = s.to_string();
                    }
                } else {
                    values.insert(d.name.clone(), timed_prop_json(&d.name, &resolved));
                }
            }
            ent.transition
                .get_or_insert_with(NodeTransitionConfig::default)
                .change = Some(ChangeTransition {
                kind,
                values,
                unknown: Map::new(),
            });
        }
    }

    if !transition_props.is_empty() {
        let cfg = build_node_transition_config(&transition_props);
        let slot = ent
            .transition
            .get_or_insert_with(NodeTransitionConfig::default);
        if cfg.enter.is_some() {
            slot.enter = cfg.enter;
        }
        if cfg.exit.is_some() {
            slot.exit = cfg.exit;
        }
        if cfg.change.is_some() {
            slot.change = cfg.change;
        }
    }

    ent
}

/// Convert `asset("sources/boat.png", layer: "subject")`, `asset("paintings/starry.sky.json")`,
/// or `"src.subject"` into the canonical painting key used inside `book.paintings`.
pub(super) fn resolve_painting_expr(expr: &Expr) -> Value {
    if let Expr::FunctionCall { name, args } = expr {
        if name == "asset" {
            let src_path = args
                .first()
                .and_then(|a| a.value.as_str_like())
                .unwrap_or("artwork");
            if let Some(rest) = src_path.strip_prefix("paintings/") {
                let key = rest.strip_suffix(".json").unwrap_or(rest);
                return Value::String(key.to_string());
            }
            let stem = std::path::Path::new(src_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("artwork");
            let layer = args
                .iter()
                .find(|a| a.name.as_deref() == Some("layer"))
                .and_then(|a| a.value.as_str_like());
            let key = match layer {
                Some(l) if !l.is_empty() => format!("src.{stem}.{l}"),
                _ => format!("src.{stem}"),
            };
            return Value::String(key);
        }
    }
    expr_to_json_value(expr)
}

