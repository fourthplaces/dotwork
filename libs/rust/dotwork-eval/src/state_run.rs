//! `StateRun`, the states runtime's bookkeeping for one canvas (LayerThing
//! App/Sources/Model/CanvasModel+States.swift), with the host clock passed in instead of read.
//!
//! The canvas clock reads seconds since the canvas showed its first frame and restarts on reload, so
//! load animations play. Input changes are kept as events at canvas time and replayed through
//! [`Machine::evaluate`] from an epoch. Once an evaluation has taken in the events, the epoch moves up
//! to that moment, carrying where each layer stood (at rest or mid-transition) and the inputs, so the
//! history never grows, even while a look loops and never rests: a frame costs the same after an hour
//! of looping or a long scroll scrub as after a second.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde_json::{Map, Value};

use crate::num::{swift_max, swift_min};
use crate::spec::{InputKind, InputSpec, Look};
use crate::state_machine::{Carries, Carry, Evaluation, InputEvent, LayerStatus, Machine};
use crate::value::{number, same};

/// Which state is setting a dial right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialDriver {
    pub layer: String,
    pub state: String,
}

/// What a refresh changed.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Refresh {
    /// Dials whose rendered value changed, sorted.
    pub changed: Vec<String>,
    /// A layer is mid-transition and the clock runs: ask for another frame.
    pub ticking: bool,
}

/// One canvas's states runtime.
#[derive(Clone, Debug)]
pub struct StateRun {
    look: Look,
    machine: Machine,
    /// Host time at which the canvas clock read 0. `None` while loading: time holds at 0.
    start: Option<f64>,
    /// Canvas time the event log counts from.
    epoch: f64,
    /// Inputs as they stood at the epoch, for layers with no carry.
    epoch_inputs: Map<String, Value>,
    /// Where each layer stood at the epoch, by layer id. Empty at load: layers start at `initial`.
    carry: Carries,
    /// Input changes and taps since the epoch, at canvas time.
    events: Vec<InputEvent>,
    /// Canvas time of the latest input change or tap.
    last_input: f64,
    /// A layer is mid-transition, as of the last evaluation.
    transitioning: bool,
    /// The inputs as set now.
    input_values: Map<String, Value>,
    rendered: Map<String, Value>,
    layer_status: BTreeMap<String, LayerStatus>,
    dial_drivers: BTreeMap<String, DialDriver>,
}

impl StateRun {
    /// A run for `look` with its clock stopped (time holds at 0).
    pub fn new(look: &Look, input_values: Map<String, Value>) -> Self {
        Self {
            look: look.clone(),
            machine: Machine::new(look),
            start: None,
            epoch: 0.0,
            epoch_inputs: input_values.clone(),
            carry: Carries::new(),
            events: Vec::new(),
            last_input: 0.0,
            transitioning: false,
            input_values,
            rendered: Map::new(),
            layer_status: BTreeMap::new(),
            dial_drivers: BTreeMap::new(),
        }
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    pub fn machine(&self) -> &Machine {
        &self.machine
    }

    /// The look changed (a reload): keep the clock, history and carry; a carry naming states the
    /// look no longer has is ignored by the evaluation.
    pub fn set_look(&mut self, look: &Look) {
        self.look = look.clone();
        self.machine = Machine::new(look);
    }

    // MARK: - Clock

    /// Seconds on the canvas clock at a host time. 0 until the clock starts.
    pub fn canvas_time(&self, host_time: f64) -> f64 {
        match self.start {
            Some(start) => swift_max(0.0, host_time - start),
            None => 0.0,
        }
    }

    /// Seconds since the latest input change or tap, or since the clock started.
    pub fn seconds_since_input(&self, host_time: f64) -> f64 {
        swift_max(0.0, self.canvas_time(host_time) - self.last_input)
    }

    pub fn clock_running(&self) -> bool {
        self.start.is_some()
    }

    /// A layer is mid-transition, as of the last evaluation.
    pub fn is_transitioning(&self) -> bool {
        self.transitioning
    }

    /// The canvas time the event log counts from.
    pub fn epoch(&self) -> f64 {
        self.epoch
    }

    /// Input events not yet taken in (later than the last evaluated time).
    pub fn pending_events(&self) -> &[InputEvent] {
        &self.events
    }

    /// Where each layer stood at the epoch.
    pub fn carry(&self) -> &Carries {
        &self.carry
    }

    /// The renderer is loading: hold time at 0 and drop the history, keeping the current inputs.
    pub fn stop_clock(&mut self, base: &Map<String, Value>) -> Refresh {
        self.reset(None);
        self.refresh(base, 0.0)
    }

    /// The renderer shows its first frame: start time at 0 now.
    pub fn start_clock(&mut self, base: &Map<String, Value>, host_time: f64) -> Refresh {
        self.reset(Some(host_time));
        self.refresh(base, host_time)
    }

    fn reset(&mut self, start: Option<f64>) {
        self.start = start;
        self.epoch = 0.0;
        self.epoch_inputs = self.input_values.clone();
        self.carry.clear();
        self.events.clear();
        self.last_input = 0.0;
        self.transitioning = false;
    }

    // MARK: - Evaluation

    /// Bring the rendered values, layer status and dial drivers to a host time. Returns which dials
    /// changed and whether ticks should continue.
    pub fn refresh(&mut self, base: &Map<String, Value>, host_time: f64) -> Refresh {
        let time = self.canvas_time(host_time);
        let (rendered, layers, moving, carry) = self.evaluate_states(base, time);
        let keys: BTreeSet<&String> = self.rendered.keys().chain(rendered.keys()).collect();
        let changed: Vec<String> = keys
            .into_iter()
            .filter(|k| match (self.rendered.get(*k), rendered.get(*k)) {
                (Some(a), Some(b)) => !same(a, b),
                (None, None) => false,
                _ => true,
            })
            .cloned()
            .collect();
        if !changed.is_empty() {
            self.rendered = rendered;
        }
        if layers != self.layer_status {
            self.layer_status = layers;
        }
        self.dial_drivers = self.drivers(&self.layer_status);
        self.transitioning = moving;
        if self.events.iter().any(|e| e.time <= time) {
            self.settle(time, carry);
        }
        Refresh { changed, ticking: moving && self.clock_running() }
    }

    /// The full evaluation at canvas time `time` (events shifted to the epoch).
    pub fn evaluate_at(&self, base: &Map<String, Value>, time: f64) -> Evaluation {
        let events: Vec<InputEvent> = self
            .events
            .iter()
            .map(|e| InputEvent { time: e.time - self.epoch, ..e.clone() })
            .collect();
        self.machine.evaluate(&self.epoch_inputs, &events, time - self.epoch, Some(base), &self.carry)
    }

    /// What an evaluation resumes from: the inputs at the epoch, the carry, and the events since.
    pub(crate) fn epoch_parts(&self) -> (&Map<String, Value>, &Carries, &[InputEvent]) {
        (&self.epoch_inputs, &self.carry, &self.events)
    }

    /// Each non-blend layer's motion at canvas time `time`, in the epoch's time (canvas time minus
    /// [`StateRun::epoch`]), and the base the machine resolved. Empty when the look has no states.
    pub(crate) fn motions_at(&self, base: &Map<String, Value>, time: f64) -> (Map<String, Value>, Vec<(String, crate::state_machine::Motion)>) {
        if self.look.states.is_empty() {
            return (base.clone(), Vec::new());
        }
        let events: Vec<InputEvent> =
            self.events.iter().map(|e| InputEvent { time: e.time - self.epoch, ..e.clone() }).collect();
        self.machine.motions(&self.epoch_inputs, &events, time - self.epoch, Some(base), &self.carry)
    }

    /// `values` with the states applied, each layer's status, whether any layer is mid-transition,
    /// and where each layer stands. The default layer `""` is left out of the status unless it has
    /// states.
    fn evaluate_states(
        &self,
        base: &Map<String, Value>,
        time: f64,
    ) -> (Map<String, Value>, BTreeMap<String, LayerStatus>, bool, Carries) {
        if self.look.states.is_empty() {
            return (base.clone(), BTreeMap::new(), false, Carries::new());
        }
        let evaluation = self.evaluate_at(base, time);
        let mut rendered = base.clone();
        for (id, value) in evaluation.values {
            rendered.insert(id, value);
        }
        let mut layers = evaluation.layers;
        if layers.get("").is_some_and(|s| s.state.is_none()) {
            layers.remove("");
        }
        let moving = layers.values().any(|s| s.progress < 1.0);
        (rendered, layers, moving, evaluation.carry)
    }

    /// The events up to `time` are taken in: move the epoch to `time`, carrying where each layer
    /// stands, so the event log starts empty again. Events after `time` stay.
    fn settle(&mut self, time: f64, carry: Carries) {
        self.epoch = time;
        self.epoch_inputs = self.input_values.clone();
        self.carry = carry;
        self.events.retain(|e| e.time > time || e.time.is_nan());
    }

    /// Values with the states applied, as of the last refresh.
    pub fn rendered(&self) -> &Map<String, Value> {
        &self.rendered
    }

    /// Each layer's status as of the last refresh (the default layer only when it has states).
    pub fn layer_status(&self) -> &BTreeMap<String, LayerStatus> {
        &self.layer_status
    }

    /// Dials a state is setting right now, as of the last refresh.
    pub fn dial_drivers(&self) -> &BTreeMap<String, DialDriver> {
        &self.dial_drivers
    }

    pub fn input_values(&self) -> &Map<String, Value> {
        &self.input_values
    }

    // MARK: - Inputs

    /// Dials some state of a layer names, mapped to the layer id (`""` for the default layer): the
    /// dials a state may set. Which ones a state is setting right now is [`StateRun::dial_drivers`].
    pub fn state_owned_dials(&self) -> BTreeMap<String, String> {
        state_owned_dials(&self.look)
    }

    /// Set look inputs (numbers, choices, bools) by id, as events at the current canvas time. Values
    /// [`check_input`] would refuse, and values equal to the current ones, are skipped. `None` when
    /// nothing changed.
    pub fn set_inputs(&mut self, base: &Map<String, Value>, values: &Map<String, Value>, host_time: f64) -> Option<Refresh> {
        let time = self.canvas_time(host_time);
        let mut ids: Vec<&String> = values.keys().collect();
        ids.sort();
        let mut changed = false;
        for id in ids {
            let value = &values[id.as_str()];
            let usable = self.look.input(id).is_some_and(|spec| check_input(spec, value).is_ok());
            if !usable || self.input_values.get(id.as_str()).is_some_and(|v| same(v, value)) {
                continue;
            }
            self.input_values.insert(id.clone(), value.clone());
            self.events.push(InputEvent::new(time, id.clone(), value.clone()));
            changed = true;
        }
        if !changed {
            return None;
        }
        self.last_input = time;
        Some(self.refresh(base, host_time))
    }

    /// Fire a trigger input, such as a tap, at the current canvas time. Returns false when no
    /// transition fired (no state answers this trigger right now).
    pub fn trigger(&mut self, base: &Map<String, Value>, input: &str, host_time: f64) -> bool {
        if self.look.input(input).map(|s| &s.kind) != Some(&InputKind::Trigger) {
            return false;
        }
        self.refresh(base, host_time);
        let before = self.layer_status.clone();
        let time = self.canvas_time(host_time);
        self.events.push(InputEvent::trigger(time, input));
        self.last_input = time;
        self.refresh(base, host_time);
        self.layer_status.iter().any(|(id, status)| match before.get(id) {
            None => true,
            Some(was) => status.state != was.state || status.progress < was.progress,
        })
    }

    /// Put layers in the given states now (`(layer id, state id)`; the default layer is `""`, also
    /// accepted as `"default"` when no layer has that id), as if each had just arrived there: what
    /// an arrival starts (an automatic transition, a loop) starts now. Everything up to now is taken
    /// in first; pins naming a layer or state the look doesn't have, or a blend layer, are ignored.
    /// This is how a scene that pins states lands: the scene's own transition blends from the old
    /// values.
    pub fn pin_layers(&mut self, base: &Map<String, Value>, pins: &[(String, String)], host_time: f64) -> Refresh {
        if self.look.states.is_empty() || pins.is_empty() {
            return self.refresh(base, host_time);
        }
        let time = self.canvas_time(host_time);
        let evaluation = self.evaluate_at(base, time);
        self.settle(time, evaluation.carry);
        let declared: HashSet<&str> = self.look.layers.iter().map(|l| l.id.as_str()).collect();
        for (layer, state) in pins {
            let layer = if layer == "default" && !declared.contains("default") { "" } else { layer.as_str() };
            // A blend layer follows its input, not the clock: there is nothing to pin.
            let blended = self.look.layers.iter().any(|l| l.id == layer && l.blend.is_some());
            if blended || !self.machine.has_state(layer, state) {
                continue;
            }
            let inputs = self.carry.get(layer).map_or_else(|| self.input_values.clone(), |c| c.inputs.clone());
            self.carry.insert(layer.to_owned(), Carry::arriving(state.clone(), inputs));
        }
        self.refresh(base, host_time)
    }

    /// Dials a state is setting given each layer's status. A layer at rest drives only the dials its
    /// state names; mid-transition it drives every dial its states name.
    fn drivers(&self, layer_status: &BTreeMap<String, LayerStatus>) -> BTreeMap<String, DialDriver> {
        let declared: HashSet<&str> = self.look.layers.iter().map(|l| l.id.as_str()).collect();
        let mut drivers = BTreeMap::new();
        for (dial, layer) in self.state_owned_dials() {
            let Some(status) = layer_status.get(&layer) else {
                continue;
            };
            let Some(state) = &status.state else {
                continue;
            };
            let named = self.look.states.iter().any(|candidate| {
                let candidate_layer = match &candidate.layer {
                    Some(l) if declared.contains(l.as_str()) => l.as_str(),
                    _ => "",
                };
                candidate.id == *state && candidate_layer == layer && candidate.values.contains_key(&dial)
            });
            if named || status.progress < 1.0 {
                drivers.insert(dial, DialDriver { layer, state: state.clone() });
            }
        }
        drivers
    }

    /// Where each blend layer sits along its stops, 0 at the first stop and 1 at the last, by layer
    /// id.
    pub fn blend_positions(&self) -> BTreeMap<String, f64> {
        let mut positions = BTreeMap::new();
        for layer in &self.look.layers {
            let Some(blend) = &layer.blend else {
                continue;
            };
            let mut stops: Vec<f64> = blend.stops.iter().map(|s| s.at).collect();
            stops.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let (Some(&first), Some(&last)) = (stops.first(), stops.last()) else {
                continue;
            };
            let x = self.input_values.get(&blend.input).and_then(number).unwrap_or(first);
            let position = if last > first { swift_min(1.0, swift_max(0.0, (x - first) / (last - first))) } else { 0.0 };
            positions.insert(layer.id.clone(), position);
        }
        positions
    }

    /// Why `set_inputs` would refuse these values, as a plain error. `canvas` names the canvas in
    /// the message.
    pub fn check_inputs(&self, canvas: &str, values: &Map<String, Value>) -> Result<(), String> {
        let mut ids: Vec<&String> = values.keys().collect();
        ids.sort();
        for id in ids {
            let spec = known_input(&self.look, canvas, id)?;
            if spec.kind == InputKind::Trigger {
                return Err(format!("{id} is a trigger. Fire it with inputs.trigger."));
            }
            check_input(spec, &values[id.as_str()])?;
        }
        Ok(())
    }

    /// Why `trigger` would refuse this input, as a plain error.
    pub fn check_trigger(&self, canvas: &str, id: &str) -> Result<(), String> {
        let spec = known_input(&self.look, canvas, id)?;
        if spec.kind != InputKind::Trigger {
            return Err(format!("{id} isn't a trigger. Set it with inputs.set."));
        }
        Ok(())
    }
}

fn known_input<'a>(look: &'a Look, canvas: &str, id: &str) -> Result<&'a InputSpec, String> {
    if look.inputs.is_empty() {
        return Err(format!("{canvas} has no inputs."));
    }
    look.input(id).ok_or_else(|| {
        let ids: Vec<&str> = look.inputs.iter().map(|i| i.id.as_str()).collect();
        format!("No input {id} on {canvas}. Inputs: {}", ids.join(", "))
    })
}

/// Why a value can't be set on an input, as a plain sentence.
pub fn check_input(spec: &InputSpec, value: &Value) -> Result<(), String> {
    let id = &spec.id;
    match &spec.kind {
        InputKind::Number => {
            if number(value).is_some_and(f64::is_finite) {
                Ok(())
            } else {
                Err(format!("{id} takes a number."))
            }
        }
        InputKind::Bool => {
            if value.is_boolean() {
                Ok(())
            } else {
                Err(format!("{id} takes true or false."))
            }
        }
        InputKind::Choice => {
            let options: &[String] = spec.options.as_deref().unwrap_or(&[]);
            match value.as_str() {
                Some(s) if options.is_empty() || options.iter().any(|o| o == s) => Ok(()),
                _ => Err(format!("{id} takes one of: {}.", options.join(", "))),
            }
        }
        InputKind::Trigger => Err(format!("{id} is a trigger. Fire it with inputs.trigger.")),
        InputKind::Image => Err(format!("{id} is an image input, which can't be set yet.")),
        InputKind::Unknown(_) => Ok(()),
    }
}

/// Dials some state of a layer names, mapped to the layer id (`""` for the default layer).
pub fn state_owned_dials(look: &Look) -> BTreeMap<String, String> {
    let dial_ids: HashSet<&str> = look.dials.iter().map(|d| d.id.as_str()).collect();
    let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
    for layer in &look.layers {
        for dial in &layer.dials {
            if dial_ids.contains(dial.as_str()) && !owner.contains_key(dial.as_str()) {
                owner.insert(dial.as_str(), layer.id.as_str());
            }
        }
    }
    let layer_ids: HashSet<&str> = look.layers.iter().map(|l| l.id.as_str()).collect();
    let mut driven = BTreeMap::new();
    for state in &look.states {
        let layer = match &state.layer {
            Some(l) if layer_ids.contains(l.as_str()) => l.as_str(),
            _ => "",
        };
        for dial in state.values.keys() {
            if dial_ids.contains(dial.as_str()) && owner.get(dial.as_str()).copied().unwrap_or("") == layer {
                driven.insert(dial.clone(), layer.to_owned());
            }
        }
    }
    driven
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dials::resolved;
    use serde_json::json;

    fn toggle_look() -> Look {
        Look::from_value(&json!({
            "dials": [{"id": "size", "type": "number", "min": 0, "max": 100, "default": 10}],
            "inputs": [{"id": "tap", "kind": "trigger"}, {"id": "n", "kind": "number"}],
            "states": [{"id": "closed", "values": {"size": 0}}, {"id": "open", "values": {"size": 100}}],
            "transitions": [
                {"from": "closed", "to": "open", "when": "tap", "duration": 1},
                {"from": "open", "to": "closed", "when": "tap", "duration": 1}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn epoch_moves_up_and_history_stays_empty() {
        let look = toggle_look();
        let base = resolved(&look.dials, None);
        let mut run = StateRun::new(&look, Map::new());
        run.start_clock(&base, 100.0);
        assert_eq!(run.rendered()["size"], json!(0));
        assert!(run.trigger(&base, "tap", 100.5));
        assert!(run.pending_events().is_empty());
        assert_eq!(run.epoch(), 0.5);
        let r = run.refresh(&base, 101.0);
        assert!(r.ticking);
        assert_eq!(run.rendered()["size"], json!(50));
        let r = run.refresh(&base, 101.5);
        assert!(!r.ticking);
        assert_eq!(run.rendered()["size"], json!(100));
        assert_eq!(run.layer_status()[""].state.as_deref(), Some("open"));
        assert!(!run.trigger(&base, "n", 102.0));
    }

    #[test]
    fn inputs_are_checked_and_deduplicated() {
        let look = toggle_look();
        let base = resolved(&look.dials, None);
        let mut run = StateRun::new(&look, Map::new());
        run.start_clock(&base, 0.0);
        let set = json!({"n": 0.5, "tap": true, "nope": 1});
        assert!(run.set_inputs(&base, set.as_object().unwrap(), 1.0).is_some());
        assert_eq!(run.input_values().get("n"), Some(&json!(0.5)));
        assert!(run.input_values().get("tap").is_none());
        assert!(run.set_inputs(&base, set.as_object().unwrap(), 2.0).is_none());
        assert_eq!(run.seconds_since_input(3.0), 2.0);
        let bad = json!({"n": "x"});
        assert_eq!(run.check_inputs("c1", bad.as_object().unwrap()), Err("n takes a number.".to_owned()));
        let tap = json!({"tap": 1});
        assert_eq!(
            run.check_inputs("c1", tap.as_object().unwrap()),
            Err("tap is a trigger. Fire it with inputs.trigger.".to_owned())
        );
        let unknown = json!({"zz": 1});
        assert_eq!(run.check_inputs("c1", unknown.as_object().unwrap()), Err("No input zz on c1. Inputs: tap, n".to_owned()));
        assert_eq!(run.check_trigger("c1", "n"), Err("n isn't a trigger. Set it with inputs.set.".to_owned()));
    }

    #[test]
    fn drivers_follow_status() {
        let look = toggle_look();
        let base = resolved(&look.dials, None);
        let mut run = StateRun::new(&look, Map::new());
        run.start_clock(&base, 0.0);
        assert_eq!(run.dial_drivers().get("size").map(|d| d.state.as_str()), Some("closed"));
        run.trigger(&base, "tap", 0.0);
        assert_eq!(run.dial_drivers().get("size").map(|d| d.state.as_str()), Some("open"));
    }

    #[test]
    fn pins_put_layers_at_rest() {
        let look = toggle_look();
        let base = resolved(&look.dials, None);
        let mut run = StateRun::new(&look, Map::new());
        run.start_clock(&base, 0.0);
        run.pin_layers(&base, &[("default".to_owned(), "open".to_owned())], 2.0);
        assert_eq!(run.rendered()["size"], json!(100));
        assert_eq!(run.layer_status()[""].progress, 1.0);
        // A tap from the pinned state goes back.
        run.trigger(&base, "tap", 2.0);
        run.refresh(&base, 3.0);
        assert_eq!(run.rendered()["size"], json!(0));
    }
}
