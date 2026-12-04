//! Canonical `dotwork.skin/v1` IR, edge codecs for legacy `look.json` and `render-module/v2`,
//! compile-time pass flattening, and manifest validation.
//!
//! The IR reads an authored `skin.json` (its camelCase keys; the snake_case spellings this crate used
//! to write read too) and writes the canonical form back: camelCase keys, defaults left out. It types
//! the whole pass DAG: [`Edge`]s, a sub-skin pass's `ref`, `slots`, `roles`, `expose` and `pin`, an
//! `ml` pass's `op`, a pass's `colorSpace`, `defaultTransitions`, a scene's `transition` and a layer's
//! [`Blend`]. Every object, a [`Param`] too, keeps the keys it doesn't type in its flattened `extra`,
//! an authored `"extra"` object among them. Motions read and write through [`MotionWire`], so an
//! inherited duration and a delayed cut are kept too. Writing a skin back drops nothing it read.
//!
//! Reading an authored skin settles two defaults the way `dotwork.skin/v1` resolves them: a param that
//! doesn't say `public` is public unless it is hidden, and a skin that doesn't say `runtimeClass` runs
//! as its passes need (`web-frame` for a web-frame pass, else `brushwork` for a brushwork pass, else
//! `sandboxed-gpu`).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

use crate::dials::clamp_number;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeClass {
    #[default]
    SandboxedGpu,
    Brushwork,
    WebFrame,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TemporalMode {
    #[default]
    OnDemand,
    Continuous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorMixSpace {
    Srgb,
    #[default]
    Oklab,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    Wgsl,
    MetalLegacy,
    BrushworkGpu,
    BrushworkJs,
    Overlay,
    WebFrame,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SlotKind {
    Image,
    Mask,
    Text,
    Video,
    Data,
    Surface,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub id: String,
    pub kind: SlotKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub live: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// What content suits it: `scene`, `portrait`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_chars: Option<u32>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ParamType {
    Number,
    Color,
    Bool,
    Choice,
    Seed,
    Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ParamCost {
    #[default]
    Live,
    Bake,
    Prepare,
}

/// A tunable control. Its other keys (`help`, `extra`, an author's own) are kept in its flattened
/// `extra`. `public` is always written, since its default follows `hidden`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(rename = "type")]
    pub param_type: ParamType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    pub default: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweet: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub cost: ParamCost,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    #[serde(default)]
    pub public: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SignalKind {
    Driver,
    Cue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Signal {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub kind: SignalKind,
    /// A driver's value: number (when unset), vec2, bool or choice. A cue has none.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub value_type: Option<ParamType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owns: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    /// Scrubbed by a driver instead of triggered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<Blend>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blend {
    /// A driver signal, or an ambient driver (`aspect`, `pointer.x`, ...).
    pub input: String,
    pub stops: Vec<BlendStop>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlendStop {
    pub at: f64,
    pub state: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One motion, read and written as its [`MotionWire`]: `{ "kind": "spring", "duration": 2.4,
/// "bounce": 0 }`. A motion that leaves `duration` out takes its parent's, and a cut may wait a
/// `delay`; those have their own variants ([`MotionSpec::DelayedCut`],
/// [`MotionSpec::CurveInheritingDuration`], [`MotionSpec::FluidInheritingDuration`]), so the
/// variants with a concrete `duration` keep their shape. A delay of 0 is no delay and isn't written; a
/// spring always writes its `bounce`; a curve with no `curve` is `linear`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(try_from = "MotionWire", into = "MotionWire")]
pub enum MotionSpec {
    #[default]
    Inherit,
    Cut,
    Spring {
        duration: f64,
        bounce: f64,
        delay: f64,
    },
    Curve {
        curve: String,
        duration: f64,
        delay: f64,
    },
    Fluid {
        field: String,
        duration: f64,
        delay: f64,
    },
    /// Along an authored path; `duration` unset inherits the parent's.
    Path {
        path_id: String,
        spread: Option<f64>,
        stagger: Option<f64>,
        duration: Option<f64>,
        delay: Option<f64>,
    },
    /// A cut that waits `delay` seconds (`{ "kind": "cut", "delay": 0.4 }`).
    DelayedCut { delay: f64 },
    /// A curve over the duration it inherits (`{ "kind": "curve", "curve": "easeOut" }`).
    CurveInheritingDuration { curve: String, delay: f64 },
    /// A fluid motion over the duration it inherits (`{ "kind": "fluid", "field": "tide" }`).
    FluidInheritingDuration { field: String, delay: f64 },
}

/// A motion as `dotwork.skin/v1` writes it: one object whose `kind` (`inherit`, `cut`, `spring`,
/// `curve`, `fluid`, `path`) says which of the other fields it may have. Every field but `kind` may be
/// left out where the format allows. dotwork-schema reads and writes its motions through this too.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MotionWire {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounce: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stagger: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<f64>,
}

impl MotionWire {
    /// A motion of `kind` with nothing else said.
    pub fn new(kind: &str) -> MotionWire {
        MotionWire { kind: kind.to_string(), ..MotionWire::default() }
    }

    /// Whether the format allows it: a kind it knows, only that kind's fields, and the ones the kind
    /// needs (a spring's `duration`, a fluid motion's `field`, a path's `pathId`).
    pub fn check(&self) -> Result<(), String> {
        let allowed: &[&str] = match self.kind.as_str() {
            "inherit" => &[],
            "cut" => &["delay"],
            "spring" => &["duration", "bounce", "delay"],
            "curve" => &["curve", "duration", "delay"],
            "fluid" => &["field", "duration", "delay"],
            "path" => &["pathId", "spread", "stagger", "duration", "delay"],
            other => {
                return Err(format!(
                    "motion kind \"{other}\" isn't one this build knows; use inherit, cut, spring, curve, fluid or path"
                ))
            }
        };
        let present = [
            ("curve", self.curve.is_some()),
            ("field", self.field.is_some()),
            ("pathId", self.path_id.is_some()),
            ("duration", self.duration.is_some()),
            ("bounce", self.bounce.is_some()),
            ("spread", self.spread.is_some()),
            ("stagger", self.stagger.is_some()),
            ("delay", self.delay.is_some()),
        ];
        if let Some((key, _)) = present.iter().find(|(key, set)| *set && !allowed.contains(key)) {
            return Err(format!("a {} motion has no \"{key}\"", self.kind));
        }
        let needed = match self.kind.as_str() {
            "spring" => self.duration.is_none().then_some("duration"),
            "fluid" => self.field.is_none().then_some("field"),
            "path" => self.path_id.is_none().then_some("pathId"),
            _ => None,
        };
        match needed {
            Some(key) => Err(format!("a {} motion needs \"{key}\"", self.kind)),
            None => Ok(()),
        }
    }
}

impl TryFrom<MotionWire> for MotionSpec {
    type Error = String;

    fn try_from(wire: MotionWire) -> Result<MotionSpec, String> {
        wire.check()?;
        let delay = wire.delay.unwrap_or(0.0);
        Ok(match (wire.kind.as_str(), wire.duration) {
            ("inherit", _) => MotionSpec::Inherit,
            ("cut", _) => match wire.delay {
                None => MotionSpec::Cut,
                Some(delay) => MotionSpec::DelayedCut { delay },
            },
            ("spring", duration) => MotionSpec::Spring {
                duration: duration.unwrap_or_default(),
                bounce: wire.bounce.unwrap_or(0.0),
                delay,
            },
            ("curve", duration) => {
                let curve = wire.curve.unwrap_or_else(|| "linear".to_string());
                match duration {
                    Some(duration) => MotionSpec::Curve { curve, duration, delay },
                    None => MotionSpec::CurveInheritingDuration { curve, delay },
                }
            }
            ("fluid", duration) => {
                let field = wire.field.unwrap_or_default();
                match duration {
                    Some(duration) => MotionSpec::Fluid { field, duration, delay },
                    None => MotionSpec::FluidInheritingDuration { field, delay },
                }
            }
            (_, duration) => MotionSpec::Path {
                path_id: wire.path_id.unwrap_or_default(),
                spread: wire.spread,
                stagger: wire.stagger,
                duration,
                delay: wire.delay,
            },
        })
    }
}

impl From<MotionSpec> for MotionWire {
    fn from(motion: MotionSpec) -> MotionWire {
        let delay = |seconds: f64| (seconds != 0.0).then_some(seconds);
        match motion {
            MotionSpec::Inherit => MotionWire::new("inherit"),
            MotionSpec::Cut => MotionWire::new("cut"),
            MotionSpec::DelayedCut { delay } => MotionWire { delay: Some(delay), ..MotionWire::new("cut") },
            MotionSpec::Spring { duration, bounce, delay: seconds } => MotionWire {
                duration: Some(duration),
                bounce: Some(bounce),
                delay: delay(seconds),
                ..MotionWire::new("spring")
            },
            MotionSpec::Curve { curve, duration, delay: seconds } => MotionWire {
                curve: Some(curve),
                duration: Some(duration),
                delay: delay(seconds),
                ..MotionWire::new("curve")
            },
            MotionSpec::CurveInheritingDuration { curve, delay: seconds } => {
                MotionWire { curve: Some(curve), delay: delay(seconds), ..MotionWire::new("curve") }
            }
            MotionSpec::Fluid { field, duration, delay: seconds } => MotionWire {
                field: Some(field),
                duration: Some(duration),
                delay: delay(seconds),
                ..MotionWire::new("fluid")
            },
            MotionSpec::FluidInheritingDuration { field, delay: seconds } => {
                MotionWire { field: Some(field), delay: delay(seconds), ..MotionWire::new("fluid") }
            }
            MotionSpec::Path { path_id, spread, stagger, duration, delay } => MotionWire {
                path_id: Some(path_id),
                spread,
                stagger,
                duration,
                delay,
                ..MotionWire::new("path")
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TransitionSlots {
    #[serde(default, skip_serializing_if = "is_default")]
    pub enter: MotionSpec,
    #[serde(default, skip_serializing_if = "is_default")]
    pub change: MotionSpec,
    #[serde(default, skip_serializing_if = "is_default")]
    pub exit: MotionSpec,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub motion: MotionSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interruptible: Option<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    /// An authored `skin.json` may leave it out; empty then.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, String>,
    /// How its values move in when the skin switches to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<TransitionSlots>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PassStage {
    Prepare,
    Bake,
    #[default]
    Live,
}

/// Authoring pass kinds (7 kinds) — `Skin` and `Ml` are flattened at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PassKind {
    Wgsl,
    Metal,
    Brushwork,
    Overlay,
    Skin,
    Ml,
    WebFrame,
}

/// Minimal runtime pass kinds executed by Web, Apple, and Android Players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimePassKind {
    Shader,
    Brushwork,
    Overlay,
    WebFrame,
}

impl PassKind {
    /// Maps an authoring pass kind to its compiled player runtime kind,
    /// returning `None` for compile-time-only passes (`Skin`, `Ml`).
    pub fn runtime_kind(self) -> Option<RuntimePassKind> {
        match self {
            Self::Wgsl | Self::Metal => Some(RuntimePassKind::Shader),
            Self::Brushwork => Some(RuntimePassKind::Brushwork),
            Self::Overlay => Some(RuntimePassKind::Overlay),
            Self::WebFrame => Some(RuntimePassKind::WebFrame),
            Self::Skin | Self::Ml => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorSpace {
    Srgb,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FeedbackResize {
    #[default]
    Clear,
    Resample,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PassOutput {
    /// `out` when an authored `skin.json` leaves it out.
    #[serde(default = "default_output_id", skip_serializing_if = "is_default_output_id")]
    pub id: String,
    #[serde(default = "default_format", skip_serializing_if = "is_default_format")]
    pub format: String,
    #[serde(default = "default_scale", skip_serializing_if = "is_default_scale")]
    pub scale: f32,
    /// Where this crate's look and module decoders say a pass's colour space; an authored skin says
    /// it on the pass ([`Pass::color_space`]).
    #[serde(default, alias = "color_space", skip_serializing_if = "Option::is_none")]
    pub color_space: Option<ColorSpace>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_output_id() -> String {
    "out".to_string()
}

fn is_default_output_id(id: &str) -> bool {
    id == "out"
}

fn default_format() -> String {
    "rgba8_unorm".to_string()
}

fn is_default_format(format: &str) -> bool {
    format == "rgba8_unorm"
}

fn default_scale() -> f32 {
    1.0
}

fn is_default_scale(scale: &f32) -> bool {
    (*scale - 1.0).abs() < f32::EPSILON
}

/// Whether a value is its type's default, which the canonical form doesn't write.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pass {
    pub id: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub stage: PassStage,
    pub kind: PassKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
    /// An `ml` pass's step: `foreground-cutout`, `depth-map`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub feedback: bool,
    #[serde(default, alias = "on_resize", skip_serializing_if = "is_default")]
    pub on_resize: FeedbackResize,
    #[serde(default, alias = "warmup_frames", skip_serializing_if = "is_default")]
    pub warmup_frames: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<PassOutput>,
    /// `None`: from the output format (`srgb` for `rgba8_unorm`, `linear` for `rgba16_float`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_space: Option<ColorSpace>,
    /// A `skin` pass's sub-skin: another `.dotwork` or skin folder.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// A `skin` pass's slots, each filled from `"pass.port"` or a slot id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, String>,
    /// A `skin` pass's roles, bound to the outer skin's: `"$root.ink"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub roles: BTreeMap<String, String>,
    /// The sub-skin params promoted into this skin's interface; every other one is pinned.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub expose: BTreeMap<String, Expose>,
    /// Sub-skin param values held fixed.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub pin: Map<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// How a sub-skin param is promoted: `"finish.grain"`, or `{ "as": "printShift", "sweet": [0, 2.5] }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Expose {
    Id(String),
    As(ExposeAs),
}

impl Expose {
    /// The id it has in the outer skin's interface.
    pub fn id(&self) -> &str {
        match self {
            Expose::Id(id) => id,
            Expose::As(promoted) => &promoted.name,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExposeAs {
    #[serde(rename = "as")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweet: Option<Vec<Value>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A connection in the DAG: from `"pass.port"` or a slot id, to `"pass.port"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Canonical `dotwork.skin/v1` IR.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    #[serde(default = "default_format_id")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(default, alias = "runtime_class")]
    pub runtime_class: RuntimeClass,
    #[serde(default, skip_serializing_if = "is_default")]
    pub temporal: TemporalMode,
    #[serde(default, alias = "mix_space", skip_serializing_if = "is_default")]
    pub mix_space: ColorMixSpace,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<Capability>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sizes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<Slot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<Signal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<State>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<Transition>,
    /// The last step of motion resolution: a phase nothing else sets uses its own slot here, else
    /// `change`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_transitions: Option<TransitionSlots>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<Pass>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// The keys this IR doesn't type (an authored skin's `"extra"` object among them).
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_format_id() -> String {
    "dotwork.skin".to_string()
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub code: &'static str,
    pub message: String,
}

impl Skin {
    /// Edge decoder: parses `dotwork.skin/v1`, legacy LayerThing `look.json`,
    /// or Dotwork `render-module/v2` (`module.json`) into the single canonical `Skin` IR.
    pub fn from_json_str(raw: &str) -> Result<Self, serde_json::Error> {
        Self::from_value(serde_json::from_str(raw)?)
    }

    /// [`Skin::from_json_str`] over parsed JSON. A `dotwork.skin/v1` value has its `public` and
    /// `runtimeClass` defaults settled (see the module notes) before it is read.
    pub fn from_value(mut v: Value) -> Result<Self, serde_json::Error> {
        if v.get("format").and_then(Value::as_str) == Some("layerthing.look") {
            return decode_layerthing_look(&v);
        }
        if v.get("schema").and_then(Value::as_str) == Some("render-module/v2") {
            return decode_render_module_v2(&v);
        }
        settle_authored_defaults(&mut v);
        serde_json::from_value(v)
    }

    /// Validates parameter step alignment, duplicate IDs, and pass sanity.
    pub fn validate(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let mut seen_params = std::collections::BTreeSet::new();
        for p in &self.params {
            if !seen_params.insert(&p.id) {
                issues.push(ValidationIssue {
                    code: "duplicate-param",
                    message: format!("Duplicate param id '{}'", p.id),
                });
            }
            if p.param_type == ParamType::Number {
                if let (Some(def), Some(step)) = (p.default.as_f64(), p.step) {
                    if step > 0.0 {
                        let snapped = clamp_number(def, p.min, p.max, Some(step), p.wrap);
                        if (snapped - def).abs() > 1e-9 {
                            issues.push(ValidationIssue {
                                code: "default-off-step",
                                message: format!(
                                    "Param '{}' default {} is not aligned with step {} (snaps to {})",
                                    p.id, def, step, snapped
                                ),
                            });
                        }
                    }
                }
            }
        }
        issues
    }
}

/// An authored skin's `public` (unset: not hidden) and `runtimeClass` (unset: what the passes need),
/// written in so the typed fields carry what the format means.
fn settle_authored_defaults(v: &mut Value) {
    let Some(fields) = v.as_object_mut() else {
        return;
    };
    if let Some(Value::Array(params)) = fields.get_mut("params") {
        params.iter_mut().filter_map(Value::as_object_mut).for_each(settle_public);
    }
    let unset = |key: &str| fields.get(key).filter(|value| !value.is_null()).is_none();
    if unset("runtimeClass") && unset("runtime_class") {
        let class = {
            let kinds: Vec<&str> = fields
                .get("passes")
                .and_then(Value::as_array)
                .map(|passes| {
                    passes
                        .iter()
                        .filter_map(|pass| pass.get("kind").and_then(Value::as_str))
                        .collect()
                })
                .unwrap_or_default();
            if kinds.contains(&"web-frame") {
                "web-frame"
            } else if kinds.contains(&"brushwork") {
                "brushwork"
            } else {
                "sandboxed-gpu"
            }
        };
        fields.insert("runtimeClass".to_string(), Value::from(class));
    }
}

/// A param's unset `public`: public unless it is hidden.
fn settle_public(param: &mut Map<String, Value>) {
    if param.get("public").filter(|public| !public.is_null()).is_none() {
        let hidden = param.get("hidden").and_then(Value::as_bool) == Some(true);
        param.insert("public".to_string(), Value::Bool(!hidden));
    }
}

/// A look's dial or a module's param as a [`Param`] of `dotwork.skin/v1`: its `public` settled, and
/// the keys a skin's param doesn't declare (a module's `press`, ...) under its `extra` object, where
/// the format keeps them; `help` stays a key of its own.
fn legacy_param(raw: &Value) -> Result<Param, serde_json::Error> {
    let mut raw = raw.clone();
    if let Some(fields) = raw.as_object_mut() {
        settle_public(fields);
    }
    let mut param: Param = serde_json::from_value(raw)?;
    let loose: Vec<String> = param
        .extra
        .keys()
        .filter(|key| !matches!(key.as_str(), "help" | "extra"))
        .cloned()
        .collect();
    if !loose.is_empty() {
        let mut nested = match param.extra.remove("extra") {
            Some(Value::Object(nested)) => nested,
            Some(other) => [("extra".to_string(), other)].into_iter().collect(),
            None => Map::new(),
        };
        for key in loose {
            if let Some(value) = param.extra.remove(&key) {
                nested.entry(key).or_insert(value);
            }
        }
        param.extra.insert("extra".to_string(), Value::Object(nested));
    }
    Ok(param)
}

/// A pass with only its id and kind.
fn bare_pass(id: &str, kind: PassKind) -> Pass {
    Pass {
        id: id.to_string(),
        stage: PassStage::Live,
        kind,
        entry: None,
        uses: Vec::new(),
        op: None,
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
    }
}

/// The `main.out` output the edge decoders give a look or module, drawn in sRGB: the colour space is
/// the pass's (`colorSpace` on the pass, as `dotwork.skin/v1` writes it), not the output's.
fn srgb_output(pass: &mut Pass) {
    pass.output = Some(PassOutput {
        id: "out".to_string(),
        format: "rgba8_unorm".to_string(),
        scale: 1.0,
        color_space: None,
        extra: Map::new(),
    });
    pass.color_space = Some(ColorSpace::Srgb);
}

fn decode_layerthing_look(v: &Value) -> Result<Skin, serde_json::Error> {
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Untitled")
        .to_string();
    let id = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();

    let outputs = v
        .get("outputs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut passes = Vec::new();
    let mut temporal = TemporalMode::OnDemand;
    let mut capabilities = Vec::new();
    let mut runtime_class = RuntimeClass::SandboxedGpu;

    if let Some(first) = outputs.first() {
        let kind_str = first.get("kind").and_then(Value::as_str).unwrap_or("web");
        let entry = first
            .get("entry")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let uses = first
            .get("spices")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if first.get("continuous").and_then(Value::as_bool) == Some(true) {
            temporal = TemporalMode::Continuous;
        }
        // A metal pass is its own record of metal: `dotwork.skin/v1` capabilities name only wgsl,
        // brushwork-gpu, brushwork-js and web-frame (`metal-legacy` still reads, but isn't written).
        let kind = if kind_str == "metal" {
            PassKind::Metal
        } else {
            runtime_class = RuntimeClass::WebFrame;
            capabilities.push(Capability::WebFrame);
            PassKind::WebFrame
        };
        let mut pass = bare_pass("main", kind);
        pass.entry = entry;
        pass.uses = uses;
        srgb_output(&mut pass);
        passes.push(pass);
    }

    let params: Vec<Param> = v
        .get("dials")
        .and_then(Value::as_array)
        .map(|dials| dials.iter().map(legacy_param).collect::<Result<_, _>>())
        .transpose()?
        .unwrap_or_default();

    let signals = v
        .get("inputs")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|inp| {
                    let id = inp.get("id")?.as_str()?.to_string();
                    let kind = match inp.get("kind").and_then(Value::as_str) {
                        Some("trigger") => SignalKind::Cue,
                        _ => SignalKind::Driver,
                    };
                    Some(Signal {
                        id,
                        label: inp.get("label").and_then(Value::as_str).map(ToString::to_string),
                        kind,
                        value_type: None,
                        min: inp.get("min").and_then(Value::as_f64),
                        max: inp.get("max").and_then(Value::as_f64),
                        options: None,
                        extra: Map::new(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let layers = v
        .get("layers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|l| {
                    Some(Layer {
                        id: l.get("id")?.as_str()?.to_string(),
                        label: None,
                        owns: l
                            .get("dials")
                            .and_then(Value::as_array)
                            .map(|d| {
                                d.iter()
                                    .filter_map(Value::as_str)
                                    .map(ToString::to_string)
                                    .collect()
                            })
                            .unwrap_or_default(),
                        initial: l
                            .get("initial")
                            .and_then(Value::as_str)
                            .map(ToString::to_string),
                        blend: None,
                        extra: Map::new(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let states: Vec<State> = v
        .get("states")
        .cloned()
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();

    Ok(Skin {
        format: "dotwork.skin".to_string(),
        version: 1,
        id,
        name,
        about: v.get("about").and_then(Value::as_str).map(ToString::to_string),
        runtime_class,
        temporal,
        mix_space: ColorMixSpace::Srgb, // Legacy look.json preserves sRGB mixing parity
        capabilities,
        sizes: v
            .get("sizes")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        slots: Vec::new(),
        params,
        signals,
        layers,
        states,
        transitions: Vec::new(),
        default_transitions: None,
        scenes: Vec::new(),
        passes,
        edges: Vec::new(),
        output: Some("main.out".to_string()),
        extra: Map::new(),
    })
}

fn decode_render_module_v2(v: &Value) -> Result<Skin, serde_json::Error> {
    let id = v
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("module")
        .to_string();
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_string();
    let temporal = match v.get("temporal").and_then(Value::as_str) {
        Some("continuous") => TemporalMode::Continuous,
        _ => TemporalMode::OnDemand,
    };

    let mut params = Vec::new();
    if let Some(arr) = v.get("params").and_then(Value::as_array) {
        for raw in arr {
            let mut p = legacy_param(raw)?;
            if p.sweet.is_none() {
                if let Some(press) = raw.get("press") {
                    if let (Some(lo), Some(hi)) = (press.get("min"), press.get("max")) {
                        p.sweet = Some(vec![lo.clone(), hi.clone()]);
                    } else if let Some(colors) = press.get("colors").and_then(Value::as_array) {
                        p.sweet = Some(colors.clone());
                    }
                }
            }
            params.push(p);
        }
    }

    let mut scenes = Vec::new();
    if let Some(obj) = v.get("presets").and_then(Value::as_object) {
        for (pid, pval) in obj {
            let label = pval
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or(pid)
                .to_string();
            let pmap: BTreeMap<String, Value> = pval
                .get("values")
                .cloned()
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or_default();
            scenes.push(Scene {
                id: pid.clone(),
                label,
                params: pmap,
                states: BTreeMap::new(),
                transition: None,
                extra: Map::new(),
            });
        }
    }

    let passes = v
        .get("targets")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .map(|t| {
            let mut pass = bare_pass("main", PassKind::Wgsl);
            pass.entry = t.get("entry").and_then(Value::as_str).map(ToString::to_string);
            pass.uses = t
                .get("libs")
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .filter_map(Value::as_str)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();
            srgb_output(&mut pass);
            vec![pass]
        })
        .unwrap_or_default();

    Ok(Skin {
        format: "dotwork.skin".to_string(),
        version: 1,
        id,
        name,
        about: v
            .get("description")
            .and_then(Value::as_str)
            .map(ToString::to_string),
        runtime_class: RuntimeClass::SandboxedGpu,
        temporal,
        mix_space: ColorMixSpace::Oklab,
        capabilities: vec![Capability::Wgsl],
        sizes: Vec::new(),
        slots: Vec::new(),
        params,
        signals: Vec::new(),
        layers: Vec::new(),
        states: Vec::new(),
        transitions: Vec::new(),
        default_transitions: None,
        scenes,
        passes,
        edges: Vec::new(),
        output: Some("main.out".to_string()),
        extra: Map::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn runtime_pass_flattening_hides_compile_time_passes() {
        assert_eq!(PassKind::Wgsl.runtime_kind(), Some(RuntimePassKind::Shader));
        assert_eq!(PassKind::Metal.runtime_kind(), Some(RuntimePassKind::Shader));
        assert_eq!(
            PassKind::Brushwork.runtime_kind(),
            Some(RuntimePassKind::Brushwork)
        );
        assert_eq!(
            PassKind::Overlay.runtime_kind(),
            Some(RuntimePassKind::Overlay)
        );
        assert_eq!(
            PassKind::WebFrame.runtime_kind(),
            Some(RuntimePassKind::WebFrame)
        );
        assert_eq!(PassKind::Skin.runtime_kind(), None);
        assert_eq!(PassKind::Ml.runtime_kind(), None);
    }

    #[test]
    fn validator_catches_default_off_step_like_currents_module_json() {
        let json = r#"{
            "schema": "render-module/v2",
            "id": "currents-wgsl",
            "name": "Currents",
            "temporal": "continuous",
            "targets": [{ "backend": "wgsl", "entry": "shader.wgsl", "libs": ["lt::hash"] }],
            "params": [
                { "id": "ballY", "type": "number", "min": 0.1, "max": 0.9, "step": 0.005, "default": 0.672 }
            ],
            "presets": {
                "cyan-wake": { "label": "Cyan Wake", "values": { "ballY": 0.67 } }
            }
        }"#;
        let skin = Skin::from_json_str(json).expect("module.json should decode");
        assert_eq!(skin.temporal, TemporalMode::Continuous);
        assert_eq!(skin.scenes.len(), 1);
        let issues = skin.validate();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "default-off-step");
    }

    #[test]
    fn layerthing_look_decodes_to_canonical_skin() {
        let json = r#"{
            "format": "layerthing.look",
            "version": 1,
            "name": "Specks",
            "outputs": [{ "kind": "metal", "entry": "outputs/metal/look.metal", "continuous": true }],
            "dials": [{ "id": "count", "type": "number", "min": 1, "max": 100, "step": 1, "default": 42 }]
        }"#;
        let skin = Skin::from_json_str(json).expect("look.json should decode");
        assert_eq!(skin.temporal, TemporalMode::Continuous);
        assert_eq!(skin.mix_space, ColorMixSpace::Srgb);
        assert_eq!(skin.passes[0].kind, PassKind::Metal);
        assert!(skin.capabilities.is_empty(), "the metal pass says metal; no capability token for it");
        assert!(skin.params[0].public, "a dial that isn't hidden is public");
        assert!(skin.validate().is_empty());
        // Drawn in sRGB: the colour space is the pass's, where dotwork.skin/v1 writes it.
        assert_eq!(skin.passes[0].color_space, Some(ColorSpace::Srgb));
        let written = serde_json::to_value(&skin).expect("writes");
        assert_eq!(written["passes"][0]["colorSpace"], json!("srgb"));
        assert_eq!(written["passes"][0]["output"], json!({}), "main.out in rgba8_unorm at scale 1, nothing else");
    }

    #[test]
    fn an_authored_skin_json_reads_with_its_camel_case_keys() {
        let json = r#"{
            "format": "dotwork.skin",
            "version": 1,
            "id": "trails",
            "name": "Trails",
            "runtimeClass": "sandboxed-gpu",
            "mixSpace": "srgb",
            "scenes": [{ "id": "calm", "params": {} }],
            "passes": [
                {
                    "id": "sim",
                    "kind": "wgsl",
                    "entry": "sim.wgsl",
                    "feedback": true,
                    "onResize": "resample",
                    "warmupFrames": 120,
                    "output": { "id": "state", "format": "rgba16_float", "scale": 0.5 }
                },
                { "id": "show", "kind": "wgsl", "entry": "show.wgsl", "colorSpace": "linear" }
            ],
            "edges": [{ "from": "sim.state", "to": "show.field" }],
            "defaultTransitions": { "change": { "kind": "cut" } },
            "output": "show.out",
            "extra": { "note": "kept" }
        }"#;
        let skin = Skin::from_json_str(json).expect("skin.json should decode");
        assert_eq!(skin.runtime_class, RuntimeClass::SandboxedGpu);
        assert_eq!(skin.mix_space, ColorMixSpace::Srgb);
        assert_eq!(skin.scenes[0].label, "");
        let sim = &skin.passes[0];
        assert_eq!(sim.on_resize, FeedbackResize::Resample);
        assert_eq!(sim.warmup_frames, 120);
        let output = sim.output.as_ref().expect("output");
        assert_eq!(output.id, "state");
        assert_eq!(output.scale, 0.5);
        assert_eq!(skin.passes[1].color_space, Some(ColorSpace::Linear));
        assert_eq!(skin.passes[1].output, None);
        assert_eq!(skin.edges.len(), 1);
        assert_eq!((skin.edges[0].from.as_str(), skin.edges[0].to.as_str()), ("sim.state", "show.field"));
        assert_eq!(skin.default_transitions.as_ref().map(|slots| &slots.change), Some(&MotionSpec::Cut));
        // What the IR doesn't type stays, for writing back; what it types doesn't.
        assert_eq!(skin.extra.get("extra"), Some(&json!({ "note": "kept" })));
        assert_eq!(skin.extra.len(), 1);
    }

    /// A sub-skin composition: an ml prepare pass, a brushwork bake, a live brushwork pass, an overlay
    /// and a `skin` pass with slots, roles, exposed and pinned params.
    fn composed() -> Value {
        json!({
            "format": "dotwork.skin",
            "version": 1,
            "id": "doodle-riso",
            "name": "Doodle Riso",
            "capabilities": ["brushwork-gpu"],
            "slots": [
                { "id": "doodle", "kind": "image", "required": true, "accepts": ["sketch"] },
                { "id": "headline", "kind": "text", "default": "CURRENTS", "maxChars": 48, "live": true }
            ],
            "params": [
                { "id": "ink", "type": "color", "role": "ink", "default": "#1d3fbb" },
                { "id": "density", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.5, "cost": "bake", "hidden": true }
            ],
            "signals": [{ "id": "scroll", "kind": "driver", "type": "number", "min": 0, "max": 1 }],
            "layers": [
                {
                    "id": "page",
                    "label": "Page",
                    "owns": ["density"],
                    "blend": { "input": "scroll", "stops": [{ "at": 0, "state": "flat" }, { "at": 1, "state": "deep" }] }
                }
            ],
            "states": [
                { "id": "flat", "label": "Flat", "layer": "page", "values": { "density": 0.2 } },
                { "id": "deep", "layer": "page", "values": { "density": 0.8 } }
            ],
            "transitions": [
                { "from": "*", "to": "deep", "layer": "page", "motion": { "kind": "path", "pathId": "swoop", "stagger": 0.1 }, "interruptible": false }
            ],
            "scenes": [
                { "id": "proof", "label": "Proof", "params": { "ink": "#000000" }, "transition": { "enter": { "kind": "spring", "duration": 0.8, "bounce": 0.2 } } }
            ],
            "passes": [
                { "id": "cutout", "stage": "prepare", "kind": "ml", "op": "foreground-cutout" },
                { "id": "paint-bake", "stage": "bake", "kind": "brushwork" },
                { "id": "paint", "kind": "brushwork", "output": { "format": "rgba16_float" } },
                { "id": "title", "kind": "overlay", "extra": { "font": "Inter" } },
                {
                    "id": "finish",
                    "kind": "skin",
                    "ref": "skins/riso-print",
                    "slots": { "source": "paint.out", "overlay": "title.out" },
                    "roles": { "ink": "$root.ink" },
                    "expose": { "grain": "finish.grain", "misregister": { "as": "printShift", "sweet": [0, 2.5] } },
                    "pin": { "halftoneMode": "round" }
                }
            ],
            "edges": [
                { "from": "doodle", "to": "cutout.source" },
                { "from": "cutout.out", "to": "paint-bake.mask" },
                { "from": "paint-bake.out", "to": "paint.dots" },
                { "from": "headline", "to": "title.text" }
            ],
            "output": "finish.out"
        })
    }

    #[test]
    fn a_composed_skin_types_its_dag_and_settles_its_defaults() {
        let skin = Skin::from_value(composed()).expect("the composition reads");
        assert_eq!(skin.runtime_class, RuntimeClass::Brushwork, "a brushwork pass and no runtimeClass");
        assert!(skin.params[0].public, "not hidden, so public");
        assert!(!skin.params[1].public, "hidden, so not public");
        assert_eq!(skin.params[1].cost, ParamCost::Bake);
        assert_eq!(skin.slots[0].accepts, Some(vec!["sketch".to_string()]));
        assert_eq!(skin.slots[1].max_chars, Some(48));
        assert_eq!(skin.signals[0].value_type, Some(ParamType::Number));
        let blend = skin.layers[0].blend.as_ref().expect("blend");
        assert_eq!((blend.input.as_str(), blend.stops[1].state.as_str()), ("scroll", "deep"));
        assert_eq!(skin.states[0].label.as_deref(), Some("Flat"));
        let transition = &skin.transitions[0];
        assert_eq!(transition.interruptible, Some(false));
        assert!(matches!(&transition.motion, MotionSpec::Path { path_id, stagger: Some(_), .. } if path_id == "swoop"));
        let enter = skin.scenes[0].transition.as_ref().map(|slots| &slots.enter);
        assert_eq!(enter, Some(&MotionSpec::Spring { duration: 0.8, bounce: 0.2, delay: 0.0 }));

        assert_eq!(skin.passes[0].op.as_deref(), Some("foreground-cutout"));
        assert_eq!(skin.passes[3].extra.get("extra"), Some(&json!({ "font": "Inter" })));
        let finish = &skin.passes[4];
        assert_eq!(finish.reference.as_deref(), Some("skins/riso-print"));
        assert_eq!(finish.slots.get("overlay").map(String::as_str), Some("title.out"));
        assert_eq!(finish.roles.get("ink").map(String::as_str), Some("$root.ink"));
        assert_eq!(finish.expose.get("grain").map(Expose::id), Some("finish.grain"));
        assert_eq!(finish.expose.get("misregister").map(Expose::id), Some("printShift"));
        assert_eq!(finish.pin.get("halftoneMode"), Some(&json!("round")));
        assert!(finish.extra.is_empty());
        assert_eq!(skin.edges.len(), 4);
        assert!(skin.extra.is_empty());
    }

    #[test]
    fn a_skin_writes_back_canonically_and_reads_as_itself() {
        let skin = Skin::from_value(composed()).expect("the composition reads");
        let written = serde_json::to_value(&skin).expect("writes");
        assert_eq!(written["runtimeClass"], json!("brushwork"));
        assert_eq!(written["slots"][1]["maxChars"], json!(48));
        assert_eq!(written["passes"][4]["ref"], json!("skins/riso-print"));
        assert_eq!(written["passes"][2]["output"], json!({ "format": "rgba16_float" }));
        assert!(written["passes"][4].get("stage").is_none(), "a live pass doesn't say so");
        assert!(written["passes"][4].get("feedback").is_none());
        assert_eq!(written["passes"][3]["extra"], json!({ "font": "Inter" }));
        assert_eq!(written["transitions"][0]["motion"]["pathId"], json!("swoop"));
        assert_eq!(Skin::from_value(written).expect("reads back"), skin);

        // What this crate wrote before (snake_case) still reads.
        let older = json!({
            "id": "trails",
            "name": "Trails",
            "runtime_class": "sandboxed-gpu",
            "mix_space": "srgb",
            "passes": [{ "id": "sim", "kind": "wgsl", "on_resize": "resample", "warmup_frames": 60, "feedback": true }]
        });
        let older = Skin::from_value(older).expect("snake_case reads");
        assert_eq!(older.mix_space, ColorMixSpace::Srgb);
        assert_eq!(older.passes[0].warmup_frames, 60);
        assert!(older.extra.is_empty());
    }

    /// A layer whose motions take their parent's duration, a delayed cut, and params with help, an
    /// `extra` object and an author's own key.
    fn inheriting() -> Value {
        json!({
            "format": "dotwork.skin",
            "version": 1,
            "id": "tide",
            "name": "Tide",
            "params": [
                {
                    "id": "level",
                    "type": "number",
                    "min": 0,
                    "max": 1,
                    "default": 0.5,
                    "help": "How high the water stands.",
                    "extra": { "press": { "policy": "sweet_range", "min": 0.2, "max": 0.8 } },
                    "x-studio": { "pinned": true }
                },
                { "id": "foam", "type": "color", "default": "#ffffff" }
            ],
            "layers": [{ "id": "sea", "owns": ["level"], "initial": "low" }],
            "states": [
                { "id": "low", "layer": "sea", "values": { "level": 0.2 } },
                { "id": "high", "layer": "sea", "values": { "level": 0.8 } }
            ],
            "transitions": [
                { "from": "low", "to": "high", "layer": "sea", "motion": { "kind": "curve", "curve": "easeOut", "delay": 0.1 } },
                { "from": "high", "to": "low", "layer": "sea", "motion": { "kind": "cut", "delay": 0.4 } },
                { "from": "*", "to": "low", "layer": "sea", "motion": { "kind": "fluid", "field": "tide" } }
            ],
            "defaultTransitions": {
                "change": { "kind": "spring", "duration": 1.2, "bounce": 0.1 },
                "exit": { "kind": "curve", "duration": 0.3 }
            },
            "passes": [{ "id": "main", "kind": "wgsl", "entry": "tide.wgsl" }]
        })
    }

    #[test]
    fn inherited_durations_a_delayed_cut_and_param_extras_survive_a_round_trip() {
        let skin = Skin::from_value(inheriting()).expect("reads");
        let motions: Vec<&MotionSpec> = skin.transitions.iter().map(|transition| &transition.motion).collect();
        assert_eq!(
            motions,
            [
                &MotionSpec::CurveInheritingDuration { curve: "easeOut".to_string(), delay: 0.1 },
                &MotionSpec::DelayedCut { delay: 0.4 },
                &MotionSpec::FluidInheritingDuration { field: "tide".to_string(), delay: 0.0 },
            ]
        );
        let defaults = skin.default_transitions.as_ref().expect("defaults");
        assert_eq!(defaults.change, MotionSpec::Spring { duration: 1.2, bounce: 0.1, delay: 0.0 });
        assert_eq!(
            defaults.exit,
            MotionSpec::Curve { curve: "linear".to_string(), duration: 0.3, delay: 0.0 }
        );
        let level = &skin.params[0].extra;
        assert_eq!(level["help"], json!("How high the water stands."));
        assert_eq!(level["extra"]["press"]["policy"], json!("sweet_range"));
        assert_eq!(level["x-studio"], json!({ "pinned": true }));
        assert_eq!(level.len(), 3, "the keys a param types aren't in its extra");
        assert!(skin.params[1].extra.is_empty());

        let written = serde_json::to_value(&skin).expect("writes");
        assert_eq!(written["transitions"][0]["motion"], json!({ "kind": "curve", "curve": "easeOut", "delay": 0.1 }));
        assert_eq!(written["transitions"][1]["motion"], json!({ "kind": "cut", "delay": 0.4 }));
        assert_eq!(written["transitions"][2]["motion"], json!({ "kind": "fluid", "field": "tide" }));
        assert_eq!(written["params"][0]["help"], json!("How high the water stands."));
        assert_eq!(written["params"][0]["x-studio"], json!({ "pinned": true }));
        assert_eq!(Skin::from_value(written).expect("reads back"), skin);

        // A motion keeps to its kind's fields, and a kind needs its own.
        let refused = |motion: Value| serde_json::from_value::<MotionSpec>(motion).expect_err("refused").to_string();
        assert!(refused(json!({ "kind": "cut", "duration": 1 })).contains("a cut motion has no \"duration\""));
        assert!(refused(json!({ "kind": "spring", "bounce": 0.2 })).contains("a spring motion needs \"duration\""));
        assert!(refused(json!({ "kind": "wobble" })).contains("motion kind \"wobble\""));
    }
}
