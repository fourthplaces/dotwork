//! `look.json`: one look, with its dials, inputs, states, transitions, layers and outputs
//! (docs/CONTRACT.md, "look.json"; `Look.swift`).
//!
//! Read the way the macOS app reads it: `format` and `version` may be left out, `null` for an optional
//! key reads as missing, and the size list is read from `sizes` or, when that's missing, from its older
//! name `presets`. Unlike the app, keys this build doesn't know are kept (in `unknown`) instead of
//! dropped, so a look written back loses nothing; the app never writes `look.json` itself.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::decode::{self, SchemaError};

pub const LOOK_FORMAT: &str = "layerthing.look";
pub const LOOK_FILE: &str = "look.json";

fn look_format() -> String {
    LOOK_FORMAT.to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    #[serde(default = "look_format")]
    pub format: String,
    #[serde(default = "decode::first_version")]
    pub version: i64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    pub outputs: Vec<LookOutput>,
    pub dials: Vec<DialSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Vec<InputSpec>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub states: Option<Vec<StateSpec>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transitions: Option<Vec<TransitionSpec>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<Vec<LayerSpec>>,
    /// Size preset ids the look prefers, best first ([`SizePreset`]). Read from `sizes`, or from its
    /// older name `presets` when `sizes` is missing; always written as `sizes`. When a file has both,
    /// `presets` is an unknown key, as it is to the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizes: Option<Vec<String>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Look {
    pub fn new(name: impl Into<String>, outputs: Vec<LookOutput>, dials: Vec<DialSpec>) -> Look {
        Look {
            format: look_format(),
            version: decode::first_version(),
            name: name.into(),
            about: None,
            outputs,
            dials,
            inputs: None,
            states: None,
            transitions: None,
            layers: None,
            sizes: None,
            unknown: Map::new(),
        }
    }

    /// `LookFile.decodeLook`.
    pub fn from_json(text: &str) -> Result<Look, SchemaError> {
        Look::from_value(decode::parse(text)?)
    }

    pub fn from_value(mut value: Value) -> Result<Look, SchemaError> {
        decode::with_header(&mut value, LOOK_FORMAT);
        if let Value::Object(fields) = &mut value {
            if fields.get("sizes").map_or(true, Value::is_null) {
                if let Some(presets) = fields.remove("presets") {
                    fields.insert("sizes".to_string(), presets);
                }
            }
        }
        decode::typed(value)
    }

    /// Reads `look.json` from a look folder (`LookFile.loadLook`).
    pub fn load(folder: &Path) -> Result<Look, SchemaError> {
        Look::from_json(&decode::read_text(&folder.join(LOOK_FILE))?)
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Pretty JSON with sorted keys.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self.to_value()).unwrap_or_default()
    }

    /// The output of that kind, or the first output when `kind` is `None`.
    pub fn output(&self, kind: Option<OutputKind>) -> Option<&LookOutput> {
        match kind {
            None => self.outputs.first(),
            Some(kind) => self.outputs.iter().find(|output| output.kind == kind),
        }
    }

    pub fn dial(&self, id: &str) -> Option<&DialSpec> {
        self.dials.iter().find(|dial| dial.id == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputKind {
    Web,
    Metal,
    Webgl2,
    Webgpu,
    React,
}

impl OutputKind {
    /// Every kind, in the order the validator counts them.
    pub const ALL: [OutputKind; 5] =
        [OutputKind::Web, OutputKind::Metal, OutputKind::Webgl2, OutputKind::Webgpu, OutputKind::React];

    pub fn as_str(self) -> &'static str {
        match self {
            OutputKind::Web => "web",
            OutputKind::Metal => "metal",
            OutputKind::Webgl2 => "webgl2",
            OutputKind::Webgpu => "webgpu",
            OutputKind::React => "react",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LookOutput {
    pub kind: OutputKind,
    /// Path to the entry file, relative to the look folder.
    pub entry: String,
    /// Spice names, prepended in order (Metal) or served under `_spices/` (web).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spices: Option<Vec<String>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl LookOutput {
    pub fn new(kind: OutputKind, entry: impl Into<String>) -> LookOutput {
        LookOutput { kind, entry: entry.into(), spices: None, unknown: Map::new() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DialType {
    Number,
    Color,
    Bool,
    Choice,
    Seed,
}

impl DialType {
    pub fn as_str(self) -> &'static str {
        match self {
            DialType::Number => "number",
            DialType::Color => "color",
            DialType::Bool => "bool",
            DialType::Choice => "choice",
            DialType::Seed => "seed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub kind: DialType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Any JSON: the validator says when it doesn't suit the dial's type.
    pub default: Value,
    /// Where a roll lands. number: `[lo, hi]`; color: a list of hex; choice: a list of options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sweet: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// `"live"` (the default), `"rebake"`, or a word the look explains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    /// One line on what the dial does, shown as the help tag on its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl DialSpec {
    pub fn new(id: impl Into<String>, kind: DialType, default: Value) -> DialSpec {
        DialSpec {
            id: id.into(),
            label: None,
            kind,
            min: None,
            max: None,
            step: None,
            default,
            sweet: None,
            options: None,
            group: None,
            cost: None,
            hidden: None,
            help: None,
            unknown: Map::new(),
        }
    }

    /// The label, or the id in sentence case.
    pub fn display_label(&self) -> String {
        self.label.clone().unwrap_or_else(|| label_from_id(&self.id))
    }

    pub fn is_live(&self) -> bool {
        self.cost.as_deref().map_or(true, |cost| cost == "live")
    }
}

open_enum! {
    /// What kind of input a look takes. A kind this build doesn't know reads as `Other` with its text,
    /// so the file still opens and the validator can name it.
    pub enum InputKind {
        Image => "image",
        Number => "number",
        Choice => "choice",
        Trigger => "trigger",
        Bool => "bool",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputSpec {
    pub id: String,
    pub kind: InputKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    /// Number inputs only. Missing means 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl InputSpec {
    pub fn display_label(&self) -> String {
        self.label.clone().unwrap_or_else(|| label_from_id(&self.id))
    }
}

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

/// A separate state machine that owns some dials and runs at the same time as the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub dials: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    /// A number input that blends between states directly (scroll), with no clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<BlendSpec>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl LayerSpec {
    pub fn display_label(&self) -> String {
        self.label.clone().unwrap_or_else(|| label_from_id(&self.id))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlendSpec {
    pub input: String,
    /// The state at each input value, e.g. `[[0, "closed"], [1, "open"]]`. Kept as JSON so the
    /// validator can name a stop that isn't `[position, "state"]`.
    pub stops: Vec<Vec<Value>>,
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

/// A canvas size a look can ask for (`SizePreset.all`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub width: f64,
    pub height: f64,
}

impl SizePreset {
    const fn new(id: &'static str, label: &'static str, width: f64, height: f64) -> SizePreset {
        SizePreset { id, label, width, height }
    }

    pub const ALL: [SizePreset; 13] = [
        SizePreset::new("1:1", "Square", 1080.0, 1080.0),
        SizePreset::new("4:5", "Portrait 4:5", 1080.0, 1350.0),
        SizePreset::new("9:16", "Story 9:16", 1080.0, 1920.0),
        SizePreset::new("16:9", "Wide 16:9", 1920.0, 1080.0),
        SizePreset::new("3:2", "Landscape 3:2", 1620.0, 1080.0),
        SizePreset::new("2:3", "Portrait 2:3", 1080.0, 1620.0),
        SizePreset::new("iphone", "iPhone Pro", 1179.0, 2556.0),
        SizePreset::new("iphone-se", "iPhone SE", 750.0, 1334.0),
        SizePreset::new("og", "Link Preview", 1200.0, 630.0),
        // Paper, portrait, at 300 pixels per inch.
        SizePreset::new("a4", "A4", 2480.0, 3508.0),
        SizePreset::new("a3", "A3", 3508.0, 4961.0),
        SizePreset::new("letter", "US Letter", 2550.0, 3300.0),
        SizePreset::new("tabloid", "Tabloid", 3300.0, 5100.0),
    ];

    pub fn named(id: &str) -> Option<SizePreset> {
        SizePreset::ALL.iter().copied().find(|preset| preset.id == id)
    }
}
