//! Complete 13-Planner Mutation Inventory & Phase 5 Coordinator Entrypoints
//! (Contract 1.2, `docs/plans/clean-room-organ-blueprint.md` Section 3).
//!
//! Every writer in `dotwork-server` maps to one explicit planner family:
//! 1. `ReconcilePlan` · 2. `WorkspaceTxPlan` · 3. `KeepTakePlan` · 4. `ComposeHistoryPlan`
//! 5. `NavigateMainPlan` (+ `refresh_from_cas`) · 6. `ExternalObservePlan` · 7. `StreamCommitPlan`
//! 8. `DesignCatalogPlan` · 9. `CompactionPlan` · 10. `GitHistoryImportPlan`
//! 11. `HistoryAnnotationPlan` · 12. `CollaborationStatePlan` · 13. `ArtifactStorePlan`
//! + `SameBackingSavePlan` / `RemoteArchiveExport`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dotwork_workspace_core::{Invalidation, VisibilityUnion};
use dotwork_workspace_store::{
    acquire_persist_lock, acquire_physical_dest_locks, canonical_or_absolute,
    create_dir_all_durable, fsync_dir_checked, sha256_hex, write_file_synced, StartupDisposition,
};
use serde_json::{json, Value};

use crate::history_engine::store::{GraphHistoryStore, MAIN_REF};
use crate::reconciler::DeferredBatch;
use crate::sessions::{SessionDesign, SessionStore};

/// Closed enumeration of all 13 planner families + archive/save boundaries (Contract 1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MutationPlannerKind {
    ReconcilePlan,
    WorkspaceTxPlan,
    KeepTakePlan,
    ComposeHistoryPlan,
    NavigateMainPlan,
    ExternalObservePlan,
    StreamCommitPlan,
    DesignCatalogPlan,
    CompactionPlan,
    GitHistoryImportPlan,
    HistoryAnnotationPlan,
    CollaborationStatePlan,
    ArtifactStorePlan,
    SameBackingSavePlan,
    RemoteArchiveExport,
}

impl MutationPlannerKind {
    /// True iff this planner family is a CAS-Head-Owned Operation that checks & bumps
    /// `cas_generation` under `PersistDirGuard` (Contract 1.2).
    pub fn is_cas_head_owned(&self) -> bool {
        matches!(
            self,
            Self::KeepTakePlan
                | Self::ComposeHistoryPlan
                | Self::NavigateMainPlan
                | Self::CompactionPlan
                | Self::GitHistoryImportPlan
                | Self::HistoryAnnotationPlan
        )
    }

    /// True iff journaled host or CAS writes under this planner require `PersistDirGuard`.
    pub fn requires_persist_lock_for_host_or_cas(&self) -> bool {
        !matches!(
            self,
            Self::CollaborationStatePlan | Self::ArtifactStorePlan | Self::RemoteArchiveExport
        )
    }
}

/// Planner #1 (`ReconcilePlan`): replay expired deferred batches drained by the Unified Deadline
/// Timer (Phase 5 flip from raw `coordination.rs:312`).
pub fn replay_deferred_via_reconcile_plan(
    store: &SessionStore,
    session_id: &str,
    deferred: Vec<DeferredBatch>,
) -> Result<usize, String> {
    if deferred.is_empty() {
        return Ok(0);
    }
    let count = deferred.len();
    let _ = store.replay_deferred_batches_pub(session_id, deferred)?;
    Ok(count)
}

/// Planner #5 (`NavigateMainPlan` paired recovery): explicit non-clobbering `session.refresh_from_cas`
/// (Contract 2.2 Rule 1, Gate E2).
///
/// When an already-hydrated session fails a CAS-head-owned write with `StaleCasGen` ("updated by
/// another session"), the caller invokes `refresh_from_cas` to explicitly reload the latest locked
/// `head.json` generation and Takes WITHOUT closing/reopening the session or clobbering unsaved
/// host edits!
pub fn execute_refresh_from_cas(
    store: &SessionStore,
    session_id: &str,
) -> Result<Value, String> {
    let (generation, rev, grafted_refs, resumed_main, outbox) = {
        let mut guard = store.write_session(session_id)?;
        let s = &mut *guard;
        let Some(anchor) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            return Ok(json!({
                "ok": true,
                "refreshed": false,
                "reason": "no_persist_anchor",
                "rev": s.rev,
            }));
        };
        let dir = crate::sessions::live_draft_persist_dir_pub(&anchor);
        let lock = acquire_persist_lock(&dir)?;
        if !dir.join("head.json").is_file() {
            s.persisted_draft_head_exists = false;
            s.persisted_drafts_hydrated = false;
            s.persisted_draft_generation = 0;
            return Ok(json!({
                "ok": true,
                "refreshed": false,
                "reason": "no_head_json",
                "rev": s.rev,
            }));
        }
        // Reset hydration flags under SessionWriteGuard + PersistDirGuard so the canonical loader
        // re-reads the latest locked generation cleanly (exact-hash resume if untouched, or
        // non-clobbering sibling Take graft if main diverged!).
        let prev_gen = s.persisted_draft_generation;
        s.persisted_drafts_hydrated = false;
        s.persisted_draft_head_exists = false;
        let disp = match store.run_phase05_refresh_locked(s, &dir, &lock) {
            Ok(d) => d,
            Err(err) => {
                // Restore prior state on read error (fail closed!).
                s.persisted_draft_generation = prev_gen;
                s.persisted_drafts_hydrated = true;
                s.persisted_draft_head_exists = true;
                return Err(err);
            }
        };
        let (gen_out, grafted, resumed) = match disp {
            StartupDisposition::ResumedExact { generation } => (generation, Vec::new(), true),
            StartupDisposition::ReconstructedOfflineDisk {
                persisted_generation,
                grafted_take_refs,
            } => (persisted_generation, grafted_take_refs, false),
            StartupDisposition::FreshNoHead => (0, Vec::new(), false),
            StartupDisposition::CorruptStore { error } => return Err(error),
        };
        s.outbox.enqueue_invalidation(Invalidation::RefChanged {
            ref_name: MAIN_REF.to_string(),
            visibility_union: VisibilityUnion::public(),
        });
        for r in &grafted {
            s.outbox.enqueue_invalidation(Invalidation::RefChanged {
                ref_name: r.clone(),
                visibility_union: VisibilityUnion::public(),
            });
        }
        (gen_out, s.rev, grafted, resumed, s.outbox.clone())
    };
    let _ = outbox.drain();
    Ok(json!({
        "ok": true,
        "refreshed": true,
        "generation": generation,
        "rev": rev,
        "resumedMain": resumed_main,
        "graftedTakeRefs": grafted_refs,
    }))
}

/// Planner #8 (`DesignCatalogPlan`): atomic design import routing (`export.rs:29` cutover)
/// installing Bucket 1 via `InstalledWorkspace` + `SessionStore::apply_installed_workspace_with_delta`!
pub fn execute_design_catalog_import(
    store: &SessionStore,
    session_id: &str,
    mut design: SessionDesign,
    activate: bool,
) -> Result<(u64, Value, String), String> {
    let mut out_rev = 0u64;
    let mut out_design_id = String::new();
    store.apply_installed_workspace_with_delta(session_id, |next_ws| {
        if next_ws.designs.iter().any(|d| d.id == design.id) {
            let mut idx = 2usize;
            let base = design.id.clone();
            while next_ws
                .designs
                .iter()
                .any(|d| d.id == format!("{base}-{idx}"))
            {
                idx += 1;
            }
            design.id = format!("{base}-{idx}");
        }
        out_design_id = design.id.clone();
        next_ws.designs.push(design);
        if activate || next_ws.active_design_id.is_empty() {
            next_ws.active_design_id = out_design_id.clone();
        }
        next_ws.rev += 1;
        out_rev = next_ws.rev;
        None
    })?;
    if let Some(outbox) = store.session_outbox(session_id) {
        outbox.enqueue_event(
            "dotwork_imported",
            out_rev,
            json!({ "designId": out_design_id, "rev": out_rev }),
        );
        let _ = outbox.drain();
    }
    let (_rev, snap) = store.snapshot(session_id)?;
    Ok((out_rev, snap, out_design_id))
}

/// Planner #8 (`DesignCatalogPlan`): in-lock atomic Bucket 1 install helpers for `title.set`,
/// `design.select`, and `design.remove` (routed through `InstalledWorkspace` so `room_commands.rs`
/// has zero direct Bucket 1 design/title mutations!).
pub fn apply_title_set_via_installed(s: &mut crate::sessions::Session, title: &str) {
    let mut next = crate::mutation::InstalledWorkspace::capture_from_session(s);
    next.title = title.to_string();
    next.install_into_session(s, None);
}

pub fn apply_design_select_via_installed(s: &mut crate::sessions::Session, design_id: &str) -> bool {
    if s.active_design_id == design_id {
        return false;
    }
    let mut next = crate::mutation::InstalledWorkspace::capture_from_session(s);
    next.active_design_id = design_id.to_string();
    next.install_into_session(s, None);
    true
}

pub fn apply_design_remove_via_installed(s: &mut crate::sessions::Session, design_id: &str) -> bool {
    let before_len = s.designs.len();
    let mut next = crate::mutation::InstalledWorkspace::capture_from_session(s);
    let mut kept = Vec::with_capacity(next.designs.len());
    for d in next.designs.drain(..) {
        if d.id == design_id {
            next.removed_designs.insert(d.id.clone(), d);
        } else {
            kept.push(d);
        }
    }
    next.designs = kept;
    if next.active_design_id == design_id {
        next.active_design_id = next
            .designs
            .first()
            .map(|d| d.id.clone())
            .unwrap_or_default();
    }
    let changed = next.designs.len() != before_len;
    next.install_into_session(s, None);
    changed
}

/// Planner #13 (`ArtifactStorePlan`): host-global leaf-locked atomic persistence for exploration
/// artifact blobs, metadata, and `workspace_taste` (Contract 1.2 & 2.1 — zero unlocked writes,
/// propagating ALL I/O errors!).
pub fn write_artifact_files_locked(
    files: &[(PathBuf, Vec<u8>)],
) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let mut canon_map: BTreeMap<PathBuf, &[u8]> = BTreeMap::new();
    let mut lock_set: BTreeSet<PathBuf> = BTreeSet::new();
    for (p, bytes) in files {
        let canon = canonical_or_absolute(p);
        lock_set.insert(canon.clone());
        canon_map.insert(canon, bytes.as_slice());
    }
    let _dest_guards = acquire_physical_dest_locks(&lock_set)?;
    let pid = std::process::id();
    let mut synced_dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for (idx, (canon, bytes)) in canon_map.iter().enumerate() {
        if let Some(parent) = canon.parent() {
            create_dir_all_durable(parent)
                .map_err(|e| format!("create artifact dir {}: {e}", parent.display()))?;
            synced_dirs.insert(parent.to_path_buf());
        }
        let tmp = canon.with_extension(format!("dw-art-{pid}-{idx}.tmp"));
        write_file_synced(&tmp, bytes)
            .map_err(|e| format!("write artifact temp {}: {e}", tmp.display()))?;
        if let Err(e) = std::fs::rename(&tmp, canon) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("install artifact {}: {e}", canon.display()));
        }
    }
    for dir in synced_dirs {
        fsync_dir_checked(&dir)?;
    }
    Ok(())
}

/// `RemoteArchiveExport` helper (Gate B9): validates optional expected destination fingerprints
/// under host-global leaf `SortedPhysicalDestGuards` before replacing remote Save-As files!
pub fn write_remote_export_checked(
    dst: &Path,
    bytes: &[u8],
    expected_prior_fp: Option<&str>,
) -> Result<String, String> {
    let canon = canonical_or_absolute(dst);
    let mut set = BTreeSet::new();
    set.insert(canon.clone());
    let _guards = acquire_physical_dest_locks(&set)?;
    if let Some(expected) = expected_prior_fp {
        let actual = match std::fs::read(&canon) {
            Ok(raw) => sha256_hex(&raw),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                dotwork_workspace_store::MISSING_DISK_FP.to_string()
            }
            Err(e) => return Err(format!("read remote export target {}: {e}", canon.display())),
        };
        if actual != expected {
            return Err(format!(
                "Remote export target `{}` changed on disk (expected `{expected}`, found `{actual}`). Refusing to clobber.",
                canon.display()
            ));
        }
    }
    if let Some(parent) = canon.parent() {
        create_dir_all_durable(parent)
            .map_err(|e| format!("create export parent {}: {e}", parent.display()))?;
    }
    let tmp = canon.with_extension(format!("dw-exp-{}.tmp", std::process::id()));
    write_file_synced(&tmp, bytes).map_err(|e| format!("write export temp {}: {e}", tmp.display()))?;
    if let Err(e) = std::fs::rename(&tmp, &canon) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("install remote export {}: {e}", canon.display()));
    }
    if let Some(parent) = canon.parent() {
        fsync_dir_checked(parent)?;
    }
    Ok(sha256_hex(bytes))
}

/// Pure helper confirming detached `GraphHistoryStore` remains freely mutable for pure planners
/// & tests (Wall 29 explicitly permits detached `GraphHistoryStore` while banning production
/// Bucket 1 bypasses outside `crate::mutation`!).
pub fn planner_inventory_complete() -> [MutationPlannerKind; 15] {
    let _ = std::marker::PhantomData::<GraphHistoryStore>;
    [
        MutationPlannerKind::ReconcilePlan,
        MutationPlannerKind::WorkspaceTxPlan,
        MutationPlannerKind::KeepTakePlan,
        MutationPlannerKind::ComposeHistoryPlan,
        MutationPlannerKind::NavigateMainPlan,
        MutationPlannerKind::ExternalObservePlan,
        MutationPlannerKind::StreamCommitPlan,
        MutationPlannerKind::DesignCatalogPlan,
        MutationPlannerKind::CompactionPlan,
        MutationPlannerKind::GitHistoryImportPlan,
        MutationPlannerKind::HistoryAnnotationPlan,
        MutationPlannerKind::CollaborationStatePlan,
        MutationPlannerKind::ArtifactStorePlan,
        MutationPlannerKind::SameBackingSavePlan,
        MutationPlannerKind::RemoteArchiveExport,
    ]
}
