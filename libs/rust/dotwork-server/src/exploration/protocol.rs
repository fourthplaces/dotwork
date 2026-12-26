//! Universal Creative Engine Exploration & Synthesis Protocol (`v1`).
//!
//! Pure, zero-Studio, zero-workspace-internals seam between:
//! - Clients (Desktop Studio, online iOS / Mobile app, CLI, MCP, external agents)
//! - The Exploration & Workspace Host (`ExplorationService`)
//! - Any creative engine (`Brushwork`, `HTML/CSS`, `Lottie`, `Skin`, `3D`, or custom engines)
//!
//! Encapsulation rules:
//! - Engines implement ONLY two verbs: [`CreativeEngine::describe`] and [`CreativeEngine::explore`].
//! - Engines NEVER receive `SessionStore`, `WorkspaceTransaction`, chat UI objects, local paths,
//!   or provider credentials.
//! - Engines opt into generic services strictly via [`HostCapabilities`].
//! - Only the Workspace Host may promote an immutable candidate revision onto live project state.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Notify;

use crate::designer::VisionImageInput;
use crate::vision::{VisionOp, VisionResult};

/// Wire protocol version for all `exploration.*` commands and fenced event envelopes.
pub const EXPLORATION_PROTOCOL_VERSION: u32 = 1;

/// Semantic input kinds an engine can declare it accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Doodle,
    MotionArrows,
    Image,
    Text,
    Selection,
    Taste,
    Candidate,
}

/// Content-addressed or inline immutable input passed to an exploration run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputRef {
    pub kind: InputKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

/// Declarative control kinds raised by any engine into Chat or Explore bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineControlKind {
    Slider,
    Pills,
    Toggle,
    Color,
    Select,
}

/// Whether dragging/toggling a raised knob updates the live renderer immediately (`live`)
/// or steers the next `explore()` roll (`reroll`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlEffect {
    Live,
    Reroll,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlOption {
    pub value: String,
    pub label: String,
}

/// Engine-declared knob rendered generically by Desktop Chat or Mobile UI (Wall 20 compliant).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineControlSpec {
    pub id: String,
    pub label: String,
    pub kind: EngineControlKind,
    pub effect: ControlEffect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_binding: Option<String>,
    pub default_value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ControlOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountBounds {
    pub default: usize,
    pub min: usize,
    pub max: usize,
}

impl Default for CountBounds {
    fn default() -> Self {
        Self {
            default: 3,
            min: 1,
            max: 8,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteeringCapabilities {
    #[serde(default)]
    pub supports_drift: bool,
    #[serde(default)]
    pub supports_reference_pull: bool,
    #[serde(default)]
    pub supports_selection_scope: bool,
    #[serde(default)]
    pub supports_multi_parent_blend: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineAvailability {
    Available,
    Degraded,
    Unavailable,
}

/// Semantic output guarantees of the host's vision service (never vendor/OS names like CoreML).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionGuarantees {
    pub subject_cutout: bool,
    pub layer_decomposition: bool,
    pub max_layers: usize,
    pub supports_independent_layers: bool,
    /// True when the operator explicitly pinned a specific vision backend (e.g. `DOTWORK_VISION_PROVIDER=qwen`),
    /// signaling engines to honor `run_vision` directly rather than substituting image-edit decomposition.
    #[serde(default)]
    pub vision_provider_pinned: bool,
}

/// Host execution service summary handed to [`CreativeEngine::describe`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeContext {
    pub has_inference: bool,
    pub has_image_generation: bool,
    pub vision: VisionGuarantees,
    pub has_validation: bool,
    pub has_capture: bool,
    #[serde(default)]
    pub client_output_profiles: Vec<String>,
}

/// Creative affordance offer returned by [`CreativeEngine::describe`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineOffer {
    pub target_id: String,
    pub executor_version: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub accepted_inputs: Vec<InputKind>,
    #[serde(default)]
    pub output_profiles: Vec<String>,
    #[serde(default)]
    pub count: CountBounds,
    #[serde(default)]
    pub steering: SteeringCapabilities,
    #[serde(default)]
    pub controls: Vec<EngineControlSpec>,
    pub availability: EngineAvailability,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
}

/// Immutable reference to an existing candidate revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateRef {
    pub candidate_id: String,
    pub revision: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<String>,
}

/// Normalized spatial region (`0.0..=1.0`) for Tap & Speak or canvas pointing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedRegion {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Spatial or structural selection anchor scoped to a single turn.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<NormalizedRegion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Steering parameters passed from Desktop Studio, Mobile, or external agents.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreSteering {
    /// `0.0` (Subtle) .. `0.5` (Balanced) .. `1.0` (Wild).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<f32>,
    /// `0.0` (Hint) .. `1.0` (Literal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_pull: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<SelectionRef>,
    /// Opaque engine-issued [`CheckpointOffer::checkpoint_ref`] to enforce as a preservation lock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_checkpoint: Option<String>,
}

/// Distinguishes creating new candidate identities vs. continuing/upgrading an existing candidate
/// to a higher immutable revision (preventing progressive rug-pulls).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExploreIntent {
    #[default]
    Generate,
    Continue,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExploreFidelity {
    #[default]
    Preview,
    Full,
}

/// Decouples surface dialogue policy from engine synthesis:
/// - `Autonomous` (e.g. Mobile one-tap): LLM uses its best judgment immediately with zero
///   back-and-forth clarifying questions.
/// - `Collaborative` (e.g. Desktop Studio): engine may emit structured [`EngineEvent::Clarifier`]
///   pills to refine style/mood interactively alongside or before rolls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionMode {
    #[default]
    Autonomous,
    Collaborative,
}

/// Compact branch-scoped conversational turn passed to engines for genuine Chat ↔ Engine dialogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchTurn {
    pub role: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation: Option<String>,
    pub timestamp_ms: u64,
}

/// Immutable snapshot of Project Taste Memory handed to engines (never mutated directly by engines).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TasteSnapshot {
    pub version: u64,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub keep: Vec<String>,
    #[serde(default)]
    pub avoid: Vec<String>,
    #[serde(default)]
    pub anchors: Vec<ArtifactRef>,
}

/// Approval-gated Taste Memory proposal emitted by an engine for the Host/user to accept or dismiss.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TasteDelta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_keep: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_avoid: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_patch: Option<String>,
}

/// Semantic request passed to [`CreativeEngine::explore`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreRequest {
    #[serde(default)]
    pub inputs: Vec<InputRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<CandidateRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(default)]
    pub turn_history: Vec<BranchTurn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taste: Option<TasteSnapshot>,
    pub count: usize,
    pub nonce: String,
    #[serde(default)]
    pub intent: ExploreIntent,
    #[serde(default)]
    pub fidelity: ExploreFidelity,
    #[serde(default)]
    pub interaction_mode: InteractionMode,
    #[serde(default)]
    pub steering: ExploreSteering,
    #[serde(default)]
    pub controls: BTreeMap<String, Value>,
    #[serde(default)]
    pub output_profiles: Vec<String>,
    /// Optional user override of the engine's doodle/seed interpretation (e.g. tapping the whisper pill).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation_override: Option<String>,
    /// Optional structured answers to engine-emitted [`EngineEvent::Clarifier`] pills (`clarifierId -> answer`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clarifier_answers: BTreeMap<String, String>,
    /// Optional single-slot filter when retrying just one failed slot (`exploration.retry`) or
    /// when a cross-engine gallery routes one specific slot to this engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_slot: Option<usize>,
    /// Optional existing workspace `.pc` text snapshot (immutable read-only context for engines that
    /// explore variations of an existing screen/selection without mutating the workspace).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_pc_files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactRole {
    Study,
    Poster,
    Playable,
    Source,
    Checkpoint,
}

/// Content-addressed artifact reference. Transfer URLs & auth live strictly outside this struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRef {
    pub digest: String,
    pub media_type: String,
    pub byte_length: usize,
    pub role: ArtifactRole,
    pub format: String,
    pub format_version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateReadiness {
    Study,
    Preview,
    Ready,
}

/// Engine-issued opaque preservation boundary offered on a candidate (e.g. "Keep illustration",
/// "Keep layout", "Keep visual style", "Keep artwork").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointOffer {
    #[serde(rename = "ref")]
    pub checkpoint_ref: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Isolated document/asset payload produced by an engine for a candidate revision.
/// Stored strictly inside the Host's isolated ExplorationStore / private Take — NEVER applied
/// to live workspace state until explicit `exploration.promote`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateDocPatch {
    #[serde(default)]
    pub pc_files: BTreeMap<String, String>,
    /// Additional engine-owned workspace text files (`code/*`, `shaders/*`, `engines/*`) staged &
    /// promoted atomically alongside `.pc` files (e.g. WGSL passes, mixed-media WebGL2/Three.js
    /// `engine.ts`, or `behavior.js` scripts).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_text_files: BTreeMap<String, String>,
    #[serde(default)]
    pub asset_digests: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_pc_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// One immutable candidate revision in an exploration tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub revision: u32,
    pub target_id: String,
    pub label: String,
    pub readiness: CandidateReadiness,
    #[serde(default)]
    pub artifacts: Vec<ArtifactRef>,
    #[serde(default)]
    pub checkpoints: Vec<CheckpointOffer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<EngineControlSpec>,
    pub continuation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_take_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_pc_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_checkpoint: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflectionDiff {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shift: Vec<String>,
}

/// Streamed semantic event emitted by a [`CreativeEngine`] during [`CreativeEngine::explore`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EngineEvent {
    #[serde(rename_all = "camelCase")]
    Progress {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<usize>,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fraction: Option<f32>,
    },
    #[serde(rename_all = "camelCase")]
    Reflection {
        summary: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interpretation: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff: Option<ReflectionDiff>,
        #[serde(default)]
        editable_interpretation: bool,
    },
    #[serde(rename_all = "camelCase")]
    Clarifier {
        id: String,
        question: String,
        #[serde(default)]
        options: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Candidate {
        slot: usize,
        candidate: Candidate,
        /// Stripped by the Host after persisting into isolated storage; never sent raw to clients.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        doc_patch: Option<CandidateDocPatch>,
    },
    #[serde(rename_all = "camelCase")]
    TasteProposal {
        summary: String,
        delta: TasteDelta,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        slot: usize,
        code: String,
        message: String,
        retryable: bool,
    },
    Complete,
}

/// Host-stamped fenced wire envelope broadcast over WS/Channel/HTTP and stored for reconnect replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationEventEnvelope {
    pub protocol_version: u32,
    pub exploration_id: String,
    pub run_id: String,
    pub generation: u64,
    pub sequence: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
    pub attempt: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_revision: Option<u32>,
    pub event: EngineEvent,
}

/// Cooperative cancellation signal propagated through model calls, workers, and slot loops.
#[derive(Debug, Clone, Default)]
pub struct CancellationSignal {
    flag: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl CancellationSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        self.notify.notified().await;
    }
}

/// Per-run execution limits enforced by the Host and respected by engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionBudget {
    pub max_concurrency: usize,
    pub deadline_ms: u64,
}

impl Default for ExecutionBudget {
    fn default() -> Self {
        Self {
            max_concurrency: 3,
            deadline_ms: 120_000,
        }
    }
}

pub type CapInferenceFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>>;
pub type CapImageFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send + 'a>>;
pub type CapVisionFuture<'a> =
    Pin<Box<dyn Future<Output = Result<VisionResult, String>> + Send + 'a>>;
pub type CapCaptureFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send + 'a>>;
pub type CreativeExploreFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Scoped, capability-gated services injected by the Exploration Host into a [`CreativeEngine`].
///
/// Engines opt into ONLY what they need and never see provider credentials, local disk paths,
/// `SessionStore`, or Studio UI state.
pub trait HostCapabilities: Send + Sync {
    /// Read an immutable artifact by digest (from this exploration's scoped store or workspace blobs).
    fn read_artifact(&self, digest: &str) -> Result<(String, Vec<u8>), String>;

    /// Read an immutable candidate revision within the SAME exploration (enables multi-parent
    /// sibling blending like "combine #2's layout with #3's palette" without leaking opaque
    /// artifact semantics into Studio).
    fn read_candidate(&self, _candidate_id: &str, _revision: u32) -> Result<Candidate, String> {
        Err("Candidate lookup unavailable on this HostCapabilities implementation.".to_string())
    }

    /// Persist an immutable artifact (study PNG, poster, compiled bundle, checkpoint JSON) into
    /// workspace-scoped isolated storage and return its content-addressed [`ArtifactRef`].
    fn write_artifact(
        &self,
        bytes: &[u8],
        filename: &str,
        media_type: &str,
        role: ArtifactRole,
        format: &str,
        format_version: u32,
        requires: Vec<String>,
    ) -> Result<ArtifactRef, String>;

    fn has_inference(&self) -> bool;

    fn inference_json<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
    ) -> CapInferenceFuture<'a>;

    fn has_image_generation(&self) -> bool;

    fn generate_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> CapImageFuture<'a>;

    /// Reference-conditioned raster image editing (general-purpose host primitive used by engines
    /// for scoped region edits, subject refinement, and multiplane decomposition).
    fn edit_image<'a>(
        &'a self,
        _prompt: &'a str,
        _reference_images: &'a [VisionImageInput],
    ) -> CapImageFuture<'a> {
        Box::pin(async { Err("Image editing is not supported by this host.".to_string()) })
    }

    fn vision_guarantees(&self) -> VisionGuarantees;

    fn run_vision<'a>(&'a self, op: VisionOp, image_bytes: &'a [u8]) -> CapVisionFuture<'a>;

    /// Side-effect-free validation of candidate `.pc` files (syntax/typecheck/lint).
    fn validate_pc_draft(&self, pc_files: &BTreeMap<String, String>) -> Result<Vec<String>, String>;

    /// Optional headless visual capture for engine self-critique or poster generation.
    fn has_capture(&self) -> bool {
        false
    }

    fn capture_html_preview<'a>(
        &'a self,
        _html: &'a str,
        _width: u32,
        _height: u32,
    ) -> CapCaptureFuture<'a> {
        Box::pin(async { Err("Headless visual capture unavailable on this host.".to_string()) })
    }

    fn cancellation(&self) -> CancellationSignal;

    fn budget(&self) -> ExecutionBudget;

    /// Emit a semantic [`EngineEvent`]. The Host validates fencing, persists milestones/doc patches,
    /// strips internal doc patches, wraps in [`ExplorationEventEnvelope`], and broadcasts.
    fn emit(&self, event: EngineEvent);
}

/// The universal two-verb creative engine seam.
///
/// Implemented identically by Brushwork, HTML/CSS, Lottie, Skin/Shaders, 3D, schema-driven
/// custom engines, and remote out-of-process workers.
pub trait CreativeEngine: Send + Sync {
    fn target_id(&self) -> &str;

    fn describe(&self, ctx: &DescribeContext) -> EngineOffer;

    fn explore<'a>(
        &'a self,
        req: &'a ExploreRequest,
        host: &'a dyn HostCapabilities,
    ) -> CreativeExploreFuture<'a>;
}

#[cfg(test)]
mod hero_contract_tests {
    use super::*;

    /// Minimal host implementing only the required capabilities.
    struct BareHost;

    impl HostCapabilities for BareHost {
        fn read_artifact(&self, _digest: &str) -> Result<(String, Vec<u8>), String> {
            Err("none".to_string())
        }
        fn write_artifact(
            &self,
            _bytes: &[u8],
            _filename: &str,
            _media_type: &str,
            _role: ArtifactRole,
            _format: &str,
            _format_version: u32,
            _requires: Vec<String>,
        ) -> Result<ArtifactRef, String> {
            Err("none".to_string())
        }
        fn has_inference(&self) -> bool {
            false
        }
        fn inference_json<'a>(
            &'a self,
            _system_prompt: &'a str,
            _user_prompt: &'a str,
            _images: &'a [VisionImageInput],
        ) -> CapInferenceFuture<'a> {
            Box::pin(async { Err("none".to_string()) })
        }
        fn has_image_generation(&self) -> bool {
            false
        }
        fn generate_image<'a>(
            &'a self,
            _prompt: &'a str,
            _reference_images: &'a [VisionImageInput],
        ) -> CapImageFuture<'a> {
            Box::pin(async { Err("none".to_string()) })
        }
        fn vision_guarantees(&self) -> VisionGuarantees {
            VisionGuarantees::default()
        }
        fn run_vision<'a>(&'a self, _op: VisionOp, _image_bytes: &'a [u8]) -> CapVisionFuture<'a> {
            Box::pin(async { Err("none".to_string()) })
        }
        fn validate_pc_draft(
            &self,
            _pc_files: &BTreeMap<String, String>,
        ) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
        fn cancellation(&self) -> CancellationSignal {
            CancellationSignal::default()
        }
        fn budget(&self) -> ExecutionBudget {
            ExecutionBudget::default()
        }
        fn emit(&self, _event: EngineEvent) {}
    }

    #[tokio::test]
    async fn edit_image_default_host_capability_is_unsupported() {
        let host: &dyn HostCapabilities = &BareHost;
        let err = host.edit_image("refine subject", &[]).await.unwrap_err();
        assert!(err.contains("not supported by this host"), "{err}");
    }
}
