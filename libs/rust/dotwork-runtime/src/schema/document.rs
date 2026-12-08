//! Dotwork documents (libs/render-host/src/runtime/types.ts): `render-document/v2` (a DAG of module
//! nodes behind a public interface, with scenes, cues and drivers), the studio's working copy, the
//! published `render-bundle/v2`, and a multi-canvas project.
//!
//! The wire keys are snake_case, as the TypeScript and WASM hosts write them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::schema::decode::SchemaError;
use crate::schema::module::ModuleManifest;

pub const RENDER_DOCUMENT_SCHEMA: &str = "render-document/v2";
pub const PUBLISHED_BUNDLE_SCHEMA: &str = "render-bundle/v2";
pub const RENDER_PROJECT_SCHEMA: &str = "render-project/v2";

/// A node's param: `{ "node": "main", "param": "ink" }`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParamTarget {
    pub node: String,
    pub param: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl ParamTarget {
    pub fn new(node: impl Into<String>, param: impl Into<String>) -> ParamTarget {
        ParamTarget { node: node.into(), param: param.into(), unknown: Map::new() }
    }
}

/// A node's port: `{ "node": "main", "port": "out" }`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PortRef {
    pub node: String,
    pub port: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl PortRef {
    pub fn new(node: impl Into<String>, port: impl Into<String>) -> PortRef {
        PortRef { node: node.into(), port: port.into(), unknown: Map::new() }
    }
}

/// One module instance in the graph (`GraphNode` in types.ts).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DocumentNode {
    pub id: String,
    pub module: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Values that differ from the preset or the module's defaults.
    #[serde(default)]
    pub params: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// One node's output surface piped into another node's input port.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DocumentEdge {
    pub from: PortRef,
    pub to: PortRef,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

open_enum! {
    pub enum SlotKind {
        Text => "text",
        Image => "image",
        Mask => "mask",
        Mesh => "mesh",
        Unknown => "unknown",
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicParam {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub target: ParamTarget,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicRole {
    pub role: String,
    #[serde(default)]
    pub targets: Vec<ParamTarget>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublicSlot {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub kind: SlotKind,
    pub target: PortRef,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicCue {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicDriver {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub kind: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// What a host may touch: params, colour roles, medium slots, cues and drivers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicInterface {
    #[serde(default)]
    pub params: Vec<PublicParam>,
    #[serde(default)]
    pub roles: Vec<PublicRole>,
    #[serde(default)]
    pub slots: Vec<PublicSlot>,
    #[serde(default)]
    pub cues: Vec<PublicCue>,
    #[serde(default)]
    pub drivers: Vec<PublicDriver>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A named scene: overrides of node params and layer states.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub body: SceneBody,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// `{ "kind": "overrides", "params": { node: { param: value } }, "states": { node: { layer: state } } }`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SceneBody {
    pub kind: String,
    #[serde(default)]
    pub params: BTreeMap<String, Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub states: Option<BTreeMap<String, BTreeMap<String, String>>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

open_enum! {
    pub enum CueCrossing {
        Forward => "forward",
        Backward => "backward",
        Both => "both",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Fires when a driver crosses this progress.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_progress: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crossing: Option<CueCrossing>,
    pub action: CueAction,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// `{ "action": "trigger_input", "node": "main", "input": "tap" }`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CueAction {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A continuous input (scroll, pointer, audio) mapped onto one param.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriverBinding {
    pub id: String,
    pub driver: String,
    pub kind: String,
    pub target: ParamTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<DriverFilter>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// `{ "filter": "lag", "attack_secs": 0.12, "release_secs": 0.12 }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriverFilter {
    pub filter: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_secs: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_secs: Option<f64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// `render-document/v2`: module nodes, the edges between them (a DAG), which node's port is the
/// picture, and what a host may touch.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RenderDocument {
    /// `render-document/v2`. A document inside an older project may leave it out.
    #[serde(default)]
    pub schema: String,
    pub id: String,
    pub nodes: Vec<DocumentNode>,
    #[serde(default)]
    pub edges: Vec<DocumentEdge>,
    pub output: PortRef,
    #[serde(default)]
    pub interface: PublicInterface,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub cues: Vec<Cue>,
    #[serde(default)]
    pub drivers: Vec<DriverBinding>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl RenderDocument {
    pub fn from_json(text: &str) -> Result<RenderDocument, SchemaError> {
        #[cfg(feature = "legacy-codecs")]
        {
            Ok(serde_json::from_str(text)?)
        }
        #[cfg(not(feature = "legacy-codecs"))]
        {
            crate::schema::decode::typed(crate::schema::decode::parse(text)?)
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn node(&self, id: &str) -> Option<&DocumentNode> {
        self.nodes.iter().find(|node| node.id == id)
    }
}

/// A value of a param, tagged with its kind (`ParamValue`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum ParamValue {
    Float(f64),
    Bool(bool),
    Color(String),
    Choice(String),
    Seed(String),
    Vec2([f64; 2]),
    Vec3([f64; 3]),
    Camera3d(Map<String, Value>),
}

open_enum! {
    /// Who made a mark, a message or a candidate.
    pub enum Origin {
        Human => "human",
        Ai => "ai",
        Remote => "remote",
        SystemCache => "system_cache",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SketchGeometry {
    Stroke { points: Vec<[f64; 2]> },
    DirectedPath { points: Vec<[f64; 2]> },
    Swirl { center: [f64; 2], radius: f64, turns: f64 },
    Region { bounds: [f64; 4] },
    Point { pos: [f64; 2] },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SketchMark {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub geometry: SketchGeometry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attrs: Option<Map<String, Value>>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "projection", rename_all = "snake_case")]
pub enum ReadingProjection {
    StartEndVec2ToParam { target: ParamTarget },
    BoundsCenterToParam { target: ParamTarget },
    LengthToScalar { target: ParamTarget, scale: f64 },
}

/// A sketch mark read as a param value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingBinding {
    pub id: String,
    pub mark_id: String,
    pub projection: ReadingProjection,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "anchor", rename_all = "snake_case")]
pub enum AnnotationAnchor {
    Rect { bounds: [f64; 4] },
    Point { pos: [f64; 2] },
    Node { node: String },
    Mark { mark: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnotationMessage {
    pub id: String,
    pub author: String,
    pub origin: Origin,
    pub body: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub id: String,
    pub anchor: AnnotationAnchor,
    #[serde(default)]
    pub messages: Vec<AnnotationMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// A proposed set of param changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub label: String,
    pub origin: Origin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub patches: Map<String, Value>,
    #[serde(default)]
    pub explored_outside_sweet: bool,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// The studio's working copy of a document: the published document plus marks, notes, readings,
/// candidates and locks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioDocument {
    pub revision: u64,
    pub published: RenderDocument,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch_marks: Option<BTreeMap<String, SketchMark>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations: Option<BTreeMap<String, Annotation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readings: Option<BTreeMap<String, ReadingBinding>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidates: Option<BTreeMap<String, Candidate>>,
    #[serde(default)]
    pub locked_params: Vec<ParamTarget>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// Compiled shaders per target: WGSL (WebGPU), GLSL ES 3.00 (WebGL2 and the Android OpenGL ES
/// fallback), Metal Shading Language (Apple) and Vulkan SPIR-V (Android).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ShaderTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glsl_es300: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metal_msl: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wgsl: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spirv: Option<SpirvTarget>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// The magic number every SPIR-V module starts with (SPIR-V specification, section 3.1).
pub const SPIRV_MAGIC: u32 = 0x0723_0203;

/// The media type of a SPIR-V binary asset in a `.dotwork`: the module's words, little-endian.
pub const SPIRV_MIME_TYPE: &str = "application/spirv";

/// A SPIR-V module: its 32-bit words inline, as dotwork-shader's `targets.spirv` writes them, or,
/// inside a `.dotwork`, a reference to the binary asset that holds them (content-addressed,
/// little-endian, [`SPIRV_MIME_TYPE`]). Any other shape is kept as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SpirvTarget {
    Words(Vec<u32>),
    Asset(SpirvAsset),
    Other(Value),
}

/// `{ "asset": "<key in baked.assets>", "words": <count> }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpirvAsset {
    pub asset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<u64>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl SpirvTarget {
    /// The words as the binary asset stores them: each word little-endian, in order.
    pub fn words_to_bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    /// The words of a SPIR-V binary asset, checked: a whole number of 32-bit words, at least the
    /// five-word header, starting with [`SPIRV_MAGIC`].
    pub fn bytes_to_words(bytes: &[u8]) -> Result<Vec<u32>, String> {
        if bytes.len() % 4 != 0 {
            return Err(format!("A SPIR-V binary is a whole number of 4-byte words; this one is {} bytes.", bytes.len()));
        }
        let words: Vec<u32> =
            bytes.chunks_exact(4).map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]])).collect();
        Self::check_words(&words)?;
        Ok(words)
    }

    /// At least the five-word header, starting with the magic number in this byte order.
    pub fn check_words(words: &[u32]) -> Result<(), String> {
        if words.len() < 5 {
            return Err(format!("A SPIR-V module has a five-word header; this one has {} words.", words.len()));
        }
        if words[0] != SPIRV_MAGIC {
            return Err(format!(
                "A SPIR-V module starts with the magic number 0x07230203; this one starts with {:#010x}.",
                words[0]
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CompiledShaderBundle {
    pub targets: ShaderTargets,
    #[serde(default)]
    pub entry_points: Vec<String>,
    /// Optional recipe pass metadata (`{id, output: {id, format, scale, color_space}, feedback}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<Value>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BundledAsset {
    pub mime_type: String,
    pub data_base64: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// `render-bundle/v2`: a document with every module, compiled shader and asset it needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublishedBundle {
    pub schema: String,
    pub document: RenderDocument,
    #[serde(default)]
    pub modules: BTreeMap<String, ModuleManifest>,
    #[serde(default)]
    pub shaders: BTreeMap<String, CompiledShaderBundle>,
    #[serde(default)]
    pub assets: BTreeMap<String, BundledAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_assets: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl PublishedBundle {
    pub fn from_json(text: &str) -> Result<PublishedBundle, SchemaError> {
        #[cfg(feature = "legacy-codecs")]
        {
            Ok(serde_json::from_str(text)?)
        }
        #[cfg(not(feature = "legacy-codecs"))]
        {
            crate::schema::decode::typed(crate::schema::decode::parse(text)?)
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

open_enum! {
    pub enum SceneTransitionMode {
        Auto => "auto",
        NativeEngine => "native_engine",
        CrossDissolve => "cross_dissolve",
        Cut => "cut",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasTransition {
    pub duration_secs: f64,
    pub mode: SceneTransitionMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasPart {
    pub id: String,
    pub label: String,
    pub at_fraction: f64,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SequenceItem {
    pub canvas_id: String,
    pub hold_secs: f64,
    pub transition_out: CanvasTransition,
    #[serde(default)]
    pub parts: Vec<CanvasPart>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProjectSequence {
    #[serde(default)]
    pub items: Vec<SequenceItem>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectViewport {
    pub center: [f64; 2],
    pub zoom: f64,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectCanvas {
    pub id: String,
    pub title: String,
    pub position: [f64; 2],
    pub size: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_profile: Option<String>,
    pub document: RenderDocument,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// Several canvases, each with its own document, and an optional sequence that plays them in turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderProject {
    /// Older projects may leave it out; [`crate::schema::upgrade_project_json`] writes the current one.
    #[serde(default)]
    pub schema: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub canvases: Vec<ProjectCanvas>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<ProjectSequence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<ProjectViewport>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}
