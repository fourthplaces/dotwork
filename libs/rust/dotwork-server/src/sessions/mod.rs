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
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};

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

use crate::channel::{
    AvatarStore, BlobStore, ChannelGrant, ChannelGrantRegistry, ChannelSecurityConfig, Principal,
    RateLimiter, SessionRoster, SurfaceFeatures,
};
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
    enforce_locks, now_epoch_ms, shared_live_bridge, ActivityStatus, CaptureOutput, CapturePlan,
    FrameRenderer, LiveStudioBridge, ParticipantActivity, ParticipantKind, ParticipantPresence,
    SessionObservation, StagingSet, StudioFocus, VariationProposal,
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


mod brushwork_transforms;
mod channel_ops;
mod commit_pipeline;
mod coordination;
mod designer;
pub use dotwork_workspace_store::resolve_physical_dest_lock_dir;
mod exploration;
mod export;
mod helpers;
pub(crate) mod history;
mod disk_sync;
mod live_draft;
mod open;
mod snapshot;
mod types;
pub use live_draft::DraftCompileError;
pub use snapshot::*;
pub use types::*;
mod pc_live;
mod presence;
mod room_commands;
mod shotgun;
mod sources;
mod tx_commit;
mod ui_slices;

pub use shotgun::{
    ChatRunSettings, ShotgunBlueprint, ShotgunContract, ShotgunMode, ShotgunOutcome,
    ShotgunRequest, ShotgunSliceOutcome, ShotgunSlicePlan, VariationAxis,
};
pub use ui_slices::{UiSliceCommitResult, UpsertUiSlicesOutcome, UpsertUiSlicesRequest};
#[cfg(test)]
mod tests;

pub use channel_ops::{ChannelBatchOutcome, DiskIngestOutcome};
pub use export::pack_brushwork_dotwork;
pub use live_draft::{LiveDraftStrategyInput, LivePinTarget, LIVE_BAR_DEFAULT_REF};
use coordination::{finish_reconciled_command, parse_conflict_policy};
use helpers::*;
use pc_live::compute_layer_tree_id_remap;


pub(super) type SessionReadGuard =
    parking_lot::ArcRwLockReadGuard<parking_lot::RawRwLock, Session>;
pub(super) type SessionWriteGuard =
    parking_lot::ArcRwLockWriteGuard<parking_lot::RawRwLock, Session>;

/// Two-level per-session lock table: the outer `map` lock is held ONLY for O(1) `Arc` lookup,
/// insert, or removal and NEVER across compilation, disk persistence, or workspace reactors.
/// Slow operations on Session A therefore never block unrelated Session B.
struct SessionTable {
    map: RwLock<HashMap<String, Arc<RwLock<Session>>>>,
    /// M28 (`P0-06`): In-flight session IDs reserved atomically before opening so neither
    /// automatic `sess-N` allocation nor concurrent explicit opens can ever clobber an active
    /// session! Lock order is ALWAYS `map` then `reserved`.
    reserved: Mutex<std::collections::HashSet<String>>,
}

/// RAII reservation guard for a session ID being opened; releases the reservation automatically
/// if `open_session` returns early with an error.
struct SessionIdReservation<'a> {
    table: &'a SessionTable,
    id: String,
    committed: bool,
}

impl<'a> SessionIdReservation<'a> {
    fn id(&self) -> &str {
        &self.id
    }

    fn commit(mut self, session: Session) -> String {
        self.table.commit_reserved(self.id.clone(), session);
        self.committed = true;
        self.id.clone()
    }
}

impl Drop for SessionIdReservation<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.table.release_reservation(&self.id);
        }
    }
}

impl SessionTable {
    fn new() -> Self {
        Self {
            map: RwLock::new(HashMap::new()),
            reserved: Mutex::new(std::collections::HashSet::new()),
        }
    }

    fn get_arc(&self, id: &str) -> Option<Arc<RwLock<Session>>> {
        self.map.read().get(id).cloned()
    }

    /// Atomically reserve an explicit session ID. Returns `Ok(None)` if the session already exists
    /// in `map` (so the caller can return its existing snapshot), `Err(...)` if another concurrent
    /// `open_session` already reserved the same ID, or `Ok(Some(reservation))` on success.
    fn reserve_explicit<'a>(&'a self, id: &str) -> Result<Option<SessionIdReservation<'a>>, String> {
        let map = self.map.read();
        if map.contains_key(id) {
            return Ok(None);
        }
        let mut reserved = self.reserved.lock();
        if !reserved.insert(id.to_string()) {
            return Err(format!(
                "Session id \"{id}\" is already being opened concurrently."
            ));
        }
        Ok(Some(SessionIdReservation {
            table: self,
            id: id.to_string(),
            committed: false,
        }))
    }

    /// Atomically reserve the next unused automatic `sess-N` ID, skipping any active or reserved IDs.
    fn reserve_auto<'a>(&'a self, next_id: &AtomicU64) -> SessionIdReservation<'a> {
        let map = self.map.read();
        let mut reserved = self.reserved.lock();
        loop {
            let candidate = format!("sess-{}", next_id.fetch_add(1, Ordering::Relaxed));
            if !map.contains_key(&candidate) && reserved.insert(candidate.clone()) {
                return SessionIdReservation {
                    table: self,
                    id: candidate,
                    committed: false,
                };
            }
        }
    }

    fn commit_reserved(&self, id: String, session: Session) {
        let mut map = self.map.write();
        let mut reserved = self.reserved.lock();
        reserved.remove(&id);
        map.insert(id, Arc::new(RwLock::new(session)));
    }

    fn release_reservation(&self, id: &str) {
        self.reserved.lock().remove(id);
    }

    #[allow(dead_code)]
    fn insert(&self, id: String, session: Session) {
        self.map
            .write()
            .insert(id, Arc::new(RwLock::new(session)));
    }

    fn remove(&self, id: &str) -> Option<Arc<RwLock<Session>>> {
        self.map.write().remove(id)
    }

    fn contains_key(&self, id: &str) -> bool {
        self.map.read().contains_key(id)
    }

    fn keys_set(&self) -> std::collections::HashSet<String> {
        self.map.read().keys().cloned().collect()
    }

    fn all_arcs(&self) -> Vec<Arc<RwLock<Session>>> {
        self.map.read().values().cloned().collect()
    }

    fn all_entries(&self) -> Vec<(String, Arc<RwLock<Session>>)> {
        self.map
            .read()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

pub struct SessionStore {
    authority_instance_id: String,
    self_weak: std::sync::Weak<SessionStore>,
    sessions: SessionTable,
    next_id: AtomicU64,
    next_incarnation: AtomicU64,
    next_seq: AtomicU64,
    events: broadcast::Sender<SessionEvent>,
    volatile_events: broadcast::Sender<SessionEvent>,
    designer: Arc<dyn DesignerProvider>,
    vision: Arc<dyn VisionProvider>,
    synthesizers: Arc<crate::synthesis::SynthesisRegistry>,
    exploration: Arc<crate::exploration::ExplorationService>,
    reactors: Arc<WorkspaceReactorRegistry>,
    live_bridge: Arc<LiveStudioBridge>,
    fallback_renderer: Option<Arc<dyn FrameRenderer>>,
    cdp_pool: Arc<crate::cdp_pool::ChromeCdpPool>,
    active_exports: Mutex<HashMap<String, (String, ExportFormat)>>,
    active_turns: Mutex<HashMap<String, ActiveTurnHandle>>,
    active_shotguns: Mutex<HashMap<String, ActiveShotgunRun>>,
    feedback: Arc<crate::feedback::FeedbackStore>,
    live_host: live_view::Host,
    grpc_enabled: bool,
    allowed_roots: RwLock<Option<Vec<PathBuf>>>,
    auto_trust: std::sync::atomic::AtomicBool,
    http_base: RwLock<Option<String>>,
    server_mode: RwLock<String>,
    studio_ui_dir: RwLock<Option<PathBuf>>,
    mcp_clients: Mutex<HashMap<String, String>>,
    /// Maps server-issued private `mcp-session-id` transport tokens -> public actor slugs (`actor-N`)
    /// so public awareness/Room/FieldLock identifiers can NEVER be replayed as bearer session IDs (P0-6).
    mcp_issued_sessions: Mutex<HashMap<String, String>>,
    next_mcp_actor_id: AtomicU64,
    mcp_channel_sessions: Mutex<HashMap<(String, String), String>>,
    surface_host_bindings: Mutex<HashMap<String, String>>,
    managed_web_stages: Mutex<HashMap<PathBuf, std::sync::Weak<dotwork_env::ManagedWebStage>>>,
    /// Per-project single-flight locks so concurrent `open_session` callers share one spawned stage.
    spawning_web_stages: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    avatars: Arc<AvatarStore>,
    blobs: Arc<BlobStore>,
    grants: Arc<ChannelGrantRegistry>,
    security: RwLock<ChannelSecurityConfig>,
    rate_limiter: Mutex<RateLimiter>,
    stall_breaker: Mutex<dotwork_mcp_schema::StallBreaker>,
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
        let (events, _) = broadcast::channel(1024);
        let (volatile_events, _) = broadcast::channel(256);
        let authority_instance_id = {
            static AUTH_SEQ: AtomicU64 = AtomicU64::new(1);
            let n = AUTH_SEQ.fetch_add(1, Ordering::Relaxed);
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!("auth-{}-{ts}-{n}", std::process::id())
        };
        Arc::new_cyclic(|weak| Self {
            authority_instance_id,
            self_weak: weak.clone(),
            sessions: SessionTable::new(),
            next_id: AtomicU64::new(1),
            next_incarnation: AtomicU64::new(1),
            next_seq: AtomicU64::new(1),
            events,
            volatile_events,
            designer,
            vision,
            synthesizers: Arc::new(crate::synthesis::SynthesisRegistry::with_builtins()),
            exploration: {
                let registry = Arc::new(crate::exploration::CreativeEngineRegistry::new());
                crate::exploration::register_default_creative_engines(&registry);
                Arc::new(crate::exploration::ExplorationService::new(registry))
            },
            reactors: Arc::new(WorkspaceReactorRegistry::with_builtins()),
            live_bridge: shared_live_bridge(),
            fallback_renderer,
            cdp_pool: crate::cdp_pool::ChromeCdpPool::new(),
            active_exports: Mutex::new(HashMap::new()),
            active_turns: Mutex::new(HashMap::new()),
            active_shotguns: Mutex::new(HashMap::new()),
            feedback: Arc::new(crate::feedback::FeedbackStore::from_env()),
            live_host: crate::live_views::build_live_host(),
            grpc_enabled,
            allowed_roots: RwLock::new(None),
            auto_trust: std::sync::atomic::AtomicBool::new(false),
            http_base: RwLock::new(None),
            server_mode: RwLock::new("standalone".to_string()),
            studio_ui_dir: RwLock::new(None),
            mcp_clients: Mutex::new(HashMap::new()),
            mcp_issued_sessions: Mutex::new(HashMap::new()),
            next_mcp_actor_id: AtomicU64::new(1),
            mcp_channel_sessions: Mutex::new(HashMap::new()),
            surface_host_bindings: Mutex::new(HashMap::new()),
            managed_web_stages: Mutex::new(HashMap::new()),
            spawning_web_stages: Mutex::new(HashMap::new()),
            avatars: Arc::new(AvatarStore::new()),
            blobs: Arc::new(BlobStore::new()),
            grants: Arc::new(ChannelGrantRegistry::new()),
            security: RwLock::new(ChannelSecurityConfig::default()),
            rate_limiter: Mutex::new(RateLimiter::default()),
            stall_breaker: Mutex::new(dotwork_mcp_schema::StallBreaker::default()),
        })
    }

    pub fn record_verify_failure(&self, scope_key: &str, diagnostic_sig: &str) -> Option<String> {
        self.stall_breaker
            .lock()
            .record_failure(scope_key, diagnostic_sig)
    }

    pub fn record_verify_success(&self, scope_key: &str) {
        self.stall_breaker.lock().record_success(scope_key);
    }

    /// Returns the shared warm persistent headless Chrome CDP pool for visual verification.
    pub fn cdp_pool(&self) -> &Arc<crate::cdp_pool::ChromeCdpPool> {
        &self.cdp_pool
    }

    /// Compact `_meta.inbox` summary for MCP responses whenever a session has open Room threads
    /// whose latest human message has not yet received an agent reply.
    pub fn unread_room_inbox_summary(&self, session_id: &str) -> Option<Value> {
        let s = self.try_read_session(session_id)?;
        let roster = s.roster.read();
        let open_threads = s.room.project_threads_with_roster(
            Some(ThreadStatus::Open),
            &s.reconciler.active_leases(),
            Some(&*roster),
            now_epoch_ms(),
        );
        drop(roster);
        let mut unread_count = 0usize;
        let mut latest_msg: Option<RoomMessage> = None;
        for th in &open_threads {
            let msgs = s.room.messages_for(Some(&th.id));
            if let Some(last) = msgs
                .iter()
                .rev()
                .find(|m| matches!(m.kind, crate::room::RoomEntryKind::Message))
            {
                if matches!(last.actor.kind, ParticipantKind::Human) {
                    unread_count += 1;
                    if latest_msg.as_ref().is_none_or(|prev| last.at_ms >= prev.at_ms) {
                        latest_msg = Some((*last).clone());
                    }
                }
            }
        }
        let latest = latest_msg?;
        let preview: String = latest.text.trim().chars().take(160).collect();
        Some(json!({
            "unreadThreads": unread_count,
            "latestThreadId": latest.thread_id,
            "latestMessageId": latest.id,
            "latestPrompt": preview,
        }))
    }

    pub fn grants(&self) -> &Arc<ChannelGrantRegistry> {
        &self.grants
    }

    pub fn blobs(&self) -> &Arc<BlobStore> {
        &self.blobs
    }

    pub fn issue_channel_grant(
        &self,
        workspace_id: &str,
        principal: Principal,
        ttl_ms: Option<u64>,
    ) -> Result<ChannelGrant, String> {
        let incarnation = self
            .try_read_session(workspace_id)
            .map(|s| s.incarnation)
            .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
        Ok(self.grants.issue(
            workspace_id,
            incarnation,
            principal,
            ttl_ms.unwrap_or(crate::channel::DEFAULT_GRANT_TTL_MS),
            now_epoch_ms(),
        ))
    }

    pub fn resolve_channel_grant(&self, workspace_id: &str, token: &str) -> Option<Principal> {
        let incarnation = self.try_read_session(workspace_id)?.incarnation;
        self.grants
            .resolve(workspace_id, incarnation, token, now_epoch_ms())
    }

    pub fn avatars(&self) -> &Arc<AvatarStore> {
        &self.avatars
    }

    /// Return the workspace's backing directory (`.dotproj` dir) if present on disk and inside
    /// `allowed_roots`, for blob persistence.
    pub fn workspace_source_dir(&self, workspace_id: &str) -> Option<PathBuf> {
        let dir = self
            .try_read_session(workspace_id)
            .and_then(|s| s.source_path.clone())
            .filter(|p| p.is_dir())?;
        self.check_path_allowed(&dir).ok()?;
        Some(dir)
    }

    pub fn security_config(&self) -> ChannelSecurityConfig {
        self.security.read().clone()
    }

    pub fn set_security_config(&self, cfg: ChannelSecurityConfig) {
        *self.security.write() = cfg;
    }

    /// Configure workspace access roots enforced when opening sessions by filesystem path.
    pub fn set_allowed_roots(&self, roots: Vec<PathBuf>) {
        let mut guard = self.allowed_roots.write();
        *guard = if roots.is_empty() { None } else { Some(roots) };
    }

    /// Configure non-interactive trust/install approval (`--yes` / `-y`) for managed surfaces.
    pub fn set_auto_trust(&self, yes: bool) {
        self.auto_trust.store(yes, Ordering::Relaxed);
    }

    /// Configured workspace access roots (empty if unrestricted, e.g. native desktop file picker).
    pub fn allowed_roots(&self) -> Vec<PathBuf> {
        self.allowed_roots
            .read()
            .clone()
            .unwrap_or_default()
    }

    /// Record the server's bound loopback HTTP base URL (e.g. `http://127.0.0.1:8651`).
    pub fn set_http_base(&self, base: impl Into<String>) {
        let clean = base.into().trim_end_matches('/').to_string();
        let mut guard = self.http_base.write();
        *guard = if clean.is_empty() { None } else { Some(clean) };
    }

    /// Bound HTTP base URL, if known.
    pub fn http_base(&self) -> Option<String> {
        self.http_base.read().clone()
    }

    /// Record server mode (`"standalone"` or `"embedded"`).
    pub fn set_server_mode(&self, mode: impl Into<String>) {
        let mut guard = self.server_mode.write();
        *guard = mode.into();
    }

    /// Server mode (`"standalone"` or `"embedded"`).
    pub fn server_mode(&self) -> String {
        self.server_mode.read().clone()
    }

    /// Override the built Studio UI directory served at `/studio`.
    pub fn set_studio_ui_dir(&self, dir: Option<PathBuf>) {
        let mut guard = self.studio_ui_dir.write();
        *guard = dir;
    }

    /// Resolve the built Studio UI directory served at `/studio`.
    pub fn studio_ui_dir(&self) -> Option<PathBuf> {
        self.studio_ui_dir
            .read()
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

    /// Register a server-issued Streamable HTTP MCP private session token (and optional
    /// `clientInfo.name`), returning its distinct public actor slug (`actor-N`).
    ///
    /// Keeping the private `mcp-session-id` header separate from the public actor slug prevents
    /// any observer of `awareness`, `FieldLock`, Room messages, or history events from replaying
    /// a public actor identifier as a valid `mcp-session-id` credential (P0-6).
    pub fn register_mcp_session(&self, mcp_session_id: String, client_name: Option<String>) -> String {
        const MAX_MCP_CLIENTS: usize = 1024;
        let public_actor_slug = {
            let mut issued = self.mcp_issued_sessions.lock();
            if let Some(existing) = issued.get(&mcp_session_id) {
                existing.clone()
            } else {
                if issued.len() >= MAX_MCP_CLIENTS {
                    if let Some(evict_key) = issued.keys().next().cloned() {
                        issued.remove(&evict_key);
                        self.mcp_clients.lock().remove(&evict_key);
                    }
                }
                let slug = format!("actor-{}", self.next_mcp_actor_id.fetch_add(1, Ordering::Relaxed));
                issued.insert(mcp_session_id.clone(), slug.clone());
                slug
            }
        };
        if let Some(name) = client_name {
            self.register_mcp_client(mcp_session_id, name);
        }
        public_actor_slug
    }

    /// Resolve a server-issued private `mcp-session-id` token to its public actor slug (`actor-N`).
    /// Returns `None` for missing, forged, or public-actor-slug replay inputs.
    pub fn mcp_public_actor_for_session(&self, mcp_session_id: &str) -> Option<String> {
        self.mcp_issued_sessions.lock().get(mcp_session_id).cloned()
    }

    /// True ONLY when `mcp_session_id` was legitimately issued by this server during `initialize`.
    pub fn is_registered_mcp_session(&self, mcp_session_id: &str) -> bool {
        self.mcp_issued_sessions.lock().contains_key(mcp_session_id)
    }

    /// Register a Streamable HTTP MCP session's client display name (from `initialize.params.clientInfo.name`).
    pub fn register_mcp_client(&self, mcp_session_id: String, client_name: String) {
        const MAX_MCP_CLIENTS: usize = 1024;
        let mut guard = self.mcp_clients.lock();
        if !guard.contains_key(&mcp_session_id) && guard.len() >= MAX_MCP_CLIENTS {
            if let Some(evict_key) = guard.keys().next().cloned() {
                guard.remove(&evict_key);
            }
        }
        guard.insert(mcp_session_id, client_name);
    }

    /// Look up the client display name registered for a Streamable HTTP `Mcp-Session-Id`.
    pub fn mcp_client_name(&self, mcp_session_id: &str) -> Option<String> {
        self.mcp_clients.lock().get(mcp_session_id).cloned()
    }

    /// Bind an isolated `dw-surface-<token>.localhost` host to a specific open `session_id`
    /// on initial `/surface/*` load, refusing reuse by a different active session.
    pub fn bind_surface_host(&self, surface_host: &str, session_id: &str) -> Result<(), String> {
        const MAX_SURFACE_BINDINGS: usize = 2048;
        let key = surface_host.trim().to_ascii_lowercase();
        let mut bindings = self.surface_host_bindings.lock();
        if let Some(existing_sid) = bindings.get(&key) {
            if existing_sid != session_id {
                let still_open = self.sessions.contains_key(existing_sid);
                if still_open {
                    return Err(
                        "Isolated surface origin is already bound to another active session."
                            .to_string(),
                    );
                }
            }
        }
        if !bindings.contains_key(&key) && bindings.len() >= MAX_SURFACE_BINDINGS {
            bindings.retain(|_, sid| self.sessions.contains_key(sid));
            if bindings.len() >= MAX_SURFACE_BINDINGS {
                if let Some(evict) = bindings.keys().next().cloned() {
                    bindings.remove(&evict);
                }
            }
        }
        bindings.insert(key, session_id.to_string());
        Ok(())
    }

    /// Verify that an isolated `dw-surface-<token>.localhost` host is server-bound to `target_session_id`.
    /// Works even when `Referrer-Policy: no-referrer` omits the `Referer` header.
    pub fn check_surface_host_session(
        &self,
        surface_host: &str,
        target_session_id: &str,
    ) -> Result<(), String> {
        let key = surface_host.trim().to_ascii_lowercase();
        let bindings = self.surface_host_bindings.lock();
        match bindings.get(&key) {
            Some(bound_sid) if bound_sid == target_session_id => Ok(()),
            Some(_) => Err(
                "Isolated surface origin may not read resources from another session.".to_string(),
            ),
            None => Err(
                "Isolated surface origin must load its session surface before reading session resources."
                    .to_string(),
            ),
        }
    }

    fn normalize_lexical(path: &Path) -> PathBuf {
        use std::path::Component;
        let mut out = PathBuf::new();
        for comp in path.components() {
            match comp {
                Component::Prefix(p) => out.push(p.as_os_str()),
                Component::RootDir => out.push(comp.as_os_str()),
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                Component::Normal(seg) => out.push(seg),
            }
        }
        out
    }

    fn canonical_or_absolute(path: &Path) -> PathBuf {
        if let Ok(canon) = std::fs::canonicalize(path) {
            return canon;
        }
        let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let normalized = Self::normalize_lexical(&abs);
        // Walk upward resolving both nonexistent leaf segments AND dangling symlinks so a
        // dangling symlink `<root>/dotwork.toml -> /outside/newfile` resolves toward `/outside`
        // and fails `check_path_allowed` instead of canonicalizing only its parent inside `<root>`.
        let mut cur = normalized.clone();
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        let mut hops = 0usize;
        while hops < 32 {
            if let Ok(meta) = std::fs::symlink_metadata(&cur) {
                if meta.file_type().is_symlink() {
                    if let Ok(target) = std::fs::read_link(&cur) {
                        let next = if target.is_absolute() {
                            target
                        } else {
                            cur.parent().unwrap_or_else(|| Path::new("/")).join(target)
                        };
                        cur = Self::normalize_lexical(&next);
                        hops += 1;
                        continue;
                    }
                }
                break;
            }
            let Some(name) = cur.file_name().map(std::ffi::OsStr::to_os_string) else {
                return normalized;
            };
            tail.push(name);
            let Some(parent) = cur.parent() else {
                return normalized;
            };
            cur = parent.to_path_buf();
            hops += 1;
        }
        let mut resolved = std::fs::canonicalize(&cur).unwrap_or(cur);
        for seg in tail.into_iter().rev() {
            resolved.push(seg);
        }
        Self::normalize_lexical(&resolved)
    }

    /// Enforce configured `allowed_roots` for path-based session opens.
    pub fn check_path_allowed(&self, path: &Path) -> Result<PathBuf, String> {
        let resolved = Self::canonical_or_absolute(path);
        let guard = self.allowed_roots.read();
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
        for cell in self.sessions.all_arcs() {
            let session = cell.read();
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


    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.events.subscribe()
    }

    /// Subscribe to the physically isolated Volatile Lane (60Hz cursors/viewports/selections).
    /// High-frequency volatile traffic can never lag or drop events on [`Self::subscribe`].
    pub fn subscribe_volatile(&self) -> broadcast::Receiver<SessionEvent> {
        self.volatile_events.subscribe()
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

    pub(super) fn read_session(&self, session_id: &str) -> Result<SessionReadGuard, String> {
        let cell = self
            .sessions
            .get_arc(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(cell.read_arc())
    }

    /// Acquire a session read guard while atomically verifying its monotonic incarnation (`C6 P1-11`),
    /// eliminating any TOCTOU window between incarnation inspection and LiveView snapshot reads.
    pub(super) fn read_session_for_incarnation(
        &self,
        session_id: &str,
        expected_incarnation: Option<u64>,
    ) -> Result<SessionReadGuard, String> {
        let guard = self.read_session(session_id)?;
        if let Some(exp) = expected_incarnation {
            if guard.incarnation != exp {
                return Err(format!(
                    "Session \"{session_id}\" incarnation mismatch (expected {exp}, active {}).",
                    guard.incarnation
                ));
            }
        }
        Ok(guard)
    }

    pub(super) fn write_session(&self, session_id: &str) -> Result<SessionWriteGuard, String> {
        let cell = self
            .sessions
            .get_arc(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(cell.write_arc())
    }

    /// Construct a `PublicAnonymous` [`ReaderContext`] bound to the session's current incarnation.
    pub fn public_reader_context(
        &self,
        session_id: &str,
    ) -> Result<dotwork_workspace_core::ReaderContext, String> {
        let inc = self
            .session_incarnation(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(dotwork_workspace_core::ReaderContext::public(
            self.authority_instance_id.clone(),
            inc,
        ))
    }

    /// Construct a `TrustedLocalCaller` [`ReaderContext`] bound to the session's current incarnation.
    pub fn trusted_local_reader_context(
        &self,
        session_id: &str,
    ) -> Result<dotwork_workspace_core::ReaderContext, String> {
        let inc = self
            .session_incarnation(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(dotwork_workspace_core::ReaderContext {
            authority_instance_id: self.authority_instance_id.clone(),
            workspace_incarnation: inc,
            auth: dotwork_workspace_core::ReaderAuth::TrustedLocalCaller,
        })
    }

    /// Update `project_global_styles` on a session and bump `projection_gen` + `manifest_version`
    /// so same-tree compile caches immediately refresh (Gate A20 & B15).
    pub fn update_project_global_styles(
        &self,
        session_id: &str,
        styles: Vec<String>,
    ) -> Result<u64, String> {
        let mut guard = self.write_session(session_id)?;
        guard.project_global_styles = styles;
        guard.bump_projection_gen();
        Ok(guard.projection_gen)
    }

    /// Bump same-tree `projection_gen` (and `manifest_version`) and clear compile caches (Gate A20 & B15).
    pub fn bump_session_projection_gen(&self, session_id: &str) -> Result<u64, String> {
        let mut guard = self.write_session(session_id)?;
        guard.bump_projection_gen();
        Ok(guard.projection_gen)
    }

    /// Set ref and head-beat visibility on an existing Take (`ActorPrivate`, `SessionScoped`, `SystemHidden`).
    pub fn set_take_visibility(
        &self,
        session_id: &str,
        ref_name: &str,
        ref_visibility: dotwork_workspace_core::RefVisibility,
        beat_visibility: dotwork_workspace_core::BeatVisibility,
    ) -> Result<(), String> {
        let mut guard = self.write_session(session_id)?;
        let h = guard.workspace.history_mut();
        let beat_id = h
            .resolve_ref(ref_name)
            .ok_or_else(|| format!("Unknown Take ref `{ref_name}`."))?
            .to_string();
        h.set_ref_visibility(ref_name, ref_visibility);
        h.set_beat_visibility(&beat_id, beat_visibility);
        guard.bump_manifest_version();
        Ok(())
    }

    /// Seed an audience-partitioned `live_html_cache` entry (Surface #27).
    pub fn set_live_html_cache_partition(
        &self,
        session_id: &str,
        audience_key: &str,
        canvas: &str,
        output: paperclip_html::HtmlCssOutput,
    ) -> Result<(), String> {
        let mut guard = self.write_session(session_id)?;
        guard
            .live_html_cache
            .entry(audience_key.to_string())
            .or_default()
            .insert(canvas.to_string(), output);
        Ok(())
    }

    /// Run a read-only projection closure through [`crate::projection::SessionProjection`].
    pub fn with_session_projection<R>(
        &self,
        session_id: &str,
        reader: &dotwork_workspace_core::ReaderContext,
        f: impl FnOnce(&crate::projection::SessionProjection<'_>) -> R,
    ) -> Result<R, String> {
        let guard = self.read_session(session_id)?;
        let proj = crate::projection::SessionProjection::new(&guard, reader);
        Ok(f(&proj))
    }

    /// Project a live broadcast [`SessionEvent`] strictly for `reader` (P1-3, Surfaces #3–#8).
    /// Returns `None` if the event must be suppressed for `reader` (e.g. `exploration_event` on a
    /// public stream) or if the event carries unauthorized private fields.
    pub fn project_event_for_reader(
        &self,
        session_id: &str,
        ev: &SessionEvent,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Option<SessionEvent> {
        let projected_payload = if let Some(guard) = self.try_read_session(session_id) {
            crate::projection::SessionProjection::new(&guard, reader)
                .project_event_payload(&ev.event_type, &ev.payload)?
        } else {
            // Session already closed (e.g., `session_closed` tail event): suppress private events,
            // allow terminal lifecycle frames through cleanly.
            if matches!(
                ev.event_type.as_str(),
                "exploration_event" | "exploration_updated" | "exploration_candidate"
            ) && matches!(reader.auth, dotwork_workspace_core::ReaderAuth::PublicAnonymous)
            {
                return None;
            }
            ev.payload.clone()
        };
        let mut out = ev.clone();
        out.payload = projected_payload;
        Some(out)
    }

    /// Convenience helper projecting a live event for the `PublicAnonymous` audience (SSE / legacy WS).
    pub fn project_event_for_public(&self, session_id: &str, ev: &SessionEvent) -> Option<SessionEvent> {
        let inc = self.session_incarnation(session_id).unwrap_or(0);
        let reader = dotwork_workspace_core::ReaderContext::public(
            self.authority_instance_id.clone(),
            inc,
        );
        self.project_event_for_reader(session_id, ev, &reader)
    }

    /// Acquire a session write guard while atomically verifying its monotonic incarnation (`C6 P1-11`).
    pub(super) fn write_session_for_incarnation(
        &self,
        session_id: &str,
        expected_incarnation: Option<u64>,
    ) -> Result<SessionWriteGuard, String> {
        let guard = self.write_session(session_id)?;
        if let Some(exp) = expected_incarnation {
            if guard.incarnation != exp {
                return Err(format!(
                    "Session \"{session_id}\" incarnation mismatch (expected {exp}, active {}).",
                    guard.incarnation
                ));
            }
        }
        Ok(guard)
    }

    pub(super) fn try_read_session(&self, session_id: &str) -> Option<SessionReadGuard> {
        self.sessions.get_arc(session_id).map(|c| c.read_arc())
    }

    pub(super) fn try_write_session(&self, session_id: &str) -> Option<SessionWriteGuard> {
        self.sessions.get_arc(session_id).map(|c| c.write_arc())
    }

    /// Boot-unique authority instance identifier for scoped manifest fences & replay cursors.
    pub fn authority_instance_id(&self) -> &str {
        &self.authority_instance_id
    }

    /// Return the monotonic runtime incarnation of `session_id` so LiveView subscriptions can
    /// fence against closing and reopening a caller-chosen session ID (kills C4 audit P1-09).
    pub fn session_incarnation(&self, session_id: &str) -> Option<u64> {
        self.try_read_session(session_id).map(|s| s.incarnation)
    }

    /// Access the single-emitter per-incarnation [`OutboxDispatcher`] for `session_id`.
    pub fn session_outbox(&self, session_id: &str) -> Option<Arc<crate::projection::OutboxDispatcher>> {
        self.try_read_session(session_id).map(|s| s.outbox.clone())
    }

    fn emit(&self, session_id: &str, event_type: &str, rev: u64, payload: Value) {
        let outbox = self.try_read_session(session_id).map(|s| s.outbox.clone());
        if let Some(outbox) = outbox {
            // Single-emitter post-lock drain: session read guard is ALREADY dropped!
            let _ = outbox.enqueue_and_drain(event_type, rev, payload);
        } else {
            let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
            let _ = self.events.send(SessionEvent {
                seq,
                session_id: session_id.to_string(),
                event_type: event_type.to_string(),
                rev,
                payload,
                ephemeral: false,
            });
        }
    }

    /// Emit an ephemeral session event on `self.events` WITHOUT acquiring `self.sessions.write()`,
    /// WITHOUT polluting `s.durable_log`, and with `seq: 0, ephemeral: true` so it can NEVER
    /// advance a reconnecting client's per-workspace durable replay cursor.
    fn emit_ephemeral(&self, session_id: &str, event_type: &str, rev: u64, payload: Value) {
        let _ = self.events.send(SessionEvent {
            seq: 0,
            session_id: session_id.to_string(),
            event_type: event_type.to_string(),
            rev,
            payload,
            ephemeral: true,
        });
    }

    /// Emit a best-effort Volatile Lane frame strictly on `volatile_events` (never enters
    /// `durable_log` or the durable broadcast ring).
    fn emit_volatile(&self, session_id: &str, event_type: &str, rev: u64, payload: Value) {
        let _ = self.volatile_events.send(SessionEvent {
            seq: 0,
            session_id: session_id.to_string(),
            event_type: event_type.to_string(),
            rev,
            payload,
            ephemeral: true,
        });
    }

    /// Fast allocation-light set of open session IDs (used by background watchers to avoid
    /// computing full `SessionSummaryInfo` room-thread scans on idle ticks).
    /// M28 (`P1-02`): Single session-aware `.pc` relative-path normalizer for `SessionStore`
    /// methods that operate before taking a session lock, preserving `pc/` directories in
    /// multi-dir (`dirs = ["pc", "ui"]`) projects!
    pub(crate) fn parse_session_pc_rel(&self, session_id: &str, raw: &str) -> PcRelPath {
        if let Some(s) = self.try_read_session(session_id) {
            return s.parse_pc_rel_path(raw);
        }
        let clean = raw.trim().trim_start_matches('/').replace('\\', "/");
        PcRelPath(clean.strip_prefix("pc/").unwrap_or(&clean).to_string())
    }

    pub(crate) fn normalize_session_pc_rel(&self, session_id: &str, raw: &str) -> String {
        self.parse_session_pc_rel(session_id, raw).into_string()
    }

    pub fn open_session_ids(&self) -> std::collections::HashSet<String> {
        self.sessions.keys_set()
    }

    /// M30 (`P2-03`): Return `(session_id, incarnation)` for every open workspace so watcher
    /// state resets cleanly whenever a workspace ID is closed and reopened.
    pub fn open_session_incarnations(&self) -> std::collections::HashSet<(String, u64)> {
        self.sessions
            .all_entries()
            .into_iter()
            .map(|(sid, cell)| (sid, cell.read().incarnation))
            .collect()
    }

    pub fn list_sessions(&self) -> Vec<SessionSummaryInfo> {
        let arcs = self.sessions.all_arcs();
        let mut out: Vec<_> = arcs
            .into_iter()
            .map(|cell| {
                let s = cell.read();
                let mut last_actor_by_thread: std::collections::HashMap<&str, ParticipantKind> =
                    std::collections::HashMap::with_capacity(s.room.threads.len());
                for m in &s.room.messages {
                    last_actor_by_thread.insert(m.thread_id.as_str(), m.actor.kind);
                }
                SessionSummaryInfo {
                    session_id: s.id.clone(),
                    title: s.title.clone(),
                    rev: s.rev,
                    active_design_id: s.active_design_id.clone(),
                    design_count: s.designs.len(),
                    source_path: s
                        .source_path
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string()),
                    unread_human_threads: s
                        .room
                        .threads
                        .values()
                        .filter(|t| {
                            t.status == crate::room::ThreadStatus::Open
                                && last_actor_by_thread.get(t.id.as_str())
                                    == Some(&ParticipantKind::Human)
                        })
                        .count(),
                    runtime_error_count: s.runtime_errors.len(),
                }
            })
            .collect();
        out.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        out
    }

    /// Unified Deadline Timer sweep (Contract 4.3): sweeps expired leases/deferred batches
    /// (bridging `coordination.rs:312` until Phase 5 flips replay to `ReconcilePlan`) and
    /// expired streaming buffers, emitting typed `Invalidation`s post-lock!
    pub fn drive_expired_deadlines(
        &self,
        session_id: &str,
        now_ms: u64,
    ) -> Result<crate::projection::DeadlineSweepReport, String> {
        let mut report = crate::projection::DeadlineSweepReport::default();
        let (expired_deferred, outbox) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let deferred = s.reconciler.take_pending_deferred(now_ms);
            if !deferred.is_empty() {
                s.outbox
                    .enqueue_invalidation(dotwork_workspace_core::Invalidation::LeaseExpired);
            }
            let before_streams = s.streaming_pc_buffers.len();
            const STREAM_IDLE_TTL_MS: u64 = 120_000;
            s.streaming_pc_buffers
                .retain(|_, buf| now_ms.saturating_sub(buf.updated_at_ms) < STREAM_IDLE_TTL_MS);
            let pruned_streams = before_streams.saturating_sub(s.streaming_pc_buffers.len());
            if pruned_streams > 0 {
                if s.streaming_pc_buffers.is_empty() {
                    s.clear_live_html_cache();
                }
                report.expired_streams_pruned = pruned_streams;
                s.outbox
                    .enqueue_invalidation(dotwork_workspace_core::Invalidation::StreamExpired {
                        audience_key: "public".to_string(),
                    });
            }
            (deferred, s.outbox.clone())
        };
        // Drain sweep invalidations strictly post-lock BEFORE replay so they are delivered in
        // exact causal order (LeaseExpired -> replayed batch events)!
        let (_, invs) = outbox.drain();
        report.invalidations_emitted = invs;
        if !expired_deferred.is_empty() {
            report.replayed_deferred_batches =
                crate::mutation::replay_deferred_via_reconcile_plan(
                    self,
                    session_id,
                    expired_deferred,
                )
                .unwrap_or(0);
        }
        Ok(report)
    }

    /// Planner #5 paired recovery (`session.refresh_from_cas` — Contract 2.2 Rule 1, Gate E2):
    /// explicitly reloads locked CAS `head.json` generation & Takes without closing/reopening
    /// or clobbering host edits.
    pub fn refresh_from_cas(&self, session_id: &str) -> Result<Value, String> {
        crate::mutation::execute_refresh_from_cas(self, session_id)
    }

    pub fn snapshot(&self, session_id: &str) -> Result<(u64, Value), String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok((s.rev, s.snapshot_json()))
    }

    /// Atomic Phase 7 Bucket 1 (`InstalledWorkspace`) + Bucket 3 (`CollaborationDelta`) swap
    /// under ONE `SessionWriteGuard`.
    pub fn apply_installed_workspace_with_delta(
        &self,
        session_id: &str,
        transform: impl FnOnce(
            &mut crate::mutation::InstalledWorkspace,
        ) -> Option<crate::mutation::CollaborationDelta>,
    ) -> Result<(), String> {
        let mut guard = self.write_session(session_id)?;
        let mut snap = crate::mutation::InstalledWorkspace::capture_from_session(&guard);
        let delta = transform(&mut snap);
        snap.install_into_session(&mut guard, delta);
        Ok(())
    }

    /// Inspect the explicit `open_session`-classified startup disposition for this session.
    pub fn session_startup_disposition(
        &self,
        session_id: &str,
    ) -> Option<dotwork_workspace_store::StartupDisposition> {
        self.read_session(session_id)
            .ok()
            .map(|s| s.startup_disposition.clone())
    }

    /// Record a dev-only browser/HMR/console/WebGL runtime error onto the session's bounded ring
    /// buffer (last 20 entries) and broadcast a `runtime_error` event.
    #[allow(clippy::too_many_arguments)]
    pub fn record_runtime_error(
        &self,
        session_id: &str,
        kind: &str,
        message: &str,
        source: Option<String>,
        line: Option<u32>,
        col: Option<u32>,
        stack: Option<String>,
    ) -> Result<RuntimeErrorEntry, String> {
        let clean_msg: String = message.trim().chars().take(1200).collect();
        if clean_msg.is_empty() {
            return Err("Runtime error message cannot be empty.".to_string());
        }
        let clean_kind: String = kind
            .trim()
            .chars()
            .take(40)
            .collect::<String>();
        let clean_kind = if clean_kind.is_empty() {
            "error".to_string()
        } else {
            clean_kind
        };
        let entry = RuntimeErrorEntry {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            kind: clean_kind,
            message: clean_msg,
            source: source.map(|s| s.chars().take(300).collect()),
            line,
            col,
            stack: stack.map(|s| s.chars().take(2000).collect()),
            at_ms: now_epoch_ms(),
        };
        let rev = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            s.runtime_errors.push_back(entry.clone());
            while s.runtime_errors.len() > 20 {
                s.runtime_errors.pop_front();
            }
            s.rev
        };
        self.emit(
            session_id,
            "runtime_error",
            rev,
            serde_json::to_value(&entry).unwrap_or(Value::Null),
        );
        Ok(entry)
    }

    /// Return the most recent `limit` dev runtime errors for a session (newest last).
    pub fn recent_runtime_errors(&self, session_id: &str, limit: usize) -> Vec<RuntimeErrorEntry> {
        let Some(s) = self.try_read_session(session_id) else {
            return Vec::new();
        };
        let n = limit.min(20);
        let skip = s.runtime_errors.len().saturating_sub(n);
        s.runtime_errors.iter().skip(skip).cloned().collect()
    }

    /// Return the session's workspace root directory (for dynamic `engines/*/schema.json` discovery).
    pub fn session_workspace_root(&self, session_id: &str) -> Option<PathBuf> {
        let s = self.try_read_session(session_id)?;
        s.project_root.clone().or_else(|| {
            s.source_path.as_ref().map(|p| {
                if p.is_dir() {
                    p.clone()
                } else {
                    p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.clone())
                }
            })
        })
    }

    /// Return all in-memory `engines/*/schema.json` contents stored inside the session's workspace
    /// (works even on filesystem-less `.dotproj` / remote sessions).
    pub fn session_engine_schema_jsons(&self, session_id: &str) -> Vec<String> {
        let Some(s) = self.try_read_session(session_id) else {
            return Vec::new();
        };
        s.workspace
            .text_map_under("engines/")
            .into_iter()
            .filter(|(rel, _)| rel.ends_with("/schema.json") || rel == "schema.json")
            .map(|(_, content)| content)
            .collect()
    }

    /// Clear recorded dev runtime errors (e.g. after a clean HMR reload).
    pub fn clear_runtime_errors(&self, session_id: &str) -> Result<usize, String> {
        let mut guard = self.write_session(session_id)?;
        let s = &mut *guard;
        let cleared = s.runtime_errors.len();
        s.runtime_errors.clear();
        Ok(cleared)
    }

    pub fn get_asset(&self, session_id: &str, key: &str) -> Result<Option<Vec<u8>>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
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
                    if target.starts_with(&root_canon)
                        && target.is_file()
                        && self.check_path_allowed(&target).is_ok()
                    {
                        if let Ok(bytes) = std::fs::read(&target) {
                            return Ok(Some(bytes));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

}

