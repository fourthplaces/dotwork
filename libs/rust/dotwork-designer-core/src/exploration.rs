//! Pure, zero-I/O, engine-agnostic Creative Exploration state machine shared identically
//! across Web Studio (WASM) and Native Apple SwiftUI/Metal (C-ABI FFI).
//!
//! Architectural guarantees:
//! - Knows ZERO concrete engine IDs (Brushwork, HTML, Lottie, 3D, Audio, Shaders, etc.).
//! - Generation fencing: late events from superseded rolls never clobber active slots.
//! - Zero progressive rug-pulls: `displayed_revision` stays pinned while background `continue`
//!   upgrades advance `latest_revision` (UI offers Compare / Switch).
//! - Raised Chat knobs partition cleanly into `live` (60–120Hz local renderer scrub) vs
//!   `reroll` (sent on the next `exploration.start`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplorationInputKind {
    Doodle,
    Image,
    Text,
    MotionArrows,
    Selection,
    Candidate,
    Taste,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineControlKind {
    Slider,
    Toggle,
    Select,
    Pills,
    Color,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlEffect {
    Live,
    Reroll,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineControlSpec {
    pub id: String,
    pub label: String,
    pub kind: EngineControlKind,
    pub effect: ControlEffect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_binding: Option<String>,
    #[serde(default)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountBounds {
    pub default: usize,
    pub min: usize,
    pub max: usize,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineAvailability {
    Available,
    Degraded,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineOffer {
    pub target_id: String,
    pub executor_version: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub accepted_inputs: Vec<ExplorationInputKind>,
    #[serde(default)]
    pub output_profiles: Vec<String>,
    pub count: CountBounds,
    #[serde(default)]
    pub steering: SteeringCapabilities,
    #[serde(default)]
    pub controls: Vec<EngineControlSpec>,
    pub availability: EngineAvailability,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationSelectionRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<NormalizedRegion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationInputRef {
    pub kind: ExplorationInputKind,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactRole {
    Study,
    Playable,
    Poster,
    Source,
    Checkpoint,
    Metadata,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationArtifactRef {
    pub digest: String,
    pub media_type: String,
    pub byte_length: usize,
    pub role: ArtifactRole,
    pub format: String,
    pub format_version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationCheckpointOffer {
    #[serde(rename = "ref")]
    pub checkpoint_ref: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateReadiness {
    Study,
    Preview,
    Ready,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationCandidate {
    pub id: String,
    pub revision: u32,
    pub target_id: String,
    pub label: String,
    pub readiness: CandidateReadiness,
    #[serde(default)]
    pub artifacts: Vec<ExplorationArtifactRef>,
    #[serde(default)]
    pub checkpoints: Vec<ExplorationCheckpointOffer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<EngineControlSpec>,
    pub continuation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_take_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_checkpoint: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationReflectionDiff {
    #[serde(default)]
    pub cut: Vec<String>,
    #[serde(default)]
    pub keep: Vec<String>,
    #[serde(default)]
    pub shift: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationTasteSnapshot {
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub keep: Vec<String>,
    #[serde(default)]
    pub avoid: Vec<String>,
    #[serde(default)]
    pub anchors: Vec<ExplorationArtifactRef>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationTasteDelta {
    #[serde(default)]
    pub add_keep: Vec<String>,
    #[serde(default)]
    pub add_avoid: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_patch: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplorationSlotStatus {
    Queued,
    Running,
    Ready,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationSlotRecord {
    pub slot: usize,
    pub attempt: u32,
    pub status: ExplorationSlotStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartExplorationAck {
    pub protocol_version: u32,
    pub exploration_id: String,
    pub run_id: String,
    pub generation: u64,
    pub target_id: String,
    pub intent: ExploreIntent,
    pub fidelity: ExploreFidelity,
    #[serde(default)]
    pub slots: Vec<ExplorationSlotRecord>,
    pub base_epoch: u64,
    pub base_rev: u64,
    pub base_tree_sha256: String,
    #[serde(default)]
    pub idempotent_replay: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromoteReceipt {
    pub exploration_id: String,
    pub candidate_id: String,
    pub candidate_revision: u32,
    pub committed_rev: u64,
    pub committed_tree_sha256: String,
    pub promoted_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ExplorationEngineEvent {
    #[serde(rename_all = "camelCase")]
    Progress {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<usize>,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fraction: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    Reflection {
        summary: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interpretation: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff: Option<ExplorationReflectionDiff>,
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
        candidate: ExplorationCandidate,
    },
    #[serde(rename_all = "camelCase")]
    TasteProposal {
        summary: String,
        delta: ExplorationTasteDelta,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        slot: usize,
        code: String,
        message: String,
        #[serde(default)]
        retryable: bool,
    },
    Complete,
}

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
    pub event: ExplorationEngineEvent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationCandidateTrack {
    pub candidate_id: String,
    pub revisions: Vec<ExplorationCandidate>,
    /// Revision currently displayed/inspected — NEVER silently rug-pulled!
    pub displayed_revision: u32,
    /// Highest immutable revision produced so far.
    pub latest_revision: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationReflectionState {
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<ExplorationReflectionDiff>,
    #[serde(default)]
    pub editable_interpretation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationClarifierState {
    pub id: String,
    pub question: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationTasteProposalState {
    pub summary: String,
    pub delta: ExplorationTasteDelta,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotProgressState {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationUiState {
    #[serde(default)]
    pub offers: Vec<EngineOffer>,
    #[serde(default)]
    pub selected_target_id: Option<String>,
    #[serde(default)]
    pub exploration_id: Option<String>,
    #[serde(default)]
    pub active_run_id: Option<String>,
    #[serde(default)]
    pub active_generation: u64,
    #[serde(default)]
    pub latest_sequence: u64,
    #[serde(default = "default_count")]
    pub count: usize,
    #[serde(default = "default_drift")]
    pub drift: f64,
    #[serde(default = "default_reference_pull")]
    pub reference_pull: f64,
    /// True once the user has chosen `reference_pull`, even if they chose the default value.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reference_pull_explicit: bool,
    #[serde(default)]
    pub selection_scope: Option<ExplorationSelectionRef>,
    #[serde(default)]
    pub active_checkpoint_lock: Option<String>,
    #[serde(default)]
    pub focused_candidate_id: Option<String>,
    #[serde(default)]
    pub control_values: BTreeMap<String, Value>,
    #[serde(default)]
    pub slots: Vec<ExplorationSlotRecord>,
    #[serde(default)]
    pub slot_progress: BTreeMap<String, SlotProgressState>,
    #[serde(default)]
    pub candidates: BTreeMap<String, ExplorationCandidateTrack>,
    #[serde(default)]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub reflection: Option<ExplorationReflectionState>,
    #[serde(default)]
    pub clarifier: Option<ExplorationClarifierState>,
    #[serde(default)]
    pub taste: ExplorationTasteSnapshot,
    #[serde(default)]
    pub pending_taste_proposal: Option<ExplorationTasteProposalState>,
    #[serde(default)]
    pub last_promotion: Option<PromoteReceipt>,
}

fn default_count() -> usize {
    3
}
fn default_drift() -> f64 {
    0.45
}
fn default_reference_pull() -> f64 {
    0.4
}

impl Default for ExplorationUiState {
    fn default() -> Self {
        Self {
            offers: Vec::new(),
            selected_target_id: None,
            exploration_id: None,
            active_run_id: None,
            active_generation: 0,
            latest_sequence: 0,
            count: default_count(),
            drift: default_drift(),
            reference_pull: default_reference_pull(),
            reference_pull_explicit: false,
            selection_scope: None,
            active_checkpoint_lock: None,
            focused_candidate_id: None,
            control_values: BTreeMap::new(),
            slots: Vec::new(),
            slot_progress: BTreeMap::new(),
            candidates: BTreeMap::new(),
            favorites: Vec::new(),
            reflection: None,
            clarifier: None,
            taste: ExplorationTasteSnapshot::default(),
            pending_taste_proposal: None,
            last_promotion: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ExplorationUiEvent {
    #[serde(rename = "exploration/described", rename_all = "camelCase")]
    Described {
        offers: Vec<EngineOffer>,
        #[serde(default)]
        active_target: Option<String>,
        #[serde(default)]
        taste: Option<ExplorationTasteSnapshot>,
    },
    #[serde(rename = "exploration/targetSelected", rename_all = "camelCase")]
    TargetSelected { target_id: String },
    #[serde(rename = "exploration/started", rename_all = "camelCase")]
    Started { ack: StartExplorationAck },
    #[serde(rename = "exploration/envelopeReceived", rename_all = "camelCase")]
    EnvelopeReceived { envelope: ExplorationEventEnvelope },
    #[serde(rename = "exploration/candidateFocused", rename_all = "camelCase")]
    CandidateFocused {
        #[serde(default)]
        candidate_id: Option<String>,
    },
    #[serde(
        rename = "exploration/displayedRevisionSelected",
        rename_all = "camelCase"
    )]
    DisplayedRevisionSelected { candidate_id: String, revision: u32 },
    #[serde(rename = "exploration/controlChanged", rename_all = "camelCase")]
    ControlChanged { control_id: String, value: Value },
    #[serde(rename = "exploration/steeringChanged", rename_all = "camelCase")]
    SteeringChanged {
        #[serde(default)]
        count: Option<usize>,
        #[serde(default)]
        drift: Option<f64>,
        #[serde(default)]
        reference_pull: Option<f64>,
        #[serde(default)]
        selection_scope: Option<Option<ExplorationSelectionRef>>,
    },
    #[serde(
        rename = "exploration/checkpointLockSelected",
        rename_all = "camelCase"
    )]
    CheckpointLockSelected {
        #[serde(default)]
        checkpoint_ref: Option<String>,
    },
    #[serde(rename = "exploration/favoriteUpdated", rename_all = "camelCase")]
    FavoriteUpdated { favorites: Vec<String> },
    #[serde(rename = "exploration/tasteUpdated", rename_all = "camelCase")]
    TasteUpdated { taste: ExplorationTasteSnapshot },
    #[serde(rename = "exploration/tasteProposalDismissed")]
    TasteProposalDismissed,
    #[serde(rename = "exploration/promoted", rename_all = "camelCase")]
    Promoted { receipt: PromoteReceipt },
    #[serde(rename = "exploration/reset")]
    Reset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartitionedChatControls {
    pub live: Vec<EngineControlSpec>,
    pub reroll: Vec<EngineControlSpec>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildStartRequestOptions {
    #[serde(default)]
    pub instruction: Option<String>,
    #[serde(default)]
    pub interpretation_override: Option<String>,
    #[serde(default)]
    pub clarifier_answers: BTreeMap<String, String>,
    #[serde(default)]
    pub slot_targets: Vec<String>,
    #[serde(default)]
    pub inputs: Vec<ExplorationInputRef>,
    #[serde(default)]
    pub intent: Option<ExploreIntent>,
    #[serde(default)]
    pub fidelity: Option<ExploreFidelity>,
    #[serde(default)]
    pub output_profiles: Option<Vec<String>>,
    #[serde(default)]
    pub mute_taste: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationCandidateRef {
    pub candidate_id: String,
    pub revision: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationSteering {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_pull: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<ExplorationSelectionRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_checkpoint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationStartRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exploration_id: Option<String>,
    pub target_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_targets: Vec<String>,
    #[serde(default)]
    pub inputs: Vec<ExplorationInputRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<ExplorationCandidateRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation_override: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clarifier_answers: BTreeMap<String, String>,
    pub count: usize,
    pub intent: ExploreIntent,
    pub fidelity: ExploreFidelity,
    pub steering: ExplorationSteering,
    #[serde(default)]
    pub controls: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_profiles: Option<Vec<String>>,
    pub mute_taste: bool,
}

fn default_controls_from_offer(offer: Option<&EngineOffer>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    if let Some(o) = offer {
        for ctrl in &o.controls {
            out.insert(ctrl.id.clone(), ctrl.default_value.clone());
        }
    }
    out
}

/// Pure, synchronous, deterministic Exploration UI state reducer (`(state, event) -> next_state`).
pub fn transition_exploration(
    state: &ExplorationUiState,
    event: ExplorationUiEvent,
) -> ExplorationUiState {
    let mut next = state.clone();
    match event {
        ExplorationUiEvent::Described {
            offers,
            active_target,
            taste,
        } => {
            let next_target = state
                .selected_target_id
                .as_ref()
                .filter(|tid| offers.iter().any(|o| &o.target_id == *tid))
                .cloned()
                .or_else(|| {
                    active_target
                        .as_ref()
                        .filter(|tid| offers.iter().any(|o| &o.target_id == *tid))
                        .cloned()
                })
                .or_else(|| offers.first().map(|o| o.target_id.clone()));

            let active_offer = next_target
                .as_deref()
                .and_then(|tid| offers.iter().find(|o| o.target_id == tid));
            let mut merged_controls = default_controls_from_offer(active_offer);
            for (k, v) in &state.control_values {
                merged_controls.insert(k.clone(), v.clone());
            }

            next.count = active_offer
                .map(|o| o.count.default)
                .unwrap_or(state.count);
            next.offers = offers;
            next.selected_target_id = next_target;
            next.control_values = merged_controls;
            if let Some(t) = taste {
                next.taste = t;
            }
            next
        }

        ExplorationUiEvent::TargetSelected { target_id } => {
            let active_offer = state.offers.iter().find(|o| o.target_id == target_id);
            next.count = active_offer
                .map(|o| state.count.clamp(o.count.min, o.count.max))
                .unwrap_or(state.count);
            next.control_values = default_controls_from_offer(active_offer);
            next.selected_target_id = Some(target_id);
            next.active_checkpoint_lock = None;
            next
        }

        ExplorationUiEvent::Started { ack } => {
            let is_continue = ack.intent == ExploreIntent::Continue;
            next.exploration_id = Some(ack.exploration_id);
            next.active_run_id = Some(ack.run_id);
            next.active_generation = state.active_generation.max(ack.generation);
            next.selected_target_id = Some(ack.target_id);
            if !is_continue {
                next.slots = ack.slots;
                next.slot_progress.clear();
            }
            next.clarifier = None;
            next
        }

        ExplorationUiEvent::EnvelopeReceived { envelope } => {
            if let Some(ref exp_id) = state.exploration_id {
                if exp_id != &envelope.exploration_id {
                    return next;
                }
            }
            let is_stale_generation = envelope.generation < state.active_generation;
            next.latest_sequence = state.latest_sequence.max(envelope.sequence);

            match envelope.event {
                ExplorationEngineEvent::Progress {
                    slot,
                    label,
                    detail,
                    fraction,
                } => {
                    if !is_stale_generation {
                        if let Some(slot_idx) = slot {
                            next.slot_progress.insert(
                                slot_idx.to_string(),
                                SlotProgressState {
                                    label,
                                    detail,
                                    fraction,
                                },
                            );
                        }
                    }
                    next
                }
                ExplorationEngineEvent::Reflection {
                    summary,
                    interpretation,
                    diff,
                    editable_interpretation,
                } => {
                    if !is_stale_generation {
                        next.reflection = Some(ExplorationReflectionState {
                            summary,
                            interpretation,
                            diff,
                            editable_interpretation,
                        });
                    }
                    next
                }
                ExplorationEngineEvent::Clarifier {
                    id,
                    question,
                    options,
                } => {
                    if !is_stale_generation {
                        next.clarifier = Some(ExplorationClarifierState {
                            id,
                            question,
                            options,
                        });
                    }
                    next
                }
                ExplorationEngineEvent::TasteProposal { summary, delta } => {
                    next.pending_taste_proposal =
                        Some(ExplorationTasteProposalState { summary, delta });
                    next
                }
                ExplorationEngineEvent::Candidate { slot, candidate } => {
                    let cand_id = candidate.id.clone();
                    let cand_rev = candidate.revision;

                    let (displayed_revision, latest_revision, revisions) =
                        if let Some(prev) = next.candidates.get(&cand_id) {
                            let mut revs: Vec<ExplorationCandidate> = prev
                                .revisions
                                .iter()
                                .filter(|r| r.revision != cand_rev)
                                .cloned()
                                .collect();
                            revs.push(candidate);
                            revs.sort_by_key(|r| r.revision);
                            // ZERO RUG-PULL INVARIANT: keep displayed_revision pinned!
                            (
                                prev.displayed_revision,
                                prev.latest_revision.max(cand_rev),
                                revs,
                            )
                        } else {
                            (cand_rev, cand_rev, vec![candidate])
                        };

                    next.candidates.insert(
                        cand_id.clone(),
                        ExplorationCandidateTrack {
                            candidate_id: cand_id.clone(),
                            revisions,
                            displayed_revision,
                            latest_revision,
                        },
                    );

                    if !is_stale_generation {
                        for s in &mut next.slots {
                            if s.slot == slot {
                                s.attempt = envelope.attempt;
                                s.status = ExplorationSlotStatus::Ready;
                                s.candidate_id = Some(cand_id.clone());
                                s.latest_revision = Some(latest_revision);
                                s.error_code = None;
                                s.error_message = None;
                            }
                        }
                    }
                    next
                }
                ExplorationEngineEvent::Failed {
                    slot,
                    code,
                    message,
                    ..
                } => {
                    if !is_stale_generation {
                        for s in &mut next.slots {
                            if s.slot == slot {
                                s.attempt = envelope.attempt;
                                s.status = ExplorationSlotStatus::Failed;
                                s.error_code = Some(code.clone());
                                s.error_message = Some(message.clone());
                            }
                        }
                    }
                    next
                }
                ExplorationEngineEvent::Complete => next,
            }
        }

        ExplorationUiEvent::CandidateFocused { candidate_id } => {
            next.focused_candidate_id = candidate_id;
            next
        }

        ExplorationUiEvent::DisplayedRevisionSelected {
            candidate_id,
            revision,
        } => {
            if let Some(track) = next.candidates.get_mut(&candidate_id) {
                if track.revisions.iter().any(|r| r.revision == revision) {
                    track.displayed_revision = revision;
                }
            }
            next
        }

        ExplorationUiEvent::ControlChanged { control_id, value } => {
            next.control_values.insert(control_id, value);
            next
        }

        ExplorationUiEvent::SteeringChanged {
            count,
            drift,
            reference_pull,
            selection_scope,
        } => {
            if let Some(c) = count {
                let offer = select_active_offer(state);
                next.count = offer
                    .map(|o| c.clamp(o.count.min, o.count.max))
                    .unwrap_or_else(|| c.clamp(1, 8));
            }
            if let Some(d) = drift {
                next.drift = d.clamp(0.0, 1.0);
            }
            if let Some(rp) = reference_pull {
                next.reference_pull = rp.clamp(0.0, 1.0);
                next.reference_pull_explicit = true;
            }
            if let Some(scope) = selection_scope {
                next.selection_scope = scope;
            }
            next
        }

        ExplorationUiEvent::CheckpointLockSelected { checkpoint_ref } => {
            next.active_checkpoint_lock = checkpoint_ref;
            next
        }

        ExplorationUiEvent::FavoriteUpdated { favorites } => {
            next.favorites = favorites;
            next
        }

        ExplorationUiEvent::TasteUpdated { taste } => {
            next.taste = taste;
            next.pending_taste_proposal = None;
            next
        }

        ExplorationUiEvent::TasteProposalDismissed => {
            next.pending_taste_proposal = None;
            next
        }

        ExplorationUiEvent::Promoted { receipt } => {
            next.last_promotion = Some(receipt);
            next
        }

        ExplorationUiEvent::Reset => {
            let mut reset = ExplorationUiState::default();
            reset.offers = state.offers.clone();
            reset.selected_target_id = state.selected_target_id.clone();
            reset.taste = state.taste.clone();
            reset
        }
    }
}

pub fn select_active_offer(state: &ExplorationUiState) -> Option<&EngineOffer> {
    let tid = state.selected_target_id.as_deref()?;
    state.offers.iter().find(|o| o.target_id == tid)
}

pub fn select_focused_candidate(state: &ExplorationUiState) -> Option<&ExplorationCandidate> {
    let cid = state.focused_candidate_id.as_deref()?;
    let track = state.candidates.get(cid)?;
    track
        .revisions
        .iter()
        .find(|r| r.revision == track.displayed_revision)
        .or_else(|| track.revisions.last())
}

pub fn select_candidate_has_pending_upgrade(state: &ExplorationUiState, candidate_id: &str) -> bool {
    state
        .candidates
        .get(candidate_id)
        .is_some_and(|t| t.latest_revision > t.displayed_revision)
}

/// Partition engine-raised Chat knobs into `live` (60–120Hz local scrub) vs `reroll` (next start).
/// Preserves declaration order (offer controls first, then focused candidate overrides/additions).
pub fn select_active_chat_controls(state: &ExplorationUiState) -> PartitionedChatControls {
    let mut order: Vec<String> = Vec::new();
    let mut by_id: BTreeMap<String, EngineControlSpec> = BTreeMap::new();

    if let Some(offer) = select_active_offer(state) {
        for c in &offer.controls {
            if !by_id.contains_key(&c.id) {
                order.push(c.id.clone());
            }
            by_id.insert(c.id.clone(), c.clone());
        }
    }
    if let Some(focused) = select_focused_candidate(state) {
        for c in &focused.controls {
            if !by_id.contains_key(&c.id) {
                order.push(c.id.clone());
            }
            by_id.insert(c.id.clone(), c.clone());
        }
    }

    let mut live = Vec::new();
    let mut reroll = Vec::new();
    for id in order {
        if let Some(ctrl) = by_id.remove(&id) {
            match ctrl.effect {
                ControlEffect::Live => live.push(ctrl),
                ControlEffect::Reroll => reroll.push(ctrl),
            }
        }
    }
    PartitionedChatControls { live, reroll }
}

pub fn select_active_checkpoint_offers(
    state: &ExplorationUiState,
) -> Vec<ExplorationCheckpointOffer> {
    select_focused_candidate(state)
        .map(|c| c.checkpoints.clone())
        .unwrap_or_default()
}

/// Build a canonical `ExplorationStartRequest` ready to send over REST/WS/MCP.
pub fn select_build_start_request(
    state: &ExplorationUiState,
    options: &BuildStartRequestOptions,
) -> Option<ExplorationStartRequest> {
    let target_id = state.selected_target_id.clone()?;
    let focused = select_focused_candidate(state);
    let controls_partition = select_active_chat_controls(state);
    let mut reroll_controls = BTreeMap::new();
    for c in &controls_partition.reroll {
        if let Some(v) = state.control_values.get(&c.id) {
            reroll_controls.insert(c.id.clone(), v.clone());
        }
    }

    let intent = options.intent.unwrap_or(ExploreIntent::Generate);
    let fidelity = options.fidelity.unwrap_or(match intent {
        ExploreIntent::Continue => ExploreFidelity::Full,
        ExploreIntent::Generate => ExploreFidelity::Preview,
    });
    let count = if intent == ExploreIntent::Continue {
        1
    } else {
        state.count
    };

    Some(ExplorationStartRequest {
        exploration_id: state.exploration_id.clone(),
        target_id,
        slot_targets: options.slot_targets.clone(),
        inputs: options.inputs.clone(),
        base: focused.map(|c| ExplorationCandidateRef {
            candidate_id: c.id.clone(),
            revision: c.revision,
            continuation: Some(c.continuation.clone()),
        }),
        instruction: options
            .instruction
            .clone()
            .filter(|s| !s.is_empty()),
        interpretation_override: options
            .interpretation_override
            .clone()
            .filter(|s| !s.is_empty()),
        clarifier_answers: options.clarifier_answers.clone(),
        count,
        intent,
        fidelity,
        steering: ExplorationSteering {
            drift: Some(state.drift),
            // Omitted unless chosen, so each engine applies its own default. A nondefault
            // value without the flag comes from state saved before the flag existed.
            reference_pull: (state.reference_pull_explicit
                || state.reference_pull != default_reference_pull())
            .then(|| state.reference_pull.clamp(0.0, 1.0)),
            selection: state.selection_scope.clone(),
            lock_checkpoint: state.active_checkpoint_lock.clone(),
        },
        controls: reroll_controls,
        output_profiles: options.output_profiles.clone(),
        mute_taste: options.mute_taste,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected_state() -> ExplorationUiState {
        ExplorationUiState {
            selected_target_id: Some("any-target".into()),
            ..Default::default()
        }
    }

    fn requested_reference_pull(state: &ExplorationUiState) -> Option<f64> {
        select_build_start_request(state, &BuildStartRequestOptions::default())
            .expect("a target is selected")
            .steering
            .reference_pull
    }

    fn steer(
        state: &ExplorationUiState,
        drift: Option<f64>,
        reference_pull: Option<f64>,
    ) -> ExplorationUiState {
        transition_exploration(
            state,
            ExplorationUiEvent::SteeringChanged {
                count: None,
                drift,
                reference_pull,
                selection_scope: None,
            },
        )
    }

    #[test]
    fn fresh_state_omits_reference_pull() {
        let state = selected_state();
        assert_eq!(requested_reference_pull(&state), None);
        let json = serde_json::to_value(&state).unwrap();
        assert!(json.get("referencePullExplicit").is_none());
    }

    #[test]
    fn manual_default_value_survives_serde_roundtrip() {
        let state = steer(&selected_state(), None, Some(0.4));
        let json = serde_json::to_string(&state).unwrap();
        let restored: ExplorationUiState = serde_json::from_str(&json).unwrap();
        assert!(restored.reference_pull_explicit);
        assert_eq!(requested_reference_pull(&restored), Some(0.4));
    }

    #[test]
    fn legacy_nondefault_value_is_sent() {
        let mut json = serde_json::to_value(selected_state()).unwrap();
        json["referencePull"] = 0.7.into();
        let state: ExplorationUiState = serde_json::from_value(json).unwrap();
        assert!(!state.reference_pull_explicit);
        assert_eq!(requested_reference_pull(&state), Some(0.7));
    }

    #[test]
    fn unrelated_steering_leaves_reference_pull_omitted() {
        let state = steer(&selected_state(), Some(0.8), None);
        assert_eq!(requested_reference_pull(&state), None);
    }
}
