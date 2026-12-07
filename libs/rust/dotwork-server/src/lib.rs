//! `dotwork-server`: the Dotwork Studio over local HTTP, Server-Sent Events and WebSocket, for the
//! Web Designer (through its dev server) and, in Phase 3, `dotwork serve`.
//!
//! A thin adapter. One [`dotwork_studio::Studio`] lives on its own thread ([`StudioHost`]) over a
//! [`dotwork_studio::WorkspaceHost`] whose store is a [`dotwork_studio::FileSystemStore`] under
//! [`dotwork_studio::AccessPolicy::RootsOnly`]: only the roots the operator configured (command line
//! or environment) are reachable, a client can't add one, and nothing a document names widens
//! access. Every command goes through the shared catalog ([`dotwork_studio::catalog`]); the few
//! board commands the catalog doesn't have yet (undo, redo, reload, revert, snapshot) are answered
//! here over the same [`dotwork_studio::BoardSession`] and listed by `GET /api/dotwork/commands`.
//! HTTP, SSE and WebSocket are axum's; [`Server::run`] and [`Server::spawn`] drive their own Tokio
//! runtime for synchronous callers, and [`Server::serve`] / [`Server::router`] fit an existing one.
//!
//! # The contract (the web UI consumes these names)
//!
//! | Route | Answer |
//! |---|---|
//! | `POST /api/dotwork/call` `{command, params?, origin?: "designer"\|"claude", expectedRev?}` | `{ok: true, result, effects, board?, rev?, dirty?}` or `{ok: false, error, code}` |
//! | `GET /api/dotwork/events` | SSE: first `{type: "ready"}`, then `{type: "changed", command?, path?, board?, canvas?, origin?, effects?, external?, conflict?, gallery?, seq}`. With `Upgrade: websocket`, the same events as text frames, and `{id?, command, params, origin, expectedRev?}` frames answered by `{type: "reply", id, ...call reply}` |
//! | `GET /api/dotwork/ws` | The WebSocket, by its own name |
//! | `GET /api/dotwork/snapshot?board=<abs>` | `{ok: true, board: <dotwork.board wire JSON>, path, name, rev, dirty, archive, embedded, preview, external, showing, selected, pages, undo, redo, activity: [...], activityCursor, canvases: [...], errors, opened}` |
//! | `POST /api/dotwork/revert` `{board, id}` | Reverts one activity entry's inverse as the designer's edit: a call reply |
//! | `GET /api/dotwork/file?path=<abs>` | The file's bytes when the store admits it (inside the roots, no hidden name below the root); `ETag` is its revision |
//! | `GET /api/dotwork/file?board=<abs>&entry=skins/<id>/look.json` | An entry inside a ZIP `.dotwork-board` (or its `preview.png`) |
//! | `GET /api/dotwork/commands` | `{ok: true, result: {commands}}`: the catalog plus this server's board commands |
//! | `GET /api/dotwork/health` | `{ok: true, result: {server, version, policy, roots, routes, subscribers, watching}}` |
//!
//! - `/call` and `/revert` answer HTTP 200 whenever the request itself was well formed: a refused
//!   command is `{ok: false, error, code}` with `code` one of `refused`, `conflict`, `not_found`,
//!   `denied`, `bad_request`. A body that isn't a JSON call is 400, a missing JSON content type 415,
//!   a request from another site or host 403, a stopped studio 503.
//! - `expectedRev` (`sha256:<hex>` or `"absent"`): for `board.save`, the revision on disk the save
//!   may replace (default: the one the session read, so a file changed by someone else is a
//!   `conflict`, never overwritten; pass a snapshot's `external.rev` to save over it on purpose).
//!   For any other board command, the call is refused with `conflict` unless the session is still
//!   at that revision.
//! - A board named by absolute path in `params.board` (or `?board=`) is opened on first use,
//!   through the store, inside the roots only.
//! - After every successful command that isn't read-only, and after files change on disk, the
//!   server publishes `{type: "changed", ...}` to every SSE and WebSocket subscriber. A board whose
//!   file changed on disk reloads when it has no unsaved edits (`command: "board.reload"`,
//!   `external: true`); with unsaved edits it is left as it is and the event says
//!   `conflict: true` (the snapshot's `external` holds the disk revision). An edit inside a look
//!   folder reloads the canvases showing it, keeping their dial values.
//!
//! The server binds `127.0.0.1` unless told otherwise (`--bind` to a non-loopback address needs
//! `--allow-remote`), answers only requests whose `Host` and `Origin` are loopback names (or
//! `--allow-host`), refuses `Sec-Fetch-Site: cross-site`, and takes POST bodies only as
//! `application/json`, so another site's page can't drive it from the browser.

#![forbid(unsafe_code)]

pub mod code_bundler;
pub mod config;
pub mod designer;
pub mod dotproj;
mod embedded;
pub mod engine_policy;
pub mod events;
pub mod feedback;
pub mod filmstrip;
pub mod grpc;
pub mod host;
pub mod ingest;
pub mod live_views;
pub mod mcp;
pub mod media_export;
pub mod observe;
pub mod reconciler;
pub mod room;
mod routes;
mod server;
pub mod session_routes;
pub mod sessions;
pub mod synthesis;
pub mod trajectory;
pub mod vision;
mod watch;
pub mod workspace_reactors;
pub mod workspace_store;

pub use code_bundler::{
    bundle_code_entry, find_esbuild_binary, normalize_code_path, BundleOutput, BundleTarget,
    CodeDiagnostic,
};
pub use config::{ServerConfig, DEFAULT_PORT, PROJECTS_ENV, ROOTS_ENV, USAGE};
pub use designer::{DesignerCapabilities, DesignerPatch, DesignerProvider, LlmDesignerProvider};
pub use dotproj::{
    ConversationMessage, DerivedArtifact, DotprojArchive, DotprojDesignEntry, DotprojManifest,
    DotprojSummary, PcEntrypoint, ProjectSourceItem, SourceRole, SourceStorage, DOTPROJ_EXTENSION,
};
pub use embedded::{EmbeddedSessionServer, SessionBackend};
pub use events::{Hub, Subscription};
pub use feedback::{FeedbackEvent, FeedbackItem, FeedbackStatus, FeedbackStore, SubmitFeedbackInput};
pub use filmstrip::{stitch_contact_sheet, CapturedFrame, MotionMetrics};
pub use grpc::{GrpcServerConfig, GrpcSessionServer};
pub use host::{BoardState, CallError, CallRequest, CallReply, StudioHost, ADAPTER_COMMANDS};
pub use ingest::{
    AttachmentInput, IngestedAttachment, StyleOption, StyleSuggestionSet, SynthesizedOutput,
};
pub use media_export::{ExportArtifact, ExportFormat, ExportProgress, ExportRequest, LoopMode, TimelineSpec};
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
pub use server::{RunningServer, Server, StartError};
pub use session_routes::{session_router_with_config, standalone_session_router, SessionRouterConfig};
pub use sessions::{
    ExportedDotwork, OpenSessionInput, ReconcileOutcome, ReconcileStatus, ServerCapabilities,
    SessionEvent, SessionStore, TriggerInfo,
};
pub use vision::{AutoVisionProvider, VisionCapabilities, VisionOp, VisionProvider, VisionResult};

/// Workspace board companion routes.
pub const ROUTES: [&str; 8] = [
    "/api/dotwork/call",
    "/api/dotwork/events",
    "/api/dotwork/ws",
    "/api/dotwork/snapshot",
    "/api/dotwork/revert",
    "/api/dotwork/file",
    "/api/dotwork/commands",
    "/api/dotwork/health",
];

/// Portable Studio session + MCP routes served by [`standalone_session_router`] and [`EmbeddedSessionServer`].
pub const SESSION_ROUTES: [&str; 15] = [
    "/api/dotwork/sessions",
    "/api/dotwork/sessions/capabilities",
    "/api/dotwork/sessions/{id}",
    "/api/dotwork/sessions/{id}/command",
    "/api/dotwork/sessions/{id}/import-dotwork",
    "/api/dotwork/sessions/{id}/export-dotwork",
    "/api/dotwork/sessions/{id}/export",
    "/api/dotwork/sessions/{id}/export-dotproj",
    "/api/dotwork/sessions/{id}/designer/turn",
    "/api/dotwork/sessions/{id}/designer/steer",
    "/api/dotwork/sessions/{id}/designer/cancel",
    "/api/dotwork/sessions/{id}/vision",
    "/api/dotwork/sessions/{id}/events",
    "/api/dotwork/sessions/{id}/ws",
    "/mcp",
];
