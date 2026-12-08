//! The typed runtime view of a look, read once from `serde_json::Value`.
//!
//! One reader covers both shapes the evaluator runs:
//! - Dotwork `look.json` (`dials`, `inputs` with kinds `number|choice|bool|trigger|image`), and
//! - Dotwork `render-module/v2` (`params` with `press` roll policies, inputs with kind `scalar`,
//!   layers that name `params`, blend stops as `{at, state}` objects, `presets`).
//!
//! It is deliberately tolerant where the Swift engine's `Codable` would refuse a whole file over one
//! odd member (an option that isn't a string is dropped), and strict where a dial would otherwise be
//! meaningless (a dial needs an id, a known type and a default). Validation with messages for
//! designers is `dotwork-schema`'s job; this is the evaluator's input.

use std::collections::HashMap;
use std::fmt;

use serde_json::{Map, Value};

use crate::eval::color::MixSpace;
use crate::eval::motion::{MotionSpec, MotionTree};
use crate::eval::value::{get_array, get_bool, get_f64, get_object, get_str, get_strings, number};

/// Why a look couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecError {
    pub message: String,
}

impl SpecError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into() }
    }
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SpecError {}

/// What kind of value a dial holds. The first five are Dotwork's; the vector and camera types
/// are render-module/v2's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DialType {
    Number,
    Color,
    Bool,
    Choice,
    Seed,
    Vec2,
    Vec3,
    Camera3d,
}

impl DialType {
    /// The type as look.json and module.json write it (`float` reads as `number`).
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "number" | "float" => Self::Number,
            "color" => Self::Color,
            "bool" => Self::Bool,
            "choice" => Self::Choice,
            "seed" => Self::Seed,
            "vec2" => Self::Vec2,
            "vec3" => Self::Vec3,
            "camera3d" => Self::Camera3d,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Color => "color",
            Self::Bool => "bool",
            Self::Choice => "choice",
            Self::Seed => "seed",
            Self::Vec2 => "vec2",
            Self::Vec3 => "vec3",
            Self::Camera3d => "camera3d",
        }
    }

    /// The `kind` of a render-core `ParamValue` (numbers are `float` there).
    pub fn param_value_kind(self) -> &'static str {
        match self {
            Self::Number => "float",
            other => other.as_str(),
        }
    }
}

/// One dial (look.json) or param (module.json).
#[derive(Clone, Debug, PartialEq)]
pub struct DialSpec {
    pub id: String,
    pub label: Option<String>,
    pub ty: DialType,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub default: Value,
    /// Where a roll lands. number: `[lo, hi]`; color: hex strings; choice: options. Read from
    /// `sweet`, or from a module's `press` policy (`sweet_range`, `sweet_palette`, `sweet_options`).
    pub sweet: Option<Vec<Value>>,
    pub options: Option<Vec<String>>,
    pub group: Option<String>,
    pub role: Option<String>,
    pub unit: Option<String>,
    /// `"live"` (default), `"rebake"`, or a word the look explains (`{ "custom": word }` in modules).
    pub cost: Option<String>,
    pub hidden: Option<bool>,
    /// `press: { policy: "fixed" }`: a roll with no dials named leaves it alone.
    pub roll_fixed: bool,
    /// `"wrap": 360` on a number (docs/skin-dsl-and-springs.md, section 2.3): the period it wraps
    /// by. Clamping wraps it modulo the period from `min` instead of holding it at the ends, and
    /// motions take the shorter way round.
    pub wrap: Option<f64>,
}

impl DialSpec {
    /// A dial with only the required fields, for building looks in code and tests.
    pub fn new(id: impl Into<String>, ty: DialType, default: Value) -> Self {
        Self {
            id: id.into(),
            label: None,
            ty,
            min: None,
            max: None,
            step: None,
            default,
            sweet: None,
            options: None,
            group: None,
            role: None,
            unit: None,
            cost: None,
            hidden: None,
            roll_fixed: false,
            wrap: None,
        }
    }

    /// The wrap period, when the dial is a number with a finite positive `wrap`.
    pub fn wrap_period(&self) -> Option<f64> {
        self.wrap.filter(|w| self.ty == DialType::Number && w.is_finite() && *w > 0.0)
    }

    pub fn with_range(mut self, min: Option<f64>, max: Option<f64>, step: Option<f64>) -> Self {
        self.min = min;
        self.max = max;
        self.step = step;
        self
    }

    pub fn with_options(mut self, options: &[&str]) -> Self {
        self.options = Some(options.iter().map(|s| (*s).to_owned()).collect());
        self
    }

    pub fn with_sweet(mut self, sweet: Vec<Value>) -> Self {
        self.sweet = Some(sweet);
        self
    }

    /// `cost == nil || cost == "live"`.
    pub fn is_live(&self) -> bool {
        matches!(self.cost.as_deref(), None | Some("live"))
    }

    /// Read one dial or param.
    pub fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("a dial must be an object"))?;
        let id = get_str(o, "id").ok_or_else(|| SpecError::new("a dial has no id"))?.to_owned();
        let type_text = get_str(o, "type")
            .ok_or_else(|| SpecError::new(format!("dial {id} has no type")))?;
        let ty = DialType::parse(type_text)
            .ok_or_else(|| SpecError::new(format!("dial {id} has an unknown type {type_text}")))?;
        let default = o
            .get("default")
            .cloned()
            .ok_or_else(|| SpecError::new(format!("dial {id} has no default")))?;
        let cost = match o.get("cost") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(c)) => get_str(c, "custom").map(str::to_owned),
            _ => None,
        };
        let mut sweet = get_array(o, "sweet").cloned();
        let mut roll_fixed = false;
        if let Some(press) = get_object(o, "press") {
            match get_str(press, "policy") {
                Some("fixed") => roll_fixed = true,
                Some("sweet_range") if sweet.is_none() => {
                    if let (Some(lo), Some(hi)) = (press.get("min"), press.get("max")) {
                        sweet = Some(vec![lo.clone(), hi.clone()]);
                    }
                }
                Some("sweet_palette") if sweet.is_none() => sweet = get_array(press, "colors").cloned(),
                Some("sweet_options") if sweet.is_none() => sweet = get_array(press, "options").cloned(),
                _ => {}
            }
        }
        Ok(Self {
            label: get_str(o, "label").map(str::to_owned),
            min: get_f64(o, "min"),
            max: get_f64(o, "max"),
            step: get_f64(o, "step"),
            options: get_strings(o, "options"),
            group: get_str(o, "group").map(str::to_owned),
            role: get_str(o, "role").map(str::to_owned),
            unit: get_str(o, "unit").map(str::to_owned),
            hidden: get_bool(o, "hidden"),
            wrap: get_f64(o, "wrap"),
            id,
            ty,
            default,
            sweet,
            cost,
            roll_fixed,
        })
    }
}

/// What kind of input a look takes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum InputKind {
    Image,
    Number,
    Choice,
    Trigger,
    Bool,
    Unknown(String),
}

impl InputKind {
    /// look.json's kinds; a module's `scalar` is a number.
    pub fn parse(text: &str) -> Self {
        match text {
            "image" => Self::Image,
            "number" | "scalar" => Self::Number,
            "choice" => Self::Choice,
            "trigger" => Self::Trigger,
            "bool" => Self::Bool,
            other => Self::Unknown(other.to_owned()),
        }
    }
}

/// One input (look.json `inputs`, module.json `inputs`).
#[derive(Clone, Debug, PartialEq)]
pub struct InputSpec {
    pub id: String,
    pub kind: InputKind,
    pub label: Option<String>,
    pub optional: Option<bool>,
    pub options: Option<Vec<String>>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// render-module/v2: whether a frame can't be drawn until the input is set.
    pub required: Option<bool>,
    /// render-module/v2: `signal`, `surface`, `text`, ...
    pub port: Option<String>,
}

impl InputSpec {
    pub fn new(id: impl Into<String>, kind: InputKind) -> Self {
        Self {
            id: id.into(),
            kind,
            label: None,
            optional: None,
            options: None,
            min: None,
            max: None,
            required: None,
            port: None,
        }
    }

    fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("an input must be an object"))?;
        let id = get_str(o, "id").ok_or_else(|| SpecError::new("an input has no id"))?.to_owned();
        Ok(Self {
            // Some modules write the kind as `type` (riso-print, pop).
            kind: InputKind::parse(get_str(o, "kind").or_else(|| get_str(o, "type")).unwrap_or("")),
            label: get_str(o, "label").map(str::to_owned),
            optional: get_bool(o, "optional"),
            options: get_strings(o, "options"),
            min: get_f64(o, "min"),
            max: get_f64(o, "max"),
            required: get_bool(o, "required"),
            port: get_str(o, "port").map(str::to_owned),
            id,
        })
    }
}

/// A stored set of dial values. Can cover just some of the dials.
#[derive(Clone, Debug, PartialEq)]
pub struct StateSpec {
    pub id: String,
    pub label: Option<String>,
    pub layer: Option<String>,
    pub values: Map<String, Value>,
}

impl StateSpec {
    fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("a state must be an object"))?;
        let id = get_str(o, "id").ok_or_else(|| SpecError::new("a state has no id"))?.to_owned();
        Ok(Self {
            label: get_str(o, "label").map(str::to_owned),
            layer: get_str(o, "layer").map(str::to_owned),
            values: get_object(o, "values").cloned().unwrap_or_default(),
            id,
        })
    }
}

/// A transition between states.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitionSpec {
    /// A state id, or `*` for any.
    pub from: String,
    pub to: String,
    pub layer: Option<String>,
    /// Seconds; 0 or missing jumps.
    pub duration: Option<f64>,
    pub curve: Option<String>,
    pub when: Option<String>,
    pub interruptible: Option<bool>,
    /// A `dotwork.skin/v1` motion. When set it replaces `duration` and `curve`;
    /// [`MotionSpec::Inherit`] takes each dial's motion from the look's [`MotionTree`] by phase.
    /// `None` is the legacy Dotwork transition (`duration` + `curve`, the engine's exact curves).
    pub motion: Option<MotionSpec>,
}

impl TransitionSpec {
    fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("a transition must be an object"))?;
        let from = get_str(o, "from").ok_or_else(|| SpecError::new("a transition has no from"))?;
        let to = get_str(o, "to").ok_or_else(|| SpecError::new("a transition has no to"))?;
        let motion = match get_object(o, "motion") {
            Some(m) => Some(read_motion(m)?),
            None => None,
        };
        Ok(Self {
            from: from.to_owned(),
            to: to.to_owned(),
            layer: get_str(o, "layer").map(str::to_owned),
            duration: get_f64(o, "duration"),
            curve: get_str(o, "curve").map(str::to_owned),
            when: get_str(o, "when").map(str::to_owned),
            interruptible: get_bool(o, "interruptible"),
            motion,
        })
    }
}

/// A transition's `motion` as section 2.2 of docs/skin-dsl-and-springs.md writes it:
/// `{ "kind": "spring", "duration": 2.4, "bounce": 0.0 }`, `{ "kind": "curve", "curve": "easeInOut", "duration": 1.6 }`,
/// `{ "kind": "cut" }`, or `{ "kind": "inherit" }`, with an optional `delay` (section 5.3).
fn read_motion(o: &Map<String, Value>) -> Result<MotionSpec, SpecError> {
    match get_str(o, "kind") {
        Some("spring") => {
            let duration = get_f64(o, "duration").ok_or_else(|| SpecError::new("a spring motion has no duration"))?;
            let bounce = get_f64(o, "bounce").unwrap_or(0.0);
            let delay = get_f64(o, "delay").unwrap_or(0.0);
            MotionSpec::spring(duration, bounce, delay).ok_or_else(|| {
                SpecError::new(format!(
                    "a spring motion needs a positive duration, a bounce in (-1, 0.95] and no negative delay \
                     (duration {duration}, bounce {bounce}, delay {delay})"
                ))
            })
        }
        Some("curve") => {
            let curve_name = get_str(o, "curve").unwrap_or("easeOut");
            let curve = crate::eval::curves::Curve::parse_transition(curve_name)
                .or_else(|| crate::eval::curves::Curve::parse(curve_name))
                .ok_or_else(|| SpecError::new(format!("unknown transition curve {curve_name}")))?;
            let duration = get_f64(o, "duration").unwrap_or(0.0);
            let delay = get_f64(o, "delay").unwrap_or(0.0).max(0.0);
            if duration > 0.0 {
                Ok(MotionSpec::Curve { curve, duration, delay })
            } else {
                Ok(MotionSpec::Cut)
            }
        }
        Some("cut") => Ok(MotionSpec::Cut),
        Some("inherit") => Ok(MotionSpec::Inherit),
        Some(other) => Err(SpecError::new(format!("a motion of kind {other} isn't one this evaluator runs"))),
        None => Err(SpecError::new("a motion has no kind")),
    }
}

/// One stop of a blend: the state at an input value.
#[derive(Clone, Debug, PartialEq)]
pub struct BlendStop {
    pub at: f64,
    pub state: String,
}

/// A number input that blends between states directly, with no clock.
#[derive(Clone, Debug, PartialEq)]
pub struct BlendSpec {
    pub input: String,
    /// Stops in the order written. Stops that aren't `[number, string, ...]` or `{at, state}` are
    /// left out here, as the engine's `compactMap` leaves them out.
    pub stops: Vec<BlendStop>,
}

impl BlendSpec {
    fn from_value(value: &Value) -> Option<Self> {
        let o = value.as_object()?;
        let input = get_str(o, "input")?.to_owned();
        let stops = get_array(o, "stops")
            .map(|stops| {
                stops
                    .iter()
                    .filter_map(|stop| match stop {
                        Value::Array(pair) if pair.len() >= 2 => Some(BlendStop {
                            at: number(&pair[0])?,
                            state: pair[1].as_str()?.to_owned(),
                        }),
                        Value::Object(o) => Some(BlendStop {
                            at: get_f64(o, "at")?,
                            state: get_str(o, "state")?.to_owned(),
                        }),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self { input, stops })
    }
}

/// A separate state machine that owns some dials and runs at the same time as others.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerSpec {
    pub id: String,
    pub label: Option<String>,
    /// Read from `dials`, or a module's `params`.
    pub dials: Vec<String>,
    pub initial: Option<String>,
    pub blend: Option<BlendSpec>,
}

impl LayerSpec {
    fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("a layer must be an object"))?;
        let id = get_str(o, "id").ok_or_else(|| SpecError::new("a layer has no id"))?.to_owned();
        Ok(Self {
            label: get_str(o, "label").map(str::to_owned),
            dials: get_strings(o, "dials").or_else(|| get_strings(o, "params")).unwrap_or_default(),
            initial: get_str(o, "initial").map(str::to_owned),
            blend: o.get("blend").and_then(BlendSpec::from_value),
            id,
        })
    }
}

/// A module preset: a named set of param values.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: String,
    pub label: Option<String>,
    pub values: Map<String, Value>,
}

/// A look (look.json) or render module (module.json), as the evaluator runs it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Look {
    pub id: Option<String>,
    pub name: Option<String>,
    pub schema: Option<String>,
    /// render-module/v2: `clockless`, `continuous` or `stepped`.
    pub temporal: Option<String>,
    pub dials: Vec<DialSpec>,
    pub inputs: Vec<InputSpec>,
    pub states: Vec<StateSpec>,
    pub transitions: Vec<TransitionSpec>,
    pub layers: Vec<LayerSpec>,
    pub presets: Vec<Preset>,
    /// Where colours interpolate: `mixSpace` when written, else `oklab` for a `dotwork.skin`
    /// manifest and `srgb` (the engine's mix) for everything else.
    pub mix_space: MixSpace,
    /// The `Enter / Change / Exit` slots transitions with [`MotionSpec::Inherit`] resolve against:
    /// a node per layer (by layer id, `""` for the default layer), their parents, and the look's
    /// defaults. Set in code by whoever lowers a skin; looks and modules read from JSON have none.
    pub motion: MotionTree,
}

/// The `format` a `dotwork.skin/v1` manifest declares.
pub const SKIN_FORMAT: &str = "dotwork.skin";

impl Look {
    /// Read a look.json or a render-module/v2 manifest.
    pub fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("a look must be a JSON object"))?;
        let dials_json = get_array(o, "dials").or_else(|| get_array(o, "params"));
        let dials = read_list(dials_json, "dials", DialSpec::from_value)?;
        let presets = get_object(o, "presets")
            .map(|presets| {
                presets
                    .iter()
                    .map(|(id, p)| Preset {
                        id: id.clone(),
                        label: p.get("label").and_then(Value::as_str).map(str::to_owned),
                        values: p.get("values").and_then(Value::as_object).cloned().unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let schema = get_str(o, "schema").or_else(|| get_str(o, "format"));
        let mix_space = match get_str(o, "mixSpace") {
            Some(text) => MixSpace::parse(text)
                .ok_or_else(|| SpecError::new(format!("mixSpace {text} is neither srgb nor oklab")))?,
            None if schema == Some(SKIN_FORMAT) => MixSpace::Oklab,
            None => MixSpace::Srgb,
        };
        Ok(Self {
            mix_space,
            motion: MotionTree::default(),
            id: get_str(o, "id").map(str::to_owned),
            name: get_str(o, "name").map(str::to_owned),
            schema: schema.map(str::to_owned),
            temporal: get_str(o, "temporal").map(str::to_owned),
            dials,
            inputs: read_list(get_array(o, "inputs"), "inputs", InputSpec::from_value)?,
            states: read_list(get_array(o, "states"), "states", StateSpec::from_value)?,
            transitions: read_list(get_array(o, "transitions"), "transitions", TransitionSpec::from_value)?,
            layers: read_list(get_array(o, "layers"), "layers", LayerSpec::from_value)?,
            presets,
        })
    }

    /// The first dial with this id.
    pub fn dial(&self, id: &str) -> Option<&DialSpec> {
        self.dials.iter().find(|d| d.id == id)
    }

    /// The first input with this id.
    pub fn input(&self, id: &str) -> Option<&InputSpec> {
        self.inputs.iter().find(|i| i.id == id)
    }

    pub fn preset(&self, id: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// Dials by id, the first of each id winning (as `LayerRun` indexes them).
    pub fn dials_by_id(&self) -> HashMap<&str, &DialSpec> {
        let mut out = HashMap::with_capacity(self.dials.len());
        for dial in &self.dials {
            out.entry(dial.id.as_str()).or_insert(dial);
        }
        out
    }

    /// A render module that animates on its own (`temporal: continuous`).
    pub fn is_continuous(&self) -> bool {
        self.temporal.as_deref() == Some("continuous")
    }
}

fn read_list<T>(
    items: Option<&Vec<Value>>,
    what: &str,
    read: impl Fn(&Value) -> Result<T, SpecError>,
) -> Result<Vec<T>, SpecError> {
    let Some(items) = items else {
        return Ok(Vec::new());
    };
    items
        .iter()
        .enumerate()
        .map(|(i, item)| read(item).map_err(|e| SpecError::new(format!("{what}[{i}]: {}", e.message))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_module_params_and_press() {
        let look = Look::from_value(&json!({
            "schema": "render-module/v2",
            "params": [
                {"id": "bands", "type": "number", "min": 3, "max": 24, "step": 1, "default": 9,
                 "press": {"policy": "sweet_range", "min": 6, "max": 14}},
                {"id": "top", "type": "color", "default": "#f7c873",
                 "press": {"policy": "sweet_palette", "colors": ["#f7c873", "#f2e9dc"]}},
                {"id": "seed", "type": "seed", "default": "a1", "press": {"policy": "fixed"}},
                {"id": "c", "type": "number", "default": 0, "cost": {"custom": "slow"}}
            ],
            "inputs": [{"id": "scroll", "kind": "scalar", "port": "signal"}],
            "layers": [{"id": "page", "params": ["tilt"],
                        "blend": {"input": "scroll", "stops": [{"at": 0, "state": "flat"}, [1, "steep"], [2]]}}]
        }))
        .unwrap();
        assert_eq!(look.dials[0].sweet, Some(vec![json!(6), json!(14)]));
        assert_eq!(look.dials[1].sweet.as_ref().map(Vec::len), Some(2));
        assert!(look.dials[2].roll_fixed);
        assert!(!look.dials[3].is_live());
        assert_eq!(look.inputs[0].kind, InputKind::Number);
        assert_eq!(look.layers[0].dials, vec!["tilt".to_owned()]);
        assert_eq!(look.layers[0].blend.as_ref().unwrap().stops.len(), 2);
    }

    #[test]
    fn refuses_meaningless_dials() {
        assert!(Look::from_value(&json!({"dials": [{"id": "x", "type": "nope", "default": 0}]})).is_err());
        assert!(Look::from_value(&json!({"dials": [{"id": "x", "type": "number"}]})).is_err());
        assert!(Look::from_value(&json!({"dials": [{"type": "number", "default": 0}]})).is_err());
    }
}
