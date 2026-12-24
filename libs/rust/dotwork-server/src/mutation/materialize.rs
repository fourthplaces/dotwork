//! Phase 1.5 Input Materialization (`MaterializedPlanInputs`).
//!
//! All read-side I/O needed by pure Phase 2/3 planners (spilled CAS blobs, external Brushwork
//! painting files, wall-clock timestamps, deterministic ID seeds, and dual-`code/` physical
//! existence bits) is captured ONCE here BEFORE pure planning runs. Pure planners operate
//! strictly on an immutable [`MaterializedPlanInputs`] snapshot (verifiable with disk access
//! denied — Gate B18!).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dotwork_workspace_core::{CodeAssetPath, WorkspaceDocKey, WorkspacePath};

/// Physical existence snapshot for BOTH root and nested `code/` ambiguity candidates
/// (`live_draft.rs:716–740`), captured under `SessionWriteGuard` before planning and
/// re-verified under host-global `SortedPhysicalDestGuards` in Phase 4 (Gate B10).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DualCodeExistence {
    pub root_candidate_exists: bool,
    pub nested_code_candidate_exists: bool,
}

impl DualCodeExistence {
    pub fn is_ambiguous(&self) -> bool {
        self.root_candidate_exists && self.nested_code_candidate_exists
    }
}

/// Immutable path existence inventory used during canonicalization and Phase 2–3 planning.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathExistenceSnapshot {
    pub workspace_paths: BTreeSet<WorkspacePath>,
    pub dual_code_candidates: BTreeMap<CodeAssetPath, DualCodeExistence>,
}

impl PathExistenceSnapshot {
    pub fn exists_in_workspace(&self, path: &WorkspacePath) -> bool {
        self.workspace_paths.contains(path)
    }

    pub fn dual_code_state(&self, code_path: &CodeAssetPath) -> Option<&DualCodeExistence> {
        self.dual_code_candidates.get(code_path)
    }
}

/// Deterministic, pure ID allocator seeded before pure planning (eliminating random/clock
/// side effects inside Phase 2–3 planners).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeterministicIdAlloc {
    prefix: String,
    next_seq: u64,
}

impl DeterministicIdAlloc {
    pub fn new(prefix: impl Into<String>, start_seq: u64) -> Self {
        Self {
            prefix: prefix.into(),
            next_seq: start_seq,
        }
    }

    pub fn next_id(&mut self) -> String {
        let id = format!("{}-{}", self.prefix, self.next_seq);
        self.next_seq = self.next_seq.saturating_add(1);
        id
    }

    pub fn peek_next_seq(&self) -> u64 {
        self.next_seq
    }
}

/// Signal returned by a pure Phase 2/3 planner if it discovers a blob SHA or external asset
/// path that was not yet pre-loaded into [`MaterializedPlanInputs`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NeedsMaterialization {
    pub missing_blob_shas: BTreeSet<String>,
    pub missing_external_files: BTreeSet<PathBuf>,
    pub missing_dual_code_paths: BTreeSet<CodeAssetPath>,
}

impl NeedsMaterialization {
    pub fn is_empty(&self) -> bool {
        self.missing_blob_shas.is_empty()
            && self.missing_external_files.is_empty()
            && self.missing_dual_code_paths.is_empty()
    }
}

/// Immutable input bundle materialized in Phase 1.5 and passed read-only into pure Phase 2–3
/// planners. Guarantees ZERO `std::fs::read` or `SystemTime::now()` calls inside planning!
#[derive(Debug, Clone)]
pub struct MaterializedPlanInputs {
    pub authority_instance_id: String,
    pub now_ms: u64,
    pub id_seed_seq: u64,
    pub path_existence: PathExistenceSnapshot,
    pub blobs: BTreeMap<String, Arc<[u8]>>,
    pub external_files: BTreeMap<PathBuf, Arc<[u8]>>,
    pub doc_keys: BTreeSet<WorkspaceDocKey>,
}

impl MaterializedPlanInputs {
    pub fn new(
        authority_instance_id: impl Into<String>,
        now_ms: u64,
        id_seed_seq: u64,
        path_existence: PathExistenceSnapshot,
    ) -> Self {
        Self {
            authority_instance_id: authority_instance_id.into(),
            now_ms,
            id_seed_seq,
            path_existence,
            blobs: BTreeMap::new(),
            external_files: BTreeMap::new(),
            doc_keys: BTreeSet::new(),
        }
    }

    pub fn with_blob(mut self, sha256: impl Into<String>, bytes: Arc<[u8]>) -> Self {
        self.blobs.insert(sha256.into(), bytes);
        self
    }

    pub fn with_external_file(mut self, path: impl Into<PathBuf>, bytes: Arc<[u8]>) -> Self {
        self.external_files.insert(path.into(), bytes);
        self
    }

    /// Pure blob lookup — NEVER touches the filesystem!
    pub fn blob(&self, sha256: &str) -> Option<&Arc<[u8]>> {
        self.blobs.get(sha256)
    }

    /// Pure external file lookup (e.g., Brushwork painting asset) — NEVER touches the filesystem!
    pub fn external_file(&self, path: &Path) -> Option<&Arc<[u8]>> {
        self.external_files.get(path)
    }

    pub fn id_allocator(&self, prefix: impl Into<String>) -> DeterministicIdAlloc {
        DeterministicIdAlloc::new(prefix, self.id_seed_seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materialized_plan_inputs_serves_blobs_files_and_ids_purely_without_disk_io() {
        let mut existence = PathExistenceSnapshot::default();
        let ws_pc = WorkspacePath::parse("pc/card.pc").unwrap();
        existence.workspace_paths.insert(ws_pc.clone());
        let code_app = CodeAssetPath::from_raw_compiler_import("./code/app.ts").unwrap();
        existence.dual_code_candidates.insert(
            code_app.clone(),
            DualCodeExistence {
                root_candidate_exists: true,
                nested_code_candidate_exists: false,
            },
        );

        // Deliberately point external file at a non-existent path to prove zero filesystem reads!
        let fake_brushwork_path = PathBuf::from("/nonexistent-gate-b18/brushwork/hero.dwpt");
        let inputs = MaterializedPlanInputs::new("auth-boot-1", 1_700_000_000_000, 42, existence)
            .with_blob("abc123", Arc::from(&b"spilled-bytes"[..]))
            .with_external_file(fake_brushwork_path.clone(), Arc::from(&b"dwpt-v1"[..]));

        assert_eq!(inputs.now_ms, 1_700_000_000_000);
        assert!(inputs.path_existence.exists_in_workspace(&ws_pc));
        assert!(!inputs
            .path_existence
            .dual_code_state(&code_app)
            .unwrap()
            .is_ambiguous());
        assert_eq!(
            inputs.blob("abc123").map(|b| b.as_ref()),
            Some(&b"spilled-bytes"[..])
        );
        assert_eq!(
            inputs.external_file(&fake_brushwork_path).map(|b| b.as_ref()),
            Some(&b"dwpt-v1"[..])
        );

        let mut alloc = inputs.id_allocator("tx");
        assert_eq!(alloc.next_id(), "tx-42");
        assert_eq!(alloc.next_id(), "tx-43");
        assert_eq!(alloc.peek_next_seq(), 44);
    }
}
