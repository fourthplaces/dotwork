//! Universal Paperclip rendering engine protocol types.
//!
//! Shared across `html`, `dotwork/skin`, `dotwork/brushwork`, and any third-party/custom
//! rendering engine embedded in a designer shell. Zero DOM, zero WebGL, zero Dotwork runtime
//! dependencies (`serde` + `serde_json` + `paperclip` only).

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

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

/// Content-addressed identity for a compiled cross-target component artifact (compile dedupe key).
/// Separate from a mount's per-instance `virt_id` so two mounts of the same component share one
/// compiled artifact while keeping completely independent runtime state, overrides, and scopes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactKey {
    pub source_file: String,
    pub component_name: String,
    pub content_hash: String,
}

impl ArtifactKey {
    pub fn canonical_string(&self) -> String {
        format!(
            "{}::{}#{}",
            self.source_file, self.component_name, self.content_hash
        )
    }

    pub fn lookup_key(&self) -> String {
        format!("{}::{}", self.source_file, self.component_name)
    }
}

/// Engine-neutral source of a value passed across a cross-target mount boundary.
/// Zero CSS `var(--...)` syntax crosses this boundary — canonical token IDs do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BindingSource {
    /// Static resolved literal (e.g. `148`, `"calm"`, `#ff5a93`).
    Literal { value: Value },
    /// Bound to a shared untargeted token by canonical token ID (plus resolved base fallback).
    Token { id: String, fallback: Value },
    /// Bound to an enclosing host component `prop` (threaded dynamically at runtime).
    HostProp { prop: String, fallback: Value },
}

/// Pinned variant activation passed statically at a cross-target mount call-site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VariantPin {
    /// Classic boolean variant pin (`cyanWake: true`).
    On { active: bool },
    /// Exclusive variant group state pin (`mood: "calm"`).
    State { state: String },
}

/// One typed parameter advertised by a child engine's [`MountInterface`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MountParamSpec {
    /// Canonical `.pc` prop path (`flow.lines`, `density`, `ink.lines`).
    pub name: String,
    /// Optional engine-local binding key (`bind` constraint, owned by the child engine).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<String>,
    /// Inferred or declared type (`number`, `color`, `string`, `bool`, `seed`, etc.).
    pub param_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// Generic Paperclip `PropDecl.constraints` forwarded verbatim (e.g. `role`, `range`, `step`, `label`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub constraints: BTreeMap<String, Value>,
}

/// One variant advertised by a child engine's [`MountInterface`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MountVariantSpec {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
}

/// Per-component sizing rule advertised by a compiled mounted component so the enclosing host
/// adapts or fits the mount's backing buffer cleanly with zero distortion and zero designer branching.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum MountSizing {
    /// Component adapts its projection/layout dynamically to any container `(width, height)` 1:1.
    Responsive {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_width: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_height: Option<f64>,
    },
    /// Component renders at an intrinsic aspect ratio; host fits via `contain` or `cover` (never stretched).
    FixedAspect {
        aspect: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fit: Option<String>,
    },
    /// Component renders at an explicit pixel size; host fits via `contain` or `cover` (never stretched).
    FixedSize {
        width: f64,
        height: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fit: Option<String>,
    },
}

/// Child-engine-owned public interface for a mountable component.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MountInterface {
    pub target_id: String,
    pub component_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizing: Option<MountSizing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<MountParamSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<MountVariantSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<String>,
}

/// Precompiled cross-target child artifact attached to a parent [`EngineCompileOutput`].
/// A failed child compile records per-artifact `error` / `diagnostics` without failing the parent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledMountArtifact {
    pub artifact_key: ArtifactKey,
    pub target_id: String,
    pub capabilities: EngineCapabilities,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<RenderedNode>,
    pub payload: Value,
    pub interface: MountInterface,
    /// Resolved canonical token values per active canonical doc variant ID (`""` = base defaults).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub token_matrix: BTreeMap<String, BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<crate::Diagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// True when the child `.pc` file lives outside the opened writable workspace root
    /// (e.g. a shared design-system package); Studio blocks source mutations on drill-in.
    #[serde(default)]
    pub read_only: bool,
}

/// Type-erased, target-owned typed output carried alongside JSON [`EngineCompileOutput::payload`]
/// so in-process Rust hosts (e.g. `dotwork-server` seeding `html_cache`) never have to clone and
/// deserialize `payload: serde_json::Value` back into Rust structs.
#[derive(Clone, Default)]
pub struct EngineTypedPayload(Option<Arc<dyn Any + Send + Sync>>);

impl EngineTypedPayload {
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self(Some(Arc::new(value)))
    }

    pub fn downcast_ref<T: Any + Send + Sync>(&self) -> Option<&T> {
        self.0.as_ref()?.downcast_ref::<T>()
    }

    /// Take ownership of the typed payload if this handle is unique, or clone it otherwise.
    pub fn take_owned<T: Any + Send + Sync + Clone>(&mut self) -> Option<T> {
        let arc = self.0.take()?;
        match arc.downcast::<T>() {
            Ok(typed) => Some(Arc::try_unwrap(typed).unwrap_or_else(|a| (*a).clone())),
            Err(orig) => {
                self.0 = Some(orig);
                None
            }
        }
    }
}

impl fmt::Debug for EngineTypedPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("EngineTypedPayload")
            .field(&self.0.is_some())
            .finish()
    }
}

impl PartialEq for EngineTypedPayload {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// Unified compiled payload returned by any `PaperclipTargetEngine`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCompileOutput {
    pub target_id: String,
    pub capabilities: EngineCapabilities,
    pub nodes: Vec<RenderedNode>,
    pub payload: Value,
    /// Cross-target child artifacts compiled alongside this entry (keyed by `ArtifactKey::lookup_key`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mounted_artifacts: BTreeMap<String, CompiledMountArtifact>,
    /// Optional target-native Rust output (never serialized; avoids JSON round-trips in-process).
    #[serde(skip)]
    pub typed_payload: EngineTypedPayload,
}
