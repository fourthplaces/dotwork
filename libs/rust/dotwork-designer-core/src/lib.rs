//! Pure, synchronous, zero-I/O portable interaction core for Dotwork Designers.
//!
//! Shared identically across:
//! - Web & Tauri Studio (`dotwork-designer-wasm` -> `@dotwork/studio`)
//! - Native Apple SwiftUI / Metal (`dotwork-designer-ffi` -> `DotworkDesigner`)
//! - Headless Rust verification tests
//!
//! Architectural invariants (enforced by `scripts/check-walls.mjs` Wall 15c):
//! - Zero filesystem, network, clock, async runtime, or GPU dependencies (`serde` + `std` only).
//! - `#![forbid(unsafe_code)]` across the entire crate.
//! - Deterministic, pure functions: `(state, event, context) -> (next_state, effects/decision)`.

#![forbid(unsafe_code)]

pub mod cancellation;
pub mod commands;
pub mod edit_session;
pub mod exploration;
pub mod gesture;
pub mod identity;
pub mod selection;
pub mod workspace;

pub use cancellation::{decide_escape, decide_selection_unwind, EscapeContext, EscapeDecision, SelectionUnwindAction};
pub use commands::{
    binding_matches_event, format_shortcut_label, infer_item_buckets, is_when_active,
    match_command_key, normalize_event_key, parse_binding, search_quick_find, transition_keymap,
    when_specificity, CommandBindingDescriptor, CommandEnv, CommandWhen, KeyEventInput,
    KeymapDecision, KeymapTransitionEvent, KeymapTransitionResult, ParsedBinding, QuickFindItem,
    QuickFindItemKind, QuickFindScoredHit, SearchBucketId,
};
pub use edit_session::{
    transition_edit_session, ActiveEditSession, EditSessionEffect, EditSessionEvent,
    EditSessionState, EditSessionTransitionResult,
};
pub use exploration::{
    select_active_chat_controls, select_active_checkpoint_offers, select_active_offer,
    select_build_start_request, select_candidate_has_pending_upgrade, select_focused_candidate,
    transition_exploration, ArtifactRole, BuildStartRequestOptions, CandidateReadiness,
    ControlEffect, ControlOption, CountBounds, EngineAvailability, EngineControlKind,
    EngineControlSpec, EngineOffer, ExplorationArtifactRef, ExplorationCandidate,
    ExplorationCandidateRef, ExplorationCandidateTrack, ExplorationCheckpointOffer,
    ExplorationClarifierState, ExplorationEngineEvent, ExplorationEventEnvelope,
    ExplorationInputKind, ExplorationInputRef, ExplorationReflectionDiff,
    ExplorationReflectionState, ExplorationSelectionRef, ExplorationSlotRecord,
    ExplorationSlotStatus, ExplorationStartRequest, ExplorationSteering, ExplorationTasteDelta,
    ExplorationTasteProposalState, ExplorationTasteSnapshot, ExplorationUiEvent,
    ExplorationUiState, ExploreFidelity, ExploreIntent, NormalizedRegion, PartitionedChatControls,
    PromoteReceipt, SlotProgressState, StartExplorationAck, SteeringCapabilities,
};
pub use gesture::{transition_tool, CanvasToolEvent, CanvasToolState, Point2D};
pub use identity::{
    canonical_match_index, canonical_node_eq, remap_node_ref, remap_scoped_id, validate_hit_fence,
    ComponentRef, HitFence, NodeRef,
};
pub use selection::{
    transition_selection, EditingScope, EditingScopeKind, MarqueeOriginSnapshot,
    MarqueeResolvedHit, SelectionContext, SelectionEvent, SelectionMode, SelectionState,
    SelectionTransitionResult, WorkshopViewMode,
};
pub use workspace::{
    transition_workspace, workspace_command_bindings, PcFileEntry, PcInspectedNode,
    PendingStyleEdit, ServerCommand, ServerInvalidationReason, StageRect, StageSize,
    StageSurfaceKind, WorkspaceEffect, WorkspaceEvent, WorkspaceInflight, WorkspaceLeftTab,
    WorkspaceState, WorkspaceTool, WorkspaceTransitionResult, ZoomDirection, DEFAULT_STAGE_ZOOM,
    MAX_STAGE_ZOOM, MIN_STAGE_ZOOM,
};
