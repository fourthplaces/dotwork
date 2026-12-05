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
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::dotproj::{sha256_hex, PcEntrypoint};

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Normalize a virtual workspace document path (e.g. `"code/behavior.ts"`, `"pc/theme.pc"`).
pub fn normalize_doc_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_start_matches('/').trim_start_matches("./");
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains('\\') {
        return Err(format!("Invalid workspace document path \"{raw}\"."));
    }
    Ok(trimmed.to_string())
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

/// Content-addressed immutable blob pool shared across live documents and history entries.
#[derive(Debug, Clone, Default)]
pub struct BlobStore {
    blobs: HashMap<String, Arc<[u8]>>,
}

impl BlobStore {
    pub fn put(&mut self, bytes: &[u8]) -> (String, u64) {
        let hash = sha256_hex(bytes);
        let len = bytes.len() as u64;
        self.blobs
            .entry(hash.clone())
            .or_insert_with(|| Arc::from(bytes));
        (hash, len)
    }

    pub fn get(&self, sha256: &str) -> Option<Arc<[u8]>> {
        self.blobs.get(sha256).cloned()
    }

    pub fn len(&self) -> usize {
        self.blobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blobs.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DesignMetaState {
    pub params: Map<String, Value>,
    pub roles: BTreeMap<String, String>,
    pub scene: Option<String>,
    pub active_trigger: Option<String>,
}

/// Lightweight structured project metadata versioned atomically alongside workspace documents.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectMetaState {
    pub engine: Option<String>,
    pub render_module_id: Option<String>,
    pub active_design_id: String,
    pub last_style_id: Option<String>,
    pub pc_entries: Vec<PcEntrypoint>,
    pub design_states: BTreeMap<String, DesignMetaState>,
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
    /// `"user"` or `"ai"` (for history attribution).
    pub by: String,
    pub label: String,
    pub style_id: Option<String>,
    pub ops: Vec<DocOp>,
    /// Optional updated project metadata committed atomically with `ops`.
    pub next_meta: Option<ProjectMetaState>,
    /// Whether to record a new undoable delta entry (default `true`).
    pub record_history: bool,
}

impl WorkspaceTransaction {
    pub fn new(author: impl Into<String>, by: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            author: author.into(),
            by: by.into(),
            label: label.into(),
            style_id: None,
            ops: Vec::new(),
            next_meta: None,
            record_history: true,
        }
    }
}

#[derive(Debug, Clone)]
struct DocDelta {
    path: String,
    before: Option<DocRef>,
    after: Option<DocRef>,
}

#[derive(Debug, Clone)]
struct DeltaHistoryEntry {
    id: String,
    rev: u64,
    at_ms: u64,
    label: String,
    by: String,
    author: String,
    style_id: Option<String>,
    doc_deltas: Vec<DocDelta>,
    meta_before: ProjectMetaState,
    meta_after: ProjectMetaState,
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

impl DeltaHistoryEntry {
    fn summary(&self) -> ProjectCheckpointSummary {
        ProjectCheckpointSummary {
            id: self.id.clone(),
            rev: self.rev,
            at_ms: self.at_ms,
            label: self.label.clone(),
            by: self.by.clone(),
            author: self.author.clone(),
            style_id: self.style_id.clone(),
            engine: self.meta_after.engine.clone(),
            render_module_id: self.meta_after.render_module_id.clone(),
            changed_paths: self.doc_deltas.iter().map(|d| d.path.clone()).collect(),
        }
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

/// Unified workspace document store + content-addressed blob pool + atomic delta history.
#[derive(Debug, Clone)]
pub struct WorkspaceDocumentStore {
    blobs: BlobStore,
    docs: BTreeMap<String, DocRef>,
    meta: ProjectMetaState,
    history: Vec<DeltaHistoryEntry>,
    cursor: usize,
    next_seq: u64,
    rev: u64,
}

impl WorkspaceDocumentStore {
    pub fn new(initial_meta: ProjectMetaState) -> Self {
        let mut store = Self {
            blobs: BlobStore::default(),
            docs: BTreeMap::new(),
            meta: initial_meta.clone(),
            history: Vec::new(),
            cursor: 0,
            next_seq: 1,
            rev: 1,
        };
        store.history.push(DeltaHistoryEntry {
            id: "cp-1".to_string(),
            rev: 1,
            at_ms: now_epoch_ms(),
            label: "Original".to_string(),
            by: "user".to_string(),
            author: "system".to_string(),
            style_id: None,
            doc_deltas: Vec::new(),
            meta_before: initial_meta.clone(),
            meta_after: initial_meta,
        });
        store
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn bump_rev(&mut self) -> u64 {
        self.rev += 1;
        self.rev
    }

    pub fn meta(&self) -> &ProjectMetaState {
        &self.meta
    }

    /// Explicitly clear `sources/*` (used only when the user replaces sources on a blank/fresh canvas drop).
    /// Artistic Undo/Redo still strictly preserves `RetentionPolicy::ImmutableSource`.
    pub fn clear_sources(&mut self) {
        self.docs.retain(|k, _| !k.starts_with("sources/") && k != "preview.png");
    }

    pub fn set_meta_silent(&mut self, meta: ProjectMetaState) {
        self.meta = meta;
        if self.history.len() == 1 {
            if let Some(first) = self.history.first_mut() {
                first.meta_before = self.meta.clone();
                first.meta_after = self.meta.clone();
            }
        }
    }

    /// Seed an initial document during session open without creating a history step.
    pub fn seed_text(
        &mut self,
        path: &str,
        content: &str,
        retention: Option<RetentionPolicy>,
    ) -> Result<(), String> {
        let norm = normalize_doc_path(path)?;
        let (sha256, bytes_len) = self.blobs.put(content.as_bytes());
        let doc = DocRef {
            kind: DocKind::Text,
            sha256,
            media_type: guess_media_type(&norm),
            bytes_len,
            retention: retention.unwrap_or_else(|| default_retention_for_path(&norm)),
        };
        self.docs.insert(norm, doc);
        Ok(())
    }

    /// Seed an initial binary blob during session open without creating a history step.
    pub fn seed_blob(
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
        self.docs.insert(norm, doc);
        Ok(())
    }

    /// Quietly write or update a derived/ephemeral document (e.g. reactor output) without
    /// adding a separate history step. If `attach_to_current_checkpoint` is true, folds the
    /// derived output into the active history entry so Undo/Redo restores it instantaneously!
    pub fn put_derived_blob(
        &mut self,
        path: &str,
        bytes: &[u8],
        media_type: Option<&str>,
        attach_to_current_checkpoint: bool,
    ) -> Result<(), String> {
        let norm = normalize_doc_path(path)?;
        let before = self.docs.get(&norm).cloned();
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
        self.docs.insert(norm.clone(), after.clone());
        if attach_to_current_checkpoint {
            if let Some(entry) = self.history.get_mut(self.cursor) {
                if self.cursor > 0 {
                    if let Some(existing) = entry.doc_deltas.iter_mut().find(|d| d.path == norm) {
                        existing.after = Some(after);
                    } else {
                        entry.doc_deltas.push(DocDelta {
                            path: norm,
                            before,
                            after: Some(after),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Fold updated metadata from a reactor (e.g. Brushwork engine switch) into the current checkpoint.
    pub fn update_current_meta(&mut self, next_meta: ProjectMetaState) {
        self.meta = next_meta.clone();
        if let Some(entry) = self.history.get_mut(self.cursor) {
            entry.meta_after = next_meta;
        }
    }

    /// Apply an atomic multi-file transaction, updating the virtual document store,
    /// recording a single delta history entry, and returning every changed path.
    pub fn commit(&mut self, tx: WorkspaceTransaction) -> Result<TransactionCommit, String> {
        // Validate & prepare all operations against a scratch clone of docs so errors are atomic.
        let mut staged_docs = self.docs.clone();
        let mut touched_order: Vec<String> = Vec::new();
        let mut touched_set: BTreeSet<String> = BTreeSet::new();
        let mut mark_touched = |p: &str| {
            if touched_set.insert(p.to_string()) {
                touched_order.push(p.to_string());
            }
        };

        for op in tx.ops {
            match op {
                DocOp::PutText {
                    path,
                    content,
                    media_type,
                    retention,
                } => {
                    let norm = normalize_doc_path(&path)?;
                    let (sha256, bytes_len) = self.blobs.put(content.as_bytes());
                    let ret = retention.unwrap_or_else(|| default_retention_for_path(&norm));
                    let doc = DocRef {
                        kind: DocKind::Text,
                        sha256,
                        media_type: media_type.unwrap_or_else(|| guess_media_type(&norm)),
                        bytes_len,
                        retention: ret,
                    };
                    staged_docs.insert(norm.clone(), doc);
                    mark_touched(&norm);
                }
                DocOp::PatchText {
                    path,
                    start_byte,
                    end_byte,
                    replacement,
                } => {
                    let norm = normalize_doc_path(&path)?;
                    let existing = staged_docs
                        .get(&norm)
                        .cloned()
                        .ok_or_else(|| format!("Document \"{norm}\" not found for patch."))?;
                    if existing.kind != DocKind::Text {
                        return Err(format!("Document \"{norm}\" is binary and cannot be text-patched."));
                    }
                    if existing.retention == RetentionPolicy::ImmutableSource {
                        return Err(format!("Immutable source \"{norm}\" cannot be patched."));
                    }
                    let raw = self
                        .blobs
                        .get(&existing.sha256)
                        .ok_or_else(|| format!("Blob missing for \"{norm}\"."))?;
                    let cur = std::str::from_utf8(&raw)
                        .map_err(|e| format!("Invalid UTF-8 in \"{norm}\": {e}"))?;
                    if start_byte > end_byte || end_byte > cur.len() {
                        return Err(format!(
                            "Patch range {start_byte}..{end_byte} out of bounds for \"{norm}\" (len {}).",
                            cur.len()
                        ));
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
                    let (sha256, bytes_len) = self.blobs.put(next.as_bytes());
                    let doc = DocRef {
                        kind: DocKind::Text,
                        sha256,
                        media_type: existing.media_type,
                        bytes_len,
                        retention: existing.retention,
                    };
                    staged_docs.insert(norm.clone(), doc);
                    mark_touched(&norm);
                }
                DocOp::PutBlob {
                    path,
                    bytes,
                    media_type,
                    retention,
                } => {
                    let norm = normalize_doc_path(&path)?;
                    let (sha256, bytes_len) = self.blobs.put(&bytes);
                    let ret = retention.unwrap_or_else(|| default_retention_for_path(&norm));
                    let doc = DocRef {
                        kind: DocKind::Blob,
                        sha256,
                        media_type: media_type.unwrap_or_else(|| guess_media_type(&norm)),
                        bytes_len,
                        retention: ret,
                    };
                    staged_docs.insert(norm.clone(), doc);
                    mark_touched(&norm);
                }
                DocOp::Delete { path } => {
                    let norm = normalize_doc_path(&path)?;
                    if let Some(existing) = staged_docs.get(&norm) {
                        if existing.retention == RetentionPolicy::ImmutableSource {
                            return Err(format!(
                                "Immutable source \"{norm}\" cannot be deleted by a transaction."
                            ));
                        }
                    }
                    staged_docs.remove(&norm);
                    mark_touched(&norm);
                }
                DocOp::Move { from, to } => {
                    let from_norm = normalize_doc_path(&from)?;
                    let to_norm = normalize_doc_path(&to)?;
                    let doc = staged_docs
                        .remove(&from_norm)
                        .ok_or_else(|| format!("Document \"{from_norm}\" not found for move."))?;
                    if doc.retention == RetentionPolicy::ImmutableSource {
                        return Err(format!(
                            "Immutable source \"{from_norm}\" cannot be moved."
                        ));
                    }
                    staged_docs.insert(to_norm.clone(), doc);
                    mark_touched(&from_norm);
                    mark_touched(&to_norm);
                }
            }
        }

        // Compute minimal deltas against previous docs (excluding ImmutableSource from undo deltas).
        let mut changed_paths = Vec::new();
        let mut versioned_deltas = Vec::new();
        for path in touched_order {
            let before = self.docs.get(&path).cloned();
            let after = staged_docs.get(&path).cloned();
            if before == after {
                continue;
            }
            changed_paths.push(path.clone());
            let is_immutable = after
                .as_ref()
                .or(before.as_ref())
                .is_some_and(|d| d.retention == RetentionPolicy::ImmutableSource);
            if !is_immutable {
                versioned_deltas.push(DocDelta {
                    path,
                    before,
                    after,
                });
            }
        }

        let meta_before = self.meta.clone();
        let meta_after = tx.next_meta.unwrap_or_else(|| self.meta.clone());
        let meta_changed = meta_before != meta_after;
        let mutated = !changed_paths.is_empty() || meta_changed;

        self.docs = staged_docs;
        self.meta = meta_after.clone();

        if mutated {
            self.rev += 1;
        }

        let mut checkpoint_id = None;
        if tx.record_history && (!versioned_deltas.is_empty() || meta_changed) {
            if !self.history.is_empty() && self.cursor + 1 < self.history.len() {
                self.history.truncate(self.cursor + 1);
            }
            self.next_seq += 1;
            let id = format!("cp-{}", self.next_seq);
            self.history.push(DeltaHistoryEntry {
                id: id.clone(),
                rev: self.rev,
                at_ms: now_epoch_ms(),
                label: tx.label,
                by: tx.by,
                author: tx.author,
                style_id: tx.style_id,
                doc_deltas: versioned_deltas,
                meta_before,
                meta_after,
            });
            // Cap history at 100 entries while keeping entry 0 ("Original") anchored.
            // When dropping entry 1, fold its doc deltas forward? Actually keep history bounded cleanly at 100:
            if self.history.len() > 100 {
                // Merge entry 1 into entry 0's meta_after so stepping back to 0 remains consistent.
                let dropped = self.history.remove(1);
                if let Some(root) = self.history.first_mut() {
                    root.meta_after = dropped.meta_after;
                }
            }
            self.cursor = self.history.len().saturating_sub(1);
            checkpoint_id = Some(id);
        }

        Ok(TransactionCommit {
            rev: self.rev,
            checkpoint_id,
            changed_paths,
            mutated,
        })
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0 && !self.history.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.is_empty() && self.cursor + 1 < self.history.len()
    }

    pub fn history_cursor(&self) -> usize {
        self.cursor
    }

    pub fn history_summaries(&self) -> Vec<ProjectCheckpointSummary> {
        self.history.iter().map(DeltaHistoryEntry::summary).collect()
    }

    pub fn blob_count(&self) -> usize {
        self.blobs.len()
    }

    pub fn list_all(&self) -> Vec<WorkspaceDocListing> {
        self.docs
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
        if !self.can_undo() {
            return None;
        }
        let target = self.cursor - 1;
        self.restore_to_index(target)
    }

    pub fn redo(&mut self) -> Option<HistoryRestoreOutcome> {
        if !self.can_redo() {
            return None;
        }
        let target = self.cursor + 1;
        self.restore_to_index(target)
    }

    pub fn restore(
        &mut self,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
    ) -> Option<HistoryRestoreOutcome> {
        let idx = if let Some(id) = checkpoint_id.filter(|s| !s.is_empty()) {
            self.history.iter().position(|h| h.id == id)?
        } else if let Some(c) = cursor {
            if c >= self.history.len() {
                return None;
            }
            c
        } else {
            return None;
        };
        self.restore_to_index(idx)
    }

    fn restore_to_index(&mut self, target_idx: usize) -> Option<HistoryRestoreOutcome> {
        if target_idx >= self.history.len() {
            return None;
        }
        let mut changed = BTreeSet::new();

        if target_idx < self.cursor {
            // Walk backward from self.cursor down to target_idx + 1, applying `before`.
            for i in (target_idx + 1..=self.cursor).rev() {
                let entry = &self.history[i];
                for delta in entry.doc_deltas.iter().rev() {
                    apply_doc_ref(&mut self.docs, &delta.path, delta.before.clone());
                    changed.insert(delta.path.clone());
                }
            }
        } else if target_idx > self.cursor {
            // Walk forward from self.cursor + 1 up to target_idx, applying `after`.
            for i in (self.cursor + 1)..=target_idx {
                let entry = &self.history[i];
                for delta in &entry.doc_deltas {
                    apply_doc_ref(&mut self.docs, &delta.path, delta.after.clone());
                    changed.insert(delta.path.clone());
                }
            }
        }

        self.cursor = target_idx;
        let target_meta = self.history[target_idx].meta_after.clone();
        self.meta = target_meta.clone();
        self.rev += 1;
        let checkpoint = self.history[target_idx].summary();

        Some(HistoryRestoreOutcome {
            rev: self.rev,
            cursor: self.cursor,
            checkpoint,
            meta: target_meta,
            changed_paths: changed.into_iter().collect(),
        })
    }
}

fn apply_doc_ref(docs: &mut BTreeMap<String, DocRef>, path: &str, next: Option<DocRef>) {
    match next {
        Some(doc) => {
            docs.insert(path.to_string(), doc);
        }
        None => {
            docs.remove(path);
        }
    }
}

impl WorkspaceReader for WorkspaceDocumentStore {
    fn read_bytes(&self, path: &str) -> Option<Arc<[u8]>> {
        let norm = normalize_doc_path(path).ok()?;
        let doc = self.docs.get(&norm)?;
        self.blobs.get(&doc.sha256)
    }

    fn read_text(&self, path: &str) -> Option<String> {
        let bytes = self.read_bytes(path)?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    fn doc_ref(&self, path: &str) -> Option<&DocRef> {
        let norm = normalize_doc_path(path).ok()?;
        self.docs.get(&norm)
    }

    fn exists(&self, path: &str) -> bool {
        normalize_doc_path(path)
            .ok()
            .is_some_and(|norm| self.docs.contains_key(&norm))
    }

    fn list_prefix(&self, prefix: &str) -> Vec<(String, DocRef)> {
        let clean = prefix.trim_start_matches('/');
        self.docs
            .iter()
            .filter(|(k, _)| k.starts_with(clean))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    fn text_map_under(&self, prefix: &str) -> BTreeMap<String, String> {
        let clean = prefix.trim_start_matches('/');
        let mut out = BTreeMap::new();
        for (path, doc) in &self.docs {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.blobs.get(&doc.sha256) {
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
        for (path, doc) in &self.docs {
            if let Some(rel) = path.strip_prefix(clean) {
                if let Some(bytes) = self.blobs.get(&doc.sha256) {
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
