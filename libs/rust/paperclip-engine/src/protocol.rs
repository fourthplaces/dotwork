//! Universal Paperclip rendering engine protocol types.
//!
//! Shared across `html`, `dotwork/skin`, `dotwork/brushwork`, and any third-party/custom
//! rendering engine embedded in a designer shell. Zero DOM, zero WebGL, zero Dotwork runtime
//! dependencies (`serde` + `serde_json` + `paperclip` only).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Axis-aligned bounding box in frame-local logical pixels (unzoomed artboard coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Box2D {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Optional CSS/layout box insets (padding, margin, border) for spacing guides.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxInsets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// Live geometry readout emitted by any rendering engine (`getFrameRects` generalized).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRect {
    pub node_id: String,
    pub source_id: String,
    pub bounds: Box2D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<BoxInsets>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<BoxInsets>,
    #[serde(default)]
    pub z_order: i32,
}

/// Engine-neutral rendered tree node carrying orthogonal identity domains:
/// - `id`: unique runtime instance ID inside the frame
/// - `source_id`: provenance back to the `.pc` AST node
/// - `instance_id`: optional call-site chain for instance-scoped `override` edits
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderedNode {
    pub id: String,
    pub source_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    pub label: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mount_target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<RenderedNode>,
}

/// On-demand live computed property readout for a selected or inspected node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputedNodeState {
    pub node_id: String,
    pub source_id: String,
    #[serde(default)]
    pub properties: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_variants: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_tokens: BTreeMap<String, Value>,
}

/// Time/simulation model advertised by a rendering engine so timelines, filmstrip capture,
/// and video/GIF exporters behave deterministically across static UI, shaders, and simulations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClockModel {
    /// Static or event-driven layout (`html`, `ui`, print): 0fps until edited or interacted with.
    #[default]
    Static,
    /// Stateless-in-time (`dotwork/skin`, keyframed motion): instantaneous seek to any `t`.
    Scrubbable,
    /// Stateful frame-to-frame simulation (`dotwork/brushwork`, fluid/game engines): needs `reset` + fixed `step(dt)`.
    Simulation,
}

/// Mount surface type required by a rendering engine inside a Designer stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EngineSurfaceKind {
    /// DOM / Shadow-DOM / custom element container (`html` and generic custom engines).
    #[default]
    Dom,
    /// Dedicated `<canvas>` surface (WebGL2 / WebGPU / 2D canvas engines).
    Canvas,
    /// Remote or offscreen-streamed native renderer (SwiftUI, Compose, 3D IPC).
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineModeSpec {
    pub id: String,
    pub label: String,
    pub pointer: String,
    pub clock: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInteractionCapabilities {
    pub hit_test: bool,
    pub drill_in: bool,
    pub geometry_cadence: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measurements: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drop_placements: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCompositionCapabilities {
    pub mountable: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepts_child_targets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intrinsic_aspect: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentPreviewPolicy {
    pub poster: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster_time: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settle_steps: Option<u32>,
    pub cost: String,
}

/// Declarative capability flags advertised by every registered rendering engine so the
/// Designer shell enables/disables affordances without hardcoded engine name checks.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCapabilities {
    pub target_id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plural_label: Option<String>,
    #[serde(default)]
    pub surface_kind: EngineSurfaceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_entry_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_element_tag: Option<String>,
    #[serde(default)]
    pub clock_model: ClockModel,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<EngineModeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interaction: Option<EngineInteractionCapabilities>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<EngineCompositionCapabilities>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_policy: Option<ComponentPreviewPolicy>,
    pub supports_node_rects: bool,
    pub supports_computed_props: bool,
    pub supports_variants: bool,
    pub supports_timeline: bool,
    pub supports_scenes: bool,
    pub supports_drivers: bool,
    pub supports_cues: bool,
    pub supports_roll_sweep: bool,
    pub supports_cutout: bool,
    pub supports_multi_surface: bool,
    pub supports_child_mounts: bool,
    pub supports_bundle_export: bool,
}

/// Unified compiled payload returned by any `PaperclipTargetEngine`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCompileOutput {
    pub target_id: String,
    pub capabilities: EngineCapabilities,
    pub nodes: Vec<RenderedNode>,
    pub payload: Value,
}
