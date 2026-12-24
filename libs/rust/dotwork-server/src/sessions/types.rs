//! Core session data types, guard wrappers, and typed path helpers extracted from `sessions/mod.rs`.

use super::*;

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
pub(super) const STREAM_IDLE_TTL_MS: u64 = 30_000;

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

pub(super) fn read_git_head_for_path(path: Option<&Path>) -> Option<String> {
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
pub(crate) struct PcRelPath(pub(super) String);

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
pub(crate) struct WorkspacePcPath(pub(super) String);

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
    pub(super) last_style_id: Option<String>,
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

pub(super) fn has_parent_dir_component(path: &Path) -> bool {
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
pub(super) struct ActiveTurnHandle {
    pub(super) turn_id: String,
    pub(super) cancelled: Arc<std::sync::atomic::AtomicBool>,
    pub(super) cancel_notify: Arc<tokio::sync::Notify>,
    pub(super) steer_tx: tokio::sync::mpsc::UnboundedSender<String>,
}

pub(super) struct ActiveTurnGuard<'a> {
    pub(super) store: &'a SessionStore,
    pub(super) session_id: String,
    pub(super) turn_id: String,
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
pub(super) struct ActiveShotgunWorkerHandle {
    pub(super) worker_id: String,
    pub(super) name: String,
    pub(super) cancel_tx: tokio::sync::watch::Sender<bool>,
}

pub(super) struct ActiveShotgunRun {
    pub(super) session_id: String,
    pub(super) run_id: String,
    pub(super) cancel_all_tx: tokio::sync::watch::Sender<bool>,
    pub(super) workers: HashMap<String, ActiveShotgunWorkerHandle>,
}

