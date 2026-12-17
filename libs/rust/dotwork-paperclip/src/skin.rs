//! `target dotwork/skin` lowerer and reverse `.pc` emitter.
//!
//! Lowers a Paperclip component + imported shared theme tokens/styles directly into canonical
//! `dotwork_runtime::core::skin::Skin` (`dotwork.skin/v1`), validates it strictly through
//! `dotwork_runtime::schema::skin::Skin::validate`, and converts any `dotwork_runtime::core::skin::Skin` back
//! into clean idiomatic `.pc` AST for `.pc` source export.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dotwork_runtime::core::skin::{
    Blend, BlendStop, Capability, ColorMixSpace, ColorSpace, Edge, FeedbackResize, Layer,
    MotionSpec, Param, ParamCost, ParamType, Pass, PassKind, PassOutput, PassStage, RuntimeClass,
    Scene, Signal, SignalKind, Skin, Slot, SlotKind, State, TemporalMode, Transition,
};
use serde_json::{Map, Value};

use paperclip::ast::*;
use paperclip::semantic::PcGraph;

const AMBIENT_DRIVERS: &[&str] = &["aspect", "pointer.x", "pointer.y", "pointer.down"];

/// Lower a `target dotwork/skin` `.pc` graph into a validated canonical `dotwork.skin/v1` [`Skin`].
/// If `component_name` is `None`, lowers the first public component (or first component).
pub fn lower_skin(graph: &PcGraph, component_name: Option<&str>) -> Result<Skin, String> {
    lower_skin_with_overrides(graph, component_name, &graph.entry, &[])
}

/// Lower a `target dotwork/skin` `.pc` graph with instance-scoped Paperclip `override` blocks
/// applied to root params/variants/layers and named child `Slot` / `Pass` elements.
pub fn lower_skin_with_overrides(
    graph: &PcGraph,
    component_name: Option<&str>,
    caller_file: &str,
    inst_overrides: &[OverrideNode],
) -> Result<Skin, String> {
    let doc = graph.entry_doc()?;
    let target = doc.effective_target();
    if target != "dotwork/skin" {
        return Err(format!(
            "expected `target dotwork/skin`, found `target {target}`"
        ));
    }

    let comp = match component_name {
        Some(name) => doc
            .components
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| format!("component `{name}` not found in `{}`", graph.entry))?,
        None => doc
            .components
            .iter()
            .find(|c| c.is_public)
            .or_else(|| doc.components.first())
            .ok_or_else(|| format!("no component found in `{}`", graph.entry))?,
    };

    let render = comp
        .render
        .as_ref()
        .ok_or_else(|| format!("component `{}` has no `render` block", comp.name))?;

    let id = comp
        .doc
        .as_ref()
        .and_then(|d| d.string_annotation("id"))
        .unwrap_or_else(|| to_kebab_case(&comp.name));
    let name = comp
        .doc
        .as_ref()
        .and_then(|d| d.string_annotation("label"))
        .unwrap_or_else(|| comp.name.clone());
    let about = comp
        .doc
        .as_ref()
        .map(|d| d.text.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut skin = Skin {
        format: "dotwork.skin".to_string(),
        version: 1,
        id,
        name,
        about,
        runtime_class: RuntimeClass::SandboxedGpu,
        temporal: TemporalMode::OnDemand,
        mix_space: ColorMixSpace::Oklab,
        capabilities: Vec::new(),
        sizes: Vec::new(),
        slots: Vec::new(),
        params: Vec::new(),
        signals: Vec::new(),
        layers: Vec::new(),
        states: Vec::new(),
        transitions: Vec::new(),
        default_transitions: None,
        scenes: Vec::new(),
        passes: Vec::new(),
        edges: Vec::new(),
        output: None,
        extra: Map::new(),
    };

    // 1. Root `Skin(...)` arguments
    for (k, v) in &render.args {
        let resolved = graph.resolve_expr(&graph.entry, v);
        match k.as_str() {
            "temporal" => {
                if let Some(s) = resolved.as_str_like() {
                    skin.temporal = match s {
                        "continuous" => TemporalMode::Continuous,
                        _ => TemporalMode::OnDemand,
                    };
                }
            }
            "mixSpace" | "mix_space" => {
                if let Some(s) = resolved.as_str_like() {
                    skin.mix_space = match s {
                        "srgb" => ColorMixSpace::Srgb,
                        _ => ColorMixSpace::Oklab,
                    };
                }
            }
            "runtimeClass" | "runtime_class" => {
                if let Some(s) = resolved.as_str_like() {
                    skin.runtime_class = match s {
                        "brushwork" => RuntimeClass::Brushwork,
                        "web-frame" => RuntimeClass::WebFrame,
                        _ => RuntimeClass::SandboxedGpu,
                    };
                }
            }
            "sizes" => {
                if let Expr::List(items) = resolved {
                    skin.sizes = items
                        .iter()
                        .filter_map(|i| i.as_str_like().map(str::to_string))
                        .collect();
                }
            }
            "output" => {
                skin.output = resolved.as_str_like().map(str::to_string);
            }
            _ => {}
        }
    }

    // 2. Props (top-level + component `namespace` blocks) -> Params, plus canonical key map
    let mut prop_key_map: BTreeMap<String, String> = BTreeMap::new();
    for (ns, prop) in comp.all_props() {
        let param = lower_prop_to_param(graph, &graph.entry, ns, prop)?;
        prop_key_map.insert(prop.name.clone(), param.id.clone());
        if let Some(ns_name) = ns {
            prop_key_map.insert(format!("{ns_name}.{}", prop.name), param.id.clone());
        }
        skin.params.push(param);
    }

    // 2b. Resolve instance-scoped `override` blocks by element id
    let mut overrides_by_el_id: BTreeMap<String, paperclip::ResolvedNodeOverride> = BTreeMap::new();
    let mut root_override_variants: Vec<String> = Vec::new();
    if !inst_overrides.is_empty() {
        let parts = paperclip::collect_overridable_parts(graph, &graph.entry, comp);
        let resolved_ov =
            paperclip::resolve_instance_overrides(graph, &graph.entry, comp, inst_overrides);
        root_override_variants = resolved_ov.root_variants.clone();
        for part in parts {
            if let Some(node_ov) = resolved_ov.elements.get(&part.field_name) {
                overrides_by_el_id.insert(part.element_id, node_ov.clone());
            }
        }
    }
    let root_ov = overrides_by_el_id.get(&render.id);
    if let Some(rov) = root_ov {
        let mut apply_param_override = |k: &str, val: Value| {
            let canonical = prop_key_map.get(k).cloned().unwrap_or_else(|| k.to_string());
            if let Some(param) = skin.params.iter_mut().find(|p| p.id == canonical) {
                param.default = val;
            }
        };
        for (k, v) in &rov.attrs {
            let ev = graph.resolve_expr(caller_file, v);
            apply_param_override(k, expr_to_json_value(&ev));
        }
        for sb in &rov.styles {
            if sb.variant_combos.is_empty() {
                for (k, v) in graph.flatten_style_block(caller_file, sb) {
                    apply_param_override(&k, expr_to_json_value(&v));
                }
            }
        }
    }

    // 3. Slots and Passes from `render Skin { ... }` children (honoring named `override` blocks)
    let mut caps = BTreeSet::new();
    for child in &render.children {
        if let ChildNode::Element(el) = child {
            let effective_el_owned;
            let eff_el = if let Some(ch_ov) = overrides_by_el_id.get(&el.id) {
                let mut cloned = el.clone();
                for (k, v) in &ch_ov.attrs {
                    let ev = graph.resolve_expr(caller_file, v);
                    if let Some(existing) = cloned.args.iter_mut().find(|(ak, _)| ak == k) {
                        existing.1 = ev;
                    } else {
                        cloned.args.push((k.clone(), ev));
                    }
                }
                for sb in &ch_ov.styles {
                    if sb.variant_combos.is_empty() {
                        for (k, v) in graph.flatten_style_block(caller_file, sb) {
                            if let Some(existing) = cloned.args.iter_mut().find(|(ak, _)| ak == &k) {
                                existing.1 = v;
                            } else {
                                cloned.args.push((k, v));
                            }
                        }
                    }
                }
                effective_el_owned = cloned;
                &effective_el_owned
            } else {
                el
            };
            match eff_el.tag.as_str() {
                "Slot" => {
                    skin.slots.push(lower_slot(graph, &graph.entry, eff_el)?);
                }
                "Pass" => {
                    let (pass, edges) = lower_pass(graph, &graph.entry, eff_el)?;
                    match pass.kind {
                        PassKind::Wgsl => {
                            caps.insert("wgsl");
                        }
                        PassKind::Brushwork => {
                            caps.insert("brushwork-gpu");
                            skin.runtime_class = RuntimeClass::Brushwork;
                        }
                        PassKind::WebFrame => {
                            caps.insert("web-frame");
                            skin.runtime_class = RuntimeClass::WebFrame;
                        }
                        _ => {}
                    }
                    skin.passes.push(pass);
                    skin.edges.extend(edges);
                }
                _ => {}
            }
        }
    }
    for cap in caps {
        skin.capabilities.push(match cap {
            "brushwork-gpu" => Capability::BrushworkGpu,
            "web-frame" => Capability::WebFrame,
            _ => Capability::Wgsl,
        });
    }

    // 4. Collect single-variant AND multi-variant combo style declarations on root `Skin` element
    //    (resolving namespaced keys like `flow.lines` -> `lines`), plus root instance `override` styles.
    let mut variant_values: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    let mut combo_values: Vec<(Vec<String>, BTreeMap<String, Value>)> = Vec::new();
    let mut all_root_styles: Vec<(&str, &StyleBlock)> = render
        .styles
        .iter()
        .map(|s| (graph.entry.as_str(), s))
        .collect();
    if let Some(rov) = root_ov {
        for s in &rov.styles {
            all_root_styles.push((caller_file, s));
        }
    }
    for (style_file, style) in &all_root_styles {
        let flat = graph.flatten_style_block(style_file, style);
        for and_group in &style.variant_combos {
            if and_group.len() == 1 {
                let vname = &and_group[0];
                let entry = variant_values.entry(vname.clone()).or_default();
                for (k, v) in &flat {
                    let canonical = prop_key_map.get(k).cloned().unwrap_or_else(|| k.clone());
                    entry.insert(canonical, expr_to_json_value(v));
                }
            } else if and_group.len() > 1 {
                let mut resolved_map = BTreeMap::new();
                for (k, v) in &flat {
                    let canonical = prop_key_map.get(k).cloned().unwrap_or_else(|| k.clone());
                    resolved_map.insert(canonical, expr_to_json_value(v));
                }
                if !resolved_map.is_empty() {
                    combo_values.push((and_group.clone(), resolved_map));
                }
            }
        }
    }
    let root_variant_acts = paperclip::resolve_variant_activations(comp, &root_override_variants);

    // 5. Exclusive variants -> Layers + States; Boolean variants -> States (if triggered/transitioned) or Scenes
    let mut state_to_layer: BTreeMap<String, String> = BTreeMap::new();
    let mut claimed_dials: BTreeSet<String> = BTreeSet::new();
    let mut signal_ids = BTreeSet::new();
    for variant in &comp.variants {
        match &variant.kind {
            VariantKind::Exclusive {
                group,
                states,
                initial,
                ..
            } => {
                let mut owned_dials = BTreeSet::new();
                for state_id in states {
                    let values = variant_values.get(state_id).cloned().unwrap_or_default();
                    for k in values.keys() {
                        if !claimed_dials.contains(k) {
                            owned_dials.insert(k.clone());
                        }
                    }
                }
                for k in &owned_dials {
                    claimed_dials.insert(k.clone());
                }
                for state_id in states {
                    let mut values = variant_values.get(state_id).cloned().unwrap_or_default();
                    values.retain(|k, _| owned_dials.contains(k));
                    state_to_layer.insert(state_id.clone(), group.clone());
                    skin.states.push(State {
                        id: state_id.clone(),
                        label: None,
                        layer: Some(group.clone()),
                        values,
                        extra: Map::new(),
                    });
                }
                let effective_initial = root_variant_acts
                    .exclusive_variants
                    .get(group)
                    .cloned()
                    .unwrap_or_else(|| initial.clone());
                skin.layers.push(Layer {
                    id: group.clone(),
                    label: None,
                    owns: owned_dials.into_iter().collect(),
                    initial: Some(effective_initial),
                    blend: None,
                    extra: Map::new(),
                });
            }
            VariantKind::Boolean { name, triggers } => {
                // Collect cue/tap triggers from `variant calm trigger { tap }`
                let mut trigger_cue: Option<String> = None;
                for combo in triggers {
                    for atom in combo {
                        match atom {
                            TriggerAtom::Reference(r) => {
                                trigger_cue = Some(r.display());
                            }
                            TriggerAtom::Call { name: fn_name, args } if fn_name == "cue" => {
                                if let Some(s) = args.first().and_then(|a| a.value.as_str_like()) {
                                    trigger_cue = Some(s.to_string());
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let has_transition = comp
                    .transitions
                    .iter()
                    .any(|t| t.from == *name || t.to == *name);

                let values = variant_values.get(name).cloned().unwrap_or_default();
                let unclaimed_owns: Vec<String> = values
                    .keys()
                    .filter(|k| !claimed_dials.contains(*k))
                    .cloned()
                    .collect();
                if (trigger_cue.is_some() || has_transition) && !unclaimed_owns.is_empty() {
                    // Interactive Paperclip variant -> State pair (`base` <-> `<name>`) on its own disjoint layer!
                    let layer_id = format!("{name}_state");
                    for k in &unclaimed_owns {
                        claimed_dials.insert(k.clone());
                    }
                    let mut base_vals = BTreeMap::new();
                    let mut layer_vals = BTreeMap::new();
                    for k in &unclaimed_owns {
                        if let Some(p) = skin.params.iter().find(|p| p.id == *k) {
                            base_vals.insert(k.clone(), p.default.clone());
                        }
                        if let Some(v) = values.get(k) {
                            layer_vals.insert(k.clone(), v.clone());
                        }
                    }
                    let base_state_id = if state_to_layer.contains_key("base") {
                        format!("{name}_base")
                    } else {
                        "base".to_string()
                    };
                    state_to_layer.insert(base_state_id.clone(), layer_id.clone());
                    state_to_layer.insert(name.clone(), layer_id.clone());
                    skin.states.push(State {
                        id: base_state_id.clone(),
                        label: Some("Default".to_string()),
                        layer: Some(layer_id.clone()),
                        values: base_vals,
                        extra: Map::new(),
                    });
                    skin.states.push(State {
                        id: name.clone(),
                        label: Some(humanize_id(name)),
                        layer: Some(layer_id.clone()),
                        values: layer_vals,
                        extra: Map::new(),
                    });
                    skin.layers.push(Layer {
                        id: layer_id.clone(),
                        label: Some(humanize_id(name)),
                        owns: unclaimed_owns,
                        initial: Some(base_state_id),
                        blend: None,
                        extra: Map::new(),
                    });
                    if let Some(cue) = trigger_cue {
                        if signal_ids.insert(cue.clone()) {
                            skin.signals.push(Signal {
                                id: cue.clone(),
                                label: Some(humanize_id(&cue)),
                                kind: SignalKind::Cue,
                                value_type: None,
                                min: None,
                                max: None,
                                options: None,
                                extra: Map::new(),
                            });
                        }
                    }
                } else {
                    let mut params = BTreeMap::new();
                    let mut scene_states = BTreeMap::new();
                    for (k, v) in values {
                        if let Some(s) = v.as_str() {
                            if state_to_layer.get(s).map(String::as_str) == Some(k.as_str()) {
                                scene_states.insert(k, s.to_string());
                                continue;
                            }
                        }
                        params.insert(k, v);
                    }
                    skin.scenes.push(Scene {
                        id: name.clone(),
                        label: humanize_id(name),
                        params,
                        states: scene_states,
                        transition: None,
                        extra: Map::new(),
                    });
                }
            }
        }
    }

    // 6. Transitions + inferred Cue signals
    for tr in &comp.transitions {
        if let Some(ref trig) = tr.on_trigger {
            if signal_ids.insert(trig.clone()) {
                skin.signals.push(Signal {
                    id: trig.clone(),
                    label: Some(humanize_id(trig)),
                    kind: SignalKind::Cue,
                    value_type: None,
                    min: None,
                    max: None,
                    options: None,
                    extra: Map::new(),
                });
            }
        }

        let from = if tr.from == "*" { "base".to_string() } else { tr.from.clone() };
        let to = if tr.to == "*" { "base".to_string() } else { tr.to.clone() };
        let layer = state_to_layer
            .get(&from)
            .or_else(|| state_to_layer.get(&to))
            .cloned();
        let motion = lower_transition_motion(graph, &graph.entry, &tr.props);

        // If the target variant declared a `trigger { tap }`, attach `when: Some("tap")` automatically
        let inferred_when = tr.on_trigger.clone().or_else(|| {
            comp.variants.iter().find_map(|v| {
                if let VariantKind::Boolean { name, triggers } = &v.kind {
                    if *name == from || *name == to {
                        for combo in triggers {
                            for atom in combo {
                                if let TriggerAtom::Reference(r) = atom {
                                    return Some(r.display());
                                }
                            }
                        }
                    }
                }
                None
            })
        });

        skin.transitions.push(Transition {
            from: from.clone(),
            to: to.clone(),
            layer: layer.clone(),
            when: inferred_when.clone(),
            motion: motion.clone(),
            interruptible: None,
            extra: Map::new(),
        });
        if tr.bidirectional {
            skin.transitions.push(Transition {
                from: to,
                to: from,
                layer,
                when: inferred_when,
                motion,
                interruptible: None,
                extra: Map::new(),
            });
        }
    }

    // 7. Blends -> Layer.blend + inferred Driver signals
    for blend in &comp.blends {
        if !AMBIENT_DRIVERS.contains(&blend.driver.as_str())
            && signal_ids.insert(blend.driver.clone())
        {
            skin.signals.push(Signal {
                id: blend.driver.clone(),
                label: Some(humanize_id(&blend.driver)),
                kind: SignalKind::Driver,
                value_type: Some(ParamType::Number),
                min: Some(0.0),
                max: Some(1.0),
                options: None,
                extra: Map::new(),
            });
        }

        let target_layer_id = blend
            .stops
            .first()
            .and_then(|s| state_to_layer.get(&s.state))
            .cloned();
        let stops: Vec<BlendStop> = blend
            .stops
            .iter()
            .map(|s| BlendStop {
                at: s.at.as_f64().unwrap_or(0.0),
                state: s.state.clone(),
                extra: Map::new(),
            })
            .collect();
        if let Some(layer_id) = target_layer_id {
            if let Some(layer) = skin.layers.iter_mut().find(|l| l.id == layer_id) {
                layer.blend = Some(Blend {
                    input: blend.driver.clone(),
                    stops,
                    extra: Map::new(),
                });
            }
        }
    }

    // 7b. Deterministic multi-variant combo overrides (`style variant a + b { ... }`)
    //     Ordered by arity (more specific combos win) preserving declaration order on ties.
    if !combo_values.is_empty() {
        combo_values.sort_by_key(|(variants, _)| variants.len());
        let combos_json: Vec<Value> = combo_values
            .iter()
            .map(|(variants, values)| {
                let mut merged = BTreeMap::new();
                // Deterministic cascade: single-variant overrides in combo order, then combo override
                for vname in variants {
                    if let Some(single) = variant_values.get(vname) {
                        for (k, v) in single {
                            merged.insert(k.clone(), v.clone());
                        }
                    }
                }
                for (k, v) in values {
                    merged.insert(k.clone(), v.clone());
                }
                serde_json::json!({
                    "variants": variants,
                    "overrides": values,
                    "resolved": merged,
                })
            })
            .collect();
        let extra_obj = skin
            .extra
            .entry("extra".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(map) = extra_obj {
            map.insert("variantCombos".to_string(), Value::Array(combos_json));
        }
    }

    // Validate against both `dotwork-core` (hard errors; `default-off-step` is a warning like in dotwork-schema)
    // and strict `dotwork-schema`.
    let core_errors: Vec<_> = skin
        .validate()
        .into_iter()
        .filter(|i| i.code != "default-off-step")
        .collect();
    if !core_errors.is_empty() {
        let msgs: Vec<String> = core_errors
            .into_iter()
            .map(|i| format!("[{}] {}", i.code, i.message))
            .collect();
        return Err(format!("skin core validation failed: {}", msgs.join("; ")));
    }

    let json = serde_json::to_string(&skin)
        .map_err(|e| format!("failed to serialize lowered skin: {e}"))?;
    let schema_skin = dotwork_runtime::schema::skin::Skin::from_json(&json)
        .map_err(|e| format!("schema skin decode failed: {e}"))?;
    let checked = schema_skin.validate();
    if !checked.is_ok() {
        return Err(format!(
            "skin schema validation failed: {}",
            checked.problems.join("; ")
        ));
    }

    Ok(skin)
}

fn lower_prop_to_param(
    graph: &PcGraph,
    file: &str,
    namespace: Option<&str>,
    prop: &PropDecl,
) -> Result<Param, String> {
    let inferred_type = graph.infer_prop_type(file, prop);
    let param_type = match inferred_type.as_str() {
        "number" | "angle" => ParamType::Number,
        "color" => ParamType::Color,
        "bool" | "boolean" => ParamType::Bool,
        "choice" | "enum" => ParamType::Choice,
        "seed" => ParamType::Seed,
        "vec2" => ParamType::Vec2,
        other => {
            return Err(format!(
                "unsupported `dotwork/skin` prop type `{other}` on prop `{}`",
                prop.name
            ))
        }
    };

    let raw_default = prop
        .default
        .as_ref()
        .ok_or_else(|| format!("skin prop `{}` requires a default value", prop.name))?;
    let default_expr = graph.resolve_expr(file, raw_default);
    let default = expr_to_json_value(&default_expr);

    let mut id = prop.name.clone();
    let mut min = None;
    let mut max = None;
    let mut step = None;
    let mut wrap = None;
    let mut unit = default_expr.unit().map(str::to_string);
    let mut options = None;
    let mut role = None;
    let mut cost = ParamCost::Live;
    let mut label = prop
        .doc
        .as_ref()
        .and_then(|d| d.string_annotation("label"));
    let mut group = prop
        .doc
        .as_ref()
        .and_then(|d| d.string_annotation("group"))
        .or_else(|| namespace.map(humanize_id));
    let mut hidden = prop
        .doc
        .as_ref()
        .and_then(|d| d.bool_annotation("hidden"))
        .unwrap_or(false);
    let mut sweet = prop
        .doc
        .as_ref()
        .and_then(|d| d.annotation("sweet"))
        .map(|ann| {
            if ann.args.len() == 1 {
                let resolved = graph.resolve_expr(file, &ann.args[0].value);
                if let Expr::List(items) = resolved {
                    return items.iter().map(expr_to_json_value).collect::<Vec<_>>();
                }
            }
            ann.args
                .iter()
                .map(|a| expr_to_json_value(&graph.resolve_expr(file, &a.value)))
                .collect::<Vec<_>>()
        });

    for c in &prop.constraints {
        let val = graph.resolve_expr(file, &c.value);
        match c.name.as_str() {
            "bind" => {
                if let Some(s) = val.as_str_like() {
                    id = s.to_string();
                }
            }
            "range" => {
                if let Expr::Range { min: lo, max: hi } = val {
                    min = lo.as_f64();
                    max = hi.as_f64();
                } else if let Expr::List(items) = val {
                    if items.len() == 2 {
                        min = items[0].as_f64();
                        max = items[1].as_f64();
                    }
                }
            }
            "sweet" => {
                if let Expr::Range { min: lo, max: hi } = val {
                    sweet = Some(vec![expr_to_json_value(&lo), expr_to_json_value(&hi)]);
                } else if let Expr::List(items) = val {
                    sweet = Some(items.iter().map(expr_to_json_value).collect());
                }
            }
            "label" => label = val.as_str_like().map(str::to_string),
            "group" => group = val.as_str_like().map(str::to_string),
            "hidden" => {
                if let Expr::Bool(b) = val {
                    hidden = b;
                }
            }
            "min" => min = val.as_f64(),
            "max" => max = val.as_f64(),
            "step" => step = val.as_f64(),
            "wrap" => wrap = val.as_f64(),
            "unit" => unit = val.as_str_like().map(str::to_string),
            "role" => role = val.as_str_like().map(str::to_string),
            "cost" => {
                if let Some(s) = val.as_str_like() {
                    cost = match s {
                        "bake" => ParamCost::Bake,
                        "prepare" => ParamCost::Prepare,
                        _ => ParamCost::Live,
                    };
                }
            }
            "options" => {
                if let Expr::List(items) = val {
                    options = Some(
                        items
                            .iter()
                            .filter_map(|i| i.as_str_like().map(str::to_string))
                            .collect(),
                    );
                }
            }
            _ => {}
        }
    }

    Ok(Param {
        id,
        label,
        group,
        param_type,
        min,
        max,
        step,
        wrap,
        unit,
        options,
        default,
        sweet,
        role,
        cost,
        hidden,
        public: !hidden,
        extra: Map::new(),
    })
}

fn lower_slot(graph: &PcGraph, file: &str, el: &ElementNode) -> Result<Slot, String> {
    let mut id = el.name.clone().unwrap_or_default();
    let mut kind = SlotKind::Image;
    let mut label = None;
    let mut required = false;
    let mut live = false;
    let mut accepts = None;
    let mut max_chars = None;

    for (k, v) in &el.args {
        let val = graph.resolve_expr(file, v);
        match k.as_str() {
            "id" => id = val.as_str_like().unwrap_or_default().to_string(),
            "kind" => {
                kind = match val.as_str_like().unwrap_or("image") {
                    "mask" => SlotKind::Mask,
                    "text" => SlotKind::Text,
                    "video" => SlotKind::Video,
                    "data" => SlotKind::Data,
                    "surface" => SlotKind::Surface,
                    _ => SlotKind::Image,
                };
            }
            "label" => label = val.as_str_like().map(str::to_string),
            "required" => {
                if let Expr::Bool(b) = val {
                    required = b;
                }
            }
            "live" => {
                if let Expr::Bool(b) = val {
                    live = b;
                }
            }
            "accepts" => {
                if let Expr::List(items) = val {
                    accepts = Some(
                        items
                            .iter()
                            .filter_map(|i| i.as_str_like().map(str::to_string))
                            .collect(),
                    );
                }
            }
            "maxChars" | "max_chars" => max_chars = val.as_f64().map(|n| n as u32),
            _ => {}
        }
    }

    if id.is_empty() {
        return Err("`Slot` element requires an `id` argument or `as <id>` name".to_string());
    }

    Ok(Slot {
        id,
        kind,
        label,
        required,
        live,
        default: None,
        accepts,
        max_chars,
        extra: Map::new(),
    })
}

fn lower_pass(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
) -> Result<(Pass, Vec<Edge>), String> {
    let mut id = el.name.clone().unwrap_or_else(|| "main".to_string());
    let mut kind = PassKind::Wgsl;
    let mut stage = PassStage::Live;
    let mut entry = None;
    let mut uses = Vec::new();
    let mut feedback = false;
    let mut on_resize = FeedbackResize::Clear;
    let mut warmup_frames = 0u32;
    let mut output: Option<PassOutput> = None;
    let mut color_space: Option<ColorSpace> = None;
    let mut reference = None;
    let mut op = None;
    let mut edges = Vec::new();

    for (k, v) in &el.args {
        let val = graph.resolve_expr(file, v);
        match k.as_str() {
            "id" => id = val.as_str_like().unwrap_or("main").to_string(),
            "kind" => {
                kind = match val.as_str_like().unwrap_or("wgsl") {
                    "metal" => PassKind::Metal,
                    "brushwork" => PassKind::Brushwork,
                    "overlay" => PassKind::Overlay,
                    "skin" => PassKind::Skin,
                    "ml" => PassKind::Ml,
                    "web-frame" => PassKind::WebFrame,
                    _ => PassKind::Wgsl,
                };
            }
            "stage" => {
                stage = match val.as_str_like().unwrap_or("live") {
                    "prepare" => PassStage::Prepare,
                    "bake" => PassStage::Bake,
                    _ => PassStage::Live,
                };
            }
            "entry" => entry = val.as_str_like().map(str::to_string),
            "uses" => {
                if let Expr::List(items) = val {
                    uses = items
                        .iter()
                        .filter_map(|i| i.as_str_like().map(str::to_string))
                        .collect();
                }
            }
            "feedback" => {
                if let Expr::Bool(b) = val {
                    feedback = b;
                }
            }
            "onResize" | "on_resize" => {
                if val.as_str_like() == Some("resample") {
                    on_resize = FeedbackResize::Resample;
                }
            }
            "warmupFrames" | "warmup_frames" => {
                warmup_frames = val.as_f64().unwrap_or(0.0) as u32;
            }
            "colorSpace" | "color_space" => {
                color_space = match val.as_str_like() {
                    Some("linear") => Some(ColorSpace::Linear),
                    Some("srgb") => Some(ColorSpace::Srgb),
                    _ => None,
                };
            }
            "outputFormat" | "format" => {
                if let Some(fmt) = val.as_str_like() {
                    output = Some(PassOutput {
                        id: "out".to_string(),
                        format: fmt.to_string(),
                        scale: 1.0,
                        color_space: None,
                        extra: Map::new(),
                    });
                }
            }
            "ref" | "reference" => reference = val.as_str_like().map(str::to_string),
            "op" => op = val.as_str_like().map(str::to_string),
            "inputs" => {
                if let Expr::Map(entries) = val {
                    for (port, src) in entries {
                        let from = match src {
                            Expr::Reference(r) => r.display(),
                            other => other.as_str_like().unwrap_or_default().to_string(),
                        };
                        edges.push(Edge {
                            from,
                            to: format!("{id}.{port}"),
                            extra: Map::new(),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    Ok((
        Pass {
            id,
            stage,
            kind,
            entry,
            uses,
            op,
            feedback,
            on_resize,
            warmup_frames,
            output,
            color_space,
            reference,
            slots: BTreeMap::new(),
            roles: BTreeMap::new(),
            expose: BTreeMap::new(),
            pin: Map::new(),
            extra: Map::new(),
        },
        edges,
    ))
}

fn lower_transition_motion(graph: &PcGraph, file: &str, props: &[Decl]) -> MotionSpec {
    for d in props {
        if d.name == "motion" {
            let val = graph.resolve_expr(file, &d.value);
            return expr_to_motion_spec(&val);
        }
    }
    // Check flat `duration` / `curve` shorthand properties
    let mut duration = None;
    let mut curve = None;
    let mut delay = 0.0;
    for d in props {
        let val = graph.resolve_expr(file, &d.value);
        match d.name.as_str() {
            "duration" => duration = expr_to_seconds(&val),
            "curve" => curve = val.as_str_like().map(str::to_string),
            "delay" => delay = expr_to_seconds(&val).unwrap_or(0.0),
            _ => {}
        }
    }
    if let Some(dur) = duration {
        MotionSpec::Curve {
            curve: curve.unwrap_or_else(|| "easeOut".to_string()),
            duration: dur,
            delay,
        }
    } else {
        MotionSpec::Inherit
    }
}

fn expr_to_motion_spec(expr: &Expr) -> MotionSpec {
    match expr {
        Expr::Keyword(k) if k == "cut" => MotionSpec::Cut,
        Expr::Keyword(k) if k == "inherit" => MotionSpec::Inherit,
        Expr::FunctionCall { name, args } => match name.as_str() {
            "spring" => {
                let mut duration = 0.6;
                let mut bounce = 0.0;
                let mut delay = 0.0;
                for arg in args {
                    match arg.name.as_deref() {
                        Some("duration") => {
                            duration = expr_to_seconds(&arg.value).unwrap_or(duration);
                        }
                        Some("bounce") => bounce = arg.value.as_f64().unwrap_or(bounce),
                        Some("delay") => delay = expr_to_seconds(&arg.value).unwrap_or(delay),
                        _ => {}
                    }
                }
                MotionSpec::Spring {
                    duration,
                    bounce,
                    delay,
                }
            }
            "curve" => {
                let mut curve = "easeOut".to_string();
                let mut duration = 0.5;
                let mut delay = 0.0;
                for arg in args {
                    match arg.name.as_deref() {
                        Some("curve") => {
                            if let Some(s) = arg.value.as_str_like() {
                                curve = s.to_string();
                            }
                        }
                        Some("duration") => {
                            duration = expr_to_seconds(&arg.value).unwrap_or(duration);
                        }
                        Some("delay") => delay = expr_to_seconds(&arg.value).unwrap_or(delay),
                        None => {
                            if let Some(s) = arg.value.as_str_like() {
                                curve = s.to_string();
                            } else if let Some(sec) = expr_to_seconds(&arg.value) {
                                duration = sec;
                            }
                        }
                        _ => {}
                    }
                }
                MotionSpec::Curve {
                    curve,
                    duration,
                    delay,
                }
            }
            "fluid" => {
                let mut field = "tide".to_string();
                let mut duration = 1.2;
                let mut delay = 0.0;
                for arg in args {
                    match arg.name.as_deref() {
                        Some("field") => {
                            if let Some(s) = arg.value.as_str_like() {
                                field = s.to_string();
                            }
                        }
                        Some("duration") => {
                            duration = expr_to_seconds(&arg.value).unwrap_or(duration);
                        }
                        Some("delay") => delay = expr_to_seconds(&arg.value).unwrap_or(delay),
                        _ => {}
                    }
                }
                MotionSpec::Fluid {
                    field,
                    duration,
                    delay,
                }
            }
            _ => MotionSpec::Inherit,
        },
        _ => MotionSpec::Inherit,
    }
}

/// Rewrite any `Pass.entry` containing `..` into a safe virtual in-folder filename
/// (`__pc_pass_<id>.wgsl`) and return `(rewritten_skin, virtual_path -> real_path_on_disk)`.
/// Keeps `dotwork-export`'s strict path-traversal guard intact while letting `.pc` files
/// reference shared WGSL modules elsewhere in a workspace without duplicating shader source.
pub fn prepare_virtual_skin_entries(
    pc_dir: &Path,
    skin: &Skin,
) -> (Skin, BTreeMap<PathBuf, PathBuf>) {
    let mut rewritten = skin.clone();
    let mut remapped = BTreeMap::new();
    for pass in &mut rewritten.passes {
        if let Some(ref entry) = pass.entry {
            if entry.contains("..") || Path::new(entry).is_absolute() {
                let ext = Path::new(entry)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("wgsl");
                let safe_id: String = pass
                    .id
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                let virtual_name = format!("__pc_pass_{safe_id}.{ext}");
                let real_path = pc_dir.join(entry);
                remapped.insert(pc_dir.join(&virtual_name), real_path);
                pass.entry = Some(virtual_name);
            }
        }
    }
    (rewritten, remapped)
}

/// Convert any canonical `dotwork_runtime::core::skin::Skin` back into clean idiomatic `.pc` AST!
pub fn skin_to_pc(skin: &Skin) -> Document {
    let comp_name = to_pascal_case(&skin.id);
    let mut comp_annotations = vec![DocAnnotation {
        name: "id".to_string(),
        args: vec![CallArg {
            name: None,
            value: Expr::Str(skin.id.clone()),
        }],
    }];
    if skin.name != comp_name {
        comp_annotations.push(DocAnnotation {
            name: "label".to_string(),
            args: vec![CallArg {
                name: None,
                value: Expr::Str(skin.name.clone()),
            }],
        });
    }
    let comp_doc = Some(DocComment {
        text: skin.about.clone().unwrap_or_default(),
        annotations: comp_annotations,
    });

    let props: Vec<PropDecl> = skin
        .params
        .iter()
        .enumerate()
        .map(|(i, p)| param_to_prop(p, i))
        .collect();

    let mut variants = Vec::new();
    let mut root_styles = Vec::new();

    for (i, layer) in skin.layers.iter().enumerate() {
        let layer_states: Vec<&State> = skin
            .states
            .iter()
            .filter(|s| s.layer.as_deref() == Some(layer.id.as_str()))
            .collect();
        if layer_states.is_empty() {
            continue;
        }
        let state_names: Vec<String> = layer_states.iter().map(|s| s.id.clone()).collect();
        let initial = layer
            .initial
            .clone()
            .unwrap_or_else(|| state_names[0].clone());
        variants.push(VariantDecl {
            id: format!("v-layer-{i}"),
            kind: VariantKind::Exclusive {
                group: layer.id.clone(),
                states: state_names,
                initial,
                triggers: Vec::new(),
            },
            span: Span::default(),
        });
        for (si, st) in layer_states.iter().enumerate() {
            if !st.values.is_empty() {
                root_styles.push(StyleBlock {
                    id: format!("st-{i}-{si}"),
                    is_public: false,
                    name: None,
                    variant_combos: vec![vec![st.id.clone()]],
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: st
                        .values
                        .iter()
                        .enumerate()
                        .map(|(di, (k, v))| Decl {
                            id: format!("st-{i}-{si}-d-{di}"),
                            name: k.clone(),
                            value: json_value_to_expr(v),
                            span: Span::default(),
                        })
                        .collect(),
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
        }
    }

    for (i, scene) in skin.scenes.iter().enumerate() {
        let scene_ident = to_camel_ident(&scene.id);
        variants.push(VariantDecl {
            id: format!("v-scene-{i}"),
            kind: VariantKind::Boolean {
                name: scene_ident.clone(),
                triggers: Vec::new(),
            },
            span: Span::default(),
        });
        let mut decls = Vec::new();
        for (k, v) in &scene.params {
            decls.push(Decl {
                id: format!("sc-{i}-p-{k}"),
                name: k.clone(),
                value: json_value_to_expr(v),
                span: Span::default(),
            });
        }
        for (k, st) in &scene.states {
            decls.push(Decl {
                id: format!("sc-{i}-s-{k}"),
                name: k.clone(),
                value: Expr::Str(st.clone()),
                span: Span::default(),
            });
        }
        if !decls.is_empty() {
            root_styles.push(StyleBlock {
                id: format!("sc-style-{i}"),
                is_public: false,
                name: None,
                variant_combos: vec![vec![scene_ident]],
                pseudo: None,
                global_target: None,
                extends: Vec::new(),
                declarations: decls,
                nested_styles: Vec::new(),
                span: Span::default(),
            });
        }
    }

    let transitions: Vec<TransitionDecl> = skin
        .transitions
        .iter()
        .enumerate()
        .map(|(i, tr)| TransitionDecl {
            id: format!("tr-{i}"),
            from: tr.from.clone(),
            to: tr.to.clone(),
            bidirectional: false,
            on_trigger: tr.when.clone(),
            extends: None,
            props: vec![Decl {
                id: format!("tr-{i}-m"),
                name: "motion".to_string(),
                value: motion_spec_to_expr(&tr.motion),
                span: Span::default(),
            }],
            stops: Vec::new(),
            span: Span::default(),
        })
        .collect();

    let blends: Vec<BlendDecl> = skin
        .layers
        .iter()
        .enumerate()
        .filter_map(|(i, layer)| {
            layer.blend.as_ref().map(|b| BlendDecl {
                id: format!("bl-{i}"),
                driver: b.input.clone(),
                name: None,
                props: Vec::new(),
                stops: b
                    .stops
                    .iter()
                    .map(|s| BlendStopDecl {
                        at: Expr::Number(s.at),
                        state: s.state.clone(),
                        easing: None,
                    })
                    .collect(),
                span: Span::default(),
            })
        })
        .collect();

    let mut skin_args = Vec::new();
    if skin.temporal == TemporalMode::Continuous {
        skin_args.push(("temporal".to_string(), Expr::Keyword("continuous".to_string())));
    }
    if skin.mix_space == ColorMixSpace::Srgb {
        skin_args.push(("mixSpace".to_string(), Expr::Keyword("srgb".to_string())));
    }
    if !skin.sizes.is_empty() {
        skin_args.push((
            "sizes".to_string(),
            Expr::List(skin.sizes.iter().cloned().map(Expr::Str).collect()),
        ));
    }

    let mut children = Vec::new();
    for (i, slot) in skin.slots.iter().enumerate() {
        let mut args = vec![(
            "kind".to_string(),
            Expr::Str(format!("{:?}", slot.kind).to_lowercase()),
        )];
        if let Some(ref lbl) = slot.label {
            args.push(("label".to_string(), Expr::Str(lbl.clone())));
        }
        if slot.required {
            args.push(("required".to_string(), Expr::Bool(true)));
        }
        children.push(ChildNode::Element(ElementNode {
            id: format!("slot-{i}"),
            namespace: None,
            tag: "Slot".to_string(),
            name: Some(slot.id.clone()),
            extends: None,
            args,
            styles: Vec::new(),
            signals: Vec::new(),
            overrides: Vec::new(),
            children: Vec::new(),
            doc: None,
            span: Span::default(),
        }));
    }

    for (i, pass) in skin.passes.iter().enumerate() {
        let mut args = vec![(
            "kind".to_string(),
            Expr::Keyword(pass_kind_str(pass.kind).to_string()),
        )];
        if let Some(ref entry) = pass.entry {
            args.push(("entry".to_string(), Expr::Str(entry.clone())));
        }
        if !pass.uses.is_empty() {
            args.push((
                "uses".to_string(),
                Expr::List(pass.uses.iter().cloned().map(Expr::Str).collect()),
            ));
        }
        if pass.feedback {
            args.push(("feedback".to_string(), Expr::Bool(true)));
        }
        children.push(ChildNode::Element(ElementNode {
            id: format!("pass-{i}"),
            namespace: None,
            tag: "Pass".to_string(),
            name: Some(pass.id.clone()),
            extends: None,
            args,
            styles: Vec::new(),
            signals: Vec::new(),
            overrides: Vec::new(),
            children: Vec::new(),
            doc: None,
            span: Span::default(),
        }));
    }

    let render = ElementNode {
        id: "skin-root".to_string(),
        namespace: None,
        tag: "Skin".to_string(),
        name: None,
        extends: None,
        args: skin_args,
        styles: root_styles,
        signals: Vec::new(),
        overrides: Vec::new(),
        children,
        doc: None,
        span: Span::default(),
    };

    // Group params with a `group` into crisp v2 `namespace <group> { prop ... }` blocks!
    let mut top_props = Vec::new();
    let mut ns_order: Vec<String> = Vec::new();
    let mut ns_map: BTreeMap<String, Vec<PropDecl>> = BTreeMap::new();
    for (idx, p) in skin.params.iter().enumerate() {
        let decl = param_to_prop(p, idx);
        if let Some(ref g) = p.group {
            let ns_id = to_camel_ident(g);
            if !ns_map.contains_key(&ns_id) {
                ns_order.push(ns_id.clone());
            }
            ns_map.entry(ns_id).or_default().push(decl);
        } else {
            top_props.push(decl);
        }
    }
    let _ = props; // replaced by grouped namespaces + top_props
    let prop_namespaces: Vec<PropNamespaceDecl> = ns_order
        .into_iter()
        .enumerate()
        .map(|(i, name)| PropNamespaceDecl {
            id: format!("ns-{i}"),
            props: ns_map.remove(&name).unwrap_or_default(),
            name,
            span: Span::default(),
        })
        .collect();

    Document {
        id: format!("doc-{}", skin.id),
        target: Some("dotwork/skin".to_string()),
        imports: Vec::new(),
        namespaces: Vec::new(),
        types: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        variants: Vec::new(),
        token_variants: Vec::new(),
        styles: Vec::new(),
        triggers: Vec::new(),
        transitions: Vec::new(),
        components: vec![ComponentDecl {
            id: format!("comp-{}", skin.id),
            is_public: true,
            name: comp_name,
            implements: None,
            doc: comp_doc,
            scripts: Vec::new(),
            props: top_props,
            signals: Vec::new(),
            namespaces: prop_namespaces,
            variants,
            transitions,
            blends,
            render: Some(render),
            span: Span::default(),
        }],
        frames: Vec::new(),
        lint_allows: Vec::new(),
    }
}

/// Emit a paired `(theme.pc, skin.pc)` from a canonical [`Skin`]:
/// color defaults live in `theme.pc` (`public namespace palette { token ... }`) and `skin.pc`
/// references them via clean bare symbol paths (`theme.palette.<tok>` — zero `var(...)`!).
pub fn skin_to_pc_with_theme(skin: &Skin) -> (Document, Document) {
    let mut skin_doc = skin_to_pc(skin);
    let mut palette_tokens: Vec<TokenDecl> = Vec::new();
    let mut seen_tok: BTreeSet<String> = BTreeSet::new();

    if let Some(comp) = skin_doc.components.first_mut() {
        let mut rewrite_prop = |prop: &mut PropDecl| {
            if let Some(Expr::HexColor(ref hx)) = prop.default {
                let mut tname = to_camel_ident(&prop.name);
                while seen_tok.contains(&tname) {
                    tname.push('C');
                }
                seen_tok.insert(tname.clone());
                palette_tokens.push(TokenDecl {
                    id: format!("tok-{}", palette_tokens.len()),
                    is_public: true,
                    name: tname.clone(),
                    type_expr: None,
                    value: Expr::HexColor(hx.clone()),
                    doc: None,
                    span: Span::default(),
                });
                prop.default = Some(Expr::Reference(RefPath {
                    segments: vec!["theme".to_string(), "palette".to_string(), tname],
                }));
            }
        };
        for p in &mut comp.props {
            rewrite_prop(p);
        }
        for ns in &mut comp.namespaces {
            for p in &mut ns.props {
                rewrite_prop(p);
            }
        }
    }

    if palette_tokens.is_empty() {
        palette_tokens.push(TokenDecl {
            id: "tok-0".to_string(),
            is_public: true,
            name: "ink".to_string(),
            type_expr: None,
            value: Expr::HexColor("#1c2030".to_string()),
            doc: None,
            span: Span::default(),
        });
    }

    let theme_doc = Document {
        id: format!("theme-{}", skin.id),
        target: Some("any".to_string()),
        imports: Vec::new(),
        namespaces: vec![NamespaceDecl {
            id: "ns-palette".to_string(),
            is_public: true,
            name: "palette".to_string(),
            types: Vec::new(),
            tokens: palette_tokens,
            fonts: Vec::new(),
            variants: Vec::new(),
            token_variants: Vec::new(),
            styles: Vec::new(),
            triggers: Vec::new(),
            transitions: Vec::new(),
            namespaces: Vec::new(),
            span: Span::default(),
        }],
        types: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        variants: Vec::new(),
        token_variants: Vec::new(),
        styles: Vec::new(),
        triggers: Vec::new(),
        transitions: Vec::new(),
        components: Vec::new(),
        frames: Vec::new(),
        lint_allows: Vec::new(),
    };

    skin_doc.imports.push(ImportDecl {
        id: "imp-theme".to_string(),
        path: "./theme.pc".to_string(),
        namespace: "theme".to_string(),
        span: Span::default(),
    });

    (theme_doc, skin_doc)
}

/// Convert a `render-module/v2` `module.json` into a canonical `dotwork_runtime::core::skin::Skin`
/// so starter modules round-trip cleanly through [`skin_to_pc_with_theme`] and [`lower_skin`].
pub fn skin_from_module_json(
    mod_val: &Value,
    shader_entry_override: Option<&str>,
) -> Result<Skin, String> {
    let id = mod_val
        .get("id")
        .and_then(Value::as_str)
        .ok_or("module.json missing `id`")?
        .to_string();
    let name = mod_val
        .get("name")
        .or_else(|| mod_val.get("label"))
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_string();
    let about = mod_val
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_string);

    let temporal = match mod_val.get("temporal").and_then(Value::as_str) {
        Some("continuous") => TemporalMode::Continuous,
        Some("clockless") | Some("static") | Some("on-demand") => TemporalMode::OnDemand,
        _ => TemporalMode::Continuous,
    };

    // Determine primary shader pass from `targets`
    let targets = mod_val
        .get("targets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let primary_target = targets
        .iter()
        .find(|t| t.get("backend").and_then(Value::as_str) == Some("wgsl"))
        .or_else(|| {
            targets
                .iter()
                .find(|t| t.get("backend").and_then(Value::as_str) == Some("metal"))
        })
        .ok_or_else(|| format!("module `{id}` has no WGSL or Metal shader target"))?;

    let backend = primary_target
        .get("backend")
        .and_then(Value::as_str)
        .unwrap_or("wgsl");
    let pass_kind = if backend == "metal" {
        PassKind::Metal
    } else {
        PassKind::Wgsl
    };
    let entry = shader_entry_override
        .map(str::to_string)
        .or_else(|| {
            primary_target
                .get("entry")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| "shader.wgsl".to_string());
    let uses: Vec<String> = primary_target
        .get("libs")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    // Slots (skip trigger/scalar interaction inputs; map media/text slots cleanly)
    let mut slots: Vec<Slot> = Vec::new();
    for inp in mod_val
        .get("inputs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(sid) = inp.get("id").and_then(Value::as_str) else {
            continue;
        };
        let kind_str = inp.get("kind").and_then(Value::as_str).unwrap_or("");
        if matches!(kind_str, "trigger" | "scalar") || matches!(sid, "tap" | "scroll") {
            continue;
        }
        let kind = match kind_str {
            "mask" => SlotKind::Mask,
            "text" => SlotKind::Text,
            "video" => SlotKind::Video,
            "data" => SlotKind::Data,
            "surface" => SlotKind::Surface,
            "" if sid == "mask" => SlotKind::Mask,
            "" if sid == "headline" => SlotKind::Text,
            _ => SlotKind::Image,
        };
        slots.push(Slot {
            id: sid.to_string(),
            kind,
            label: inp.get("label").and_then(Value::as_str).map(str::to_string),
            required: inp.get("required").and_then(Value::as_bool).unwrap_or(false),
            live: false,
            default: None,
            accepts: None,
            max_chars: None,
            extra: Map::new(),
        });
    }

    // Params
    let mut params: Vec<Param> = Vec::new();
    for p in mod_val
        .get("params")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(pid) = p.get("id").and_then(Value::as_str) else {
            continue;
        };
        let ptype = match p.get("type").and_then(Value::as_str).unwrap_or("number") {
            "color" => ParamType::Color,
            "seed" => ParamType::Seed,
            "bool" | "boolean" => ParamType::Bool,
            "choice" => ParamType::Choice,
            _ => ParamType::Number,
        };
        let press = p.get("press");
        let sweet = press.and_then(|pr| {
            if let (Some(lo), Some(hi)) = (pr.get("min"), pr.get("max")) {
                Some(vec![lo.clone(), hi.clone()])
            } else {
                pr.get("colors").and_then(Value::as_array).cloned()
            }
        });
        let options = p.get("options").and_then(Value::as_array).map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .or_else(|| v.get("value").and_then(Value::as_str).map(str::to_string))
                })
                .collect()
        });
        let hidden = p.get("hidden").and_then(Value::as_bool).unwrap_or(false);
        params.push(Param {
            id: pid.to_string(),
            label: p.get("label").and_then(Value::as_str).map(str::to_string),
            group: p.get("group").and_then(Value::as_str).map(str::to_string),
            param_type: ptype,
            default: p.get("default").cloned().unwrap_or(Value::from(0)),
            min: p.get("min").and_then(Value::as_f64),
            max: p.get("max").and_then(Value::as_f64),
            step: p.get("step").and_then(Value::as_f64),
            wrap: p.get("wrap").and_then(Value::as_f64),
            unit: p.get("unit").and_then(Value::as_str).map(str::to_string),
            sweet,
            options,
            role: p.get("role").and_then(Value::as_str).map(str::to_string),
            hidden,
            public: !hidden,
            cost: ParamCost::default(),
            extra: Map::new(),
        });
    }

    // Presets -> Scenes (preserving ALL presets!)
    let mut scenes: Vec<Scene> = Vec::new();
    if let Some(presets) = mod_val.get("presets").and_then(Value::as_object) {
        for (raw_id, pval) in presets {
            let mut vals = BTreeMap::new();
            if let Some(vmap) = pval.get("values").and_then(Value::as_object) {
                for (k, v) in vmap {
                    vals.insert(k.clone(), v.clone());
                }
            }
            let scene_id = to_camel_ident(raw_id);
            let label = pval
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or(raw_id)
                .to_string();
            scenes.push(Scene {
                id: scene_id,
                label,
                params: vals,
                states: BTreeMap::new(),
                transition: None,
                extra: Map::new(),
            });
        }
    }

    let pass = Pass {
        id: "main".to_string(),
        kind: pass_kind,
        stage: PassStage::Live,
        entry: Some(entry),
        op: None,
        uses,
        feedback: false,
        on_resize: FeedbackResize::Clear,
        warmup_frames: 0,
        output: None,
        color_space: None,
        reference: None,
        slots: BTreeMap::new(),
        roles: BTreeMap::new(),
        expose: BTreeMap::new(),
        pin: Map::new(),
        extra: Map::new(),
    };

    Ok(Skin {
        format: "dotwork.skin".to_string(),
        version: 1,
        id,
        name,
        about,
        runtime_class: RuntimeClass::SandboxedGpu,
        temporal,
        mix_space: ColorMixSpace::Oklab,
        capabilities: vec![Capability::Wgsl],
        sizes: Vec::new(),
        slots,
        params,
        signals: Vec::new(),
        layers: Vec::new(),
        states: Vec::new(),
        transitions: Vec::new(),
        default_transitions: None,
        scenes,
        passes: vec![pass],
        edges: Vec::new(),
        output: None,
        extra: Map::new(),
    })
}

fn to_camel_ident(s: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            if out.is_empty() {
                out.push(ch.to_ascii_lowercase());
            } else if upper {
                out.push(ch.to_ascii_uppercase());
            } else {
                out.push(ch.to_ascii_lowercase());
            }
            upper = false;
        } else {
            upper = true;
        }
    }
    if out.is_empty() {
        "group".to_string()
    } else {
        out
    }
}

fn param_to_prop(p: &Param, idx: usize) -> PropDecl {
    let mut constraints = Vec::new();
    if let Some(ref l) = p.label {
        constraints.push(Decl {
            id: format!("c-{idx}-label"),
            name: "label".to_string(),
            value: Expr::Str(l.clone()),
            span: Span::default(),
        });
    }
    match (p.min, p.max) {
        (Some(lo), Some(hi)) => constraints.push(Decl {
            id: format!("c-{idx}-range"),
            name: "range".to_string(),
            value: Expr::Range {
                min: Box::new(Expr::Number(lo)),
                max: Box::new(Expr::Number(hi)),
            },
            span: Span::default(),
        }),
        (Some(lo), None) => constraints.push(Decl {
            id: format!("c-{idx}-min"),
            name: "min".to_string(),
            value: Expr::Number(lo),
            span: Span::default(),
        }),
        (None, Some(hi)) => constraints.push(Decl {
            id: format!("c-{idx}-max"),
            name: "max".to_string(),
            value: Expr::Number(hi),
            span: Span::default(),
        }),
        (None, None) => {}
    }
    if let Some(step) = p.step {
        constraints.push(Decl {
            id: format!("c-{idx}-step"),
            name: "step".to_string(),
            value: Expr::Number(step),
            span: Span::default(),
        });
    }
    if let Some(ref sweet) = p.sweet {
        if sweet.len() == 2 && sweet[0].is_number() && sweet[1].is_number() {
            constraints.push(Decl {
                id: format!("c-{idx}-sweet"),
                name: "sweet".to_string(),
                value: Expr::Range {
                    min: Box::new(json_value_to_expr(&sweet[0])),
                    max: Box::new(json_value_to_expr(&sweet[1])),
                },
                span: Span::default(),
            });
        } else {
            constraints.push(Decl {
                id: format!("c-{idx}-sweet"),
                name: "sweet".to_string(),
                value: Expr::List(sweet.iter().map(json_value_to_expr).collect()),
                span: Span::default(),
            });
        }
    }
    if let Some(ref role) = p.role {
        constraints.push(Decl {
            id: format!("c-{idx}-role"),
            name: "role".to_string(),
            value: Expr::Keyword(role.clone()),
            span: Span::default(),
        });
    }
    if let Some(ref opts) = p.options {
        constraints.push(Decl {
            id: format!("c-{idx}-opts"),
            name: "options".to_string(),
            value: Expr::List(opts.iter().cloned().map(Expr::Str).collect()),
            span: Span::default(),
        });
    }
    if p.hidden {
        constraints.push(Decl {
            id: format!("c-{idx}-hidden"),
            name: "hidden".to_string(),
            value: Expr::Bool(true),
            span: Span::default(),
        });
    }

    // Omit redundant explicit `: number` / `: color` / `: bool` — emit `: seed` / `: choice` when needed!
    let prop_type = match p.param_type {
        ParamType::Seed => Some("seed".to_string()),
        ParamType::Choice => Some("choice".to_string()),
        _ => None,
    };

    PropDecl {
        id: format!("prop-{idx}"),
        name: p.id.clone(),
        optional: false,
        type_expr: prop_type.as_deref().map(TypeExpr::from_legacy_type_name),
        prop_type,
        default: Some(json_value_to_expr(&p.default)),
        constraints,
        doc: None,
        span: Span::default(),
    }
}

fn motion_spec_to_expr(m: &MotionSpec) -> Expr {
    match m {
        MotionSpec::Inherit => Expr::Keyword("inherit".to_string()),
        MotionSpec::Cut | MotionSpec::DelayedCut { .. } => Expr::Keyword("cut".to_string()),
        MotionSpec::Spring {
            duration, bounce, ..
        } => Expr::FunctionCall {
            name: "spring".to_string(),
            args: vec![
                CallArg {
                    name: Some("duration".to_string()),
                    value: Expr::Measurement {
                        value: *duration,
                        unit: "s".to_string(),
                    },
                },
                CallArg {
                    name: Some("bounce".to_string()),
                    value: Expr::Number(*bounce),
                },
            ],
        },
        MotionSpec::Curve {
            curve, duration, ..
        } => Expr::FunctionCall {
            name: "curve".to_string(),
            args: vec![
                CallArg {
                    name: Some("curve".to_string()),
                    value: Expr::Keyword(curve.clone()),
                },
                CallArg {
                    name: Some("duration".to_string()),
                    value: Expr::Measurement {
                        value: *duration,
                        unit: "s".to_string(),
                    },
                },
            ],
        },
        MotionSpec::Fluid {
            field, duration, ..
        } => Expr::FunctionCall {
            name: "fluid".to_string(),
            args: vec![
                CallArg {
                    name: Some("field".to_string()),
                    value: Expr::Keyword(field.clone()),
                },
                CallArg {
                    name: Some("duration".to_string()),
                    value: Expr::Measurement {
                        value: *duration,
                        unit: "s".to_string(),
                    },
                },
            ],
        },
        _ => Expr::Keyword("inherit".to_string()),
    }
}

fn pass_kind_str(kind: PassKind) -> &'static str {
    match kind {
        PassKind::Wgsl => "wgsl",
        PassKind::Metal => "metal",
        PassKind::Brushwork => "brushwork",
        PassKind::Overlay => "overlay",
        PassKind::Skin => "skin",
        PassKind::Ml => "ml",
        PassKind::WebFrame => "web-frame",
    }
}

// `expr_to_json_value` lives in `paperclip::ast` and is imported via `paperclip::ast::*`.

pub fn json_value_to_expr(val: &Value) -> Expr {
    match val {
        Value::Bool(b) => Expr::Bool(*b),
        Value::Number(n) => Expr::Number(n.as_f64().unwrap_or(0.0)),
        Value::String(s) if s.starts_with('#') && (s.len() == 4 || s.len() == 7 || s.len() == 9) => {
            Expr::HexColor(s.clone())
        }
        Value::String(s) => Expr::Str(s.clone()),
        Value::Array(arr) => Expr::List(arr.iter().map(json_value_to_expr).collect()),
        Value::Object(map) => Expr::Map(
            map.iter()
                .map(|(k, v)| (k.clone(), json_value_to_expr(v)))
                .collect(),
        ),
        Value::Null => Expr::Keyword("null".to_string()),
    }
}

fn to_kebab_case(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' {
            out.push('-');
        } else {
            out.push(ch);
        }
    }
    out
}

fn to_pascal_case(id: &str) -> String {
    id.split(['-', '_', ' '])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

fn humanize_id(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod combo_variant_tests {
    use super::lower_skin;
    use paperclip::semantic::{MemoryFileLoader, PcGraph};

    #[test]
    fn skin_lowers_multi_variant_combos_with_deterministic_precedence() {
        let src = r#"
target dotwork/skin

public component TideSkin {
  prop wake = 0.4
  prop glow = 0.2

  variant mood = calm | storm default calm
  variant night trigger { dark }

  render Skin {
    style {
      wake: 0.4
      glow: 0.2
    }
    style variant storm {
      wake: 0.85
    }
    style variant night {
      wake: 0.3
      glow: 0.6
    }
    style variant storm + night {
      glow: 0.95
    }
    Pass(id: "main", entry: "main.wgsl")
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("tide.pc", src);
        let graph = PcGraph::load("tide.pc", &loader).expect("parse tide.pc");
        let skin = lower_skin(&graph, Some("TideSkin")).expect("lower skin");
        let combos = skin
            .extra
            .get("extra")
            .and_then(|v| v.get("variantCombos"))
            .and_then(|v| v.as_array())
            .expect("variantCombos should be emitted");
        assert_eq!(combos.len(), 1);
        assert_eq!(
            combos[0]["variants"],
            serde_json::json!(["storm", "night"])
        );
        // `night` overrides `storm` on `wake` (declaration order in combo), and `storm + night` wins on `glow`
        assert_eq!(combos[0]["resolved"]["wake"], serde_json::json!(0.3));
        assert_eq!(combos[0]["resolved"]["glow"], serde_json::json!(0.95));
    }
}
