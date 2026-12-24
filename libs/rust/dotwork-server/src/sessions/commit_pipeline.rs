//! Shared authoritative commit, reactor-validation, and atomic rollback pipeline for `Session`.
//!
//! Every server mutation path (`tx_commit`, HTTP `/workspace/tx`, `synthesize_from_sources`,
//! `variations.apply`, `Keep`, `history_apply(main)`, and `Undo`/`Redo`/`Restore`) routes through
//! this module so that:
//! 1. Candidate state — including reactor-derived `pc_entries`, `engine`, `skin_param_updates`,
//!    AND reactor-derived workspace documents (e.g. `assets/book.json` via `put_derived_blob`) —
//!    is computed and authorized against active `FieldLock`/`FieldLease` rules **before** any host
//!    disk write, CAS head commit, or `final_tree_sha` response capture (`C7 P1-05`).
//! 2. Any lock conflict or persistence failure atomically rolls back history, session metadata,
//!    designs, `pc_entries`, `html_cache`, `live_html_cache`, `mount_index`, `pc_ast_cache`,
//!    `engine`, and `rev` via one single rollback snapshot (`C7 P1-04`).
//! 3. Pure historical checkpoint navigation (`Undo`/`Redo`/`Restore`) rebuilds derived runtime
//!    caches without ever mutating the restored beat's authoritative `workspace.meta()` or
//!    diverging `Session` fields from it.

use std::collections::BTreeMap;

use crate::dotproj::PcEntrypoint;
use crate::engine_policy::MountDependencyIndex;
use crate::history_engine::MainCommitAbortSnapshot;
use crate::observe::now_epoch_ms;
use crate::reconciler::FieldPath;
use crate::workspace_reactors::{
    ReactorReport, WorkspaceChangeReason, WorkspaceReactorRegistry,
};
use crate::workspace_store::ProjectMetaState;

use super::{Session, SessionDesign};

/// Complete pre-mutation rollback snapshot for an in-memory `Session` commit/navigation attempt.
pub(super) struct SessionRollbackSnapshot {
    pub prev_rev: u64,
    pub prev_undo: MainCommitAbortSnapshot,
    pub prev_designs: Vec<SessionDesign>,
    pub prev_removed_designs: BTreeMap<String, SessionDesign>,
    pub prev_pc_entries: Vec<PcEntrypoint>,
    pub prev_html_cache: BTreeMap<String, paperclip_html::HtmlCssOutput>,
    pub prev_live_html_cache: BTreeMap<String, BTreeMap<String, paperclip_html::HtmlCssOutput>>,
    pub prev_mount_index: MountDependencyIndex,
    pub prev_engine: Option<String>,
    pub prev_render_module_id: Option<String>,
    pub prev_active_design_id: String,
    pub prev_last_style_id: Option<String>,
}

impl Session {
    /// Capture every mutable session mirror + history undo snapshot before mutating `main`.
    pub(super) fn capture_rollback_snapshot(&self) -> SessionRollbackSnapshot {
        SessionRollbackSnapshot {
            prev_rev: self.workspace.history().rev(),
            prev_undo: self.workspace.history().undo_snapshot(),
            prev_designs: self.designs.clone(),
            prev_removed_designs: self.removed_designs.clone(),
            prev_pc_entries: self.pc_entries.clone(),
            prev_html_cache: self.html_cache.clone(),
            prev_live_html_cache: self.live_html_cache.clone(),
            prev_mount_index: self.mount_index.clone(),
            prev_engine: self.engine.clone(),
            prev_render_module_id: self.render_module_id.clone(),
            prev_active_design_id: self.active_design_id.clone(),
            prev_last_style_id: self.last_style_id.clone(),
        }
    }

    /// Atomically roll back a failed `main` commit or navigation using `snap`.
    /// Restores history, `designs`, `removed_designs`, `pc_entries`, `html_cache`, `live_html_cache`,
    /// `mount_index`, `pc_ast_cache`, `engine`, `rev`, and clears any deferred compaction flag cleanly (`C7 P1-04`).
    pub(super) fn restore_rollback_snapshot(&mut self, snap: SessionRollbackSnapshot) {
        let _ = self
            .workspace
            .history_mut()
            .rollback_failed_commit_with_undo(snap.prev_rev, snap.prev_undo);
        self.designs = snap.prev_designs;
        self.removed_designs = snap.prev_removed_designs;
        self.pc_entries = snap.prev_pc_entries;
        self.html_cache = snap.prev_html_cache;
        self.live_html_cache = snap.prev_live_html_cache;
        self.mount_index = snap.prev_mount_index;
        self.pc_ast_cache.get_mut().clear();
        self.engine = snap.prev_engine;
        self.render_module_id = snap.prev_render_module_id;
        self.active_design_id = snap.prev_active_design_id;
        self.last_style_id = snap.prev_last_style_id;
        self.rev = snap.prev_rev;
        let restored_meta = self.workspace.meta().clone();
        self.apply_meta(&restored_meta);
        self.maybe_auto_compact_and_prune();
    }

    /// Run reactors on a newly-committed candidate `main` beat and authorize ALL reactor-induced
    /// metadata AND derived document mutations (`put_derived_blob`, e.g. `assets/book.json`)
    /// against active `FieldLock`/`FieldLease` rules **before** any host disk write or CAS commit.
    ///
    /// Returns `(report, derived_doc_paths)` so callers also record reactor-derived document paths
    /// in reconciler concurrency history (`C7 P1-05`).
    ///
    /// On `Err`, the caller MUST invoke `restore_rollback_snapshot(snap)` (or equivalent full
    /// rollback) before returning.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_candidate_reactors_and_authorize_with_derived(
        &mut self,
        reactors: &WorkspaceReactorRegistry,
        changed_paths: &[String],
        reason: WorkspaceChangeReason,
        pre_meta: &ProjectMetaState,
        lock_actor: Option<&str>,
        caller_session_id: Option<&str>,
        enforce_locks: bool,
    ) -> Result<(ReactorReport, Vec<String>), String> {
        let pre_reactor_docs: BTreeMap<String, String> = self
            .workspace
            .history()
            .live_view()
            .tree_snapshot()
            .docs
            .iter()
            .map(|(k, v)| (k.clone(), v.sha256.clone()))
            .collect();
        let report = self.run_reactors_with_meta_policy(reactors, changed_paths, reason, true);
        let post_live_view = self.workspace.history().live_view();
        let post_reactor_docs = &post_live_view.tree_snapshot().docs;
        let mut derived_doc_paths: Vec<String> = Vec::new();
        for (p, dr) in post_reactor_docs {
            if pre_reactor_docs.get(p).map(String::as_str) != Some(dr.sha256.as_str()) {
                derived_doc_paths.push(p.clone());
            }
        }
        for p in pre_reactor_docs.keys() {
            if !post_reactor_docs.contains_key(p) && !derived_doc_paths.contains(p) {
                derived_doc_paths.push(p.clone());
            }
        }
        if enforce_locks {
            let mut post_reactor_paths =
                crate::history_engine::compose::collect_meta_changed_field_paths(
                    pre_meta,
                    self.workspace.meta(),
                );
            for dp in &derived_doc_paths {
                if !post_reactor_paths.contains(dp) {
                    post_reactor_paths.push(dp.clone());
                }
            }
            if !post_reactor_paths.is_empty() {
                let now_ms = now_epoch_ms();
                if let Some(actor) = lock_actor {
                    let post_reactor_fps: Vec<FieldPath> = post_reactor_paths
                        .iter()
                        .map(|p| {
                            if p.starts_with("design/") {
                                FieldPath::parse(p)
                            } else {
                                FieldPath::from_workspace_path(p)
                            }
                        })
                        .collect();
                    if let Err(err) = self.reconciler.check_paths_authorized(
                        actor,
                        caller_session_id,
                        &post_reactor_fps,
                        now_ms,
                    ) {
                        return Err(format!(
                            "Blocked by lock or lease on reactor-induced path(s): {err}"
                        ));
                    }
                } else {
                    let active_locks = self.reconciler.blocking_paths_for_actor(None, now_ms);
                    let lock_hits = crate::history_engine::compose::find_locked_path_conflicts(
                        &post_reactor_paths,
                        &active_locks,
                    );
                    if !lock_hits.is_empty() {
                        return Err(format!(
                            "Blocked by lock or lease on reactor-induced path(s): {}",
                            lock_hits.join(", ")
                        ));
                    }
                }
            }
        }
        Ok((report, derived_doc_paths))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_candidate_reactors_and_authorize(
        &mut self,
        reactors: &WorkspaceReactorRegistry,
        changed_paths: &[String],
        reason: WorkspaceChangeReason,
        pre_meta: &ProjectMetaState,
        lock_actor: Option<&str>,
        caller_session_id: Option<&str>,
        enforce_locks: bool,
    ) -> Result<ReactorReport, String> {
        self.run_candidate_reactors_and_authorize_with_derived(
            reactors,
            changed_paths,
            reason,
            pre_meta,
            lock_actor,
            caller_session_id,
            enforce_locks,
        )
        .map(|(report, _)| report)
    }
}
