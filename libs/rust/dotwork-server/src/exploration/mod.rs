//! Universal Creative Engine Exploration & Synthesis subsystem.
//!
//! Clean 3-contract split (zero leakage between Studio, Host, and Engines):
//! - [`protocol`]: 2-verb [`CreativeEngine`] seam + [`HostCapabilities`] bridge + Chat knobs & checkpoints
//! - [`artifacts`]: Workspace-scoped, content-addressed [`ExplorationArtifactStore`]
//! - [`service`]: Host-owned [`ExplorationService`] (lineage tree, immutable revisions, fencing, idempotency, auth)

pub mod artifacts;
pub mod engines;
pub mod protocol;
pub mod service;

pub use artifacts::{ExplorationArtifactStore, StoredArtifact};
pub use engines::{
    extract_pc_structural_signature, register_default_creative_engines, BrushworkCreativeEngine,
    HtmlCreativeEngine, RemoteCreativeEngine, RemoteInlineArtifact, RemoteWorkerFrame,
    SchemaAgentCreativeEngine,
};
pub use protocol::{
    ArtifactRef, ArtifactRole, BranchTurn, Candidate, CandidateDocPatch, CandidateReadiness,
    CandidateRef, CancellationSignal, CapCaptureFuture, CapImageFuture, CapInferenceFuture,
    CapVisionFuture, CheckpointOffer, ControlEffect, ControlOption, CountBounds, CreativeEngine,
    CreativeExploreFuture, DescribeContext, EngineAvailability, EngineControlKind,
    EngineControlSpec, EngineEvent, EngineOffer, ExecutionBudget, ExplorationEventEnvelope,
    ExploreFidelity, ExploreIntent, ExploreRequest, ExploreSteering, HostCapabilities, InputKind,
    InputRef, InteractionMode, NormalizedRegion, ReflectionDiff, SelectionRef, SteeringCapabilities,
    TasteDelta, TasteSnapshot, VisionGuarantees, EXPLORATION_PROTOCOL_VERSION,
};
pub use service::{
    CreativeEngineRegistry, ExplorationRunRecord, ExplorationService, ExplorationSlotRecord,
    ExplorationSnapshot, PreparedEngineTask, PreparedRun, PromoteCandidateRequest, PromoteReceipt,
    SlotStatus, StartExplorationAck, StartExplorationRequest, WorkspaceBaseSnapshot,
};
