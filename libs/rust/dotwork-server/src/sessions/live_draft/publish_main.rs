//! Single authoritative two-phase `main` workspace publication finalizer shared by
//! `live_draft_save` (`keep.rs`) and `exploration_promote` (`exploration.rs`).
//!
//! Guarantees one identical durability, disk-provenance, CAS-head, compaction, and reconciler
//! concurrency contract for every `main` publication — zero copy-paste drift between callers:
//! 1. Unique `tx_id` + `DiskTxCasCommitMarker` bound to the strict next CAS generation.
//! 2. Atomic two-phase host disk batch (`flush_main_commit_to_disk_two_phase`) covering `.pc`,
//!    companions, non-`.pc` assets/code/shaders/engines, and `project.json` metadata delta.
//! 3. Pre-CAS non-`.pc` host provenance (`commit_post_publish_disk_images` + `last_disk_flushed_non_pc`).
//! 4. Single irreversible CAS head commit (`persist_live_draft_store_full_with_held_lock_and_tx`);
//!    any pre-commit CAS failure rolls back host disk via `disk_guard.rollback(...)` cleanly.
//! 5. Post-CAS `finalize_after_cas_commit` + `commit_session_trackers` + S1 burst-ancestor clear.
//! 6. Deferred compaction + metadata sync + `record_workspace_publication` across ALL changed
//!    paths, reactor-derived paths, and metadata deltas so stale `base_rev` edits can NEVER
//!    silently overwrite or delete a published commit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::dotproj::sha256_hex;
use crate::observe::now_epoch_ms;
use crate::sessions::SessionStore;
use crate::workspace_store::ProjectMetaState;

use super::disk::{
    commit_post_publish_disk_images, disk_baseline_fingerprint, flush_main_commit_to_disk_two_phase,
    resolve_ws_path_on_disk_checked, MISSING_BASELINE_SENTINEL,
};

pub(crate) struct PublishCommittedMainParams<'a> {
    pub tx_prefix: &'a str,
    pub author: &'a str,
    pub pub_label: String,
    pub changed_paths: &'a [String],
    pub derived_doc_paths: &'a [String],
    pub validated_non_pc_dsts: &'a BTreeMap<String, PathBuf>,
    pub allowed_roots: &'a [PathBuf],
    pub regenerate_compiled: bool,
    pub pre_existing_companions: Option<&'a BTreeSet<PathBuf>>,
    pub explicit_deletes: &'a BTreeSet<String>,
    pub expected_prior_fps: Option<&'a BTreeMap<PathBuf, String>>,
    pub pre_mutation_tree_sha: &'a str,
    pub prev_main_beat_id: &'a str,
    pub pre_meta: &'a ProjectMetaState,
    pub held_persist_lock: Option<&'a (PathBuf, crate::history_engine::persist::PersistDirLock)>,
    pub flush_to_disk: bool,
}

pub(crate) struct PublishedMainCommit {
    pub final_rev: u64,
    pub final_beat_id: String,
    pub final_tree_sha: String,
    pub disk_written_paths: Vec<String>,
    pub durability_warnings: Vec<String>,
    pub persistence_warning: Option<String>,
}

/// Collect optimistic-concurrency prior disk fingerprints for non-`.pc` paths (`assets/*`,
/// `code/*`, `shaders/*`, `engines/*`) against `s`'s last-known flushed/main baselines.
pub(crate) fn verify_and_collect_non_pc_prior_fps(
    s: &crate::sessions::Session,
    non_pc_paths: &[String],
    into: &mut BTreeMap<PathBuf, String>,
) -> Result<(), String> {
    let live_view = s.workspace.history().live_view();
    for ws_path in non_pc_paths {
        let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
            continue;
        };
        let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
            format!("Optimistic concurrency check failed for `{ws_path}`: {e}")
        })?;
        let expected_fp = if let Some(flushed) = s.last_disk_flushed_non_pc.get(ws_path) {
            flushed.clone()
        } else if let Some(bytes) = live_view.read_bytes_strict(ws_path)? {
            sha256_hex(bytes.as_ref())
        } else {
            MISSING_BASELINE_SENTINEL.to_string()
        };
        if actual_fp != expected_fp {
            return Err(format!(
                "Optimistic concurrency conflict: `{ws_path}` changed on disk before promotion."
            ));
        }
        into.insert(SessionStore::canonical_or_absolute(&dst), actual_fp);
    }
    Ok(())
}

impl SessionStore {
    /// Single authoritative two-phase disk + CAS + reconciler publication finalizer for a
    /// candidate `main` commit. On `Err`, host disk has already been rolled back; the caller
    /// MUST restore `rollback_snap` and `prev_side_state` before returning.
    pub(crate) fn publish_committed_main_two_phase(
        &self,
        s: &mut crate::sessions::Session,
        params: PublishCommittedMainParams<'_>,
    ) -> Result<PublishedMainCommit, String> {
        static MAIN_PUBLISH_TX_SEQ: AtomicU64 = AtomicU64::new(1);

        let mut disk_written_paths: Vec<String> = Vec::new();
        let mut durability_warnings: Vec<String> = Vec::new();

        if params.flush_to_disk {
            let tx_id = format!(
                "{}-{}-{}-{}",
                params.tx_prefix,
                std::process::id(),
                now_epoch_ms(),
                MAIN_PUBLISH_TX_SEQ.fetch_add(1, Ordering::Relaxed)
            );
            let cas_commit_marker = match params.held_persist_lock {
                Some((ref dir, ref lock)) => {
                    let target_gen =
                        crate::history_engine::persist::next_head_generation_strict(dir)?;
                    Some(crate::sessions::DiskTxCasCommitMarker {
                        cas_dir: lock.dir().to_string_lossy().to_string(),
                        target_generation: target_gen,
                        tx_id: tx_id.clone(),
                    })
                }
                None => None,
            };

            let (prepared_disk_commit, disk_guard) = flush_main_commit_to_disk_two_phase(
                s,
                params.changed_paths,
                params.validated_non_pc_dsts,
                params.allowed_roots,
                params.regenerate_compiled,
                params.pre_existing_companions,
                params.explicit_deletes,
                params.expected_prior_fps,
                cas_commit_marker,
                params.pre_mutation_tree_sha,
                params.pre_meta,
                params.held_persist_lock.map(|(_, lock)| lock),
            )?;

            // Derive pre-publish non-`.pc` disk images directly from `disk_guard.verified_priors()`
            // and record host provenance + flushed fingerprints BEFORE persisting CAS `head.json`
            // so restart recovery preserves exact Undo/Redo host-file provenance.
            let verified_priors = disk_guard.verified_priors();
            let mut prev_disk_images: BTreeMap<String, (PathBuf, Option<Vec<u8>>)> =
                BTreeMap::new();
            for (ws_path, dst, _) in &prepared_disk_commit.non_pc_writes {
                let canon = SessionStore::canonical_or_absolute(dst);
                let prior = verified_priors.get(&canon).cloned().unwrap_or(None);
                prev_disk_images.insert(ws_path.clone(), (dst.clone(), prior));
            }
            let new_main_beat_id = s.workspace.history().live_beat_id().to_string();
            commit_post_publish_disk_images(
                s,
                params.prev_main_beat_id,
                &new_main_beat_id,
                prev_disk_images,
                &prepared_disk_commit.non_pc_writes,
            );
            for (ws_path, _dst, maybe_bytes) in &prepared_disk_commit.non_pc_writes {
                let fp = match maybe_bytes {
                    Some(b) => sha256_hex(b),
                    None => MISSING_BASELINE_SENTINEL.to_string(),
                };
                s.last_disk_flushed_non_pc.insert(ws_path.clone(), fp);
            }

            // Two-store atomic commit point: install CAS `head.json` carrying `tx_id` BEFORE
            // unlinking `disk-tx/pending.json`. On ANY CAS failure before head rename, roll back
            // host disk cleanly and propagate error so caller restores in-memory snapshot.
            let cas_warn = if let Some((ref dir, ref lock)) = params.held_persist_lock {
                match self.persist_live_draft_store_full_with_held_lock_and_tx(
                    s,
                    dir,
                    lock,
                    Some(&tx_id),
                ) {
                    Ok(warn) => warn,
                    Err(err) => {
                        let rb_err = match disk_guard.rollback(format!(
                            "Failed to persist CAS draft head after disk staging: {err}"
                        )) {
                            Err(e) => e,
                            Ok(_) => err,
                        };
                        return Err(rb_err);
                    }
                }
            } else {
                None
            };

            // Irreversible commit point crossed: NEVER roll back disk after CAS head rename!
            let disk_finalize_warn = if params.held_persist_lock.is_some() {
                disk_guard.finalize_after_cas_commit(cas_warn.is_none())
            } else {
                match disk_guard.finalize_disk_only() {
                    Ok(warn) => warn,
                    Err(err) => Some(err),
                }
            };

            let (written_pc, _removed_pc, flushed_paths, _written_non_pc) =
                prepared_disk_commit.commit_session_trackers(s);
            disk_written_paths = flushed_paths;
            if let Some(w) = cas_warn {
                durability_warnings.push(w);
            }
            if let Some(w) = disk_finalize_warn {
                durability_warnings.push(w);
            }
            for (rel, _) in &written_pc {
                if let Some(snap) = s.last_flushed_disk_pc.get_mut(rel) {
                    snap.prev_source = None;
                    snap.flushed_at_ms = 0;
                }
            }
        }

        // Run deferred compaction ONLY AFTER both disk flush AND CAS head persistence finish.
        s.maybe_auto_compact_and_prune();

        let next_meta = s.workspace.meta().clone();
        s.apply_meta(&next_meta);
        let final_rev = s.workspace.rev();
        let final_beat_id = s.workspace.history().live_beat_id().to_string();
        let final_tree_sha = s.workspace.history().live_tree_sha256().to_string();
        s.rev = final_rev;

        // Single session publication finalizer: record reconciler concurrency history +
        // `pc_incarnations` snapshots/tombstones across ALL changed, derived, and metadata paths.
        let mut all_published_paths: Vec<String> = params.changed_paths.to_vec();
        for dp in params.derived_doc_paths {
            if !all_published_paths.contains(dp) {
                all_published_paths.push(dp.clone());
            }
        }
        let meta_paths = crate::history_engine::compose::collect_meta_changed_field_paths(
            params.pre_meta,
            &next_meta,
        );
        s.record_workspace_publication(
            final_rev,
            params.author,
            params.pub_label,
            &all_published_paths,
            &meta_paths,
        );

        let persistence_warning = if durability_warnings.is_empty() {
            None
        } else {
            Some(durability_warnings.join("; "))
        };
        Ok(PublishedMainCommit {
            final_rev,
            final_beat_id,
            final_tree_sha,
            disk_written_paths,
            durability_warnings,
            persistence_warning,
        })
    }
}
