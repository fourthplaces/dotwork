//! Single ACID SQLite WAL ledger replacing hand-rolled `head.json`, JSONL tails,
//! `draft_scopes.json`, `draft_meta.json`, and multi-file 2PC manifests.
//!
//! Every commit persists content-addressed blobs, tree snapshots, beats + beat-owned
//! [`BeatProvenance`] (`host_disk`, `disk_baselines`, `meta_conflicts`), refs, [`Reconciler`]
//! state (`PcIncarnationHistory`, locks, leases, entries), staged drafts, and prepared Keep
//! receipts inside ONE SQLite WAL `IMMEDIATE` transaction (`PRAGMA synchronous = FULL`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use dotwork_workspace_core::{
    sha256_hex, BeatKind, BeatProvenance, ConflictProvenance, HistoryBeat, HistoryGraph, HistoryOp,
    HostDiskState, ProjectMetaState, Reconciler, SerializedReceipt, TreeSnapshot, WorkspacePath,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::error::StoreError;
use crate::publisher::HostPublishOp;

const LEDGER_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS workspace_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS blobs (
    sha256 TEXT PRIMARY KEY,
    bytes BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS trees (
    sha256 TEXT PRIMARY KEY,
    docs_json TEXT NOT NULL,
    meta_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS beats (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT UNIQUE NOT NULL,
    parent_id TEXT,
    merge_parents_json TEXT NOT NULL,
    external_ref TEXT,
    rev INTEGER NOT NULL,
    at_ms INTEGER NOT NULL,
    author TEXT NOT NULL,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    bookmarked INTEGER NOT NULL,
    ops_json TEXT NOT NULL,
    meta_before_json TEXT NOT NULL,
    meta_after_json TEXT NOT NULL,
    tree_sha256 TEXT NOT NULL,
    compacted_parent_hops INTEGER NOT NULL,
    compacted_ancestors_json TEXT NOT NULL,
    host_disk_json TEXT NOT NULL,
    disk_baselines_json TEXT NOT NULL,
    meta_conflicts_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS refs (
    name TEXT PRIMARY KEY,
    beat_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reconciler_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    state_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS staged_drafts (
    proposal_id TEXT PRIMARY KEY,
    status TEXT NOT NULL,
    receipt_json TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS prepared_keeps (
    ref_name TEXT PRIMARY KEY,
    receipt_json TEXT NOT NULL,
    draft_beat_id TEXT NOT NULL,
    effective_review_sha256 TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS pending_publish_batches (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    batch_id TEXT UNIQUE NOT NULL,
    ops_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum PersistedHostDiskState {
    Published {
        canonical_dst: String,
        bytes_sha256: String,
    },
    PublishedDeleted {
        canonical_dst: String,
    },
    MemoryOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedStagedDraft {
    pub proposal_id: String,
    pub status: String,
    pub receipt: SerializedReceipt,
    pub payload_json: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedPreparedKeep {
    pub ref_name: String,
    pub receipt: SerializedReceipt,
    pub draft_beat_id: String,
    pub effective_review_sha256: String,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPublishBatch {
    pub batch_id: String,
    pub ops: Vec<HostPublishOp>,
    pub created_at_ms: u64,
}

#[derive(Debug)]
pub struct LoadedLedgerState {
    pub workspace_id: String,
    pub canonical_root: String,
    pub graph: HistoryGraph,
    pub reconciler: Reconciler,
    pub staged_drafts: BTreeMap<String, PersistedStagedDraft>,
    pub prepared_keeps: BTreeMap<String, PersistedPreparedKeep>,
    pub pending_publish_batches: Vec<PendingPublishBatch>,
}

/// Single SQLite WAL connection owning the workspace ledger.
pub struct SqliteLedger {
    conn: Connection,
}

impl SqliteLedger {
    /// Open or create the SQLite WAL ledger at `db_path` and apply idempotent schema migrations.
    pub fn open(db_path: impl AsRef<Path>) -> Result<Self, StoreError> {
        if let Some(parent) = db_path.as_ref().parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        Self::from_connection(conn)
    }

    /// Open an in-memory SQLite ledger (for fast deterministic tests).
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        conn.execute_batch(LEDGER_SCHEMA)?;
        Ok(Self { conn })
    }

    /// Returns `true` if a persisted workspace snapshot already exists in this ledger.
    pub fn is_initialized(&self) -> Result<bool, StoreError> {
        let found: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM workspace_meta WHERE key = 'workspace_id'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// Atomically persist the complete workspace state (blobs, trees, beats + beat-owned
    /// provenance, refs, reconciler, staged drafts, prepared keeps) AND an optional transactional
    /// host-disk publish outbox batch inside ONE SQLite WAL `IMMEDIATE` transaction.
    pub fn save_all(
        &mut self,
        workspace_id: &str,
        canonical_root: &str,
        graph: &HistoryGraph,
        reconciler: &Reconciler,
        staged_drafts: &BTreeMap<String, PersistedStagedDraft>,
        prepared_keeps: &BTreeMap<String, PersistedPreparedKeep>,
    ) -> Result<(), StoreError> {
        self.save_all_with_outbox(
            workspace_id,
            canonical_root,
            graph,
            reconciler,
            staged_drafts,
            prepared_keeps,
            None,
        )
    }

    /// Single ACID commit point writing BOTH workspace state AND a pending host-disk publish
    /// outbox entry in ONE SQLite WAL `IMMEDIATE` transaction (`PRAGMA synchronous = FULL`).
    #[allow(clippy::too_many_arguments)]
    pub fn save_all_with_outbox(
        &mut self,
        workspace_id: &str,
        canonical_root: &str,
        graph: &HistoryGraph,
        reconciler: &Reconciler,
        staged_drafts: &BTreeMap<String, PersistedStagedDraft>,
        prepared_keeps: &BTreeMap<String, PersistedPreparedKeep>,
        outbox_batch: Option<(&str, &[HostPublishOp], u64)>,
    ) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        // 1. Insert any missing content-addressed blobs (both workspace docs AND host_disk bytes)
        // and garbage-collect compacted-away blobs no longer referenced by any surviving tree,
        // beat op, or host-disk provenance (`C6 P2-03`).
        let mut live_blob_shas: std::collections::BTreeSet<String> =
            std::collections::BTreeSet::new();
        {
            let mut stmt =
                tx.prepare_cached("INSERT OR IGNORE INTO blobs (sha256, bytes) VALUES (?1, ?2)")?;
            for (sha, bytes) in graph.blobs_iter() {
                live_blob_shas.insert(sha.clone());
                stmt.execute(params![sha, bytes.as_ref()])?;
            }
            for beat in graph.beats() {
                for state in beat.provenance.host_disk.values() {
                    if let HostDiskState::Published {
                        bytes_sha256,
                        bytes,
                        ..
                    } = state
                    {
                        live_blob_shas.insert(bytes_sha256.clone());
                        stmt.execute(params![bytes_sha256, bytes.as_ref()])?;
                    }
                }
            }
        }
        {
            let existing_shas: Vec<String> = {
                let mut stmt = tx.prepare_cached("SELECT sha256 FROM blobs")?;
                let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r?);
                }
                out
            };
            let mut del_stmt = tx.prepare_cached("DELETE FROM blobs WHERE sha256 = ?1")?;
            for sha in existing_shas {
                if !live_blob_shas.contains(&sha) {
                    del_stmt.execute(params![sha])?;
                }
            }
        }

        // 2. Replace trees, beats, refs, reconciler, staged_drafts, prepared_keeps, and meta atomically.
        tx.execute("DELETE FROM trees", [])?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO trees (sha256, docs_json, meta_json) VALUES (?1, ?2, ?3)",
            )?;
            for (sha, tree) in graph.trees_iter() {
                let docs_json = serde_json::to_string(&tree.docs)?;
                let meta_json = serde_json::to_string(&tree.meta)?;
                stmt.execute(params![sha, docs_json, meta_json])?;
            }
        }

        tx.execute("DELETE FROM beats", [])?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO beats (
                    id, parent_id, merge_parents_json, external_ref, rev, at_ms, author, kind,
                    label, bookmarked, ops_json, meta_before_json, meta_after_json, tree_sha256,
                    compacted_parent_hops, compacted_ancestors_json, host_disk_json,
                    disk_baselines_json, meta_conflicts_json
                ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            )?;
            for b in graph.beats() {
                let persisted_hd: BTreeMap<&WorkspacePath, PersistedHostDiskState> = b
                    .provenance
                    .host_disk
                    .iter()
                    .map(|(k, v)| {
                        let pv = match v {
                            HostDiskState::Published {
                                canonical_dst,
                                bytes_sha256,
                                ..
                            } => PersistedHostDiskState::Published {
                                canonical_dst: canonical_dst.clone(),
                                bytes_sha256: bytes_sha256.clone(),
                            },
                            HostDiskState::PublishedDeleted { canonical_dst } => {
                                PersistedHostDiskState::PublishedDeleted {
                                    canonical_dst: canonical_dst.clone(),
                                }
                            }
                            HostDiskState::MemoryOnly => PersistedHostDiskState::MemoryOnly,
                        };
                        (k, pv)
                    })
                    .collect();

                stmt.execute(params![
                    b.id,
                    b.parent_id,
                    serde_json::to_string(&b.merge_parents)?,
                    b.external_ref,
                    b.rev as i64,
                    b.at_ms as i64,
                    b.author,
                    serde_json::to_string(&b.kind)?,
                    b.label,
                    if b.bookmarked { 1i64 } else { 0i64 },
                    serde_json::to_string(&b.ops)?,
                    serde_json::to_string(&b.meta_before)?,
                    serde_json::to_string(&b.meta_after)?,
                    b.tree_sha256,
                    b.compacted_parent_hops as i64,
                    serde_json::to_string(&b.compacted_ancestors)?,
                    serde_json::to_string(&persisted_hd)?,
                    serde_json::to_string(&b.provenance.disk_baselines)?,
                    serde_json::to_string(&b.provenance.meta_conflicts)?,
                ])?;
            }
        }

        tx.execute("DELETE FROM refs", [])?;
        {
            let mut stmt = tx.prepare_cached("INSERT INTO refs (name, beat_id) VALUES (?1, ?2)")?;
            for (name, beat_id) in graph.refs() {
                stmt.execute(params![name, beat_id])?;
            }
        }

        let rec_json = serde_json::to_string(reconciler)?;
        tx.execute(
            "INSERT INTO reconciler_state (id, state_json) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET state_json = excluded.state_json",
            params![rec_json],
        )?;

        tx.execute("DELETE FROM staged_drafts", [])?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO staged_drafts (proposal_id, status, receipt_json, payload_json, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for draft in staged_drafts.values() {
                stmt.execute(params![
                    draft.proposal_id,
                    draft.status,
                    serde_json::to_string(&draft.receipt)?,
                    draft.payload_json,
                    draft.created_at_ms as i64,
                ])?;
            }
        }

        tx.execute("DELETE FROM prepared_keeps", [])?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO prepared_keeps (ref_name, receipt_json, draft_beat_id, effective_review_sha256, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for pk in prepared_keeps.values() {
                stmt.execute(params![
                    pk.ref_name,
                    serde_json::to_string(&pk.receipt)?,
                    pk.draft_beat_id,
                    pk.effective_review_sha256,
                    pk.updated_at_ms as i64,
                ])?;
            }
        }

        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO workspace_meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?;
            let meta_pairs = [
                ("schema_version", "2".to_string()),
                ("workspace_id", workspace_id.to_string()),
                ("canonical_root", canonical_root.to_string()),
                ("rev", graph.rev().to_string()),
                ("next_seq", graph.next_seq().to_string()),
                ("live_beat_id", graph.live_beat_id().to_string()),
                ("live_tree_sha256", graph.live_tree_sha256().to_string()),
                ("undo_cursor", graph.undo_cursor().to_string()),
                (
                    "undo_stack_json",
                    serde_json::to_string(graph.undo_stack())?,
                ),
            ];
            for (k, v) in meta_pairs {
                stmt.execute(params![k, v])?;
            }
        }

        if let Some((batch_id, ops, created_at_ms)) = outbox_batch {
            if !ops.is_empty() {
                tx.execute(
                    "INSERT OR REPLACE INTO pending_publish_batches (batch_id, ops_json, created_at_ms)
                     VALUES (?1, ?2, ?3)",
                    params![batch_id, serde_json::to_string(ops)?, created_at_ms as i64],
                )?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    /// Delete a committed host-publish outbox batch ONLY after `HostDiskPublisher` has settled
    /// every operation on disk.
    pub fn mark_publish_batch_complete(&mut self, batch_id: &str) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM pending_publish_batches WHERE batch_id = ?1",
            params![batch_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Load and cryptographically verify the complete workspace state from SQLite.
    pub fn load_all(&self) -> Result<Option<LoadedLedgerState>, StoreError> {
        if !self.is_initialized()? {
            return Ok(None);
        }

        let mut meta_map: BTreeMap<String, String> = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT key, value FROM workspace_meta")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for r in rows {
                let (k, v) = r?;
                meta_map.insert(k, v);
            }
        }

        let req_meta = |key: &str| -> Result<String, StoreError> {
            meta_map
                .get(key)
                .cloned()
                .ok_or_else(|| StoreError::CorruptState(format!("missing workspace_meta.{key}")))
        };

        let workspace_id = req_meta("workspace_id")?;
        let canonical_root = req_meta("canonical_root")?;
        let rev: u64 = req_meta("rev")?
            .parse()
            .map_err(|_| StoreError::CorruptState("invalid rev".into()))?;
        let next_seq: u64 = req_meta("next_seq")?
            .parse()
            .map_err(|_| StoreError::CorruptState("invalid next_seq".into()))?;
        let live_beat_id = req_meta("live_beat_id")?;
        let live_tree_sha256 = req_meta("live_tree_sha256")?;
        let undo_cursor: usize = req_meta("undo_cursor")?
            .parse()
            .map_err(|_| StoreError::CorruptState("invalid undo_cursor".into()))?;
        let undo_stack: Vec<String> = serde_json::from_str(&req_meta("undo_stack_json")?)?;

        // Load all content-addressed blobs & verify SHA-256 integrity.
        let mut blobs_vec: Vec<(String, Vec<u8>)> = Vec::new();
        let mut blob_lookup: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT sha256, bytes FROM blobs")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
            })?;
            for r in rows {
                let (sha, raw) = r?;
                let actual = sha256_hex(&raw);
                if actual != sha {
                    return Err(StoreError::CorruptState(format!(
                        "blob hash mismatch: expected {sha}, got {actual}"
                    )));
                }
                blob_lookup.insert(sha.clone(), Arc::from(raw.as_slice()));
                blobs_vec.push((sha, raw));
            }
        }

        // Load trees.
        let mut trees_vec: Vec<(String, TreeSnapshot)> = Vec::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT sha256, docs_json, meta_json FROM trees")?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for r in rows {
                let (sha, docs_json, meta_json) = r?;
                let docs = serde_json::from_str(&docs_json)?;
                let meta = serde_json::from_str(&meta_json)?;
                trees_vec.push((sha, TreeSnapshot { docs, meta }));
            }
        }

        // Load beats in insertion order (`ORDER BY seq ASC`) with full beat-owned provenance.
        let mut beats_vec: Vec<HistoryBeat> = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, parent_id, merge_parents_json, external_ref, rev, at_ms, author, kind,
                        label, bookmarked, ops_json, meta_before_json, meta_after_json, tree_sha256,
                        compacted_parent_hops, compacted_ancestors_json, host_disk_json,
                        disk_baselines_json, meta_conflicts_json
                 FROM beats ORDER BY seq ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, String>(12)?,
                    row.get::<_, String>(13)?,
                    row.get::<_, i64>(14)?,
                    row.get::<_, String>(15)?,
                    row.get::<_, String>(16)?,
                    row.get::<_, String>(17)?,
                    row.get::<_, String>(18)?,
                ))
            })?;
            for r in rows {
                let (
                    id,
                    parent_id,
                    merge_parents_json,
                    external_ref,
                    b_rev,
                    at_ms,
                    author,
                    kind_json,
                    label,
                    bookmarked_i,
                    ops_json,
                    meta_before_json,
                    meta_after_json,
                    tree_sha256,
                    compacted_parent_hops,
                    compacted_ancestors_json,
                    host_disk_json,
                    disk_baselines_json,
                    meta_conflicts_json,
                ) = r?;

                let persisted_hd: BTreeMap<WorkspacePath, PersistedHostDiskState> =
                    serde_json::from_str(&host_disk_json)?;
                let mut host_disk = BTreeMap::new();
                for (path, pv) in persisted_hd {
                    let state = match pv {
                        PersistedHostDiskState::Published {
                            canonical_dst,
                            bytes_sha256,
                        } => {
                            let bytes = blob_lookup.get(&bytes_sha256).cloned().ok_or_else(|| {
                                StoreError::CorruptState(format!(
                                    "missing host_disk blob `{bytes_sha256}` for beat `{id}`"
                                ))
                            })?;
                            HostDiskState::Published {
                                canonical_dst,
                                bytes_sha256,
                                bytes,
                            }
                        }
                        PersistedHostDiskState::PublishedDeleted { canonical_dst } => {
                            HostDiskState::PublishedDeleted { canonical_dst }
                        }
                        PersistedHostDiskState::MemoryOnly => HostDiskState::MemoryOnly,
                    };
                    host_disk.insert(path, state);
                }

                let disk_baselines: BTreeMap<WorkspacePath, String> =
                    serde_json::from_str(&disk_baselines_json)?;
                let meta_conflicts: ConflictProvenance =
                    serde_json::from_str(&meta_conflicts_json)?;
                let merge_parents: Vec<String> = serde_json::from_str(&merge_parents_json)?;
                let kind: BeatKind = serde_json::from_str(&kind_json)?;
                let ops: Vec<HistoryOp> = serde_json::from_str(&ops_json)?;
                let meta_before: ProjectMetaState = serde_json::from_str(&meta_before_json)?;
                let meta_after: ProjectMetaState = serde_json::from_str(&meta_after_json)?;
                let compacted_ancestors: BTreeSet<String> =
                    serde_json::from_str(&compacted_ancestors_json)?;

                beats_vec.push(HistoryBeat {
                    id,
                    parent_id,
                    merge_parents,
                    external_ref,
                    rev: b_rev as u64,
                    at_ms: at_ms as u64,
                    author,
                    kind,
                    label,
                    bookmarked: bookmarked_i != 0,
                    ops,
                    meta_before,
                    meta_after,
                    tree_sha256,
                    compacted_parent_hops: compacted_parent_hops as usize,
                    compacted_ancestors,
                    provenance: BeatProvenance {
                        host_disk,
                        disk_baselines,
                        meta_conflicts,
                    },
                });
            }
        }

        // Load refs.
        let mut refs: BTreeMap<String, String> = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT name, beat_id FROM refs")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for r in rows {
                let (n, b) = r?;
                refs.insert(n, b);
            }
        }

        // Load reconciler.
        let rec_json: String = self.conn.query_row(
            "SELECT state_json FROM reconciler_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        let reconciler: Reconciler = serde_json::from_str(&rec_json)?;

        // Load staged drafts.
        let mut staged_drafts = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT proposal_id, status, receipt_json, payload_json, created_at_ms FROM staged_drafts",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })?;
            for r in rows {
                let (proposal_id, status, receipt_json, payload_json, created_at_ms) = r?;
                let receipt: SerializedReceipt = serde_json::from_str(&receipt_json)?;
                staged_drafts.insert(
                    proposal_id.clone(),
                    PersistedStagedDraft {
                        proposal_id,
                        status,
                        receipt,
                        payload_json,
                        created_at_ms: created_at_ms as u64,
                    },
                );
            }
        }

        // Load prepared keeps.
        let mut prepared_keeps = BTreeMap::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT ref_name, receipt_json, draft_beat_id, effective_review_sha256, updated_at_ms FROM prepared_keeps",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })?;
            for r in rows {
                let (ref_name, receipt_json, draft_beat_id, effective_review_sha256, updated_at_ms) =
                    r?;
                let receipt: SerializedReceipt = serde_json::from_str(&receipt_json)?;
                prepared_keeps.insert(
                    ref_name.clone(),
                    PersistedPreparedKeep {
                        ref_name,
                        receipt,
                        draft_beat_id,
                        effective_review_sha256,
                        updated_at_ms: updated_at_ms as u64,
                    },
                );
            }
        }

        // Load pending transactional publish outbox batches in exact commit order.
        let mut pending_publish_batches = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT batch_id, ops_json, created_at_ms FROM pending_publish_batches ORDER BY seq ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?;
            for r in rows {
                let (batch_id, ops_json, created_at_ms) = r?;
                let ops: Vec<HostPublishOp> = serde_json::from_str(&ops_json)?;
                pending_publish_batches.push(PendingPublishBatch {
                    batch_id,
                    ops,
                    created_at_ms: created_at_ms as u64,
                });
            }
        }

        let graph = HistoryGraph::from_persisted_parts(
            blobs_vec,
            trees_vec,
            beats_vec,
            refs,
            live_beat_id,
            live_tree_sha256,
            undo_stack,
            undo_cursor,
            rev,
            next_seq,
        )?;

        Ok(Some(LoadedLedgerState {
            workspace_id,
            canonical_root,
            graph,
            reconciler,
            staged_drafts,
            prepared_keeps,
            pending_publish_batches,
        }))
    }
}
