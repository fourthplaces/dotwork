//! The reader: `WasmRenderPlayer`, the stateful web player of pkg-reader and pkg-studio, over
//! dotwork-schema and dotwork-eval alone.
//!
//! It plays a published `render-bundle/v2` (what `WasmRenderStudio.exportBundleJson` writes) or a
//! `.dotwork` (its skin, with the saved config applied), and evaluates frames at exactly the
//! [`FrameClock`] and viewport the host passes: the host owns time, as it did with the original
//! runtime. Every call answers JSON in the original runtime's wire:
//!
//! - **Plans** ([`plan_wire`]): [`RenderPlan::to_value`] with the original's compatibility kept:
//!   `document_revision` from 1 (the original's first revision); packed floats written as the
//!   shortest decimal of their `f32` (as serde writes an `f32`); every pass's `layers` with the
//!   unnamed default layer `""` (`{state: null, progress: 1}` when it has no states);
//!   `needs_prepare` on a node's first frame; `schedule.reason` in the original's words
//!   (`scene_transition`, `layer_state_transition`, `continuous_module`) and conditions (states and
//!   continuous modules animate whether or not the cue clock runs); `next_carry`, where each node's
//!   layers stand (`{state, progress, moving, start_secs, duration_secs}` by layer, start on the
//!   cue clock); `cue_beats` once a host sets them, and `cue_remaining_secs` to the next beat.
//! - **Outcomes**, tagged by `outcome`: `applied` / `unknown_public_param` / `unknown_role`
//!   (params and roles, with `targets_updated`), `applied` / `unknown_slot` (inputs), `fired` /
//!   `unknown_cue` / `failed` (cues), `applied` / `unknown_driver` (drivers, with the document
//!   bindings it moved as `bindings_updated` and `cues_fired`; a driver's first value has no
//!   previous one, so it crosses nothing), `started` / `already_active` / `unknown_scene`
//!   (scenes); rolls answer `{seed, rolled_nodes, ledger}`.
//! - **Loading** starts the document's first scene (scene 0: the author's first preset), as the
//!   original runtime did, unless a `.dotwork` config names its scene.
//!
//! Malformed JSON, a value a param can't take, a colour that isn't one, a capability this player
//! lacks: these are refusals (`Err`, a JS exception). An id the bundle doesn't have is an outcome.
//!
//! `WasmRenderStudio` (the `studio` module) shares [`start_runtime`], [`parse_viewport`],
//! [`parse_clock`], [`evaluate_wire`] (with a [`Drawn`] kept beside its runtime) and
//! [`set_driver_wire`], so its live frames are the player's ticks. From Rust it may also make a
//! player of an exported bundle with `WasmRenderPlayer::new` and call its methods.

use std::collections::{BTreeMap, BTreeSet};

use dotwork_runtime::eval::value::{from_f64, number};
use dotwork_runtime::eval::{
    check, clamp, Carry, Curve, DialSpec, DialType, DriverOutcome, EvaluatedPass, FrameClock, HexColor, InputKind,
    LayerStatus, LiveRuntime, ModuleSet, Motion, RenderDocument, RenderPlan, RollMode, SceneTransitionRequest, Schedule,
    StateRun, Surface, ASPECT_DRIVER,
};
use dotwork_runtime::schema::skin::Capability;
use dotwork_runtime::schema::{DotworkBundle, PublicInterface, PublishedBundle, SkinConfig, SlotInputValue, SlotSpec, DOTWORK_FORMAT};
use serde_json::{json, Map, Value};

pub use bindings::WasmRenderPlayer;

/// What the web player runs: it evaluates every kind of skin and leaves the drawing to its host
/// (WebGL2/WebGPU, the JS Brushwork engine, a sandboxed frame).
const WEB_CAPABILITIES: &[Capability] =
    &[Capability::Wgsl, Capability::BrushworkGpu, Capability::BrushworkJs, Capability::WebFrame];

/// The unnamed default layer's id on the wire, as in the evaluator.
pub(crate) const DEFAULT_LAYER: &str = "";

// MARK: - Shared wire

/// JSON text, or a refusal naming the argument.
pub(crate) fn parse_json(text: &str, what: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("{what} isn't JSON: {e}."))
}

/// A host clock: `{transition_secs, cue_clock: {mode, secs}, ambient_secs, since_last_input_secs,
/// calm}`, missing members 0, paused and false.
pub(crate) fn parse_clock(text: &str) -> Result<FrameClock, String> {
    Ok(FrameClock::from_value(&parse_json(text, "clock_json")?))
}

/// A viewport: `{width, height, backing_scale, mm_per_px}` (points, backing pixels per point,
/// millimetres per backing pixel); missing members 0, 0, 1 and unknown.
pub(crate) fn parse_viewport(text: &str) -> Result<Surface, String> {
    let value = parse_json(text, "viewport_json")?;
    let o = value.as_object().ok_or_else(|| "viewport_json must be an object.".to_owned())?;
    let get = |key: &str| o.get(key).and_then(number);
    let d = Surface::default();
    Ok(Surface {
        width: get("width").unwrap_or(d.width),
        height: get("height").unwrap_or(d.height),
        backing_scale: get("backing_scale").unwrap_or(d.backing_scale),
        mm_per_px: get("mm_per_px"),
    })
}

fn cut() -> SceneTransitionRequest {
    SceneTransitionRequest { mode: "cut".to_owned(), ..SceneTransitionRequest::default() }
}

/// A document's runtime as the original runtime started one: `scene` active, else the document's
/// first scene (scene 0, the author's first preset), landed at once at time 0.
pub(crate) fn start_runtime(doc: &RenderDocument, modules: &ModuleSet, scene: Option<&str>) -> Result<LiveRuntime, String> {
    let mut runtime = LiveRuntime::new();
    if let Some(scene) = scene.or_else(|| doc.scenes.first().map(|s| s.id.as_str())) {
        runtime.go_to_scene(doc, modules, scene, &cut(), &FrameClock::default()).map_err(|e| e.message)?;
    }
    Ok(runtime)
}

/// The nodes a host has been sent frames of, each with the module it drew: the original runtime
/// asked its host to prepare a node (`needs_prepare`) on the node's first frame, and again when the
/// node came to run another module. Keep one beside each runtime that [`evaluate_wire`] drives.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Drawn {
    nodes: BTreeMap<String, String>,
}

impl Drawn {
    /// Note this frame's passes; the nodes among them drawn for the first time (or with a new module).
    fn note(&mut self, passes: &[EvaluatedPass]) -> BTreeSet<String> {
        let mut fresh = BTreeSet::new();
        for pass in passes {
            if self.nodes.get(&pass.node_id) != Some(&pass.module_id) {
                self.nodes.insert(pass.node_id.clone(), pass.module_id.clone());
                fresh.insert(pass.node_id.clone());
            }
        }
        fresh
    }
}

/// One frame at exactly the host's clock and viewport, in the original wire: the surface's aspect
/// ratio sets the built-in `aspect` driver first, then the plan is evaluated and written by
/// [`plan_wire`]. `WasmRenderPlayer.tickJson` and `WasmRenderStudio.evaluateLiveJson` both answer
/// this; `drawn` is the caller's memory of what it has drawn (see [`Drawn`]).
pub(crate) fn evaluate_wire(
    runtime: &mut LiveRuntime,
    doc: &RenderDocument,
    modules: &ModuleSet,
    clock: &FrameClock,
    surface: &Surface,
    beats: Option<&CueBeats>,
    drawn: &mut Drawn,
) -> Value {
    runtime.follow_surface(doc, modules, surface, clock);
    let mut plan = runtime.evaluate(doc, modules, clock, surface);
    plan.frame_uniforms.cue_remaining_secs = beats.and_then(|b| b.remaining(clock.cue_clock.secs));
    plan_wire(&plan, runtime, doc, modules, clock, beats, drawn)
}

/// A plan in the original runtime's wire (see the module docs). `runtime` is the one that just
/// evaluated `plan` at `clock`; `drawn` notes the plan's passes as drawn.
pub(crate) fn plan_wire(
    plan: &RenderPlan,
    runtime: &LiveRuntime,
    doc: &RenderDocument,
    modules: &ModuleSet,
    clock: &FrameClock,
    beats: Option<&CueBeats>,
    drawn: &mut Drawn,
) -> Value {
    let fresh = drawn.note(&plan.passes);
    let mut out = plan.to_value();
    if let Some(o) = out.as_object_mut() {
        o.insert("document_revision".to_owned(), json!(plan.document_revision.max(1)));
        o.insert("passes".to_owned(), passes_wire(&plan.passes, &fresh));
        if let (Some(t), Some(wire)) = (&plan.transition, o.get_mut("transition").and_then(Value::as_object_mut)) {
            wire.insert("from_passes".to_owned(), passes_wire(&t.from_passes, &BTreeSet::new()));
            wire.insert("to_passes".to_owned(), passes_wire(&t.to_passes, &fresh));
        }
        o.insert("schedule".to_owned(), schedule_wire(plan, runtime, doc, modules, clock));
        if let Some(beats) = beats {
            o.insert("cue_beats".to_owned(), beats.to_value());
        }
        o.insert("next_carry".to_owned(), next_carry_wire(runtime, doc, clock));
    }
    out
}

fn passes_wire(passes: &[EvaluatedPass], fresh: &BTreeSet<String>) -> Value {
    Value::Array(
        passes
            .iter()
            .map(|pass| {
                let mut wire = pass_wire(pass);
                if fresh.contains(&pass.node_id) {
                    if let Some(o) = wire.as_object_mut() {
                        o.insert("needs_prepare".to_owned(), Value::Bool(true));
                    }
                }
                wire
            })
            .collect(),
    )
}

/// [`EvaluatedPass::to_value`] with its packed floats as `f32` decimals and the default layer
/// always listed.
pub(crate) fn pass_wire(pass: &EvaluatedPass) -> Value {
    let mut out = pass.to_value();
    if let Some(packed) = out.get_mut("packed").and_then(Value::as_object_mut) {
        packed.insert("floats".to_owned(), Value::Array(pass.packed.floats.iter().map(|x| f32_wire(*x)).collect()));
    }
    if let Some(o) = out.as_object_mut() {
        o.insert("layers".to_owned(), layers_wire(&pass.layers));
    }
    out
}

/// An `f32` as serde writes one: its shortest round-trip decimal (`0.35`, not the `f64` widening
/// `0.3499999940395355`). Not-finite floats have no JSON form and are `null`.
pub(crate) fn f32_wire(x: f32) -> Value {
    if !x.is_finite() {
        return Value::Null;
    }
    // `f32`'s Display is its shortest round-trip decimal; at most 9 digits, so the nearest `f64`
    // writes back as the same digits.
    let shortest: f64 = x.to_string().parse().unwrap_or_else(|_| f64::from(x));
    from_f64(shortest)
}

/// Layer statuses by id. The unnamed default layer `""` is always there: the evaluator lists it
/// only when it has states, the original listed it idle (`{state: null, progress: 1}`) otherwise.
pub(crate) fn layers_wire(layers: &BTreeMap<String, LayerStatus>) -> Value {
    let mut out: Map<String, Value> = layers.iter().map(|(id, status)| (id.clone(), status.to_value())).collect();
    out.entry(DEFAULT_LAYER).or_insert_with(|| json!({ "state": null, "progress": 1 }));
    Value::Object(out)
}

/// Where each node's layers stand at `clock`, as the original runtime handed them back
/// (`next_carry`): by node, then by layer, `{state, progress, moving, start_secs, duration_secs}`.
/// A layer mid-transition is `moving`, heading to `state`, `progress` of the way (linear in time,
/// as the layer statuses count it), started at `start_secs` on the cue clock and taking
/// `duration_secs`; a layer at rest is at progress 1 with start and duration 0. Every node lists the
/// default layer `""`. `runtime` is the one that just evaluated the frame at `clock`, so this reads
/// the same states the frame shows: cues and inputs fired on the cue clock, a paused or zero clock.
pub(crate) fn next_carry_wire(runtime: &LiveRuntime, doc: &RenderDocument, clock: &FrameClock) -> Value {
    let mut out = Map::new();
    for node in &doc.nodes {
        if let Some(run) = runtime.state_run(&node.id) {
            out.insert(node.id.clone(), Value::Object(node_carry(run, clock)));
        }
    }
    Value::Object(out)
}

fn node_carry(run: &StateRun, clock: &FrameClock) -> Map<String, Value> {
    let statuses = run.layer_status();
    let mut layers = Map::new();
    if !run.look().states.is_empty() {
        // The carry at this moment (its times counted from now). The run's last frame already took
        // in every input up to now, so its rendered values stand in for the base: a carry's states
        // and times don't depend on it, only its starting values do, which the wire leaves out.
        let now = run.canvas_time(clock.cue_clock.secs);
        let evaluation = run.evaluate_at(run.rendered(), now);
        for (id, carry) in &evaluation.carry {
            layers.insert(id.clone(), layer_carry(Some(carry), statuses.get(id), now));
        }
    }
    for (id, status) in statuses {
        if !layers.contains_key(id) {
            layers.insert(id.clone(), layer_carry(None, Some(status), 0.0));
        }
    }
    layers.entry(DEFAULT_LAYER).or_insert_with(|| layer_carry(None, None, 0.0));
    layers
}

/// One layer's `next_carry` entry. `carry` is its carry at canvas time `now` (times counted from
/// `now`); `status` its status in the frame.
fn layer_carry(carry: Option<&Carry>, status: Option<&LayerStatus>, now: f64) -> Value {
    let entry = |state: Option<&str>, progress: f64, moving: bool, start: f64, duration: f64| {
        json!({
            "state": state,
            "progress": from_f64(progress),
            "moving": moving,
            "start_secs": from_f64(start),
            "duration_secs": from_f64(duration),
        })
    };
    let unit = |x: f64| x.clamp(0.0, 1.0);
    match carry.map(|c| &c.motion) {
        Some(Motion::Moving { to, start, duration, .. }) => {
            // As the layer status counts it: (now - start) / duration, held to 0-1.
            let progress = status.map_or_else(|| unit(-start / duration), |s| s.progress);
            entry(Some(to.as_str()), progress, true, now + start, *duration)
        }
        Some(Motion::Lanes(lt)) => {
            // A skin transition ends when its last dial is at rest; the status's progress is the
            // time since its start over that span.
            let elapsed = -lt.start;
            let progress = status.map_or(0.0, |s| s.progress);
            let duration = if progress > 0.0 && progress < 1.0 { elapsed / progress } else { elapsed.max(0.0) };
            entry(Some(lt.to.as_str()), progress, true, now + lt.start, duration)
        }
        Some(Motion::Rest(rest)) => {
            let state = status.and_then(|s| s.state.as_deref()).or(rest.as_deref());
            entry(state, status.map_or(1.0, |s| s.progress), false, 0.0, 0.0)
        }
        None => entry(status.and_then(|s| s.state.as_deref()), status.map_or(1.0, |s| s.progress), false, 0.0, 0.0),
    }
}

/// Set a driver as the original runtime did: bindings and module inputs follow it, and cues whose
/// `at_progress` it crosses from its previous value fire. A driver's first value (none yet, or none
/// since a reset) has no previous one, so it crosses nothing.
pub(crate) fn set_driver_wire(
    runtime: &mut LiveRuntime,
    doc: &RenderDocument,
    modules: &ModuleSet,
    driver: &str,
    value: f64,
    clock: &FrameClock,
) -> Result<DriverOutcome, String> {
    let first = runtime.driver_value(driver).is_none();
    let outcome = if first && doc.cues.iter().any(|c| c.at_progress.is_some()) {
        let mut quiet = doc.clone();
        for cue in &mut quiet.cues {
            cue.at_progress = None;
        }
        runtime.set_driver(&quiet, modules, driver, value, clock)
    } else {
        runtime.set_driver(doc, modules, driver, value, clock)
    };
    outcome.map_err(|e| e.message)
}

/// The original runtime's redraw schedule: a scene transition, then any layer mid-transition (the
/// cue clock running or not), then a driver's lag filter settling, then a continuous module (unless
/// calm); else idle.
fn schedule_wire(plan: &RenderPlan, runtime: &LiveRuntime, doc: &RenderDocument, modules: &ModuleSet, clock: &FrameClock) -> Value {
    let animate = |reason: &str| json!({ "schedule": "animate", "reason": reason });
    if plan.transition.is_some() {
        return animate("scene_transition");
    }
    if doc.nodes.iter().filter_map(|n| runtime.state_run(&n.id)).any(|run| run.is_transitioning()) {
        return animate("layer_state_transition");
    }
    if matches!(&plan.schedule, Schedule::Animate(reason) if reason.as_str() == "driver_filter") {
        return animate("driver_filter");
    }
    let continuous = doc.nodes.iter().any(|n| modules.get(&n.module).is_some_and(|m| m.look.is_continuous()));
    if continuous && !clock.calm {
        return animate("continuous_module");
    }
    json!({ "schedule": "idle" })
}

/// The beats a host set for the cue clock (`setCueBeatsJson`): seconds on the cue clock, as a list
/// (`indexed`) or by name (`named`). Each frame's `cue_remaining_secs` counts down to the next one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CueBeats {
    Indexed(Vec<f64>),
    Named(Vec<(String, f64)>),
}

impl CueBeats {
    /// `[1, 2.5]`, `{"a": 1}`, `{"kind": "indexed", "beats": [...]}` or `{"kind": "named", "beats":
    /// {...}}`; `null` (or no beats) clears them.
    pub(crate) fn from_json(text: &str) -> Result<Option<Self>, String> {
        let value = parse_json(text, "beats_json")?;
        let beats = match &value {
            Value::Object(o) if o.contains_key("beats") => &o["beats"],
            other => other,
        };
        let secs = |v: &Value| number(v).filter(|x| x.is_finite());
        let refused = || "Cue beats are seconds on the cue clock: a list or a map of numbers.".to_owned();
        match beats {
            Value::Null => Ok(None),
            Value::Array(items) => {
                items.iter().map(secs).collect::<Option<Vec<f64>>>().map(|b| Some(Self::Indexed(b))).ok_or_else(refused)
            }
            Value::Object(named) => named
                .iter()
                .map(|(k, v)| secs(v).map(|x| (k.clone(), x)))
                .collect::<Option<Vec<(String, f64)>>>()
                .map(|b| Some(Self::Named(b)))
                .ok_or_else(refused),
            _ => Err(refused()),
        }
    }

    fn times(&self) -> Vec<f64> {
        match self {
            Self::Indexed(beats) => beats.clone(),
            Self::Named(beats) => beats.iter().map(|(_, t)| *t).collect(),
        }
    }

    /// Seconds from `cue_secs` to the next beat after it; `None` past the last.
    fn remaining(&self, cue_secs: f64) -> Option<f64> {
        self.times().into_iter().filter(|t| *t > cue_secs).reduce(f64::min).map(|t| t - cue_secs)
    }

    fn to_value(&self) -> Value {
        match self {
            Self::Indexed(beats) => json!({ "kind": "indexed", "beats": beats.iter().map(|t| from_f64(*t)).collect::<Vec<Value>>() }),
            Self::Named(beats) => json!({
                "kind": "named",
                "beats": Value::Object(beats.iter().map(|(k, t)| (k.clone(), from_f64(*t))).collect()),
            }),
        }
    }
}

// MARK: - The public interface

#[derive(Clone, Debug)]
struct ParamControl {
    id: String,
    node: String,
    param: String,
}

#[derive(Clone, Debug)]
struct RoleControl {
    role: String,
    /// `(node, param)`.
    targets: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
struct SlotControl {
    id: String,
    /// `text`, `image`, `mask`, ...
    kind: String,
    node: String,
    port: String,
    /// A `.dotwork` skin slot's fallback: text, or an asset key.
    fallback: Option<String>,
}

/// What a host may touch, read once from the bundle's public interface (and a skin's slots).
#[derive(Clone, Debug, Default)]
struct Controls {
    params: Vec<ParamControl>,
    roles: Vec<RoleControl>,
    slots: Vec<SlotControl>,
    drivers: Vec<String>,
}

impl Controls {
    fn read(public: &PublicInterface, skin_slots: &[SlotSpec]) -> Self {
        let mut slots: Vec<SlotControl> = public
            .slots
            .iter()
            .map(|s| SlotControl {
                id: s.id.clone(),
                kind: s.kind.as_str().to_owned(),
                node: s.target.node.clone(),
                port: s.target.port.clone(),
                fallback: None,
            })
            .collect();
        // A skin's slots add their fallbacks, and any slot with a target the interface left out.
        for spec in skin_slots {
            match slots.iter_mut().find(|s| s.id == spec.id) {
                Some(slot) => slot.fallback.clone_from(&spec.fallback),
                None => {
                    if let Some(target) = &spec.target {
                        slots.push(SlotControl {
                            id: spec.id.clone(),
                            kind: spec.kind.as_str().to_owned(),
                            node: target.node.clone(),
                            port: target.port.clone(),
                            fallback: spec.fallback.clone(),
                        });
                    }
                }
            }
        }
        Self {
            params: public
                .params
                .iter()
                .map(|p| ParamControl { id: p.id.clone(), node: p.target.node.clone(), param: p.target.param.clone() })
                .collect(),
            roles: public
                .roles
                .iter()
                .map(|r| RoleControl {
                    role: r.role.clone(),
                    targets: r.targets.iter().map(|t| (t.node.clone(), t.param.clone())).collect(),
                })
                .collect(),
            slots,
            drivers: public.drivers.iter().map(|d| d.id.clone()).collect(),
        }
    }

    fn param(&self, id: &str) -> Option<&ParamControl> {
        self.params.iter().find(|p| p.id == id)
    }

    fn role(&self, role: &str) -> Option<&RoleControl> {
        self.roles.iter().find(|r| r.role == role)
    }

    fn slot(&self, id: &str) -> Option<&SlotControl> {
        self.slots.iter().find(|s| s.id == id)
    }
}

fn interface_value(public: &PublicInterface) -> Value {
    serde_json::to_value(public).unwrap_or_else(|_| json!({}))
}

/// `#rrggbb` / `#rrggbbaa`, lowercased.
fn canonical_colour(role: &str, colour: &str) -> Result<String, String> {
    HexColor::canonical(colour)
        .ok_or_else(|| format!("{role} takes a colour, \"#rrggbb\" or \"#rrggbbaa\"; {colour:?} isn't one."))
}

fn check_modules(doc: &RenderDocument, modules: &ModuleSet) -> Result<(), String> {
    match doc.nodes.iter().find(|n| modules.get(&n.module).is_none()) {
        Some(node) => {
            Err(format!("Node \"{}\" uses module \"{}\", which the bundle doesn't include.", node.id, node.module))
        }
        None => Ok(()),
    }
}

/// A `.dotwork` config's saved taste, written into the document as the nodes' own values: tuned
/// params, colour roles and locks (scenes may still override them, as in the designer).
fn apply_tuning(doc: &mut RenderDocument, controls: &Controls, config: &SkinConfig) -> Result<(), String> {
    for (node_id, values) in &config.params {
        if let Some(node) = doc.nodes.iter_mut().find(|n| n.id == *node_id) {
            for (param, value) in values {
                node.params.insert(param.clone(), value.clone());
            }
        }
    }
    for (role, colour) in &config.roles {
        let hex = canonical_colour(role, colour)?;
        let targets = controls.role(role).map(|r| r.targets.as_slice()).unwrap_or_default();
        for (node_id, param) in targets {
            if let Some(node) = doc.nodes.iter_mut().find(|n| n.id == *node_id) {
                node.params.insert(param.clone(), Value::String(hex.clone()));
            }
        }
    }
    doc.locked.extend(config.locks.iter().map(|t| (t.node.clone(), t.param.clone())));
    Ok(())
}

/// A driver value: a number, or `{kind: "scalar", value}`.
fn driver_scalar(value: &Value) -> Option<f64> {
    let x = match value {
        Value::Object(o) => match o.get("kind").and_then(Value::as_str) {
            None | Some("scalar") => o.get("value").and_then(number),
            Some(_) => None,
        },
        other => number(other),
    }?;
    x.is_finite().then_some(x)
}

/// A roll's mode: `"sweet_only"`, `"explore15"`, `"full_range"` (or their short names), bare or as
/// `{mode}`; the policy may name it instead. Nothing named is `sweet_only`.
fn roll_mode(mode: &Value, policy: &Value) -> Result<RollMode, String> {
    let word = |v: &Value| -> Option<String> {
        match v {
            Value::String(s) => Some(s.clone()),
            Value::Object(o) => ["mode", "policy", "kind"].iter().find_map(|k| o.get(*k).and_then(Value::as_str)).map(str::to_owned),
            _ => None,
        }
    };
    for v in [mode, policy] {
        if let Some(found) = word(v).as_deref().and_then(RollMode::parse) {
            return Ok(found);
        }
    }
    match word(mode) {
        Some(w) => Err(format!("A roll's mode is sweet_only, explore15 or full_range; {w:?} isn't one.")),
        None => Ok(RollMode::SweetOnly),
    }
}

/// Params a roll leaves alone: `[{node, param}]`, `["node.param"]` or `{node: [param]}`.
fn locked_params(value: &Value) -> Result<Vec<(String, String)>, String> {
    let refused = || "locked_json is a list of {node, param} (or \"node.param\"), or a map of node to params.".to_owned();
    let pair = |item: &Value| -> Option<(String, String)> {
        match item {
            Value::Object(o) => Some((o.get("node")?.as_str()?.to_owned(), o.get("param")?.as_str()?.to_owned())),
            Value::String(s) => s.split_once('.').map(|(n, p)| (n.to_owned(), p.to_owned())),
            _ => None,
        }
    };
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Array(items) => items.iter().map(pair).collect::<Option<Vec<_>>>().ok_or_else(refused),
        Value::Object(by_node) => {
            let mut out = Vec::new();
            for (node, params) in by_node {
                for param in params.as_array().ok_or_else(refused)? {
                    out.push((node.clone(), param.as_str().ok_or_else(refused)?.to_owned()));
                }
            }
            Ok(out)
        }
        _ => Err(refused()),
    }
}

fn outcome(value: Value) -> Result<String, String> {
    Ok(value.to_string())
}

// MARK: - Player

/// The stateful player behind `WasmRenderPlayer`: a document, its modules and its live runtime,
/// driven by the host's clocks. Every method answers JSON text or a refusal.
#[derive(Clone, Debug)]
pub(crate) struct Player {
    doc: RenderDocument,
    modules: ModuleSet,
    runtime: LiveRuntime,
    controls: Controls,
    /// `getInterfaceJson`: the bundle's own public interface, as written.
    interface: Value,
    /// What the host set through params and roles, by node: shown over scenes.
    host_values: BTreeMap<String, Map<String, Value>>,
    /// The bundle's scene transition: a `.dotwork` config's override, else Smooth.
    transition: SceneTransitionRequest,
    seed: String,
    beats: Option<CueBeats>,
    /// The clock of the last call that carried one; a roll, which carries none, runs at it.
    clock: FrameClock,
    /// The nodes ticks have drawn (`needs_prepare` on each one's first).
    drawn: Drawn,
}

impl Player {
    /// A `render-bundle/v2` or a `.dotwork` (`format: dotwork.bundle`, or a `skin`).
    pub(crate) fn from_bundle_json(text: &str) -> Result<Self, String> {
        let value = parse_json(text, "bundle_json")?;
        let dotwork = value.get("format").and_then(Value::as_str) == Some(DOTWORK_FORMAT) || value.get("skin").is_some();
        if dotwork {
            Self::from_dotwork(value)
        } else if value.get("document").is_some() {
            Self::from_published(value)
        } else {
            Err("This is neither a render-bundle/v2 nor a .dotwork bundle.".to_owned())
        }
    }

    fn assemble(doc: RenderDocument, modules: ModuleSet, runtime: LiveRuntime, controls: Controls, interface: Value) -> Self {
        Self {
            doc,
            modules,
            runtime,
            controls,
            interface,
            host_values: BTreeMap::new(),
            transition: SceneTransitionRequest::default(),
            seed: "dotwork".to_owned(),
            beats: None,
            clock: FrameClock::default(),
            drawn: Drawn::default(),
        }
    }

    fn from_published(value: Value) -> Result<Self, String> {
        let interface = value.pointer("/document/interface").cloned();
        let bundle: PublishedBundle =
            serde_json::from_value(value).map_err(|e| format!("The render bundle can't be read: {e}."))?;
        let doc = RenderDocument::from_schema(&bundle.document).map_err(|e| e.message)?;
        let modules = ModuleSet::from_bundle(&bundle).map_err(|e| e.message)?;
        check_modules(&doc, &modules)?;
        let controls = Controls::read(&bundle.document.interface, &[]);
        let interface = interface.unwrap_or_else(|| interface_value(&bundle.document.interface));
        let runtime = start_runtime(&doc, &modules, None)?;
        let mut player = Self::assemble(doc, modules, runtime, controls, interface);
        // Slots the studio bound to a bundled asset show it.
        for (slot, hash) in bundle.slot_assets.iter().flatten() {
            player.fill_slot(slot, &SlotInputValue::Asset { hash: hash.clone() });
        }
        Ok(player)
    }

    fn from_dotwork(value: Value) -> Result<Self, String> {
        let interface = value.pointer("/skin/document/interface").cloned();
        let bundle: DotworkBundle =
            serde_json::from_value(value).map_err(|e| format!("The .dotwork bundle can't be read: {e}."))?;
        let missing = bundle.required_capabilities().map_err(|e| e.to_string())?.missing(WEB_CAPABILITIES);
        if !missing.is_empty() {
            let words: Vec<&str> = missing.iter().map(|c| c.as_str()).collect();
            return Err(format!(
                "This bundle needs {}, which this player doesn't run: show its poster instead.",
                words.join(", ")
            ));
        }
        let problems = bundle.problems();
        if !problems.is_empty() {
            return Err(problems.join(" "));
        }
        let mut doc = RenderDocument::from_schema(&bundle.skin.document).map_err(|e| e.message)?;
        let modules = ModuleSet::from_skin(&bundle.skin).map_err(|e| e.message)?;
        check_modules(&doc, &modules)?;
        let controls = Controls::read(&bundle.skin.document.interface, &bundle.skin.slots);
        let interface = interface.unwrap_or_else(|| interface_value(&bundle.skin.document.interface));
        let config = &bundle.config;
        apply_tuning(&mut doc, &controls, config)?;
        let runtime = start_runtime(&doc, &modules, config.scene.as_deref())?;
        let mut player = Self::assemble(doc, modules, runtime, controls, interface);
        if let Some(seed) = &config.seed {
            player.seed.clone_from(seed);
        }
        if let Some(t) = &config.transition {
            if let Some(duration) = t.duration.filter(|d| d.is_finite() && *d >= 0.0) {
                player.transition.duration_secs = duration;
            }
            if let Some(curve) = t.curve.as_deref() {
                player.transition.curve = Curve::parse_transition(curve).unwrap_or_default();
            }
        }
        // Slots show their fallbacks until filled, then the medium the bundle was baked from.
        let assets: BTreeMap<&str, &str> = bundle.baked.assets.iter().map(|(k, a)| (k.as_str(), a.hash.as_str())).collect();
        player.fill_fallbacks(&assets);
        for (slot, input) in &config.slots {
            player.fill_slot(slot, input);
        }
        let start = FrameClock::default();
        for (node, layers) in &config.states {
            let pins: Vec<(String, String)> = layers.iter().map(|(l, s)| (l.clone(), s.clone())).collect();
            player.runtime.pin_states(&player.doc, &player.modules, node, &pins, &start);
        }
        Ok(player)
    }

    /// Fill a slot of the interface. `false` when there is no such slot.
    fn fill_slot(&mut self, id: &str, input: &SlotInputValue) -> bool {
        let Some(slot) = self.controls.slot(id) else {
            return false;
        };
        let Ok(wire) = serde_json::to_value(input) else {
            return false;
        };
        self.runtime.set_slot(&slot.node, &slot.port, wire);
        true
    }

    /// Text slots show their fallback text, image and mask slots their fallback asset.
    fn fill_fallbacks(&mut self, assets: &BTreeMap<&str, &str>) {
        for slot in &self.controls.slots {
            let Some(fallback) = &slot.fallback else {
                continue;
            };
            let input = if slot.kind == "text" {
                SlotInputValue::Text { text: fallback.clone() }
            } else {
                match assets.get(fallback.as_str()) {
                    Some(hash) => SlotInputValue::Asset { hash: (*hash).to_owned() },
                    None => continue,
                }
            };
            if let Ok(wire) = serde_json::to_value(&input) {
                self.runtime.set_slot(&slot.node, &slot.port, wire);
            }
        }
    }

    fn dial(&self, node: &str, param: &str) -> Option<&DialSpec> {
        let node = self.doc.node(node)?;
        self.modules.get(&node.module)?.look.dial(param)
    }

    fn set_host_value(&mut self, node: &str, param: &str, value: Value) {
        let values = self.host_values.entry(node.to_owned()).or_default();
        values.insert(param.to_owned(), value);
        self.runtime.set_overlay(node, values.clone());
    }

    /// `getInterfaceJson`.
    pub(crate) fn interface_json(&self) -> Result<String, String> {
        serde_json::to_string(&self.interface).map_err(|e| e.to_string())
    }

    /// `setPublicParamJson`: the value, held to the dial's range, shown over scenes.
    pub(crate) fn set_public_param_json(&mut self, id: &str, raw_value_json: &str) -> Result<String, String> {
        let value = parse_json(raw_value_json, "raw_value_json")?;
        let unknown = || outcome(json!({ "outcome": "unknown_public_param", "id": id }));
        let Some(control) = self.controls.param(id) else {
            return unknown();
        };
        let (node, param) = (control.node.clone(), control.param.clone());
        let Some(spec) = self.dial(&node, &param) else {
            return unknown();
        };
        if let Some(problem) = check(spec, &value) {
            return Err(format!("{id}: {problem}."));
        }
        let applied = clamp(spec, &value);
        self.set_host_value(&node, &param, applied);
        outcome(json!({ "outcome": "applied", "targets_updated": 1 }))
    }

    /// `setRoleColorJson`: every colour param the role re-skins.
    pub(crate) fn set_role_color_json(&mut self, role: &str, colour: &str) -> Result<String, String> {
        let Some(control) = self.controls.role(role) else {
            return outcome(json!({ "outcome": "unknown_role", "role": role }));
        };
        let targets = control.targets.clone();
        let hex = canonical_colour(role, colour)?;
        for (node, param) in &targets {
            self.set_host_value(node, param, Value::String(hex.clone()));
        }
        outcome(json!({ "outcome": "applied", "targets_updated": targets.len() }))
    }

    /// `setInputJson`: fill a slot (`{kind: text|asset|json|clear, ...}`).
    pub(crate) fn set_input_json(&mut self, slot: &str, input_json: &str) -> Result<String, String> {
        let input: SlotInputValue = serde_json::from_value(parse_json(input_json, "input_json")?)
            .map_err(|e| format!("{slot}: {e}."))?;
        if self.fill_slot(slot, &input) {
            outcome(json!({ "outcome": "applied", "slot": slot }))
        } else {
            outcome(json!({ "outcome": "unknown_slot", "slot": slot }))
        }
    }

    /// `fireCueJson`: a document cue, or a module trigger input of that name.
    pub(crate) fn fire_cue_json(&mut self, cue_id: &str, clock_json: &str) -> Result<String, String> {
        let clock = parse_clock(clock_json)?;
        self.clock = clock;
        let listed = self.doc.cue(cue_id).is_some();
        let answer = match self.runtime.fire_cue(&self.doc, &self.modules, cue_id, &clock) {
            Ok(_) => json!({ "outcome": "fired", "cue_id": cue_id }),
            Err(_) if !listed => json!({ "outcome": "unknown_cue", "cue_id": cue_id }),
            Err(e) => json!({ "outcome": "failed", "reason": e.message }),
        };
        outcome(answer)
    }

    /// `setCueBeatsJson`.
    pub(crate) fn set_cue_beats_json(&mut self, beats_json: &str) -> Result<(), String> {
        self.beats = CueBeats::from_json(beats_json)?;
        Ok(())
    }

    /// `setDriverJson`: a scalar driver at the host's clock (bindings retarget their lag filters, a
    /// module's own input of that name takes it; cues whose `at_progress` it crosses from its
    /// previous value fire, none on its first). `bindings_updated` counts the document's bindings
    /// of the driver: a module input it feeds isn't one.
    pub(crate) fn set_driver_json(&mut self, driver: &str, value_json: &str, clock_json: &str) -> Result<String, String> {
        let raw = parse_json(value_json, "value_json")?;
        let clock = parse_clock(clock_json)?;
        let x = driver_scalar(&raw).ok_or_else(|| format!("{driver} takes a number: {{\"kind\": \"scalar\", \"value\": x}}."))?;
        if driver == ASPECT_DRIVER {
            return Err("aspect follows the viewport: tickJson sets it.".to_owned());
        }
        let bindings = self.doc.drivers.iter().filter(|b| b.driver == driver).count();
        let inputs = self
            .doc
            .nodes
            .iter()
            .filter(|n| {
                self.modules
                    .get(&n.module)
                    .and_then(|m| m.look.input(driver))
                    .is_some_and(|i| i.kind == InputKind::Number)
            })
            .count();
        let listed = self.controls.drivers.iter().any(|d| d == driver);
        if bindings == 0 && inputs == 0 && !listed {
            return outcome(json!({ "outcome": "unknown_driver", "driver": driver }));
        }
        let moved = set_driver_wire(&mut self.runtime, &self.doc, &self.modules, driver, x, &clock)?;
        self.clock = clock;
        outcome(json!({ "outcome": "applied", "bindings_updated": bindings, "cues_fired": moved.crossed }))
    }

    /// `goToSceneJson`: `transition_json` (`{duration_secs, curve, mode}`) or, when it is absent or
    /// `null`, the bundle's transition.
    pub(crate) fn go_to_scene_json(&mut self, scene_id: &str, transition_json: Option<&str>, clock_json: &str) -> Result<String, String> {
        let clock = parse_clock(clock_json)?;
        let request = match transition_json.map(str::trim).filter(|t| !t.is_empty()) {
            None => self.transition.clone(),
            Some(text) => match parse_json(text, "transition_json")? {
                Value::Null => self.transition.clone(),
                value => SceneTransitionRequest::from_value(&value),
            },
        };
        if self.doc.scene(scene_id).is_none() {
            return outcome(json!({ "outcome": "unknown_scene", "scene_id": scene_id }));
        }
        if self.runtime.active_scene() == Some(scene_id) && !self.runtime.is_transitioning() {
            return outcome(json!({ "outcome": "already_active", "scene_id": scene_id }));
        }
        self.runtime.go_to_scene(&self.doc, &self.modules, scene_id, &request, &clock).map_err(|e| e.message)?;
        self.clock = clock;
        outcome(json!({ "outcome": "started", "scene_id": scene_id }))
    }

    /// `rollJson`: roll every node's live, visible, unlocked params from `seed` (the last seed when
    /// empty), leaving `locked_json`'s params alone too; the rolled values become the nodes' own.
    pub(crate) fn roll_json(&mut self, seed: &str, mode_json: &str, policy_json: &str, locked_json: &str) -> Result<String, String> {
        let mode = roll_mode(&parse_json(mode_json, "mode_json")?, &parse_json(policy_json, "policy_json")?)?;
        let locked = locked_params(&parse_json(locked_json, "locked_json")?)?;
        let seed = if seed.is_empty() { self.seed.clone() } else { seed.to_owned() };
        let kept = self.doc.locked.len();
        self.doc.locked.extend(locked);
        let rolls = self.runtime.roll(&self.doc, &self.modules, &seed, mode, &self.clock);
        self.doc.locked.truncate(kept);

        let mut ledger = Map::new();
        let mut rolled_nodes = Vec::new();
        for r in &rolls {
            let look = self.doc.node(&r.node).and_then(|n| self.modules.get(&n.module)).map(|m| &m.look);
            let entries: Map<String, Value> = r
                .result
                .rolled
                .iter()
                .map(|d| {
                    let ty = look.and_then(|l| l.dial(&d.id)).map_or(DialType::Number, |s| s.ty);
                    let entry = json!({
                        "param": d.id,
                        "value": { "kind": ty.param_value_kind(), "value": d.value },
                        "explored_outside_sweet": d.explored_outside_sweet,
                    });
                    (d.id.clone(), entry)
                })
                .collect();
            if !entries.is_empty() {
                rolled_nodes.push(r.node.clone());
            }
            ledger.insert(r.node.clone(), Value::Object(entries));
        }
        for r in &rolls {
            if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == r.node) {
                for d in &r.result.rolled {
                    node.params.insert(d.id.clone(), d.value.clone());
                }
            }
        }
        self.seed.clone_from(&seed);
        outcome(json!({ "seed": seed, "rolled_nodes": rolled_nodes, "ledger": ledger }))
    }

    /// `resetSim`: states start over, transitions and driver filters end (a driver's next value is
    /// its first again); the scene, host values, slots, dice ledger and what the host has prepared
    /// stay.
    pub(crate) fn reset_sim(&mut self) {
        self.runtime.reset();
    }

    /// `tickJson`: the frame at exactly this viewport and clock.
    pub(crate) fn tick_json(&mut self, viewport_json: &str, clock_json: &str) -> Result<String, String> {
        let surface = parse_viewport(viewport_json)?;
        let clock = parse_clock(clock_json)?;
        self.clock = clock;
        let plan = evaluate_wire(&mut self.runtime, &self.doc, &self.modules, &clock, &surface, self.beats.as_ref(), &mut self.drawn);
        Ok(plan.to_string())
    }
}

// MARK: - The JS class

// wasm-bindgen's generated glue is unsafe code; the player above is safe Rust. Plain `//` comments
// only on the exported items: a doc comment would add JSDoc to runtime_wasm.d.ts.
#[allow(unsafe_code)]
mod bindings {
    use wasm_bindgen::prelude::*;

    use super::Player;
    use crate::js_error;

    #[wasm_bindgen]
    pub struct WasmRenderPlayer {
        player: Player,
    }

    #[wasm_bindgen]
    impl WasmRenderPlayer {
        #[wasm_bindgen(constructor)]
        pub fn from_bundle_json(bundle_json: &str) -> Result<WasmRenderPlayer, JsError> {
            Player::from_bundle_json(bundle_json).map(|player| WasmRenderPlayer { player }).map_err(js_error)
        }

        #[wasm_bindgen(js_name = getInterfaceJson)]
        pub fn get_interface_json(&self) -> Result<String, JsError> {
            self.player.interface_json().map_err(js_error)
        }

        #[wasm_bindgen(js_name = setPublicParamJson)]
        pub fn set_public_param_json(&mut self, id: &str, raw_value_json: &str) -> Result<String, JsError> {
            self.player.set_public_param_json(id, raw_value_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setRoleColorJson)]
        pub fn set_role_color_json(&mut self, role: &str, hex: &str) -> Result<String, JsError> {
            self.player.set_role_color_json(role, hex).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setInputJson)]
        pub fn set_input_json(&mut self, slot: &str, input_json: &str) -> Result<String, JsError> {
            self.player.set_input_json(slot, input_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = fireCueJson)]
        pub fn fire_cue_json(&mut self, cue_id: &str, clock_json: &str) -> Result<String, JsError> {
            self.player.fire_cue_json(cue_id, clock_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setCueBeatsJson)]
        pub fn set_cue_beats_json(&mut self, beats_json: &str) -> Result<(), JsError> {
            self.player.set_cue_beats_json(beats_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setDriverJson)]
        pub fn set_driver_json(&mut self, driver: &str, value_json: &str, clock_json: &str) -> Result<String, JsError> {
            self.player.set_driver_json(driver, value_json, clock_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = goToSceneJson)]
        pub fn go_to_scene_json(
            &mut self,
            scene_id: &str,
            transition_json: Option<String>,
            clock_json: &str,
        ) -> Result<String, JsError> {
            self.player.go_to_scene_json(scene_id, transition_json.as_deref(), clock_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = rollJson)]
        pub fn roll_json(&mut self, seed: &str, mode_json: &str, policy_json: &str, locked_json: &str) -> Result<String, JsError> {
            self.player.roll_json(seed, mode_json, policy_json, locked_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = resetSim)]
        pub fn reset_sim(&mut self) {
            self.player.reset_sim();
        }

        #[wasm_bindgen(js_name = tickJson)]
        pub fn tick_json(&mut self, viewport_json: &str, clock_json: &str) -> Result<String, JsError> {
            self.player.tick_json(viewport_json, clock_json).map_err(js_error)
        }
    }

    // Rust-side only (WasmRenderStudio): the constructor under its Rust name. The JS methods above
    // are plain Rust methods too.
    impl WasmRenderPlayer {
        pub fn new(bundle_json: &str) -> Result<Self, JsError> {
            Self::from_bundle_json(bundle_json)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");
    const VIEWPORT: &str = r#"{"width": 640, "height": 400, "backing_scale": 2}"#;

    fn manifest(id: &str) -> Value {
        let path = format!("{MODULES}/{id}/module.json");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// One tide node (continuous, its drift layer always moving), two scenes, a cue, a scroll
    /// binding on wobble, a public param, a colour role and a text slot.
    fn bundle_value() -> Value {
        json!({
            "schema": "render-bundle/v2",
            "document": {
                "schema": "render-document/v2",
                "id": "doc",
                "nodes": [{"id": "main", "module": "tide-wgsl", "params": {}}],
                "edges": [],
                "output": {"node": "main", "port": "out"},
                "interface": {
                    "params": [{"id": "wobble", "label": "Wobble", "target": {"node": "main", "param": "wobble"}}],
                    "roles": [{"role": "accent", "targets": [{"node": "main", "param": "top"}]}],
                    "slots": [{"id": "headline", "kind": "text", "target": {"node": "main", "port": "headline"}}],
                    "cues": [{"id": "lift"}],
                    "drivers": [{"id": "scroll", "kind": "scalar"}]
                },
                "scenes": [
                    {"id": "first", "label": "First", "body": {"kind": "overrides", "params": {}}},
                    {"id": "second", "label": "Second", "body": {"kind": "overrides", "params": {"main": {"bands": 12}}}}
                ],
                "cues": [{"id": "lift", "action": {"action": "trigger_input", "node": "main", "input": "tap"}}],
                "drivers": [{"id": "scroll-wobble", "driver": "scroll", "kind": "scalar", "target": {"node": "main", "param": "wobble"}}]
            },
            "modules": {"tide-wgsl": manifest("tide-wgsl")},
            "shaders": {},
            "assets": {}
        })
    }

    fn player() -> Player {
        Player::from_bundle_json(&bundle_value().to_string()).expect("the bundle plays")
    }

    fn clock(t: f64, mode: &str) -> String {
        json!({"transition_secs": t, "cue_clock": {"mode": mode, "secs": t}, "ambient_secs": t, "since_last_input_secs": t, "calm": false})
            .to_string()
    }

    fn running(t: f64) -> String {
        clock(t, "free_running")
    }

    fn tick(p: &mut Player, t: f64) -> Value {
        serde_json::from_str(&p.tick_json(VIEWPORT, &running(t)).expect("tick")).expect("plan JSON")
    }

    fn answer(text: Result<String, String>) -> Value {
        serde_json::from_str(&text.expect("an answer")).expect("answer JSON")
    }

    fn pass_value(plan: &Value, param: &str) -> Value {
        plan["passes"][0]["values"][param]["value"].clone()
    }

    fn packed(plan: &Value, param: &str) -> Value {
        let pass = &plan["passes"][0]["packed"];
        let field = pass["layout"].as_array().expect("layout").iter().find(|f| f["param"] == json!(param)).expect("lane");
        let offset = field["offset"].as_u64().expect("offset") as usize;
        pass["floats"][offset].clone()
    }

    #[test]
    fn the_interface_is_the_bundles_own() {
        let p = player();
        let interface: Value = serde_json::from_str(&p.interface_json().unwrap()).unwrap();
        assert_eq!(interface, bundle_value()["document"]["interface"]);
    }

    #[test]
    fn ticks_follow_the_exact_clock_with_the_first_scene_active() {
        let mut p = player();
        let plan: Value = serde_json::from_str(&p.tick_json(VIEWPORT, &clock(0.0, "paused")).unwrap()).unwrap();
        assert_eq!(plan["active_scene"], json!("first"), "scene 0 is active from the start");
        assert_eq!(plan["frame_uniforms"]["width"], json!(640));
        assert_eq!(plan["frame_uniforms"]["backing_scale"], json!(2));
        assert_eq!(plan["frame_uniforms"]["mm_per_px"], Value::Null);
        assert_eq!(plan["frame_uniforms"]["cue_remaining_secs"], Value::Null);
        assert_eq!(
            plan["schedule"],
            json!({"schedule": "animate", "reason": "layer_state_transition"}),
            "a layer mid-transition animates even while the cue clock is paused"
        );
        assert_eq!(plan["document_revision"], json!(1), "the original's first revision");
        assert!(plan.get("cue_beats").is_none(), "no beats set, none written");
        assert_eq!(plan["passes"][0]["module_id"], json!("tide-wgsl"));
        assert_eq!(plan["passes"][0]["needs_prepare"], json!(true), "a node's first frame asks to be prepared");
        let layers = plan["passes"][0]["layers"].as_object().expect("layers");
        assert_eq!(layers[""], json!({"state": null, "progress": 1}), "the default layer, idle: {layers:?}");
        assert_eq!(layers["drift"], json!({"state": "end", "progress": 0}));

        let later = tick(&mut p, 2.25);
        assert_eq!(later["frame_uniforms"]["since_last_input_secs"], json!(2.25), "the host's clock, as passed");
        assert_eq!(later["frame_uniforms"]["cue_secs"], json!(2.25));
        assert_eq!(later["passes"][0]["needs_prepare"], json!(false), "prepared once");
        assert_eq!(later["document_revision"], json!(1));
    }

    #[test]
    fn next_carry_is_where_each_layer_stands_on_the_cue_clock() {
        let idle = json!({"state": null, "progress": 1, "moving": false, "start_secs": 0, "duration_secs": 0});
        let rest = |state: &str| json!({"state": state, "progress": 1, "moving": false, "start_secs": 0, "duration_secs": 0});
        let drift = |progress: f64| json!({"state": "end", "progress": from_f64(progress), "moving": true, "start_secs": 0, "duration_secs": 12});

        let mut p = player();
        let first = tick(&mut p, 0.0);
        assert_eq!(
            first["next_carry"],
            json!({"main": {"": idle, "drift": drift(0.0), "motion": rest("calm"), "page": rest("flat")}})
        );
        // Linear in time from the drift's start, as the original counted it.
        assert_eq!(tick(&mut p, 0.5)["next_carry"]["main"]["drift"], drift(0.041666666666666664));
        assert_eq!(tick(&mut p, 2.25)["next_carry"]["main"]["drift"], drift(0.1875));

        // A paused clock at zero holds every layer where it starts.
        let mut held = player();
        for _ in 0..2 {
            let plan: Value = serde_json::from_str(&held.tick_json(VIEWPORT, &clock(0.0, "paused")).unwrap()).unwrap();
            assert_eq!(plan["next_carry"]["main"]["drift"], drift(0.0));
        }

        // A cue starts a transition at its moment on the cue clock: tap lifts the motion layer
        // (calm to raised over 0.9 s).
        let mut cued = player();
        tick(&mut cued, 0.5);
        cued.fire_cue_json("lift", &running(1.0)).unwrap();
        let plan = tick(&mut cued, 1.45);
        let motion = &plan["next_carry"]["main"]["motion"];
        assert_eq!(motion["state"], json!("raised"));
        assert_eq!(motion["moving"], json!(true));
        assert_eq!(motion["start_secs"], json!(1));
        assert_eq!(motion["duration_secs"], json!(0.9));
        assert_eq!(motion["progress"], plan["passes"][0]["layers"]["motion"]["progress"], "the frame's own progress");
        let progress = motion["progress"].as_f64().expect("progress");
        assert!((progress - 0.5).abs() < 1e-9, "{progress}");
        let landed = tick(&mut cued, 3.0);
        assert_eq!(landed["next_carry"]["main"]["motion"], rest("raised"));
    }

    #[test]
    fn a_layer_carry_reads_its_motion() {
        let status = |state: &str, progress: f64| LayerStatus { state: Some(state.to_owned()), progress };
        let moving = Carry {
            motion: Motion::Moving {
                from: Map::new(),
                to: "open".to_owned(),
                start: -0.5,
                duration: 1.2,
                curve: Curve::Linear,
                interruptible: true,
            },
            inputs: Map::new(),
        };
        assert_eq!(
            layer_carry(Some(&moving), Some(&status("open", 0.5 / 1.2)), 0.5),
            json!({"state": "open", "progress": 0.4166666666666667, "moving": true, "start_secs": 0, "duration_secs": 1.2})
        );
        assert_eq!(layer_carry(Some(&moving), None, 0.5)["progress"], json!(0.4166666666666667), "counted when no status");
        let resting = Carry::rest(Some("open".to_owned()), Map::new());
        assert_eq!(
            layer_carry(Some(&resting), None, 4.0),
            json!({"state": "open", "progress": 1, "moving": false, "start_secs": 0, "duration_secs": 0})
        );
        let lanes = Carry {
            motion: Motion::Lanes(dotwork_runtime::eval::LaneTransition {
                to: "lit".to_owned(),
                start: -1.0,
                interruptible: true,
                dials: Vec::new(),
            }),
            inputs: Map::new(),
        };
        assert_eq!(
            layer_carry(Some(&lanes), Some(&status("lit", 0.25)), 3.0),
            json!({"state": "lit", "progress": 0.25, "moving": true, "start_secs": 2, "duration_secs": 4})
        );
    }

    #[test]
    fn the_same_calls_make_the_same_frames() {
        let (mut a, mut b) = (player(), player());
        for t in [0.0, 0.5, 2.25] {
            assert_eq!(a.tick_json(VIEWPORT, &running(t)).unwrap(), b.tick_json(VIEWPORT, &running(t)).unwrap());
        }
        // A studio frame is the same function over the same document.
        let doc = a.doc.clone();
        let modules = a.modules.clone();
        let mut runtime = start_runtime(&doc, &modules, None).unwrap();
        let surface = parse_viewport(VIEWPORT).unwrap();
        let at = parse_clock(&running(0.5)).unwrap();
        let mut fresh = player();
        let mut drawn = Drawn::default();
        assert_eq!(
            evaluate_wire(&mut runtime, &doc, &modules, &at, &surface, None, &mut drawn).to_string(),
            fresh.tick_json(VIEWPORT, &running(0.5)).unwrap()
        );
    }

    #[test]
    fn packed_floats_are_written_as_f32_decimals() {
        let mut p = player();
        let plan = tick(&mut p, 0.0);
        assert_eq!(packed(&plan, "wobble"), json!(0.35), "not the f64 widening 0.3499999940395355");
        assert_eq!(f32_wire(0.1), json!(0.1));
        assert_eq!(f32_wire(1.0), json!(1));
        assert_eq!(f32_wire(-0.5), json!(-0.5));
        assert_eq!(f32_wire(f32::NAN), Value::Null);
        assert_eq!(f32_wire(f32::INFINITY), Value::Null);
    }

    #[test]
    fn the_unnamed_layer_is_always_present() {
        let status = |state: &str| LayerStatus { state: Some(state.to_owned()), progress: 1.0 };
        let mut layers = BTreeMap::new();
        layers.insert(String::new(), status("open"));
        layers.insert("motion".to_owned(), status("calm"));
        let wire = layers_wire(&layers);
        assert_eq!(wire[""], json!({"state": "open", "progress": 1}), "the unnamed layer keeps its key");
        assert_eq!(wire["motion"]["state"], json!("calm"));

        // When the unnamed layer has no states, it appears idle.
        let empty: BTreeMap<String, LayerStatus> = BTreeMap::new();
        let wire = layers_wire(&empty);
        assert_eq!(wire[""], json!({"state": null, "progress": 1}), "idle unnamed layer is always present");
    }

    #[test]
    fn drivers_follow_their_bindings_at_the_hosts_clock() {
        let mut p = player();
        let applied = answer(p.set_driver_json("scroll", r#"{"kind": "scalar", "value": 0.75}"#, &clock(0.0, "paused")));
        assert_eq!(applied, json!({"outcome": "applied", "bindings_updated": 1, "cues_fired": []}));
        let plan = tick(&mut p, 0.5);
        assert_eq!(pass_value(&plan, "wobble"), json!(0.75));
        assert_eq!(packed(&plan, "wobble"), json!(0.75));
        assert_eq!(answer(p.set_driver_json("scroll", "0.25", &running(1.0)))["outcome"], json!("applied"), "a bare number is a scalar");
        assert_eq!(
            answer(p.set_driver_json("nope", "0.5", &running(1.0))),
            json!({"outcome": "unknown_driver", "driver": "nope"})
        );
        assert!(p.set_driver_json("scroll", r#"{"kind": "vec2", "value": [0, 1]}"#, &running(1.0)).is_err());
        assert!(p.set_driver_json("aspect", "1.5", &running(1.0)).is_err(), "the viewport sets aspect");
        assert!(p.set_driver_json("scroll", "0.5", "{").is_err());
    }

    #[test]
    fn cues_fire_and_scenes_transition_on_the_hosts_clock() {
        let mut p = player();
        assert_eq!(answer(p.fire_cue_json("lift", &running(0.5))), json!({"outcome": "fired", "cue_id": "lift"}));
        assert_eq!(answer(p.fire_cue_json("tap", &running(0.5)))["outcome"], json!("fired"), "a module trigger by name");
        assert_eq!(answer(p.fire_cue_json("nope", &running(0.5))), json!({"outcome": "unknown_cue", "cue_id": "nope"}));

        assert_eq!(
            answer(p.go_to_scene_json("second", None, &running(1.0))),
            json!({"outcome": "started", "scene_id": "second"})
        );
        let moving = tick(&mut p, 1.1);
        assert_eq!(moving["schedule"], json!({"schedule": "animate", "reason": "scene_transition"}));
        assert_eq!(moving["transition"]["to_scene"], json!("second"));
        let from = &moving["transition"]["from_passes"][0];
        assert!(from["layers"].get("drift").is_some(), "transition passes are written like any pass");
        assert_eq!(answer(p.go_to_scene_json("nowhere", Some("null"), &running(1.2)))["outcome"], json!("unknown_scene"));

        let landed = tick(&mut p, 10.0);
        assert_eq!(landed["transition"], Value::Null);
        assert_eq!(landed["active_scene"], json!("second"));
        assert_eq!(pass_value(&landed, "bands"), json!(12));
        assert_eq!(answer(p.go_to_scene_json("second", None, &running(10.0)))["outcome"], json!("already_active"));

        let cut = answer(p.go_to_scene_json("first", Some(r#"{"mode": "cut"}"#), &running(11.0)));
        assert_eq!(cut["outcome"], json!("started"));
        assert_eq!(tick(&mut p, 11.0)["transition"], Value::Null, "a cut lands at once");
        assert!(p.go_to_scene_json("second", Some("{"), &running(12.0)).is_err());

        p.reset_sim();
        assert_eq!(tick(&mut p, 12.0)["active_scene"], json!("first"), "a reset keeps the scene");
    }

    #[test]
    fn params_roles_and_slots_show_over_scenes() {
        let mut p = player();
        assert_eq!(answer(p.set_public_param_json("wobble", "0.5")), json!({"outcome": "applied", "targets_updated": 1}));
        assert_eq!(answer(p.set_public_param_json("wobble", "7")), json!({"outcome": "applied", "targets_updated": 1}));
        assert_eq!(answer(p.set_public_param_json("nope", "1")), json!({"outcome": "unknown_public_param", "id": "nope"}));
        assert!(p.set_public_param_json("wobble", r#""loud""#).is_err(), "a number param refuses text");
        assert!(p.set_public_param_json("wobble", "{").is_err());

        assert_eq!(answer(p.set_role_color_json("accent", "#FF0000")), json!({"outcome": "applied", "targets_updated": 1}));
        assert_eq!(answer(p.set_role_color_json("nope", "#ff0000")), json!({"outcome": "unknown_role", "role": "nope"}));
        assert!(p.set_role_color_json("accent", "red").is_err());

        assert_eq!(
            answer(p.set_input_json("headline", r#"{"kind": "text", "text": "Hi"}"#)),
            json!({"outcome": "applied", "slot": "headline"})
        );
        assert_eq!(
            answer(p.set_input_json("nope", r#"{"kind": "clear"}"#)),
            json!({"outcome": "unknown_slot", "slot": "nope"})
        );
        assert!(p.set_input_json("headline", r#"{"kind": "sound"}"#).is_err());

        let plan = tick(&mut p, 0.0);
        assert_eq!(pass_value(&plan, "wobble"), json!(1), "held to the dial's range");
        assert_eq!(pass_value(&plan, "top"), json!("#ff0000"));
        assert_eq!(plan["passes"][0]["resolved_slots"]["headline"], json!({"kind": "text", "text": "Hi"}));
        p.go_to_scene_json("second", Some(r#"{"mode": "cut"}"#), &running(1.0)).unwrap();
        assert_eq!(pass_value(&tick(&mut p, 1.0), "wobble"), json!(1), "host values show over the scene");
    }

    #[test]
    fn rolls_are_seeded_leave_locks_alone_and_stick() {
        let roll = |p: &mut Player| answer(p.roll_json("press1", r#""sweet_only""#, "null", r#"[{"node": "main", "param": "bands"}]"#));
        let (mut a, mut b) = (player(), player());
        let first = roll(&mut a);
        assert_eq!(first, roll(&mut b), "the same seed rolls the same values");
        assert_eq!(first["seed"], json!("press1"));
        assert_eq!(first["rolled_nodes"], json!(["main"]));
        let entries = first["ledger"]["main"].as_object().expect("ledger");
        assert!(!entries.is_empty() && !entries.contains_key("bands"), "{entries:?}");
        assert!(a.doc.locked.is_empty(), "the call's locks are only for that roll");
        let (param, entry) = entries.iter().next().expect("an entry");
        let plan = tick(&mut a, 0.0);
        assert_eq!(pass_value(&plan, param), entry["value"]["value"], "a rolled value becomes the node's own");

        assert_eq!(answer(a.roll_json("", r#"{"mode": "explore15"}"#, "{}", "null"))["seed"], json!("press1"), "an empty seed is the last one");
        assert!(a.roll_json("x", r#""sideways""#, "null", "null").is_err());
        assert!(a.roll_json("x", r#""wild""#, "null", "7").is_err());
    }

    #[test]
    fn cue_beats_count_down_on_the_cue_clock() {
        let mut p = player();
        p.set_cue_beats_json("[1, 2.5]").unwrap();
        let plan = tick(&mut p, 2.0);
        assert_eq!(plan["frame_uniforms"]["cue_remaining_secs"], json!(0.5));
        assert_eq!(plan["cue_beats"], json!({"kind": "indexed", "beats": [1, 2.5]}));
        assert_eq!(tick(&mut p, 3.0)["frame_uniforms"]["cue_remaining_secs"], Value::Null, "past the last beat");
        p.set_cue_beats_json(r#"{"kind": "named", "beats": {"drop": 4}}"#).unwrap();
        assert_eq!(tick(&mut p, 3.0)["frame_uniforms"]["cue_remaining_secs"], json!(1));
        p.set_cue_beats_json("null").unwrap();
        assert!(tick(&mut p, 3.0).get("cue_beats").is_none());
        assert!(p.set_cue_beats_json(r#"["soon"]"#).is_err());
        assert!(p.set_cue_beats_json("{").is_err());
    }

    #[test]
    fn bad_bundles_are_refused() {
        assert!(Player::from_bundle_json("not json").is_err());
        assert!(Player::from_bundle_json("{}").is_err(), "neither a render bundle nor a .dotwork");
        let mut missing = bundle_value();
        missing["modules"] = json!({});
        let refused = Player::from_bundle_json(&missing.to_string()).expect_err("a node without its module");
        assert!(refused.contains("tide-wgsl"), "{refused}");
        assert!(Player::from_bundle_json(r#"{"format": "dotwork.bundle"}"#).is_err());
        assert!(parse_viewport("[]").is_err());
        assert!(parse_clock("{").is_err());
    }

    #[test]
    fn the_schedule_follows_transitions_and_continuous_modules() {
        // Pop: continuous (its spring transition takes time), motion layer starts shut→open.
        let upgraded = crate::upgrade_legacy_module_json(&manifest("pop").to_string()).expect("upgrade pop");
        let pop: Value = serde_json::from_str(&upgraded).unwrap();
        let id = pop["id"].as_str().expect("id").to_owned();
        let bundle = json!({
            "schema": "render-bundle/v2",
            "document": {
                "schema": "render-document/v2", "id": "pop", "nodes": [{"id": "main", "module": id, "params": {}}],
                "output": {"node": "main", "port": "out"}
            },
            "modules": { id.clone(): pop }
        });
        let mut p = Player::from_bundle_json(&bundle.to_string()).expect("pop plays");
        assert_eq!(tick(&mut p, 0.0)["active_scene"], Value::Null, "no scenes, none active");
        // t=0: the spring from shut→open is in flight.
        assert_eq!(
            tick(&mut p, 0.0)["schedule"],
            json!({"schedule": "animate", "reason": "layer_state_transition"})
        );
        // t=30: spring landed, Pop is continuous and the clock isn't calm.
        assert_eq!(
            tick(&mut p, 30.0)["schedule"],
            json!({"schedule": "animate", "reason": "continuous_module"})
        );
        // A calm clock idles even a continuous module once its layers rest.
        let calm = json!({
            "transition_secs": 30, "cue_clock": {"mode": "free_running", "secs": 30},
            "ambient_secs": 30, "since_last_input_secs": 30, "calm": true
        })
        .to_string();
        let plan: Value = serde_json::from_str(&p.tick_json(VIEWPORT, &calm).unwrap()).unwrap();
        assert_eq!(plan["schedule"], json!({"schedule": "idle"}));
    }
}
