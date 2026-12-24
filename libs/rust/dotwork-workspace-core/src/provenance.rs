//! Beat-owned immutable provenance types for `dotwork-workspace-core`.
//!
//! Moving host-disk publication state, per-beat disk baselines, and hydrated metadata conflict
//! provenance **directly inside `HistoryBeat`** eliminates the external `Session` side-maps that
//! historically drifted across compaction, forks, rollbacks, and restart hydration.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::paths::WorkspacePath;

/// Compute lowercase hex SHA-256 of arbitrary bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Explicit host-disk publication state for a non-`.pc` workspace path at a beat.
/// Absence of a path in `BeatProvenance::host_disk` represents `Inherited` (walk earlier beats).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostDiskState {
    /// Exact bytes published to `canonical_dst` on host disk at this beat.
    Published {
        canonical_dst: String,
        bytes_sha256: String,
        bytes: Arc<[u8]>,
    },
    /// File was explicitly deleted from `canonical_dst` on host disk at this beat.
    PublishedDeleted { canonical_dst: String },
    /// File was mutated ONLY in memory (e.g. `write_code_file`), never published to host disk.
    /// Restoring this beat MUST NOT overwrite or delete host disk!
    MemoryOnly,
}

impl HostDiskState {
    pub fn published(canonical_dst: impl Into<String>, bytes: impl Into<Arc<[u8]>>) -> Self {
        let bytes = bytes.into();
        let bytes_sha256 = sha256_hex(&bytes);
        Self::Published {
            canonical_dst: canonical_dst.into(),
            bytes_sha256,
            bytes,
        }
    }

    pub fn published_deleted(canonical_dst: impl Into<String>) -> Self {
        Self::PublishedDeleted {
            canonical_dst: canonical_dst.into(),
        }
    }
}

/// One unresolved 3-way metadata conflict recorded when hydrating or composing a Take.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetaConflict {
    pub path: String,
    pub reason: String,
}

/// Explicit tri-state hydrated metadata conflict provenance stored directly on a Take beat.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConflictProvenance {
    /// Inherit effective conflicts from the nearest ancestor beat on this Take branch.
    #[default]
    Inherited,
    /// Explicit set of unresolved conflicts attached at this beat (non-empty).
    Unresolved { conflicts: Vec<MetaConflict> },
    /// Explicit resolution tombstone: all prior conflicts on this branch were confirmed/resolved
    /// against `acknowledged_main_meta`. Stops ancestor inheritance permanently (including across
    /// compaction and restarts) and re-anchors future 3-way conflict checks onto the acknowledged
    /// `main` snapshot so re-preparing Keep never recreates an already-resolved conflict unless
    /// `main` advances again!
    ResolvedTombstone {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        acknowledged_main_meta: Option<crate::history::ProjectMetaState>,
    },
}

/// Immutable provenance bundle owned directly by [`crate::history::HistoryBeat`].
///
/// Because every beat carries its own provenance inside the DAG:
/// - `rollback_take` / `rollback_main` automatically revert provenance atomically with the beat;
/// - `compact` transfers provenance onto surviving boundary beats in one pure function;
/// - SQLite WAL persistence serializes beat + provenance in one ACID row!
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BeatProvenance {
    pub host_disk: BTreeMap<WorkspacePath, HostDiskState>,
    pub disk_baselines: BTreeMap<WorkspacePath, String>,
    pub meta_conflicts: ConflictProvenance,
}
