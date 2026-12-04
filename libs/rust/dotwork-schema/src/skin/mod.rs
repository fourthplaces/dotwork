//! `dotwork.skin/v1`: the canonical skin IR (docs/skin-dsl-and-springs.md, sections 2, 4, 5.3 and 7).
//!
//! One typed value holds the six primitives: [`Slot`]s, [`Param`]s, [`Signal`]s, [`Layer`]s with their
//! [`State`]s and [`Transition`]s plus first-class [`Scene`]s, the [`Pass`] DAG ([`Edge`]s, sub-skin
//! bindings, feedback, formats and colour spaces) and [`TransitionSlots`] of [`MotionSpec`]s. The
//! crate-root [`crate::Skin`] is unrelated: it stays the `.dotwork` bundle's operational envelope.
//!
//! [`Skin::from_json`] reads an authored `skin.json` strictly: `format` must be `dotwork.skin`,
//! `version` at most this build's, and every key one the IR declares. Each object's `extra` holds what
//! an edge file (`look.json`, `module.json`) said that the IR doesn't type, so that file can be written
//! back; nothing here reads it. [`Skin::to_json`] writes a skin deterministically, and the text reads
//! back as the same skin. [`Skin::validate`] gives the problems that keep a skin from running and the
//! warnings worth fixing (section 2.3: a default or sweet bound off its step).
//!
//! Defaults are written nowhere; the accessors resolve them. A pass runs at the `live` stage and draws
//! its output `out` in `rgba8_unorm` at scale 1. Its `colorSpace` follows the format: `srgb` for
//! `rgba8_unorm`, `linear` for `rgba16_float`. A feedback pass resizes by `clear`. A skin mixes in
//! `oklab`. A skin with exactly one pass needs no `output`: that pass's output is the picture (the
//! single-pass shorthand of section 2.1).
//!
//! [`decode_skin`] reads a skin from any file it arrives as (`skin.json`, `look.json`, a module, a
//! board, a book); [`Skin::lower`] turns one into the `.dotwork` package skin, the canonical skin kept
//! under its `unknown.recipe` ([`RECIPE_KEY`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::bundle::{duplicates, in_cycles, quoted_list, RuntimeClass};
use crate::decode::{self, SchemaError};
use crate::json::{format_number, stable_number};
use crate::parse;

mod edge;
mod lower;

pub use edge::{decode_skin, MODULE_PASS};
pub use lower::{RECIPE_KEY, SHADERS_STAGE, TARGETS_KEY, TARGET_KEY};

pub const SKIN_FORMAT: &str = "dotwork.skin";
/// The newest skin version this build reads.
pub const SKIN_VERSION: i64 = 1;
pub const SKIN_FILE: &str = "skin.json";
/// Drivers every skin has without declaring them; blends, conditions and shaders may read them.
pub const AMBIENT_DRIVERS: [&str; 4] = ["aspect", "pointer.x", "pointer.y", "pointer.down"];
/// How a sub-skin pass binds one of its roles to the outer skin's: `"$root.ink"`.
pub const ROOT_ROLE_PREFIX: &str = "$root.";
/// The output a pass draws when it names none.
pub const DEFAULT_OUTPUT: &str = "out";
/// How far a number may sit from `min + k * step` and still be on its step (section 2.3).
pub const STEP_TOLERANCE: f64 = 1e-9;

open_enum! {
    /// Whether a skin needs a running clock: `on-demand` draws only when something changes (a module's
    /// `clockless`), `continuous` animates on its own.
    pub enum Temporal {
        OnDemand => "on-demand",
        Continuous => "continuous",
    }
}

open_enum! {
    /// What a player must be able to run (section 7, crack 1). A native player without it shows the
    /// poster and names what's missing.
    pub enum Capability {
        Wgsl => "wgsl",
        BrushworkGpu => "brushwork-gpu",
        BrushworkJs => "brushwork-js",
        WebFrame => "web-frame",
    }
}

open_enum! {
    /// The space colours mix in while they move between states and scenes (section 7, crack 3).
    pub enum MixSpace {
        Srgb => "srgb",
        Oklab => "oklab",
    }
}

open_enum! {
    /// The medium a slot takes.
    pub enum SlotKind {
        Image => "image",
        Mask => "mask",
        Text => "text",
        Video => "video",
        Data => "data",
        Surface => "surface",
    }
}

open_enum! {
    /// A param's type, and a driver signal's.
    pub enum ParamType {
        Number => "number",
        Color => "color",
        Bool => "bool",
        Choice => "choice",
        Seed => "seed",
        Vec2 => "vec2",
    }
}

open_enum! {
    /// The pipeline stage a change to a param has to re-run.
    pub enum Cost {
        Live => "live",
        Bake => "bake",
        Prepare => "prepare",
    }
}

open_enum! {
    /// A continuous value (`driver`: scroll, a slider) or a one-shot pulse (`cue`: tap, next).
    pub enum SignalKind {
        Cue => "cue",
        Driver => "driver",
    }
}

open_enum! {
    /// When a pass runs: `prepare` (AI/ML), then `bake` (CPU/GPU), then `live` (every frame).
    pub enum Stage {
        Prepare => "prepare",
        Bake => "bake",
        Live => "live",
    }
}

open_enum! {
    /// What a pass executes (section 4.2).
    pub enum PassKind {
        Wgsl => "wgsl",
        Metal => "metal",
        Brushwork => "brushwork",
        Overlay => "overlay",
        Ml => "ml",
        Skin => "skin",
        WebFrame => "web-frame",
    }
}

open_enum! {
    /// An intermediate texture format (section 4.3).
    pub enum TextureFormat {
        Rgba8Unorm => "rgba8_unorm",
        Rgba16Float => "rgba16_float",
    }
}

open_enum! {
    /// How a pass's pixels are encoded (section 7, crack 3).
    pub enum ColorSpace {
        Srgb => "srgb",
        Linear => "linear",
    }
}

open_enum! {
    /// What a feedback pass does with last frame when its size changes (section 7, crack 4).
    pub enum OnResize {
        Clear => "clear",
        Resample => "resample",
    }
}

open_enum! {
    /// The field a fluid motion blows with (section 5.3).
    pub enum FluidField {
        Starry => "starry",
        Vortices => "vortices",
        Tide => "tide",
        Trade => "trade",
        Gather => "gather",
        Still => "still",
        River => "river",
        Whirl => "whirl",
        Burst => "burst",
        Fade => "fade",
        Morph => "morph",
    }
}

impl Stage {
    /// Pipeline order: `prepare` 1, `bake` 2, `live` 3. `None` for a word this build doesn't know.
    pub fn rank(&self) -> Option<u8> {
        match self {
            Stage::Prepare => Some(1),
            Stage::Bake => Some(2),
            Stage::Live => Some(3),
            Stage::Other(_) => None,
        }
    }
}

/// A `skin.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Skin {
    pub format: String,
    pub version: i64,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// `None`: what the passes need ([`Skin::effective_runtime_class`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_class: Option<RuntimeClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporal: Option<Temporal>,
    /// Size preset ids, best first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizes: Option<Vec<String>>,
    /// What a player must run. `None`: not declared ([`Skin::needed_capabilities`] says what the
    /// passes need).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Vec<Capability>>,
    /// `None`: `oklab`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix_space: Option<MixSpace>,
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
    /// `change` (section 5.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_transitions: Option<TransitionSlots>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<Pass>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<Edge>,
    /// `"pass.port"`. `None` with one pass: that pass's output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// A medium input (stage 0): baked in the prepare and bake stages, or read live.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Slot {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub kind: SlotKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    /// What content suits it: `scene`, `portrait`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_chars: Option<u32>,
    /// Read every frame rather than baked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<bool>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// A tunable control (a LayerThing dial).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Param {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(rename = "type")]
    pub kind: ParamType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// A number that wraps modulo this span (an angle: 360), moving the shortest way round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    /// A value of the param's type, kept as written.
    pub default: Value,
    /// Where a roll lands: number `[low, high]`, colours, or options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweet: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// `None`: `live`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
    /// Exposed in the consumer's public interface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public: Option<bool>,
    /// A semantic theme role: `ink`, `paper`, `accent`, `chrome`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// An input from the world: a continuous `driver` or a one-shot `cue`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Signal {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub kind: SignalKind,
    /// A driver's value: number (the default), vec2, bool or choice. A cue has none.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub value_type: Option<ParamType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// A state machine that owns some params and runs alongside the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owns: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    /// Scrubbed by a driver instead of triggered: a pure function of the driver's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<Blend>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Blend {
    /// A driver signal, or an ambient driver ([`AMBIENT_DRIVERS`]).
    pub input: String,
    pub stops: Vec<BlendStop>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlendStop {
    pub at: f64,
    pub state: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// Stored values for some of a layer's params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct State {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub values: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Transition {
    /// A state id, or `"*"` for any state of the layer.
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// A condition on signals: `tap`, `scroll > 0.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// `None`: resolved from [`Skin::default_transitions`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<MotionSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interruptible: Option<bool>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// How something moves as it enters (absent before, present after), changes (present in both) or exits
/// (present before, absent after). An unset phase inherits.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransitionSlots {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter: Option<MotionSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<MotionSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<MotionSpec>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// One motion (section 5.3), written `{ "kind": "spring", "duration": 2.4, "bounce": 0 }`. A field a
/// kind doesn't have is refused. `delay` is seconds before it starts (0 when unset).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "MotionWire", into = "MotionWire")]
pub enum MotionSpec {
    Inherit,
    Cut { delay: Option<f64> },
    /// The analytic, velocity-carrying spring: perceptual `duration` (seconds) and `bounce` in
    /// (-1, 0.95] (0 when unset).
    Spring { duration: f64, bounce: Option<f64>, delay: Option<f64> },
    /// A timing curve as LayerThing writes it: `linear` (when unset), `easeIn`, `easeOut`,
    /// `easeInOut`, `cubic(x1, y1, x2, y2)`. `spring(bounce)` here is the legacy curve spring, not
    /// [`MotionSpec::Spring`].
    Curve { curve: Option<String>, duration: Option<f64>, delay: Option<f64> },
    /// `duration` unset: inherit the parent's.
    Fluid { field: FluidField, duration: Option<f64>, delay: Option<f64> },
    Path { path_id: String, spread: Option<f64>, stagger: Option<f64>, duration: Option<f64>, delay: Option<f64> },
}

/// A first-class scene: a named snapshot of params and layer states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scene {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Values over the skin's defaults; a param it doesn't mention goes back to its default.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub params: Map<String, Value>,
    /// The state of each named layer, by layer id; layers it doesn't name keep theirs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, String>,
    /// How its values move in when the skin switches to it (section 7, crack 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<TransitionSlots>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// One node of the executable DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pass {
    /// A word without dots: `"pass.port"` names its ports.
    pub id: String,
    /// `None`: `live`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    pub kind: PassKind,
    /// The file it runs (a shader, a legacy look's page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// Shader modules: `lt::noise`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<Vec<String>>,
    /// An ml pass's step: `foreground-cutout`, `depth-map`, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<PassOutput>,
    /// `None`: from the output format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_space: Option<ColorSpace>,
    /// Double-buffered: last frame is bound as `prev`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_resize: Option<OnResize>,
    /// Frames stepped at dt = 1/60 before an offline render or poster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warmup_frames: Option<u32>,
    /// A skin pass's sub-skin: another `.dotwork` or skin folder.
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// A skin pass's slots, filled from `"pass.port"` or a slot id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, String>,
    /// A skin pass's roles, bound to the outer skin's: `"$root.ink"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub roles: BTreeMap<String, String>,
    /// The sub-skin params promoted into this skin's interface; every other one is pinned.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub expose: BTreeMap<String, Expose>,
    /// Sub-skin param values held fixed.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub pin: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PassOutput {
    /// `None`: `out`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// `None`: `rgba8_unorm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<TextureFormat>,
    /// 1, 0.5 or 0.25. `None`: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// How a sub-skin param is promoted: `"finish.grain"`, or `{ "as": "printShift", "sweet": [0, 2.5] }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Expose {
    Id(String),
    As(ExposeAs),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExposeAs {
    #[serde(rename = "as")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweet: Option<Vec<Value>>,
}

/// A connection in the DAG: from `"pass.port"` or a slot id, to `"pass.port"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// What [`Skin::validate`] found. `problems` keep the skin from running as written; `warnings` don't.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Validation {
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

impl Validation {
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// `"paint.out"` → `("paint", "out")`; `None` unless both sides are non-empty.
pub fn split_port(text: &str) -> Option<(&str, &str)> {
    let (pass, port) = text.split_once('.')?;
    (!pass.is_empty() && !port.is_empty()).then_some((pass, port))
}

impl Skin {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Skin {
        Skin {
            format: SKIN_FORMAT.to_string(),
            version: SKIN_VERSION,
            id: id.into(),
            name: name.into(),
            about: None,
            runtime_class: None,
            temporal: None,
            sizes: None,
            capabilities: None,
            mix_space: None,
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
        }
    }

    /// Reads an authored `skin.json` strictly (see the module notes).
    pub fn from_json(text: &str) -> Result<Skin, SchemaError> {
        Skin::from_value(decode::parse(text)?)
    }

    pub fn from_value(value: Value) -> Result<Skin, SchemaError> {
        match value.get("format") {
            Some(Value::String(format)) if format == SKIN_FORMAT => {}
            Some(other) => {
                return Err(SchemaError::Invalid(format!(
                    "A skin's format is \"{SKIN_FORMAT}\"; this file says {other}."
                )))
            }
            None => {
                return Err(SchemaError::Invalid(format!(
                    "A skin says \"format\": \"{SKIN_FORMAT}\"; this file doesn't say a format."
                )))
            }
        }
        match value.get("version").and_then(Value::as_i64) {
            Some(SKIN_VERSION) => {}
            Some(version) if version > SKIN_VERSION => {
                return Err(SchemaError::Invalid(format!(
                    "This skin was written by a newer Dotwork (skin version {version}). This build reads version {SKIN_VERSION}."
                )))
            }
            _ => {
                let said = value.get("version").map_or_else(|| "none".to_string(), Value::to_string);
                return Err(SchemaError::Invalid(format!(
                    "A skin says \"version\": {SKIN_VERSION}; this file says {said}."
                )));
            }
        }
        decode::typed(value)
    }

    /// Reads `skin.json` from a skin folder.
    pub fn load(folder: &Path) -> Result<Skin, SchemaError> {
        Skin::from_json(&decode::read_text(&folder.join(SKIN_FILE))?)
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Pretty JSON, keys in declaration order (maps sorted), defaults left out, a trailing newline.
    /// The same skin always writes the same text, and the text reads back as the same skin.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    pub fn param(&self, id: &str) -> Option<&Param> {
        self.params.iter().find(|param| param.id == id)
    }

    pub fn signal(&self, id: &str) -> Option<&Signal> {
        self.signals.iter().find(|signal| signal.id == id)
    }

    pub fn slot(&self, id: &str) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == id)
    }

    pub fn layer(&self, id: &str) -> Option<&Layer> {
        self.layers.iter().find(|layer| layer.id == id)
    }

    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.scenes.iter().find(|scene| scene.id == id)
    }

    pub fn pass(&self, id: &str) -> Option<&Pass> {
        self.passes.iter().find(|pass| pass.id == id)
    }

    /// The pass and port that are the picture: `output`, or the only pass's output.
    pub fn output_port(&self) -> Option<(&str, &str)> {
        match &self.output {
            Some(output) => split_port(output),
            None => match self.passes.as_slice() {
                [only] => Some((only.id.as_str(), only.output_id())),
                _ => None,
            },
        }
    }

    /// `runtimeClass`, or what the passes need: `web-frame` for a web-frame pass, `brushwork` for a
    /// brushwork pass, `sandboxed-gpu` otherwise.
    pub fn effective_runtime_class(&self) -> RuntimeClass {
        if let Some(class) = &self.runtime_class {
            return class.clone();
        }
        if self.passes.iter().any(|pass| pass.kind == PassKind::WebFrame) {
            RuntimeClass::WebFrame
        } else if self.passes.iter().any(|pass| pass.kind == PassKind::Brushwork) {
            RuntimeClass::Brushwork
        } else {
            RuntimeClass::SandboxedGpu
        }
    }

    pub fn effective_mix_space(&self) -> MixSpace {
        self.mix_space.clone().unwrap_or(MixSpace::Oklab)
    }

    /// The capabilities the passes certainly need, in pass order: `wgsl` for a wgsl pass and
    /// `web-frame` for a web-frame pass. A brushwork pass needs `brushwork-gpu` or `brushwork-js`;
    /// only the skin's `capabilities` can say which, so it adds nothing here.
    pub fn needed_capabilities(&self) -> Vec<Capability> {
        let mut out = Vec::new();
        for pass in &self.passes {
            let needed = match pass.kind {
                PassKind::Wgsl => Capability::Wgsl,
                PassKind::WebFrame => Capability::WebFrame,
                _ => continue,
            };
            if !out.contains(&needed) {
                out.push(needed);
            }
        }
        out
    }

    /// Everything that keeps the skin from running as written, and what's worth fixing, one sentence
    /// each.
    pub fn validate(&self) -> Validation {
        let mut check = Check { skin: self, out: Validation::default() };
        check.header();
        check.params();
        check.signals_and_slots();
        check.layers();
        check.states();
        check.transitions();
        check.scenes();
        check.passes();
        check.out
    }
}

impl Param {
    pub fn new(id: impl Into<String>, kind: ParamType, default: Value) -> Param {
        Param {
            id: id.into(),
            label: None,
            group: None,
            kind,
            min: None,
            max: None,
            step: None,
            wrap: None,
            options: None,
            default,
            sweet: None,
            unit: None,
            cost: None,
            public: None,
            role: None,
            hidden: None,
            help: None,
            extra: Map::new(),
        }
    }
}

impl Pass {
    pub fn new(id: impl Into<String>, kind: PassKind) -> Pass {
        Pass {
            id: id.into(),
            stage: None,
            kind,
            entry: None,
            uses: None,
            op: None,
            output: None,
            color_space: None,
            feedback: None,
            on_resize: None,
            warmup_frames: None,
            reference: None,
            slots: BTreeMap::new(),
            roles: BTreeMap::new(),
            expose: BTreeMap::new(),
            pin: Map::new(),
            extra: Map::new(),
        }
    }

    pub fn effective_stage(&self) -> Stage {
        self.stage.clone().unwrap_or(Stage::Live)
    }

    pub fn output_id(&self) -> &str {
        self.output.as_ref().and_then(|output| output.id.as_deref()).unwrap_or(DEFAULT_OUTPUT)
    }

    pub fn output_format(&self) -> TextureFormat {
        self.output.as_ref().and_then(|output| output.format.clone()).unwrap_or(TextureFormat::Rgba8Unorm)
    }

    pub fn output_scale(&self) -> f64 {
        self.output.as_ref().and_then(|output| output.scale).unwrap_or(1.0)
    }

    /// `colorSpace`, or the format's: `linear` for `rgba16_float`, `srgb` otherwise.
    pub fn effective_color_space(&self) -> ColorSpace {
        self.color_space.clone().unwrap_or_else(|| match self.output_format() {
            TextureFormat::Rgba16Float => ColorSpace::Linear,
            _ => ColorSpace::Srgb,
        })
    }

    pub fn has_feedback(&self) -> bool {
        self.feedback == Some(true)
    }

    pub fn effective_on_resize(&self) -> OnResize {
        self.on_resize.clone().unwrap_or(OnResize::Clear)
    }
}

impl Expose {
    /// The id the param has in this skin's interface.
    pub fn id(&self) -> &str {
        match self {
            Expose::Id(id) => id,
            Expose::As(exposed) => &exposed.name,
        }
    }
}

impl Edge {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Edge {
        Edge { from: from.into(), to: to.into(), extra: Map::new() }
    }
}

impl MotionSpec {
    /// The `kind` it's written with.
    pub fn kind_word(&self) -> &'static str {
        match self {
            MotionSpec::Inherit => "inherit",
            MotionSpec::Cut { .. } => "cut",
            MotionSpec::Spring { .. } => "spring",
            MotionSpec::Curve { .. } => "curve",
            MotionSpec::Fluid { .. } => "fluid",
            MotionSpec::Path { .. } => "path",
        }
    }

    pub fn duration(&self) -> Option<f64> {
        match self {
            MotionSpec::Spring { duration, .. } => Some(*duration),
            MotionSpec::Curve { duration, .. } | MotionSpec::Fluid { duration, .. } | MotionSpec::Path { duration, .. } => {
                *duration
            }
            MotionSpec::Inherit | MotionSpec::Cut { .. } => None,
        }
    }

    /// Seconds before it starts.
    pub fn delay(&self) -> f64 {
        let delay = match self {
            MotionSpec::Inherit => None,
            MotionSpec::Cut { delay }
            | MotionSpec::Spring { delay, .. }
            | MotionSpec::Curve { delay, .. }
            | MotionSpec::Fluid { delay, .. }
            | MotionSpec::Path { delay, .. } => *delay,
        };
        delay.unwrap_or(0.0)
    }

    /// A curve motion's timing curve (linear when unnamed); `None` for other kinds or a name this build
    /// doesn't know.
    pub fn curve(&self) -> Option<parse::Curve> {
        match self {
            MotionSpec::Curve { curve, .. } => parse::Curve::parse(curve.as_deref().unwrap_or("")),
            _ => None,
        }
    }

    /// A LayerThing `spring(bounce)` curve: the legacy formula, which carries no velocity.
    pub fn is_legacy_curve_spring(&self) -> bool {
        matches!(self.curve(), Some(parse::Curve::Spring { .. }))
    }
}

/// [`MotionSpec`] as written: one object whose `kind` says which fields it may have.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MotionWire {
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    curve: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field: Option<FluidField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bounce: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spread: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stagger: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    delay: Option<f64>,
}

impl MotionWire {
    fn new(kind: &str) -> MotionWire {
        MotionWire {
            kind: kind.to_string(),
            curve: None,
            field: None,
            path_id: None,
            duration: None,
            bounce: None,
            spread: None,
            stagger: None,
            delay: None,
        }
    }
}

impl TryFrom<MotionWire> for MotionSpec {
    type Error = String;

    fn try_from(wire: MotionWire) -> Result<MotionSpec, String> {
        let allowed: &[&str] = match wire.kind.as_str() {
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
            ("curve", wire.curve.is_some()),
            ("field", wire.field.is_some()),
            ("pathId", wire.path_id.is_some()),
            ("duration", wire.duration.is_some()),
            ("bounce", wire.bounce.is_some()),
            ("spread", wire.spread.is_some()),
            ("stagger", wire.stagger.is_some()),
            ("delay", wire.delay.is_some()),
        ];
        if let Some((key, _)) = present.iter().find(|(key, set)| *set && !allowed.contains(key)) {
            return Err(format!("a {} motion has no \"{key}\"", wire.kind));
        }
        Ok(match wire.kind.as_str() {
            "inherit" => MotionSpec::Inherit,
            "cut" => MotionSpec::Cut { delay: wire.delay },
            "spring" => MotionSpec::Spring {
                duration: wire.duration.ok_or("a spring motion needs \"duration\"")?,
                bounce: wire.bounce,
                delay: wire.delay,
            },
            "curve" => MotionSpec::Curve { curve: wire.curve, duration: wire.duration, delay: wire.delay },
            "fluid" => MotionSpec::Fluid {
                field: wire.field.ok_or("a fluid motion needs \"field\"")?,
                duration: wire.duration,
                delay: wire.delay,
            },
            _ => MotionSpec::Path {
                path_id: wire.path_id.ok_or("a path motion needs \"pathId\"")?,
                spread: wire.spread,
                stagger: wire.stagger,
                duration: wire.duration,
                delay: wire.delay,
            },
        })
    }
}

impl From<MotionSpec> for MotionWire {
    fn from(motion: MotionSpec) -> MotionWire {
        let mut wire = MotionWire::new(motion.kind_word());
        match motion {
            MotionSpec::Inherit => {}
            MotionSpec::Cut { delay } => wire.delay = delay,
            MotionSpec::Spring { duration, bounce, delay } => {
                (wire.duration, wire.bounce, wire.delay) = (Some(duration), bounce, delay);
            }
            MotionSpec::Curve { curve, duration, delay } => {
                (wire.curve, wire.duration, wire.delay) = (curve, duration, delay);
            }
            MotionSpec::Fluid { field, duration, delay } => {
                (wire.field, wire.duration, wire.delay) = (Some(field), duration, delay);
            }
            MotionSpec::Path { path_id, spread, stagger, duration, delay } => {
                (wire.path_id, wire.spread, wire.stagger, wire.duration, wire.delay) =
                    (Some(path_id), spread, stagger, duration, delay);
            }
        }
        wire
    }
}

/// A problem when `$value` (an `Option<&_>`) is an open-enum word this build doesn't know.
macro_rules! known {
    ($check:expr, $value:expr, $kind:ident, $what:expr) => {
        if let Some($kind::Other(word)) = $value {
            let message = format!("{} \"{word}\" isn't one this build knows; use {}.", $what, $kind::KNOWN.join(", "));
            $check.problem(message);
        }
    };
}

struct Check<'a> {
    skin: &'a Skin,
    out: Validation,
}

impl Check<'_> {
    fn problem(&mut self, text: String) {
        self.out.problems.push(text);
    }

    fn header(&mut self) {
        let skin = self.skin;
        if skin.format != SKIN_FORMAT {
            self.problem(format!("The skin's format is \"{}\"; a skin says \"{SKIN_FORMAT}\".", skin.format));
        }
        if skin.version > SKIN_VERSION {
            self.problem(format!(
                "This skin was written by a newer Dotwork (skin version {}). This build reads version {SKIN_VERSION}.",
                skin.version
            ));
        } else if skin.version < 1 {
            self.problem(format!("The skin's version is {}; skins start at version 1.", skin.version));
        }
        if skin.id.trim().is_empty() {
            self.problem("The skin has no id.".to_string());
        }
        if skin.name.trim().is_empty() {
            self.problem("The skin has no name.".to_string());
        }
        known!(self, skin.runtime_class.as_ref(), RuntimeClass, "Runtime class");
        known!(self, skin.temporal.as_ref(), Temporal, "Temporal");
        known!(self, skin.mix_space.as_ref(), MixSpace, "Mix space");
        for capability in skin.capabilities.iter().flatten() {
            known!(self, Some(capability), Capability, "Capability");
        }
        let ids = [
            duplicates(skin.params.iter().map(|param| param.id.as_str()), "Param id"),
            duplicates(
                skin.signals.iter().map(|signal| signal.id.as_str()).chain(skin.slots.iter().map(|slot| slot.id.as_str())),
                "Signal or slot id",
            ),
            duplicates(skin.layers.iter().map(|layer| layer.id.as_str()), "Layer id"),
            duplicates(skin.scenes.iter().map(|scene| scene.id.as_str()), "Scene id"),
            duplicates(skin.passes.iter().map(|pass| pass.id.as_str()), "Pass id"),
        ];
        self.out.problems.extend(ids.into_iter().flatten());
    }

    fn params(&mut self) {
        let skin = self.skin;
        for param in &skin.params {
            let name = format!("Param \"{}\"", param.id);
            known!(self, Some(&param.kind), ParamType, format!("{name}'s type"));
            known!(self, param.cost.as_ref(), Cost, format!("{name}'s cost"));
            if let (Some(min), Some(max)) = (param.min, param.max) {
                if min > max {
                    self.problem(format!("{name}: min {} is above max {}.", format_number(min), format_number(max)));
                }
            }
            if let Some(step) = param.step {
                if step <= 0.0 {
                    self.problem(format!("{name}: its step {} isn't above 0.", format_number(step)));
                }
            }
            if let Some(wrap) = param.wrap {
                if param.kind != ParamType::Number {
                    self.problem(format!("{name} wraps, but only a number param wraps."));
                } else if wrap <= 0.0 {
                    self.problem(format!("{name}: its wrap {} isn't above 0.", format_number(wrap)));
                }
            }
            if param.kind == ParamType::Choice && param.options.as_ref().map_or(true, Vec::is_empty) {
                self.problem(format!("{name} is a choice with no options."));
            }
            match value_problem(param, &param.default) {
                Some(problem) => self.problem(format!("{name}'s default {problem}.")),
                None => {
                    if let Some(value) = param.default.as_f64().filter(|_| param.wrap.is_none()) {
                        let below = param.min.is_some_and(|min| value < min);
                        if below || param.max.is_some_and(|max| value > max) {
                            self.problem(format!("{name}'s default {} is outside {}.", param.default, range_text(param)));
                        }
                    }
                }
            }
            self.sweet(param, &name);
            if param.kind == ParamType::Number {
                let defaults = param.default.as_f64().map(|value| ("default", value));
                let bounds = param.sweet.iter().flatten().filter_map(Value::as_f64).map(|value| ("sweet bound", value));
                let warnings: Vec<String> =
                    defaults.into_iter().chain(bounds).filter_map(|(what, value)| step_warning(param, what, value)).collect();
                self.out.warnings.extend(warnings);
            }
        }
    }

    fn sweet(&mut self, param: &Param, name: &str) {
        let Some(sweet) = &param.sweet else { return };
        let shape = match &param.kind {
            ParamType::Number => match sweet.as_slice() {
                [low, high] if low.as_f64().zip(high.as_f64()).is_some_and(|(low, high)| low <= high) => None,
                _ => Some("isn't [low, high]"),
            },
            ParamType::Color => {
                let colours = sweet.iter().all(|colour| colour.as_str().is_some_and(|hex| parse::parse_hex(hex).is_some()));
                (!colours).then_some("isn't a list of colours")
            }
            ParamType::Choice => {
                let options = sweet.iter().all(|option| option.as_str().is_some_and(|text| has_option(param, text)));
                (!options).then_some("names something that isn't one of its options")
            }
            ParamType::Other(_) => None,
            kind => {
                self.problem(format!("{name} is a {kind} param, which has no sweet spot."));
                return;
            }
        };
        if let Some(shape) = shape {
            self.problem(format!("{name}'s sweet spot {} {shape}.", Value::from(sweet.clone())));
        }
    }

    fn signals_and_slots(&mut self) {
        let skin = self.skin;
        for signal in &skin.signals {
            let name = format!("Signal \"{}\"", signal.id);
            known!(self, Some(&signal.kind), SignalKind, format!("{name}'s kind"));
            match &signal.kind {
                SignalKind::Cue => {
                    if signal.value_type.is_some() || signal.min.is_some() || signal.max.is_some() || signal.options.is_some() {
                        self.problem(format!("{name} is a cue, a pulse with no value: it has no type, range or options."));
                    }
                }
                SignalKind::Driver => match &signal.value_type {
                    None | Some(ParamType::Number) | Some(ParamType::Bool) | Some(ParamType::Vec2) => {}
                    Some(ParamType::Choice) => {
                        if signal.options.as_ref().map_or(true, Vec::is_empty) {
                            self.problem(format!("{name} is a choice driver with no options."));
                        }
                    }
                    Some(other) => {
                        self.problem(format!("{name} is a {other} driver; a driver is a number, vec2, bool or choice."))
                    }
                },
                SignalKind::Other(_) => {}
            }
            if let (Some(min), Some(max)) = (signal.min, signal.max) {
                if min > max {
                    self.problem(format!("{name}: min {} is above max {}.", format_number(min), format_number(max)));
                }
            }
        }
        for slot in &skin.slots {
            let name = format!("Slot \"{}\"", slot.id);
            known!(self, Some(&slot.kind), SlotKind, format!("{name}'s kind"));
            if slot.max_chars.is_some() && slot.kind != SlotKind::Text {
                self.problem(format!("{name} has maxChars, but only a text slot does."));
            }
            if let Some(default) = &slot.default {
                if slot.kind == SlotKind::Text && !default.is_string() {
                    self.problem(format!("{name}'s default {default} isn't text."));
                }
            }
        }
    }

    fn layers(&mut self) {
        let skin = self.skin;
        let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
        for layer in &skin.layers {
            let name = format!("Layer \"{}\"", layer.id);
            for param in &layer.owns {
                if skin.param(param).is_none() {
                    self.problem(format!("{name} owns \"{param}\", which isn't a param."));
                } else if let Some(first) = owner.insert(param.as_str(), layer.id.as_str()) {
                    self.problem(format!(
                        "Param \"{param}\" is owned by layers \"{first}\" and \"{}\"; a param belongs to one layer.",
                        layer.id
                    ));
                }
            }
            if let Some(initial) = &layer.initial {
                if !has_state(skin, Some(layer.id.as_str()), initial) {
                    self.problem(format!("{name} starts in \"{initial}\", which isn't one of its states."));
                }
            }
            let Some(blend) = &layer.blend else { continue };
            if !is_driver(skin, &blend.input) {
                self.problem(format!("{name} blends by \"{}\", which isn't a driver signal.", blend.input));
            }
            if blend.stops.is_empty() {
                self.problem(format!("{name}'s blend has no stops."));
            }
            for stop in &blend.stops {
                if !has_state(skin, Some(layer.id.as_str()), &stop.state) {
                    self.problem(format!(
                        "{name}'s blend stop at {} is \"{}\", which isn't one of its states.",
                        format_number(stop.at),
                        stop.state
                    ));
                }
            }
        }
    }

    fn states(&mut self) {
        let skin = self.skin;
        let mut seen: BTreeMap<(Option<&str>, &str), usize> = BTreeMap::new();
        for state in &skin.states {
            *seen.entry((state.layer.as_deref(), state.id.as_str())).or_insert(0) += 1;
            let name = format!("State \"{}\"", state.id);
            let layer = match &state.layer {
                Some(id) => {
                    let layer = skin.layer(id);
                    if layer.is_none() {
                        self.problem(format!("{name} is on layer \"{id}\", which isn't a layer."));
                    }
                    layer
                }
                None => None,
            };
            for (key, value) in &state.values {
                let Some(param) = skin.param(key) else {
                    self.problem(format!("{name} sets \"{key}\", which isn't a param."));
                    continue;
                };
                if let Some(problem) = value_problem(param, value) {
                    self.problem(format!("{name}'s value for \"{key}\": {problem}."));
                }
                if let Some(layer) = layer {
                    if !layer.owns.contains(key) {
                        self.problem(format!("{name} sets \"{key}\", which its layer \"{}\" doesn't own.", layer.id));
                    }
                }
            }
        }
        for ((layer, id), count) in seen {
            if count > 1 {
                let place = layer.map_or_else(|| "no layer".to_string(), |layer| format!("layer \"{layer}\""));
                self.problem(format!("State \"{id}\" is declared {count} times on {place}; a layer's states need unique ids."));
            }
        }
    }

    fn transitions(&mut self) {
        let skin = self.skin;
        for transition in &skin.transitions {
            let name = format!("Transition \"{}\" → \"{}\"", transition.from, transition.to);
            let layer = transition.layer.as_deref();
            if let Some(id) = layer {
                if skin.layer(id).is_none() {
                    self.problem(format!("{name} is on layer \"{id}\", which isn't a layer."));
                }
            }
            let of = layer.map(|id| format!(" of layer \"{id}\"")).unwrap_or_default();
            if transition.from != "*" && !has_state(skin, layer, &transition.from) {
                self.problem(format!("{name} starts from \"{}\", which isn't a state{of}.", transition.from));
            }
            if !has_state(skin, layer, &transition.to) {
                self.problem(format!("{name} goes to \"{}\", which isn't a state{of}.", transition.to));
            }
            if let Some(when) = &transition.when {
                match parse::Condition::parse(when) {
                    None => self.problem(format!("{name}: its condition \"{when}\" doesn't read.")),
                    Some(condition) => {
                        if !is_signal(skin, &condition.input) {
                            self.problem(format!("{name} waits for \"{}\", which isn't a signal.", condition.input));
                        }
                    }
                }
            }
            if let Some(motion) = &transition.motion {
                self.motion(motion, &name);
            }
        }
    }

    fn scenes(&mut self) {
        let skin = self.skin;
        for scene in &skin.scenes {
            let name = format!("Scene \"{}\"", scene.id);
            for (key, value) in &scene.params {
                match skin.param(key) {
                    None => self.problem(format!("{name} sets \"{key}\", which isn't a param.")),
                    Some(param) => {
                        if let Some(problem) = value_problem(param, value) {
                            self.problem(format!("{name}'s value for \"{key}\": {problem}."));
                        }
                    }
                }
            }
            for (layer, state) in &scene.states {
                if skin.layer(layer).is_none() {
                    self.problem(format!("{name} puts layer \"{layer}\", which isn't a layer, in \"{state}\"."));
                } else if !has_state(skin, Some(layer.as_str()), state) {
                    self.problem(format!("{name} puts layer \"{layer}\" in \"{state}\", which isn't one of its states."));
                }
            }
            if let Some(slots) = &scene.transition {
                self.transition_slots(slots, &name);
            }
        }
        if let Some(defaults) = &skin.default_transitions {
            self.transition_slots(defaults, "defaultTransitions");
        }
    }

    fn transition_slots(&mut self, slots: &TransitionSlots, name: &str) {
        for (phase, motion) in [("enter", &slots.enter), ("change", &slots.change), ("exit", &slots.exit)] {
            if let Some(motion) = motion {
                self.motion(motion, &format!("{name} ({phase})"));
            }
        }
    }

    fn motion(&mut self, motion: &MotionSpec, name: &str) {
        let mut wrong = Vec::new();
        match motion {
            MotionSpec::Spring { duration, bounce, .. } => {
                if *duration <= 0.0 {
                    wrong.push(format!("a spring's duration must be above 0, not {}", format_number(*duration)));
                }
                if let Some(bounce) = bounce {
                    if *bounce <= -1.0 || *bounce > 0.95 {
                        wrong.push(format!("its bounce {} is outside (-1, 0.95]", format_number(*bounce)));
                    }
                }
            }
            MotionSpec::Curve { curve: Some(curve), .. } if parse::Curve::parse(curve).is_none() => {
                wrong.push(format!("curve \"{curve}\" isn't one this build knows"));
            }
            MotionSpec::Fluid { field: FluidField::Other(word), .. } => {
                wrong.push(format!("fluid field \"{word}\" isn't one this build knows; use {}", FluidField::KNOWN.join(", ")));
            }
            MotionSpec::Path { path_id, spread, stagger, .. } => {
                if path_id.trim().is_empty() {
                    wrong.push("a path motion names no path".to_string());
                }
                if spread.is_some_and(|spread| spread < 0.0) {
                    wrong.push("its spread is negative".to_string());
                }
                if stagger.is_some_and(|stagger| stagger < 0.0) {
                    wrong.push("its stagger is negative".to_string());
                }
            }
            _ => {}
        }
        let spring = matches!(motion, MotionSpec::Spring { .. });
        if !spring && motion.duration().is_some_and(|duration| duration < 0.0) {
            wrong.push("its duration is negative".to_string());
        }
        if motion.delay() < 0.0 {
            wrong.push("its delay is negative".to_string());
        }
        for what in wrong {
            self.problem(format!("{name}: {what}."));
        }
    }

    fn passes(&mut self) {
        let skin = self.skin;
        for pass in &skin.passes {
            let name = format!("Pass \"{}\"", pass.id);
            if pass.id.trim().is_empty() || pass.id.contains('.') {
                self.problem(format!("{name}: a pass id is a word without dots, since \"pass.port\" names its ports."));
            }
            known!(self, Some(&pass.kind), PassKind, format!("{name}'s kind"));
            known!(self, pass.stage.as_ref(), Stage, format!("{name}'s stage"));
            let stage = pass.effective_stage();
            let runs = match &pass.kind {
                PassKind::Wgsl | PassKind::Brushwork => matches!(stage, Stage::Bake | Stage::Live),
                PassKind::Metal | PassKind::Overlay | PassKind::WebFrame => stage == Stage::Live,
                PassKind::Ml => stage == Stage::Prepare,
                PassKind::Skin | PassKind::Other(_) => true,
            };
            if !runs && stage.rank().is_some() {
                self.problem(format!("{name}: a {} pass doesn't run at the {stage} stage.", pass.kind));
            }
            if matches!(pass.kind, PassKind::Wgsl | PassKind::Metal | PassKind::WebFrame) && pass.entry.is_none() {
                self.problem(format!("{name} is a {} pass with no entry file.", pass.kind));
            }
            if pass.kind == PassKind::Ml && pass.op.is_none() {
                self.problem(format!("{name} is an ml pass with no op."));
            }
            if pass.kind != PassKind::Ml && pass.op.is_some() {
                self.problem(format!("{name} has an op, but only an ml pass runs one."));
            }
            if let Some(output) = &pass.output {
                known!(self, output.format.as_ref(), TextureFormat, format!("{name}'s output format"));
                if let Some(scale) = output.scale {
                    if ![1.0, 0.5, 0.25].contains(&scale) {
                        self.problem(format!("{name}'s output scale {} isn't 1, 0.5 or 0.25.", format_number(scale)));
                    }
                }
                if let Some(id) = &output.id {
                    if id.trim().is_empty() || id.contains('.') {
                        self.problem(format!("{name}'s output id \"{id}\" isn't a word without dots."));
                    }
                }
            }
            known!(self, pass.color_space.as_ref(), ColorSpace, format!("{name}'s colorSpace"));
            known!(self, pass.on_resize.as_ref(), OnResize, format!("{name}'s onResize"));
            if pass.has_feedback() {
                let live_gpu = matches!(pass.kind, PassKind::Wgsl | PassKind::Metal) && stage == Stage::Live;
                if !live_gpu {
                    self.problem(format!(
                        "{name} asks for feedback, which only a live wgsl or metal pass has (last frame is bound as `prev`)."
                    ));
                }
            } else if pass.on_resize.is_some() || pass.warmup_frames.is_some() {
                self.problem(format!(
                    "{name} sets onResize or warmupFrames without feedback; only a feedback pass has them."
                ));
            }
            self.sub_skin(pass, &name);
        }
        let exposed = duplicates(skin.passes.iter().flat_map(|pass| pass.expose.values().map(Expose::id)), "Exposed param");
        self.out.problems.extend(exposed);
        self.graph();
        self.output();
        self.capabilities();
    }

    fn sub_skin(&mut self, pass: &Pass, name: &str) {
        let skin = self.skin;
        if pass.kind != PassKind::Skin {
            let binds = pass.reference.is_some()
                || !pass.slots.is_empty()
                || !pass.roles.is_empty()
                || !pass.expose.is_empty()
                || !pass.pin.is_empty();
            if binds {
                self.problem(format!("{name} sets ref, slots, roles, expose or pin, which only a skin pass does."));
            }
            return;
        }
        if pass.reference.as_deref().map_or(true, |reference| reference.trim().is_empty()) {
            self.problem(format!("{name} is a skin pass with no ref."));
        }
        for (slot, source) in &pass.slots {
            if let Some(problem) = source_problem(skin, source) {
                self.problem(format!("{name} fills its slot \"{slot}\" from {problem}."));
            }
        }
        for (role, binding) in &pass.roles {
            match binding.strip_prefix(ROOT_ROLE_PREFIX) {
                Some(root) if skin.params.iter().any(|param| param.role.as_deref() == Some(root)) => {}
                Some(root) => self.problem(format!(
                    "{name} binds role \"{role}\" to \"{binding}\", but no param of the skin has role \"{root}\"."
                )),
                None => self.problem(format!(
                    "{name} binds role \"{role}\" to \"{binding}\"; a role binds to \"{ROOT_ROLE_PREFIX}<role>\"."
                )),
            }
        }
        for (param, exposed) in &pass.expose {
            if pass.pin.contains_key(param) {
                self.problem(format!("{name} both pins and exposes \"{param}\"."));
            }
            if skin.param(exposed.id()).is_some() {
                self.problem(format!(
                    "{name} exposes \"{param}\" as \"{}\", which is already a param of the skin.",
                    exposed.id()
                ));
            }
        }
    }

    /// Edges and sub-skin slot bindings: where they come from and go, one source per input, stage
    /// order, and no loops.
    fn graph(&mut self) {
        let skin = self.skin;
        let ids: BTreeSet<&str> = skin.passes.iter().map(|pass| pass.id.as_str()).collect();
        let mut links: Vec<(&str, &str)> = Vec::new();
        let mut inputs: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for edge in &skin.edges {
            let name = format!("Edge \"{}\" → \"{}\"", edge.from, edge.to);
            if let Some(problem) = source_problem(skin, &edge.from) {
                self.problem(format!("{name} comes from {problem}."));
            }
            match split_port(&edge.to) {
                Some((pass, port)) if ids.contains(pass) => {
                    *inputs.entry((pass, port)).or_insert(0) += 1;
                    if let Some((from, _)) = split_port(&edge.from) {
                        links.push((from, pass));
                    }
                }
                Some((pass, _)) => self.problem(format!("{name} goes to pass \"{pass}\", which isn't in the skin.")),
                None => self.problem(format!("{name} goes to \"{}\"; an edge goes to \"pass.port\".", edge.to)),
            }
        }
        for pass in &skin.passes {
            for (slot, source) in &pass.slots {
                *inputs.entry((pass.id.as_str(), slot.as_str())).or_insert(0) += 1;
                if let Some((from, _)) = split_port(source) {
                    links.push((from, pass.id.as_str()));
                }
            }
        }
        for ((pass, port), count) in inputs {
            if count > 1 {
                self.problem(format!("Pass \"{pass}\"'s input \"{port}\" is fed {count} times; an input has one source."));
            }
        }
        for (from, to) in &links {
            let (Some(source), Some(target)) = (skin.pass(from), skin.pass(to)) else { continue };
            let (early, late) = (source.effective_stage(), target.effective_stage());
            if let (Some(a), Some(b)) = (early.rank(), late.rank()) {
                if a > b {
                    self.problem(format!(
                        "Pass \"{to}\" ({late}) reads pass \"{from}\" ({early}), which runs at a later stage."
                    ));
                }
            }
        }
        let looped = in_cycles(&ids, links.iter().copied());
        if !looped.is_empty() {
            self.problem(format!(
                "The skin's passes form a loop through {}; passes are a DAG (a feedback pass reads its last frame as `prev`, not through an edge).",
                quoted_list(&looped)
            ));
        }
    }

    fn output(&mut self) {
        let skin = self.skin;
        match &skin.output {
            Some(output) => match split_port(output) {
                None => self.problem(format!("The skin's output \"{output}\" isn't \"pass.port\".")),
                Some((pass, port)) => match skin.pass(pass) {
                    None => self.problem(format!("The skin's output is pass \"{pass}\", which isn't in the skin.")),
                    Some(found) if found.output_id() != port => self.problem(format!(
                        "The skin's output is \"{output}\", but pass \"{pass}\"'s output is \"{}\".",
                        found.output_id()
                    )),
                    Some(_) => {}
                },
            },
            None => match skin.passes.len() {
                0 => self.problem("The skin has no passes, so nothing draws it.".to_string()),
                1 => {}
                count => self.problem(format!(
                    "The skin has {count} passes and no output; name the one it shows (\"pass.port\")."
                )),
            },
        }
    }

    fn capabilities(&mut self) {
        let skin = self.skin;
        if let Some(class) = &skin.runtime_class {
            if *class != RuntimeClass::WebFrame {
                for pass in skin.passes.iter().filter(|pass| pass.kind == PassKind::WebFrame) {
                    self.problem(format!(
                        "Pass \"{}\" runs a web page, which only a web-frame skin may (this one is {class}).",
                        pass.id
                    ));
                }
            }
        }
        let Some(declared) = &skin.capabilities else { return };
        for pass in &skin.passes {
            let missing = match &pass.kind {
                PassKind::Wgsl if !declared.contains(&Capability::Wgsl) => "wgsl",
                PassKind::WebFrame if !declared.contains(&Capability::WebFrame) => "web-frame",
                PassKind::Brushwork
                    if !declared.contains(&Capability::BrushworkGpu) && !declared.contains(&Capability::BrushworkJs) =>
                {
                    "brushwork-gpu or brushwork-js"
                }
                _ => continue,
            };
            self.problem(format!("Pass \"{}\" needs {missing}, which the skin's capabilities don't list.", pass.id));
        }
    }
}

/// Why `value` doesn't suit the param, or `None` when it does.
fn value_problem(param: &Param, value: &Value) -> Option<String> {
    let fits = match &param.kind {
        ParamType::Number => value.is_number(),
        ParamType::Color => value.as_str().is_some_and(|hex| parse::parse_hex(hex).is_some()),
        ParamType::Bool => value.is_boolean(),
        ParamType::Choice => value.as_str().is_some_and(|text| has_option(param, text)),
        ParamType::Seed => value.is_string(),
        ParamType::Vec2 => value.as_array().is_some_and(|items| items.len() == 2 && items.iter().all(Value::is_number)),
        ParamType::Other(_) => true,
    };
    (!fits).then(|| format!("{value} doesn't suit a {} param", param.kind))
}

fn has_option(param: &Param, text: &str) -> bool {
    param.options.iter().flatten().any(|option| option.as_str() == text)
}

fn range_text(param: &Param) -> String {
    match (param.min, param.max) {
        (Some(min), Some(max)) => format!("{} to {}", format_number(min), format_number(max)),
        (Some(min), None) => format!("at least {}", format_number(min)),
        (None, Some(max)) => format!("at most {}", format_number(max)),
        (None, None) => "its range".to_string(),
    }
}

/// Section 2.3: a number param's value that isn't `min + k * step` (min 0 when unset), within
/// [`STEP_TOLERANCE`].
fn step_warning(param: &Param, what: &str, value: f64) -> Option<String> {
    let step = param.step.filter(|step| *step > 0.0)?;
    let base = param.min.unwrap_or(0.0);
    let nearest = base + ((value - base) / step).round() * step;
    if (value - nearest).abs() <= STEP_TOLERANCE {
        return None;
    }
    Some(format!(
        "Param \"{}\": {what} {} isn't on its step ({} from {}); the nearest step is {}.",
        param.id,
        format_number(value),
        format_number(step),
        format_number(base),
        stable_number(nearest)
    ))
}

/// A state with that id, on that layer when one is given.
fn has_state(skin: &Skin, layer: Option<&str>, id: &str) -> bool {
    skin.states.iter().any(|state| state.id == id && (layer.is_none() || state.layer.as_deref() == layer))
}

fn is_signal(skin: &Skin, id: &str) -> bool {
    AMBIENT_DRIVERS.contains(&id) || skin.signal(id).is_some()
}

fn is_driver(skin: &Skin, id: &str) -> bool {
    AMBIENT_DRIVERS.contains(&id) || skin.signal(id).is_some_and(|signal| signal.kind == SignalKind::Driver)
}

/// `None` when `source` is a slot id or an existing pass's output (`"pass.port"`); otherwise what's
/// wrong with it, to follow "from".
fn source_problem(skin: &Skin, source: &str) -> Option<String> {
    match split_port(source) {
        Some((pass, port)) => match skin.pass(pass) {
            None => Some(format!("\"{source}\", but there's no pass \"{pass}\"")),
            Some(found) if found.output_id() != port => {
                Some(format!("\"{source}\", but pass \"{pass}\"'s output is \"{}\"", found.output_id()))
            }
            Some(_) => None,
        },
        None if skin.slot(source).is_some() => None,
        None => Some(format!("\"{source}\", which is neither a slot nor \"pass.port\"")),
    }
}
