//! Dotwork render modules: `render-module/v2` (`ModuleManifest` in
//! libs/render-host/src/runtime/types.ts). A module is one style function: its targets, ports,
//! params with their press policy, presets, and the same states, transitions and layers a look has.
//!
//! Older modules (`render-module/v1`) and Dotwork looks become this through [`crate::schema::upgrade`].

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::schema::decode::SchemaError;
use crate::schema::document::SlotKind;
use crate::schema::keyed::KeyedList;

/// A stored set of dial values; it can cover just some of the dials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    pub values: Map<String, Value>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl StateSpec {
    pub fn display_label(&self) -> String {
        self.label.clone().unwrap_or_else(|| label_from_id(&self.id))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitionSpec {
    /// A state id, or `"*"` for any state of the layer.
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// Seconds; 0 or missing jumps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// `linear`, `easeIn`, `easeOut`, `easeInOut`, `cubic(x1, y1, x2, y2)`, `spring` or `spring(bounce)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<String>,
    /// A condition on inputs: `tap`, `theme == purple`, `scroll > 0.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interruptible: Option<bool>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// `"scroll"` → `"Scroll"`, `"ink_weight"` → `"Ink weight"`: sentence case, per Apple's rules for labels.
pub fn label_from_id(id: &str) -> String {
    let spaced = id.replace('_', " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => id.to_string(),
    }
}

pub const MODULE_SCHEMA: &str = "render-module/v2";
pub const LEGACY_MODULE_SCHEMA: &str = "render-module/v1";

open_enum! {
    /// Whether a module needs a running clock: `clockless` draws only when something changes,
    /// `continuous` animates on its own, `stepped` advances in discrete ticks.
    #[derive(Default)]
    pub enum Temporal {
        #[default]
        Clockless => "clockless",
        Continuous => "continuous",
        Stepped => "stepped",
    }
}

open_enum! {
    /// How a target runs. `wgsl` is the write-once shader every platform compiles; `web` and `plugin`
    /// run code, so only a `web-frame` bundle may use them. `compute` asks the host for a capability
    /// and `subgraph` runs another document.
    pub enum Backend {
        Wgsl => "wgsl",
        Webgl2 => "webgl2",
        Web => "web",
        Metal => "metal",
        Plugin => "plugin",
        Compute => "compute",
        Subgraph => "subgraph",
        Unknown => "unknown",
    }
}

/// One way to run the module (`EngineTarget`): `wgsl { entry, libs }`, `webgl2 { entry?, libs? }`,
/// `web { entry, spices }`, `metal { entry, spices }`, `plugin { runtime }`, `compute { capability }`,
/// `subgraph { document_id }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineTarget {
    pub backend: Backend,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub libs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spices: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl EngineTarget {
    pub fn new(backend: Backend) -> EngineTarget {
        EngineTarget {
            backend,
            entry: None,
            libs: None,
            spices: None,
            runtime: None,
            capability: None,
            document_id: None,
            unknown: Map::new(),
        }
    }
}

open_enum! {
    /// The pipeline stage a change has to re-run: `live` (the next frame), `rebake` (the bake stage)
    /// or `prepare` (the AI/ML stage before it).
    pub enum CostTier {
        Live => "live",
        Rebake => "rebake",
        Prepare => "prepare",
    }
}

/// What changing a param costs (`ParamCost`): a tier, or `{ "custom": "<word the module explains>" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamCost {
    Tier(CostTier),
    Custom { custom: String },
}

impl ParamCost {
    /// A Dotwork dial's `cost` word: a tier when it names one, otherwise a custom word.
    pub fn from_word(word: &str) -> ParamCost {
        match CostTier::from(word) {
            CostTier::Other(custom) => ParamCost::Custom { custom },
            tier => ParamCost::Tier(tier),
        }
    }
}

open_enum! {
    pub enum PressKind {
        Fixed => "fixed",
        Rollable => "rollable",
        SweetRange => "sweet_range",
        SweetPalette => "sweet_palette",
        SweetOptions => "sweet_options",
    }
}

/// Where a roll may land (`PressPolicy`): `fixed`, `rollable`, `sweet_range { min, max }`,
/// `sweet_palette { colors }` or `sweet_options { options }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PressPolicy {
    pub policy: PressKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl PressPolicy {
    pub fn new(policy: PressKind) -> PressPolicy {
        PressPolicy { policy, min: None, max: None, colors: None, options: None, unknown: Map::new() }
    }

    pub fn sweet_range(min: f64, max: f64) -> PressPolicy {
        PressPolicy { min: Some(min), max: Some(max), ..PressPolicy::new(PressKind::SweetRange) }
    }

    pub fn sweet_palette(colors: Vec<String>) -> PressPolicy {
        PressPolicy { colors: Some(colors), ..PressPolicy::new(PressKind::SweetPalette) }
    }

    pub fn sweet_options(options: Vec<String>) -> PressPolicy {
        PressPolicy { options: Some(options), ..PressPolicy::new(PressKind::SweetOptions) }
    }
}

open_enum! {
    pub enum ParamType {
        Number => "number",
        Bool => "bool",
        Color => "color",
        Choice => "choice",
        Seed => "seed",
        Vec2 => "vec2",
        Vec3 => "vec3",
        Camera3d => "camera3d",
    }
}

/// One param (`ParamSpec`). The fields only some types use (`min`, `max`, `step`, `options`) are
/// optional on every param, and `default` is any JSON, so a param reads whatever its type says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(rename = "type")]
    pub kind: ParamType,
    /// A semantic colour role (`ink`, `paper`, `accent`) a host can re-skin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<ParamCost>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub press: Option<PressPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    pub default: Value,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl ParamSpec {
    pub fn new(id: impl Into<String>, kind: ParamType, default: Value) -> ParamSpec {
        ParamSpec {
            id: id.into(),
            label: None,
            help: None,
            group: None,
            kind,
            role: None,
            unit: None,
            cost: None,
            hidden: None,
            press: None,
            min: None,
            max: None,
            step: None,
            options: None,
            default,
            unknown: Map::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PresetSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub values: Map<String, Value>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// An input port: `port` is `signal` (triggers, scalars, toggles, choices), `surface` (images and
/// masks, with a texture `format` and a `role`), `field`, `geometry` or `data` (text); `kind` says what
/// the host passes, and `slot` marks a medium a host can fill (an image, a mask, a headline).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ModuleInput {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// For a surface port: `rgba8_unorm`, `rgba16_float`, `r32_float`, `rgba32_uint` or `depth32_float`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// For a surface port: what the pixels mean, `color` or `matte`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<MediaSlotSpec>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A medium slot on an input (`MediaSlotSpec`): what kind of medium, and the text shown when it's empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaSlotSpec {
    pub kind: SlotKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl MediaSlotSpec {
    pub fn new(kind: SlotKind) -> MediaSlotSpec {
        MediaSlotSpec { kind, placeholder: None, unknown: Map::new() }
    }
}

/// The size a module is drawn at natively, and how big a pixel is on paper (`SizingSpec`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SizingSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_scale_mm_per_px: Option<f64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ModuleOutput {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A state layer. Version 2 lists the params it owns under `dials`; `params` is the version 1 name,
/// still read.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ModuleLayer {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dials: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<ModuleBlend>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl ModuleLayer {
    /// The params the layer owns, under either name.
    pub fn owned(&self) -> &[String] {
        self.dials.as_deref().or(self.params.as_deref()).unwrap_or(&[])
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleBlend {
    pub input: String,
    pub stops: Vec<BlendStop>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A blend stop: `{ "at": 0, "state": "flat" }` or Dotwork's `[0, "flat"]`. Anything else is kept
/// as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BlendStop {
    At(BlendStopAt),
    Pair(f64, String),
    Raw(Value),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlendStopAt {
    pub at: f64,
    pub state: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl BlendStop {
    /// The position and state, in either spelling.
    pub fn stop(&self) -> Option<(f64, &str)> {
        match self {
            BlendStop::At(stop) => Some((stop.at, stop.state.as_str())),
            BlendStop::Pair(at, state) => Some((*at, state.as_str())),
            BlendStop::Raw(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub schema: String,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub temporal: Temporal,
    pub targets: Vec<EngineTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Vec<ModuleInput>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outputs: Option<Vec<ModuleOutput>>,
    pub params: Vec<ParamSpec>,
    /// In the order the author wrote them; the first is where a new canvas starts.
    #[serde(default)]
    pub presets: KeyedList<PresetSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub states: Option<Vec<StateSpec>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transitions: Option<Vec<TransitionSpec>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<Vec<ModuleLayer>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stages: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizing: Option<SizingSpec>,
    /// A multi-pass GPU pipeline (resources and passes). Kept as written; `dotwork-shader` reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Map<String, Value>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl ModuleManifest {
    /// A `render-module/v2` manifest. Reads straight from the text, so presets keep their order.
    pub fn from_json(text: &str) -> Result<ModuleManifest, SchemaError> {
        #[cfg(feature = "legacy-codecs")]
        {
            Ok(serde_json::from_str(text)?)
        }
        #[cfg(not(feature = "legacy-codecs"))]
        {
            crate::schema::decode::typed(crate::schema::decode::parse(text)?)
        }
    }

    /// Pretty JSON; presets stay in order.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn param(&self, id: &str) -> Option<&ParamSpec> {
        self.params.iter().find(|param| param.id == id)
    }

    /// The first target that runs on this backend.
    pub fn target(&self, backend: &Backend) -> Option<&EngineTarget> {
        self.targets.iter().find(|target| &target.backend == backend)
    }
}
