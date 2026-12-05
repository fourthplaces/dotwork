//! `target dotwork/skin` lowerer and reverse `.pc` emitter.
//!
//! Lowers a Paperclip component + imported shared theme tokens/styles directly into canonical
//! `dotwork_core::skin::Skin` (`dotwork.skin/v1`), validates it strictly through
//! `dotwork_schema::skin::Skin::validate`, and converts any `dotwork_core::skin::Skin` back
//! into clean idiomatic `.pc` AST for `.pc` source export.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dotwork_core::skin::{
    Blend, BlendStop, Capability, ColorMixSpace, ColorSpace, Edge, FeedbackResize, Layer,
    MotionSpec, Param, ParamCost, ParamType, Pass, PassKind, PassOutput, PassStage, RuntimeClass,
    Scene, Signal, SignalKind, Skin, Slot, SlotKind, State, TemporalMode, Transition,
};
use serde_json::{Map, Value};

use crate::ast::*;
use crate::css::expr_to_seconds;
use crate::semantic::PcGraph;

const AMBIENT_DRIVERS: &[&str] = &["aspect", "pointer.x", "pointer.y", "pointer.down"];

/// Lower a `target dotwork/skin` `.pc` graph into a validated canonical `dotwork.skin/v1` [`Skin`].
/// If `component_name` is `None`, lowers the first public component (or first component).
pub fn lower_skin(graph: &PcGraph, component_name: Option<&str>) -> Result<Skin, String> {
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

    // 2. Props -> Params
    for prop in &comp.props {
        skin.params.push(lower_prop_to_param(graph, &graph.entry, prop)?);
    }

    // 3. Slots and Passes from `render Skin { ... }` children
    let mut caps = BTreeSet::new();
    for child in &render.children {
        if let ChildNode::Element(el) = child {
            match el.tag.as_str() {
                "Slot" => {
                    skin.slots.push(lower_slot(graph, &graph.entry, el)?);
                }
                "Pass" => {
                    let (pass, edges) = lower_pass(graph, &graph.entry, el)?;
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

    // 4. Collect variant style declarations on root `Skin` element
    let mut variant_values: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    for style in &render.styles {
        if style.variant_combo.len() == 1 {
            let vname = &style.variant_combo[0];
            let flat = graph.flatten_style_block(&graph.entry, style);
            let entry = variant_values.entry(vname.clone()).or_default();
            for (k, v) in flat {
                entry.insert(k, expr_to_json_value(&v));
            }
        }
    }

    // 5. Exclusive variants -> Layers + States; Boolean variants -> Scenes
    let mut state_to_layer: BTreeMap<String, String> = BTreeMap::new();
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
                        owned_dials.insert(k.clone());
                    }
                    state_to_layer.insert(state_id.clone(), group.clone());
                    skin.states.push(State {
                        id: state_id.clone(),
                        label: None,
                        layer: Some(group.clone()),
                        values,
                        extra: Map::new(),
                    });
                }
                skin.layers.push(Layer {
                    id: group.clone(),
                    label: None,
                    owns: owned_dials.into_iter().collect(),
                    initial: Some(initial.clone()),
                    blend: None,
                    extra: Map::new(),
                });
            }
            VariantKind::Boolean { name, .. } => {
                let values = variant_values.get(name).cloned().unwrap_or_default();
                let mut params = BTreeMap::new();
                let mut scene_states = BTreeMap::new();
                for (k, v) in values {
                    // If key matches a layer id and value is a string naming a state in that layer, bind state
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

    // 6. Transitions + inferred Cue signals
    let mut signal_ids = BTreeSet::new();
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

        let layer = state_to_layer
            .get(&tr.from)
            .or_else(|| state_to_layer.get(&tr.to))
            .cloned();
        let motion = lower_transition_motion(graph, &graph.entry, &tr.props);

        skin.transitions.push(Transition {
            from: tr.from.clone(),
            to: tr.to.clone(),
            layer: layer.clone(),
            when: tr.on_trigger.clone(),
            motion: motion.clone(),
            interruptible: None,
            extra: Map::new(),
        });
        if tr.bidirectional {
            skin.transitions.push(Transition {
                from: tr.to.clone(),
                to: tr.from.clone(),
                layer,
                when: tr.on_trigger.clone(),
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
    let schema_skin = dotwork_schema::skin::Skin::from_json(&json)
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

fn lower_prop_to_param(graph: &PcGraph, file: &str, prop: &PropDecl) -> Result<Param, String> {
    let param_type = match prop.prop_type.as_str() {
        "number" => ParamType::Number,
        "color" => ParamType::Color,
        "bool" | "boolean" => ParamType::Bool,
        "choice" => ParamType::Choice,
        "seed" => ParamType::Seed,
        "vec2" => ParamType::Vec2,
        other => {
            return Err(format!(
                "unsupported `dotwork/skin` prop type `{other}` on prop `{}`",
                prop.name
            ))
        }
    };

    let default_expr = graph.resolve_expr(file, &prop.default);
    let default = expr_to_json_value(&default_expr);

    let mut min = None;
    let mut max = None;
    let mut step = None;
    let mut wrap = None;
    let mut unit = default_expr.unit().map(str::to_string);
    let mut options = None;
    let mut role = None;
    let mut cost = ParamCost::Live;

    for c in &prop.constraints {
        let val = graph.resolve_expr(file, &c.value);
        match c.name.as_str() {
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

    // Docco authoring metadata (`@group`, `@label`, `@hidden`, `@sweet`)
    let label = prop
        .doc
        .as_ref()
        .and_then(|d| d.string_annotation("label"));
    let group = prop
        .doc
        .as_ref()
        .and_then(|d| d.string_annotation("group"));
    let hidden = prop
        .doc
        .as_ref()
        .and_then(|d| d.bool_annotation("hidden"))
        .unwrap_or(false);
    let sweet = prop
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

    Ok(Param {
        id: prop.name.clone(),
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

/// Convert any canonical `dotwork_core::skin::Skin` back into clean idiomatic `.pc` AST!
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
                    variant_combo: vec![st.id.clone()],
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
                    span: Span::default(),
                });
            }
        }
    }

    for (i, scene) in skin.scenes.iter().enumerate() {
        variants.push(VariantDecl {
            id: format!("v-scene-{i}"),
            kind: VariantKind::Boolean {
                name: scene.id.clone(),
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
                value: Expr::Keyword(st.clone()),
                span: Span::default(),
            });
        }
        if !decls.is_empty() {
            root_styles.push(StyleBlock {
                id: format!("sc-style-{i}"),
                is_public: false,
                name: None,
                variant_combo: vec![scene.id.clone()],
                extends: Vec::new(),
                declarations: decls,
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
            props: vec![Decl {
                id: format!("tr-{i}-m"),
                name: "motion".to_string(),
                value: motion_spec_to_expr(&tr.motion),
                span: Span::default(),
            }],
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
                stops: b
                    .stops
                    .iter()
                    .map(|s| BlendStopDecl {
                        at: Expr::Number(s.at),
                        state: s.state.clone(),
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
        let mut args = vec![
            ("id".to_string(), Expr::Str(slot.id.clone())),
            (
                "kind".to_string(),
                Expr::Keyword(format!("{:?}", slot.kind).to_lowercase()),
            ),
        ];
        if slot.required {
            args.push(("required".to_string(), Expr::Bool(true)));
        }
        children.push(ChildNode::Element(ElementNode {
            id: format!("slot-{i}"),
            namespace: None,
            tag: "Slot".to_string(),
            name: None,
            extends: None,
            args,
            styles: Vec::new(),
            overrides: Vec::new(),
            children: Vec::new(),
            doc: None,
            span: Span::default(),
        }));
    }

    for (i, pass) in skin.passes.iter().enumerate() {
        let mut args = vec![
            ("id".to_string(), Expr::Str(pass.id.clone())),
            (
                "kind".to_string(),
                Expr::Keyword(pass_kind_str(pass.kind).to_string()),
            ),
        ];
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
            name: None,
            extends: None,
            args,
            styles: Vec::new(),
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
        overrides: Vec::new(),
        children,
        doc: None,
        span: Span::default(),
    };

    Document {
        id: format!("doc-{}", skin.id),
        target: Some("dotwork/skin".to_string()),
        imports: Vec::new(),
        tokens: Vec::new(),
        styles: Vec::new(),
        triggers: Vec::new(),
        components: vec![ComponentDecl {
            id: format!("comp-{}", skin.id),
            is_public: true,
            name: comp_name,
            doc: comp_doc,
            props,
            variants,
            transitions,
            blends,
            render: Some(render),
            span: Span::default(),
        }],
        frames: Vec::new(),
    }
}

fn param_to_prop(p: &Param, idx: usize) -> PropDecl {
    let mut annotations = Vec::new();
    if let Some(ref g) = p.group {
        annotations.push(DocAnnotation {
            name: "group".to_string(),
            args: vec![CallArg {
                name: None,
                value: Expr::Str(g.clone()),
            }],
        });
    }
    if let Some(ref l) = p.label {
        annotations.push(DocAnnotation {
            name: "label".to_string(),
            args: vec![CallArg {
                name: None,
                value: Expr::Str(l.clone()),
            }],
        });
    }
    if p.hidden {
        annotations.push(DocAnnotation {
            name: "hidden".to_string(),
            args: Vec::new(),
        });
    }
    if let Some(ref sweet) = p.sweet {
        annotations.push(DocAnnotation {
            name: "sweet".to_string(),
            args: vec![CallArg {
                name: None,
                value: Expr::List(sweet.iter().map(json_value_to_expr).collect()),
            }],
        });
    }

    let mut constraints = Vec::new();
    if let Some(min) = p.min {
        constraints.push(Decl {
            id: format!("c-{idx}-min"),
            name: "min".to_string(),
            value: Expr::Number(min),
            span: Span::default(),
        });
    }
    if let Some(max) = p.max {
        constraints.push(Decl {
            id: format!("c-{idx}-max"),
            name: "max".to_string(),
            value: Expr::Number(max),
            span: Span::default(),
        });
    }
    if let Some(step) = p.step {
        constraints.push(Decl {
            id: format!("c-{idx}-step"),
            name: "step".to_string(),
            value: Expr::Number(step),
            span: Span::default(),
        });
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

    let prop_type = match p.param_type {
        ParamType::Number => "number",
        ParamType::Color => "color",
        ParamType::Bool => "bool",
        ParamType::Choice => "choice",
        ParamType::Seed => "seed",
        ParamType::Vec2 => "vec2",
    };

    PropDecl {
        id: format!("prop-{idx}"),
        name: p.id.clone(),
        prop_type: prop_type.to_string(),
        default: json_value_to_expr(&p.default),
        constraints,
        doc: if annotations.is_empty() {
            None
        } else {
            Some(DocComment {
                text: String::new(),
                annotations,
            })
        },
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

pub fn expr_to_json_value(expr: &Expr) -> Value {
    match expr {
        Expr::Number(n) | Expr::Measurement { value: n, .. } => {
            if n.fract() == 0.0 && n.abs() < 1e12 {
                Value::from(*n as i64)
            } else {
                Value::from(*n)
            }
        }
        Expr::Bool(b) => Value::Bool(*b),
        Expr::HexColor(s) | Expr::Str(s) | Expr::Keyword(s) | Expr::RawCss(s) => {
            Value::String(s.clone())
        }
        Expr::Reference(r) | Expr::Var(r) => Value::String(r.display()),
        Expr::List(items) => Value::Array(items.iter().map(expr_to_json_value).collect()),
        Expr::Map(entries) => {
            let mut m = Map::new();
            for (k, v) in entries {
                m.insert(k.clone(), expr_to_json_value(v));
            }
            Value::Object(m)
        }
        Expr::FunctionCall { name, args } => {
            let mut m = Map::new();
            m.insert("kind".to_string(), Value::String(name.clone()));
            for (i, a) in args.iter().enumerate() {
                let key = a.name.clone().unwrap_or_else(|| format!("arg{i}"));
                m.insert(key, expr_to_json_value(&a.value));
            }
            Value::Object(m)
        }
        Expr::Spaced(items) | Expr::Comma(items) => {
            Value::Array(items.iter().map(expr_to_json_value).collect())
        }
    }
}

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
