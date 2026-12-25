//! Engine-blind, actor-blind multiplayer & AI Reconciliation Kernel.
//!
//! Humans (Desktop/Web), remote multiplayer peers, and AI agents (MCP / Studio Chat) all submit
//! the exact same [`ActorBatch`] of addressable, invertible [`StateOp`]s through ONE reconciler:
//!
//! 1. **Canonical Hierarchical Addressing ([`FieldPath`]):** Every mutable field (Paperclip AST
//!    arg, style declaration, nested style sub-key, token, prop, frame, or design dial/role/scene)
//!    maps to a slash-delimited [`FieldPath`]. Two ops commute iff neither path is a prefix of the
//!    other.
//! 2. **Uniform [`Actor`] Identity:** No `if origin == "designer"` vs `"claude"` special-cases.
//!    Locks ([`FieldLock`]) and ephemeral drag/edit holds ([`FieldLease`]) are owned by an
//!    `actor.id`; any other actor (human OR AI) colliding with a lock or active lease is handled
//!    by the exact same rule.
//! 3. **Path-Level Commutative Merge:** A batch submitted against `base_rev < current_rev`
//!    auto-merges cleanly whenever its paths are disjoint from all paths committed since `base_rev`.
//! 4. **Per-Actor Inverse-Op Undo & Selective Revert:** Every committed [`ReconcileEntry`] keeps
//!    its exact algebraic `inverse_ops`, allowing each participant to undo their own edits (or
//!    selectively revert a specific collaborator's transaction) without clobbering peer work.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::observe::ParticipantKind;

/// Canonical hierarchical address of any mutable field in a Dotwork session.
/// Prefix containment defines conflict & lock scope (e.g. locking `pc/theme.pc/token/palette`
/// automatically protects `pc/theme.pc/token/palette/gold`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FieldPath(pub Vec<String>);

impl FieldPath {
    pub fn new(segments: Vec<String>) -> Self {
        Self(segments.into_iter().filter(|s| !s.is_empty()).collect())
    }

    pub fn parse(raw: &str) -> Self {
        Self::new(raw.split('/').map(str::to_string).collect())
    }

    /// P1.4: Canonical [`FieldPath`] for any workspace document path (`pc/<rel>`, `design/...`,
    /// `thread/...`, `file/...`, or non-`.pc` host files like `code/app.ts` -> `["file", "code", "app.ts"]`),
    /// matching the exact addressing used by `StateOp::field_path()` and reconciler locks!
    pub fn from_workspace_path(ws_path: &str) -> Self {
        let trimmed = ws_path.trim().trim_start_matches('/');
        if let Some(rel) = trimmed.strip_prefix("pc/") {
            return Self::pc_file(rel);
        }
        if trimmed.starts_with("design/")
            || trimmed.starts_with("thread/")
            || trimmed.starts_with("file/")
        {
            return Self::parse(trimmed);
        }
        Self::workspace_file(trimmed)
    }

    /// Canonicalize `["pc", "components", "card.pc", "el", "root"]` and internal `.` segments
    /// (`"components/./card.pc"`) into `["pc", "components/card.pc", "el", "root"]` so nested `.pc`
    /// paths match identically whether constructed via `FieldPath::pc_file`/`pc_field` or
    /// `FieldPath::parse` (P1.4 + P1.6)!
    fn canonical_segments_for_conflict(&self) -> Vec<String> {
        if self.0.first().map(String::as_str) == Some("pc") && self.0.len() >= 2 {
            if self.0[1].ends_with(".pc") {
                let norm = paperclip::semantic::normalize_path(&self.0[1]);
                if norm != self.0[1] {
                    let mut out = self.0.clone();
                    out[1] = norm;
                    return out;
                }
            } else if self.0.len() >= 3 {
                if let Some(pc_idx) = self.0.iter().skip(1).position(|s| s.ends_with(".pc")) {
                    let end_idx = 1 + pc_idx;
                    let joined = paperclip::semantic::normalize_path(&self.0[1..=end_idx].join("/"));
                    let mut out = Vec::with_capacity(self.0.len() - pc_idx);
                    out.push("pc".to_string());
                    out.push(joined);
                    out.extend(self.0[(end_idx + 1)..].iter().cloned());
                    return out;
                }
            }
        }
        // Normalize bare workspace file namespaces (`code/...`, `engines/...`,
        // `sources/...`) to the canonical `["file", ...]` form used by `from_workspace_path` so
        // locks/leases acquired via `FieldPath::parse("code/app.ts")` conflict identically with
        // `FieldPath::from_workspace_path("code/app.ts")`!
        if matches!(
            self.0.first().map(String::as_str),
            Some("code" | "engines" | "sources")
        ) && self.0.len() >= 2
        {
            let mut out = Vec::with_capacity(self.0.len() + 1);
            out.push("file".to_string());
            out.extend(self.0.iter().cloned());
            return out;
        }
        self.0.clone()
    }

    pub fn display(&self) -> String {
        self.0.join("/")
    }

    /// Returns `true` iff both paths are non-empty and `self` is equal to or an ancestor of `other`.
    pub fn is_prefix_of(&self, other: &FieldPath) -> bool {
        collab_guard::FieldPath(self.canonical_segments_for_conflict())
            .is_prefix_of(&collab_guard::FieldPath(other.canonical_segments_for_conflict()))
    }

    /// Two field paths conflict iff both are non-empty and one is a prefix of the other.
    pub fn conflicts_with(&self, other: &FieldPath) -> bool {
        collab_guard::FieldPath(self.canonical_segments_for_conflict())
            .conflicts_with(&collab_guard::FieldPath(other.canonical_segments_for_conflict()))
    }

    pub fn pc_field(rel_path: &str, op: &paperclip::MutationOp) -> Self {
        let trimmed = rel_path.trim_start_matches('/');
        // `rel_path` is already PC-relative — do NOT strip `pc/` so nested
        // `pc/card.pc` (workspace `pc/pc/card.pc`) stays strictly distinct from root `card.pc`!
        let clean = paperclip::semantic::normalize_path(trimmed);
        let mut segs = vec!["pc".to_string(), clean];
        segs.extend(op.address_segments());
        Self::new(segs)
    }

    pub fn pc_file(rel_path: &str) -> Self {
        let trimmed = rel_path.trim_start_matches('/');
        // `rel_path` is already PC-relative — do NOT strip `pc/` so
        // `FieldPath::from_workspace_path("pc/pc/card.pc")` and `FieldPath::parse("pc/pc/card.pc")`
        // both map to `["pc", "pc/card.pc"]` without colliding with `["pc", "card.pc"]`!
        let clean = paperclip::semantic::normalize_path(trimmed);
        Self::new(vec!["pc".to_string(), clean])
    }

    pub fn room_thread(thread_id: &str) -> Self {
        Self::new(vec!["thread".to_string(), thread_id.trim().to_string()])
    }

    pub fn design_param(design_id: &str, param: &str) -> Self {
        let bare = param.strip_prefix("param.").unwrap_or(param);
        Self::new(vec![
            "design".to_string(),
            design_id.to_string(),
            "param".to_string(),
            bare.to_string(),
        ])
    }

    pub fn design_role(design_id: &str, role: &str) -> Self {
        Self::new(vec![
            "design".to_string(),
            design_id.to_string(),
            "role".to_string(),
            role.to_string(),
        ])
    }

    pub fn design_scene(design_id: &str) -> Self {
        Self::new(vec![
            "design".to_string(),
            design_id.to_string(),
            "scene".to_string(),
        ])
    }

    pub fn design_trigger(design_id: &str) -> Self {
        Self::new(vec![
            "design".to_string(),
            design_id.to_string(),
            "trigger".to_string(),
        ])
    }

    pub fn workspace_file(rel_path: &str) -> Self {
        let mut segs = vec!["file".to_string()];
        segs.extend(
            rel_path
                .trim()
                .trim_start_matches('/')
                .split('/')
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        );
        Self::new(segs)
    }
}

/// Uniform identity for any participant submitting edits (human, remote peer, AI agent, tool).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Actor {
    pub id: String,
    pub kind: ParticipantKind,
    pub name: String,
}

impl Actor {
    pub fn new(id: impl Into<String>, kind: ParticipantKind, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
        }
    }

    /// Normalize legacy origin strings (`"designer"`, `"claude"`, `"mcp"`, `"human:maya"`, etc.)
    /// into a canonical [`Actor`] without scattering role checks throughout the codebase.
    pub fn from_origin(origin: &str) -> Self {
        let trimmed = origin.trim();
        if let Some(rest) = trimmed.strip_prefix("human:") {
            return Self::new(trimmed, ParticipantKind::Human, rest);
        }
        if let Some(rest) = trimmed.strip_prefix("agent:") {
            return Self::new(trimmed, ParticipantKind::Agent, rest);
        }
        if let Some(rest) = trimmed.strip_prefix("mcp:") {
            return Self::new(trimmed, ParticipantKind::Agent, rest);
        }
        if let Some(rest) = trimmed.strip_prefix("tool:") {
            return Self::new(trimmed, ParticipantKind::Tool, rest);
        }
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("designer")
            || trimmed.eq_ignore_ascii_case("human")
            || trimmed.eq_ignore_ascii_case("user")
        {
            return Self::new("human:designer", ParticipantKind::Human, "Designer");
        }
        if trimmed.eq_ignore_ascii_case("claude")
            || trimmed.eq_ignore_ascii_case("ai")
            || trimmed.eq_ignore_ascii_case("assistant")
            || trimmed.eq_ignore_ascii_case("mcp")
        {
            return Self::new(
                format!("agent:{}", trimmed.to_ascii_lowercase()),
                ParticipantKind::Agent,
                trimmed,
            );
        }
        Self::new(trimmed, ParticipantKind::Human, trimmed)
    }

    /// History attribution tag (`"ai"` vs `"user"`) derived purely from `ParticipantKind`.
    pub fn history_by(&self) -> &'static str {
        match self.kind {
            ParticipantKind::Agent => "ai",
            ParticipantKind::Human | ParticipantKind::Tool => "user",
        }
    }
}

/// Invertible operations on structured Design metadata (params, color roles, scene, trigger).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum DesignFieldOp {
    SetParam { key: String, value: Value },
    RemoveParam { key: String },
    SetRole { key: String, hex: String },
    RemoveRole { key: String },
    SetScene { scene: String },
    ClearScene,
    SetTrigger { trigger: String },
    ClearTrigger,
}

/// One addressable, algebraically invertible state mutation across any document or design field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "domain", rename_all = "camelCase")]
pub enum StateOp {
    Pc {
        path: String,
        #[serde(flatten)]
        op: paperclip::MutationOp,
    },
    /// Full-file Paperclip write routed through the unified reconciler (locks, leases, base_rev, inverse undo).
    PcReplace {
        path: String,
        content: String,
    },
    /// Inverse op for removing a newly created `.pc` file on selective revert / undo.
    PcRemove {
        path: String,
    },
    Design {
        design_id: String,
        #[serde(flatten)]
        op: DesignFieldOp,
    },
    /// Invertible text file write (e.g. `code/behavior.js`, `engines/<name>/schema.json`, JSON manifests).
    WorkspaceText {
        path: String,
        content: String,
    },
    /// Invertible binary asset write referencing a workspace-scoped `BlobStore` `sha256` (e.g. `assets/layer.png`).
    WorkspaceBlob {
        path: String,
        sha256: String,
    },
    /// Inverse op removing a newly created text or binary workspace file on selective revert / undo.
    WorkspaceRemove {
        path: String,
    },
}

impl StateOp {
    pub fn field_path(&self) -> FieldPath {
        match self {
            StateOp::Pc { path, op } => FieldPath::pc_field(path, op),
            StateOp::PcReplace { path, .. } | StateOp::PcRemove { path } => FieldPath::pc_file(path),
            StateOp::WorkspaceText { path, .. }
            | StateOp::WorkspaceBlob { path, .. }
            | StateOp::WorkspaceRemove { path } => FieldPath::workspace_file(path),
            StateOp::Design { design_id, op } => match op {
                DesignFieldOp::SetParam { key, .. } | DesignFieldOp::RemoveParam { key } => {
                    FieldPath::design_param(design_id, key)
                }
                DesignFieldOp::SetRole { key, .. } | DesignFieldOp::RemoveRole { key } => {
                    FieldPath::design_role(design_id, key)
                }
                DesignFieldOp::SetScene { .. } | DesignFieldOp::ClearScene => {
                    FieldPath::design_scene(design_id)
                }
                DesignFieldOp::SetTrigger { .. } | DesignFieldOp::ClearTrigger => {
                    FieldPath::design_trigger(design_id)
                }
            },
        }
    }
}

/// Declarative conflict handling chosen by the caller (no hidden role-based `if/else` in the engine).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    /// Auto-merge disjoint paths; reject if a path was modified since `base_rev`, locked, or leased.
    #[default]
    RejectOnConflict,
    /// Auto-merge disjoint paths; if a path is held under another actor's active lease, defer the
    /// batch and replay it cleanly when the lease releases; still rejects hard locks.
    DeferOnLease,
    /// Respect hard locks & active leases, but allow overwriting stale same-path revisions.
    LastWriteWins,
}

/// A hard lock on a hierarchical [`FieldPath`] owned by one actor (or system-wide when `owner` is `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldLock {
    pub path: FieldPath,
    pub owner: Option<String>,
}

/// A batch deferred while another actor holds an active drag/interaction lease.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeferredBatch {
    pub actor: Actor,
    pub label: String,
    pub ops: Vec<StateOp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_rev: Option<u64>,
    pub queued_at_ms: u64,
}

/// An ephemeral hold/lease on a [`FieldPath`] (e.g. while dragging an orb, scrubbing a dial, or
/// claiming a Room comment thread). Carries a monotonic fencing `lease_token` so an expired worker
/// can never renew or release a lease that another actor subsequently acquired.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldLease {
    pub id: String,
    pub path: FieldPath,
    pub holder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub lease_token: u64,
    pub expires_at_ms: u64,
    #[serde(default)]
    pub deferred: Vec<DeferredBatch>,
}

/// Structured reason a single [`StateOp`] conflicted during reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "camelCase")]
pub enum ConflictReason {
    Locked {
        lock_path: String,
        owner: Option<String>,
    },
    HeldByLease {
        lease_id: String,
        lease_path: String,
        holder: String,
    },
    ConcurrentWrite {
        conflicting_rev: u64,
        by_actor: String,
        conflicting_path: String,
    },
    EpochMismatch {
        expected_epoch: u64,
        current_epoch: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldConflict {
    pub path: String,
    pub detail: ConflictReason,
}

/// Decision returned by [`SessionReconciler::prepare_batch`].
#[derive(Debug, Clone, PartialEq)]
pub enum ReconcileDecision {
    /// Safe to commit immediately (including disjoint auto-merges when `merged_over_revs > 0`).
    Apply {
        ops: Vec<StateOp>,
        merged_over_revs: u64,
    },
    /// Queued cleanly on an active lease; will be replayed when the lease releases.
    Deferred {
        lease_id: String,
        holder: String,
        paths: Vec<String>,
    },
    /// Refused cleanly with exact per-field conflict reasons (nothing mutated).
    Blocked { conflicts: Vec<FieldConflict> },
}

/// One committed entry in the addressable op-log, storing exact algebraic inverse ops for
/// per-actor Undo and selective Revert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileEntry {
    pub id: String,
    pub rev: u64,
    pub at_ms: u64,
    pub actor: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx_group_id: Option<String>,
    pub label: String,
    pub forward_ops: Vec<StateOp>,
    pub inverse_ops: Vec<StateOp>,
    pub touched_paths: Vec<FieldPath>,
    #[serde(default)]
    pub undone: bool,
    /// C9 (`P1-01`): Workspace revision at which this entry was undone, used as the concurrency
    /// base for `redo_actor()` so legitimate create -> Undo -> Redo is never blocked by its own Undo!
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_at_rev: Option<u64>,
    /// Optional tx id this entry reverted/undid (prevents undoing an undo as a normal forward op).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverts_tx_id: Option<String>,
}

/// Compact metadata summary of a [`ReconcileEntry`] for session snapshots.
/// Omits full `forward_ops` / `inverse_ops` (which can hold megabytes of `PcReplace` file bodies).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileEntrySummary {
    pub id: String,
    pub rev: u64,
    pub at_ms: u64,
    pub actor: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx_group_id: Option<String>,
    pub label: String,
    pub op_count: usize,
    pub touched_paths: Vec<FieldPath>,
    #[serde(default)]
    pub undone: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverts_tx_id: Option<String>,
}

impl ReconcileEntry {
    pub fn summary(&self) -> ReconcileEntrySummary {
        ReconcileEntrySummary {
            id: self.id.clone(),
            rev: self.rev,
            at_ms: self.at_ms,
            actor: self.actor.clone(),
            session_id: self.session_id.clone(),
            tx_group_id: self.tx_group_id.clone(),
            label: self.label.clone(),
            op_count: self.forward_ops.len(),
            touched_paths: self.touched_paths.clone(),
            undone: self.undone,
            reverts_tx_id: self.reverts_tx_id.clone(),
        }
    }
}

/// Maximum number of `ReconcileEntry` records kept resident in memory per session.
/// Older entries are evicted monotonically while advancing `retained_floor_rev` so stale
/// `base_rev < retained_floor_rev` edits fail closed instead of silently skipping conflict checks.
pub const MAX_RETAINED_RECONCILE_ENTRIES: usize = 256;

/// Unified multiplayer & AI reconciler held by each live session.
#[derive(Debug, Clone, Default)]
pub struct SessionReconciler {
    locks: BTreeMap<String, FieldLock>,
    leases: BTreeMap<String, FieldLease>,
    /// Deferred batches rescued from expired, stolen, or evicted leases until drained & replayed.
    pending_deferred: Vec<DeferredBatch>,
    entries: Vec<ReconcileEntry>,
    retained_floor_rev: u64,
    next_tx_seq: u64,
    next_lease_seq: u64,
}

impl SessionReconciler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Highest revision evicted from `entries`. Any non-LWW edit with `base_rev < retained_floor_rev`
    /// fails closed so bounded retention never hides concurrent writes.
    pub fn retained_floor_rev(&self) -> u64 {
        self.retained_floor_rev
    }

    fn prune_expired_leases_into_pending(&mut self, now_ms: u64) {
        let expired_ids: Vec<String> = self
            .leases
            .iter()
            .filter(|(_, l)| l.expires_at_ms > 0 && now_ms >= l.expires_at_ms)
            .map(|(id, _)| id.clone())
            .collect();
        for id in expired_ids {
            if let Some(lease) = self.leases.remove(&id) {
                self.pending_deferred.extend(lease.deferred);
            }
        }
    }

    pub fn prune_expired_leases(&mut self, now_ms: u64) -> Vec<DeferredBatch> {
        self.prune_expired_leases_into_pending(now_ms);
        std::mem::take(&mut self.pending_deferred)
    }

    /// Drain any deferred batches rescued from expired, stolen, or evicted leases.
    pub fn take_pending_deferred(&mut self, now_ms: u64) -> Vec<DeferredBatch> {
        self.prune_expired_leases(now_ms)
    }

    pub fn set_lock(&mut self, path: FieldPath, owner: Option<String>) {
        self.locks
            .insert(path.display(), FieldLock { path, owner });
    }

    pub fn clear_lock(&mut self, path: &FieldPath) -> bool {
        self.locks.remove(&path.display()).is_some()
    }

    /// Replace all locks owned by `owner` under `prefix` (e.g. syncing `StudioFocus.locked_params`
    /// into the unified lock table cleanly without duplicating a second lock store).
    /// M26 (`P0-4`): Never overwrite or steal a conflicting lock already owned by another actor.
    pub fn sync_owner_locks_under(
        &mut self,
        owner: &str,
        prefix: &FieldPath,
        next_paths: Vec<FieldPath>,
    ) {
        self.locks.retain(|_, lock| {
            !(lock.owner.as_deref() == Some(owner) && prefix.is_prefix_of(&lock.path))
        });
        for p in next_paths {
            let blocked_by_foreign = self.locks.values().any(|existing| {
                existing.path.conflicts_with(&p) && existing.owner.as_deref() != Some(owner)
            });
            if !blocked_by_foreign {
                self.set_lock(p, Some(owner.to_string()));
            }
        }
    }

    /// Clear every [`FieldLock`] currently owned by `owner` (e.g. when an ephemeral `ws:human-N`
    /// connection disconnects — `P1-5`), returning the cleared paths for event broadcast.
    pub fn clear_locks_for_owner(&mut self, owner: &str) -> Vec<FieldPath> {
        let mut cleared = Vec::new();
        self.locks.retain(|_, lock| {
            if lock.owner.as_deref() == Some(owner) {
                cleared.push(lock.path.clone());
                false
            } else {
                true
            }
        });
        cleared
    }

    pub fn active_locks(&self) -> Vec<FieldLock> {
        self.locks.values().cloned().collect()
    }

    pub fn acquire_lease(
        &mut self,
        holder: impl Into<String>,
        path: FieldPath,
        ttl_ms: u64,
        now_ms: u64,
    ) -> Result<FieldLease, FieldConflict> {
        self.acquire_lease_for_session(holder, None, None, path, ttl_ms, now_ms)
    }

    /// Acquire a fenced [`FieldLease`] optionally bound to a resumable `session_id` and
    /// transient `channel_id`, enforcing breadth caps (no root `/` lease).
    pub fn acquire_lease_for_session(
        &mut self,
        holder: impl Into<String>,
        session_id: Option<String>,
        channel_id: Option<String>,
        path: FieldPath,
        ttl_ms: u64,
        now_ms: u64,
    ) -> Result<FieldLease, FieldConflict> {
        self.prune_expired_leases_into_pending(now_ms);
        let holder = holder.into();
        // Breadth cap: refuse root/empty or single-domain-only leases (e.g. "/" or "pc").
        if path.0.len() < 2 {
            return Err(FieldConflict {
                path: path.display(),
                detail: ConflictReason::Locked {
                    lock_path: "/".to_string(),
                    owner: Some("system:lease-breadth-cap".to_string()),
                },
            });
        }
        // Check if another session/actor already holds a conflicting lease.
        for lease in self.leases.values() {
            let same_owner = match (&session_id, &lease.session_id) {
                (Some(a), Some(b)) => a == b,
                _ => lease.holder == holder,
            };
            if !same_owner && lease.path.conflicts_with(&path) {
                return Err(FieldConflict {
                    path: path.display(),
                    detail: ConflictReason::HeldByLease {
                        lease_id: lease.id.clone(),
                        lease_path: lease.path.display(),
                        holder: lease.holder.clone(),
                    },
                });
            }
        }
        // Renew existing identical lease by the same session/holder if present.
        if let Some(existing) = self.leases.values_mut().find(|l| {
            let same_owner = match (&session_id, &l.session_id) {
                (Some(a), Some(b)) => a == b,
                _ => l.holder == holder,
            };
            same_owner && l.path == path
        }) {
            existing.expires_at_ms = now_ms.saturating_add(ttl_ms.max(500));
            if channel_id.is_some() {
                existing.channel_id = channel_id;
            }
            return Ok(existing.clone());
        }
        self.next_lease_seq += 1;
        let token = self.next_lease_seq;
        let id = format!("lease-{token}");
        let lease = FieldLease {
            id: id.clone(),
            path,
            holder,
            session_id,
            channel_id,
            lease_token: token,
            expires_at_ms: now_ms.saturating_add(ttl_ms.max(500)),
            deferred: Vec::new(),
        };
        self.leases.insert(id, lease.clone());
        Ok(lease)
    }

    /// Release every lease bound to an evicted resumable `session_id`.
    pub fn release_leases_for_session(&mut self, session_id: &str) -> Vec<FieldLease> {
        let ids: Vec<String> = self
            .leases
            .iter()
            .filter(|(_, l)| l.session_id.as_deref() == Some(session_id))
            .map(|(id, _)| id.clone())
            .collect();
        ids.into_iter()
            .filter_map(|id| {
                let mut lease = self.leases.remove(&id)?;
                self.pending_deferred.extend(std::mem::take(&mut lease.deferred));
                Some(lease)
            })
            .collect()
    }

    /// Re-queue deferred batches released from a revoked lease so they are never silently dropped.
    pub fn push_pending_deferred(&mut self, batches: Vec<DeferredBatch>) {
        self.pending_deferred.extend(batches);
    }

    /// Owner override/steal: forcibly break any active lease colliding with `path`.
    pub fn steal_leases_on_path(&mut self, path: &FieldPath) -> Vec<FieldLease> {
        let ids: Vec<String> = self
            .leases
            .iter()
            .filter(|(_, l)| l.path.conflicts_with(path))
            .map(|(id, _)| id.clone())
            .collect();
        ids.into_iter()
            .filter_map(|id| {
                let mut lease = self.leases.remove(&id)?;
                self.pending_deferred.extend(std::mem::take(&mut lease.deferred));
                Some(lease)
            })
            .collect()
    }

    /// Invalidate all active leases and prior-epoch undo entries on a workspace `epoch` bump
    /// (e.g. `git checkout` / branch switch / gross external rewrite), returning both revoked
    /// leases and every dropped deferred batch so callers emit explicit `deferred_batch_rejected`
    /// notifications instead of silently dropping queued agent edits (`UC-05`).
    pub fn invalidate_for_epoch_bump(&mut self) -> (Vec<FieldLease>, Vec<DeferredBatch>) {
        let mut dropped_deferred = std::mem::take(&mut self.pending_deferred);
        let mut revoked = Vec::with_capacity(self.leases.len());
        for (_, mut lease) in std::mem::take(&mut self.leases) {
            dropped_deferred.extend(std::mem::take(&mut lease.deferred));
            revoked.push(lease);
        }
        for entry in &mut self.entries {
            entry.undone = true;
            entry.forward_ops.clear();
            entry.inverse_ops.clear();
        }
        (revoked, dropped_deferred)
    }

    /// Invalidate stale per-session undo/redo `inverse_ops` after a global workspace history
    /// jump (`undo` / `redo` / `restore_history`) while preserving active locks & leases.
    pub fn invalidate_undo_entries_after_global_restore(&mut self, restored_rev: u64) {
        self.retained_floor_rev = self.retained_floor_rev.max(restored_rev);
        for entry in &mut self.entries {
            entry.undone = true;
            entry.forward_ops.clear();
            entry.inverse_ops.clear();
        }
    }

    /// Remap element `source_id` segments on active leases and locks when structural `idRemap` occurs.
    pub fn remap_paths_for_file(&mut self, rel_file: &str, id_remap: &BTreeMap<String, String>) {
        if id_remap.is_empty() {
            return;
        }
        // Callers pass canonical `.pc` relative paths (e.g. `pc/card.pc` for nested
        // files); never strip a leading `pc/` prefix a second time!
        let clean = rel_file.trim_start_matches('/');
        let remap_fp = |fp: &mut FieldPath| {
            if fp.0.len() >= 4 && fp.0[0] == "pc" && fp.0[1] == clean && fp.0[2] == "el" {
                if let Some(next) = id_remap.get(&fp.0[3]) {
                    fp.0[3] = next.clone();
                }
            }
        };
        for lease in self.leases.values_mut() {
            remap_fp(&mut lease.path);
        }
        let mut rebuilt_locks = BTreeMap::new();
        for (_, mut lock) in std::mem::take(&mut self.locks) {
            remap_fp(&mut lock.path);
            rebuilt_locks.insert(lock.path.display(), lock);
        }
        self.locks = rebuilt_locks;
    }

    /// Verify a caller still owns an active lease with the exact fencing `lease_token`.
    pub fn verify_lease(
        &mut self,
        path: &FieldPath,
        holder: &str,
        lease_token: u64,
        now_ms: u64,
    ) -> Result<&FieldLease, FieldConflict> {
        self.prune_expired_leases_into_pending(now_ms);
        if let Some(lease) = self.leases.values().find(|l| &l.path == path) {
            if lease.holder == holder && lease.lease_token == lease_token {
                return Ok(lease);
            }
            return Err(FieldConflict {
                path: path.display(),
                detail: ConflictReason::HeldByLease {
                    lease_id: lease.id.clone(),
                    lease_path: lease.path.display(),
                    holder: lease.holder.clone(),
                },
            });
        }
        Err(FieldConflict {
            path: path.display(),
            detail: ConflictReason::HeldByLease {
                lease_id: String::new(),
                lease_path: path.display(),
                holder: "expired".to_string(),
            },
        })
    }

    /// Release a lease only if the caller presents the active `holder` and fencing `lease_token`.
    pub fn release_fenced_lease(
        &mut self,
        path: &FieldPath,
        holder: &str,
        lease_token: u64,
        now_ms: u64,
    ) -> Result<(FieldLease, Vec<DeferredBatch>), FieldConflict> {
        let lease_id = self.verify_lease(path, holder, lease_token, now_ms)?.id.clone();
        let (lease, deferred) = self.release_lease(&lease_id).expect("verified lease exists");
        Ok((lease, deferred))
    }

    /// Look up the currently active lease on an exact [`FieldPath`], pruning expired leases first.
    pub fn active_lease_for(&mut self, path: &FieldPath, now_ms: u64) -> Option<FieldLease> {
        self.prune_expired_leases_into_pending(now_ms);
        self.leases.values().find(|l| &l.path == path).cloned()
    }

    /// M29 (`P1-06`): Single shared hierarchical lock + lease authorization gate used by direct
    /// metadata commands, workspace transactions, and non-reconciler mutation routes so parent
    /// leases/locks (`doc:pc/a.pc`, `meta`, `design:d1`) always protect descendant paths.
    pub fn check_paths_authorized(
        &mut self,
        actor_id: &str,
        session_id: Option<&str>,
        paths: &[FieldPath],
        now_ms: u64,
    ) -> Result<(), String> {
        self.prune_expired_leases_into_pending(now_ms);
        for target in paths {
            for lock in self.locks.values() {
                if lock.path.conflicts_with(target) && lock.owner.as_deref() != Some(actor_id) {
                    return Err(format!(
                        "Blocked by active FieldLock on `{}` (owner `{}`).",
                        target.display(),
                        lock.owner.as_deref().unwrap_or("locked")
                    ));
                }
            }
            for lease in self.leases.values() {
                let same_owner = match (session_id, lease.session_id.as_deref()) {
                    (Some(req_sid), Some(lease_sid)) => req_sid == lease_sid,
                    _ => lease.holder == actor_id,
                };
                if lease.path.conflicts_with(target) && !same_owner {
                    return Err(format!(
                        "Field `{}` is currently leased by `{}` (lease on `{}`).",
                        target.display(),
                        lease.holder,
                        lease.path.display()
                    ));
                }
            }
        }
        Ok(())
    }

    /// Release a lease and return any deferred batches queued while it was held.
    pub fn release_lease(&mut self, lease_id: &str) -> Option<(FieldLease, Vec<DeferredBatch>)> {
        let mut lease = self.leases.remove(lease_id)?;
        let deferred = std::mem::take(&mut lease.deferred);
        Some((lease, deferred))
    }

    /// M33 (`P1-01`): Collect ONLY active foreign channel leases for `actor_id` (pruning expired
    /// leases first), separated from hard `FieldLock`s so external disk observation enforces
    /// active channel leases uniformly while preserving intentional hard-lock override warnings!
    pub fn active_lease_paths_for_actor(
        &mut self,
        actor_id: Option<&str>,
        now_ms: u64,
    ) -> Vec<FieldPath> {
        self.prune_expired_leases_into_pending(now_ms);
        let mut out = Vec::new();
        for lease in self.leases.values() {
            if actor_id.is_none() || Some(lease.holder.as_str()) != actor_id {
                out.push(lease.path.clone());
            }
        }
        out
    }

    /// M30 (`P1-04`): Collect ALL active hard locks AND active foreign leases for `actor_id`
    /// (pruning expired leases first) so EVERY writer (`variations.apply`, `undo`, `redo`,
    /// `restore`, `live_draft_save`, `history_apply`, and `prepare_composition`) enforces ONE
    /// uniform lock + lease authorization authority!
    pub fn blocking_paths_for_actor(
        &mut self,
        actor_id: Option<&str>,
        now_ms: u64,
    ) -> Vec<FieldPath> {
        self.prune_expired_leases_into_pending(now_ms);
        let mut out = Vec::new();
        for lock in self.locks.values() {
            if actor_id.is_none() || lock.owner.as_deref() != actor_id {
                out.push(lock.path.clone());
            }
        }
        for lease in self.leases.values() {
            if actor_id.is_none() || Some(lease.holder.as_str()) != actor_id {
                out.push(lease.path.clone());
            }
        }
        out
    }

    /// Read-only mirror of [`Self::blocking_paths_for_actor`] for read-guarded `prepare` paths
    /// (filters leases by `expires_at_ms > now_ms` without mutating state).
    pub fn blocking_paths_readonly(
        &self,
        actor_id: Option<&str>,
        now_ms: u64,
    ) -> Vec<FieldPath> {
        let mut out = Vec::new();
        for lock in self.locks.values() {
            if actor_id.is_none() || lock.owner.as_deref() != actor_id {
                out.push(lock.path.clone());
            }
        }
        for lease in self.leases.values() {
            if lease.expires_at_ms > now_ms
                && (actor_id.is_none() || Some(lease.holder.as_str()) != actor_id)
            {
                out.push(lease.path.clone());
            }
        }
        out
    }

    pub fn active_leases(&self) -> Vec<FieldLease> {
        self.leases.values().cloned().collect()
    }

    /// Evaluate an incoming batch from ANY actor/session against locks, leases, and concurrent
    /// commits since `base_rev`. Pure policy — zero actor-role hardcoding.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_batch(
        &mut self,
        actor: &Actor,
        label: &str,
        base_rev: Option<u64>,
        current_rev: u64,
        ops: &[StateOp],
        policy: ConflictPolicy,
        now_ms: u64,
    ) -> ReconcileDecision {
        self.prepare_batch_for_session(actor, None, label, base_rev, current_rev, ops, policy, now_ms)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_batch_for_session(
        &mut self,
        actor: &Actor,
        session_id: Option<&str>,
        label: &str,
        base_rev: Option<u64>,
        current_rev: u64,
        ops: &[StateOp],
        policy: ConflictPolicy,
        now_ms: u64,
    ) -> ReconcileDecision {
        self.prepare_batch_for_session_with_extra_paths(
            actor,
            session_id,
            label,
            base_rev,
            current_rev,
            ops,
            &[],
            policy,
            now_ms,
        )
    }

    /// M35 (`P1-04`): Check hard locks and active leases for an explicit set of [`FieldPath`]s
    /// (used for post-staging metadata delta authorization before committing).
    pub fn check_locks_and_leases_for_paths(
        &mut self,
        actor: &Actor,
        session_id: Option<&str>,
        paths: &[FieldPath],
        now_ms: u64,
    ) -> Result<(), Vec<FieldConflict>> {
        self.prune_expired_leases_into_pending(now_ms);
        let mut conflicts = Vec::new();
        for p in paths {
            for lock in self.locks.values() {
                if lock.path.conflicts_with(p)
                    && lock.owner.as_deref() != Some(actor.id.as_str())
                {
                    conflicts.push(FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::Locked {
                            lock_path: lock.path.display(),
                            owner: lock.owner.clone(),
                        },
                    });
                }
            }
        }
        for p in paths {
            for lease in self.leases.values() {
                let same_owner = match (session_id, lease.session_id.as_deref()) {
                    (Some(a), Some(b)) => a == b,
                    _ => lease.holder == actor.id,
                };
                if !same_owner && lease.path.conflicts_with(p) {
                    conflicts.push(FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::HeldByLease {
                            lease_id: lease.id.clone(),
                            lease_path: lease.path.display(),
                            holder: lease.holder.clone(),
                        },
                    });
                }
            }
        }
        if conflicts.is_empty() {
            Ok(())
        } else {
            Err(conflicts)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_batch_for_session_with_extra_paths(
        &mut self,
        actor: &Actor,
        session_id: Option<&str>,
        label: &str,
        base_rev: Option<u64>,
        current_rev: u64,
        ops: &[StateOp],
        extra_paths: &[FieldPath],
        policy: ConflictPolicy,
        now_ms: u64,
    ) -> ReconcileDecision {
        self.prune_expired_leases_into_pending(now_ms);
        let mut paths: Vec<FieldPath> = ops.iter().map(StateOp::field_path).collect();
        for ep in extra_paths {
            if !paths.contains(ep) {
                paths.push(ep.clone());
            }
        }
        let mut conflicts = Vec::new();
        let mut blocking_lease_id: Option<(String, String)> = None;

        // 1. Check hard locks (uniformly: only the lock owner may write)
        for p in &paths {
            for lock in self.locks.values() {
                if lock.path.conflicts_with(p)
                    && lock.owner.as_deref() != Some(actor.id.as_str())
                {
                    conflicts.push(FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::Locked {
                            lock_path: lock.path.display(),
                            owner: lock.owner.clone(),
                        },
                    });
                }
            }
        }
        if !conflicts.is_empty() {
            return ReconcileDecision::Blocked { conflicts };
        }

        // 2. Check active leases held by other sessions/actors
        for p in &paths {
            for lease in self.leases.values() {
                let same_owner = match (session_id, lease.session_id.as_deref()) {
                    (Some(a), Some(b)) => a == b,
                    _ => lease.holder == actor.id,
                };
                if !same_owner && lease.path.conflicts_with(p) {
                    if blocking_lease_id.is_none() {
                        blocking_lease_id = Some((lease.id.clone(), lease.holder.clone()));
                    }
                    conflicts.push(FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::HeldByLease {
                            lease_id: lease.id.clone(),
                            lease_path: lease.path.display(),
                            holder: lease.holder.clone(),
                        },
                    });
                }
            }
        }
        if !conflicts.is_empty() {
            if policy == ConflictPolicy::DeferOnLease {
                if let Some((lid, holder)) = blocking_lease_id {
                    if let Some(lease) = self.leases.get_mut(&lid) {
                        lease.deferred.push(DeferredBatch {
                            actor: actor.clone(),
                            label: label.to_string(),
                            ops: ops.to_vec(),
                            base_rev: base_rev.or_else(|| (current_rev > 0).then_some(current_rev)),
                            queued_at_ms: now_ms,
                        });
                    }
                    return ReconcileDecision::Deferred {
                        lease_id: lid,
                        holder,
                        paths: paths.iter().map(FieldPath::display).collect(),
                    };
                }
            }
            return ReconcileDecision::Blocked { conflicts };
        }

        // 3. Path-level commutative reconciliation against commits since `base_rev`.
        // Enforce canonical `dotwork_workspace_core::validate_base_rev` uniformly
        // across core, store, and server (rejecting `baseRev == 0` and future `baseRev > current_rev`)!
        let validated_base = match dotwork_workspace_core::validate_base_rev(base_rev, current_rev)
        {
            Ok(v) => v,
            Err(reason) => {
                let target_paths = if paths.is_empty() {
                    vec![FieldPath::parse("workspace")]
                } else {
                    paths.clone()
                };
                for p in &target_paths {
                    conflicts.push(FieldConflict {
                        path: p.display(),
                        detail: ConflictReason::ConcurrentWrite {
                            conflicting_rev: current_rev,
                            by_actor: "system:reconciler-rev".to_string(),
                            conflicting_path: reason.clone(),
                        },
                    });
                }
                return ReconcileDecision::Blocked { conflicts };
            }
        };
        let merged_over_revs = match validated_base.filter(|&r| r < current_rev) {
            Some(base) => {
                if policy != ConflictPolicy::LastWriteWins {
                    if self.retained_floor_rev > 0 && base < self.retained_floor_rev {
                        for p in &paths {
                            conflicts.push(FieldConflict {
                                path: p.display(),
                                detail: ConflictReason::ConcurrentWrite {
                                    conflicting_rev: self.retained_floor_rev,
                                    by_actor: "system:reconciler-floor".to_string(),
                                    conflicting_path: format!(
                                        "base_rev {base} precedes retained floor rev {}",
                                        self.retained_floor_rev
                                    ),
                                },
                            });
                        }
                        return ReconcileDecision::Blocked { conflicts };
                    }
                    for entry in self.entries.iter().filter(|e| e.rev > base) {
                        let same_owner = match (session_id, entry.session_id.as_deref()) {
                            (Some(a), Some(b)) => a == b,
                            _ => entry.actor.id == actor.id,
                        };
                        if same_owner {
                            continue;
                        }
                        for p in &paths {
                            for touched in &entry.touched_paths {
                                if touched.conflicts_with(p) {
                                    conflicts.push(FieldConflict {
                                        path: p.display(),
                                        detail: ConflictReason::ConcurrentWrite {
                                            conflicting_rev: entry.rev,
                                            by_actor: entry.actor.id.clone(),
                                            conflicting_path: touched.display(),
                                        },
                                    });
                                }
                            }
                        }
                    }
                }
                if !conflicts.is_empty() {
                    return ReconcileDecision::Blocked { conflicts };
                }
                current_rev - base
            }
            None => 0,
        };

        ReconcileDecision::Apply {
            ops: ops.to_vec(),
            merged_over_revs,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_committed(
        &mut self,
        rev: u64,
        at_ms: u64,
        actor: Actor,
        label: impl Into<String>,
        forward_ops: Vec<StateOp>,
        inverse_ops: Vec<StateOp>,
        reverts_tx_id: Option<String>,
    ) -> ReconcileEntry {
        self.record_committed_with_meta(
            rev,
            at_ms,
            actor,
            None,
            None,
            label,
            forward_ops,
            inverse_ops,
            reverts_tx_id,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_committed_with_meta(
        &mut self,
        rev: u64,
        at_ms: u64,
        actor: Actor,
        session_id: Option<String>,
        tx_group_id: Option<String>,
        label: impl Into<String>,
        forward_ops: Vec<StateOp>,
        inverse_ops: Vec<StateOp>,
        reverts_tx_id: Option<String>,
    ) -> ReconcileEntry {
        self.next_tx_seq += 1;
        let touched_paths = forward_ops.iter().map(StateOp::field_path).collect();
        let entry = ReconcileEntry {
            id: format!("tx-{}", self.next_tx_seq),
            rev,
            at_ms,
            actor,
            session_id,
            tx_group_id,
            label: label.into(),
            forward_ops,
            inverse_ops,
            touched_paths,
            undone: false,
            undone_at_rev: None,
            reverts_tx_id,
        };
        self.entries.push(entry.clone());
        self.enforce_retention_bound();
        entry
    }

    /// M35 (`P1-04`): Append induced metadata/reactor [`FieldPath`]s onto an already-recorded
    /// reconciler entry so subsequent stale `base_rev` batches detect conflicts on induced metadata!
    pub fn extend_entry_touched_paths(&mut self, tx_id: &str, extra_paths: Vec<FieldPath>) {
        if extra_paths.is_empty() {
            return;
        }
        if let Some(entry) = self.entries.iter_mut().rev().find(|e| e.id == tx_id) {
            for p in extra_paths {
                if !entry.touched_paths.contains(&p) {
                    entry.touched_paths.push(p);
                }
            }
        }
    }

    /// M34 (`P0-03`): Record touched [`FieldPath`]s from a non-reconciler generic workspace
    /// transaction (`/workspace/tx`) in concurrency history so subsequent stale `base_rev` batches
    /// detect the concurrent modification without creating a synthetic per-actor undo entry.
    pub fn record_concurrency_touch(
        &mut self,
        rev: u64,
        at_ms: u64,
        actor: Actor,
        label: impl Into<String>,
        touched_paths: Vec<FieldPath>,
    ) {
        if touched_paths.is_empty() {
            return;
        }
        self.next_tx_seq += 1;
        let entry = ReconcileEntry {
            id: format!("tx-{}", self.next_tx_seq),
            rev,
            at_ms,
            actor,
            session_id: None,
            tx_group_id: None,
            label: label.into(),
            forward_ops: Vec::new(),
            inverse_ops: Vec::new(),
            touched_paths,
            undone: true,
            undone_at_rev: None,
            reverts_tx_id: None,
        };
        self.entries.push(entry);
        self.enforce_retention_bound();
    }

    fn enforce_retention_bound(&mut self) {
        if self.entries.len() <= MAX_RETAINED_RECONCILE_ENTRIES {
            return;
        }
        let mut drop_count = self.entries.len() - MAX_RETAINED_RECONCILE_ENTRIES;
        // Avoid splitting an atomic `tx_group_id` right across the eviction frontier.
        if let Some(boundary_gid) = self
            .entries
            .get(drop_count.saturating_sub(1))
            .and_then(|e| e.tx_group_id.as_deref())
            .map(str::to_string)
        {
            while drop_count < self.entries.len()
                && self.entries[drop_count].tx_group_id.as_deref() == Some(boundary_gid.as_str())
            {
                drop_count += 1;
            }
        }
        for evicted in self.entries.drain(0..drop_count) {
            self.retained_floor_rev = self.retained_floor_rev.max(evicted.rev);
        }
    }

    /// Find the most recent non-undone forward transaction group authored by `session_id` (or
    /// falling back to `actor_id` for legacy callers). Returns entries in reverse-commit order
    /// so applying their `inverse_ops` in sequence cleanly reverts the entire `txGroupId`
    /// atomically, plus `base_rev` (earliest rev in the group) for conflict-checked undo!
    pub fn latest_undoable_group(
        &self,
        session_id: Option<&str>,
        actor_id: &str,
    ) -> Option<(Vec<ReconcileEntry>, u64)> {
        let matches_owner = |e: &ReconcileEntry| -> bool {
            match (session_id, e.session_id.as_deref()) {
                (Some(s), Some(es)) => s == es,
                (Some(_), None) => false,
                (None, _) => e.actor.id == actor_id,
            }
        };
        let latest = self.entries.iter().rev().find(|e| {
            matches_owner(e)
                && !e.undone
                && e.reverts_tx_id.is_none()
                && !e.inverse_ops.is_empty()
        })?;
        let entries: Vec<ReconcileEntry> = if let Some(ref gid) = latest.tx_group_id {
            self.entries
                .iter()
                .rev()
                .filter(|e| {
                    matches_owner(e)
                        && !e.undone
                        && e.reverts_tx_id.is_none()
                        && e.tx_group_id.as_deref() == Some(gid.as_str())
                        && !e.inverse_ops.is_empty()
                })
                .cloned()
                .collect()
        } else {
            vec![latest.clone()]
        };
        let min_rev = entries.iter().map(|e| e.rev).min().unwrap_or(latest.rev);
        Some((entries, min_rev))
    }

    /// Find the most recently undone forward transaction group authored by `session_id` / `actor_id`.
    pub fn latest_redoable_group(
        &self,
        session_id: Option<&str>,
        actor_id: &str,
    ) -> Option<(Vec<ReconcileEntry>, u64)> {
        let matches_owner = |e: &ReconcileEntry| -> bool {
            match (session_id, e.session_id.as_deref()) {
                (Some(s), Some(es)) => s == es,
                (Some(_), None) => false,
                (None, _) => e.actor.id == actor_id,
            }
        };
        let latest = self.entries.iter().rev().find(|e| {
            matches_owner(e)
                && e.undone
                && e.reverts_tx_id.is_none()
                && !e.forward_ops.is_empty()
        })?;
        let entries: Vec<ReconcileEntry> = if let Some(ref gid) = latest.tx_group_id {
            self.entries
                .iter()
                .filter(|e| {
                    matches_owner(e)
                        && e.undone
                        && e.reverts_tx_id.is_none()
                        && e.tx_group_id.as_deref() == Some(gid.as_str())
                        && !e.forward_ops.is_empty()
                })
                .cloned()
                .collect()
        } else {
            vec![latest.clone()]
        };
        // Find the undo entry rev (if recorded) so redo checks conflicts since the undo occurred.
        let undo_rev = self
            .entries
            .iter()
            .rev()
            .find(|e| {
                e.reverts_tx_id
                    .as_deref()
                    .is_some_and(|rid| entries.iter().any(|x| x.id == rid))
            })
            .map(|e| e.rev)
            .unwrap_or_else(|| entries.iter().map(|e| e.rev).max().unwrap_or(latest.rev));
        Some((entries, undo_rev))
    }

    /// Find a specific `tx_group_id` group across the op log (for server-minted "Undo turn" chips).
    pub fn undoable_group_by_id(&self, tx_group_id: &str) -> Option<(Vec<ReconcileEntry>, u64)> {
        let entries: Vec<ReconcileEntry> = self
            .entries
            .iter()
            .rev()
            .filter(|e| {
                !e.undone
                    && e.reverts_tx_id.is_none()
                    && e.tx_group_id.as_deref() == Some(tx_group_id)
                    && !e.inverse_ops.is_empty()
            })
            .cloned()
            .collect();
        if entries.is_empty() {
            return None;
        }
        let min_rev = entries.iter().map(|e| e.rev).min().unwrap_or(0);
        Some((entries, min_rev))
    }

    /// Find the most recent non-undone forward transaction authored by `actor_id` (per-actor Undo).
    pub fn latest_undoable_for_actor(&self, actor_id: &str) -> Option<&ReconcileEntry> {
        self.entries.iter().rev().find(|e| {
            e.actor.id == actor_id
                && !e.undone
                && e.reverts_tx_id.is_none()
                && !e.inverse_ops.is_empty()
        })
    }

    /// Find the most recently undone transaction authored by `actor_id` (per-actor Redo).
    pub fn latest_redoable_for_actor(&self, actor_id: &str) -> Option<&ReconcileEntry> {
        self.entries.iter().rev().find(|e| {
            e.actor.id == actor_id
                && e.undone
                && e.reverts_tx_id.is_none()
                && !e.forward_ops.is_empty()
        })
    }

    pub fn mark_undone(&mut self, tx_id: &str, undone: bool, at_rev: Option<u64>) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == tx_id) {
            entry.undone = undone;
            entry.undone_at_rev = if undone { at_rev } else { None };
        }
    }

    pub fn entry_by_id(&self, tx_id: &str) -> Option<&ReconcileEntry> {
        self.entries.iter().find(|e| e.id == tx_id)
    }

    pub fn entries(&self) -> &[ReconcileEntry] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paperclip::{Expr, MutationOp};
    use serde_json::json;

    #[test]
    fn disjoint_concurrent_human_and_ai_edits_auto_merge_while_same_path_conflicts() {
        let mut rec = SessionReconciler::new();
        let human = Actor::from_origin("human:craig");
        let ai = Actor::from_origin("agent:claude");

        let human_op = StateOp::Pc {
            path: "brushwork.pc".into(),
            op: MutationOp::SetElementArg {
                element_id: "opening/orb_a".into(),
                arg: "at".into(),
                path: vec![],
                value: Expr::List(vec![Expr::Number(0.3), Expr::Number(0.6)]),
            },
        };
        let ai_disjoint_op = StateOp::Pc {
            path: "brushwork.pc".into(),
            op: MutationOp::SetElementStyleDecl {
                element_id: "Ribbon/Thread".into(),
                variant_combo: vec![],
                property: "width".into(),
                value: Expr::Number(0.02),
            },
        };
        let ai_conflicting_op = StateOp::Pc {
            path: "brushwork.pc".into(),
            op: MutationOp::SetElementArg {
                element_id: "opening/orb_a".into(),
                arg: "at".into(),
                path: vec![],
                value: Expr::List(vec![Expr::Number(0.8), Expr::Number(0.2)]),
            },
        };

        // Human commits at rev 2 (based on rev 1)
        assert!(matches!(
            rec.prepare_batch(
                &human,
                "Move orb_a",
                Some(1),
                1,
                std::slice::from_ref(&human_op),
                ConflictPolicy::RejectOnConflict,
                1_000,
            ),
            ReconcileDecision::Apply { merged_over_revs: 0, .. }
        ));
        rec.record_committed(
            2,
            1_000,
            human.clone(),
            "Move orb_a",
            vec![human_op.clone()],
            vec![human_op.clone()],
            None,
        );

        // AI submits a DISJOINT op based on stale rev 1 -> auto-merges cleanly over rev 2!
        assert!(matches!(
            rec.prepare_batch(
                &ai,
                "Widen ribbon",
                Some(1),
                2,
                std::slice::from_ref(&ai_disjoint_op),
                ConflictPolicy::RejectOnConflict,
                1_050,
            ),
            ReconcileDecision::Apply { merged_over_revs: 1, .. }
        ));

        // AI submits a CONFLICTING op to `opening/orb_a/arg/at` based on stale rev 1 -> blocked cleanly!
        match rec.prepare_batch(
            &ai,
            "Move orb_a too",
            Some(1),
            2,
            std::slice::from_ref(&ai_conflicting_op),
            ConflictPolicy::RejectOnConflict,
            1_060,
        ) {
            ReconcileDecision::Blocked { conflicts } => {
                assert_eq!(conflicts.len(), 1);
                assert!(matches!(
                    conflicts[0].detail,
                    ConflictReason::ConcurrentWrite { conflicting_rev: 2, .. }
                ));
            }
            other => panic!("expected Blocked, got {other:?}"),
        }
    }

    #[test]
    fn hierarchical_locks_and_drag_leases_treat_humans_and_ai_uniformly() {
        let mut rec = SessionReconciler::new();
        let craig = Actor::from_origin("human:craig");
        let maya = Actor::from_origin("human:maya");
        let claude = Actor::from_origin("agent:claude");

        // Craig locks `pc/theme.pc/token/palette` -> protects nested `palette.gold` from BOTH Maya AND Claude!
        rec.set_lock(
            FieldPath::parse("pc/theme.pc/token/palette"),
            Some(craig.id.clone()),
        );
        let gold_edit = StateOp::Pc {
            path: "theme.pc".into(),
            op: MutationOp::SetToken {
                name: "palette.gold".into(),
                value: Expr::HexColor("#ffd700".into()),
            },
        };
        assert!(matches!(
            rec.prepare_batch(&craig, "Craig edits own lock", None, 1, std::slice::from_ref(&gold_edit), ConflictPolicy::RejectOnConflict, 100),
            ReconcileDecision::Apply { .. }
        ));
        assert!(matches!(
            rec.prepare_batch(&maya, "Maya blocked by Craig lock", None, 1, std::slice::from_ref(&gold_edit), ConflictPolicy::RejectOnConflict, 100),
            ReconcileDecision::Blocked { .. }
        ));
        assert!(matches!(
            rec.prepare_batch(&claude, "Claude blocked by Craig lock", None, 1, std::slice::from_ref(&gold_edit), ConflictPolicy::RejectOnConflict, 100),
            ReconcileDecision::Blocked { .. }
        ));

        // Craig holds an ephemeral drag lease on `design/main/param/wake`
        let lease = rec
            .acquire_lease(
                craig.id.clone(),
                FieldPath::design_param("main", "wake"),
                3_000,
                1_000,
            )
            .expect("acquire lease");
        let wake_op = StateOp::Design {
            design_id: "main".into(),
            op: DesignFieldOp::SetParam {
                key: "wake".into(),
                value: json!(0.42),
            },
        };

        // Claude submits with `DeferOnLease` -> queued cleanly instead of fighting Craig's drag!
        assert!(matches!(
            rec.prepare_batch(&claude, "Tune wake", None, 1, std::slice::from_ref(&wake_op), ConflictPolicy::DeferOnLease, 1_200),
            ReconcileDecision::Deferred { .. }
        ));

        // When Craig releases the lease, deferred batch flushes ready to commit!
        let (_, deferred) = rec.release_lease(&lease.id).expect("release lease");
        assert_eq!(deferred.len(), 1);
        assert_eq!(deferred[0].actor.id, claude.id);
        assert_eq!(deferred[0].ops, vec![wake_op]);
    }

    #[test]
    fn reconciler_retention_floor_bounds_memory_and_fails_closed_for_stale_base_rev() {
        let mut rec = SessionReconciler::new();
        let alice = Actor::from_origin("human:alice");
        let bob = Actor::from_origin("agent:bob");
        let total = (MAX_RETAINED_RECONCILE_ENTRIES + 24) as u64;
        for rev in 1..=total {
            let op = StateOp::Design {
                design_id: "main".into(),
                op: DesignFieldOp::SetParam {
                    key: format!("p{rev}"),
                    value: json!(rev),
                },
            };
            rec.record_committed(rev, rev * 10, alice.clone(), "step", vec![op], vec![], None);
        }
        assert!(
            rec.entries().len() <= MAX_RETAINED_RECONCILE_ENTRIES,
            "reconciler entries must remain bounded"
        );
        assert!(
            rec.retained_floor_rev() >= 24,
            "retained_floor_rev must track highest evicted rev (got {})",
            rec.retained_floor_rev()
        );
        let unrelated_op = StateOp::Design {
            design_id: "main".into(),
            op: DesignFieldOp::SetParam {
                key: "brand_new".into(),
                value: json!(1),
            },
        };
        // Stale base_rev below retained_floor_rev must fail closed under RejectOnConflict
        assert!(matches!(
            rec.prepare_batch(
                &bob,
                "stale edit",
                Some(1),
                total,
                std::slice::from_ref(&unrelated_op),
                ConflictPolicy::RejectOnConflict,
                999_999,
            ),
            ReconcileDecision::Blocked { .. }
        ));
        // Fresh base_rev at or above retained_floor_rev merges cleanly on disjoint field
        assert!(matches!(
            rec.prepare_batch(
                &bob,
                "fresh edit",
                Some(rec.retained_floor_rev()),
                total,
                std::slice::from_ref(&unrelated_op),
                ConflictPolicy::RejectOnConflict,
                999_999,
            ),
            ReconcileDecision::Apply { .. }
        ));
    }
}
