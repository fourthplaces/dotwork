//! Unified, engine-blind Workspace Document Store for `dotwork-server`.
//!
//! Inspired directly by Paperclip's Studio Engine (virtual file overlay + delta history +
//! batched atomic transactions):
//! - **One path-addressed document table** holds every file in a project (`sources/*`, `pc/*`,
//!   `code/*`, `engines/*`, `shaders/*`, `assets/*`, `preview.png`).
//! - **Content-addressed SHA-256 `BlobStore`** deduplicates all text and binary payloads so
//!   hundreds of history steps never duplicate megabytes of media or `book.json` assets.
//! - **Atomic multi-file transactions** (`WorkspaceTransaction`) let humans, editors, AI agents,
//!   MCP tools, and engine synthesizers edit `.pc`, JS/TS, shaders, and assets in one step.
//! - **Delta History** records only the changed `DocRef`s per transaction, while keeping
//!   `RetentionPolicy::ImmutableSource` (`sources/*`) strictly preserved across artistic Undo/Redo.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::dotproj::{sha256_hex, PcEntrypoint};

/// Normalize a virtual workspace document path (e.g. `"code/behavior.ts"`, `"pc/theme.pc"`).
/// Canonicalizes repeated slashes and internal `.` segments (so `pc/./card.pc` == `pc/card.pc`),
/// and rejects `..`, backslashes, and NUL bytes.
pub fn normalize_doc_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(format!("Invalid workspace document path \"{raw}\"."));
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err(format!("Invalid workspace document path \"{raw}\"."));
    }
    Ok(parts.join("/"))
}

/// Infer a sensible MIME type from a document path extension.
pub fn guess_media_type(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".pc") {
        "text/x-paperclip".to_string()
    } else if lower.ends_with(".ts") || lower.ends_with(".tsx") {
        "text/typescript".to_string()
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") || lower.ends_with(".jsx") {
        "text/javascript".to_string()
    } else if lower.ends_with(".wgsl") || lower.ends_with(".glsl") || lower.ends_with(".metal") {
        "text/x-shader".to_string()
    } else if lower.ends_with(".json") || lower.ends_with(".jsonl") {
        "application/json".to_string()
    } else if lower.ends_with(".css") {
        "text/css".to_string()
    } else if lower.ends_with(".html") {
        "text/html".to_string()
    } else if lower.ends_with(".svg") {
        "image/svg+xml".to_string()
    } else if lower.ends_with(".png") {
        "image/png".to_string()
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg".to_string()
    } else if lower.ends_with(".webp") {
        "image/webp".to_string()
    } else if lower.ends_with(".md") || lower.ends_with(".txt") {
        "text/plain".to_string()
    } else {
        "application/octet-stream".to_string()
    }
}

/// Default retention policy inferred from a virtual path namespace.
pub fn default_retention_for_path(path: &str) -> RetentionPolicy {
    if path.starts_with("sources/") {
        RetentionPolicy::ImmutableSource
    } else if path.starts_with("derived/") {
        RetentionPolicy::Derived
    } else {
        RetentionPolicy::Versioned
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DocKind {
    Text,
    Blob,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RetentionPolicy {
    /// Tracked in atomic delta undo/redo history (`pc/*`, `code/*`, `engines/*`, `shaders/*`, `assets/*`).
    Versioned,
    /// Append-only original inspiration media (`sources/*`); never rolled back by artistic Undo/Redo.
    ImmutableSource,
    /// Ephemeral derived cache; recomputable by owning engine reactors.
    Derived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRef {
    pub kind: DocKind,
    pub sha256: String,
    pub media_type: String,
    pub bytes_len: u64,
    pub retention: RetentionPolicy,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDocListing {
    pub path: String,
    pub kind: DocKind,
    pub sha256: String,
    pub media_type: String,
    pub bytes_len: u64,
    pub retention: RetentionPolicy,
}

/// Spill large binary blobs (`>= 64 KB`) transparently to content-addressed disk CAS so
/// dropping heavy PNGs/videos/fonts across hundreds of beats keeps RAM bounded.
pub const BLOB_DISK_SPILL_THRESHOLD: usize = 64 * 1024;

fn default_cas_dir() -> std::path::PathBuf {
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return std::path::PathBuf::from(trimmed)
                .join("Library")
                .join("Caches")
                .join("Dotwork")
                .join("cas-blobs");
        }
    }
    std::env::temp_dir().join("dotwork-cas-blobs")
}

/// Content-addressed immutable blob pool shared across live documents and history entries.
///
/// Small blobs (`< 64 KB`, e.g. `.pc`, `.ts`, `.swift`, `.json`) stay hot in RAM for nanosecond
/// lookups; large binary blobs (`>= 64 KB`) spill transparently to content-addressed disk CAS.
#[derive(Debug, Clone)]
pub struct BlobStore {
    blobs: HashMap<String, Arc<[u8]>>,
    spilled: std::collections::HashSet<String>,
    cas_dir: std::path::PathBuf,
}

impl Default for BlobStore {
    fn default() -> Self {
        Self {
            blobs: HashMap::new(),
            spilled: std::collections::HashSet::new(),
            cas_dir: default_cas_dir(),
        }
    }
}

impl BlobStore {
    pub fn with_cas_dir(cas_dir: std::path::PathBuf) -> Self {
        Self {
            blobs: HashMap::new(),
            spilled: std::collections::HashSet::new(),
            cas_dir,
        }
    }

    fn cas_path_for(&self, sha256: &str) -> std::path::PathBuf {
        let prefix = if sha256.len() >= 2 { &sha256[..2] } else { "00" };
        self.cas_dir.join(prefix).join(sha256)
    }

    fn write_spilled(&self, sha256: &str, bytes: &[u8]) -> bool {
        use std::io::Write as _;
        static SPILL_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let target = self.cas_path_for(sha256);
        // P1.10: NEVER trust a pre-existing spill-cache file without verifying its SHA-256 hash!
        // If a local spill file was truncated or corrupted, atomically overwrite it with the
        // authoritative verified bytes using a unique, exclusively created temp file!
        if target.is_file() {
            if let Ok(existing) = std::fs::read(&target) {
                if sha256_hex(&existing) == sha256 {
                    return true;
                }
            }
        }
        let Some(parent) = target.parent() else {
            return false;
        };
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
        let seq = SPILL_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = parent.join(format!(".{sha256}.{}.{seq}.tmp", std::process::id()));
        let write_res = (|| -> std::io::Result<()> {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()
        })();
        if write_res.is_err() {
            let _ = std::fs::remove_file(&tmp);
            return false;
        }
        if std::fs::rename(&tmp, &target).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return std::fs::read(&target)
                .ok()
                .is_some_and(|existing| sha256_hex(&existing) == sha256);
        }
        true
    }

    /// Store a text source document (`pc/*`, `code/*`, `engines/*`, etc.) resident in RAM.
    /// Never spills active text documents to disk CAS so hot reads/compiles incur zero disk I/O.
    pub fn put_resident(&mut self, bytes: &[u8]) -> (String, u64) {
        let hash = sha256_hex(bytes);
        let len = bytes.len() as u64;
        self.spilled.remove(&hash);
        self.blobs
            .entry(hash.clone())
            .or_insert_with(|| Arc::from(bytes));
        (hash, len)
    }

    pub fn put(&mut self, bytes: &[u8]) -> (String, u64) {
        let hash = sha256_hex(bytes);
        let len = bytes.len() as u64;
        if bytes.len() >= BLOB_DISK_SPILL_THRESHOLD {
            // P1.6: NEVER short-circuit on `self.spilled.contains(&hash)` — always run
            // `write_spilled` so a corrupted/truncated local spill file is verified & repaired!
            if self.write_spilled(&hash, bytes) {
                self.spilled.insert(hash.clone());
                self.blobs.remove(&hash);
                return (hash, len);
            }
        }
        self.spilled.remove(&hash);
        self.blobs
            .entry(hash.clone())
            .or_insert_with(|| Arc::from(bytes));
        (hash, len)
    }

    pub fn get(&self, sha256: &str) -> Option<Arc<[u8]>> {
        self.get_checked(sha256).ok()
    }

    /// Strictly retrieve blob bytes by SHA-256, failing closed with an explicit integrity error
    /// if a resident or spilled blob is missing, unreadable, or fails content-hash verification!
    pub fn get_checked(&self, sha256: &str) -> Result<Arc<[u8]>, String> {
        if let Some(mem) = self.blobs.get(sha256) {
            let actual = sha256_hex(mem.as_ref());
            if actual != sha256 {
                return Err(format!(
                    "Blob integrity error: resident blob `{sha256}` hash mismatch (found `{actual}`)"
                ));
            }
            return Ok(mem.clone());
        }
        if self.spilled.contains(sha256) {
            let p = self.cas_path_for(sha256);
            let bytes = std::fs::read(&p).map_err(|e| {
                format!(
                    "Blob integrity error: spilled blob `{sha256}` unreadable at {}: {e}",
                    p.display()
                )
            })?;
            let actual = sha256_hex(&bytes);
            if actual != sha256 {
                return Err(format!(
                    "Blob integrity error: spilled blob `{sha256}` hash mismatch (found `{actual}`)"
                ));
            }
            return Ok(Arc::from(bytes.into_boxed_slice()));
        }
        Err(format!("Blob integrity error: referenced blob `{sha256}` is missing from BlobStore."))
    }

    /// Return the content-addressed disk CAS file path if this blob is spilled on disk (enables
    /// zero-copy hardlink/symlink materialization into SwiftUI/Compose preview bundles).
    pub fn disk_path(&self, sha256: &str) -> Option<std::path::PathBuf> {
        if self.spilled.contains(sha256) {
            let p = self.cas_path_for(sha256);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    pub fn len(&self) -> usize {
        self.blobs.len() + self.spilled.len()
    }

    pub fn spilled_count(&self) -> usize {
        self.spilled.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blobs.is_empty() && self.spilled.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Arc<[u8]>)> {
        self.blobs.iter()
    }

    pub fn all_hashes(&self) -> Vec<String> {
        let mut out: Vec<String> = self.blobs.keys().cloned().collect();
        out.extend(self.spilled.iter().cloned());
        out
    }

    pub fn retain<F>(&mut self, mut keep: F)
    where
        F: FnMut(&str) -> bool,
    {
        self.blobs.retain(|k, _| keep(k));
        self.spilled.retain(|k| keep(k));
    }

    pub fn put_resident_with_hash(&mut self, sha256: String, bytes: Vec<u8>) -> Result<(), String> {
        let actual = sha256_hex(&bytes);
        if actual != sha256 {
            return Err(format!(
                "Blob integrity error: supplied hash `{sha256}` does not match content `{actual}`"
            ));
        }
        self.spilled.remove(&sha256);
        self.blobs
            .entry(sha256)
            .or_insert_with(|| Arc::from(bytes.into_boxed_slice()));
        Ok(())
    }

    /// Extract a lightweight owned subset containing only `Arc<[u8]>` handles and spilled flags
    /// for the requested hashes (zero byte copies; inherits `cas_dir` for spilled CAS readbacks).
    pub fn subset<'a>(&self, hashes: impl IntoIterator<Item = &'a str>) -> Self {
        let mut blobs = HashMap::new();
        let mut spilled = std::collections::HashSet::new();
        for hash in hashes {
            if let Some(bytes) = self.blobs.get(hash) {
                blobs.insert(hash.to_string(), bytes.clone());
            } else if self.spilled.contains(hash) {
                spilled.insert(hash.to_string());
            }
        }
        Self {
            blobs,
            spilled,
            cas_dir: self.cas_dir.clone(),
        }
    }

    pub fn put_with_hash(&mut self, sha256: String, bytes: Vec<u8>) -> Result<(), String> {
        let actual = sha256_hex(&bytes);
        if actual != sha256 {
            return Err(format!(
                "Blob integrity error: supplied hash `{sha256}` does not match content `{actual}`"
            ));
        }
        if bytes.len() >= BLOB_DISK_SPILL_THRESHOLD && self.write_spilled(&sha256, &bytes) {
            self.spilled.insert(sha256.clone());
            self.blobs.remove(&sha256);
            return Ok(());
        }
        self.spilled.remove(&sha256);
        self.blobs
            .entry(sha256)
            .or_insert_with(|| Arc::from(bytes.into_boxed_slice()));
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignMetaState {
    #[serde(default)]
    pub params: Map<String, Value>,
    #[serde(default)]
    pub roles: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_trigger: Option<String>,
}

/// Lightweight structured project metadata versioned atomically alongside workspace documents.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMetaState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_module_id: Option<String>,
    #[serde(default)]
    pub active_design_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_style_id: Option<String>,
    #[serde(default)]
    pub pc_entries: Vec<PcEntrypoint>,
    #[serde(default)]
    pub design_states: BTreeMap<String, DesignMetaState>,
    /// Versioned UID-keyed design catalog membership (`LegacyUnspecified` is skipped during
    /// serialization so v1 `TreeSnapshot::compute_hash()` digests remain 100% byte-identical!).
    #[serde(
        default,
        skip_serializing_if = "dotwork_workspace_core::DesignMembership::is_legacy"
    )]
    pub design_membership: dotwork_workspace_core::DesignMembership,
}

/// A single operation inside an atomic [`WorkspaceTransaction`].
#[derive(Debug, Clone)]
pub enum DocOp {
    PutText {
        path: String,
        content: String,
        media_type: Option<String>,
        retention: Option<RetentionPolicy>,
    },
    /// Byte-range patch on an existing text document (enables targeted agent/editor edits).
    PatchText {
        path: String,
        start_byte: usize,
        end_byte: usize,
        replacement: String,
    },
    PutBlob {
        path: String,
        bytes: Vec<u8>,
        media_type: Option<String>,
        retention: Option<RetentionPolicy>,
    },
    Delete {
        path: String,
    },
    Move {
        from: String,
        to: String,
    },
}

/// An atomic multi-file workspace mutation submitted by UI, Code Editor, AI Chat, MCP, or Engine.
#[derive(Debug, Clone)]
pub struct WorkspaceTransaction {
    pub author: String,
    /// Optional resolved collaborator/principal actor ID used for `FieldLock` ownership checks
    /// (distinct from display `author` annotation).
    pub actor_id: Option<String>,
    /// `"user"` or `"ai"` (for history attribution).
    pub by: String,
    pub label: String,
    pub style_id: Option<String>,
    pub ops: Vec<DocOp>,
    /// Optional updated project metadata committed atomically with `ops`.
    pub next_meta: Option<ProjectMetaState>,
    /// Whether to record a new undoable delta entry (default `true`).
    pub record_history: bool,
    /// Privileged attachment-replacement flag (`P0-9`): clears existing `sources/*` and
    /// `preview.png` inside `commit_tx_on` BEFORE applying `ops`, emitting exact `HistoryOp::Delete`
    /// records so DAG op replay matches `beat.tree_sha256` bit-for-bit.
    pub replace_sources: bool,
}

impl WorkspaceTransaction {
    pub fn new(author: impl Into<String>, by: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            author: author.into(),
            actor_id: None,
            by: by.into(),
            label: label.into(),
            style_id: None,
            ops: Vec::new(),
            next_meta: None,
            record_history: true,
            replace_sources: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCheckpointSummary {
    pub id: String,
    pub rev: u64,
    pub at_ms: u64,
    pub label: String,
    pub by: String,
    pub author: String,
    pub style_id: Option<String>,
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub changed_paths: Vec<String>,
}

fn beat_to_checkpoint_summary(beat: &crate::history_engine::HistoryBeat) -> ProjectCheckpointSummary {
    let mut paths = BTreeSet::new();
    for op in &beat.ops {
        for p in op.touched_paths() {
            paths.insert(p.to_string());
        }
    }
    ProjectCheckpointSummary {
        id: beat.id.clone(),
        rev: beat.rev,
        at_ms: beat.at_ms,
        label: beat.label.clone(),
        by: beat.by.clone(),
        author: beat.author.clone(),
        style_id: beat.style_id.clone(),
        engine: beat.meta_after.engine.clone(),
        render_module_id: beat.meta_after.render_module_id.clone(),
        changed_paths: paths.into_iter().collect(),
    }
}

/// Outcome of committing a [`WorkspaceTransaction`].
#[derive(Debug, Clone)]
pub struct TransactionCommit {
    pub rev: u64,
    pub checkpoint_id: Option<String>,
    pub changed_paths: Vec<String>,
    pub mutated: bool,
}

/// Outcome of Undo, Redo, or jumping to an arbitrary history checkpoint.
#[derive(Debug, Clone)]
pub struct HistoryRestoreOutcome {
    pub rev: u64,
    pub cursor: usize,
    pub checkpoint: ProjectCheckpointSummary,
    pub meta: ProjectMetaState,
    pub changed_paths: Vec<String>,
}

/// Read-only virtual filesystem interface (the generalized Paperclip `VirtGraphIO`).
pub trait WorkspaceReader {
    fn read_bytes(&self, path: &str) -> Option<Arc<[u8]>>;
    fn read_text(&self, path: &str) -> Option<String>;
    fn doc_ref(&self, path: &str) -> Option<&DocRef>;
    fn exists(&self, path: &str) -> bool;
    fn list_prefix(&self, prefix: &str) -> Vec<(String, DocRef)>;
    fn text_map_under(&self, prefix: &str) -> BTreeMap<String, String>;
    fn bytes_map_under(&self, prefix: &str) -> BTreeMap<String, Vec<u8>>;
}

/// Unified workspace document store backed directly by [`crate::history_engine::GraphHistoryStore`]
/// (single canonical BlobStore, Merkle `TreeSnapshot` keyframes, lossless `Move` ops, and DAG Takes —
/// zero duplicate state!).
#[derive(Debug, Clone)]
pub struct WorkspaceDocumentStore {
    inner: crate::history_engine::GraphHistoryStore,
}

impl WorkspaceDocumentStore {
    pub fn new(initial_meta: ProjectMetaState) -> Self {
        Self {
            inner: crate::history_engine::GraphHistoryStore::new(initial_meta),
        }
    }

    /// Direct read access to the canonical underlying [`GraphHistoryStore`] (DAG Takes, beats, TreeViews).
    pub fn history(&self) -> &crate::history_engine::GraphHistoryStore {
        &self.inner
    }

    /// Direct mutable access to the canonical underlying [`GraphHistoryStore`].
    pub fn history_mut(&mut self) -> &mut crate::history_engine::GraphHistoryStore {
        &mut self.inner
    }

    /// Snapshot an owned, `'static + Send + Sync` view of the current live workspace tree so
    /// callers can drop the session read lock before parsing, lowering, or bundling.
    pub fn live_owned_view(&self) -> crate::history_engine::OwnedTreeView {
        self.inner.live_owned_view()
    }

    pub fn rev(&self) -> u64 {
        self.inner.rev()
    }

    pub fn bump_rev(&mut self) -> u64 {
        self.inner.bump_rev()
    }

    pub fn meta(&self) -> &ProjectMetaState {
        self.inner.live_meta()
    }

    /// Explicitly clear `sources/*` (used only when the user replaces sources on a blank/fresh canvas drop).
    /// Artistic Undo/Redo still strictly preserves `RetentionPolicy::ImmutableSource`.
    pub fn clear_sources(&mut self) {
        self.inner.clear_sources();
    }

    pub fn set_meta_silent(&mut self, meta: ProjectMetaState) {
        self.inner.set_meta_silent(meta);
    }

    /// Batch-seed initial workspace documents during session open, building and hashing only
    /// ONE root [`TreeSnapshot`] at the end instead of $O(N^2)$ per-file snapshots.
    pub fn seed_batch(&mut self, f: impl FnOnce(&mut crate::history_engine::SeedBatch<'_>)) {
        self.inner.seed_batch(f);
    }

    /// Seed an initial document during session open without creating a history step.
    pub fn seed_text(
        &mut self,
        path: &str,
        content: &str,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        self.inner.seed_text_with_retention(path, content, retention)
    }

    /// Seed an initial binary blob during session open without creating a history step.
    pub fn seed_blob(
        &mut self,
        path: &str,
        bytes: &[u8],
        media_type: Option<&str>,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        self.inner
            .seed_blob_with_media(path, bytes, media_type, retention)
    }

    /// Quietly write or update a derived/ephemeral document (e.g. reactor output) without
    /// adding a separate history step. If `attach_to_current_checkpoint` is true, folds the
    /// derived output into the active beat's Merkle keyframe so Undo/Redo restores it instantaneously!
    pub fn put_derived_blob(
        &mut self,
        path: &str,
        bytes: &[u8],
        media_type: Option<&str>,
        attach_to_current_checkpoint: bool,
    ) -> Result<(), String> {
        self.inner
            .put_derived_blob(path, bytes, media_type, attach_to_current_checkpoint)
    }

    /// Fold updated metadata from a reactor (e.g. Brushwork engine switch) into the current beat.
    pub fn update_current_meta(&mut self, next_meta: ProjectMetaState) {
        self.inner.update_current_meta(next_meta);
    }

    /// Apply an atomic multi-file transaction onto `"main"`, updating the virtual document store,
    /// recording a lossless Merkle beat, and returning every changed path.
    pub fn commit(&mut self, tx: WorkspaceTransaction) -> Result<TransactionCommit, String> {
        let kind = if tx.by == "ai" {
            crate::history_engine::BeatKind::AiTurn
        } else {
            crate::history_engine::BeatKind::Edit
        };
        let outcome = self.inner.commit_tx(tx, kind, true, None)?;
        Ok(TransactionCommit {
            rev: outcome.rev,
            checkpoint_id: outcome.beat_id,
            changed_paths: outcome.changed_paths,
            mutated: outcome.mutated,
        })
    }

    pub fn can_undo(&self) -> bool {
        self.inner.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.inner.can_redo()
    }

    pub fn history_cursor(&self) -> usize {
        self.inner.undo_cursor()
    }

    /// M33 (`P0-03`): Return the checkpoint summary for the current live beat (e.g. after
    /// navigation-aware metadata synchronization updates `live_beat_id` and `rev`).
    pub fn current_checkpoint_summary(&self) -> Option<ProjectCheckpointSummary> {
        self.inner
            .get_beat(self.inner.live_beat_id())
            .map(beat_to_checkpoint_summary)
    }

    pub fn history_summaries(&self) -> Vec<ProjectCheckpointSummary> {
        self.inner
            .undo_stack()
            .iter()
            .filter_map(|id| self.inner.get_beat(id))
            .map(beat_to_checkpoint_summary)
            .collect()
    }

    pub fn blob_count(&self) -> usize {
        self.inner.blob_count()
    }

    pub fn list_all(&self) -> Vec<WorkspaceDocListing> {
        self.inner
            .live_docs()
            .iter()
            .map(|(path, d)| WorkspaceDocListing {
                path: path.clone(),
                kind: d.kind,
                sha256: d.sha256.clone(),
                media_type: d.media_type.clone(),
                bytes_len: d.bytes_len,
                retention: d.retention,
            })
            .collect()
    }

    pub fn undo(&mut self) -> Option<HistoryRestoreOutcome> {
        let (beat_id, cursor, changed_paths) = self.inner.undo_with_changes()?;
        let checkpoint = beat_to_checkpoint_summary(self.inner.get_beat(&beat_id)?);
        Some(HistoryRestoreOutcome {
            rev: self.inner.rev(),
            cursor,
            checkpoint,
            meta: self.inner.live_meta().clone(),
            changed_paths,
        })
    }

    pub fn redo(&mut self) -> Option<HistoryRestoreOutcome> {
        let (beat_id, cursor, changed_paths) = self.inner.redo_with_changes()?;
        let checkpoint = beat_to_checkpoint_summary(self.inner.get_beat(&beat_id)?);
        Some(HistoryRestoreOutcome {
            rev: self.inner.rev(),
            cursor,
            checkpoint,
            meta: self.inner.live_meta().clone(),
            changed_paths,
        })
    }

    pub fn restore(
        &mut self,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
    ) -> Option<HistoryRestoreOutcome> {
        let (beat_id, next_cursor, changed_paths) =
            self.inner.restore_to_beat_or_cursor(checkpoint_id, cursor)?;
        let checkpoint = beat_to_checkpoint_summary(self.inner.get_beat(&beat_id)?);
        Some(HistoryRestoreOutcome {
            rev: self.inner.rev(),
            cursor: next_cursor,
            checkpoint,
            meta: self.inner.live_meta().clone(),
            changed_paths,
        })
    }
}

impl WorkspaceReader for WorkspaceDocumentStore {
    fn read_bytes(&self, path: &str) -> Option<Arc<[u8]>> {
        let norm = normalize_doc_path(path).ok()?;
        let doc = self.inner.live_docs().get(&norm)?;
        self.inner.blob_store().get(&doc.sha256)
    }

    fn read_text(&self, path: &str) -> Option<String> {
        let bytes = self.read_bytes(path)?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    fn doc_ref(&self, path: &str) -> Option<&DocRef> {
        let norm = normalize_doc_path(path).ok()?;
        self.inner.live_docs().get(&norm)
    }

    fn exists(&self, path: &str) -> bool {
        normalize_doc_path(path)
            .ok()
            .is_some_and(|norm| self.inner.live_docs().contains_key(&norm))
    }

    fn list_prefix(&self, prefix: &str) -> Vec<(String, DocRef)> {
        let clean = prefix.trim_start_matches('/');
        self.inner
            .live_docs()
            .iter()
            .filter(|(k, _)| k.starts_with(clean))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    fn text_map_under(&self, prefix: &str) -> BTreeMap<String, String> {
        let clean = prefix.trim_start_matches('/');
        let mut out = BTreeMap::new();
        for (path, doc) in self.inner.live_docs() {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.inner.blob_store().get(&doc.sha256) {
                    if let Ok(text) = String::from_utf8(bytes.to_vec()) {
                        out.insert(rel.to_string(), text);
                    }
                }
            }
        }
        out
    }

    fn bytes_map_under(&self, prefix: &str) -> BTreeMap<String, Vec<u8>> {
        let clean = prefix.trim_start_matches('/');
        let mut out = BTreeMap::new();
        for (path, doc) in self.inner.live_docs() {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.inner.blob_store().get(&doc.sha256) {
                    out.insert(rel.to_string(), bytes.to_vec());
                }
            }
        }
        out
    }
}

/// Parse an atomic multi-file [`WorkspaceTransaction`] from HTTP or MCP JSON.
///
/// Supported op shapes:
/// - `{ "op": "put_text", "path": "code/behavior.ts", "content": "...", "mediaType?": "..." }`
/// - `{ "op": "patch_text", "path": "code/behavior.ts", "startByte": 0, "endByte": 5, "replacement": "..." }`
/// - `{ "op": "put_blob", "path": "sources/ref.png", "dataBase64": "...", "mediaType?": "image/png" }`
/// - `{ "op": "delete", "path": "code/old.ts" }`
/// - `{ "op": "move", "from": "code/a.ts", "to": "code/b.ts" }`
pub fn parse_workspace_tx_from_json(
    val: &Value,
    default_author: &str,
    default_by: &str,
) -> Result<WorkspaceTransaction, String> {
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_author)
        .to_string();
    let by = val
        .get("by")
        .and_then(Value::as_str)
        .filter(|s| *s == "user" || *s == "ai")
        .unwrap_or(default_by)
        .to_string();
    let label = val
        .get("label")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Workspace update")
        .to_string();
    let raw_ops = val
        .get("ops")
        .and_then(Value::as_array)
        .ok_or_else(|| "Transaction requires a non-empty \"ops\" array.".to_string())?;
    if raw_ops.is_empty() {
        return Err("Transaction \"ops\" array must not be empty.".to_string());
    }

    let parse_retention = |v: &Value| -> Option<RetentionPolicy> {
        match v.get("retention").and_then(Value::as_str) {
            Some("versioned") => Some(RetentionPolicy::Versioned),
            Some("immutableSource") | Some("immutable_source") => {
                Some(RetentionPolicy::ImmutableSource)
            }
            Some("derived") => Some(RetentionPolicy::Derived),
            _ => None,
        }
    };

    let mut ops = Vec::with_capacity(raw_ops.len());
    for (idx, item) in raw_ops.iter().enumerate() {
        let kind = item
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("ops[{idx}] missing \"op\" field."))?;
        match kind {
            "put_text" | "putText" => {
                let path = item
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"path\"."))?
                    .to_string();
                let content = item
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"content\"."))?
                    .to_string();
                let media_type = item
                    .get("mediaType")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                ops.push(DocOp::PutText {
                    path,
                    content,
                    media_type,
                    retention: parse_retention(item),
                });
            }
            "patch_text" | "patchText" => {
                let path = item
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"path\"."))?
                    .to_string();
                let start_byte = item
                    .get("startByte")
                    .or_else(|| item.get("start_byte"))
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("ops[{idx}] missing \"startByte\"."))?
                    as usize;
                let end_byte = item
                    .get("endByte")
                    .or_else(|| item.get("end_byte"))
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("ops[{idx}] missing \"endByte\"."))?
                    as usize;
                let replacement = item
                    .get("replacement")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                ops.push(DocOp::PatchText {
                    path,
                    start_byte,
                    end_byte,
                    replacement,
                });
            }
            "put_blob" | "putBlob" => {
                let path = item
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"path\"."))?
                    .to_string();
                let raw_b64 = item
                    .get("dataBase64")
                    .or_else(|| item.get("data_base64"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"dataBase64\"."))?;
                let clean = raw_b64.split(',').next_back().unwrap_or(raw_b64);
                let bytes = B64
                    .decode(clean)
                    .map_err(|e| format!("ops[{idx}] invalid base64: {e}"))?;
                let media_type = item
                    .get("mediaType")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                ops.push(DocOp::PutBlob {
                    path,
                    bytes,
                    media_type,
                    retention: parse_retention(item),
                });
            }
            "delete" => {
                let path = item
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"path\"."))?
                    .to_string();
                ops.push(DocOp::Delete { path });
            }
            "move" => {
                let from = item
                    .get("from")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"from\"."))?
                    .to_string();
                let to = item
                    .get("to")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("ops[{idx}] missing \"to\"."))?
                    .to_string();
                ops.push(DocOp::Move { from, to });
            }
            other => {
                return Err(format!("ops[{idx}] unsupported op \"{other}\"."));
            }
        }
    }

    let mut tx = WorkspaceTransaction::new(author, by, label);
    tx.ops = ops;
    Ok(tx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_multifile_tx_delta_history_dedups_blobs_and_preserves_sources() {
        let mut store = WorkspaceDocumentStore::new(ProjectMetaState::default());

        // Seed an immutable source image (10 KB)
        let img = vec![42u8; 10_240];
        let mut src_tx = WorkspaceTransaction::new("designer", "user", "Attach skyline");
        src_tx.ops.push(DocOp::PutBlob {
            path: "sources/skyline.png".to_string(),
            bytes: img.clone(),
            media_type: Some("image/png".to_string()),
            retention: Some(RetentionPolicy::ImmutableSource),
        });
        src_tx.record_history = false;
        store.commit(src_tx).unwrap();

        // Step 1: Agent writes BOTH a JS behavior and a Paperclip file atomically
        let mut tx1 = WorkspaceTransaction::new("agent", "ai", "Add spring behavior + card");
        tx1.ops.push(DocOp::PutText {
            path: "code/behavior.ts".to_string(),
            content: "export const k = 1;\n".to_string(),
            media_type: None,
            retention: None,
        });
        tx1.ops.push(DocOp::PutText {
            path: "pc/card.pc".to_string(),
            content: "target html\npublic component Card { render div {} }\n".to_string(),
            media_type: None,
            retention: None,
        });
        let c1 = store.commit(tx1).unwrap();
        assert_eq!(c1.changed_paths.len(), 2);
        assert_eq!(store.history_cursor(), 1);
        assert!(store.can_undo());

        // Step 2: Agent range-patches ONLY JS (`k = 1` -> `k = 9`)
        let mut tx2 = WorkspaceTransaction::new("agent", "ai", "Increase spring stiffness");
        tx2.ops.push(DocOp::PatchText {
            path: "code/behavior.ts".to_string(),
            start_byte: 17,
            end_byte: 18,
            replacement: "9".to_string(),
        });
        store.commit(tx2).unwrap();
        assert_eq!(store.read_text("code/behavior.ts").unwrap(), "export const k = 9;\n");
        assert_eq!(store.history_cursor(), 2);

        // Undo step 2 -> JS reverts to k = 1, pc/card.pc untouched, sources/skyline.png intact
        let u1 = store.undo().unwrap();
        assert_eq!(u1.changed_paths, vec!["code/behavior.ts".to_string()]);
        assert_eq!(store.read_text("code/behavior.ts").unwrap(), "export const k = 1;\n");
        assert!(store.exists("pc/card.pc"));
        assert_eq!(store.read_bytes("sources/skyline.png").unwrap().as_ref(), img.as_slice());

        // Undo step 1 -> BOTH JS and .pc removed atomically, immutable source STILL intact!
        let u2 = store.undo().unwrap();
        assert_eq!(u2.changed_paths.len(), 2);
        assert!(!store.exists("code/behavior.ts"));
        assert!(!store.exists("pc/card.pc"));
        assert_eq!(store.read_bytes("sources/skyline.png").unwrap().as_ref(), img.as_slice());

        // Redo twice -> restores k = 9 and card.pc cleanly
        store.redo().unwrap();
        let r2 = store.redo().unwrap();
        assert_eq!(r2.changed_paths, vec!["code/behavior.ts".to_string()]);
        assert_eq!(store.read_text("code/behavior.ts").unwrap(), "export const k = 9;\n");
        assert!(store.exists("pc/card.pc"));
    }
}
