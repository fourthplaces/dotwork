//! Live mutation coordinator helpers for `dotwork-server::mutation`.
//!
//! Contains only actively called production helpers:
//! - `replay_deferred_via_reconcile_plan`: replays expired deferred batches after lease expiry
//! - `execute_refresh_from_cas`: reloads locked CAS `head.json` without clobbering host edits
//! - `execute_design_catalog_import` + `apply_{title_set,design_select,design_remove}_via_installed`
//! - `write_artifact_files_locked`: host-global leaf-locked atomic persistence for artifacts/sidecars.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dotwork_workspace_store::{
    acquire_persist_lock, acquire_physical_dest_locks, canonical_or_absolute,
    create_dir_all_durable, fsync_dir_checked, write_file_synced, StartupDisposition,
};
use serde_json::{json, Value};

use crate::reconciler::DeferredBatch;
use crate::sessions::{SessionDesign, SessionStore};

/// Replay expired deferred batches drained by the deadline sweep.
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

/// Explicit non-clobbering `session.refresh_from_cas`: reloads the latest locked `head.json`
/// generation and Takes without closing/reopening the session or clobbering unsaved host edits.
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
        let prev_gen = s.persisted_draft_generation;
        let prev_hydrated = s.persisted_drafts_hydrated;
        let prev_head_exists = s.persisted_draft_head_exists;
        s.persisted_drafts_hydrated = false;
        s.persisted_draft_head_exists = false;
        let disp = match store.run_phase05_refresh_locked(s, &dir, &lock) {
            Ok(d) => d,
            Err(err) => {
                s.persisted_draft_generation = prev_gen;
                s.persisted_drafts_hydrated = prev_hydrated;
                s.persisted_draft_head_exists = prev_head_exists;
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
            StartupDisposition::CorruptStore { error } => {
                s.persisted_draft_generation = prev_gen;
                s.persisted_drafts_hydrated = prev_hydrated;
                s.persisted_draft_head_exists = prev_head_exists;
                return Err(error);
            }
        };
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

/// Atomic design import routing (`export.rs`) installing Bucket 1 via `InstalledWorkspace` +
/// `SessionStore::apply_installed_workspace_with_delta`.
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

/// In-lock atomic Bucket 1 install helpers for `title.set`, `design.select`, and `design.remove`.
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

/// Host-global leaf-locked atomic persistence for exploration records/artifacts/taste,
/// channel blobs, and `dotwork.toml` updates (zero unlocked `.tmp` writes; propagates errors).
pub fn write_artifact_files_locked(files: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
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
