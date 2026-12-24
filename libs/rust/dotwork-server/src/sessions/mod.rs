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
mod live_draft;
mod live_draft_read;
pub use live_draft_read::DraftCompileError;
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
    /// True for non-durable / ephemeral frames (`chat_delta`, `presence_changed`, streaming ticks)
    /// that must never enter `durable_log` or advance a client's durable replay cursor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ephemeral: bool,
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

/// Monotonic generation stamped onto every created/updated [`StreamPcBuffer`] so stream commit
/// cleanup can NEVER delete a newer buffer generation written concurrently by the same actor (`P1-08`).
pub(super) fn next_stream_buffer_generation() -> u64 {
    static NEXT_STREAM_BUFFER_GEN: AtomicU64 = AtomicU64::new(1);
    NEXT_STREAM_BUFFER_GEN.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub struct StreamPcBuffer {
    pub stream_id: String,
    pub path: String,
    /// When `Some(name)`, this ephemeral buffer owns ONLY that single component slice inside
    /// `path`. `active_streaming_overlays()` composes all active slice buffers deterministically
    /// onto the latest committed `Document` so N parallel workers streaming into the same `.pc`
    /// file never overwrite each other or clobber concurrent human edits.
    pub component_name: Option<String>,
    pub actor_id: String,
    pub base_rev: Option<u64>,
    pub content: String,
    /// Pre-parsed tolerant AST cached on ingest so streaming never re-parses or re-serializes.
    pub parsed: Option<paperclip::Document>,
    pub updated_at_ms: u64,
    /// Monotonic generation identifying this exact buffer revision for fenced commit cleanup.
    pub generation: u64,
}

/// Bounded dev-only browser/HMR/WebGL runtime error captured by `@dotwork/vite` + Live Design Bar
/// and surfaced automatically in `dotwork_context` & `dotwork_inspect`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeErrorEntry {
    pub id: u64,
    pub kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    pub at_ms: u64,
}

/// Pinned per-file Studio flush record (never evicted by the 32-rev `pc_rev_history` ring buffer)
/// enabling safe 3-way disk merge when an external agent overwrites a file from a stale base while
/// Studio recently committed & flushed edits.
#[derive(Debug, Clone)]
pub struct DiskFlushedSnapshot {
    pub rev: u64,
    pub sha256: String,
    pub source: String,
    pub flushed_at_ms: u64,
    /// Pre-burst ancestor source (preserved across rapid <15s drag bursts so stale disk edits
    /// still 3-way merge cleanly against the snapshot the external agent originally read).
    pub prev_source: Option<String>,
}

fn read_git_head_for_path(path: Option<&Path>) -> Option<String> {
    let mut cur = path?;
    if cur.is_file() {
        cur = cur.parent()?;
    }
    for _ in 0..8 {
        let dot_git = cur.join(".git");
        let head_path = if dot_git.is_dir() {
            dot_git.join("HEAD")
        } else if dot_git.is_file() {
            let raw = std::fs::read_to_string(&dot_git).ok()?;
            let gitdir = raw.trim().strip_prefix("gitdir:")?.trim();
            let resolved = if Path::new(gitdir).is_absolute() {
                PathBuf::from(gitdir)
            } else {
                cur.join(gitdir)
            };
            resolved.join("HEAD")
        } else {
            cur = cur.parent()?;
            continue;
        };
        if let Ok(head) = std::fs::read_to_string(&head_path) {
            return Some(head.trim().to_string());
        }
        return None;
    }
    None
}

/// Interior-mutable `Mutex<T>` wrapper whose `Clone` clones the inner `T`, allowing
/// `Session` to decouple fine-grained append-only logs from `SessionStore`'s global `RwLock`
/// while preserving `#[derive(Debug, Clone)]` deep-copy semantics.
#[derive(Debug)]
pub struct CloneableMutex<T>(parking_lot::Mutex<T>);

impl<T: Default> Default for CloneableMutex<T> {
    fn default() -> Self {
        Self(parking_lot::Mutex::new(T::default()))
    }
}

impl<T: Clone> Clone for CloneableMutex<T> {
    fn clone(&self) -> Self {
        Self(parking_lot::Mutex::new(self.0.lock().clone()))
    }
}

impl<T> CloneableMutex<T> {
    pub fn new(value: T) -> Self {
        Self(parking_lot::Mutex::new(value))
    }

    pub fn lock(&self) -> parking_lot::MutexGuard<'_, T> {
        self.0.lock()
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.0.get_mut()
    }
}

/// Interior-mutable `RwLock<T>` wrapper whose `Clone` clones the inner `T`, allowing high-frequency
/// presence/roster updates (`publish_volatile_presence`, typing, cursor chat, pointers, heartbeats)
/// to run under `SessionStore::sessions.read()` without ever contending on the global write lock.
#[derive(Debug)]
pub struct CloneableRwLock<T>(parking_lot::RwLock<T>);

impl<T: Default> Default for CloneableRwLock<T> {
    fn default() -> Self {
        Self(parking_lot::RwLock::new(T::default()))
    }
}

impl<T: Clone> Clone for CloneableRwLock<T> {
    fn clone(&self) -> Self {
        Self(parking_lot::RwLock::new(self.0.read().clone()))
    }
}

impl<T> CloneableRwLock<T> {
    pub fn new(value: T) -> Self {
        Self(parking_lot::RwLock::new(value))
    }

    pub fn read(&self) -> parking_lot::RwLockReadGuard<'_, T> {
        self.0.read()
    }

    pub fn write(&self) -> parking_lot::RwLockWriteGuard<'_, T> {
        self.0.write()
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.0.get_mut()
    }
}

/// M30 (`P0-03`): Typed project/dir-relative `.pc` path (e.g. `"card.pc"`, `"pc/ui/card.pc"`,
/// or `"ui/card.pc"`). Distinct from [`WorkspacePcPath`] (`"pc/<rel>"`) so internal code never
/// guesses whether a leading `"pc/"` is a workspace namespace prefix or a real directory!
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PcRelPath(String);

impl PcRelPath {
    #[allow(dead_code)]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn into_string(self) -> String {
        self.0
    }

    pub(crate) fn to_workspace_path(&self) -> WorkspacePcPath {
        WorkspacePcPath(format!("pc/{}", self.0))
    }
}

/// M30 (`P0-03`): Typed workspace-namespaced `.pc` document path (`"pc/<PcRelPath>"`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WorkspacePcPath(String);

impl WorkspacePcPath {
    #[allow(dead_code)]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// Strip EXACTLY ONE leading `"pc/"` workspace namespace prefix without guessing.
    pub(crate) fn to_pc_rel(&self) -> PcRelPath {
        PcRelPath(self.0.strip_prefix("pc/").unwrap_or(&self.0).to_string())
    }
}

/// M30 (`P1-03`): Typed streaming preview key separating whole-file (`stream_pc_chunk`) and
/// component-scoped slice (`stream_ui_slice_preview`) buffers with immutable target bindings so
/// incompatible stream kinds can never destructively overwrite each other.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StreamBufferKey {
    WholeFile {
        actor_id: String,
        stream_id: String,
    },
    Slice {
        actor_id: String,
        stream_id: String,
        path: String,
        component_name: String,
    },
}

impl StreamBufferKey {
    pub fn actor_id(&self) -> &str {
        match self {
            Self::WholeFile { actor_id, .. } | Self::Slice { actor_id, .. } => actor_id,
        }
    }

    pub fn stream_id(&self) -> &str {
        match self {
            Self::WholeFile { stream_id, .. } | Self::Slice { stream_id, .. } => stream_id,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TakeSideStateSnapshot {
    pub draft_disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    pub beat_disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    pub draft_pending_deletes: BTreeMap<String, std::collections::BTreeSet<String>>,
    pub draft_requested_scopes: BTreeMap<String, crate::history_engine::RequestedScope>,
    pub draft_hydrated_meta_conflicts:
        BTreeMap<String, Vec<crate::history_engine::CompositionConflict>>,
    pub beat_hydrated_meta_conflicts:
        BTreeMap<String, Vec<crate::history_engine::CompositionConflict>>,
    pub beat_host_disk_images: BTreeMap<String, BTreeMap<String, HostDiskProvenance>>,
    pub last_disk_flushed_non_pc: BTreeMap<String, String>,
}

/// Complete 9-tuple compile cache key (Contract 5.1, Gate B15).
/// Any change to authority boot, session incarnation, file path, resolved ref, effective tree/review
/// hash, same-tree `projection_gen`, CSS import path, dev provenance flag, or token prefix produces
/// a distinct cache key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompileCacheKey {
    pub authority_instance_id: String,
    pub workspace_incarnation: u64,
    pub pc_rel: String,
    pub resolved_ref: String,
    pub effective_tree_sha256: String,
    pub projection_gen: u64,
    pub css_import_path: Option<String>,
    pub emit_dev_provenance: bool,
    pub token_prefix: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    /// Monotonic incarnation ID assigned on every `open_session` so grants or handles bound to a
    /// prior closed session with the same `id` can never be replayed (`P1-02`).
    pub incarnation: u64,
    /// Monotonic manifest version bumped on any state change affecting `LiveDraftManifest` (Contract 3.4, Gate B13).
    pub manifest_version: u64,
    /// Monotonic same-tree projection generation bumped whenever non-tree compile/projection inputs
    /// change (fonts, global styles, token prefix, compiler flags, preview, roles, config, leases) (Gate A20/B15).
    pub projection_gen: u64,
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
    pub epoch: u64,
    pub rev: u64,
    pub active_design_id: String,
    pub designs: Vec<SessionDesign>,
    /// C9 (`P1-04`): Archive of designs removed via `design.remove` so global Undo/Restore can
    /// reconstruct the full `SessionDesign` object whenever history restores its ID!
    pub removed_designs: BTreeMap<String, SessionDesign>,
    pub sources: Vec<ProjectSourceItem>,
    pub pc_entries: Vec<PcEntrypoint>,
    pub workspace: WorkspaceDocumentStore,
    /// Committed HTML lowering baseline (never mutated by ephemeral streaming chunks!).
    pub html_cache: BTreeMap<String, paperclip_html::HtmlCssOutput>,
    /// Audience-partitioned ephemeral HTML lowering cache active ONLY while live streaming buffers
    /// exist (Surface #27, keyed by `audience_key`, e.g. `"public"` or per-principal audience).
    /// Dropped cleanly on `abort`, idle TTL expiry, or final `commit` so `html_cache` stays pure
    /// and private audience overlays never bleed into public viewers.
    pub live_html_cache: BTreeMap<String, BTreeMap<String, paperclip_html::HtmlCssOutput>>,
    /// Per-entry compiled engine payload cache keyed by complete 9-tuple [`CompileCacheKey`] (Gate B15).
    /// Auto-invalidated whenever tree SHA, `projection_gen`, or compile flags change and bypassed
    /// while streaming buffers are active.
    pub compile_cache: BTreeMap<CompileCacheKey, Arc<Value>>,
    /// Read-lock-safe compiled draft `.pc` cache keyed by complete 9-tuple [`CompileCacheKey`] (Gate B15).
    pub draft_compile_cache: CloneableMutex<BTreeMap<CompileCacheKey, Arc<Value>>>,
    /// Content-hashed parsed AST cache decoupled behind its own `Mutex` so read-only endpoints
    /// (`compile_pc_engine_arc`, `pc_inspect_node`, `pc_layer_tree`, `pc_interface`, `pc_outline`)
    /// only acquire `sessions.read()` instead of blocking the entire `SessionStore`.
    pub pc_ast_cache: CloneableMutex<paperclip::ParsedDocCache>,
    /// Per-entry cached `validate_graph` diagnostics keyed by `clean_path -> (session_rev, diagnostics)`.
    /// Eliminates redundant full-graph validation when clicking layers in Studio Inspector.
    pub diagnostics_cache:
        CloneableMutex<BTreeMap<String, (u64, Arc<Vec<paperclip::Diagnostic>>)>>,
    /// Incremental dependency index mapping compiled cross-target child artifacts to their
    /// transitive `.pc` file closures and parent canvases.
    pub mount_index: crate::engine_policy::MountDependencyIndex,
    /// Ephemeral live-streaming `.pc` buffers keyed by typed [`StreamBufferKey`] so concurrent
    /// whole-file and component-slice streams never overwrite or clobber each other (`P1-03`).
    pub streaming_pc_buffers: BTreeMap<StreamBufferKey, StreamPcBuffer>,
    /// M31 (`P1-03`): Monotonic per-`(actor_id, stream_id)` generation counter incremented on every
    /// stream start, abort, and commit so a failed commit rollback NEVER resurrects an older buffer
    /// across concurrent start/abort cycles!
    pub stream_slot_gens: BTreeMap<(String, String), u64>,
    /// M31 (`P1-03`): Active `(actor_id, stream_id)` slots currently executing `commit`, rejecting
    /// concurrent whole-file or component-slice re-entry while the reconciled write is in flight.
    pub committing_stream_slots: std::collections::BTreeSet<(String, String)>,
    /// Per-file last streaming overlay emit timestamp (ms) so N parallel workers streaming into
    /// the same `.pc` file coalesce HTML diff projection to one 30fps cadence instead of N×30fps.
    pub last_streaming_overlay_emit_ms: BTreeMap<String, u64>,
    pub room: RoomState,
    pub doodle: crate::doodle::DoodleBoard,
    pub focus: StudioFocus,
    pub roster: CloneableRwLock<SessionRoster>,
    pub staging: StagingSet,
    pub reconciler: SessionReconciler,
    /// Bounded history of recent Studio-authored `.pc` SHA-256 digests per relative `.pc` path,
    /// used to suppress both self-echoes and stale-disk ABA reverts when disk flushes lag behind
    /// rapid Studio commits (A -> B in memory while flush A arrives on disk).
    pub recent_studio_pc_hashes: BTreeMap<String, std::collections::VecDeque<String>>,
    /// Clean-break per-file `.pc` incarnation & revision history (`dotwork-workspace-core`),
    /// tracking monotonically increasing `IncarnationId`s and explicit deletion tombstones (`None`)
    /// so EVERY ancestor consumer (stale `PcReplace`, cooperating disk merge, HTML lens merge,
    /// staged draft validation) stops immediately at the newest deletion boundary (`P1-02`, `P1-06`).
    pub pc_incarnations: dotwork_workspace_core::PcIncarnationHistory,
    /// Pinned per-file Studio flush record (never evicted by the 32-rev `pc_rev_history` ring buffer).
    pub last_flushed_disk_pc: BTreeMap<String, DiskFlushedSnapshot>,
    /// Last observed `.git/HEAD` content for Litmus L7 branch-switch detection.
    pub last_git_head: Option<String>,
    /// Organ 6 audience-scoped ephemeral runtime `PreviewCache` (Class B captures — NEVER
    /// mutates `live_docs`, `live_tree_sha256`, or `main_rev`; Gates A5 & B7).
    pub preview_cache: crate::streaming::PreviewCache,
    /// Per-incarnation single-emitter ordered durable outbox (`Arc<OutboxDispatcher>`), replacing
    /// raw `next_durable_seq` + `durable_log` so BOTH Coordinator Phase 7 and transitional `emit()`
    /// share ONE ordered sequence stream and strictly post-lock drain (Contract 4.3).
    pub outbox: Arc<crate::projection::OutboxDispatcher>,
    /// Bounded ring buffer (last 20) of dev-only browser/HMR/console/WebGL runtime errors.
    pub runtime_errors: std::collections::VecDeque<RuntimeErrorEntry>,
    /// Baseline disk fingerprints (`Missing` or SHA-256) keyed by `(take_ref -> ws_path -> fp)`
    /// for files staged into any Live Design Bar or Agent Take (enforces per-Take optimistic
    /// concurrency on `live_draft_save` so one Take never drops another Take's disk guard).
    pub draft_disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    /// Immutable per-beat disk baselines (`beat_id -> ws_path -> fp`) recorded when a Take beat
    /// is hydrated or committed so advancing a Take tip never drops freshness obligations for
    /// earlier still-addressable Take beats.
    pub beat_disk_baselines: BTreeMap<String, BTreeMap<String, String>>,
    /// Session-resident per-beat host disk provenance (`beat_id -> ws_path -> HostDiskProvenance`),
    /// explicitly separating `Published { dst, bytes }`, `PublishedDeleted { dst }`, and `MemoryOnly`
    /// (with absence representing `Inherited` from earlier undo-stack beats) so navigation sync beats
    /// and compaction NEVER lose published bytes, deletion tombstones, OR memory-only suppression (`M35 P1-03`).
    pub beat_host_disk_images: BTreeMap<String, BTreeMap<String, HostDiskProvenance>>,
    /// Session-resident record of paired `.pc.tsx`/`.pc.css` companions removed when a `.pc` source
    /// was deleted (`pc_rel -> {"tsx", "css"}`) so Undo restores deleted companions alongside `.pc`!
    pub removed_pc_companions: BTreeMap<String, std::collections::BTreeSet<String>>,
    /// Tracked prior disk fingerprints (`canonical_path -> sha256_or___MISSING__`) for `.pc.tsx` /
    /// `.pc.css` companions captured at session open and updated after every Dotwork flush (P0-3),
    /// ensuring independently modified or externally created companion files fail closed instead
    /// of being silently overwritten or deleted!
    pub tracked_companion_disk_fps: BTreeMap<PathBuf, String>,
    /// Bounded session-open disk fingerprints (`canonical_path -> sha256_or___MISSING__`) for
    /// existing non-`.pc` host files under the workspace root, updated after every Dotwork disk
    /// flush (P1-3), so first-touch Take baselines anchor on the file the session opened with
    /// rather than silently blessing an intervening IDE edit!
    pub initial_host_disk_fps: BTreeMap<PathBuf, String>,
    /// True when the startup host-file scan finished without hitting the global file-count budget.
    pub initial_host_scan_complete: bool,
    /// Specific canonical host files that existed at open time but could not be fingerprinted
    /// (e.g. oversized >2 MB, unreadable, or symlinked) so ONLY those paths require explicit
    /// `expectedDiskFps` instead of tainting unrelated files (P2.1).
    pub initial_host_unscanned_files: std::collections::BTreeSet<PathBuf>,
    /// Canonical directories skipped, unreadable, or truncated by depth/budget during startup scan
    /// so any file underneath them is treated as unscanned rather than known-missing (P2.1).
    pub initial_host_unscanned_dirs: std::collections::BTreeSet<PathBuf>,
    /// Staged host-file deletions rehydrated after a server restart when plain-folder `main` does
    /// not materialize the host file in its initial tree (`take_ref -> { ws_path }`).
    pub draft_pending_deletes: BTreeMap<String, std::collections::BTreeSet<String>>,
    /// Last disk fingerprint (`__MISSING__` or SHA-256) actually flushed by Dotwork for non-`.pc`
    /// paths so Undo/Redo/Restore detects post-Keep IDE edits without falsely blocking memory-only
    /// workspace edits (`write_code_file`/`write_engine_file`).
    pub last_disk_flushed_non_pc: BTreeMap<String, String>,
    /// Persisted requested Blast-Radius scope per Take so browser reload / server restart
    /// preserves instance-scoped review verdicts instead of defaulting to `SystemWide` `AutoPass`.
    pub draft_requested_scopes: BTreeMap<String, crate::history_engine::RequestedScope>,
    /// M28 (`P0-10`): Unresolved 3-way metadata conflicts discovered when hydrating a persisted
    /// draft Take against an independently advanced `main` after restart. Kept explicit until
    /// resolved or discarded so restart hydration never silently overwrites `main` metadata!
    pub draft_hydrated_meta_conflicts: BTreeMap<String, Vec<crate::history_engine::CompositionConflict>>,
    /// M30 (`P0-01`): Per-beat conflict provenance (`beat_id -> conflicts`) recorded when a Take
    /// beat is hydrated with unresolved metadata conflicts so branching from a raw historical beat
    /// ID preserves conflict ancestry even after the original Take advances or is deleted.
    pub beat_hydrated_meta_conflicts:
        BTreeMap<String, Vec<crate::history_engine::CompositionConflict>>,
    /// Explicit startup disposition installed by `open_session` (Contract 3.2).
    pub startup_disposition: dotwork_workspace_store::StartupDisposition,
    /// True once all persisted Takes in `~/.dotwork/history/<project>/live-draft/` have been
    /// hydrated into memory for this session (only set AFTER load succeeds).
    pub persisted_drafts_hydrated: bool,
    /// True after restart hydration reconstructs Takes so the next persist publishes a fresh,
    /// self-consistent journal generation instead of appending onto prior-session beat IDs.
    pub persisted_draft_needs_full_rewrite: bool,
    /// Last loaded/written `head.json` generation for project-level cross-session staleness detection.
    pub persisted_draft_generation: u64,
    /// True once this session loaded or published a `head.json` so a subsequently vanished or
    /// regressed `head.json` is detected as a state mismatch instead of treated as fresh.
    pub persisted_draft_head_exists: bool,
    /// Canonical filesystem root for `pc/*` workspace keys. For single-file `.pc` sessions,
    /// holds the common ancestor across entry + transitive imports (`common_root`) so `../`
    /// imports and same-basename files resolve identically on load, fingerprint, write, and delete.
    pub pc_root_dir: Option<PathBuf>,
    /// M27 (`P1-7`, `P1-8`): Explicit list of authorized `.pc` source directories configured in
    /// `dotwork.toml` (or default `pc/` dir), stored independently of `pc_root_dir` so multi-dir
    /// workspaces never admit arbitrary non-`.pc` project files outside configured dirs!
    pub pc_allowed_dirs: Vec<PathBuf>,
    /// M30 (`P1-09`): Durable watch subscription for single-file `.pc` sessions (entry + transitive
    /// imports) retained across deletions so recreating a deleted `solo.pc` is immediately re-ingested.
    pub single_file_watched_pc_rels: std::collections::BTreeSet<String>,
    /// M30 (`P1-10`, `P1-11`): Explicit set of `.pc` relative paths loaded/observed from disk so
    /// the watcher always probes admitted files beyond `MAX_DEPTH` without depending on directory scans.
    pub watched_disk_pc_rels: std::collections::BTreeSet<String>,
    /// M31 (`P1-07`): Durable watch subscription for admitted directory-project `.pc` files (especially
    /// files deeper than `MAX_DEPTH`) that survives confirmed deletion so recreating the file at the
    /// same path is immediately detected on the next watcher poll!
    pub admitted_deep_disk_pc_rels: std::collections::BTreeSet<String>,
    /// M31 (`P1-07`): Durable watch subscription for admitted disk code/engine files (`"code/..."` /
    /// `"engines/..."`) retained across confirmed deletion so recreating a deep code file is detected!
    pub admitted_deep_disk_code_paths: std::collections::BTreeSet<String>,
    /// M30 (`P1-10`, `P1-11`): Immutable-baseline disk fingerprints (`"code/<rel>"` / `"engines/<rel>"`
    /// -> SHA-256) captured at `open_session` and updated on disk sync/ingest so first-poll watcher
    /// reconciliation NEVER overwrites unpublished in-memory Studio edits (`write_code_file`) and
    /// NEVER treats memory-only code files as deletion candidates!
    pub watched_disk_code_fps: BTreeMap<String, String>,
    /// True when `pc/*` workspace keys are project-root-relative (`dirs.len() > 1`) so
    /// `pc_disk_base_dir()` is `project_root` while `pc_allowed_dirs` confines admission.
    pub pc_key_is_project_relative: bool,
    /// M27 (`P0-3`): Last observed or published `project.json` manifest + SHA-256 fingerprint for
    /// directory `.dotproj` projects so concurrent metadata edits across sessions 3-way merge and
    /// fail closed on conflict instead of silently reverting!
    pub observed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)>,
    /// Canonical filesystem root for `code/*` workspace keys: `<project>/code` for `project.json`
    /// and single-file `.pc` sessions, or `<project_root>` for implicit Vite/React folder sessions.
    pub code_root_dir: Option<PathBuf>,
    /// Canonical filesystem root for `engines/*` workspace keys: `<project>/engines` for folder
    /// projects, or the discovered sibling/ancestor `engines/` directory for single-file `.pc`
    /// sessions so saving an engine edit writes back to the exact `engines/` root loaded at open.
    pub engines_root_dir: Option<PathBuf>,
    /// True when this session was opened from inline archive bytes (`dotprojBase64` / `dotworkBase64`)
    /// without a loose-file backing directory on disk.
    pub is_inline_archive: bool,
    /// Managed web stage subprocess spawned for encapsulated `[surface.web]` projects
    /// (automatically terminated when the session closes).
    pub managed_web_stage: Option<Arc<dotwork_env::ManagedWebStage>>,
    last_style_id: Option<String>,
}

/// M35 (`P1-03`): Explicit host disk provenance for a non-`.pc` workspace path at a beat
/// (absence in `beat_host_disk_images[beat_id]` means `Inherited` from an earlier beat).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostDiskProvenance {
    Published { dst: PathBuf, bytes: Arc<[u8]> },
    PublishedDeleted { dst: PathBuf },
    MemoryOnly,
}

impl Session {
    /// Record a committed `.pc` source snapshot at `rev` via `dotwork_workspace_core::PcIncarnationHistory`.
    pub fn record_pc_rev_snapshot(&mut self, clean_rel_path: &str, rev: u64, content: String) {
        if let Ok(rel) = dotwork_workspace_core::PcRelPath::from_canonical(clean_rel_path) {
            let _ = self.pc_incarnations.record_present(&rel, rev, content);
        }
    }

    /// Record an explicit `.pc` absence/deletion tombstone at `rev` via `dotwork_workspace_core::PcIncarnationHistory`
    /// and clear any stale pinned `last_flushed_disk_pc` entry so no ancestor consumer crosses the deletion boundary!
    pub fn record_pc_rev_absence(&mut self, clean_rel_path: &str, rev: u64) {
        if let Ok(rel) = dotwork_workspace_core::PcRelPath::from_canonical(clean_rel_path) {
            self.pc_incarnations.record_deleted(&rel, rev);
        }
        self.last_flushed_disk_pc.remove(clean_rel_path);
    }

    /// Return the current live `IncarnationId` for `clean_rel_path` (`None` if absent/deleted).
    pub fn pc_current_incarnation(
        &self,
        clean_rel_path: &str,
    ) -> Option<dotwork_workspace_core::IncarnationId> {
        let rel = dotwork_workspace_core::PcRelPath::from_canonical(clean_rel_path).ok()?;
        self.pc_incarnations.current_incarnation(&rel)
    }

    /// Search ONLY within the current active incarnation of `clean_rel_path`, stopping immediately
    /// at the newest deletion tombstone (`None`) so disk merges and HTML lens merges NEVER cross a
    /// delete-and-recreate boundary (`M35 P1-06`).
    pub fn find_pc_in_current_incarnation(
        &self,
        clean_rel_path: &str,
        predicate: impl Fn(u64, &str) -> bool,
    ) -> Option<String> {
        let rel = dotwork_workspace_core::PcRelPath::from_canonical(clean_rel_path).ok()?;
        self.pc_incarnations
            .find_in_current_incarnation(&rel, predicate)
            .map(str::to_string)
    }

    /// Snapshot all changed `.pc` files (relative paths without `pc/` prefix) at the authoritative
    /// post-commit workspace revision (`self.workspace.rev()`), recording `None` tombstones for
    /// deleted files so ancestor lookup never crosses a deletion boundary.
    pub fn snapshot_pc_files_at_current_rev(&mut self, rel_paths: &[String]) {
        let rev = self.workspace.rev();
        for clean in rel_paths {
            let full = format!("pc/{clean}");
            if let Some(src) = self.workspace.read_text(&full) {
                self.record_pc_rev_snapshot(clean, rev, src);
            } else {
                self.record_pc_rev_absence(clean, rev);
            }
        }
    }

    /// Single session-level publication finalizer shared by Keep, history composition, generic `/tx`,
    /// and disk deletions (`M35 P0-02`): atomically records concurrency touches AND `.pc` incarnation
    /// snapshots/tombstones at the final committed revision so stale `StateOp::Pc` / `PcReplace`
    /// mutations can NEVER silently overwrite a published Take or composition!
    pub fn record_workspace_publication(
        &mut self,
        rev: u64,
        actor_id: &str,
        label: impl Into<String>,
        changed_ws_paths: &[String],
        extra_meta_paths: &[String],
    ) {
        let mut pc_rels: Vec<String> = Vec::new();
        let mut touched_fps: Vec<FieldPath> = Vec::new();
        for ws_path in changed_ws_paths {
            let fp = FieldPath::from_workspace_path(ws_path);
            if !touched_fps.contains(&fp) {
                touched_fps.push(fp);
            }
            if let Some(rel) = ws_path.strip_prefix("pc/") {
                if !pc_rels.iter().any(|r| r == rel) {
                    pc_rels.push(rel.to_string());
                }
            }
        }
        for mp in extra_meta_paths {
            let fp = FieldPath::parse(mp);
            if !touched_fps.contains(&fp) {
                touched_fps.push(fp);
            }
        }
        for clean in &pc_rels {
            let full = format!("pc/{clean}");
            if let Some(src) = self.workspace.read_text(&full) {
                self.record_pc_rev_snapshot(clean, rev, src);
            } else {
                self.record_pc_rev_absence(clean, rev);
            }
        }
        if !touched_fps.is_empty() {
            self.reconciler.record_concurrency_touch(
                rev,
                now_epoch_ms(),
                crate::reconciler::Actor::from_origin(actor_id),
                label.into(),
                touched_fps,
            );
        }
    }

    /// Record an explicit incarnation break for `clean_rel_path` at `rev` (e.g. gross disk rewrite)
    /// so any guarded op based before `rev` fails closed (`C9 P0-04`).
    pub fn record_pc_rev_incarnation_break(&mut self, clean_rel_path: &str, rev: u64, content: String) {
        if let Ok(rel) = dotwork_workspace_core::PcRelPath::from_canonical(clean_rel_path) {
            self.pc_incarnations
                .record_incarnation_break(&rel, rev, content);
        }
    }

    /// Look up the latest recorded `.pc` source for `clean_rel_path` at or before `target_rev`.
    /// Returns `None` if the latest entry at or before `target_rev` was an explicit deletion tombstone!
    pub fn pc_source_at_rev(&self, clean_rel_path: &str, target_rev: u64) -> Option<&str> {
        let rel = dotwork_workspace_core::PcRelPath::from_canonical(clean_rel_path).ok()?;
        self.pc_incarnations
            .source_at_rev(&rel, target_rev)
            .map(|(_, src)| src)
    }

    /// True if `clean_rel_path` recorded an explicit deletion tombstone strictly after `after_rev`
    /// and at or before `up_to_rev` (forbidding ancestor-based 3-way merge across delete+recreate!).
    pub fn pc_had_absence_between(&self, clean_rel_path: &str, after_rev: u64, up_to_rev: u64) -> bool {
        let Ok(rel) = dotwork_workspace_core::PcRelPath::from_canonical(clean_rel_path) else {
            return false;
        };
        self.pc_incarnations
            .had_absence_between(&rel, after_rev, up_to_rev)
    }

    /// M35 (`P1-04`): Compute metadata [`FieldPath`]s induced by a batch of `StateOp`s (e.g.,
    /// `PcRemove` removing the active entry -> `design/meta/activePcEntry` + `design/meta/pcEntries/{path}`,
    /// or `PcReplace`/`Pc` adding/re-targeting a `pc_entries` item) so reconciler lock/lease checks
    /// authorize the complete effective metadata delta before commit!
    pub(crate) fn compute_induced_meta_field_paths(
        &self,
        ops: &[StateOp],
        pc_paths_normalized: bool,
    ) -> Vec<FieldPath> {
        let has_pc_op = ops.iter().any(|op| {
            matches!(
                op,
                StateOp::Pc { .. } | StateOp::PcReplace { .. } | StateOp::PcRemove { .. }
            )
        });
        if !has_pc_op {
            return Vec::new();
        }
        let mut sim_entries = self.pc_entries.clone();
        let upsert = |entries: &mut Vec<PcEntrypoint>, clean: &str, target: String| {
            if let Some(existing) = entries.iter_mut().find(|e| e.path == clean) {
                existing.target = target;
            } else {
                let stem = Path::new(clean)
                    .file_stem()
                    .and_then(std::ffi::OsStr::to_str)
                    .unwrap_or("main")
                    .to_string();
                entries.push(PcEntrypoint {
                    id: stem.clone(),
                    path: clean.to_string(),
                    target,
                    label: stem,
                    active: false,
                });
            }
        };
        for op in ops {
            match op {
                StateOp::PcRemove { path } => {
                    let clean = if pc_paths_normalized {
                        path.clone()
                    } else {
                        self.normalize_pc_rel(path)
                    };
                    sim_entries.retain(|e| e.path != clean);
                }
                StateOp::PcReplace { path, content } => {
                    let clean = if pc_paths_normalized {
                        path.clone()
                    } else {
                        self.normalize_pc_rel(path)
                    };
                    if let Ok(doc) = paperclip::parse_document(content, &clean) {
                        upsert(&mut sim_entries, &clean, doc.effective_target().to_string());
                    }
                }
                StateOp::Pc { path, .. } => {
                    let clean = if pc_paths_normalized {
                        path.clone()
                    } else {
                        self.normalize_pc_rel(path)
                    };
                    if !sim_entries.iter().any(|e| e.path == clean) {
                        let full = format!("pc/{clean}");
                        if let Some(src) = self.workspace.read_text(&full) {
                            if let Ok(doc) = paperclip::parse_document(&src, &clean) {
                                upsert(&mut sim_entries, &clean, doc.effective_target().to_string());
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if sim_entries == self.pc_entries {
            return Vec::new();
        }
        let pre_meta = self.workspace.meta();
        let candidate_meta = self.capture_meta_with(None, Some(&sim_entries));
        crate::history_engine::compose::collect_meta_changed_field_paths(pre_meta, &candidate_meta)
            .into_iter()
            .map(|p| FieldPath::parse(&p))
            .collect()
    }

    /// Look up one participant session by ID from the decoupled `SessionRoster` lock.
    pub fn roster_session(&self, session_id: &str) -> Option<crate::channel::ParticipantSession> {
        self.roster.read().session_by_id(session_id).cloned()
    }

    /// Project all active participants (humans, AI agents, MCP subagents, Swarm workers, tools)
    /// directly from the single unified `SessionRoster`.
    pub fn unified_presence_list(&self, now_ms: u64) -> Vec<ParticipantPresence> {
        self.roster.read().to_participant_presences(now_ms)
    }

    /// Return all `target html` canvas entry paths actively viewed by at least one connected
    /// participant (`focus.active_pc_path`) OR marked `active` in `pc_entries`.
    /// Multi-window safe: every open window's active canvas is included while untouched off-screen
    /// sibling canvases are excluded during high-frequency streaming previews.
    pub fn active_viewed_html_canvases(&self, now_ms: u64) -> Vec<String> {
        let mut out = Vec::new();
        for p in self.unified_presence_list(now_ms) {
            if let Some(raw) = p.focus.as_ref().and_then(|f| f.active_pc_path.as_deref()) {
                let norm = raw.trim_start_matches('/').trim_start_matches("pc/");
                if !norm.is_empty()
                    && !out.iter().any(|x| x == norm)
                    && self
                        .pc_entries
                        .iter()
                        .any(|e| e.path == norm && e.target == "html")
                {
                    out.push(norm.to_string());
                }
            }
        }
        for entry in self.pc_entries.iter().filter(|e| e.active && e.target == "html") {
            if !out.iter().any(|x| x == &entry.path) {
                out.push(entry.path.clone());
            }
        }
        out
    }
}

/// Algebraically 3-way merge any stale `StateOp::PcReplace` ops against the session's recorded
/// ancestor at `base_rev` (`left = Studio HEAD`, `right = incoming`).
///
/// Preserves ALL active Locks and Leases (returned ops still pass through `SessionReconciler`).
/// When every op in an all-`PcReplace` batch merges cleanly with 0 AST conflicts, advances
/// `effective_base_rev` to `Some(s.rev)` so the reconciler admits the merged batch cleanly instead
/// of blocking on coarse file-level path overlap.
pub(super) fn resolve_stale_pc_replace_ops(
    s: &Session,
    base_rev: Option<u64>,
    ops: Vec<StateOp>,
    policy: ConflictPolicy,
    pc_paths_normalized: bool,
) -> Result<(Vec<StateOp>, Option<u64>), Vec<FieldConflict>> {
    let Some(br) = base_rev else {
        return Ok((ops, base_rev));
    };
    // C6 (`P1-08`): A future `baseRev > current_rev` (e.g. client holding a pre-restart revision
    // after workspace reopen) MUST fail closed under guarded reconciliation instead of being
    // treated as up-to-date!
    if br > s.rev && policy != ConflictPolicy::LastWriteWins {
        return Err(vec![FieldConflict {
            path: "workspace.rev".to_string(),
            detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                conflicting_rev: s.rev,
                by_actor: "system:reconciler-rev".to_string(),
                conflicting_path: format!(
                    "base_rev {br} exceeds current workspace rev {}",
                    s.rev
                ),
            },
        }]);
    }
    if br >= s.rev {
        return Ok((ops, base_rev));
    }

    // C6 audit (`P0-08`): Enforce incarnation-boundary rejection for ALL Paperclip operations
    // (`PcReplace`, `Pc`, AND `PcRemove`) whenever an intervening deletion/recreation occurred
    // between `br` and `s.rev`, even for same-session delayed requests!
    if policy != ConflictPolicy::LastWriteWins {
        let mut inc_conflicts = Vec::new();
        for op in &ops {
            let raw_path = match op {
                StateOp::Pc { path, .. }
                | StateOp::PcReplace { path, .. }
                | StateOp::PcRemove { path } => path,
                _ => continue,
            };
            let clean = if pc_paths_normalized {
                raw_path.clone()
            } else {
                s.normalize_pc_rel(raw_path)
            };
            if s.pc_had_absence_between(&clean, br, s.rev) {
                let full = format!("pc/{clean}");
                inc_conflicts.push(FieldConflict {
                    path: full.clone(),
                    detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                        conflicting_rev: s.rev,
                        by_actor: "workspace:incarnation".to_string(),
                        conflicting_path: format!(
                            "`{full}` was deleted or recreated between rev {br} and rev {}",
                            s.rev
                        ),
                    },
                });
            }
        }
        if !inc_conflicts.is_empty() {
            return Err(inc_conflicts);
        }
    }

    if !ops.iter().any(|o| matches!(o, StateOp::PcReplace { .. })) {
        return Ok((ops, base_rev));
    }

    let all_pc_replace = ops.iter().all(|o| matches!(o, StateOp::PcReplace { .. }));
    let mut merged_any = false;
    let mut all_resolved = true;
    let mut out_ops = Vec::with_capacity(ops.len());
    let mut conflicts_out: Vec<FieldConflict> = Vec::new();

    for op in ops {
        match op {
            StateOp::PcReplace { path, content } => {
                let clean = if pc_paths_normalized {
                    path.clone()
                } else {
                    s.normalize_pc_rel(&path)
                };
                let full = format!("pc/{clean}");
                if s.pc_had_absence_between(&clean, br, s.rev) {
                    // M35 (`P1-05`) + C6 (`P0-04`): Never 3-way merge across an intervening
                    // deletion + recreation, AND terminate guarded reconciliation immediately so
                    // even same-session delayed replacements cannot silently clobber the new
                    // incarnation!
                    all_resolved = false;
                    if policy != ConflictPolicy::LastWriteWins {
                        conflicts_out.push(FieldConflict {
                            path: full.clone(),
                            detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                                conflicting_rev: s.rev,
                                by_actor: "workspace:incarnation".to_string(),
                                conflicting_path: format!(
                                    "`{full}` was deleted or recreated between rev {br} and rev {}",
                                    s.rev
                                ),
                            },
                        });
                    }
                    out_ops.push(StateOp::PcReplace { path, content });
                    continue;
                }
                let base_src = s.pc_source_at_rev(&clean, br);
                let head_src = s.workspace.read_text(&full);
                match (base_src, head_src) {
                    (Some(bs), Some(hs)) if bs != hs => {
                        if let (Ok(bd), Ok(hd), Ok(inc)) = (
                            paperclip::parse_document(bs, &clean),
                            paperclip::parse_document(&hs, &clean),
                            paperclip::parse_document(&content, &clean),
                        ) {
                            let mres = paperclip::graft::merge_pc_documents(&bd, &hd, &inc);
                            if mres.conflicts.is_empty() {
                                let merged_text = paperclip::serialize_document(&mres.merged);
                                merged_any = true;
                                out_ops.push(StateOp::PcReplace {
                                    path,
                                    content: merged_text,
                                });
                            } else if policy == ConflictPolicy::LastWriteWins {
                                // Even under LWW, keep Studio HEAD on exact ties AND preserve all
                                // non-conflicting edits from both sides instead of whole-file clobbering.
                                let merged_text = paperclip::serialize_document(&mres.merged);
                                merged_any = true;
                                out_ops.push(StateOp::PcReplace {
                                    path,
                                    content: merged_text,
                                });
                            } else {
                                for c in mres.conflicts {
                                    let sym_path = format!("pc/{clean}/{}", c.symbol_name);
                                    conflicts_out.push(FieldConflict {
                                        path: sym_path.clone(),
                                        detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                                            conflicting_rev: s.rev,
                                            by_actor: "studio".to_string(),
                                            conflicting_path: sym_path,
                                        },
                                    });
                                }
                                all_resolved = false;
                                out_ops.push(StateOp::PcReplace { path, content });
                            }
                        } else {
                            all_resolved = false;
                            out_ops.push(StateOp::PcReplace { path, content });
                        }
                    }
                    (Some(_), Some(_)) => {
                        // Unchanged since `br` — no merge needed for this file.
                        out_ops.push(StateOp::PcReplace { path, content });
                    }
                    _ => {
                        all_resolved = false;
                        out_ops.push(StateOp::PcReplace { path, content });
                    }
                }
            }
            other => {
                all_resolved = false;
                out_ops.push(other);
            }
        }
    }

    if !conflicts_out.is_empty() {
        return Err(conflicts_out);
    }

    let effective_base_rev = if merged_any && all_pc_replace && all_resolved {
        Some(s.rev)
    } else {
        base_rev
    };
    Ok((out_ops, effective_base_rev))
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
    pub unread_human_threads: usize,
    pub runtime_error_count: usize,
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
    /// Monotonic workspace incarnation (`P2-03`) so reopening with the same `session_id` always
    /// triggers fresh initial watcher reconciliation.
    pub incarnation: u64,
    pub root_dir: PathBuf,
    pub canonical_root_dir: PathBuf,
    pub only_rel_paths: Option<Vec<String>>,
    /// Optional prefix (e.g. `"pc"` or `"ui"`) prepended to scanned relative paths when a project
    /// configures multiple `paperclip.dirs` under a shared project root (`P1-8`).
    pub rel_prefix: Option<String>,
}

/// Disk watching target for sibling `code/*` and `engines/*` directories of a session.
#[derive(Clone, Debug)]
pub struct WatchedCodeTarget {
    pub session_id: String,
    /// Monotonic workspace incarnation (`P2-03`).
    pub incarnation: u64,
    /// Workspace namespace prefix: `"code"` or `"engines"`.
    pub namespace: &'static str,
    pub root_dir: PathBuf,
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
        let mut guard = self.store.active_turns.lock();
        if guard
            .get(&self.session_id)
            .is_some_and(|h| h.turn_id == self.turn_id)
        {
            guard.remove(&self.session_id);
        }
    }
}

#[derive(Clone)]
struct ActiveShotgunWorkerHandle {
    worker_id: String,
    name: String,
    cancel_tx: tokio::sync::watch::Sender<bool>,
}

struct ActiveShotgunRun {
    session_id: String,
    run_id: String,
    cancel_all_tx: tokio::sync::watch::Sender<bool>,
    workers: HashMap<String, ActiveShotgunWorkerHandle>,
}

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

    pub fn open_session(&self, input: OpenSessionInput) -> Result<(String, u64, Value), String> {
        let has_inline_bytes = input
            .dotproj_bytes
            .as_ref()
            .is_some_and(|b| !b.is_empty())
            || input
                .dotwork_bytes
                .as_ref()
                .is_some_and(|b| !b.is_empty());

        // P0-2: Retain the canonical/absolute path returned by `check_path_allowed` so relative
        // `source_path` inputs NEVER leak relative destinations into `project_root` or `pending.json`!
        let allowed_source_path = if let Some(ref src_path) = input.source_path {
            Some(self.check_path_allowed(src_path)?)
        } else {
            None
        };

        let id_reservation = match input.session_id.clone() {
            Some(want) => {
                if !valid_session_id(&want) {
                    return Err(format!(
                        "Invalid session id \"{want}\": use 1-64 letters, digits, '-', '_' or '.'."
                    ));
                }
                match self.sessions.reserve_explicit(&want)? {
                    Some(res) => res,
                    None => {
                        if let Ok((rev, snap)) = self.snapshot(&want) {
                            return Ok((want, rev, snap));
                        }
                        // Session closed between check and snapshot — retry reservation once.
                        match self.sessions.reserve_explicit(&want)? {
                            Some(res) => res,
                            None => {
                                let (rev, snap) = self.snapshot(&want)?;
                                return Ok((want, rev, snap));
                            }
                        }
                    }
                }
            }
            None => {
                if !has_inline_bytes {
                    if let Some(ref src_path) = input.source_path {
                        if let Some(existing) = self.find_session_by_source_path(src_path) {
                            return Ok(existing);
                        }
                    }
                }
                self.sessions.reserve_auto(&self.next_id)
            }
        };
        let id = id_reservation.id().to_string();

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
        let mut room_doodle_json: Option<String> = None;
        let mut project_fonts: Vec<paperclip::FontConfig> = Vec::new();
        let mut project_global_styles: Vec<String> = Vec::new();
        let mut project_assets_policy: Option<paperclip::AssetPolicy> = None;
        let mut project_targets: Vec<paperclip::TargetEmitConfig> = Vec::new();
        let mut project_root: Option<PathBuf> = None;
        let mut pc_root_dir: Option<PathBuf> = None;
        let mut code_root_dir: Option<PathBuf> = None;
        let mut engines_root_dir: Option<PathBuf> = None;
        let normalized_source_path = allowed_source_path.map(|p| {
            let abs = Self::canonical_or_absolute(&p);
            if abs.is_file()
                && abs.file_name().and_then(OsStr::to_str)
                    == Some(paperclip::DOTWORK_CONFIG_FILENAME)
            {
                abs.parent().map(Path::to_path_buf).unwrap_or(abs)
            } else {
                abs
            }
        });
        let session_source_path = if has_inline_bytes {
            None
        } else {
            normalized_source_path.clone()
        };
        let is_inline_archive = has_inline_bytes;
        let allowed_roots_for_open = self.allowed_roots();

        // Phase 3 (Contract 3.2): ALWAYS acquire and hold `_startup_persist_lock` across crash
        // recovery, initial project/file loading, AND `open_session`-only startup classification
        // whenever a non-archive disk backing has a persist anchor (zero race with concurrent first
        // publishers — Gate A2!).
        let mut startup_persist_lock = if !has_inline_bytes {
            if let Some(ref src_path) = normalized_source_path {
                let is_archive_file = src_path.is_file()
                    && matches!(
                        src_path.extension().and_then(OsStr::to_str),
                        Some("dotproj" | "dotwork")
                    );
                if !is_archive_file {
                    let persist_dir = live_draft::live_draft_persist_dir(src_path);
                    let tx_dir = persist_dir.join("disk-tx");
                    let lock =
                        crate::history_engine::persist::acquire_persist_lock(&persist_dir)?;
                    recover_pending_disk_tx_if_present(&tx_dir, &allowed_roots_for_open)?;
                    Some(lock)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let loaded_proj: Option<DotprojArchive> = if let Some(proj_bytes) =
            input.dotproj_bytes.filter(|b| !b.is_empty())
        {
            Some(DotprojArchive::from_bytes(&proj_bytes)?)
        } else if let Some(ref src_path) = normalized_source_path {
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

        let mut persisted_design_states: BTreeMap<String, crate::workspace_store::DesignMetaState> =
            BTreeMap::new();
        let mut observed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)> = None;
        let mut pc_allowed_dirs: Vec<PathBuf> = Vec::new();
        let mut pc_key_is_project_relative = false;
        if let Some(proj) = loaded_proj {
            if let Some(ref sp) = normalized_source_path {
                if sp.is_dir() && sp.join("project.json").is_file() {
                    if let Ok(raw_manifest_bytes) = std::fs::read(sp.join("project.json")) {
                        observed_project_manifest = Some((
                            proj.manifest.clone(),
                            sha256_hex(&raw_manifest_bytes),
                        ));
                    }
                    pc_allowed_dirs.push(Self::canonical_or_absolute(&sp.join("pc")));
                }
            }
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
            room_doodle_json = proj.room_doodle_json;
            project_fonts = proj.manifest.fonts;
            project_global_styles = proj.manifest.global_styles;
            project_assets_policy = proj.manifest.assets;
            project_targets = proj.manifest.targets;
            if let Some(ref sp) = session_source_path {
                if sp.is_dir() {
                    project_root = Some(sp.clone());
                    code_root_dir = Some(sp.join("code"));
                    engines_root_dir = Some(sp.join("engines"));
                }
            }
            for entry in &proj.manifest.designs {
                if let Some(raw) = proj.design_bundles.get(&entry.id) {
                    let mut design =
                        design_from_dotwork_bytes(raw, Some(&entry.id), Some(&entry.name))?;
                    // M26 (`P0-8`): Restore persisted per-design metadata committed to `project.json`.
                    if let Some(ds) = proj.manifest.design_states.get(&design.id) {
                        design.params = ds.params.clone();
                        design.roles = ds.roles.clone();
                        design.scene = ds.scene.clone();
                        design.active_trigger = ds.active_trigger.clone();
                    }
                    designs.push(design);
                }
            }
            persisted_design_states.extend(proj.manifest.design_states);
            if let Some(active) = proj.manifest.active_design_id {
                if designs.iter().any(|d| d.id == active) || designs.is_empty() {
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
        } else if let Some(ref src_path) = normalized_source_path {
            if src_path.is_file() && src_path.extension().and_then(OsStr::to_str) == Some("pc") {
                let src_canon = std::fs::canonicalize(src_path)
                    .unwrap_or_else(|_| src_path.to_path_buf());
                let roots = self.allowed_roots();
                let mut loader = paperclip::resolver::PackageFileLoader::for_path(&src_canon);
                if !roots.is_empty() {
                    loader = loader.with_allowed_roots(roots);
                }
                let graph = paperclip::PcGraph::load(&src_canon.to_string_lossy(), &loader)?;
                let target_str = graph.entry_doc()?.effective_target().to_string();
                // Compute common ancestor across entry + all transitive imported `.pc` files so
                // relative imports (including `../../themes/midnight.pc`) resolve cleanly inside `pc/`.
                let mut common_root = src_canon
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf();
                let mut doc_canons: Vec<(PathBuf, String)> = Vec::new();
                for doc_path_str in graph.documents.keys() {
                    let dp = Path::new(doc_path_str);
                    if let Ok(raw) = std::fs::read_to_string(dp) {
                        let dp_canon = std::fs::canonicalize(dp).unwrap_or_else(|_| dp.to_path_buf());
                        if let Some(parent) = dp_canon.parent() {
                            while !parent.starts_with(&common_root) {
                                if !common_root.pop() {
                                    break;
                                }
                            }
                        }
                        doc_canons.push((dp_canon, raw));
                    }
                }
                let rel_for = |p: &Path| -> String {
                    p.strip_prefix(&common_root)
                        .ok()
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            p.file_name()
                                .and_then(OsStr::to_str)
                                .unwrap_or("main.pc")
                                .to_string()
                        })
                };
                let entry_rel = rel_for(&src_canon);
                pc_root_dir = Some(common_root.clone());
                let stem_id = src_path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or("main")
                    .to_string();
                for (dp_canon, raw) in doc_canons {
                    let rel = rel_for(&dp_canon);
                    pc_files.entry(rel).or_insert(raw);
                }
                if let Ok(raw_pc) = std::fs::read_to_string(src_path) {
                    pc_files.entry(entry_rel.clone()).or_insert(raw_pc);
                }
                pc_entries.push(PcEntrypoint {
                    id: stem_id.clone(),
                    path: entry_rel,
                    target: target_str.clone(),
                    label: stem_id.clone(),
                    active: true,
                });

                // Always seed sibling `code/` and sibling/ancestor `engines/` for EVERY `.pc` session
                // so HTML SPAs with `script(src: "./code/*.ts")` AND cross-target `<Mount>` child engines
                // hydrate seamlessly regardless of the entry file's target!
                if let Some(src_dir) = src_canon.parent() {
                    let code_root = src_dir.join("code");
                    code_root_dir = Some(code_root.clone());
                    let code_not_symlink = std::fs::symlink_metadata(&code_root)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false);
                    if code_not_symlink && self.check_path_allowed(&code_root).is_ok() {
                        let mut stack = vec![code_root.clone()];
                        while let Some(dir) = stack.pop() {
                            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                            for entry in rd.flatten() {
                                let p = entry.path();
                                let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                                if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                    continue;
                                }
                                if meta.is_dir() {
                                    stack.push(p);
                                } else if meta.is_file() {
                                    if let Ok(rel) = p.strip_prefix(&code_root) {
                                        let key = rel.to_string_lossy().replace('\\', "/");
                                        if let Ok(text) = std::fs::read_to_string(&p) {
                                            code_files.entry(key).or_insert(text);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let mut candidate_engines_roots: Vec<PathBuf> = Vec::new();
                for anc in src_canon.ancestors().take(4) {
                    if self.check_path_allowed(anc).is_err() {
                        break;
                    }
                    if anc.file_name().and_then(OsStr::to_str) == Some("engines")
                        && std::fs::symlink_metadata(anc)
                            .map(|m| !m.file_type().is_symlink() && m.is_dir())
                            .unwrap_or(false)
                    {
                        candidate_engines_roots.push(anc.to_path_buf());
                        break;
                    }
                    let sub = anc.join("engines");
                    if std::fs::symlink_metadata(&sub)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false)
                        && self.check_path_allowed(&sub).is_ok()
                    {
                        candidate_engines_roots.push(sub);
                        break;
                    }
                }
                if let Some(first_eng_root) = candidate_engines_roots.first() {
                    engines_root_dir = Some(first_eng_root.clone());
                }
                for eng_root in candidate_engines_roots {
                    let mut stack = vec![eng_root.clone()];
                    while let Some(dir) = stack.pop() {
                        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                        for entry in rd.flatten() {
                            let p = entry.path();
                            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                            if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                continue;
                            }
                            if meta.is_dir() {
                                stack.push(p);
                            } else if meta.is_file() {
                                if let Ok(rel) = p.strip_prefix(&eng_root) {
                                    let key = rel.to_string_lossy().replace('\\', "/");
                                    if let Ok(text) = std::fs::read_to_string(&p) {
                                        engine_files.entry(key).or_insert(text);
                                    }
                                }
                            }
                        }
                    }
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
                    if input.title.is_none() {
                        if let Some(stem) = src_path.file_stem().and_then(OsStr::to_str) {
                            title = stem.to_string();
                        }
                    }
                    if engine.is_none() {
                        engine = Some("html".to_string());
                    }
                } else if target_str == "dotwork/skin" {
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
                    if render_module_id.is_none() {
                        render_module_id = Some(design.id.clone());
                    }
                    active_design_id = design.id.clone();
                    designs.push(design);
                } else {
                    if input.title.is_none() {
                        title = stem_id;
                    }
                    if engine.is_none() {
                        engine = Some(target_str.clone());
                    }
                }
            } else if src_path.is_dir() && !src_path.join(dotwork_runtime::schema::skin::SKIN_FILE).is_file() {
                // Implicit plain React / Vite workspace folder mode (zero `project.json` required!).
                // Loads any `.pc` files under `pc/` if present, and still opens cleanly even with
                // zero `.pc` files so Live Design Bar, Draft Takes, Runtime Error Collector, and
                // MCP attach to any Vite/React repo out of the box.
                let canon_dir = std::fs::canonicalize(src_path).unwrap_or_else(|_| src_path.to_path_buf());
                project_root = Some(canon_dir.clone());
                code_root_dir = Some(canon_dir.clone());
                engines_root_dir = Some(canon_dir.join("engines"));
                if input.title.is_none() {
                    if let Some(stem) = canon_dir.file_name().and_then(OsStr::to_str) {
                        title = stem.to_string();
                    }
                }
                if engine.is_none() {
                    engine = Some("html".to_string());
                }
                let (_, dw_dir_cfg) = dotwork_env::load_confined_project_config(&canon_dir);
                let configured_dirs: Vec<PathBuf> = dw_dir_cfg
                    .paperclip
                    .dirs
                    .iter()
                    .filter_map(|raw| {
                        let clean = raw.trim().trim_start_matches("./").trim_end_matches('/');
                        if clean.is_empty() || clean == "." {
                            return Some(canon_dir.clone());
                        }
                        if has_parent_dir_component(Path::new(clean)) {
                            return None;
                        }
                        Some(canon_dir.join(clean))
                    })
                    .collect();
                // M26 (`P1-13`): Canonical PC identity shared with Vite/bundler-core:
                // - Multi-dir `dotwork.toml` (`dirs.len() > 1`): `pc_root_dir = canon_dir` and
                //   canonical project-relative keys `pc/<dir>/<rel>` so identically named files
                //   across sibling dirs (`src/designA/widget.pc` vs `src/designB/widget.pc`) never
                //   collide.
                // - Single-dir custom `dirs = ["src/design"]`: `pc_root_dir = canon_dir/src/design`
                //   with dir-relative keys.
                // - Default (no `dirs`): `canon_dir/pc` with dir-relative keys.
                let (scan_dirs, strip_base): (Vec<PathBuf>, PathBuf) = if configured_dirs.len() > 1 {
                    pc_root_dir = Some(canon_dir.clone());
                    pc_key_is_project_relative = true;
                    pc_allowed_dirs = configured_dirs
                        .iter()
                        .map(|d| Self::canonical_or_absolute(d))
                        .collect();
                    (configured_dirs, canon_dir.clone())
                } else if configured_dirs.len() == 1 {
                    let only = configured_dirs[0].clone();
                    if only != canon_dir.join("pc") {
                        pc_root_dir = Some(only.clone());
                    }
                    pc_allowed_dirs = vec![Self::canonical_or_absolute(&only)];
                    (vec![only.clone()], only)
                } else {
                    let pc_sub = canon_dir.join("pc");
                    pc_allowed_dirs = vec![Self::canonical_or_absolute(&pc_sub)];
                    (vec![pc_sub.clone()], pc_sub)
                };
                let configured_entries: Vec<String> = dw_dir_cfg
                    .paperclip
                    .entries
                    .iter()
                    .map(|e| {
                        let trimmed = e.trim().trim_start_matches("./");
                        if scan_dirs.len() > 1 {
                            trimmed.to_string()
                        } else {
                            trimmed.trim_start_matches("pc/").to_string()
                        }
                    })
                    .collect();
                let mut pc_paths_found: Vec<PathBuf> = Vec::new();
                for scan_root in &scan_dirs {
                    let safe = std::fs::symlink_metadata(scan_root)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false);
                    if !safe || self.check_path_allowed(scan_root).is_err() {
                        continue;
                    }
                    let mut stack = vec![scan_root.clone()];
                    while let Some(dir) = stack.pop() {
                        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                        for entry in rd.flatten() {
                            let p = entry.path();
                            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                            if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                continue;
                            }
                            if meta.is_dir() {
                                stack.push(p);
                            } else if meta.is_file() && p.extension().and_then(OsStr::to_str) == Some("pc") {
                                pc_paths_found.push(p);
                            }
                        }
                    }
                }
                pc_paths_found.sort();
                pc_paths_found.dedup();
                if !pc_paths_found.is_empty() {
                    for p in pc_paths_found {
                        if let (Ok(rel), Ok(text)) = (p.strip_prefix(&strip_base), std::fs::read_to_string(&p)) {
                            let key = rel.to_string_lossy().replace('\\', "/");
                            let parsed = paperclip::parse_document(&text, &key).ok();
                            let target = parsed
                                .as_ref()
                                .map(|d| d.effective_target().to_string())
                                .unwrap_or_else(|| "html".to_string());
                            let stem = p
                                .file_stem()
                                .and_then(OsStr::to_str)
                                .unwrap_or("main")
                                .to_string();
                            pc_entries.push(PcEntrypoint {
                                id: stem.clone(),
                                label: stem,
                                path: key.clone(),
                                target,
                                active: false,
                            });
                            pc_files.insert(key, text);
                        }
                    }
                    // Pick the active entry deterministically:
                    // 1) First match in `dotwork.toml` `entries = [...]`
                    // 2) Else first `.pc` file with at least one rendered component (`render ...`)
                    // 3) Else first `.pc` file overall
                    let chosen_idx = configured_entries
                        .iter()
                        .find_map(|want| pc_entries.iter().position(|e| e.path == *want))
                        .or_else(|| {
                            pc_entries.iter().position(|e| {
                                pc_files
                                    .get(&e.path)
                                    .and_then(|src| paperclip::parse_document(src, &e.path).ok())
                                    .is_some_and(|doc| {
                                        doc.components.iter().any(|c| c.render.is_some())
                                    })
                            })
                        })
                        .or_else(|| (!pc_entries.is_empty()).then_some(0));
                    if let Some(idx) = chosen_idx {
                        pc_entries[idx].active = true;
                    }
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

        // Ambiently hydrate real Git commit history (+ local Git branches as DAG Takes!) when
        // opening a disk-backed project inside a Git repository (read-only, zero `.git` mutation).
        let git_probe_dir: Option<PathBuf> = project_root.clone().or_else(|| {
            session_source_path.as_ref().map(|p| {
                if p.is_dir() {
                    p.clone()
                } else {
                    p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.clone())
                }
            })
        });
        let git_hydrated = git_probe_dir
            .as_deref()
            .and_then(|dir| {
                crate::history_engine::load_git_history_into_store(
                    dir,
                    workspace.history_mut(),
                    &crate::history_engine::GitHistoryOptions::default(),
                )
                .ok()
                .flatten()
            })
            .is_some();

        if git_hydrated {
            // Preserve live disk working-tree truth cleanly on top of Git HEAD if uncommitted edits exist!
            let mut wt_ops = Vec::new();
            let live_view = workspace.history().live_view();
            for (k, v) in &sources_files {
                let p = format!("sources/{k}");
                if live_view.read_bytes(&p).as_deref() != Some(v.as_slice()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutBlob {
                        path: p,
                        bytes: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::ImmutableSource),
                    });
                }
            }
            for (k, v) in &pc_files {
                let p = format!("pc/{k}");
                if live_view.read_text(&p).as_deref() != Some(v.as_str()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutText {
                        path: p,
                        content: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            for (k, v) in &code_files {
                let p = format!("code/{k}");
                if live_view.read_text(&p).as_deref() != Some(v.as_str()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutText {
                        path: p,
                        content: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            for (k, v) in &engine_files {
                let p = format!("engines/{k}");
                if live_view.read_text(&p).as_deref() != Some(v.as_str()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutText {
                        path: p,
                        content: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            for (k, v) in &assets {
                let p = format!("assets/{k}");
                if live_view.read_bytes(&p).as_deref() != Some(v.as_slice()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutBlob {
                        path: p,
                        bytes: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            if let Some(ref prev) = preview_png {
                if live_view.read_bytes("preview.png").as_deref() != Some(prev.as_slice()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutBlob {
                        path: "preview.png".to_string(),
                        bytes: prev.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            if !wt_ops.is_empty() {
                let mut tx = crate::workspace_store::WorkspaceTransaction::new(
                    "working-tree",
                    "designer",
                    "Working tree (uncommitted)",
                );
                tx.ops = wt_ops;
                let _ = workspace.history_mut().commit_tx(
                    tx,
                    crate::history_engine::BeatKind::Edit,
                    true,
                    None,
                );
            }
        } else {
            workspace.seed_batch(|b| {
                for (k, v) in &sources_files {
                    let _ = b.seed_blob(
                        &format!("sources/{k}"),
                        v,
                        None,
                        Some(RetentionPolicy::ImmutableSource),
                    );
                }
                for (k, v) in &pc_files {
                    let _ = b.seed_text(&format!("pc/{k}"), v, Some(RetentionPolicy::Versioned));
                }
                for (k, v) in &code_files {
                    let _ = b.seed_text(&format!("code/{k}"), v, Some(RetentionPolicy::Versioned));
                }
                for (k, v) in &engine_files {
                    let _ = b.seed_text(&format!("engines/{k}"), v, Some(RetentionPolicy::Versioned));
                }
                for (k, v) in &assets {
                    let _ = b.seed_blob(&format!("assets/{k}"), v, None, Some(RetentionPolicy::Versioned));
                }
                if let Some(ref prev) = preview_png {
                    let _ = b.seed_blob("preview.png", prev, Some("image/png"), Some(RetentionPolicy::Versioned));
                }
            });
        }

        let mut room = RoomState::new();
        if room_threads_json.is_some() || room_messages_jsonl.is_some() {
            room.hydrate_from_encoded(room_threads_json.as_deref(), room_messages_jsonl.as_deref());
        }
        if !conversations.is_empty() {
            room.hydrate_from_legacy(&conversations);
        }
        let mut doodle = crate::doodle::DoodleBoard::new();
        if let Some(ref raw) = room_doodle_json {
            doodle.hydrate_from_json(raw);
        }
        if let Some(ref sp) = session_source_path {
            room.load_from_dotproj_dir(sp);
            doodle.load_from_dotproj_dir(sp);
            let dw_cfg = paperclip::DotworkProjectConfig::load(sp);
            let cfg_allowed = dw_cfg
                .config_path
                .as_ref()
                .map(|p| self.check_path_allowed(p).is_ok())
                .unwrap_or_else(|| self.check_path_allowed(&dw_cfg.root_dir).is_ok());
            if project_root.is_none() {
                if cfg_allowed && self.check_path_allowed(&dw_cfg.root_dir).is_ok() {
                    project_root = Some(dw_cfg.root_dir.clone());
                } else {
                    let fallback = if sp.is_dir() {
                        Some(sp.clone())
                    } else {
                        sp.parent().map(Path::to_path_buf)
                    };
                    if let Some(fb) = fallback.filter(|p| self.check_path_allowed(p).is_ok()) {
                        project_root = Some(fb);
                    }
                }
            }
            if cfg_allowed {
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
        }

        let incarnation = self.next_incarnation.fetch_add(1, Ordering::Relaxed);
        let stage_project_root = project_root.clone();
        let mut session = Session {
            id: id.clone(),
            incarnation,
            manifest_version: 1,
            projection_gen: 0,
            title,
            engine,
            render_module_id,
            source_path: session_source_path,
            project_root,
            project_fonts,
            project_global_styles,
            project_assets_policy,
            project_targets,
            epoch: 1,
            rev: 1,
            active_design_id,
            designs,
            removed_designs: BTreeMap::new(),
            sources,
            pc_entries,
            workspace,
            html_cache: BTreeMap::new(),
            live_html_cache: BTreeMap::new(),
            compile_cache: BTreeMap::new(),
            draft_compile_cache: CloneableMutex::new(BTreeMap::new()),
            pc_ast_cache: CloneableMutex::new(paperclip::ParsedDocCache::new()),
            diagnostics_cache: CloneableMutex::new(BTreeMap::new()),
            mount_index: crate::engine_policy::MountDependencyIndex::default(),
            streaming_pc_buffers: BTreeMap::new(),
            stream_slot_gens: BTreeMap::new(),
            committing_stream_slots: std::collections::BTreeSet::new(),
            last_streaming_overlay_emit_ms: BTreeMap::new(),
            room,
            focus: StudioFocus::default(),
            roster: CloneableRwLock::new(SessionRoster::new()),
            doodle,
            staging: StagingSet::default(),
            reconciler: SessionReconciler::new(),
            recent_studio_pc_hashes: BTreeMap::new(),
            pc_incarnations: dotwork_workspace_core::PcIncarnationHistory::new(),
            last_flushed_disk_pc: BTreeMap::new(),
            last_git_head: None,
            preview_cache: crate::streaming::PreviewCache::new(),
            outbox: Arc::new(crate::projection::OutboxDispatcher::new(
                self.authority_instance_id.clone(),
                id.clone(),
                incarnation,
                self.events.clone(),
            )),
            runtime_errors: std::collections::VecDeque::new(),
            draft_disk_baselines: BTreeMap::new(),
            beat_disk_baselines: BTreeMap::new(),
            beat_host_disk_images: BTreeMap::new(),
            removed_pc_companions: BTreeMap::new(),
            tracked_companion_disk_fps: BTreeMap::new(),
            initial_host_disk_fps: BTreeMap::new(),
            initial_host_scan_complete: false,
            initial_host_unscanned_files: std::collections::BTreeSet::new(),
            initial_host_unscanned_dirs: std::collections::BTreeSet::new(),
            draft_pending_deletes: BTreeMap::new(),
            last_disk_flushed_non_pc: BTreeMap::new(),
            draft_requested_scopes: BTreeMap::new(),
            draft_hydrated_meta_conflicts: BTreeMap::new(),
            beat_hydrated_meta_conflicts: BTreeMap::new(),
            startup_disposition: dotwork_workspace_store::StartupDisposition::FreshNoHead,
            persisted_drafts_hydrated: false,
            persisted_draft_needs_full_rewrite: false,
            persisted_draft_generation: 0,
            persisted_draft_head_exists: false,
            pc_root_dir,
            pc_allowed_dirs,
            single_file_watched_pc_rels: std::collections::BTreeSet::new(),
            watched_disk_pc_rels: std::collections::BTreeSet::new(),
            admitted_deep_disk_pc_rels: std::collections::BTreeSet::new(),
            admitted_deep_disk_code_paths: std::collections::BTreeSet::new(),
            watched_disk_code_fps: BTreeMap::new(),
            pc_key_is_project_relative,
            observed_project_manifest,
            code_root_dir,
            engines_root_dir,
            is_inline_archive,
            managed_web_stage: None,
            last_style_id: None,
        };
        session.last_git_head = read_git_head_for_path(
            session.source_path.as_deref().or(session.project_root.as_deref()),
        );
        let mut initial_pc_files = session.workspace.text_map_under("pc/");
        if let Some(pc_base) = session.pc_disk_base_dir() {
            // P1-2 + P1-3 + M27 (`P1-1`): Re-scan configured `.pc` directories AND acquire sorted
            // `PhysicalDestLocks` across ALL discovered + fresh `.pc` files so concurrent first
            // publications cannot leave a mixed inventory, propagating read/UTF-8/commit failures!
            let mut startup_dsts: std::collections::BTreeSet<PathBuf> =
                std::collections::BTreeSet::new();
            let mut rel_to_canon: BTreeMap<String, PathBuf> = BTreeMap::new();
            for rel in initial_pc_files.keys() {
                let canon_pc = Self::canonical_or_absolute(&pc_base.join(rel));
                startup_dsts.insert(canon_pc.clone());
                rel_to_canon.insert(rel.clone(), canon_pc);
            }
            // Re-discover any newly added `.pc` files inside authorized scan dirs before locking.
            if !session.pc_allowed_dirs.is_empty() && session.source_path.as_ref().is_some_and(|p| p.is_dir()) {
                let canon_base = Self::canonical_or_absolute(&pc_base);
                for scan_dir in &session.pc_allowed_dirs {
                    let safe = std::fs::symlink_metadata(scan_dir)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false);
                    if !safe || self.check_path_allowed(scan_dir).is_err() {
                        continue;
                    }
                    let mut stack = vec![scan_dir.clone()];
                    while let Some(d) = stack.pop() {
                        let Ok(rd) = std::fs::read_dir(&d) else { continue };
                        for entry in rd.flatten() {
                            let p = entry.path();
                            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                            if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                continue;
                            }
                            if meta.is_dir() {
                                stack.push(p);
                            } else if meta.is_file() && p.extension().and_then(OsStr::to_str) == Some("pc") {
                                let canon_p = Self::canonical_or_absolute(&p);
                                if let Ok(rel_os) = canon_p.strip_prefix(&canon_base) {
                                    let rel_key = rel_os.to_string_lossy().replace('\\', "/");
                                    startup_dsts.insert(canon_p.clone());
                                    rel_to_canon.entry(rel_key).or_insert(canon_p);
                                }
                            }
                        }
                    }
                }
            }
            let _startup_dest_locks = dotwork_workspace_store::acquire_physical_dest_locks(&startup_dsts)?;
            let mut refresh_ops: Vec<DocOp> = Vec::new();
            let mut next_initial_pc = initial_pc_files.clone();
            for (rel, canon_pc) in &rel_to_canon {
                dotwork_workspace_store::check_no_unresolved_dest_owner_readonly(canon_pc)?;
                match std::fs::symlink_metadata(canon_pc) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        return Err(format!(
                            "Refusing symlink .pc file during startup load: {}",
                            canon_pc.display()
                        ));
                    }
                    Ok(meta) if meta.is_file() => {
                        let fresh_bytes = std::fs::read(canon_pc).map_err(|e| {
                            format!("Failed to read .pc file {} during startup: {e}", canon_pc.display())
                        })?;
                        let fresh_text = String::from_utf8(fresh_bytes).map_err(|e| {
                            format!("Non-UTF-8 .pc file {} during startup: {e}", canon_pc.display())
                        })?;
                        if initial_pc_files.get(rel).map(String::as_str) != Some(fresh_text.as_str()) {
                            refresh_ops.push(DocOp::PutText {
                                path: format!("pc/{rel}"),
                                content: fresh_text.clone(),
                                media_type: Some("text/plain".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                            next_initial_pc.insert(rel.clone(), fresh_text);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        if initial_pc_files.contains_key(rel) {
                            refresh_ops.push(DocOp::Delete {
                                path: format!("pc/{rel}"),
                            });
                            next_initial_pc.remove(rel);
                        }
                    }
                    Ok(_) => {
                        return Err(format!(
                            "Unexpected non-regular .pc target during startup: {}",
                            canon_pc.display()
                        ));
                    }
                    Err(e) => {
                        return Err(format!(
                            "Failed to stat .pc file {} during startup: {e}",
                            canon_pc.display()
                        ));
                    }
                }
            }
            if !refresh_ops.is_empty() {
                let mut refresh_tx = WorkspaceTransaction::new(
                    "system",
                    "user",
                    "Consistent startup snapshot",
                );
                refresh_tx.record_history = false;
                refresh_tx.ops = refresh_ops;
                session.workspace.commit(refresh_tx)?;
                initial_pc_files = next_initial_pc;
            }
        }
        let is_single_pc_session = session
            .source_path
            .as_ref()
            .is_some_and(|p| p.extension().and_then(OsStr::to_str) == Some("pc"));
        for (rel, src) in initial_pc_files {
            if is_single_pc_session {
                session.single_file_watched_pc_rels.insert(rel.clone());
            }
            if !session.is_archive_session() {
                session.watched_disk_pc_rels.insert(rel.clone());
                session.admitted_deep_disk_pc_rels.insert(rel.clone());
            }
            let sha = sha256_hex(src.as_bytes());
            session.last_flushed_disk_pc.insert(
                rel.clone(),
                DiskFlushedSnapshot {
                    rev: session.rev,
                    sha256: sha,
                    source: src.clone(),
                    flushed_at_ms: 0,
                    prev_source: None,
                },
            );
            session.record_pc_rev_snapshot(&rel, session.rev, src);
        }
        if !session.is_archive_session() {
            for (rel, src) in session.workspace.text_map_under("code/") {
                let full_key = format!("code/{rel}");
                session
                    .watched_disk_code_fps
                    .insert(full_key.clone(), sha256_hex(src.as_bytes()));
                session.admitted_deep_disk_code_paths.insert(full_key);
            }
            for (rel, src) in session.workspace.text_map_under("engines/") {
                let full_key = format!("engines/{rel}");
                session
                    .watched_disk_code_fps
                    .insert(full_key.clone(), sha256_hex(src.as_bytes()));
                session.admitted_deep_disk_code_paths.insert(full_key);
            }
        }
        // Seed initial companion (`.pc.tsx`/`.pc.css`) and bounded host-file disk baselines at
        // session open so post-open external edits to companions (P0-3) or host files (P1-3) are
        // detected fail-closed instead of silently overwritten!
        session.seed_initial_disk_baselines();
        let mut initial_meta = session.capture_meta();
        for (did, ds) in persisted_design_states {
            initial_meta.design_states.entry(did).or_insert(ds);
        }
        session.workspace.set_meta_silent(initial_meta);
        // Phase 3 (Contract 3.2): Run the `open_session`-ONLY startup classifier WHILE STILL
        // HOLDING `_startup_persist_lock` (zero gap between crash recovery, disk snapshot load,
        // and `head.json` inspection!).
        if let Some(anchor) = session.draft_persist_anchor().map(Path::to_path_buf) {
            let persist_dir = super::sessions::live_draft::live_draft_persist_dir(&anchor);
            let canon_persist = Self::canonical_or_absolute(&persist_dir);
            match startup_persist_lock.take() {
                Some(lock) if lock.dir() == canon_persist => {
                    session.startup_disposition =
                        self.classify_and_hydrate_startup_locked(&mut session, &persist_dir, &lock);
                    drop(lock);
                }
                other => {
                    drop(other);
                    if let Ok(lock2) =
                        crate::history_engine::persist::acquire_persist_lock(&persist_dir)
                    {
                        session.startup_disposition = self.classify_and_hydrate_startup_locked(
                            &mut session,
                            &persist_dir,
                            &lock2,
                        );
                    }
                }
            }
        }
        drop(startup_persist_lock);
        let initial_rev = session.rev;
        id_reservation.commit(session);

        let managed_web_stage_res: Result<Option<Arc<dotwork_env::ManagedWebStage>>, String> =
            if let Some(ref root) = stage_project_root {
                let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
                let root_lock = {
                    let mut locks = self.spawning_web_stages.lock();
                    Arc::clone(
                        locks
                            .entry(canon_root.clone())
                            .or_insert_with(|| Arc::new(Mutex::new(()))),
                    )
                };
                let _single_flight = root_lock.lock();
                let existing = self
                    .managed_web_stages
                    .lock()
                    .get(&canon_root)
                    .and_then(|w| w.upgrade());
                if let Some(stage) = existing {
                    Ok(Some(stage))
                } else {
                    // Never prompt on interactive stdin inside `dotwork-server`.
                    let prep_opts = dotwork_env::PrepareOptions::non_interactive(
                        self.auto_trust.load(Ordering::Relaxed),
                        false,
                    );
                    let http_base = self.http_base.read().clone();
                    match dotwork_env::spawn_managed_web_stage(
                        &canon_root,
                        &prep_opts,
                        http_base.as_deref(),
                        Some(&id),
                    ) {
                        Ok(Some(stage)) => {
                            let arc = Arc::new(stage);
                            self.managed_web_stages
                                .lock()
                                .insert(canon_root, Arc::downgrade(&arc));
                            Ok(Some(arc))
                        }
                        Ok(None) => Ok(None),
                        Err(err) => Err(err),
                    }
                }
            } else {
                Ok(None)
            };

        let managed_web_stage = match managed_web_stage_res {
            Ok(stage) => stage,
            Err(err) => {
                self.sessions.remove(&id);
                return Err(err);
            }
        };

        let snap = {
            let mut guard = self.write_session(&id)?;
            let s = &mut *guard;
            s.managed_web_stage = managed_web_stage;
            s.snapshot_json()
        };
        self.emit(&id, "session_opened", initial_rev, json!({ "sessionId": id }));
        Ok((id, initial_rev, snap))
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        // Clone `Arc<OutboxDispatcher>` BEFORE removing the session so `session_closed` +
        // `Invalidation::SessionClosed` are ordered strictly after all prior durable frames!
        let outbox = self.try_read_session(session_id).map(|s| s.outbox.clone());
        let removed = self.sessions.remove(session_id);
        if removed.is_none() {
            return Err(format!("Session \"{session_id}\" not found."));
        }
        self.grants.revoke_workspace(session_id);
        self.mcp_channel_sessions
            .lock()
            .retain(|(sid, _), _| sid != session_id);
        self.surface_host_bindings
            .lock()
            .retain(|_, sid| sid != session_id);
        self.stall_breaker
            .lock()
            .clear_prefix(&format!("{session_id}:"));
        crate::surface_runner::close_session_runners(session_id);
        if let Some(outbox) = outbox {
            let _ = outbox.retire_with_session_closed();
        } else {
            self.emit(session_id, "session_closed", 0, json!({ "sessionId": session_id }));
        }
        Ok(())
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
        let (_stored, inserted) = self.room.append_message(room_msg, now);
        if inserted {
            if let Some(ref sp) = self.source_path {
                let _ = self.room.persist_to_dotproj_dir(sp);
            }
        }
    }

    /// Flush committed `.pc` text writes and deletions back to disk when this session is backed
    /// by an exploded `.dotproj/` directory, a `.pc` folder, or a single `.pc` file.
    /// Call ONLY after `workspace.commit` + `recent_studio_pc_hashes` update, and NEVER for
    /// `tool:fs-watch` / `p:filesystem` disk-originated edits.
    ///
    /// Returns the clean relative `.pc` paths actually persisted to disk, or an explicit error
    /// if any filesystem write/rename/delete fails. `last_flushed_disk_pc` is updated ONLY after
    /// the corresponding disk write succeeds.
    /// Persist `.pc` writes/removals (plus any paired `.pc.tsx`/`.pc.css` companions) through
    /// ONE journaled, fingerprint-checked `apply_disk_batch_atomic_with_journal_checked` batch.
    /// P1.8: Return the true last-observed or last-flushed on-disk SHA-256 for a `pc/*` path
    /// (preferring `last_flushed_disk_pc` so unpublished S1 duplicate-ID normalization in memory
    /// never causes a false freshness mismatch against actual disk bytes), falling back to the
    /// live workspace snapshot for paths not yet observed on disk.
    pub(crate) fn observed_pc_disk_fp(&self, ws_path: &str) -> Option<String> {
        if let Some(clean) = ws_path.strip_prefix("pc/") {
            if let Some(snap) = self.last_flushed_disk_pc.get(clean) {
                return Some(snap.sha256.clone());
            }
        }
        self.workspace
            .history()
            .live_view()
            .read_bytes(ws_path)
            .map(|b| sha256_hex(b.as_ref()))
    }

    pub(crate) fn persist_pc_changes_to_disk_checked(
        &mut self,
        written: &[(String, String)],
        removed: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
    ) -> Result<(Vec<String>, Option<String>), String> {
        if written.is_empty() && removed.is_empty() {
            return Ok((Vec::new(), None));
        }
        let Some(sp) = self.source_path.clone() else {
            return Ok((Vec::new(), None));
        };
        let path_allowed = |p: &Path| {
            if allowed_roots.is_empty() {
                return true;
            }
            let resolved = SessionStore::canonical_or_absolute(p);
            allowed_roots
                .iter()
                .any(|root| resolved.starts_with(&SessionStore::canonical_or_absolute(root)))
        };
        if !path_allowed(&sp) {
            return Err(format!(
                "Refusing to persist .pc changes outside allowed workspace roots: {}",
                sp.display()
            ));
        }
        let (mut ops, persisted_written, persisted_removed, persisted_paths) =
            self.prepare_pc_disk_ops(written, removed, allowed_roots)?;
        let (companion_ops, removed_companions, restored_companions, companion_expected_fps) =
            live_draft::prepare_companion_disk_ops(
                self,
                written,
                removed,
                None,
                allowed_roots,
                pre_mutation_tree_sha,
            )?;
        ops.extend(companion_ops);
        let merged_expected_fps = expected_prior_fps.map(|base| {
            let mut m = base.clone();
            for (k, v) in &companion_expected_fps {
                m.entry(k.clone()).or_insert_with(|| v.clone());
            }
            m
        });
        let tx_dir = self
            .draft_persist_anchor()
            .map(|root| live_draft::live_draft_persist_dir(root).join("disk-tx"));
        let tx_journal = match (tx_dir.as_deref(), held_persist_lock) {
            (Some(dir), Some(lock)) => Some((dir, lock)),
            (Some(_), None) if !ops.is_empty() => {
                return Err(
                    "Internal error: journaled .pc persistence requires a held PersistDirLock."
                        .to_string(),
                );
            }
            _ => None,
        };
        let durability_warning = apply_disk_batch_atomic_with_journal_checked(
            &ops,
            tx_journal,
            merged_expected_fps.as_ref(),
        )?;
        self.record_persisted_companion_fps(&ops);
        for (rel, ext) in removed_companions {
            self.removed_pc_companions
                .entry(rel)
                .or_default()
                .insert(ext);
        }
        for (rel, ext) in restored_companions {
            if let Some(set) = self.removed_pc_companions.get_mut(&rel) {
                set.remove(&ext);
                if set.is_empty() {
                    self.removed_pc_companions.remove(&rel);
                }
            }
        }
        self.record_persisted_pc_flush(&persisted_written, &persisted_removed);
        Ok((persisted_paths, durability_warning))
    }

    /// True when this session is backed by a packed archive (path-backed `.dotproj`/`.dotwork` or
    /// inline `dotprojBase64`/`dotworkBase64` payload) rather than loose files on disk.
    pub(crate) fn is_archive_session(&self) -> bool {
        self.is_inline_archive
            || (self.pc_root_dir.is_none()
                && self
                    .source_path
                    .as_ref()
                    .is_some_and(|p| !p.is_dir()))
    }

    /// M30 (`P0-01`, `P2-01`): Atomic snapshot of ALL Take side-state maps so create, fork,
    /// retire, discard, and persistence-error rollback NEVER diverge on a single map.
    pub(crate) fn snapshot_take_side_state(&self) -> TakeSideStateSnapshot {
        TakeSideStateSnapshot {
            draft_disk_baselines: self.draft_disk_baselines.clone(),
            beat_disk_baselines: self.beat_disk_baselines.clone(),
            draft_pending_deletes: self.draft_pending_deletes.clone(),
            draft_requested_scopes: self.draft_requested_scopes.clone(),
            draft_hydrated_meta_conflicts: self.draft_hydrated_meta_conflicts.clone(),
            beat_hydrated_meta_conflicts: self.beat_hydrated_meta_conflicts.clone(),
            beat_host_disk_images: self.beat_host_disk_images.clone(),
            last_disk_flushed_non_pc: self.last_disk_flushed_non_pc.clone(),
        }
    }

    pub(crate) fn restore_take_side_state(&mut self, snap: TakeSideStateSnapshot) {
        self.draft_disk_baselines = snap.draft_disk_baselines;
        self.beat_disk_baselines = snap.beat_disk_baselines;
        self.draft_pending_deletes = snap.draft_pending_deletes;
        self.draft_requested_scopes = snap.draft_requested_scopes;
        self.draft_hydrated_meta_conflicts = snap.draft_hydrated_meta_conflicts;
        self.beat_hydrated_meta_conflicts = snap.beat_hydrated_meta_conflicts;
        self.beat_host_disk_images = snap.beat_host_disk_images;
        self.last_disk_flushed_non_pc = snap.last_disk_flushed_non_pc;
    }

    /// Remove every ref-keyed side-state record for `ref_key` atomically.
    pub(crate) fn remove_take_side_state(&mut self, ref_key: &str) {
        self.draft_disk_baselines.remove(ref_key);
        self.draft_pending_deletes.remove(ref_key);
        self.draft_requested_scopes.remove(ref_key);
        self.draft_hydrated_meta_conflicts.remove(ref_key);
    }

    /// Walk the ancestor chain of `beat_id` from newest back toward (excluding) `main` to resolve
    /// the authoritative durable hydrated metadata conflict snapshot (`P0-01`, `P1-02`).
    ///
    /// Resolve the effective beat-anchored hydrated metadata conflict snapshot (distinguishing
    /// `None` = no provenance entry before `main_head`, `Some(vec![])` = explicit resolution
    /// tombstone, `Some(non_empty)` = active unresolved hydration conflicts).
    pub(crate) fn resolve_beat_hydrated_meta_conflicts_snapshot(
        &self,
        beat_id: &str,
    ) -> Option<Vec<crate::history_engine::CompositionConflict>> {
        let h = self.workspace.history();
        let main_head = h.live_beat_id();
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut cursor = Some(beat_id.to_string());
        while let Some(bid) = cursor {
            if bid == main_head || !seen.insert(bid.clone()) {
                break;
            }
            if let Some(snapshot) = self.beat_hydrated_meta_conflicts.get(&bid) {
                return Some(snapshot.clone());
            }
            cursor = h.get_beat(&bid).and_then(|b| b.parent_id.clone());
        }
        None
    }

    /// Stops at the NEAREST beat that has an entry in `beat_hydrated_meta_conflicts` (including
    /// an explicit empty `Vec::new()` tombstone written when all conflicts were resolved), so
    /// resolving a conflict on a descendant beat NEVER resurrects older resolved conflicts!
    pub(crate) fn resolve_beat_hydrated_meta_conflicts(
        &self,
        beat_id: &str,
    ) -> Vec<crate::history_engine::CompositionConflict> {
        self.resolve_beat_hydrated_meta_conflicts_snapshot(beat_id)
            .unwrap_or_default()
    }

    /// M31/M32 (`P0-05`, `P0-02`): Synchronize ONLY `self.workspace`'s live metadata projection
    /// from a freshly merged `DotprojManifest` (leaving `Session` mirror fields untouched until
    /// disk + CAS publication irreversibly succeeds, so history rollback automatically reverts this!).
    pub(crate) fn sync_workspace_meta_from_manifest(
        &mut self,
        manifest: &crate::dotproj::DotprojManifest,
    ) {
        self.sync_workspace_meta_from_manifest_with_mode(manifest, false);
    }

    pub(crate) fn sync_workspace_meta_from_manifest_with_mode(
        &mut self,
        manifest: &crate::dotproj::DotprojManifest,
        preserve_redo_stack: bool,
    ) {
        let mut merged = live_draft::manifest_to_meta_projection(manifest);
        merged.last_style_id = self.workspace.meta().last_style_id.clone();
        if self.workspace.meta() != &merged {
            // M34/M35 (`P0-02`, `P1-03`): Capture complete effective host disk provenance
            // (`Published`, `PublishedDeleted`, AND `MemoryOnly`!) for the current beat BEFORE
            // minting a navigation/metadata sync beat, then transfer it onto the newly minted beat
            // (zero byte cloning via `Arc<[u8]>`) so subsequent Undo/Redo/Restore preserves exact
            // published bytes, deletion tombstones, AND memory-only nonpublication status!
            let current_beat_id = self.workspace.history().live_beat_id().to_string();
            let mut tracked_host_paths: std::collections::BTreeSet<String> = self
                .beat_host_disk_images
                .values()
                .flat_map(|m| m.keys().cloned())
                .collect();
            if let Some(beat) = self.workspace.history().get_beat(&current_beat_id) {
                for op in &beat.ops {
                    for p in op.touched_paths() {
                        if !p.starts_with("pc/") {
                            tracked_host_paths.insert(p.to_string());
                        }
                    }
                }
            }
            let effective_host_provenance: Vec<(String, HostDiskProvenance)> = tracked_host_paths
                .into_iter()
                .filter_map(|ws_path| {
                    self.resolve_host_disk_provenance(&current_beat_id, &ws_path)
                        .map(|prov| (ws_path, prov))
                })
                .collect();
            let inherited_baselines = self.beat_disk_baselines.get(&current_beat_id).cloned();

            if let Some((_replaced_id, new_beat_id)) = self
                .workspace
                .history_mut()
                .sync_live_meta_projection_with_mode(merged, preserve_redo_stack)
            {
                if !effective_host_provenance.is_empty() {
                    let entry = self.beat_host_disk_images.entry(new_beat_id.clone()).or_default();
                    for (ws_path, prov) in effective_host_provenance {
                        entry.insert(ws_path, prov);
                    }
                }
                if let Some(baselines) = inherited_baselines {
                    self.beat_disk_baselines
                        .entry(new_beat_id)
                        .or_insert(baselines);
                }
            }
        }
    }

    /// Synchronize BOTH `self.workspace` AND `Session` mirror fields after durable disk publication.
    pub(crate) fn sync_live_meta_from_manifest_with_mode(
        &mut self,
        manifest: &crate::dotproj::DotprojManifest,
        preserve_redo_stack: bool,
    ) {
        self.sync_workspace_meta_from_manifest_with_mode(manifest, preserve_redo_stack);
        self.restore_session_meta_from_workspace();
    }

    /// Restore `Session` mirror metadata fields from the authoritative `self.workspace.meta()`
    /// (called on every rollback exit as belt-and-suspenders against metadata projection drift).
    pub(crate) fn restore_session_meta_from_workspace(&mut self) {
        let current = self.workspace.meta().clone();
        self.apply_meta(&current);
    }

    /// M30 (`P0-03`): Parse a client/API `.pc` path into its canonical [`PcRelPath`] without
    /// redirecting a real `"pc/..."` directory path onto another configured directory!
    ///
    /// Rules for multi-dir projects (`pc_key_is_project_relative == true`, e.g. `dirs = ["pc", "ui"]`):
    /// - If `clean` ALREADY starts with a configured dir prefix (e.g. `"pc/ui/card.pc"` starts
    ///   with `"pc/"`): KEEP `clean` as-is unless it has an explicit workspace double-prefix
    ///   (`"pc/pc/..."`) that resolves to an existing workspace/disk path under `pc/<stripped>`
    ///   and NOT under `pc/<clean>`.
    /// - Only when `"pc"` is NOT a configured dir prefix and `stripped` matches a configured dir
    ///   (e.g. `dirs = ["src/a", "src/b"]`, input `"pc/src/a/card.pc"`) strip the single `"pc/"`
    ///   workspace namespace prefix.
    /// - Idempotent on every valid [`PcRelPath`]: normalizing an already-normalized path never
    ///   strips a second time!
    pub(crate) fn parse_pc_rel_path(&self, raw: &str) -> PcRelPath {
        let clean = raw.trim().trim_start_matches('/').replace('\\', "/");
        if clean.is_empty() {
            return PcRelPath(clean);
        }
        if !self.pc_key_is_project_relative {
            // M31 (`P0-04`): Even in single-directory projects, preserve a real nested `pc/`
            // subdirectory (`pc/card.pc` at workspace `pc/pc/card.pc`) whenever `pc/<clean>`
            // already exists in the workspace or on disk so `parse_pc_rel_path` stays idempotent
            // and never redirects `pc/card.pc` to `card.pc`!
            if let Some(stripped) = clean.strip_prefix("pc/") {
                let clean_ws = format!("pc/{clean}");
                let exists_as_clean = self.workspace.read_text(&clean_ws).is_some()
                    || self
                        .pc_disk_base_dir()
                        .is_some_and(|b| b.join(&clean).exists());
                if exists_as_clean {
                    return PcRelPath(clean);
                }
                return PcRelPath(stripped.to_string());
            }
            return PcRelPath(clean);
        }
        if let Some(stripped) = clean.strip_prefix("pc/") {
            let prefixes: Vec<String> = self
                .pc_disk_base_dir()
                .map(|base| {
                    let canon_base = SessionStore::canonical_or_absolute(&base);
                    self.pc_allowed_dirs
                        .iter()
                        .filter_map(|d| {
                            let cd = SessionStore::canonical_or_absolute(d);
                            cd.strip_prefix(&canon_base)
                                .ok()
                                .map(|rel| rel.to_string_lossy().replace('\\', "/"))
                                .filter(|s| !s.is_empty())
                        })
                        .collect()
                })
                .unwrap_or_default();
            let clean_matches_dir = prefixes
                .iter()
                .any(|p| clean.starts_with(&format!("{p}/")));
            if clean_matches_dir {
                // Explicit workspace-form `"pc/pc/..."` passed to a legacy API: strip EXACTLY ONE
                // `"pc/"` only when `stripped` ALSO starts with `"pc/"` and targets an existing
                // workspace/disk file that does not exist under `"pc/{clean}"`.
                if stripped.starts_with("pc/") {
                    let clean_ws = format!("pc/{clean}");
                    let stripped_ws = format!("pc/{stripped}");
                    let exists_as_clean = self.workspace.read_text(&clean_ws).is_some()
                        || self
                            .pc_disk_base_dir()
                            .is_some_and(|b| b.join(&clean).exists());
                    let exists_as_stripped = self.workspace.read_text(&stripped_ws).is_some()
                        || self
                            .pc_disk_base_dir()
                            .is_some_and(|b| b.join(stripped).exists());
                    if !exists_as_clean && exists_as_stripped {
                        return PcRelPath(stripped.to_string());
                    }
                }
                return PcRelPath(clean);
            }
            let stripped_matches_dir = prefixes
                .iter()
                .any(|p| stripped.starts_with(&format!("{p}/")));
            if stripped_matches_dir {
                return PcRelPath(stripped.to_string());
            }
            if prefixes.iter().any(|p| p == "pc") {
                return PcRelPath(clean);
            }
            return PcRelPath(stripped.to_string());
        }
        PcRelPath(clean)
    }

    /// Convert a known workspace-namespaced `"pc/<rel>"` path into its [`PcRelPath`] by stripping
    /// EXACTLY ONE leading `"pc/"` (never guessing).
    pub(crate) fn pc_rel_from_workspace_path(&self, ws_path: &str) -> Result<PcRelPath, String> {
        let clean = ws_path.trim().trim_start_matches('/').replace('\\', "/");
        if let Some(rel) = clean.strip_prefix("pc/") {
            if rel.is_empty() {
                return Err(format!("Invalid empty workspace .pc path \"{ws_path}\"."));
            }
            return Ok(WorkspacePcPath(clean).to_pc_rel());
        }
        Err(format!(
            "Expected workspace-namespaced `pc/...` path, got \"{ws_path}\"."
        ))
    }

    /// M27/M30 (`P0-03`): Canonical string view of [`Session::parse_pc_rel_path`].
    pub(crate) fn normalize_pc_rel(&self, raw: &str) -> String {
        self.parse_pc_rel_path(raw).into_string()
    }

    /// M33 (`P0-02`): Canonicalize every client-supplied `StateOp::Pc*` path ONCE BEFORE conflict,
    /// lock, or lease admission so reconciler `FieldPath` checks and `commit_validated_state_ops`
    /// always agree on the exact target file (eliminating alias bypasses such as `pc/card.pc` vs
    /// root `card.pc`). Already-canonical replay batches (Undo/Redo/Revert/Deferred) skip this!
    pub(crate) fn canonicalize_state_op_pc_paths(&self, ops: Vec<StateOp>) -> Vec<StateOp> {
        ops.into_iter()
            .map(|op| match op {
                StateOp::Pc { path, op } => StateOp::Pc {
                    path: self.normalize_pc_rel(&path),
                    op,
                },
                StateOp::PcReplace { path, content } => StateOp::PcReplace {
                    path: self.normalize_pc_rel(&path),
                    content,
                },
                StateOp::PcRemove { path } => StateOp::PcRemove {
                    path: self.normalize_pc_rel(&path),
                },
                other => other,
            })
            .collect()
    }

    /// M27 (`P1-8`): Single canonical disk admission gate for `.pc` files across watcher and
    /// `live_draft_sync_disk_pc`: requires `.pc` extension, rejects traversal, confines to
    /// `pc_disk_base_dir`, `pc_allowed_dirs` (when configured), and server `allowed_roots`.
    pub(crate) fn validate_pc_disk_admission(
        &self,
        rel: &str,
        allowed_roots: &[PathBuf],
    ) -> Result<Option<PathBuf>, String> {
        let rel_path = Path::new(rel);
        if rel.is_empty()
            || rel_path.is_absolute()
            || has_parent_dir_component(rel_path)
            || rel_path.extension().and_then(OsStr::to_str) != Some("pc")
        {
            return Err(format!("Invalid .pc path \"{rel}\"."));
        }
        if self.is_archive_session() {
            return Ok(None);
        }
        let Some(pc_base) = self.pc_disk_base_dir() else {
            return Ok(None);
        };
        let full = pc_base.join(rel);
        // M29 (`P1-07`): Reject symlink leaves BEFORE canonicalizing so a `.pc` symlink pointing
        // to an arbitrary file (e.g. `secret.txt` or `.env`) inside the same root can never be
        // admitted, read, or overwritten through canonicalized path resolution!
        if let Ok(meta) = std::fs::symlink_metadata(&full) {
            if meta.file_type().is_symlink() {
                return Err(format!("Refusing symlink .pc path \"{rel}\"."));
            }
        }
        let Some(leaf_name) = full.file_name() else {
            return Err(format!("Invalid .pc path \"{rel}\"."));
        };
        let parent = full.parent().unwrap_or(pc_base.as_path());
        let canon_base = SessionStore::canonical_or_absolute(&pc_base);
        let canon_parent = SessionStore::canonical_or_absolute(parent);
        let safe_full = canon_parent.join(leaf_name);
        if !safe_full.starts_with(&canon_base) {
            return Err(format!("Path \"{rel}\" escapes project pc directory."));
        }
        if !self.pc_allowed_dirs.is_empty() {
            let inside_configured = self.pc_allowed_dirs.iter().any(|d| {
                let cd = SessionStore::canonical_or_absolute(d);
                safe_full.starts_with(&cd)
            });
            if !inside_configured {
                return Err(format!(
                    "Path \"{rel}\" is outside configured paperclip.dirs."
                ));
            }
        }
        if !allowed_roots.is_empty()
            && !allowed_roots
                .iter()
                .any(|r| safe_full.starts_with(&SessionStore::canonical_or_absolute(r)))
        {
            return Err(format!("Path \"{rel}\" is outside allowed workspace roots."));
        }
        Ok(Some(safe_full))
    }

    /// Canonical base directory for resolving `pc/<rel>` keys onto real filesystem paths.
    /// Shared across single-file `.pc` sessions (`pc_root_dir` = `common_root`), project folders,
    /// regeneration, disk sync, and Keep disk writes.
    pub(crate) fn pc_disk_base_dir(&self) -> Option<PathBuf> {
        if let Some(ref pc_root) = self.pc_root_dir {
            return Some(pc_root.clone());
        }
        if !self.pc_key_is_project_relative && self.pc_allowed_dirs.len() == 1 {
            return Some(self.pc_allowed_dirs[0].clone());
        }
        let sp = self.source_path.as_ref().or(self.project_root.as_ref())?;
        if sp.is_dir() {
            if sp.join("project.json").is_file() || sp.join("pc").is_dir() {
                Some(sp.join("pc"))
            } else {
                Some(sp.clone())
            }
        } else {
            // Archive files (`.dotproj`, `.dotwork`) do NOT map `pc/*` to loose files in their
            // parent directory; only directory projects and single-file `.pc` sessions (`pc_root_dir`)
            // have a canonical loose `.pc` disk base directory.
            None
        }
    }

    /// Canonical filesystem anchor used to key `~/.dotwork/history/<hash>/live-draft/`.
    /// Single-file `.pc` sessions AND archive-file sessions (`.dotproj` / `.dotwork`) key on their
    /// own `source_path` so sibling files inside one folder/repo NEVER share a draft store; folder
    /// projects key on `project_root`.
    pub(crate) fn draft_persist_anchor(&self) -> Option<&Path> {
        if self.is_inline_archive {
            return None;
        }
        if self.pc_root_dir.is_some()
            || self
                .source_path
                .as_ref()
                .is_some_and(|p| !p.is_dir() && p.extension().is_some())
        {
            return self.source_path.as_deref().or(self.project_root.as_deref());
        }
        self.project_root.as_deref().or(self.source_path.as_deref())
    }

    pub(crate) fn prepare_pc_disk_ops(
        &self,
        written: &[(String, String)],
        removed: &[String],
        allowed_roots: &[PathBuf],
    ) -> Result<(Vec<DiskBatchOp>, Vec<(String, String)>, Vec<String>, Vec<String>), String> {
        if written.is_empty() && removed.is_empty() {
            return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        }
        let Some(sp) = self.source_path.clone() else {
            return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        };
        // Archive files (`.dotproj`, `.dotwork`) do NOT persist loose `.pc` files into their
        // parent folder — only directory projects and single-file `.pc` sessions (`pc_root_dir`)
        // write loose `.pc` files to disk!
        if self.is_archive_session() {
            return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        }
        let path_allowed = |p: &Path| {
            if allowed_roots.is_empty() {
                return true;
            }
            let resolved = SessionStore::canonical_or_absolute(p);
            allowed_roots
                .iter()
                .any(|root| resolved.starts_with(&SessionStore::canonical_or_absolute(root)))
        };
        if !path_allowed(&sp) {
            return Err(format!(
                "Refusing to persist .pc changes outside allowed workspace roots: {}",
                sp.display()
            ));
        }
        // M28 (`P1-03`): All `.pc` path safety & configured-dir admission runs through `validate_pc_disk_admission`.

        let mut ops: Vec<DiskBatchOp> = Vec::new();
        let mut persisted_written: Vec<(String, String)> = Vec::new();
        let mut persisted_removed: Vec<String> = Vec::new();
        let mut persisted_paths: Vec<String> = Vec::new();

        let Some(base) = self.pc_disk_base_dir() else {
            return Err(format!(
                "Refusing to persist .pc changes: session `{}` has no canonical .pc disk root.",
                sp.display()
            ));
        };
        if !path_allowed(&base) {
            return Err(format!(
                "Refusing to persist .pc directory outside allowed roots: {}",
                base.display()
            ));
        }
        for (clean, content) in written {
            let Some(dst) = self.validate_pc_disk_admission(clean, allowed_roots)? else {
                continue;
            };
            ops.push(DiskBatchOp::Write {
                dst,
                bytes: content.as_bytes().to_vec(),
            });
            persisted_written.push((clean.clone(), content.clone()));
            persisted_paths.push(clean.clone());
        }
        for clean in removed {
            let Some(dst) = self.validate_pc_disk_admission(clean, allowed_roots)? else {
                continue;
            };
            match std::fs::symlink_metadata(&dst) {
                Ok(m) if m.is_file() => ops.push(DiskBatchOp::Remove { dst }),
                Ok(_) => {
                    return Err(format!(
                        "Refusing to remove non-regular .pc path: {}",
                        dst.display()
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(format!(
                        "Failed to inspect .pc path {} before removal: {e}",
                        dst.display()
                    ));
                }
            }
            persisted_removed.push(clean.clone());
            persisted_paths.push(clean.clone());
        }
        Ok((ops, persisted_written, persisted_removed, persisted_paths))
    }

    pub(crate) fn record_persisted_pc_flush(
        &mut self,
        persisted_written: &[(String, String)],
        persisted_removed: &[String],
    ) {
        // Update `last_flushed_disk_pc` ONLY AFTER filesystem writes/deletions succeeded.
        let now_ms = now_epoch_ms();
        const BURST_WINDOW_MS: u64 = 15_000;
        for (clean, content) in persisted_written {
            let prev_source = match self.last_flushed_disk_pc.get(clean) {
                Some(prev)
                    if prev.flushed_at_ms > 0
                        && now_ms.saturating_sub(prev.flushed_at_ms) <= BURST_WINDOW_MS
                        && prev.prev_source.is_some() =>
                {
                    prev.prev_source.clone()
                }
                Some(prev) if prev.source != *content => Some(prev.source.clone()),
                _ => self.find_pc_in_current_incarnation(clean, |r, s| r < self.rev && s != content),
            };
            self.last_flushed_disk_pc.insert(
                clean.clone(),
                DiskFlushedSnapshot {
                    rev: self.rev,
                    sha256: sha256_hex(content.as_bytes()),
                    source: content.clone(),
                    flushed_at_ms: now_ms,
                    prev_source,
                },
            );
        }
        for clean in persisted_removed {
            self.last_flushed_disk_pc.remove(clean);
        }
        // M32 (`P1-08`): Keep watcher `.pc` baselines & deep-file probe subscriptions synchronized
        // across EVERY internal `.pc` disk flush path (`write_pc_file`, `apply_workspace_transaction`,
        // `flush_workspace_diff_to_disk`, and `live_draft_save`).
        if !self.is_archive_session() {
            for (clean, _) in persisted_written {
                self.watched_disk_pc_rels.insert(clean.clone());
                self.admitted_deep_disk_pc_rels.insert(clean.clone());
            }
            for clean in persisted_removed {
                self.watched_disk_pc_rels.remove(clean);
            }
        }
    }

    /// Prune beat-keyed session maps (`beat_disk_baselines`, `beat_host_disk_images`,
    /// `beat_hydrated_meta_conflicts`) of beat IDs that were removed by history compaction so
    /// memory remains strictly bounded (`P1-8`, `P1-05`).
    pub(crate) fn prune_compacted_beat_maps(&mut self) {
        let h = self.workspace.history();
        self.beat_disk_baselines
            .retain(|beat_id, _| h.get_beat(beat_id).is_some());
        self.beat_host_disk_images
            .retain(|beat_id, _| h.get_beat(beat_id).is_some());
        self.beat_hydrated_meta_conflicts
            .retain(|beat_id, _| h.get_beat(beat_id).is_some());
    }

    /// M34 (`P1-03`): Commit a workspace transaction while routing any threshold auto-compaction
    /// strictly through [`Self::maybe_auto_compact_and_prune`] so session-owned provenance
    /// (`beat_hydrated_meta_conflicts`, `beat_host_disk_images`) is NEVER lost on auto-compaction!
    pub(crate) fn commit_workspace_preserving_provenance(
        &mut self,
        tx: WorkspaceTransaction,
    ) -> Result<TransactionCommit, String> {
        self.workspace.history_mut().begin_deferred_compaction();
        let res = self.workspace.commit(tx);
        self.maybe_auto_compact_and_prune();
        res
    }

    /// Run deferred auto-compaction and prune stale beat-keyed session maps (`P1-8`), transferring
    /// effective host disk-image provenance (`P1-15`) AND effective hydrated conflict provenance /
    /// resolution tombstones (`P1-05`) onto surviving boundary beats BEFORE pruning dropped ancestors!
    pub(crate) fn maybe_auto_compact_and_prune(&mut self) {
        self.compact_history_preserving_provenance_inner(None);
    }

    /// Explicitly compact history keeping at most `keep_unprotected` unprotected beats while
    /// preserving all host disk-image and hydrated conflict provenance on surviving boundaries.
    pub(crate) fn compact_history_preserving_provenance(&mut self, keep_unprotected: usize) -> usize {
        self.compact_history_preserving_provenance_inner(Some(keep_unprotected))
    }

    fn compact_history_preserving_provenance_inner(
        &mut self,
        explicit_keep_unprotected: Option<usize>,
    ) -> usize {
        // M35 (`P2-03`): Cheap O(1) short-circuit on ordinary commits below the compaction
        // threshold — never scan the undo stack or conflict ancestry when no compaction will run!
        if explicit_keep_unprotected.is_none() && !self.workspace.history().needs_auto_compact() {
            self.workspace.history_mut().end_deferred_compaction();
            return 0;
        }
        // M27/M35 (`P1-15`, `P1-03`): Capture complete effective host disk provenance
        // (`Published`, `PublishedDeleted`, AND `MemoryOnly`!) across undo-stack beats BEFORE
        // compaction removes intermediate beats and recomputes surviving beats' `ops`, keeping
        // shared `Arc<[u8]>` ownership with zero byte-vector copies (`P2-03`).
        let mut tracked_host_paths: std::collections::BTreeSet<String> = self
            .beat_host_disk_images
            .values()
            .flat_map(|m| m.keys().cloned())
            .collect();
        let stack_ids: Vec<String> = self.workspace.history().undo_stack().to_vec();
        {
            let h = self.workspace.history();
            for beat_id in &stack_ids {
                if let Some(beat) = h.get_beat(beat_id) {
                    for op in &beat.ops {
                        for p in op.touched_paths() {
                            if !p.starts_with("pc/") {
                                tracked_host_paths.insert(p.to_string());
                            }
                        }
                    }
                }
            }
        }
        let mut pre_compact_effective: Vec<(String, String, HostDiskProvenance)> = Vec::new();
        if !tracked_host_paths.is_empty() {
            for beat_id in &stack_ids {
                for ws_path in &tracked_host_paths {
                    if self
                        .beat_host_disk_images
                        .get(beat_id)
                        .is_some_and(|m| m.contains_key(ws_path))
                    {
                        continue;
                    }
                    if let Some(prov) = self.resolve_host_disk_provenance(beat_id, ws_path) {
                        pre_compact_effective.push((beat_id.clone(), ws_path.clone(), prov));
                    }
                }
            }
        }
        // M33 (`P1-05`): Capture effective hydrated conflict provenance (including empty `vec![]`
        // resolution tombstones!) for every beat BEFORE compaction removes intermediate ancestors!
        let mut pre_compact_conflicts: Vec<(
            String,
            Vec<crate::history_engine::CompositionConflict>,
        )> = Vec::new();
        if !self.beat_hydrated_meta_conflicts.is_empty() {
            let all_ids: Vec<String> = self
                .workspace
                .history()
                .beats()
                .iter()
                .map(|b| b.id.clone())
                .collect();
            for bid in all_ids {
                if self.beat_hydrated_meta_conflicts.contains_key(&bid) {
                    continue;
                }
                if let Some(snap) = self.resolve_beat_hydrated_meta_conflicts_snapshot(&bid) {
                    pre_compact_conflicts.push((bid, snap));
                }
            }
        }
        let prev_beat_count = self.workspace.history().beats().len();
        if let Some(keep) = explicit_keep_unprotected {
            let _ = self.workspace.history_mut().compact(keep);
        } else {
            self.workspace.history_mut().maybe_auto_compact();
        }
        let removed = prev_beat_count.saturating_sub(self.workspace.history().beats().len());
        let compacted = removed > 0;
        if compacted && !pre_compact_effective.is_empty() {
            // M35 (`P1-04`): Compare EVERY surviving beat's post-compaction resolution against its
            // pre-compaction captured HostDiskProvenance and materialize ANY difference (covering
            // beats sitting behind a surviving bookmarked `MemoryOnly` checkpoint too!).
            for (beat_id, ws_path, prov) in pre_compact_effective {
                if self.workspace.history().get_beat(&beat_id).is_none() {
                    continue;
                }
                let post_prov = self.resolve_host_disk_provenance(&beat_id, &ws_path);
                if post_prov.as_ref() != Some(&prov) {
                    self.beat_host_disk_images
                        .entry(beat_id)
                        .or_default()
                        .insert(ws_path, prov);
                }
            }
        }
        // M33 (`P1-05`): Materialize effective hydrated conflict snapshots (and empty resolution
        // tombstones) onto surviving boundary beats whose ancestors were compacted away BEFORE
        // pruning dropped beats from `beat_hydrated_meta_conflicts`!
        if compacted && !pre_compact_conflicts.is_empty() {
            let surviving_boundaries: Vec<(String, Vec<crate::history_engine::CompositionConflict>)> = {
                let h = self.workspace.history();
                pre_compact_conflicts
                    .into_iter()
                    .filter(|(bid, _)| {
                        h.get_beat(bid).is_some_and(|b| {
                            !b.compacted_ancestors.is_empty() || b.compacted_parent_hops > 0
                        })
                    })
                    .collect()
            };
            for (bid, snap) in surviving_boundaries {
                self.beat_hydrated_meta_conflicts
                    .entry(bid)
                    .or_insert(snap);
            }
        }
        self.prune_compacted_beat_maps();
        removed
    }

    /// M35 (`P1-03`): Resolve the explicit [`HostDiskProvenance`] for a non-`.pc` path at
    /// `target_beat_id` (distinguishing `Published`, `PublishedDeleted`, `MemoryOnly`, and
    /// `None` = no published lineage) without copying byte buffers.
    pub(crate) fn resolve_host_disk_provenance(
        &self,
        target_beat_id: &str,
        ws_path: &str,
    ) -> Option<HostDiskProvenance> {
        if let Some(prov) = self
            .beat_host_disk_images
            .get(target_beat_id)
            .and_then(|m| m.get(ws_path))
        {
            return Some(prov.clone());
        }
        let h = self.workspace.history();
        // If `target_beat_id` itself directly modified `ws_path` without recording a published
        // disk image, it was a memory-only edit (`write_code_file`) — preserve `MemoryOnly`!
        if let Some(beat) = h.get_beat(target_beat_id) {
            let beat_touched_path = beat
                .ops
                .iter()
                .any(|op| op.touched_paths().iter().any(|p| *p == ws_path));
            if beat_touched_path {
                return Some(HostDiskProvenance::MemoryOnly);
            }
        }
        // Otherwise walk backwards on `main`'s undo stack from `target_beat_id` to find the
        // nearest beat with a published disk image for `ws_path` (skipping `MemoryOnly` markers
        // on earlier beats because memory-only edits did not alter disk state for later beats).
        let stack = h.undo_stack();
        if let Some(pos) = stack.iter().rposition(|id| id == target_beat_id) {
            for earlier_id in stack[..pos].iter().rev() {
                if let Some(prov) = self
                    .beat_host_disk_images
                    .get(earlier_id)
                    .and_then(|m| m.get(ws_path))
                {
                    if !matches!(prov, HostDiskProvenance::MemoryOnly) {
                        return Some(prov.clone());
                    }
                }
            }
        }
        None
    }

    /// Resolve the published disk state (`Some((dst, Some(bytes)))` = file bytes, `Some((dst, None))`
    /// = missing/deleted) for a non-`.pc` path at `target_beat_id`. Returns `None` if
    /// `target_beat_id` is `MemoryOnly` (never published to disk) or has no published disk lineage.
    pub(crate) fn resolve_published_non_pc_disk_image(
        &self,
        target_beat_id: &str,
        ws_path: &str,
    ) -> Option<(PathBuf, Option<Vec<u8>>)> {
        match self.resolve_host_disk_provenance(target_beat_id, ws_path) {
            Some(HostDiskProvenance::Published { dst, bytes }) => {
                Some((dst, Some(bytes.to_vec())))
            }
            Some(HostDiskProvenance::PublishedDeleted { dst }) => Some((dst, None)),
            Some(HostDiskProvenance::MemoryOnly) | None => None,
        }
    }

    /// Compute the complete set of workspace paths affected by navigating `prev_beat_id -> current
    /// live beat`: the UNION of workspace tree differences (`tree_changed_paths`) AND any published
    /// non-`.pc` path whose disk image differs between `prev_beat_id` and `target_beat_id` (e.g.,
    /// direct Restore from a deletion beat back to an initial unloaded beat where both trees omit
    /// the path!).
    pub(crate) fn collect_nav_changed_paths(
        &self,
        prev_beat_id: &str,
        tree_changed_paths: &[String],
    ) -> Vec<String> {
        let live_view = self.workspace.history().live_view();
        let is_immutable = |ws_path: &str| {
            live_view
                .effective_doc_ref(ws_path)
                .map(|d| d.retention)
                == Some(RetentionPolicy::ImmutableSource)
        };
        let mut union: std::collections::BTreeSet<String> = tree_changed_paths
            .iter()
            .filter(|p| !is_immutable(p))
            .cloned()
            .collect();
        let target_beat_id = self.workspace.history().live_beat_id();
        for ws_path in self.last_disk_flushed_non_pc.keys() {
            // P0.3: Never schedule disk removal or overwrite of an `ImmutableSource` document
            // during history navigation (Undo/Redo/Restore)!
            if is_immutable(ws_path) {
                continue;
            }
            let prev_img = self.resolve_published_non_pc_disk_image(prev_beat_id, ws_path);
            let next_img = self.resolve_published_non_pc_disk_image(target_beat_id, ws_path);
            if prev_img != next_img {
                union.insert(ws_path.clone());
            }
        }
        union.into_iter().collect()
    }

    /// Persist any `pc/*` and previously published non-`.pc` paths touched by a history
    /// undo/redo/restore back to disk in ONE atomic, crash-recoverable batch (including paired
    /// `.pc.tsx`/`.pc.css` companion regeneration and removal), keeping `pc_rev_history`,
    /// `recent_studio_pc_hashes` (echo suppression), `last_flushed_disk_pc`, and
    /// `last_disk_flushed_non_pc` in sync with disk.
    pub(crate) fn persist_changed_workspace_pc_to_disk_checked(
        &mut self,
        changed_paths: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        pre_meta: Option<&crate::workspace_store::ProjectMetaState>,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
    ) -> Result<(Vec<String>, Option<String>), String> {
        self.persist_changed_workspace_pc_to_disk_inner(
            changed_paths,
            allowed_roots,
            expected_prior_fps,
            pre_mutation_tree_sha,
            pre_meta,
            None,
            held_persist_lock,
            false,
        )
    }

    /// M33 (`P0-03`) + Clean-break (`P0-01`): Navigation-aware disk persistence wrapper for global
    /// Undo / Redo / Restore using exact DAG authored metadata transitions (`from_beat_id -> target`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn persist_changed_workspace_pc_to_disk_for_navigation(
        &mut self,
        changed_paths: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        from_beat_id: &str,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
    ) -> Result<(Vec<String>, Option<String>), String> {
        let target_beat_id = self.workspace.history().live_beat_id().to_string();
        let (nav_pre, nav_post) = self
            .workspace
            .history()
            .navigation_meta_transition(from_beat_id, &target_beat_id);
        self.persist_changed_workspace_pc_to_disk_inner(
            changed_paths,
            allowed_roots,
            expected_prior_fps,
            pre_mutation_tree_sha,
            Some(&nav_pre),
            Some(&nav_post),
            held_persist_lock,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn persist_changed_workspace_pc_to_disk_inner(
        &mut self,
        changed_paths: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        pre_meta: Option<&crate::workspace_store::ProjectMetaState>,
        explicit_post_meta: Option<&crate::workspace_store::ProjectMetaState>,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
        preserve_redo_stack: bool,
    ) -> Result<(Vec<String>, Option<String>), String> {
        if self.is_archive_session() {
            // C6 (`P1-04`): Archive sessions skip loose-file host disk writes, but MUST still
            // record `.pc` snapshots/tombstones in `pc_incarnations` so archive Undo/Redo/Restore
            // never loses incarnation boundaries!
            let archive_clean: Vec<String> = changed_paths
                .iter()
                .filter_map(|p| p.strip_prefix("pc/").map(str::to_string))
                .collect();
            if !archive_clean.is_empty() {
                self.snapshot_pc_files_at_current_rev(&archive_clean);
            }
            return Ok((Vec::new(), None));
        }
        let mut written: Vec<(String, String)> = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        let mut touched_clean: Vec<String> = Vec::new();
        let mut non_pc_writes: Vec<(String, PathBuf, Option<Vec<u8>>)> = Vec::new();
        let target_beat_id = self.workspace.history().live_beat_id().to_string();
        let canon_root = self
            .project_root
            .as_ref()
            .map(|r| SessionStore::canonical_or_absolute(r));

        {
            let live_view = self.workspace.history().live_view();
            for full in changed_paths {
                // P0.3: NEVER delete or mutate a published `ImmutableSource` document on disk
                // during history Undo/Redo/Restore (whether under `pc/` or any non-`.pc` path)!
                if live_view.effective_doc_ref(full).map(|d| d.retention)
                    == Some(RetentionPolicy::ImmutableSource)
                {
                    continue;
                }
                if let Some(clean) = full.strip_prefix("pc/") {
                    let clean = clean.to_string();
                    touched_clean.push(clean.clone());
                    if live_view.effective_doc_ref(full).is_none() {
                        removed.push(clean);
                    } else if let Some(text) = live_view.read_text(full) {
                        written.push((clean, text));
                    } else {
                        return Err(format!(
                            "Refusing to persist non-UTF-8 Paperclip document `{full}`."
                        ));
                    }
                } else if live_draft::is_publishable_non_pc_path(full) {
                    // NEVER touch disk on Undo/Redo/Restore for non-`.pc` paths that Dotwork never
                    // flushed to disk (e.g., memory-only `write_code_file` edits on existing host files)!
                    if !self.last_disk_flushed_non_pc.contains_key(full) {
                        continue;
                    }
                    let Some((dst, target_disk_opt)) =
                        self.resolve_published_non_pc_disk_image(&target_beat_id, full)
                    else {
                        continue;
                    };
                    let canon_dst = SessionStore::canonical_or_absolute(&dst);
                    let inside_root = canon_root
                        .as_ref()
                        .is_some_and(|cr| canon_dst.starts_with(cr))
                        || (full.starts_with("engines/")
                            && self.engines_root_dir.as_ref().is_some_and(|er| {
                                canon_dst.starts_with(&SessionStore::canonical_or_absolute(er))
                            }));
                    let allowed = inside_root
                        && (allowed_roots.is_empty()
                            || allowed_roots.iter().any(|r| {
                                canon_dst.starts_with(&SessionStore::canonical_or_absolute(r))
                            }));
                    if !allowed {
                        return Err(format!(
                            "Refusing to persist `{full}` outside project/allowed roots."
                        ));
                    }
                    non_pc_writes.push((full.clone(), dst, target_disk_opt));
                }
            }
        }
        // M27 (`P0-1`, `P0-3`, `P1-11`) + M34 (`P0-01`): Plan any authored `project.json` metadata
        // delta inside the EXACT SAME atomic disk batch as `.pc`, companion, and host-file writes!
        // For navigation (`preserve_redo_stack == true`), use the target checkpoint's original
        // authored metadata (`historical_meta_for_navigation`) so repeated Undo/Redo never treats
        // previously synced peer fields as authored reversals!
        let post_meta = if let Some(explicit) = explicit_post_meta {
            explicit.clone()
        } else if preserve_redo_stack {
            self.workspace
                .history()
                .historical_meta_for_navigation(&target_beat_id)
                .cloned()
                .unwrap_or_else(|| {
                    self.workspace
                        .history()
                        .live_view()
                        .tree_snapshot()
                        .meta
                        .clone()
                })
        } else {
            self.workspace
                .history()
                .live_view()
                .tree_snapshot()
                .meta
                .clone()
        };
        let proj_meta_planned = if let Some(pre_m) = pre_meta {
            live_draft::prepare_project_json_meta_disk_op_with_mode(
                self,
                pre_m,
                &post_meta,
                allowed_roots,
                preserve_redo_stack,
            )?
        } else {
            None
        };
        if written.is_empty()
            && removed.is_empty()
            && non_pc_writes.is_empty()
            && proj_meta_planned.is_none()
        {
            return Ok((Vec::new(), None));
        }
        let (mut batch_ops, persisted_written, persisted_removed, persisted_pc) =
            self.prepare_pc_disk_ops(&written, &removed, allowed_roots)?;
        // Regenerate or remove paired `.pc.tsx`/`.pc.css` companions INSIDE the same atomic batch,
        // failing closed on compile errors or externally modified companions (P0-3)!
        let (companion_ops, removed_companions, restored_companions, companion_expected_fps) =
            live_draft::prepare_companion_disk_ops(
                self,
                &written,
                &removed,
                None,
                allowed_roots,
                pre_mutation_tree_sha,
            )?;
        batch_ops.extend(companion_ops);
        for (_, dst, maybe_bytes) in &non_pc_writes {
            match maybe_bytes {
                Some(bytes) => batch_ops.push(DiskBatchOp::Write {
                    dst: dst.clone(),
                    bytes: bytes.clone(),
                }),
                None => batch_ops.push(DiskBatchOp::Remove { dst: dst.clone() }),
            }
        }
        let mut flushed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)> = None;
        let mut proj_meta_prior: Option<(PathBuf, String)> = None;
        if let Some(planned) = proj_meta_planned {
            if let Some((op, canon_manifest, prior_fp)) = planned.disk_op {
                batch_ops.push(op);
                proj_meta_prior = Some((canon_manifest, prior_fp));
            }
            flushed_project_manifest = Some((planned.next_manifest, planned.next_fp));
        }
        let merged_expected_fps = if expected_prior_fps.is_some()
            || !companion_expected_fps.is_empty()
            || proj_meta_prior.is_some()
        {
            let mut m = expected_prior_fps.cloned().unwrap_or_default();
            for (k, v) in &companion_expected_fps {
                m.entry(k.clone()).or_insert_with(|| v.clone());
            }
            if let Some((canon_manifest, prior_fp)) = &proj_meta_prior {
                m.entry(canon_manifest.clone())
                    .or_insert_with(|| prior_fp.clone());
            }
            Some(m)
        } else {
            None
        };
        let tx_dir = self
            .draft_persist_anchor()
            .map(|root| live_draft::live_draft_persist_dir(root).join("disk-tx"));
        let tx_journal = match (tx_dir.as_deref(), held_persist_lock) {
            (Some(dir), Some(lock)) => Some((dir, lock)),
            (Some(_), None) if !batch_ops.is_empty() => {
                return Err(
                    "Internal error: journaled workspace disk persistence requires a held PersistDirLock."
                        .to_string(),
                );
            }
            _ => None,
        };
        let durability_warning = if batch_ops.is_empty() {
            None
        } else {
            apply_disk_batch_atomic_with_journal_checked(
                &batch_ops,
                tx_journal,
                merged_expected_fps.as_ref(),
            )?
        };
        if let Some(updated_manifest) = flushed_project_manifest {
            self.sync_live_meta_from_manifest_with_mode(&updated_manifest.0, preserve_redo_stack);
            self.observed_project_manifest = Some(updated_manifest);
        }
        self.record_persisted_companion_fps(&batch_ops);
        for (rel, ext) in removed_companions {
            self.removed_pc_companions
                .entry(rel)
                .or_default()
                .insert(ext);
        }
        for (rel, ext) in restored_companions {
            if let Some(set) = self.removed_pc_companions.get_mut(&rel) {
                set.remove(&ext);
                if set.is_empty() {
                    self.removed_pc_companions.remove(&rel);
                }
            }
        }
        self.record_persisted_pc_flush(&persisted_written, &persisted_removed);
        // M32 (`P1-08`): Advance watcher baselines & durable deep-file probe subscriptions on
        // internal disk publication so subsequent unpublished Studio edits before the next poll
        // are never overwritten by the watcher!
        if !self.is_archive_session() {
            for (rel, _) in &persisted_written {
                self.watched_disk_pc_rels.insert(rel.clone());
                self.admitted_deep_disk_pc_rels.insert(rel.clone());
            }
            for rel in &persisted_removed {
                self.watched_disk_pc_rels.remove(rel);
            }
        }
        for (ws_path, dst, maybe_bytes) in &non_pc_writes {
            let fp = match maybe_bytes {
                Some(bytes) => sha256_hex(bytes),
                None => "__MISSING__".to_string(),
            };
            self.last_disk_flushed_non_pc
                .insert(ws_path.clone(), fp.clone());
            self.initial_host_disk_fps
                .insert(SessionStore::canonical_or_absolute(dst), fp.clone());
            if !self.is_archive_session()
                && (ws_path.starts_with("code/") || ws_path.starts_with("engines/"))
            {
                if maybe_bytes.is_some() {
                    self.watched_disk_code_fps.insert(ws_path.clone(), fp);
                    self.admitted_deep_disk_code_paths.insert(ws_path.clone());
                } else {
                    self.watched_disk_code_fps.remove(ws_path);
                }
            }
        }
        let hashes: Vec<(String, String)> = written
            .iter()
            .map(|(clean, text)| (clean.clone(), sha256_hex(text.as_bytes())))
            .collect();
        channel_ops::record_studio_pc_hashes(self, hashes, &removed);
        self.snapshot_pc_files_at_current_rev(&touched_clean);
        for clean in &persisted_pc {
            if let Some(snap) = self.last_flushed_disk_pc.get_mut(clean) {
                snap.prev_source = None;
                snap.flushed_at_ms = 0;
            }
        }
        Ok((persisted_pc, durability_warning))
    }

    /// Record updated companion fingerprints into `tracked_companion_disk_fps` after a disk batch
    /// succeeds, so subsequent updates detect any post-flush manual edits to `.pc.tsx`/`.pc.css`.
    pub(crate) fn last_style_id(&self) -> Option<&str> {
        self.last_style_id.as_deref()
    }

    pub(crate) fn set_last_style_id(&mut self, id: Option<String>) {
        self.last_style_id = id;
    }

    pub(crate) fn record_persisted_companion_fps(&mut self, ops: &[DiskBatchOp]) {
        for op in ops {
            match op {
                DiskBatchOp::Write { dst, bytes } => {
                    let s = dst.to_string_lossy();
                    if s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                        self.tracked_companion_disk_fps.insert(
                            SessionStore::canonical_or_absolute(dst),
                            sha256_hex(bytes),
                        );
                    }
                }
                DiskBatchOp::Remove { dst } => {
                    let s = dst.to_string_lossy();
                    if s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                        self.tracked_companion_disk_fps.insert(
                            SessionStore::canonical_or_absolute(dst),
                            "__MISSING__".to_string(),
                        );
                    }
                }
            }
        }
    }

    /// Seed initial companion (`.pc.tsx`/`.pc.css`) and bounded non-`.pc` host-file disk
    /// baselines at session open for directory-backed sessions, accurately tracking any unreadable,
    /// skipped, symlinked, depth-exceeded, or oversized paths instead of one coarse boolean (P2.1).
    pub(crate) fn seed_initial_disk_baselines(&mut self) {
        if self.is_archive_session() {
            return;
        }
        fn walk_bounded(
            root: &Path,
            depth: usize,
            max_depth: usize,
            budget: &mut usize,
            budget_exhausted: &mut bool,
            unscanned_dirs: &mut std::collections::BTreeSet<PathBuf>,
            unscanned_files: &mut std::collections::BTreeSet<PathBuf>,
            out: &mut Vec<PathBuf>,
        ) {
            if depth > max_depth {
                unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                return;
            }
            if *budget == 0 {
                *budget_exhausted = true;
                unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                return;
            }
            let Ok(rd) = std::fs::read_dir(root) else {
                unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                return;
            };
            for entry_res in rd {
                let Ok(entry) = entry_res else {
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                    continue;
                };
                if *budget == 0 {
                    *budget_exhausted = true;
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                    break;
                }
                let p = entry.path();
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if matches!(
                    name_str.as_ref(),
                    ".git" | "node_modules" | "target" | "dist" | ".next" | ".dotwork" | "build" | ".turbo"
                ) {
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(&p));
                    continue;
                }
                let Ok(ft) = entry.file_type() else {
                    unscanned_files.insert(SessionStore::canonical_or_absolute(&p));
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(&p));
                    continue;
                };
                if ft.is_symlink() {
                    let canon = SessionStore::canonical_or_absolute(&p);
                    unscanned_files.insert(canon.clone());
                    unscanned_dirs.insert(canon);
                    continue;
                }
                if ft.is_dir() {
                    walk_bounded(
                        &p,
                        depth + 1,
                        max_depth,
                        budget,
                        budget_exhausted,
                        unscanned_dirs,
                        unscanned_files,
                        out,
                    );
                } else if ft.is_file() {
                    *budget = budget.saturating_sub(1);
                    out.push(p);
                }
            }
        }
        if let Some(pc_base) = self.pc_disk_base_dir() {
            if pc_base.is_dir() {
                let mut budget = 1000usize;
                let mut comp_trunc = false;
                let mut comp_unscanned_dirs = std::collections::BTreeSet::new();
                let mut comp_unscanned_files = std::collections::BTreeSet::new();
                let mut files = Vec::new();
                walk_bounded(
                    &pc_base,
                    0,
                    6,
                    &mut budget,
                    &mut comp_trunc,
                    &mut comp_unscanned_dirs,
                    &mut comp_unscanned_files,
                    &mut files,
                );
                for p in files {
                    let s = p.to_string_lossy();
                    if s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                        if let Ok(meta) = std::fs::metadata(&p) {
                            if meta.len() <= 4 * 1024 * 1024 {
                                if let Ok(bytes) = std::fs::read(&p) {
                                    self.tracked_companion_disk_fps.insert(
                                        SessionStore::canonical_or_absolute(&p),
                                        sha256_hex(&bytes),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut scan_roots: Vec<PathBuf> = Vec::new();
        if let Some(ref cr) = self.code_root_dir {
            if cr.is_dir() {
                scan_roots.push(cr.clone());
            }
        }
        if let Some(ref er) = self.engines_root_dir {
            if er.is_dir() {
                scan_roots.push(er.clone());
            }
        }
        if let Some(pr) = self.project_root.as_ref().or(self.source_path.as_ref()) {
            if pr.is_dir() && !scan_roots.contains(pr) {
                scan_roots.push(pr.clone());
            }
        }
        let mut budget = 2000usize;
        let mut budget_exhausted = false;
        let mut unscanned_dirs = std::collections::BTreeSet::new();
        let mut unscanned_files = std::collections::BTreeSet::new();
        for root in scan_roots {
            let mut files = Vec::new();
            walk_bounded(
                &root,
                0,
                5,
                &mut budget,
                &mut budget_exhausted,
                &mut unscanned_dirs,
                &mut unscanned_files,
                &mut files,
            );
            for p in files {
                let s = p.to_string_lossy();
                if s.ends_with(".pc") || s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                    continue;
                }
                let canon = SessionStore::canonical_or_absolute(&p);
                match std::fs::metadata(&p) {
                    Ok(meta) if meta.len() <= 2 * 1024 * 1024 => match std::fs::read(&p) {
                        Ok(bytes) => {
                            self.initial_host_disk_fps
                                .entry(canon)
                                .or_insert_with(|| sha256_hex(&bytes));
                        }
                        Err(_) => {
                            unscanned_files.insert(canon);
                        }
                    },
                    Ok(_) | Err(_) => {
                        // P2.1: Only mark THIS specific oversized/unreadable file as unscanned
                        // rather than tainting unrelated paths across the whole repo!
                        unscanned_files.insert(canon);
                    }
                }
            }
        }
        self.initial_host_scan_complete = !budget_exhausted;
        self.initial_host_unscanned_dirs = unscanned_dirs;
        self.initial_host_unscanned_files = unscanned_files;
    }

    /// M33 (`P2-01`): Centralized idle-stream cleanup across expiry, abort, preview, and commit
    /// completion: evicts buffers past `STREAM_IDLE_TTL_MS` AND prunes idle `stream_slot_gens`
    /// whenever the map exceeds 256 entries so generation tracking stays strictly bounded!
    pub(crate) fn prune_idle_stream_slots(&mut self, now_ms: u64) {
        self.streaming_pc_buffers
            .retain(|_, b| now_ms.saturating_sub(b.updated_at_ms) <= STREAM_IDLE_TTL_MS);
        if self.stream_slot_gens.len() > 256 {
            let mut active_slots: std::collections::HashSet<(String, String)> = self
                .streaming_pc_buffers
                .keys()
                .map(|k| (k.actor_id().to_string(), k.stream_id().to_string()))
                .collect();
            for slot in &self.committing_stream_slots {
                active_slots.insert(slot.clone());
            }
            self.stream_slot_gens
                .retain(|k, _| active_slots.contains(k));
        }
    }

    /// Evict abandoned live-streaming buffers past `STREAM_IDLE_TTL_MS` and drop `live_html_cache`
    /// once no active streams remain.
    pub(crate) fn evict_expired_streams(&mut self, now_ms: u64) {
        self.prune_idle_stream_slots(now_ms);
        if self.streaming_pc_buffers.is_empty() {
            self.clear_live_html_cache();
        }
    }

    pub fn has_live_html_cache(&self) -> bool {
        !self.live_html_cache.is_empty()
    }

    pub fn live_html_cache_public(&self) -> Option<&BTreeMap<String, paperclip_html::HtmlCssOutput>> {
        self.live_html_cache
            .get(crate::projection::PUBLIC_AUDIENCE_KEY)
    }

    pub fn live_html_cache_for(
        &self,
        audience_key: &str,
    ) -> Option<&BTreeMap<String, paperclip_html::HtmlCssOutput>> {
        self.live_html_cache.get(audience_key)
    }

    pub fn clear_live_html_cache(&mut self) {
        self.live_html_cache.clear();
    }

    pub fn bump_manifest_version(&mut self) {
        self.manifest_version = self.manifest_version.saturating_add(1);
    }

    /// Bump `projection_gen` (and `manifest_version`) whenever same-tree projection inputs change
    /// (fonts, global styles, token prefix, compiler flags, preview, roles, config, leases).
    pub fn bump_projection_gen(&mut self) {
        self.projection_gen = self.projection_gen.saturating_add(1);
        self.manifest_version = self.manifest_version.saturating_add(1);
        self.compile_cache.clear();
        self.draft_compile_cache.lock().clear();
    }

    /// Construct the complete 9-tuple [`CompileCacheKey`] for a `.pc` compile (Gate B15).
    #[allow(clippy::too_many_arguments)]
    pub fn compile_cache_key(
        &self,
        authority_instance_id: &str,
        pc_rel: &str,
        resolved_ref: &str,
        effective_tree_sha256: &str,
        css_import_path: Option<&str>,
        emit_dev_provenance: bool,
        token_prefix: Option<&str>,
    ) -> CompileCacheKey {
        CompileCacheKey {
            authority_instance_id: authority_instance_id.to_string(),
            workspace_incarnation: self.incarnation,
            pc_rel: pc_rel.to_string(),
            resolved_ref: resolved_ref.to_string(),
            effective_tree_sha256: effective_tree_sha256.to_string(),
            projection_gen: self.projection_gen,
            css_import_path: css_import_path.map(str::to_string),
            emit_dev_provenance,
            token_prefix: token_prefix.map(str::to_string),
        }
    }

    /// Compose all currently active live-streaming buffers into per-file [`paperclip::Document`]
    /// overlays without mutating committed workspace state.
    ///
    /// - Whole-file buffers (`component_name: None`) apply in recency order.
    /// - Component-scoped slice buffers (`component_name: Some(name)`) compose deterministically
    ///   (sorted by `component_name`, then `stream_id`) onto the latest committed `Document` for
    ///   `path` (or the latest whole-file stream if one is active), so N parallel workers
    ///   streaming into the same file never overwrite each other, never jitter artboard order,
    ///   and never clobber concurrent human edits.
    pub(crate) fn compose_streaming_overlays(&self) -> BTreeMap<String, paperclip::Document> {
        let mut whole_by_path: BTreeMap<String, Vec<&StreamPcBuffer>> = BTreeMap::new();
        let mut slices_by_path: BTreeMap<String, Vec<&StreamPcBuffer>> = BTreeMap::new();
        let mut all_paths: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

        for buf in self.streaming_pc_buffers.values() {
            let norm = paperclip::semantic::normalize_path(&buf.path);
            all_paths.insert(norm.clone());
            if buf.component_name.is_some() {
                slices_by_path.entry(norm).or_default().push(buf);
            } else {
                whole_by_path.entry(norm).or_default().push(buf);
            }
        }

        let mut overlays = BTreeMap::new();
        for norm in all_paths {
            let mut base_doc: Option<paperclip::Document> = None;

            if let Some(mut wholes) = whole_by_path.remove(&norm) {
                wholes.sort_by_key(|b| (b.updated_at_ms, b.stream_id.as_str()));
                for buf in wholes {
                    if let Some(ref doc) = buf.parsed {
                        base_doc = Some(doc.clone());
                    } else if let Ok((doc, _)) =
                        paperclip::parse_document_streaming(&buf.content, &buf.path)
                    {
                        base_doc = Some(doc);
                    }
                }
            }

            if let Some(mut slices) = slices_by_path.remove(&norm) {
                // Deterministic order by component name so parallel workers never swap DOM order!
                slices.sort_by(|a, b| {
                    a.component_name
                        .as_deref()
                        .cmp(&b.component_name.as_deref())
                        .then_with(|| a.stream_id.cmp(&b.stream_id))
                });

                let mut composed = base_doc
                    .or_else(|| {
                        let committed = self.workspace.read_text(&format!("pc/{norm}"))?;
                        paperclip::parse_document(&committed, &norm)
                            .ok()
                            .or_else(|| {
                                paperclip::parse_document_streaming(&committed, &norm)
                                    .ok()
                                    .map(|(d, _)| d)
                            })
                    })
                    .unwrap_or_else(|| {
                        let first_target = slices
                            .iter()
                            .find_map(|b| b.parsed.as_ref().and_then(|d| d.target.clone()));
                        paperclip::Document {
                            target: first_target,
                            ..Default::default()
                        }
                    });

                for buf in slices {
                    let Some(ref slice_doc) = buf.parsed else {
                        continue;
                    };
                    for imp in &slice_doc.imports {
                        if !composed
                            .imports
                            .iter()
                            .any(|e| e.namespace == imp.namespace || e.path == imp.path)
                        {
                            composed.imports.push(imp.clone());
                        }
                    }
                    let target_name = buf.component_name.as_deref();
                    let comp = target_name
                        .and_then(|n| slice_doc.components.iter().find(|c| c.name == n))
                        .or_else(|| slice_doc.components.first());
                    if let Some(comp) = comp {
                        if let Some(existing) = composed
                            .components
                            .iter_mut()
                            .find(|c| c.name == comp.name)
                        {
                            *existing = comp.clone();
                        } else {
                            composed.components.push(comp.clone());
                        }
                    }
                }
                overlays.insert(norm, composed);
            } else if let Some(doc) = base_doc {
                overlays.insert(norm, doc);
            }
        }
        overlays
    }

    /// Pre-parsed [`paperclip::Document`] overlays for all active non-expired live streams.
    pub(crate) fn active_streaming_overlays(
        &mut self,
        now_ms: u64,
    ) -> BTreeMap<String, paperclip::Document> {
        self.evict_expired_streams(now_ms);
        self.compose_streaming_overlays()
    }

    /// Committed `pc/` files overlaid with any active tolerant-parsed live-streaming buffers
    /// (composing per-slice streams deterministically onto the latest committed AST).
    pub(crate) fn effective_pc_files(&self) -> BTreeMap<String, String> {
        let mut files = self.workspace.text_map_under("pc/");
        for (norm, doc) in self.compose_streaming_overlays() {
            files.insert(norm, paperclip::serialize_document(&doc));
        }
        files
    }

    /// Re-resolve every HTML Room comment anchor against the current committed `.pc` files.
    /// Marks anchors `orphaned = true` when their file or component no longer exists instead of
    /// letting pins silently drift onto unrelated nodes.
    pub(crate) fn reconcile_room_anchors(&mut self) -> bool {
        if !self
            .room
            .threads
            .values()
            .any(|t| matches!(t.anchor, Some(ThreadAnchor::Html { .. })))
        {
            return false;
        }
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
                source_file,
                component,
                source_id_hint,
                orphaned,
                ..
            }) = thread.anchor.as_mut()
            else {
                continue;
            };
            let clean_file = file.trim_start_matches('/').trim_start_matches("pc/");
            let clean_source_file = source_file
                .as_deref()
                .map(|f| f.trim_start_matches('/').trim_start_matches("pc/"))
                .filter(|f| !f.is_empty());
            let matched = if !clean_file.is_empty() {
                components_by_file.get(clean_file).and_then(|comps| {
                    if component.is_empty() {
                        Some(true)
                    } else {
                        comps.iter().find(|(name, _)| name == component).map(|(_, ids)| {
                            if let Some(hint) = source_id_hint.as_deref() {
                                let hint_exists_in_entry = ids.iter().any(|id| id == hint);
                                let hint_exists_in_source = clean_source_file
                                    .and_then(|sf| components_by_file.get(sf))
                                    .is_some_and(|src_comps| {
                                        src_comps
                                            .iter()
                                            .any(|(_, sids)| sids.iter().any(|id| id == hint))
                                    });
                                if !hint_exists_in_entry && !hint_exists_in_source {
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

    /// Class A authored/imported `preview.png` document inside the versioned Merkle tree.
    pub(crate) fn authored_preview_png(&self) -> Option<Vec<u8>> {
        self.workspace.read_bytes("preview.png").map(|b| b.to_vec())
    }

    /// Resolve effective preview PNG for public observation/export: checks Class B audience-scoped
    /// runtime `PreviewCache` for the current `live_tree_sha256` first, then falls back to Class A
    /// authored `preview.png` (and latest public runtime capture if offline).
    pub(crate) fn preview_png(&self) -> Option<Vec<u8>> {
        let tree_sha = self.workspace.history().live_tree_sha256();
        self.preview_cache
            .get(self.incarnation, "public", crate::history_engine::MAIN_REF, tree_sha)
            .or_else(|| self.authored_preview_png())
            .or_else(|| {
                self.preview_cache.get_latest_for_audience(
                    self.incarnation,
                    "public",
                    crate::history_engine::MAIN_REF,
                )
            })
    }

    /// Store a Class B ephemeral runtime viewport PNG strictly inside audience-scoped
    /// [`PreviewCache`] — ZERO mutation to `live_docs`, `live_tree_sha256`, or `main_rev`
    /// (Gates A5 & B7!).
    pub(crate) fn set_runtime_preview_png(&self, audience_key: &str, ref_name: &str, bytes: &[u8]) {
        let tree_sha = self
            .workspace
            .history()
            .resolve_ref(ref_name)
            .and_then(|bid| self.workspace.history().get_beat(bid))
            .map(|b| b.tree_sha256.as_str())
            .unwrap_or_else(|| self.workspace.history().live_tree_sha256());
        self.preview_cache
            .put(self.incarnation, audience_key, ref_name, tree_sha, bytes);
    }

    fn capture_meta(&self) -> ProjectMetaState {
        self.capture_meta_with(None, None)
    }

    pub(super) fn capture_meta_with(
        &self,
        designs_override: Option<&[SessionDesign]>,
        pc_entries_override: Option<&[PcEntrypoint]>,
    ) -> ProjectMetaState {
        let designs = designs_override.unwrap_or(&self.designs);
        let pc_entries = pc_entries_override.unwrap_or(&self.pc_entries);
        let design_states = designs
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
            pc_entries: pc_entries.to_vec(),
            design_states,
            design_membership: self.workspace.meta().design_membership.clone(),
        }
    }

    fn apply_meta(&mut self, meta: &ProjectMetaState) {
        self.engine = meta.engine.clone();
        self.render_module_id = meta.render_module_id.clone();
        self.active_design_id = meta.active_design_id.clone();
        self.last_style_id = meta.last_style_id.clone();
        self.pc_entries = meta.pc_entries.clone();
        // C9 (`P1-04`): Restore any archived `SessionDesign` present in `meta.design_states` and
        // archive any live `SessionDesign` absent from `meta.design_states` (when design_states is
        // populated or designs were previously removed) so Undo/Redo of `design.remove` is exact!
        if !self.removed_designs.is_empty() {
            for id in meta.design_states.keys() {
                if !self.designs.iter().any(|d| d.id == *id) {
                    if let Some(restored) = self.removed_designs.remove(id) {
                        self.designs.push(restored);
                    }
                }
            }
            if !meta.design_states.is_empty() {
                let mut kept = Vec::with_capacity(self.designs.len());
                for d in self.designs.drain(..) {
                    if meta.design_states.contains_key(&d.id) {
                        kept.push(d);
                    } else {
                        self.removed_designs.insert(d.id.clone(), d);
                    }
                }
                self.designs = kept;
            }
        }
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
        let allow_meta_mutation = matches!(
            reason,
            WorkspaceChangeReason::Commit | WorkspaceChangeReason::Restore
        );
        self.run_reactors_with_meta_policy(reactors, changed_paths, reason, allow_meta_mutation)
    }

    /// Execute workspace reactors with an explicit metadata-mutation policy:
    /// - `allow_meta_mutation = true` (new `Commit` / `Keep` / `history_apply` beats): applies
    ///   reactor-derived `pc_entries`, `inferred_engine`, and `skin_param_updates` to both
    ///   `Session` fields and authoritative `self.workspace.meta()` so they can be lock-checked
    ///   and persisted atomically before any host disk write.
    /// - `allow_meta_mutation = false` (`Undo` / `Redo` / `restore_history` checkpoint navigation):
    ///   rebuilds derived runtime projections (`html_cache`, `mount_index`, bundler events) while
    ///   preserving the restored historical beat's authoritative `self.workspace.meta()` verbatim
    ///   (zero session-vs-history divergence, fixing C6 `P1-04`).
    pub(super) fn run_reactors_with_meta_policy(
        &mut self,
        reactors: &WorkspaceReactorRegistry,
        changed_paths: &[String],
        reason: WorkspaceChangeReason,
        allow_meta_mutation: bool,
    ) -> ReactorReport {
        let prev_pc_entries = self.pc_entries.clone();
        let mut report = {
            let mut ctx = ReactorContext {
                workspace: &mut self.workspace,
                html_cache: &mut self.html_cache,
                pc_ast_cache: self.pc_ast_cache.get_mut(),
                pc_entries: &mut self.pc_entries,
                mount_index: &mut self.mount_index,
                project_root: self.project_root.as_deref(),
                current_engine: self.engine.as_deref(),
                rev: self.rev,
                reason,
            };
            reactors.react(&mut ctx, changed_paths)
        };
        self.reconcile_live_html_after_commit(&mut report);
        if !allow_meta_mutation {
            // Pure checkpoint navigation MUST NOT let reactors mutate `pc_entries`, `engine`, or
            // `d.params` away from the restored beat's authoritative `workspace.meta()`!
            self.pc_entries = prev_pc_entries;
            return report;
        }
        let mut meta_dirty = self.pc_entries != prev_pc_entries;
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
        if meta_dirty {
            let updated_meta = self.capture_meta();
            self.workspace.update_current_meta(updated_meta);
        }
        report
    }

    /// Enforce the Client-View Diff Invariant across commits while live streaming is active:
    ///
    /// Whenever `self.live_html_cache` is `Some(...)`, connected Studio clients' DOMs currently
    /// display `live_html_cache` rather than committed `self.html_cache`.
    /// - If sibling streams are STILL active: keep committed `self.html_cache` pure while diffing
    ///   `live_html_cache` against `[new committed + remaining active streams]` so sibling
    ///   streaming components NEVER blink or vanish when one slice commits or the human edits.
    /// - If the last active stream just cleared: bridge connected clients smoothly from
    ///   `prev_live -> new committed html_cache` (zero duplicate nodes / index mismatch), then
    ///   drop `self.live_html_cache`.
    fn reconcile_live_html_after_commit(&mut self, report: &mut ReactorReport) {
        if self.live_html_cache.is_empty() {
            return;
        }
        let now = now_epoch_ms();
        self.prune_idle_stream_slots(now);

        let mut canvas_set = std::collections::BTreeSet::new();
        for k in report.html_outputs_by_canvas.keys() {
            canvas_set.insert(k.clone());
        }
        for k in report.html_patches_by_canvas.keys() {
            canvas_set.insert(k.clone());
        }
        let canvases: Vec<String> = canvas_set.into_iter().collect();
        if canvases.is_empty() {
            if self.streaming_pc_buffers.is_empty() {
                self.live_html_cache.clear();
            }
            return;
        }

        if !self.streaming_pc_buffers.is_empty() {
            let overlays = self.compose_streaming_overlays();
            let live_view = self.workspace.history().live_view();
            let live_cache = self
                .live_html_cache
                .entry(crate::projection::PUBLIC_AUDIENCE_KEY.to_string())
                .or_insert_with(|| self.html_cache.clone());
            let batch = crate::workspace_reactors::lower_and_diff_html_entries_with_overlays(
                &live_view,
                &canvases,
                live_cache,
                self.pc_ast_cache.get_mut(),
                &overlays,
            );
            report.html_output = batch.html_output;
            report.html_outputs_by_canvas = batch.html_outputs_by_canvas;
            report.html_patches = batch.html_patches;
            report.html_patches_by_canvas = batch.html_patches_by_canvas;
            for env in batch.live_envelopes {
                if !report.live_envelopes.iter().any(|e| e.file == env.file) {
                    report.live_envelopes.push(env);
                }
            }
        } else {
            let prev_live = self
                .live_html_cache
                .remove(crate::projection::PUBLIC_AUDIENCE_KEY)
                .unwrap_or_default();
            self.live_html_cache.clear();
            let mut bridged_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>> =
                BTreeMap::new();
            let mut first_patches: Option<Vec<paperclip_html::HtmlPatch>> = None;
            for canvas in &canvases {
                let Some(committed_out) = self.html_cache.get(canvas) else {
                    continue;
                };
                let patches = match prev_live.get(canvas) {
                    Some(ephemeral_out) => paperclip_html::diff_html(ephemeral_out, committed_out),
                    None => report
                        .html_patches_by_canvas
                        .get(canvas)
                        .cloned()
                        .unwrap_or_default(),
                };
                if !patches.is_empty() && first_patches.is_none() {
                    first_patches = Some(patches.clone());
                }
                // Always record the bridged canvas key (even when `patches` is empty `[]`) and
                // strip any stale cold `html_outputs_by_canvas` entry so Studio knows the client
                // DOM is already in exact sync and does NOT fall back to HTTP `compilePcFile` +
                // full Shadow DOM teardown!
                bridged_by_canvas.insert(canvas.clone(), patches);
                report.html_outputs_by_canvas.remove(canvas);
            }
            if report.html_outputs_by_canvas.is_empty() {
                report.html_output = None;
            }
            report.html_patches = first_patches;
            report.html_patches_by_canvas = bridged_by_canvas;
        }

        for ev in &mut report.events {
            if ev.event_type == "pc_updated" {
                if let Some(obj) = ev.payload.as_object_mut() {
                    obj.insert("htmlOutput".into(), json!(report.html_output));
                    obj.insert(
                        "htmlOutputsByCanvas".into(),
                        json!(report.html_outputs_by_canvas),
                    );
                    obj.insert(
                        "htmlPatches".into(),
                        if report.html_patches_by_canvas.is_empty() {
                            json!(report.html_patches)
                        } else {
                            Value::Null
                        },
                    );
                    obj.insert(
                        "htmlPatchesByCanvas".into(),
                        json!(report.html_patches_by_canvas),
                    );
                    obj.insert("liveEnvelopes".into(), json!(report.live_envelopes));
                }
            }
        }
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
            .room
            .legacy_conversation_summary()
            .into_iter()
            .map(|(thread, count, last_at_ms)| {
                json!({
                    "thread": thread,
                    "count": count,
                    "lastAtMs": last_at_ms,
                })
            })
            .collect();

        let pc_paths: Vec<String> = self
            .workspace
            .list_prefix("pc/")
            .into_iter()
            .filter_map(|(p, _)| p.strip_prefix("pc/").map(str::to_string))
            .collect();
        let active_pc_path =
            pc_live::resolve_pc_entry_path_from_paths(&self.pc_entries, &pc_paths, None).ok();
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
        let custom_engines: Vec<Value> = if engine_paths.is_empty() {
            Vec::new()
        } else {
            pc_live::custom_engines_summary(&self.workspace.text_map_under("engines/"))
        };

        let active_target_id: Option<String> = self
            .pc_entries
            .iter()
            .find(|e| e.active)
            .or_else(|| self.pc_entries.first())
            .map(|e| e.target.clone())
            .or_else(|| match self.engine.as_deref() {
                Some("render-module") => Some("dotwork/skin".to_string()),
                Some("html") => Some("html".to_string()),
                Some("particle") => Some("dotwork/brushwork".to_string()),
                Some(other) => Some(other.to_string()),
                None => None,
            });

        let active_pc_disk = active_pc_path.as_deref().and_then(|rel| {
            let clean = rel.trim_start_matches('/').trim_start_matches("pc/");
            if let Some(ref root) = self.project_root {
                let c = root.join(clean);
                if c.is_file() {
                    return Some(c);
                }
            }
            if let Some(ref src) = self.source_path {
                if src.is_file() {
                    return Some(src.clone());
                }
                let c = src.join(clean);
                if c.is_file() {
                    return Some(c);
                }
            }
            None
        });
        let surface_runner = active_target_id
            .as_deref()
            .and_then(|tid| crate::surface_runner::describe_runner(tid, active_pc_disk.as_deref()));

        let dw_surface_cfg = self
            .project_root
            .as_deref()
            .or_else(|| {
                self.source_path
                    .as_deref()
                    .map(|p| if p.is_dir() { p } else { p.parent().unwrap_or(p) })
            })
            .map(|root| dotwork_env::load_confined_project_config(root).1);
        let surface_web = if let Some(ref managed) = self.managed_web_stage {
            Some(json!({
                "stageUrl": managed.stage_url,
                "sandbox": dw_surface_cfg.as_ref().and_then(|c| c.surface.web.sandbox.clone()),
                "managed": true,
            }))
        } else {
            dw_surface_cfg.and_then(|cfg| {
                cfg.surface.web.stage_url.map(|stage_url| {
                    json!({
                        "stageUrl": stage_url,
                        "sandbox": cfg.surface.web.sandbox,
                    })
                })
            })
        };

        json!({
            "sessionId": self.id,
            "title": self.title,
            "engine": self.engine,
            "targetId": active_target_id,
            "surfaceRunner": surface_runner,
            "surfaceWeb": surface_web,
            "renderModuleId": self.render_module_id,
            "activePcPath": active_pc_path,
            "rev": self.rev,
            "activeDesignId": self.active_design_id,
            "canUndo": self.workspace.can_undo(),
            "canRedo": self.workspace.can_redo(),
            "historyCursor": self.workspace.history_cursor(),
            "history": self.workspace.history_summaries(),
            "focus": self.focus.lean_presence(),
            "awareness": self
                .roster
                .read()
                .to_participant_presences(now_epoch_ms())
                .into_iter()
                .map(|p| p.lean_snapshot())
                .collect::<Vec<_>>(),
            "staging": self.staging.public_only_projection(),
            "reconciler": {
                "locks": self.reconciler.active_locks(),
                "leases": self.reconciler.active_leases(),
                "recentTx": self
                    .reconciler
                    .entries()
                    .iter()
                    .rev()
                    .take(20)
                    .map(crate::reconciler::ReconcileEntry::summary)
                    .collect::<Vec<_>>(),
            },
            "sources": self.sources,
            "pcEntries": self.pc_entries,
            "pcPaths": pc_paths,
            "codePaths": code_paths,
            "enginePaths": engine_paths,
            "customEngines": custom_engines,
            "docCount": self.workspace.list_all().len(),
            "conversations": conversation_summary,
            "styleSuggestions": style_suggestions,
            "designs": designs,
            "activeDesign": active,
        })
    }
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

pub(crate) use live_draft::live_draft_persist_dir as live_draft_persist_dir_pub;

/// Re-exported OS-boundary 2PC disk-tx & fault-injection primitives from Organ 2
/// (`dotwork-workspace-store` — `sessions/disk_tx.rs` deleted in Phase 5!).
pub use dotwork_workspace_store::{
    TestDiskBatchFault, TestDiskBatchFaultGuard, __test_install_disk_batch_fault,
};
pub(crate) use dotwork_workspace_store::{
    acquire_physical_dest_locks, apply_disk_batch_atomic_two_phase,
    apply_disk_batch_atomic_with_journal_checked, check_no_unresolved_dest_owner_locked,
    maybe_inject_test_cas_dir_sync_fault, maybe_inject_test_cas_pre_rename_fault,
    recover_pending_disk_tx_if_present, DiskBatchOp, DiskTxCasCommitMarker, PreparedDiskTxCommit,
};
