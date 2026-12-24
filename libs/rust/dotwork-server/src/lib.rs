//! `dotwork-server`: Dotwork Studio's single-port HTTP + WebSocket (`/ws`) + MCP server over
//! [`SessionStore`]. Zero legacy `dotwork-studio` / gRPC / SSE bloat.

#![forbid(unsafe_code)]

mod brushwork_assets;
pub mod cdp_pool;
pub mod channel;
pub mod channel_client;
pub mod channel_routes;
pub mod code_bundler;
pub mod config;
pub mod designer;
pub mod doodle;
pub mod dotproj;
mod embedded;
pub mod engine_catalog;
pub mod engine_policy;
pub mod exploration;
pub mod feedback;
pub mod filmstrip;
pub mod history_engine;
pub mod history_targets;
pub mod ingest;
pub mod live_views;
pub mod mcp;
pub mod media_export;
pub mod mutation;
pub mod native_preview;
pub mod observe;
pub mod pc_stream_projector;
pub mod projection;
pub mod reconciler;
pub mod room;
mod routes;
pub mod runners;
mod server;
pub mod session_routes;
pub mod sessions;
pub mod streaming;
pub mod surface_html;
pub mod surface_runner;
pub mod synthesis;
pub mod trajectory;
pub mod vision;
mod watch;
pub mod workspace_reactors;
pub mod workspace_store;

pub use cdp_pool::{CdpPoolStats, CdpRenderRequest, CdpRenderResult, ChromeCdpPool};
pub use code_bundler::{
    bundle_code_entry, normalize_code_path, BundleOutput, BundleTarget, CodeDiagnostic,
};
pub use config::{ServerConfig, DEFAULT_PORT, PROJECTS_ENV, ROOTS_ENV, USAGE};
pub use designer::{
    DesignerCapabilities, DesignerModelOption, DesignerPatch, DesignerProvider,
    LlmDesignerProvider,
};
pub use dotwork_paperclip::scaffold::{
    app_starters, find_app_starter, scaffold_app_files, AppStarterInfo, AppStarterSpec,
    ScaffoldFile, ScaffoldedApp,
};
pub use dotproj::{
    ConversationMessage, DerivedArtifact, DotprojArchive, DotprojDesignEntry, DotprojManifest,
    DotprojSummary, PcEntrypoint, ProjectSourceItem, SourceRole, SourceStorage, DOTPROJ_EXTENSION,
};
pub use embedded::{EmbeddedSessionServer, SessionBackend};
pub use feedback::{FeedbackEvent, FeedbackItem, FeedbackStatus, FeedbackStore, SubmitFeedbackInput};
pub use filmstrip::{stitch_contact_sheet, CapturedFrame, MotionMetrics};
pub use ingest::{
    AttachmentInput, IngestedAttachment, StyleOption, StyleSuggestionSet, SynthesizedOutput,
};
pub use media_export::{
    ExportArtifact, ExportFormat, ExportProgress, ExportRequest, LoopMode, TimelineSpec,
};
pub use observe::{
    ActivityStatus, AwarenessState, CaptureOutput, CapturePlan, FrameRenderer, LiveStudioBridge,
    ParticipantActivity, ParticipantKind, ParticipantPresence, PlaybackFocus, SessionObservation,
    StagingSet, StudioFocus, VariationProposal,
};
pub use reconciler::{
    Actor, ConflictPolicy, ConflictReason, DeferredBatch, DesignFieldOp, FieldConflict, FieldLease,
    FieldLock, FieldPath, ReconcileDecision, ReconcileEntry, SessionReconciler, StateOp,
};
pub use routes::{router, App};
pub use server::{register_daemon_lockfiles, DaemonLockGuard, RunningServer, Server, StartError};
pub use session_routes::{session_router_with_config, standalone_session_router, SessionRouterConfig};
pub use channel::{
    ActivityScope, AvatarStore, BlobStore, CanvasSpotlight, ChannelGrant, ChannelGrantRegistry,
    ChannelPolicy, ChannelSecurityConfig, CursorChatBubble, CursorState, FeedTopic, HelloProfile,
    HelloRequest, ParticipantFeatures, ParticipantSession, Principal, PrincipalBadge,
    RateBucketKind, RateLimiter, SessionActivity, SessionLifecycleState, SessionRoster,
    SurfaceFeatures, ThreadParticipantActivity, TypingSignal, ViewportState, VolatilePresenceFrame,
    WelcomeResponse, WorkspaceCommandKind, WorkspaceManifestSummary, CHANNEL_PROTOCOL_VERSION,
    DEFAULT_SUSPEND_GRACE_MS,
};
pub use channel_client::{ChannelClient, ChannelClientConfig, ChannelServerEvent};
pub use doodle::{DoodleBoard, DoodleStroke, DoodleStrokeKind, LiveDoodleStroke};
pub use room::{
    BlobRef, GalleryItem, MessageBlock, PromptAnswer, PromptKind, PromptOption, PromptSliderSpec,
};
pub use sessions::{
    ChannelBatchOutcome, ChatRunSettings, DiskIngestOutcome, ExportedDotwork, OpenSessionInput,
    ReconcileOutcome, ReconcileStatus, ServerCapabilities, SessionEvent, SessionStore,
    ShotgunBlueprint, ShotgunContract, ShotgunMode, ShotgunOutcome, ShotgunRequest,
    ShotgunSliceOutcome, ShotgunSlicePlan, TriggerInfo, UiSliceCommitResult,
    UpsertUiSlicesOutcome, UpsertUiSlicesRequest, VariationAxis,
};
pub use vision::{AutoVisionProvider, VisionCapabilities, VisionOp, VisionProvider, VisionResult};

/// Canonical HTTP/WS routes exposed by `dotwork-server`.
pub const ROUTES: [&str; 6] = [
    "/api/dotwork/health",
    "/api/dotwork/projects",
    "/api/dotwork/sessions",
    "/api/dotwork/schemas",
    "/ws",
    "/mcp",
];
