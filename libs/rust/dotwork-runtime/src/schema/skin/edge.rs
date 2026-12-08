//! Every file a skin can arrive as, read as a canonical skin ([`decode_skin`]): an authored
//! `skin.json`, a Dotwork `look.json`, a `render-module/v1` or `v2` manifest, a `dotwork.board`
//! or a brushwork book. Pure: nothing is read from disk, and a board's looks stay named by their `ref`.
//!
//! - A look or module (through [`upgrade_legacy_module`]) is one pass `main`: `wgsl`, else `metal`,
//!   else a `web` target as a `web-frame` pass (the other targets kept under the pass's
//!   `extra.targets`, the chosen target's own keys under `extra.target`). Its params come across with
//!   their sweet spot from the press policy (a policy a sweet spot can't say stays under
//!   `extra.press`, a custom cost under `extra.cost`); slot, surface and data inputs are slots, trigger
//!   inputs cues and scalar, toggle, choice and vec2 inputs drivers; presets are scenes; states, timed
//!   transitions (a curve motion, a cut when it takes no time) and layers as written. A look mixes in
//!   `srgb`. What a skin has no field for is kept in the skin's `extra`: a stepped clock as `temporal`,
//!   `stages`, `sizing` and `pipeline`, the manifest's `extra` object (but `sizes`) as `extra`, and its
//!   unknown keys as they are. Lowering gives them all back to the module.
//! - A board is a `skin` pass per look canvas (`ref` the look, `pin` its dials) and a `web-frame` pass
//!   per URL canvas, each canvas's size, place, page and other keys under the pass's `extra`; the
//!   output is the first canvas on the page that shows. Its title, viewport and pages stay under
//!   `extra`.
//! - A book is a `brushwork` skin with one pass `main`: a layer per entity, in cast order (the entity
//!   under the layer's `extra`), and a scene `scene-<n>` per book scene. Its holds are under
//!   `extra.holds` in book order, as `[entity, hold]` pairs (a JSON object would sort them), a hold's
//!   `children` the same way.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::lower::object;
use super::{
    Blend, BlendStop, Cost, Layer, MixSpace, MotionSpec, Param, ParamType, Pass, PassKind, PassOutput, Scene, Signal,
    SignalKind, Skin, Slot, SlotKind, State, Temporal, TextureFormat, Transition, DEFAULT_OUTPUT, SKIN_FORMAT, TARGETS_KEY,
    TARGET_KEY,
};
use crate::schema::board::{Board, CanvasSpec, PageSpec, BOARD_FORMAT};
use crate::schema::book::{BookDocument, BookHold};
use crate::schema::keyed::KeyedList;
use crate::schema::bundle::RuntimeClass;
use crate::schema::decode::{self, SchemaError};
use crate::schema::graph::slug;
use crate::schema::look::{StateSpec, TransitionSpec, LOOK_FORMAT};
use crate::schema::module::{
    Backend, CostTier, EngineTarget, ModuleInput, ModuleLayer, ModuleManifest, ParamCost, ParamSpec, PressKind, PressPolicy,
    Temporal as ModuleTemporal,
};
use crate::schema::upgrade::{upgrade_legacy_module, BOARD_PROJECT_TITLE};

/// The pass a look or module becomes.
pub const MODULE_PASS: &str = "main";

/// What a file is, by its header.
enum Source {
    Skin,
    Board,
    Book,
    Look,
    Module,
}

fn source_of(value: &Value) -> Result<Source, SchemaError> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    match (text("format"), text("schema")) {
        (Some(SKIN_FORMAT), _) => Ok(Source::Skin),
        (Some(BOARD_FORMAT), _) => Ok(Source::Board),
        (_, Some(_)) => Ok(Source::Module),
        (Some(LOOK_FORMAT), None) => Ok(Source::Look),
        (Some(other), None) => Err(SchemaError::Invalid(format!(
            "A \"{other}\" file isn't a skin, look, render module, board or book."
        ))),
        (None, None) if value.get("entities").is_some() && value.get("scenes").is_some() => Ok(Source::Book),
        (None, None) => Ok(Source::Look),
    }
}

/// A skin from any file it can arrive as (see the module notes). An authored `skin.json` is read
/// strictly ([`Skin::from_value`]). Nothing here validates; [`Skin::validate`] does.
pub fn decode_skin(raw: &str) -> Result<Skin, SchemaError> {
    let value = decode::parse(raw)?;
    match source_of(&value)? {
        Source::Skin => Skin::from_value(value),
        Source::Board => Ok(Skin::from_board(&Board::from_value(value)?)),
        Source::Book => Ok(Skin::from_book(&BookDocument::from_json(raw)?)),
        Source::Module => Skin::from_module(&upgrade_legacy_module(raw)?),
        Source::Look => {
            let mut skin = Skin::from_module(&upgrade_legacy_module(raw)?)?;
            skin.mix_space = Some(MixSpace::Srgb);
            Ok(skin)
        }
    }
}

impl Skin {
    /// A `render-module/v2` manifest as a one-pass skin (see the module notes). Refused when the module
    /// has no `wgsl`, `metal` or `web` target: no canonical pass draws a `webgl2`, `plugin`, `compute`
    /// or `subgraph` module on its own.
    pub fn from_module(module: &ModuleManifest) -> Result<Skin, SchemaError> {
        let mut skin = Skin::new(module.id.clone(), module.name.clone());
        skin.about = module.description.clone();
        match &module.temporal {
            ModuleTemporal::Continuous => skin.temporal = Some(Temporal::Continuous),
            ModuleTemporal::Clockless => {}
            other => {
                skin.extra.insert("temporal".to_string(), Value::from(other.as_str()));
            }
        }
        let mut extra = module.extra.clone().unwrap_or_default();
        if let Some(sizes) = extra.remove("sizes") {
            match serde_json::from_value::<Vec<String>>(sizes.clone()) {
                Ok(sizes) => skin.sizes = Some(sizes),
                Err(_) => {
                    extra.insert("sizes".to_string(), sizes);
                }
            }
        }
        // The manifest's own `extra` object stays one object, so lowering gives it back as written; its
        // unknown keys (none of them a manifest key) sit beside it.
        if !extra.is_empty() {
            skin.extra.insert("extra".to_string(), Value::Object(extra));
        }
        skin.extra.extend(module.unknown.clone());
        if let Some(stages) = &module.stages {
            skin.extra.insert("stages".to_string(), Value::from(stages.clone()));
        }
        if let Some(sizing) = &module.sizing {
            skin.extra.insert("sizing".to_string(), serde_json::to_value(sizing).unwrap_or(Value::Null));
        }
        if let Some(pipeline) = &module.pipeline {
            skin.extra.insert("pipeline".to_string(), pipeline.clone());
        }
        skin.params = module.params.iter().map(param_from_spec).collect();
        for input in module.inputs.iter().flatten() {
            match signal_from_input(input) {
                Some(signal) => skin.signals.push(signal),
                None => skin.slots.push(slot_from_input(input)),
            }
        }
        skin.scenes = module
            .presets
            .iter()
            .map(|(id, preset)| Scene {
                id: id.to_string(),
                label: preset.label.clone(),
                params: preset.values.clone(),
                states: BTreeMap::new(),
                transition: None,
                extra: preset.unknown.clone(),
            })
            .collect();
        skin.states = module.states.iter().flatten().map(state_from_spec).collect();
        skin.transitions = module.transitions.iter().flatten().map(transition_from_spec).collect();
        skin.layers = module.layers.iter().flatten().map(layer_from_module).collect();
        skin.passes.push(pass_from_module(module)?);
        Ok(skin)
    }

    /// A board as a skin of its canvases (see the module notes). A canvas with neither a look nor a
    /// URL draws nothing; it stays under the skin's `extra.canvases`.
    pub fn from_board(board: &Board) -> Skin {
        let title = board.unknown.get("title").and_then(Value::as_str).unwrap_or(BOARD_PROJECT_TITLE);
        let mut skin = Skin::new(slug(title), title);
        let mut extra = board.unknown.clone();
        if let Some(viewport) = &board.viewport {
            extra.insert("viewport".to_string(), serde_json::to_value(viewport).unwrap_or(Value::Null));
        }
        if let Some(pages) = &board.pages {
            extra.insert("pages".to_string(), serde_json::to_value(pages).unwrap_or(Value::Null));
        }
        if let Some(page) = &board.page {
            extra.insert("page".to_string(), Value::from(page.as_str()));
        }
        let mut idle = Vec::new();
        for canvas in &board.canvases {
            match pass_from_canvas(canvas) {
                Some(pass) => skin.passes.push(pass),
                None => idle.push(serde_json::to_value(canvas).unwrap_or(Value::Null)),
            }
        }
        if !idle.is_empty() {
            extra.insert("canvases".to_string(), Value::Array(idle));
        }
        skin.extra = extra;
        let first = board.pages.as_ref().and_then(|pages| pages.first()).map_or(PageSpec::FIRST_ID, |page| page.id.as_str());
        let shown = board.page.as_deref().unwrap_or(first);
        let drawing: Vec<&CanvasSpec> =
            board.canvases.iter().filter(|canvas| canvas.look.is_some() || canvas.url.is_some()).collect();
        let output = drawing
            .iter()
            .find(|canvas| canvas.page.as_deref().unwrap_or(first) == shown)
            .or(drawing.first())
            .map(|canvas| format!("{}.{DEFAULT_OUTPUT}", pass_id(&canvas.id)));
        skin.output = output;
        skin
    }

    /// A brushwork book as a skin (see the module notes).
    pub fn from_book(book: &BookDocument) -> Skin {
        let id = book.name.as_deref().map_or_else(|| "book".to_string(), slug);
        let mut skin = Skin::new(id, book.name.clone().unwrap_or_else(|| "Book".to_string()));
        skin.runtime_class = Some(RuntimeClass::Brushwork);
        skin.temporal = Some(Temporal::Continuous);
        skin.passes.push(Pass::new(MODULE_PASS, PassKind::Brushwork));
        skin.layers = book
            .entities
            .iter()
            .map(|(id, entity)| Layer {
                id: id.to_string(),
                label: None,
                owns: Vec::new(),
                initial: None,
                blend: None,
                extra: object(serde_json::to_value(entity)),
            })
            .collect();
        skin.scenes = book
            .scenes
            .iter()
            .enumerate()
            .map(|(index, scene)| {
                let mut extra = scene.unknown.clone();
                if let Some(holds) = &scene.holds {
                    extra.insert("holds".to_string(), ordered_holds(holds));
                }
                Scene {
                    id: format!("scene-{}", index + 1),
                    label: scene.name.clone(),
                    params: Map::new(),
                    states: BTreeMap::new(),
                    transition: None,
                    extra,
                }
            })
            .collect();
        let mut extra = book.unknown.clone();
        if let Some(palette) = &book.palette {
            extra.insert("palette".to_string(), Value::Object(palette.clone()));
        }
        if let Some(backplates) = &book.backplates {
            extra.insert("backplates".to_string(), serde_json::to_value(backplates).unwrap_or(Value::Null));
        }
        skin.extra = extra;
        skin
    }
}

/// Holds in book order as `[entity, hold]` pairs, each hold's `children` the same way.
fn ordered_holds(holds: &KeyedList<BookHold>) -> Value {
    let pairs = holds.iter().map(|(entity, hold)| {
        let mut written = serde_json::to_value(hold).unwrap_or(Value::Null);
        if let (Some(children), Value::Object(fields)) = (&hold.children, &mut written) {
            fields.insert("children".to_string(), ordered_holds(children));
        }
        Value::Array(vec![Value::from(entity), written])
    });
    Value::Array(pairs.collect())
}

/// A canvas id as a pass id: a word without dots.
fn pass_id(canvas: &str) -> String {
    let id = canvas.replace('.', "-");
    if id.trim().is_empty() {
        "canvas".to_string()
    } else {
        id
    }
}

fn pass_from_canvas(canvas: &CanvasSpec) -> Option<Pass> {
    let id = pass_id(&canvas.id);
    let mut extra = canvas.unknown.clone();
    let mut pass = match (&canvas.look, &canvas.url) {
        (Some(look), url) => {
            let mut pass = Pass::new(id, PassKind::Skin);
            pass.reference = Some(look.clone());
            pass.pin = canvas.dials.clone().unwrap_or_default();
            if let Some(url) = url {
                extra.insert("url".to_string(), Value::from(url.as_str()));
            }
            pass
        }
        (None, Some(url)) => {
            let mut pass = Pass::new(id, PassKind::WebFrame);
            pass.entry = Some(url.clone());
            pass
        }
        (None, None) => return None,
    };
    if pass.id != canvas.id {
        extra.insert("canvas".to_string(), Value::from(canvas.id.as_str()));
    }
    extra.insert("size".to_string(), Value::from(canvas.size.clone()));
    extra.insert("position".to_string(), Value::from(canvas.position.clone()));
    if let Some(name) = &canvas.name {
        extra.insert("name".to_string(), Value::from(name.as_str()));
    }
    if let Some(page) = &canvas.page {
        extra.insert("page".to_string(), Value::from(page.as_str()));
    }
    if let Some(output) = &canvas.output {
        extra.insert("output".to_string(), serde_json::to_value(output).unwrap_or(Value::Null));
    }
    if let Some(locked) = &canvas.locked {
        extra.insert("locked".to_string(), Value::from(locked.clone()));
    }
    pass.extra = extra;
    Some(pass)
}

/// The module's `wgsl`, else `metal`, else `web` target as pass `main`.
fn pass_from_module(module: &ModuleManifest) -> Result<Pass, SchemaError> {
    let order = [(Backend::Wgsl, PassKind::Wgsl), (Backend::Metal, PassKind::Metal), (Backend::Web, PassKind::WebFrame)];
    let Some((chosen, kind)) =
        order.into_iter().find_map(|(backend, kind)| module.targets.iter().position(|target| target.backend == backend).map(|at| (at, kind)))
    else {
        let backends: Vec<&str> = module.targets.iter().map(|target| target.backend.as_str()).collect();
        return Err(SchemaError::Invalid(format!(
            "Module \"{}\" has no wgsl, metal or web target (it has {}), so no skin pass draws it.",
            module.id,
            if backends.is_empty() { "none".to_string() } else { backends.join(", ") }
        )));
    };
    let target = &module.targets[chosen];
    let mut pass = Pass::new(MODULE_PASS, kind);
    pass.entry = target.entry.clone();
    pass.uses = match &target.backend {
        Backend::Wgsl => target.libs.clone(),
        _ => target.spices.clone(),
    };
    let own = EngineTarget { entry: None, libs: None, spices: None, ..target.clone() };
    let own = object(serde_json::to_value(own));
    let own: Map<String, Value> = own.into_iter().filter(|(key, _)| key != "backend").collect();
    if !own.is_empty() {
        pass.extra.insert(TARGET_KEY.to_string(), Value::Object(own));
    }
    let others: Vec<Value> = module
        .targets
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != chosen)
        .map(|(_, target)| serde_json::to_value(target).unwrap_or(Value::Null))
        .collect();
    if !others.is_empty() {
        pass.extra.insert(TARGETS_KEY.to_string(), Value::Array(others));
    }
    if let Some(output) = module.outputs.iter().flatten().next() {
        let format = output
            .format
            .as_deref()
            .map(TextureFormat::from)
            .filter(|format| !matches!(format, TextureFormat::Rgba8Unorm | TextureFormat::Other(_)));
        let id = Some(output.id.clone()).filter(|id| id != DEFAULT_OUTPUT);
        if id.is_some() || format.is_some() {
            pass.output = Some(PassOutput { id, format, scale: None, extra: Map::new() });
        }
    }
    Ok(pass)
}

fn param_from_spec(spec: &ParamSpec) -> Param {
    let mut param = Param::new(spec.id.clone(), ParamType::from(spec.kind.as_str()), spec.default.clone());
    param.label = spec.label.clone();
    param.help = spec.help.clone();
    param.group = spec.group.clone();
    param.role = spec.role.clone();
    param.unit = spec.unit.clone();
    param.min = spec.min;
    param.max = spec.max;
    param.step = spec.step;
    param.options = spec.options.clone();
    param.hidden = spec.hidden.filter(|hidden| *hidden);
    let mut extra = spec.unknown.clone();
    if param.kind == ParamType::Number {
        if let Some(wrap) = extra.get("wrap").and_then(Value::as_f64) {
            param.wrap = Some(wrap);
            extra.remove("wrap");
        }
    }
    match &spec.cost {
        None | Some(ParamCost::Tier(CostTier::Live)) => {}
        Some(ParamCost::Tier(CostTier::Rebake)) => param.cost = Some(Cost::Bake),
        Some(ParamCost::Tier(CostTier::Prepare)) => param.cost = Some(Cost::Prepare),
        Some(other) => {
            extra.insert("cost".to_string(), serde_json::to_value(other).unwrap_or(Value::Null));
        }
    }
    if let Some(press) = &spec.press {
        match sweet_of(press, &param.kind) {
            Some(sweet) => param.sweet = Some(sweet),
            None if is_default_press(press, &param.kind) => {}
            None => {
                extra.insert("press".to_string(), serde_json::to_value(press).unwrap_or(Value::Null));
            }
        }
    }
    param.extra = extra;
    param
}

/// The sweet spot a press policy says, for a param of the kind it suits: a number's range, a colour's
/// palette or a choice's options.
fn sweet_of(press: &PressPolicy, kind: &ParamType) -> Option<Vec<Value>> {
    if !press.unknown.is_empty() {
        return None;
    }
    let strings = |items: &Option<Vec<String>>| -> Option<Vec<Value>> {
        items.as_ref().map(|items| items.iter().map(|item| Value::from(item.as_str())).collect())
    };
    match (&press.policy, kind) {
        (PressKind::SweetRange, ParamType::Number) => Some(vec![Value::from(press.min?), Value::from(press.max?)]),
        (PressKind::SweetPalette, ParamType::Color) => strings(&press.colors),
        (PressKind::SweetOptions, ParamType::Choice) => strings(&press.options),
        _ => None,
    }
}

/// The policy lowering gives a param with no sweet spot: `rollable` for a seed, `fixed` otherwise.
fn is_default_press(press: &PressPolicy, kind: &ParamType) -> bool {
    let bare = press.min.is_none()
        && press.max.is_none()
        && press.colors.is_none()
        && press.options.is_none()
        && press.unknown.is_empty();
    let default = if *kind == ParamType::Seed { PressKind::Rollable } else { PressKind::Fixed };
    bare && press.policy == default
}

/// A signal input (`trigger`, `scalar`, `toggle`, `choice`, `vec2`) as a cue or driver.
fn signal_from_input(input: &ModuleInput) -> Option<Signal> {
    if input.port.as_deref().is_some_and(|port| port != "signal") || input.slot.is_some() {
        return None;
    }
    let (kind, value_type) = match input.kind.as_deref()? {
        "trigger" => (SignalKind::Cue, None),
        "scalar" => (SignalKind::Driver, None),
        "toggle" => (SignalKind::Driver, Some(ParamType::Bool)),
        "choice" => (SignalKind::Driver, Some(ParamType::Choice)),
        "vec2" => (SignalKind::Driver, Some(ParamType::Vec2)),
        _ => return None,
    };
    let mut extra = input.unknown.clone();
    let driver = kind == SignalKind::Driver;
    let min = if driver { take_f64(&mut extra, "min") } else { None };
    let max = if driver { take_f64(&mut extra, "max") } else { None };
    let options = if driver { take_strings(&mut extra, "options") } else { None };
    if input.required == Some(true) {
        extra.insert("required".to_string(), Value::Bool(true));
    }
    Some(Signal { id: input.id.clone(), label: input.label.clone(), kind, value_type, min, max, options, extra })
}

/// A medium, surface or data input as a slot: an image, mask or text slot as its media slot says, a
/// surface another pass would feed, or data (its kind under `extra.kind`).
fn slot_from_input(input: &ModuleInput) -> Slot {
    let mut extra = input.unknown.clone();
    let kind = match &input.slot {
        Some(media) => match media.kind.as_str() {
            "text" => SlotKind::Text,
            "image" => SlotKind::Image,
            "mask" => SlotKind::Mask,
            other => {
                extra.insert("slotKind".to_string(), Value::from(other));
                SlotKind::Data
            }
        },
        None if input.port.as_deref() == Some("surface") => SlotKind::Surface,
        None => {
            if let Some(kind) = &input.kind {
                extra.insert("kind".to_string(), Value::from(kind.as_str()));
            }
            SlotKind::Data
        }
    };
    let written = extra.remove("default");
    let default = input.slot.as_ref().and_then(|media| media.placeholder.clone()).map(Value::String).or(written);
    Slot {
        id: input.id.clone(),
        label: input.label.clone(),
        kind,
        required: input.required.filter(|required| *required),
        accepts: None,
        default,
        max_chars: None,
        live: None,
        extra,
    }
}

fn take_f64(map: &mut Map<String, Value>, key: &str) -> Option<f64> {
    let value = map.get(key)?.as_f64()?;
    map.remove(key);
    Some(value)
}

fn take_strings(map: &mut Map<String, Value>, key: &str) -> Option<Vec<String>> {
    let value = serde_json::from_value::<Vec<String>>(map.get(key)?.clone()).ok()?;
    map.remove(key);
    Some(value)
}

fn state_from_spec(state: &StateSpec) -> State {
    State {
        id: state.id.clone(),
        label: state.label.clone(),
        layer: state.layer.clone(),
        values: state.values.clone(),
        extra: state.unknown.clone(),
    }
}

/// A transition's duration and curve as a motion: none when it says neither, a cut when it takes no
/// time, a curve otherwise.
fn transition_from_spec(transition: &TransitionSpec) -> Transition {
    let motion = match (transition.duration, &transition.curve) {
        (None, None) => None,
        (Some(seconds), None) if seconds <= 0.0 => Some(MotionSpec::Cut { delay: None }),
        (duration, curve) => Some(MotionSpec::Curve { curve: curve.clone(), duration, delay: None }),
    };
    Transition {
        from: transition.from.clone(),
        to: transition.to.clone(),
        layer: transition.layer.clone(),
        when: transition.when.clone(),
        motion,
        interruptible: transition.interruptible.filter(|interruptible| !*interruptible),
        extra: transition.unknown.clone(),
    }
}

/// A layer as written. A blend stop that doesn't read as `[at, state]` drops out of the blend, which
/// stays as written under `extra.blend`.
fn layer_from_module(layer: &ModuleLayer) -> Layer {
    let mut extra = layer.unknown.clone();
    let blend = layer.blend.as_ref().map(|blend| {
        if blend.stops.iter().any(|stop| stop.stop().is_none()) {
            extra.insert("blend".to_string(), serde_json::to_value(blend).unwrap_or(Value::Null));
        }
        Blend {
            input: blend.input.clone(),
            stops: blend
                .stops
                .iter()
                .filter_map(|stop| {
                    let (at, state) = stop.stop()?;
                    let extra = match stop {
                        crate::schema::module::BlendStop::At(written) => written.unknown.clone(),
                        _ => Map::new(),
                    };
                    Some(BlendStop { at, state: state.to_string(), extra })
                })
                .collect(),
            extra: blend.unknown.clone(),
        }
    });
    Layer {
        id: layer.id.clone(),
        label: layer.label.clone(),
        owns: layer.owned().to_vec(),
        initial: layer.initial.clone(),
        blend,
        extra,
    }
}
