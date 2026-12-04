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

use crate::color::HexColor;
use crate::curves::Curve;
use crate::dials::{clamp, resolved, CAMERA_FIELDS};
use crate::num::{swift_double, swift_max, swift_min, trim_whitespaces};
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
    Moving {
        from: Map<String, Value>,
        to: String,
        start: f64,
        duration: f64,
        curve: Curve,
        interruptible: bool,
    },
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
        Self { dials: look.dials.clone(), specs, layers: Layer::all(look), triggers, choice_defaults }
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
struct LayerTransition {
    from: String,
    to: String,
    duration: f64,
    curve: Curve,
    when: When,
    interruptible: bool,
}

#[derive(Clone, Debug)]
struct Layer {
    id: String,
    dials: Vec<String>,
    states: HashMap<String, StateSpec>,
    initial: Option<String>,
    blend: Option<BlendSpec>,
    transitions: Vec<LayerTransition>,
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
}

impl<'a> LayerRun<'a> {
    fn new(
        layer: &'a Layer,
        base: &'a Map<String, Value>,
        specs: &'a HashMap<String, DialSpec>,
        inputs: Map<String, Value>,
        triggers: &'a HashSet<String>,
    ) -> Self {
        Self { layer, base, specs, triggers, inputs, motion: Motion::Rest(layer.initial.clone()), steps: 0 }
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
            let (to, end) = match &self.motion {
                Motion::Moving { to, start, duration, .. } if start + duration <= time && self.steps < MAX_STEPS => {
                    (to.clone(), start + duration)
                }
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
            if let Motion::Moving { interruptible: false, .. } = self.motion {
                return;
            }
            let Some(index) = self.candidate(trigger) else {
                return;
            };
            let transition = &layer.transitions[index];
            self.steps += 1;
            trigger = None;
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
                    out.insert(dial.clone(), mix(a, b, p, self.specs.get(dial).map(|s| s.ty), true));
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
            out.insert(dial.clone(), mix(u, v, p, self.specs.get(dial).map(|s| s.ty), false));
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
