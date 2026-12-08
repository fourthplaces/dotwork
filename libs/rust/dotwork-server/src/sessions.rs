//! Session-centric runtime for `dotwork-server`.
//!
//! `SessionStore` knows nothing about user galleries, authentication, or host databases.
//! A host application (Tauri desktop app, remote web host, or MCP client) opens a session
//! with a `.dotproj` archive, `.dotwork` bundle, or local `skin.json`/`module.json` folder,
//! receives a `session_id`, and hands `{ sessionId, endpoint }` to the portable `@dotwork/studio`.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use dotwork_compiler::export::{
    bundle_from_module_dir, bundle_from_skin_source_with_remix, compile, parse_platforms, BuildOptions, Container,
    ExportError, PackedBundle, ReadLimits, Remix, Runners, SlotFill,
};
use dotwork_runtime::schema::module::{ParamSpec, PressKind};
use dotwork_runtime::schema::skin::{Skin, RECIPE_KEY, SKIN_FILE};
use dotwork_runtime::schema::Platform;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::sync::broadcast;

use crate::designer::{DesignerCapabilities, DesignerPatch, DesignerProvider, DesignerTurnInput, DesignerTurnOutput};
use crate::dotproj::{
    sha256_hex, ConversationMessage, DotprojArchive, PcEntrypoint, ProjectSourceItem, SourceRole,
};
use crate::ingest::{self, AttachmentInput, StyleSuggestionSet, SynthesizedOutput};
use crate::media_export::{
    build_timeline_plan, encode_gif, encode_portable_html, encode_sprite_sheet, encode_svg_glyph,
    encode_video, finalize_loop_frames, ExportArtifact, ExportFormat, ExportProgress,
    ExportRequest, LoopMode,
};
use crate::observe::{
    enforce_locks, now_epoch_ms, shared_live_bridge, ActivityStatus, AwarenessState, CaptureOutput,
    CapturePlan, FrameRenderer, LiveStudioBridge, ParticipantActivity, ParticipantKind,
    ParticipantPresence, SessionObservation, StagingSet, StudioFocus, VariationProposal,
};
use crate::reconciler::{
    Actor, ConflictPolicy, DesignFieldOp, FieldConflict, FieldLease, FieldPath, ReconcileDecision,
    ReconcileEntry, SessionReconciler, StateOp,
};
use crate::room::{
    next_room_id, RoomMessage, RoomState, RoomThread, ThreadAnchor, ThreadStatus, MAIN_THREAD_ID,
};
use crate::vision::{VisionCapabilities, VisionOp, VisionProvider, VisionResult};
use crate::workspace_reactors::{
    ReactorContext, ReactorReport, WorkspaceChangeReason, WorkspaceReactorRegistry,
};
pub use crate::workspace_store::ProjectCheckpointSummary;
use crate::workspace_store::{
    DesignMetaState, DocOp, DocRef, ProjectMetaState, RetentionPolicy, TransactionCommit,
    WorkspaceDocListing, WorkspaceDocumentStore, WorkspaceReader, WorkspaceTransaction,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerInfo {
    pub id: String,
    pub label: String,
    pub kind: String, // "scene" | "cue"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    pub seq: u64,
    pub session_id: String,
    pub event_type: String,
    pub rev: u64,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct SessionDesign {
    pub id: String,
    pub name: String,
    pub skin_hash: Option<String>,
    pub packed: PackedBundle,
    /// Inline JSON representation of the `.dotwork` bundle for instant `@dotwork/player` playback.
    pub bundle_json: String,
    pub interface: Value,
    pub default_roles: BTreeMap<String, String>,
    pub params: Map<String, Value>,
    pub roles: BTreeMap<String, String>,
    pub scene: Option<String>,
    pub drivers: BTreeMap<String, f64>,
    pub slot_assets: BTreeMap<String, (String, Vec<u8>)>,
    pub triggers: Vec<TriggerInfo>,
    pub active_trigger: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChatTurnOutcome {
    pub provider: String,
    pub model: String,
    pub reply: String,
    pub patch: DesignerPatch,
    pub resynthesized: bool,
    pub style_id: Option<String>,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub checkpoint_id: Option<String>,
    pub quick_replies: Vec<crate::dotproj::QuickReplyOption>,
    pub agent_steps: Vec<Value>,
}

/// Idle streaming buffers older than 30 seconds are automatically evicted so a crashed AI or
/// external editor never leaves stale ephemeral state pinned in memory.
const STREAM_IDLE_TTL_MS: u64 = 30_000;

#[derive(Debug, Clone)]
pub struct StreamPcBuffer {
    pub stream_id: String,
    pub path: String,
    pub actor_id: String,
    pub base_rev: Option<u64>,
    pub content: String,
    /// Pre-parsed tolerant AST cached on ingest so streaming never re-parses or re-serializes.
    pub parsed: Option<paperclip::Document>,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub source_path: Option<PathBuf>,
    /// Project root directory (from nearest `dotwork.toml`, `.dotproj` dir, or source file parent)
    /// used to serve local fonts/images over `/api/dotwork/sessions/{id}/assets/{*key}`.
    pub project_root: Option<PathBuf>,
    pub project_fonts: Vec<paperclip::FontConfig>,
    pub project_global_styles: Vec<String>,
    pub project_assets_policy: Option<paperclip::AssetPolicy>,
    pub project_targets: Vec<paperclip::TargetEmitConfig>,
    pub rev: u64,
    pub active_design_id: String,
    pub designs: Vec<SessionDesign>,
    pub sources: Vec<ProjectSourceItem>,
    pub pc_entries: Vec<PcEntrypoint>,
    pub workspace: WorkspaceDocumentStore,
    /// Committed HTML lowering baseline (never mutated by ephemeral streaming chunks!).
    pub html_cache: BTreeMap<String, paperclip_html::HtmlCssOutput>,
    /// Ephemeral HTML lowering cache active ONLY while live streaming buffers exist.
    /// Dropped cleanly on `abort`, idle TTL expiry, or final `commit` so `html_cache` stays pure.
    pub live_html_cache: Option<BTreeMap<String, paperclip_html::HtmlCssOutput>>,
    pub pc_ast_cache: paperclip::ParsedDocCache,
    /// Incremental dependency index mapping compiled cross-target child artifacts to their
    /// transitive `.pc` file closures and parent canvases.
    pub mount_index: crate::engine_policy::MountDependencyIndex,
    /// Ephemeral live-streaming `.pc` buffers keyed by `stream_id` so concurrent agents streaming
    /// the same file never overwrite or commit each other's partial buffers.
    pub streaming_pc_buffers: BTreeMap<String, StreamPcBuffer>,
    pub conversations: BTreeMap<String, Vec<ConversationMessage>>,
    pub room: RoomState,
    pub focus: StudioFocus,
    pub awareness: AwarenessState,
    pub staging: StagingSet,
    pub reconciler: SessionReconciler,
    /// Bounded history of recent Studio-authored `.pc` SHA-256 digests per relative `.pc` path,
    /// used to suppress both self-echoes and stale-disk ABA reverts when disk flushes lag behind
    /// rapid Studio commits (A -> B in memory while flush A arrives on disk).
    pub recent_studio_pc_hashes: BTreeMap<String, std::collections::VecDeque<String>>,
    last_style_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummaryInfo {
    pub session_id: String,
    pub title: String,
    pub rev: u64,
    pub active_design_id: String,
    pub design_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct OpenSessionInput {
    pub title: Option<String>,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub dotwork_bytes: Option<Vec<u8>>,
    pub filename: Option<String>,
    pub dotproj_bytes: Option<Vec<u8>>,
    pub source_path: Option<PathBuf>,
    /// A session id the caller chooses (for example one per agent in a host app), so the
    /// agent's tools and the page showing it can name the same session before it exists.
    /// Opening an id that is already open returns that session unchanged.
    pub session_id: Option<String>,
}

/// Whether a caller-chosen session id is acceptable: 1-64 ASCII letters, digits, `-`, `_`, `.`.
pub fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Snapshot of all ingested media sources, computed style suggestions, and embedded/derived bytes.
pub struct ProjectSourcesListing {
    pub sources: Vec<ProjectSourceItem>,
    pub suggestions: StyleSuggestionSet,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// Disk `.pc` watching target for an active filesystem-backed session.
#[derive(Clone, Debug)]
pub struct WatchedPcTarget {
    pub session_id: String,
    pub root_dir: PathBuf,
    pub canonical_root_dir: PathBuf,
    pub only_rel_paths: Option<Vec<String>>,
}

fn has_parent_dir_component(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
}

/// Outcome of writing & validating a `.pc` source file inside a session.
pub struct WritePcOutcome {
    pub snapshot: Value,
    pub diagnostics: Vec<paperclip::Diagnostic>,
    pub hot_reloaded: bool,
    pub html_output: Option<paperclip_html::HtmlCssOutput>,
    pub html_patches: Option<Vec<paperclip_html::HtmlPatch>>,
    pub html_patches_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>>,
    pub mounted_artifacts_updated: BTreeMap<String, paperclip::engine::CompiledMountArtifact>,
    pub nodes: Option<Vec<paperclip::engine::RenderedNode>>,
    pub refactor_suggestions: Vec<paperclip::RefactorSuggestion>,
}

/// Structured status returned by [`SessionStore::reconcile_batch`].
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ReconcileStatus {
    Committed {
        tx: ReconcileEntry,
        merged_over_revs: u64,
    },
    Deferred {
        lease_id: String,
        holder: String,
        paths: Vec<String>,
    },
    Blocked {
        conflicts: Vec<FieldConflict>,
    },
}

/// Complete outcome of submitting an [`Actor`] batch of [`StateOp`]s through the reconciler.
pub struct ReconcileOutcome {
    pub rev: u64,
    pub status: ReconcileStatus,
    pub snapshot: Value,
    pub write_outcome: Option<WritePcOutcome>,
}

#[derive(Debug, Clone)]
pub struct ExportedDotwork {
    pub filename: String,
    pub skin_hash: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCapabilities {
    pub server: String,
    pub version: String,
    pub grpc: bool,
    pub mcp: bool,
    pub designer: DesignerCapabilities,
    pub vision: VisionCapabilities,
}

/// Live handle for an active built-in designer turn on a session, enabling
/// step-boundary mid-flight steering (`steer_tx`) and cooperative cancellation (`cancelled`).
#[derive(Clone)]
struct ActiveTurnHandle {
    turn_id: String,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    cancel_notify: Arc<tokio::sync::Notify>,
    steer_tx: tokio::sync::mpsc::UnboundedSender<String>,
}

struct ActiveTurnGuard<'a> {
    store: &'a SessionStore,
    session_id: String,
    turn_id: String,
}

impl<'a> Drop for ActiveTurnGuard<'a> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.store.active_turns.lock() {
            if guard
                .get(&self.session_id)
                .is_some_and(|h| h.turn_id == self.turn_id)
            {
                guard.remove(&self.session_id);
            }
        }
    }
}

pub struct SessionStore {
    sessions: RwLock<HashMap<String, Session>>,
    next_id: AtomicU64,
    next_seq: AtomicU64,
    events: broadcast::Sender<SessionEvent>,
    designer: Arc<dyn DesignerProvider>,
    vision: Arc<dyn VisionProvider>,
    synthesizers: Arc<crate::synthesis::SynthesisRegistry>,
    reactors: Arc<WorkspaceReactorRegistry>,
    live_bridge: Arc<LiveStudioBridge>,
    fallback_renderer: Option<Arc<dyn FrameRenderer>>,
    active_exports: std::sync::Mutex<HashMap<String, (String, ExportFormat)>>,
    active_turns: std::sync::Mutex<HashMap<String, ActiveTurnHandle>>,
    feedback: Arc<crate::feedback::FeedbackStore>,
    live_host: live_view::Host,
    grpc_enabled: bool,
    allowed_roots: RwLock<Option<Vec<PathBuf>>>,
    http_base: RwLock<Option<String>>,
    server_mode: RwLock<String>,
    studio_ui_dir: RwLock<Option<PathBuf>>,
    mcp_clients: std::sync::Mutex<HashMap<String, String>>,
}

impl SessionStore {
    pub fn new(
        designer: Arc<dyn DesignerProvider>,
        vision: Arc<dyn VisionProvider>,
        grpc_enabled: bool,
    ) -> Arc<Self> {
        Self::with_renderer(designer, vision, None, grpc_enabled)
    }

    /// Creates a [`SessionStore`] with an optional pluggable fallback [`FrameRenderer`]
    /// (for headless/remote server environments when no browser Studio WebSocket is attached).
    pub fn with_renderer(
        designer: Arc<dyn DesignerProvider>,
        vision: Arc<dyn VisionProvider>,
        fallback_renderer: Option<Arc<dyn FrameRenderer>>,
        grpc_enabled: bool,
    ) -> Arc<Self> {
        let (events, _) = broadcast::channel(256);
        Arc::new(Self {
            sessions: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            next_seq: AtomicU64::new(1),
            events,
            designer,
            vision,
            synthesizers: Arc::new(crate::synthesis::SynthesisRegistry::with_builtins()),
            reactors: Arc::new(WorkspaceReactorRegistry::with_builtins()),
            live_bridge: shared_live_bridge(),
            fallback_renderer,
            active_exports: std::sync::Mutex::new(HashMap::new()),
            active_turns: std::sync::Mutex::new(HashMap::new()),
            feedback: Arc::new(crate::feedback::FeedbackStore::from_env()),
            live_host: crate::live_views::build_live_host(),
            grpc_enabled,
            allowed_roots: RwLock::new(None),
            http_base: RwLock::new(None),
            server_mode: RwLock::new("standalone".to_string()),
            studio_ui_dir: RwLock::new(None),
            mcp_clients: std::sync::Mutex::new(HashMap::new()),
        })
    }

    /// Configure workspace access roots enforced when opening sessions by filesystem path.
    pub fn set_allowed_roots(&self, roots: Vec<PathBuf>) {
        let mut guard = self.allowed_roots.write().expect("allowed_roots lock");
        *guard = if roots.is_empty() { None } else { Some(roots) };
    }

    /// Configured workspace access roots (empty if unrestricted, e.g. native desktop file picker).
    pub fn allowed_roots(&self) -> Vec<PathBuf> {
        self.allowed_roots
            .read()
            .expect("allowed_roots lock")
            .clone()
            .unwrap_or_default()
    }

    /// Record the server's bound loopback HTTP base URL (e.g. `http://127.0.0.1:8651`).
    pub fn set_http_base(&self, base: impl Into<String>) {
        let clean = base.into().trim_end_matches('/').to_string();
        let mut guard = self.http_base.write().expect("http_base lock");
        *guard = if clean.is_empty() { None } else { Some(clean) };
    }

    /// Bound HTTP base URL, if known.
    pub fn http_base(&self) -> Option<String> {
        self.http_base.read().expect("http_base lock").clone()
    }

    /// Record server mode (`"standalone"` or `"embedded"`).
    pub fn set_server_mode(&self, mode: impl Into<String>) {
        let mut guard = self.server_mode.write().expect("server_mode lock");
        *guard = mode.into();
    }

    /// Server mode (`"standalone"` or `"embedded"`).
    pub fn server_mode(&self) -> String {
        self.server_mode.read().expect("server_mode lock").clone()
    }

    /// Override the built Studio UI directory served at `/studio`.
    pub fn set_studio_ui_dir(&self, dir: Option<PathBuf>) {
        let mut guard = self.studio_ui_dir.write().expect("studio_ui_dir lock");
        *guard = dir;
    }

    /// Resolve the built Studio UI directory served at `/studio`.
    pub fn studio_ui_dir(&self) -> Option<PathBuf> {
        self.studio_ui_dir
            .read()
            .expect("studio_ui_dir lock")
            .clone()
            .or_else(crate::config::resolve_default_studio_ui_dir)
    }

    /// Build the full per-session HTTP endpoint URL when [`Self::http_base`] is known.
    pub fn session_endpoint_for(&self, session_id: &str) -> Option<String> {
        self.http_base()
            .map(|base| format!("{base}/api/dotwork/sessions/{session_id}"))
    }

    /// Build a plain browser Studio URL for an open session when [`Self::http_base`] is known.
    pub fn studio_url_for(&self, session_id: &str) -> Option<String> {
        self.http_base()
            .map(|base| format!("{base}/studio/?session={session_id}&layout=slim"))
    }

    /// Register a Streamable HTTP MCP session's client display name (from `initialize.params.clientInfo.name`).
    pub fn register_mcp_client(&self, mcp_session_id: String, client_name: String) {
        if let Ok(mut guard) = self.mcp_clients.lock() {
            guard.insert(mcp_session_id, client_name);
        }
    }

    /// Look up the client display name registered for a Streamable HTTP `Mcp-Session-Id`.
    pub fn mcp_client_name(&self, mcp_session_id: &str) -> Option<String> {
        self.mcp_clients
            .lock()
            .ok()
            .and_then(|guard| guard.get(mcp_session_id).cloned())
    }

    fn canonical_or_absolute(path: &Path) -> PathBuf {
        std::fs::canonicalize(path)
            .or_else(|_| std::path::absolute(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }

    /// Enforce configured `allowed_roots` for path-based session opens.
    pub fn check_path_allowed(&self, path: &Path) -> Result<PathBuf, String> {
        let resolved = Self::canonical_or_absolute(path);
        let guard = self.allowed_roots.read().expect("allowed_roots lock");
        if let Some(ref roots) = *guard {
            if !roots.is_empty() {
                let allowed = roots.iter().any(|root| {
                    let resolved_root = Self::canonical_or_absolute(root);
                    resolved.starts_with(&resolved_root)
                });
                if !allowed {
                    return Err(format!(
                        "Path \"{}\" is outside allowed workspace roots.",
                        path.display()
                    ));
                }
            }
        }
        Ok(resolved)
    }

    /// Find an already-open session matching `path` (by canonicalized path comparison).
    pub fn find_session_by_source_path(&self, path: &Path) -> Option<(String, u64, Value)> {
        let target = Self::canonical_or_absolute(path);
        let guard = self.sessions.read().expect("session lock");
        for session in guard.values() {
            if let Some(ref sp) = session.source_path {
                if Self::canonical_or_absolute(sp) == target {
                    return Some((session.id.clone(), session.rev, session.snapshot_json()));
                }
            }
        }
        None
    }

    pub fn feedback(&self) -> &Arc<crate::feedback::FeedbackStore> {
        &self.feedback
    }

    pub fn live_host(&self) -> &live_view::Host {
        &self.live_host
    }

    /// Record a structured feedback/refinement item, automatically enriching it with live
    /// session telemetry + screenshot PNG when `session_id` is provided, and optionally filing
    /// a labeled GitHub Issue via `gh`.
    pub async fn submit_feedback(
        &self,
        input: crate::feedback::SubmitFeedbackInput,
    ) -> Result<crate::feedback::FeedbackItem, String> {
        let clean_msg = input.message.trim().to_string();
        if clean_msg.is_empty() {
            return Err("Feedback message cannot be empty.".to_string());
        }
        let id = self.feedback.next_id();
        let now = now_epoch_ms();

        let mut project_title = input.project_title.clone();
        let mut engine = input.engine.clone();
        let mut selected_entity = input.selected_entity.clone();
        let mut perf: Option<Value> = None;
        let mut runtime_errors: Vec<String> = Vec::new();
        let mut screenshot_path: Option<String> = None;

        if let Some(ref sid) = input.session_id {
            if let Ok(obs) = self.observe(sid) {
                if project_title.is_none() {
                    project_title = obs
                        .snapshot
                        .get("title")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
                if engine.is_none() {
                    engine = obs
                        .snapshot
                        .get("engine")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
                if selected_entity.is_none() {
                    selected_entity = obs
                        .focus
                        .selected_entity_id
                        .clone()
                        .or_else(|| obs.focus.selected_layer_name.clone());
                }
                if let Some(ref p) = obs.focus.perf {
                    perf = serde_json::to_value(p).ok();
                }
                runtime_errors = obs.focus.runtime_errors.clone();
                if let Some(ref png) = obs.preview_png {
                    screenshot_path = self.feedback.save_screenshot(&id, png);
                }
            }
        }

        let item = crate::feedback::FeedbackItem {
            id: id.clone(),
            created_at_ms: now,
            updated_at_ms: now,
            status: crate::feedback::FeedbackStatus::Open,
            message: clean_msg,
            category: input
                .category
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "studio-feedback".to_string()),
            source: input
                .source
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "studio".to_string()),
            session_id: input.session_id,
            project_title,
            engine,
            selected_entity,
            context_text: input.context_text.filter(|s| !s.trim().is_empty()),
            perf,
            runtime_errors,
            screenshot_path,
            github_issue_url: None,
            resolution_note: None,
        };
        let saved = self.feedback.record(item)?;
        if input.file_github_issue {
            let store_fb = self.feedback.clone();
            let repo = input.github_repo.clone();
            let fb_id = saved.id.clone();
            if let Ok(Ok(with_gh)) = tokio::task::spawn_blocking(move || {
                store_fb.file_github_issue(&fb_id, repo.as_deref())
            })
            .await
            {
                return Ok(with_gh);
            }
        }
        Ok(saved)
    }

    pub fn live_bridge(&self) -> &Arc<LiveStudioBridge> {
        &self.live_bridge
    }

    /// Observe live Studio focus/selection, collaborator awareness, staged variations, and latest canvas preview PNG.
    pub fn observe(&self, session_id: &str) -> Result<SessionObservation, String> {
        let now = now_epoch_ms();
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(SessionObservation {
            snapshot: s.snapshot_json(),
            focus: s.focus.clone(),
            awareness: s.awareness.active_list(now),
            staging: s.staging.clone(),
            preview_png: s.preview_png(),
            live_studio_attached: self.live_bridge.has_live_client(session_id),
        })
    }

    /// Upsert one participant's ephemeral presence on a session (never bumps `rev` or undo).
    /// Also syncs `Session.focus` when a `Human` participant publishes focus state, and optionally
    /// updates the cached `preview_png`.
    pub fn update_presence(
        &self,
        session_id: &str,
        presence: ParticipantPresence,
        preview_png: Option<Vec<u8>>,
    ) -> Result<Vec<ParticipantPresence>, String> {
        let now = now_epoch_ms();
        let (rev, list) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if presence.kind == ParticipantKind::Human {
                if let Some(ref focus) = presence.focus {
                    s.focus = focus.clone();
                }
            }
            if let Some(png) = preview_png {
                s.set_preview_png_silent(&png);
            }
            s.awareness.upsert(presence, now);
            (s.rev, s.awareness.active_list(now))
        };
        self.emit(
            session_id,
            "presence_changed",
            rev,
            json!({ "participants": list }),
        );
        Ok(list)
    }

    /// Remove a participant from a session's ephemeral awareness table (e.g. on WS disconnect).
    pub fn remove_presence(&self, session_id: &str, participant_id: &str) {
        let now = now_epoch_ms();
        let changed = {
            let mut guard = self.sessions.write().expect("session lock");
            if let Some(s) = guard.get_mut(session_id) {
                let removed = s.awareness.remove(participant_id);
                let pruned = s.awareness.prune_expired(now);
                if removed || pruned {
                    if let Some(human_focus) = s.awareness.primary_human_focus(now).cloned() {
                        s.focus = human_focus;
                    }
                    Some((s.rev, s.awareness.active_list(now)))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((rev, list)) = changed {
            self.emit(
                session_id,
                "presence_changed",
                rev,
                json!({ "participants": list }),
            );
        }
    }

    /// Remove a connection-scoped presence entry (never drops sibling tabs or concurrent turns).
    pub fn remove_presence_connection(
        &self,
        session_id: &str,
        participant_id: &str,
        connection_id: Option<&str>,
    ) {
        let now = now_epoch_ms();
        let changed = {
            let mut guard = self.sessions.write().expect("session lock");
            if let Some(s) = guard.get_mut(session_id) {
                let removed = s.awareness.remove_connection(participant_id, connection_id);
                let pruned = s.awareness.prune_expired(now);
                if removed || pruned {
                    if let Some(human_focus) = s.awareness.primary_human_focus(now).cloned() {
                        s.focus = human_focus;
                    }
                    Some((s.rev, s.awareness.active_list(now)))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((rev, list)) = changed {
            self.emit(
                session_id,
                "presence_changed",
                rev,
                json!({ "participants": list }),
            );
        }
    }

    /// Convenience helper for AI agents (built-in Chat, MCP callers, CLI tools) to publish live
    /// co-presence activity atomically under one lock without wiping existing canvas selection.
    pub fn set_agent_activity(
        &self,
        session_id: &str,
        agent_id: &str,
        name: &str,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        self.set_agent_activity_connection(session_id, agent_id, None, name, activity, ttl_ms);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_activity_connection(
        &self,
        session_id: &str,
        agent_id: &str,
        connection_id: Option<&str>,
        name: &str,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        let now = now_epoch_ms();
        let emitted = {
            let mut guard = self.sessions.write().expect("session lock");
            guard.get_mut(session_id).map(|s| {
                s.awareness.patch_activity_connection(
                    agent_id,
                    connection_id,
                    ParticipantKind::Agent,
                    name.to_string(),
                    activity,
                    ttl_ms,
                    now,
                );
                (s.rev, s.awareness.active_list(now))
            })
        };
        if let Some((rev, list)) = emitted {
            self.emit(
                session_id,
                "presence_changed",
                rev,
                json!({ "participants": list }),
            );
        }
    }

    /// Unified multiplayer selection + activity publisher for AI agents — uses the EXACT same
    /// `ParticipantPresence` + `StudioFocus` + `presence_changed` seam as human collaborators.
    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_selection(
        &self,
        session_id: &str,
        agent_id: &str,
        name: &str,
        target_id: Option<String>,
        target_label: Option<String>,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        self.set_agent_selection_connection(
            session_id,
            agent_id,
            None,
            name,
            target_id,
            target_label,
            activity,
            ttl_ms,
        );
    }

    /// Normalize a `.pc` path (stripping leading `/`, `./`, or `pc/`) for cross-file Follow Mode.
    pub fn normalize_pc_focus_path(raw: &str) -> Option<String> {
        let trimmed = raw
            .trim()
            .trim_start_matches('/')
            .trim_start_matches("./")
            .trim_start_matches("pc/")
            .trim_start_matches("./");
        if trimmed.is_empty() || !trimmed.ends_with(".pc") {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    /// Resolve which `.pc` file in the session defines component `target_id` (or matches a `.pc` path).
    pub fn resolve_pc_file_for_target(&self, session_id: &str, target_id: &str) -> Option<String> {
        let tid = target_id.trim();
        if tid.is_empty() {
            return None;
        }
        if let Some(norm) = Self::normalize_pc_focus_path(tid) {
            return Some(norm);
        }
        let guard = self.sessions.read().expect("session lock");
        let s = guard.get(session_id)?;
        let files = s.effective_pc_files();
        let needle_pub = format!("public component {tid}");
        let needle_priv = format!("component {tid}");
        for (path, src) in &files {
            if src.lines().any(|line| {
                let l = line.trim_start();
                let matches = |prefix: &str| {
                    l.strip_prefix(prefix).is_some_and(|rest| {
                        rest.is_empty()
                            || rest.starts_with(' ')
                            || rest.starts_with('{')
                            || rest.starts_with('(')
                    })
                };
                matches(&needle_pub) || matches(&needle_priv)
            }) {
                return Self::normalize_pc_focus_path(path);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_selection_connection(
        &self,
        session_id: &str,
        agent_id: &str,
        connection_id: Option<&str>,
        name: &str,
        target_id: Option<String>,
        target_label: Option<String>,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        self.set_agent_focus_connection(
            session_id,
            agent_id,
            connection_id,
            name,
            None,
            target_id,
            target_label,
            activity,
            ttl_ms,
        );
    }

    /// Unified multiplayer focus + file + selection publisher for AI agents — shares the exact
    /// same `ParticipantPresence` + `StudioFocus` + `presence_changed` plane as human collaborators
    /// so clicking an agent's avatar follows them across files, artboards, and edits seamlessly.
    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_focus_connection(
        &self,
        session_id: &str,
        agent_id: &str,
        connection_id: Option<&str>,
        name: &str,
        active_pc_path: Option<String>,
        target_id: Option<String>,
        target_label: Option<String>,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        let resolved_pc_path = active_pc_path
            .as_deref()
            .and_then(Self::normalize_pc_focus_path)
            .or_else(|| {
                target_id
                    .as_deref()
                    .and_then(|tid| self.resolve_pc_file_for_target(session_id, tid))
            })
            .or_else(|| {
                if target_id.is_none() {
                    return None;
                }
                let now = now_epoch_ms();
                let guard = self.sessions.read().expect("session lock");
                guard.get(session_id).and_then(|s| {
                    s.awareness
                        .active_list(now)
                        .into_iter()
                        .find(|p| p.id == agent_id)
                        .and_then(|p| p.focus)
                        .and_then(|f| f.active_pc_path)
                })
            });

        let focus = if target_id.is_some() || resolved_pc_path.is_some() {
            Some(StudioFocus {
                active_pc_path: resolved_pc_path,
                selected_layer_id: target_id.clone(),
                selected_entity_id: target_id.clone(),
                selected_layer_name: target_label.clone().or(target_id),
                ..StudioFocus::default()
            })
        } else {
            None
        };
        let presence = ParticipantPresence {
            id: agent_id.to_string(),
            connection_id: connection_id.map(str::to_string),
            kind: ParticipantKind::Agent,
            name: name.to_string(),
            focus,
            activity: Some(activity),
            updated_at_ms: now_epoch_ms(),
            ttl_ms,
        };
        let _ = self.update_presence(session_id, presence, None);
    }

    /// Broadcast a `stage.focus` command so connected Studio viewports select `target_id`
    /// and glide the user's camera directly onto it (used when an agent answers "show me where X is").
    pub fn emit_stage_focus(&self, session_id: &str, target_id: &str, label: Option<&str>) {
        self.emit_stage_focus_with_path(session_id, target_id, label, None);
    }

    pub fn emit_stage_focus_with_path(
        &self,
        session_id: &str,
        target_id: &str,
        label: Option<&str>,
        active_pc_path: Option<&str>,
    ) {
        let tid = target_id.trim();
        if tid.is_empty() || tid.len() > 256 {
            return;
        }
        let pc_path = active_pc_path
            .and_then(Self::normalize_pc_focus_path)
            .or_else(|| self.resolve_pc_file_for_target(session_id, tid));
        let rev = {
            let guard = self.sessions.read().expect("session lock");
            guard.get(session_id).map(|s| s.rev).unwrap_or(0)
        };
        self.emit(
            session_id,
            "command_applied",
            rev,
            json!({
                "command": "stage.focus",
                "origin": "agent",
                "params": {
                    "targetId": tid,
                    "label": label,
                    "activePcPath": pc_path,
                },
            }),
        );
    }

    /// Return the current active collaborator & agent presence list for a session.
    pub fn awareness(&self, session_id: &str) -> Result<Vec<ParticipantPresence>, String> {
        let now = now_epoch_ms();
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.awareness.active_list(now))
    }

    /// Capture live single frame, animation filmstrip, or driver sweep via attached Studio (with
    /// graceful single-frame fallback to cached `preview_png` when no live Studio is connected).
    pub async fn capture_visual(
        &self,
        session_id: &str,
        plan: &CapturePlan,
    ) -> Result<CaptureOutput, String> {
        if self.live_bridge.has_live_client(session_id) {
            if let Ok(out) = self.live_bridge.capture(session_id, plan).await {
                if let Some(first) = out.frames.first() {
                    if matches!(plan, CapturePlan::Single { preview_patch: None, .. }) {
                        if let Ok(mut guard) = self.sessions.write() {
                            if let Some(s) = guard.get_mut(session_id) {
                                s.set_preview_png_silent(&first.png_bytes);
                            }
                        }
                    }
                }
                return Ok(out);
            }
        }
        // Pluggable remote/headless renderer fallback (e.g. offscreen wgpu or remote render worker).
        if let Some(ref renderer) = self.fallback_renderer {
            if let Ok(out) = renderer.capture(session_id, plan).await {
                return Ok(out);
            }
        }
        // Final fallback: return cached preview_png when available so offline/headless MCP calls still have eyes.
        let cached = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.preview_png()
        };
        if let Some(png) = cached {
            Ok(CaptureOutput {
                frames: vec![crate::filmstrip::CapturedFrame {
                    label: "cached".to_string(),
                    png_bytes: png.clone(),
                }],
                contact_sheet_png: Some(png),
                metrics: None,
                source: "cached-preview".to_string(),
            })
        } else {
            Err("No live Studio canvas attached and no cached preview available yet. Open this project in Dotwork Studio first.".to_string())
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.events.subscribe()
    }

    pub fn capabilities(&self) -> ServerCapabilities {
        ServerCapabilities {
            server: "dotwork-server".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            grpc: self.grpc_enabled,
            mcp: true,
            designer: self.designer.capabilities(),
            vision: self.vision.capabilities(),
        }
    }

    fn emit(&self, session_id: &str, event_type: &str, rev: u64, payload: Value) {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let _ = self.events.send(SessionEvent {
            seq,
            session_id: session_id.to_string(),
            event_type: event_type.to_string(),
            rev,
            payload,
        });
    }

    pub fn list_sessions(&self) -> Vec<SessionSummaryInfo> {
        let guard = self.sessions.read().expect("session lock");
        let mut out: Vec<_> = guard
            .values()
            .map(|s| SessionSummaryInfo {
                session_id: s.id.clone(),
                title: s.title.clone(),
                rev: s.rev,
                active_design_id: s.active_design_id.clone(),
                design_count: s.designs.len(),
                source_path: s
                    .source_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
            })
            .collect();
        out.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        out
    }

    pub fn open_session(&self, input: OpenSessionInput) -> Result<(String, u64, Value), String> {
        let has_inline_bytes = input
            .dotproj_bytes
            .as_ref()
            .is_some_and(|b| !b.is_empty())
            || input
                .dotwork_bytes
                .as_ref()
                .is_some_and(|b| !b.is_empty());

        let id = match input.session_id.clone() {
            Some(want) => {
                if !valid_session_id(&want) {
                    return Err(format!(
                        "Invalid session id \"{want}\": use 1-64 letters, digits, '-', '_' or '.'."
                    ));
                }
                if let Ok((rev, snap)) = self.snapshot(&want) {
                    return Ok((want, rev, snap));
                }
                if !has_inline_bytes {
                    if let Some(ref src_path) = input.source_path {
                        self.check_path_allowed(src_path)?;
                    }
                }
                want
            }
            None => {
                if !has_inline_bytes {
                    if let Some(ref src_path) = input.source_path {
                        self.check_path_allowed(src_path)?;
                        if let Some(existing) = self.find_session_by_source_path(src_path) {
                            return Ok(existing);
                        }
                    }
                }
                format!("sess-{}", self.next_id.fetch_add(1, Ordering::Relaxed))
            }
        };

        let mut designs = Vec::new();
        let mut title = input.title.clone().unwrap_or_else(|| "Untitled Project".to_string());
        let mut engine = input.engine.clone();
        let mut render_module_id = input.render_module_id.clone();
        let mut active_design_id = String::new();
        let mut assets = BTreeMap::new();
        let mut preview_png = None;
        let mut sources = Vec::new();
        let mut sources_files = BTreeMap::new();
        let mut pc_entries = Vec::new();
        let mut pc_files = BTreeMap::new();
        let mut code_files = BTreeMap::new();
        let mut engine_files = BTreeMap::new();
        let mut conversations = BTreeMap::new();
        let mut room_threads_json: Option<String> = None;
        let mut room_messages_jsonl: Option<String> = None;
        let mut project_fonts: Vec<paperclip::FontConfig> = Vec::new();
        let mut project_global_styles: Vec<String> = Vec::new();
        let mut project_assets_policy: Option<paperclip::AssetPolicy> = None;
        let mut project_targets: Vec<paperclip::TargetEmitConfig> = Vec::new();
        let mut project_root: Option<PathBuf> = None;
        let session_source_path = input.source_path.clone();

        let loaded_proj: Option<DotprojArchive> = if let Some(proj_bytes) =
            input.dotproj_bytes.filter(|b| !b.is_empty())
        {
            Some(DotprojArchive::from_bytes(&proj_bytes)?)
        } else if let Some(ref src_path) = input.source_path {
            if src_path.is_dir() && src_path.join("project.json").is_file() {
                Some(DotprojArchive::from_dir(src_path)?)
            } else if src_path.is_file()
                && src_path.extension().and_then(OsStr::to_str) == Some("dotproj")
            {
                let bytes = std::fs::read(src_path)
                    .map_err(|e| format!("read {}: {e}", src_path.display()))?;
                Some(DotprojArchive::from_bytes(&bytes)?)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(proj) = loaded_proj {
            if input.title.is_none() {
                title = proj.manifest.title.clone();
            }
            if engine.is_none() {
                engine = proj.manifest.engine.clone();
            }
            if render_module_id.is_none() {
                render_module_id = proj.manifest.render_module_id.clone();
            }
            preview_png = proj.preview_png;
            assets = proj.assets;
            sources = proj.manifest.sources;
            sources_files = proj.sources_files;
            pc_entries = proj.manifest.pc_entries;
            pc_files = proj.pc_files;
            code_files = proj.code_files;
            engine_files = proj.engine_files;
            conversations = proj.conversation_logs;
            room_threads_json = proj.room_threads_json;
            room_messages_jsonl = proj.room_messages_jsonl;
            project_fonts = proj.manifest.fonts;
            project_global_styles = proj.manifest.global_styles;
            project_assets_policy = proj.manifest.assets;
            project_targets = proj.manifest.targets;
            if let Some(ref sp) = session_source_path {
                if sp.is_dir() {
                    project_root = Some(sp.clone());
                }
            }
            for entry in &proj.manifest.designs {
                if let Some(raw) = proj.design_bundles.get(&entry.id) {
                    let design = design_from_dotwork_bytes(raw, Some(&entry.id), Some(&entry.name))?;
                    designs.push(design);
                }
            }
            if let Some(active) = proj.manifest.active_design_id {
                if designs.iter().any(|d| d.id == active) {
                    active_design_id = active;
                }
            }
        } else if let Some(dw_bytes) = input.dotwork_bytes.filter(|b| !b.is_empty()) {
            let stem = input
                .filename
                .as_deref()
                .and_then(|f| Path::new(f).file_stem().and_then(OsStr::to_str))
                .map(str::to_string);
            let design = design_from_dotwork_bytes(&dw_bytes, stem.as_deref(), stem.as_deref())?;
            if input.title.is_none() {
                title = design.name.clone();
            }
            active_design_id = design.id.clone();
            designs.push(design);
        } else if let Some(ref src_path) = input.source_path {
            if src_path.is_file() && src_path.extension().and_then(OsStr::to_str) == Some("pc") {
                let graph = paperclip::PcGraph::load_fs(src_path)?;
                let target_str = graph.entry_doc()?.effective_target().to_string();
                if let Ok(raw_pc) = std::fs::read_to_string(src_path) {
                    let fname = src_path
                        .file_name()
                        .and_then(OsStr::to_str)
                        .unwrap_or("main.pc")
                        .to_string();
                    let stem_id = src_path
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("main")
                        .to_string();
                    pc_files.insert(fname.clone(), raw_pc);
                    pc_entries.push(PcEntrypoint {
                        id: stem_id.clone(),
                        path: fname,
                        target: target_str.clone(),
                        label: stem_id,
                        active: true,
                    });
                }
                if target_str == "dotwork/brushwork" {
                    let book = dotwork_paperclip::lower_book(&graph, None)?;
                    if input.title.is_none() {
                        if let Some(ref bname) = book.name {
                            title = bname.clone();
                        }
                    }
                    engine = Some("particle".to_string());
                    assets.insert("book.json".to_string(), book.to_json().into_bytes());
                } else if target_str == "html" || target_str == "any" {
                    // Load transitive imported `.pc` files beside the entry so multi-file HTML
                    // designs (like `sage.pc` importing `./tokens.pc`) compile live in Studio.
                    let base_dir = src_path.parent().unwrap_or_else(|| Path::new("."));
                    let base_canon = std::fs::canonicalize(base_dir)
                        .unwrap_or_else(|_| base_dir.to_path_buf());
                    for doc_path_str in graph.documents.keys() {
                        let dp = Path::new(doc_path_str);
                        if let Ok(raw) = std::fs::read_to_string(dp) {
                            let dp_canon = std::fs::canonicalize(dp)
                                .unwrap_or_else(|_| dp.to_path_buf());
                            let rel = dp_canon
                                .strip_prefix(&base_canon)
                                .ok()
                                .map(|p| p.to_string_lossy().replace('\\', "/"))
                                .unwrap_or_else(|| {
                                    dp.file_name()
                                        .and_then(OsStr::to_str)
                                        .unwrap_or("imported.pc")
                                        .to_string()
                                });
                            pc_files.entry(rel).or_insert(raw);
                        }
                    }
                    if input.title.is_none() {
                        if let Some(stem) = src_path.file_stem().and_then(OsStr::to_str) {
                            title = stem.to_string();
                        }
                    }
                    if engine.is_none() {
                        engine = Some("html".to_string());
                    }
                } else {
                    let packed = load_or_compile_source(src_path)?;
                    let stem = src_path
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("design");
                    let design = design_from_packed(packed, Some(stem), None)?;
                    if input.title.is_none() {
                        title = design.name.clone();
                    }
                    if engine.is_none() {
                        engine = Some("render-module".to_string());
                    }
                    active_design_id = design.id.clone();
                    designs.push(design);
                }
            } else {
                let packed = load_or_compile_source(src_path)?;
                let stem = src_path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or("design");
                let design = design_from_packed(packed, Some(stem), None)?;
                if input.title.is_none() {
                    title = design.name.clone();
                }
                active_design_id = design.id.clone();
                designs.push(design);
            }
        }

        if active_design_id.is_empty() {
            if let Some(first) = designs.first() {
                active_design_id = first.id.clone();
            }
        }

        let mut workspace = WorkspaceDocumentStore::new(ProjectMetaState::default());
        for (k, v) in &sources_files {
            let _ = workspace.seed_blob(
                &format!("sources/{k}"),
                v,
                None,
                Some(RetentionPolicy::ImmutableSource),
            );
        }
        for (k, v) in &pc_files {
            let _ = workspace.seed_text(&format!("pc/{k}"), v, Some(RetentionPolicy::Versioned));
        }
        for (k, v) in &code_files {
            let _ = workspace.seed_text(&format!("code/{k}"), v, Some(RetentionPolicy::Versioned));
        }
        for (k, v) in &engine_files {
            let _ = workspace.seed_text(&format!("engines/{k}"), v, Some(RetentionPolicy::Versioned));
        }
        for (k, v) in &assets {
            let _ = workspace.seed_blob(&format!("assets/{k}"), v, None, Some(RetentionPolicy::Versioned));
        }
        if let Some(ref prev) = preview_png {
            let _ = workspace.seed_blob("preview.png", prev, Some("image/png"), Some(RetentionPolicy::Versioned));
        }

        let mut room = RoomState::new();
        if room_threads_json.is_some() || room_messages_jsonl.is_some() {
            room.hydrate_from_encoded(room_threads_json.as_deref(), room_messages_jsonl.as_deref());
        }
        if !conversations.is_empty() {
            room.hydrate_from_legacy(&conversations);
        }
        if let Some(ref sp) = session_source_path {
            room.load_from_dotproj_dir(sp);
            let dw_cfg = paperclip::DotworkProjectConfig::load(sp);
            if project_root.is_none() {
                project_root = Some(dw_cfg.root_dir.clone());
            }
            if project_fonts.is_empty() && !dw_cfg.paperclip.fonts.is_empty() {
                project_fonts = dw_cfg.paperclip.fonts;
            }
            if project_global_styles.is_empty() && !dw_cfg.paperclip.global_styles.is_empty() {
                project_global_styles = dw_cfg.paperclip.global_styles;
            }
            if project_assets_policy.is_none() && dw_cfg.config_path.is_some() {
                project_assets_policy = Some(dw_cfg.paperclip.assets);
            }
            if project_targets.is_empty() && !dw_cfg.paperclip.targets.is_empty() {
                project_targets = dw_cfg.paperclip.targets;
            }
        }

        let mut session = Session {
            id: id.clone(),
            title,
            engine,
            render_module_id,
            source_path: session_source_path,
            project_root,
            project_fonts,
            project_global_styles,
            project_assets_policy,
            project_targets,
            rev: 1,
            active_design_id,
            designs,
            sources,
            pc_entries,
            workspace,
            html_cache: BTreeMap::new(),
            live_html_cache: None,
            pc_ast_cache: paperclip::ParsedDocCache::new(),
            mount_index: crate::engine_policy::MountDependencyIndex::default(),
            streaming_pc_buffers: BTreeMap::new(),
            conversations,
            room,
            focus: StudioFocus::default(),
            awareness: AwarenessState::default(),
            staging: StagingSet::default(),
            reconciler: SessionReconciler::new(),
            recent_studio_pc_hashes: BTreeMap::new(),
            last_style_id: None,
        };
        let initial_meta = session.capture_meta();
        session.workspace.set_meta_silent(initial_meta);
        let snap = session.snapshot_json();
        self.sessions.write().expect("session lock").insert(id.clone(), session);
        self.emit(&id, "session_opened", 1, json!({ "sessionId": id }));
        Ok((id, 1, snap))
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        let removed = self.sessions.write().expect("session lock").remove(session_id);
        if removed.is_none() {
            return Err(format!("Session \"{session_id}\" not found."));
        }
        self.emit(session_id, "session_closed", 0, json!({ "sessionId": session_id }));
        Ok(())
    }

    pub fn snapshot(&self, session_id: &str) -> Result<(u64, Value), String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok((s.rev, s.snapshot_json()))
    }

    pub fn get_asset(&self, session_id: &str, key: &str) -> Result<Option<Vec<u8>>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let clean = key.trim_start_matches('/');
        if clean.contains("..") || clean.contains('\\') {
            return Err("Invalid asset key.".to_string());
        }
        let stripped = clean.trim_start_matches("assets/");
        if let Some(bytes) = s.workspace.read_bytes(&format!("assets/{stripped}")) {
            return Ok(Some(bytes.to_vec()));
        }
        if let Some(ref root) = s.project_root {
            let root_canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
            for cand_rel in [clean, stripped] {
                let candidate = root_canon.join(cand_rel);
                if let Ok(target) = std::fs::canonicalize(&candidate) {
                    if target.starts_with(&root_canon) && target.is_file() {
                        if let Ok(bytes) = std::fs::read(&target) {
                            return Ok(Some(bytes));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    pub fn import_dotwork(
        &self,
        session_id: &str,
        bytes: &[u8],
        filename: Option<&str>,
        activate: bool,
    ) -> Result<(u64, Value), String> {
        let stem = filename
            .and_then(|f| Path::new(f).file_stem().and_then(OsStr::to_str))
            .unwrap_or("imported");
        let mut design = design_from_dotwork_bytes(bytes, Some(stem), None)?;

        let (rev, snap, design_id) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            // Ensure unique id inside this session if importing another copy.
            if s.designs.iter().any(|d| d.id == design.id) {
                let mut idx = 2usize;
                let base = design.id.clone();
                while s.designs.iter().any(|d| d.id == format!("{base}-{idx}")) {
                    idx += 1;
                }
                design.id = format!("{base}-{idx}");
            }
            let design_id = design.id.clone();
            s.designs.push(design);
            if activate || s.active_design_id.is_empty() {
                s.active_design_id = design_id.clone();
            }
            s.rev += 1;
            (s.rev, s.snapshot_json(), design_id)
        };

        self.emit(
            session_id,
            "dotwork_imported",
            rev,
            json!({ "designId": design_id, "rev": rev }),
        );
        Ok((rev, snap))
    }

    pub fn export_dotwork(
        &self,
        session_id: &str,
        design_id: Option<&str>,
        targets: Option<Vec<String>>,
    ) -> Result<ExportedDotwork, String> {
        let brushwork_export = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let is_brushwork = s.engine.as_deref() == Some("particle")
                || (s.render_module_id.is_none()
                    && s.designs.is_empty()
                    && s.workspace.exists("assets/book.json"));
            if is_brushwork {
                let book_bytes = s
                    .workspace
                    .read_bytes("assets/book.json")
                    .map(|b| b.to_vec());
                let poster_bytes = s
                    .workspace
                    .read_bytes("preview.png")
                    .map(|b| b.to_vec());
                let title = s.title.clone();
                book_bytes.map(|bytes| (title, bytes, poster_bytes))
            } else {
                None
            }
        };

        if let Some((title, book_bytes, poster_bytes)) = brushwork_export {
            let behavior_js = self.bundle_session_behavior_js(session_id)?;
            return pack_brushwork_dotwork(&title, &book_bytes, poster_bytes.as_deref(), behavior_js.as_deref());
        }

        let design = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let target_id = design_id
                .filter(|id| !id.is_empty())
                .unwrap_or(s.active_design_id.as_str());
            s.designs
                .iter()
                .find(|d| d.id == target_id)
                .cloned()
                .ok_or_else(|| format!("Design \"{target_id}\" not found in session \"{session_id}\"."))?
        };

        let platforms = match targets {
            Some(list) if !list.is_empty() => Some(parse_platforms(&list.join(",")).map_err(|e| e.to_string())?),
            _ => None,
        };
        let mut remix = Remix {
            platforms,
            scene: design.scene.clone(),
            ..Remix::default()
        };
        for (k, v) in &design.params {
            remix.params.insert(k.clone(), v.clone());
        }
        for (k, hex) in &design.roles {
            remix.roles.insert(k.clone(), hex.clone());
        }
        for (slot_id, (mime, bytes)) in &design.slot_assets {
            remix.slots.insert(
                slot_id.clone(),
                SlotFill::Asset { mime_type: mime.clone(), bytes: bytes.clone() },
            );
        }

        let needs_remix = !remix.params.is_empty()
            || !remix.roles.is_empty()
            || !remix.slots.is_empty()
            || remix.scene.is_some()
            || remix.platforms.is_some();

        let mut final_packed = if needs_remix {
            match compile(&design.packed, &remix, &Runners::new()) {
                Ok((remixed, _)) => remixed,
                // If shader stage requires an external runner not attached, fall back to updating config directly.
                Err(_) => {
                    let mut fallback = design.packed.clone();
                    let targets: HashMap<String, (String, String)> = fallback
                        .bundle
                        .skin
                        .document
                        .interface
                        .params
                        .iter()
                        .map(|p| (p.id.clone(), (p.target.node.clone(), p.target.param.clone())))
                        .collect();
                    for (k, v) in &design.params {
                        if let Some((node_id, param_id)) = targets.get(k) {
                            fallback
                                .bundle
                                .config
                                .params
                                .entry(node_id.clone())
                                .or_default()
                                .insert(param_id.clone(), v.clone());
                        }
                    }
                    for (k, hex) in &design.roles {
                        fallback.bundle.config.roles.insert(k.clone(), hex.clone());
                    }
                    if let Some(ref sc) = design.scene {
                        fallback.bundle.config.scene = Some(sc.clone());
                    }
                    fallback
                }
            }
        } else {
            design.packed.clone()
        };

        if let Some(behavior_js) = self.bundle_session_behavior_js(session_id)? {
            final_packed.behavior_js = Some(behavior_js);
        }

        let bytes = final_packed
            .to_bytes(Container::Auto)
            .map_err(|e| format!("pack .dotwork: {e}"))?;
        let filename = format!("{}.dotwork", design.id);
        let skin_hash = final_packed.bundle.skin_hash.clone();
        Ok(ExportedDotwork { filename, skin_hash, bytes })
    }

    /// Export the active design's canonical `dotwork.skin/v1` recipe (with live session param
    /// overrides baked in as defaults) into clean formatted Paperclip `.pc` source.
    pub fn export_paperclip_source(
        &self,
        session_id: &str,
        design_id: Option<&str>,
    ) -> Result<String, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let d = match design_id.filter(|id| !id.is_empty()) {
            Some(id) => s
                .designs
                .iter()
                .find(|d| d.id == id)
                .ok_or_else(|| format!("Design \"{id}\" not found."))?,
            None => s
                .active_design()
                .ok_or_else(|| "No design loaded in this session.".to_string())?,
        };
        let schema_skin = d
            .packed
            .bundle
            .skin
            .recipe
            .as_ref()
            .or_else(|| d.packed.bundle.skin.unknown.get(RECIPE_KEY))
            .and_then(|v| Skin::from_value(v.clone()).ok())
            .ok_or_else(|| "Active design does not contain a canonical dotwork.skin/v1 recipe.".to_string())?;
        let mut skin = schema_skin
            .to_core()
            .map_err(|e| format!("convert skin to core IR: {e}"))?;
        // Apply live session param overrides onto param defaults so exported `.pc` matches current Studio state
        for param in &mut skin.params {
            if let Some(val) = d.params.get(&param.id) {
                param.default = val.clone();
            } else if let Some(ref role) = param.role {
                if let Some(hex) = d.roles.get(role) {
                    param.default = Value::String(hex.clone());
                }
            }
        }
        let pc_doc = dotwork_paperclip::skin_to_pc(&skin);
        Ok(paperclip::serialize_document(&pc_doc))
    }

    /// Compute the default export filename for a session + format without rendering anything yet.
    pub fn suggested_export_filename(
        &self,
        session_id: &str,
        format: ExportFormat,
    ) -> Result<String, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let stem = s
            .active_design()
            .map(|d| d.id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| slug_stem(&s.title));
        let ext = format.extension();
        Ok(match format {
            ExportFormat::SpriteSheet => format!("{stem}-sprite.png"),
            ExportFormat::SvgGlyph => format!("{stem}-glyph.svg"),
            _ => format!("{stem}.{ext}"),
        })
    }

    /// Emit live frame-capture progress from an attached Studio WebSocket into `export_progress`.
    pub fn emit_capture_progress(&self, session_id: &str, completed: usize, total: usize) {
        let active = {
            self.active_exports
                .lock()
                .expect("active_exports lock")
                .get(session_id)
                .cloned()
        };
        if let Some((export_id, format)) = active {
            let frac = if total > 0 {
                (completed as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let progress = 0.08 + frac * 0.60;
            self.emit_export_progress(ExportProgress {
                export_id,
                session_id: session_id.to_string(),
                format,
                phase: "capturing".to_string(),
                progress,
                completed_frames: Some(completed),
                total_frames: Some(total),
                filename: None,
                path: None,
                bytes: None,
                message: format!("Capturing frame {completed} / {total}…"),
            });
        }
    }

    /// Broadcast an [`ExportProgress`] update over the session event stream (WS + SSE).
    pub fn emit_export_progress(&self, prog: ExportProgress) {
        let rev = self
            .sessions
            .read()
            .ok()
            .and_then(|g| g.get(&prog.session_id).map(|s| s.rev))
            .unwrap_or(0);
        let payload = serde_json::to_value(&prog).unwrap_or_else(|_| json!({}));
        self.emit(&prog.session_id, "export_progress", rev, payload);
    }

    /// Unified multi-format export pipeline (`.dotwork`, Portable `.html`, `.png`, `.svg` Glyph,
    /// looping `.gif`, `.mov`, `.mp4`, and Sprite Sheet) built over `dotwork-export` + `FrameRenderer`.
    pub async fn export_media(
        &self,
        session_id: &str,
        req: ExportRequest,
    ) -> Result<ExportArtifact, String> {
        self.export_media_with_id(session_id, req, None).await
    }

    /// Unified export pipeline with an explicit `export_id` so UI hosts receive live non-blocking
    /// `export_progress` events through `<DotworkStudio onExportProgress={...} />`.
    pub async fn export_media_with_id(
        &self,
        session_id: &str,
        req: ExportRequest,
        export_id: Option<&str>,
    ) -> Result<ExportArtifact, String> {
        let (title, stem, bundle_json, cached_preview) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let design = req
                .design_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .and_then(|id| s.designs.iter().find(|d| d.id == id))
                .or_else(|| s.active_design());
            let stem = design
                .map(|d| d.id.clone())
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| slug_stem(&s.title));
            let bundle_json = design.map(|d| d.bundle_json.clone()).unwrap_or_default();
            (s.title.clone(), stem, bundle_json, s.preview_png())
        };

        let ext = req.format.extension();
        let filename = match req.format {
            ExportFormat::SpriteSheet => format!("{stem}-sprite.png"),
            ExportFormat::SvgGlyph => format!("{stem}-glyph.svg"),
            _ => format!("{stem}.{ext}"),
        };

        let eid = export_id
            .map(str::to_string)
            .unwrap_or_else(|| format!("exp-{}", self.next_seq.fetch_add(1, Ordering::Relaxed)));
        {
            self.active_exports
                .lock()
                .expect("active_exports lock")
                .insert(session_id.to_string(), (eid.clone(), req.format));
        }
        self.emit_export_progress(ExportProgress {
            export_id: eid.clone(),
            session_id: session_id.to_string(),
            format: req.format,
            phase: "preparing".to_string(),
            progress: 0.04,
            completed_frames: None,
            total_frames: None,
            filename: Some(filename.clone()),
            path: None,
            bytes: None,
            message: format!("Preparing {} export…", ext.to_uppercase()),
        });

        let result: Result<ExportArtifact, String> = async {
            match req.format {
                ExportFormat::Dotwork => {
                let exp = self.export_dotwork(session_id, req.design_id.as_deref(), None)?;
                Ok(ExportArtifact {
                    filename: exp.filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes: exp.bytes,
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Paperclip => {
                let pc_source = self.export_paperclip_source(session_id, req.design_id.as_deref())?;
                Ok(ExportArtifact {
                    filename: filename.clone(),
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes: pc_source.into_bytes(),
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::PortableHtml => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.35,
                    completed_frames: None,
                    total_frames: None,
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing preview frame…".to_string(),
                });
                let latest_png = match self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                        },
                    )
                    .await
                {
                    Ok(cap) => cap.contact_sheet_png.or(cached_preview),
                    Err(_) => cached_preview,
                };
                let effective_bundle = if !bundle_json.is_empty() {
                    bundle_json
                } else {
                    self.export_dotwork(session_id, req.design_id.as_deref(), None)
                        .ok()
                        .and_then(|e| String::from_utf8(e.bytes).ok())
                        .unwrap_or_else(|| "{}".to_string())
                };
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.78,
                    completed_frames: None,
                    total_frames: None,
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Packing offline Portable HTML…".to_string(),
                });
                let include_controls = req.include_controls;
                let title_owned = title.clone();
                let bytes = tokio::task::spawn_blocking(move || {
                    encode_portable_html(
                        &title_owned,
                        &effective_bundle,
                        latest_png.as_deref(),
                        include_controls,
                    )
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Png => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.45,
                    completed_frames: Some(0),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing canvas PNG…".to_string(),
                });
                let cap = self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                        },
                    )
                    .await?;
                let bytes = cap
                    .contact_sheet_png
                    .ok_or_else(|| "No PNG frame captured.".to_string())?;
                let (w, h) = image::load_from_memory(&bytes)
                    .map(|img| (Some(img.width()), Some(img.height())))
                    .unwrap_or((None, None));
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: w,
                    height: h,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::SvgGlyph => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.35,
                    completed_frames: Some(0),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing silhouette…".to_string(),
                });
                let cap = self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                        },
                    )
                    .await?;
                let png = cap
                    .contact_sheet_png
                    .ok_or_else(|| "No frame captured for SVG glyph.".to_string())?;
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.72,
                    completed_frames: Some(1),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Tracing SVG glyph…".to_string(),
                });
                let threshold = req.glyph_threshold.unwrap_or(0.45);
                let (bytes, w, h) =
                    tokio::task::spawn_blocking(move || encode_svg_glyph(&png, threshold))
                        .await
                        .map_err(|e| e.to_string())??;
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: Some(w),
                    height: Some(h),
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Gif | ExportFormat::Mov | ExportFormat::Mp4 | ExportFormat::SpriteSheet => {
                let sampled = build_timeline_plan(&req.timeline);
                let total_samples = match &sampled.plan {
                    CapturePlan::Filmstrip { times, .. } => times.len(),
                    _ => 1,
                };
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.08,
                    completed_frames: Some(0),
                    total_frames: Some(total_samples),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: format!("Capturing 0 / {total_samples} frames…"),
                });
                let cap = self.capture_visual(session_id, &sampled.plan).await?;
                let default_cap_w = match req.format {
                    ExportFormat::Gif => Some(640),
                    ExportFormat::SpriteSheet => Some(280),
                    _ => None,
                };
                let max_w = req.max_width.or(default_cap_w);
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.74,
                    completed_frames: Some(total_samples),
                    total_frames: Some(total_samples),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: format!("Encoding {}…", ext.to_uppercase()),
                });
                let format = req.format;
                let fps = sampled.fps;
                let loop_mode = sampled.loop_mode;
                let (bytes, out_w, out_h, frame_count) = tokio::task::spawn_blocking(move || {
                    let frames = finalize_loop_frames(&cap.frames, &sampled, max_w)?;
                    let count = frames.len();
                    let w = frames.first().map(|f| f.width());
                    let h = frames.first().map(|f| f.height());
                    let (b, ow, oh) = match format {
                        ExportFormat::Gif => encode_gif(&frames, fps).map(|b| (b, w, h))?,
                        ExportFormat::Mov | ExportFormat::Mp4 => {
                            encode_video(&frames, fps, format).map(|b| (b, w, h))?
                        }
                        ExportFormat::SpriteSheet => {
                            encode_sprite_sheet(&frames, max_w.unwrap_or(280))
                                .map(|(b, sw, sh)| (b, Some(sw), Some(sh)))?
                        }
                        _ => unreachable!(),
                    };
                    Ok::<_, String>((b, ow, oh, count))
                })
                .await
                .map_err(|e| e.to_string())??;

                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count,
                    width: out_w,
                    height: out_h,
                    loop_mode,
                })
            }
            }
        }
        .await;

        {
            self.active_exports
                .lock()
                .expect("active_exports lock")
                .remove(session_id);
        }

        if let Err(ref err) = result {
            self.emit_export_progress(ExportProgress {
                export_id: eid,
                session_id: session_id.to_string(),
                format: req.format,
                phase: "error".to_string(),
                progress: 1.0,
                completed_frames: None,
                total_frames: None,
                filename: None,
                path: None,
                bytes: None,
                message: err.clone(),
            });
        }
        result
    }

    /// Pack the entire session into a `.dotproj` ZIP archive (ready to write to disk by Desktop host).
    pub fn export_dotproj(&self, session_id: &str, preview_png: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
        let session = {
            let guard = self.sessions.read().expect("session lock");
            guard
                .get(session_id)
                .cloned()
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?
        };
        let mut archive = DotprojArchive::new(&session.id, &session.title);
        archive.manifest.engine = session.engine.clone();
        archive.manifest.render_module_id = session.render_module_id.clone();
        archive.preview_png = preview_png.or_else(|| session.preview_png());
        archive.assets = session.workspace.bytes_map_under("assets/");
        archive.manifest.sources = session.sources.clone();
        archive.sources_files = session.workspace.bytes_map_under("sources/");
        archive.manifest.pc_entries = session.pc_entries.clone();
        archive.pc_files = session.workspace.text_map_under("pc/");
        archive.code_files = session.workspace.text_map_under("code/");
        archive.engine_files = session.workspace.text_map_under("engines/");
        archive.manifest.conversations = session.conversations.keys().cloned().collect();
        archive.manifest.fonts = session.project_fonts.clone();
        archive.manifest.global_styles = session.project_global_styles.clone();
        archive.manifest.assets = session.project_assets_policy.clone();
        archive.manifest.targets = session.project_targets.clone();
        archive.conversation_logs = session.conversations.clone();
        archive.room_threads_json = session
            .room
            .encode_threads_json()
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
        archive.room_messages_jsonl = session
            .room
            .encode_messages_jsonl()
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
        archive.manifest.active_design_id = if session.active_design_id.is_empty() {
            None
        } else {
            Some(session.active_design_id.clone())
        };
        for design in &session.designs {
            let exported = self.export_dotwork(session_id, Some(&design.id), None)?;
            archive.add_design(
                &design.id,
                &design.name,
                exported.bytes,
                Some(exported.skin_hash),
            );
        }
        archive.to_bytes()
    }

    /// Ingest 1 or more raw attachments (images, videos, SVGs, `.pc`, audio, notes) into the
    /// session's immutable `sources/`, regenerate `pc/theme.pc`, and return style suggestions.
    pub fn ingest_attachments(
        &self,
        session_id: &str,
        inputs: Vec<AttachmentInput>,
        author: &str,
    ) -> Result<(Vec<ProjectSourceItem>, StyleSuggestionSet, Value), String> {
        self.ingest_attachments_with_replace(session_id, inputs, author, false)
    }

    pub fn ingest_attachments_with_replace(
        &self,
        session_id: &str,
        inputs: Vec<AttachmentInput>,
        author: &str,
        replace: bool,
    ) -> Result<(Vec<ProjectSourceItem>, StyleSuggestionSet, Value), String> {
        let mut ingested = Vec::with_capacity(inputs.len());
        for inp in inputs {
            ingested.push(ingest::ingest_attachment(inp)?);
        }

        let (added_items, suggestions, rev, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if replace {
                s.sources.clear();
                s.workspace.clear_sources();
            }
            let mut added = Vec::new();
            let mut tx = WorkspaceTransaction::new(author, "user", "Attach sources");
            tx.record_history = false;
            for item in ingested {
                if let Some(existing) = s.sources.iter().find(|e| e.sha256 == item.item.sha256) {
                    added.push(existing.clone());
                    continue;
                }
                for (k, v) in item.files {
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("sources/{k}"),
                        bytes: v,
                        media_type: None,
                        retention: Some(RetentionPolicy::ImmutableSource),
                    });
                }
                if s.preview_png().is_none() {
                    if let Some(prev) = item.preview_png {
                        tx.ops.push(DocOp::PutBlob {
                            path: "preview.png".to_string(),
                            bytes: prev,
                            media_type: Some("image/png".to_string()),
                            retention: Some(RetentionPolicy::Versioned),
                        });
                    }
                }
                if let Some((pc_name, pc_text)) = item.pc_file {
                    let target = paperclip::parse_document(&pc_text, &pc_name)
                        .map(|d| d.effective_target().to_string())
                        .unwrap_or_else(|_| "any".to_string());
                    let id = Path::new(&pc_name)
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("imported")
                        .to_string();
                    tx.ops.push(DocOp::PutText {
                        path: format!("pc/{pc_name}"),
                        content: pc_text,
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                    if !s.pc_entries.iter().any(|e| e.path == pc_name) {
                        s.pc_entries.push(PcEntrypoint {
                            id: id.clone(),
                            path: pc_name,
                            target,
                            label: id,
                            active: false,
                        });
                    }
                }
                added.push(item.item.clone());
                s.sources.push(item.item);
            }

            // Refresh shared pc/theme.pc from all attached media palettes
            let theme_pc = ingest::build_theme_pc(&s.title, &s.sources);
            tx.ops.push(DocOp::PutText {
                path: "pc/theme.pc".to_string(),
                content: theme_pc,
                media_type: None,
                retention: Some(RetentionPolicy::Versioned),
            });
            if !s.pc_entries.iter().any(|e| e.path == "theme.pc") {
                s.pc_entries.insert(
                    0,
                    PcEntrypoint {
                        id: "theme".to_string(),
                        path: "theme.pc".to_string(),
                        target: "any".to_string(),
                        label: "Theme Tokens".to_string(),
                        active: false,
                    },
                );
            }
            tx.next_meta = Some(s.capture_meta());
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;

            let suggestions = ingest::suggest_styles_for_sources(&s.sources);

            if !added.is_empty() {
                let names: Vec<String> = added.iter().map(|a| a.filename.clone()).collect();
                let source_ids: Vec<String> = added.iter().map(|a| a.id.clone()).collect();
                let msg = ConversationMessage {
                    id: format!("msg-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "user".to_string(),
                    author: author.to_string(),
                    text: format!(
                        "Attached {} source(s): {}",
                        added.len(),
                        names.join(", ")
                    ),
                    source_ids,
                    pc_files_touched: vec!["theme.pc".to_string()],
                    rev: Some(s.rev),
                    style_id: None,
                    quick_replies: Vec::new(),
                };
                s.record_room_legacy_message(MAIN_THREAD_ID, msg);
            }

            (added, suggestions, s.rev, s.snapshot_json())
        };

        self.emit(
            session_id,
            "sources_updated",
            rev,
            json!({
                "addedCount": added_items.len(),
                "styleSuggestions": suggestions,
                "rev": rev,
            }),
        );
        Ok((added_items, suggestions, snap))
    }

    /// Update the artistic role (`subject`, `style-ref`, `motion-ref`, `palette-ref`, `audio`, `note`)
    /// of an ingested source attachment.
    pub fn set_source_role(
        &self,
        session_id: &str,
        source_id: &str,
        role: SourceRole,
    ) -> Result<Value, String> {
        let (rev, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let item = s
                .sources
                .iter_mut()
                .find(|src| src.id == source_id)
                .ok_or_else(|| format!("Source \"{source_id}\" not found."))?;
            item.role = role;
            s.rev += 1;
            (s.rev, s.snapshot_json())
        };
        self.emit(
            session_id,
            "sources_updated",
            rev,
            json!({ "sourceId": source_id, "role": role, "rev": rev }),
        );
        Ok(snap)
    }

    /// Read a raw or derived file under `sources/` (e.g. `derived/src-1234-thumb.png`).
    pub fn get_source_file(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let clean = rel_path.trim_start_matches('/').trim_start_matches("sources/");
        Ok(s.workspace
            .read_bytes(&format!("sources/{clean}"))
            .map(|b| b.to_vec()))
    }

    /// Return all ingested sources, style suggestions, and embedded/derived file bytes.
    pub fn list_sources(&self, session_id: &str) -> Result<ProjectSourcesListing, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let suggestions = ingest::suggest_styles_for_sources(&s.sources);
        Ok(ProjectSourcesListing {
            sources: s.sources.clone(),
            suggestions,
            files: s.workspace.bytes_map_under("sources/"),
        })
    }

    /// List all documents currently stored in the session's unified [`WorkspaceDocumentStore`].
    pub fn list_workspace_docs(&self, session_id: &str) -> Result<Vec<WorkspaceDocListing>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.workspace.list_all())
    }

    /// Read any document (text or binary) from the session's unified [`WorkspaceDocumentStore`].
    pub fn read_workspace_doc(
        &self,
        session_id: &str,
        path: &str,
    ) -> Result<Option<(DocRef, Vec<u8>)>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let Some(doc_ref) = s.workspace.doc_ref(path).cloned() else {
            return Ok(None);
        };
        let Some(bytes) = s.workspace.read_bytes(path) else {
            return Ok(None);
        };
        Ok(Some((doc_ref, bytes.to_vec())))
    }

    /// Apply an atomic multi-file [`WorkspaceTransaction`] across ANY document types
    /// (`.pc`, JS/TS, WGSL shaders, custom engines, images/media), record ONE delta history
    /// step, run all interested [`WorkspaceReactor`]s, and broadcast their minimal patch events!
    pub fn apply_workspace_transaction(
        &self,
        session_id: &str,
        tx: WorkspaceTransaction,
    ) -> Result<(TransactionCommit, ReactorReport, Value), String> {
        let label = tx.label.clone();
        let author = tx.author.clone();
        let (commit, report, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
            if commit.mutated && !commit.changed_paths.is_empty() {
                let pc_touched: Vec<String> = commit
                    .changed_paths
                    .iter()
                    .filter_map(|p| p.strip_prefix("pc/").map(str::to_string))
                    .collect();
                s.record_room_legacy_message(
                    MAIN_THREAD_ID,
                    ConversationMessage {
                        id: next_room_id("msg"),
                        at_ms: now_epoch_ms(),
                        role: "assistant".to_string(),
                        author,
                        text: format!(
                            "{} ({})",
                            label,
                            commit.changed_paths.join(", ")
                        ),
                        source_ids: Vec::new(),
                        pc_files_touched: pc_touched,
                        rev: Some(s.rev),
                        style_id: None,
                        quick_replies: Vec::new(),
                    },
                );
            }
            (commit, report, s.snapshot_json())
        };

        for ev in &report.events {
            self.emit(session_id, &ev.event_type, commit.rev, ev.payload.clone());
        }
        if commit.mutated {
            self.emit(
                session_id,
                "workspace_changed",
                commit.rev,
                json!({
                    "rev": commit.rev,
                    "checkpointId": commit.checkpoint_id,
                    "changedPaths": commit.changed_paths,
                    "reason": "commit",
                }),
            );
        }
        Ok((commit, report, snap))
    }

    /// Engine-agnostic async synthesis: dispatches to whichever registered [`EngineSynthesizer`]
    /// owns `style_id`, gives it a generic [`SynthesisHost`] (Vision, AI Vision JSON, and live
    /// `"synthesis_progress"` event broadcasting), persists any derived artifacts it produced,
    /// and applies its `.pc` / stage outputs cleanly onto the session.
    pub async fn synthesize_style_with_options(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
        art_direction: Option<String>,
    ) -> Result<(SynthesizedOutput, Value), String> {
        let (synth, snap, _cp_id) = self
            .synthesize_style_with_options_and_label(
                session_id,
                style_id,
                author,
                art_direction,
                None,
            )
            .await?;
        Ok((synth, snap))
    }

    pub async fn synthesize_style_with_options_and_label(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
        art_direction: Option<String>,
        checkpoint_label: Option<String>,
    ) -> Result<(SynthesizedOutput, Value, String), String> {
        let (title, sources, sources_files, rev_now) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (
                s.title.clone(),
                s.sources.clone(),
                s.workspace.bytes_map_under("sources/"),
                s.rev,
            )
        };

        struct StoreSynthesisHost<'a> {
            store: &'a SessionStore,
            session_id: String,
            rev: u64,
        }

        impl crate::synthesis::SynthesisHost for StoreSynthesisHost<'_> {
            fn vision_capabilities(&self) -> crate::vision::VisionCapabilities {
                self.store.vision.capabilities()
            }

            fn ai_capabilities(&self) -> crate::designer::DesignerCapabilities {
                self.store.designer.capabilities()
            }

            fn vision<'a>(
                &'a self,
                op: VisionOp,
                image_bytes: &'a [u8],
            ) -> crate::synthesis::HostVisionFuture<'a> {
                self.store.vision.run(op, image_bytes)
            }

            fn ai_vision_json<'a>(
                &'a self,
                system_prompt: &'a str,
                user_prompt: &'a str,
                images: &'a [crate::designer::VisionImageInput],
            ) -> crate::synthesis::HostAiJsonFuture<'a> {
                self.store
                    .designer
                    .vision_json(system_prompt, user_prompt, images)
            }

            fn ai_generate_image<'a>(
                &'a self,
                prompt: &'a str,
                reference_images: &'a [crate::designer::VisionImageInput],
            ) -> crate::synthesis::HostAiImageFuture<'a> {
                self.store
                    .designer
                    .generate_image(prompt, reference_images)
            }

            fn report_progress(&self, progress: crate::synthesis::SynthesisProgress) {
                if let Ok(payload) = serde_json::to_value(&progress) {
                    self.store
                        .emit(&self.session_id, "synthesis_progress", self.rev, payload);
                }
            }
        }

        let req = crate::synthesis::SynthesisRequest {
            run_id: format!("synth-{}", now_epoch_ms()),
            style_id: style_id.to_string(),
            title,
            art_direction,
            sources,
            sources_files,
        };
        let host = StoreSynthesisHost {
            store: self,
            session_id: session_id.to_string(),
            rev: rev_now,
        };

        let result = self.synthesizers.synthesize(&req, &host).await?;
        self.apply_synthesized_output_with_label(
            session_id,
            result.output,
            result.derived_updates,
            author,
            checkpoint_label,
        )
    }

    /// Convenience async wrapper calling `synthesize_style_with_options(..., None)`.
    pub async fn synthesize_style_with_vision(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
    ) -> Result<(SynthesizedOutput, Value), String> {
        self.synthesize_style_with_options(session_id, style_id, author, None)
            .await
    }

    fn apply_synthesized_output_with_label(
        &self,
        session_id: &str,
        synth: SynthesizedOutput,
        derived_updates: Vec<crate::synthesis::DerivedFileUpdate>,
        author: &str,
        checkpoint_label: Option<String>,
    ) -> Result<(SynthesizedOutput, Value, String), String> {
        let (rev, snap, checkpoint_id, reactor_events) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;

            let label = checkpoint_label.unwrap_or_else(|| friendly_style_label(&synth.style_id));
            let by = if author.eq_ignore_ascii_case("ai")
                || author.eq_ignore_ascii_case("assistant")
                || author.eq_ignore_ascii_case("mcp")
            {
                "ai"
            } else {
                "user"
            };
            let mut tx = WorkspaceTransaction::new(author, by, label);
            tx.style_id = Some(synth.style_id.clone());

            for upd in derived_updates {
                tx.ops.push(DocOp::PutBlob {
                    path: format!("sources/{}", upd.artifact.path),
                    bytes: upd.bytes,
                    media_type: Some(upd.artifact.media_type.clone()),
                    retention: Some(RetentionPolicy::ImmutableSource),
                });
                if let Some(src) = s.sources.iter_mut().find(|item| item.id == upd.source_id) {
                    if let Some(pal) = upd.refined_palette {
                        if !pal.is_empty() {
                            src.palette = pal;
                        }
                    }
                    src.derived.retain(|d| d.path != upd.artifact.path);
                    src.derived.push(upd.artifact);
                }
            }

            let palette = ingest::merged_project_palette(&s.sources);

            let mut touched = Vec::new();
            for (path, content) in &synth.pc_files {
                touched.push(path.clone());
                tx.ops.push(DocOp::PutText {
                    path: format!("pc/{path}"),
                    content: content.clone(),
                    media_type: None,
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            for entry in &mut s.pc_entries {
                entry.active = false;
            }
            for new_entry in &synth.pc_entries {
                if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == new_entry.path) {
                    existing.target = new_entry.target.clone();
                    existing.label = new_entry.label.clone();
                    existing.active = new_entry.active;
                } else {
                    s.pc_entries.push(new_entry.clone());
                }
            }

            s.engine = Some(synth.engine.clone());
            s.render_module_id = synth.render_module_id.clone();
            s.last_style_id = Some(synth.style_id.clone());

            if let Some(ref book_bytes) = synth.book_json {
                tx.ops.push(DocOp::PutBlob {
                    path: "assets/book.json".to_string(),
                    bytes: book_bytes.clone(),
                    media_type: Some("application/json".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            if let Some(ref prev) = synth.preview_png {
                tx.ops.push(DocOp::PutBlob {
                    path: "preview.png".to_string(),
                    bytes: prev.clone(),
                    media_type: Some("image/png".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }

            // If targeting a render-module skin and a design is loaded, bind the extracted palette tokens.
            if synth.render_module_id.is_some() {
                if let Ok(d) = s.active_design_mut() {
                    let keys = ["gap", "deep", "far", "ink", "hot1", "hot2", "hot3"];
                    for (idx, k) in keys.iter().enumerate() {
                        if let Some(hex) = palette.get(idx) {
                            d.params.insert((*k).to_string(), Value::String(hex.clone()));
                        }
                    }
                }
            }

            tx.next_meta = Some(s.capture_meta());
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
            let cp_id = commit.checkpoint_id.unwrap_or_default();

            let source_ids: Vec<String> = s.sources.iter().map(|src| src.id.clone()).collect();
            let msg = ConversationMessage {
                id: format!("msg-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "assistant".to_string(),
                author: author.to_string(),
                text: synth.summary.clone(),
                source_ids,
                pc_files_touched: touched,
                rev: Some(s.rev),
                style_id: Some(synth.style_id.clone()),
                quick_replies: synth.quick_replies.clone(),
            };
            s.record_room_legacy_message(MAIN_THREAD_ID, msg);

            if !synth.staged_variations.is_empty() {
                s.staging = StagingSet {
                    proposals: synth.staged_variations.clone(),
                    previewing_id: None,
                };
            } else {
                s.staging.proposals.clear();
                s.staging.previewing_id = None;
            }

            (s.rev, s.snapshot_json(), cp_id, report.events)
        };

        for ev in reactor_events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "style_synthesized",
            rev,
            json!({
                "styleId": synth.style_id,
                "engine": synth.engine,
                "renderModuleId": synth.render_module_id,
                "summary": synth.summary,
                "quickReplies": synth.quick_replies,
                "stagedVariations": synth.staged_variations,
                "checkpointId": checkpoint_id,
                "rev": rev,
            }),
        );
        if !synth.staged_variations.is_empty() {
            self.emit(
                session_id,
                "command_applied",
                rev,
                json!({
                    "command": "variations.propose",
                    "origin": "ai",
                    "rev": rev,
                    "params": { "variations": synth.staged_variations },
                }),
            );
        }
        Ok((synth, snap, checkpoint_id))
    }

    /// Write or update a `.pc` source file inside the session's `pc/` directory via the unified
    /// [`SessionReconciler`] + [`WorkspaceDocumentStore`] pipeline (enforcing locks, active leases,
    /// `base_rev` conflict checks, algebraic inverse undo, and matching [`WorkspaceReactor`]s).
    pub fn write_pc_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        author: &str,
    ) -> Result<WritePcOutcome, String> {
        self.write_pc_file_reconciled(
            session_id,
            rel_path,
            content,
            Actor::from_origin(author),
            None,
            ConflictPolicy::LastWriteWins,
        )
    }

    pub fn write_pc_file_reconciled(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<WritePcOutcome, String> {
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }
        // Validate syntax up-front before touching the reconciler.
        let new_doc = paperclip::parse_document(content, clean).map_err(|e| e.to_string())?;
        // Compute non-destructive cross-file refactor suggestions from Old AST <-> New AST diff
        // before committing the raw file replace (never silently rewrites other files!).
        let refactor_suggestions = {
            let guard = self.sessions.read().expect("session lock");
            guard
                .get(session_id)
                .map(|s| {
                    let pc_files = s.workspace.text_map_under("pc/");
                    let mut docs = BTreeMap::new();
                    for (rel, src) in &pc_files {
                        if let Ok(d) = paperclip::parse_document(src, rel) {
                            docs.insert(paperclip::semantic::normalize_path(rel), d);
                        }
                    }
                    let graph_before = paperclip::PcGraph {
                        entry: paperclip::semantic::normalize_path(clean),
                        documents: docs,
                        ..Default::default()
                    };
                    paperclip::suggest_graph_refactors(&graph_before, clean, &new_doc)
                })
                .unwrap_or_default()
        };
        let label = format!("Edited pc/{clean}");
        let outcome = self.reconcile_batch_core(
            session_id,
            actor,
            &label,
            base_rev,
            vec![StateOp::PcReplace {
                path: clean.to_string(),
                content: content.to_string(),
            }],
            policy,
            None,
            None,
            true,
            refactor_suggestions,
        )?;
        match outcome.status {
            ReconcileStatus::Committed { .. } => {
                let write_out = outcome.write_outcome.ok_or_else(|| {
                    format!("Reconciler did not produce WritePcOutcome for pc/{clean}.")
                })?;
                Ok(write_out)
            }
            ReconcileStatus::Blocked { conflicts } => {
                let first = conflicts
                    .first()
                    .map(|c| format!("{} ({:?})", c.path, c.detail))
                    .unwrap_or_else(|| "conflict".to_string());
                Err(format!("Write blocked by reconciler conflict on {first}."))
            }
            ReconcileStatus::Deferred { holder, lease_id, .. } => Err(format!(
                "Write deferred: path pc/{clean} is currently leased by {holder} ({lease_id})."
            )),
        }
    }

    /// Disk `.pc` roots for all open sessions backed by a filesystem path (exploded `.dotproj`,
    /// single `.pc` file, or folder). Used by [`crate::watch`] to poll external `.pc` edits and
    /// route them through [`Self::ingest_external_pc_change`].
    /// List all filesystem-backed sessions and the `.pc` roots/files they own so `watch.rs` can
    /// poll them and route external edits through [`Self::ingest_external_pc_change`].
    /// Performs all filesystem `stat` calls OUTSIDE the `sessions` read lock and avoids cloning
    /// file contents when listing single-file session paths.
    pub fn watched_pc_targets(&self) -> Vec<WatchedPcTarget> {
        let snapshots: Vec<(String, PathBuf, Vec<String>)> = {
            let guard = self.sessions.read().expect("session lock");
            guard
                .iter()
                .filter_map(|(session_id, s)| {
                    let src_path = s.source_path.as_ref()?.clone();
                    let pc_paths: Vec<String> = s
                        .workspace
                        .list_all()
                        .into_iter()
                        .filter_map(|e| e.path.strip_prefix("pc/").map(str::to_string))
                        .collect();
                    Some((session_id.clone(), src_path, pc_paths))
                })
                .collect()
        };

        let mut out = Vec::new();
        for (session_id, src_path, pc_paths) in snapshots {
            let push_target = |out: &mut Vec<WatchedPcTarget>,
                               session_id: String,
                               root_dir: PathBuf,
                               only_rel_paths: Option<Vec<String>>| {
                let canonical_root_dir =
                    std::fs::canonicalize(&root_dir).unwrap_or_else(|_| root_dir.clone());
                out.push(WatchedPcTarget {
                    session_id,
                    root_dir,
                    canonical_root_dir,
                    only_rel_paths,
                });
            };
            if src_path.is_dir() && src_path.join("project.json").is_file() {
                push_target(&mut out, session_id, src_path.join("pc"), None);
            } else if src_path.is_file()
                && src_path.extension().and_then(OsStr::to_str) == Some("pc")
            {
                if let Some(parent) = src_path.parent() {
                    push_target(&mut out, session_id, parent.to_path_buf(), Some(pc_paths));
                }
            } else if src_path.is_dir() {
                let pc_sub = src_path.join("pc");
                let root_dir = if pc_sub.is_dir() { pc_sub } else { src_path };
                push_target(&mut out, session_id, root_dir, None);
            }
        }
        out
    }

    /// Return `true` if `abs_path` is a `.pc` file owned by at least one active session target
    /// (without reading disk content or mutating session state).
    pub fn owns_external_pc_path_with_targets(
        abs_path: &Path,
        targets: &[WatchedPcTarget],
    ) -> bool {
        if abs_path.extension().and_then(OsStr::to_str) != Some("pc") {
            return false;
        }
        let abs_canon = std::fs::canonicalize(abs_path).unwrap_or_else(|_| abs_path.to_path_buf());
        for target in targets {
            let Ok(rel_os) = abs_canon.strip_prefix(&target.canonical_root_dir) else {
                continue;
            };
            if has_parent_dir_component(rel_os) {
                continue;
            }
            let rel = rel_os.to_string_lossy().replace('\\', "/");
            if rel.is_empty() {
                continue;
            }
            if let Some(ref allowed) = target.only_rel_paths {
                if !allowed.iter().any(|p| p == &rel) {
                    continue;
                }
            }
            return true;
        }
        false
    }

    /// Route an absolute disk `.pc` path through [`Self::ingest_external_pc_change`] using a
    /// pre-fetched slice of [`WatchedPcTarget`]s (avoiding redundant scans inside tight loops).
    pub fn ingest_external_pc_path_with_targets(
        &self,
        abs_path: &Path,
        targets: &[WatchedPcTarget],
    ) -> bool {
        if abs_path.extension().and_then(OsStr::to_str) != Some("pc") {
            return false;
        }
        let abs_canon = std::fs::canonicalize(abs_path).unwrap_or_else(|_| abs_path.to_path_buf());
        let mut matched = false;
        let mut cached_content: Option<String> = None;
        for target in targets {
            let Ok(rel_os) = abs_canon.strip_prefix(&target.canonical_root_dir) else {
                continue;
            };
            if has_parent_dir_component(rel_os) {
                continue;
            }
            let rel = rel_os.to_string_lossy().replace('\\', "/");
            if rel.is_empty() {
                continue;
            }
            if let Some(ref allowed) = target.only_rel_paths {
                if !allowed.iter().any(|p| p == &rel) {
                    continue;
                }
            }
            matched = true;
            if cached_content.is_none() {
                cached_content = std::fs::read_to_string(abs_path).ok();
            }
            if let Some(ref content) = cached_content {
                let _ = self.ingest_external_pc_change(&target.session_id, &rel, content);
            }
        }
        matched
    }

    /// Route an absolute disk `.pc` path through [`Self::ingest_external_pc_change`] for every
    /// active session that owns it. Returns `true` if at least one session matched (so legacy raw
    /// disk reload paths can skip `.pc` files already governed by `SessionStore`).
    pub fn ingest_external_pc_path(&self, abs_path: &Path) -> bool {
        if abs_path.extension().and_then(OsStr::to_str) != Some("pc") {
            return false;
        }
        let targets = self.watched_pc_targets();
        self.ingest_external_pc_path_with_targets(abs_path, &targets)
    }

    /// Ingest an external disk edit to `pc/<rel_path>` (VS Code save, `git checkout`, etc.)
    /// into the authoritative Studio session with ordered SHA-256 self-echo and stale-disk ABA
    /// suppression:
    /// - When disk matches Studio's current committed source, the pending Studio hash frontier for
    ///   this file is cleared (confirming disk caught up, so any subsequent legitimate external
    ///   revert via `git checkout` or IDE undo IS ingested).
    /// - When disk matches an older hash still in the pending Studio frontier (before disk caught
    ///   up), entries up through that hash are drained and the stale flush is suppressed.
    pub fn ingest_external_pc_change(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Option<WritePcOutcome>, String> {
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        if clean.is_empty() || has_parent_dir_component(Path::new(clean)) {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }
        let incoming_hash = crate::dotproj::sha256_hex(content.as_bytes());
        let is_echo_or_stale = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let matches_current = s
                .workspace
                .read_text(&format!("pc/{clean}"))
                .is_some_and(|existing| {
                    crate::dotproj::sha256_hex(existing.as_bytes()) == incoming_hash
                });
            if matches_current {
                // Disk caught up to Studio's current committed state: clear pending frontier so
                // future legitimate external reverts (e.g. `git checkout` back to an older state)
                // are never mistakenly treated as stale flushes.
                s.recent_studio_pc_hashes.remove(clean);
                true
            } else if let Some(hist) = s.recent_studio_pc_hashes.get_mut(clean) {
                if let Some(pos) = hist.iter().position(|h| h == &incoming_hash) {
                    // Disk reported an earlier in-flight Studio commit before catching up to head.
                    // Drain up through `pos` so even older flushes cannot replay either.
                    hist.drain(..=pos);
                    if hist.is_empty() {
                        s.recent_studio_pc_hashes.remove(clean);
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if is_echo_or_stale {
            return Ok(None);
        }
        let outcome = self.write_pc_file_reconciled(
            session_id,
            clean,
            content,
            Actor::from_origin("tool:fs-watch"),
            None,
            ConflictPolicy::LastWriteWins,
        )?;
        Ok(Some(outcome))
    }

    /// Apply a cross-file [`paperclip::GraphMutationOp`] atomically through the unified
    /// [`SessionReconciler`] — updating all affected `.pc` files, Room comment anchors,
    /// and `pc_entries` in a single per-actor undoable transaction!
    pub fn apply_pc_graph_op(
        &self,
        session_id: &str,
        op: paperclip::GraphMutationOp,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<Value, String> {
        self.apply_pc_graph_op_with_options(
            session_id,
            op,
            actor,
            base_rev,
            policy,
            false,
            true,
        )
    }

    /// Apply (or dry-run preview) a cross-file [`paperclip::GraphMutationOp`] atomically
    /// through the unified [`SessionReconciler`].
    #[allow(clippy::too_many_arguments)]
    pub fn apply_pc_graph_op_with_options(
        &self,
        session_id: &str,
        op: paperclip::GraphMutationOp,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
        dry_run: bool,
        include_snapshot: bool,
    ) -> Result<Value, String> {
        let (mut graph, current_rev, current_snap) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let pc_files = s.workspace.text_map_under("pc/");
            let mut docs = BTreeMap::new();
            for (rel, src) in &pc_files {
                let doc = paperclip::parse_document(src, rel)
                    .map_err(|e| format!("Failed to parse `{rel}`: {e}"))?;
                docs.insert(paperclip::semantic::normalize_path(rel), doc);
            }
            let entry = s
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| paperclip::semantic::normalize_path(&e.path))
                .unwrap_or_else(|| op.primary_file());
            let snap = if dry_run && include_snapshot {
                Some(s.snapshot_json())
            } else {
                None
            };
            (
                paperclip::PcGraph {
                    entry,
                    documents: docs,
                    ..Default::default()
                },
                s.rev,
                snap,
            )
        };

        let graph_outcome =
            paperclip::apply_graph_op(&mut graph, &op).map_err(|e| e.to_string())?;

        if dry_run {
            let mut resp = json!({
                "ok": true,
                "dryRun": true,
                "rev": current_rev,
                "changedFiles": graph_outcome.changed_files,
                "addedFiles": graph_outcome.added_files,
                "removedFiles": graph_outcome.removed_files,
                "impact": graph_outcome.impact,
                "externalApiImpacts": graph_outcome.external_api_impacts,
                "anchorRewrites": graph_outcome.anchor_rewrites,
            });
            if let Some(snap) = current_snap {
                resp["snapshot"] = snap;
            }
            return Ok(resp);
        }

        // Translate the multi-file graph diff into ONE atomic StateOp batch for SessionReconciler
        let mut state_ops: Vec<StateOp> = Vec::new();
        for p in graph_outcome
            .changed_files
            .iter()
            .chain(graph_outcome.added_files.iter())
        {
            if let Some(doc) = graph.documents.get(p) {
                state_ops.push(StateOp::PcReplace {
                    path: p.clone(),
                    content: paperclip::serialize_document(doc),
                });
            }
        }
        for p in &graph_outcome.removed_files {
            state_ops.push(StateOp::PcRemove { path: p.clone() });
        }

        if state_ops.is_empty() {
            let (rev, snap) = {
                let guard = self.sessions.read().expect("session lock");
                let s = guard.get(session_id);
                (
                    s.map(|x| x.rev).unwrap_or(0),
                    if include_snapshot {
                        s.map(|x| x.snapshot_json())
                    } else {
                        None
                    },
                )
            };
            let mut resp = json!({
                "ok": true,
                "dryRun": false,
                "rev": rev,
                "changedFiles": [],
                "addedFiles": [],
                "removedFiles": [],
                "impact": graph_outcome.impact,
                "externalApiImpacts": graph_outcome.external_api_impacts,
                "anchorRewrites": graph_outcome.anchor_rewrites,
            });
            if let Some(snap) = snap {
                resp["snapshot"] = snap;
            }
            return Ok(resp);
        }

        let label = format!("Graph refactor ({})", op.primary_file());
        let rec = self.reconcile_batch(session_id, actor, &label, base_rev, state_ops, policy)?;
        match rec.status {
            ReconcileStatus::Committed { .. } => {
                // Rewrite Room comment anchors atomically so pins survive file/component renames
                if !graph_outcome.anchor_rewrites.is_empty() {
                    let mut guard = self.sessions.write().expect("session lock");
                    if let Some(s) = guard.get_mut(session_id) {
                        for rw in &graph_outcome.anchor_rewrites {
                            for thread in s.room.threads.values_mut() {
                                if let Some(ThreadAnchor::Html {
                                    file,
                                    component,
                                    orphaned,
                                    ..
                                }) = &mut thread.anchor
                                {
                                    let norm_file = paperclip::semantic::normalize_path(file);
                                    if norm_file == rw.old_file {
                                        let comp_matches = match &rw.old_component {
                                            None => true,
                                            Some(old_c) => component.as_str() == old_c.as_str(),
                                        };
                                        if comp_matches {
                                            *file = rw.new_file.clone();
                                            if let Some(ref new_c) = rw.new_component {
                                                *component = new_c.clone();
                                            }
                                            *orphaned = false;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let wo = rec.write_outcome;
                let mut resp = json!({
                    "ok": true,
                    "dryRun": false,
                    "rev": rec.rev,
                    "changedFiles": graph_outcome.changed_files,
                    "addedFiles": graph_outcome.added_files,
                    "removedFiles": graph_outcome.removed_files,
                    "impact": graph_outcome.impact,
                    "externalApiImpacts": graph_outcome.external_api_impacts,
                    "anchorRewrites": graph_outcome.anchor_rewrites,
                    "hotReloaded": wo.as_ref().map(|w| w.hot_reloaded).unwrap_or(false),
                    "diagnostics": wo.as_ref().map(|w| &w.diagnostics),
                    "htmlPatchesByCanvas": wo.as_ref().map(|w| &w.html_patches_by_canvas),
                });
                if include_snapshot {
                    resp["snapshot"] = rec.snapshot;
                }
                Ok(resp)
            }
            ReconcileStatus::Blocked { conflicts } => Err(format!(
                "Graph refactor blocked by reconciler conflicts: {conflicts:?}"
            )),
            ReconcileStatus::Deferred { holder, lease_id, .. } => Err(format!(
                "Graph refactor deferred while \"{holder}\" holds lease \"{lease_id}\"."
            )),
        }
    }

    /// Unified multiplayer & AI mutation pipeline: validates locks, leases, and path-level
    /// commutative merges against `base_rev`, applies every [`StateOp`] atomically while recording
    /// exact algebraic `inverse_ops`, commits ONE [`WorkspaceTransaction`], and triggers all
    /// interested [`WorkspaceReactor`]s.
    pub fn reconcile_batch(
        &self,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        policy: ConflictPolicy,
    ) -> Result<ReconcileOutcome, String> {
        self.reconcile_batch_inner(session_id, actor, label, base_rev, ops, policy, None, None, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn reconcile_batch_inner(
        &self,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        policy: ConflictPolicy,
        reverts_tx_id: Option<String>,
        mark_undone: Option<(String, bool)>,
        emit_tx_event: bool,
    ) -> Result<ReconcileOutcome, String> {
        self.reconcile_batch_core(
            session_id,
            actor,
            label,
            base_rev,
            ops,
            policy,
            reverts_tx_id,
            mark_undone,
            emit_tx_event,
            Vec::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn reconcile_batch_core(
        &self,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        policy: ConflictPolicy,
        reverts_tx_id: Option<String>,
        mark_undone: Option<(String, bool)>,
        emit_tx_event: bool,
        refactor_suggestions: Vec<paperclip::RefactorSuggestion>,
    ) -> Result<ReconcileOutcome, String> {
        if ops.is_empty() {
            return Err("reconcile_batch requires at least one StateOp.".to_string());
        }
        let now_ms = now_epoch_ms();
        let (rev, status, snap, reactor_events, write_outcome) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;

            match s.reconciler.prepare_batch(
                &actor,
                label,
                base_rev,
                s.rev,
                &ops,
                policy,
                now_ms,
            ) {
                ReconcileDecision::Deferred {
                    lease_id,
                    holder,
                    paths,
                } => {
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    (
                        rev,
                        ReconcileStatus::Deferred {
                            lease_id,
                            holder,
                            paths,
                        },
                        snap,
                        Vec::new(),
                        None,
                    )
                }
                ReconcileDecision::Blocked { conflicts } => {
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    (
                        rev,
                        ReconcileStatus::Blocked { conflicts },
                        snap,
                        Vec::new(),
                        None,
                    )
                }
                ReconcileDecision::Apply {
                    ops: validated_ops,
                    merged_over_revs,
                } => {
                    // Stage PC document edits per file so errors remain 100% atomic.
                    let mut staged_pc: BTreeMap<String, paperclip::Document> = BTreeMap::new();
                    let mut staged_pc_raw: BTreeMap<String, String> = BTreeMap::new();
                    let mut staged_pc_removed: Vec<String> = Vec::new();
                    let mut staged_designs = s.designs.clone();
                    let mut forward_applied: Vec<StateOp> = Vec::with_capacity(validated_ops.len());
                    let mut inverse_stack: Vec<StateOp> = Vec::with_capacity(validated_ops.len());

                    for op in validated_ops {
                        match op {
                            StateOp::Pc { path, op: pc_op } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                if clean.is_empty() || clean.contains("..") {
                                    return Err(format!("Invalid .pc path \"{path}\"."));
                                }
                                let doc = match staged_pc.entry(clean.clone()) {
                                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                                    std::collections::btree_map::Entry::Vacant(e) => {
                                        let full = format!("pc/{clean}");
                                        let src = staged_pc_raw
                                            .remove(&clean)
                                            .or_else(|| s.workspace.read_text(&full))
                                            .ok_or_else(|| {
                                                format!("Paperclip file \"{full}\" not found in session.")
                                            })?;
                                        let parsed = paperclip::parse_document(&src, &clean)
                                            .map_err(|err| err.to_string())?;
                                        e.insert(parsed)
                                    }
                                };
                                let inv_pc = paperclip::apply_mutation_with_inverse(doc, &pc_op)
                                    .ok_or_else(|| {
                                        format!(
                                            "Mutation op did not match any node in \"pc/{clean}\": {pc_op:?}"
                                        )
                                    })?;
                                forward_applied.push(StateOp::Pc {
                                    path: clean.clone(),
                                    op: pc_op,
                                });
                                inverse_stack.push(StateOp::Pc {
                                    path: clean,
                                    op: inv_pc,
                                });
                            }
                            StateOp::PcReplace { path, content } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                if clean.is_empty() || clean.contains("..") {
                                    return Err(format!("Invalid .pc path \"{path}\"."));
                                }
                                let _parsed = paperclip::parse_document(&content, &clean)
                                    .map_err(|err| err.to_string())?;
                                let full = format!("pc/{clean}");
                                let prev = staged_pc
                                    .remove(&clean)
                                    .map(|d| paperclip::serialize_document(&d))
                                    .or_else(|| staged_pc_raw.get(&clean).cloned())
                                    .or_else(|| s.workspace.read_text(&full));
                                staged_pc_removed.retain(|p| p != &clean);
                                staged_pc_raw.insert(clean.clone(), content.clone());
                                forward_applied.push(StateOp::PcReplace {
                                    path: clean.clone(),
                                    content,
                                });
                                match prev {
                                    Some(old_text) => inverse_stack.push(StateOp::PcReplace {
                                        path: clean,
                                        content: old_text,
                                    }),
                                    None => inverse_stack.push(StateOp::PcRemove { path: clean }),
                                }
                            }
                            StateOp::PcRemove { path } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                if clean.is_empty() || clean.contains("..") {
                                    return Err(format!("Invalid .pc path \"{path}\"."));
                                }
                                let full = format!("pc/{clean}");
                                let prev = staged_pc
                                    .remove(&clean)
                                    .map(|d| paperclip::serialize_document(&d))
                                    .or_else(|| staged_pc_raw.remove(&clean))
                                    .or_else(|| s.workspace.read_text(&full));
                                staged_pc_removed.push(clean.clone());
                                forward_applied.push(StateOp::PcRemove { path: clean.clone() });
                                if let Some(old_text) = prev {
                                    inverse_stack.push(StateOp::PcReplace {
                                        path: clean,
                                        content: old_text,
                                    });
                                }
                            }
                            StateOp::Design {
                                design_id,
                                op: d_op,
                            } => {
                                let target_id = if design_id.trim().is_empty() {
                                    s.active_design_id.clone()
                                } else {
                                    design_id
                                };
                                let idx = staged_designs
                                    .iter()
                                    .position(|d| d.id == target_id)
                                    .or((!staged_designs.is_empty()).then_some(0))
                                    .ok_or_else(|| {
                                        format!("Design \"{target_id}\" not found in session.")
                                    })?;
                                let d = &mut staged_designs[idx];
                                let real_id = d.id.clone();
                                let inv_d = apply_design_op_with_inverse(d, &d_op);
                                forward_applied.push(StateOp::Design {
                                    design_id: real_id.clone(),
                                    op: d_op,
                                });
                                if let Some(inv) = inv_d {
                                    inverse_stack.push(StateOp::Design {
                                        design_id: real_id,
                                        op: inv,
                                    });
                                }
                            }
                        }
                    }

                    // All ops validated & staged cleanly -> commit atomically!
                    s.designs = staged_designs;
                    let mut tx =
                        WorkspaceTransaction::new(actor.id.clone(), actor.history_by(), label);
                    tx.style_id = s.last_style_id.clone();
                    let mut changed_paths = Vec::new();
                    let mut committed_pc_hashes: Vec<(String, String)> = Vec::new();
                    let mut touched_pc_paths: Vec<String> = Vec::new();
                    for (clean, doc) in &staged_pc {
                        let full = format!("pc/{clean}");
                        let target = doc.effective_target().to_string();
                        let stem = Path::new(clean)
                            .file_stem()
                            .and_then(OsStr::to_str)
                            .unwrap_or("main")
                            .to_string();
                        if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == *clean) {
                            existing.target = target;
                        } else {
                            s.pc_entries.push(PcEntrypoint {
                                id: stem.clone(),
                                path: clean.clone(),
                                target,
                                label: stem,
                                active: false,
                            });
                        }
                        let serialized = paperclip::serialize_document(doc);
                        touched_pc_paths.push(clean.clone());
                        if actor.id != "tool:fs-watch" {
                            committed_pc_hashes.push((
                                clean.clone(),
                                crate::dotproj::sha256_hex(serialized.as_bytes()),
                            ));
                        }
                        tx.ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: serialized,
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        changed_paths.push(full);
                    }
                    for (clean, raw) in &staged_pc_raw {
                        let full = format!("pc/{clean}");
                        if let Ok(parsed) = paperclip::parse_document(raw, clean) {
                            let target = parsed.effective_target().to_string();
                            let stem = Path::new(clean)
                                .file_stem()
                                .and_then(OsStr::to_str)
                                .unwrap_or("main")
                                .to_string();
                            if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == *clean) {
                                existing.target = target;
                            } else {
                                s.pc_entries.push(PcEntrypoint {
                                    id: stem.clone(),
                                    path: clean.clone(),
                                    target,
                                    label: stem,
                                    active: false,
                                });
                            }
                        }
                        touched_pc_paths.push(clean.clone());
                        if actor.id != "tool:fs-watch" {
                            committed_pc_hashes.push((
                                clean.clone(),
                                crate::dotproj::sha256_hex(raw.as_bytes()),
                            ));
                        }
                        tx.ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: raw.clone(),
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        changed_paths.push(full);
                    }
                    for clean in &staged_pc_removed {
                        let full = format!("pc/{clean}");
                        s.pc_entries.retain(|e| e.path != *clean);
                        touched_pc_paths.push(clean.clone());
                        tx.ops.push(DocOp::Delete { path: full.clone() });
                        changed_paths.push(full);
                    }
                    tx.next_meta = Some(s.capture_meta());
                    let commit = s.workspace.commit(tx)?;
                    s.rev = commit.rev;

                    // Update pending Studio hash frontier ONLY AFTER `workspace.commit` succeeded.
                    if actor.id == "tool:fs-watch" {
                        for clean in touched_pc_paths {
                            s.recent_studio_pc_hashes.remove(&clean);
                        }
                    } else {
                        for clean in &staged_pc_removed {
                            s.recent_studio_pc_hashes.remove(clean);
                        }
                        for (clean, h) in committed_pc_hashes {
                            let hist = s
                                .recent_studio_pc_hashes
                                .entry(clean)
                                .or_default();
                            if hist.back() != Some(&h) {
                                hist.push_back(h);
                                while hist.len() > 16 {
                                    hist.pop_front();
                                }
                            }
                        }
                    }

                    let report = if changed_paths.is_empty() {
                        ReactorReport::default()
                    } else {
                        s.run_reactors(
                            &self.reactors,
                            &changed_paths,
                            WorkspaceChangeReason::Commit,
                        )
                    };

                    // Re-resolve HTML Room comment anchors after any `.pc` commit so deleted
                    // components/targets explicitly become `orphaned` instead of silently drifting.
                    let anchors_changed = if !changed_paths.is_empty() {
                        s.reconcile_room_anchors()
                    } else {
                        false
                    };
                    if anchors_changed {
                        if let Some(ref sp) = s.source_path {
                            let _ = s.room.persist_to_dotproj_dir(sp);
                        }
                    }

                    inverse_stack.reverse();
                    if let Some((target_tx_id, flag)) = mark_undone {
                        s.reconciler.mark_undone(&target_tx_id, flag);
                    }
                    let entry = s.reconciler.record_committed(
                        s.rev,
                        now_ms,
                        actor.clone(),
                        label,
                        forward_applied,
                        inverse_stack,
                        reverts_tx_id,
                    );
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    let pc_touched = !staged_pc.is_empty() || !staged_pc_raw.is_empty() || !staged_pc_removed.is_empty();
                    let write_out = if !pc_touched {
                        None
                    } else {
                        Some(WritePcOutcome {
                            snapshot: snap.clone(),
                            diagnostics: report.pc_diagnostics,
                            hot_reloaded: report.hot_reloaded,
                            html_output: report.html_output,
                            html_patches: report.html_patches,
                            html_patches_by_canvas: report.html_patches_by_canvas,
                            mounted_artifacts_updated: report.mounted_artifacts_updated,
                            nodes: report.nodes,
                            refactor_suggestions: refactor_suggestions.clone(),
                        })
                    };
                    let mut all_events = report.events;
                    if anchors_changed {
                        all_events.push(crate::workspace_reactors::ReactorEvent {
                            event_type: "room_anchors_updated".to_string(),
                            payload: json!({ "rev": rev }),
                        });
                    }
                    (
                        rev,
                        ReconcileStatus::Committed {
                            tx: entry,
                            merged_over_revs,
                        },
                        snap,
                        all_events,
                        write_out,
                    )
                }
            }
        };

        for ev in &reactor_events {
            let mut payload = ev.payload.clone();
            if ev.event_type == "pc_updated" && !refactor_suggestions.is_empty() {
                if let Some(obj) = payload.as_object_mut() {
                    obj.insert(
                        "refactorSuggestions".to_string(),
                        json!(&refactor_suggestions),
                    );
                }
            }
            self.emit(session_id, &ev.event_type, rev, payload);
        }
        match &status {
            ReconcileStatus::Committed {
                tx,
                merged_over_revs,
            } if emit_tx_event => {
                self.emit(
                    session_id,
                    "tx_committed",
                    rev,
                    json!({
                        "tx": tx,
                        "mergedOverRevs": merged_over_revs,
                    }),
                );
            }
            ReconcileStatus::Committed { .. } => {}
            ReconcileStatus::Deferred {
                lease_id,
                holder,
                paths,
            } => {
                self.emit(
                    session_id,
                    "batch_deferred",
                    rev,
                    json!({
                        "leaseId": lease_id,
                        "holder": holder,
                        "paths": paths,
                    }),
                );
            }
            ReconcileStatus::Blocked { .. } => {}
        }

        Ok(ReconcileOutcome {
            rev,
            status,
            snapshot: snap,
            write_outcome,
        })
    }

    /// Acquire an ephemeral drag/edit lease on a [`FieldPath`] for any participant.
    pub fn acquire_lease(
        &self,
        session_id: &str,
        actor: &Actor,
        path: FieldPath,
        ttl_ms: u64,
    ) -> Result<FieldLease, String> {
        let now_ms = now_epoch_ms();
        let (rev, lease) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let lease = s
                .reconciler
                .acquire_lease(actor.id.clone(), path, ttl_ms, now_ms)
                .map_err(|c| format!("Field \"{}\" is already held: {:?}", c.path, c.detail))?;
            (s.rev, lease)
        };
        self.emit(session_id, "lease_acquired", rev, json!({ "lease": lease }));
        Ok(lease)
    }

    /// Release an active lease and automatically replay any deferred batches queued against it!
    pub fn release_lease(
        &self,
        session_id: &str,
        lease_id: &str,
    ) -> Result<Vec<ReconcileOutcome>, String> {
        let (rev, lease, deferred) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let (lease, deferred) = s
                .reconciler
                .release_lease(lease_id)
                .ok_or_else(|| format!("Unknown lease \"{lease_id}\"."))?;
            (s.rev, lease, deferred)
        };
        self.emit(
            session_id,
            "lease_released",
            rev,
            json!({ "leaseId": lease.id, "path": lease.path.display(), "deferredCount": deferred.len() }),
        );
        let mut replayed = Vec::with_capacity(deferred.len());
        for batch in deferred {
            let outcome = self.reconcile_batch(
                session_id,
                batch.actor,
                &batch.label,
                None,
                batch.ops,
                ConflictPolicy::DeferOnLease,
            )?;
            replayed.push(outcome);
        }
        Ok(replayed)
    }

    /// Set or clear a hard [`FieldLock`] on any [`FieldPath`].
    pub fn set_field_lock(
        &self,
        session_id: &str,
        path: FieldPath,
        owner: Option<String>,
        locked: bool,
    ) -> Result<(u64, Value), String> {
        let (rev, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if locked {
                s.reconciler.set_lock(path.clone(), owner.clone());
            } else {
                s.reconciler.clear_lock(&path);
            }
            (s.rev, s.snapshot_json())
        };
        self.emit(
            session_id,
            "lock_changed",
            rev,
            json!({ "path": path.display(), "owner": owner, "locked": locked }),
        );
        Ok((rev, snap))
    }

    /// Per-actor Undo: reverses ONLY `actor`'s most recent non-undone transaction via its exact
    /// inverse ops through the same reconciler — preserving concurrent peer/AI work cleanly!
    pub fn undo_actor(
        &self,
        session_id: &str,
        actor: Actor,
    ) -> Result<Option<ReconcileOutcome>, String> {
        let target = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.reconciler.latest_undoable_for_actor(&actor.id).cloned()
        };
        let Some(entry) = target else {
            return Ok(None);
        };
        let label = format!("Undo: {}", entry.label);
        let outcome = self.reconcile_batch_inner(
            session_id,
            actor,
            &label,
            None,
            entry.inverse_ops,
            ConflictPolicy::RejectOnConflict,
            Some(entry.id.clone()),
            Some((entry.id, true)),
            true,
        )?;
        Ok(Some(outcome))
    }

    /// Per-actor Redo: reapplies `actor`'s most recently undone transaction cleanly.
    pub fn redo_actor(
        &self,
        session_id: &str,
        actor: Actor,
    ) -> Result<Option<ReconcileOutcome>, String> {
        let target = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.reconciler.latest_redoable_for_actor(&actor.id).cloned()
        };
        let Some(entry) = target else {
            return Ok(None);
        };
        let label = format!("Redo: {}", entry.label);
        let outcome = self.reconcile_batch_inner(
            session_id,
            actor,
            &label,
            None,
            entry.forward_ops,
            ConflictPolicy::RejectOnConflict,
            None,
            Some((entry.id, false)),
            true,
        )?;
        Ok(Some(outcome))
    }

    /// Selective Revert: reverts any specific transaction `tx_id` (authored by self, another human,
    /// or an AI agent) without rewinding unrelated edits.
    pub fn revert_tx(
        &self,
        session_id: &str,
        tx_id: &str,
        by_actor: Actor,
    ) -> Result<ReconcileOutcome, String> {
        let entry = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.reconciler
                .entry_by_id(tx_id)
                .cloned()
                .ok_or_else(|| format!("Transaction \"{tx_id}\" not found."))?
        };
        if entry.inverse_ops.is_empty() {
            return Err(format!("Transaction \"{tx_id}\" has no revertible operations."));
        }
        let label = format!("Revert: {}", entry.label);
        self.reconcile_batch_inner(
            session_id,
            by_actor,
            &label,
            None,
            entry.inverse_ops,
            ConflictPolicy::RejectOnConflict,
            Some(entry.id.clone()),
            Some((entry.id, true)),
            true,
        )
    }

    /// Thin convenience wrapper over [`SessionStore::reconcile_batch`] for single-file `.pc` AST
    /// mutations.
    pub fn mutate_pc_file(
        &self,
        session_id: &str,
        rel_path: &str,
        ops: &[paperclip::MutationOp],
        author: &str,
        label: Option<&str>,
    ) -> Result<(u64, WritePcOutcome), String> {
        let state_ops: Vec<StateOp> = ops
            .iter()
            .cloned()
            .map(|op| StateOp::Pc {
                path: rel_path.to_string(),
                op,
            })
            .collect();
        let tx_label = label
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Mutated pc/{rel_path}"));
        let outcome = self.reconcile_batch(
            session_id,
            Actor::from_origin(author),
            &tx_label,
            None,
            state_ops,
            ConflictPolicy::RejectOnConflict,
        )?;
        match outcome.status {
            ReconcileStatus::Committed { .. } => Ok((
                outcome.rev,
                outcome.write_outcome.unwrap_or(WritePcOutcome {
                    snapshot: outcome.snapshot,
                    diagnostics: Vec::new(),
                    hot_reloaded: false,
                    html_output: None,
                    html_patches: None,
                    html_patches_by_canvas: BTreeMap::new(),
                    mounted_artifacts_updated: BTreeMap::new(),
                    nodes: None,
                    refactor_suggestions: Vec::new(),
                }),
            )),
            ReconcileStatus::Deferred {
                lease_id, holder, ..
            } => Err(format!(
                "Mutation deferred while \"{holder}\" holds lease \"{lease_id}\"."
            )),
            ReconcileStatus::Blocked { conflicts } => {
                Err(format!("Mutation blocked by conflicts: {conflicts:?}"))
            }
        }
    }

    /// Build the Project Graph Index classifying every `pc/*.pc` file cleanly into:
    /// - `tokenFiles` (pure untargeted tokens shared across EVERY engine)
    /// - `styleLibraries` (engine-scoped reusable styles & triggers)
    /// - `canvases` (engine-scoped renderable canvases with declarative `EngineCapabilities`)
    /// - `embeddableWidgets` (public components mountable inside engines with `supportsChildMounts`)
    /// - `allTokens` (merged map of universal token values across all Token Files)
    pub fn project_pc_index(&self, session_id: &str) -> Result<Value, String> {
        let sessions = self.sessions.read().expect("session lock");
        let s = sessions
            .get(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;

        let pc_files = s.effective_pc_files();
        let engine_files = s.workspace.text_map_under("engines/");
        let reg = session_engine_registry(&engine_files);
        let caps_by_target: BTreeMap<String, paperclip::engine::EngineCapabilities> = reg
            .capabilities_list()
            .into_iter()
            .map(|c| (c.target_id.clone(), c))
            .collect();

        let mut token_files = Vec::new();
        let mut style_libraries = Vec::new();
        let mut canvases = Vec::new();
        let mut embeddable_widgets = Vec::new();
        let mut all_tokens = Map::new();
        let mut importers_by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut component_used_by: BTreeMap<String, Vec<Value>> = BTreeMap::new();

        for (path, src) in &pc_files {
            if !path.ends_with(".pc") {
                continue;
            }
            let Ok(doc) = paperclip::parse_document(src, path) else {
                continue;
            };
            let mut ns_to_file: BTreeMap<String, String> = BTreeMap::new();
            for imp in &doc.imports {
                let resolved = paperclip::semantic::normalize_path(
                    &paperclip::semantic::resolve_relative_path(path, &imp.path),
                );
                ns_to_file.insert(imp.namespace.clone(), resolved.clone());
                let list = importers_by_file.entry(resolved).or_default();
                if !list.contains(path) {
                    list.push(path.clone());
                }
            }
            fn walk_used_components(
                owner_file: &str,
                owner_comp: &str,
                el: &paperclip::ElementNode,
                ns_to_file: &BTreeMap<String, String>,
                out: &mut BTreeMap<String, Vec<Value>>,
            ) {
                let target_file = match el.namespace.as_deref() {
                    Some(ns) => ns_to_file.get(ns).cloned(),
                    None => Some(owner_file.to_string()),
                };
                if let Some(tf) = target_file {
                    if el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                        let key = format!("{tf}::{}", el.tag);
                        let list = out.entry(key).or_default();
                        let entry = json!({
                            "file": owner_file,
                            "component": owner_comp,
                            "nodeId": el.id,
                        });
                        if !list.iter().any(|v| {
                            v.get("file").and_then(Value::as_str) == Some(owner_file)
                                && v.get("component").and_then(Value::as_str) == Some(owner_comp)
                        }) {
                            list.push(entry);
                        }
                    }
                }
                for child in &el.children {
                    match child {
                        paperclip::ChildNode::Element(c) => {
                            walk_used_components(owner_file, owner_comp, c, ns_to_file, out);
                        }
                        paperclip::ChildNode::Slot { children, .. }
                        | paperclip::ChildNode::Insert { children, .. } => {
                            for sc in children {
                                if let paperclip::ChildNode::Element(c) = sc {
                                    walk_used_components(owner_file, owner_comp, c, ns_to_file, out);
                                }
                            }
                        }
                        paperclip::ChildNode::Text { .. } => {}
                    }
                }
            }
            for comp in &doc.components {
                if let Some(ref root) = comp.render {
                    walk_used_components(path, &comp.name, root, &ns_to_file, &mut component_used_by);
                }
            }
            for frame in &doc.frames {
                walk_used_components(path, "Frame", frame, &ns_to_file, &mut component_used_by);
            }
            match doc.classify_kind() {
                paperclip::PcFileKind::TokenFile => {
                    let mut file_tokens = Map::new();
                    for tok in &doc.tokens {
                        if tok.is_public {
                            let val = paperclip::expr_to_json_value(&tok.value);
                            file_tokens.insert(tok.name.clone(), val.clone());
                            all_tokens.insert(tok.name.clone(), val);
                        }
                    }
                    collect_ns_tokens("", &doc.namespaces, &mut file_tokens, &mut all_tokens);
                    token_files.push(json!({
                        "path": path,
                        "tokens": file_tokens,
                    }));
                }
                paperclip::PcFileKind::StyleLibrary { target } => {
                    let styles: Vec<String> = doc
                        .styles
                        .iter()
                        .filter(|st| st.is_public)
                        .filter_map(|st| st.name.clone())
                        .collect();
                    let triggers: Vec<String> = doc
                        .triggers
                        .iter()
                        .filter(|tr| tr.is_public)
                        .map(|tr| tr.name.clone())
                        .collect();
                    style_libraries.push(json!({
                        "path": path,
                        "target": target,
                        "styles": styles,
                        "triggers": triggers,
                    }));
                }
                paperclip::PcFileKind::Canvas { target } => {
                    let components: Vec<String> =
                        doc.components.iter().map(|c| c.name.clone()).collect();
                    for comp in &doc.components {
                        if comp.is_public {
                            embeddable_widgets.push(json!({
                                "path": path,
                                "target": target,
                                "component": comp.name,
                            }));
                        }
                    }
                    let label = s
                        .pc_entries
                        .iter()
                        .find(|e| e.path == *path)
                        .map(|e| e.label.clone())
                        .unwrap_or_else(|| path.trim_end_matches(".pc").to_string());
                    let capabilities = caps_by_target.get(&target).cloned();
                    canvases.push(json!({
                        "path": path,
                        "target": target,
                        "label": label,
                        "components": components,
                        "capabilities": capabilities,
                    }));
                }
            }
        }

        Ok(json!({
            "tokenFiles": token_files,
            "styleLibraries": style_libraries,
            "canvases": canvases,
            "embeddableWidgets": embeddable_widgets,
            "allTokens": all_tokens,
            "importersByFile": importers_by_file,
            "componentUsedBy": component_used_by,
        }))
    }

    /// Create a new sibling `.pc` Canvas targeting a specific rendering engine (`html`,
    /// `dotwork/skin`, or `dotwork/brushwork`), automatically ensuring a pure `pc/theme.pc`
    /// Token File exists in the project.
    pub fn create_canvas_pc(
        &self,
        session_id: &str,
        target: &str,
        name: Option<&str>,
        author: &str,
    ) -> Result<(String, WritePcOutcome), String> {
        let (title, sources, existing_files) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (
                s.title.clone(),
                s.sources.clone(),
                s.workspace.text_map_under("pc/").keys().cloned().collect::<Vec<_>>(),
            )
        };

        // Ensure pure `theme.pc` Token File exists first
        if !existing_files.iter().any(|k| k == "theme.pc") {
            let theme_pc = crate::ingest::build_theme_pc(&title, &sources);
            let _ = self.write_pc_file(session_id, "theme.pc", &theme_pc, author)?;
        }

        let base_stem = name
            .map(|n| {
                n.trim()
                    .trim_end_matches(".pc")
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| match target {
                "html" => "card".to_string(),
                "dotwork/skin" => "skin".to_string(),
                "dotwork/brushwork" => "brushwork".to_string(),
                other => other.replace('/', "-"),
            });

        let mut candidate = format!("{base_stem}.pc");
        let mut idx = 2usize;
        while existing_files.contains(&candidate) {
            candidate = format!("{base_stem}-{idx}.pc");
            idx += 1;
        }

        let comp_name = base_stem
            .split(['-', '_'])
            .filter(|s| !s.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<String>();
        let comp_name = if comp_name.is_empty() {
            "Canvas".to_string()
        } else {
            comp_name
        };

        let content = match target {
            "html" => format!(
                "target html\n\n\
import \"./theme.pc\" as theme\n\n\
public style cardSurface {{\n\
  background: var(theme.surface)\n\
  color: var(theme.ink)\n\
  border: 1px solid var(theme.border)\n\
  border-radius: var(theme.radius)\n\
}}\n\n\
/** @frame(x: 40, y: 40, width: 480, height: 260) */\n\
public component {comp_name} {{\n\
  prop title = \"{}\"\n\
  variant hovered trigger {{ \":hover\", \":focus-visible\" }}\n\
  render article root {{\n\
    style extends cardSurface {{\n\
      padding: 24px\n\
      display: flex\n\
      flex-direction: column\n\
      gap: 12px\n\
    }}\n\
    style variant hovered {{\n\
      border-color: var(theme.hot2)\n\
    }}\n\
    h2 heading {{\n\
      style {{ margin: 0; color: var(theme.ink) }}\n\
      text title\n\
    }}\n\
    slot children\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            ),
            "dotwork/skin" => format!(
                "target dotwork/skin\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  namespace ink {{\n\
    prop lines = var(theme.ink) {{ bind: \"ink\", label: \"Lines\", role: ink }}\n\
    prop deep  = var(theme.deep) {{ label: \"Deep\" }}\n\
    prop far   = var(theme.far) {{ label: \"Far\" }}\n\
    prop gap   = var(theme.gap) {{ label: \"Gap\", role: paper }}\n\
  }}\n\
  namespace stream {{\n\
    prop hot1 = var(theme.hot1) {{ label: \"Accent 1\", role: accent }}\n\
    prop hot2 = var(theme.hot2) {{ label: \"Accent 2\" }}\n\
    prop hot3 = var(theme.hot3) {{ label: \"Accent 3\" }}\n\
  }}\n\
  variant calm trigger {{ tap }}\n\
  render Skin(temporal: continuous, mixSpace: oklab) {{\n\
    Pass main(kind: wgsl, entry: \"shaders/main.wgsl\")\n\
  }}\n\
}}\n"
            ),
            "dotwork/brushwork" => format!(
                "target dotwork/brushwork\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  render Book(title: \"{}\") {{\n\
    Scene opening(bg: var(theme.gap)) {{\n\
      Entity subject(dots: 6000) {{\n\
        style {{\n\
          color: var(theme.ink)\n\
        }}\n\
        Flow drift(kind: \"wander\", far: 0.03, duration: 9s)\n\
      }}\n\
    }}\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            ),
            other => format!(
                "target {other}\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  prop accent = var(theme.ink)\n\
  render Stage root {{\n\
    style {{ color: var(theme.ink) }}\n\
  }}\n\
}}\n"
            ),
        };

        let outcome = self.write_pc_file(session_id, &candidate, &content, author)?;
        Ok((candidate, outcome))
    }

    /// Compile any `.pc` file in the session through [`dotwork_paperclip::dotwork_engine_registry`]
    /// (returning `targetId`, `capabilities`, `nodes`, `payload`, and `diagnostics`).
    /// For `target html`, also seeds `html_cache` so subsequent edits stream minimal [`HtmlPatch`]es!
    pub fn compile_pc_engine(&self, session_id: &str, pc_path: &str) -> Result<Value, String> {
        let clean = pc_path.trim_start_matches('/').trim_start_matches("pc/");
        let mut sessions = self.sessions.write().expect("session lock");
        let s = sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let pc_files = s.effective_pc_files();
        let engine_files = s.workspace.text_map_under("engines/");
        if !pc_files.contains_key(clean) {
            return Err(format!("Paperclip file \"{clean}\" not found."));
        }
        let mut mem = paperclip::MemoryFileLoader::default();
        for (k, v) in &pc_files {
            mem = mem.with_file(k.clone(), v.clone());
        }
        let graph = paperclip::PcGraph::load_cached(clean, &mem, &mut s.pc_ast_cache)?;
        let reg = session_engine_registry(&engine_files);
        let diagnostics = paperclip::validate_graph(&graph, &reg.schema_registry());
        let asset_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/assets"),
            None => format!("/api/dotwork/sessions/{session_id}/assets"),
        };
        let asset_keys: Vec<String> = s
            .workspace
            .bytes_map_under("assets/")
            .into_keys()
            .collect();
        let resolver = paperclip::HttpUrlAssetResolver::new(asset_base, s.project_root.clone())
            .with_keys(asset_keys);
        let global_styles: Vec<String> = s
            .project_global_styles
            .iter()
            .map(|entry| {
                if paperclip::is_external_or_data_url(entry) {
                    entry.clone()
                } else if let Some(ref root) = s.project_root {
                    let p = root.join(entry);
                    std::fs::read_to_string(&p).unwrap_or_else(|_| entry.clone())
                } else {
                    entry.clone()
                }
            })
            .collect();
        let compile_ctx = paperclip::engine::EngineCompileContext {
            asset_resolver: Some(&resolver),
            extra_fonts: &s.project_fonts,
            global_styles: &global_styles,
        };
        let mut compiled = reg.compile_with_mounts(&graph, &compile_ctx)?;
        crate::engine_policy::stamp_mount_read_only(
            &mut compiled.mounted_artifacts,
            &pc_files,
            s.project_root.as_deref(),
        );
        if compiled.capabilities.supports_child_mounts {
            if let Ok(html_out) =
                serde_json::from_value::<paperclip_html::HtmlCssOutput>(compiled.payload.clone())
            {
                s.html_cache.insert(clean.to_string(), html_out);
            }
        }
        s.mount_index.record_canvas_compile(clean, &compiled, &graph);
        Ok(json!({
            "targetId": compiled.target_id,
            "capabilities": compiled.capabilities,
            "nodes": compiled.nodes,
            "payload": compiled.payload,
            "mountedArtifacts": compiled.mounted_artifacts,
            "diagnostics": diagnostics,
        }))
    }

    pub fn read_pc_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        Ok(s.workspace.read_text(&format!("pc/{clean}")))
    }

    pub fn list_pc_files(
        &self,
        session_id: &str,
    ) -> Result<(Vec<PcEntrypoint>, BTreeMap<String, String>), String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let raw_files = s.workspace.text_map_under("pc/");
        let pc_only: BTreeMap<String, String> = raw_files
            .into_iter()
            .filter(|(k, _)| k.ends_with(".pc"))
            .collect();
        let mut entries: Vec<PcEntrypoint> = s
            .pc_entries
            .iter()
            .filter(|e| pc_only.contains_key(&e.path))
            .cloned()
            .collect();
        for (rel, src) in &pc_only {
            if !entries.iter().any(|e| e.path == *rel) {
                let target = paperclip::parse_document(src, rel)
                    .map(|d| d.effective_target().to_string())
                    .unwrap_or_else(|_| "any".to_string());
                let stem = Path::new(rel)
                    .file_stem()
                    .and_then(|st| st.to_str())
                    .unwrap_or("main")
                    .to_string();
                entries.push(PcEntrypoint {
                    id: rel.trim_end_matches(".pc").replace('/', "-"),
                    path: rel.clone(),
                    target,
                    label: stem,
                    active: false,
                });
            }
        }
        Ok((entries, pc_only))
    }

    /// Produce a compressed, addressable Paperclip AST outline (with `#source_id` handles and
    /// optional progressive zoom via `focus`) for ultra-fast, low-token LLM AST inspection and
    /// direct `session_mutate` editing without touching raw `.pc` text.
    pub fn pc_outline(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        opts: &paperclip::OutlineOptions,
    ) -> Result<paperclip::AstOutline, String> {
        let graph = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let files = s.workspace.text_map_under("pc/");
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let mut loader = paperclip::MemoryFileLoader::default();
            for (k, v) in files {
                loader = loader.with_file(k, v);
            }
            paperclip::PcGraph::load_cached(&entry, &loader, &mut s.pc_ast_cache)?
        };
        paperclip::outline_graph(&graph, opts)
    }

    /// Infer the complete target-agnostic [`paperclip::GraphInterface`] (components across the
    /// ENTIRE workspace AST filtered by target compatibility, usage-inferred prop types &
    /// constraints, variants, slots, named nodes, drivers, visible tokens, suggested auto-import
    /// paths/aliases, and cross-workspace where-used references) for the active `.pc` entrypoint.
    pub fn pc_interface(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<paperclip::GraphInterface, String> {
        let (graph, workspace_docs, mountable_targets) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let files = s.effective_pc_files();
            let engine_files = s.workspace.text_map_under("engines/");
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let mut loader = paperclip::MemoryFileLoader::default();
            for (k, v) in &files {
                loader = loader.with_file(k.clone(), v.clone());
            }
            let graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut s.pc_ast_cache)?;
            let entry_target = graph
                .entry_doc()
                .map(|d| d.effective_target().to_string())
                .unwrap_or_else(|_| "any".to_string());
            let reg = session_engine_registry(&engine_files);
            let all_caps = reg.capabilities_list();
            let entry_caps = all_caps.iter().find(|c| c.target_id == entry_target);
            let mountable_targets: Vec<String> = match entry_caps {
                Some(cap) if cap.supports_child_mounts => {
                    let explicit = cap
                        .composition
                        .as_ref()
                        .map(|c| c.accepts_child_targets.clone())
                        .unwrap_or_default();
                    if explicit.is_empty() {
                        // Engine accepts ANY registered mountable target dynamically!
                        all_caps
                            .iter()
                            .filter(|other| {
                                other.target_id != entry_target
                                    && other.composition.as_ref().is_some_and(|c| c.mountable)
                            })
                            .map(|other| other.target_id.clone())
                            .collect()
                    } else {
                        explicit
                    }
                }
                _ => Vec::new(),
            };
            let mut workspace_docs = BTreeMap::new();
            for (rel_path, src) in &files {
                if !rel_path.ends_with(".pc") {
                    continue;
                }
                if let Ok(doc) = s.pc_ast_cache.parse_cached(rel_path, src, &loader) {
                    workspace_docs.insert(rel_path.clone(), doc.clone());
                } else if let Ok((doc, _)) = paperclip::parse_document_streaming(src, rel_path) {
                    workspace_docs.insert(rel_path.clone(), doc);
                }
            }
            (graph, workspace_docs, mountable_targets)
        };
        let target_refs: Vec<&str> = mountable_targets.iter().map(String::as_str).collect();
        let schemas = dotwork_paperclip::dotwork_schema_registry();
        paperclip::infer_workspace_graph_interface_with_schemas(
            &graph,
            &workspace_docs,
            &target_refs,
            &schemas,
        )
    }

    /// Build the multi-file semantic index (`PcSemanticIndex`) across ALL `.pc` files in the
    /// session workspace (including unimported / unshowcased files and live stream overlays).
    pub fn pc_index(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<paperclip::PcSemanticIndex, String> {
        let (entry, parsed_docs) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let files = s.effective_pc_files();
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)
                .unwrap_or_else(|_| files.keys().next().cloned().unwrap_or_default());
            let mut docs = BTreeMap::new();
            for (path, src) in files {
                if let Ok(doc) = paperclip::parse_document(&src, &path) {
                    docs.insert(path, (doc, Some(src)));
                } else if let Ok((doc, _)) = paperclip::parse_document_streaming(&src, &path) {
                    docs.insert(path, (doc, Some(src)));
                }
            }
            (entry, docs)
        };
        Ok(paperclip::PcSemanticIndex::build(&entry, &parsed_docs))
    }

    /// Compile an open session's `.pc` entry directly to readable multi-target source code
    /// (`react`, `swiftui`, `compose`, or `tokens[:json|css|scss|ts|swift]`), sharing the live
    /// session AST cache and returning compiler diagnostics alongside emitted files.
    pub fn compile_pc_target(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        target: &str,
        package: Option<&str>,
    ) -> Result<Value, String> {
        let (entry, graph, rev) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let files = s.effective_pc_files();
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let mut loader = paperclip::MemoryFileLoader::default();
            for (k, v) in &files {
                loader = loader.with_file(k.clone(), v.clone());
            }
            let graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut s.pc_ast_cache)?;
            (entry, graph, s.rev)
        };

        let schemas = dotwork_paperclip::dotwork_schema_registry();
        let diagnostics = paperclip::validate_graph(&graph, &schemas);
        let stem = Path::new(&entry)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Component");
        let pascal_stem = paperclip::lower::to_pascal_case(stem);
        let normalized_target = target.trim().to_ascii_lowercase();

        let (canonical_target, files, emitted_types, emitted_components) = match normalized_target
            .as_str()
        {
            "react" | "tsx" | "html" => {
                let lowered = paperclip_html::lower_html_css(&graph)?;
                let css_filename = format!("{stem}.pc.css");
                let tsx_filename = format!("{stem}.pc.tsx");
                let dts_filename = format!("{stem}.pc.d.ts");
                let tsx = paperclip_html::emit_react_tsx(&lowered, &format!("./{css_filename}"));
                let dts = paperclip_html::emit_react_dts(&lowered);
                let components: Vec<String> = graph
                    .entry_doc()
                    .map(|d| d.components.iter().map(|c| c.name.clone()).collect())
                    .unwrap_or_default();
                let types: Vec<String> = graph
                    .entry_doc()
                    .map(|d| d.types.iter().map(|t| t.name.clone()).collect())
                    .unwrap_or_default();
                (
                    "react".to_string(),
                    vec![
                        json!({ "filename": tsx_filename, "language": "tsx", "code": tsx }),
                        json!({ "filename": css_filename, "language": "css", "code": lowered.css }),
                        json!({ "filename": dts_filename, "language": "ts", "code": dts }),
                    ],
                    types,
                    components,
                )
            }
            "swiftui" | "swift" => {
                let out = dotwork_paperclip::paperclip_native::compile_swiftui(&graph)?;
                (
                    "swiftui".to_string(),
                    vec![json!({
                        "filename": format!("{pascal_stem}.swift"),
                        "language": "swift",
                        "code": out.swift,
                    })],
                    out.emitted_types,
                    out.emitted_components,
                )
            }
            "compose" | "kotlin" | "kt" => {
                let opts = dotwork_paperclip::paperclip_native::ComposeOptions {
                    package: package
                        .filter(|p| !p.trim().is_empty())
                        .unwrap_or("paperclip.generated")
                        .to_string(),
                };
                let out =
                    dotwork_paperclip::paperclip_native::compile_compose_with_options(&graph, &opts)?;
                (
                    "compose".to_string(),
                    vec![json!({
                        "filename": format!("{pascal_stem}.kt"),
                        "language": "kotlin",
                        "code": out.kotlin,
                    })],
                    out.emitted_types,
                    out.emitted_components,
                )
            }
            t if t == "tokens" || t.starts_with("tokens:") => {
                let fmt_str = t.strip_prefix("tokens:").unwrap_or("json");
                let fmt = paperclip::TokenExportFormat::parse(fmt_str).ok_or_else(|| {
                    format!(
                        "Unknown token format `{fmt_str}`. Use json, css, scss, ts, or swift."
                    )
                })?;
                let code = paperclip::export_tokens(&graph, fmt)?;
                let filename = if fmt_str == "swift" {
                    format!("{pascal_stem}Tokens.swift")
                } else {
                    format!("{stem}.tokens.{fmt_str}")
                };
                (
                    format!("tokens:{fmt_str}"),
                    vec![json!({
                        "filename": filename,
                        "language": fmt_str,
                        "code": code,
                    })],
                    Vec::new(),
                    Vec::new(),
                )
            }
            other => {
                return Err(format!(
                    "Unsupported Paperclip compile target \"{other}\". Use react, swiftui, compose, or tokens[:json|css|scss|ts|swift]."
                ));
            }
        };

        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "revision": rev,
            "entry": entry,
            "target": canonical_target,
            "files": files,
            "emittedTypes": emitted_types,
            "emittedComponents": emitted_components,
            "diagnostics": diagnostics,
        }))
    }

    /// Sub-millisecond multi-signal semantic search (`pc_find`) combining `.pc` AST names,
    /// doc-comments, `@aka(...)` aliases, inferred visual traits, showcase call-site texts,
    /// live host spatial ARIA + `data-pc-source` UI nodes, and recent focus history.
    pub fn pc_find(
        &self,
        session_id: &str,
        query: &str,
        limit: Option<usize>,
        include_tokens: bool,
    ) -> Result<paperclip::SearchResponse, String> {
        let idx = self.pc_index(session_id, None)?;
        let obs = self.observe(session_id).ok();
        let live_ui = obs
            .as_ref()
            .map(|o| o.focus.live_ui.clone())
            .unwrap_or_default();
        let mut recent_targets = Vec::new();
        if let Some(ref o) = obs {
            if let Some(ref e) = o.focus.selected_entity_id {
                recent_targets.push(e.clone());
            }
            if let Some(ref f) = o.focus.focused_entity_id {
                recent_targets.push(f.clone());
            }
            if let Some(ref l) = o.focus.selected_layer_name {
                recent_targets.push(l.clone());
            }
        }
        Ok(idx.search(&paperclip::SearchRequest {
            query: query.to_string(),
            limit: limit.unwrap_or(6),
            include_tokens,
            live_ui,
            recent_targets,
        }))
    }

    /// Surgical L2 component slice reader: returns ONLY the requested component's `.pc` source
    /// lines + referenced token values + showcase artboard usages (~15-20x smaller than full files).
    pub fn pc_read_component(
        &self,
        session_id: &str,
        file: &str,
        component: &str,
    ) -> Result<paperclip::ComponentSlice, String> {
        let norm = file
            .trim()
            .trim_start_matches("pc/")
            .trim_start_matches("./")
            .to_string();
        let (src, doc, idx, token_values) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let files = s.effective_pc_files();
            let matched_key = files
                .keys()
                .find(|k| *k == &norm || k.ends_with(&format!("/{norm}")))
                .cloned()
                .ok_or_else(|| format!("Paperclip file \"{file}\" not found in session."))?;
            let src = files.get(&matched_key).cloned().unwrap_or_default();
            let doc = paperclip::parse_document(&src, &matched_key)
                .map_err(|e| format!("Failed to parse \"{matched_key}\": {e:?}"))?;
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, None)
                .unwrap_or_else(|_| matched_key.clone());
            let mut docs = BTreeMap::new();
            for (path, text) in &files {
                if let Ok(d) = paperclip::parse_document(text, path) {
                    docs.insert(path.clone(), (d, Some(text.clone())));
                }
            }
            let idx = paperclip::PcSemanticIndex::build(&entry, &docs);
            let mut token_values = BTreeMap::new();
            for t in &idx.tokens {
                token_values.insert(t.name.clone(), t.value_summary.clone());
            }
            (src, doc, idx, token_values)
        };
        paperclip::extract_component_slice(&norm, &src, &doc, component, &token_values, Some(&idx))
    }

    /// Project the session's active (or specified) `.pc` entrypoint into a Figma/Paperclip
    /// Layers tree (`Component`, `Instance` with virtual `Insert` slot rows, `Slot`, `Scene`, `Element`, `Text`).
    /// Includes any active live-streaming `.pc` overlay buffers so mid-stream edits appear live!
    pub fn pc_layer_tree(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<paperclip::PcLayerTree, String> {
        let (entry, rev, graph_opt) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let rev = s.rev;
            let files = s.effective_pc_files();
            if files.is_empty() {
                return Ok(paperclip::PcLayerTree {
                    revision: rev,
                    ..paperclip::PcLayerTree::default()
                });
            }
            let Ok(entry) = resolve_pc_entry_path(&s.pc_entries, &files, entry_path) else {
                return Ok(paperclip::PcLayerTree {
                    revision: rev,
                    ..paperclip::PcLayerTree::default()
                });
            };
            let mut loader = paperclip::MemoryFileLoader::default();
            for (k, v) in files {
                loader = loader.with_file(k, v);
            }
            let graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut s.pc_ast_cache).ok();
            (entry, rev, graph)
        };
        match graph_opt {
            Some(graph) => {
                let schemas = dotwork_paperclip::dotwork_schema_registry();
                let mut tree = paperclip::project_layer_tree_with_schemas(&graph, &schemas);
                tree.revision = rev;
                Ok(tree)
            }
            None => Ok(paperclip::PcLayerTree {
                entry,
                target: String::new(),
                revision: rev,
                nodes: Vec::new(),
            }),
        }
    }

    /// Stream real-time `.pc` edits (IDE keystrokes or frontier-model token chunks) directly to the
    /// live Studio canvas via tolerant AST recovery + incremental `HtmlPatch` diffing without
    /// polluting undo history. `mode`: `"replace" | "append" | "commit" | "abort"`.
    pub fn stream_pc_chunk(
        &self,
        session_id: &str,
        rel_path: &str,
        mode: &str,
        chunk: &str,
        author: &str,
    ) -> Result<Value, String> {
        self.stream_pc_chunk_with_options(
            session_id,
            rel_path,
            mode,
            chunk,
            Actor::from_origin(author),
            None,
            None,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stream_pc_chunk_with_options(
        &self,
        session_id: &str,
        rel_path: &str,
        mode: &str,
        chunk: &str,
        actor: Actor,
        stream_id: Option<&str>,
        base_rev: Option<u64>,
        include_snapshot: bool,
    ) -> Result<Value, String> {
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }
        let sid_key = stream_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}:{clean}", actor.id));

        if mode == "commit" {
            let (final_content, effective_base_rev) = {
                let mut guard = self.sessions.write().expect("session lock");
                let s = guard
                    .get_mut(session_id)
                    .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
                let buffered = s.streaming_pc_buffers.remove(&sid_key);
                if s.streaming_pc_buffers.is_empty() {
                    s.live_html_cache = None;
                }
                let buffered_base = buffered.as_ref().and_then(|b| b.base_rev);
                let content = if chunk.is_empty() {
                    buffered.map(|b| b.content).unwrap_or_default()
                } else {
                    chunk.to_string()
                };
                (content, base_rev.or(buffered_base))
            };
            let policy = if effective_base_rev.is_some() {
                ConflictPolicy::RejectOnConflict
            } else {
                ConflictPolicy::LastWriteWins
            };
            let outcome = self.write_pc_file_reconciled(
                session_id,
                clean,
                &final_content,
                actor,
                effective_base_rev,
                policy,
            )?;
            let patch_count: usize = outcome
                .html_patches_by_canvas
                .values()
                .map(Vec::len)
                .sum();
            let rev = outcome
                .snapshot
                .get("rev")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let mut resp = json!({
                "ok": true,
                "mode": "commit",
                "streamId": sid_key,
                "path": clean,
                "applied": true,
                "rev": rev,
                "hotReloaded": outcome.hot_reloaded,
                "patchCount": patch_count,
                "diagnostics": outcome.diagnostics,
                "htmlPatchesByCanvas": outcome.html_patches_by_canvas,
                "mountedArtifactsUpdated": outcome.mounted_artifacts_updated,
                "refactorSuggestions": outcome.refactor_suggestions,
            });
            if include_snapshot {
                resp["snapshot"] = outcome.snapshot;
            }
            return Ok(resp);
        }

        if mode == "abort" {
            let (rev, payload) = {
                let mut guard = self.sessions.write().expect("session lock");
                let s = guard
                    .get_mut(session_id)
                    .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
                s.streaming_pc_buffers.remove(&sid_key);
                // Revert connected clients cleanly from the ephemeral `live_html_cache` back to
                // the untouched committed `html_cache`, then drop `live_html_cache` if idle.
                let mut revert_patches_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>> =
                    BTreeMap::new();
                let mut first_revert_patches: Option<Vec<paperclip_html::HtmlPatch>> = None;
                if let Some(live_cache) = s.live_html_cache.as_mut() {
                    for (canvas, committed_out) in &s.html_cache {
                        if let Some(ephemeral_out) = live_cache.get(canvas) {
                            let patches = paperclip_html::diff_html(ephemeral_out, committed_out);
                            if !patches.is_empty() {
                                if first_revert_patches.is_none() {
                                    first_revert_patches = Some(patches.clone());
                                }
                                revert_patches_by_canvas.insert(canvas.clone(), patches);
                            }
                        }
                    }
                }
                if s.streaming_pc_buffers.is_empty() {
                    s.live_html_cache = None;
                }
                let mut revert_artifacts = BTreeMap::new();
                for key in s
                    .mount_index
                    .affected_artifact_keys_for_files(&[clean.to_string()])
                {
                    if let Some(committed) = s.mount_index.artifacts.get(&key) {
                        revert_artifacts.insert(key, committed.clone());
                    }
                }
                let payload = if !revert_patches_by_canvas.is_empty() || !revert_artifacts.is_empty() {
                    json!({
                        "path": clean,
                        "aborted": true,
                        "hotReloaded": true,
                        "htmlPatches": first_revert_patches,
                        "htmlPatchesByCanvas": revert_patches_by_canvas,
                        "mountedArtifactsUpdated": revert_artifacts,
                        "rev": s.rev,
                    })
                } else {
                    let report = s.run_reactors(
                        &self.reactors,
                        &[format!("pc/{clean}")],
                        WorkspaceChangeReason::Restore,
                    );
                    report
                        .events
                        .into_iter()
                        .find(|e| e.event_type == "pc_updated")
                        .map(|e| e.payload)
                        .unwrap_or_else(|| json!({ "path": clean, "aborted": true }))
                };
                (s.rev, payload)
            };
            self.emit(session_id, "pc_updated", rev, payload);
            return Ok(json!({ "ok": true, "mode": "abort", "streamId": sid_key, "path": clean }));
        }

        // Streaming ephemeral update ("replace" or "append")
        let (rev, applied, recovered, patch_count, diagnostics, emit_payload) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let now = now_epoch_ms();
            s.evict_expired_streams(now);
            let buf = match mode {
                "append" => {
                    let entry = s
                        .streaming_pc_buffers
                        .entry(sid_key.clone())
                        .or_insert_with(|| StreamPcBuffer {
                            stream_id: sid_key.clone(),
                            path: clean.to_string(),
                            actor_id: actor.id.clone(),
                            base_rev,
                            content: s
                                .workspace
                                .read_text(&format!("pc/{clean}"))
                                .unwrap_or_default(),
                            parsed: None,
                            updated_at_ms: now,
                        });
                    entry.content.push_str(chunk);
                    entry.updated_at_ms = now;
                    entry.content.clone()
                }
                _ => {
                    let prev_base = s
                        .streaming_pc_buffers
                        .get(&sid_key)
                        .and_then(|b| b.base_rev);
                    s.streaming_pc_buffers.insert(
                        sid_key.clone(),
                        StreamPcBuffer {
                            stream_id: sid_key.clone(),
                            path: clean.to_string(),
                            actor_id: actor.id.clone(),
                            base_rev: base_rev.or(prev_base),
                            content: chunk.to_string(),
                            parsed: None,
                            updated_at_ms: now,
                        },
                    );
                    chunk.to_string()
                }
            };

            let (parsed_doc, recovered) = match paperclip::parse_document_streaming(&buf, clean) {
                Ok(pair) => pair,
                Err(err) => {
                    return Ok(json!({
                        "ok": true,
                        "mode": mode,
                        "path": clean,
                        "applied": false,
                        "keepingLastGood": true,
                        "bytes": buf.len(),
                        "diagnostics": [
                            {
                                "severity": "error",
                                "altitude": "syntax",
                                "file": clean,
                                "line": err.span.line,
                                "col": err.span.col,
                                "code": "pc.syntax_error",
                                "message": err.message,
                            }
                        ],
                    }));
                }
            };

            // Cache the parsed Document directly on the stream buffer so we NEVER re-parse or
            // re-serialize it downstream!
            if let Some(entry) = s.streaming_pc_buffers.get_mut(&sid_key) {
                entry.parsed = Some(parsed_doc.clone());
            }

            let target = parsed_doc.effective_target().to_string();
            let mut mem = paperclip::MemoryFileLoader::default();
            for (k, v) in s.workspace.text_map_under("pc/") {
                mem = mem.with_file(k, v);
            }
            let overlays = s.active_streaming_overlays(now);

            let engine_files = s.workspace.text_map_under("engines/");
            let reg = session_engine_registry(&engine_files);
            let diagnostics = paperclip::PcGraph::load_cached_with_overlays(
                clean,
                &mem,
                &mut s.pc_ast_cache,
                &overlays,
            )
            .map(|g| paperclip::validate_graph(&g, &reg.schema_registry()))
            .unwrap_or_default();

            let mut candidate_html_entries = Vec::new();
            for entry in s.pc_entries.iter().filter(|e| e.active && e.target == "html") {
                if !candidate_html_entries.contains(&entry.path) {
                    candidate_html_entries.push(entry.path.clone());
                }
            }
            if target == "html" && !candidate_html_entries.iter().any(|p| p == clean) {
                candidate_html_entries.push(clean.to_string());
            }
            for entry in &s.pc_entries {
                if entry.target == "html" && !candidate_html_entries.contains(&entry.path) {
                    candidate_html_entries.push(entry.path.clone());
                }
            }
                let mut html_entries = s.pc_ast_cache.affected_entries_with_overlays(
                    &[clean.to_string()],
                    &candidate_html_entries,
                    &mem,
                    &overlays,
                );
                for canvas in s.mount_index.affected_canvases_for_files(&[clean.to_string()]) {
                    if !html_entries.contains(&canvas) {
                        html_entries.push(canvas);
                    }
                }

                // Seed isolated `live_html_cache` lazily from committed `s.html_cache` so streaming
                // never contaminates the committed baseline!
                if s.live_html_cache.is_none() {
                    s.live_html_cache = Some(s.html_cache.clone());
                }
                let live_cache = s.live_html_cache.as_mut().expect("live_html_cache seeded");
                let batch = crate::workspace_reactors::lower_and_diff_html_entries_with_overlays(
                    &mem,
                    &html_entries,
                    live_cache,
                    &mut s.pc_ast_cache,
                    &overlays,
                );
                let workspace_pc_files = s.workspace.text_map_under("pc/");
                let mounted_artifacts_updated =
                    crate::workspace_reactors::compile_mounted_artifacts_for_canvases(
                        &mem,
                        &html_entries,
                        &[clean.to_string()],
                        &mut s.pc_ast_cache,
                        &overlays,
                        &engine_files,
                        &workspace_pc_files,
                        s.project_root.as_deref(),
                        None,
                    );

                let payload = json!({
                    "path": clean,
                    "target": target,
                    "streaming": true,
                    "recovered": recovered,
                    "hotReloaded": !batch.html_outputs_by_canvas.is_empty()
                        || !batch.html_patches_by_canvas.is_empty()
                        || !mounted_artifacts_updated.is_empty(),
                    "diagnostics": diagnostics,
                    "htmlOutput": batch.html_output,
                    "htmlOutputsByCanvas": batch.html_outputs_by_canvas,
                    "htmlPatches": if batch.html_patches_by_canvas.is_empty() {
                        batch.html_patches
                    } else {
                        None
                    },
                    "htmlPatchesByCanvas": batch.html_patches_by_canvas,
                    "mountedArtifactsUpdated": mounted_artifacts_updated,
                    "liveEnvelopes": batch.live_envelopes,
                    "rev": s.rev,
                });
            (s.rev, true, recovered, batch.total_patches, diagnostics, payload)
        };

        self.emit(session_id, "pc_updated", rev, emit_payload);
        Ok(json!({
            "ok": true,
            "mode": mode,
            "path": clean,
            "applied": applied,
            "recovered": recovered,
            "patchCount": patch_count,
            "diagnostics": diagnostics,
        }))
    }

    /// One-shot cold-start agent briefing combining live Studio focus (`perf`, `rects`,
    /// `runtimeErrors`, `lockedParams`, `pin`, `gesturePath`), a focused `#source_id`-annotated
    /// Paperclip AST outline, visible tokens & reusable public components, code files, and
    /// staging state in a single round-trip.
    pub fn brief_session(
        &self,
        session_id: &str,
        focus_override: Option<&str>,
        max_chars: Option<usize>,
    ) -> Result<(Value, Option<Vec<u8>>), String> {
        let obs = self.observe(session_id)?;
        let auto_focus = focus_override
            .map(str::to_string)
            .or_else(|| obs.focus.selected_entity_id.clone())
            .or_else(|| obs.focus.selected_layer_name.clone());

        let outline = self
            .pc_outline(
                session_id,
                None,
                &paperclip::OutlineOptions {
                    focus: auto_focus.clone(),
                    ..paperclip::OutlineOptions::default()
                },
            )
            .ok();
        let cap = max_chars.unwrap_or(6_000);
        let mut outline_truncated = false;
        let mut outline_omitted_chars: usize = 0;
        let outline_text = outline.as_ref().map(|o| {
            let total = o.text.chars().count();
            if total > cap {
                outline_truncated = true;
                outline_omitted_chars = total.saturating_sub(cap);
                let mut s: String = o.text.chars().take(cap).collect();
                s.push_str(&format!(
                    "\n…[truncated: omitted {outline_omitted_chars} of {total} chars; pass focus=\"<name>\" to zoom]"
                ));
                s
            } else {
                o.text.clone()
            }
        });

        let iface = self.pc_interface(session_id, None).ok();
        let entry_file = iface.as_ref().map(|i| i.entry.clone()).unwrap_or_default();
        let mut tokens_by_category: BTreeMap<&'static str, Vec<Value>> = BTreeMap::new();
        let tokens_compact: Vec<Value> = iface
            .as_ref()
            .map(|i| {
                i.tokens
                    .iter()
                    .map(|t| {
                        let lower = t.name.to_ascii_lowercase();
                        let cat = if lower.contains("surface") || lower.contains("bg") || lower.contains("backdrop") {
                            "surface"
                        } else if lower.contains("ink") || lower.contains("text") || lower.contains("fg") || lower.contains("muted") {
                            "ink"
                        } else if lower.contains("border") || lower.contains("line") || lower.contains("divider") {
                            "border"
                        } else if lower.contains("accent") || lower.contains("primary") || lower.contains("blue") || lower.contains("green") || lower.contains("danger") || lower.contains("red") || lower.contains("purple") {
                            "accent"
                        } else if lower.contains("radius") || lower.contains("round") {
                            "radius"
                        } else if lower.contains("space") || lower.contains("gap") || lower.contains("pad") {
                            "space"
                        } else if lower.contains("font") || lower.contains("type") || lower.contains("size") {
                            "typography"
                        } else if lower.contains("ease") || lower.contains("spring") || lower.contains("duration") || lower.contains("motion") {
                            "motion"
                        } else {
                            "other"
                        };
                        let item = json!({
                            "name": t.name,
                            "type": t.type_name,
                            "value": t.value,
                        });
                        tokens_by_category.entry(cat).or_default().push(item.clone());
                        item
                    })
                    .collect()
            })
            .unwrap_or_default();

        let components_compact: Vec<Value> = iface
            .as_ref()
            .map(|i| {
                i.components
                    .iter()
                    .map(|c| {
                        let variant_names: Vec<String> = c
                            .variants
                            .iter()
                            .map(|v| match v {
                                paperclip::InferredVariant::Boolean { name, .. } => name.clone(),
                                paperclip::InferredVariant::Exclusive { group, states, .. } => {
                                    format!("{group}={}", states.join("|"))
                                }
                            })
                            .collect();
                        let slot_names: Vec<String> =
                            c.slots.iter().map(|s| s.name.clone()).collect();
                        let alias = c
                            .import_alias
                            .clone()
                            .or_else(|| {
                                if !c.file.is_empty() && c.file != entry_file {
                                    Path::new(&c.file)
                                        .file_stem()
                                        .and_then(OsStr::to_str)
                                        .map(|s| s.chars().take(1).collect::<String>())
                                } else {
                                    None
                                }
                            });
                        let import_snippet = if !c.file.is_empty() && c.file != entry_file {
                            let al = alias.as_deref().unwrap_or("ui");
                            Some(format!("import \"./{}\" as {al}", c.file))
                        } else {
                            None
                        };
                        json!({
                            "name": c.name,
                            "file": c.file,
                            "isPublic": c.is_public,
                            "importSnippet": import_snippet,
                            "rootTag": c.root_tag,
                            "rootSourceId": c.root_source_id,
                            "doc": c.doc_text,
                            "props": c.props.iter().map(|p| json!({
                                "name": p.name,
                                "type": p.inferred_type.as_type_name(),
                                "default": p.default_value,
                            })).collect::<Vec<_>>(),
                            "variants": variant_names,
                            "slots": slot_names,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let open_threads_compact: Vec<Value> = self
            .list_room_threads(session_id, Some(ThreadStatus::Open))
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.anchor.is_some())
            .map(|t| {
                let msgs = self
                    .list_room_messages(session_id, Some(&t.id))
                    .unwrap_or_default();
                let latest = msgs.last().map(|m| json!({
                    "id": m.id,
                    "author": m.actor.name,
                    "text": truncate_label(&m.text, 160),
                    "atMs": m.at_ms,
                }));
                json!({
                    "id": t.id,
                    "version": t.version,
                    "anchor": t.anchor,
                    "activeClaim": t.active_claim,
                    "messageCount": msgs.len(),
                    "latest": latest,
                })
            })
            .collect();

        let code_files: Vec<String> = self
            .list_code_files(session_id)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();

        let pc_component_map = self
            .pc_index(session_id, None)
            .ok()
            .map(|idx| idx.component_map_text(Some(4_500)))
            .filter(|s| !s.is_empty());
        let live_screen_map = (!obs.focus.live_ui.is_empty())
            .then(|| paperclip::format_live_screen_map(&obs.focus.live_ui, Some(2_400)))
            .filter(|s| !s.is_empty());

        let mountable_components_compact: Vec<Value> = iface
            .as_ref()
            .map(|i| {
                i.mountable_components
                    .iter()
                    .map(|c| {
                        json!({
                            "name": c.name,
                            "file": c.file,
                            "target": c.target,
                            "importAlias": c.import_alias,
                            "suggestedImportPath": c.suggested_import_path,
                            "suggestedImportAlias": c.suggested_import_alias,
                            "doc": c.doc_text,
                            "props": c.props.iter().map(|p| json!({
                                "name": p.name,
                                "type": p.inferred_type.as_type_name(),
                                "default": p.default_value,
                            })).collect::<Vec<_>>(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let registered_engines_compact: Vec<Value> = {
            let guard = self.sessions.read().expect("session lock");
            let engine_files = guard
                .get(session_id)
                .map(|s| s.workspace.text_map_under("engines/"))
                .unwrap_or_default();
            session_engine_registry(&engine_files)
                .capabilities_list()
                .into_iter()
                .map(|cap| {
                    json!({
                        "targetId": cap.target_id,
                        "label": cap.label,
                        "categoryLabel": cap.category_label,
                        "supportsChildMounts": cap.supports_child_mounts,
                        "mountable": cap.composition.as_ref().is_some_and(|c| c.mountable),
                        "acceptsChildTargets": cap
                            .composition
                            .as_ref()
                            .map(|c| c.accepts_child_targets.clone())
                            .unwrap_or_default(),
                        "drillIn": cap.interaction.as_ref().is_some_and(|i| i.drill_in),
                    })
                })
                .collect()
        };

        let brief = json!({
            "sessionId": session_id,
            "title": obs.snapshot.get("title").cloned().unwrap_or(Value::Null),
            "engine": obs.snapshot.get("engine").cloned().unwrap_or(Value::Null),
            "rev": obs.snapshot.get("rev").cloned().unwrap_or(Value::Null),
            "liveStudioAttached": obs.live_studio_attached,
            "focus": obs.focus,
            "autoFocusQuery": auto_focus,
            "pcComponentMap": pc_component_map,
            "liveScreenMap": live_screen_map,
            "pcOutline": outline_text,
            "pcOutlineTruncated": outline_truncated,
            "pcOutlineOmittedChars": outline_omitted_chars,
            "pcEntry": iface.as_ref().map(|i| &i.entry),
            "target": iface.as_ref().map(|i| &i.target),
            "registeredEngines": registered_engines_compact,
            "tokens": tokens_compact,
            "tokensByCategory": tokens_by_category,
            "components": components_compact,
            "mountableComponents": mountable_components_compact,
            "openThreadCount": open_threads_compact.len(),
            "openThreads": open_threads_compact,
            "codeFiles": code_files,
            "staging": obs.staging,
            "canUndo": obs.snapshot.get("canUndo").cloned().unwrap_or(Value::Bool(false)),
            "canRedo": obs.snapshot.get("canRedo").cloned().unwrap_or(Value::Bool(false)),
        });
        Ok((brief, obs.preview_png))
    }

    /// Generate a style-matched illustration/asset via the configured image-gen provider,
    /// optionally run foreground cutout (`VisionOp::Cutout`), sample it into a Brushwork
    /// dot painting (`assets/paintings/gen.<slug>.json`), persist the PNG under
    /// `assets/generated/<slug>.png`, and optionally insert a reusable `public component`
    /// + live instance into the active Brushwork `.pc` scene as one atomic undoable tx.
    pub async fn paint_asset(
        &self,
        session_id: &str,
        req: PaintAssetRequest,
    ) -> Result<PaintAssetResult, String> {
        let slug: String = req
            .name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
            .trim_matches('_')
            .to_string();
        let slug = if slug.is_empty() {
            "painted_asset".to_string()
        } else {
            slug
        };
        let pascal_name: String = slug
            .split('_')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let mut ch = p.chars();
                match ch.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), ch.as_str()),
                    None => String::new(),
                }
            })
            .collect();
        let component_name = if pascal_name.is_empty() {
            "PaintedAsset".to_string()
        } else {
            pascal_name
        };

        // Gather style context (live canvas PNG + theme.pc color tokens) when `match_canvas_style` is true.
        let mut ref_images: Vec<crate::designer::VisionImageInput> = Vec::new();
        let mut style_hints: Vec<String> = Vec::new();
        if req.match_canvas_style {
            if let Ok(obs) = self.observe(session_id) {
                if let Some(png) = obs.preview_png {
                    ref_images.push(crate::designer::VisionImageInput {
                        mime_type: "image/png".to_string(),
                        data_base64: B64.encode(&png),
                    });
                }
            }
            if let Ok(iface) = self.pc_interface(session_id, None) {
                let colors: Vec<String> = iface
                    .tokens
                    .iter()
                    .filter(|t| t.type_name == "color")
                    .filter_map(|t| t.value.as_str().map(str::to_string))
                    .take(8)
                    .collect();
                if !colors.is_empty() {
                    style_hints.push(format!("Match palette: {}.", colors.join(", ")));
                }
            }
        }

        let full_prompt = if style_hints.is_empty() {
            format!(
                "{}. Isolated single subject centered on a clean uniform background, rich painterly brushwork texture, no text or watermarks.",
                req.prompt.trim()
            )
        } else {
            format!(
                "{}. {} Match the visual medium and brushwork texture of the reference canvas. Isolated single subject centered on a clean uniform background, no text or watermarks.",
                req.prompt.trim(),
                style_hints.join(" ")
            )
        };

        let raw_png = self
            .designer
            .generate_image(&full_prompt, &ref_images)
            .await?;

        // Optional foreground cutout (falls back gracefully to raw_png if Vision provider is unavailable).
        let (final_png, cutout_applied) = if req.cutout {
            match self.vision.run(crate::vision::VisionOp::Cutout, &raw_png).await {
                Ok(vr) if vr.cutout_png.is_some() => (vr.cutout_png.unwrap(), true),
                _ => (raw_png.clone(), false),
            }
        } else {
            (raw_png.clone(), false)
        };

        let painting_key = format!("gen.{slug}");
        let asset_path = format!("assets/generated/{slug}.png");
        let painting_path = format!("assets/paintings/{painting_key}.json");
        let max_dots = req.max_dots.unwrap_or(3200).clamp(250, 24_000);
        let painting_val = ingest::image_to_brushwork_painting(&final_png, &painting_key, max_dots)?;
        let dot_count = painting_val
            .get("x")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let palette: Vec<String> = painting_val
            .get("palette")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let painting_bytes = serde_json::to_vec(&painting_val)
            .map_err(|e| format!("serialize painting JSON: {e}"))?;

        let mut inserted_into_scene: Option<String> = None;
        let rev = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let mut tx = WorkspaceTransaction::new(
                "agent",
                "ai",
                format!("Painted asset {component_name}"),
            );
            tx.ops.push(DocOp::PutBlob {
                path: asset_path.clone(),
                bytes: final_png.clone(),
                media_type: Some("image/png".to_string()),
                retention: Some(RetentionPolicy::Versioned),
            });
            tx.ops.push(DocOp::PutBlob {
                path: painting_path.clone(),
                bytes: painting_bytes,
                media_type: Some("application/json".to_string()),
                retention: Some(RetentionPolicy::Versioned),
            });

            // Also inject painting into `assets/book.json` if present so live Brushwork sees it immediately.
            if let Some(book_raw) = s.workspace.read_bytes("assets/book.json") {
                if let Ok(mut book_val) = serde_json::from_slice::<Value>(&book_raw) {
                    if let Some(obj) = book_val.as_object_mut() {
                        let paints = obj
                            .entry("paintings".to_string())
                            .or_insert_with(|| Value::Object(Map::new()));
                        if let Some(pmap) = paints.as_object_mut() {
                            pmap.insert(painting_key.clone(), painting_val.clone());
                        }
                        if let Ok(updated_book) = serde_json::to_vec(&book_val) {
                            tx.ops.push(DocOp::PutBlob {
                                path: "assets/book.json".to_string(),
                                bytes: updated_book,
                                media_type: Some("application/json".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                        }
                    }
                }
            }

            // Optionally define `public component <ComponentName>` & place it inside a Brushwork `.pc` Scene.
            if let Some(ref target_scene) = req.insert_into_scene {
                let pc_entry = s
                    .pc_entries
                    .iter()
                    .find(|e| e.target == "dotwork/brushwork")
                    .map(|e| e.path.clone());
                if let Some(rel_pc) = pc_entry {
                    let full_pc = format!("pc/{rel_pc}");
                    if let Some(src) = s.workspace.read_text(&full_pc) {
                        let mut updated = src.clone();
                        let comp_header = format!("component {component_name}");
                        if !updated.contains(&comp_header) {
                            let comp_def = format!(
                                "\npublic component {component_name} {{\n  render Entity(label: \"{label}\", dots: {dots}) {{\n    style {{\n      painting: asset(\"paintings/{pkey}.json\")\n    }}\n    Flow(kind: \"wander\", far: 0.012, duration: 4.5)\n  }}\n}}\n",
                                label = req.name.replace('"', ""),
                                dots = dot_count.max(600),
                                pkey = painting_key,
                            );
                            updated.push_str(&comp_def);
                        }
                        // Insert an instance into the requested (or first) `Scene` via AST mutation!
                        if let Ok(mut doc) = paperclip::parse_document(&updated, &rel_pc) {
                            let target_scene_id = doc
                                .components
                                .iter()
                                .filter_map(|c| c.render.as_ref())
                                .filter(|r| r.tag == "Book")
                                .flat_map(|book_el| book_el.children.iter())
                                .filter_map(|ch| match ch {
                                    paperclip::ChildNode::Element(el) if el.tag == "Scene" => Some(el),
                                    _ => None,
                                })
                                .find(|sc| {
                                    if target_scene == "active" || target_scene == "*" {
                                        return true;
                                    }
                                    let alias_match = sc
                                        .name
                                        .as_deref()
                                        .is_some_and(|n| n.eq_ignore_ascii_case(target_scene));
                                    let name_arg_match = sc
                                        .args
                                        .iter()
                                        .find(|(k, _)| k == "name")
                                        .and_then(|(_, v)| v.as_str_like())
                                        .is_some_and(|n| n.eq_ignore_ascii_case(target_scene));
                                    alias_match || name_arg_match
                                })
                                .map(|sc| sc.id.clone());

                            if let Some(scene_id) = target_scene_id {
                                let at = req.at.unwrap_or([0.0, 0.0]);
                                let size = req.size.unwrap_or(0.26);
                                let new_el = paperclip::ElementNode {
                                    id: String::new(),
                                    namespace: None,
                                    tag: component_name.clone(),
                                    name: Some(slug.clone()),
                                    extends: None,
                                    args: vec![
                                        (
                                            "at".to_string(),
                                            paperclip::Expr::List(vec![
                                                paperclip::Expr::Number(at[0]),
                                                paperclip::Expr::Number(at[1]),
                                            ]),
                                        ),
                                        ("size".to_string(), paperclip::Expr::Number(size)),
                                    ],
                                    styles: Vec::new(),
                                    overrides: Vec::new(),
                                    children: Vec::new(),
                                    doc: None,
                                    span: paperclip::Span::default(),
                                };
                                if paperclip::apply_mutation(
                                    &mut doc,
                                    &paperclip::MutationOp::InsertChildElement {
                                        parent_id: scene_id.clone(),
                                        index: None,
                                        element: Box::new(new_el),
                                    },
                                ) {
                                    updated = paperclip::serialize_document(&doc);
                                    inserted_into_scene = Some(scene_id);
                                }
                            }
                        }
                        tx.ops.push(DocOp::PutText {
                            path: full_pc,
                            content: updated,
                            media_type: Some("text/plain".to_string()),
                            retention: Some(RetentionPolicy::Versioned),
                        });
                    }
                }
            }

            tx.next_meta = Some(s.capture_meta());
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
            (s.rev, s.snapshot_json(), report.events)
        };

        let (rev, snapshot, reactor_events) = rev;
        for ev in reactor_events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "session_updated",
            rev,
            json!({
                "origin": "agent",
                "command": "paint_asset",
                "snapshot": snapshot,
            }),
        );

        Ok(PaintAssetResult {
            asset_path,
            painting_key,
            painting_path,
            component_name,
            slug,
            dot_count,
            cutout_applied,
            palette,
            inserted_into_scene,
            rev,
            png_bytes: final_png,
        })
    }

    /// Evaluate a component (by name) or AST node (by `source_id`) under active variant combos
    /// and optional instance arguments, returning computed styles/args with full provenance.
    pub fn pc_eval_node(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        target: &str,
        active_variants: &[String],
        instance_args: &Map<String, Value>,
    ) -> Result<paperclip::EvaluatedNode, String> {
        let (entries, files) = self.list_pc_files(session_id)?;
        let entry = resolve_pc_entry_path(&entries, &files, entry_path)?;
        let mut loader = paperclip::MemoryFileLoader::default();
        for (k, v) in files {
            loader = loader.with_file(k, v);
        }
        let graph = paperclip::PcGraph::load(&entry, &loader)?;
        let mut args_map = BTreeMap::new();
        for (k, v) in instance_args {
            args_map.insert(k.clone(), json_value_to_pc_expr(v));
        }
        let ctx = paperclip::EvalContext {
            active_variants: active_variants.iter().cloned().collect(),
            instance_args: args_map,
            overrides: Vec::new(),
        };
        if let Ok(comp_eval) = paperclip::evaluate_component(&graph, None, target, &ctx) {
            return Ok(comp_eval);
        }
        paperclip::evaluate_node_by_id(&graph, target, &ctx)
    }

    /// Tier 2 on-demand Designer node inspection (`paperclip::inspect_node_with_registry`) keyed by
    /// canonical opaque `virt_id` (or `frame:N` shorthand) and stamped with the session's monotonic `rev`.
    pub fn pc_inspect_node(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        virt_id: &str,
        active_variants: &[String],
    ) -> Result<paperclip::InspectedNode, String> {
        let (rev, graph, engine_files) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let rev = s.rev;
            let files = s.effective_pc_files();
            let engine_files = s.workspace.text_map_under("engines/");
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let mut loader = paperclip::MemoryFileLoader::default();
            for (k, v) in files {
                loader = loader.with_file(k, v);
            }
            let graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut s.pc_ast_cache)?;
            (rev, graph, engine_files)
        };
        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();
        let variant_set: std::collections::BTreeSet<String> =
            active_variants.iter().cloned().collect();
        let mut inspected =
            paperclip::inspect_node_with_registry(&graph, virt_id, &variant_set, Some(&schemas))?;
        inspected.revision = rev;
        Ok(inspected)
    }

    /// Copy-on-Write *Override in this instance*: materializes the defining component's fallback
    /// children for `(instance_id, slot_name)` (substituting props and qualifying/inlining
    /// cross-file tokens, mixins, and components) into an explicit `insert <slot_name> { ... }`
    /// on the instance via an undoable `MutationOp::OverrideSlot`, returning `(rev, outcome, id_remap)`
    /// so Studio selection follows the newly editable node.
    pub fn pc_override_slot_with_fallback(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        instance_id: &str,
        slot_name: &str,
        author: &str,
    ) -> Result<(u64, WritePcOutcome, BTreeMap<String, String>), String> {
        let (entry, old_tree, fallback_children) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let files = s.effective_pc_files();
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let mut loader = paperclip::MemoryFileLoader::default();
            for (k, v) in files {
                loader = loader.with_file(k, v);
            }
            let graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut s.pc_ast_cache)?;
            let old_tree = paperclip::project_layer_tree(&graph);
            let doc = graph.entry_doc()?;

            // Locate the target instance element in the entry document
            let inst_el = find_element_in_doc_by_id(doc, instance_id).ok_or_else(|| {
                format!("Instance \"{instance_id}\" not found in pc/{entry}.")
            })?;
            let (def_file, def_comp) =
                paperclip::expand::resolve_instance_component(&graph, &entry, inst_el)
                    .ok_or_else(|| {
                        format!("Could not resolve component definition for \"{}\".", inst_el.tag)
                    })?;

            let materialized = paperclip::materialize_slot_fallback(
                &graph, &entry, inst_el, &def_file, def_comp, slot_name,
            )?;
            let cloned: Vec<paperclip::ChildNode> = if materialized.is_empty() {
                vec![paperclip::ChildNode::Text {
                    id: String::new(),
                    name: None,
                    value: paperclip::Expr::Str(slot_name.to_string()),
                    styles: Vec::new(),
                    span: paperclip::Span::default(),
                }]
            } else {
                materialized
            };
            (entry, old_tree, cloned)
        };

        let op = paperclip::MutationOp::OverrideSlot {
            instance_id: instance_id.to_string(),
            slot_name: slot_name.to_string(),
            children: fallback_children,
        };
        let (rev, outcome) = self.mutate_pc_file(
            session_id,
            &entry,
            &[op],
            author,
            Some(&format!("Override slot \"{slot_name}\"")),
        )?;
        let new_tree = self.pc_layer_tree(session_id, Some(&entry))?;
        let id_remap = compute_layer_tree_id_remap(&old_tree, &new_tree);
        Ok((rev, outcome, id_remap))
    }

    pub fn list_code_files(&self, session_id: &str) -> Result<BTreeMap<String, String>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.workspace.text_map_under("code/"))
    }

    pub fn read_code_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.workspace.read_text(&format!("code/{clean}")))
    }

    pub fn write_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let mut tx = WorkspaceTransaction::new("designer", "user", format!("Edited code/{clean}"));
        tx.ops.push(DocOp::PutText {
            path: format!("code/{clean}"),
            content: content.to_string(),
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        let (commit, report, _snap) = self.apply_workspace_transaction(session_id, tx)?;
        Ok(json!({
            "path": clean,
            "rev": commit.rev,
            "checkpointId": commit.checkpoint_id,
            "bundleOk": report.bundle_ok,
            "bundler": report.bundler.unwrap_or_else(|| "passthrough".to_string()),
            "diagnostics": report.code_diagnostics,
        }))
    }

    pub fn bundle_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        target: crate::code_bundler::BundleTarget,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let code_files = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.workspace.text_map_under("code/")
        };
        Ok(crate::code_bundler::bundle_code_entry(&code_files, &clean, target))
    }

    /// Collect and bundle any `script(..., target: "behavior")` referenced by `.pc` files (or
    /// fallback `code/behavior.ts` / `code/behavior.js`) into a portable ES2020 `behavior.js`.
    pub fn bundle_session_behavior_js(&self, session_id: &str) -> Result<Option<String>, String> {
        let (pc_files, code_files) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (
                s.workspace.text_map_under("pc/"),
                s.workspace.text_map_under("code/"),
            )
        };
        if code_files.is_empty() {
            return Ok(None);
        }

        // 1. Look for explicit `script(..., target: "behavior")` in any `.pc` file
        let mut behavior_entry: Option<String> = None;
        for (path, src) in &pc_files {
            if let Ok(doc) = paperclip::parse_document(src, path) {
                for comp in &doc.components {
                    for sdecl in &comp.scripts {
                        let mut src_val = None;
                        let mut target_val = None;
                        for (k, v) in &sdecl.args {
                            if let Some(text) = v.as_str_like() {
                                if k == "src" {
                                    src_val = Some(text.to_string());
                                } else if k == "target" {
                                    target_val = Some(text.to_string());
                                }
                            }
                        }
                        if target_val.as_deref() == Some("behavior") {
                            if let Some(raw_src) = src_val {
                                let normalized = raw_src
                                    .trim_start_matches("../")
                                    .trim_start_matches("./")
                                    .trim_start_matches("code/");
                                if code_files.contains_key(normalized) {
                                    behavior_entry = Some(normalized.to_string());
                                    break;
                                }
                            }
                        }
                    }
                    if behavior_entry.is_some() {
                        break;
                    }
                }
            }
            if behavior_entry.is_some() {
                break;
            }
        }

        // 2. Fallback to conventional `code/behavior.ts` or `code/behavior.js`
        if behavior_entry.is_none() {
            for candidate in ["behavior.ts", "behavior.js"] {
                if code_files.contains_key(candidate) {
                    behavior_entry = Some(candidate.to_string());
                    break;
                }
            }
        }

        let Some(entry) = behavior_entry else {
            return Ok(None);
        };
        let out = crate::code_bundler::bundle_code_entry(
            &code_files,
            &entry,
            crate::code_bundler::BundleTarget::PortableBehavior,
        );
        if !out.ok {
            let summary = out
                .diagnostics
                .iter()
                .map(|d| d.message.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("failed to bundle behavior.js from code/{entry}: {summary}"));
        }
        Ok(Some(out.js))
    }

    /// Single-call AI validation endpoint: validates every `.pc` file against the active
    /// `TargetSchemaRegistry`, optionally checks `code/` bundling, and returns structured
    /// diagnostics + schemas so an AI can self-correct in one turn.
    pub fn validate_pc_workspace(
        &self,
        session_id: &str,
        check_code: bool,
    ) -> Result<Value, String> {
        let (pc_files, code_files, engine_files) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (
                s.workspace.text_map_under("pc/"),
                s.workspace.text_map_under("code/"),
                s.workspace.text_map_under("engines/"),
            )
        };

        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();

        let mut loader = paperclip::MemoryFileLoader::default();
        for (k, v) in &pc_files {
            loader = loader.with_file(k.clone(), v.clone());
        }

        let mut pc_diagnostics = Vec::new();
        let mut all_ok = true;
        for path in pc_files.keys() {
            match paperclip::PcGraph::load(path, &loader) {
                Ok(graph) => {
                    let diags = paperclip::validate_graph(&graph, &schemas);
                    for d in diags {
                        if matches!(d.severity, paperclip::DiagnosticSeverity::Error) {
                            all_ok = false;
                        }
                        pc_diagnostics.push(json!({
                            "file": d.file,
                            "severity": d.severity,
                            "code": d.code,
                            "message": d.message,
                            "line": d.line,
                            "col": d.col,
                        }));
                    }
                }
                Err(err) => {
                    all_ok = false;
                    pc_diagnostics.push(json!({
                        "file": path,
                        "severity": "error",
                        "code": "pc.parse",
                        "message": err,
                    }));
                }
            }
        }

        let mut code_diagnostics = Vec::new();
        if check_code {
            for path in code_files.keys() {
                let res = crate::code_bundler::bundle_code_entry(
                    &code_files,
                    path,
                    crate::code_bundler::BundleTarget::WebEsm,
                );
                if !res.ok {
                    all_ok = false;
                }
                for d in res.diagnostics {
                    code_diagnostics.push(d);
                }
            }
        }

        Ok(json!({
            "ok": all_ok,
            "pcFiles": pc_files.keys().cloned().collect::<Vec<_>>(),
            "codeFiles": code_files.keys().cloned().collect::<Vec<_>>(),
            "pcDiagnostics": pc_diagnostics,
            "codeDiagnostics": code_diagnostics,
            "schemas": schemas.list(),
        }))
    }

    pub fn list_engine_files(&self, session_id: &str) -> Result<Value, String> {
        let engine_files = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.workspace.text_map_under("engines/")
        };
        let reg = session_engine_registry(&engine_files);
        // Group custom engines by folder (`<name>/schema.json`, `<name>/engine.ts`)
        let mut custom = Vec::new();
        let mut folders: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
        for path in engine_files.keys() {
            if let Some((folder, file)) = path.split_once('/') {
                let entry = folders.entry(folder.to_string()).or_insert((None, None));
                if file == "schema.json" {
                    entry.0 = Some(path.clone());
                } else if file == "engine.ts" || file == "engine.tsx" || file == "engine.js" {
                    entry.1 = Some(path.clone());
                }
            }
        }
        for (folder, (schema_path, entry_path)) in folders {
            let target_id = schema_path
                .as_ref()
                .and_then(|p| engine_files.get(p))
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .and_then(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| format!("custom/{folder}"));
            let label = schema_path
                .as_ref()
                .and_then(|p| engine_files.get(p))
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .and_then(|v| v.get("label").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| folder.clone());
            custom.push(json!({
                "folder": folder,
                "targetId": target_id,
                "label": label,
                "schemaPath": schema_path,
                "entryPath": entry_path,
            }));
        }
        Ok(json!({
            "files": engine_files,
            "customEngines": custom,
            "capabilities": reg.capabilities_list(),
        }))
    }

    pub fn read_engine_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = normalize_engine_path(rel_path)?;
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.workspace.read_text(&format!("engines/{clean}")))
    }

    pub fn write_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        let clean = normalize_engine_path(rel_path)?;
        if clean.ends_with("schema.json") {
            let _: paperclip::TargetSchema = serde_json::from_str(content)
                .map_err(|e| format!("invalid TargetSchema JSON in engines/{clean}: {e}"))?;
        }
        let mut tx = WorkspaceTransaction::new("designer", "user", format!("Edited engines/{clean}"));
        tx.ops.push(DocOp::PutText {
            path: format!("engines/{clean}"),
            content: content.to_string(),
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        let (commit, report, _snap) = self.apply_workspace_transaction(session_id, tx)?;
        Ok(json!({
            "path": clean,
            "rev": commit.rev,
            "checkpointId": commit.checkpoint_id,
            "bundleOk": report.bundle_ok,
            "diagnostics": report.code_diagnostics,
        }))
    }

    pub fn bundle_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = normalize_engine_path(rel_path)?;
        let engine_files = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.workspace.text_map_under("engines/")
        };
        Ok(crate::code_bundler::bundle_code_entry(
            &engine_files,
            &clean,
            crate::code_bundler::BundleTarget::WebEsm,
        ))
    }

    pub fn append_conversation(
        &self,
        session_id: &str,
        thread: &str,
        mut msg: ConversationMessage,
    ) -> Result<ConversationMessage, String> {
        let thread_name = if thread.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread.trim()
        };
        let now = now_epoch_ms();
        if msg.id.trim().is_empty() {
            msg.id = next_room_id("msg");
        }
        if msg.at_ms == 0 {
            msg.at_ms = now;
        }
        let (rev, inserted, legacy_out) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if msg.rev.is_none() {
                msg.rev = Some(s.rev);
            }
            let room_msg = RoomMessage::from_legacy(thread_name, &msg);
            let (stored, inserted) = s.room.append_message(room_msg, now);
            let legacy = stored.to_legacy_conversation_message();
            if inserted {
                s.conversations
                    .entry(thread_name.to_string())
                    .or_default()
                    .push(msg.clone());
                if let Some(ref sp) = s.source_path {
                    let _ = s.room.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, inserted, legacy)
        };
        if inserted {
            self.emit(
                session_id,
                "conversation_appended",
                rev,
                json!({ "thread": thread_name, "message": legacy_out }),
            );
            self.emit(
                session_id,
                "room_message_appended",
                rev,
                json!({ "threadId": thread_name, "messageId": legacy_out.id }),
            );
        }
        Ok(legacy_out)
    }

    pub fn read_conversation(
        &self,
        session_id: &str,
        thread: &str,
    ) -> Result<Vec<ConversationMessage>, String> {
        let thread_name = if thread.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread.trim()
        };
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.room
            .messages_for(Some(thread_name))
            .iter()
            .map(RoomMessage::to_legacy_conversation_message)
            .collect())
    }

    /// List Room threads (both unanchored Chat `"main"` and anchored canvas comment pins) with
    /// live `SessionReconciler` leases projected onto `active_claim`.
    pub fn list_room_threads(
        &self,
        session_id: &str,
        status_filter: Option<ThreadStatus>,
    ) -> Result<Vec<RoomThread>, String> {
        let now = now_epoch_ms();
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let leases = s.reconciler.active_leases();
        Ok(s.room.project_threads(status_filter, &leases, now))
    }

    /// List immutable append-only Room messages (all threads or one `thread_id`).
    pub fn list_room_messages(
        &self,
        session_id: &str,
        thread_id: Option<&str>,
    ) -> Result<Vec<RoomMessage>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.room.messages_for(thread_id))
    }

    /// Create a Room thread (optionally anchored to a canvas node/location) and optionally append
    /// its initial message atomically. Idempotent on `thread_id` and `message_id`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_room_thread(
        &self,
        session_id: &str,
        thread_id: Option<String>,
        anchor: Option<ThreadAnchor>,
        actor: Actor,
        initial_text: Option<String>,
        message_id: Option<String>,
    ) -> Result<(RoomThread, Option<RoomMessage>), String> {
        let now = now_epoch_ms();
        let (rev, thread, initial_msg, inserted_msg) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let thread = s.room.create_thread(thread_id, anchor, actor.clone(), now);
            let mut inserted_msg = false;
            let initial_msg = if let Some(text) = initial_text.filter(|t| !t.trim().is_empty()) {
                let (m, ins) = s.room.append_message(
                    RoomMessage {
                        id: message_id
                            .filter(|id| !id.trim().is_empty())
                            .unwrap_or_else(|| next_room_id("msg")),
                        thread_id: thread.id.clone(),
                        actor,
                        text,
                        at_ms: now,
                        tx_id: None,
                        rev: Some(s.rev),
                        source_ids: Vec::new(),
                        pc_files_touched: Vec::new(),
                        quick_replies: Vec::new(),
                    },
                    now,
                );
                inserted_msg = ins;
                Some(m)
            } else {
                None
            };
            if let Some(ref sp) = s.source_path {
                let _ = s.room.persist_to_dotproj_dir(sp);
            }
            (s.rev, thread, initial_msg, inserted_msg)
        };
        self.emit(
            session_id,
            "room_thread_created",
            rev,
            json!({ "thread": thread }),
        );
        if inserted_msg {
            if let Some(ref m) = initial_msg {
                self.emit(
                    session_id,
                    "room_message_appended",
                    rev,
                    json!({ "threadId": m.thread_id, "message": m }),
                );
            }
        }
        Ok((thread, initial_msg))
    }

    /// Append an immutable Room message to any thread (idempotent by `message_id`).
    #[allow(clippy::too_many_arguments)]
    pub fn post_room_message(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: Actor,
        text: String,
        message_id: Option<String>,
        tx_id: Option<String>,
        pc_files_touched: Vec<String>,
        quick_replies: Vec<crate::dotproj::QuickReplyOption>,
    ) -> Result<RoomMessage, String> {
        let tid = if thread_id.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread_id.trim()
        };
        let now = now_epoch_ms();
        let (rev, stored, inserted) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let (stored, inserted) = s.room.append_message(
                RoomMessage {
                    id: message_id
                        .filter(|id| !id.trim().is_empty())
                        .unwrap_or_else(|| next_room_id("msg")),
                    thread_id: tid.to_string(),
                    actor,
                    text,
                    at_ms: now,
                    tx_id,
                    rev: Some(s.rev),
                    source_ids: Vec::new(),
                    pc_files_touched,
                    quick_replies,
                },
                now,
            );
            if inserted {
                if tid == MAIN_THREAD_ID {
                    s.conversations
                        .entry(MAIN_THREAD_ID.to_string())
                        .or_default()
                        .push(stored.to_legacy_conversation_message());
                }
                if let Some(ref sp) = s.source_path {
                    let _ = s.room.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, stored, inserted)
        };
        if inserted {
            self.emit(
                session_id,
                "room_message_appended",
                rev,
                json!({ "threadId": stored.thread_id, "message": stored }),
            );
        }
        Ok(stored)
    }

    /// Atomically claim a Room thread using the unified [`SessionReconciler`] fenced [`FieldLease`]
    /// on `FieldPath::room_thread(thread_id)`. Returns the active lease (including fencing `lease_token`).
    pub fn claim_room_thread(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: &Actor,
        ttl_ms: u64,
    ) -> Result<FieldLease, String> {
        let now = now_epoch_ms();
        let path = FieldPath::room_thread(thread_id);
        let (rev, lease) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if !s.room.threads.contains_key(thread_id) {
                return Err(format!("Thread \"{thread_id}\" not found."));
            }
            let lease = s
                .reconciler
                .acquire_lease(actor.id.clone(), path, ttl_ms.clamp(1_000, 300_000), now)
                .map_err(|conflict| format!("Thread \"{thread_id}\" is already claimed: {:?}", conflict.detail))?;
            (s.rev, lease)
        };
        self.emit(
            session_id,
            "lease_acquired",
            rev,
            json!({ "threadId": thread_id, "lease": lease }),
        );
        Ok(lease)
    }

    /// Resolve or reopen a Room thread with optional CAS `expected_version` and fencing `lease_token`.
    /// If another actor holds an active claim lease on this thread, resolution is rejected cleanly.
    pub fn resolve_room_thread(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: &Actor,
        status: ThreadStatus,
        expected_version: Option<u64>,
        lease_token: Option<u64>,
    ) -> Result<RoomThread, String> {
        let now = now_epoch_ms();
        let path = FieldPath::room_thread(thread_id);
        let (rev, updated, released_lease) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if let Some(token) = lease_token {
                s.reconciler
                    .verify_lease(&path, &actor.id, token, now)
                    .map_err(|c| format!("Lease fencing mismatch on thread \"{thread_id}\": {:?}", c.detail))?;
            } else if let Some(active) = s.reconciler.active_lease_for(&path, now) {
                if active.holder != actor.id {
                    return Err(format!(
                        "Thread \"{thread_id}\" is currently claimed by {}.",
                        active.holder
                    ));
                }
            }
            let updated = s
                .room
                .set_thread_status(thread_id, status, expected_version, now)?;
            let released_lease = if let Some(token) = lease_token {
                s.reconciler
                    .release_fenced_lease(&path, &actor.id, token, now)
                    .ok()
                    .map(|(l, _)| l)
            } else if let Some(active) = s.reconciler.active_lease_for(&path, now) {
                if active.holder == actor.id {
                    s.reconciler.release_lease(&active.id).map(|(l, _)| l)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(ref sp) = s.source_path {
                let _ = s.room.persist_to_dotproj_dir(sp);
            }
            (s.rev, updated, released_lease)
        };
        if let Some(lease) = released_lease {
            self.emit(
                session_id,
                "lease_released",
                rev,
                json!({ "threadId": thread_id, "leaseId": lease.id }),
            );
        }
        self.emit(
            session_id,
            "room_thread_updated",
            rev,
            json!({ "thread": updated }),
        );
        Ok(updated)
    }

    /// Long-poll helper (`room_wait`) for stateless MCP agents without persistent SSE connections.
    /// Returns immediately when a new room thread/message arrives after `since_message_id` or on timeout.
    pub async fn wait_room_update(
        &self,
        session_id: &str,
        since_message_id: Option<&str>,
        timeout_ms: u64,
    ) -> Result<Value, String> {
        let check_new = || -> Result<(Vec<RoomThread>, Vec<RoomMessage>, bool), String> {
            let threads = self.list_room_threads(session_id, Some(ThreadStatus::Open))?;
            let msgs = self.list_room_messages(session_id, None)?;
            let has_new = match since_message_id.filter(|s| !s.trim().is_empty()) {
                Some(since) => msgs.last().map(|m| m.id.as_str() != since).unwrap_or(false),
                None => !threads.is_empty() || !msgs.is_empty(),
            };
            Ok((threads, msgs, has_new))
        };

        let (threads, msgs, has_new) = check_new()?;
        if has_new || timeout_ms == 0 {
            return Ok(json!({
                "changed": has_new,
                "openThreads": threads,
                "latestMessageId": msgs.last().map(|m| m.id.clone()),
                "messages": msgs.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
            }));
        }

        let mut rx = self.subscribe();
        let deadline = tokio::time::Instant::now()
            + std::time::Duration::from_millis(timeout_ms.clamp(100, 30_000));
        loop {
            let recv_fut = tokio::time::timeout_at(deadline, rx.recv());
            match recv_fut.await {
                Ok(Ok(ev)) if ev.session_id == session_id => {
                    if matches!(
                        ev.event_type.as_str(),
                        "room_thread_created"
                            | "room_thread_updated"
                            | "room_message_appended"
                            | "conversation_appended"
                            | "lease_acquired"
                            | "lease_released"
                    ) {
                        let (threads, msgs, _) = check_new()?;
                        return Ok(json!({
                            "changed": true,
                            "openThreads": threads,
                            "latestMessageId": msgs.last().map(|m| m.id.clone()),
                            "messages": msgs.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
                        }));
                    }
                }
                Ok(Ok(_)) => continue,
                Ok(Err(_)) | Err(_) => {
                    let (threads, msgs, changed) = check_new()?;
                    return Ok(json!({
                        "changed": changed,
                        "openThreads": threads,
                        "latestMessageId": msgs.last().map(|m| m.id.clone()),
                        "messages": msgs.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
                    }));
                }
            }
        }
    }

    pub fn read_staging(&self, session_id: &str) -> Result<StagingSet, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.staging.clone())
    }

    pub fn dispatch_command(
        &self,
        session_id: &str,
        command: &str,
        params: &Value,
        origin: &str,
        expected_rev: Option<u64>,
    ) -> Result<(u64, Value), String> {
        let (rev, snap, restored_payload, restored_events) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let reconciled_cmd = matches!(
                command,
                "doc.mutate"
                    | "pc.mutate"
                    | "pc.refactor"
                    | "brushwork.entity.transform"
                    | "params.set"
                    | "roles.set"
                    | "lease.acquire"
                    | "lease.release"
                    | "lock.set"
                    | "lock.clear"
                    | "undo.actor"
                    | "redo.actor"
                    | "tx.revert"
            );
            if !reconciled_cmd {
                if let Some(exp) = expected_rev.filter(|&r| r > 0) {
                    if s.rev != exp {
                        return Err(format!("Revision conflict: expected {exp}, session is at {}.", s.rev));
                    }
                }
            }

            let mut restored_cp: Option<ProjectCheckpointSummary> = None;
            let mut restored_events: Vec<crate::workspace_reactors::ReactorEvent> = Vec::new();
            let mut post_checkpoint: Option<(String, &str)> = None;

            match command {
                "title.set" => {
                    if let Some(t) = params.get("title").and_then(Value::as_str) {
                        s.title = t.to_string();
                    }
                }
                "design.select" => {
                    let id = params
                        .get("designId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "design.select requires designId".to_string())?;
                    if !s.designs.iter().any(|d| d.id == id) {
                        return Err(format!("Unknown designId \"{id}\""));
                    }
                    s.active_design_id = id.to_string();
                }
                "design.remove" => {
                    let id = params
                        .get("designId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "design.remove requires designId".to_string())?;
                    s.designs.retain(|d| d.id != id);
                    if s.active_design_id == id {
                        s.active_design_id = s.designs.first().map(|d| d.id.clone()).unwrap_or_default();
                    }
                }
                "params.set" => {
                    let values = params
                        .get("values")
                        .and_then(Value::as_object)
                        .or_else(|| params.as_object())
                        .ok_or_else(|| "params.set requires an object of values".to_string())?;
                    let design_id = s.active_design_id.clone();
                    let mut ops = Vec::new();
                    let mut keys_changed = Vec::new();
                    for (k, v) in values {
                        if k == "values" {
                            continue;
                        }
                        let bare = k.strip_prefix("param.").unwrap_or(k);
                        ops.push(StateOp::Design {
                            design_id: design_id.clone(),
                            op: DesignFieldOp::SetParam {
                                key: k.clone(),
                                value: v.clone(),
                            },
                        });
                        keys_changed.push(bare.to_string());
                    }
                    let label = if keys_changed.len() == 1 {
                        format!("Adjusted {}", keys_changed[0])
                    } else {
                        "Adjusted parameters".to_string()
                    };
                    let policy = parse_conflict_policy(params);
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let outcome = self.reconcile_batch_inner(
                        session_id,
                        actor,
                        &label,
                        expected_rev,
                        ops,
                        policy,
                        None,
                        None,
                        false,
                    )?;
                    return finish_reconciled_command(self, session_id, command, origin, params, outcome);
                }
                "roles.set" => {
                    let values = params
                        .get("roles")
                        .and_then(Value::as_object)
                        .or_else(|| params.as_object())
                        .ok_or_else(|| "roles.set requires role hex colors".to_string())?;
                    let design_id = s.active_design_id.clone();
                    let mut ops = Vec::new();
                    for (k, v) in values {
                        if let Some(hex) = v.as_str() {
                            ops.push(StateOp::Design {
                                design_id: design_id.clone(),
                                op: DesignFieldOp::SetRole {
                                    key: k.clone(),
                                    hex: hex.to_string(),
                                },
                            });
                        }
                    }
                    let policy = parse_conflict_policy(params);
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let outcome = self.reconcile_batch_inner(
                        session_id,
                        actor,
                        "Updated palette roles",
                        expected_rev,
                        ops,
                        policy,
                        None,
                        None,
                        false,
                    )?;
                    return finish_reconciled_command(self, session_id, command, origin, params, outcome);
                }
                "scene.set" | "trigger.select" => {
                    let d = s.active_design_mut()?;
                    let mut chosen = None;
                    if let Some(id) = params
                        .get("scene")
                        .or_else(|| params.get("trigger"))
                        .or_else(|| params.get("id"))
                        .and_then(Value::as_str)
                    {
                        chosen = Some(id.to_string());
                        d.active_trigger = Some(id.to_string());
                        if d.triggers.iter().any(|t| t.id == id && t.kind == "scene") {
                            d.scene = Some(id.to_string());
                        }
                    }
                    let label = chosen
                        .map(|id| format!("State: {id}"))
                        .unwrap_or_else(|| "Changed state".to_string());
                    let by = if origin == "designer" { "user" } else { "ai" };
                    post_checkpoint = Some((label, by));
                }
                "driver.set" => {
                    let d = s.active_design_mut()?;
                    if let (Some(id), Some(val)) = (
                        params.get("id").and_then(Value::as_str),
                        params.get("value").and_then(Value::as_f64),
                    ) {
                        d.drivers.insert(id.to_string(), val);
                    }
                }
                "cue.fire" => {
                    let d = s.active_design_mut()?;
                    if let Some(id) = params.get("id").and_then(Value::as_str) {
                        d.active_trigger = Some(id.to_string());
                    }
                }
                "params.reset" => {
                    let d = s.active_design_mut()?;
                    d.params.clear();
                    d.roles.clear();
                    d.scene = None;
                    let by = if origin == "designer" { "user" } else { "ai" };
                    post_checkpoint = Some(("Reset parameters".to_string(), by));
                }
                "undo" => {
                    if let Some(res) = s.workspace.undo() {
                        s.apply_meta(&res.meta);
                        s.rev = res.rev;
                        let report = s.run_reactors(
                            &self.reactors,
                            &res.changed_paths,
                            WorkspaceChangeReason::Undo,
                        );
                        restored_events = report.events;
                        restored_cp = Some(res.checkpoint);
                    }
                }
                "redo" => {
                    if let Some(res) = s.workspace.redo() {
                        s.apply_meta(&res.meta);
                        s.rev = res.rev;
                        let report = s.run_reactors(
                            &self.reactors,
                            &res.changed_paths,
                            WorkspaceChangeReason::Redo,
                        );
                        restored_events = report.events;
                        restored_cp = Some(res.checkpoint);
                    }
                }
                "history.restore" => {
                    let cp_id = params.get("checkpointId").and_then(Value::as_str);
                    let cursor = params
                        .get("cursor")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize);
                    if let Some(res) = s.workspace.restore(cp_id, cursor) {
                        s.apply_meta(&res.meta);
                        s.rev = res.rev;
                        let report = s.run_reactors(
                            &self.reactors,
                            &res.changed_paths,
                            WorkspaceChangeReason::Restore,
                        );
                        restored_events = report.events;
                        restored_cp = Some(res.checkpoint);
                    }
                }
                "preview.set" => {
                    if let Some(b64) = params.get("pngBase64").and_then(Value::as_str) {
                        let clean = b64.split(',').next_back().unwrap_or(b64);
                        if let Ok(bytes) = B64.decode(clean) {
                            s.set_preview_png_silent(&bytes);
                        }
                    }
                }
                "context.sync" => {
                    let parsed_focus = params
                        .get("focus")
                        .and_then(|v| serde_json::from_value::<StudioFocus>(v.clone()).ok());
                    if let Some(ref focus) = parsed_focus {
                        s.focus = focus.clone();
                        let pid = params
                            .get("participantId")
                            .and_then(Value::as_str)
                            .unwrap_or("human:designer")
                            .to_string();
                        let pname = params
                            .get("participantName")
                            .and_then(Value::as_str)
                            .unwrap_or("Designer")
                            .to_string();
                        let lock_paths: Vec<FieldPath> = focus
                            .locked_params
                            .iter()
                            .map(|k| FieldPath::design_param(&s.active_design_id, k))
                            .collect();
                        s.reconciler.sync_owner_locks_under(
                            &pid,
                            &FieldPath::new(vec![
                                "design".into(),
                                s.active_design_id.clone(),
                                "param".into(),
                            ]),
                            lock_paths,
                        );
                        s.awareness.upsert(
                            ParticipantPresence {
                                id: pid,
                                connection_id: None,
                                kind: ParticipantKind::Human,
                                name: pname,
                                focus: Some(focus.clone()),
                                activity: None,
                                updated_at_ms: now_epoch_ms(),
                                ttl_ms: Some(120_000),
                            },
                            now_epoch_ms(),
                        );
                    }
                    if let Some(b64) = params.get("previewPngBase64").and_then(Value::as_str) {
                        let clean = b64.split(',').next_back().unwrap_or(b64);
                        if let Ok(bytes) = B64.decode(clean) {
                            s.set_preview_png_silent(&bytes);
                        }
                    }
                    // Context heartbeats stay silent on rev/broadcast to avoid feedback loops.
                    return Ok((s.rev, s.snapshot_json()));
                }
                "presence.update" => {
                    let presence: ParticipantPresence = serde_json::from_value(params.clone())
                        .map_err(|e| format!("Invalid presence payload: {e}"))?;
                    let now = now_epoch_ms();
                    if presence.kind == ParticipantKind::Human {
                        if let Some(ref focus) = presence.focus {
                            s.focus = focus.clone();
                            let lock_paths: Vec<FieldPath> = focus
                                .locked_params
                                .iter()
                                .map(|k| FieldPath::design_param(&s.active_design_id, k))
                                .collect();
                            s.reconciler.sync_owner_locks_under(
                                &presence.id,
                                &FieldPath::new(vec![
                                    "design".into(),
                                    s.active_design_id.clone(),
                                    "param".into(),
                                ]),
                                lock_paths,
                            );
                        }
                    }
                    s.awareness.upsert(presence, now);
                    let list = s.awareness.active_list(now);
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    drop(guard);
                    self.emit(
                        session_id,
                        "presence_changed",
                        rev,
                        json!({ "participants": list }),
                    );
                    return Ok((rev, snap));
                }
                "variations.propose" => {
                    let raw = params
                        .get("variations")
                        .and_then(Value::as_array)
                        .ok_or_else(|| "variations.propose requires a \"variations\" array".to_string())?;
                    let locked = s.focus.locked_params.clone();
                    let mut proposals = Vec::with_capacity(raw.len());
                    for (idx, item) in raw.iter().enumerate() {
                        let mut p: VariationProposal = serde_json::from_value(item.clone())
                            .map_err(|e| format!("invalid variation[{idx}]: {e}"))?;
                        if p.id.trim().is_empty() {
                            p.id = format!("var-{}", idx + 1);
                        }
                        p.origin = origin.to_string();
                        p.status = "pending".to_string();
                        let (filtered, _) = enforce_locks(&p.patch, &locked);
                        p.patch = filtered;
                        proposals.push(p);
                    }
                    s.staging = StagingSet {
                        proposals,
                        previewing_id: None,
                    };
                }
                "variations.preview" => {
                    let vid = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .filter(|id| !id.is_empty())
                        .map(str::to_string);
                    if let Some(ref id) = vid {
                        if s.staging.find(id).is_none() {
                            return Err(format!("Unknown staged variation \"{id}\"."));
                        }
                    }
                    s.staging.previewing_id = vid;
                }
                "variations.apply" => {
                    let vid = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "variations.apply requires \"variationId\"".to_string())?;
                    let proposal = s
                        .staging
                        .find(vid)
                        .cloned()
                        .ok_or_else(|| format!("Unknown staged variation \"{vid}\"."))?;
                    let (patch, _) = enforce_locks(&proposal.patch, &s.focus.locked_params);
                    if let Ok(d) = s.active_design_mut() {
                        for (k, v) in &patch.set_params {
                            d.params.insert(k.clone(), v.clone());
                        }
                        for (k, hex) in &patch.set_roles {
                            d.roles.insert(k.clone(), hex.clone());
                        }
                        if let Some(ref sc) = patch.set_scene {
                            d.scene = Some(sc.clone());
                            d.active_trigger = Some(sc.clone());
                        }
                        if let Some(ref cue) = patch.fire_cue {
                            d.active_trigger = Some(cue.clone());
                        }
                    }
                    s.staging.proposals.clear();
                    s.staging.previewing_id = None;
                    let lbl = if proposal.label.trim().is_empty() {
                        "Applied variation".to_string()
                    } else {
                        format!("Variation: {}", proposal.label.trim())
                    };
                    if !proposal.pc_ops.is_empty() || !proposal.code_writes.is_empty() {
                        let mut tx = WorkspaceTransaction::new(origin, "ai", lbl);
                        // Group Paperclip mutations by `.pc` path so multiple ops on one file compose cleanly.
                        let mut pc_docs: BTreeMap<String, paperclip::Document> = BTreeMap::new();
                        for sop in &proposal.pc_ops {
                            match sop {
                                StateOp::Pc { path, op } => {
                                    let rel = path
                                        .trim_start_matches('/')
                                        .trim_start_matches("pc/")
                                        .to_string();
                                    if rel.is_empty() || rel.contains("..") {
                                        return Err(format!("Invalid .pc path \"{path}\"."));
                                    }
                                    let full = format!("pc/{rel}");
                                    let doc = if let Some(existing) = pc_docs.get_mut(&rel) {
                                        existing
                                    } else {
                                        let src = s
                                            .workspace
                                            .read_text(&full)
                                            .ok_or_else(|| format!("Paperclip file \"{rel}\" not found."))?;
                                        let parsed = paperclip::parse_document(&src, &rel)
                                            .map_err(|e| format!("Parse error in {rel}: {e}"))?;
                                        pc_docs.insert(rel.clone(), parsed);
                                        pc_docs.get_mut(&rel).unwrap()
                                    };
                                    if !paperclip::apply_mutation(doc, op) {
                                        return Err(format!(
                                            "Variation AST mutation failed on \"{rel}\"."
                                        ));
                                    }
                                }
                                StateOp::PcReplace { path, content } => {
                                    let rel = path
                                        .trim_start_matches('/')
                                        .trim_start_matches("pc/")
                                        .to_string();
                                    if rel.is_empty() || rel.contains("..") {
                                        return Err(format!("Invalid .pc path \"{path}\"."));
                                    }
                                    let parsed = paperclip::parse_document(content, &rel)
                                        .map_err(|e| format!("Parse error in {rel}: {e}"))?;
                                    pc_docs.insert(rel, parsed);
                                }
                                StateOp::PcRemove { path } => {
                                    let rel = path
                                        .trim_start_matches('/')
                                        .trim_start_matches("pc/")
                                        .to_string();
                                    if !rel.is_empty() && !rel.contains("..") {
                                        pc_docs.remove(&rel);
                                        tx.ops.push(DocOp::Delete {
                                            path: format!("pc/{rel}"),
                                        });
                                    }
                                }
                                StateOp::Design { .. } => {}
                            }
                        }
                        for (rel, doc) in pc_docs {
                            tx.ops.push(DocOp::PutText {
                                path: format!("pc/{rel}"),
                                content: paperclip::serialize_document(&doc),
                                media_type: Some("text/plain".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                        }
                        for (raw_code_path, content) in &proposal.code_writes {
                            let rel = crate::code_bundler::normalize_code_path(raw_code_path)?;
                            tx.ops.push(DocOp::PutText {
                                path: format!("code/{rel}"),
                                content: content.clone(),
                                media_type: Some("text/javascript".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                        }
                        tx.next_meta = Some(s.capture_meta());
                        let commit = s.workspace.commit(tx)?;
                        s.rev = commit.rev;
                        let report = s.run_reactors(
                            &self.reactors,
                            &commit.changed_paths,
                            WorkspaceChangeReason::Commit,
                        );
                        let rev = s.rev;
                        let snap = s.snapshot_json();
                        let reactor_events = report.events;
                        drop(guard);
                        for ev in reactor_events {
                            self.emit(session_id, &ev.event_type, rev, ev.payload);
                        }
                        self.emit(
                            session_id,
                            "session_updated",
                            rev,
                            json!({
                                "origin": origin,
                                "command": command,
                                "snapshot": snap,
                            }),
                        );
                        return Ok((rev, snap));
                    }
                    post_checkpoint = Some((lbl, "ai"));
                }
                "variations.discard" => {
                    s.staging.proposals.clear();
                    s.staging.previewing_id = None;
                }
                "doc.mutate" => {
                    let raw_ops = params
                        .get("ops")
                        .ok_or_else(|| "doc.mutate requires an \"ops\" array.".to_string())?;
                    let ops: Vec<StateOp> = serde_json::from_value(raw_ops.clone())
                        .map_err(|e| format!("Invalid doc.mutate ops: {e}"))?;
                    let label = params
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("Updated document")
                        .to_string();
                    let policy = parse_conflict_policy(params);
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let outcome = self.reconcile_batch_inner(
                        session_id,
                        actor,
                        &label,
                        expected_rev,
                        ops,
                        policy,
                        None,
                        None,
                        false,
                    )?;
                    return finish_reconciled_command(self, session_id, command, origin, params, outcome);
                }
                "pc.selectEntry" => {
                    let raw_path = params
                        .get("path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "pc.selectEntry requires \"path\".".to_string())?;
                    let clean = raw_path
                        .trim_start_matches('/')
                        .trim_start_matches("pc/")
                        .to_string();
                    let Some(src) = s.workspace.read_text(&format!("pc/{clean}")) else {
                        return Err(format!("Paperclip file \"pc/{clean}\" not found."));
                    };
                    if !s.pc_entries.iter().any(|e| e.path == clean) {
                        let target = paperclip::parse_document(&src, &clean)
                            .map(|d| d.effective_target().to_string())
                            .unwrap_or_else(|_| "any".to_string());
                        let stem = Path::new(&clean)
                            .file_stem()
                            .and_then(|st| st.to_str())
                            .unwrap_or("main")
                            .to_string();
                        s.pc_entries.push(PcEntrypoint {
                            id: clean.trim_end_matches(".pc").replace('/', "-"),
                            path: clean.clone(),
                            target,
                            label: stem,
                            active: false,
                        });
                    }
                    for entry in &mut s.pc_entries {
                        entry.active = entry.path == clean;
                    }
                }
                "pc.mutate" => {
                    let path = params
                        .get("path")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .or_else(|| s.pc_entries.first().map(|e| e.path.clone()))
                        .ok_or_else(|| "pc.mutate requires \"path\" (no .pc file in session).".to_string())?;
                    let raw_ops = params
                        .get("ops")
                        .ok_or_else(|| "pc.mutate requires an \"ops\" array.".to_string())?;
                    let pc_ops: Vec<paperclip::MutationOp> = serde_json::from_value(raw_ops.clone())
                        .map_err(|e| format!("Invalid pc.mutate ops: {e}"))?;
                    let ops: Vec<StateOp> = pc_ops
                        .into_iter()
                        .map(|op| StateOp::Pc {
                            path: path.clone(),
                            op,
                        })
                        .collect();
                    let label = params
                        .get("label")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("Mutated pc/{path}"));
                    let policy = parse_conflict_policy(params);
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let old_tree = self.pc_layer_tree(session_id, Some(&path)).ok();
                    let outcome = self.reconcile_batch_inner(
                        session_id,
                        actor,
                        &label,
                        expected_rev,
                        ops,
                        policy,
                        None,
                        None,
                        false,
                    )?;
                    let (rev, mut snap) =
                        finish_reconciled_command(self, session_id, command, origin, params, outcome)?;
                    if let (Some(old_t), Ok(new_t)) = (old_tree, self.pc_layer_tree(session_id, Some(&path))) {
                        let id_remap = compute_layer_tree_id_remap(&old_t, &new_t);
                        if !id_remap.is_empty() {
                            if let Some(obj) = snap.as_object_mut() {
                                obj.insert("idRemap".to_string(), json!(id_remap));
                            }
                        }
                    }
                    return Ok((rev, snap));
                }
                "pc.refactor" => {
                    let op_val = params
                        .get("op")
                        .filter(|v| v.is_object())
                        .unwrap_or(params);
                    let op: paperclip::GraphMutationOp = serde_json::from_value(op_val.clone())
                        .map_err(|e| format!("Invalid pc.refactor op: {e}"))?;
                    let dry_run = params
                        .get("dryRun")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let policy = parse_conflict_policy(params);
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let mut res = self.apply_pc_graph_op_with_options(
                        session_id,
                        op,
                        actor,
                        expected_rev,
                        policy,
                        dry_run,
                        true,
                    )?;
                    let rev = res.get("rev").and_then(Value::as_u64).unwrap_or(0);
                    let mut snap = res
                        .as_object_mut()
                        .and_then(|o| o.remove("snapshot"))
                        .unwrap_or_else(|| json!({}));
                    if let Some(obj) = snap.as_object_mut() {
                        obj.insert("refactorResult".to_string(), res.clone());
                    }
                    if !dry_run {
                        self.emit(
                            session_id,
                            "command_applied",
                            rev,
                            json!({
                                "command": command,
                                "origin": origin,
                                "rev": rev,
                                "params": params,
                                "refactorResult": res,
                            }),
                        );
                    }
                    return Ok((rev, snap));
                }
                "brushwork.entity.transform" => {
                    let path = params
                        .get("path")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .or_else(|| {
                            s.pc_entries
                                .iter()
                                .find(|e| e.target == "dotwork/brushwork")
                                .map(|e| e.path.clone())
                        })
                        .unwrap_or_else(|| "brushwork.pc".to_string());
                    let raw_id = params
                        .get("holdId")
                        .or_else(|| params.get("elementId"))
                        .and_then(Value::as_str)
                        .filter(|v| !v.trim().is_empty())
                        .ok_or_else(|| {
                            "brushwork.entity.transform requires \"holdId\" (or \"elementId\")."
                                .to_string()
                        })?;
                    let element_id = match params.get("scene").and_then(Value::as_str) {
                        Some(scene) if !scene.trim().is_empty() && !raw_id.contains('/') => {
                            format!("{}/{}", scene.trim(), raw_id.trim())
                        }
                        _ => raw_id.trim().to_string(),
                    };
                    let mut pc_ops = Vec::new();
                    if let Some(at) = params.get("at") {
                        pc_ops.push(paperclip::MutationOp::SetElementArg {
                            element_id: element_id.clone(),
                            arg: "at".to_string(),
                            path: Vec::new(),
                            value: json_value_to_pc_expr(at),
                        });
                    }
                    if let Some(size) = params.get("size").and_then(Value::as_f64) {
                        pc_ops.push(paperclip::MutationOp::SetElementArg {
                            element_id: element_id.clone(),
                            arg: "size".to_string(),
                            path: Vec::new(),
                            value: paperclip::Expr::Number(size),
                        });
                    }
                    if let Some(depth) = params.get("depth").and_then(Value::as_f64) {
                        pc_ops.push(paperclip::MutationOp::SetElementArg {
                            element_id: element_id.clone(),
                            arg: "depth".to_string(),
                            path: Vec::new(),
                            value: paperclip::Expr::Number(depth),
                        });
                    }
                    if let Some(style_obj) = params.get("style").and_then(Value::as_object) {
                        for (k, v) in style_obj {
                            if let Some((prop, rest)) = k.split_once('.') {
                                let sub_path: Vec<String> =
                                    rest.split('.').map(str::to_string).collect();
                                pc_ops.push(paperclip::MutationOp::SetElementStyleSubKey {
                                    element_id: element_id.clone(),
                                    variant_combo: Vec::new(),
                                    property: prop.to_string(),
                                    path: sub_path,
                                    value: json_value_to_pc_expr(v),
                                });
                            } else {
                                pc_ops.push(paperclip::MutationOp::SetElementStyleDecl {
                                    element_id: element_id.clone(),
                                    variant_combo: Vec::new(),
                                    property: k.clone(),
                                    value: json_value_to_pc_expr(v),
                                });
                            }
                        }
                    }
                    if pc_ops.is_empty() {
                        return Err(
                            "brushwork.entity.transform requires at least one of \"at\", \"size\", \"depth\", or \"style\"."
                                .to_string(),
                        );
                    }
                    let ops: Vec<StateOp> = pc_ops
                        .into_iter()
                        .map(|op| StateOp::Pc {
                            path: path.clone(),
                            op,
                        })
                        .collect();
                    let label = format!("Transform {raw_id}");
                    let policy = parse_conflict_policy(params);
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let old_tree = self.pc_layer_tree(session_id, Some(&path)).ok();
                    let outcome = self.reconcile_batch_inner(
                        session_id,
                        actor,
                        &label,
                        expected_rev,
                        ops,
                        policy,
                        None,
                        None,
                        false,
                    )?;
                    let (rev, mut snap) =
                        finish_reconciled_command(self, session_id, command, origin, params, outcome)?;
                    if let (Some(old_t), Ok(new_t)) = (old_tree, self.pc_layer_tree(session_id, Some(&path))) {
                        let id_remap = compute_layer_tree_id_remap(&old_t, &new_t);
                        if !id_remap.is_empty() {
                            if let Some(obj) = snap.as_object_mut() {
                                obj.insert("idRemap".to_string(), json!(id_remap));
                            }
                        }
                    }
                    return Ok((rev, snap));
                }
                "lease.acquire" => {
                    let raw_path = params
                        .get("path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "lease.acquire requires \"path\".".to_string())?;
                    let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(5_000);
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let _ = self.acquire_lease(session_id, &actor, FieldPath::parse(raw_path), ttl_ms)?;
                    return self.snapshot(session_id);
                }
                "lease.release" => {
                    let lease_id = params
                        .get("leaseId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "lease.release requires \"leaseId\".".to_string())?
                        .to_string();
                    drop(guard);
                    let _ = self.release_lease(session_id, &lease_id)?;
                    return self.snapshot(session_id);
                }
                "lock.set" | "lock.clear" => {
                    let raw_path = params
                        .get("path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("{command} requires \"path\"."))?;
                    let actor = Actor::from_origin(origin);
                    let locked = command == "lock.set";
                    drop(guard);
                    return self.set_field_lock(
                        session_id,
                        FieldPath::parse(raw_path),
                        Some(actor.id),
                        locked,
                    );
                }
                "undo.actor" => {
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    return match self.undo_actor(session_id, actor)? {
                        Some(outcome) => finish_reconciled_command(self, session_id, command, origin, params, outcome),
                        None => self.snapshot(session_id),
                    };
                }
                "redo.actor" => {
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    return match self.redo_actor(session_id, actor)? {
                        Some(outcome) => finish_reconciled_command(self, session_id, command, origin, params, outcome),
                        None => self.snapshot(session_id),
                    };
                }
                "tx.revert" => {
                    let tx_id = params
                        .get("txId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "tx.revert requires \"txId\".".to_string())?
                        .to_string();
                    let actor = Actor::from_origin(origin);
                    drop(guard);
                    let outcome = self.revert_tx(session_id, &tx_id, actor)?;
                    return finish_reconciled_command(self, session_id, command, origin, params, outcome);
                }
                other => {
                    return Err(format!("Unknown session command \"{other}\"."));
                }
            }
            if let Some((label, by)) = post_checkpoint {
                let mut tx = WorkspaceTransaction::new(origin, by, label);
                tx.style_id = s.last_style_id.clone();
                tx.next_meta = Some(s.capture_meta());
                let commit = s.workspace.commit(tx)?;
                s.rev = commit.rev;
            } else if restored_cp.is_none() {
                s.rev = s.workspace.bump_rev();
            }
            let restored_payload = restored_cp.as_ref().map(|cp| {
                json!({
                    "rev": s.rev,
                    "cursor": s.workspace.history_cursor(),
                    "canUndo": s.workspace.can_undo(),
                    "canRedo": s.workspace.can_redo(),
                    "checkpoint": cp,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.workspace.history_summaries(),
                })
            });
            (s.rev, s.snapshot_json(), restored_payload, restored_events)
        };

        for ev in restored_events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "command_applied",
            rev,
            json!({ "command": command, "origin": origin, "rev": rev, "params": params }),
        );
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }
        Ok((rev, snap))
    }

    pub fn history(&self, session_id: &str) -> Result<Value, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(json!({
            "rev": s.rev,
            "cursor": s.workspace.history_cursor(),
            "canUndo": s.workspace.can_undo(),
            "canRedo": s.workspace.can_redo(),
            "entries": s.workspace.history_summaries(),
            "blobCount": s.workspace.blob_count(),
        }))
    }

    pub fn undo(&self, session_id: &str) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        let (rev, cp, payload, events, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let mut events = Vec::new();
            let cp = if let Some(res) = s.workspace.undo() {
                s.apply_meta(&res.meta);
                s.rev = res.rev;
                let report =
                    s.run_reactors(&self.reactors, &res.changed_paths, WorkspaceChangeReason::Undo);
                events = report.events;
                Some(res.checkpoint)
            } else {
                None
            };
            let payload = cp.as_ref().map(|c| {
                json!({
                    "rev": s.rev,
                    "cursor": s.workspace.history_cursor(),
                    "canUndo": s.workspace.can_undo(),
                    "canRedo": s.workspace.can_redo(),
                    "checkpoint": c,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.workspace.history_summaries(),
                })
            });
            (s.rev, cp, payload, events, s.snapshot_json())
        };
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        if let Some(p) = payload {
            self.emit(session_id, "project_restored", rev, p);
        }
        Ok((cp, snap))
    }

    pub fn redo(&self, session_id: &str) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        let (rev, cp, payload, events, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let mut events = Vec::new();
            let cp = if let Some(res) = s.workspace.redo() {
                s.apply_meta(&res.meta);
                s.rev = res.rev;
                let report =
                    s.run_reactors(&self.reactors, &res.changed_paths, WorkspaceChangeReason::Redo);
                events = report.events;
                Some(res.checkpoint)
            } else {
                None
            };
            let payload = cp.as_ref().map(|c| {
                json!({
                    "rev": s.rev,
                    "cursor": s.workspace.history_cursor(),
                    "canUndo": s.workspace.can_undo(),
                    "canRedo": s.workspace.can_redo(),
                    "checkpoint": c,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.workspace.history_summaries(),
                })
            });
            (s.rev, cp, payload, events, s.snapshot_json())
        };
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        if let Some(p) = payload {
            self.emit(session_id, "project_restored", rev, p);
        }
        Ok((cp, snap))
    }

    pub fn restore_history(
        &self,
        session_id: &str,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
    ) -> Result<(ProjectCheckpointSummary, Value), String> {
        let (rev, cp, payload, events, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let res = s
                .workspace
                .restore(checkpoint_id, cursor)
                .ok_or_else(|| "Requested history checkpoint not found.".to_string())?;
            s.apply_meta(&res.meta);
            s.rev = res.rev;
            let report =
                s.run_reactors(&self.reactors, &res.changed_paths, WorkspaceChangeReason::Restore);
            let cp = res.checkpoint;
            let payload = json!({
                "rev": s.rev,
                "cursor": s.workspace.history_cursor(),
                "canUndo": s.workspace.can_undo(),
                "canRedo": s.workspace.can_redo(),
                "checkpoint": cp,
                "engine": s.engine,
                "renderModuleId": s.render_module_id,
                "history": s.workspace.history_summaries(),
            });
            (s.rev, cp, payload, report.events, s.snapshot_json())
        };
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(session_id, "project_restored", rev, payload);
        Ok((cp, snap))
    }

    /// Inject a live steering message ("Send now") into a session's active designer turn
    /// AND persist it to the Room thread so external MCP agents (`room_wait`) also wake immediately.
    pub fn steer_designer_turn(
        &self,
        session_id: &str,
        text: String,
        thread_id: Option<&str>,
    ) -> Result<Value, String> {
        let clean = text.trim().to_string();
        if clean.is_empty() {
            return Err("Steering message cannot be empty.".to_string());
        }
        let target_thread = thread_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(MAIN_THREAD_ID);

        let posted = self.post_room_message(
            session_id,
            target_thread,
            Actor::new("human:designer", ParticipantKind::Human, "Designer"),
            clean.clone(),
            None,
            None,
            Vec::new(),
            Vec::new(),
        )?;

        let (steered_active_turn, active_turn_id) = {
            let guard = self.active_turns.lock().expect("active_turns lock");
            if let Some(handle) = guard.get(session_id) {
                let sent = handle.steer_tx.send(clean.clone()).is_ok();
                (sent, Some(handle.turn_id.clone()))
            } else {
                (false, None)
            }
        };

        let rev = self
            .sessions
            .read()
            .ok()
            .and_then(|g| g.get(session_id).map(|s| s.rev))
            .unwrap_or(0);
        self.emit(
            session_id,
            "agent_steered",
            rev,
            json!({
                "threadId": target_thread,
                "messageId": posted.id,
                "text": clean,
                "steeredActiveTurn": steered_active_turn,
                "activeTurnId": active_turn_id,
            }),
        );

        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "threadId": target_thread,
            "messageId": posted.id,
            "steeredActiveTurn": steered_active_turn,
            "activeTurnId": active_turn_id,
        }))
    }

    /// Cooperatively cancel any active built-in designer turn on `session_id`.
    /// Cancels LLM network waits immediately while never aborting mid-`reconcile_batch`.
    pub fn cancel_designer_turn(&self, session_id: &str) -> Result<Value, String> {
        let turn_id = {
            let guard = self.active_turns.lock().expect("active_turns lock");
            if let Some(handle) = guard.get(session_id) {
                handle.cancelled.store(true, Ordering::SeqCst);
                handle.cancel_notify.notify_waiters();
                Some(handle.turn_id.clone())
            } else {
                None
            }
        };
        let rev = self
            .sessions
            .read()
            .ok()
            .and_then(|g| g.get(session_id).map(|s| s.rev))
            .unwrap_or(0);
        if let Some(ref tid) = turn_id {
            self.emit(
                session_id,
                "designer_turn_cancelled",
                rev,
                json!({ "turnId": tid }),
            );
        }
        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "cancelled": turn_id.is_some(),
            "turnId": turn_id,
        }))
    }

    pub async fn designer_turn(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
    ) -> Result<(DesignerTurnOutput, Value), String> {
        let (outcome, snap) = self
            .designer_turn_with_options(session_id, prompt, frames_base64, None, None)
            .await?;
        Ok((
            DesignerTurnOutput {
                provider: outcome.provider,
                model: outcome.model,
                reply: outcome.reply,
                patch: outcome.patch,
            },
            snap,
        ))
    }

    /// Unified Chat turn supporting BOTH:
    /// 1. Full re-render / direction change from the project's immutable `sources/` (across ANY
    ///    engine — Brushwork, HTML/React, WGSL Skin — with real engine-streamed progress & full
    ///    undoable checkpointing).
    /// 2. Conversational parameter/role/scene refinements on active GPU Skin designs.
    pub async fn designer_turn_with_options(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
        mode: Option<&str>,
        explicit_style_id: Option<&str>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        let now = now_epoch_ms();
        let (
            has_design,
            has_pc_files,
            has_sources,
            has_illustrated_sketch,
            last_assistant_invited_style,
            current_engine,
            last_style,
            target_scope,
        ) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let scope = s
                .focus
                .selected_layer_name
                .clone()
                .or_else(|| s.focus.active_state_label.clone())
                .or_else(|| s.active_design().map(|d| d.name.clone()))
                .or_else(|| Some(s.title.clone()));
            let has_ill = s
                .sources
                .iter()
                .any(|src| src.derived.iter().any(|d| d.kind == "illustration"));
            let invited = s
                .conversations
                .get("main")
                .and_then(|log| log.iter().rev().find(|m| m.role == "assistant"))
                .is_some_and(|m| !m.quick_replies.is_empty() || m.text.trim_end().ends_with('?'));
            (
                s.active_design().is_some(),
                !s.pc_entries.is_empty(),
                !s.sources.is_empty(),
                has_ill,
                invited,
                s.engine.clone(),
                s.last_style_id.clone(),
                scope,
            )
        };

        let explicit_resynth = mode == Some("resynthesize") || explicit_style_id.is_some();
        let is_pure_dial = prompt_is_pure_dial_tweak(&prompt);
        let sketch_style_reply = has_illustrated_sketch
            && !is_pure_dial
            && (last_assistant_invited_style || prompt_requests_illustration_refinement(&prompt));
        let wants_resynth = explicit_resynth
            || (has_sources && !is_pure_dial && prompt_requests_resynthesis(&prompt))
            || sketch_style_reply
            || (!has_design
                && !has_pc_files
                && last_style.is_none()
                && !is_pure_dial
                && (has_sources || prompt_mentions_target_style(&prompt).is_some()));

        let short_label = truncate_label(&prompt, 42);

        if wants_resynth {
            let resolved_style = explicit_style_id
                .map(str::to_string)
                .or_else(|| prompt_mentions_target_style(&prompt))
                .or(last_style)
                .unwrap_or_else(|| match current_engine.as_deref() {
                    Some("html") => "html-card".to_string(),
                    Some("render-module") => "skin-currents".to_string(),
                    _ if !has_sources => "brushwork-abstract".to_string(),
                    _ => "brushwork-painting".to_string(),
                });

            self.set_agent_activity(
                session_id,
                "agent:chat",
                "Chat Designer",
                ParticipantActivity {
                    status: ActivityStatus::Thinking,
                    label: Some(format!("Re-rendering: {short_label}")),
                    target_scope,
                },
                Some(90_000),
            );

            // Persist user's prompt first so conversation order is always User -> AI
            let user_msg_rev = self
                .sessions
                .read()
                .ok()
                .and_then(|g| g.get(session_id).map(|s| s.rev));
            let _ = self.append_conversation(
                session_id,
                "main",
                ConversationMessage {
                    id: format!("msg-u-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "user".to_string(),
                    author: "designer".to_string(),
                    text: prompt.clone(),
                    source_ids: Vec::new(),
                    pc_files_touched: Vec::new(),
                    rev: user_msg_rev,
                    style_id: Some(resolved_style.clone()),
                    quick_replies: Vec::new(),
                },
            );

            let cp_label = if prompt.trim().is_empty() {
                format!("Re-rendered {}", friendly_style_label(&resolved_style))
            } else {
                format!("Chat: {}", truncate_label(&prompt, 36))
            };
            let res = self
                .synthesize_style_with_options_and_label(
                    session_id,
                    &resolved_style,
                    "ai",
                    Some(prompt.clone()),
                    Some(cp_label),
                )
                .await;
            self.remove_presence(session_id, "agent:chat");

            let (synth, snap, cp_id) = res?;
            let reply = synth.summary.clone();
            let rev = snap.get("rev").and_then(Value::as_u64).unwrap_or(0);
            self.emit(
                session_id,
                "designer_turn",
                rev,
                json!({
                    "provider": "engine-synthesizer",
                    "model": resolved_style,
                    "reply": reply,
                    "patch": {},
                    "resynthesized": true,
                    "styleId": synth.style_id,
                    "engine": synth.engine,
                    "renderModuleId": synth.render_module_id,
                    "checkpointId": cp_id,
                    "quickReplies": synth.quick_replies,
                }),
            );
            return Ok((
                ChatTurnOutcome {
                    provider: "engine-synthesizer".to_string(),
                    model: synth.style_id.clone(),
                    reply,
                    patch: DesignerPatch::default(),
                    resynthesized: true,
                    style_id: Some(synth.style_id),
                    engine: Some(synth.engine),
                    render_module_id: synth.render_module_id,
                    checkpoint_id: Some(cp_id),
                    quick_replies: synth.quick_replies,
                    agent_steps: Vec::new(),
                },
                snap,
            ));
        }

        // Multi-step tool-calling Chat Agent loop (full parity with MCP: AST outline/mutate,
        // behavior.js read/write, style-matched paint_asset, live simulate_input / watch_motion,
        // structural staged variations, and knob patches).
        let use_agent_loop =
            mode == Some("agent") || (has_pc_files && mode != Some("patch"));
        if use_agent_loop {
            match self
                .run_chat_agent_loop(
                    session_id,
                    &prompt,
                    &frames_base64,
                    target_scope.clone(),
                    current_engine.clone(),
                )
                .await
            {
                Ok(res) => return Ok(res),
                Err(err) if !has_design => return Err(err),
                Err(_) => {
                    // Graceful fallback to legacy single-shot DesignerPatch for providers
                    // that don't implement `vision_json` on GPU Skin sessions.
                }
            }
        }

        let input = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let d = s.active_design().ok_or_else(|| {
                "Drop media onto the canvas or attach a source file first so I can synthesize or re-render from it."
                    .to_string()
            })?;
            let awareness = s.awareness.active_list(now);
            DesignerTurnInput {
                prompt: prompt.clone(),
                frames_base64,
                design_name: d.name.clone(),
                interface: d.interface.clone(),
                current_params: d.params.clone(),
                current_roles: d.roles.clone(),
                current_scene: d.scene.clone(),
                studio_focus: serde_json::to_value(&s.focus).ok(),
                awareness: serde_json::to_value(&awareness).ok(),
            }
        };

        self.set_agent_activity(
            session_id,
            "agent:chat",
            "Chat Designer",
            ParticipantActivity {
                status: ActivityStatus::Thinking,
                label: Some(short_label),
                target_scope,
            },
            Some(60_000),
        );

        let res = self.designer.turn(&input).await;
        self.remove_presence(session_id, "agent:chat");

        let output = res?;
        let cp_label = format!("Chat: {}", truncate_label(&prompt, 36));
        let (rev, snap, cp_id) = self.apply_designer_patch_with_label(
            session_id,
            &output.patch,
            &cp_label,
            &format!("{}:{}", output.provider, output.model),
        )?;
        // Persist both user prompt and designer reply inside the project's conversation log
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-u-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "user".to_string(),
                author: "designer".to_string(),
                text: prompt,
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
                quick_replies: Vec::new(),
            },
        );
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-a-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "assistant".to_string(),
                author: format!("{}:{}", output.provider, output.model),
                text: output.reply.clone(),
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
                quick_replies: Vec::new(),
            },
        );
        self.emit(
            session_id,
            "designer_turn",
            rev,
            json!({
                "provider": output.provider,
                "model": output.model,
                "reply": output.reply,
                "patch": output.patch,
                "resynthesized": false,
                "checkpointId": cp_id,
            }),
        );
        Ok((
            ChatTurnOutcome {
                provider: output.provider,
                model: output.model,
                reply: output.reply,
                patch: output.patch,
                resynthesized: false,
                style_id: None,
                engine: current_engine,
                render_module_id: snap
                    .get("renderModuleId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                checkpoint_id: cp_id,
                quick_replies: Vec::new(),
                agent_steps: Vec::new(),
            },
            snap,
        ))
    }

    /// Bounded multi-step tool-calling loop for the built-in Studio Chat Designer.
    /// Runs as a first-class Room member (`CallContext::chat_agent(turn_id)`) dispatching every
    /// action through the EXACT same canonical `crate::mcp::dispatch_session_tool` seam as `/mcp`
    /// (including `session_select` for Follow gliding, `dotwork_pc_stream`, `dotwork_pc_mutate`,
    /// `room_thread_*`, and `ToolPolicy::ScopedAgent` safety).
    async fn run_chat_agent_loop(
        &self,
        session_id: &str,
        prompt: &str,
        frames_base64: &[String],
        target_scope: Option<String>,
        current_engine: Option<String>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        const MAX_AGENT_STEPS: usize = 5;
        const AGENT_SYSTEM_PROMPT: &str = r#"You are Dotwork Studio's interactive Design & Motion Agent — a live multiplayer member of this Design Room.
You receive a cold-start brief (live Studio focus, Paperclip AST outline with `#source_id`s, categorized tokens, reusable off-the-shelf components with `file`/`slots`/`importSnippet`, open canvas comment threads, and canvas preview PNG), plus recent thread history and the user's request.
Respond with STRICT JSON ONLY (no markdown fences) choosing EITHER a tool call OR finishing:

1. Tool call:
{ "thought": "brief reason", "action": "<tool>", "args": { ... } }

Available tools (identical to Dotwork MCP):
- "dotwork_pc_find": { "query": string, "limit"?: number, "includeTokens"?: boolean } — sub-millisecond semantic search across ALL `.pc` files + live spatial UI (names, `@aka` aliases, doc comments, visual traits, labels, screen regions). Returns `confidence: "exact"|"ambiguous"|"none"` and ready-to-focus `focusTargetId`s!
- "dotwork_pc_read_component": { "file": string, "component": string } — surgical L2 slice reader returning ONLY that component's `.pc` lines + referenced tokens (15x smaller than reading the whole file)
- "session_select": { "targetId": string|null, "label"?: string, "status"?: "observing"|"thinking"|"proposing", "focusUser"?: boolean } — highlight a component/frame on canvas; pass `focusUser: true` when the user asks to show/locate/focus a component so Studio selects it and glides their camera directly onto it
- "session_pc_outline": { "path"?: string, "focus"?: string } — inspect/zoom into a Paperclip `.pc` AST with `#source_id`s
- "dotwork_pc_mutate": { "path": string, "label"?: string, "ops": [ Paperclip MutationOp... ] } — surgical AST edit (setElementArg, setElementStyleDecl, setToken, insertChildElement, removeElement, etc.)
- "dotwork_pc_stream": { "path": string, "mode": "replace"|"append"|"commit"|"abort", "chunk"?: string } — stream or commit full Paperclip `.pc` component edits live
- "session_observe": { "includeImage"?: boolean } — capture a fresh rendered canvas PNG
- "dotwork_read_code": { "path": string } — read `behavior.js` or engine code
- "dotwork_paint_asset": { "name": string, "prompt": string, "insertIntoScene"?: string, "at"?: [x,y], "size"?: number, "cutout"?: boolean, "maxDots"?: number } — generate style-matched dot illustration
- "session_simulate_input": { "steps": [ SimulatedInputStep... ], "captureAfterEach"?: boolean } — drive pointer/click/drag/driver/cue on live canvas
- "session_watch_motion": { "times"?: [number...], "cue"?: string, "driver"?: string, "samples"?: [number...] } — capture motion filmstrip or driver sweep
- "session_propose_variations": { "variations": [{ "id"?: string, "label": string, "rationale"?: string, "patch"?: DesignerPatch, "pcOps"?: StateOp[] }] } — stage 2-4 non-destructive options
- "room_thread_list": { "status"?: "open"|"resolved" } — list open canvas comment threads
- "room_thread_claim": { "threadId": string } — claim an open comment thread before editing
- "room_message_post": { "threadId": string, "text": string } — reply inside a comment thread
- "room_thread_resolve": { "threadId": string, "leaseToken"?: number } — mark a comment thread resolved
- "set_patch": { "setParams"?: object, "setRoles"?: object, "setScene"?: string, "fireCue"?: string } — tweak live knobs/roles/scene/cue
- "feedback_submit": { "message": string, "category"?: string } — send structured Studio feedback

2. Finish & reply to user:
{ "done": true, "reply": "Concise, warm summary of what you changed or observed.", "quickReplies"?: [{ "label": "Short follow-up", "prompt": "Actionable prompt" }] }

Prefer reusing existing tokens & off-the-shelf components from `brief.pcComponentMap` / `brief.components`, and when the user asks for painterly particles, GPU shaders, or another specialized visual layer inside an HTML canvas, inspect `brief.registeredEngines` (`supportsChildMounts` / `acceptsChildTargets`) and `brief.mountableComponents`: either mount an existing cross-target component (via `EnsureImport` + `InsertChildElement`) or create a new `.pc` file for that target engine (e.g. `target dotwork/brushwork` with `Book(..., transparent: true)` or `target dotwork/skin`) and mount it inside the HTML stage. Call `dotwork_pc_find` first when locating any component by description or screen location, read only the target via `dotwork_pc_read_component`, call `session_select` on the component you are working on, prefer surgical `dotwork_pc_mutate` over full rewrites, respect `focus.lockedParams`, and finish as soon as the request is satisfied. When the user asks to show or locate a component (e.g. "where is X?"), call `dotwork_pc_find`: if `confidence == "exact"`, call `session_select` with `focusUser: true` on `hits[0].focusTargetId`; if `confidence == "ambiguous"`, ask them which candidate to focus and provide one clickable `quickReplies` option per candidate."#;

        let turn_id = next_room_id("turn");
        // Direct owner-initiated Studio Chat runs with Editor policy; autonomous comment-triggered
        // agents run with ScopedAgent policy (gating write_code & GitHub issue filing).
        let chat_ctx = crate::room::CallContext::chat_agent(&turn_id, crate::room::ToolPolicy::Editor);
        let caps = self.designer.capabilities();

        // Persist the user's request BEFORE the agent loop starts so peers see it immediately
        // and step-0 provider errors never lose the user's prompt.
        let _ = self.post_room_message(
            session_id,
            MAIN_THREAD_ID,
            Actor::new("human:designer", ParticipantKind::Human, "Designer"),
            prompt.to_string(),
            None,
            None,
            Vec::new(),
            Vec::new(),
        );

        let recent_history: Vec<Value> = self
            .list_room_messages(session_id, Some(MAIN_THREAD_ID))
            .unwrap_or_default()
            .into_iter()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| {
                json!({
                    "author": m.actor.name,
                    "kind": m.actor.kind,
                    "text": truncate_label(&m.text, 240),
                })
            })
            .collect();

        let (mut brief, cached_preview) = self.brief_session(session_id, None, Some(5_000))?;
        let mut current_images: Vec<crate::designer::VisionImageInput> = Vec::new();
        for raw in frames_base64.iter().take(2) {
            let clean = raw.split(',').next_back().unwrap_or(raw).trim();
            if !clean.is_empty() {
                current_images.push(crate::designer::VisionImageInput {
                    mime_type: "image/png".to_string(),
                    data_base64: clean.to_string(),
                });
            }
        }
        if current_images.is_empty() {
            if let Some(png) = cached_preview {
                current_images.push(crate::designer::VisionImageInput {
                    mime_type: "image/png".to_string(),
                    data_base64: B64.encode(png),
                });
            }
        }

        let short_label = truncate_label(prompt, 42);
        self.set_agent_activity_connection(
            session_id,
            &chat_ctx.actor.id,
            Some(&chat_ctx.connection_id),
            &chat_ctx.actor.name,
            ParticipantActivity {
                status: ActivityStatus::Thinking,
                label: Some(short_label),
                target_scope: target_scope.clone(),
            },
            Some(90_000),
        );

        let mut agent_steps: Vec<Value> = Vec::new();
        let mut touched_pc: Vec<String> = Vec::new();
        let mut applied_patch = DesignerPatch::default();
        let mut last_checkpoint_id: Option<String> = None;
        let mut final_reply: Option<String> = None;
        let mut quick_replies: Vec<crate::dotproj::QuickReplyOption> = Vec::new();

        // Register cooperative SteeringMailbox + Cancellation handle for this turn (RAII cleanup on drop).
        let turn_cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_notify = Arc::new(tokio::sync::Notify::new());
        let (steer_tx, mut steer_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        {
            let mut guard = self.active_turns.lock().expect("active_turns lock");
            guard.insert(
                session_id.to_string(),
                ActiveTurnHandle {
                    turn_id: turn_id.clone(),
                    cancelled: turn_cancelled.clone(),
                    cancel_notify: cancel_notify.clone(),
                    steer_tx,
                },
            );
        }
        let _turn_guard = ActiveTurnGuard {
            store: self,
            session_id: session_id.to_string(),
            turn_id: turn_id.clone(),
        };
        let mut steering_notes: Vec<String> = Vec::new();

        for step_idx in 0..MAX_AGENT_STEPS {
            if turn_cancelled.load(Ordering::SeqCst) {
                final_reply = Some("Stopped — ready for your next direction.".to_string());
                break;
            }
            while let Ok(note) = steer_rx.try_recv() {
                steering_notes.push(note);
            }

            // Keep only the last 2 step results in full to avoid quadratic context growth.
            let compact_steps: Vec<Value> = agent_steps
                .iter()
                .enumerate()
                .map(|(idx, s)| {
                    if agent_steps.len().saturating_sub(idx) <= 2 {
                        s.clone()
                    } else {
                        json!({
                            "step": s.get("step"),
                            "action": s.get("action"),
                            "thought": s.get("thought"),
                            "ok": s.get("ok"),
                        })
                    }
                })
                .collect();

            let steering_section = if steering_notes.is_empty() {
                String::new()
            } else {
                let numbered: Vec<String> = steering_notes
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("{}. {s}", i + 1))
                    .collect();
                format!(
                    "\n\nLIVE STEERING UPDATES FROM USER (received mid-turn — fold these into your current work or pivot cleanly if they changed direction):\n{}",
                    numbered.join("\n")
                )
            };

            let user_prompt = format!(
                "RECENT THREAD HISTORY:\n{}\n\nUSER REQUEST:\n{}{}\n\nSESSION BRIEF:\n{}\n\nPREVIOUS STEPS ({}/{}):\n{}\n\nReturn strict JSON for the next tool call or `{{\"done\":true,\"reply\":\"...\"}}`.",
                serde_json::to_string(&recent_history).unwrap_or_else(|_| "[]".to_string()),
                prompt,
                steering_section,
                serde_json::to_string(&brief).unwrap_or_default(),
                step_idx,
                MAX_AGENT_STEPS,
                serde_json::to_string(&compact_steps).unwrap_or_else(|_| "[]".to_string()),
            );

            let vision_fut = self
                .designer
                .vision_json(AGENT_SYSTEM_PROMPT, &user_prompt, &current_images);
            let decision_opt = tokio::select! {
                _ = cancel_notify.notified() => None,
                res = vision_fut => Some(res),
            };
            if turn_cancelled.load(Ordering::SeqCst) || decision_opt.is_none() {
                final_reply = Some("Stopped — ready for your next direction.".to_string());
                break;
            }
            let decision = match decision_opt.unwrap() {
                Ok(v) => v,
                Err(e) => {
                    self.remove_presence_connection(
                        session_id,
                        &chat_ctx.actor.id,
                        Some(&chat_ctx.connection_id),
                    );
                    if agent_steps.is_empty() {
                        return Err(e);
                    }
                    final_reply = Some(format!(
                        "Completed {} step(s), then paused because the model returned an error: {e}",
                        agent_steps.len()
                    ));
                    break;
                }
            };

            let is_done = decision
                .get("done")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || decision
                    .get("action")
                    .and_then(Value::as_str)
                    .is_some_and(|a| a.eq_ignore_ascii_case("done"));

            if is_done {
                // If a mid-turn steering update arrived while the model was finalizing,
                // absorb it and take one more step instead of silently dropping it!
                let mut late_steered = false;
                while let Ok(note) = steer_rx.try_recv() {
                    steering_notes.push(note);
                    late_steered = true;
                }
                if late_steered && step_idx + 1 < MAX_AGENT_STEPS {
                    continue;
                }
                final_reply = decision
                    .get("reply")
                    .or_else(|| decision.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| Some("Done.".to_string()));
                if let Some(qrs) = decision.get("quickReplies") {
                    if let Ok(parsed) =
                        serde_json::from_value::<Vec<crate::dotproj::QuickReplyOption>>(qrs.clone())
                    {
                        quick_replies = parsed;
                    }
                }
                break;
            }

            let action = decision
                .get("action")
                .or_else(|| decision.get("tool"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let mut args = decision
                .get("args")
                .or_else(|| decision.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let thought = decision
                .get("thought")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            if action.is_empty() {
                final_reply = decision
                    .get("reply")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| Some("Finished reviewing the project.".to_string()));
                break;
            }

            // Map short legacy aliases onto canonical MCP tool names (ONE execution seam!).
            let canonical_tool = match action.as_str() {
                "pc_outline" | "dotwork_pc_outline" => "session_pc_outline",
                "pc_mutate" => "dotwork_pc_mutate",
                "pc_stream" => "dotwork_pc_stream",
                "select" => "session_select",
                "read_code" => "dotwork_read_code",
                "write_code" => "dotwork_write_code",
                "paint_asset" | "dotwork_paint_asset" => "session_paint_asset",
                "simulate_input" => "session_simulate_input",
                "watch_motion" => "session_watch_motion",
                "propose_variations" => "session_propose_variations",
                other => other,
            };

            let activity_status = match canonical_tool {
                "session_pc_outline"
                | "dotwork_read_code"
                | "session_observe"
                | "session_simulate_input"
                | "session_watch_motion"
                | "room_thread_list" => ActivityStatus::Observing,
                "session_propose_variations" | "dotwork_pc_stream" | "dotwork_pc_mutate" => {
                    ActivityStatus::Proposing
                }
                _ => ActivityStatus::Thinking,
            };
            self.set_agent_activity_connection(
                session_id,
                &chat_ctx.actor.id,
                Some(&chat_ctx.connection_id),
                &chat_ctx.actor.name,
                ParticipantActivity {
                    status: activity_status,
                    label: Some(if thought.is_empty() {
                        format!("Running {canonical_tool}")
                    } else {
                        truncate_label(&thought, 42)
                    }),
                    target_scope: target_scope.clone(),
                },
                Some(90_000),
            );

            let mut mutated_doc = false;
            let step_result: Result<(Value, Option<Vec<u8>>), String> = if canonical_tool == "set_patch" {
                match serde_json::from_value::<DesignerPatch>(args.clone()) {
                    Ok(patch) => {
                        let lbl = format!("Chat: {}", truncate_label(prompt, 36));
                        self.apply_designer_patch_with_label(
                            session_id,
                            &patch,
                            &lbl,
                            &chat_ctx.actor.id,
                        )
                        .map(|(rev, _, cp)| {
                            applied_patch = patch;
                            mutated_doc = true;
                            if cp.is_some() {
                                last_checkpoint_id = cp;
                            }
                            (json!({ "ok": true, "rev": rev }), None)
                        })
                    }
                    Err(e) => Err(format!("Invalid set_patch args: {e}")),
                }
            } else {
                if let Some(obj) = args.as_object_mut() {
                    obj.entry("sessionId".to_string())
                        .or_insert_with(|| json!(session_id));
                    if (canonical_tool == "dotwork_pc_mutate" || canonical_tool == "dotwork_pc_stream")
                        && !obj.contains_key("path")
                    {
                        let fallback_path = brief
                            .get("pcEntry")
                            .and_then(Value::as_str)
                            .unwrap_or("brushwork.pc");
                        obj.insert("path".to_string(), json!(fallback_path));
                    }
                }
                match Box::pin(crate::mcp::dispatch_session_tool(
                    self,
                    &chat_ctx,
                    canonical_tool,
                    args.clone(),
                ))
                .await
                {
                    Ok(reply) => {
                        let val = reply.first_json();
                        let png = reply.first_png_bytes();
                        if matches!(
                            canonical_tool,
                            "dotwork_pc_mutate" | "dotwork_pc_stream" | "project_write_pc" | "dotwork_paint_asset"
                        ) {
                            mutated_doc = true;
                            if let Some(p) = args.get("path").and_then(Value::as_str) {
                                if !touched_pc.iter().any(|x| x == p) {
                                    touched_pc.push(p.to_string());
                                }
                            }
                        }
                        // Compact large snapshot payloads before feeding back to LLM history.
                        let compact_val = if let Some(obj) = val.as_object() {
                            let mut trimmed = obj.clone();
                            trimmed.remove("snapshot");
                            Value::Object(trimmed)
                        } else {
                            val
                        };
                        Ok((compact_val, png))
                    }
                    Err(e) => Err(e),
                }
            };

            let (ok, result_val) = match step_result {
                Ok((val, maybe_png)) => {
                    if let Some(png) = maybe_png {
                        current_images.truncate(1);
                        current_images.push(crate::designer::VisionImageInput {
                            mime_type: "image/png".to_string(),
                            data_base64: B64.encode(png),
                        });
                    }
                    if mutated_doc {
                        if let Ok((fresh_brief, _)) = self.brief_session(session_id, None, Some(5_000)) {
                            brief = fresh_brief;
                        }
                    }
                    (true, val)
                }
                Err(e) => (false, json!({ "error": e })),
            };

            let step_record = json!({
                "step": step_idx + 1,
                "action": action,
                "tool": canonical_tool,
                "thought": thought,
                "ok": ok,
                "result": result_val,
            });
            agent_steps.push(step_record.clone());

            let cur_rev = self
                .sessions
                .read()
                .ok()
                .and_then(|g| g.get(session_id).map(|s| s.rev))
                .unwrap_or(0);
            self.emit(session_id, "agent_step", cur_rev, step_record);
        }

        self.remove_presence_connection(
            session_id,
            &chat_ctx.actor.id,
            Some(&chat_ctx.connection_id),
        );

        let reply = final_reply.unwrap_or_else(|| {
            if agent_steps.is_empty() {
                "Reviewed the project.".to_string()
            } else {
                format!("Completed {} step(s) on the project.", agent_steps.len())
            }
        });
        let (rev, snap) = self.snapshot(session_id)?;

        // Persist assistant reply into the unified Room (user prompt was persisted before the loop).
        let _ = self.post_room_message(
            session_id,
            MAIN_THREAD_ID,
            chat_ctx.actor.clone(),
            reply.clone(),
            None,
            last_checkpoint_id.clone(),
            touched_pc,
            quick_replies.clone(),
        );

        self.emit(
            session_id,
            "designer_turn",
            rev,
            json!({
                "provider": caps.provider,
                "model": caps.model,
                "reply": reply,
                "patch": applied_patch,
                "resynthesized": false,
                "checkpointId": last_checkpoint_id,
                "quickReplies": quick_replies,
                "agentSteps": agent_steps,
            }),
        );

        Ok((
            ChatTurnOutcome {
                provider: caps.provider,
                model: caps.model,
                reply,
                patch: applied_patch,
                resynthesized: false,
                style_id: None,
                engine: current_engine,
                render_module_id: snap
                    .get("renderModuleId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                checkpoint_id: last_checkpoint_id,
                quick_replies,
                agent_steps,
            },
            snap,
        ))
    }

    fn apply_designer_patch_with_label(
        &self,
        session_id: &str,
        patch: &DesignerPatch,
        label: &str,
        author: &str,
    ) -> Result<(u64, Value, Option<String>), String> {
        let mut guard = self.sessions.write().expect("session lock");
        let s = guard
            .get_mut(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let locked_params = s.focus.locked_params.clone();
        let filtered_params: Map<String, Value> = patch
            .set_params
            .iter()
            .filter(|(k, _)| !is_param_locked(k, &locked_params))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mutated = !filtered_params.is_empty()
            || !patch.set_roles.is_empty()
            || patch.set_scene.is_some()
            || patch.fire_cue.is_some();
        let mut cp_id = None;
        if mutated {
            if let Ok(d) = s.active_design_mut() {
                for (k, v) in &filtered_params {
                    d.params.insert(k.clone(), v.clone());
                }
                for (k, hex) in &patch.set_roles {
                    d.roles.insert(k.clone(), hex.clone());
                }
                if let Some(ref sc) = patch.set_scene {
                    d.scene = Some(sc.clone());
                    d.active_trigger = Some(sc.clone());
                }
                if let Some(ref cue) = patch.fire_cue {
                    d.active_trigger = Some(cue.clone());
                }
            }
            let mut tx = WorkspaceTransaction::new(author, "ai", label);
            tx.style_id = s.last_style_id.clone();
            tx.next_meta = Some(s.capture_meta());
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            cp_id = commit.checkpoint_id;
        }
        Ok((s.rev, s.snapshot_json(), cp_id))
    }

    pub async fn run_vision(
        &self,
        session_id: &str,
        op: VisionOp,
        image_bytes: &[u8],
        slot_id: Option<&str>,
    ) -> Result<VisionResult, String> {
        let result = self.vision.run(op, image_bytes).await?;

        let rev = {
            let mut guard = self.sessions.write().expect("session lock");
            if let Some(s) = guard.get_mut(session_id) {
                let mut tx = WorkspaceTransaction::new("vision", "ai", "Vision lift");
                tx.record_history = false;
                if let Some(ref cutout) = result.cutout_png {
                    let hash = sha256_hex(cutout);
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("assets/cutout-{}.png", &hash[..12]),
                        bytes: cutout.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Derived),
                    });
                    if let Ok(d) = s.active_design_mut() {
                        let target_slot = slot_id.filter(|id| !id.is_empty()).unwrap_or("source");
                        d.slot_assets
                            .insert(target_slot.to_string(), ("image/png".to_string(), cutout.clone()));
                    }
                }
                if let Some(ref mask) = result.mask_png {
                    let hash = sha256_hex(mask);
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("assets/mask-{}.png", &hash[..12]),
                        bytes: mask.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Derived),
                    });
                    if let Ok(d) = s.active_design_mut() {
                        d.slot_assets
                            .insert("mask".to_string(), ("image/png".to_string(), mask.clone()));
                    }
                }
                if let Ok(c) = s.workspace.commit(tx) {
                    s.rev = c.rev;
                }
                Some(s.rev)
            } else {
                None
            }
        };

        if let Some(rev) = rev {
            self.emit(
                session_id,
                "vision_completed",
                rev,
                json!({ "provider": result.provider, "slotId": slot_id, "layers": result.layers.len() }),
            );
        }
        Ok(result)
    }
}

impl Session {
    /// Record a legacy-shaped system/assistant message into the unified Room state (generating a
    /// non-colliding monotonic ID if empty) and mirror it for backward-compatible archive exports.
    pub(crate) fn record_room_legacy_message(&mut self, thread: &str, mut msg: ConversationMessage) {
        let now = now_epoch_ms();
        if msg.id.trim().is_empty() {
            msg.id = next_room_id("msg");
        }
        if msg.at_ms == 0 {
            msg.at_ms = now;
        }
        let room_msg = RoomMessage::from_legacy(thread, &msg);
        let (stored, inserted) = self.room.append_message(room_msg, now);
        if inserted {
            self.conversations
                .entry(thread.to_string())
                .or_default()
                .push(stored.to_legacy_conversation_message());
            if let Some(ref sp) = self.source_path {
                let _ = self.room.persist_to_dotproj_dir(sp);
            }
        }
    }

    /// Evict abandoned live-streaming buffers past `STREAM_IDLE_TTL_MS` and drop `live_html_cache`
    /// once no active streams remain.
    pub(crate) fn evict_expired_streams(&mut self, now_ms: u64) {
        self.streaming_pc_buffers
            .retain(|_, b| now_ms.saturating_sub(b.updated_at_ms) <= STREAM_IDLE_TTL_MS);
        if self.streaming_pc_buffers.is_empty() {
            self.live_html_cache = None;
        }
    }

    /// Pre-parsed [`paperclip::Document`] overlays for all active non-expired live streams,
    /// ordered by recency (single-parse: zero re-serialization or redundant parsing).
    pub(crate) fn active_streaming_overlays(
        &mut self,
        now_ms: u64,
    ) -> BTreeMap<String, paperclip::Document> {
        self.evict_expired_streams(now_ms);
        let mut buffers: Vec<&StreamPcBuffer> = self.streaming_pc_buffers.values().collect();
        buffers.sort_by_key(|b| b.updated_at_ms);
        let mut overlays = BTreeMap::new();
        for buf in buffers {
            if let Some(ref doc) = buf.parsed {
                overlays.insert(paperclip::semantic::normalize_path(&buf.path), doc.clone());
            }
        }
        overlays
    }

    /// Committed `pc/` files overlaid with any active tolerant-parsed live-streaming buffers
    /// (applied in recency order so distinct `stream_id`s never overwrite each other in storage).
    pub(crate) fn effective_pc_files(&self) -> BTreeMap<String, String> {
        let mut files = self.workspace.text_map_under("pc/");
        let mut buffers: Vec<&StreamPcBuffer> = self.streaming_pc_buffers.values().collect();
        buffers.sort_by_key(|b| b.updated_at_ms);
        for buf in buffers {
            if let Some(ref doc) = buf.parsed {
                files.insert(buf.path.clone(), paperclip::serialize_document(doc));
            } else if let Ok((doc, _)) = paperclip::parse_document_streaming(&buf.content, &buf.path) {
                files.insert(buf.path.clone(), paperclip::serialize_document(&doc));
            }
        }
        files
    }

    /// Re-resolve every HTML Room comment anchor against the current committed `.pc` files.
    /// Marks anchors `orphaned = true` when their file or component no longer exists instead of
    /// letting pins silently drift onto unrelated nodes.
    pub(crate) fn reconcile_room_anchors(&mut self) -> bool {
        let pc_files = self.workspace.text_map_under("pc/");
        if pc_files.is_empty() {
            return false;
        }
        let mut components_by_file: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
        for (rel, src) in &pc_files {
            if let Ok(doc) = paperclip::parse_document(src, rel) {
                let mut comps = Vec::new();
                for c in &doc.components {
                    let mut ids = Vec::new();
                    if let Some(ref root) = c.render {
                        collect_element_ids(root, &mut ids);
                    }
                    comps.push((c.name.clone(), ids));
                }
                components_by_file.insert(rel.clone(), comps);
            }
        }

        let mut changed = false;
        for thread in self.room.threads.values_mut() {
            let Some(ThreadAnchor::Html {
                file,
                component,
                source_id_hint,
                orphaned,
                ..
            }) = thread.anchor.as_mut()
            else {
                continue;
            };
            let clean_file = file.trim_start_matches('/').trim_start_matches("pc/");
            let matched = if !clean_file.is_empty() {
                components_by_file.get(clean_file).and_then(|comps| {
                    if component.is_empty() {
                        Some(true)
                    } else {
                        comps.iter().find(|(name, _)| name == component).map(|(_, ids)| {
                            if let Some(hint) = source_id_hint.as_deref() {
                                if !ids.iter().any(|id| id == hint) {
                                    // Clear stale source_id_hint while staying anchored to the surviving component!
                                    *source_id_hint = None;
                                }
                            }
                            true
                        })
                    }
                })
            } else if !component.is_empty() {
                components_by_file.iter().find_map(|(f, comps)| {
                    comps.iter().find(|(name, _)| name == component).map(|_| {
                        *file = f.clone();
                        true
                    })
                })
            } else {
                Some(true)
            };

            let next_orphaned = !matched.unwrap_or(false);
            if *orphaned != next_orphaned {
                *orphaned = next_orphaned;
                changed = true;
            }
        }
        changed
    }
}

fn collect_element_ids(el: &paperclip::ElementNode, out: &mut Vec<String>) {
    if !el.id.is_empty() {
        out.push(el.id.clone());
    }
    for ch in &el.children {
        collect_child_ids(ch, out);
    }
}

fn collect_child_ids(ch: &paperclip::ChildNode, out: &mut Vec<String>) {
    match ch {
        paperclip::ChildNode::Element(el) => collect_element_ids(el, out),
        paperclip::ChildNode::Text { id, .. } => {
            if !id.is_empty() {
                out.push(id.clone());
            }
        }
        paperclip::ChildNode::Slot { id, children, .. }
        | paperclip::ChildNode::Insert { id, children, .. } => {
            if !id.is_empty() {
                out.push(id.clone());
            }
            for c in children {
                collect_child_ids(c, out);
            }
        }
    }
}

impl Session {
    fn active_design(&self) -> Option<&SessionDesign> {
        self.designs
            .iter()
            .find(|d| d.id == self.active_design_id)
            .or_else(|| self.designs.first())
    }

    fn active_design_mut(&mut self) -> Result<&mut SessionDesign, String> {
        let active = self.active_design_id.clone();
        if let Some(idx) = self.designs.iter().position(|d| d.id == active) {
            return Ok(&mut self.designs[idx]);
        }
        self.designs
            .first_mut()
            .ok_or_else(|| "No design loaded in this session.".to_string())
    }

    fn preview_png(&self) -> Option<Vec<u8>> {
        self.workspace.read_bytes("preview.png").map(|b| b.to_vec())
    }

    fn set_preview_png_silent(&mut self, bytes: &[u8]) {
        let _ = self
            .workspace
            .put_derived_blob("preview.png", bytes, Some("image/png"), false);
    }

    fn capture_meta(&self) -> ProjectMetaState {
        let design_states = self
            .designs
            .iter()
            .map(|d| {
                (
                    d.id.clone(),
                    DesignMetaState {
                        params: d.params.clone(),
                        roles: d.roles.clone(),
                        scene: d.scene.clone(),
                        active_trigger: d.active_trigger.clone(),
                    },
                )
            })
            .collect();
        ProjectMetaState {
            engine: self.engine.clone(),
            render_module_id: self.render_module_id.clone(),
            active_design_id: self.active_design_id.clone(),
            last_style_id: self.last_style_id.clone(),
            pc_entries: self.pc_entries.clone(),
            design_states,
        }
    }

    fn apply_meta(&mut self, meta: &ProjectMetaState) {
        self.engine = meta.engine.clone();
        self.render_module_id = meta.render_module_id.clone();
        self.active_design_id = meta.active_design_id.clone();
        self.last_style_id = meta.last_style_id.clone();
        self.pc_entries = meta.pc_entries.clone();
        for d in &mut self.designs {
            if let Some(st) = meta.design_states.get(&d.id) {
                d.params = st.params.clone();
                d.roles = st.roles.clone();
                d.scene = st.scene.clone();
                d.active_trigger = st.active_trigger.clone();
            }
        }
    }

    fn run_reactors(
        &mut self,
        reactors: &WorkspaceReactorRegistry,
        changed_paths: &[String],
        reason: WorkspaceChangeReason,
    ) -> ReactorReport {
        let report = {
            let mut ctx = ReactorContext {
                workspace: &mut self.workspace,
                html_cache: &mut self.html_cache,
                pc_ast_cache: &mut self.pc_ast_cache,
                pc_entries: &mut self.pc_entries,
                mount_index: &mut self.mount_index,
                project_root: self.project_root.as_deref(),
                current_engine: self.engine.as_deref(),
                rev: self.rev,
                reason,
            };
            reactors.react(&mut ctx, changed_paths)
        };
        let mut meta_dirty = false;
        if let Some(ref eng) = report.inferred_engine {
            if self.engine.as_deref() != Some(eng.as_str()) {
                self.engine = Some(eng.clone());
                meta_dirty = true;
            }
        }
        if !report.skin_param_updates.is_empty() {
            if let Ok(d) = self.active_design_mut() {
                for (k, v) in &report.skin_param_updates {
                    d.params.insert(k.clone(), v.clone());
                }
                meta_dirty = true;
            }
        }
        if meta_dirty && reason == WorkspaceChangeReason::Commit {
            let updated_meta = self.capture_meta();
            self.workspace.update_current_meta(updated_meta);
        }
        report
    }

    pub fn snapshot_json(&self) -> Value {
        let designs: Vec<Value> = self
            .designs
            .iter()
            .map(|d| {
                json!({
                    "id": d.id,
                    "name": d.name,
                    "skinHash": d.skin_hash,
                    "triggers": d.triggers,
                })
            })
            .collect();

        let active = self.active_design().map(|d| {
            let slot_data_urls: Map<String, Value> = d
                .slot_assets
                .iter()
                .map(|(k, (mime, bytes))| {
                    (k.clone(), Value::String(format!("data:{mime};base64,{}", B64.encode(bytes))))
                })
                .collect();
            json!({
                "id": d.id,
                "name": d.name,
                "skinHash": d.skin_hash,
                "interface": d.interface,
                "defaultRoles": d.default_roles,
                "params": d.params,
                "roles": d.roles,
                "scene": d.scene,
                "drivers": d.drivers,
                "triggers": d.triggers,
                "activeTrigger": d.active_trigger,
                "slotDataUrls": slot_data_urls,
                "bundleJson": d.bundle_json,
            })
        });

        let style_suggestions = if self.sources.is_empty() {
            None
        } else {
            Some(ingest::suggest_styles_for_sources(&self.sources))
        };
        let conversation_summary: Vec<Value> = self
            .conversations
            .iter()
            .map(|(thread, msgs)| {
                json!({
                    "thread": thread,
                    "count": msgs.len(),
                    "lastAtMs": msgs.last().map(|m| m.at_ms),
                })
            })
            .collect();

        let pc_files = self.workspace.text_map_under("pc/");
        let pc_paths: Vec<String> = pc_files.keys().cloned().collect();
        let active_pc_path = resolve_pc_entry_path(&self.pc_entries, &pc_files, None).ok();
        let code_paths: Vec<String> = self
            .workspace
            .list_prefix("code/")
            .into_iter()
            .filter_map(|(p, _)| p.strip_prefix("code/").map(str::to_string))
            .collect();
        let engine_paths: Vec<String> = self
            .workspace
            .list_prefix("engines/")
            .into_iter()
            .filter_map(|(p, _)| p.strip_prefix("engines/").map(str::to_string))
            .collect();

        json!({
            "sessionId": self.id,
            "title": self.title,
            "engine": self.engine,
            "renderModuleId": self.render_module_id,
            "activePcPath": active_pc_path,
            "rev": self.rev,
            "activeDesignId": self.active_design_id,
            "canUndo": self.workspace.can_undo(),
            "canRedo": self.workspace.can_redo(),
            "historyCursor": self.workspace.history_cursor(),
            "history": self.workspace.history_summaries(),
            "focus": self.focus,
            "awareness": self.awareness.active_list(now_epoch_ms()),
            "staging": self.staging,
            "reconciler": {
                "locks": self.reconciler.active_locks(),
                "leases": self.reconciler.active_leases(),
                "recentTx": self.reconciler.entries().iter().rev().take(20).cloned().collect::<Vec<_>>(),
            },
            "sources": self.sources,
            "pcEntries": self.pc_entries,
            "pcPaths": pc_paths,
            "codePaths": code_paths,
            "enginePaths": engine_paths,
            "docCount": self.workspace.list_all().len(),
            "conversations": conversation_summary,
            "styleSuggestions": style_suggestions,
            "designs": designs,
            "activeDesign": active,
        })
    }
}

fn friendly_style_label(style_id: &str) -> String {
    match style_id {
        "brushwork-painting" => "Painterly Brushwork".to_string(),
        "brushwork-storyboard" => "Brushwork Storyboard".to_string(),
        "brushwork-abstract" => "3D Particle Sculpture".to_string(),
        "html-card" => "HTML / React Card".to_string(),
        "skin-currents" => "Currents Shader Study".to_string(),
        other => other.to_string(),
    }
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "Designing…".to_string();
    }
    if trimmed.chars().count() > max_chars {
        let prefix: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{prefix}…")
    } else {
        trimmed.to_string()
    }
}

fn prompt_mentions_target_style(prompt: &str) -> Option<String> {
    let lower = prompt.to_ascii_lowercase();
    if lower.contains("html")
        || lower.contains("react")
        || lower.contains("story card")
        || lower.contains("web card")
        || lower.contains("ui card")
    {
        return Some("html-card".to_string());
    }
    if lower.contains("currents")
        || lower.contains("wgsl")
        || lower.contains("shader")
        || lower.contains("gpu skin")
    {
        return Some("skin-currents".to_string());
    }
    if lower.contains("particle sculpture")
        || lower.contains("3d sculpture")
        || lower.contains("abstract sculpture")
        || lower.contains("galaxy")
        || lower.contains("nebula")
    {
        return Some("brushwork-abstract".to_string());
    }
    if lower.contains("storyboard") || lower.contains("multi-scene") {
        return Some("brushwork-storyboard".to_string());
    }
    if lower.contains("brushwork")
        || lower.contains("painterly")
        || lower.contains("watercolor")
        || lower.contains("3d buildings")
        || lower.contains("3d diorama")
    {
        return Some("brushwork-painting".to_string());
    }
    None
}

fn prompt_requests_resynthesis(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let explicit = [
        "re-render",
        "rerender",
        "re render",
        "re-synthesize",
        "resynthesize",
        "from scratch",
        "start over",
        "from source",
        "from the source",
        "from my source",
        "from the original",
        "rebuild",
        "regenerate",
        "change direction",
        "new direction",
        "different direction",
        "try a different",
        "switch to",
        "turn this into",
        "convert to",
        "convert this",
    ];
    explicit.iter().any(|kw| lower.contains(kw)) || prompt_mentions_target_style(&lower).is_some()
}

fn is_param_locked(param_key: &str, locked: &[String]) -> bool {
    let bare = param_key.rsplit('.').next().unwrap_or(param_key);
    locked.iter().any(|l| {
        l == param_key || l == bare || l.rsplit('.').next().unwrap_or(l) == bare
    })
}

fn contains_word_or_phrase(lower: &str, needle: &str) -> bool {
    let bytes = lower.as_bytes();
    let nbytes = needle.as_bytes();
    if nbytes.is_empty() || nbytes.len() > bytes.len() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = lower[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let end = abs + nbytes.len();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn prompt_is_pure_dial_tweak(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let dial_words = [
        "slower",
        "faster",
        "speed",
        "bigger dots",
        "smaller dots",
        "dot size",
        "stroke width",
        "pause",
        "freeze",
        "brighter",
        "darker",
        "more glow",
        "less glow",
    ];
    dial_words.iter().any(|w| contains_word_or_phrase(&lower, w))
        && !prompt_requests_illustration_refinement(prompt)
}

fn prompt_requests_illustration_refinement(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let exact_words = [
        "dreamscape",
        "oil painting",
        "storybook",
        "gouache",
        "minimal",
        "dotwork",
        "dress up",
        "keep my",
        "no face",
        "without a face",
        "ghibli",
        "anime",
        "cartoon",
        "realistic",
        "ink",
        "sketch",
        "doodle",
        "stick",
        "style",
        "vibe",
        "mood",
        "paint",
        "draw",
        "reimagine",
        "tree",
        "river",
        "mountain",
        "background",
        "world",
        "character",
        "night",
        "sunset",
        "rain",
    ];
    exact_words.iter().any(|kw| contains_word_or_phrase(&lower, kw))
        || lower.contains("illustrat")
}

fn normalize_engine_path(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_start_matches('/')
        .trim_start_matches("./")
        .trim_start_matches("engines/");
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains('\\') {
        return Err(format!("invalid engine path \"{raw}\""));
    }
    Ok(trimmed.to_string())
}

fn session_engine_registry(
    engine_files: &BTreeMap<String, String>,
) -> paperclip::engine::EngineRegistry {
    let mut reg = dotwork_paperclip::dotwork_engine_registry();
    for (path, content) in engine_files {
        if path.ends_with("schema.json") {
            let _ = reg.register_json_schema(content);
        }
    }
    reg
}

fn slug_stem(title: &str) -> String {
    let s: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "artwork".to_string()
    } else {
        trimmed.to_string()
    }
}

fn load_or_compile_source(path: &Path) -> Result<PackedBundle, String> {
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("dotwork") {
        return PackedBundle::read_file(path).map_err(|e| e.to_string());
    }
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("pc") {
        let graph = paperclip::PcGraph::load_fs(path)?;
        let skin = dotwork_paperclip::lower_skin(&graph, None)?;
        let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let (virtual_skin, remapped) =
            dotwork_paperclip::prepare_virtual_skin_entries(&dir, &skin);
        let skin_json = serde_json::to_vec_pretty(&virtual_skin)
            .map_err(|e| format!("serialize lowered .pc skin: {e}"))?;
        let virtual_skin_path = dir.join(SKIN_FILE);
        let spices = discover_spices(&dir);
        let options = BuildOptions {
            platforms: vec![Platform::Web, Platform::Ios],
            ..BuildOptions::default()
        };
        let read = |p: &Path| {
            if p == virtual_skin_path {
                Ok(skin_json.clone())
            } else {
                let target = remapped.get(p).map(PathBuf::as_path).unwrap_or(p);
                std::fs::read(target).map_err(|e| ExportError::Io {
                    path: target.to_path_buf(),
                    message: e.to_string(),
                })
            }
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &Remix::default(),
            Runners::new(),
        )
        .map_err(|e| e.to_string())?;
        return Ok(packed);
    }
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let spices = discover_spices(&dir);
    let options = BuildOptions {
        platforms: vec![Platform::Web, Platform::Ios],
        ..BuildOptions::default()
    };
    if dir.join(SKIN_FILE).is_file() {
        let read = |p: &Path| {
            std::fs::read(p).map_err(|e| ExportError::Io { path: p.to_path_buf(), message: e.to_string() })
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &Remix::default(),
            Runners::new(),
        )
        .map_err(|e| e.to_string())?;
        Ok(packed)
    } else {
        let (packed, _) = bundle_from_module_dir(&dir, spices.as_deref(), &options, Runners::new())
            .map_err(|e| e.to_string())?;
        Ok(packed)
    }
}

fn discover_spices(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let candidate = dir.join("libs/spices");
        if candidate.is_dir() {
            return Some(candidate);
        }
        let sibling = dir.join("spices");
        if sibling.is_dir() {
            return Some(sibling);
        }
        cur = dir.parent();
    }
    None
}

fn design_from_dotwork_bytes(
    bytes: &[u8],
    fallback_id: Option<&str>,
    fallback_name: Option<&str>,
) -> Result<SessionDesign, String> {
    let packed = PackedBundle::from_bytes(bytes, None, ReadLimits::default())
        .map_err(|e| format!("invalid .dotwork bundle: {e}"))?;
    design_from_packed(packed, fallback_id, fallback_name)
}

fn sweet_from_param(spec: &ParamSpec) -> Option<Vec<Value>> {
    let press = spec.press.as_ref()?;
    match press.policy {
        PressKind::SweetRange => match (press.min, press.max) {
            (Some(lo), Some(hi)) => Some(vec![json!(lo), json!(hi)]),
            _ => None,
        },
        PressKind::SweetPalette => press
            .colors
            .as_ref()
            .map(|c| c.iter().cloned().map(Value::String).collect()),
        PressKind::SweetOptions => press
            .options
            .as_ref()
            .map(|o| o.iter().cloned().map(Value::String).collect()),
        _ => None,
    }
}

fn design_from_packed(
    packed: PackedBundle,
    fallback_id: Option<&str>,
    fallback_name: Option<&str>,
) -> Result<SessionDesign, String> {
    let bundle = &packed.bundle;
    let recipe = bundle
        .skin
        .recipe
        .as_ref()
        .or_else(|| bundle.skin.unknown.get(RECIPE_KEY))
        .and_then(|v| Skin::from_value(v.clone()).ok());
    let name = fallback_name
        .map(str::to_string)
        .or_else(|| recipe.as_ref().map(|s| s.name.clone()))
        .or_else(|| bundle.skin.modules.values().next().map(|m| m.name.clone()))
        .unwrap_or_else(|| "Dotwork Design".to_string());
    let id = fallback_id
        .map(str::to_string)
        .or_else(|| recipe.as_ref().map(|s| s.id.clone()))
        .or_else(|| bundle.skin.modules.keys().next().cloned())
        .unwrap_or_else(|| "design".to_string());

    let doc = &bundle.skin.document;
    let public = &doc.interface;
    let find_param = |node_id: &str, param_id: &str| -> Option<&ParamSpec> {
        let node = doc.nodes.iter().find(|n| n.id == node_id)?;
        let module = bundle.skin.modules.get(&node.module)?;
        module.params.iter().find(|p| p.id == param_id)
    };

    let params_meta: Vec<Value> = public
        .params
        .iter()
        .filter_map(|p| {
            let spec = find_param(&p.target.node, &p.target.param)?;
            Some(json!({
                "id": p.id,
                "label": p.label.as_deref().or(spec.label.as_deref()),
                "group": spec.group,
                "kind": spec.kind.as_str(),
                "default": spec.default,
                "min": spec.min,
                "max": spec.max,
                "step": spec.step,
                "sweet": sweet_from_param(spec),
                "options": spec.options,
                "hidden": spec.hidden,
            }))
        })
        .collect();

    let mut default_roles = BTreeMap::new();
    let roles_meta: Vec<Value> = public
        .roles
        .iter()
        .map(|r| {
            if let Some(hex) = bundle.config.roles.get(&r.role) {
                default_roles.insert(r.role.clone(), hex.clone());
            } else if let Some(first) = r.targets.first() {
                if let Some(hex) = find_param(&first.node, &first.param).and_then(|s| s.default.as_str()) {
                    default_roles.insert(r.role.clone(), hex.to_string());
                }
            }
            json!({ "role": r.role })
        })
        .collect();

    let slots_meta: Vec<Value> = public
        .slots
        .iter()
        .map(|s| json!({ "id": s.id, "label": s.label, "kind": s.kind.as_str() }))
        .collect();
    let cues_meta: Vec<Value> = public
        .cues
        .iter()
        .map(|c| json!({ "id": c.id, "label": c.label }))
        .collect();
    let drivers_meta: Vec<Value> = public
        .drivers
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "kind": d.kind }))
        .collect();
    let scenes_meta: Vec<Value> = doc
        .scenes
        .iter()
        .map(|s| json!({ "id": s.id, "label": s.label }))
        .collect();

    let mut triggers = Vec::new();
    for s in &doc.scenes {
        triggers.push(TriggerInfo {
            id: s.id.clone(),
            label: s.label.clone().unwrap_or_else(|| s.id.clone()),
            kind: "scene".to_string(),
        });
    }
    for c in &public.cues {
        triggers.push(TriggerInfo {
            id: c.id.clone(),
            label: c.label.clone().unwrap_or_else(|| c.id.clone()),
            kind: "cue".to_string(),
        });
    }

    let interface = json!({
        "runtimeClass": bundle.runtime_class.as_str(),
        "skinHash": bundle.skin_hash,
        "params": params_meta,
        "roles": roles_meta,
        "slots": slots_meta,
        "scenes": scenes_meta,
        "drivers": drivers_meta,
        "cues": cues_meta,
    });

    let bundle_json = packed
        .to_json()
        .map_err(|e| format!("serialize playable bundle JSON: {e}"))?;
    let active_trigger = bundle
        .config
        .scene
        .clone()
        .or_else(|| doc.scenes.first().map(|s| s.id.clone()));

    let mut initial_params = Map::new();
    for p in &public.params {
        if let Some(val) = bundle
            .config
            .params
            .get(&p.target.node)
            .and_then(|m| m.get(&p.target.param))
        {
            initial_params.insert(p.id.clone(), val.clone());
        }
    }

    Ok(SessionDesign {
        id,
        name,
        skin_hash: Some(bundle.skin_hash.clone()),
        params: initial_params,
        roles: bundle.config.roles.clone(),
        scene: bundle.config.scene.clone(),
        drivers: BTreeMap::new(),
        slot_assets: BTreeMap::new(),
        triggers,
        active_trigger,
        packed,
        bundle_json,
        interface,
        default_roles,
    })
}

fn collect_ns_tokens(
    prefix: &str,
    namespaces: &[paperclip::NamespaceDecl],
    file_tokens: &mut Map<String, Value>,
    all_tokens: &mut Map<String, Value>,
) {
    for ns in namespaces {
        let next_prefix = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        for tok in &ns.tokens {
            let key = format!("{next_prefix}.{}", tok.name);
            let val = paperclip::expr_to_json_value(&tok.value);
            file_tokens.insert(key.clone(), val.clone());
            all_tokens.insert(key, val);
        }
        collect_ns_tokens(&next_prefix, &ns.namespaces, file_tokens, all_tokens);
    }
}

fn json_value_to_pc_expr(v: &Value) -> paperclip::Expr {
    match v {
        Value::Null => paperclip::Expr::Keyword("none".to_string()),
        Value::Bool(b) => paperclip::Expr::Bool(*b),
        Value::Number(n) => paperclip::Expr::Number(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => {
            if s.starts_with('#') && (s.len() == 4 || s.len() == 7 || s.len() == 9) {
                paperclip::Expr::HexColor(s.clone())
            } else {
                paperclip::Expr::Str(s.clone())
            }
        }
        Value::Array(arr) => {
            paperclip::Expr::List(arr.iter().map(json_value_to_pc_expr).collect())
        }
        Value::Object(map) => paperclip::Expr::Map(
            map.iter()
                .map(|(k, val)| (k.clone(), json_value_to_pc_expr(val)))
                .collect(),
        ),
    }
}

fn parse_conflict_policy(params: &Value) -> ConflictPolicy {
    params
        .get("policy")
        .or_else(|| params.get("conflictPolicy"))
        .and_then(|v| serde_json::from_value::<ConflictPolicy>(v.clone()).ok())
        .unwrap_or(ConflictPolicy::RejectOnConflict)
}

fn finish_reconciled_command(
    store: &SessionStore,
    session_id: &str,
    command: &str,
    origin: &str,
    params: &Value,
    outcome: ReconcileOutcome,
) -> Result<(u64, Value), String> {
    match outcome.status {
        ReconcileStatus::Committed {
            tx,
            merged_over_revs,
        } => {
            store.emit(
                session_id,
                "command_applied",
                outcome.rev,
                json!({
                    "command": command,
                    "origin": origin,
                    "rev": outcome.rev,
                    "params": params,
                    "tx": tx,
                    "mergedOverRevs": merged_over_revs,
                }),
            );
            Ok((outcome.rev, outcome.snapshot))
        }
        ReconcileStatus::Deferred { .. } => Ok((outcome.rev, outcome.snapshot)),
        ReconcileStatus::Blocked { conflicts } => Err(format!(
            "Conflict: {}",
            serde_json::to_string(&conflicts).unwrap_or_else(|_| format!("{conflicts:?}"))
        )),
    }
}

fn apply_design_op_with_inverse(
    d: &mut SessionDesign,
    op: &DesignFieldOp,
) -> Option<DesignFieldOp> {
    match op {
        DesignFieldOp::SetParam { key, value } => {
            let prev = d.params.insert(key.clone(), value.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetParam {
                    key: key.clone(),
                    value: old,
                },
                None => DesignFieldOp::RemoveParam { key: key.clone() },
            })
        }
        DesignFieldOp::RemoveParam { key } => {
            let old = d.params.remove(key)?;
            Some(DesignFieldOp::SetParam {
                key: key.clone(),
                value: old,
            })
        }
        DesignFieldOp::SetRole { key, hex } => {
            let prev = d.roles.insert(key.clone(), hex.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetRole {
                    key: key.clone(),
                    hex: old,
                },
                None => DesignFieldOp::RemoveRole { key: key.clone() },
            })
        }
        DesignFieldOp::RemoveRole { key } => {
            let old = d.roles.remove(key)?;
            Some(DesignFieldOp::SetRole {
                key: key.clone(),
                hex: old,
            })
        }
        DesignFieldOp::SetScene { scene } => {
            let prev = d.scene.replace(scene.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetScene { scene: old },
                None => DesignFieldOp::ClearScene,
            })
        }
        DesignFieldOp::ClearScene => {
            let old = d.scene.take()?;
            Some(DesignFieldOp::SetScene { scene: old })
        }
        DesignFieldOp::SetTrigger { trigger } => {
            let prev = d.active_trigger.replace(trigger.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetTrigger { trigger: old },
                None => DesignFieldOp::ClearTrigger,
            })
        }
        DesignFieldOp::ClearTrigger => {
            let old = d.active_trigger.take()?;
            Some(DesignFieldOp::SetTrigger { trigger: old })
        }
    }
}

fn resolve_pc_entry_path(
    entries: &[PcEntrypoint],
    files: &BTreeMap<String, String>,
    requested: Option<&str>,
) -> Result<String, String> {
    if let Some(req) = requested {
        let clean = req.trim().trim_start_matches('/').trim_start_matches("pc/");
        if files.contains_key(clean) {
            return Ok(clean.to_string());
        }
        return Err(format!("Paperclip entry `{clean}` not found in session."));
    }
    if let Some(ep) = entries
        .iter()
        .find(|e| e.active && e.target != "any" && files.contains_key(&e.path))
        .or_else(|| entries.iter().find(|e| e.target != "any" && files.contains_key(&e.path)))
        .or_else(|| entries.iter().find(|e| files.contains_key(&e.path)))
    {
        return Ok(ep.path.clone());
    }
    files
        .keys()
        .next()
        .cloned()
        .ok_or_else(|| "Session has no `.pc` files.".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintAssetRequest {
    pub name: String,
    pub prompt: String,
    #[serde(default = "default_true_flag")]
    pub match_canvas_style: bool,
    #[serde(default = "default_true_flag")]
    pub cutout: bool,
    #[serde(default)]
    pub max_dots: Option<usize>,
    #[serde(default)]
    pub insert_into_scene: Option<String>,
    #[serde(default)]
    pub at: Option<[f64; 2]>,
    #[serde(default)]
    pub size: Option<f64>,
}

fn default_true_flag() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintAssetResult {
    pub asset_path: String,
    pub painting_key: String,
    pub painting_path: String,
    pub component_name: String,
    pub slug: String,
    pub dot_count: usize,
    pub cutout_applied: bool,
    pub palette: Vec<String>,
    pub inserted_into_scene: Option<String>,
    pub rev: u64,
    #[serde(skip_serializing)]
    pub png_bytes: Vec<u8>,
}

/// Pack a `target dotwork/brushwork` project into a canonical deterministic ZIP `.dotwork` bundle
/// carrying `bundle.json` (with `kind: "brushwork"`, `requiredCapabilities: ["brushwork-js"]`, and
/// public `interface`), `book.json`, optional `poster.png`, and optional `behavior.js`.
pub fn pack_brushwork_dotwork(
    title: &str,
    book_bytes: &[u8],
    poster_png: Option<&[u8]>,
    behavior_js: Option<&str>,
) -> Result<ExportedDotwork, String> {
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, DateTime, ZipWriter};

    let book_val: Value = serde_json::from_slice(book_bytes)
        .map_err(|e| format!("Invalid Brushwork book.json: {e}"))?;

    let resolved_title = book_val
        .get("title")
        .or_else(|| book_val.get("name"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(title)
        .to_string();

    let scenes: Vec<Value> = book_val
        .get("scenes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(index, sc)| {
                    let label = sc
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("Scene {}", index + 1));
                    let id = sc
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            label
                                .to_lowercase()
                                .chars()
                                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                                .collect::<String>()
                                .trim_matches('-')
                                .to_string()
                        });
                    json!({ "id": id, "label": label, "index": index })
                })
                .collect()
        })
        .unwrap_or_default();

    let cues: Vec<Value> = book_val
        .get("cues")
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .map(|(id, spec)| {
                    let label = spec
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or(id.as_str());
                    let scene = spec.get("scene").and_then(Value::as_str);
                    let manner = spec.get("manner").and_then(Value::as_str);
                    json!({ "id": id, "label": label, "scene": scene, "manner": manner })
                })
                .collect()
        })
        .unwrap_or_default();

    let drivers: Vec<Value> = book_val
        .get("drivers")
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .map(|(id, spec)| {
                    let label = spec
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or(id.as_str());
                    json!({
                        "id": id,
                        "label": label,
                        "min": spec.get("min").and_then(Value::as_f64).unwrap_or(0.0),
                        "max": spec.get("max").and_then(Value::as_f64).unwrap_or(1.0),
                        "default": spec.get("default").and_then(Value::as_f64).unwrap_or(0.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let entities: Vec<Value> = book_val
        .get("entities")
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .map(|(id, spec)| {
                    let label = spec
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or(id.as_str());
                    let forms: Vec<String> = spec
                        .get("forms")
                        .and_then(Value::as_object)
                        .map(|fm| fm.keys().cloned().collect())
                        .unwrap_or_default();
                    json!({ "id": id, "label": label, "forms": forms })
                })
                .collect()
        })
        .unwrap_or_default();

    let manifest = json!({
        "format": "dotwork",
        "version": 1,
        "kind": "brushwork",
        "requiredCapabilities": ["brushwork-js"],
        "title": resolved_title,
        "interface": {
            "title": resolved_title,
            "scenes": scenes,
            "cues": cues,
            "drivers": drivers,
            "entities": entities,
        },
        "brushwork": {
            "bookPath": "book.json",
            "hasBehaviorScript": behavior_js.is_some(),
        }
    });
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|e| format!("serialize bundle.json: {e}"))?;

    let mut buf = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut buf);
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default());

        zip.start_file("bundle.json", opts)
            .map_err(|e| format!("zip bundle.json: {e}"))?;
        zip.write_all(&manifest_bytes)
            .map_err(|e| format!("write bundle.json: {e}"))?;

        zip.start_file("book.json", opts)
            .map_err(|e| format!("zip book.json: {e}"))?;
        zip.write_all(book_bytes)
            .map_err(|e| format!("write book.json: {e}"))?;

        if let Some(poster) = poster_png {
            zip.start_file("poster.png", opts)
                .map_err(|e| format!("zip poster.png: {e}"))?;
            zip.write_all(poster)
                .map_err(|e| format!("write poster.png: {e}"))?;
        }
        if let Some(js) = behavior_js {
            zip.start_file("behavior.js", opts)
                .map_err(|e| format!("zip behavior.js: {e}"))?;
            zip.write_all(js.as_bytes())
                .map_err(|e| format!("write behavior.js: {e}"))?;
        }
        zip.finish().map_err(|e| format!("finish brushwork .dotwork zip: {e}"))?;
    }

    let slug: String = resolved_title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let filename = format!("{}.dotwork", if slug.is_empty() { "brushwork" } else { &slug });
    let skin_hash = sha256_hex(book_bytes);
    Ok(ExportedDotwork {
        filename,
        skin_hash,
        bytes: buf,
    })
}

fn find_element_in_doc_by_id<'a>(
    doc: &'a paperclip::Document,
    target_id: &str,
) -> Option<&'a paperclip::ElementNode> {
    fn walk<'a>(el: &'a paperclip::ElementNode, target_id: &str) -> Option<&'a paperclip::ElementNode> {
        if el.id == target_id {
            return Some(el);
        }
        for ch in &el.children {
            match ch {
                paperclip::ChildNode::Element(ce) => {
                    if let Some(hit) = walk(ce, target_id) {
                        return Some(hit);
                    }
                }
                paperclip::ChildNode::Slot { children, .. }
                | paperclip::ChildNode::Insert { children, .. } => {
                    for sub in children {
                        if let paperclip::ChildNode::Element(ce) = sub {
                            if let Some(hit) = walk(ce, target_id) {
                                return Some(hit);
                            }
                        }
                    }
                }
                paperclip::ChildNode::Text { .. } => {}
            }
        }
        None
    }
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(hit) = walk(root, target_id) {
                return Some(hit);
            }
        }
    }
    for frame in &doc.frames {
        if let Some(hit) = walk(frame, target_id) {
            return Some(hit);
        }
    }
    None
}

/// Structurally diff two `PcLayerTree`s before and after an AST mutation (such as `RenameNode`,
/// `OverrideSlot`, or clearing a filled slot) to produce an explicit `old_virt_id -> new_virt_id`
/// remap table so Studio's selection follows edited/materialized/reset nodes deterministically.
fn compute_layer_tree_id_remap(
    old_tree: &paperclip::PcLayerTree,
    new_tree: &paperclip::PcLayerTree,
) -> BTreeMap<String, String> {
    fn remap_subtree_to(
        nodes: &[paperclip::PcLayerNode],
        target_virt_id: &str,
        out: &mut BTreeMap<String, String>,
    ) {
        for node in nodes {
            out.insert(node.virt_id.clone(), target_virt_id.to_string());
            remap_subtree_to(&node.children, target_virt_id, out);
        }
    }

    fn diff_lists(
        old_nodes: &[paperclip::PcLayerNode],
        new_nodes: &[paperclip::PcLayerNode],
        out: &mut BTreeMap<String, String>,
    ) {
        if old_nodes.len() == new_nodes.len() {
            for (o, n) in old_nodes.iter().zip(new_nodes.iter()) {
                if o.kind == n.kind {
                    if o.virt_id != n.virt_id {
                        out.insert(o.virt_id.clone(), n.virt_id.clone());
                    }
                    // When an InstanceSlot transitions from Empty -> Filled, remap the slot
                    // itself to its first materialized child so CoW selection lands on editable content.
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Empty)
                        && n.slot_state == Some(paperclip::SlotState::Filled)
                    {
                        if let Some(first) = n.children.first() {
                            out.insert(o.virt_id.clone(), first.virt_id.clone());
                        }
                    }
                    // When an InstanceSlot transitions Filled -> Fallback/Empty (cleared/reset),
                    // remap any removed caller-inserted descendant back to the owning InstanceSlot!
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Filled)
                        && matches!(
                            n.slot_state,
                            Some(paperclip::SlotState::Fallback | paperclip::SlotState::Empty)
                        )
                    {
                        remap_subtree_to(&o.children, &n.virt_id, out);
                        continue;
                    }
                    // When an InstanceSlot transitions Fallback -> Filled with differing child counts,
                    // pair by index for overlapping children and remap any extras to the slot/first child.
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Fallback)
                        && n.slot_state == Some(paperclip::SlotState::Filled)
                        && o.children.len() != n.children.len()
                    {
                        let paired = o.children.len().min(n.children.len());
                        diff_lists(&o.children[..paired], &n.children[..paired], out);
                        if o.children.len() > paired {
                            let fallback_target = n
                                .children
                                .first()
                                .map(|c| c.virt_id.as_str())
                                .unwrap_or(n.virt_id.as_str());
                            remap_subtree_to(&o.children[paired..], fallback_target, out);
                        }
                        continue;
                    }
                    diff_lists(&o.children, &n.children, out);
                }
            }
        } else {
            // Best-effort matching by unchanged `virt_id` so nested remaps still propagate
            let new_by_id: std::collections::HashMap<&str, &paperclip::PcLayerNode> = new_nodes
                .iter()
                .map(|n| (n.virt_id.as_str(), n))
                .collect();
            for o in old_nodes {
                if let Some(n) = new_by_id.get(o.virt_id.as_str()) {
                    diff_lists(&o.children, &n.children, out);
                }
            }
        }
    }

    let mut remap = BTreeMap::new();
    diff_lists(&old_tree.nodes, &new_tree.nodes, &mut remap);
    remap
}

#[cfg(test)]
mod brushwork_bundle_tests {
    use super::*;
    use std::io::Read as _;

    #[test]
    fn packs_deterministic_brushwork_dotwork_zip_with_interface_and_poster() {
        let book = json!({
            "title": "Finding Light",
            "entities": {
                "butterfly": { "label": "Butterfly", "forms": { "main": {}, "lifting": {} } }
            },
            "scenes": [
                { "name": "Zero" },
                { "name": "Take Care" }
            ],
            "cues": {
                "bloom": { "label": "Bloom", "scene": "Take Care", "manner": "wind" }
            },
            "drivers": {
                "scroll": { "label": "Scroll", "min": 0.0, "max": 1.0, "default": 0.0 }
            }
        });
        let book_bytes = serde_json::to_vec(&book).unwrap();
        let poster = [0x89u8, 0x50, 0x4E, 0x47];
        let exported = pack_brushwork_dotwork(
            "Fallback",
            &book_bytes,
            Some(&poster),
            Some("export default {};"),
        )
        .expect("pack brushwork .dotwork");

        assert_eq!(exported.filename, "finding-light.dotwork");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&exported.bytes))
            .expect("valid zip archive");

        let mut manifest_str = String::new();
        archive
            .by_name("bundle.json")
            .expect("bundle.json")
            .read_to_string(&mut manifest_str)
            .unwrap();
        let manifest: Value = serde_json::from_str(&manifest_str).unwrap();
        assert_eq!(manifest["kind"], "brushwork");
        assert_eq!(manifest["requiredCapabilities"], json!(["brushwork-js"]));
        assert_eq!(manifest["interface"]["scenes"].as_array().unwrap().len(), 2);
        assert_eq!(manifest["interface"]["cues"][0]["id"], "bloom");
        assert_eq!(manifest["interface"]["drivers"][0]["id"], "scroll");
        assert!(archive.by_name("book.json").is_ok());
        assert!(archive.by_name("poster.png").is_ok());
        assert!(archive.by_name("behavior.js").is_ok());
    }

    fn test_session_store() -> Arc<SessionStore> {
        SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        )
    }

    #[test]
    fn stream_abort_leaves_committed_html_cache_untouched() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Stream Purity Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let initial_pc = "target html\npublic component Hero {\n  render div {\n    text \"Original\"\n  }\n}\n";
        let _ = store
            .write_pc_file(&sid, "hero.pc", initial_pc, "designer")
            .expect("seed hero.pc");

        let committed_before = {
            let g = store.sessions.read().unwrap();
            g.get(&sid).unwrap().html_cache.clone()
        };
        assert!(!committed_before.is_empty(), "html_cache must be seeded");

        // Stream several incomplete / partial chunks
        let _ = store
            .stream_pc_chunk(
                &sid,
                "hero.pc",
                "replace",
                "target html\npublic component Hero {\n  render div {\n    text \"Streaming...",
                "agent:claude",
            )
            .expect("stream partial chunk");

        {
            let g = store.sessions.read().unwrap();
            let s = g.get(&sid).unwrap();
            // Committed html_cache MUST remain untouched during ephemeral streaming!
            assert_eq!(s.html_cache, committed_before);
            assert!(s.live_html_cache.is_some());
        }

        // Abort stream -> drops live_html_cache cleanly and leaves committed state identical
        let _ = store
            .stream_pc_chunk(&sid, "hero.pc", "abort", "", "agent:claude")
            .expect("abort stream");

        {
            let g = store.sessions.read().unwrap();
            let s = g.get(&sid).unwrap();
            assert!(s.live_html_cache.is_none());
            assert!(s.streaming_pc_buffers.is_empty());
            assert_eq!(s.html_cache, committed_before);
        }
    }

    #[test]
    fn mixed_engine_compile_with_mounts_and_atomic_child_updates() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Mixed Engine Mount Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let theme_pc = r#"
target any
public variant light
public token accent #22d3ee
token variant light {
  accent: #0ea5e9
}
"#;
        let bg_pc = r#"
target dotwork/brushwork
import "./theme.pc" as theme

public component BgArtwork {
  prop ink = theme.accent { role: "ink" }
  prop density = 1.0 { range: [0.2, 2.0] }
  render Book(name: "BgArtwork", transparent: true) {
    Entity(id: "orb", kind: "disc", color: ink)
    Scene(name: "Base") {
      Hold(entity: "orb", x: 0.5, y: 0.5, r: 0.2)
    }
  }
}
"#;
        let stage_pc = r#"
target html
import "./theme.pc" as theme
import "./bg.pc" as bg

public component Stage {
  render div {
    bg.BgArtwork(ink: theme.accent, density: 1.4)
  }
}
"#;
        store
            .write_pc_file(&sid, "theme.pc", theme_pc, "designer")
            .expect("write theme.pc");
        store
            .write_pc_file(&sid, "bg.pc", bg_pc, "designer")
            .expect("write bg.pc");
        store
            .write_pc_file(&sid, "stage.pc", stage_pc, "designer")
            .expect("write stage.pc");

        // 1. `compile_pc_engine` compiles stage.pc + precompiled child artifact atomically.
        let compiled = store
            .compile_pc_engine(&sid, "stage.pc")
            .expect("compile_pc_engine stage.pc");
        assert_eq!(compiled["targetId"], json!("html"));
        let mounted = compiled["mountedArtifacts"]
            .as_object()
            .expect("mountedArtifacts object");
        let artifact = mounted
            .get("bg.pc::BgArtwork")
            .expect("expected bg.pc::BgArtwork artifact");
        assert_eq!(artifact["targetId"], json!("dotwork/brushwork"));
        assert_eq!(artifact["readOnly"], json!(false));
        assert_eq!(artifact["payload"]["transparent"], json!(true));
        let token_matrix = artifact["tokenMatrix"]
            .as_object()
            .expect("tokenMatrix present");
        assert!(token_matrix.contains_key(""), "base tokens present");
        assert!(
            token_matrix.keys().any(|k| k.ends_with("light")),
            "canonical doc variant key present: {:?}",
            token_matrix.keys().collect::<Vec<_>>()
        );

        // 2. Editing the mounted child `.pc` file refreshes `mounted_artifacts_updated` atomically.
        let bg_pc_v2 = bg_pc.replace("r: 0.2", "r: 0.35");
        let outcome = store
            .write_pc_file(&sid, "bg.pc", &bg_pc_v2, "designer")
            .expect("edit bg.pc");
        assert!(outcome.hot_reloaded);
        assert!(
            outcome.mounted_artifacts_updated.contains_key("bg.pc::BgArtwork"),
            "child edit must emit mounted_artifacts_updated atomically"
        );

        // 3. Streaming a drilled-in child `.pc` edit leaves committed mount_index untouched.
        let committed_hash = {
            let g = store.sessions.read().unwrap();
            g.get(&sid)
                .unwrap()
                .mount_index
                .artifacts
                .get("bg.pc::BgArtwork")
                .unwrap()
                .artifact_key
                .content_hash
                .clone()
        };
        let bg_stream = bg_pc_v2.replace("r: 0.35", "r: 0.5");
        let stream_res = store
            .stream_pc_chunk(&sid, "bg.pc", "replace", &bg_stream, "designer")
            .expect("stream bg.pc");
        assert_eq!(stream_res["applied"], json!(true));
        {
            let g = store.sessions.read().unwrap();
            let after_hash = &g
                .get(&sid)
                .unwrap()
                .mount_index
                .artifacts
                .get("bg.pc::BgArtwork")
                .unwrap()
                .artifact_key
                .content_hash;
            assert_eq!(after_hash, &committed_hash);
        }
        let _ = store
            .stream_pc_chunk(&sid, "bg.pc", "abort", "", "designer")
            .expect("abort bg.pc stream");

        // 4. `pc_interface` surfaces cross-target mountable components separately from inline components,
        //    and `brief_session` exposes `registeredEngines` + `mountableComponents` for AI discovery!
        let iface = store
            .pc_interface(&sid, Some("stage.pc"))
            .expect("pc_interface stage.pc");
        assert!(
            iface.mountable_components.iter().any(|c| c.name == "BgArtwork"),
            "expected BgArtwork in mountable_components: {:?}",
            iface.mountable_components.iter().map(|c| &c.name).collect::<Vec<_>>()
        );
        {
            let mut g = store.sessions.write().unwrap();
            if let Some(s) = g.get_mut(&sid) {
                for ep in &mut s.pc_entries {
                    ep.active = ep.path == "stage.pc";
                }
            }
        }
        let (brief, _) = store
            .brief_session(&sid, None, None)
            .expect("brief_session");
        let engines = brief["registeredEngines"]
            .as_array()
            .expect("registeredEngines array");
        assert!(engines.iter().any(|e| e["targetId"] == "html" && e["supportsChildMounts"] == true));
        assert!(engines.iter().any(|e| e["targetId"] == "dotwork/brushwork" && e["mountable"] == true));
        let brief_mounts = brief["mountableComponents"]
            .as_array()
            .expect("mountableComponents array");
        assert!(brief_mounts.iter().any(|c| c["name"] == "BgArtwork"));
    }

    #[test]
    fn graph_refactor_updates_multiple_files_and_supports_atomic_per_actor_undo() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Graph Refactor Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let tok_pc = "public token accent = #38bdf8\n";
        let ui_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Card {\n  render article {\n    style {\n      color: var(t.accent)\n    }\n    slot body\n  }\n}\n";
        let page_pc = "target html\nimport \"./ui.pc\" as ui\npublic component Page {\n  render main {\n    ui.Card {\n      insert body {\n        span {\n          text \"Hi\"\n        }\n      }\n    }\n  }\n}\n";

        store.write_pc_file(&sid, "tokens.pc", tok_pc, "designer").unwrap();
        store.write_pc_file(&sid, "ui.pc", ui_pc, "designer").unwrap();
        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

        // Rename Card -> PanelCard atomically across ui.pc and page.pc via SessionReconciler
        let actor = Actor::from_origin("human:craig");
        let res = store
            .apply_pc_graph_op(
                &sid,
                paperclip::GraphMutationOp::RenameComponent {
                    file: "ui.pc".into(),
                    old_name: "Card".into(),
                    new_name: "PanelCard".into(),
                },
                actor.clone(),
                None,
                ConflictPolicy::LastWriteWins,
            )
            .expect("apply graph refactor");
        assert_eq!(res["ok"], json!(true));
        let page_after = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(page_after.contains("ui.PanelCard"), "page.pc updated:\n{page_after}");

        // Single per-actor Undo reverts BOTH ui.pc AND page.pc atomically!
        store.undo_actor(&sid, actor).expect("atomic multi-file undo");
        let page_undone = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        let ui_undone = store.read_pc_file(&sid, "ui.pc").unwrap().unwrap();
        assert!(page_undone.contains("ui.Card"), "page.pc undone:\n{page_undone}");
        assert!(ui_undone.contains("component Card"), "ui.pc undone:\n{ui_undone}");
    }

    #[test]
    fn raw_pc_write_emits_refactor_suggestions_and_suppresses_external_self_echo() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Raw Diff Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let ui_v1 = "target html\npublic component Card {\n  render article {\n    text \"V1\"\n  }\n}\n";
        let ui_v2 = "target html\npublic component PanelCard {\n  render article {\n    text \"V1\"\n  }\n}\n";
        let page_pc = "target html\nimport \"./ui.pc\" as ui\npublic component Page {\n  render main {\n    ui.Card\n  }\n}\n";

        store.write_pc_file(&sid, "ui.pc", ui_v1, "designer").unwrap();
        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

        // Self-echo ingest returns Ok(None) (zero churn!)
        let echo = store.ingest_external_pc_change(&sid, "ui.pc", ui_v1).unwrap();
        assert!(echo.is_none(), "identical disk bytes must be suppressed as self-echo");

        // External raw rename emits non-empty refactor_suggestions without silently mutating page.pc!
        let ingested = store
            .ingest_external_pc_change(&sid, "ui.pc", ui_v2)
            .unwrap()
            .expect("changed disk bytes should ingest");
        assert!(
            !ingested.refactor_suggestions.is_empty(),
            "expected refactor suggestions for Card -> PanelCard"
        );
        // page.pc was NOT silently mutated mid-typing
        let page_still = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(page_still.contains("ui.Card"));
    }

    #[test]
    fn pc_inspect_and_override_slot_with_fallback_remaps_and_resets_cleanly() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Inspect CoW Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let tok_pc = "target html\npublic token accent #4f46e5\n";
        let ui_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Card {\n  prop label = \"Fallback\"\n  render div cardRoot {\n    style {\n      color: var(t.accent)\n    }\n    slot body {\n      span fallbackSpan {\n        style { color: var(t.accent) }\n        text label\n      }\n    }\n  }\n}\n";
        let page_pc = "target html\nimport \"./tokens.pc\" as theme\nimport \"./ui.pc\" as ui\npublic component Page {\n  render main host {\n    ui.Card hero(label: \"Live Title\") {\n      style { padding: 8px }\n    }\n  }\n}\n";

        store.write_pc_file(&sid, "tokens.pc", tok_pc, "designer").unwrap();
        store.write_pc_file(&sid, "ui.pc", ui_pc, "designer").unwrap();
        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

        let tree = store.pc_layer_tree(&sid, Some("page.pc")).expect("layer tree");
        let page_node = &tree.nodes[0];
        let hero_inst = &page_node.children[0];
        let body_slot = &hero_inst.children[0];
        let fb_span = &body_slot.children[0];
        let fb_text = &fb_span.children[0];

        // 1. Inspect instance: inherited root style is tagged InheritedComponentStyle; local style is BaseStyle
        let inst_insp = store
            .pc_inspect_node(&sid, Some("page.pc"), &hero_inst.virt_id, &[])
            .expect("inspect instance");
        assert!(matches!(
            inst_insp.styles["color"].origin,
            paperclip::PropertyOrigin::InheritedComponentStyle { ref component, .. } if component == "Card"
        ));
        assert!(matches!(
            inst_insp.styles["padding"].origin,
            paperclip::PropertyOrigin::BaseStyle { .. }
        ));

        // 2. Inspect fallback text: read-only, fallback preview, prop substituted to "Live Title"
        let fb_insp = store
            .pc_inspect_node(&sid, Some("page.pc"), &fb_text.virt_id, &[])
            .expect("inspect fallback text");
        assert!(fb_insp.is_read_only);
        assert!(fb_insp.is_fallback_preview);
        assert_eq!(fb_insp.text.as_ref().unwrap().value, json!("Live Title"));
        let sinfo = fb_insp.slot_info.as_ref().unwrap();
        assert!(sinfo.can_override_in_instance);

        // 3. Copy-on-Write materialize fallback into caller file + check id_remap follows the selected fallback text!
        let (_rev, _outcome, id_remap) = store
            .pc_override_slot_with_fallback(
                &sid,
                Some("page.pc"),
                &sinfo.owner_instance_source_id,
                &sinfo.slot_name,
                "designer",
            )
            .expect("override slot with fallback");
        let page_after = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(page_after.contains("insert body"), "page.pc:\n{page_after}");
        assert!(page_after.contains("\"Live Title\""), "prop substituted:\n{page_after}");
        assert!(page_after.contains("var(theme.accent)"), "token alias rewritten:\n{page_after}");

        let new_text_virt = id_remap
            .get(&fb_text.virt_id)
            .expect("fallback text virt_id remapped to editable caller text");
        let edited_insp = store
            .pc_inspect_node(&sid, Some("page.pc"), new_text_virt, &[])
            .expect("inspect remapped text");
        assert!(!edited_insp.is_read_only);
        assert!(!edited_insp.is_fallback_preview);
        assert_eq!(edited_insp.text.as_ref().unwrap().value, json!("Live Title"));

        // 4. Reset slot (delete explicit insert): verify id_remap sends the removed child back to the InstanceSlot!
        let tree_filled = store.pc_layer_tree(&sid, Some("page.pc")).unwrap();
        let filled_slot = &tree_filled.nodes[0].children[0].children[0];
        let insert_id = filled_slot.source_id.clone().expect("explicit insert id");
        store
            .mutate_pc_file(
                &sid,
                "page.pc",
                &[paperclip::MutationOp::DeleteNode { node_id: insert_id }],
                "designer",
                Some("Reset body slot"),
            )
            .expect("reset slot");
        let tree_reset = store.pc_layer_tree(&sid, Some("page.pc")).unwrap();
        let reset_remap = compute_layer_tree_id_remap(&tree_filled, &tree_reset);
        assert_eq!(
            reset_remap.get(new_text_virt).map(String::as_str),
            Some(filled_slot.virt_id.as_str()),
            "resetting slot must remap deleted child back to owning InstanceSlot"
        );
    }

    #[test]
    fn pc_interface_scans_all_workspace_components_filtered_by_target_and_auto_imports() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Global Component Catalog Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open session");

        let page_pc = "target html\npublic component Page {\n  render main host {\n    text \"Hi\"\n  }\n}\n";
        let kit_pc = "target html\npublic component Pill {\n  render span pillRoot {\n    text \"Pill\"\n  }\n}\n";
        let bw_pc = "target dotwork/brushwork\npublic component Spark {\n  render Entity sparkRoot\n}\n";

        store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();
        store.write_pc_file(&sid, "kit.pc", kit_pc, "designer").unwrap();
        store.write_pc_file(&sid, "spark.pc", bw_pc, "designer").unwrap();

        let iface = store.pc_interface(&sid, Some("page.pc")).expect("pc_interface");
        let names: Vec<&str> = iface.components.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Page"), "local component present: {names:?}");
        assert!(names.contains(&"Pill"), "unimported compatible HTML component present: {names:?}");
        assert!(!names.contains(&"Spark"), "incompatible brushwork component filtered out: {names:?}");

        let pill = iface.components.iter().find(|c| c.name == "Pill").unwrap();
        assert_eq!(pill.import_alias, None);
        assert_eq!(pill.suggested_import_path.as_deref(), Some("./kit.pc"));
        assert_eq!(pill.suggested_import_alias.as_deref(), Some("kit"));

        let page_root_id = iface
            .components
            .iter()
            .find(|c| c.name == "Page")
            .and_then(|c| c.root_source_id.clone())
            .expect("Page root id");

        store
            .mutate_pc_file(
                &sid,
                "page.pc",
                &[
                    paperclip::MutationOp::EnsureImport {
                        path: pill.suggested_import_path.clone().unwrap(),
                        namespace: pill.suggested_import_alias.clone().unwrap(),
                    },
                    paperclip::MutationOp::InsertChildElement {
                        parent_id: page_root_id,
                        index: None,
                        element: Box::new(paperclip::ElementNode {
                            id: "drop-pill".to_string(),
                            namespace: pill.suggested_import_alias.clone(),
                            tag: "Pill".to_string(),
                            name: None,
                            extends: None,
                            args: Vec::new(),
                            styles: Vec::new(),
                            overrides: Vec::new(),
                            children: Vec::new(),
                            doc: None,
                            span: paperclip::Span::default(),
                        }),
                    },
                ],
                "designer",
                Some("Insert Pill"),
            )
            .expect("atomic auto-import insert");

        let updated = store.read_pc_file(&sid, "page.pc").unwrap().unwrap();
        assert!(updated.contains("import \"./kit.pc\" as kit"), "{updated}");
        assert!(updated.contains("kit.Pill"), "{updated}");

        // After insertion, pc_interface reports `import_alias: Some("kit")` (no duplicate import!)
        let refreshed = store.pc_interface(&sid, Some("page.pc")).expect("refreshed interface");
        let refreshed_pill = refreshed.components.iter().find(|c| c.name == "Pill").unwrap();
        assert_eq!(refreshed_pill.import_alias.as_deref(), Some("kit"));
    }

    #[test]
    fn compile_pc_target_emits_react_swiftui_compose_and_tokens_from_live_session() {
        let store = test_session_store();
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Compile Target Test".to_string()),
                engine: Some("html".to_string()),
                ..OpenSessionInput::default()
            })
            .expect("open html session");

        store
            .write_pc_file(
                &sid,
                "tokens.pc",
                "public token accent = #52ffd8\npublic token space04 = 16px\n",
                "test",
            )
            .unwrap();
        store
            .write_pc_file(
                &sid,
                "badge.pc",
                r#"
target html
import "./tokens.pc" as theme

public type Border = { width: length, color: color }

public component StatusBadge {
  prop label: string = "Live"
  prop border?: Border
  variant hasBorder trigger { border }
  render div root {
    style { padding: theme.space04; color: theme.accent }
    style variant hasBorder { borderWidth: border.width; borderColor: border.color }
    span textNode { text label }
  }
}
"#,
                "test",
            )
            .unwrap();

        let react = store
            .compile_pc_target(&sid, Some("badge.pc"), "react", None)
            .expect("compile react");
        assert_eq!(react["target"], json!("react"));
        assert_eq!(react["files"].as_array().unwrap().len(), 3);
        assert!(react["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("export type Border"));

        let swift = store
            .compile_pc_target(&sid, Some("badge.pc"), "swiftui", None)
            .expect("compile swiftui");
        assert_eq!(swift["target"], json!("swiftui"));
        assert_eq!(swift["files"][0]["filename"], json!("Badge.swift"));
        assert!(swift["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("public struct StatusBadge: View"));

        let compose = store
            .compile_pc_target(&sid, Some("badge.pc"), "compose", Some("com.dotwork.live"))
            .expect("compile compose");
        assert_eq!(compose["target"], json!("compose"));
        assert_eq!(compose["files"][0]["filename"], json!("Badge.kt"));
        assert!(compose["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("package com.dotwork.live\n"));

        let toks = store
            .compile_pc_target(&sid, Some("tokens.pc"), "tokens:swift", None)
            .expect("compile tokens:swift");
        assert_eq!(toks["target"], json!("tokens:swift"));
        assert!(toks["files"][0]["code"]
            .as_str()
            .unwrap()
            .contains("accent"));
    }
}
