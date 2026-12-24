//! Pure, zero-I/O content-addressed DAG `HistoryGraph` with beat-owned [`BeatProvenance`].
//!
//! Built cleanly around the single-owner daemon invariant:
//! - Every beat owns its [`BeatProvenance`] (`host_disk`, `disk_baselines`, `meta_conflicts`).
//! - Non-`main` Take commits NEVER bump `main`'s monotonic `rev`.
//! - `compact()` preserves EVERY surviving beat's effective `HostDiskState` (comparing post-compact
//!   vs pre-compact resolution so even beats sitting behind a protected `MemoryOnly` beat never
//!   lose inherited host state!) and every surviving beat's `ConflictProvenance` (including
//!   `ResolvedTombstone`).
//! - `record_published_host_disk_batch()` materializes direct `MemoryOnly` status BEFORE seeding
//!   inherited images so adjacent Keeps NEVER clobber a memory-only checkpoint's nonpublication status!

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::paths::WorkspacePath;
use crate::provenance::{sha256_hex, BeatProvenance, ConflictProvenance, HostDiskState, MetaConflict};

pub const MAIN_REF: &str = "main";
pub const AUTO_COMPACT_TRIGGER_BEATS: usize = 640;
pub const AUTO_COMPACT_KEEP_UNPROTECTED: usize = 384;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum HistoryError {
    #[error("unknown ref `{0}`")]
    UnknownRef(String),
    #[error("unknown beat `{0}`")]
    UnknownBeat(String),
    #[error("ref `{0}` already exists")]
    RefAlreadyExists(String),
    #[error("invalid or read-only ref `{0}`")]
    InvalidRef(String),
    #[error("cannot delete `main` ref")]
    CannotDeleteMain,
    #[error("corrupt or missing blob `{0}`")]
    MissingBlob(String),
    #[error("blob hash mismatch: expected `{expected}`, got `{actual}`")]
    BlobHashMismatch { expected: String, actual: String },
    #[error("cannot mutate `{0}`: document is not valid UTF-8 text")]
    NonUtf8(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DocKind {
    Text,
    Blob,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RetentionPolicy {
    #[default]
    Versioned,
    ImmutableSource,
    Derived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRef {
    pub kind: DocKind,
    pub sha256: String,
    pub media_type: String,
    pub byte_len: u64,
    #[serde(default)]
    pub retention: RetentionPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcEntrypoint {
    pub id: String,
    pub path: String,
    pub target: String,
    pub label: String,
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignMetaState {
    #[serde(default)]
    pub params: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub roles: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_trigger: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMetaState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_module_id: Option<String>,
    #[serde(default)]
    pub active_design_id: String,
    #[serde(default)]
    pub pc_entries: Vec<PcEntrypoint>,
    #[serde(default)]
    pub design_states: BTreeMap<String, DesignMetaState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_style_id: Option<String>,
}

/// Canonical field-path diff between two [`ProjectMetaState`] snapshots.
/// Shared by lock/lease authorization, reconciler conflict recording, and Take conflict confirmation.
pub fn collect_meta_changed_field_paths(
    before: &ProjectMetaState,
    after: &ProjectMetaState,
) -> Vec<String> {
    let mut out = Vec::new();
    if before.engine != after.engine {
        out.push("design/meta/engine".to_string());
    }
    if before.render_module_id != after.render_module_id {
        out.push("design/meta/renderModuleId".to_string());
    }
    if before.active_design_id != after.active_design_id {
        out.push("design/meta/activeDesignId".to_string());
    }
    if before.last_style_id != after.last_style_id {
        out.push("design/meta/lastStyleId".to_string());
    }
    if before.pc_entries != after.pc_entries {
        let before_active = before
            .pc_entries
            .iter()
            .find(|e| e.active)
            .map(|e| e.path.as_str());
        let after_active = after
            .pc_entries
            .iter()
            .find(|e| e.active)
            .map(|e| e.path.as_str());
        if before_active != after_active {
            out.push("design/meta/activePcEntry".to_string());
        }
        let b_map: BTreeMap<&str, &PcEntrypoint> =
            before.pc_entries.iter().map(|e| (e.path.as_str(), e)).collect();
        let a_map: BTreeMap<&str, &PcEntrypoint> =
            after.pc_entries.iter().map(|e| (e.path.as_str(), e)).collect();
        let all_paths: BTreeSet<&str> = b_map.keys().chain(a_map.keys()).copied().collect();
        for p in all_paths {
            if b_map.get(p) != a_map.get(p) {
                out.push(format!("design/meta/pcEntries/{p}"));
            }
        }
    }
    let all_ids: BTreeSet<&str> = before
        .design_states
        .keys()
        .chain(after.design_states.keys())
        .map(String::as_str)
        .collect();
    let empty = DesignMetaState::default();
    for id in all_ids {
        if before.design_states.contains_key(id) != after.design_states.contains_key(id) {
            out.push(format!("design/{id}"));
        }
        let b = before.design_states.get(id).unwrap_or(&empty);
        let a = after.design_states.get(id).unwrap_or(&empty);
        for k in b.params.keys().chain(a.params.keys()).collect::<BTreeSet<_>>() {
            if b.params.get(k) != a.params.get(k) {
                out.push(format!("design/{id}/param/{k}"));
            }
        }
        for k in b.roles.keys().chain(a.roles.keys()).collect::<BTreeSet<_>>() {
            if b.roles.get(k) != a.roles.get(k) {
                out.push(format!("design/{id}/role/{k}"));
            }
        }
        if b.scene != a.scene {
            out.push(format!("design/{id}/scene"));
        }
        if b.active_trigger != a.active_trigger {
            out.push(format!("design/{id}/trigger"));
        }
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeSnapshot {
    pub docs: BTreeMap<WorkspacePath, DocRef>,
    pub meta: ProjectMetaState,
}

impl TreeSnapshot {
    pub fn compute_hash(&self) -> String {
        let canonical = serde_json::to_vec(self).unwrap_or_default();
        sha256_hex(&canonical)
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemoryBlobStore {
    blobs: HashMap<String, Arc<[u8]>>,
}

impl MemoryBlobStore {
    pub fn put(&mut self, bytes: impl Into<Arc<[u8]>>) -> String {
        let bytes = bytes.into();
        let sha = sha256_hex(&bytes);
        self.blobs.entry(sha.clone()).or_insert(bytes);
        sha
    }

    pub fn get_verified(&self, sha: &str) -> Result<Arc<[u8]>, HistoryError> {
        let bytes = self
            .blobs
            .get(sha)
            .ok_or_else(|| HistoryError::MissingBlob(sha.to_string()))?;
        let actual = sha256_hex(bytes);
        if actual != sha {
            return Err(HistoryError::BlobHashMismatch {
                expected: sha.to_string(),
                actual,
            });
        }
        Ok(Arc::clone(bytes))
    }

    pub fn get_text_verified(&self, sha: &str) -> Result<String, HistoryError> {
        let bytes = self.get_verified(sha)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| HistoryError::NonUtf8(sha.to_string()))
    }

    /// Garbage-collect any blobs whose SHA-256 is not in `live` (`C6 P2-03`).
    pub fn retain_keys(&mut self, live: &BTreeSet<String>) {
        self.blobs.retain(|sha, _| live.contains(sha));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocOp {
    PutText {
        path: WorkspacePath,
        content: String,
        media_type: Option<String>,
        retention: Option<RetentionPolicy>,
    },
    PutBlob {
        path: WorkspacePath,
        bytes: Vec<u8>,
        media_type: Option<String>,
        retention: Option<RetentionPolicy>,
    },
    Delete {
        path: WorkspacePath,
    },
    Move {
        from: WorkspacePath,
        to: WorkspacePath,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum HistoryOp {
    Add { path: WorkspacePath, after: DocRef },
    Edit { path: WorkspacePath, before: DocRef, after: DocRef },
    Delete { path: WorkspacePath, before: DocRef },
    Move { from: WorkspacePath, to: WorkspacePath, doc: DocRef },
}

impl HistoryOp {
    pub fn touched_paths(&self) -> Vec<&WorkspacePath> {
        match self {
            HistoryOp::Add { path, .. }
            | HistoryOp::Edit { path, .. }
            | HistoryOp::Delete { path, .. } => vec![path],
            HistoryOp::Move { from, to, .. } => vec![from, to],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BeatKind {
    Initial,
    Edit,
    AiTurn,
    Bookmark,
    ExternalJump,
    ResolutionTombstone,
}

#[derive(Debug, Clone)]
pub struct WorkspaceTx {
    pub author: String,
    pub label: String,
    pub ops: Vec<DocOp>,
    pub next_meta: Option<ProjectMetaState>,
    pub merge_parents: Vec<String>,
    pub external_ref: Option<String>,
}

impl WorkspaceTx {
    pub fn new(author: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            author: author.into(),
            label: label.into(),
            ops: Vec::new(),
            next_meta: None,
            merge_parents: Vec::new(),
            external_ref: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HistoryBeat {
    pub id: String,
    pub parent_id: Option<String>,
    pub merge_parents: Vec<String>,
    pub external_ref: Option<String>,
    pub rev: u64,
    pub at_ms: u64,
    pub author: String,
    pub kind: BeatKind,
    pub label: String,
    pub bookmarked: bool,
    pub ops: Vec<HistoryOp>,
    pub meta_before: ProjectMetaState,
    pub meta_after: ProjectMetaState,
    pub tree_sha256: String,
    pub compacted_parent_hops: usize,
    pub compacted_ancestors: BTreeSet<String>,
    /// Beat-owned immutable provenance (eliminates external `Session` maps!).
    pub provenance: BeatProvenance,
}

impl HistoryBeat {
    pub fn is_protected(&self) -> bool {
        self.bookmarked || matches!(self.kind, BeatKind::Initial | BeatKind::ExternalJump)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitOutcome {
    pub rev: u64,
    pub beat_id: Option<String>,
    pub tree_sha256: String,
    pub changed_paths: Vec<WorkspacePath>,
    pub mutated: bool,
}

#[derive(Debug, Clone)]
pub struct TakeAbortSnapshot {
    ref_name: String,
    prev_ref_head: Option<String>,
    prev_beat_count: usize,
    prev_next_seq: u64,
}

#[derive(Debug, Clone)]
pub struct MainAbortSnapshot {
    prev_rev: u64,
    prev_next_seq: u64,
    prev_beat_count: usize,
    prev_live_beat_id: String,
    prev_live_tree_sha256: String,
    prev_undo_stack: Vec<String>,
    prev_undo_cursor: usize,
}

#[derive(Debug, Clone)]
pub struct NavOutcome {
    pub rev: u64,
    pub from_beat_id: String,
    pub to_beat_id: String,
    pub changed_paths: Vec<WorkspacePath>,
    pub meta: ProjectMetaState,
}

/// Pure, zero-I/O DAG workspace history store where every beat owns its [`BeatProvenance`].
#[derive(Debug, Clone)]
pub struct HistoryGraph {
    blobs: MemoryBlobStore,
    trees: HashMap<String, Arc<TreeSnapshot>>,
    beats: Vec<HistoryBeat>,
    beat_index: HashMap<String, usize>,
    refs: BTreeMap<String, String>,
    live_beat_id: String,
    live_tree_sha256: String,
    undo_stack: Vec<String>,
    undo_cursor: usize,
    rev: u64,
    next_seq: u64,
    defer_auto_compact: bool,
}

impl HistoryGraph {
    pub fn new(initial_meta: ProjectMetaState, at_ms: u64) -> Self {
        let initial_tree = Arc::new(TreeSnapshot {
            docs: BTreeMap::new(),
            meta: initial_meta.clone(),
        });
        let tree_sha = initial_tree.compute_hash();
        let mut trees = HashMap::new();
        trees.insert(tree_sha.clone(), initial_tree);

        let root_id = "b-1".to_string();
        let root_beat = HistoryBeat {
            id: root_id.clone(),
            parent_id: None,
            merge_parents: Vec::new(),
            external_ref: None,
            rev: 1,
            at_ms,
            author: "system".to_string(),
            kind: BeatKind::Initial,
            label: "Original".to_string(),
            bookmarked: false,
            ops: Vec::new(),
            meta_before: initial_meta.clone(),
            meta_after: initial_meta,
            tree_sha256: tree_sha.clone(),
            compacted_parent_hops: 0,
            compacted_ancestors: BTreeSet::new(),
            provenance: BeatProvenance::default(),
        };
        let mut beat_index = HashMap::new();
        beat_index.insert(root_id.clone(), 0);
        let mut refs = BTreeMap::new();
        refs.insert(MAIN_REF.to_string(), root_id.clone());

        Self {
            blobs: MemoryBlobStore::default(),
            trees,
            beats: vec![root_beat],
            beat_index,
            refs,
            live_beat_id: root_id.clone(),
            live_tree_sha256: tree_sha,
            undo_stack: vec![root_id],
            undo_cursor: 0,
            rev: 1,
            next_seq: 1,
            defer_auto_compact: false,
        }
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn live_beat_id(&self) -> &str {
        &self.live_beat_id
    }

    pub fn live_tree_sha256(&self) -> &str {
        &self.live_tree_sha256
    }

    pub fn live_tree(&self) -> &TreeSnapshot {
        self.trees
            .get(&self.live_tree_sha256)
            .expect("live tree always present")
    }

    pub fn live_meta(&self) -> &ProjectMetaState {
        &self.live_tree().meta
    }

    pub fn blobs(&self) -> &MemoryBlobStore {
        &self.blobs
    }

    pub fn blobs_iter(&self) -> impl Iterator<Item = (&String, &Arc<[u8]>)> {
        self.blobs.blobs.iter()
    }

    pub fn trees_iter(&self) -> impl Iterator<Item = (&String, &Arc<TreeSnapshot>)> {
        self.trees.iter()
    }

    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// Reconstruct a [`HistoryGraph`] losslessly from verified persisted parts (e.g. SQLite WAL).
    #[allow(clippy::too_many_arguments)]
    pub fn from_persisted_parts(
        blobs: Vec<(String, Vec<u8>)>,
        trees: Vec<(String, TreeSnapshot)>,
        beats: Vec<HistoryBeat>,
        refs: BTreeMap<String, String>,
        live_beat_id: String,
        live_tree_sha256: String,
        undo_stack: Vec<String>,
        undo_cursor: usize,
        rev: u64,
        next_seq: u64,
    ) -> Result<Self, HistoryError> {
        let mut blob_store = MemoryBlobStore::default();
        for (expected_sha, raw) in blobs {
            let actual = sha256_hex(&raw);
            if actual != expected_sha {
                return Err(HistoryError::BlobHashMismatch {
                    expected: expected_sha,
                    actual,
                });
            }
            blob_store.blobs.insert(expected_sha, Arc::from(raw));
        }
        let mut tree_map = HashMap::with_capacity(trees.len());
        for (sha, snap) in trees {
            tree_map.insert(sha, Arc::new(snap));
        }
        if !tree_map.contains_key(&live_tree_sha256) {
            return Err(HistoryError::MissingBlob(live_tree_sha256));
        }
        let mut beat_index = HashMap::with_capacity(beats.len());
        for (i, b) in beats.iter().enumerate() {
            beat_index.insert(b.id.clone(), i);
        }
        if !beat_index.contains_key(&live_beat_id) {
            return Err(HistoryError::UnknownBeat(live_beat_id));
        }
        Ok(Self {
            blobs: blob_store,
            trees: tree_map,
            beats,
            beat_index,
            refs,
            live_beat_id,
            live_tree_sha256,
            undo_stack,
            undo_cursor: undo_cursor.min(usize::MAX),
            rev: rev.max(1),
            next_seq,
            defer_auto_compact: false,
        })
    }

    pub fn beats(&self) -> &[HistoryBeat] {
        &self.beats
    }

    pub fn refs(&self) -> &BTreeMap<String, String> {
        &self.refs
    }

    pub fn undo_stack(&self) -> &[String] {
        &self.undo_stack
    }

    pub fn undo_stack_contains(&self, beat_id: &str) -> bool {
        self.undo_stack.iter().any(|id| id == beat_id)
    }

    pub fn undo_cursor(&self) -> usize {
        self.undo_cursor
    }

    pub fn get_beat(&self, beat_id: &str) -> Option<&HistoryBeat> {
        self.beat_index.get(beat_id).and_then(|&i| self.beats.get(i))
    }

    pub fn get_beat_mut(&mut self, beat_id: &str) -> Option<&mut HistoryBeat> {
        self.beat_index
            .get(beat_id)
            .copied()
            .and_then(|i| self.beats.get_mut(i))
    }

    pub fn resolve_ref(&self, ref_name: &str) -> Option<&str> {
        self.refs.get(ref_name).map(String::as_str)
    }

    pub fn tree_for_beat(&self, beat_id: &str) -> Option<&TreeSnapshot> {
        let beat = self.get_beat(beat_id)?;
        self.trees.get(&beat.tree_sha256).map(Arc::as_ref)
    }

    pub fn tree_for_ref(&self, ref_name: &str) -> Option<&TreeSnapshot> {
        let bid = self.resolve_ref(ref_name)?;
        self.tree_for_beat(bid)
    }

    pub fn read_text(&self, ref_name: &str, path: &WorkspacePath) -> Result<Option<String>, HistoryError> {
        let Some(tree) = self.tree_for_ref(ref_name) else {
            return Err(HistoryError::UnknownRef(ref_name.to_string()));
        };
        match tree.docs.get(path) {
            None => Ok(None),
            Some(doc) => self.blobs.get_text_verified(&doc.sha256).map(Some),
        }
    }

    pub fn bookmark_beat(&mut self, beat_id: &str, bookmarked: bool) -> Result<(), HistoryError> {
        let b = self
            .get_beat_mut(beat_id)
            .ok_or_else(|| HistoryError::UnknownBeat(beat_id.to_string()))?;
        b.bookmarked = bookmarked;
        Ok(())
    }

    pub fn create_take(
        &mut self,
        ref_name: &str,
        from_beat_id: Option<&str>,
    ) -> Result<String, HistoryError> {
        let clean = ref_name.trim();
        if clean.is_empty() || clean == MAIN_REF || clean.starts_with("git/") {
            return Err(HistoryError::InvalidRef(ref_name.to_string()));
        }
        if self.refs.contains_key(clean) {
            return Err(HistoryError::RefAlreadyExists(clean.to_string()));
        }
        let base_id = match from_beat_id {
            Some(bid) => {
                if self.get_beat(bid).is_none() {
                    return Err(HistoryError::UnknownBeat(bid.to_string()));
                }
                bid.to_string()
            }
            None => self.live_beat_id.clone(),
        };
        self.refs.insert(clean.to_string(), base_id.clone());
        Ok(base_id)
    }

    pub fn delete_take(&mut self, ref_name: &str) -> Result<(), HistoryError> {
        if ref_name == MAIN_REF {
            return Err(HistoryError::CannotDeleteMain);
        }
        self.refs
            .remove(ref_name)
            .ok_or_else(|| HistoryError::UnknownRef(ref_name.to_string()))?;
        Ok(())
    }

    pub fn begin_deferred_compaction(&mut self) {
        self.defer_auto_compact = true;
    }

    pub fn needs_auto_compact(&self) -> bool {
        self.beats.len() > AUTO_COMPACT_TRIGGER_BEATS
    }

    pub fn maybe_auto_compact(&mut self) -> usize {
        self.defer_auto_compact = false;
        if self.needs_auto_compact() {
            self.compact(AUTO_COMPACT_KEEP_UNPROTECTED)
        } else {
            0
        }
    }

    pub fn take_abort_snapshot(&self, ref_name: &str) -> TakeAbortSnapshot {
        TakeAbortSnapshot {
            ref_name: ref_name.to_string(),
            prev_ref_head: self.refs.get(ref_name).cloned(),
            prev_beat_count: self.beats.len(),
            prev_next_seq: self.next_seq,
        }
    }

    pub fn rollback_take(&mut self, snap: TakeAbortSnapshot) {
        self.defer_auto_compact = false;
        if self.beats.len() > snap.prev_beat_count {
            for removed in self.beats.drain(snap.prev_beat_count..) {
                self.beat_index.remove(&removed.id);
            }
        }
        self.next_seq = snap.prev_next_seq;
        match snap.prev_ref_head {
            Some(prev) => {
                self.refs.insert(snap.ref_name, prev);
            }
            None => {
                self.refs.remove(&snap.ref_name);
            }
        }
    }

    pub fn main_abort_snapshot(&self) -> MainAbortSnapshot {
        MainAbortSnapshot {
            prev_rev: self.rev,
            prev_next_seq: self.next_seq,
            prev_beat_count: self.beats.len(),
            prev_live_beat_id: self.live_beat_id.clone(),
            prev_live_tree_sha256: self.live_tree_sha256.clone(),
            prev_undo_stack: self.undo_stack.clone(),
            prev_undo_cursor: self.undo_cursor,
        }
    }

    pub fn rollback_main(&mut self, snap: MainAbortSnapshot) {
        self.defer_auto_compact = false;
        if self.beats.len() > snap.prev_beat_count {
            for removed in self.beats.drain(snap.prev_beat_count..) {
                self.beat_index.remove(&removed.id);
            }
        }
        self.rev = snap.prev_rev;
        self.next_seq = snap.prev_next_seq;
        self.live_beat_id = snap.prev_live_beat_id.clone();
        self.live_tree_sha256 = snap.prev_live_tree_sha256;
        self.refs.insert(MAIN_REF.to_string(), snap.prev_live_beat_id);
        self.undo_stack = snap.prev_undo_stack;
        self.undo_cursor = snap.prev_undo_cursor;
    }

    /// Commit a transaction on `ref_name` (`"main"` or any active Take), attaching `provenance`
    /// directly onto the newly created immutable [`HistoryBeat`].
    pub fn commit_on(
        &mut self,
        ref_name: &str,
        tx: WorkspaceTx,
        provenance: BeatProvenance,
        kind: BeatKind,
        at_ms: u64,
    ) -> Result<CommitOutcome, HistoryError> {
        let is_main = ref_name == MAIN_REF;
        let base_beat_id = self
            .resolve_ref(ref_name)
            .ok_or_else(|| HistoryError::UnknownRef(ref_name.to_string()))?
            .to_string();
        let base_tree = self
            .tree_for_beat(&base_beat_id)
            .ok_or_else(|| HistoryError::UnknownBeat(base_beat_id.clone()))?
            .clone();

        let mut next_docs = base_tree.docs.clone();
        let mut recorded_ops = Vec::new();
        let mut changed_paths_set: BTreeSet<WorkspacePath> = BTreeSet::new();

        for op in tx.ops {
            match op {
                DocOp::PutText {
                    path,
                    content,
                    media_type,
                    retention,
                } => {
                    let bytes: Arc<[u8]> = Arc::from(content.into_bytes());
                    let byte_len = bytes.len() as u64;
                    let sha = self.blobs.put(bytes);
                    let prev = next_docs.get(&path).cloned();
                    let next_ref = DocRef {
                        kind: DocKind::Text,
                        sha256: sha,
                        media_type: media_type
                            .or_else(|| prev.as_ref().map(|p| p.media_type.clone()))
                            .unwrap_or_else(|| "text/plain".to_string()),
                        byte_len,
                        retention: retention
                            .or_else(|| prev.as_ref().map(|p| p.retention))
                            .unwrap_or(RetentionPolicy::Versioned),
                    };
                    if prev.as_ref() != Some(&next_ref) {
                        next_docs.insert(path.clone(), next_ref.clone());
                        changed_paths_set.insert(path.clone());
                        match prev {
                            None => recorded_ops.push(HistoryOp::Add {
                                path,
                                after: next_ref,
                            }),
                            Some(before) => recorded_ops.push(HistoryOp::Edit {
                                path,
                                before,
                                after: next_ref,
                            }),
                        }
                    }
                }
                DocOp::PutBlob {
                    path,
                    bytes,
                    media_type,
                    retention,
                } => {
                    let bytes: Arc<[u8]> = Arc::from(bytes);
                    let byte_len = bytes.len() as u64;
                    let sha = self.blobs.put(bytes);
                    let prev = next_docs.get(&path).cloned();
                    let next_ref = DocRef {
                        kind: DocKind::Blob,
                        sha256: sha,
                        media_type: media_type
                            .or_else(|| prev.as_ref().map(|p| p.media_type.clone()))
                            .unwrap_or_else(|| "application/octet-stream".to_string()),
                        byte_len,
                        retention: retention
                            .or_else(|| prev.as_ref().map(|p| p.retention))
                            .unwrap_or(RetentionPolicy::Versioned),
                    };
                    if prev.as_ref() != Some(&next_ref) {
                        next_docs.insert(path.clone(), next_ref.clone());
                        changed_paths_set.insert(path.clone());
                        match prev {
                            None => recorded_ops.push(HistoryOp::Add {
                                path,
                                after: next_ref,
                            }),
                            Some(before) => recorded_ops.push(HistoryOp::Edit {
                                path,
                                before,
                                after: next_ref,
                            }),
                        }
                    }
                }
                DocOp::Delete { path } => {
                    if let Some(before) = next_docs.remove(&path) {
                        changed_paths_set.insert(path.clone());
                        recorded_ops.push(HistoryOp::Delete { path, before });
                    }
                }
                DocOp::Move { from, to } => {
                    if from != to {
                        if let Some(doc) = next_docs.remove(&from) {
                            next_docs.insert(to.clone(), doc.clone());
                            changed_paths_set.insert(from.clone());
                            changed_paths_set.insert(to.clone());
                            recorded_ops.push(HistoryOp::Move { from, to, doc });
                        }
                    }
                }
            }
        }

        let meta_before = base_tree.meta.clone();
        let meta_after = tx.next_meta.unwrap_or_else(|| meta_before.clone());
        let meta_changed = meta_before != meta_after;
        let has_explicit_provenance = !provenance.host_disk.is_empty()
            || !matches!(provenance.meta_conflicts, ConflictProvenance::Inherited);

        if recorded_ops.is_empty() && !meta_changed && !has_explicit_provenance {
            return Ok(CommitOutcome {
                rev: self.rev,
                beat_id: None,
                tree_sha256: base_tree.compute_hash(),
                changed_paths: Vec::new(),
                mutated: false,
            });
        }

        let next_tree = Arc::new(TreeSnapshot {
            docs: next_docs,
            meta: meta_after.clone(),
        });
        let next_tree_sha = next_tree.compute_hash();
        self.trees.insert(next_tree_sha.clone(), next_tree);

        if is_main {
            self.rev += 1;
        }
        self.next_seq += 1;
        let beat_id = format!("b-{}", self.next_seq);
        let beat = HistoryBeat {
            id: beat_id.clone(),
            parent_id: Some(base_beat_id),
            merge_parents: tx.merge_parents,
            external_ref: tx.external_ref,
            rev: self.rev,
            at_ms,
            author: tx.author,
            kind,
            label: tx.label,
            bookmarked: matches!(kind, BeatKind::Bookmark),
            ops: recorded_ops,
            meta_before,
            meta_after,
            tree_sha256: next_tree_sha.clone(),
            compacted_parent_hops: 0,
            compacted_ancestors: BTreeSet::new(),
            provenance,
        };
        let idx = self.beats.len();
        self.beats.push(beat);
        self.beat_index.insert(beat_id.clone(), idx);
        self.refs.insert(ref_name.to_string(), beat_id.clone());

        if is_main {
            self.live_beat_id = beat_id.clone();
            self.live_tree_sha256 = next_tree_sha.clone();
            if self.undo_cursor + 1 < self.undo_stack.len() {
                self.undo_stack.truncate(self.undo_cursor + 1);
            }
            self.undo_stack.push(beat_id.clone());
            self.undo_cursor = self.undo_stack.len().saturating_sub(1);
        }

        if !self.defer_auto_compact {
            self.maybe_auto_compact();
        }
        Ok(CommitOutcome {
            rev: self.rev,
            beat_id: Some(beat_id),
            tree_sha256: next_tree_sha,
            changed_paths: changed_paths_set.into_iter().collect(),
            mutated: true,
        })
    }

    /// Record an immutable zero-diff metadata-resolution beat on a Take (NEVER mutating `main`'s
    /// `rev`!), installing `ConflictProvenance::ResolvedTombstone` when `remaining` is empty.
    pub fn record_metadata_resolution_beat(
        &mut self,
        ref_name: &str,
        author: impl Into<String>,
        label: impl Into<String>,
        remaining: Vec<MetaConflict>,
        at_ms: u64,
    ) -> Result<CommitOutcome, HistoryError> {
        if ref_name == MAIN_REF || ref_name.trim().is_empty() || ref_name.starts_with("git/") {
            return Err(HistoryError::InvalidRef(ref_name.to_string()));
        }
        let tip_id = self
            .resolve_ref(ref_name)
            .ok_or_else(|| HistoryError::UnknownRef(ref_name.to_string()))?
            .to_string();
        let inherited_baselines = self
            .get_beat(&tip_id)
            .map(|b| b.provenance.disk_baselines.clone())
            .unwrap_or_default();
        let meta_conflicts = if remaining.is_empty() {
            ConflictProvenance::ResolvedTombstone {
                acknowledged_main_meta: Some(self.live_tree().meta.clone()),
            }
        } else {
            ConflictProvenance::Unresolved {
                conflicts: remaining,
            }
        };
        let tx = WorkspaceTx::new(author, label);
        let prov = BeatProvenance {
            host_disk: BTreeMap::new(),
            disk_baselines: inherited_baselines,
            meta_conflicts,
        };
        self.commit_on(ref_name, tx, prov, BeatKind::ResolutionTombstone, at_ms)
    }

    /// Navigate `main` backward by one undo step (preserving `ImmutableSource` docs in live tree).
    pub fn undo(&mut self) -> Option<NavOutcome> {
        if self.undo_cursor == 0 {
            return None;
        }
        let target_cursor = self.undo_cursor - 1;
        let target_id = self.undo_stack.get(target_cursor)?.clone();
        self.navigate_to(&target_id, Some(target_cursor)).ok()
    }

    /// Navigate `main` forward by one redo step.
    pub fn redo(&mut self) -> Option<NavOutcome> {
        if self.undo_cursor + 1 >= self.undo_stack.len() {
            return None;
        }
        let target_cursor = self.undo_cursor + 1;
        let target_id = self.undo_stack.get(target_cursor)?.clone();
        self.navigate_to(&target_id, Some(target_cursor)).ok()
    }

    /// Directly restore `main` to any beat ID in the graph.
    pub fn restore(&mut self, target_beat_id: &str) -> Result<NavOutcome, HistoryError> {
        let cursor = self
            .undo_stack
            .iter()
            .rposition(|id| id == target_beat_id);
        self.navigate_to(target_beat_id, cursor)
    }

    fn navigate_to(
        &mut self,
        target_beat_id: &str,
        next_cursor: Option<usize>,
    ) -> Result<NavOutcome, HistoryError> {
        let from_beat_id = self.live_beat_id.clone();
        let prev_tree = self.live_tree().clone();
        let target_beat = self
            .get_beat(target_beat_id)
            .ok_or_else(|| HistoryError::UnknownBeat(target_beat_id.to_string()))?
            .clone();
        let target_tree = self
            .trees
            .get(&target_beat.tree_sha256)
            .ok_or_else(|| HistoryError::UnknownBeat(target_beat_id.to_string()))?
            .clone();

        let mut changed: BTreeSet<WorkspacePath> = BTreeSet::new();
        for p in prev_tree.docs.keys().chain(target_tree.docs.keys()) {
            if prev_tree.docs.get(p) != target_tree.docs.get(p) {
                changed.insert(p.clone());
            }
        }
        self.rev += 1;
        self.live_beat_id = target_beat_id.to_string();
        self.live_tree_sha256 = target_beat.tree_sha256.clone();
        self.refs
            .insert(MAIN_REF.to_string(), target_beat_id.to_string());
        if let Some(c) = next_cursor {
            self.undo_cursor = c;
        } else {
            self.undo_stack.push(target_beat_id.to_string());
            self.undo_cursor = self.undo_stack.len().saturating_sub(1);
        }

        Ok(NavOutcome {
            rev: self.rev,
            from_beat_id,
            to_beat_id: target_beat_id.to_string(),
            changed_paths: changed.into_iter().collect(),
            meta: target_tree.meta.clone(),
        })
    }

    /// Resolve the explicit [`HostDiskState`] for `ws_path` at `target_beat_id` using beat-owned
    /// provenance (`HistoryBeat::provenance.host_disk`), respecting `MemoryOnly` suppression on
    /// `target_beat_id` while walking past earlier `MemoryOnly` entries for subsequent non-memory-only beats!
    pub fn resolve_host_disk_state(
        &self,
        target_beat_id: &str,
        ws_path: &WorkspacePath,
    ) -> Option<HostDiskState> {
        let beat = self.get_beat(target_beat_id)?;
        if let Some(state) = beat.provenance.host_disk.get(ws_path) {
            return Some(state.clone());
        }
        // If `target_beat_id` directly touched `ws_path` without recording a published host image,
        // it was a memory-only edit — NEVER flush unpublished bytes to disk!
        let touched = beat
            .ops
            .iter()
            .any(|op| op.touched_paths().contains(&ws_path));
        if touched {
            return Some(HostDiskState::MemoryOnly);
        }
        if let Some(pos) = self.undo_stack.iter().rposition(|id| id == target_beat_id) {
            for earlier_id in self.undo_stack[..pos].iter().rev() {
                if let Some(state) = self
                    .get_beat(earlier_id)
                    .and_then(|b| b.provenance.host_disk.get(ws_path))
                {
                    if !matches!(state, HostDiskState::MemoryOnly) {
                        return Some(state.clone());
                    }
                }
            }
        }
        None
    }

    /// Record published host disk images after a real host-disk flush (`Keep` / `history_apply`),
    /// explicitly materializing `MemoryOnly` on `prev_main_beat_id` and any earlier memory-only
    /// beats BEFORE seeding inherited published images so adjacent Keeps NEVER clobber `MemoryOnly`
    /// provenance!
    pub fn record_published_host_disk_batch(
        &mut self,
        prev_main_beat_id: &str,
        new_main_beat_id: &str,
        prev_disk_images: &BTreeMap<WorkspacePath, HostDiskState>,
        written_non_pc: &BTreeMap<WorkspacePath, HostDiskState>,
    ) {
        if prev_disk_images.is_empty() && written_non_pc.is_empty() {
            return;
        }
        let stack = self.undo_stack.clone();
        let prev_pos = stack.iter().rposition(|id| id == prev_main_beat_id);

        // Step 1: Explicitly pin `MemoryOnly` on `prev_main_beat_id` for any non-`.pc` path it
        // directly mutated without publishing (kills M35 P1-03!).
        let prev_direct_non_pc: Vec<WorkspacePath> = self
            .get_beat(prev_main_beat_id)
            .map(|b| {
                b.ops
                    .iter()
                    .flat_map(|op| op.touched_paths())
                    .filter(|p| !p.is_pc())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if let Some(prev_beat) = self.get_beat_mut(prev_main_beat_id) {
            for p in prev_direct_non_pc {
                prev_beat
                    .provenance
                    .host_disk
                    .entry(p)
                    .or_insert(HostDiskState::MemoryOnly);
            }
        }

        // Step 2: Carry forward nearest non-`MemoryOnly` published images onto `prev_main_beat_id`
        // WITHOUT overwriting an already-recorded `MemoryOnly` or published entry!
        if let Some(p_pos) = prev_pos {
            let mut carried: BTreeMap<WorkspacePath, HostDiskState> = BTreeMap::new();
            for earlier_id in stack[..p_pos].iter().rev() {
                if let Some(b) = self.get_beat(earlier_id) {
                    for (k, v) in &b.provenance.host_disk {
                        if !matches!(v, HostDiskState::MemoryOnly) {
                            carried.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
            }
            if let Some(prev_beat) = self.get_beat_mut(prev_main_beat_id) {
                for (k, v) in carried {
                    prev_beat.provenance.host_disk.entry(k).or_insert(v);
                }
            }
        }

        // Step 3: Record `prev_disk_images` on `prev_main_beat_id` (only if not `MemoryOnly`!) and
        // backfill non-memory-only earlier beats while pinning `MemoryOnly` on memory-only beats.
        for (ws_path, orig_state) in prev_disk_images {
            if let Some(prev_beat) = self.get_beat_mut(prev_main_beat_id) {
                let is_mem_only = matches!(
                    prev_beat.provenance.host_disk.get(ws_path),
                    Some(HostDiskState::MemoryOnly)
                );
                if !is_mem_only {
                    prev_beat
                        .provenance
                        .host_disk
                        .insert(ws_path.clone(), orig_state.clone());
                }
            }
            if let Some(p_pos) = prev_pos {
                for earlier_id in &stack[..p_pos] {
                    let already = self
                        .get_beat(earlier_id)
                        .is_some_and(|b| b.provenance.host_disk.contains_key(ws_path));
                    if already {
                        continue;
                    }
                    let touched = self.get_beat(earlier_id).is_some_and(|b| {
                        b.ops
                            .iter()
                            .any(|op| op.touched_paths().contains(&ws_path))
                    });
                    if let Some(eb) = self.get_beat_mut(earlier_id) {
                        if touched {
                            eb.provenance
                                .host_disk
                                .insert(ws_path.clone(), HostDiskState::MemoryOnly);
                        } else {
                            eb.provenance
                                .host_disk
                                .insert(ws_path.clone(), orig_state.clone());
                        }
                    }
                }
            }
        }

        // Step 4: Build `new_main_beat_id`'s published host map from non-`MemoryOnly` prior state +
        // freshly written non-`.pc` outputs.
        let mut new_map: BTreeMap<WorkspacePath, HostDiskState> = BTreeMap::new();
        if let Some(prev_beat) = self.get_beat(prev_main_beat_id) {
            for (k, v) in &prev_beat.provenance.host_disk {
                if !matches!(v, HostDiskState::MemoryOnly) {
                    new_map.insert(k.clone(), v.clone());
                }
            }
        }
        // Also carry forward any earlier published paths masked on `prev_main_beat_id` by `MemoryOnly`.
        if let Some(p_pos) = prev_pos {
            for earlier_id in stack[..p_pos].iter().rev() {
                if let Some(b) = self.get_beat(earlier_id) {
                    for (k, v) in &b.provenance.host_disk {
                        if !matches!(v, HostDiskState::MemoryOnly) {
                            new_map.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
            }
        }
        for (ws_path, new_state) in written_non_pc {
            new_map.insert(ws_path.clone(), new_state.clone());
        }
        if let Some(new_beat) = self.get_beat_mut(new_main_beat_id) {
            for (k, v) in new_map {
                new_beat.provenance.host_disk.insert(k, v);
            }
        }
    }

    /// Resolve effective hydrated metadata conflict provenance for `beat_id` walking backward
    /// toward (excluding) `main`. Stops immediately at `ResolvedTombstone` or `Unresolved`.
    pub fn resolve_conflict_provenance(&self, beat_id: &str) -> ConflictProvenance {
        let mut seen = BTreeSet::new();
        let mut cursor = Some(beat_id.to_string());
        while let Some(bid) = cursor {
            if bid == self.live_beat_id || !seen.insert(bid.clone()) {
                break;
            }
            let Some(beat) = self.get_beat(&bid) else {
                break;
            };
            match &beat.provenance.meta_conflicts {
                ConflictProvenance::Inherited => {
                    cursor = beat.parent_id.clone();
                }
                explicit => return explicit.clone(),
            }
        }
        ConflictProvenance::Inherited
    }

    pub fn resolve_effective_conflicts(&self, beat_id: &str) -> Vec<MetaConflict> {
        match self.resolve_conflict_provenance(beat_id) {
            ConflictProvenance::Unresolved { conflicts } => conflicts,
            ConflictProvenance::Inherited | ConflictProvenance::ResolvedTombstone { .. } => {
                Vec::new()
            }
        }
    }

    pub fn reachable_ancestors(&self, start_id: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(start_id.to_string());
        while let Some(id) = queue.pop_front() {
            if !out.insert(id.clone()) {
                continue;
            }
            if let Some(b) = self.get_beat(&id) {
                if let Some(ref p) = b.parent_id {
                    queue.push_back(p.clone());
                }
                for mp in &b.merge_parents {
                    queue.push_back(mp.clone());
                }
            }
        }
        out
    }

    /// Exact DAG lowest common ancestor of `a` and `b` (choosing the newest common ancestor by beat order).
    pub fn lca_beat(&self, a: &str, b: &str) -> Option<String> {
        let anc_a = self.reachable_ancestors(a);
        let anc_b = self.reachable_ancestors(b);
        self.beats
            .iter()
            .rev()
            .find(|beat| anc_a.contains(&beat.id) && anc_b.contains(&beat.id))
            .map(|beat| beat.id.clone())
    }

    /// Count unique beats reachable from `ref_name` and NOT reachable from `main`, deduplicating
    /// shared `compacted_ancestors` across diamond DAGs.
    pub fn count_beats_ahead(&self, ref_name: &str) -> usize {
        let Some(tip) = self.resolve_ref(ref_name).map(str::to_string) else {
            return 0;
        };
        if tip == self.live_beat_id {
            return 0;
        }
        let main_anc = self.reachable_ancestors(&self.live_beat_id);
        let mut visited = BTreeSet::new();
        let mut compacted_ids = BTreeSet::new();
        let mut legacy_extra = 0usize;
        let mut stack = vec![tip];
        while let Some(cur) = stack.pop() {
            if main_anc.contains(&cur) || !visited.insert(cur.clone()) {
                continue;
            }
            let Some(b) = self.get_beat(&cur) else {
                continue;
            };
            for cid in &b.compacted_ancestors {
                if !main_anc.contains(cid) {
                    compacted_ids.insert(cid.clone());
                }
            }
            legacy_extra = legacy_extra.saturating_add(
                b.compacted_parent_hops
                    .saturating_sub(b.compacted_ancestors.len()),
            );
            if let Some(ref p) = b.parent_id {
                if !main_anc.contains(p) && !visited.contains(p) {
                    stack.push(p.clone());
                }
            }
            for mp in &b.merge_parents {
                if !main_anc.contains(mp) && !visited.contains(mp) {
                    stack.push(mp.clone());
                }
            }
        }
        compacted_ids.retain(|id| !visited.contains(id));
        visited
            .len()
            .saturating_add(compacted_ids.len())
            .saturating_add(legacy_extra)
    }

    /// Pure DAG compaction with **built-in beat-owned provenance preservation**:
    /// 1. Captures effective `HostDiskState` for every undo-stack beat and effective
    ///    `ConflictProvenance` for every beat BEFORE dropping unprotected beats.
    /// 2. Keeps protected beats, ref tips, live beat, active Take LCAs, and the newest
    ///    `keep_unprotected` unprotected beats.
    /// 3. Rewires surviving parent/merge edges and records `compacted_ancestors`.
    /// 4. Compares EVERY surviving beat's POST-compaction `resolve_host_disk_state` against its
    ///    PRE-compaction value and materializes any difference directly onto `beat.provenance.host_disk`
    ///    (killing M35 P1-04 — even beats sitting behind a protected `MemoryOnly` beat preserve exact
    ///    inherited host state!), and materializes surviving `ConflictProvenance` onto boundary beats!
    pub fn compact(&mut self, keep_unprotected: usize) -> usize {
        // 1. Capture pre-compaction provenance snapshots.
        let mut tracked_host_paths: BTreeSet<WorkspacePath> = BTreeSet::new();
        for b in &self.beats {
            for p in b.provenance.host_disk.keys() {
                tracked_host_paths.insert(p.clone());
            }
            for op in &b.ops {
                for p in op.touched_paths() {
                    tracked_host_paths.insert(p.clone());
                }
            }
        }
        let mut pre_host: Vec<(String, WorkspacePath, HostDiskState)> = Vec::new();
        if !tracked_host_paths.is_empty() {
            for bid in &self.undo_stack {
                for p in &tracked_host_paths {
                    if let Some(state) = self.resolve_host_disk_state(bid, p) {
                        pre_host.push((bid.clone(), p.clone(), state));
                    }
                }
            }
        }
        let pre_conflicts: Vec<(String, ConflictProvenance)> = self
            .beats
            .iter()
            .filter_map(|b| {
                let eff = self.resolve_conflict_provenance(&b.id);
                if matches!(eff, ConflictProvenance::Inherited) {
                    None
                } else {
                    Some((b.id.clone(), eff))
                }
            })
            .collect();

        // 2. Determine pinned / surviving beats.
        let mut pinned: BTreeSet<String> = BTreeSet::new();
        pinned.insert(self.live_beat_id.clone());
        for tip in self.refs.values() {
            pinned.insert(tip.clone());
            if tip != &self.live_beat_id {
                if let Some(lca) = self.lca_beat(&self.live_beat_id, tip) {
                    pinned.insert(lca);
                }
            }
        }
        for b in &self.beats {
            if b.is_protected() {
                pinned.insert(b.id.clone());
            }
        }
        let unprotected_ids: Vec<String> = self
            .beats
            .iter()
            .filter(|b| !pinned.contains(&b.id))
            .map(|b| b.id.clone())
            .collect();
        let drop_n = unprotected_ids.len().saturating_sub(keep_unprotected);
        if drop_n == 0 {
            return 0;
        }
        let kept_unprotected: BTreeSet<String> = unprotected_ids[drop_n..].iter().cloned().collect();
        let kept_set: BTreeSet<String> = pinned.union(&kept_unprotected).cloned().collect();

        let old_by_id: HashMap<String, HistoryBeat> = self
            .beats
            .iter()
            .map(|b| (b.id.clone(), b.clone()))
            .collect();

        // Helper: find nearest kept ancestor along primary parent chain + collect dropped IDs
        // AND any merge_parents attached to dropped intermediate beats (`C6 P1-05`).
        let resolve_kept_parent =
            |start_parent: &str| -> (Option<String>, BTreeSet<String>, usize, Vec<String>) {
                let mut dropped = BTreeSet::new();
                let mut extra_hops = 0usize;
                let mut side_merges = Vec::new();
                let mut seen = BTreeSet::new();
                let mut cur = Some(start_parent.to_string());
                while let Some(id) = cur {
                    if kept_set.contains(&id) {
                        return (Some(id), dropped, extra_hops, side_merges);
                    }
                    if !seen.insert(id.clone()) {
                        break;
                    }
                    dropped.insert(id.clone());
                    if let Some(ob) = old_by_id.get(&id) {
                        for cid in &ob.compacted_ancestors {
                            dropped.insert(cid.clone());
                        }
                        extra_hops = extra_hops.saturating_add(
                            ob.compacted_parent_hops
                                .saturating_sub(ob.compacted_ancestors.len()),
                        );
                        for mp in &ob.merge_parents {
                            side_merges.push(mp.clone());
                        }
                        cur = ob.parent_id.clone();
                    } else {
                        break;
                    }
                }
                (None, dropped, extra_hops, side_merges)
            };

        // C6 (`P1-05`): Traverse BOTH `parent_id` and `merge_parents` across dropped intermediate
        // beats so compaction NEVER severs reachability to any surviving merge ancestor!
        let resolve_kept_merge_ancestors =
            |starts: &[String]| -> (Vec<String>, BTreeSet<String>, usize) {
                let mut surviving = Vec::new();
                let mut dropped = BTreeSet::new();
                let mut extra_hops = 0usize;
                let mut queue: VecDeque<String> = starts.iter().cloned().collect();
                let mut visited = BTreeSet::new();
                while let Some(id) = queue.pop_front() {
                    if !visited.insert(id.clone()) {
                        continue;
                    }
                    if kept_set.contains(&id) {
                        if !surviving.contains(&id) {
                            surviving.push(id);
                        }
                        continue;
                    }
                    dropped.insert(id.clone());
                    if let Some(ob) = old_by_id.get(&id) {
                        for cid in &ob.compacted_ancestors {
                            dropped.insert(cid.clone());
                        }
                        extra_hops = extra_hops.saturating_add(
                            ob.compacted_parent_hops
                                .saturating_sub(ob.compacted_ancestors.len()),
                        );
                        if let Some(ref pid) = ob.parent_id {
                            queue.push_back(pid.clone());
                        }
                        for mp in &ob.merge_parents {
                            queue.push_back(mp.clone());
                        }
                    }
                }
                (surviving, dropped, extra_hops)
            };

        let mut next_beats = Vec::with_capacity(kept_set.len());
        for mut b in self.beats.drain(..) {
            if !kept_set.contains(&b.id) {
                continue;
            }
            let mut pending_merge_seeds: Vec<String> = b.merge_parents.clone();
            if let Some(ref orig_parent) = b.parent_id.clone() {
                if !kept_set.contains(orig_parent) {
                    let (new_parent, dropped, extra, side_merges) =
                        resolve_kept_parent(orig_parent);
                    pending_merge_seeds.extend(side_merges);
                    let prev_legacy = b
                        .compacted_parent_hops
                        .saturating_sub(b.compacted_ancestors.len());
                    for d in dropped {
                        b.compacted_ancestors.insert(d);
                    }
                    b.compacted_parent_hops = b
                        .compacted_ancestors
                        .len()
                        .saturating_add(prev_legacy)
                        .saturating_add(extra);
                    b.parent_id = new_parent.clone();
                    if let Some(ref pid) = new_parent {
                        if let Some(parent_tree) = old_by_id
                            .get(pid)
                            .and_then(|pb| self.trees.get(&pb.tree_sha256))
                        {
                            b.meta_before = parent_tree.meta.clone();
                            // Rebuild `b.ops` against `parent_tree` so replaying `b.ops` on
                            // `b.parent_id` ALWAYS reproduces `b.tree_sha256` bit-for-bit!
                            if let Some(beat_tree) = self.trees.get(&b.tree_sha256) {
                                let mut rebuilt_ops = Vec::new();
                                for (p, after_ref) in &beat_tree.docs {
                                    match parent_tree.docs.get(p) {
                                        None => rebuilt_ops.push(HistoryOp::Add {
                                            path: p.clone(),
                                            after: after_ref.clone(),
                                        }),
                                        Some(before_ref) if before_ref != after_ref => {
                                            rebuilt_ops.push(HistoryOp::Edit {
                                                path: p.clone(),
                                                before: before_ref.clone(),
                                                after: after_ref.clone(),
                                            });
                                        }
                                        Some(_) => {}
                                    }
                                }
                                for (p, before_ref) in &parent_tree.docs {
                                    if !beat_tree.docs.contains_key(p) {
                                        rebuilt_ops.push(HistoryOp::Delete {
                                            path: p.clone(),
                                            before: before_ref.clone(),
                                        });
                                    }
                                }
                                b.ops = rebuilt_ops;
                            }
                        }
                    }
                }
            }
            let mut next_merges = Vec::new();
            let mut dropped_merge_seeds = Vec::new();
            for mp in &pending_merge_seeds {
                if kept_set.contains(mp) && mp != &b.id && b.parent_id.as_deref() != Some(mp) {
                    if !next_merges.contains(mp) {
                        next_merges.push(mp.clone());
                    }
                } else if !kept_set.contains(mp) {
                    dropped_merge_seeds.push(mp.clone());
                }
            }
            if !dropped_merge_seeds.is_empty() {
                let (surviving_merges, dropped, extra) =
                    resolve_kept_merge_ancestors(&dropped_merge_seeds);
                let prev_legacy = b
                    .compacted_parent_hops
                    .saturating_sub(b.compacted_ancestors.len());
                for d in dropped {
                    b.compacted_ancestors.insert(d);
                }
                b.compacted_parent_hops = b
                    .compacted_ancestors
                    .len()
                    .saturating_add(prev_legacy)
                    .saturating_add(extra);
                for nmp in surviving_merges {
                    if nmp != b.id
                        && b.parent_id.as_deref() != Some(nmp.as_str())
                        && !next_merges.contains(&nmp)
                    {
                        next_merges.push(nmp);
                    }
                }
            }
            b.merge_parents = next_merges;
            next_beats.push(b);
        }

        self.beats = next_beats;
        self.beat_index.clear();
        for (idx, b) in self.beats.iter().enumerate() {
            self.beat_index.insert(b.id.clone(), idx);
        }
        self.undo_stack.retain(|id| kept_set.contains(id));
        self.undo_cursor = self
            .undo_stack
            .iter()
            .rposition(|id| id == &self.live_beat_id)
            .unwrap_or_else(|| self.undo_stack.len().saturating_sub(1));

        // 3. Reconcile surviving beat host provenance against pre-compaction resolution (kills M35 P1-04!).
        for (bid, path, expected_state) in pre_host {
            if self.get_beat(&bid).is_none() {
                continue;
            }
            let post_state = self.resolve_host_disk_state(&bid, &path);
            if post_state.as_ref() != Some(&expected_state) {
                if let Some(b) = self.get_beat_mut(&bid) {
                    b.provenance.host_disk.insert(path, expected_state);
                }
            }
        }

        // 4. Reconcile surviving conflict provenance (including `ResolvedTombstone`!) onto boundaries.
        for (bid, expected_conf) in pre_conflicts {
            if self.get_beat(&bid).is_none() {
                continue;
            }
            let post_conf = self.resolve_conflict_provenance(&bid);
            if post_conf != expected_conf {
                if let Some(b) = self.get_beat_mut(&bid) {
                    if matches!(b.provenance.meta_conflicts, ConflictProvenance::Inherited) {
                        b.provenance.meta_conflicts = expected_conf;
                    }
                }
            }
        }

        // Prune unreachable trees AND unreachable blobs while keeping every blob referenced by
        // any surviving tree, op, or beat host-disk provenance (`C6 P2-03`).
        let live_trees: BTreeSet<String> = self
            .beats
            .iter()
            .map(|b| b.tree_sha256.clone())
            .collect();
        self.trees.retain(|sha, _| live_trees.contains(sha));
        let mut live_blobs: BTreeSet<String> = BTreeSet::new();
        for tree in self.trees.values() {
            for doc in tree.docs.values() {
                live_blobs.insert(doc.sha256.clone());
            }
        }
        for beat in &self.beats {
            for op in &beat.ops {
                match op {
                    HistoryOp::Add { after, .. } => {
                        live_blobs.insert(after.sha256.clone());
                    }
                    HistoryOp::Edit { before, after, .. } => {
                        live_blobs.insert(before.sha256.clone());
                        live_blobs.insert(after.sha256.clone());
                    }
                    HistoryOp::Delete { before, .. } => {
                        live_blobs.insert(before.sha256.clone());
                    }
                    HistoryOp::Move { doc, .. } => {
                        live_blobs.insert(doc.sha256.clone());
                    }
                }
            }
            for state in beat.provenance.host_disk.values() {
                if let HostDiskState::Published { bytes_sha256, .. } = state {
                    live_blobs.insert(bytes_sha256.clone());
                }
            }
        }
        self.blobs.retain_keys(&live_blobs);

        drop_n
    }
}
