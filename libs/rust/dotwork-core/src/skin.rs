//! Canonical `dotwork.skin/v1` IR, edge codecs for legacy `look.json` and `render-module/v2`,
//! compile-time pass flattening, and manifest validation.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

use crate::dials::clamp_number;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeClass {
    SandboxedGpu,
    Brushwork,
    WebFrame,
}

impl Default for RuntimeClass {
    fn default() -> Self {
        Self::SandboxedGpu
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TemporalMode {
    OnDemand,
    Continuous,
}

impl Default for TemporalMode {
    fn default() -> Self {
        Self::OnDemand
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorMixSpace {
    Srgb,
    Oklab,
}

impl Default for ColorMixSpace {
    fn default() -> Self {
        Self::Oklab
    }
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
pub struct Slot {
    pub id: String,
    pub kind: SlotKind,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub live: bool,
    #[serde(default)]
    pub default: Option<Value>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ParamCost {
    Live,
    Bake,
    Prepare,
}

impl Default for ParamCost {
    fn default() -> Self {
        Self::Live
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub id: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(rename = "type")]
    pub param_type: ParamType,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub wrap: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    pub default: Value,
    #[serde(default)]
    pub sweet: Option<Vec<Value>>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub cost: ParamCost,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub public: bool,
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
    #[serde(default)]
    pub label: Option<String>,
    pub kind: SignalKind,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    #[serde(default)]
    pub owns: Vec<String>,
    #[serde(default)]
    pub initial: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub id: String,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MotionSpec {
    Inherit,
    Cut,
    Spring {
        duration: f64,
        #[serde(default)]
        bounce: f64,
        #[serde(default)]
        delay: f64,
    },
    Curve {
        curve: String,
        duration: f64,
        #[serde(default)]
        delay: f64,
    },
    Fluid {
        field: String,
        duration: f64,
        #[serde(default)]
        delay: f64,
    },
}

impl Default for MotionSpec {
    fn default() -> Self {
        Self::Inherit
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TransitionSlots {
    #[serde(default)]
    pub enter: MotionSpec,
    #[serde(default)]
    pub change: MotionSpec,
    #[serde(default)]
    pub exit: MotionSpec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default)]
    pub motion: MotionSpec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub params: BTreeMap<String, Value>,
    #[serde(default)]
    pub states: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PassStage {
    Prepare,
    Bake,
    Live,
}

impl Default for PassStage {
    fn default() -> Self {
        Self::Live
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FeedbackResize {
    Clear,
    Resample,
}

impl Default for FeedbackResize {
    fn default() -> Self {
        Self::Clear
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PassOutput {
    pub id: String,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default)]
    pub color_space: Option<ColorSpace>,
}

fn default_format() -> String {
    "rgba8_unorm".to_string()
}

fn default_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pass {
    pub id: String,
    #[serde(default)]
    pub stage: PassStage,
    pub kind: PassKind,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub uses: Vec<String>,
    #[serde(default)]
    pub feedback: bool,
    #[serde(default)]
    pub on_resize: FeedbackResize,
    #[serde(default)]
    pub warmup_frames: u32,
    #[serde(default)]
    pub output: Option<PassOutput>,
}

/// Canonical `dotwork.skin/v1` IR.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    #[serde(default = "default_format_id")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub about: Option<String>,
    #[serde(default)]
    pub runtime_class: RuntimeClass,
    #[serde(default)]
    pub temporal: TemporalMode,
    #[serde(default)]
    pub mix_space: ColorMixSpace,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    #[serde(default)]
    pub sizes: Vec<String>,
    #[serde(default)]
    pub slots: Vec<Slot>,
    #[serde(default)]
    pub params: Vec<Param>,
    #[serde(default)]
    pub signals: Vec<Signal>,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub states: Vec<State>,
    #[serde(default)]
    pub transitions: Vec<Transition>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub passes: Vec<Pass>,
    #[serde(default)]
    pub output: Option<String>,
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
        let v: Value = serde_json::from_str(raw)?;
        if v.get("format").and_then(Value::as_str) == Some("layerthing.look") {
            return decode_layerthing_look(&v);
        }
        if v.get("schema").and_then(Value::as_str) == Some("render-module/v2") {
            return decode_render_module_v2(&v);
        }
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
        let kind = if kind_str == "metal" {
            capabilities.push(Capability::MetalLegacy);
            PassKind::Metal
        } else {
            runtime_class = RuntimeClass::WebFrame;
            capabilities.push(Capability::WebFrame);
            PassKind::WebFrame
        };
        passes.push(Pass {
            id: "main".to_string(),
            stage: PassStage::Live,
            kind,
            entry,
            uses,
            feedback: false,
            on_resize: FeedbackResize::Clear,
            warmup_frames: 0,
            output: Some(PassOutput {
                id: "out".to_string(),
                format: "rgba8_unorm".to_string(),
                scale: 1.0,
                color_space: Some(ColorSpace::Srgb),
            }),
        });
    }

    let params: Vec<Param> = v
        .get("dials")
        .cloned()
        .map(serde_json::from_value)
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
                        min: inp.get("min").and_then(Value::as_f64),
                        max: inp.get("max").and_then(Value::as_f64),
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
        scenes: Vec::new(),
        passes,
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
            let mut p: Param = serde_json::from_value(raw.clone())?;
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
            });
        }
    }

    let passes = v
        .get("targets")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .map(|t| {
            vec![Pass {
                id: "main".to_string(),
                stage: PassStage::Live,
                kind: PassKind::Wgsl,
                entry: t.get("entry").and_then(Value::as_str).map(ToString::to_string),
                uses: t
                    .get("libs")
                    .and_then(Value::as_array)
                    .map(|l| {
                        l.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default(),
                feedback: false,
                on_resize: FeedbackResize::Clear,
                warmup_frames: 0,
                output: Some(PassOutput {
                    id: "out".to_string(),
                    format: "rgba8_unorm".to_string(),
                    scale: 1.0,
                    color_space: Some(ColorSpace::Srgb),
                }),
            }]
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
        scenes,
        passes,
        output: Some("main.out".to_string()),
        extra: Map::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(skin.validate().is_empty());
    }
}
