//! Pure Merkle DAG `GraphHistoryStore`, zero-copy `TreeView`, lossless `HistoryOp` log,
//! DAG Takes (`refs`), persistence, compaction, and workspace schema/graph loaders.
//!
//! Strictly bottom-layer: zero HTML lowering, zero grafting, zero target-adapter coupling.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use dotwork_workspace_core::{
    AuthorizedReachability, BeatVisibility, EdgeDisclosure, ReachableBlobs, ReaderContext,
    RefVisibility,
};
use paperclip::semantic::normalize_path;
use paperclip::{FileLoader, ParsedDocCache, PcGraph, TargetSchemaRegistry};
use serde::{Deserialize, Serialize};

use crate::dotproj::sha256_hex;
use crate::workspace_store::{
    default_retention_for_path, guess_media_type, normalize_doc_path, BlobStore, DocKind, DocOp,
    DocRef, ProjectMetaState, RetentionPolicy, WorkspaceReader, WorkspaceTransaction,
};

/// Build a complete `TargetSchemaRegistry` including all first-party Dotwork targets (`html`,
/// `swiftui`, `compose`, `dotwork/skin`, `dotwork/brushwork`) plus any custom `engines/*/schema.json`
/// present in `view`.
pub fn build_schema_registry_for_view(view: &TreeView<'_>) -> TargetSchemaRegistry {
    let mut engine_reg = dotwork_paperclip::dotwork_engine_registry();
    for (rel, content) in view.text_map_under("engines/") {
        if rel.ends_with("schema.json") {
            let _ = engine_reg.register_json_schema(&content);
        }
    }
    engine_reg.schema_registry()
}


fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ═════════════════════════════════════════════════════════════════════════════
// 1. Canonical Lossless Operation Log & O(1) Merkle Tree Keyframes
// ═════════════════════════════════════════════════════════════════════════════

/// Exact pre-transaction snapshot of `main` history state used to cleanly abort a failed
/// commit or navigation without using artistic Undo semantics.
#[derive(Debug, Clone)]
pub struct MainCommitAbortSnapshot {
    undo_stack: Vec<String>,
    undo_cursor: usize,
    live_beat_id: String,
    live_docs: BTreeMap<String, DocRef>,
    live_meta: ProjectMetaState,
    live_tree_sha256: String,
    prev_beat_count: usize,
    prev_next_seq: u64,
    prev_last_coalesce_key: Option<(String, u64)>,
    live_beat_prev: Option<(usize, HistoryBeat)>,
}

/// Exact pre-transaction snapshot of a non-`main` Take mutation used to cleanly abort a failed
/// Take commit or CAS persistence failure without leaving an orphaned beat in `self.beats`.
#[derive(Debug, Clone)]
pub struct TakeCommitAbortSnapshot {
    ref_name: String,
    prev_ref_head: Option<String>,
    prev_beat_count: usize,
    prev_next_seq: u64,
    prev_last_coalesce_key: Option<(String, u64)>,
}

/// Explicit, lossless operation entry preserving exact file add/edit/move/delete intent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HistoryOp {
    Add {
        path: String,
        after: DocRef,
    },
    Edit {
        path: String,
        before: DocRef,
        after: DocRef,
    },
    Move {
        from: String,
        to: String,
        before: DocRef,
        after: DocRef,
    },
    Delete {
        path: String,
        before: DocRef,
    },
}

impl HistoryOp {
    pub fn touched_paths(&self) -> Vec<&str> {
        match self {
            HistoryOp::Add { path, .. }
            | HistoryOp::Edit { path, .. }
            | HistoryOp::Delete { path, .. } => vec![path.as_str()],
            HistoryOp::Move { from, to, .. } => vec![from.as_str(), to.as_str()],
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
    Restore,
    ExternalJump,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatNote {
    pub id: String,
    pub author: String,
    pub at_ms: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Content-addressed native/stream settle capture attached lazily to a beat (0ms extra compile).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceSnap {
    pub target_id: String,
    pub canvas_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    pub png_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rects_sha256: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    #[serde(default)]
    pub color_scheme: String,
}

/// Immutable O(1) full-graph Merkle keyframe stored in `trees/<tree_sha256>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeSnapshot {
    pub docs: BTreeMap<String, DocRef>,
    pub meta: ProjectMetaState,
}

impl TreeSnapshot {
    pub fn compute_hash(&self) -> String {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        sha256_hex(&bytes)
    }

    pub fn diff_paths(&self, other: &TreeSnapshot) -> Vec<String> {
        let mut changed = BTreeSet::new();
        for (k, v) in &self.docs {
            if other.docs.get(k) != Some(v) {
                changed.insert(k.clone());
            }
        }
        for k in other.docs.keys() {
            if !self.docs.contains_key(k) {
                changed.insert(k.clone());
            }
        }
        changed.into_iter().collect()
    }
}

impl ReachableBlobs for TreeSnapshot {
    fn collect_reachable_blobs(&self, out: &mut BTreeSet<String>) {
        for doc in self.docs.values() {
            if !doc.sha256.is_empty() {
                out.insert(doc.sha256.clone());
            }
        }
        self.meta.design_membership.collect_blob_hashes(out);
    }
}

/// Canonical ref name for the live committed trunk (`Committed`).
pub const MAIN_REF: &str = "main";

/// Single append-only beat in [`GraphHistoryStore`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryBeat {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// Additional DAG parents when a beat merges/composes multiple Takes or historical beats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merge_parents: Vec<String>,
    /// Optional external VCS/importer reference (e.g. Git commit SHA or PR branch ref).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_ref: Option<String>,
    pub rev: u64,
    pub at_ms: u64,
    pub author: String,
    pub by: String,
    pub kind: BeatKind,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_id: Option<String>,
    #[serde(default)]
    pub bookmarked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bookmark_note: Option<String>,
    #[serde(default)]
    pub notes: Vec<BeatNote>,
    pub render_ok: bool,
    pub ops: Vec<HistoryOp>,
    pub meta_before: ProjectMetaState,
    pub meta_after: ProjectMetaState,
    pub tree_sha256: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub surface_snaps: Vec<SurfaceSnap>,
    /// Number of intermediate parent beats collapsed into this beat's edge during compaction (P2.2),
    /// ensuring Take `unsavedBeats` counts remain monotonic across auto-compaction!
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub compacted_parent_hops: usize,
    /// Exact IDs of dropped ancestor beats collapsed into this beat during compaction (`P1-7`),
    /// enabling diamond-DAG `count_beats_ahead` to deduplicate shared collapsed beats accurately.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub compacted_ancestors: BTreeSet<String>,
    /// M34 (`P0-01`): Explicit flag marking zero-op metadata-synchronization beats minted when
    /// absorbing disjoint concurrent `project.json` changes onto a protected/navigated checkpoint.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_meta_sync: bool,
    /// M35 (`P0-01`, `P1-01`): Immutable authored checkpoint metadata transition separated cleanly
    /// from effective projected `meta_after` and compaction-rewritten replay `meta_before`:
    /// - `authored_meta_before`: effective pre-edit metadata BEFORE this beat's authored change
    ///   (preserved across coalescing and composed across compaction).
    /// - `authored_meta`: authored post-edit metadata AFTER this beat's authored change (NEVER
    ///   overwritten by in-place peer syncs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored_meta_before: Option<ProjectMetaState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored_meta: Option<ProjectMetaState>,
    /// Phase 2 persisted visibility scope (skipped when `Public` for byte-identical v1 lines).
    #[serde(default, skip_serializing_if = "BeatVisibility::is_public")]
    pub visibility: BeatVisibility,
    /// Disclosure policy on `parent_id` (skipped when `PublicAncestry`).
    #[serde(default, skip_serializing_if = "EdgeDisclosure::is_public")]
    pub parent_disclosure: EdgeDisclosure,
    /// Per-merge-parent disclosure policies (`parent_beat_id -> EdgeDisclosure`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub merge_parent_disclosures: BTreeMap<String, EdgeDisclosure>,
    /// Private collapsed ancestor hop count (strictly separated from public `compacted_parent_hops`).
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub private_compacted_parent_hops: usize,
    /// Private collapsed ancestor beat IDs (strictly separated from public `compacted_ancestors`).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub private_compacted_ancestors: BTreeSet<String>,
    /// Optional owner principal for `private_compacted_*` records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_compacted_owner: Option<String>,
}

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

impl HistoryBeat {
    pub fn is_protected(&self) -> bool {
        self.bookmarked
            || !self.notes.is_empty()
            || matches!(self.kind, BeatKind::Initial | BeatKind::ExternalJump)
    }

    /// Collect all blobs directly referenced by this beat (its tree snapshot + surface snaps).
    pub fn collect_beat_reachable_blobs(
        &self,
        tree: Option<&TreeSnapshot>,
        out: &mut BTreeSet<String>,
    ) {
        if let Some(t) = tree {
            t.collect_reachable_blobs(out);
        }
        for snap in &self.surface_snaps {
            if !snap.png_sha256.is_empty() {
                out.insert(snap.png_sha256.clone());
            }
            if let Some(ref r) = snap.rects_sha256 {
                if !r.is_empty() {
                    out.insert(r.clone());
                }
            }
        }
    }

    pub fn merge_disclosure_for(&self, parent_id: &str) -> EdgeDisclosure {
        self.merge_parent_disclosures
            .get(parent_id)
            .cloned()
            .unwrap_or(EdgeDisclosure::PublicAncestry)
    }

    /// Project this beat for `reader`, enforcing BOTH edge disclosure AND beat-content
    /// before-state redaction (`ops[].before`, `meta_before`, `authored_meta_before` — Gate F2!).
    pub fn projected_for_reader(&self, reader: &ReaderContext) -> Option<Self> {
        if !reader.can_view_beat(&self.visibility) {
            return None;
        }
        let mut out = self.clone();

        // Filter unauthorized `merge_parents` & their disclosures.
        out.merge_parents
            .retain(|mp| reader.can_traverse_edge(&self.merge_disclosure_for(mp)));
        out.merge_parent_disclosures
            .retain(|mp, disc| out.merge_parents.contains(mp) && reader.can_traverse_edge(disc));

        // Strip private compacted ancestry unless reader is authorized for its owner/admin.
        let can_see_private_compacted = reader.is_private_admin()
            || self
                .private_compacted_owner
                .as_deref()
                .is_some_and(|owner| reader.principal_id() == Some(owner));
        if !can_see_private_compacted {
            out.private_compacted_parent_hops = 0;
            out.private_compacted_ancestors.clear();
            out.private_compacted_owner = None;
        }

        // Gate F2: If `parent_disclosure` is unauthorized (e.g. a public beat forked/promoted
        // directly from a private parent), sever `parent_id` AND redact `ops[].before`,
        // `meta_before`, and `authored_meta_before` so zero private parent state leaks!
        if !reader.can_traverse_edge(&self.parent_disclosure) {
            out.parent_id = None;
            out.parent_disclosure = EdgeDisclosure::PublicAncestry;
            out.meta_before = out.meta_after.clone();
            out.authored_meta_before = None;
            out.ops = out
                .ops
                .into_iter()
                .filter_map(|op| match op {
                    HistoryOp::Add { path, after } => Some(HistoryOp::Add { path, after }),
                    HistoryOp::Edit { path, after, .. } => Some(HistoryOp::Add { path, after }),
                    HistoryOp::Move { to, after, .. } => Some(HistoryOp::Add { path: to, after }),
                    HistoryOp::Delete { .. } => None,
                })
                .collect();
        }
        Some(out)
    }
}

#[derive(Debug, Clone)]
pub struct HistoryCommitOutcome {
    pub rev: u64,
    pub beat_id: Option<String>,
    pub tree_sha256: String,
    pub changed_paths: Vec<String>,
    pub mutated: bool,
    pub coalesced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactionReport {
    pub beats_removed: usize,
    pub trees_removed: usize,
    pub blobs_removed: usize,
    pub beats_remaining: usize,
}

// ═════════════════════════════════════════════════════════════════════════════
// 2. Zero-Copy `TreeView` (Implements BOTH `WorkspaceReader` AND `FileLoader`)
// ═════════════════════════════════════════════════════════════════════════════

/// Zero-copy read-only projection over any historical [`TreeSnapshot`] (with optional
/// parallel `overlay` for isolated draft edits or Element Time Machine splices).
#[derive(Clone)]
pub struct TreeView<'a> {
    blobs: &'a BlobStore,
    tree: Arc<TreeSnapshot>,
    overlay_docs: BTreeMap<String, DocRef>,
    overlay_blobs: HashMap<String, Arc<[u8]>>,
    deleted_in_overlay: BTreeSet<String>,
}

impl<'a> TreeView<'a> {
    pub fn new(blobs: &'a BlobStore, tree: Arc<TreeSnapshot>) -> Self {
        Self {
            blobs,
            tree,
            overlay_docs: BTreeMap::new(),
            overlay_blobs: HashMap::new(),
            deleted_in_overlay: BTreeSet::new(),
        }
    }

    pub fn with_text_overlay(mut self, path: &str, content: &str) -> Result<Self, String> {
        let norm = normalize_doc_path(path)?;
        let sha256 = sha256_hex(content.as_bytes());
        let doc = DocRef {
            kind: DocKind::Text,
            sha256: sha256.clone(),
            media_type: guess_media_type(&norm),
            bytes_len: content.len() as u64,
            retention: default_retention_for_path(&norm),
        };
        self.deleted_in_overlay.remove(&norm);
        self.overlay_blobs
            .insert(sha256, Arc::from(content.as_bytes()));
        self.overlay_docs.insert(norm, doc);
        Ok(self)
    }

    pub fn with_blob_overlay(mut self, path: &str, bytes: &[u8]) -> Result<Self, String> {
        let norm = normalize_doc_path(path)?;
        let sha256 = sha256_hex(bytes);
        let doc = DocRef {
            kind: DocKind::Blob,
            sha256: sha256.clone(),
            media_type: guess_media_type(&norm),
            bytes_len: bytes.len() as u64,
            retention: default_retention_for_path(&norm),
        };
        self.deleted_in_overlay.remove(&norm);
        self.overlay_blobs.insert(sha256, Arc::from(bytes));
        self.overlay_docs.insert(norm, doc);
        Ok(self)
    }

    pub fn with_delete_overlay(mut self, path: &str) -> Result<Self, String> {
        let norm = normalize_doc_path(path)?;
        self.overlay_docs.remove(&norm);
        self.deleted_in_overlay.insert(norm);
        Ok(self)
    }

    pub fn tree_snapshot(&self) -> &TreeSnapshot {
        &self.tree
    }

    pub fn meta(&self) -> &ProjectMetaState {
        &self.tree.meta
    }

    pub fn effective_doc_ref(&self, norm_path: &str) -> Option<&DocRef> {
        if self.deleted_in_overlay.contains(norm_path) {
            return None;
        }
        self.overlay_docs
            .get(norm_path)
            .or_else(|| self.tree.docs.get(norm_path))
    }

    pub fn effective_blob(&self, sha256: &str) -> Option<Arc<[u8]>> {
        self.overlay_blobs
            .get(sha256)
            .cloned()
            .or_else(|| self.blobs.get(sha256))
    }

    /// Strictly read document bytes from this view, distinguishing an absent document (`Ok(None)`)
    /// from an existing `DocRef` whose resident or spilled blob is missing/unreadable (`Err(...)`)!
    pub fn read_bytes_strict(&self, path: &str) -> Result<Option<Arc<[u8]>>, String> {
        let norm = normalize_doc_path(path)?;
        let Some(doc) = self.effective_doc_ref(&norm) else {
            return Ok(None);
        };
        if let Some(mem) = self.overlay_blobs.get(&doc.sha256) {
            return Ok(Some(mem.clone()));
        }
        self.blobs
            .get_checked(&doc.sha256)
            .map(Some)
            .map_err(|e| format!("Document `{norm}` blob failure: {e}"))
    }

    /// Strictly read UTF-8 text from this view (`Ok(None)` only when absent; `Err` on missing blob
    /// or non-UTF-8 content).
    pub fn read_text_strict(&self, path: &str) -> Result<Option<String>, String> {
        let Some(bytes) = self.read_bytes_strict(path)? else {
            return Ok(None);
        };
        String::from_utf8(bytes.as_ref().to_vec())
            .map(Some)
            .map_err(|e| format!("Refusing non-UTF-8 document `{path}`: {e}"))
    }

    pub fn list_pc_rel_paths(&self) -> Vec<String> {
        let mut paths = BTreeSet::new();
        for p in self.tree.docs.keys().chain(self.overlay_docs.keys()) {
            if !self.deleted_in_overlay.contains(p) {
                if let Some(rel) = p.strip_prefix("pc/") {
                    if rel.ends_with(".pc") {
                        paths.insert(rel.to_string());
                    }
                }
            }
        }
        paths.into_iter().collect()
    }

    /// Detach this borrowed view into an owned `'static + Send + Sync` [`OwnedTreeView`]
    /// cloning only `Arc<[u8]>` blob handles referenced by this tree (doc blobs + explicit
    /// design bundle & slot asset blobs — Gate A6, zero byte copies).
    pub fn to_owned_view(&self) -> OwnedTreeView {
        let mut reachable = BTreeSet::new();
        for (p, doc) in &self.tree.docs {
            if !self.deleted_in_overlay.contains(p) && !self.overlay_docs.contains_key(p) {
                reachable.insert(doc.sha256.clone());
            }
        }
        self.tree.meta.design_membership.collect_blob_hashes(&mut reachable);
        OwnedTreeView {
            blobs: self.blobs.subset(reachable.iter().map(String::as_str)),
            tree: self.tree.clone(),
            overlay_docs: self.overlay_docs.clone(),
            overlay_blobs: self.overlay_blobs.clone(),
            deleted_in_overlay: self.deleted_in_overlay.clone(),
        }
    }
}

/// Owned, `'static + Clone + Send + Sync` counterpart to [`TreeView`].
///
/// Captures an immutable [`Arc<TreeSnapshot>`] plus a zero-copy `Arc<[u8]>` subset of the
/// content-addressed [`BlobStore`], allowing callers to release `SessionStore`'s `RwLock`
/// immediately before heavy compilation, diffing, or bundling.
#[derive(Clone)]
pub struct OwnedTreeView {
    blobs: BlobStore,
    tree: Arc<TreeSnapshot>,
    overlay_docs: BTreeMap<String, DocRef>,
    overlay_blobs: HashMap<String, Arc<[u8]>>,
    deleted_in_overlay: BTreeSet<String>,
}

impl OwnedTreeView {
    /// Borrow this owned snapshot as a [`TreeView`] without tying lifetimes to `SessionStore`.
    pub fn as_tree_view(&self) -> TreeView<'_> {
        TreeView {
            blobs: &self.blobs,
            tree: self.tree.clone(),
            overlay_docs: self.overlay_docs.clone(),
            overlay_blobs: self.overlay_blobs.clone(),
            deleted_in_overlay: self.deleted_in_overlay.clone(),
        }
    }

    pub fn tree_snapshot(&self) -> &TreeSnapshot {
        &self.tree
    }

    pub fn meta(&self) -> &ProjectMetaState {
        &self.tree.meta
    }

    pub fn effective_doc_ref(&self, norm_path: &str) -> Option<&DocRef> {
        if self.deleted_in_overlay.contains(norm_path) {
            return None;
        }
        self.overlay_docs
            .get(norm_path)
            .or_else(|| self.tree.docs.get(norm_path))
    }

    pub fn effective_blob(&self, sha256: &str) -> Option<Arc<[u8]>> {
        self.overlay_blobs
            .get(sha256)
            .cloned()
            .or_else(|| self.blobs.get(sha256))
    }

    /// Strictly read document bytes from this view, distinguishing an absent document (`Ok(None)`)
    /// from an existing `DocRef` whose resident or spilled blob is missing/unreadable (`Err(...)`)!
    pub fn read_bytes_strict(&self, path: &str) -> Result<Option<Arc<[u8]>>, String> {
        let norm = normalize_doc_path(path)?;
        let Some(doc) = self.effective_doc_ref(&norm) else {
            return Ok(None);
        };
        if let Some(mem) = self.overlay_blobs.get(&doc.sha256) {
            return Ok(Some(mem.clone()));
        }
        self.blobs
            .get_checked(&doc.sha256)
            .map(Some)
            .map_err(|e| format!("Document `{norm}` blob failure: {e}"))
    }

    /// Strictly read UTF-8 text from this view (`Ok(None)` only when absent; `Err` on missing blob
    /// or non-UTF-8 content).
    pub fn read_text_strict(&self, path: &str) -> Result<Option<String>, String> {
        let Some(bytes) = self.read_bytes_strict(path)? else {
            return Ok(None);
        };
        String::from_utf8(bytes.as_ref().to_vec())
            .map(Some)
            .map_err(|e| format!("Refusing non-UTF-8 document `{path}`: {e}"))
    }

    pub fn list_pc_rel_paths(&self) -> Vec<String> {
        let mut paths = BTreeSet::new();
        for p in self.tree.docs.keys().chain(self.overlay_docs.keys()) {
            if !self.deleted_in_overlay.contains(p) {
                if let Some(rel) = p.strip_prefix("pc/") {
                    if rel.ends_with(".pc") {
                        paths.insert(rel.to_string());
                    }
                }
            }
        }
        paths.into_iter().collect()
    }
}

impl WorkspaceReader for OwnedTreeView {
    fn read_bytes(&self, path: &str) -> Option<Arc<[u8]>> {
        let norm = normalize_doc_path(path).ok()?;
        let doc = self.effective_doc_ref(&norm)?;
        self.effective_blob(&doc.sha256)
    }

    fn read_text(&self, path: &str) -> Option<String> {
        let bytes = self.read_bytes(path)?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    fn doc_ref(&self, path: &str) -> Option<&DocRef> {
        let norm = normalize_doc_path(path).ok()?;
        self.effective_doc_ref(&norm)
    }

    fn exists(&self, path: &str) -> bool {
        normalize_doc_path(path)
            .ok()
            .is_some_and(|norm| self.effective_doc_ref(&norm).is_some())
    }

    fn list_prefix(&self, prefix: &str) -> Vec<(String, DocRef)> {
        let clean = prefix.trim_start_matches('/');
        let mut merged: BTreeMap<String, DocRef> = self
            .tree
            .docs
            .iter()
            .filter(|(k, _)| k.starts_with(clean) && !self.deleted_in_overlay.contains(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, v) in &self.overlay_docs {
            if k.starts_with(clean) {
                merged.insert(k.clone(), v.clone());
            }
        }
        merged.into_iter().collect()
    }

    fn text_map_under(&self, prefix: &str) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let clean = prefix.trim_start_matches('/');
        for (path, doc) in self.list_prefix(clean) {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.effective_blob(&doc.sha256) {
                    if let Ok(text) = String::from_utf8(bytes.to_vec()) {
                        out.insert(rel.to_string(), text);
                    }
                }
            }
        }
        out
    }

    fn bytes_map_under(&self, prefix: &str) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let clean = prefix.trim_start_matches('/');
        for (path, doc) in self.list_prefix(clean) {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.effective_blob(&doc.sha256) {
                    out.insert(rel.to_string(), bytes.to_vec());
                }
            }
        }
        out
    }
}

impl FileLoader for OwnedTreeView {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        let norm = normalize_path(canonical_path);
        // M27 (`P1-7`): Always try `pc/{norm}` FIRST before raw `{norm}` so multi-dir projects
        // with `dirs = ["pc", "ui"]` resolve `pc/card.pc` -> `pc/pc/card.pc` cleanly while still
        // accepting already-prefixed workspace paths as fallback!
        let prefixed = format!("pc/{norm}");
        self.read_text(&prefixed)
            .or_else(|| self.read_text(&norm))
            .ok_or_else(|| format!("missing `.pc` file `{norm}` in owned tree snapshot"))
    }
}

impl<'a> WorkspaceReader for TreeView<'a> {
    fn read_bytes(&self, path: &str) -> Option<Arc<[u8]>> {
        let norm = normalize_doc_path(path).ok()?;
        let doc = self.effective_doc_ref(&norm)?;
        self.effective_blob(&doc.sha256)
    }

    fn read_text(&self, path: &str) -> Option<String> {
        let bytes = self.read_bytes(path)?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    fn doc_ref(&self, path: &str) -> Option<&DocRef> {
        let norm = normalize_doc_path(path).ok()?;
        self.effective_doc_ref(&norm)
    }

    fn exists(&self, path: &str) -> bool {
        normalize_doc_path(path)
            .ok()
            .is_some_and(|norm| self.effective_doc_ref(&norm).is_some())
    }

    fn list_prefix(&self, prefix: &str) -> Vec<(String, DocRef)> {
        let clean = prefix.trim_start_matches('/');
        let mut merged: BTreeMap<String, DocRef> = self
            .tree
            .docs
            .iter()
            .filter(|(k, _)| k.starts_with(clean) && !self.deleted_in_overlay.contains(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, v) in &self.overlay_docs {
            if k.starts_with(clean) {
                merged.insert(k.clone(), v.clone());
            }
        }
        merged.into_iter().collect()
    }

    fn text_map_under(&self, prefix: &str) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let clean = prefix.trim_start_matches('/');
        for (path, doc) in self.list_prefix(clean) {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.effective_blob(&doc.sha256) {
                    if let Ok(text) = String::from_utf8(bytes.to_vec()) {
                        out.insert(rel.to_string(), text);
                    }
                }
            }
        }
        out
    }

    fn bytes_map_under(&self, prefix: &str) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let clean = prefix.trim_start_matches('/');
        for (path, doc) in self.list_prefix(clean) {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.effective_blob(&doc.sha256) {
                    out.insert(rel.to_string(), bytes.to_vec());
                }
            }
        }
        out
    }
}

/// Zero-copy [`paperclip::FileLoader`] reading `.pc` files directly from `BlobStore` `Arc<[u8]>`.
impl<'a> FileLoader for TreeView<'a> {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        let norm = normalize_path(canonical_path);
        // M27 (`P1-7`): Always try `pc/{norm}` FIRST before raw `{norm}` so multi-dir projects
        // with `dirs = ["pc", "ui"]` resolve `pc/card.pc` -> `pc/pc/card.pc` cleanly!
        let prefixed = format!("pc/{norm}");
        self.read_text(&prefixed)
            .or_else(|| self.read_text(&norm))
            .ok_or_else(|| format!("missing `.pc` file `{norm}` in tree snapshot"))
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// 3. `GraphHistoryStore` — Append-Only Log + O(1) Keyframes + Persistence
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct GraphHistoryStore {
    pub(super) blobs: BlobStore,
    pub(super) trees: HashMap<String, Arc<TreeSnapshot>>,
    pub(super) beats: Vec<HistoryBeat>,
    pub(super) beat_index: HashMap<String, usize>,
    /// Current Committed (Live HEAD) state.
    pub(super) live_docs: BTreeMap<String, DocRef>,
    pub(super) live_meta: ProjectMetaState,
    pub(super) live_beat_id: String,
    pub(super) live_tree_sha256: String,
    /// Named DAG refs (`"main"` -> live_beat_id, plus any isolated Takes like `"ai/hero-editorial"`).
    pub(super) refs: BTreeMap<String, String>,
    /// Phase 2 persisted visibility metadata per named ref (absent => `Public`, except
    /// ownerless legacy `explore/*` refs which default to `RefVisibility::SystemHidden`).
    pub(super) ref_visibilities: BTreeMap<String, RefVisibility>,
    /// Linear Undo/Redo stack of beat IDs on `"main"` (NEVER truncates `beats`!).
    pub(super) undo_stack: Vec<String>,
    pub(super) undo_cursor: usize,
    pub(super) rev: u64,
    pub(super) next_seq: u64,
    pub(super) last_coalesce_key: Option<(String, u64)>,
    pub(super) defer_auto_compact: bool,
}

/// Batch builder for seeding initial workspace files without computing intermediate Merkle
/// snapshots on every single file.
pub struct SeedBatch<'a> {
    store: &'a mut GraphHistoryStore,
}

impl SeedBatch<'_> {
    pub fn seed_text(
        &mut self,
        path: &str,
        content: &str,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        self.store.insert_seed_text_raw(path, content, retention)
    }

    pub fn seed_blob(
        &mut self,
        path: &str,
        bytes: &[u8],
        media_type: Option<&str>,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        self.store
            .insert_seed_blob_raw(path, bytes, media_type, retention)
    }
}

impl GraphHistoryStore {
    pub fn new(initial_meta: ProjectMetaState) -> Self {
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
            at_ms: now_epoch_ms(),
            author: "system".to_string(),
            by: "user".to_string(),
            kind: BeatKind::Initial,
            label: "Original".to_string(),
            style_id: None,
            bookmarked: false,
            bookmark_note: None,
            notes: Vec::new(),
            render_ok: true,
            ops: Vec::new(),
            meta_before: initial_meta.clone(),
            meta_after: initial_meta.clone(),
            tree_sha256: tree_sha.clone(),
            surface_snaps: Vec::new(),
            compacted_parent_hops: 0,
            compacted_ancestors: BTreeSet::new(),
            is_meta_sync: false,
            authored_meta_before: None,
            authored_meta: None,
            visibility: BeatVisibility::Public,
            parent_disclosure: EdgeDisclosure::PublicAncestry,
            merge_parent_disclosures: BTreeMap::new(),
            private_compacted_parent_hops: 0,
            private_compacted_ancestors: BTreeSet::new(),
            private_compacted_owner: None,
        };
        let mut beat_index = HashMap::new();
        beat_index.insert(root_id.clone(), 0);
        let mut refs = BTreeMap::new();
        refs.insert(MAIN_REF.to_string(), root_id.clone());

        Self {
            blobs: BlobStore::default(),
            trees,
            beats: vec![root_beat],
            beat_index,
            live_docs: BTreeMap::new(),
            live_meta: initial_meta,
            live_beat_id: root_id.clone(),
            live_tree_sha256: tree_sha,
            refs,
            ref_visibilities: BTreeMap::new(),
            undo_stack: vec![root_id],
            undo_cursor: 0,
            rev: 1,
            next_seq: 1,
            last_coalesce_key: None,
            defer_auto_compact: false,
        }
    }

    /// Batch-seed initial workspace files in a single pass, building and hashing exactly ONE
    /// root [`TreeSnapshot`] at the end ($O(N)$ instead of $O(N^2)$).
    pub fn seed_batch(&mut self, f: impl FnOnce(&mut SeedBatch<'_>)) {
        let mut batch = SeedBatch { store: self };
        f(&mut batch);
        self.refresh_live_snapshot_in_place();
    }

    /// Seed initial workspace files before recording user/AI edits (updates root beat #1 cleanly).
    pub fn seed_text(&mut self, path: &str, content: &str) -> Result<(), String> {
        self.seed_text_with_retention(path, content, None)
    }

    fn insert_seed_text_raw(
        &mut self,
        path: &str,
        content: &str,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        let norm = normalize_doc_path(path)?;
        let (sha256, bytes_len) = self.blobs.put_resident(content.as_bytes());
        let doc = DocRef {
            kind: DocKind::Text,
            sha256,
            media_type: guess_media_type(&norm),
            bytes_len,
            retention: retention.unwrap_or_else(|| default_retention_for_path(&norm)),
        };
        self.live_docs.insert(norm, doc);
        Ok(())
    }

    fn insert_seed_blob_raw(
        &mut self,
        path: &str,
        bytes: &[u8],
        media_type: Option<&str>,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        let norm = normalize_doc_path(path)?;
        let (sha256, bytes_len) = self.blobs.put(bytes);
        let doc = DocRef {
            kind: DocKind::Blob,
            sha256,
            media_type: media_type
                .map(str::to_string)
                .unwrap_or_else(|| guess_media_type(&norm)),
            bytes_len,
            retention: retention.unwrap_or_else(|| default_retention_for_path(&norm)),
        };
        self.live_docs.insert(norm, doc);
        Ok(())
    }

    pub fn seed_text_with_retention(
        &mut self,
        path: &str,
        content: &str,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        self.insert_seed_text_raw(path, content, retention)?;
        self.refresh_live_snapshot_in_place();
        Ok(())
    }

    pub fn seed_blob(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.seed_blob_with_media(path, bytes, None, None)
    }

    pub fn seed_blob_with_media(
        &mut self,
        path: &str,
        bytes: &[u8],
        media_type: Option<&str>,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        self.insert_seed_blob_raw(path, bytes, media_type, retention)?;
        self.refresh_live_snapshot_in_place();
        Ok(())
    }

    /// Quietly write or update a derived/ephemeral document (e.g. reactor output) without
    /// adding a separate history beat. If `attach_to_current_checkpoint` is true, updates the
    /// current beat's Merkle keyframe & ops so Undo/Redo restores it cleanly!
    pub fn put_derived_blob(
        &mut self,
        path: &str,
        bytes: &[u8],
        media_type: Option<&str>,
        attach_to_current_checkpoint: bool,
    ) -> Result<(), String> {
        let norm = normalize_doc_path(path)?;
        let before = self.live_docs.get(&norm).cloned();
        // P0.5: NEVER allow derived/reactor outputs to overwrite or downgrade an ImmutableSource!
        if let Some(prev) = before.as_ref() {
            if prev.retention == RetentionPolicy::ImmutableSource {
                return Err(format!(
                    "Refusing to overwrite ImmutableSource document `{norm}` with derived output."
                ));
            }
        }
        let (sha256, bytes_len) = self.blobs.put(bytes);
        let after = DocRef {
            kind: DocKind::Blob,
            sha256,
            media_type: media_type
                .map(str::to_string)
                .unwrap_or_else(|| guess_media_type(&norm)),
            bytes_len,
            retention: RetentionPolicy::Versioned,
        };
        if before.as_ref() == Some(&after) {
            return Ok(());
        }
        self.live_docs.insert(norm.clone(), after.clone());
        let snap = Arc::new(TreeSnapshot {
            docs: self.live_docs.clone(),
            meta: self.live_meta.clone(),
        });
        let sha = snap.compute_hash();
        self.trees.insert(sha.clone(), snap);
        self.live_tree_sha256 = sha.clone();
        if attach_to_current_checkpoint {
            if let Some(&idx) = self.beat_index.get(&self.live_beat_id) {
                if let Some(beat) = self.beats.get_mut(idx) {
                    beat.tree_sha256 = sha;
                    if idx > 0 {
                        match before {
                            Some(b) => beat.ops.push(HistoryOp::Edit {
                                path: norm,
                                before: b,
                                after,
                            }),
                            None => beat.ops.push(HistoryOp::Add { path: norm, after }),
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn clear_sources(&mut self) {
        self.live_docs
            .retain(|k, _| !k.starts_with("sources/") && k != "preview.png");
        self.refresh_live_snapshot_in_place();
    }

    pub fn set_meta_silent(&mut self, meta: ProjectMetaState) {
        self.live_meta = meta;
        if self.beats.len() == 1 {
            self.beats[0].meta_before = self.live_meta.clone();
            self.beats[0].meta_after = self.live_meta.clone();
        }
        self.refresh_live_snapshot_in_place();
    }

    pub fn update_current_meta(&mut self, next_meta: ProjectMetaState) {
        self.live_meta = next_meta.clone();
        let snap = Arc::new(TreeSnapshot {
            docs: self.live_docs.clone(),
            meta: self.live_meta.clone(),
        });
        let sha = snap.compute_hash();
        self.trees.insert(sha.clone(), snap);
        self.live_tree_sha256 = sha.clone();
        if let Some(&idx) = self.beat_index.get(&self.live_beat_id) {
            if let Some(beat) = self.beats.get_mut(idx) {
                if !beat.is_meta_sync {
                    if let Some(ref prev_authored) = beat.authored_meta {
                        beat.authored_meta = Some(super::compose::project_authored_meta_delta(
                            prev_authored,
                            &beat.meta_after,
                            &next_meta,
                        ));
                    }
                }
                beat.meta_after = next_meta;
                beat.tree_sha256 = sha;
            }
        }
    }

    fn refresh_live_snapshot_in_place(&mut self) {
        let snap = Arc::new(TreeSnapshot {
            docs: self.live_docs.clone(),
            meta: self.live_meta.clone(),
        });
        let sha = snap.compute_hash();
        let prev_root_sha = if self.beats.len() == 1 {
            Some(self.beats[0].tree_sha256.clone())
        } else {
            None
        };
        self.trees.insert(sha.clone(), snap);
        self.live_tree_sha256 = sha.clone();
        if self.beats.len() == 1 {
            self.beats[0].tree_sha256 = sha.clone();
            if let Some(prev) = prev_root_sha {
                if prev != sha {
                    self.trees.remove(&prev);
                }
            }
        }
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// Monotonically raise the graph's authoritative `main` revision floor (used during
    /// `ReconstructedOfflineDisk` startup so `Session.rev` and `GraphHistoryStore.rev` never
    /// diverge!).
    pub fn raise_rev_floor(&mut self, min_rev: u64) {
        if min_rev > self.rev {
            self.rev = min_rev;
        }
    }

    pub fn spilled_blob_count(&self) -> usize {
        self.blobs.spilled_count()
    }

    pub fn bump_rev(&mut self) -> u64 {
        self.rev += 1;
        self.rev
    }

    pub fn live_docs(&self) -> &BTreeMap<String, DocRef> {
        &self.live_docs
    }

    pub fn live_meta(&self) -> &ProjectMetaState {
        &self.live_meta
    }

    /// M31/M32 (`P0-05`, `P1-03`): Synchronize the live in-memory metadata projection after a
    /// clean disjoint 3-way merge into `project.json`. Respects the full `can_mutate_beat_in_place`
    /// invariant (never rewriting bookmarked/protected beats, Take-shared beats, or beats with
    /// children!): when in-place mutation is forbidden, commits a clean forward metadata-sync beat
    /// so `refs["main"]` and `live_tree_sha256` remain strictly consistent while protected history
    /// stays immutable!
    pub fn sync_live_meta_projection(&mut self, merged: ProjectMetaState) {
        self.sync_live_meta_projection_with_mode(merged, false);
    }

    /// M33/M34 (`P0-03`, `P0-01`, `P0-02`, `P1-03`): Navigation-aware variant of
    /// [`Self::sync_live_meta_projection`]. When `preserve_redo_stack` is true (global Undo / Redo /
    /// Restore), committing a forward metadata-sync beat:
    /// 1. Defers auto-compaction until after the saved `undo_stack` is restored (`P1-03`),
    /// 2. Marks `beat.is_meta_sync = true` and preserves the checkpoint's original authored
    ///    `meta_before` across repeated navigations (`P0-01`),
    /// 3. Replaces only `undo_stack[undo_cursor]` while preserving `undo_stack[undo_cursor + 1..]`,
    /// 4. Returns `Some((replaced_beat_id, new_beat_id))` so `Session` transfers effective
    ///    `beat_host_disk_images` onto the newly minted sync beat (`P0-02`)!
    pub fn sync_live_meta_projection_with_mode(
        &mut self,
        merged: ProjectMetaState,
        preserve_redo_stack: bool,
    ) -> Option<(String, String)> {
        if self.live_meta == merged {
            return None;
        }
        if self.can_mutate_beat_in_place(&self.live_beat_id) {
            self.live_meta = merged.clone();
            let snap = TreeSnapshot {
                docs: self.live_docs.clone(),
                meta: merged.clone(),
            };
            let new_sha = snap.compute_hash();
            self.trees.insert(new_sha.clone(), Arc::new(snap));
            self.live_tree_sha256 = new_sha.clone();
            if let Some(&idx) = self.beat_index.get(&self.live_beat_id) {
                if let Some(beat) = self.beats.get_mut(idx) {
                    // M35 (`P0-01`): Pin the beat's immutable `authored_meta` BEFORE overwriting
                    // effective `meta_after` in place so repeated Undo -> Redo -> Undo cycles NEVER
                    // treat absorbed peer edits as fields authored by this checkpoint!
                    if beat.authored_meta.is_none() {
                        beat.authored_meta = Some(if beat.is_meta_sync {
                            beat.meta_before.clone()
                        } else {
                            beat.meta_after.clone()
                        });
                    }
                    if beat.authored_meta_before.is_none() {
                        beat.authored_meta_before = Some(beat.meta_before.clone());
                    }
                    beat.tree_sha256 = new_sha;
                    beat.meta_after = merged;
                }
            }
            None
        } else {
            let replaced_beat_id = self.live_beat_id.clone();
            let orig_historical_meta = self
                .historical_meta_for_navigation(&replaced_beat_id)
                .cloned()
                .unwrap_or_else(|| self.live_meta.clone());
            let saved_nav = if preserve_redo_stack {
                Some((self.undo_stack.clone(), self.undo_cursor))
            } else {
                None
            };
            let prev_defer = self.defer_auto_compact;
            self.defer_auto_compact = true;
            let mut tx = WorkspaceTransaction::new(
                "dotwork",
                "user",
                "Sync merged project.json metadata",
            );
            tx.next_meta = Some(merged);
            let commit_res = self.commit_tx(tx, BeatKind::Edit, true, None);
            let mut minted_pair: Option<(String, String)> = None;
            if let Ok(out) = commit_res {
                if let Some(new_beat_id) = out.beat_id {
                    if let Some(&idx) = self.beat_index.get(&new_beat_id) {
                        if let Some(beat) = self.beats.get_mut(idx) {
                            beat.is_meta_sync = true;
                            beat.authored_meta_before = Some(orig_historical_meta.clone());
                            beat.authored_meta = Some(orig_historical_meta.clone());
                            beat.meta_before = orig_historical_meta;
                        }
                    }
                    if let Some((mut saved_stack, saved_cursor)) = saved_nav {
                        if saved_cursor < saved_stack.len() {
                            saved_stack[saved_cursor] = new_beat_id.clone();
                        } else {
                            saved_stack.push(new_beat_id.clone());
                        }
                        self.undo_stack = saved_stack;
                        self.undo_cursor = saved_cursor.min(self.undo_stack.len().saturating_sub(1));
                    }
                    minted_pair = Some((replaced_beat_id, new_beat_id));
                }
            }
            self.defer_auto_compact = prev_defer;
            minted_pair
        }
    }

    /// M34/M35 (`P0-01`, `P1-01`): Return a checkpoint beat's immutable authored navigation
    /// metadata (preferring dedicated `authored_meta`, never corrupted by in-place peer syncs or
    /// compaction's replay `meta_before` rewrites).
    pub fn historical_meta_for_navigation(&self, beat_id: &str) -> Option<&ProjectMetaState> {
        let beat = self.get_beat(beat_id)?;
        if let Some(ref authored) = beat.authored_meta {
            Some(authored)
        } else if beat.is_meta_sync {
            Some(&beat.meta_before)
        } else {
            Some(&beat.meta_after)
        }
    }

    /// Clean-break (`P0-01`): Compute the exact authored `(pre_meta, post_meta)` navigation
    /// transition between `from_beat_id` and `to_beat_id` along the DAG path through their LCA.
    ///
    /// Reverses ONLY fields genuinely authored on `from -> lca` (using each beat's immutable
    /// `(authored_meta_before, authored_meta)` pair!) and reapplies ONLY fields genuinely authored
    /// on `lca -> to`, preserving peer-synced fields AND restoring exact effective pre-edit values
    /// even when a local beat modified a peer-synced field (`M1 -> M2` OR `M1 -> M0`)!
    pub fn navigation_meta_transition(
        &self,
        from_beat_id: &str,
        to_beat_id: &str,
    ) -> (ProjectMetaState, ProjectMetaState) {
        let base_eff = self
            .get_beat(from_beat_id)
            .map(|b| b.meta_after.clone())
            .unwrap_or_else(|| self.live_meta.clone());
        if from_beat_id == to_beat_id {
            return (base_eff.clone(), base_eff);
        }
        let Some(lca_id) = self.lca_beat(from_beat_id, to_beat_id) else {
            let pre = self
                .historical_meta_for_navigation(from_beat_id)
                .cloned()
                .unwrap_or_else(|| base_eff.clone());
            let post = self
                .historical_meta_for_navigation(to_beat_id)
                .cloned()
                .unwrap_or_else(|| self.live_meta.clone());
            return (pre, post);
        };

        let collect_chain_to_lca = |start: &str| -> Vec<&HistoryBeat> {
            let mut out = Vec::new();
            let mut seen = BTreeSet::new();
            let mut cur = Some(start);
            while let Some(id) = cur {
                if id == lca_id || !seen.insert(id) {
                    break;
                }
                let Some(b) = self.get_beat(id) else {
                    break;
                };
                out.push(b);
                cur = b.parent_id.as_deref();
            }
            out
        };

        let rev_chain = collect_chain_to_lca(from_beat_id);
        let mut fwd_chain = collect_chain_to_lca(to_beat_id);
        fwd_chain.reverse();

        fn beat_transition(b: &HistoryBeat) -> (&ProjectMetaState, &ProjectMetaState) {
            let bef = b.authored_meta_before.as_ref().unwrap_or(&b.meta_before);
            let aft = b.authored_meta.as_ref().unwrap_or(&b.meta_after);
            (bef, aft)
        }

        let pre = base_eff.clone();
        let mut post = base_eff;
        for b in rev_chain {
            if b.is_meta_sync {
                continue;
            }
            let (bef, aft) = beat_transition(b);
            if bef != aft {
                post = super::compose::project_authored_meta_delta_preserving_peer(&post, aft, bef);
            }
        }
        for b in fwd_chain {
            if b.is_meta_sync {
                continue;
            }
            let (bef, aft) = beat_transition(b);
            if bef != aft {
                post = super::compose::project_authored_meta_delta_preserving_peer(&post, bef, aft);
            }
        }
        (pre, post)
    }

    /// M32/M33 (`P1-02`): Record a durable zero-diff metadata-resolution beat on Take `ref_name`
    /// when a user explicitly confirms an existing Take metadata value to resolve a hydration
    /// conflict, giving the resolution tombstone its own immutable beat identity without
    /// mutating any older or sibling-shared beat and without mutating `main`'s `self.rev`!
    pub fn record_metadata_resolution_beat_on(
        &mut self,
        ref_name: &str,
        author: &str,
        label: &str,
    ) -> Result<HistoryCommitOutcome, String> {
        if ref_name == MAIN_REF {
            return Err(
                "Refusing to record Take metadata resolution beat on `main`.".to_string(),
            );
        }
        let tip_id = self
            .resolve_ref(ref_name)
            .ok_or_else(|| format!("Unknown Take ref `{ref_name}`"))?
            .to_string();
        let tip_beat = self
            .get_beat(&tip_id)
            .ok_or_else(|| format!("Missing beat `{tip_id}` for `{ref_name}`"))?
            .clone();
        // M33 (`P1-02`): Non-`main` Take commits NEVER increment `self.rev` — only allocate
        // `next_seq` so Take rollback restores exact pre-mutation state and `s.rev` stays exact!
        self.next_seq += 1;
        let beat_id = format!("b-{}", self.next_seq);
        let beat = HistoryBeat {
            id: beat_id.clone(),
            parent_id: Some(tip_id),
            merge_parents: Vec::new(),
            external_ref: None,
            rev: self.rev,
            at_ms: now_epoch_ms(),
            author: author.to_string(),
            by: "user".to_string(),
            kind: BeatKind::Edit,
            label: label.to_string(),
            style_id: None,
            bookmarked: false,
            bookmark_note: None,
            notes: Vec::new(),
            render_ok: tip_beat.render_ok,
            ops: Vec::new(),
            meta_before: tip_beat.meta_after.clone(),
            meta_after: tip_beat.meta_after,
            tree_sha256: tip_beat.tree_sha256.clone(),
            surface_snaps: Vec::new(),
            compacted_parent_hops: 0,
            compacted_ancestors: BTreeSet::new(),
            is_meta_sync: false,
            authored_meta_before: tip_beat.authored_meta_before.clone(),
            authored_meta: tip_beat.authored_meta.clone(),
            visibility: tip_beat.visibility.clone(),
            parent_disclosure: EdgeDisclosure::PublicAncestry,
            merge_parent_disclosures: BTreeMap::new(),
            private_compacted_parent_hops: 0,
            private_compacted_ancestors: BTreeSet::new(),
            private_compacted_owner: None,
        };
        let idx = self.beats.len();
        self.beats.push(beat);
        self.beat_index.insert(beat_id.clone(), idx);
        self.refs.insert(ref_name.to_string(), beat_id.clone());
        Ok(HistoryCommitOutcome {
            rev: self.rev,
            beat_id: Some(beat_id),
            tree_sha256: tip_beat.tree_sha256,
            changed_paths: Vec::new(),
            mutated: true,
            coalesced: false,
        })
    }

    pub fn undo_cursor(&self) -> usize {
        self.undo_cursor
    }

    pub fn undo_stack(&self) -> &[String] {
        &self.undo_stack
    }

    pub fn live_beat_id(&self) -> &str {
        &self.live_beat_id
    }

    pub fn live_tree_sha256(&self) -> &str {
        &self.live_tree_sha256
    }

    pub fn beats(&self) -> &[HistoryBeat] {
        &self.beats
    }

    pub fn get_beat(&self, beat_id: &str) -> Option<&HistoryBeat> {
        self.beat_index.get(beat_id).and_then(|&i| self.beats.get(i))
    }

    pub fn blob_store(&self) -> &BlobStore {
        &self.blobs
    }

    pub fn blob_store_mut(&mut self) -> &mut BlobStore {
        &mut self.blobs
    }

    /// Pure zero-I/O ingestion primitive for external VCS adapters (Git, jj, Mercurial, etc.):
    /// inserts an immutable `TreeSnapshot` + `HistoryBeat` linked to `parent_beat_id` (and optional
    /// `merge_parents`), deriving lossless `Add`/`Edit`/`Move`/`Delete` ops against the parent tree
    /// and advancing `ref_name` (when `ref_name == MAIN_REF`, also updates live working state).
    #[allow(clippy::too_many_arguments)]
    pub fn ingest_external_commit(
        &mut self,
        ref_name: &str,
        parent_beat_id: Option<&str>,
        merge_parents: Vec<String>,
        external_ref: String,
        author: String,
        at_ms: u64,
        label: String,
        docs: BTreeMap<String, DocRef>,
        replace_initial_if_empty: bool,
    ) -> String {
        let snap = Arc::new(TreeSnapshot {
            docs: docs.clone(),
            meta: self.live_meta.clone(),
        });
        let tree_sha = snap.compute_hash();
        self.trees.insert(tree_sha.clone(), snap);

        // Derive lossless ops (including exact content-hash rename -> `HistoryOp::Move`) vs parent tree
        let parent_docs: BTreeMap<String, DocRef> = parent_beat_id
            .and_then(|pid| self.get_beat(pid))
            .and_then(|b| self.trees.get(&b.tree_sha256))
            .map(|t| t.docs.clone())
            .unwrap_or_default();

        let mut added: BTreeMap<String, DocRef> = BTreeMap::new();
        let mut deleted: BTreeMap<String, DocRef> = BTreeMap::new();
        let mut ops: Vec<HistoryOp> = Vec::new();
        for (p, after) in &docs {
            match parent_docs.get(p) {
                None => {
                    added.insert(p.clone(), after.clone());
                }
                Some(before) if before != after => {
                    ops.push(HistoryOp::Edit {
                        path: p.clone(),
                        before: before.clone(),
                        after: after.clone(),
                    });
                }
                Some(_) => {}
            }
        }
        for (p, before) in &parent_docs {
            if !docs.contains_key(p) {
                deleted.insert(p.clone(), before.clone());
            }
        }
        // Pair identical-hash delete + add into `HistoryOp::Move`!
        let mut matched_adds = BTreeSet::new();
        let mut matched_dels = BTreeSet::new();
        for (del_p, before) in &deleted {
            if let Some((add_p, after)) = added
                .iter()
                .find(|(ap, ad)| !matched_adds.contains(*ap) && ad.sha256 == before.sha256)
            {
                matched_dels.insert(del_p.clone());
                matched_adds.insert(add_p.clone());
                ops.push(HistoryOp::Move {
                    from: del_p.clone(),
                    to: add_p.clone(),
                    before: before.clone(),
                    after: after.clone(),
                });
            }
        }
        for (p, after) in added {
            if !matched_adds.contains(&p) {
                ops.push(HistoryOp::Add { path: p, after });
            }
        }
        for (p, before) in deleted {
            if !matched_dels.contains(&p) {
                ops.push(HistoryOp::Delete { path: p, before });
            }
        }

        // If store only holds the pristine empty root beat, overwrite it cleanly as the first commit!
        if replace_initial_if_empty
            && ref_name == MAIN_REF
            && self.beats.len() == 1
            && self.live_docs.is_empty()
            && self.beats[0].external_ref.is_none()
        {
            let root_id = self.beats[0].id.clone();
            let b0 = &mut self.beats[0];
            b0.external_ref = Some(external_ref);
            b0.at_ms = at_ms;
            b0.author = author;
            b0.by = "git".to_string();
            b0.kind = BeatKind::ExternalJump;
            b0.label = label;
            b0.ops = ops;
            b0.tree_sha256 = tree_sha.clone();
            self.live_docs = docs;
            self.live_tree_sha256 = tree_sha;
            self.refs.insert(MAIN_REF.to_string(), root_id.clone());
            return root_id;
        }

        self.next_seq += 1;
        let beat_id = format!("b-{}", self.next_seq);
        if ref_name == MAIN_REF {
            self.rev += 1;
        }
        let beat = HistoryBeat {
            id: beat_id.clone(),
            parent_id: parent_beat_id.map(str::to_string),
            merge_parents,
            external_ref: Some(external_ref),
            rev: self.rev,
            at_ms,
            author,
            by: "git".to_string(),
            kind: BeatKind::ExternalJump,
            label,
            style_id: None,
            bookmarked: false,
            bookmark_note: None,
            notes: Vec::new(),
            render_ok: true,
            ops,
            meta_before: self.live_meta.clone(),
            meta_after: self.live_meta.clone(),
            tree_sha256: tree_sha.clone(),
            surface_snaps: Vec::new(),
            compacted_parent_hops: 0,
            compacted_ancestors: BTreeSet::new(),
            is_meta_sync: false,
            authored_meta_before: None,
            authored_meta: None,
            visibility: BeatVisibility::Public,
            parent_disclosure: EdgeDisclosure::PublicAncestry,
            merge_parent_disclosures: BTreeMap::new(),
            private_compacted_parent_hops: 0,
            private_compacted_ancestors: BTreeSet::new(),
            private_compacted_owner: None,
        };
        let idx = self.beats.len();
        self.beats.push(beat);
        self.beat_index.insert(beat_id.clone(), idx);
        self.refs.insert(ref_name.to_string(), beat_id.clone());

        if ref_name == MAIN_REF {
            self.live_docs = docs;
            self.live_beat_id = beat_id.clone();
            self.live_tree_sha256 = tree_sha;
            self.undo_stack.push(beat_id.clone());
            self.undo_cursor = self.undo_stack.len().saturating_sub(1);
        }

        beat_id
    }

    pub fn tree_count(&self) -> usize {
        self.trees.len()
    }

    pub fn blob_count(&self) -> usize {
        self.blobs.len()
    }

    pub fn live_view(&self) -> TreeView<'_> {
        let snap = self
            .trees
            .get(&self.live_tree_sha256)
            .cloned()
            .unwrap_or_else(|| {
                Arc::new(TreeSnapshot {
                    docs: self.live_docs.clone(),
                    meta: self.live_meta.clone(),
                })
            });
        TreeView::new(&self.blobs, snap)
    }

    pub fn live_owned_view(&self) -> OwnedTreeView {
        self.live_view().to_owned_view()
    }

    /// O(1) projection to ANY historical beat via its immutable `tree_sha256` keyframe.
    pub fn project_beat(&self, beat_id: &str) -> Option<TreeView<'_>> {
        let beat = self.get_beat(beat_id)?;
        let tree = self.trees.get(&beat.tree_sha256)?.clone();
        Some(TreeView::new(&self.blobs, tree))
    }

    /// Detach an owned `'static` projection of `beat_id` so callers can drop session locks.
    pub fn project_beat_owned(&self, beat_id: &str) -> Option<OwnedTreeView> {
        self.project_beat(beat_id).map(|v| v.to_owned_view())
    }

    pub fn get_tree(&self, tree_sha256: &str) -> Option<Arc<TreeSnapshot>> {
        self.trees.get(tree_sha256).cloned()
    }

    /// O(1) projection over an immutable content-addressed `tree_sha256` snapshot (P1.4:
    /// immune to in-place `record_history = false` beat rewrites).
    pub fn project_tree(&self, tree_sha256: &str) -> Option<TreeView<'_>> {
        let tree = self.trees.get(tree_sha256)?.clone();
        Some(TreeView::new(&self.blobs, tree))
    }

    // ── First-Class DAG Refs / Isolated Parallel Takes (0 extra bytes!) ─────────

    pub fn refs(&self) -> &BTreeMap<String, String> {
        &self.refs
    }

    pub fn resolve_ref(&self, ref_name: &str) -> Option<&str> {
        self.refs.get(ref_name).map(String::as_str)
    }

    /// Zero-copy read-only [`TreeView`] at any named ref (`"main"` or any Take `"ai/hero"`).
    pub fn project_ref(&self, ref_name: &str) -> Option<TreeView<'_>> {
        let beat_id = self.resolve_ref(ref_name)?;
        self.project_beat(beat_id)
    }

    /// Fork a zero-copy isolated Take (`ref_name`) from `from_beat_id` (defaults to live `"main"`).
    pub fn create_take(
        &mut self,
        ref_name: &str,
        from_beat_id: Option<&str>,
    ) -> Result<String, String> {
        let name = ref_name.trim();
        if name.is_empty() || name == MAIN_REF {
            return Err(format!("Invalid Take ref name `{ref_name}`"));
        }
        let target_beat = from_beat_id.unwrap_or(&self.live_beat_id);
        let Some(src_beat) = self.get_beat(target_beat) else {
            return Err(format!("Cannot fork Take `{name}` from unknown beat `{target_beat}`"));
        };
        let inherited_vis = match &src_beat.visibility {
            BeatVisibility::Public => None,
            BeatVisibility::ActorPrivate { owner } => {
                Some(RefVisibility::ActorPrivate { owner: owner.clone() })
            }
            BeatVisibility::SessionScoped {
                owner,
                channel_session_id,
            } => Some(RefVisibility::SessionScoped {
                owner: owner.clone(),
                channel_session_id: channel_session_id.clone(),
            }),
            BeatVisibility::SystemHidden => Some(RefVisibility::SystemHidden),
        };
        self.refs.insert(name.to_string(), target_beat.to_string());
        if let Some(vis) = inherited_vis {
            self.ref_visibilities.insert(name.to_string(), vis);
        }
        Ok(target_beat.to_string())
    }

    /// Dismiss an ephemeral Take ref (never deletes `"main"` or beats referenced elsewhere).
    pub fn delete_take(&mut self, ref_name: &str) -> Result<bool, String> {
        if ref_name == MAIN_REF {
            return Err("Cannot delete canonical `main` ref".to_string());
        }
        Ok(self.refs.remove(ref_name).is_some())
    }

    /// Public root-to-beat ancestry chain (powers Take-scoped Change Reels & DAG queries).
    pub fn ancestry(&self, beat_id: &str) -> Vec<String> {
        self.ancestor_chain(beat_id)
    }

    /// M28 (`P2-07`): Linear-time maximal common ancestor computation from precomputed ancestor sets.
    /// Because `anc_a` and `anc_b` are ancestor-closed, `common = anc_a ∩ anc_b` is also
    /// ancestor-closed: any node `x ∈ common` is dominated by another `y ∈ common` iff some
    /// `u ∈ common` has a direct `parent_id` or `merge_parent` edge to `x`!
    fn lca_from_ancestor_sets(
        &self,
        anc_a: &std::collections::HashSet<String>,
        anc_b: &std::collections::HashSet<String>,
    ) -> Option<String> {
        if anc_a.is_empty() || anc_b.is_empty() {
            return None;
        }
        let (smaller, larger) = if anc_a.len() <= anc_b.len() {
            (anc_a, anc_b)
        } else {
            (anc_b, anc_a)
        };
        let common: std::collections::HashSet<&str> = smaller
            .iter()
            .filter(|id| larger.contains(id.as_str()))
            .map(String::as_str)
            .collect();
        if common.is_empty() {
            return None;
        }
        if common.len() == 1 {
            return common.into_iter().next().map(str::to_string);
        }
        let mut dominated: std::collections::HashSet<&str> =
            std::collections::HashSet::with_capacity(common.len());
        for &c in &common {
            if let Some(beat) = self.get_beat(c) {
                if let Some(ref p) = beat.parent_id {
                    if p != c && common.contains(p.as_str()) {
                        dominated.insert(p.as_str());
                    }
                }
                for mp in &beat.merge_parents {
                    if mp != c && common.contains(mp.as_str()) {
                        dominated.insert(mp.as_str());
                    }
                }
            }
        }
        let mut maximal: Vec<&str> = common
            .iter()
            .copied()
            .filter(|c| !dominated.contains(c))
            .collect();
        if maximal.is_empty() {
            maximal = common.into_iter().collect();
        }
        maximal.sort_by(|x, y| {
            let rx = self.get_beat(x).map(|b| b.rev).unwrap_or(0);
            let ry = self.get_beat(y).map(|b| b.rev).unwrap_or(0);
            ry.cmp(&rx).then_with(|| y.cmp(x))
        });
        maximal.into_iter().next().map(str::to_string)
    }

    /// M27/M28 (`P1-14`, `P2-07`): Deterministic linear-time DAG Lowest Common Ancestor
    /// (merge-base) between any two beats traversing BOTH `parent_id` and `merge_parents`.
    pub fn lca_beat(&self, beat_a: &str, beat_b: &str) -> Option<String> {
        let anc_a: std::collections::HashSet<String> =
            self.reachable_ancestors(beat_a).into_iter().collect();
        if anc_a.is_empty() {
            return None;
        }
        let anc_b: std::collections::HashSet<String> =
            self.reachable_ancestors(beat_b).into_iter().collect();
        self.lca_from_ancestor_sets(&anc_a, &anc_b)
    }

    /// Commit an atomic multi-file transaction onto `Committed` (`"main"`), recording explicit
    /// lossless [`HistoryOp`]s (preserving `Move`!) + an immutable `tree_sha256` keyframe.
    pub fn commit_tx(
        &mut self,
        tx: WorkspaceTransaction,
        kind: BeatKind,
        render_ok: bool,
        coalesce_key: Option<&str>,
    ) -> Result<HistoryCommitOutcome, String> {
        self.commit_tx_on(
            MAIN_REF,
            tx,
            kind,
            render_ok,
            coalesce_key,
            Vec::new(),
            None,
        )
    }

    /// Commit an atomic multi-file transaction onto ANY named DAG ref (`"main"` OR an isolated
    /// Take like `"ai/hero-editorial"`). Committing to a Take NEVER mutates `"main"`, `live_docs`,
    /// `undo_stack`, or `self.rev`!
    pub fn commit_tx_on(
        &mut self,
        ref_name: &str,
        tx: WorkspaceTransaction,
        kind: BeatKind,
        render_ok: bool,
        coalesce_key: Option<&str>,
        merge_parents: Vec<String>,
        external_ref: Option<String>,
    ) -> Result<HistoryCommitOutcome, String> {
        let is_main = ref_name == MAIN_REF;
        let base_beat_id = if is_main {
            self.live_beat_id.clone()
        } else {
            self.refs
                .get(ref_name)
                .cloned()
                .ok_or_else(|| format!("Unknown Take ref `{ref_name}` — call create_take first"))?
        };
        let (mut staged_docs, meta_before, base_tree_sha) = if is_main {
            (
                self.live_docs.clone(),
                self.live_meta.clone(),
                self.live_tree_sha256.clone(),
            )
        } else {
            let base_beat = self
                .get_beat(&base_beat_id)
                .ok_or_else(|| format!("Missing beat `{base_beat_id}` for Take `{ref_name}`"))?;
            let tree = self
                .trees
                .get(&base_beat.tree_sha256)
                .ok_or_else(|| format!("Missing tree for Take `{ref_name}`"))?;
            (
                tree.docs.clone(),
                tree.meta.clone(),
                base_beat.tree_sha256.clone(),
            )
        };
        let mut recorded_ops: Vec<HistoryOp> = Vec::new();
        let mut has_undoable_ops = false;
        let mut changed_paths_set: BTreeSet<String> = BTreeSet::new();

        // M26 (`P0-9`): Privileged source replacement executes inside the beat transaction itself
        // so every removed `sources/*` and `preview.png` produces an exact `HistoryOp::Delete`
        // entry and `replay_ops_to_beat` matches `beat.tree_sha256` bit-for-bit.
        if tx.replace_sources {
            let to_clear: Vec<String> = staged_docs
                .keys()
                .filter(|k| k.starts_with("sources/") || k.as_str() == "preview.png")
                .cloned()
                .collect();
            for key in to_clear {
                if let Some(before) = staged_docs.remove(&key) {
                    changed_paths_set.insert(key.clone());
                    if before.retention != RetentionPolicy::ImmutableSource {
                        has_undoable_ops = true;
                    }
                    recorded_ops.push(HistoryOp::Delete { path: key, before });
                }
            }
        }

        for op in tx.ops {
            match op {
                DocOp::PutText {
                    path,
                    content,
                    media_type,
                    retention,
                } => {
                    let norm = normalize_doc_path(&path)?;
                    let before = staged_docs.get(&norm).cloned();
                    let (sha256, bytes_len) = self.blobs.put_resident(content.as_bytes());
                    let after = DocRef {
                        kind: DocKind::Text,
                        sha256,
                        media_type: media_type.unwrap_or_else(|| guess_media_type(&norm)),
                        bytes_len,
                        retention: retention.unwrap_or_else(|| default_retention_for_path(&norm)),
                    };
                    if let Some(ref b) = before {
                        if b.retention == RetentionPolicy::ImmutableSource
                            && (b.sha256 != after.sha256
                                || after.retention != RetentionPolicy::ImmutableSource)
                        {
                            return Err(format!(
                                "Immutable source `{norm}` cannot be overwritten or downgraded"
                            ));
                        }
                    }
                    if before.as_ref() != Some(&after) {
                        staged_docs.insert(norm.clone(), after.clone());
                        changed_paths_set.insert(norm.clone());
                        if after.retention != RetentionPolicy::ImmutableSource {
                            has_undoable_ops = true;
                        }
                        // P2.2: Record `HistoryOp` even for brand-new `ImmutableSource` additions
                        // so `replay_ops_to_beat` reproduces exact `tree_sha256` snapshots
                        // (artistic Undo/Redo retention is enforced separately via `live_docs`).
                        match before {
                            Some(b) => recorded_ops.push(HistoryOp::Edit {
                                path: norm,
                                before: b,
                                after,
                            }),
                            None => recorded_ops.push(HistoryOp::Add { path: norm, after }),
                        }
                    }
                }
                DocOp::PatchText {
                    path,
                    start_byte,
                    end_byte,
                    replacement,
                } => {
                    let norm = normalize_doc_path(&path)?;
                    let before = staged_docs
                        .get(&norm)
                        .cloned()
                        .ok_or_else(|| format!("Document `{norm}` not found for PatchText"))?;
                    if before.kind != DocKind::Text {
                        return Err(format!("Document \"{norm}\" is binary and cannot be text-patched."));
                    }
                    if before.retention == RetentionPolicy::ImmutableSource {
                        return Err(format!("Immutable source \"{norm}\" cannot be patched."));
                    }
                    let raw = self
                        .blobs
                        .get(&before.sha256)
                        .ok_or_else(|| format!("Blob missing for `{norm}`"))?;
                    let cur = std::str::from_utf8(&raw)
                        .map_err(|e| format!("Invalid UTF-8 in `{norm}`: {e}"))?;
                    if start_byte > end_byte || end_byte > cur.len() {
                        return Err(format!("Patch range {start_byte}..{end_byte} out of bounds"));
                    }
                    if !cur.is_char_boundary(start_byte) || !cur.is_char_boundary(end_byte) {
                        return Err(format!(
                            "Patch range {start_byte}..{end_byte} is not on UTF-8 char boundaries for \"{norm}\"."
                        ));
                    }
                    let mut next = String::with_capacity(cur.len() + replacement.len());
                    next.push_str(&cur[..start_byte]);
                    next.push_str(&replacement);
                    next.push_str(&cur[end_byte..]);
                    let (sha256, bytes_len) = self.blobs.put_resident(next.as_bytes());
                    let after = DocRef {
                        kind: DocKind::Text,
                        sha256,
                        media_type: before.media_type.clone(),
                        bytes_len,
                        retention: before.retention,
                    };
                    if before != after {
                        staged_docs.insert(norm.clone(), after.clone());
                        changed_paths_set.insert(norm.clone());
                        if after.retention != RetentionPolicy::ImmutableSource {
                            has_undoable_ops = true;
                        }
                        recorded_ops.push(HistoryOp::Edit {
                            path: norm,
                            before,
                            after,
                        });
                    }
                }
                DocOp::PutBlob {
                    path,
                    bytes,
                    media_type,
                    retention,
                } => {
                    let norm = normalize_doc_path(&path)?;
                    let before = staged_docs.get(&norm).cloned();
                    let (sha256, bytes_len) = self.blobs.put(&bytes);
                    let after = DocRef {
                        kind: DocKind::Blob,
                        sha256,
                        media_type: media_type.unwrap_or_else(|| guess_media_type(&norm)),
                        bytes_len,
                        retention: retention.unwrap_or_else(|| default_retention_for_path(&norm)),
                    };
                    if let Some(ref b) = before {
                        if b.retention == RetentionPolicy::ImmutableSource
                            && (b.sha256 != after.sha256
                                || after.retention != RetentionPolicy::ImmutableSource)
                        {
                            return Err(format!(
                                "Immutable source `{norm}` cannot be overwritten or downgraded"
                            ));
                        }
                    }
                    if before.as_ref() != Some(&after) {
                        staged_docs.insert(norm.clone(), after.clone());
                        changed_paths_set.insert(norm.clone());
                        if after.retention != RetentionPolicy::ImmutableSource {
                            has_undoable_ops = true;
                        }
                        // P2.2: Record `HistoryOp` for brand-new `ImmutableSource` additions so
                        // `replay_ops_to_beat` matches `tree_sha256` exactly.
                        match before {
                            Some(b) => recorded_ops.push(HistoryOp::Edit {
                                path: norm,
                                before: b,
                                after,
                            }),
                            None => recorded_ops.push(HistoryOp::Add { path: norm, after }),
                        }
                    }
                }
                DocOp::Delete { path } => {
                    let norm = normalize_doc_path(&path)?;
                    if let Some(before) = staged_docs.remove(&norm) {
                        if before.retention == RetentionPolicy::ImmutableSource {
                            return Err(format!("Immutable source `{norm}` cannot be deleted"));
                        }
                        changed_paths_set.insert(norm.clone());
                        has_undoable_ops = true;
                        recorded_ops.push(HistoryOp::Delete { path: norm, before });
                    }
                }
                DocOp::Move { from, to } => {
                    let from_norm = normalize_doc_path(&from)?;
                    let to_norm = normalize_doc_path(&to)?;
                    if from_norm == to_norm {
                        continue;
                    }
                    let Some(src_doc) = staged_docs.get(&from_norm) else {
                        return Err(format!("Document `{from_norm}` not found for Move"));
                    };
                    if src_doc.retention == RetentionPolicy::ImmutableSource {
                        return Err(format!("Immutable source `{from_norm}` cannot be moved"));
                    }
                    if let Some(dst_doc) = staged_docs.get(&to_norm) {
                        if dst_doc.retention == RetentionPolicy::ImmutableSource {
                            return Err(format!(
                                "Immutable source `{to_norm}` cannot be overwritten by Move"
                            ));
                        }
                    }
                    let doc = staged_docs
                        .remove(&from_norm)
                        .expect("verified source document present");
                    // If `to_norm` already existed, record its overwrite cleanly before moving
                    if let Some(overwritten) = staged_docs.insert(to_norm.clone(), doc.clone()) {
                        recorded_ops.push(HistoryOp::Delete {
                            path: to_norm.clone(),
                            before: overwritten,
                        });
                    }
                    changed_paths_set.insert(from_norm.clone());
                    changed_paths_set.insert(to_norm.clone());
                    has_undoable_ops = true;
                    recorded_ops.push(HistoryOp::Move {
                        from: from_norm,
                        to: to_norm,
                        before: doc.clone(),
                        after: doc,
                    });
                }
            }
        }

        let meta_after = tx.next_meta.unwrap_or_else(|| meta_before.clone());
        let meta_changed = meta_before != meta_after;
        let mutated = !changed_paths_set.is_empty() || meta_changed;

        if !mutated {
            return Ok(HistoryCommitOutcome {
                rev: self.rev,
                beat_id: None,
                tree_sha256: base_tree_sha,
                changed_paths: Vec::new(),
                mutated: false,
                coalesced: false,
            });
        }

        let next_tree = Arc::new(TreeSnapshot {
            docs: staged_docs.clone(),
            meta: meta_after.clone(),
        });
        let next_tree_sha = next_tree.compute_hash();
        self.trees.insert(next_tree_sha.clone(), next_tree);

        if is_main {
            self.live_docs = staged_docs;
            self.live_meta = meta_after.clone();
            self.rev += 1;
            self.live_tree_sha256 = next_tree_sha.clone();
        }

        if (!tx.record_history || (!has_undoable_ops && !meta_changed)) && is_main {
            // Keep `project_ref("main")` strictly converged with `live_view()` even for
            // non-undoable commits (e.g. attaching immutable sources or silent metadata sync).
            // P1-6: Never mutate a beat in-place if it is protected, shared by another ref, or
            // referenced as a `parent_id` or `merge_parents` target by any other beat!
            if self.can_mutate_beat_in_place(&self.live_beat_id) {
                if let Some(&idx) = self.beat_index.get(&self.live_beat_id) {
                    if let Some(live_beat) = self.beats.get_mut(idx) {
                        live_beat.tree_sha256 = next_tree_sha.clone();
                        live_beat.meta_after = meta_after;
                        live_beat.rev = self.rev;
                        if live_beat.parent_id.is_some() {
                            live_beat.ops.extend(recorded_ops);
                        }
                    }
                }
            } else {
                // Another Take/child references the previous beat: advance `main` to a new beat
                // without pushing onto `undo_stack` so `project_ref("main")` matches `live_view()`
                // while preserving the Take's LCA intact.
                let mut final_ops = self.carried_forward_immutable_ops(&base_beat_id, &changed_paths_set);
                final_ops.extend(recorded_ops);
                self.next_seq += 1;
                let beat_id = format!("b-{}", self.next_seq);
                let beat = HistoryBeat {
                    id: beat_id.clone(),
                    parent_id: Some(base_beat_id),
                    merge_parents: Vec::new(),
                    external_ref: None,
                    rev: self.rev,
                    at_ms: now_epoch_ms(),
                    author: tx.author,
                    by: tx.by,
                    kind,
                    label: tx.label,
                    style_id: tx.style_id,
                    bookmarked: false,
                    bookmark_note: None,
                    notes: Vec::new(),
                    render_ok,
                    ops: final_ops,
                    meta_before: meta_before.clone(),
                    meta_after: meta_after.clone(),
                    tree_sha256: next_tree_sha.clone(),
                    surface_snaps: Vec::new(),
                    compacted_parent_hops: 0,
                    compacted_ancestors: BTreeSet::new(),
                    is_meta_sync: false,
                    authored_meta_before: Some(meta_before),
                    authored_meta: Some(meta_after),
                    visibility: BeatVisibility::Public,
                    parent_disclosure: EdgeDisclosure::PublicAncestry,
                    merge_parent_disclosures: BTreeMap::new(),
                    private_compacted_parent_hops: 0,
                    private_compacted_ancestors: BTreeSet::new(),
                    private_compacted_owner: None,
                };
                let idx = self.beats.len();
                self.beats.push(beat);
                self.beat_index.insert(beat_id.clone(), idx);
                self.refs.insert(MAIN_REF.to_string(), beat_id.clone());
                self.live_beat_id = beat_id;
            }
            return Ok(HistoryCommitOutcome {
                rev: self.rev,
                beat_id: None,
                tree_sha256: next_tree_sha,
                changed_paths: changed_paths_set.into_iter().collect(),
                mutated: true,
                coalesced: false,
            });
        }

        let now = now_epoch_ms();
        // Coalesce rapid human micro-drags when requested and the latest beat is strictly
        // unshared (`can_mutate_beat_in_place` checks protection, other refs, children, and
        // `merge_parents` — P1-6) & matches key!
        if is_main {
            if let Some(ckey) = coalesce_key {
                let can_coalesce = self
                    .last_coalesce_key
                    .as_ref()
                    .is_some_and(|(k, ts)| k == ckey && now.saturating_sub(*ts) <= 2_000)
                    && self
                        .beats
                        .last()
                        .is_some_and(|b| b.id == self.live_beat_id)
                    && self.can_mutate_beat_in_place(&self.live_beat_id);
                if can_coalesce {
                    if let Some(last) = self.beats.last_mut() {
                        if last.authored_meta_before.is_none() {
                            last.authored_meta_before = Some(last.meta_before.clone());
                        }
                        last.authored_meta = Some(if let Some(ref prev_authored) = last.authored_meta {
                            super::compose::project_authored_meta_delta(
                                prev_authored,
                                &last.meta_after,
                                &meta_after,
                            )
                        } else {
                            meta_after.clone()
                        });
                        last.rev = self.rev;
                        last.at_ms = now;
                        last.ops.extend(recorded_ops);
                        last.meta_after = meta_after;
                        last.tree_sha256 = next_tree_sha.clone();
                        last.render_ok = render_ok;
                        self.last_coalesce_key = Some((ckey.to_string(), now));
                        return Ok(HistoryCommitOutcome {
                            rev: self.rev,
                            beat_id: Some(last.id.clone()),
                            tree_sha256: next_tree_sha,
                            changed_paths: changed_paths_set.into_iter().collect(),
                            mutated: true,
                            coalesced: true,
                        });
                    }
                }
                self.last_coalesce_key = Some((ckey.to_string(), now));
            } else {
                self.last_coalesce_key = None;
            }
        }

        // P1-5: When `main` branches from an earlier beat after Undo preserved `ImmutableSource`
        // docs in `live_docs`, prepend exact `HistoryOp` entries for those carried-forward docs
        // so `replay_ops_to_beat` reproduces exact `beat.tree_sha256` snapshots!
        let mut final_ops = if is_main {
            self.carried_forward_immutable_ops(&base_beat_id, &changed_paths_set)
        } else {
            Vec::new()
        };
        final_ops.extend(recorded_ops);

        self.next_seq += 1;
        let beat_id = format!("b-{}", self.next_seq);
        let parent_id = Some(base_beat_id);
        // P1-1: Inherit beat visibility from the target ref (`explore/*` -> SystemHidden,
        // ActorPrivate -> ActorPrivate, etc.) and automatically mark public promotions from
        // non-public parents or merge parents as `EdgeDisclosure::PrivateProvenance` (Gate F2)!
        let inherited_beat_vis = match self.ref_visibility(ref_name) {
            RefVisibility::Public => BeatVisibility::Public,
            RefVisibility::ActorPrivate { owner } => BeatVisibility::ActorPrivate { owner },
            RefVisibility::SessionScoped {
                owner,
                channel_session_id,
            } => BeatVisibility::SessionScoped {
                owner,
                channel_session_id,
            },
            RefVisibility::SystemHidden => BeatVisibility::SystemHidden,
        };
        let edge_disclosure_for_parent = |vis: &BeatVisibility| -> Option<EdgeDisclosure> {
            match vis {
                BeatVisibility::Public => None,
                BeatVisibility::ActorPrivate { owner }
                | BeatVisibility::SessionScoped { owner, .. } => {
                    Some(EdgeDisclosure::PrivateProvenance {
                        owner: owner.clone(),
                    })
                }
                BeatVisibility::SystemHidden => Some(EdgeDisclosure::SystemHiddenProvenance),
            }
        };
        let parent_disclosure = if matches!(inherited_beat_vis, BeatVisibility::Public) {
            parent_id
                .as_deref()
                .and_then(|pid| self.get_beat(pid))
                .and_then(|pb| edge_disclosure_for_parent(&pb.visibility))
                .unwrap_or(EdgeDisclosure::PublicAncestry)
        } else {
            EdgeDisclosure::PublicAncestry
        };
        let mut merge_parent_disclosures = BTreeMap::new();
        if matches!(inherited_beat_vis, BeatVisibility::Public) {
            for mp in &merge_parents {
                if let Some(disc) = self
                    .get_beat(mp)
                    .and_then(|mb| edge_disclosure_for_parent(&mb.visibility))
                {
                    merge_parent_disclosures.insert(mp.clone(), disc);
                }
            }
        }
        let beat = HistoryBeat {
            id: beat_id.clone(),
            parent_id,
            merge_parents,
            external_ref,
            rev: self.rev,
            at_ms: now,
            author: tx.author,
            by: tx.by,
            kind,
            label: tx.label,
            style_id: tx.style_id,
            bookmarked: matches!(kind, BeatKind::Bookmark),
            bookmark_note: None,
            notes: Vec::new(),
            render_ok,
            ops: final_ops,
            meta_before: meta_before.clone(),
            meta_after: meta_after.clone(),
            tree_sha256: next_tree_sha.clone(),
            surface_snaps: Vec::new(),
            compacted_parent_hops: 0,
            compacted_ancestors: BTreeSet::new(),
            is_meta_sync: false,
            authored_meta_before: Some(meta_before),
            authored_meta: Some(meta_after),
            visibility: inherited_beat_vis,
            parent_disclosure,
            merge_parent_disclosures,
            private_compacted_parent_hops: 0,
            private_compacted_ancestors: BTreeSet::new(),
            private_compacted_owner: None,
        };

        let idx = self.beats.len();
        self.beats.push(beat);
        self.beat_index.insert(beat_id.clone(), idx);
        self.refs.insert(ref_name.to_string(), beat_id.clone());

        if is_main {
            self.live_beat_id = beat_id.clone();
            // Update linear Undo stack WITHOUT ever truncating `self.beats`!
            if self.undo_cursor + 1 < self.undo_stack.len() {
                self.undo_stack.truncate(self.undo_cursor + 1);
            }
            self.undo_stack.push(beat_id.clone());
            self.undo_cursor = self.undo_stack.len().saturating_sub(1);
        }

        // Run auto-compaction immediately for standalone commits, OR defer until
        // `maybe_auto_compact()` when a reversible disk/CAS transaction has activated
        // `begin_deferred_compaction()` so abort snapshots ALWAYS operate on an append-only beat vector!
        if !self.defer_auto_compact {
            self.maybe_auto_compact();
        }
        Ok(HistoryCommitOutcome {
            rev: self.rev,
            beat_id: Some(beat_id),
            tree_sha256: next_tree_sha,
            changed_paths: changed_paths_set.into_iter().collect(),
            mutated: true,
            coalesced: false,
        })
    }

    /// Defer automatic compaction across a reversible commit-then-persist phase so
    /// `MainCommitAbortSnapshot` / `TakeCommitAbortSnapshot` can abort exact append-only state.
    pub fn begin_deferred_compaction(&mut self) {
        self.defer_auto_compact = true;
    }

    pub const AUTO_COMPACT_TRIGGER_BEATS: usize = 640;
    pub const AUTO_COMPACT_KEEP_UNPROTECTED: usize = 384;

    /// M35 (`P2-03`): Cheap O(1) predicate telling session wrappers whether threshold
    /// auto-compaction will actually run, avoiding history-wide provenance scans on ordinary commits!
    pub fn needs_auto_compact(&self) -> bool {
        self.beats.len() > Self::AUTO_COMPACT_TRIGGER_BEATS
    }

    /// Clear `defer_auto_compact` without invoking compaction (used when `needs_auto_compact()` is false).
    pub fn end_deferred_compaction(&mut self) {
        self.defer_auto_compact = false;
    }

    /// End any deferred-compaction phase and run bounded auto-compaction ONLY after
    /// publication/persistence succeeds (never inside the reversible commit phase before disk flush!).
    pub fn maybe_auto_compact(&mut self) {
        self.defer_auto_compact = false;
        if self.beats.len() > Self::AUTO_COMPACT_TRIGGER_BEATS {
            let _ = self.compact(Self::AUTO_COMPACT_KEEP_UNPROTECTED);
        }
    }

    /// Snapshot exact pre-mutation Take state so a failed Take commit or CAS persistence failure
    /// restores `beats`, `beat_index`, `next_seq`, and `refs[ref_name]` cleanly with zero orphaned beats!
    pub fn take_abort_snapshot(&self, ref_name: &str) -> TakeCommitAbortSnapshot {
        TakeCommitAbortSnapshot {
            ref_name: ref_name.to_string(),
            prev_ref_head: self.refs.get(ref_name).cloned(),
            prev_beat_count: self.beats.len(),
            prev_next_seq: self.next_seq,
            prev_last_coalesce_key: self.last_coalesce_key.clone(),
        }
    }

    /// Abort a failed non-`main` Take mutation cleanly, removing any newly appended beats and
    /// restoring the Take ref and sequence counter to their exact pre-mutation state.
    pub fn rollback_failed_take_commit(&mut self, snap: TakeCommitAbortSnapshot) {
        self.defer_auto_compact = false;
        if self.beats.len() > snap.prev_beat_count {
            for removed in self.beats.drain(snap.prev_beat_count..) {
                self.beat_index.remove(&removed.id);
            }
        }
        self.next_seq = snap.prev_next_seq;
        self.last_coalesce_key = snap.prev_last_coalesce_key;
        match snap.prev_ref_head {
            Some(old_beat) => {
                self.refs.insert(snap.ref_name, old_beat);
            }
            None => {
                self.refs.remove(&snap.ref_name);
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        self.undo_cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.undo_cursor + 1 < self.undo_stack.len()
    }

    /// Standard Undo on `Committed` — NEVER deletes beats from `self.beats`!
    pub fn undo(&mut self) -> Option<String> {
        self.undo_with_changes().map(|(id, _, _)| id)
    }

    /// Capture a lightweight snapshot of the linear undo/redo stack AND exact `live_beat_id`
    /// before a fallible disk commit (so rollback works even when non-undoable commits advanced
    /// Snapshot exact pre-transaction `main` history state so an aborted commit/navigation restores
    /// exact graph & document state (including reverting in-place non-undoable leaf updates and
    /// discarding newly appended beats or `ImmutableSource` docs from the aborted transaction).
    pub fn undo_snapshot(&self) -> MainCommitAbortSnapshot {
        let live_beat_prev = self
            .beat_index
            .get(&self.live_beat_id)
            .and_then(|&idx| self.beats.get(idx).map(|b| (idx, b.clone())));
        MainCommitAbortSnapshot {
            undo_stack: self.undo_stack.clone(),
            undo_cursor: self.undo_cursor,
            live_beat_id: self.live_beat_id.clone(),
            live_docs: self.live_docs.clone(),
            live_meta: self.live_meta.clone(),
            live_tree_sha256: self.live_tree_sha256.clone(),
            prev_beat_count: self.beats.len(),
            prev_next_seq: self.next_seq,
            prev_last_coalesce_key: self.last_coalesce_key.clone(),
            live_beat_prev,
        }
    }

    /// Record an undoable `main` checkpoint beat for an external host-file deletion publication
    /// (e.g., a restarted deletion-only Take where `live_docs` no longer carries the host file, or
    /// a force-override deletion of a path present in `live_docs`) without rolling back or altering
    /// any unrelated newer `main` documents!
    pub fn record_disk_delete_checkpoint(
        &mut self,
        author: &str,
        label: &str,
        deleted_paths: &[String],
    ) -> Result<HistoryCommitOutcome, String> {
        // P0-7: Enforce `ImmutableSource` retention BEFORE mutating `live_docs` even on forced
        // deletion-only checkpoints — permission to override disk freshness NEVER disables retention!
        for p in deleted_paths {
            if let Some(existing) = self.live_docs.get(p) {
                if existing.retention == RetentionPolicy::ImmutableSource {
                    return Err(format!("Immutable source \"{p}\" cannot be deleted."));
                }
            }
        }
        let now = now_epoch_ms();
        let parent_id = self.live_beat_id.clone();
        let mut recorded_ops: Vec<HistoryOp> = Vec::new();
        let mut docs_changed = false;
        for p in deleted_paths {
            if let Some(before) = self.live_docs.remove(p) {
                recorded_ops.push(HistoryOp::Delete {
                    path: p.clone(),
                    before,
                });
                docs_changed = true;
            }
        }
        if docs_changed {
            let next_tree = Arc::new(TreeSnapshot {
                docs: self.live_docs.clone(),
                meta: self.live_meta.clone(),
            });
            let next_sha = next_tree.compute_hash();
            self.trees.insert(next_sha.clone(), next_tree);
            self.live_tree_sha256 = next_sha;
        }
        // C9 (`P1-07`): A disk-only deletion checkpoint does not author metadata changes — stamp
        // an explicitly neutral authored metadata transition (`live_meta -> live_meta`) instead of
        // inheriting parent `authored_meta` with `authored_meta_before: None`!
        let neutral_meta = self.live_meta.clone();
        self.rev += 1;
        self.next_seq += 1;
        let beat_id = format!("b-{}", self.next_seq);
        let beat = HistoryBeat {
            id: beat_id.clone(),
            parent_id: Some(parent_id),
            merge_parents: Vec::new(),
            external_ref: None,
            rev: self.rev,
            at_ms: now,
            author: author.to_string(),
            by: "user".to_string(),
            kind: BeatKind::Edit,
            label: label.to_string(),
            style_id: None,
            bookmarked: false,
            bookmark_note: None,
            notes: Vec::new(),
            render_ok: true,
            ops: recorded_ops,
            meta_before: neutral_meta.clone(),
            meta_after: neutral_meta.clone(),
            tree_sha256: self.live_tree_sha256.clone(),
            surface_snaps: Vec::new(),
            compacted_parent_hops: 0,
            compacted_ancestors: BTreeSet::new(),
            is_meta_sync: false,
            authored_meta_before: Some(neutral_meta.clone()),
            authored_meta: Some(neutral_meta),
            visibility: BeatVisibility::Public,
            parent_disclosure: EdgeDisclosure::PublicAncestry,
            merge_parent_disclosures: BTreeMap::new(),
            private_compacted_parent_hops: 0,
            private_compacted_ancestors: BTreeSet::new(),
            private_compacted_owner: None,
        };
        let idx = self.beats.len();
        self.beats.push(beat);
        self.beat_index.insert(beat_id.clone(), idx);
        self.refs.insert(MAIN_REF.to_string(), beat_id.clone());
        self.live_beat_id = beat_id.clone();
        if self.undo_cursor + 1 < self.undo_stack.len() {
            self.undo_stack.truncate(self.undo_cursor + 1);
        }
        self.undo_stack.push(beat_id.clone());
        self.undo_cursor = self.undo_stack.len().saturating_sub(1);
        self.last_coalesce_key = None;
        Ok(HistoryCommitOutcome {
            rev: self.rev,
            beat_id: Some(beat_id),
            tree_sha256: self.live_tree_sha256.clone(),
            changed_paths: deleted_paths.to_vec(),
            mutated: true,
            coalesced: false,
        })
    }

    /// Roll back the most recent `main` commit after a downstream disk-persistence failure:
    /// restores `live_beat_id` to the prior beat, pops the rejected beat off `undo_stack` so
    /// a subsequent `Redo` can NEVER resurrect a failed write, and restores `self.rev`.
    pub fn rollback_failed_commit(&mut self, prev_rev: u64) -> Option<String> {
        if self.undo_cursor == 0 || self.undo_cursor + 1 != self.undo_stack.len() {
            return None;
        }
        self.undo_stack.pop();
        self.undo_cursor -= 1;
        let target_id = self.undo_stack[self.undo_cursor].clone();
        let _ = self.switch_live_to_existing_beat(&target_id)?;
        self.rev = prev_rev;
        Some(target_id)
    }

    /// Abort a failed `main` commit or navigation cleanly, restoring the exact pre-transaction
    /// workspace snapshot (docs, meta, tree hash, `beats`, `beat_index`, `next_seq`, `refs["main"]`,
    /// `undo_stack`, `undo_cursor`, and `rev`) — never using artistic Undo semantics that would
    /// preserve `ImmutableSource` docs or leave newly appended beats orphaned!
    pub fn rollback_failed_commit_with_undo(
        &mut self,
        prev_rev: u64,
        prev_snap: MainCommitAbortSnapshot,
    ) -> Option<String> {
        self.defer_auto_compact = false;
        if self.beats.len() > prev_snap.prev_beat_count {
            for removed in self.beats.drain(prev_snap.prev_beat_count..) {
                self.beat_index.remove(&removed.id);
            }
        }
        if let Some((idx, prev_beat)) = prev_snap.live_beat_prev {
            if let Some(slot) = self.beats.get_mut(idx) {
                *slot = prev_beat;
            }
        }
        self.next_seq = prev_snap.prev_next_seq;
        self.last_coalesce_key = prev_snap.prev_last_coalesce_key;
        self.undo_stack = prev_snap.undo_stack;
        self.undo_cursor = prev_snap.undo_cursor;
        self.live_docs = prev_snap.live_docs;
        self.live_meta = prev_snap.live_meta;
        self.live_tree_sha256 = prev_snap.live_tree_sha256;
        self.live_beat_id = prev_snap.live_beat_id.clone();
        self.refs
            .insert(MAIN_REF.to_string(), prev_snap.live_beat_id.clone());
        self.rev = prev_rev;
        Some(prev_snap.live_beat_id)
    }

    /// True if `beat_id` is a legitimate checkpoint on `main`'s undo history stack (not an
    /// off-stack Take beat).
    pub fn undo_stack_contains(&self, beat_id: &str) -> bool {
        self.undo_stack.iter().any(|id| id == beat_id)
    }

    pub fn undo_with_changes(&mut self) -> Option<(String, usize, Vec<String>)> {
        if !self.can_undo() {
            return None;
        }
        self.undo_cursor -= 1;
        let target_id = self.undo_stack[self.undo_cursor].clone();
        let changed = self.switch_live_to_existing_beat(&target_id)?;
        Some((target_id, self.undo_cursor, changed))
    }

    /// Standard Redo on `Committed` — NEVER deletes beats from `self.beats`!
    pub fn redo(&mut self) -> Option<String> {
        self.redo_with_changes().map(|(id, _, _)| id)
    }

    pub fn redo_with_changes(&mut self) -> Option<(String, usize, Vec<String>)> {
        if !self.can_redo() {
            return None;
        }
        self.undo_cursor += 1;
        let target_id = self.undo_stack[self.undo_cursor].clone();
        let changed = self.switch_live_to_existing_beat(&target_id)?;
        Some((target_id, self.undo_cursor, changed))
    }

    /// Jump live `"main"` to an arbitrary beat ID or undo-stack cursor without truncating history.
    pub fn restore_to_beat_or_cursor(
        &mut self,
        beat_id: Option<&str>,
        cursor: Option<usize>,
    ) -> Option<(String, usize, Vec<String>)> {
        let target_id = if let Some(id) = beat_id.filter(|s| !s.is_empty()) {
            if self.get_beat(id).is_none() {
                return None;
            }
            id.to_string()
        } else if let Some(c) = cursor {
            self.undo_stack.get(c)?.clone()
        } else {
            return None;
        };
        let changed = self.switch_live_to_existing_beat(&target_id)?;
        if let Some(pos) = self.undo_stack.iter().position(|id| id == &target_id) {
            self.undo_cursor = pos;
        } else {
            self.undo_stack.push(target_id.clone());
            self.undo_cursor = self.undo_stack.len().saturating_sub(1);
        }
        Some((target_id, self.undo_cursor, changed))
    }

    pub(super) fn switch_live_to_existing_beat(&mut self, beat_id: &str) -> Option<Vec<String>> {
        let beat = self.get_beat(beat_id)?.clone();
        let tree = self.trees.get(&beat.tree_sha256)?.clone();
        let mut next_docs = tree.docs.clone();
        // P1.9: Artistic Undo/Redo/Restore strictly preserves `RetentionPolicy::ImmutableSource`
        // docs even when the target tree contains an older versioned document at the same path!
        for (path, doc) in &self.live_docs {
            if doc.retention == RetentionPolicy::ImmutableSource {
                next_docs.insert(path.clone(), doc.clone());
            }
        }
        let mut changed = BTreeSet::new();
        for (k, v) in &self.live_docs {
            if next_docs.get(k) != Some(v) {
                changed.insert(k.clone());
            }
        }
        for k in next_docs.keys() {
            if !self.live_docs.contains_key(k) {
                changed.insert(k.clone());
            }
        }
        self.live_docs = next_docs;
        self.live_meta = tree.meta.clone();
        self.live_beat_id = beat.id.clone();
        // If immutable sources were preserved onto live_docs, store exact live tree snapshot
        let live_snap = Arc::new(TreeSnapshot {
            docs: self.live_docs.clone(),
            meta: self.live_meta.clone(),
        });
        let live_sha = live_snap.compute_hash();
        self.trees.insert(live_sha.clone(), live_snap);
        self.live_tree_sha256 = live_sha;
        self.refs.insert(MAIN_REF.to_string(), beat.id);
        self.rev += 1;
        self.last_coalesce_key = None;
        Some(changed.into_iter().collect())
    }

    pub fn bookmark_beat(&mut self, beat_id: &str, bookmarked: bool, note: Option<String>) -> bool {
        let Some(&idx) = self.beat_index.get(beat_id) else {
            return false;
        };
        if let Some(beat) = self.beats.get_mut(idx) {
            beat.bookmarked = bookmarked;
            beat.bookmark_note = note;
            return true;
        }
        false
    }

    pub fn add_beat_note(&mut self, beat_id: &str, note: BeatNote) -> bool {
        let Some(&idx) = self.beat_index.get(beat_id) else {
            return false;
        };
        if let Some(beat) = self.beats.get_mut(idx) {
            beat.notes.push(note);
            return true;
        }
        false
    }

    pub fn truncate_beat_notes(&mut self, beat_id: &str, len: usize) -> bool {
        let Some(&idx) = self.beat_index.get(beat_id) else {
            return false;
        };
        if let Some(beat) = self.beats.get_mut(idx) {
            beat.notes.truncate(len);
            return true;
        }
        false
    }

    pub fn attach_surface_snap(&mut self, beat_id: &str, png_bytes: &[u8], rects_json: Option<&[u8]>, mut snap: SurfaceSnap) -> bool {
        let (png_sha, _) = self.blobs.put(png_bytes);
        snap.png_sha256 = png_sha;
        if let Some(rects) = rects_json {
            let (rects_sha, _) = self.blobs.put(rects);
            snap.rects_sha256 = Some(rects_sha);
        }
        let Some(&idx) = self.beat_index.get(beat_id) else {
            return false;
        };
        if let Some(beat) = self.beats.get_mut(idx) {
            beat.surface_snaps.retain(|s| {
                !(s.target_id == snap.target_id
                    && s.canvas_path == snap.canvas_path
                    && s.component == snap.component
                    && s.width == snap.width
                    && s.height == snap.height
                    && s.color_scheme == snap.color_scheme)
            });
            beat.surface_snaps.push(snap);
            return true;
        }
        false
    }

    /// Deterministically replay `HistoryOp`s along the `parent_id` chain from root to `beat_id`.
    /// Proves that O(1) `tree_sha256` keyframes and the full op log stay 100% mathematically identical.
    pub fn replay_ops_to_beat(&self, beat_id: &str) -> Result<TreeSnapshot, String> {
        let mut chain = Vec::new();
        let mut cur_id = Some(beat_id.to_string());
        let mut guard = 0usize;
        while let Some(id) = cur_id {
            guard += 1;
            if guard > self.beats.len() + 2 {
                return Err("Cycle detected in HistoryBeat parent chain".to_string());
            }
            let beat = self
                .get_beat(&id)
                .ok_or_else(|| format!("Missing beat `{id}` in parent chain"))?;
            chain.push(beat);
            cur_id = beat.parent_id.clone();
        }
        chain.reverse();
        let root = chain
            .first()
            .ok_or_else(|| "Empty parent chain".to_string())?;
        let root_tree = self
            .trees
            .get(&root.tree_sha256)
            .ok_or_else(|| format!("Missing root tree `{}`", root.tree_sha256))?;
        let mut docs = root_tree.docs.clone();
        let mut meta = root_tree.meta.clone();

        for beat in chain.into_iter().skip(1) {
            for op in &beat.ops {
                match op {
                    HistoryOp::Add { path, after } | HistoryOp::Edit { path, after, .. } => {
                        docs.insert(path.clone(), after.clone());
                    }
                    HistoryOp::Move {
                        from, to, after, ..
                    } => {
                        docs.remove(from);
                        docs.insert(to.clone(), after.clone());
                    }
                    HistoryOp::Delete { path, .. } => {
                        docs.remove(path);
                    }
                }
            }
            meta = beat.meta_after.clone();
        }
        Ok(TreeSnapshot { docs, meta })
    }

    /// Trace a file's rename/move lineage from `from_beat_id` to `to_beat_id` using `HistoryOp::Move`.
    pub fn trace_path_lineage(
        &self,
        from_beat_id: &str,
        to_beat_id: &str,
        initial_path: &str,
    ) -> String {
        let Ok(mut cur_path) = normalize_doc_path(initial_path) else {
            return initial_path.to_string();
        };
        if from_beat_id == to_beat_id {
            return cur_path;
        }
        // Build ancestor path from root -> from and root -> to
        let anc_from = self.ancestor_chain(from_beat_id);
        let anc_to = self.ancestor_chain(to_beat_id);
        let mut lca_len = 0usize;
        while lca_len < anc_from.len()
            && lca_len < anc_to.len()
            && anc_from[lca_len] == anc_to[lca_len]
        {
            lca_len += 1;
        }
        // Walk backward from `from` to LCA (reversing Move ops)
        for id in anc_from[lca_len..].iter().rev() {
            if let Some(beat) = self.get_beat(id) {
                for op in beat.ops.iter().rev() {
                    if let HistoryOp::Move { from, to, .. } = op {
                        if *to == cur_path {
                            cur_path = from.clone();
                        }
                    }
                }
            }
        }
        // Walk forward from LCA to `to` (applying Move ops)
        for id in &anc_to[lca_len..] {
            if let Some(beat) = self.get_beat(id) {
                for op in &beat.ops {
                    if let HistoryOp::Move { from, to, .. } = op {
                        if *from == cur_path {
                            cur_path = to.clone();
                        }
                    }
                }
            }
        }
        cur_path
    }

    /// Return the full DAG ancestor set of `beat_id` (traversing BOTH `parent_id` and
    /// `merge_parents`) so Take beat counts and DAG reachability honor merge parents (P2.2).
    pub fn reachable_ancestors(&self, beat_id: &str) -> BTreeSet<String> {
        let mut visited: BTreeSet<String> = BTreeSet::new();
        let mut stack: Vec<String> = vec![beat_id.to_string()];
        while let Some(id) = stack.pop() {
            if !visited.insert(id.clone()) {
                continue;
            }
            if let Some(beat) = self.get_beat(&id) {
                if let Some(ref pid) = beat.parent_id {
                    if !visited.contains(pid) {
                        stack.push(pid.clone());
                    }
                }
                for mp in &beat.merge_parents {
                    if !visited.contains(mp) {
                        stack.push(mp.clone());
                    }
                }
            }
        }
        visited
    }

    fn ancestor_chain(&self, beat_id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(beat_id.to_string());
        let mut guard = 0usize;
        while let Some(id) = cur {
            guard += 1;
            if guard > self.beats.len() + 2 {
                break;
            }
            out.push(id.clone());
            cur = self.get_beat(&id).and_then(|b| b.parent_id.clone());
        }
        out.reverse();
        out
    }

    /// Prune oldest unprotected beats (NEVER deleting bookmarked, commented, Initial, ExternalJump,
    /// active Take refs, active Take fork-point LCAs, or Live HEAD beats) and run mark-and-sweep GC
    /// over `trees` and `blobs`. Re-links surviving beats to their nearest surviving ancestor.
    pub fn compact(&mut self, max_unprotected_beats: usize) -> CompactionReport {
        // M30 (`P2-12`): Single-pass O((V + E) * ceil(T/64)) reverse-topological bitset DAG
        // fork-point protection (eliminates quadratic O(T^2 * H) pairwise LCA intersections!).
        let mut unique_tips_set: BTreeSet<String> = self.refs.values().cloned().collect();
        let ref_tip_set: BTreeSet<String> = unique_tips_set.clone();
        unique_tips_set.insert(self.live_beat_id.clone());
        let unique_tips: Vec<String> = unique_tips_set.into_iter().collect();

        let mut lca_protected: BTreeSet<String> = BTreeSet::new();
        let num_beats = self.beats.len();
        let num_tips = unique_tips.len();
        if num_tips >= 2 && num_beats > 0 {
            let id_to_idx: HashMap<&str, usize> = self
                .beats
                .iter()
                .enumerate()
                .map(|(idx, b)| (b.id.as_str(), idx))
                .collect();
            let mut parents_of: Vec<Vec<usize>> = vec![Vec::new(); num_beats];
            let mut children_of: Vec<Vec<usize>> = vec![Vec::new(); num_beats];
            let mut out_degree: Vec<usize> = vec![0; num_beats];
            for (u, b) in self.beats.iter().enumerate() {
                // M31 (`P2-01`): O(1) parent deduplication via HashSet instead of O(k^2) `Vec::contains`.
                let mut seen_parents: std::collections::HashSet<usize> =
                    std::collections::HashSet::new();
                if let Some(ref pid) = b.parent_id {
                    if let Some(&p) = id_to_idx.get(pid.as_str()) {
                        if p != u && seen_parents.insert(p) {
                            parents_of[u].push(p);
                            children_of[p].push(u);
                            out_degree[p] += 1;
                        }
                    }
                }
                for mp in &b.merge_parents {
                    if let Some(&p) = id_to_idx.get(mp.as_str()) {
                        if p != u && seen_parents.insert(p) {
                            parents_of[u].push(p);
                            children_of[p].push(u);
                            out_degree[p] += 1;
                        }
                    }
                }
            }
            // Kahn reverse-topological order (children before parents).
            let mut rev_topo: Vec<usize> = Vec::with_capacity(num_beats);
            let mut queue: std::collections::VecDeque<usize> = (0..num_beats)
                .filter(|&i| out_degree[i] == 0)
                .collect();
            while let Some(u) = queue.pop_front() {
                rev_topo.push(u);
                for &p in &parents_of[u] {
                    out_degree[p] = out_degree[p].saturating_sub(1);
                    if out_degree[p] == 0 {
                        queue.push_back(p);
                    }
                }
            }
            if rev_topo.len() < num_beats {
                // Defensive fallback if any loaded journal contained a cycle: append remaining indices.
                let seen: std::collections::HashSet<usize> = rev_topo.iter().copied().collect();
                for i in (0..num_beats).rev() {
                    if !seen.contains(&i) {
                        rev_topo.push(i);
                    }
                }
            }

            let words = (num_tips + 63) / 64;
            let mut reach: Vec<u64> = vec![0u64; num_beats * words];
            for (t_idx, tip_id) in unique_tips.iter().enumerate() {
                if let Some(&u) = id_to_idx.get(tip_id.as_str()) {
                    reach[u * words + (t_idx / 64)] |= 1u64 << (t_idx % 64);
                }
            }
            for &u in &rev_topo {
                let u_off = u * words;
                let mut tip_count = 0u32;
                for w in 0..words {
                    tip_count += reach[u_off + w].count_ones();
                }
                if tip_count == 0 {
                    continue;
                }
                for &p in &parents_of[u] {
                    let p_off = p * words;
                    for w in 0..words {
                        reach[p_off + w] |= reach[u_off + w];
                    }
                }
                if tip_count >= 2 {
                    // Soundness theorem: every true pairwise LCA `u` of any two tips `(a, b)`
                    // reaches >= 2 tips AND NO single child `c` of `u` has `reach[c] == reach[u]`.
                    let covered_by_single_child = children_of[u].iter().any(|&c| {
                        let c_off = c * words;
                        (0..words).all(|w| reach[c_off + w] == reach[u_off + w])
                    });
                    if !covered_by_single_child {
                        lca_protected.insert(self.beats[u].id.clone());
                    }
                }
            }
        }
        let protected_ids: BTreeSet<String> = self
            .beats
            .iter()
            .filter(|b| {
                b.is_protected()
                    || b.id == self.live_beat_id
                    || ref_tip_set.contains(&b.id)
                    || lca_protected.contains(&b.id)
            })
            .map(|b| b.id.clone())
            .collect();

        struct PreCompactNode {
            parent_id: Option<String>,
            merge_parents: Vec<String>,
            compacted_parent_hops: usize,
            compacted_ancestors: BTreeSet<String>,
            private_compacted_parent_hops: usize,
            private_compacted_ancestors: BTreeSet<String>,
            private_compacted_owner: Option<String>,
            visibility: BeatVisibility,
            parent_disclosure: EdgeDisclosure,
            merge_parent_disclosures: BTreeMap<String, EdgeDisclosure>,
            ops: Vec<HistoryOp>,
            is_meta_sync: bool,
            authored_before: ProjectMetaState,
            authored_after: ProjectMetaState,
        }
        let pre_nodes: HashMap<String, PreCompactNode> = self
            .beats
            .iter()
            .map(|b| {
                (
                    b.id.clone(),
                    PreCompactNode {
                        parent_id: b.parent_id.clone(),
                        merge_parents: b.merge_parents.clone(),
                        compacted_parent_hops: b.compacted_parent_hops,
                        compacted_ancestors: b.compacted_ancestors.clone(),
                        private_compacted_parent_hops: b.private_compacted_parent_hops,
                        private_compacted_ancestors: b.private_compacted_ancestors.clone(),
                        private_compacted_owner: b.private_compacted_owner.clone(),
                        visibility: b.visibility.clone(),
                        parent_disclosure: b.parent_disclosure.clone(),
                        merge_parent_disclosures: b.merge_parent_disclosures.clone(),
                        ops: b.ops.clone(),
                        is_meta_sync: b.is_meta_sync,
                        authored_before: b
                            .authored_meta_before
                            .clone()
                            .unwrap_or_else(|| b.meta_before.clone()),
                        authored_after: b
                            .authored_meta
                            .clone()
                            .unwrap_or_else(|| b.meta_after.clone()),
                    },
                )
            })
            .collect();

        let unprotected_indices: Vec<usize> = self
            .beats
            .iter()
            .enumerate()
            .filter(|(_, b)| !protected_ids.contains(&b.id))
            .map(|(i, _)| i)
            .collect();

        let to_drop = unprotected_indices
            .len()
            .saturating_sub(max_unprotected_beats);
        let drop_set: BTreeSet<usize> = unprotected_indices.into_iter().take(to_drop).collect();

        let prev_beats = self.beats.len();
        let prev_trees = self.trees.len();
        let prev_blobs = self.blobs.len();

        let mut kept_beats = Vec::with_capacity(self.beats.len() - drop_set.len());
        let mut dropped_ids = BTreeSet::new();
        for (i, b) in self.beats.drain(..).enumerate() {
            if drop_set.contains(&i) {
                dropped_ids.insert(b.id);
            } else {
                kept_beats.push(b);
            }
        }
        // Re-link any surviving beat whose immediate parent (or `merge_parents`) was compacted
        // away to its NEAREST surviving ancestor along the original parent chain, AND recompute
        // exact net `HistoryOp` deltas against the newly linked parent tree so `replay_ops_to_beat`
        // stays 100% hash-identical to `tree_sha256` after compaction (P1-5)!
        let kept_id_set: BTreeSet<String> = kept_beats.iter().map(|b| b.id.clone()).collect();
        let kept_tree_shas: HashMap<String, String> = kept_beats
            .iter()
            .map(|b| (b.id.clone(), b.tree_sha256.clone()))
            .collect();
        let fallback_root_id = kept_beats.first().map(|r| r.id.clone());
        let max_hops = pre_nodes.len() + 2;
        let disclosure_for_beat_vis = |vis: &BeatVisibility| -> EdgeDisclosure {
            match vis {
                BeatVisibility::Public => EdgeDisclosure::PublicAncestry,
                BeatVisibility::ActorPrivate { owner }
                | BeatVisibility::SessionScoped { owner, .. } => EdgeDisclosure::PrivateProvenance {
                    owner: owner.clone(),
                },
                BeatVisibility::SystemHidden => EdgeDisclosure::SystemHiddenProvenance,
            }
        };
        // Walk the primary `parent_id` chain from `start_id` to the nearest surviving ancestor,
        // returning `(surviving_ancestor, most_restrictive_disclosure)` so relinked `parent_id`
        // inherits the strictest edge/beat disclosure along the collapsed spine (Gate C1).
        let resolve_primary_ancestor =
            |start_id: &str,
             exclude_id: &str,
             initial_disc: &EdgeDisclosure|
             -> (Option<String>, EdgeDisclosure) {
                let mut cur = Some(start_id.to_string());
                let mut hops = 0usize;
                let mut acc_disc = initial_disc.clone();
                while let Some(anc) = cur {
                    hops += 1;
                    if hops > max_hops {
                        break;
                    }
                    if kept_id_set.contains(&anc) && anc != exclude_id {
                        return (Some(anc), acc_disc);
                    }
                    if let Some(node) = pre_nodes.get(&anc) {
                        acc_disc = EdgeDisclosure::most_restrictive(
                            &acc_disc,
                            &disclosure_for_beat_vis(&node.visibility),
                        );
                        acc_disc =
                            EdgeDisclosure::most_restrictive(&acc_disc, &node.parent_disclosure);
                        cur = node.parent_id.clone();
                    } else {
                        break;
                    }
                }
                (None, acc_disc)
            };
        // Phase 2 Compaction Disclosure Split (Gate C1):
        // Separates dropped PUBLIC vs PRIVATE ancestors strictly so private beat IDs and hop
        // counts NEVER leak into public `compacted_ancestors` / `compacted_parent_hops`, and
        // computes the most restrictive `EdgeDisclosure` for every relinked boundary ancestor!
        struct AbsorbedSubgraph {
            boundary: Vec<(String, EdgeDisclosure)>,
            public_ids: BTreeSet<String>,
            public_legacy_extra: usize,
            private_ids: BTreeSet<String>,
            private_legacy_extra: usize,
            private_owner: Option<String>,
        }
        let absorb_dropped_subgraph =
            |roots: &[(String, EdgeDisclosure)], exclude_id: &str| -> AbsorbedSubgraph {
                let mut visited_dropped: BTreeSet<String> = BTreeSet::new();
                let mut public_ids: BTreeSet<String> = BTreeSet::new();
                let mut private_ids: BTreeSet<String> = BTreeSet::new();
                let mut boundary_map: BTreeMap<String, EdgeDisclosure> = BTreeMap::new();
                let mut boundary_order: Vec<String> = Vec::new();
                let mut stack: Vec<(String, EdgeDisclosure)> = roots.to_vec();
                let mut public_legacy_extra = 0usize;
                let mut private_legacy_extra = 0usize;
                let mut private_owner: Option<String> = None;
                while let Some((id, path_disc)) = stack.pop() {
                    if id == exclude_id {
                        continue;
                    }
                    if kept_id_set.contains(&id) {
                        if let Some(existing) = boundary_map.get_mut(&id) {
                            *existing = EdgeDisclosure::most_restrictive(existing, &path_disc);
                        } else {
                            boundary_map.insert(id.clone(), path_disc);
                            boundary_order.push(id);
                        }
                        continue;
                    }
                    if !visited_dropped.insert(id.clone()) {
                        continue;
                    }
                    if let Some(node) = pre_nodes.get(&id) {
                        let node_disc = EdgeDisclosure::most_restrictive(
                            &path_disc,
                            &disclosure_for_beat_vis(&node.visibility),
                        );
                        if node_disc.is_public() {
                            public_ids.insert(id.clone());
                            if !node.compacted_ancestors.is_empty() {
                                public_ids.extend(node.compacted_ancestors.iter().cloned());
                                public_legacy_extra = public_legacy_extra.saturating_add(
                                    node.compacted_parent_hops
                                        .saturating_sub(node.compacted_ancestors.len()),
                                );
                            } else {
                                public_legacy_extra = public_legacy_extra
                                    .saturating_add(node.compacted_parent_hops);
                            }
                        } else {
                            if private_owner.is_none() {
                                if let EdgeDisclosure::PrivateProvenance { ref owner } = node_disc {
                                    private_owner = Some(owner.clone());
                                }
                            }
                            private_ids.insert(id.clone());
                            if !node.compacted_ancestors.is_empty() {
                                private_ids.extend(node.compacted_ancestors.iter().cloned());
                                private_legacy_extra = private_legacy_extra.saturating_add(
                                    node.compacted_parent_hops
                                        .saturating_sub(node.compacted_ancestors.len()),
                                );
                            } else {
                                private_legacy_extra = private_legacy_extra
                                    .saturating_add(node.compacted_parent_hops);
                            }
                        }
                        // Always absorb any existing private_compacted_* strictly into private bucket.
                        if !node.private_compacted_ancestors.is_empty() {
                            private_ids.extend(node.private_compacted_ancestors.iter().cloned());
                            private_legacy_extra = private_legacy_extra.saturating_add(
                                node.private_compacted_parent_hops
                                    .saturating_sub(node.private_compacted_ancestors.len()),
                            );
                        } else if node.private_compacted_parent_hops > 0 {
                            private_legacy_extra = private_legacy_extra
                                .saturating_add(node.private_compacted_parent_hops);
                        }
                        if private_owner.is_none() {
                            private_owner = node.private_compacted_owner.clone();
                        }

                        if let Some(ref p) = node.parent_id {
                            let next_disc = EdgeDisclosure::most_restrictive(
                                &node_disc,
                                &node.parent_disclosure,
                            );
                            stack.push((p.clone(), next_disc));
                        }
                        for mp in &node.merge_parents {
                            let mp_disc = node
                                .merge_parent_disclosures
                                .get(mp)
                                .cloned()
                                .unwrap_or(EdgeDisclosure::PublicAncestry);
                            let next_disc = EdgeDisclosure::most_restrictive(&node_disc, &mp_disc);
                            stack.push((mp.clone(), next_disc));
                        }
                    }
                }
                let boundary = boundary_order
                    .into_iter()
                    .filter_map(|id| boundary_map.remove(&id).map(|d| (id, d)))
                    .collect();
                AbsorbedSubgraph {
                    boundary,
                    public_ids,
                    public_legacy_extra,
                    private_ids,
                    private_legacy_extra,
                    private_owner,
                }
            };
        for b in &mut kept_beats {
            let mut dropped_edge_roots: Vec<(String, EdgeDisclosure)> = Vec::new();
            let mut surviving_merge_parents: Vec<String> = Vec::new();
            let mut surviving_merge_disclosures: BTreeMap<String, EdgeDisclosure> = BTreeMap::new();
            let parent_dropped = b
                .parent_id
                .as_ref()
                .is_some_and(|pid| !kept_id_set.contains(pid));
            if parent_dropped {
                if let Some(pid) = b.parent_id.clone() {
                    let initial_parent_disc = b.parent_disclosure.clone();
                    dropped_edge_roots.push((pid.clone(), initial_parent_disc.clone()));
                    let (resolved_anc, relinked_disc) =
                        resolve_primary_ancestor(&pid, &b.id, &initial_parent_disc);
                    let new_parent = resolved_anc
                        .or_else(|| fallback_root_id.clone().filter(|r| r != &b.id));
                    b.parent_id = new_parent.clone();
                    b.parent_disclosure = relinked_disc;
                    // Recompute exact minimal `HistoryOp` delta `new_parent -> b`, preserving
                    // composed `HistoryOp::Move` chains across collapsed intermediate beats so
                    // `trace_path_lineage` AND `replay_ops_to_beat` both remain 100% intact (`P1-15`)!
                    if let (Some(parent_tree), Some(child_tree)) = (
                        new_parent
                            .as_deref()
                            .and_then(|id| kept_tree_shas.get(id))
                            .and_then(|sha| self.trees.get(sha)),
                        self.trees.get(&b.tree_sha256),
                    ) {
                        // Collect collapsed primary chain from `pid` back to `new_parent` (chronological order).
                        let mut collapsed_chain: Vec<String> = Vec::new();
                        let mut cur_id = Some(pid.clone());
                        let mut hops = 0usize;
                        while let Some(cid) = cur_id {
                            hops += 1;
                            if hops > max_hops || new_parent.as_deref() == Some(cid.as_str()) {
                                break;
                            }
                            collapsed_chain.push(cid.clone());
                            cur_id = pre_nodes.get(&cid).and_then(|n| n.parent_id.clone());
                        }
                        collapsed_chain.reverse();

                        // M32 (`P1-11`): Compose Move provenance using `Option<String>` where:
                        // - `Some(Some(orig))`: descended from original path `orig` in `parent_tree`
                        // - `Some(None)`: explicitly created/recreated via `Add` (NO original lineage!)
                        // - `None` (absent): untouched original path (`Some(path)` iff in `parent_tree`)
                        // This guarantees newly created files moved later NEVER steal original lineage!
                        let mut origin_of: HashMap<String, Option<String>> = HashMap::new();
                        let apply_ops_lineage =
                            |ops: &[HistoryOp],
                             origin_of: &mut HashMap<String, Option<String>>| {
                                for op in ops {
                                    match op {
                                        HistoryOp::Move { from, to, .. } => {
                                            let orig = match origin_of.remove(from) {
                                                Some(tracked) => tracked,
                                                None => parent_tree
                                                    .docs
                                                    .contains_key(from)
                                                    .then(|| from.clone()),
                                            };
                                            // Moving away from `from` vacates it; mark explicitly so
                                            // any later non-Add reference doesn't re-infer parent!
                                            origin_of.insert(from.clone(), None);
                                            origin_of.insert(to.clone(), orig);
                                        }
                                        HistoryOp::Delete { path, .. }
                                        | HistoryOp::Add { path, .. } => {
                                            origin_of.insert(path.clone(), None);
                                        }
                                        HistoryOp::Edit { .. } => {}
                                    }
                                }
                            };
                        for cid in &collapsed_chain {
                            if let Some(node) = pre_nodes.get(cid) {
                                apply_ops_lineage(&node.ops, &mut origin_of);
                            }
                        }
                        apply_ops_lineage(&b.ops, &mut origin_of);

                        // M33 (`P2-03`): Record parent paths that were explicitly deleted/recreated
                        // (`origin_of[path] == Some(None)`) BEFORE consuming `origin_of`, so
                        // multi-pass compaction preserves explicit `Delete`+`Add` recreation
                        // boundaries even when recreated bytes match the original!
                        let recreated_parent_paths: std::collections::HashSet<String> = origin_of
                            .iter()
                            .filter_map(|(path, maybe_orig)| {
                                (maybe_orig.is_none()
                                    && parent_tree.docs.contains_key(path)
                                    && child_tree.docs.contains_key(path))
                                .then(|| path.clone())
                            })
                            .collect();

                        // M31/M32/M33 (`P1-06`, `P1-11`, `P2-02`): Schedule the verified 1-to-1 Move
                        // bijection deterministically (`O(M log M)` deterministic sort + `O(M)`
                        // hash-indexed ready-queue emission and cycle breaking).
                        let mut recomputed: Vec<HistoryOp> = Vec::new();
                        let mut moved_from: std::collections::HashSet<String> =
                            std::collections::HashSet::new();
                        let mut moved_to: std::collections::HashSet<String> =
                            std::collections::HashSet::new();
                        let mut remaining_moves: HashMap<
                            String,
                            (String, crate::workspace_store::DocRef, crate::workspace_store::DocRef),
                        > = HashMap::new();
                        let mut move_order: Vec<String> = Vec::new();
                        let mut source_for_dest: HashMap<String, String> = HashMap::new();
                        let mut sorted_moves: Vec<(String, String)> = origin_of
                            .into_iter()
                            .filter_map(|(dest, maybe_orig)| maybe_orig.map(|orig| (dest, orig)))
                            .collect();
                        sorted_moves.sort();
                        for (dest, orig) in sorted_moves {
                            if dest == orig
                                || moved_from.contains(&orig)
                                || moved_to.contains(&dest)
                            {
                                continue;
                            }
                            if let (Some(before), Some(after)) =
                                (parent_tree.docs.get(&orig), child_tree.docs.get(&dest))
                            {
                                moved_from.insert(orig.clone());
                                moved_to.insert(dest.clone());
                                source_for_dest.insert(dest.clone(), orig.clone());
                                move_order.push(orig.clone());
                                remaining_moves
                                    .insert(orig, (dest, before.clone(), after.clone()));
                            }
                        }
                        let mut ready_queue: std::collections::VecDeque<String> = move_order
                            .iter()
                            .filter(|orig| {
                                remaining_moves
                                    .get(*orig)
                                    .is_some_and(|(dest, _, _)| !remaining_moves.contains_key(dest))
                            })
                            .cloned()
                            .collect();
                        let mut order_cursor: usize = 0;
                        let mut swap_counter: u64 = 0;
                        while !remaining_moves.is_empty() {
                            let mut emitted_orig = None;
                            while let Some(cand) = ready_queue.pop_front() {
                                if let Some((dest, _, _)) = remaining_moves.get(&cand) {
                                    if !remaining_moves.contains_key(dest) {
                                        emitted_orig = Some(cand);
                                        break;
                                    }
                                }
                            }
                            if let Some(orig) = emitted_orig {
                                let (dest, before, after) = remaining_moves.remove(&orig).unwrap();
                                source_for_dest.remove(&dest);
                                recomputed.push(HistoryOp::Move {
                                    from: orig.clone(),
                                    to: dest,
                                    before,
                                    after,
                                });
                                // Vacating `orig` immediately unblocks whichever move targets `orig`!
                                if let Some(pred_orig) = source_for_dest.get(&orig).cloned() {
                                    if remaining_moves.contains_key(&pred_orig) {
                                        ready_queue.push_back(pred_orig);
                                    }
                                }
                            } else {
                                // Pure swap/cycle (`a<->b` or k-cycle): pick the next surviving
                                // deterministic source in `move_order` (amortized O(1)) and park it
                                // at a unique synthetic temp path to unblock its predecessor!
                                while order_cursor < move_order.len()
                                    && !remaining_moves.contains_key(&move_order[order_cursor])
                                {
                                    order_cursor += 1;
                                }
                                let start_orig = move_order
                                    .get(order_cursor)
                                    .cloned()
                                    .unwrap_or_else(|| remaining_moves.keys().next().unwrap().clone());
                                let (start_dest, before, after) =
                                    remaining_moves.remove(&start_orig).unwrap();
                                let tmp_path = loop {
                                    swap_counter += 1;
                                    let cand = format!(".dotwork-swap-tmp-{swap_counter}");
                                    if !parent_tree.docs.contains_key(&cand)
                                        && !child_tree.docs.contains_key(&cand)
                                        && !remaining_moves.contains_key(&cand)
                                    {
                                        break cand;
                                    }
                                };
                                recomputed.push(HistoryOp::Move {
                                    from: start_orig.clone(),
                                    to: tmp_path.clone(),
                                    before: before.clone(),
                                    after: before.clone(),
                                });
                                source_for_dest.insert(start_dest.clone(), tmp_path.clone());
                                move_order.push(tmp_path.clone());
                                remaining_moves
                                    .insert(tmp_path.clone(), (start_dest, before, after));
                                if let Some(pred_orig) = source_for_dest.get(&start_orig).cloned() {
                                    if remaining_moves.contains_key(&pred_orig) {
                                        ready_queue.push_back(pred_orig);
                                    }
                                }
                            }
                        }
                        for (path, after) in &child_tree.docs {
                            if moved_to.contains(path) {
                                continue;
                            }
                            if moved_from.contains(path) {
                                // Source reuse (`a` moved away, then a brand-new `a` was created):
                                // `Move` already vacated `path`, so `Add` reproduces `child_tree`!
                                recomputed.push(HistoryOp::Add {
                                    path: path.clone(),
                                    after: after.clone(),
                                });
                                continue;
                            }
                            match parent_tree.docs.get(path) {
                                None => recomputed.push(HistoryOp::Add {
                                    path: path.clone(),
                                    after: after.clone(),
                                }),
                                Some(before) if recreated_parent_paths.contains(path) => {
                                    // M33 (`P2-03`): Preserve explicit Delete/Add boundary across
                                    // multi-pass compaction so moving the recreated file later
                                    // NEVER re-infers original parent lineage!
                                    recomputed.push(HistoryOp::Delete {
                                        path: path.clone(),
                                        before: before.clone(),
                                    });
                                    recomputed.push(HistoryOp::Add {
                                        path: path.clone(),
                                        after: after.clone(),
                                    });
                                }
                                Some(before) if before != after => {
                                    recomputed.push(HistoryOp::Edit {
                                        path: path.clone(),
                                        before: before.clone(),
                                        after: after.clone(),
                                    });
                                }
                                Some(_) => {}
                            }
                        }
                        for (path, before) in &parent_tree.docs {
                            if moved_from.contains(path) {
                                continue;
                            }
                            if !child_tree.docs.contains_key(path) {
                                recomputed.push(HistoryOp::Delete {
                                    path: path.clone(),
                                    before: before.clone(),
                                });
                            }
                        }
                        // Clean-break (`P0-01`): Compose the authored metadata transitions of all
                        // dropped intermediate primary-parent beats BEFORE `b`'s authored transition
                        // so compaction never loses an authored `M1 -> M2` or `M1 -> M0` preimage!
                        let mut dropped_chain: Vec<&PreCompactNode> = Vec::new();
                        {
                            let mut seen = BTreeSet::new();
                            let stop_id = new_parent.as_deref().unwrap_or("");
                            let mut cur = pid.as_str();
                            while cur != stop_id && seen.insert(cur) {
                                let Some(db) = pre_nodes.get(cur) else {
                                    break;
                                };
                                dropped_chain.push(db);
                                match db.parent_id.as_deref() {
                                    Some(p) => cur = p,
                                    None => break,
                                }
                            }
                        }
                        if !dropped_chain.is_empty() {
                            let mut cb = b
                                .authored_meta_before
                                .clone()
                                .unwrap_or_else(|| b.meta_before.clone());
                            let mut ca = b
                                .authored_meta
                                .clone()
                                .unwrap_or_else(|| b.meta_after.clone());
                            if b.is_meta_sync {
                                cb = ca.clone();
                            }
                            for db in dropped_chain {
                                if db.is_meta_sync {
                                    continue;
                                }
                                let xb = &db.authored_before;
                                let xa = &db.authored_after;
                                if xb != xa {
                                    let next_cb =
                                        super::compose::project_authored_meta_delta(&cb, xa, xb);
                                    let mid =
                                        super::compose::project_authored_meta_delta(&cb, xb, xa);
                                    let next_ca =
                                        super::compose::project_authored_meta_delta(&mid, &cb, &ca);
                                    cb = next_cb;
                                    ca = next_ca;
                                    b.is_meta_sync = false;
                                }
                            }
                            b.authored_meta_before = Some(cb);
                            b.authored_meta = Some(ca);
                        }
                        b.ops = recomputed;
                        b.meta_before = parent_tree.meta.clone();
                    }
                }
            }
            for mp in &b.merge_parents {
                let mp_disc = b.merge_disclosure_for(mp);
                if kept_id_set.contains(mp) && mp != &b.id {
                    if b.parent_id.as_deref() != Some(mp.as_str())
                        && !surviving_merge_parents.contains(mp)
                    {
                        surviving_merge_parents.push(mp.clone());
                        if !mp_disc.is_public() {
                            surviving_merge_disclosures.insert(mp.clone(), mp_disc);
                        }
                    }
                } else if mp != &b.id {
                    dropped_edge_roots.push((mp.clone(), mp_disc));
                }
            }
            if !dropped_edge_roots.is_empty() {
                const MAX_COMPACTED_ANCESTOR_IDS: usize = 4096;
                let absorbed = absorb_dropped_subgraph(&dropped_edge_roots, &b.id);

                // Public compacted ancestors
                let prev_pub_legacy = b
                    .compacted_parent_hops
                    .saturating_sub(b.compacted_ancestors.len());
                let mut pub_overflow = 0usize;
                for cid in absorbed.public_ids {
                    if b.compacted_ancestors.contains(&cid) {
                        continue;
                    }
                    if b.compacted_ancestors.len() < MAX_COMPACTED_ANCESTOR_IDS {
                        b.compacted_ancestors.insert(cid);
                    } else {
                        pub_overflow = pub_overflow.saturating_add(1);
                    }
                }
                b.compacted_parent_hops = b
                    .compacted_ancestors
                    .len()
                    .saturating_add(prev_pub_legacy)
                    .saturating_add(absorbed.public_legacy_extra)
                    .saturating_add(pub_overflow);

                // Private compacted ancestors (strictly separate from public fields!)
                if !absorbed.private_ids.is_empty() || absorbed.private_legacy_extra > 0 {
                    let prev_priv_legacy = b
                        .private_compacted_parent_hops
                        .saturating_sub(b.private_compacted_ancestors.len());
                    let mut priv_overflow = 0usize;
                    for cid in absorbed.private_ids {
                        if b.private_compacted_ancestors.contains(&cid) {
                            continue;
                        }
                        if b.private_compacted_ancestors.len() < MAX_COMPACTED_ANCESTOR_IDS {
                            b.private_compacted_ancestors.insert(cid);
                        } else {
                            priv_overflow = priv_overflow.saturating_add(1);
                        }
                    }
                    b.private_compacted_parent_hops = b
                        .private_compacted_ancestors
                        .len()
                        .saturating_add(prev_priv_legacy)
                        .saturating_add(absorbed.private_legacy_extra)
                        .saturating_add(priv_overflow);
                    if b.private_compacted_owner.is_none() {
                        b.private_compacted_owner = absorbed.private_owner;
                    }
                }

                for (anc, anc_disc) in absorbed.boundary {
                    if b.parent_id.as_deref() == Some(anc.as_str()) {
                        b.parent_disclosure =
                            EdgeDisclosure::most_restrictive(&b.parent_disclosure, &anc_disc);
                    } else if !surviving_merge_parents.contains(&anc) {
                        surviving_merge_parents.push(anc.clone());
                        if !anc_disc.is_public() {
                            surviving_merge_disclosures.insert(anc, anc_disc);
                        }
                    } else if let Some(existing) = surviving_merge_disclosures.get_mut(&anc) {
                        *existing = EdgeDisclosure::most_restrictive(existing, &anc_disc);
                    } else if !anc_disc.is_public() {
                        surviving_merge_disclosures.insert(anc, anc_disc);
                    }
                }
            }
            b.merge_parents = surviving_merge_parents;
            b.merge_parent_disclosures = surviving_merge_disclosures;
        }
        self.beats = kept_beats;
        self.beat_index.clear();
        for (i, b) in self.beats.iter().enumerate() {
            self.beat_index.insert(b.id.clone(), i);
        }
        // M28/M29 (`P1-14`, `P2-05`): Preserve pre-compaction undo/redo semantics for off-stack
        // (`record_history = false`) live beats! If `pre_cursor_beat_id` was pruned, walk
        // `pre_nodes` backward to its nearest surviving predecessor on `self.undo_stack` (or the
        // last surviving stack entry at or before the pre-compaction cursor index) instead of
        // jumping to `self.undo_stack.len() - 1` and dropping surviving redo entries!
        let live_was_on_undo_stack = self.undo_stack.iter().any(|id| id == &self.live_beat_id);
        let pre_cursor_idx = self.undo_cursor.min(self.undo_stack.len().saturating_sub(1));
        let pre_cursor_beat_id = self.undo_stack.get(pre_cursor_idx).cloned();
        let surviving_before_cursor: usize = self
            .undo_stack
            .iter()
            .take(pre_cursor_idx + 1)
            .filter(|id| kept_id_set.contains(*id))
            .count();
        self.undo_stack.retain(|id| kept_id_set.contains(id));
        if live_was_on_undo_stack {
            if let Some(pos) = self.undo_stack.iter().position(|id| id == &self.live_beat_id) {
                self.undo_cursor = pos;
            } else {
                self.undo_stack.push(self.live_beat_id.clone());
                self.undo_cursor = self.undo_stack.len().saturating_sub(1);
            }
        } else if let Some(prev_cursor_id) = pre_cursor_beat_id {
            if let Some(pos) = self.undo_stack.iter().position(|id| id == &prev_cursor_id) {
                self.undo_cursor = pos;
            } else {
                // Walk `pre_nodes` parent chain to nearest surviving predecessor on `undo_stack`.
                let mut cur = pre_nodes
                    .get(&prev_cursor_id)
                    .and_then(|n| n.parent_id.clone());
                let mut visited = BTreeSet::new();
                let mut found_pos = None;
                while let Some(anc) = cur {
                    if !visited.insert(anc.clone()) {
                        break;
                    }
                    if let Some(pos) = self.undo_stack.iter().position(|id| id == &anc) {
                        found_pos = Some(pos);
                        break;
                    }
                    cur = pre_nodes.get(&anc).and_then(|n| n.parent_id.clone());
                }
                self.undo_cursor = found_pos
                    .unwrap_or_else(|| surviving_before_cursor.saturating_sub(1))
                    .min(self.undo_stack.len().saturating_sub(1));
            }
        } else {
            self.undo_cursor = surviving_before_cursor
                .saturating_sub(1)
                .min(self.undo_stack.len().saturating_sub(1));
        }

        // Mark-and-sweep live `trees` & `blobs` using the canonical hierarchical reachability
        // closure (walks live_tree, all beat trees, DesignMembership::Explicit asset & slot blobs,
        // and beat.surface_snaps — Gate A6!).
        let mut live_tree_hashes = BTreeSet::new();
        live_tree_hashes.insert(self.live_tree_sha256.clone());
        for b in &self.beats {
            live_tree_hashes.insert(b.tree_sha256.clone());
        }
        self.trees.retain(|k, _| live_tree_hashes.contains(k));
        let mut live_blob_hashes = BTreeSet::new();
        for doc in self.live_docs.values() {
            live_blob_hashes.insert(doc.sha256.clone());
        }
        self.live_meta
            .design_membership
            .collect_blob_hashes(&mut live_blob_hashes);
        self.collect_reachable_blobs(&mut live_blob_hashes);
        self.blobs.retain(|k| live_blob_hashes.contains(k));

        CompactionReport {
            beats_removed: prev_beats.saturating_sub(self.beats.len()),
            trees_removed: prev_trees.saturating_sub(self.trees.len()),
            blobs_removed: prev_blobs.saturating_sub(self.blobs.len()),
            beats_remaining: self.beats.len(),
        }
    }

    /// Returns `true` ONLY when `beat_id` is unprotected, not pointed to by any non-`main` ref,
    /// and not referenced as a `parent_id` or `merge_parents` target by any beat (`P1-6`).
    fn can_mutate_beat_in_place(&self, beat_id: &str) -> bool {
        let Some(beat) = self.get_beat(beat_id) else {
            return false;
        };
        if beat.is_protected() {
            return false;
        }
        if self
            .refs
            .iter()
            .any(|(r, bid)| r != MAIN_REF && bid == beat_id)
        {
            return false;
        }
        !self.beats.iter().any(|b| {
            b.parent_id.as_deref() == Some(beat_id)
                || b.merge_parents.iter().any(|mp| mp == beat_id)
        })
    }

    /// Compute exact `HistoryOp` entries for `ImmutableSource` documents present in `live_docs`
    /// (carried forward across Undo/Restore) that were absent or different in `parent_beat_id`'s
    /// snapshot, so `replay_ops_to_beat` reproduces exact `tree_sha256` after Undo -> branch (`P1-5`).
    fn carried_forward_immutable_ops(
        &self,
        parent_beat_id: &str,
        already_changed: &BTreeSet<String>,
    ) -> Vec<HistoryOp> {
        let mut ops = Vec::new();
        let Some(parent_tree) = self
            .get_beat(parent_beat_id)
            .and_then(|b| self.trees.get(&b.tree_sha256))
        else {
            return ops;
        };
        for (path, doc_ref) in &self.live_docs {
            if doc_ref.retention == RetentionPolicy::ImmutableSource
                && !already_changed.contains(path)
            {
                match parent_tree.docs.get(path) {
                    None => ops.push(HistoryOp::Add {
                        path: path.clone(),
                        after: doc_ref.clone(),
                    }),
                    Some(b) if b != doc_ref => ops.push(HistoryOp::Edit {
                        path: path.clone(),
                        before: b.clone(),
                        after: doc_ref.clone(),
                    }),
                    Some(_) => {}
                }
            }
        }
        ops
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Phase 2: Visibility, Disclosure & 4-Level Hierarchical Reachability APIs
    // ─────────────────────────────────────────────────────────────────────────

    pub fn ref_visibility(&self, ref_name: &str) -> RefVisibility {
        if ref_name == MAIN_REF {
            return RefVisibility::Public;
        }
        if let Some(vis) = self.ref_visibilities.get(ref_name) {
            return vis.clone();
        }
        if ref_name.starts_with("explore/") {
            RefVisibility::SystemHidden
        } else {
            RefVisibility::Public
        }
    }

    pub fn set_ref_visibility(&mut self, ref_name: &str, visibility: RefVisibility) {
        if ref_name == MAIN_REF || visibility.is_public() {
            self.ref_visibilities.remove(ref_name);
        } else {
            self.ref_visibilities
                .insert(ref_name.to_string(), visibility);
        }
    }

    pub fn set_beat_visibility(&mut self, beat_id: &str, visibility: BeatVisibility) -> bool {
        let Some(&idx) = self.beat_index.get(beat_id) else {
            return false;
        };
        if let Some(b) = self.beats.get_mut(idx) {
            b.visibility = visibility;
            return true;
        }
        false
    }

    pub fn set_beat_parent_disclosure(
        &mut self,
        beat_id: &str,
        disclosure: EdgeDisclosure,
    ) -> bool {
        let Some(&idx) = self.beat_index.get(beat_id) else {
            return false;
        };
        if let Some(b) = self.beats.get_mut(idx) {
            b.parent_disclosure = disclosure;
            return true;
        }
        false
    }

    pub fn set_beat_merge_disclosure(
        &mut self,
        beat_id: &str,
        parent_id: &str,
        disclosure: EdgeDisclosure,
    ) -> bool {
        let Some(&idx) = self.beat_index.get(beat_id) else {
            return false;
        };
        if let Some(b) = self.beats.get_mut(idx) {
            if disclosure.is_public() {
                b.merge_parent_disclosures.remove(parent_id);
            } else {
                b.merge_parent_disclosures
                    .insert(parent_id.to_string(), disclosure);
            }
            return true;
        }
        false
    }

    /// Mutable access to copy graft metadata (`visibility`, `bookmarked`, `bookmark_note`, `notes`)
    /// onto a freshly grafted Take beat (Gate F1a).
    pub fn copy_beat_provenance_from(&mut self, target_beat_id: &str, source: &HistoryBeat) -> bool {
        let Some(&idx) = self.beat_index.get(target_beat_id) else {
            return false;
        };
        if let Some(b) = self.beats.get_mut(idx) {
            b.visibility = source.visibility.clone();
            b.bookmarked = source.bookmarked;
            b.bookmark_note = source.bookmark_note.clone();
            b.notes = source.notes.clone();
            return true;
        }
        false
    }

    /// Collect all beat IDs reachable from reader-authorized refs WITHOUT crossing any
    /// unauthorized `parent_disclosure` or `merge_parent_disclosures` edges!
    pub fn authorized_beat_ids(&self, reader: &ReaderContext) -> BTreeSet<String> {
        let mut allowed: BTreeSet<String> = BTreeSet::new();
        let mut stack: Vec<String> = Vec::new();
        for (ref_name, tip_id) in &self.refs {
            if reader.can_view_ref(&self.ref_visibility(ref_name)) {
                stack.push(tip_id.clone());
            }
        }
        while let Some(bid) = stack.pop() {
            if allowed.contains(&bid) {
                continue;
            }
            let Some(beat) = self.get_beat(&bid) else {
                continue;
            };
            if !reader.can_view_beat(&beat.visibility) {
                continue;
            }
            allowed.insert(bid);
            if let Some(ref pid) = beat.parent_id {
                if reader.can_traverse_edge(&beat.parent_disclosure) {
                    stack.push(pid.clone());
                }
            }
            for mp in &beat.merge_parents {
                if reader.can_traverse_edge(&beat.merge_disclosure_for(mp)) {
                    stack.push(mp.clone());
                }
            }
        }
        allowed
    }

    /// Return all reader-authorized beats projected with edge disclosure & before-state redaction.
    pub fn authorized_beats(&self, reader: &ReaderContext) -> Vec<HistoryBeat> {
        let allowed = self.authorized_beat_ids(reader);
        self.beats
            .iter()
            .filter(|b| allowed.contains(&b.id))
            .filter_map(|b| b.projected_for_reader(reader))
            .collect()
    }

    /// Level 3 (`GraphVisitor`): collect ALL reachable CAS blobs across `live_tree`, every
    /// retained beat (`tree` + `surface_snaps`), AND optional `PersistedDraftMeta`
    /// (`beat_host_disk_images` `PublishedBlob` + beat-keyed `companion_states`).
    pub fn collect_graph_reachable_blobs(
        &self,
        draft_meta: Option<&super::persist::PersistedDraftMeta>,
        out: &mut BTreeSet<String>,
    ) {
        if let Some(live_tree) = self.trees.get(&self.live_tree_sha256) {
            live_tree.collect_reachable_blobs(out);
        }
        for beat in &self.beats {
            let tree = self.trees.get(&beat.tree_sha256).map(|t| t.as_ref());
            beat.collect_beat_reachable_blobs(tree, out);
        }
        if let Some(meta) = draft_meta {
            meta.collect_reachable_blobs(out);
        }
    }
}

impl ReachableBlobs for GraphHistoryStore {
    fn collect_reachable_blobs(&self, out: &mut BTreeSet<String>) {
        self.collect_graph_reachable_blobs(None, out);
    }
}

impl AuthorizedReachability for GraphHistoryStore {
    fn collect_authorized_blobs(&self, reader: &ReaderContext, out: &mut BTreeSet<String>) {
        if let Some(live_tree) = self.trees.get(&self.live_tree_sha256) {
            live_tree.collect_reachable_blobs(out);
        }
        let allowed = self.authorized_beat_ids(reader);
        for beat in &self.beats {
            if !allowed.contains(&beat.id) {
                continue;
            }
            let tree = self.trees.get(&beat.tree_sha256).map(|t| t.as_ref());
            beat.collect_beat_reachable_blobs(tree, out);
        }
    }
}

/// Load a complete multi-file [`PcGraph`] anchored at `entry_rel` PLUS all other `.pc` files
/// in the workspace so cross-file blast-radius (`ImpactReport`) sees every caller!
pub fn load_workspace_pc_graph(view: &TreeView<'_>, entry_rel: &str) -> Result<PcGraph, String> {
    let mut cache = ParsedDocCache::new();
    let entry_norm = normalize_path(entry_rel);
    let mut graph = PcGraph::load_cached(&entry_norm, view, &mut cache)?;
    // Also load any sibling `.pc` files (e.g. pages importing `entry_rel`) so upstream blast-radius sees all callers
    for rel in view.list_pc_rel_paths() {
        let norm = normalize_path(&rel);
        if graph.documents.contains_key(&norm) {
            continue;
        }
        if let Ok(sub) = PcGraph::load_cached(&norm, view, &mut cache) {
            for (k, v) in sub.documents {
                graph.documents.entry(k).or_insert(v);
            }
            for (k, v) in sub.resolved_imports {
                graph.resolved_imports.entry(k).or_insert(v);
            }
        }
    }
    Ok(graph)
}
