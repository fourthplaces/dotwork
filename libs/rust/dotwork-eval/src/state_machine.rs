//! LayerThingEngine/StateMachine.swift, line for line: a look's states, transitions, blends and
//! layers as a pure function. The same look, inputs, input history and time always give the same
//! dial values. Nothing here keeps a clock; the caller passes the time in seconds since the look
//! started.
//!
//! - A state is a partial set of dial values. Dials it doesn't name keep their base value (the
//!   canvas's own dial values), so the designer's fiddling still shows through.
//! - Each layer owns some dials and runs on its own. Dials no declared layer owns belong to a
//!   default layer (id `""`), which also holds states and transitions that name no layer. A layer
//!   starts in its `initial` state, or its first state.
//! - A transition fires from `from` (a state id, or `*` for any) to `to` when its `when` condition
//!   holds. With no `when` it fires as soon as the layer comes to rest in `from`. While a transition
//!   runs, `from` matches the state being entered, so a second tap can send it back.
//! - An interrupted transition carries on from the current values. `interruptible: false` holds off
//!   every other transition until it ends.
//! - Numbers interpolate, colours interpolate per channel in sRGB, and choices, bools and seeds jump
//!   to the new state's value as the transition starts. Results are clamped to each dial's range
//!   and step, so an overshooting curve stops at max.
//! - A blend layer follows a number input across its stops with no clock; choices, bools and seeds
//!   take the nearer stop's value.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{json, Map, Value};

use crate::color::{HexColor, MixSpace};
use crate::curves::{Curve, Progress};
use crate::dials::{clamp, resolved, CAMERA_FIELDS};
use crate::motion::{rest_span, shortest_delta, MotionSpec, MotionTree, Phase, PhysicalSpring};
use crate::num::{clamp01, swift_double, swift_max, swift_min, trim_whitespaces};
use crate::spec::{BlendSpec, DialSpec, DialType, InputKind, Look, StateSpec};
use crate::value::{from_f64, number, same, NULL};

/// Caps zero-length chains such as A -> B -> A that would otherwise never settle.
pub const MAX_STEPS: u32 = 10_000;

/// An input changing at a moment in time. For a `trigger` input the event is the tap itself.
#[derive(Clone, Debug, PartialEq)]
pub struct InputEvent {
    pub time: f64,
    pub input: String,
    pub value: Value,
}

impl InputEvent {
    pub fn new(time: f64, input: impl Into<String>, value: Value) -> Self {
        Self { time, input: input.into(), value }
    }

    /// A tap of a trigger input (its value is `true`).
    pub fn trigger(time: f64, input: impl Into<String>) -> Self {
        Self::new(time, input, Value::Bool(true))
    }

    /// `{"time": 1.5, "input": "tap", "value": ...}`; `value` may be left out, as for a trigger tap,
    /// and defaults to true.
    pub fn from_value(value: &Value) -> Option<Self> {
        let o = value.as_object()?;
        Some(Self {
            time: o.get("time").and_then(number)?,
            input: o.get("input")?.as_str()?.to_owned(),
            value: o.get("value").cloned().unwrap_or(Value::Bool(true)),
        })
    }

    pub fn to_value(&self) -> Value {
        json!({ "time": from_f64(self.time), "input": self.input, "value": self.value })
    }
}

/// Where one layer stands at the evaluated time.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerStatus {
    /// The state the layer is in or heading to; for a blend, the nearer stop. `None` with no states.
    pub state: Option<String>,
    /// 0 to 1 through the transition into `state`; 1 at rest and for blends.
    pub progress: f64,
}

impl LayerStatus {
    pub fn to_value(&self) -> Value {
        json!({ "state": self.state, "progress": from_f64(self.progress) })
    }
}

/// One layer's motion. Times in a carry are counted from the moment it was taken.
#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    Rest(Option<String>),
    /// A legacy LayerThing transition: every dial along one curve (the engine's, bit for bit).
    Moving {
        from: Map<String, Value>,
        to: String,
        start: f64,
        duration: f64,
        curve: Curve,
        interruptible: bool,
    },
    /// A `dotwork.skin/v1` transition: each dial on its own motion (by phase), springs carrying
    /// position and velocity per lane.
    Lanes(LaneTransition),
}

/// The most lanes one dial moves on: a camera's yaw, pitch, distance, lens and target.
pub const MAX_LANES: usize = 7;

/// A dial's continuous lanes: a number; a colour's four channels in the look's [`MixSpace`]; a
/// vector's components; a camera's `yaw_deg, pitch_deg, distance, fov_deg, target.xyz`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lanes {
    pub len: usize,
    pub x: [f64; MAX_LANES],
}

impl Lanes {
    pub fn zero(len: usize) -> Self {
        Self { len: len.min(MAX_LANES), x: [0.0; MAX_LANES] }
    }

    pub fn as_slice(&self) -> &[f64] {
        &self.x[..self.len]
    }
}

/// How one dial moves in a [`LaneTransition`]. Lanes are absolute values at the start; the target is
/// read live, so a spring re-aims when the base under it moves.
#[derive(Clone, Debug, PartialEq)]
pub enum DialMotion {
    /// At the target from the start: a cut, a discrete dial, or a Brushwork-only fluid or path
    /// motion (a scalar has no dots to carry).
    Cut,
    Curve { from: Lanes, curve: Curve, duration: f64, delay: f64 },
    /// Holds at `from` for `delay`, then springs from `(from, v0)` to the target.
    Spring { from: Lanes, v0: Lanes, spring: PhysicalSpring, delay: f64 },
}

/// A layer heading to `to`, each moving dial on its own motion since `start`.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneTransition {
    pub to: String,
    pub start: f64,
    pub interruptible: bool,
    pub dials: Vec<(String, DialMotion)>,
}

impl LaneTransition {
    pub fn dial(&self, id: &str) -> Option<&DialMotion> {
        self.dials.iter().find(|(d, _)| d == id).map(|(_, m)| m)
    }
}

/// One layer's run at a moment: its motion (times counted from that moment) and its inputs.
/// Evaluating from a carry at time 0 goes on exactly as the full history would, so a caller can drop
/// the events it has already evaluated, even while a look loops and never comes to rest. One
/// difference: a running transition's starting values for dials whose start was their base value
/// follow the base as it is now, while starting values a state or an earlier transition set stay as
/// they were.
#[derive(Clone, Debug, PartialEq)]
pub struct Carry {
    pub motion: Motion,
    pub inputs: Map<String, Value>,
}

/// Carries by layer id.
pub type Carries = BTreeMap<String, Carry>;

impl Carry {
    /// A layer resting in `state` with these inputs. A resumed rest has had its checks: nothing
    /// fires from it until an input changes.
    pub fn rest(state: Option<String>, inputs: Map<String, Value>) -> Self {
        Self { motion: Motion::Rest(state), inputs }
    }

    /// A layer arriving in `state` at the carry's moment: a transition that ends exactly then, so
    /// resuming it arrives and fires whatever an arrival there fires (an automatic transition, the
    /// next lap of a loop), as an arrival in the history would.
    pub fn arriving(state: String, inputs: Map<String, Value>) -> Self {
        Self {
            motion: Motion::Moving {
                from: Map::new(),
                to: state,
                start: -1.0,
                duration: 1.0,
                curve: Curve::Linear,
                interruptible: true,
            },
            inputs,
        }
    }

    /// `{"motion": {"rest": state|null}}` or `{"motion": {"moving": {from, to, start, duration,
    /// curve, interruptible}}}`, with `inputs`: the form a host keeps between sessions.
    pub fn to_value(&self) -> Value {
        let motion = match &self.motion {
            Motion::Rest(state) => json!({ "rest": state }),
            Motion::Moving { from, to, start, duration, curve, interruptible } => json!({
                "moving": {
                    "from": from,
                    "to": to,
                    "start": from_f64(*start),
                    "duration": from_f64(*duration),
                    "curve": curve.to_text(),
                    "interruptible": interruptible,
                }
            }),
            Motion::Lanes(lt) => {
                let dials: Map<String, Value> = lt.dials.iter().map(|(d, m)| (d.clone(), dial_motion_value(m))).collect();
                json!({
                    "lanes": {
                        "to": lt.to,
                        "start": from_f64(lt.start),
                        "interruptible": lt.interruptible,
                        "dials": dials,
                    }
                })
            }
        };
        json!({ "motion": motion, "inputs": self.inputs })
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let o = value.as_object()?;
        let motion = o.get("motion")?.as_object()?;
        let inputs = o.get("inputs").and_then(Value::as_object).cloned().unwrap_or_default();
        if let Some(state) = motion.get("rest") {
            let state = match state {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                _ => return None,
            };
            return Some(Self { motion: Motion::Rest(state), inputs });
        }
        if let Some(l) = motion.get("lanes").and_then(Value::as_object) {
            let dials = l
                .get("dials")?
                .as_object()?
                .iter()
                .map(|(d, m)| Some((d.clone(), dial_motion_from(m)?)))
                .collect::<Option<Vec<_>>>()?;
            return Some(Self {
                motion: Motion::Lanes(LaneTransition {
                    to: l.get("to")?.as_str()?.to_owned(),
                    start: l.get("start").and_then(number)?,
                    interruptible: l.get("interruptible").and_then(Value::as_bool).unwrap_or(true),
                    dials,
                }),
                inputs,
            });
        }
        let m = motion.get("moving")?.as_object()?;
        Some(Self {
            motion: Motion::Moving {
                from: m.get("from").and_then(Value::as_object).cloned().unwrap_or_default(),
                to: m.get("to")?.as_str()?.to_owned(),
                start: m.get("start").and_then(number)?,
                duration: m.get("duration").and_then(number)?,
                curve: Curve::new(m.get("curve").and_then(Value::as_str)),
                interruptible: m.get("interruptible").and_then(Value::as_bool).unwrap_or(true),
            },
            inputs,
        })
    }

    /// Carries by layer id, as one JSON object.
    pub fn all_to_value(carries: &Carries) -> Value {
        Value::Object(carries.iter().map(|(k, c)| (k.clone(), c.to_value())).collect())
    }

    /// Carries read back; members that aren't carries are left out.
    pub fn all_from_value(value: &Value) -> Carries {
        value
            .as_object()
            .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), Self::from_value(v)?))).collect())
            .unwrap_or_default()
    }
}

/// Dial values at a moment, each layer's status, and where each layer stands (pass it back as
/// `carry` to go on from here without the input history before it).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Evaluation {
    /// Every dial of the look.
    pub values: Map<String, Value>,
    /// By layer id. The default layer's id is `""`.
    pub layers: BTreeMap<String, LayerStatus>,
    pub carry: Carries,
}

impl Evaluation {
    /// Whether some layer is mid-transition.
    pub fn moving(&self) -> bool {
        self.layers.values().any(|l| l.progress < 1.0)
    }

    pub fn layers_to_value(&self) -> Value {
        Value::Object(self.layers.iter().map(|(k, s)| (k.clone(), s.to_value())).collect())
    }
}

/// Dial values at `time`. `inputs` hold from the start; `events` change them later. `base` is the
/// canvas's own dial values, defaulting to the look's defaults.
pub fn values(
    look: &Look,
    inputs: &Map<String, Value>,
    events: &[InputEvent],
    time: f64,
    base: Option<&Map<String, Value>>,
) -> Map<String, Value> {
    evaluate(look, inputs, events, time, base, &Carries::new()).values
}

/// `StateMachine.evaluate`. `carry`, from an earlier evaluation, starts each layer it names where
/// that evaluation left it, at time 0, instead of at its initial state with `inputs`. A carry whose
/// states the look no longer has is ignored.
pub fn evaluate(
    look: &Look,
    inputs: &Map<String, Value>,
    events: &[InputEvent],
    time: f64,
    base: Option<&Map<String, Value>>,
    carry: &Carries,
) -> Evaluation {
    Machine::new(look).evaluate(inputs, events, time, base, carry)
}

/// A look's layers worked out once, for evaluating it many times (every frame).
#[derive(Clone, Debug)]
pub struct Machine {
    dials: Vec<DialSpec>,
    specs: HashMap<String, DialSpec>,
    layers: Vec<Layer>,
    triggers: HashSet<String>,
    /// Choice inputs and their first option: an unset choice input reads as it.
    choice_defaults: Vec<(String, String)>,
    space: MixSpace,
    tree: MotionTree,
}

impl Machine {
    pub fn new(look: &Look) -> Self {
        let mut specs = HashMap::with_capacity(look.dials.len());
        for spec in &look.dials {
            specs.entry(spec.id.clone()).or_insert_with(|| spec.clone());
        }
        let triggers = look
            .inputs
            .iter()
            .filter(|i| i.kind == InputKind::Trigger)
            .map(|i| i.id.clone())
            .collect();
        let choice_defaults = look
            .inputs
            .iter()
            .filter(|i| i.kind == InputKind::Choice)
            .filter_map(|i| Some((i.id.clone(), i.options.as_ref()?.first()?.clone())))
            .collect();
        Self {
            dials: look.dials.clone(),
            specs,
            layers: Layer::all(look),
            triggers,
            choice_defaults,
            space: look.mix_space,
            tree: look.motion.clone(),
        }
    }

    /// Where the look's colours interpolate.
    pub fn mix_space(&self) -> MixSpace {
        self.space
    }

    /// Layer ids in evaluation order (the default layer `""` first when it exists).
    pub fn layer_ids(&self) -> impl Iterator<Item = &str> {
        self.layers.iter().map(|l| l.id.as_str())
    }

    pub fn triggers(&self) -> &HashSet<String> {
        &self.triggers
    }

    /// Whether layer `layer` (`""` for the default layer) has a state `state`.
    pub fn has_state(&self, layer: &str, state: &str) -> bool {
        self.layers.iter().any(|l| l.id == layer && l.states.contains_key(state))
    }

    /// The dials layer `layer` owns, in dial order.
    pub fn layer_dials(&self, layer: &str) -> Option<&[String]> {
        self.layers.iter().find(|l| l.id == layer).map(|l| l.dials.as_slice())
    }

    /// Each layer's motion at `time`, its times counted as `time` is (from the same origin, not
    /// shifted as a carry is), with the base [`Machine::evaluate`] resolves. For compiling closed-form
    /// frame programs ([`crate::frame`]); the same walk as `evaluate`.
    pub(crate) fn motions(
        &self,
        inputs: &Map<String, Value>,
        events: &[InputEvent],
        time: f64,
        base: Option<&Map<String, Value>>,
        carry: &Carries,
    ) -> (Map<String, Value>, Vec<(String, Motion)>) {
        let base = resolved(&self.dials, base);
        let time = swift_max(0.0, time);
        let mut order: Vec<usize> = (0..events.len()).collect();
        order.sort_by(|&a, &b| events[a].time.partial_cmp(&events[b].time).unwrap_or(Ordering::Equal).then(a.cmp(&b)));
        let events: Vec<&InputEvent> = order.into_iter().map(|i| &events[i]).filter(|e| e.time <= time).collect();
        let mut inputs = inputs.clone();
        for (id, first) in &self.choice_defaults {
            if !inputs.contains_key(id) {
                inputs.insert(id.clone(), Value::String(first.clone()));
            }
        }
        let mut out = Vec::with_capacity(self.layers.len());
        for layer in &self.layers {
            if layer.blend.is_some() {
                continue;
            }
            let mut run = LayerRun::new(layer, &base, &self.specs, inputs.clone(), &self.triggers);
            run.space = self.space;
            run.tree = Some(&self.tree);
            let resumed = carry.get(&layer.id).is_some_and(|c| run.resume(c));
            run.evaluate(&events, time, resumed);
            out.push((layer.id.clone(), run.motion));
        }
        (base, out)
    }

    /// The layers, in evaluation order. For [`crate::frame`].
    pub(crate) fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub(crate) fn tree(&self) -> &MotionTree {
        &self.tree
    }

    /// Layer `index` as an evaluation resumes it before any event or arrival: from its carry, else
    /// at its initial state after the first check. The motion (times in the evaluation's own),
    /// the steps taken, and the layer's inputs (the carry's, else `inputs` with choice defaults).
    pub(crate) fn start(&self, index: usize, inputs: &Map<String, Value>, base: &Map<String, Value>, carry: &Carries) -> (Motion, u32, Map<String, Value>) {
        let layer = &self.layers[index];
        let mut inputs = inputs.clone();
        for (id, first) in &self.choice_defaults {
            if !inputs.contains_key(id) {
                inputs.insert(id.clone(), Value::String(first.clone()));
            }
        }
        let mut run = LayerRun::new(layer, base, &self.specs, inputs, &self.triggers);
        run.space = self.space;
        run.tree = Some(&self.tree);
        let resumed = carry.get(&layer.id).is_some_and(|c| run.resume(c));
        if !resumed && layer.blend.is_none() {
            run.check(0.0, None);
        }
        (run.motion, run.steps, run.inputs)
    }

    /// The transition an arrival at rest in `state` fires with these inputs (no trigger).
    pub(crate) fn rest_candidate(&self, index: usize, state: &str, inputs: &Map<String, Value>, base: &Map<String, Value>) -> Option<usize> {
        let mut run = LayerRun::new(&self.layers[index], base, &self.specs, inputs.clone(), &self.triggers);
        run.motion = Motion::Rest(Some(state.to_owned()));
        run.candidate(None)
    }

    /// The motion a skin transition gives `dial` leaving `from_state`: its own, or by phase from the
    /// tree when it inherits ([`LayerRun::lane_transition`]'s choice).
    pub(crate) fn dial_motion_spec(&self, index: usize, transition: usize, from_state: Option<&str>, dial: &str) -> MotionSpec {
        let layer = &self.layers[index];
        let t = &layer.transitions[transition];
        let named = |s: Option<&str>| s.and_then(|s| layer.states.get(s)).is_some_and(|s| s.values.contains_key(dial));
        match &t.motion {
            Some(MotionSpec::Inherit) => {
                self.tree.resolve(self.tree.index(&layer.id), &t.to, Phase::of(named(from_state), named(Some(&t.to))))
            }
            Some(m) => m.clone(),
            None => MotionSpec::Cut,
        }
    }

    /// The value layer `layer` heads for in `state` for `dial`: the state's own, else the base's.
    pub(crate) fn goal<'b>(&'b self, layer: &str, state: &str, dial: &str, base: &'b Map<String, Value>) -> Option<&'b Value> {
        let l = self.layers.iter().find(|l| l.id == layer)?;
        l.states.get(state).and_then(|s| s.values.get(dial)).or_else(|| base.get(dial))
    }

    /// Whether `state` of layer `layer` names `dial`.
    pub(crate) fn names(&self, layer: &str, state: &str, dial: &str) -> bool {
        self.layers.iter().any(|l| l.id == layer && l.states.get(state).is_some_and(|s| s.values.contains_key(dial)))
    }

    /// The spec of a dial (the first with its id).
    pub(crate) fn spec(&self, dial: &str) -> Option<&DialSpec> {
        self.specs.get(dial)
    }

    /// See [`evaluate`].
    pub fn evaluate(
        &self,
        inputs: &Map<String, Value>,
        events: &[InputEvent],
        time: f64,
        base: Option<&Map<String, Value>>,
        carry: &Carries,
    ) -> Evaluation {
        let base = resolved(&self.dials, base);
        let time = swift_max(0.0, time);
        // Stable sort, so events at the same moment apply in the order given.
        let mut order: Vec<usize> = (0..events.len()).collect();
        order.sort_by(|&a, &b| {
            events[a].time.partial_cmp(&events[b].time).unwrap_or(Ordering::Equal).then(a.cmp(&b))
        });
        let events: Vec<&InputEvent> =
            order.into_iter().map(|i| &events[i]).filter(|e| e.time <= time).collect();
        // A choice input nobody has set reads as its first option, as the panel shows it.
        let mut inputs = inputs.clone();
        for (id, first) in &self.choice_defaults {
            if !inputs.contains_key(id) {
                inputs.insert(id.clone(), Value::String(first.clone()));
            }
        }

        let mut values = base.clone();
        let mut layers = BTreeMap::new();
        let mut carried = Carries::new();
        for layer in &self.layers {
            let mut run = LayerRun::new(layer, &base, &self.specs, inputs.clone(), &self.triggers);
            run.space = self.space;
            run.tree = Some(&self.tree);
            let resumed = carry.get(&layer.id).is_some_and(|c| run.resume(c));
            let (layer_values, status) = run.evaluate(&events, time, resumed);
            for (id, value) in layer_values {
                values.insert(id, value);
            }
            layers.insert(layer.id.clone(), status);
            carried.insert(layer.id.clone(), run.carry(time));
        }
        Evaluation { values, layers, carry: carried }
    }
}

// MARK: - Layers

/// When a transition fires.
#[derive(Clone, Debug, PartialEq)]
enum When {
    /// No `when`: as soon as the layer comes to rest in `from`.
    Auto,
    /// A `when` that doesn't parse: never.
    Never,
    Condition(Condition),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LayerTransition {
    from: String,
    pub(crate) to: String,
    pub(crate) duration: f64,
    pub(crate) curve: Curve,
    when: When,
    interruptible: bool,
    /// A skin motion; `None` is the legacy `duration` + `curve`.
    pub(crate) motion: Option<MotionSpec>,
}

#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub(crate) id: String,
    pub(crate) dials: Vec<String>,
    pub(crate) states: HashMap<String, StateSpec>,
    initial: Option<String>,
    pub(crate) blend: Option<BlendSpec>,
    pub(crate) transitions: Vec<LayerTransition>,
}

impl Layer {
    fn all(look: &Look) -> Vec<Layer> {
        let declared = &look.layers;
        let dial_ids: HashSet<&str> = look.dials.iter().map(|d| d.id.as_str()).collect();
        let mut owner: HashMap<&str, &str> = HashMap::new();
        for layer in declared {
            for dial in &layer.dials {
                if dial_ids.contains(dial.as_str()) && !owner.contains_key(dial.as_str()) {
                    owner.insert(dial.as_str(), layer.id.as_str());
                }
            }
        }
        let layer_ids: HashSet<&str> = declared.iter().map(|l| l.id.as_str()).collect();
        let layer_of = |state: &StateSpec| -> String {
            match &state.layer {
                Some(l) if layer_ids.contains(l.as_str()) => l.clone(),
                _ => String::new(),
            }
        };
        let mut state_layer: HashMap<&str, String> = HashMap::new();
        for state in &look.states {
            if !state_layer.contains_key(state.id.as_str()) {
                state_layer.insert(state.id.as_str(), layer_of(state));
            }
        }

        let make = |id: &str, initial: Option<&String>, blend: Option<&BlendSpec>| -> Layer {
            let own: Vec<&StateSpec> = look.states.iter().filter(|s| layer_of(s) == id).collect();
            let mut by_id: HashMap<String, StateSpec> = HashMap::new();
            for state in &own {
                by_id.entry(state.id.clone()).or_insert_with(|| (*state).clone());
            }
            let transitions = look
                .transitions
                .iter()
                .filter(|t| {
                    let layer = match &t.layer {
                        Some(l) => l.as_str(),
                        None => state_layer.get(t.to.as_str()).map_or("", String::as_str),
                    };
                    layer == id
                })
                .map(|t| LayerTransition {
                    from: t.from.clone(),
                    to: t.to.clone(),
                    duration: swift_max(0.0, t.duration.unwrap_or(0.0)),
                    curve: Curve::new(t.curve.as_deref()),
                    when: match t.when.as_deref().map(trim_whitespaces) {
                        None | Some("") => When::Auto,
                        Some(text) => Condition::parse(text).map_or(When::Never, When::Condition),
                    },
                    interruptible: t.interruptible.unwrap_or(true),
                    motion: t.motion.clone(),
                })
                .collect();
            let initial = initial
                .filter(|i| by_id.contains_key(i.as_str()))
                .cloned()
                .or_else(|| own.first().map(|s| s.id.clone()));
            Layer {
                id: id.to_owned(),
                dials: look
                    .dials
                    .iter()
                    .map(|d| d.id.clone())
                    .filter(|d| owner.get(d.as_str()).copied().unwrap_or("") == id)
                    .collect(),
                states: by_id,
                initial,
                blend: blend.cloned(),
                transitions,
            }
        };

        let mut out: Vec<Layer> = declared
            .iter()
            .filter(|l| !l.id.is_empty())
            .map(|l| make(&l.id, l.initial.as_ref(), l.blend.as_ref()))
            .collect();
        let fallback = make("", None, None);
        if !fallback.dials.is_empty() || !fallback.states.is_empty() {
            out.insert(0, fallback);
        }
        out
    }
}

/// One layer worked forward through the input history to the evaluated time.
struct LayerRun<'a> {
    layer: &'a Layer,
    base: &'a Map<String, Value>,
    specs: &'a HashMap<String, DialSpec>,
    triggers: &'a HashSet<String>,
    inputs: Map<String, Value>,
    motion: Motion,
    steps: u32,
    space: MixSpace,
    tree: Option<&'a MotionTree>,
}

impl<'a> LayerRun<'a> {
    fn new(
        layer: &'a Layer,
        base: &'a Map<String, Value>,
        specs: &'a HashMap<String, DialSpec>,
        inputs: Map<String, Value>,
        triggers: &'a HashSet<String>,
    ) -> Self {
        Self {
            layer,
            base,
            specs,
            triggers,
            inputs,
            motion: Motion::Rest(layer.initial.clone()),
            steps: 0,
            space: MixSpace::Srgb,
            tree: None,
        }
    }

    /// Start from where an earlier evaluation left this layer. False, and nothing changes, when the
    /// carry names a state this layer doesn't have.
    fn resume(&mut self, carry: &Carry) -> bool {
        let layer = self.layer;
        match &carry.motion {
            Motion::Rest(state) => {
                let ok = match state {
                    Some(s) => layer.states.contains_key(s),
                    None => layer.initial.is_none(),
                };
                if !ok {
                    return false;
                }
                self.motion = carry.motion.clone();
            }
            Motion::Moving { from, to, start, duration, curve, interruptible } => {
                if !layer.states.contains_key(to) {
                    return false;
                }
                // Starting values that were the base then follow the base as it is now.
                let mut start_from = from.clone();
                for dial in &layer.dials {
                    if !start_from.contains_key(dial) {
                        if let Some(b) = self.base.get(dial) {
                            start_from.insert(dial.clone(), b.clone());
                        }
                    }
                }
                self.motion = Motion::Moving {
                    from: start_from,
                    to: to.clone(),
                    start: *start,
                    duration: *duration,
                    curve: *curve,
                    interruptible: *interruptible,
                };
            }
            Motion::Lanes(lt) => {
                if !layer.states.contains_key(&lt.to) {
                    return false;
                }
                self.motion = carry.motion.clone();
            }
        }
        self.inputs = carry.inputs.clone();
        true
    }

    /// This layer's motion and inputs at `time`, with times counted from `time`.
    fn carry(&self, time: f64) -> Carry {
        match &self.motion {
            Motion::Rest(_) => Carry { motion: self.motion.clone(), inputs: self.inputs.clone() },
            Motion::Moving { from, to, start, duration, curve, interruptible } => {
                let own: Map<String, Value> = from
                    .iter()
                    .filter(|(k, v)| !self.base.get(k.as_str()).is_some_and(|b| same(b, v)))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                Carry {
                    motion: Motion::Moving {
                        from: own,
                        to: to.clone(),
                        start: start - time,
                        duration: *duration,
                        curve: *curve,
                        interruptible: *interruptible,
                    },
                    inputs: self.inputs.clone(),
                }
            }
            // O(1): the lanes' starting positions and velocities stay; only the clock moves.
            Motion::Lanes(lt) => Carry {
                motion: Motion::Lanes(LaneTransition { start: lt.start - time, ..lt.clone() }),
                inputs: self.inputs.clone(),
            },
        }
    }

    /// A resumed layer has had every check its history called for, so it starts without one.
    fn evaluate(&mut self, events: &[&InputEvent], time: f64, resumed: bool) -> (Map<String, Value>, LayerStatus) {
        let layer = self.layer;
        if let Some(blend) = &layer.blend {
            for event in events {
                if !self.triggers.contains(&event.input) {
                    self.inputs.insert(event.input.clone(), event.value.clone());
                }
            }
            return self.blended(blend);
        }
        if !resumed {
            self.check(0.0, None);
        }
        for event in events {
            self.advance(event.time);
            if self.triggers.contains(&event.input) {
                self.check(event.time, Some(event.input.as_str()));
            } else {
                self.inputs.insert(event.input.clone(), event.value.clone());
                self.check(event.time, None);
            }
        }
        self.advance(time);
        (self.values(time), self.status(time))
    }

    fn heading(&self) -> Option<&str> {
        match &self.motion {
            Motion::Rest(state) => state.as_deref(),
            Motion::Moving { to, .. } => Some(to.as_str()),
            Motion::Lanes(lt) => Some(lt.to.as_str()),
        }
    }

    /// When the motion in flight arrives: `None` at rest.
    fn arrival(&self) -> Option<(&str, f64)> {
        match &self.motion {
            Motion::Rest(_) => None,
            Motion::Moving { to, start, duration, .. } => Some((to.as_str(), start + duration)),
            Motion::Lanes(lt) => Some((lt.to.as_str(), lt.start + self.lanes_end(lt))),
        }
    }

    fn is_rest(&self) -> bool {
        matches!(self.motion, Motion::Rest(_))
    }

    /// Finish transitions that end by `time`, letting each arrival start the next.
    ///
    /// Between input events only the clock moves, so what follows an arrival depends on nothing but
    /// the state arrived in. Arriving in a state a second time therefore means a loop that repeats
    /// exactly; whole laps up to `time` are skipped, so a looping look costs the same at any age.
    fn advance(&mut self, time: f64) {
        let mut arrivals: HashMap<String, f64> = HashMap::new();
        loop {
            let (to, end) = match self.arrival() {
                Some((to, end)) if end <= time && self.steps < MAX_STEPS => (to.to_owned(), end),
                _ => break,
            };
            let mut arrived = end;
            if let Some(&last) = arrivals.get(&to) {
                if arrived > last {
                    let lap = arrived - last;
                    let mut laps = ((time - arrived) / lap).floor();
                    if arrived + laps * lap > time {
                        laps -= 1.0;
                    }
                    if laps >= 1.0 {
                        arrived += laps * lap;
                        arrivals.clear();
                    }
                }
            }
            arrivals.insert(to.clone(), arrived);
            self.motion = Motion::Rest(Some(to));
            self.check(arrived, None);
        }
    }

    /// Fire whatever transitions hold at `time`. A trigger fires at most one; zero-length transitions
    /// can chain into more at the same moment.
    fn check(&mut self, time: f64, trigger: Option<&str>) {
        let layer = self.layer;
        let mut trigger = trigger;
        while self.steps < MAX_STEPS {
            let locked = match &self.motion {
                Motion::Moving { interruptible, .. } => !interruptible,
                Motion::Lanes(lt) => !lt.interruptible,
                Motion::Rest(_) => false,
            };
            if locked {
                return;
            }
            let Some(index) = self.candidate(trigger) else {
                return;
            };
            let transition = &layer.transitions[index];
            self.steps += 1;
            trigger = None;
            if let Some(motion) = &transition.motion {
                let lanes = self.lane_transition(transition, motion, time);
                if lanes.dials.iter().all(|(_, m)| *m == DialMotion::Cut) {
                    // Nothing moves: arrive at once, as a zero-length transition does.
                    self.motion = Motion::Rest(Some(transition.to.clone()));
                    continue;
                }
                self.motion = Motion::Lanes(lanes);
                return;
            }
            if transition.duration == 0.0 {
                self.motion = Motion::Rest(Some(transition.to.clone()));
            } else {
                let from = self.values(time);
                self.motion = Motion::Moving {
                    from,
                    to: transition.to.clone(),
                    start: time,
                    duration: transition.duration,
                    curve: transition.curve,
                    interruptible: transition.interruptible,
                };
                return;
            }
        }
    }

    fn candidate(&self, trigger: Option<&str>) -> Option<usize> {
        let heading = self.heading();
        let at_rest = self.is_rest();
        self.layer.transitions.iter().position(|t| {
            if !(t.from == "*" || Some(t.from.as_str()) == heading) {
                return false;
            }
            if Some(t.to.as_str()) == heading || !self.layer.states.contains_key(&t.to) {
                return false;
            }
            match &t.when {
                When::Auto => at_rest, // automatic: only once the layer has arrived
                When::Never => false,
                When::Condition(c) => c.holds(&self.inputs, trigger, self.triggers),
            }
        })
    }

    /// The layer's dials at rest in `state`.
    fn target(&self, state: Option<&str>) -> Map<String, Value> {
        let values = state.and_then(|s| self.layer.states.get(s)).map(|s| &s.values);
        let mut out = Map::new();
        for dial in &self.layer.dials {
            if let Some(v) = values.and_then(|m| m.get(dial)).or_else(|| self.base.get(dial)) {
                out.insert(dial.clone(), v.clone());
            }
        }
        out
    }

    fn values(&self, time: f64) -> Map<String, Value> {
        match &self.motion {
            Motion::Rest(state) => self.clamped(self.target(state.as_deref())),
            Motion::Moving { from, to, start, duration, curve, .. } => {
                let p = curve.eval(swift_min(1.0, swift_max(0.0, (time - start) / duration)));
                let goal = self.target(Some(to.as_str()));
                let mut out = Map::new();
                for dial in &self.layer.dials {
                    let b = goal.get(dial).unwrap_or(&NULL);
                    let a = from.get(dial).or_else(|| goal.get(dial)).unwrap_or(&NULL);
                    out.insert(dial.clone(), mix_in(a, b, p, self.specs.get(dial).map(|s| s.ty), true, self.space));
                }
                self.clamped(out)
            }
            Motion::Lanes(lt) => {
                let goal = self.target(Some(lt.to.as_str()));
                let mut out = Map::new();
                for dial in &self.layer.dials {
                    let g = goal.get(dial).unwrap_or(&NULL);
                    let value = match (lt.dial(dial), self.specs.get(dial)) {
                        (Some(m), Some(spec)) => {
                            lane_value(spec, m, g, time - lt.start, self.space).unwrap_or_else(|| g.clone())
                        }
                        _ => g.clone(),
                    };
                    out.insert(dial.clone(), value);
                }
                self.clamped(out)
            }
        }
    }

    fn status(&self, time: f64) -> LayerStatus {
        match &self.motion {
            Motion::Rest(state) => LayerStatus { state: state.clone(), progress: 1.0 },
            Motion::Moving { to, start, duration, .. } => LayerStatus {
                state: Some(to.clone()),
                progress: swift_min(1.0, swift_max(0.0, (time - start) / duration)),
            },
            Motion::Lanes(lt) => {
                let end = self.lanes_end(lt);
                let progress = if end > 0.0 { clamp01((time - lt.start) / end) } else { 1.0 };
                LayerStatus { state: Some(lt.to.clone()), progress }
            }
        }
    }

    /// Seconds from a lane transition's start until its last dial is at rest for good.
    fn lanes_end(&self, lt: &LaneTransition) -> f64 {
        let goal = self.target(Some(lt.to.as_str()));
        let mut end = 0.0f64;
        for (dial, motion) in &lt.dials {
            let (Some(spec), Some(g)) = (self.specs.get(dial), goal.get(dial)) else {
                continue;
            };
            end = end.max(dial_motion_end(spec, motion, g, self.space));
        }
        end
    }

    /// Each dial's motion for a skin transition fired at `time`: its phase (named by the state
    /// left, the state entered, or both) picks its motion from the look's tree when the transition
    /// inherits; it starts where the dial shows now, with the velocity it has now.
    fn lane_transition(&self, transition: &LayerTransition, motion: &MotionSpec, time: f64) -> LaneTransition {
        let now = self.values(time);
        let from_state = self.heading().and_then(|s| self.layer.states.get(s));
        let to_state = self.layer.states.get(&transition.to);
        let node = self.tree.and_then(|t| t.index(&self.layer.id));
        let mut dials = Vec::with_capacity(self.layer.dials.len());
        for dial in &self.layer.dials {
            let Some(spec) = self.specs.get(dial) else {
                continue;
            };
            let named = |s: Option<&StateSpec>| s.is_some_and(|s| s.values.contains_key(dial));
            let resolved = match (motion, self.tree) {
                (MotionSpec::Inherit, Some(tree)) => {
                    tree.resolve(node, &transition.to, Phase::of(named(from_state), named(to_state)))
                }
                (MotionSpec::Inherit, None) => MotionSpec::Cut,
                (m, _) => m.clone(),
            };
            let x = now.get(dial).and_then(|v| lanes_of(spec, v, self.space));
            let dial_motion = match (resolved, x) {
                (MotionSpec::Spring { duration, bounce, delay }, Some(from)) => match PhysicalSpring::new(duration, bounce) {
                    Some(spring) => {
                        let v0 = self.dial_velocity(dial, spec, time).unwrap_or(Lanes::zero(from.len));
                        DialMotion::Spring { from, v0, spring, delay: delay.max(0.0) }
                    }
                    None => DialMotion::Cut,
                },
                (MotionSpec::Curve { curve, duration, delay }, Some(from)) if duration > 0.0 => {
                    DialMotion::Curve { from, curve, duration, delay: delay.max(0.0) }
                }
                _ => DialMotion::Cut,
            };
            dials.push((dial.clone(), dial_motion));
        }
        LaneTransition { to: transition.to.clone(), start: time, interruptible: transition.interruptible, dials }
    }

    /// A dial's velocity per second at `time`, lane by lane, in the look's mix space.
    #[allow(clippy::needless_range_loop)]
    fn dial_velocity(&self, dial: &str, spec: &DialSpec, time: f64) -> Option<Lanes> {
        match &self.motion {
            Motion::Rest(_) => None,
            Motion::Moving { from, to, start, duration, curve, .. } => {
                let goal = self.target(Some(to.as_str()));
                let b = goal.get(dial)?;
                let a = from.get(dial).unwrap_or(b);
                let rate = Progress::at_rest(*curve).velocity(clamp01((time - start) / duration)) / duration;
                curve_velocity(spec, &lanes_of(spec, a, self.space)?, b, rate, self.space)
            }
            Motion::Lanes(lt) => {
                let goal = self.target(Some(lt.to.as_str()));
                let g = goal.get(dial)?;
                match lt.dial(dial)? {
                    DialMotion::Cut => None,
                    DialMotion::Curve { from, curve, duration, delay } => {
                        let t = time - lt.start - delay;
                        let rate = if t < 0.0 { 0.0 } else { Progress::at_rest(*curve).velocity(t / duration) / duration };
                        curve_velocity(spec, from, g, rate, self.space)
                    }
                    DialMotion::Spring { from, v0, spring, delay } => {
                        let t = time - lt.start - delay;
                        let goal = lanes_of(spec, g, self.space)?;
                        let mut v = Lanes::zero(from.len);
                        if t >= 0.0 {
                            for i in 0..from.len.min(goal.len) {
                                let lane = spring.lane(shortest_delta(from.x[i] - goal.x[i], lane_period(spec, i)), v0.x[i], lane_span(spec, i));
                                v.x[i] = spring.lane_at(&lane, t).1;
                            }
                        }
                        Some(v)
                    }
                }
            }
        }
    }

    fn blended(&self, blend: &BlendSpec) -> (Map<String, Value>, LayerStatus) {
        let mut stops: Vec<(f64, &str)> = blend
            .stops
            .iter()
            .filter(|s| self.layer.states.contains_key(&s.state))
            .map(|s| (s.at, s.state.as_str()))
            .collect();
        stops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
        let (Some(&first), Some(&last)) = (stops.first(), stops.last()) else {
            let initial = self.layer.initial.as_deref();
            return (
                self.clamped(self.target(initial)),
                LayerStatus { state: self.layer.initial.clone(), progress: 1.0 },
            );
        };
        let x = self.inputs.get(&blend.input).and_then(number).unwrap_or(first.0);
        if x <= first.0 {
            return (self.clamped(self.target(Some(first.1))), LayerStatus { state: Some(first.1.to_owned()), progress: 1.0 });
        }
        if x >= last.0 {
            return (self.clamped(self.target(Some(last.1))), LayerStatus { state: Some(last.1.to_owned()), progress: 1.0 });
        }
        // `x` is strictly between the first and last stops, so the first stop above it has one below.
        let upper = stops.iter().position(|s| s.0 > x).unwrap_or(stops.len() - 1).max(1);
        let (a, b) = (stops[upper - 1], stops[upper]);
        let p = if b.0 == a.0 { 1.0 } else { (x - a.0) / (b.0 - a.0) };
        let from = self.target(Some(a.1));
        let to = self.target(Some(b.1));
        let mut out = Map::new();
        for dial in &self.layer.dials {
            let u = from.get(dial).unwrap_or(&NULL);
            let v = to.get(dial).unwrap_or(&NULL);
            out.insert(dial.clone(), mix_in(u, v, p, self.specs.get(dial).map(|s| s.ty), false, self.space));
        }
        let state = if p < 0.5 { a.1 } else { b.1 };
        (self.clamped(out), LayerStatus { state: Some(state.to_owned()), progress: 1.0 })
    }

    fn clamped(&self, values: Map<String, Value>) -> Map<String, Value> {
        values
            .into_iter()
            .map(|(id, value)| {
                let value = match self.specs.get(&id) {
                    Some(spec) => clamp(spec, &value),
                    None => value,
                };
                (id, value)
            })
            .collect()
    }
}

/// [`mix`] with colours interpolated in `space` (sRGB is [`mix`] itself, bit for bit).
pub fn mix_in(a: &Value, b: &Value, p: f64, ty: Option<DialType>, discrete_takes_target: bool, space: MixSpace) -> Value {
    if space == MixSpace::Srgb || ty != Some(DialType::Color) {
        return mix(a, b, p, ty, discrete_takes_target);
    }
    match (a.as_str().and_then(HexColor::parse), b.as_str().and_then(HexColor::parse)) {
        (Some(x), Some(y)) => {
            let c = space.mix(x, y, p);
            Value::String(HexColor::to_hex_rgba(c.r, c.g, c.b, c.a))
        }
        _ => mix(a, b, p, ty, discrete_takes_target),
    }
}

// MARK: - Lanes

/// A dial value's continuous lanes in `space`, or `None` for a discrete type or an unusable value.
pub fn lanes_of(spec: &DialSpec, value: &Value, space: MixSpace) -> Option<Lanes> {
    let mut out = Lanes::zero(0);
    let mut push = |x: f64| {
        if out.len < MAX_LANES {
            out.x[out.len] = x;
            out.len += 1;
        }
    };
    match spec.ty {
        DialType::Number => push(number(value)?),
        DialType::Color => space.lanes(value.as_str().and_then(HexColor::parse)?).into_iter().for_each(&mut push),
        DialType::Vec2 | DialType::Vec3 => {
            let items = value.as_array()?;
            if items.len() != if spec.ty == DialType::Vec2 { 2 } else { 3 } {
                return None;
            }
            for item in items {
                push(number(item)?);
            }
        }
        DialType::Camera3d => {
            let o = value.as_object()?;
            for field in CAMERA_FIELDS {
                push(o.get(field).and_then(number)?);
            }
            let target = o.get("target")?.as_array()?;
            if target.len() != 3 {
                return None;
            }
            for item in target {
                push(number(item)?);
            }
        }
        DialType::Bool | DialType::Choice | DialType::Seed => return None,
    }
    Some(out)
}

/// Lanes back to a dial value (before the dial's clamp).
pub fn compose(spec: &DialSpec, lanes: &Lanes, space: MixSpace) -> Value {
    let x = |i: usize| lanes.x.get(i).copied().unwrap_or(0.0);
    match spec.ty {
        DialType::Color => {
            let c = space.color([x(0), x(1), x(2), x(3)]);
            Value::String(HexColor::to_hex_rgba(c.r, c.g, c.b, c.a))
        }
        DialType::Vec2 | DialType::Vec3 => Value::Array(lanes.as_slice().iter().map(|v| from_f64(*v)).collect()),
        DialType::Camera3d => {
            let mut o = Map::new();
            for (i, field) in CAMERA_FIELDS.into_iter().enumerate() {
                o.insert(field.to_owned(), from_f64(x(i)));
            }
            o.insert("target".to_owned(), json!([from_f64(x(4)), from_f64(x(5)), from_f64(x(6))]));
            Value::Object(o)
        }
        _ => from_f64(x(0)),
    }
}

/// The period lane `i` wraps by (a wrapping number; a camera's yaw and pitch), or 0.
pub fn lane_period(spec: &DialSpec, i: usize) -> f64 {
    match spec.ty {
        DialType::Number => spec.wrap_period().unwrap_or(0.0),
        DialType::Camera3d if i < 2 => 360.0,
        _ => 0.0,
    }
}

/// The span lane `i`'s rest predicate measures against (section 5.2: `max(1e-6, max - min)`, or 1
/// for colour channels, cameras and unbounded numbers).
pub fn lane_span(spec: &DialSpec, _i: usize) -> f64 {
    match spec.ty {
        DialType::Number | DialType::Vec2 | DialType::Vec3 => rest_span(spec.min, spec.max),
        _ => 1.0,
    }
}

/// A dial's value `t` seconds into its lane motion toward `goal`.
#[allow(clippy::needless_range_loop)] // lane i also picks its period and span
pub fn lane_value(spec: &DialSpec, motion: &DialMotion, goal: &Value, t: f64, space: MixSpace) -> Option<Value> {
    let g = lanes_of(spec, goal, space)?;
    let mut x = g;
    match motion {
        DialMotion::Cut => return Some(goal.clone()),
        DialMotion::Curve { from, curve, duration, delay } => {
            let p = curve.eval(clamp01((t - delay) / duration));
            for i in 0..g.len.min(from.len) {
                x.x[i] = from.x[i] + shortest_delta(g.x[i] - from.x[i], lane_period(spec, i)) * p;
            }
        }
        DialMotion::Spring { from, v0, spring, delay } => {
            let te = t - delay;
            for i in 0..g.len.min(from.len) {
                if te <= 0.0 {
                    x.x[i] = from.x[i];
                    continue;
                }
                let lane = spring.lane(shortest_delta(from.x[i] - g.x[i], lane_period(spec, i)), v0.x[i], lane_span(spec, i));
                x.x[i] = g.x[i] + spring.lane_at(&lane, te).0;
            }
        }
    }
    Some(compose(spec, &x, space))
}

/// Seconds after the transition's start until this dial is at rest for good.
#[allow(clippy::needless_range_loop)]
pub fn dial_motion_end(spec: &DialSpec, motion: &DialMotion, goal: &Value, space: MixSpace) -> f64 {
    match motion {
        DialMotion::Cut => 0.0,
        DialMotion::Curve { duration, delay, .. } => delay + duration,
        DialMotion::Spring { from, v0, spring, delay } => {
            let Some(g) = lanes_of(spec, goal, space) else {
                return 0.0;
            };
            let mut settle = 0.0f64;
            for i in 0..g.len.min(from.len) {
                let d0 = shortest_delta(from.x[i] - g.x[i], lane_period(spec, i));
                settle = settle.max(spring.lane(d0, v0.x[i], lane_span(spec, i)).settle);
            }
            delay + settle
        }
    }
}

/// Lane velocities of a curve from `from` to `goal` moving at `rate` (progress per second).
#[allow(clippy::needless_range_loop)]
fn curve_velocity(spec: &DialSpec, from: &Lanes, goal: &Value, rate: f64, space: MixSpace) -> Option<Lanes> {
    let g = lanes_of(spec, goal, space)?;
    let mut v = Lanes::zero(from.len);
    for i in 0..g.len.min(from.len) {
        v.x[i] = shortest_delta(g.x[i] - from.x[i], lane_period(spec, i)) * rate;
    }
    Some(v)
}

fn lanes_value(lanes: &Lanes) -> Value {
    Value::Array(lanes.as_slice().iter().map(|x| from_f64(*x)).collect())
}

fn lanes_from(value: Option<&Value>) -> Option<Lanes> {
    let items = value?.as_array()?;
    let mut out = Lanes::zero(0);
    for item in items.iter().take(MAX_LANES) {
        out.x[out.len] = number(item)?;
        out.len += 1;
    }
    Some(out)
}

fn dial_motion_value(m: &DialMotion) -> Value {
    match m {
        DialMotion::Cut => json!({ "cut": true }),
        DialMotion::Curve { from, curve, duration, delay } => json!({
            "curve": curve.to_text(), "from": lanes_value(from), "duration": from_f64(*duration), "delay": from_f64(*delay)
        }),
        DialMotion::Spring { from, v0, spring, delay } => json!({
            "spring": { "duration": from_f64(spring.duration), "bounce": from_f64(spring.bounce) },
            "from": lanes_value(from), "v0": lanes_value(v0), "delay": from_f64(*delay)
        }),
    }
}

fn dial_motion_from(value: &Value) -> Option<DialMotion> {
    let o = value.as_object()?;
    if let Some(s) = o.get("spring").and_then(Value::as_object) {
        return Some(DialMotion::Spring {
            from: lanes_from(o.get("from"))?,
            v0: lanes_from(o.get("v0"))?,
            spring: PhysicalSpring::new(s.get("duration").and_then(number)?, s.get("bounce").and_then(number)?)?,
            delay: o.get("delay").and_then(number).unwrap_or(0.0),
        });
    }
    if let Some(curve) = o.get("curve").and_then(Value::as_str) {
        return Some(DialMotion::Curve {
            from: lanes_from(o.get("from"))?,
            curve: Curve::parse(curve)?,
            duration: o.get("duration").and_then(number)?,
            delay: o.get("delay").and_then(number).unwrap_or(0.0),
        });
    }
    o.get("cut").map(|_| DialMotion::Cut)
}

/// Between two dial values at `p` (0 = a, 1 = b; curves may overshoot). Discrete types take `b`
/// throughout when `discrete_takes_target`, else the nearer end.
pub fn mix(a: &Value, b: &Value, p: f64, ty: Option<DialType>, discrete_takes_target: bool) -> Value {
    // `discreteTakesTarget ? b : (p < 0.5 ? a : b)`: a NaN `p` takes `b`.
    let discrete = match (discrete_takes_target, p < 0.5) {
        (false, true) => a,
        _ => b,
    };
    match ty {
        Some(DialType::Number) => match (number(a), number(b)) {
            (Some(x), Some(y)) => from_f64(x + (y - x) * p),
            _ => discrete.clone(),
        },
        Some(DialType::Color) => {
            let x = a.as_str().and_then(HexColor::parse);
            let y = b.as_str().and_then(HexColor::parse);
            match (x, y) {
                (Some(x), Some(y)) => {
                    let lerp = |u: f64, v: f64| u + (v - u) * p;
                    Value::String(HexColor::to_hex_rgba(lerp(x.r, y.r), lerp(x.g, y.g), lerp(x.b, y.b), lerp(x.a, y.a)))
                }
                _ => discrete.clone(),
            }
        }
        Some(DialType::Vec2) | Some(DialType::Vec3) => mix_numbers(a, b, p).unwrap_or_else(|| discrete.clone()),
        Some(DialType::Camera3d) => mix_camera(a, b, p).unwrap_or_else(|| discrete.clone()),
        _ => discrete.clone(),
    }
}

/// Element-wise between two arrays of numbers of the same length.
fn mix_numbers(a: &Value, b: &Value, p: f64) -> Option<Value> {
    let (x, y) = (a.as_array()?, b.as_array()?);
    if x.len() != y.len() {
        return None;
    }
    x.iter()
        .zip(y)
        .map(|(u, v)| Some(from_f64(number(u)? + (number(v)? - number(u)?) * p)))
        .collect::<Option<Vec<Value>>>()
        .map(Value::Array)
}

/// `v` wrapped into (-180, 180].
pub fn wrap_degrees(v: f64) -> f64 {
    let r = v.rem_euclid(360.0);
    if r > 180.0 {
        r - 360.0
    } else {
        r
    }
}

/// Between two cameras: yaw and pitch along the shorter arc, distance, lens and target linearly.
pub fn mix_camera(a: &Value, b: &Value, p: f64) -> Option<Value> {
    let (x, y) = (a.as_object()?, b.as_object()?);
    let mut out = Map::new();
    for field in CAMERA_FIELDS {
        let (u, v) = (x.get(field).and_then(number)?, y.get(field).and_then(number)?);
        let delta = if field == "yaw_deg" || field == "pitch_deg" { wrap_degrees(v - u) } else { v - u };
        out.insert(field.to_owned(), from_f64(u + delta * p));
    }
    out.insert("target".to_owned(), mix_numbers(x.get("target")?, y.get("target")?, p)?);
    Some(Value::Object(out))
}

// MARK: - Conditions

/// A comparison in a transition's `when`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Le,
    Ge,
    Lt,
    Gt,
}

const OPS: [(&str, Op); 6] =
    [("==", Op::Eq), ("!=", Op::Ne), ("<=", Op::Le), (">=", Op::Ge), ("<", Op::Lt), (">", Op::Gt)];

/// The value a condition compares with. Numbers may be `inf` or `nan`, as Swift's `Double(text)`
/// reads them, which JSON can't hold.
#[derive(Clone, Debug, PartialEq)]
pub enum ConditionValue {
    Number(f64),
    Bool(bool),
    String(String),
}

/// A transition's `when`: an input name (a trigger firing, or any other input being truthy), or
/// `<input> <op> <value>` with `==`, `!=`, `<`, `<=`, `>`, `>=`. Values are numbers, true/false, or
/// words, quoted or not: `theme == purple`, `scroll > 0.5`.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub input: String,
    pub comparison: Option<(Op, ConditionValue)>,
}

impl Condition {
    pub fn parse(text: &str) -> Option<Self> {
        for (symbol, op) in OPS {
            let Some(at) = text.find(symbol) else {
                continue;
            };
            let name = trim_whitespaces(&text[..at]);
            let raw = trim_whitespaces(&text[at + symbol.len()..]);
            if name.is_empty() || raw.is_empty() {
                return None;
            }
            let quoted = raw.chars().count() >= 2
                && matches!(raw.chars().next(), Some(q) if (q == '"' || q == '\'') && raw.ends_with(q));
            let value = if quoted {
                ConditionValue::String(raw[1..raw.len() - 1].to_owned())
            } else if let Some(n) = swift_double(raw) {
                ConditionValue::Number(n)
            } else if raw == "true" || raw == "false" {
                ConditionValue::Bool(raw == "true")
            } else {
                ConditionValue::String(raw.to_owned())
            };
            return Some(Self { input: name.to_owned(), comparison: Some((op, value)) });
        }
        let name = trim_whitespaces(text);
        if name.is_empty() || name.contains(' ') {
            return None;
        }
        Some(Self { input: name.to_owned(), comparison: None })
    }

    pub fn holds(&self, inputs: &Map<String, Value>, trigger: Option<&str>, triggers: &HashSet<String>) -> bool {
        let Some((op, value)) = &self.comparison else {
            if triggers.contains(&self.input) {
                return trigger == Some(self.input.as_str());
            }
            return match inputs.get(&self.input) {
                Some(Value::Bool(b)) => *b,
                Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
                Some(Value::String(s)) => !s.is_empty(),
                _ => false,
            };
        };
        if triggers.contains(&self.input) {
            return false;
        }
        let Some(current) = inputs.get(&self.input) else {
            return false;
        };
        match (current, value) {
            (Value::Number(x), ConditionValue::Number(y)) => x.as_f64().is_some_and(|x| compare(*op, x, *y)),
            (Value::Number(x), ConditionValue::String(s)) => match swift_double(s) {
                Some(y) => x.as_f64().is_some_and(|x| compare(*op, x, y)),
                None => *op == Op::Ne,
            },
            _ => {
                let equal = match (current, value) {
                    (Value::Bool(a), ConditionValue::Bool(b)) => a == b,
                    (Value::String(a), ConditionValue::String(b)) => a == b,
                    _ => false,
                };
                match op {
                    Op::Eq => equal,
                    Op::Ne => !equal,
                    _ => false,
                }
            }
        }
    }
}

fn compare(op: Op, x: f64, y: f64) -> bool {
    match op {
        Op::Eq => x == y,
        Op::Ne => x != y,
        Op::Lt => x < y,
        Op::Le => x <= y,
        Op::Gt => x > y,
        Op::Ge => x >= y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn conditions_parse_like_swift() {
        let c = Condition::parse("theme == purple").unwrap();
        assert_eq!(c.input, "theme");
        assert_eq!(c.comparison, Some((Op::Eq, ConditionValue::String("purple".into()))));
        let c = Condition::parse("scroll>=0x1p-1").unwrap();
        assert_eq!(c.comparison, Some((Op::Ge, ConditionValue::Number(0.5))));
        let c = Condition::parse("x == 'a b'").unwrap();
        assert_eq!(c.comparison, Some((Op::Eq, ConditionValue::String("a b".into()))));
        assert!(Condition::parse("== 1").is_none());
        assert!(Condition::parse("x ==").is_none());
        assert!(Condition::parse("two words").is_none());
        assert!(Condition::parse("tap").unwrap().comparison.is_none());
        // `!=` is found before `<=`; `<=` before `<`.
        let c = Condition::parse("a <= 1").unwrap();
        assert_eq!(c.comparison.unwrap().0, Op::Le);
    }

    #[test]
    fn conditions_hold_like_swift() {
        let triggers: HashSet<String> = ["tap".to_owned()].into_iter().collect();
        let tap = Condition::parse("tap").unwrap();
        assert!(tap.holds(&Map::new(), Some("tap"), &triggers));
        assert!(!tap.holds(&Map::new(), None, &triggers));
        let i = inputs(json!({"n": 0.75, "s": "2", "b": true, "w": "purple"}));
        assert!(Condition::parse("n > 0.5").unwrap().holds(&i, None, &triggers));
        assert!(Condition::parse("n == '0.75'").unwrap().holds(&i, None, &triggers));
        assert!(Condition::parse("n != word").unwrap().holds(&i, None, &triggers));
        assert!(!Condition::parse("n == word").unwrap().holds(&i, None, &triggers));
        assert!(!Condition::parse("s == 2").unwrap().holds(&i, None, &triggers));
        assert!(Condition::parse("s == '2'").unwrap().holds(&i, None, &triggers));
        assert!(Condition::parse("b == true").unwrap().holds(&i, None, &triggers));
        assert!(!Condition::parse("b < true").unwrap().holds(&i, None, &triggers));
        assert!(Condition::parse("w").unwrap().holds(&i, None, &triggers));
        assert!(!Condition::parse("missing != 1").unwrap().holds(&i, None, &triggers));
        assert!(!Condition::parse("tap == true").unwrap().holds(&i, Some("tap"), &triggers));
    }

    #[test]
    fn camera_mix_takes_the_short_way() {
        let a = json!({"yaw_deg": 350, "pitch_deg": 0, "distance": 4, "fov_deg": 40, "target": [0, 0, 0]});
        let b = json!({"yaw_deg": 10, "pitch_deg": 0, "distance": 6, "fov_deg": 40, "target": [1, 0, 0]});
        let m = mix_camera(&a, &b, 0.5).unwrap();
        assert_eq!(m["yaw_deg"], json!(360));
        assert_eq!(m["distance"], json!(5));
        assert_eq!(m["target"], json!([0.5, 0, 0]));
        assert_eq!(wrap_degrees(190.0), -170.0);
        assert_eq!(wrap_degrees(-180.0), 180.0);
    }

    #[test]
    fn carry_round_trips_through_json() {
        let mut from = Map::new();
        from.insert("size".into(), json!(12.5));
        let carry = Carry {
            motion: Motion::Moving {
                from,
                to: "open".into(),
                start: -0.25,
                duration: 1.5,
                curve: Curve::Spring { bounce: 0.3 },
                interruptible: false,
            },
            inputs: inputs(json!({"theme": "dark"})),
        };
        assert_eq!(Carry::from_value(&carry.to_value()), Some(carry.clone()));
        let rest = Carry::rest(None, Map::new());
        assert_eq!(Carry::from_value(&rest.to_value()), Some(rest));
    }
}
