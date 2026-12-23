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
    RateLimiter, SessionRoster, SurfaceFeatures, MAX_DURABLE_REPLAY_EVENTS,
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
mod coordination;
mod designer;
mod exploration;
mod export;
mod helpers;
mod history;
mod live_draft;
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
    pub epoch: u64,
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
    /// Per-entry compiled engine payload cache keyed by `clean_path -> (session_rev, compiled_json)`.
    /// Auto-invalidated whenever `self.rev` bumps and bypassed while streaming buffers are active.
    pub compile_cache: BTreeMap<String, (u64, Arc<Value>)>,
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
    /// Ephemeral live-streaming `.pc` buffers keyed by `stream_id` so concurrent agents streaming
    /// the same file never overwrite or commit each other's partial buffers.
    pub streaming_pc_buffers: BTreeMap<String, StreamPcBuffer>,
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
    /// Bounded per-file `.pc` revision snapshot ring buffer `(rev, source)` (up to 32 revisions per
    /// file), enabling zero-I/O algebraic 3-way AST merges (`paperclip::merge_pc_documents`) when a
    /// stale `base_rev` `StateOp::PcReplace` arrives concurrently with live Studio edits.
    pub pc_rev_history: BTreeMap<String, std::collections::VecDeque<(u64, String)>>,
    /// Pinned per-file Studio flush record (never evicted by the 32-rev `pc_rev_history` ring buffer).
    pub last_flushed_disk_pc: BTreeMap<String, DiskFlushedSnapshot>,
    /// Last observed `.git/HEAD` content for Litmus L7 branch-switch detection.
    pub last_git_head: Option<String>,
    /// Monotonic workspace-scoped sequence counter for durable events in `durable_log`
    /// (isolated from ephemeral broadcasts and sibling sessions so `Hello` replay cursors
    /// remain contiguous per workspace).
    pub next_durable_seq: CloneableMutex<u64>,
    /// Bounded ring buffer of durable `SessionEvent`s emitted on this workspace for zero-drop
    /// `Hello` cursor replay across brief disconnects. Decoupled behind its own `Mutex` so
    /// `SessionStore::emit` only needs `sessions.read()`.
    pub durable_log: CloneableMutex<std::collections::VecDeque<SessionEvent>>,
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
    /// Session-resident per-beat published non-`.pc` disk images
    /// (`beat_id -> ws_path -> (canonical_dst, Option<Vec<u8>>)`), where `Some(bytes)` = exact
    /// file contents on disk at that beat and `None` = absent/deleted on disk. Recorded ONLY AFTER
    /// a real disk flush succeeds so:
    /// - Never-published memory-only edits (`write_code_file`) never touch disk on Undo/Redo/Restore.
    /// - `1× Undo`, `2× Undo`, and direct `Restore` restore exact pre-publish bytes at the exact
    ///   published destination path (including intervening IDE edits, `allowDiskOverwrite`, and
    ///   tree-loaded earlier beats).
    /// - Intentional deletions (`None`) stay deleted on Redo/Restore and never resurrect V1.
    pub beat_host_disk_images: BTreeMap<String, BTreeMap<String, (PathBuf, Option<Vec<u8>>)>>,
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

impl Session {
    /// Record a committed `.pc` source snapshot at `rev` (bounded to the 32 most recent revisions
    /// per file) so stale `base_rev` writes can algebraically 3-way merge against their ancestor.
    pub fn record_pc_rev_snapshot(&mut self, clean_rel_path: &str, rev: u64, content: String) {
        let hist = self
            .pc_rev_history
            .entry(clean_rel_path.to_string())
            .or_default();
        if let Some(last) = hist.back_mut() {
            if last.0 == rev {
                last.1 = content;
                return;
            }
        }
        hist.push_back((rev, content));
        while hist.len() > 32 {
            hist.pop_front();
        }
    }

    /// Snapshot all changed `.pc` files (relative paths without `pc/` prefix) at `self.rev`.
    pub fn snapshot_pc_files_at_current_rev(&mut self, rel_paths: &[String]) {
        let rev = self.rev;
        for clean in rel_paths {
            let full = format!("pc/{clean}");
            if let Some(src) = self.workspace.read_text(&full) {
                self.record_pc_rev_snapshot(clean, rev, src);
            }
        }
    }

    /// Look up the latest recorded `.pc` source for `clean_rel_path` at or before `target_rev`.
    pub fn pc_source_at_rev(&self, clean_rel_path: &str, target_rev: u64) -> Option<&str> {
        let hist = self.pc_rev_history.get(clean_rel_path)?;
        hist.iter()
            .rev()
            .find(|(r, _)| *r <= target_rev)
            .map(|(_, src)| src.as_str())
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
) -> Result<(Vec<StateOp>, Option<u64>), Vec<FieldConflict>> {
    let Some(br) = base_rev else {
        return Ok((ops, base_rev));
    };
    if br >= s.rev || !ops.iter().any(|o| matches!(o, StateOp::PcReplace { .. })) {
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
                let clean = path
                    .trim_start_matches('/')
                    .trim_start_matches("pc/")
                    .to_string();
                let full = format!("pc/{clean}");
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
    pub root_dir: PathBuf,
    pub canonical_root_dir: PathBuf,
    pub only_rel_paths: Option<Vec<String>>,
}

/// Disk watching target for sibling `code/*` and `engines/*` directories of a session.
#[derive(Clone, Debug)]
pub struct WatchedCodeTarget {
    pub session_id: String,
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
}

impl SessionTable {
    fn new() -> Self {
        Self {
            map: RwLock::new(HashMap::new()),
        }
    }

    fn get_arc(&self, id: &str) -> Option<Arc<RwLock<Session>>> {
        self.map.read().get(id).cloned()
    }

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
    self_weak: std::sync::Weak<SessionStore>,
    sessions: SessionTable,
    next_id: AtomicU64,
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
    mcp_issued_sessions: Mutex<std::collections::HashSet<String>>,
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
        Arc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            sessions: SessionTable::new(),
            next_id: AtomicU64::new(1),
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
            mcp_issued_sessions: Mutex::new(std::collections::HashSet::new()),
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
        if !self.sessions.contains_key(workspace_id) {
            return Err(format!("Workspace \"{workspace_id}\" not found."));
        }
        Ok(self.grants.issue(
            workspace_id,
            principal,
            ttl_ms.unwrap_or(crate::channel::DEFAULT_GRANT_TTL_MS),
            now_epoch_ms(),
        ))
    }

    pub fn resolve_channel_grant(&self, workspace_id: &str, token: &str) -> Option<Principal> {
        self.grants.resolve(workspace_id, token, now_epoch_ms())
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

    /// Register a server-issued Streamable HTTP MCP session ID (and optional `clientInfo.name`).
    pub fn register_mcp_session(&self, mcp_session_id: String, client_name: Option<String>) {
        const MAX_MCP_CLIENTS: usize = 1024;
        {
            let mut issued = self.mcp_issued_sessions.lock();
            if !issued.contains(&mcp_session_id) && issued.len() >= MAX_MCP_CLIENTS {
                if let Some(evict_key) = issued.iter().next().cloned() {
                    issued.remove(&evict_key);
                }
            }
            issued.insert(mcp_session_id.clone());
        }
        if let Some(name) = client_name {
            self.register_mcp_client(mcp_session_id, name);
        }
    }

    /// True ONLY when `mcp_session_id` was legitimately issued by this server during `initialize`.
    pub fn is_registered_mcp_session(&self, mcp_session_id: &str) -> bool {
        self.mcp_issued_sessions.lock().contains(mcp_session_id)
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

    pub(super) fn write_session(&self, session_id: &str) -> Result<SessionWriteGuard, String> {
        let cell = self
            .sessions
            .get_arc(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(cell.write_arc())
    }

    pub(super) fn try_read_session(&self, session_id: &str) -> Option<SessionReadGuard> {
        self.sessions.get_arc(session_id).map(|c| c.read_arc())
    }

    pub(super) fn try_write_session(&self, session_id: &str) -> Option<SessionWriteGuard> {
        self.sessions.get_arc(session_id).map(|c| c.write_arc())
    }

    fn emit(&self, session_id: &str, event_type: &str, rev: u64, payload: Value) {
        let ev = {
            if let Some(s) = self.try_read_session(session_id) {
                let mut log = s.durable_log.lock();
                let mut seq_guard = s.next_durable_seq.lock();
                *seq_guard = seq_guard.saturating_add(1);
                let seq = *seq_guard;
                drop(seq_guard);
                let ev = SessionEvent {
                    seq,
                    session_id: session_id.to_string(),
                    event_type: event_type.to_string(),
                    rev,
                    payload,
                    ephemeral: false,
                };
                log.push_back(ev.clone());
                while log.len() > MAX_DURABLE_REPLAY_EVENTS {
                    log.pop_front();
                }
                ev
            } else {
                let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
                SessionEvent {
                    seq,
                    session_id: session_id.to_string(),
                    event_type: event_type.to_string(),
                    rev,
                    payload,
                    ephemeral: false,
                }
            }
        };
        let _ = self.events.send(ev);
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
    pub fn open_session_ids(&self) -> std::collections::HashSet<String> {
        self.sessions.keys_set()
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

        if let Some(ref src_path) = input.source_path {
            self.check_path_allowed(src_path)?;
        }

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
                want
            }
            None => {
                if !has_inline_bytes {
                    if let Some(ref src_path) = input.source_path {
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
        let mut room_doodle_json: Option<String> = None;
        let mut project_fonts: Vec<paperclip::FontConfig> = Vec::new();
        let mut project_global_styles: Vec<String> = Vec::new();
        let mut project_assets_policy: Option<paperclip::AssetPolicy> = None;
        let mut project_targets: Vec<paperclip::TargetEmitConfig> = Vec::new();
        let mut project_root: Option<PathBuf> = None;
        let mut pc_root_dir: Option<PathBuf> = None;
        let mut code_root_dir: Option<PathBuf> = None;
        let mut engines_root_dir: Option<PathBuf> = None;
        let normalized_source_path = input.source_path.clone().map(|p| {
            if p.is_file()
                && p.file_name().and_then(OsStr::to_str) == Some(paperclip::DOTWORK_CONFIG_FILENAME)
            {
                p.parent().map(Path::to_path_buf).unwrap_or(p)
            } else {
                p
            }
        });
        let session_source_path = if has_inline_bytes {
            None
        } else {
            normalized_source_path.clone()
        };
        let is_inline_archive = has_inline_bytes;

        // Before reading any project files from disk, reconcile any unfinished `disk-tx` batch
        // left behind by a prior mid-flush process crash so the workspace opens cleanly!
        if !has_inline_bytes {
            if let Some(ref src_path) = normalized_source_path {
                let is_archive_file = src_path.is_file()
                    && matches!(
                        src_path.extension().and_then(OsStr::to_str),
                        Some("dotproj" | "dotwork")
                    );
                if !is_archive_file {
                    let persist_dir = live_draft::live_draft_persist_dir(src_path);
                    let tx_dir = persist_dir.join("disk-tx");
                    // P1.9 + P1.10: Enter locked recovery whenever EITHER `pending.json` OR
                    // `pending-priors` is not proven `NotFound` (never collapsing stat errors into
                    // absence or skipping retained `pending-priors/` cleanup!).
                    let needs_recovery = !matches!(
                        std::fs::symlink_metadata(tx_dir.join("pending.json")),
                        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
                    ) || !matches!(
                        std::fs::symlink_metadata(tx_dir.join("pending-priors")),
                        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound
                    );
                    if needs_recovery {
                        let _lock =
                            crate::history_engine::persist::acquire_persist_lock(&persist_dir)?;
                        recover_pending_disk_tx_if_present(&tx_dir)?;
                    }
                }
            }
        }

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
                let configured_entries: Vec<String> = dw_dir_cfg
                    .paperclip
                    .entries
                    .iter()
                    .map(|e| {
                        e.trim()
                            .trim_start_matches("./")
                            .trim_start_matches("pc/")
                            .to_string()
                    })
                    .collect();
                let pc_sub = canon_dir.join("pc");
                let pc_sub_safe = std::fs::symlink_metadata(&pc_sub)
                    .map(|m| !m.file_type().is_symlink() && m.is_dir())
                    .unwrap_or(false);
                if pc_sub_safe && self.check_path_allowed(&pc_sub).is_ok() {
                    let mut pc_paths_found: Vec<PathBuf> = Vec::new();
                    let mut stack = vec![pc_sub.clone()];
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
                    pc_paths_found.sort();
                    for p in pc_paths_found {
                        if let (Ok(rel), Ok(text)) = (p.strip_prefix(&pc_sub), std::fs::read_to_string(&p)) {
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

        let stage_project_root = project_root.clone();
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
            epoch: 1,
            rev: 1,
            active_design_id,
            designs,
            sources,
            pc_entries,
            workspace,
            html_cache: BTreeMap::new(),
            live_html_cache: None,
            compile_cache: BTreeMap::new(),
            pc_ast_cache: CloneableMutex::new(paperclip::ParsedDocCache::new()),
            diagnostics_cache: CloneableMutex::new(BTreeMap::new()),
            mount_index: crate::engine_policy::MountDependencyIndex::default(),
            streaming_pc_buffers: BTreeMap::new(),
            last_streaming_overlay_emit_ms: BTreeMap::new(),
            room,
            focus: StudioFocus::default(),
            roster: CloneableRwLock::new(SessionRoster::new()),
            doodle,
            staging: StagingSet::default(),
            reconciler: SessionReconciler::new(),
            recent_studio_pc_hashes: BTreeMap::new(),
            pc_rev_history: BTreeMap::new(),
            last_flushed_disk_pc: BTreeMap::new(),
            last_git_head: None,
            next_durable_seq: CloneableMutex::new(0),
            durable_log: CloneableMutex::new(std::collections::VecDeque::new()),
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
            persisted_drafts_hydrated: false,
            persisted_draft_needs_full_rewrite: false,
            persisted_draft_generation: 0,
            persisted_draft_head_exists: false,
            pc_root_dir,
            code_root_dir,
            engines_root_dir,
            is_inline_archive,
            managed_web_stage: None,
            last_style_id: None,
        };
        session.last_git_head = read_git_head_for_path(
            session.source_path.as_deref().or(session.project_root.as_deref()),
        );
        let initial_pc_files = session.workspace.text_map_under("pc/");
        for (rel, src) in initial_pc_files {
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
        // Seed initial companion (`.pc.tsx`/`.pc.css`) and bounded host-file disk baselines at
        // session open so post-open external edits to companions (P0-3) or host files (P1-3) are
        // detected fail-closed instead of silently overwritten!
        session.seed_initial_disk_baselines();
        let initial_meta = session.capture_meta();
        session.workspace.set_meta_silent(initial_meta);
        // Register the session BEFORE spawning a managed web stage so Vite's `configureServer`
        // can attach directly to `DOTWORK_SESSION_ID` instead of opening a duplicate session!
        self.sessions.insert(id.clone(), session);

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
        self.emit(&id, "session_opened", 1, json!({ "sessionId": id }));
        Ok((id, 1, snap))
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        let removed = self.sessions.remove(session_id);
        if removed.is_none() {
            return Err(format!("Session \"{session_id}\" not found."));
        }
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
        self.emit(session_id, "session_closed", 0, json!({ "sessionId": session_id }));
        Ok(())
    }

    pub fn snapshot(&self, session_id: &str) -> Result<(u64, Value), String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok((s.rev, s.snapshot_json()))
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
    pub(crate) fn persist_pc_changes_to_disk_checked(
        &mut self,
        written: &[(String, String)],
        removed: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_beat_id: &str,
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
                pre_mutation_beat_id,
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
        let durability_warning = apply_disk_batch_atomic_with_journal_checked(
            &ops,
            tx_dir.as_deref(),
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

    /// Canonical base directory for resolving `pc/<rel>` keys onto real filesystem paths.
    /// Shared across single-file `.pc` sessions (`pc_root_dir` = `common_root`), project folders,
    /// regeneration, disk sync, and Keep disk writes.
    pub(crate) fn pc_disk_base_dir(&self) -> Option<PathBuf> {
        if let Some(ref pc_root) = self.pc_root_dir {
            return Some(pc_root.clone());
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
        let is_safe_rel = |rel: &str| {
            let p = Path::new(rel);
            !rel.is_empty()
                && !p.is_absolute()
                && !p
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
        };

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
            if !is_safe_rel(clean) {
                return Err(format!("Unsafe relative .pc path \"{clean}\""));
            }
            let dst = base.join(clean);
            if !path_allowed(&dst) {
                return Err(format!(
                    "Refusing to persist .pc path outside allowed roots: {}",
                    dst.display()
                ));
            }
            ops.push(DiskBatchOp::Write {
                dst,
                bytes: content.as_bytes().to_vec(),
            });
            persisted_written.push((clean.clone(), content.clone()));
            persisted_paths.push(clean.clone());
        }
        for clean in removed {
            if !is_safe_rel(clean) {
                return Err(format!("Unsafe relative .pc path \"{clean}\""));
            }
            let dst = base.join(clean);
            if !path_allowed(&dst) {
                return Err(format!(
                    "Refusing to remove .pc path outside allowed roots: {}",
                    dst.display()
                ));
            }
            if dst.is_file() {
                ops.push(DiskBatchOp::Remove { dst });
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
                _ => self
                    .pc_rev_history
                    .get(clean)
                    .and_then(|h| h.iter().rev().find(|(r, s)| *r < self.rev && s != content))
                    .map(|(_, s)| s.clone()),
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
    }

    /// Resolve the published disk state (`Some((dst, Some(bytes)))` = file bytes, `Some((dst, None))`
    /// = missing/deleted) for a non-`.pc` path at `target_beat_id`. Returns `None` if
    /// `target_beat_id` only mutated `ws_path` in memory (never published to disk) or has no
    /// published disk lineage for `ws_path`.
    pub(crate) fn resolve_published_non_pc_disk_image(
        &self,
        target_beat_id: &str,
        ws_path: &str,
    ) -> Option<(PathBuf, Option<Vec<u8>>)> {
        if let Some(entry) = self
            .beat_host_disk_images
            .get(target_beat_id)
            .and_then(|m| m.get(ws_path))
        {
            return Some(entry.clone());
        }
        let h = self.workspace.history();
        // If `target_beat_id` itself directly modified `ws_path` without recording a published
        // disk image, it was a memory-only edit (`write_code_file`) — NEVER flush it to disk!
        if let Some(beat) = h.get_beat(target_beat_id) {
            let beat_touched_path = beat
                .ops
                .iter()
                .any(|op| op.touched_paths().iter().any(|p| *p == ws_path));
            if beat_touched_path {
                return None;
            }
        }
        // Otherwise walk backwards on `main`'s undo stack from `target_beat_id` to find the
        // nearest beat with a published disk image for `ws_path` (e.g., an intervening `.pc`-only
        // beat between two host-file Keeps).
        let stack = h.undo_stack();
        if let Some(pos) = stack.iter().rposition(|id| id == target_beat_id) {
            for earlier_id in stack[..pos].iter().rev() {
                if let Some(entry) = self
                    .beat_host_disk_images
                    .get(earlier_id)
                    .and_then(|m| m.get(ws_path))
                {
                    return Some(entry.clone());
                }
            }
        }
        None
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
        let mut union: std::collections::BTreeSet<String> =
            tree_changed_paths.iter().cloned().collect();
        let target_beat_id = self.workspace.history().live_beat_id();
        for ws_path in self.last_disk_flushed_non_pc.keys() {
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
        pre_mutation_beat_id: &str,
    ) -> Result<(Vec<String>, Option<String>), String> {
        if self.is_archive_session() {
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
        if written.is_empty() && removed.is_empty() && non_pc_writes.is_empty() {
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
                pre_mutation_beat_id,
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
        let durability_warning = apply_disk_batch_atomic_with_journal_checked(
            &batch_ops,
            tx_dir.as_deref(),
            merged_expected_fps.as_ref(),
        )?;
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
        for (ws_path, dst, maybe_bytes) in &non_pc_writes {
            let fp = match maybe_bytes {
                Some(bytes) => sha256_hex(bytes),
                None => "__MISSING__".to_string(),
            };
            self.last_disk_flushed_non_pc
                .insert(ws_path.clone(), fp.clone());
            self.initial_host_disk_fps
                .insert(SessionStore::canonical_or_absolute(dst), fp);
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

    /// Evict abandoned live-streaming buffers past `STREAM_IDLE_TTL_MS` and drop `live_html_cache`
    /// once no active streams remain.
    pub(crate) fn evict_expired_streams(&mut self, now_ms: u64) {
        self.streaming_pc_buffers
            .retain(|_, b| now_ms.saturating_sub(b.updated_at_ms) <= STREAM_IDLE_TTL_MS);
        if self.streaming_pc_buffers.is_empty() {
            self.live_html_cache = None;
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

    fn preview_png(&self) -> Option<Vec<u8>> {
        self.workspace.read_bytes("preview.png").map(|b| b.to_vec())
    }

    fn set_preview_png_silent(&mut self, bytes: &[u8]) {
        let _ = self
            .workspace
            .put_derived_blob("preview.png", bytes, Some("image/png"), false);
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
        if self.live_html_cache.is_none() {
            return;
        }
        let now = now_epoch_ms();
        self.streaming_pc_buffers
            .retain(|_, b| now.saturating_sub(b.updated_at_ms) <= STREAM_IDLE_TTL_MS);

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
                self.live_html_cache = None;
            }
            return;
        }

        if !self.streaming_pc_buffers.is_empty() {
            let overlays = self.compose_streaming_overlays();
            let live_view = self.workspace.history().live_view();
            let live_cache = self
                .live_html_cache
                .as_mut()
                .expect("live_html_cache present");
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
                .take()
                .expect("live_html_cache present");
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
            "staging": self.staging,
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

/// One file operation inside an all-or-nothing transactional disk batch.
pub(crate) enum DiskBatchOp {
    Write { dst: PathBuf, bytes: Vec<u8> },
    Remove { dst: PathBuf },
}

#[cfg(unix)]
fn fsync_dir_checked(dir: &Path) -> Result<(), String> {
    let f = std::fs::File::open(dir)
        .map_err(|e| format!("open dir {} for fsync: {e}", dir.display()))?;
    f.sync_all()
        .map_err(|e| format!("fsync dir {}: {e}", dir.display()))
}

#[cfg(not(unix))]
fn fsync_dir_checked(_dir: &Path) -> Result<(), String> {
    Ok(())
}

fn write_file_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_file_synced_with_mode(path, bytes, None)
}

fn write_file_synced_with_mode(
    path: &Path,
    bytes: &[u8],
    mode: Option<u32>,
) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    f.write_all(bytes)?;
    #[cfg(unix)]
    if let Some(m) = mode {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(m))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    f.sync_all()
}

/// P0.3: Cross-session & cross-process exclusive locks keyed by canonical physical destination
/// path (acquired strictly in ascending lexicographic order AFTER any `PersistDirLock`), so
/// overlapping single-file and directory Dotwork sessions NEVER concurrently publish to the same
/// physical file under independent locks!
struct PhysicalDestLocks {
    _guards: Vec<(std::sync::MutexGuard<'static, ()>, std::fs::File)>,
}

fn inproc_dest_mutex(canon: &Path) -> &'static std::sync::Mutex<()> {
    static DEST_LOCKS: std::sync::OnceLock<
        std::sync::Mutex<HashMap<PathBuf, &'static std::sync::Mutex<()>>>,
    > = std::sync::OnceLock::new();
    let map = DEST_LOCKS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    guard
        .entry(canon.to_path_buf())
        .or_insert_with(|| Box::leak(Box::new(std::sync::Mutex::new(()))))
}

fn physical_dest_lock_dir() -> PathBuf {
    let base = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(".dotwork").join("dest-locks")
}

fn acquire_physical_dest_locks(
    sorted_canon_dsts: &std::collections::BTreeSet<PathBuf>,
) -> Result<PhysicalDestLocks, String> {
    if sorted_canon_dsts.is_empty() {
        return Ok(PhysicalDestLocks { _guards: Vec::new() });
    }
    let lock_dir = physical_dest_lock_dir();
    std::fs::create_dir_all(&lock_dir)
        .map_err(|e| format!("create destination lock dir {}: {e}", lock_dir.display()))?;
    let mut guards = Vec::with_capacity(sorted_canon_dsts.len());
    for canon in sorted_canon_dsts {
        let inproc = inproc_dest_mutex(canon)
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let key_hash = sha256_hex(canon.to_string_lossy().as_bytes());
        let lock_path = lock_dir.join(format!("dest-{key_hash}.lock"));
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|e| format!("open destination lock {}: {e}", lock_path.display()))?;
        file.lock()
            .map_err(|e| format!("acquire OS destination lock {}: {e}", lock_path.display()))?;
        guards.push((inproc, file));
    }
    Ok(PhysicalDestLocks { _guards: guards })
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiskTxManifestEntry {
    idx: usize,
    dst: String,
    prior_kind: String, // "file" | "missing"
    prior_file: Option<String>,
    #[serde(default)]
    prior_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior_mode: Option<u32>,
    #[serde(default)]
    op_kind: String, // "write" | "remove"
    #[serde(default)]
    expected_after_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DiskTxCasCommitMarker {
    pub cas_dir: String,
    pub target_generation: u64,
    pub tx_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiskTxManifest {
    version: u32,
    entries: Vec<DiskTxManifestEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cas_commit: Option<DiskTxCasCommitMarker>,
}

/// Atomically clear the durable commit-authority marker (`pending.json`) FIRST.
/// Once `pending.json` is unlinked, the disk batch IS committed in-process:
/// - If `fsync_dir_checked(tx_dir)` succeeds, clean up `pending-priors/` and fsync `tx_dir` again,
///   returning `Ok(None)`.
/// - If `fsync_dir_checked(tx_dir)` fails, RETAIN `pending-priors/` (which also fences subsequent
///   CAS writers until recovery confirms durability — P1.10!) and return `Ok(Some(warning))`!
fn finalize_disk_tx_commit(tx_dir: &Path) -> Result<Option<String>, String> {
    let pending = tx_dir.join("pending.json");
    match std::fs::symlink_metadata(&pending) {
        Ok(m) if m.is_file() => {
            std::fs::remove_file(&pending)
                .map_err(|e| format!("remove disk-tx pending.json {}: {e}", pending.display()))?;
        }
        Ok(_) => {
            return Err(format!(
                "unexpected non-regular file at disk-tx pending.json {}",
                pending.display()
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "stat disk-tx pending.json {}: {e}",
                pending.display()
            ));
        }
    }
    // `pending.json` is now unlinked (commit boundary crossed). Confirm `tx_dir` fsync BEFORE
    // removing `pending-priors/`; if fsync fails, keep `pending-priors/` intact so subsequent
    // writers remain fenced until recovery confirms directory durability (P1.10)!
    if tx_dir.is_dir() {
        let dir_sync_res = maybe_inject_test_journal_dir_sync_fault()
            .and_then(|_| fsync_dir_checked(tx_dir));
        if let Err(err) = dir_sync_res {
            return Ok(Some(format!(
                "Disk batch committed, but fsync of {} failed (recovery priors retained): {err}",
                tx_dir.display()
            )));
        }
    }
    let priors_dir = tx_dir.join("pending-priors");
    if priors_dir.exists() {
        let _ = std::fs::remove_dir_all(&priors_dir);
        if tx_dir.is_dir() {
            let _ = fsync_dir_checked(tx_dir);
        }
    }
    Ok(None)
}

fn cleanup_disk_tx_dir(tx_dir: &Path) -> Result<(), String> {
    let _ = finalize_disk_tx_commit(tx_dir)?;
    Ok(())
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Conflict-aware crash recovery for an unfinished `disk-tx/pending.json` (or retained
/// `pending-priors/` after an unconfirmed unlink dir-fsync) left behind by a prior crash:
/// 1. Fail closed on metadata errors (never collapsing errors into `NotFound` — P1.9).
/// 2. If `pending.json` is absent (`NotFound`) but `pending-priors/` remains (P1.10), retry
///    `fsync_dir_checked(tx_dir)?`, remove `pending-priors/`, and sync `tx_dir` again!
/// 3. For 2PC CAS commits (`manifest.cas_commit`): check exact durable `tx_id` match (`head_tx_id`
///    or `committed_tx_ids` ring), AND RETRY `sync_dir_checked(&cas_dir)?` BEFORE removing
///    `pending.json` so recovery NEVER discards an unconfirmed CAS rename (P0.1)!
/// 4. Otherwise, validate manifest version, operation shape, ALL destinations, AND ALL required
///    prior payload files + SHA-256 checksums BEFORE modifying any file on disk, then roll back
///    in reverse order restoring original file permissions (`prior_mode` — P2.6).
pub(crate) fn recover_pending_disk_tx_if_present(tx_dir: &Path) -> Result<bool, String> {
    let pending_path = tx_dir.join("pending.json");
    match std::fs::symlink_metadata(&pending_path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => {
            return Err(format!(
                "Crash recovery refused: unexpected non-regular file at {}.",
                pending_path.display()
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // P1.10: Check whether `pending-priors` was retained after an unconfirmed unlink
            // dir-fsync; if so, confirm `tx_dir` durability BEFORE clearing `pending-priors`!
            let priors_dir = tx_dir.join("pending-priors");
            match std::fs::symlink_metadata(&priors_dir) {
                Err(pe) if pe.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Ok(_) => {
                    maybe_inject_test_journal_dir_sync_fault()?;
                    fsync_dir_checked(tx_dir)?;
                    std::fs::remove_dir_all(&priors_dir).map_err(|re| {
                        format!("remove retained disk-tx priors {}: {re}", priors_dir.display())
                    })?;
                    let _ = fsync_dir_checked(tx_dir);
                    return Ok(true);
                }
                Err(pe) => {
                    return Err(format!(
                        "Crash recovery refused: cannot inspect disk-tx priors {}: {pe}",
                        priors_dir.display()
                    ));
                }
            }
        }
        Err(e) => {
            return Err(format!(
                "Crash recovery refused: cannot inspect {}: {e}",
                pending_path.display()
            ));
        }
    }
    let raw = std::fs::read(&pending_path)
        .map_err(|e| format!("read pending disk-tx {}: {e}", pending_path.display()))?;
    let manifest: DiskTxManifest = serde_json::from_slice(&raw)
        .map_err(|e| format!("parse pending disk-tx {}: {e}", pending_path.display()))?;
    if manifest.version != 2 {
        return Err(format!(
            "Unsupported disk-tx manifest version {} in {} (expected 2).",
            manifest.version,
            pending_path.display()
        ));
    }
    // P0.1 + P0.2 + P1.10 (2PC coordinator recovery): Finalize ONLY when CAS `head.json` proves
    // THIS EXACT transaction's durable `tx_id` committed at `>= target_generation`, AND ONLY AFTER
    // confirming `sync_dir_checked(&cas_dir)?` succeeds (never confusing visibility with durability!).
    if let Some(ref marker) = manifest.cas_commit {
        let cas_dir = PathBuf::from(&marker.cas_dir);
        let commit_info = crate::history_engine::persist::read_head_commit_info_strict(&cas_dir)?;
        if let Some((cas_gen, head_tx_id, committed_tx_ids)) = commit_info {
            let tx_recorded = !marker.tx_id.is_empty()
                && (head_tx_id.as_deref() == Some(marker.tx_id.as_str())
                    || committed_tx_ids.iter().any(|id| id == &marker.tx_id));
            if cas_gen >= marker.target_generation && tx_recorded {
                // P0.1: Confirm CAS directory fsync BEFORE deleting `pending.json`!
                crate::history_engine::persist::sync_dir_checked(&cas_dir)?;
                if let Some(warn) = finalize_disk_tx_commit(tx_dir)? {
                    return Err(format!(
                        "Crash recovery finalized CAS head sync, but disk-tx journal directory fsync failed: {warn}"
                    ));
                }
                return Ok(true);
            }
        }
    }

    enum RecoveryAction {
        Skip,
        RollbackToMissing,
        RollbackToFile(Vec<u8>),
    }
    let mut plan: Vec<(&DiskTxManifestEntry, RecoveryAction)> =
        Vec::with_capacity(manifest.entries.len());
    let mut conflicts: Vec<String> = Vec::new();
    let mut seen_indices: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    let mut seen_dsts: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    for entry in &manifest.entries {
        let dst = PathBuf::from(&entry.dst);
        if !seen_indices.insert(entry.idx) {
            conflicts.push(format!("duplicate manifest entry idx `{}`", entry.idx));
            continue;
        }
        let canon_dst = SessionStore::canonical_or_absolute(&dst);
        if !seen_dsts.insert(canon_dst.clone()) {
            conflicts.push(format!(
                "duplicate canonical recovery destination `{}`",
                canon_dst.display()
            ));
            continue;
        }
        // Phase 1: Validate operation shape, strict 64-hex SHA-256 format, AND every stored prior
        // payload + SHA-256 BEFORE branching on destination state (including Skip entries), so
        // corrupt or malformed manifests ALWAYS fail closed before mutating any file on disk!
        match entry.op_kind.as_str() {
            "write" => match entry.expected_after_sha256.as_deref() {
                Some(sha) if is_valid_sha256_hex(sha) => {}
                _ => {
                    conflicts.push(format!(
                        "{}: write entry has missing or malformed expectedAfterSha256 in manifest",
                        dst.display()
                    ));
                    continue;
                }
            },
            "remove" => {
                if entry.expected_after_sha256.is_some() {
                    conflicts.push(format!(
                        "{}: remove entry unexpectedly specifies expectedAfterSha256",
                        dst.display()
                    ));
                    continue;
                }
            }
            other => {
                conflicts.push(format!("{}: invalid opKind `{other}`", dst.display()));
                continue;
            }
        }
        let verified_prior: Option<Vec<u8>> = match entry.prior_kind.as_str() {
            "missing" => {
                if entry.prior_file.is_some() || entry.prior_sha256.is_some() {
                    conflicts.push(format!(
                        "{}: missing priorKind unexpectedly specifies priorFile/priorSha256",
                        dst.display()
                    ));
                    continue;
                }
                None
            }
            "file" => {
                let Some(ref rel_prior) = entry.prior_file else {
                    conflicts.push(format!("{}: missing priorFile in manifest", dst.display()));
                    continue;
                };
                let Some(ref expected_prior_sha) = entry.prior_sha256 else {
                    conflicts.push(format!("{}: missing priorSha256 in manifest", dst.display()));
                    continue;
                };
                if !is_valid_sha256_hex(expected_prior_sha) {
                    conflicts.push(format!(
                        "{}: malformed priorSha256 in manifest",
                        dst.display()
                    ));
                    continue;
                }
                let prior_path = tx_dir.join("pending-priors").join(rel_prior);
                match std::fs::read(&prior_path) {
                    Ok(orig_bytes) => {
                        let actual_prior_sha = sha256_hex(&orig_bytes);
                        if actual_prior_sha != *expected_prior_sha {
                            conflicts.push(format!(
                                "Corrupt recovery prior {} for {} (expected {}, found {})",
                                prior_path.display(),
                                dst.display(),
                                expected_prior_sha.chars().take(12).collect::<String>(),
                                actual_prior_sha.chars().take(12).collect::<String>()
                            ));
                            continue;
                        }
                        Some(orig_bytes)
                    }
                    Err(e) => {
                        conflicts.push(format!(
                            "Missing or unreadable recovery prior {} for {}: {e}",
                            prior_path.display(),
                            dst.display()
                        ));
                        continue;
                    }
                }
            }
            other => {
                conflicts.push(format!("{}: unknown priorKind `{other}`", dst.display()));
                continue;
            }
        };

        let actual_sha = match std::fs::metadata(&dst) {
            Ok(meta) if meta.is_file() => {
                let bytes = std::fs::read(&dst)
                    .map_err(|e| format!("read recovery target {}: {e}", dst.display()))?;
                Some(sha256_hex(&bytes))
            }
            Ok(_) => {
                conflicts.push(format!("{}: non-regular file now exists at target", dst.display()));
                continue;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("stat recovery target {}: {e}", dst.display())),
        };
        let matches_prior = match entry.prior_kind.as_str() {
            "missing" => actual_sha.is_none(),
            "file" => actual_sha.as_deref() == entry.prior_sha256.as_deref(),
            _ => false,
        };
        if matches_prior {
            plan.push((entry, RecoveryAction::Skip));
            continue;
        }
        let matches_after = match entry.op_kind.as_str() {
            "remove" => actual_sha.is_none(),
            "write" => actual_sha == entry.expected_after_sha256,
            _ => false,
        };
        if matches_after {
            match verified_prior {
                None => plan.push((entry, RecoveryAction::RollbackToMissing)),
                Some(orig_bytes) => plan.push((entry, RecoveryAction::RollbackToFile(orig_bytes))),
            }
        } else {
            conflicts.push(format!(
                "{} changed on disk after interrupted batch (found {}, neither prior nor expected batch output)",
                dst.display(),
                actual_sha
                    .as_deref()
                    .map(|s| s.chars().take(12).collect::<String>())
                    .unwrap_or_else(|| "missing".to_string())
            ));
        }
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "Crash recovery conflict in {} (refusing to overwrite post-crash disk changes or use corrupt priors): {}",
            tx_dir.display(),
            conflicts.join("; ")
        ));
    }

    let pid = std::process::id();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut touched_parents: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    let mut errors: Vec<String> = Vec::new();
    for (entry, action) in plan.into_iter().rev() {
        let dst = PathBuf::from(&entry.dst);
        match action {
            RecoveryAction::Skip => continue,
            RecoveryAction::RollbackToMissing => {
                if let Some(parent) = dst.parent() {
                    touched_parents.insert(parent.to_path_buf());
                }
                if dst.exists() {
                    if let Err(e) = std::fs::remove_file(&dst) {
                        errors.push(format!("remove {}: {e}", dst.display()));
                    }
                }
            }
            RecoveryAction::RollbackToFile(orig_bytes) => {
                if let Some(parent) = dst.parent() {
                    touched_parents.insert(parent.to_path_buf());
                    if let Err(e) = crate::history_engine::persist::create_dir_all_durable(parent) {
                        errors.push(format!("create_dir_all_durable {}: {e}", parent.display()));
                        continue;
                    }
                }
                let fname = dst.file_name().and_then(OsStr::to_str).unwrap_or("file");
                let rb_tmp = dst
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!(".{fname}.dotwork-recover-{pid}-{nonce}-{}.tmp", entry.idx));
                if let Err(e) =
                    write_file_synced_with_mode(&rb_tmp, &orig_bytes, entry.prior_mode)
                {
                    let _ = std::fs::remove_file(&rb_tmp);
                    errors.push(format!("write recovery temp {}: {e}", rb_tmp.display()));
                    continue;
                }
                if let Err(e) = std::fs::rename(&rb_tmp, &dst) {
                    let _ = std::fs::remove_file(&rb_tmp);
                    errors.push(format!(
                        "rename recovery {} -> {}: {e}",
                        rb_tmp.display(),
                        dst.display()
                    ));
                }
            }
        }
    }
    for parent in &touched_parents {
        if parent.is_dir() {
            if let Err(e) = fsync_dir_checked(parent) {
                errors.push(e);
            }
        }
    }
    if !errors.is_empty() {
        return Err(format!(
            "Incomplete crash recovery for {}: {}",
            tx_dir.display(),
            errors.join("; ")
        ));
    }
    finalize_disk_tx_commit(tx_dir)?;
    Ok(true)
}

/// Thread-local deterministic fault-injection actions for testing 2PC rollback, CAS-transition
/// crash safety, directory-fsync failure durability, and conflict-aware runtime rollback (P2.4 + P2.7).
#[doc(hidden)]
#[derive(Debug, Clone)]
pub enum TestDiskBatchFault {
    FailAfterDiskOp(usize),
    FailBeforeCasRename,
    FailCasDirSync,
    FailPendingUnlinkAfterCas,
    FailJournalDirSync,
    ExternalEditBeforeRollback {
        after_op: usize,
        target: PathBuf,
        bytes: Vec<u8>,
    },
}

std::thread_local! {
    static TEST_DISK_BATCH_FAULT: std::cell::RefCell<Option<TestDiskBatchFault>> =
        const { std::cell::RefCell::new(None) };
}

/// RAII guard that installs a thread-local fault for the current test scope and clears it on drop
/// (even if the test panics), preventing cross-thread or cross-test contamination (P2.7).
#[doc(hidden)]
pub struct TestDiskBatchFaultGuard;

impl Drop for TestDiskBatchFaultGuard {
    fn drop(&mut self) {
        TEST_DISK_BATCH_FAULT.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
}

#[doc(hidden)]
pub fn __test_install_disk_batch_fault(fault: TestDiskBatchFault) -> TestDiskBatchFaultGuard {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        *cell.borrow_mut() = Some(fault);
    });
    TestDiskBatchFaultGuard
}

pub(crate) fn maybe_inject_test_cas_pre_rename_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailBeforeCasRename)) {
            *slot = None;
            return Err("Injected test failure before CAS head rename".to_string());
        }
        Ok(())
    })
}

pub(crate) fn maybe_inject_test_cas_dir_sync_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailCasDirSync)) {
            *slot = None;
            return Err("Injected test failure on CAS directory fsync".to_string());
        }
        Ok(())
    })
}

fn maybe_inject_test_journal_dir_sync_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailJournalDirSync)) {
            *slot = None;
            return Err("Injected test failure on disk-tx journal directory fsync".to_string());
        }
        Ok(())
    })
}

fn maybe_inject_test_pending_unlink_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailPendingUnlinkAfterCas)) {
            *slot = None;
            return Err("Injected test failure unlinking pending.json after CAS commit".to_string());
        }
        Ok(())
    })
}

enum DiskBatchPriorState {
    Missing,
    File(Vec<u8>),
}

struct AppliedOpRecord {
    dst: PathBuf,
    prior: DiskBatchPriorState,
    prior_mode: Option<u32>,
    op_kind: &'static str,
    expected_after_sha256: Option<String>,
}

/// Live 2PC disk-batch commit handle returned by [`apply_disk_batch_atomic_two_phase`]:
/// holds canonical physical destination locks (`_dest_locks` — P0.3) across BOTH disk staging and
/// CAS head installation while `tx_dir/pending.json` remains on disk until either:
/// - [`PreparedDiskTxCommit::finalize_after_cas_commit`] (IRREVERSIBLE — NEVER rolls back!), OR
/// - [`PreparedDiskTxCommit::rollback`] (pre-CAS failure: conflict-aware restores before-images).
pub(crate) struct PreparedDiskTxCommit {
    tx_dir: Option<PathBuf>,
    records: Vec<AppliedOpRecord>,
    touched_parents: std::collections::BTreeSet<PathBuf>,
    applied_count: usize,
    pid: u32,
    nonce: u128,
    _dest_locks: PhysicalDestLocks,
}

impl PreparedDiskTxCommit {
    /// Finalize a standalone disk-only batch (no paired CAS commit): if unlinking `pending.json`
    /// fails while `pending.json` is still on disk, performs conflict-aware rollback.
    pub(crate) fn finalize_disk_only(self) -> Result<Option<String>, String> {
        let Some(ref dir) = self.tx_dir else {
            return Ok(None);
        };
        match finalize_disk_tx_commit(dir) {
            Ok(warn) => Ok(warn),
            Err(err) => self.rollback(err),
        }
    }

    /// P0.1 + P1.1: Irreversible post-CAS finalizer! Once CAS `head.json` has been installed,
    /// cleanup MUST NEVER roll back already-committed disk files!
    /// - If `!cas_dir_synced`, retains `disk-tx/pending.json` and `pending-priors/` until next
    ///   recovery check and returns a durability warning.
    /// - If `cas_dir_synced`, unlinks `pending.json` and surfaces any failure strictly as a
    ///   durability warning without rolling back disk.
    pub(crate) fn finalize_after_cas_commit(self, cas_dir_synced: bool) -> Option<String> {
        let Some(ref dir) = self.tx_dir else {
            return None;
        };
        if !cas_dir_synced {
            return Some(format!(
                "CAS head directory fsync unconfirmed; retained disk-tx journal at {} until recovery confirms durability.",
                dir.display()
            ));
        }
        if let Err(err) = maybe_inject_test_pending_unlink_fault() {
            return Some(format!(
                "Disk + CAS committed, but clearing disk-tx pending.json failed (disk NOT rolled back; recovery will finalize): {err}"
            ));
        }
        match finalize_disk_tx_commit(dir) {
            Ok(warn) => warn,
            Err(err) => Some(format!(
                "Disk + CAS committed, but clearing disk-tx pending.json failed (disk NOT rolled back; recovery will finalize): {err}"
            )),
        }
    }

    pub(crate) fn rollback(self, err: String) -> Result<Option<String>, String> {
        rollback_applied_disk_batch(
            &self.records,
            &self.touched_parents,
            self.tx_dir.as_deref(),
            self.applied_count,
            self.pid,
            self.nonce,
            err,
        )
    }
}

fn make_disk_batch_tmp(dst: &Path, pid: u32, nonce: u128, idx: usize) -> Result<PathBuf, String> {
    let parent = dst
        .parent()
        .ok_or_else(|| format!("invalid target path without parent: {}", dst.display()))?;
    let fname = dst
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("invalid target filename: {}", dst.display()))?;
    Ok(parent.join(format!(".{fname}.dotwork-tmp-{pid}-{nonce}-{idx}")))
}

/// P0.3: Conflict-aware runtime rollback! Inspects EVERY applied destination BEFORE restoring any
/// file: if a third-party external editor modified an already-applied destination after our rename
/// (neither `prior` nor `expected_after`), aborts rollback, retains `pending.json`, and preserves
/// the external editor's file instead of overwriting it!
fn rollback_applied_disk_batch(
    records: &[AppliedOpRecord],
    touched_parents: &std::collections::BTreeSet<PathBuf>,
    tx_dir: Option<&Path>,
    applied_count: usize,
    pid: u32,
    nonce: u128,
    err: String,
) -> Result<Option<String>, String> {
    let mut conflicts: Vec<String> = Vec::new();
    let mut safe_indices: Vec<usize> = Vec::with_capacity(applied_count);
    for ridx in (0..applied_count).rev() {
        let rec = &records[ridx];
        let cur_state = match std::fs::metadata(&rec.dst) {
            Ok(meta) if meta.is_file() => match std::fs::read(&rec.dst) {
                Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
                Err(e) => Err(format!("read {} during rollback check: {e}", rec.dst.display())),
            },
            Ok(_) => Err(format!(
                "{} is no longer a regular file during rollback check",
                rec.dst.display()
            )),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("stat {} during rollback check: {e}", rec.dst.display())),
        };
        let cur_sha = match cur_state {
            Ok(s) => s,
            Err(e) => {
                conflicts.push(e);
                continue;
            }
        };
        let prior_sha = match &rec.prior {
            DiskBatchPriorState::Missing => None,
            DiskBatchPriorState::File(orig) => Some(sha256_hex(orig)),
        };
        if cur_sha == prior_sha {
            continue;
        }
        let matches_after = match rec.op_kind {
            "write" => cur_sha.is_some() && cur_sha == rec.expected_after_sha256,
            "remove" => cur_sha.is_none(),
            _ => false,
        };
        if matches_after {
            safe_indices.push(ridx);
        } else {
            conflicts.push(format!(
                "{} was modified externally after publication started (preserving external edit)",
                rec.dst.display()
            ));
        }
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "{err} (runtime rollback aborted due to conflict: {}; recovery journal retained)",
            conflicts.join("; ")
        ));
    }

    let mut rollback_errors: Vec<String> = Vec::new();
    for ridx in safe_indices {
        let rec = &records[ridx];
        match &rec.prior {
            DiskBatchPriorState::Missing => {
                if rec.dst.exists() {
                    if let Err(e) = std::fs::remove_file(&rec.dst) {
                        rollback_errors.push(format!("remove {}: {e}", rec.dst.display()));
                    }
                }
            }
            DiskBatchPriorState::File(orig_bytes) => {
                match make_disk_batch_tmp(&rec.dst, pid, nonce, 100_000 + ridx) {
                    Ok(rb_tmp) => {
                        if let Err(e) =
                            write_file_synced_with_mode(&rb_tmp, orig_bytes, rec.prior_mode)
                        {
                            let _ = std::fs::remove_file(&rb_tmp);
                            rollback_errors
                                .push(format!("write rollback temp {}: {e}", rb_tmp.display()));
                        } else if let Err(e) = std::fs::rename(&rb_tmp, &rec.dst) {
                            let _ = std::fs::remove_file(&rb_tmp);
                            rollback_errors.push(format!(
                                "rename rollback {} -> {}: {e}",
                                rb_tmp.display(),
                                rec.dst.display()
                            ));
                        }
                    }
                    Err(e) => rollback_errors.push(e),
                }
            }
        }
    }
    for parent in touched_parents {
        if parent.is_dir() {
            if let Err(e) = fsync_dir_checked(parent) {
                rollback_errors.push(e);
            }
        }
    }
    if rollback_errors.is_empty() {
        if let Some(dir) = tx_dir {
            let _ = cleanup_disk_tx_dir(dir);
        }
        return Err(err);
    }
    Err(format!(
        "{err} (rollback also encountered errors: {}; recovery journal retained)",
        rollback_errors.join("; ")
    ))
}

/// Apply a multi-file disk batch through Phase 1 (verify complete prior fingerprints, journal
/// before-images + optional CAS 2PC marker, re-verify immediately before each op, rename/remove,
/// and fsync parents), returning a [`PreparedDiskTxCommit`] handle whose `pending.json` stays
/// intact until the caller calls `.finalize_after_cas_commit(...)` or `.rollback(err)`!
pub(crate) fn apply_disk_batch_atomic_two_phase(
    ops: &[DiskBatchOp],
    tx_dir: Option<&Path>,
    expected_prior_fps: Option<&std::collections::BTreeMap<PathBuf, String>>,
    cas_commit: Option<DiskTxCasCommitMarker>,
) -> Result<PreparedDiskTxCommit, String> {
    let pid = std::process::id();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    if ops.is_empty() {
        return Ok(PreparedDiskTxCommit {
            tx_dir: None,
            records: Vec::new(),
            touched_parents: std::collections::BTreeSet::new(),
            applied_count: 0,
            pid,
            nonce,
            _dest_locks: PhysicalDestLocks { _guards: Vec::new() },
        });
    }
    // Enforce unique canonical physical destinations across the entire batch AND acquire
    // deterministic sorted cross-session/cross-process locks keyed by canonical destination path
    // (P0.3) BEFORE inspecting priors or writing temp files!
    let mut seen_dsts: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    for op in ops {
        let dst = match op {
            DiskBatchOp::Write { dst, .. } | DiskBatchOp::Remove { dst } => dst,
        };
        let canon = SessionStore::canonical_or_absolute(dst);
        if !seen_dsts.insert(canon.clone()) {
            return Err(format!(
                "Refusing disk batch with duplicate physical destination `{}`.",
                canon.display()
            ));
        }
    }
    let dest_locks = acquire_physical_dest_locks(&seen_dsts)?;
    // P1.9 + P1.10: Fail closed on unresolved `pending.json` OR retained `pending-priors` (never
    // collapsing metadata lookup errors into absence)!
    if let Some(dir) = tx_dir {
        let pending_p = dir.join("pending.json");
        match std::fs::symlink_metadata(&pending_p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(format!(
                    "Pending disk-transaction recovery journal exists at {}; reopen or recover the workspace before publishing a new batch.",
                    dir.display()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "Cannot inspect disk-transaction journal at {}: {e}",
                    pending_p.display()
                ));
            }
        }
        let priors_p = dir.join("pending-priors");
        match std::fs::symlink_metadata(&priors_p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(format!(
                    "Unconfirmed disk-transaction cleanup (pending-priors retained) exists at {}; recover the workspace before publishing a new batch.",
                    dir.display()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "Cannot inspect disk-transaction priors at {}: {e}",
                    priors_p.display()
                ));
            }
        }
    }
    let cleanup_tmps = |tmps: &[Option<PathBuf>]| {
        for t in tmps.iter().flatten() {
            let _ = std::fs::remove_file(t);
        }
    };

    let mut records: Vec<AppliedOpRecord> = Vec::with_capacity(ops.len());
    let mut prior_fps: Vec<String> = Vec::with_capacity(ops.len());
    let mut staged_tmps: Vec<Option<PathBuf>> = Vec::with_capacity(ops.len());
    let mut touched_parents: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();

    for (idx, op) in ops.iter().enumerate() {
        let dst = match op {
            DiskBatchOp::Write { dst, .. } | DiskBatchOp::Remove { dst } => dst,
        };
        if let Some(parent) = dst.parent() {
            touched_parents.insert(parent.to_path_buf());
        }
        let (prior, prior_mode) = match std::fs::metadata(dst) {
            Ok(meta) if meta.is_file() => match std::fs::read(dst) {
                Ok(bytes) => {
                    #[cfg(unix)]
                    let mode = {
                        use std::os::unix::fs::PermissionsExt;
                        Some(meta.permissions().mode())
                    };
                    #[cfg(not(unix))]
                    let mode = None;
                    (DiskBatchPriorState::File(bytes), mode)
                }
                Err(e) => {
                    cleanup_tmps(&staged_tmps);
                    return Err(format!("read prior {}: {e}", dst.display()));
                }
            },
            Ok(_) => {
                cleanup_tmps(&staged_tmps);
                return Err(format!("target path is not a regular file: {}", dst.display()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (DiskBatchPriorState::Missing, None)
            }
            Err(e) => {
                cleanup_tmps(&staged_tmps);
                return Err(format!("stat prior {}: {e}", dst.display()));
            }
        };
        let actual_fp = match &prior {
            DiskBatchPriorState::File(bytes) => sha256_hex(bytes),
            DiskBatchPriorState::Missing => "__MISSING__".to_string(),
        };
        if let Some(exp_map) = expected_prior_fps {
            let canon_dst = SessionStore::canonical_or_absolute(dst);
            // P0-3: Complete fingerprint coverage — missing expectation FAILS CLOSED instead of
            // silently bypassing optimistic concurrency verification!
            let Some(expected_fp) = exp_map.get(&canon_dst) else {
                cleanup_tmps(&staged_tmps);
                return Err(format!(
                    "Optimistic concurrency error: missing expected prior disk fingerprint for `{}`.",
                    dst.display()
                ));
            };
            if actual_fp != *expected_fp {
                cleanup_tmps(&staged_tmps);
                return Err(format!(
                    "Optimistic concurrency conflict: `{}` changed on disk before publication (expected {}, found {}).",
                    dst.display(),
                    expected_fp.chars().take(12).collect::<String>(),
                    actual_fp.chars().take(12).collect::<String>()
                ));
            }
        }
        let (op_kind, expected_after_sha256) = match op {
            DiskBatchOp::Write { bytes, .. } => ("write", Some(sha256_hex(bytes))),
            DiskBatchOp::Remove { .. } => ("remove", None),
        };
        records.push(AppliedOpRecord {
            dst: dst.clone(),
            prior,
            prior_mode,
            op_kind,
            expected_after_sha256,
        });
        prior_fps.push(actual_fp);

        match op {
            DiskBatchOp::Write { dst, bytes } => {
                if let Some(parent) = dst.parent() {
                    if let Err(e) = crate::history_engine::persist::create_dir_all_durable(parent) {
                        cleanup_tmps(&staged_tmps);
                        return Err(format!("create_dir_all_durable {}: {e}", parent.display()));
                    }
                }
                let tmp = match make_disk_batch_tmp(dst, pid, nonce, idx) {
                    Ok(t) => t,
                    Err(e) => {
                        cleanup_tmps(&staged_tmps);
                        return Err(e);
                    }
                };
                if let Err(e) = write_file_synced_with_mode(&tmp, bytes, prior_mode) {
                    let _ = std::fs::remove_file(&tmp);
                    cleanup_tmps(&staged_tmps);
                    return Err(format!("write temp file {}: {e}", tmp.display()));
                }
                staged_tmps.push(Some(tmp));
            }
            DiskBatchOp::Remove { .. } => {
                staged_tmps.push(None);
            }
        }
    }

    // Write durable before+after recovery journal BEFORE the first rename/removal so a crash
    // mid-batch can be safely, conflict-aware rolled back on next startup!
    if let Some(dir) = tx_dir {
        let priors_dir = dir.join("pending-priors");
        if let Err(e) = crate::history_engine::persist::create_dir_all_durable(&priors_dir) {
            cleanup_tmps(&staged_tmps);
            return Err(format!("create disk-tx priors dir {}: {e}", priors_dir.display()));
        }
        let mut entries = Vec::with_capacity(records.len());
        for (idx, rec) in records.iter().enumerate() {
            match &rec.prior {
                DiskBatchPriorState::Missing => entries.push(DiskTxManifestEntry {
                    idx,
                    dst: rec.dst.to_string_lossy().to_string(),
                    prior_kind: "missing".to_string(),
                    prior_file: None,
                    prior_sha256: None,
                    prior_mode: None,
                    op_kind: rec.op_kind.to_string(),
                    expected_after_sha256: rec.expected_after_sha256.clone(),
                }),
                DiskBatchPriorState::File(orig_bytes) => {
                    let rel_file = format!("op-{idx}.bin");
                    let prior_path = priors_dir.join(&rel_file);
                    if let Err(e) = write_file_synced(&prior_path, orig_bytes) {
                        cleanup_tmps(&staged_tmps);
                        let _ = cleanup_disk_tx_dir(dir);
                        return Err(format!("write disk-tx prior {}: {e}", prior_path.display()));
                    }
                    entries.push(DiskTxManifestEntry {
                        idx,
                        dst: rec.dst.to_string_lossy().to_string(),
                        prior_kind: "file".to_string(),
                        prior_file: Some(rel_file),
                        prior_sha256: Some(sha256_hex(orig_bytes)),
                        prior_mode: rec.prior_mode,
                        op_kind: rec.op_kind.to_string(),
                        expected_after_sha256: rec.expected_after_sha256.clone(),
                    });
                }
            }
        }
        if let Err(e) = fsync_dir_checked(&priors_dir) {
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(e);
        }
        let manifest = DiskTxManifest {
            version: 2,
            entries,
            cas_commit,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| format!("serialize disk-tx manifest: {e}"))?;
        let pending_tmp = dir.join(format!(".pending-{pid}-{nonce}.tmp"));
        if let Err(e) = write_file_synced(&pending_tmp, &manifest_bytes) {
            let _ = std::fs::remove_file(&pending_tmp);
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(format!("write disk-tx manifest {}: {e}", pending_tmp.display()));
        }
        let pending_path = dir.join("pending.json");
        if let Err(e) = std::fs::rename(&pending_tmp, &pending_path) {
            let _ = std::fs::remove_file(&pending_tmp);
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(format!("commit disk-tx manifest {}: {e}", pending_path.display()));
        }
        if let Err(e) = fsync_dir_checked(dir) {
            cleanup_tmps(&staged_tmps);
            let _ = cleanup_disk_tx_dir(dir);
            return Err(e);
        }
    }

    let mut applied_count: usize = 0;
    for (idx, op) in ops.iter().enumerate() {
        let dst = match op {
            DiskBatchOp::Write { dst, .. } | DiskBatchOp::Remove { dst } => dst,
        };
        // P0-2: Narrow external-writer TOCTOU window by re-verifying destination matches the
        // captured prior fingerprint immediately before the rename/unlink syscall!
        if expected_prior_fps.is_some() {
            let current_fp = match std::fs::metadata(dst) {
                Ok(meta) if meta.is_file() => match std::fs::read(dst) {
                    Ok(bytes) => Ok(sha256_hex(&bytes)),
                    Err(e) => Err(format!("re-read prior {}: {e}", dst.display())),
                },
                Ok(_) => Err(format!("target path is not a regular file: {}", dst.display())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("__MISSING__".to_string()),
                Err(e) => Err(format!("re-stat prior {}: {e}", dst.display())),
            };
            match current_fp {
                Ok(fp) if fp == prior_fps[idx] => {}
                Ok(fp) => {
                    cleanup_tmps(&staged_tmps[idx..]);
                    let err = format!(
                        "Optimistic concurrency conflict: `{}` changed externally during publication (expected {}, found {}).",
                        dst.display(),
                        prior_fps[idx].chars().take(12).collect::<String>(),
                        fp.chars().take(12).collect::<String>()
                    );
                    rollback_applied_disk_batch(
                        &records,
                        &touched_parents,
                        tx_dir,
                        applied_count,
                        pid,
                        nonce,
                        err,
                    )?;
                    unreachable!();
                }
                Err(err) => {
                    cleanup_tmps(&staged_tmps[idx..]);
                    rollback_applied_disk_batch(
                        &records,
                        &touched_parents,
                        tx_dir,
                        applied_count,
                        pid,
                        nonce,
                        err,
                    )?;
                    unreachable!();
                }
            }
        }
        // P2.2 + P2.7: Thread-local scoped fault injection for deterministic rollback testing.
        let injected_err: Option<String> = TEST_DISK_BATCH_FAULT.with(|cell| {
            let mut slot = cell.borrow_mut();
            match slot.as_ref() {
                Some(TestDiskBatchFault::FailAfterDiskOp(target)) if *target == applied_count => {
                    *slot = None;
                    Some(format!("Injected test failure after op #{applied_count}"))
                }
                Some(TestDiskBatchFault::ExternalEditBeforeRollback {
                    after_op,
                    target,
                    bytes,
                }) if *after_op == applied_count => {
                    let _ = std::fs::write(target, bytes);
                    *slot = None;
                    Some(format!(
                        "Injected test failure with external post-rename edit after op #{applied_count}"
                    ))
                }
                _ => None,
            }
        });
        if let Some(err) = injected_err {
            cleanup_tmps(&staged_tmps[idx..]);
            rollback_applied_disk_batch(
                &records,
                &touched_parents,
                tx_dir,
                applied_count,
                pid,
                nonce,
                err,
            )?;
            unreachable!();
        }
        let step_res = match op {
            DiskBatchOp::Write { dst, .. } => {
                let tmp = staged_tmps[idx].as_ref().expect("staged temp file");
                std::fs::rename(tmp, dst)
                    .map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), dst.display()))
            }
            DiskBatchOp::Remove { dst } => {
                if dst.exists() {
                    std::fs::remove_file(dst)
                        .map_err(|e| format!("remove_file {}: {e}", dst.display()))
                } else {
                    Ok(())
                }
            }
        };
        if let Err(err) = step_res {
            cleanup_tmps(&staged_tmps[idx..]);
            rollback_applied_disk_batch(
                &records,
                &touched_parents,
                tx_dir,
                applied_count,
                pid,
                nonce,
                err,
            )?;
            unreachable!();
        }
        applied_count += 1;
    }

    for parent in &touched_parents {
        if parent.is_dir() {
            if let Err(err) = fsync_dir_checked(parent) {
                rollback_applied_disk_batch(
                    &records,
                    &touched_parents,
                    tx_dir,
                    applied_count,
                    pid,
                    nonce,
                    err,
                )?;
                unreachable!();
            }
        }
    }
    Ok(PreparedDiskTxCommit {
        tx_dir: tx_dir.map(Path::to_path_buf),
        records,
        touched_parents,
        applied_count,
        pid,
        nonce,
        _dest_locks: dest_locks,
    })
}

/// Apply a standalone multi-file disk batch with complete prior fingerprint verification,
/// durable recovery journal, and immediate disk-only finalization.
pub(crate) fn apply_disk_batch_atomic_with_journal_checked(
    ops: &[DiskBatchOp],
    tx_dir: Option<&Path>,
    expected_prior_fps: Option<&std::collections::BTreeMap<PathBuf, String>>,
) -> Result<Option<String>, String> {
    let guard = apply_disk_batch_atomic_two_phase(ops, tx_dir, expected_prior_fps, None)?;
    guard.finalize_disk_only()
}

