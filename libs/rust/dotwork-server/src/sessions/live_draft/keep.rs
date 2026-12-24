//! Live-draft Keep/Save, Discard, Disk Sync, and AI Edit flows extracted from `sessions/live_draft.rs`.

use super::*;

impl SessionStore {
    /// Phase 2 Explicit Save: atomically commit the live-bar Draft Take onto `main`, flush
    /// modified `.pc` (and any paired `.pc.tsx`/`.pc.css` + `code/*` files) to real disk,
    /// clear the draft Take, and broadcast `live_draft_saved`.
    pub fn live_draft_save(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        regenerate_compiled: bool,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        self.live_draft_save_checked(
            session_id,
            ref_name,
            strategy,
            allow_warnings,
            false,
            regenerate_compiled,
            None,
            author,
            label,
        )
    }

    /// Phase 2 Explicit Save with separate `allow_warnings` (diagnostics/dependencies) vs
    /// `allow_disk_overwrite` (explicit disk-conflict override) and optional `expected_beat_id`
    /// binding from `draft/prepare`.
    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_save_checked(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        self.live_draft_save_with_guards(
            session_id,
            ref_name,
            strategy,
            allow_warnings,
            allow_disk_overwrite,
            regenerate_compiled,
            expected_beat_id,
            None,
            author,
            label,
        )
    }

    /// Phase 2 Explicit Save with both `expected_beat_id` AND content-addressed
    /// `expected_tree_sha256` review identity binding (survives process restart where sequential
    /// beat IDs reset!).
    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_save_with_guards(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        expected_tree_sha256: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        self.live_draft_save_with_full_guards(
            session_id,
            ref_name,
            strategy,
            allow_warnings,
            allow_disk_overwrite,
            regenerate_compiled,
            expected_beat_id,
            expected_tree_sha256,
            None,
            author,
            label,
        )
    }

    /// Phase 2 Explicit Save with full review-to-save identity binding: `expected_beat_id`,
    /// `expected_tree_sha256` (draft tree), AND `expected_main_tree_sha256` (target `main` tree
    /// so a concurrent `main` advance cannot silently recompose after review!).
    ///
    /// Phase 4 Vertical Slice: routes through `crate::mutation::execute_keep_take` (`KeepTakePlan`).
    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_save_with_full_guards(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        expected_tree_sha256: Option<&str>,
        expected_main_tree_sha256: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        crate::mutation::execute_keep_take(
            self,
            session_id,
            crate::mutation::KeepTakePlan::LiveDraftSave {
                ref_name,
                strategy,
                allow_warnings,
                allow_disk_overwrite,
                regenerate_compiled,
                expected_beat_id,
                expected_tree_sha256,
                expected_main_tree_sha256,
                author,
                label,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn live_draft_save_with_full_guards_inner(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        strategy: Option<&LiveDraftStrategyInput>,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        regenerate_compiled: bool,
        expected_beat_id: Option<&str>,
        expected_tree_sha256: Option<&str>,
        expected_main_tree_sha256: Option<&str>,
        author: &str,
        label: &str,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF)
            .to_string();
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{ref_key}` is read-only; fork a new `take/...` ref first."
            ));
        }
        let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();

        let (rev, out_val, events, restored_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, &ref_key)?;

            // Acquire the project-level persistence lock BEFORE freshness, generation, and disk
            // application, and hold it through final `head.json` publication so no concurrent
            // session/process can interleave a stale generation during Keep!
            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(Path::to_path_buf)
            {
                let dir = live_draft_persist_dir(&root);
                let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
                self.verify_persisted_generation_for_write(s, &dir)?;
                Some((dir, lock))
            } else {
                None
            };

            if s.is_archive_session() {
                return Err(
                    "Live Draft Keep cannot persist directly into a packed archive (.dotproj/.dotwork); export/save the archive project instead. Your draft Take remains intact."
                        .to_string(),
                );
            }

            // Always validate strategy shape BEFORE any ancestor no-op shortcut, and separate
            // the Take's COMPLETE outstanding pending deletions (`all_ref_pending_deletes`) from
            // the subset selected for this publication (`pending_deletes`) so a scoped Keep NEVER
            // silently discards pending host deletions!
            let picks = build_draft_picks(s, &ref_key, strategy)?;
            let is_full_graph_save = picks
                .iter()
                .all(|p| matches!(p.scope, CommitScope::FullGraph));
            let all_ref_pending_deletes: Vec<String> = s
                .draft_pending_deletes
                .get(&ref_key)
                .map(|set| set.iter().cloned().collect())
                .unwrap_or_default();
            let pending_deletes = pending_deletes_for_picks(s, &ref_key, &picks);

            if let Some(raw_expected_beat) = expected_beat_id {
                let expected = raw_expected_beat.trim();
                if expected.is_empty() {
                    return Err("`expectedBeatId` must not be blank.".to_string());
                }
                let current_beat = s.workspace.history().resolve_ref(&ref_key);
                if current_beat != Some(expected) {
                    return Err(format!(
                        "Draft changed since prepare (expected beat `{expected}`, found `{}`). Please review again before saving.",
                        current_beat.unwrap_or("none")
                    ));
                }
            }
            if let Some(raw_expected_tree) = expected_tree_sha256 {
                let expected_sha = raw_expected_tree.trim();
                if expected_sha.is_empty() {
                    return Err("`expectedTreeSha256` must not be blank.".to_string());
                }
                let current_sha = s
                    .workspace
                    .history()
                    .project_ref(&ref_key)
                    .map(|v| {
                        compute_review_draft_hash(
                            &v.tree_snapshot().compute_hash(),
                            &all_ref_pending_deletes,
                        )
                    });
                if current_sha.as_deref() != Some(expected_sha) {
                    let exp_short = short_hash_prefix(expected_sha);
                    let cur_short = current_sha
                        .as_deref()
                        .map(short_hash_prefix)
                        .unwrap_or_else(|| "none".to_string());
                    return Err(format!(
                        "Draft contents changed since prepare (expected tree `{exp_short}`, found `{cur_short}`). Please review again before saving."
                    ));
                }
            }
            if let Some(raw_expected_main) = expected_main_tree_sha256 {
                let expected_main = raw_expected_main.trim();
                if expected_main.is_empty() {
                    return Err("`expectedMainTreeSha256` must not be blank.".to_string());
                }
                let current_main = s.workspace.history().live_tree_sha256();
                if current_main != expected_main {
                    let exp_short = short_hash_prefix(expected_main);
                    let cur_short = short_hash_prefix(current_main);
                    return Err(format!(
                        "Target `main` changed since prepare (expected tree `{exp_short}`, found `{cur_short}`). Please review again before saving."
                    ));
                }
            }

            // Keep `take_is_ancestor_of_main` strictly about graph ancestry! NEVER pass an
            // ancestor beat into `prepare_composition` (which treats `lca == beat_id` as an exact
            // full-tree rollback of `main`!). When `take_is_ancestor_of_main` is true:
            // - if `pending_deletes` is empty -> safe no-op (delete empty Take).
            // - if `pending_deletes` is non-empty -> publish ONLY `pending_deletes` as a new
            //   undoable `record_disk_delete_checkpoint` on `main`, preserving every newer `main`
            //   file untouched!
            let (take_is_ancestor_of_main, ancestor_unresolved_conflicts) = {
                let h = s.workspace.history();
                if let Some(draft_beat) = h.resolve_ref(&ref_key) {
                    let is_anc = h.lca_beat(h.live_beat_id(), draft_beat).as_deref() == Some(draft_beat);
                    let conflicts =
                        collect_effective_take_unresolved_conflicts(s, &ref_key, draft_beat);
                    (is_anc, conflicts)
                } else {
                    (false, Vec::new())
                }
            };
            // M35 (`P2-02`): Manifest, Prepare, and Keep MUST agree on conflicted ancestor Takes —
            // NEVER silently retire or publish an ancestor Take carrying unresolved metadata conflicts!
            if take_is_ancestor_of_main && !ancestor_unresolved_conflicts.is_empty() {
                return Err(format!(
                    "Save has {} conflict(s): {}",
                    ancestor_unresolved_conflicts.len(),
                    ancestor_unresolved_conflicts
                        .iter()
                        .map(|c| c.reason.as_str())
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
            }
            if take_is_ancestor_of_main && pending_deletes.is_empty() {
                let beat_id = s.workspace.history().live_beat_id().to_string();
                let tree_sha = s.workspace.history().live_tree_sha256().to_string();
                let rev = s.rev;
                // ONLY retire the Take when the COMPLETE outstanding Take intent (including any
                // un-selected pending deletions on a scoped Keep!) is empty!
                let remaining_unsaved_paths = all_ref_pending_deletes.clone();
                let prev_take_abort = s.workspace.history().take_abort_snapshot(&ref_key);
                let prev_side_state = s.snapshot_take_side_state();
                if remaining_unsaved_paths.is_empty() {
                    s.remove_take_side_state(&ref_key);
                    let _ = s.workspace.history_mut().delete_take(&ref_key);
                }
                // P1.2: Pre-commit CAS failure on non-mutating Keep MUST roll back in-memory
                // Take retirement and fail closed (NEVER convert pre-commit failure to ok:true!).
                let persistence_warning = if remaining_unsaved_paths.is_empty() {
                    if let Some((ref dir, ref lock)) = held_persist_lock {
                        match self.persist_live_draft_store_full_with_held_lock(s, dir, lock) {
                            Ok(warn) => warn,
                            Err(err) => {
                                s.workspace
                                    .history_mut()
                                    .rollback_failed_take_commit(prev_take_abort);
                                s.restore_take_side_state(prev_side_state);
                                return Err(format!(
                                    "Failed to persist Take retirement to CAS: {err}"
                                ));
                            }
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                let durability_warnings: Vec<String> = persistence_warning.iter().cloned().collect();
                let out = json!({
                    "ok": true,
                    "refName": ref_key,
                    "rev": rev,
                    "beatId": beat_id,
                    "treeSha256": tree_sha,
                    "changedPaths": Vec::<String>::new(),
                    "diskWrittenPaths": Vec::<String>::new(),
                    "remainingUnsavedPaths": remaining_unsaved_paths,
                    "mutated": false,
                    "regenerationWarnings": Vec::<String>::new(),
                    "durabilityWarnings": durability_warnings,
                    "persistenceWarning": persistence_warning,
                });
                (rev, out, Vec::new(), None)
            } else {
            let locked_paths = s
                .reconciler
                .blocking_paths_for_actor(Some(author), now_epoch_ms());
            let (maybe_prepared, planned_changed_paths): (
                Option<crate::history_engine::PreparedCommit>,
                Vec<String>,
            ) =
                if take_is_ancestor_of_main {
                    // Ancestor Take with rehydrated host deletions ONLY: zero graph rollback!
                    let del_locks = crate::history_engine::compose::find_locked_path_conflicts(
                        &pending_deletes,
                        &locked_paths,
                    );
                    if !del_locks.is_empty() {
                        return Err(format!(
                            "Blocked by FieldLock(s): {}",
                            del_locks.join(", ")
                        ));
                    }
                    (None, pending_deletes.clone())
                } else {
                    let mut prepared = prepare_composition(
                        s.workspace.history(),
                        MAIN_REF,
                        &picks,
                        &locked_paths,
                        None,
                    )?;
                    let hydrated_conflicts = s
                        .workspace
                        .history()
                        .resolve_ref(&ref_key)
                        .map(|db| collect_effective_take_unresolved_conflicts(s, &ref_key, db))
                        .unwrap_or_default();
                    if !hydrated_conflicts.is_empty() {
                        for c in hydrated_conflicts {
                            if !prepared.composition_conflicts.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                                prepared.composition_conflicts.push(c);
                            }
                        }
                        if !matches!(prepared.compatibility, CommitCompatibility::BlockedByLock) {
                            prepared.compatibility = CommitCompatibility::HasConflicts;
                        }
                    }
                    if !pending_deletes.is_empty() {
                        for del_p in &pending_deletes {
                            if !prepared.changed_paths.contains(del_p) {
                                prepared.changed_paths.push(del_p.clone());
                            }
                        }
                        let del_locks =
                            crate::history_engine::compose::find_locked_path_conflicts(
                                &pending_deletes,
                                &locked_paths,
                            );
                        for lp in del_locks {
                            if !prepared.locked_conflicts.contains(&lp) {
                                prepared.locked_conflicts.push(lp);
                            }
                        }
                        if !prepared.locked_conflicts.is_empty() {
                            prepared.compatibility = CommitCompatibility::BlockedByLock;
                        }
                    }
                    match prepared.compatibility {
                        CommitCompatibility::BlockedByLock => {
                            return Err(format!(
                                "Blocked by FieldLock(s): {}",
                                prepared.locked_conflicts.join(", ")
                            ));
                        }
                        CommitCompatibility::HasConflicts => {
                            return Err(format!(
                                "Save has {} conflict(s): {}",
                                prepared.composition_conflicts.len(),
                                prepared
                                    .composition_conflicts
                                    .iter()
                                    .map(|c| c.reason.as_str())
                                    .collect::<Vec<_>>()
                                    .join("; ")
                            ));
                        }
                        CommitCompatibility::NeedsDependencies if !allow_warnings => {
                            return Err(format!(
                                "Missing dependencies: {}",
                                prepared.missing_dependency_paths.join(", ")
                            ));
                        }
                        CommitCompatibility::HasDiagnostics if !allow_warnings => {
                            return Err(format!(
                                "Candidate has {} diagnostic(s).",
                                prepared.diagnostics.len()
                            ));
                        }
                        _ => {}
                    }
                    let paths = prepared.changed_paths.clone();
                    (Some(prepared), paths)
                };

            // Optimistic concurrency guard (governed strictly by `allow_disk_overwrite`, NEVER
            // disabled by accepting diagnostics via `allow_warnings`!):
            // Always fingerprint the actual disk destination. Accept a changed baseline ONLY when
            // a real diverged DAG LCA matches the recorded baseline AND disk still matches the
            // exact `main` tree version consumed by the 3-way AST merge (so an uningested external
            // IDE edit on disk can NEVER be overwritten!).
            let (diverged_lca_fps, main_head_fps): (
                BTreeMap<String, String>,
                BTreeMap<String, String>,
            ) = {
                let h = s.workspace.history();
                let mut lca_map = BTreeMap::new();
                let mut head_map = BTreeMap::new();
                let live_view = h.live_view();
                for ws_path in &planned_changed_paths {
                    let hfp = match live_view.read_bytes(ws_path) {
                        Some(b) => crate::sessions::sha256_hex(b.as_ref()),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    head_map.insert(ws_path.clone(), hfp);
                }
                if let Some(draft_beat) = h.resolve_ref(&ref_key) {
                    if let Some(lca) = h
                        .lca_beat(h.live_beat_id(), draft_beat)
                        .filter(|lca| lca != h.live_beat_id() && lca != draft_beat)
                    {
                        if let Some(lca_view) = h.project_beat(&lca) {
                            for ws_path in &planned_changed_paths {
                                let fp = match lca_view.read_bytes(ws_path) {
                                    Some(b) => crate::sessions::sha256_hex(b.as_ref()),
                                    None => MISSING_BASELINE_SENTINEL.to_string(),
                                };
                                lca_map.insert(ws_path.clone(), fp);
                            }
                        }
                    }
                }
                (lca_map, head_map)
            };
            // Reject pending deletion if a collaborator added/modified that exact path in `main`
            // (e.g. via memory-only `write_code_file`), unless `allow_disk_overwrite` is explicit!
            if !pending_deletes.is_empty() && !allow_disk_overwrite {
                let lv = s.workspace.history().live_view();
                for del_p in &pending_deletes {
                    if lv.effective_doc_ref(del_p).is_some() {
                        let rel_label = del_p.strip_prefix("code/").unwrap_or(del_p.as_str());
                        return Err(format!(
                            "Optimistic concurrency conflict: `{rel_label}` was modified on `main` while deletion was pending. Pass allowDiskOverwrite: true to force delete."
                        ));
                    }
                }
            }
            let explicit_deletes: BTreeSet<String> = pending_deletes.iter().cloned().collect();
            let mut expected_prior_fps: BTreeMap<PathBuf, String> = BTreeMap::new();
            if !allow_disk_overwrite {
                // Use the SAME ancestor-walking baseline resolver as Fork & `history_apply(main)`,
                // letting the active ref's refreshed `draft_disk_baselines` take priority so a
                // second scoped Keep on the same file never trips on its own first save!
                let mut resolved_baselines = s
                    .workspace
                    .history()
                    .resolve_ref(&ref_key)
                    .map(|bid| resolve_beat_disk_baselines(s, bid))
                    .unwrap_or_default();
                if let Some(ref_map) = s.draft_disk_baselines.get(&ref_key) {
                    for (k, v) in ref_map {
                        resolved_baselines.insert(k.clone(), v.clone());
                    }
                }
                for ws_path in &planned_changed_paths {
                    let Some(dst) = resolve_ws_path_on_disk_checked(s, ws_path)? else {
                        continue;
                    };
                    let actual_fp = disk_baseline_fingerprint(&dst).map_err(|e| {
                        format!("Optimistic concurrency check failed for `{ws_path}`: {e}")
                    })?;
                    let expected_fp = match resolved_baselines.get(ws_path) {
                        Some(fp) => fp.as_str(),
                        None => {
                            // If a Take was created via generic history API without a recorded disk
                            // baseline, anchor against the Take's diverged fork-point LCA first
                            // (so scoped grafts cannot bypass a collaborator's newer edit on
                            // `main`), falling back to `main`'s tree fingerprint when undiverged!
                            diverged_lca_fps
                                .get(ws_path)
                                .or_else(|| main_head_fps.get(ws_path))
                                .map(String::as_str)
                                .unwrap_or(MISSING_BASELINE_SENTINEL)
                        }
                    };
                    if actual_fp != expected_fp {
                        // ONLY a FullGraph 3-way AST merge incorporates newer `main` edits into the
                        // candidate; element-scoped grafts (`detach`/`fork`/scoped `upstream`)
                        // replace the target component wholesale, so they MUST reject a changed
                        // disk baseline unless `allow_disk_overwrite` is explicitly authorized!
                        let merged_against_exact_disk = is_full_graph_save
                            && ws_path.starts_with("pc/")
                            && diverged_lca_fps.get(ws_path).map(String::as_str)
                                == Some(expected_fp)
                            && main_head_fps.get(ws_path).map(String::as_str)
                                == Some(actual_fp.as_str());
                        if !merged_against_exact_disk {
                            let rel_label = ws_path
                                .strip_prefix("code/")
                                .unwrap_or(ws_path.as_str());
                            return Err(format!(
                                "Optimistic concurrency conflict: `{rel_label}` changed on disk since draft started (expected {}, found {}). Re-stage or pass allowDiskOverwrite: true to overwrite.",
                                short_hash_prefix(expected_fp),
                                short_hash_prefix(&actual_fp)
                            ));
                        }
                    }
                    expected_prior_fps.insert(
                        SessionStore::canonical_or_absolute(&dst),
                        actual_fp,
                    );
                }
            }

            // Pre-validate every destination path (publishable predicate, root containment,
            // duplicate canonical disk targets, and prospective `.pc.tsx`/`.pc.css` companion
            // collisions) via ONE shared planner BEFORE mutating `main`!
            let (validated_non_pc_dsts, pre_existing_companions) =
                prevalidate_main_disk_destinations(
                    s,
                    &planned_changed_paths,
                    &allowed_roots,
                    regenerate_compiled,
                )?;

            let rollback_snap = s.capture_rollback_snapshot();
            let prev_main_beat_id = s.workspace.history().live_beat_id().to_string();
            let pre_keep_main_meta = s.workspace.meta().clone();
            // Capture original Take authored paths AND metadata BEFORE mutating `main` so a scoped
            // Keep can construct a clean residual Take against the NEW `main` without pulling in
            // unrelated main-only edits, resurrecting already-published files, OR dropping residual
            // Take metadata (`P0-4`, `P1-6`)!
            let (pre_keep_take_authored_paths, pre_keep_lca_meta, pre_keep_draft_meta): (
                BTreeSet<String>,
                Option<crate::workspace_store::ProjectMetaState>,
                Option<crate::workspace_store::ProjectMetaState>,
            ) = if !is_full_graph_save {
                let h = s.workspace.history();
                if let (Some(draft_beat), Some(draft_view)) =
                    (h.resolve_ref(&ref_key), h.project_ref(&ref_key))
                {
                    let base_view = h
                        .lca_beat(&prev_main_beat_id, draft_beat)
                        .and_then(|lca| h.project_beat(&lca))
                        .unwrap_or_else(|| h.live_view());
                    let paths = diff_tree_paths(&base_view, &draft_view)
                        .into_iter()
                        .filter_map(|v| v.get("path").and_then(Value::as_str).map(str::to_string))
                        .collect();
                    (
                        paths,
                        Some(base_view.tree_snapshot().meta.clone()),
                        Some(draft_view.tree_snapshot().meta.clone()),
                    )
                } else {
                    (BTreeSet::new(), None, None)
                }
            } else {
                (BTreeSet::new(), None, None)
            };
            let prev_take_abort = s.workspace.history().take_abort_snapshot(&ref_key);
            let prev_side_state = s.snapshot_take_side_state();
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            s.workspace.history_mut().begin_deferred_compaction();
            let res = match maybe_prepared {
                Some(mut prepared) => {
                    // P1-1: Merge explicit pending deletions into `prepared.candidate_ops` BEFORE
                    // `apply_prepared_commit` so a mixed forced Keep removes any memory-only
                    // collaborator doc from `live_docs` inside the SAME beat!
                    if !pending_deletes.is_empty() {
                        let lv = s.workspace.history().live_view();
                        for del_p in &pending_deletes {
                            if lv.effective_doc_ref(del_p).is_some() {
                                prepared.candidate_ops.push(DocOp::Delete {
                                    path: del_p.clone(),
                                });
                            }
                        }
                    }
                    let mut outcome = match crate::history_engine::apply_prepared_commit_with_policy(
                        s.workspace.history_mut(),
                        prepared,
                        author,
                        label,
                        allow_warnings,
                    ) {
                        Ok(o) => o,
                        Err(err) => {
                            s.maybe_auto_compact_and_prune();
                            return Err(err);
                        }
                    };
                    if !outcome.mutated && !pending_deletes.is_empty() {
                        outcome = match s.workspace.history_mut().record_disk_delete_checkpoint(
                            author,
                            label,
                            &pending_deletes,
                        ) {
                            Ok(o) => o,
                            Err(err) => {
                                s.maybe_auto_compact_and_prune();
                                return Err(err);
                            }
                        };
                    } else if !pending_deletes.is_empty() {
                        for del_p in &pending_deletes {
                            if !outcome.changed_paths.contains(del_p) {
                                outcome.changed_paths.push(del_p.clone());
                            }
                        }
                    }
                    outcome
                }
                None => match s.workspace.history_mut().record_disk_delete_checkpoint(
                    author,
                    label,
                    &pending_deletes,
                ) {
                    Ok(o) => o,
                    Err(err) => {
                        s.maybe_auto_compact_and_prune();
                        return Err(err);
                    }
                },
            };
            let rollback_in_memory = |s: &mut crate::sessions::Session,
                                      rollback_snap: crate::sessions::commit_pipeline::SessionRollbackSnapshot,
                                      prev_take_abort,
                                      prev_side_state: crate::sessions::TakeSideStateSnapshot| {
                let _ = s
                    .workspace
                    .history_mut()
                    .rollback_failed_commit_with_undo(rollback_snap.prev_rev, rollback_snap.prev_undo);
                s.workspace
                    .history_mut()
                    .rollback_failed_take_commit(prev_take_abort);
                s.restore_take_side_state(prev_side_state);
                s.designs = rollback_snap.prev_designs;
                s.pc_entries = rollback_snap.prev_pc_entries;
                s.html_cache = rollback_snap.prev_html_cache;
                s.live_html_cache = rollback_snap.prev_live_html_cache;
                s.mount_index = rollback_snap.prev_mount_index;
                s.pc_ast_cache.get_mut().clear();
                s.engine = rollback_snap.prev_engine;
                s.render_module_id = rollback_snap.prev_render_module_id;
                s.active_design_id = rollback_snap.prev_active_design_id;
                s.last_style_id = rollback_snap.prev_last_style_id;
                s.rev = rollback_snap.prev_rev;
                s.restore_session_meta_from_workspace();
                s.maybe_auto_compact_and_prune();
            };

            if res.mutated {
                // P0-6 & P1-1: Prepare & validate the complete post-Keep Take state (including
                // scoped residual Take rebase + strict blob reads + checked `create_take` /
                // `commit_tx_on`) BEFORE touching disk or CAS, so ANY residual failure fails
                // closed with ZERO disk writes and ZERO silently lost residual edits!
                let mut remaining_unsaved_paths: Vec<String> = Vec::new();
                let take_transition_res: Result<(), String> = (|| {
                    if is_full_graph_save {
                        s.remove_take_side_state(&ref_key);
                        let _ = s.workspace.history_mut().delete_take(&ref_key)?;
                    } else {
                        let mut residual_ops: Vec<DocOp> = Vec::new();
                        if let Some(old_draft_view) = s.workspace.history().project_ref(&ref_key) {
                            let new_main_view = s.workspace.history().live_view();
                            for item in diff_tree_paths(&new_main_view, &old_draft_view) {
                                let Some(p) = item.get("path").and_then(Value::as_str) else {
                                    continue;
                                };
                                if !pre_keep_take_authored_paths.contains(p) {
                                    continue;
                                }
                                remaining_unsaved_paths.push(p.to_string());
                                let kind = item
                                    .get("changeKind")
                                    .and_then(Value::as_str)
                                    .unwrap_or("modified");
                                if kind == "removed" {
                                    residual_ops.push(DocOp::Delete {
                                        path: p.to_string(),
                                    });
                                } else if let Some(doc_ref) = old_draft_view.effective_doc_ref(p) {
                                    if doc_ref.kind == crate::workspace_store::DocKind::Text {
                                        let text = old_draft_view
                                            .read_text_strict(p)?
                                            .ok_or_else(|| {
                                                format!("Missing residual text document `{p}`.")
                                            })?;
                                        residual_ops.push(DocOp::PutText {
                                            path: p.to_string(),
                                            content: text,
                                            media_type: Some(doc_ref.media_type.clone()),
                                            retention: Some(doc_ref.retention),
                                        });
                                    } else {
                                        let bytes = old_draft_view
                                            .read_bytes_strict(p)?
                                            .ok_or_else(|| {
                                                format!("Missing residual blob document `{p}`.")
                                            })?;
                                        residual_ops.push(DocOp::PutBlob {
                                            path: p.to_string(),
                                            media_type: Some(doc_ref.media_type.clone()),
                                            bytes: bytes.to_vec(),
                                            retention: Some(doc_ref.retention),
                                        });
                                    }
                                }
                            }
                        }
                        for dp in &all_ref_pending_deletes {
                            if !remaining_unsaved_paths.contains(dp) {
                                remaining_unsaved_paths.push(dp.clone());
                            }
                        }
                        // P0-4 + M26 (`P0-5`, `P0-6`): Compute residual Take metadata via ONE
                        // per-key conflict-preserving 3-way merge helper shared across mutating
                        // and no-op scoped Keeps.
                        let residual_meta = compute_residual_take_meta(
                            pre_keep_lca_meta.as_ref(),
                            pre_keep_draft_meta.as_ref(),
                            &s.workspace.history().live_view().tree_snapshot().meta,
                            &ref_key,
                        );
                        if remaining_unsaved_paths.is_empty() && residual_meta.is_none() {
                            s.draft_disk_baselines.remove(&ref_key);
                            s.draft_pending_deletes.remove(&ref_key);
                            s.draft_requested_scopes.remove(&ref_key);
                            let _ = s.workspace.history_mut().delete_take(&ref_key)?;
                        } else {
                            let remain_set: std::collections::BTreeSet<&str> =
                                remaining_unsaved_paths.iter().map(String::as_str).collect();
                            let mut refreshed_fps: Vec<(String, String)> = Vec::new();
                            {
                                let new_main_view = s.workspace.history().live_view();
                                for saved_path in &res.changed_paths {
                                    if remain_set.contains(saved_path.as_str()) {
                                        let fp = match new_main_view.read_bytes_strict(saved_path)? {
                                            Some(b) => crate::sessions::sha256_hex(b.as_ref()),
                                            None => MISSING_BASELINE_SENTINEL.to_string(),
                                        };
                                        refreshed_fps.push((saved_path.clone(), fp));
                                    }
                                }
                            }
                            if let Some(ref_map) = s.draft_disk_baselines.get_mut(&ref_key) {
                                ref_map.retain(|k, _| remain_set.contains(k.as_str()));
                                for (p, fp) in &refreshed_fps {
                                    ref_map.insert(p.clone(), fp.clone());
                                }
                            }
                            // P0-6: NEVER discard `create_take` or residual `commit_tx_on` errors!
                            s.workspace.history_mut().create_take(&ref_key, None)?;
                            if !residual_ops.is_empty() || residual_meta.is_some() {
                                let mut residual_tx = WorkspaceTransaction::new(
                                    author,
                                    "user",
                                    "Residual unsaved edits after scoped Keep",
                                );
                                residual_tx.ops = residual_ops;
                                residual_tx.next_meta = residual_meta;
                                s.workspace.history_mut().commit_tx_on(
                                    &ref_key,
                                    residual_tx,
                                    crate::history_engine::BeatKind::Edit,
                                    true,
                                    None,
                                    Vec::new(),
                                    None,
                                )?;
                            }
                            if let Some(tip_bid) =
                                s.workspace.history().resolve_ref(&ref_key).map(str::to_string)
                            {
                                if let Some(ref_map) = s.draft_disk_baselines.get(&ref_key).cloned() {
                                    s.beat_disk_baselines.insert(tip_bid, ref_map);
                                }
                            }
                        }
                    }
                    Ok(())
                })();
                if let Err(err) = take_transition_res {
                    rollback_in_memory(
                        s,
                        rollback_snap,
                        prev_take_abort,
                        prev_side_state,
                    );
                    return Err(format!("Failed to prepare residual draft state: {err}"));
                }

                // C6 (`P1-02`): Run reactors and authorize ALL reactor-induced metadata BEFORE
                // 2PC disk flush, CAS head persistence, and `final_tree_sha` capture so `project.json`,
                // CAS, session mirror, and returned `treeSha256` are 100% atomic and identical!
                {
                    let candidate_meta = s.workspace.meta().clone();
                    s.apply_meta(&candidate_meta);
                    s.rev = s.workspace.rev();
                }
                let report = match s.run_candidate_reactors_and_authorize(
                    &self.reactors,
                    &res.changed_paths,
                    WorkspaceChangeReason::Restore,
                    &pre_keep_main_meta,
                    Some(author),
                    None,
                    true,
                ) {
                    Ok(r) => r,
                    Err(err) => {
                        rollback_in_memory(
                            s,
                            rollback_snap,
                            prev_take_abort,
                            prev_side_state,
                        );
                        return Err(err);
                    }
                };

                // P0.2 + P1-1: Compute unique durable `tx_id` + target CAS generation for 2PC so
                // `disk-tx/pending.json` proves THIS exact transaction committed in CAS!
                static KEEP_TX_SEQ: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let tx_id = format!(
                    "keep-{}-{}-{}",
                    std::process::id(),
                    now_epoch_ms(),
                    KEEP_TX_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                );
                let cas_commit_marker = match held_persist_lock {
                    Some((ref dir, ref lock)) => {
                        match crate::history_engine::persist::next_head_generation_strict(dir) {
                            Ok(target_gen) => Some(crate::sessions::DiskTxCasCommitMarker {
                                cas_dir: lock.dir().to_string_lossy().to_string(),
                                target_generation: target_gen,
                                tx_id: tx_id.clone(),
                            }),
                            Err(err) => {
                                rollback_in_memory(
                                    s,
                                    rollback_snap,
                                    prev_take_abort,
                                    prev_side_state,
                                );
                                return Err(err);
                            }
                        }
                    }
                    None => None,
                };

                let (prepared_disk_commit, disk_guard) = match flush_main_commit_to_disk_two_phase(
                    s,
                    &res.changed_paths,
                    &validated_non_pc_dsts,
                    &allowed_roots,
                    regenerate_compiled,
                    Some(&pre_existing_companions),
                    &explicit_deletes,
                    if allow_disk_overwrite {
                        None
                    } else {
                        Some(&expected_prior_fps)
                    },
                    cas_commit_marker,
                    &pre_mutation_tree_sha,
                    &pre_keep_main_meta,
                    held_persist_lock.as_ref().map(|(_, lock)| lock),
                ) {
                    Ok(pair) => pair,
                    Err(err) => {
                        rollback_in_memory(
                            s,
                            rollback_snap,
                            prev_take_abort,
                            prev_side_state,
                        );
                        return Err(err);
                    }
                };

                // M26 (`P0-2`) + C6 (`P1-01`): Derive pre-publish non-`.pc` disk images directly
                // from `disk_guard.verified_priors()` and record host provenance + flushed
                // fingerprints BEFORE persisting CAS `head.json` so restart recovery preserves
                // exact Undo/Redo host-file provenance (rolled back via `prev_side_state` on CAS error!).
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
                    &prev_main_beat_id,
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
                // unlinking `disk-tx/pending.json`! If CAS persistence fails BEFORE head rename,
                // conflict-aware roll back BOTH disk AND in-memory state cleanly!
                let cas_warn = if let Some((ref dir, ref lock)) = held_persist_lock {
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
                            rollback_in_memory(
                                s,
                                rollback_snap,
                                prev_take_abort,
                                prev_side_state,
                            );
                            return Err(rb_err);
                        }
                    }
                } else {
                    None
                };

                // P0.1 + P1.1: CAS head is now installed (single irreversible commit point crossed!).
                // NEVER roll back disk after CAS success! If CAS dir fsync failed (`cas_warn.is_some()`),
                // retain `pending.json` + `pending-priors/`; otherwise unlink `pending.json` without
                // ever rolling back disk on cleanup error!
                let disk_finalize_warn = if held_persist_lock.is_some() {
                    disk_guard.finalize_after_cas_commit(cas_warn.is_none())
                } else {
                    match disk_guard.finalize_disk_only() {
                        Ok(warn) => warn,
                        Err(err) => Some(err),
                    }
                };

                let (written_pc, _removed_pc, disk_written_paths, _written_non_pc) =
                    prepared_disk_commit.commit_session_trackers(s);
                let mut durability_warnings: Vec<String> = Vec::new();
                if let Some(w) = cas_warn {
                    durability_warnings.push(w);
                }
                if let Some(w) = disk_finalize_warn {
                    durability_warnings.push(w);
                }
                let persistence_warning = if durability_warnings.is_empty() {
                    None
                } else {
                    Some(durability_warnings.join("; "))
                };
                let regeneration_warnings: Vec<String> = durability_warnings.clone();

                // Explicit Save (`Keep`) establishes a new clean disk baseline: clear the S1
                // burst ancestor so subsequent editor saves on the same property within 15s are
                // never mistaken for stale-base writes and clobbered back to the saved value.
                for (rel, _) in &written_pc {
                    if let Some(snap) = s.last_flushed_disk_pc.get_mut(rel) {
                        snap.prev_source = None;
                        snap.flushed_at_ms = 0;
                    }
                }

                // Run deferred compaction ONLY AFTER both disk flush AND CAS head persistence finish!
                s.maybe_auto_compact_and_prune();

                let next_meta = s.workspace.meta().clone();
                s.apply_meta(&next_meta);
                // M32 (`P1-04`) + C6 (`P1-02`): Report the actual finalized post-reactor,
                // post-disk-sync `main` beat/tree/rev!
                let final_rev = s.workspace.rev();
                let final_beat_id = Some(s.workspace.history().live_beat_id().to_string());
                let final_tree_sha = s.workspace.history().live_tree_sha256().to_string();
                s.rev = final_rev;
                // M35 (`P0-02`): Route Keep through the single session publication finalizer so
                // reconciler concurrency history + `pc_incarnations` snapshots/tombstones ALWAYS
                // record kept files and metadata at `final_rev`!
                let post_keep_meta = s.workspace.meta().clone();
                let keep_meta_paths = crate::history_engine::compose::collect_meta_changed_field_paths(
                    &pre_keep_main_meta,
                    &post_keep_meta,
                );
                s.record_workspace_publication(
                    final_rev,
                    author,
                    format!("Keep {ref_key}"),
                    &res.changed_paths,
                    &keep_meta_paths,
                );
                let events = report.events;
                let restored_payload = Some(json!({
                    "rev": s.rev,
                    "beatId": final_beat_id,
                    "changedPaths": res.changed_paths,
                }));

                let out = json!({
                    "ok": true,
                    "refName": ref_key,
                    "rev": final_rev,
                    "beatId": final_beat_id,
                    "treeSha256": final_tree_sha,
                    "changedPaths": res.changed_paths,
                    "diskWrittenPaths": disk_written_paths,
                    "remainingUnsavedPaths": remaining_unsaved_paths,
                    "mutated": res.mutated,
                    "regenerationWarnings": regeneration_warnings,
                    "durabilityWarnings": durability_warnings,
                    "persistenceWarning": persistence_warning,
                });
                (s.rev, out, events, restored_payload)
            } else {
                let mut remaining_unsaved_paths: Vec<String> = Vec::new();
                if is_full_graph_save {
                    s.draft_disk_baselines.remove(&ref_key);
                    s.draft_pending_deletes.remove(&ref_key);
                    s.draft_requested_scopes.remove(&ref_key);
                    let _ = s.workspace.history_mut().delete_take(&ref_key);
                } else {
                    if let Some(draft_view) = s.workspace.history().project_ref(&ref_key) {
                        for item in diff_tree_paths(&s.workspace.history().live_view(), &draft_view)
                        {
                            if let Some(p) = item.get("path").and_then(Value::as_str) {
                                remaining_unsaved_paths.push(p.to_string());
                            }
                        }
                    }
                    for dp in &all_ref_pending_deletes {
                        if !remaining_unsaved_paths.contains(dp) {
                            remaining_unsaved_paths.push(dp.clone());
                        }
                    }
                    // M26 (`P0-5`): Check residual metadata via the SAME helper on the scoped
                    // no-op branch so a scoped Keep that is a document no-op NEVER deletes a Take
                    // carrying unpublished metadata edits!
                    let residual_meta = compute_residual_take_meta(
                        pre_keep_lca_meta.as_ref(),
                        pre_keep_draft_meta.as_ref(),
                        &s.workspace.history().live_view().tree_snapshot().meta,
                        &ref_key,
                    );
                    if remaining_unsaved_paths.is_empty() && residual_meta.is_none() {
                        s.draft_disk_baselines.remove(&ref_key);
                        s.draft_pending_deletes.remove(&ref_key);
                        s.draft_requested_scopes.remove(&ref_key);
                        let _ = s.workspace.history_mut().delete_take(&ref_key);
                    }
                }
                // P1.2: Roll back Take retirement cleanly if pre-commit CAS persistence fails!
                let persistence_warning = if let Some((ref dir, ref lock)) = held_persist_lock {
                    match self.persist_live_draft_store_full_with_held_lock(s, dir, lock) {
                        Ok(warn) => warn,
                        Err(err) => {
                            rollback_in_memory(
                                s,
                                rollback_snap,
                                prev_take_abort,
                                prev_side_state,
                            );
                            return Err(format!("Failed to persist Take retirement to CAS: {err}"));
                        }
                    }
                } else {
                    None
                };
                s.maybe_auto_compact_and_prune();
                let durability_warnings: Vec<String> = persistence_warning.iter().cloned().collect();
                let out = json!({
                    "ok": true,
                    "refName": ref_key,
                    "rev": res.rev,
                    "beatId": res.beat_id,
                    "treeSha256": res.tree_sha256,
                    "changedPaths": res.changed_paths,
                    "diskWrittenPaths": Vec::<String>::new(),
                    "remainingUnsavedPaths": remaining_unsaved_paths,
                    "mutated": res.mutated,
                    "regenerationWarnings": Vec::<String>::new(),
                    "durabilityWarnings": durability_warnings,
                    "persistenceWarning": persistence_warning,
                });
                (s.rev, out, Vec::new(), None)
            }
            }
        };

        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }
        self.emit(session_id, "live_draft_saved", rev, out_val.clone());
        Ok(out_val)
    }

    /// Discard the active live-bar Draft Take cleanly (zero disk files touched!).
    /// Discard (revert) a Draft Take cleanly without touching `main` or disk.
    pub fn live_draft_discard(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<Value, String> {
        self.live_draft_discard_checked(session_id, ref_name, None, None)
    }

    /// Guarded Discard (P1-9): optionally enforces `expected_beat_id` and
    /// `expected_draft_tree_sha256` (tombstone-inclusive!) before discarding so a stale Revert
    /// click NEVER wipes newer draft work staged concurrently by a collaborator or agent!
    pub fn live_draft_discard_checked(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        expected_beat_id: Option<&str>,
        expected_draft_tree_sha256: Option<&str>,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF)
            .to_string();
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{ref_key}` is read-only and cannot be discarded."
            ));
        }
        let (rev, out_val) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, &ref_key)?;
            let prev_ref_head = s.workspace.history().resolve_ref(&ref_key).map(str::to_string);
            if let Some(exp_beat) = expected_beat_id {
                let actual_beat = prev_ref_head.as_deref().unwrap_or("");
                if actual_beat != exp_beat {
                    return Err(format!(
                        "Stale discard rejected: draft `{ref_key}` moved to `{actual_beat}` (expected `{exp_beat}`)."
                    ));
                }
            }
            if let Some(exp_tree) = expected_draft_tree_sha256 {
                let pending_dels: Vec<String> = s
                    .draft_pending_deletes
                    .get(&ref_key)
                    .map(|set| set.iter().cloned().collect())
                    .unwrap_or_default();
                let base_draft_tree = s
                    .workspace
                    .history()
                    .project_ref(&ref_key)
                    .map(|v| v.tree_snapshot().compute_hash())
                    .unwrap_or_else(|| s.workspace.history().live_tree_sha256().to_string());
                let actual_tree = compute_review_draft_hash(&base_draft_tree, &pending_dels);
                if actual_tree != exp_tree {
                    return Err(format!(
                        "Stale discard rejected: draft tree hash `{actual_tree}` changed (expected `{exp_tree}`)."
                    ));
                }
            }
            let prev_side_state = s.snapshot_take_side_state();
            let discarded_paths: Vec<String> = {
                let h = s.workspace.history();
                if let Some(draft_view) = h.project_ref(&ref_key) {
                    diff_tree_paths(&h.live_view(), &draft_view)
                        .into_iter()
                        .filter_map(|v| v.get("path").and_then(Value::as_str).map(str::to_string))
                        .collect()
                } else {
                    Vec::new()
                }
            };
            let deleted = s.workspace.history_mut().delete_take(&ref_key)?;
            s.remove_take_side_state(&ref_key);
            let durability_warning = match self.persist_live_draft_store_full(s) {
                Ok(warn) => warn,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    if let Some(old_beat) = prev_ref_head {
                        let _ = s.workspace.history_mut().create_take(&ref_key, Some(&old_beat));
                    }
                    return Err(format!("Failed to persist live draft discard to disk: {err}"));
                }
            };
            let durability_warnings: Vec<String> = durability_warning.into_iter().collect();
            s.bump_manifest_version();
            let out = json!({
                "ok": true,
                "refName": ref_key,
                "deleted": deleted,
                "changedPaths": discarded_paths,
                "mainBeatId": s.workspace.history().live_beat_id(),
                "mainTreeSha256": s.workspace.history().live_tree_sha256(),
                "durabilityWarnings": durability_warnings,
            });
            (s.rev, out)
        };
        self.emit(session_id, "live_draft_discarded", rev, out_val.clone());
        Ok(out_val)
    }

    /// Synchronously ingest an external disk `.pc` edit into the live session so Vite's
    /// `handleHotUpdate` never races the background polling watcher.
    pub fn live_draft_sync_disk_pc(
        &self,
        session_id: &str,
        pc_path: &str,
    ) -> Result<Value, String> {
        let allowed = self.allowed_roots.read().clone().unwrap_or_default();
        let (rel, disk_path) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let rel = s.normalize_pc_rel(pc_path);
            let Some(canon_full) = s.validate_pc_disk_admission(&rel, &allowed)? else {
                return Ok(json!({ "ok": true, "pcPath": rel, "ingested": false }));
            };
            (rel, canon_full)
        };

        match std::fs::symlink_metadata(&disk_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // M28 (`P1-04`): Explicit disk sync reconciles confirmed deletions too!
                let ingested = self.ingest_external_pc_deletion(session_id, &rel)?;
                return Ok(json!({
                    "ok": true,
                    "pcPath": rel,
                    "deleted": ingested,
                    "ingested": ingested,
                }));
            }
            Ok(m) if !m.is_file() => {
                return Ok(json!({ "ok": true, "pcPath": rel, "ingested": false }));
            }
            Err(e) => {
                return Err(format!("Failed to stat {}: {e}", disk_path.display()));
            }
            Ok(_) => {}
        }
        let content = std::fs::read_to_string(&disk_path)
            .map_err(|e| format!("Failed to read {}: {e}", disk_path.display()))?;
        let ingested = self
            .ingest_external_pc_change(session_id, &rel, &content)?
            .is_some();
        Ok(json!({
            "ok": true,
            "pcPath": rel,
            "ingested": ingested,
        }))
    }

    /// Star Button / Spatial Pin AI Turn: records the pin in `RoomState` and executes a focused
    /// edit strictly against the live-bar Draft Take (`take/live-bar/default`), returning instant
    /// Layer-1 CSS patches + Blast-Radius gate & gallery cards (or queueing cleanly on MCP if no
    /// built-in LLM provider is configured).
    pub async fn live_draft_pin_turn(
        &self,
        session_id: &str,
        prompt: &str,
        target: LivePinTarget,
        ref_name: Option<&str>,
        screenshot_base64: Option<String>,
        author: Option<&str>,
    ) -> Result<Value, String> {
        let clean_prompt = prompt.trim();
        if clean_prompt.is_empty() {
            return Err("Prompt cannot be empty.".to_string());
        }
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF)
            .to_string();
        let author_name = author.unwrap_or("user").to_string();

        // 1. Record pin thread + user message in `s.room` so Live Bar, Studio & MCP stay in sync.
        let (thread_id, target_ws_path, current_source, disk_fp_at_start, project_context, caps) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, &ref_key)?;

            let tid = next_room_id("pin");
            let now = now_epoch_ms();
            let anchor_label = target
                .layer_label
                .clone()
                .or_else(|| target.element_name.clone())
                .or_else(|| target.component_name.clone())
                .or_else(|| target.tag_name.clone())
                .unwrap_or_else(|| "Element".to_string());
            let anchor = ThreadAnchor::Html {
                file: target.file.clone().unwrap_or_default(),
                source_file: None,
                component: target.component_name.clone().unwrap_or_default(),
                source_id_hint: target.node_id.clone().or_else(|| target.src_hint.clone()),
                instance_path: target.instance_path.clone(),
                element_label: Some(anchor_label),
                local_uv: [0.5, 0.5],
                world_fallback: [target.x.unwrap_or(0.0), target.y.unwrap_or(0.0)],
                orphaned: false,
            };
            s.room.create_thread(
                Some(tid.clone()),
                Some(anchor),
                Actor::new(&author_name, ParticipantKind::Human, &author_name),
                now,
            );
            let legacy_msg = ConversationMessage {
                id: next_room_id("msg"),
                at_ms: now,
                role: "user".to_string(),
                author: author_name.clone(),
                text: clean_prompt.to_string(),
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: None,
                style_id: None,
                quick_replies: Vec::new(),
            };
            let room_msg = RoomMessage::from_legacy(&tid, &legacy_msg);
            s.room.append_message(room_msg, now);

            let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();
            let h = s.workspace.history();
            let draft_view = h.project_ref(&ref_key).unwrap_or_else(|| h.live_view());
            let source_map = build_source_map_for_view(&draft_view);
            let resolved_target = resolve_target_ast_context(
                s,
                &draft_view,
                &source_map,
                &target,
                &allowed_roots,
            );
            let resolved_file_from_sm = resolved_target
                .get("file")
                .and_then(Value::as_str)
                .and_then(|f| {
                    if f.trim().ends_with(".pc") {
                        normalize_doc_path(s.parse_pc_rel_path(f).to_workspace_path().as_str()).ok()
                    } else {
                        normalize_ws_path_for_draft(f).ok()
                    }
                });
            let candidate_path = resolved_file_from_sm
                .or_else(|| {
                    target.file.as_deref().and_then(|f| {
                        if f.trim().ends_with(".pc") {
                            normalize_doc_path(s.parse_pc_rel_path(f).to_workspace_path().as_str())
                                .ok()
                        } else {
                            normalize_ws_path_for_draft(f).ok()
                        }
                    })
                })
                .or_else(|| {
                    target
                        .src_hint
                        .as_deref()
                        .and_then(|hint| hint.split(':').next())
                        .and_then(|f| {
                            if f.trim().ends_with(".pc") {
                                normalize_doc_path(
                                    s.parse_pc_rel_path(f).to_workspace_path().as_str(),
                                )
                                .ok()
                            } else {
                                normalize_ws_path_for_draft(f).ok()
                            }
                        })
                })
                .or_else(|| {
                    draft_view
                        .list_pc_rel_paths()
                        .into_iter()
                        .next()
                        .map(|p| format!("pc/{p}"))
                });
            let main_view = h.live_view();
            let read_disk_host_file = |p: &str| -> Option<String> {
                if p.starts_with("pc/") {
                    return None;
                }
                let candidate = resolve_ws_path_on_disk_checked(s, p).ok().flatten()?;
                let canon_cand = SessionStore::canonical_or_absolute(&candidate);
                let inside_root = s.project_root.as_ref().is_some_and(|root| {
                    canon_cand.starts_with(&SessionStore::canonical_or_absolute(root))
                }) || (p.starts_with("engines/")
                    && s.engines_root_dir.as_ref().is_some_and(|er| {
                        canon_cand.starts_with(&SessionStore::canonical_or_absolute(er))
                    }));
                if !inside_root {
                    return None;
                }
                if !allowed_roots.is_empty()
                    && !allowed_roots
                        .iter()
                        .any(|r| canon_cand.starts_with(&SessionStore::canonical_or_absolute(r)))
                {
                    return None;
                }
                std::fs::read_to_string(&candidate).ok()
            };
            let src = candidate_path.as_deref().and_then(|p| {
                // For host (`code/*`) files, if the Take does not yet have a staged draft edit
                // overriding `main`, ALWAYS read live disk first so uncommitted git edits or
                // post-Keep IDE edits are never replaced by a stale `HEAD` / `main` copy!
                let take_has_local_edit =
                    draft_view.read_bytes(p) != main_view.read_bytes(p);
                if !p.starts_with("pc/") && !take_has_local_edit {
                    // When backed by a loose-file project root on disk (not a packed archive),
                    // read strictly from disk so a deleted host file does NOT silently fall back
                    // to a stale workspace `HEAD` copy!
                    if s.project_root.is_some() && !s.is_archive_session() {
                        read_disk_host_file(p)
                    } else {
                        draft_view.read_text(p)
                    }
                } else {
                    draft_view.read_text(p).or_else(|| read_disk_host_file(p))
                }
            });
            let disk_fp_at_start = candidate_path.as_deref().and_then(|p| {
                resolve_ws_path_on_disk(s, p)
                    .and_then(|dst| disk_baseline_fingerprint(&dst).ok())
            });
            let pc_list = draft_view.list_pc_rel_paths();
            let ctx = json!({
                "pcFiles": pc_list,
                "target": &target,
                "resolvedExpression": resolved_target,
            });
            (tid, candidate_path, src, disk_fp_at_start, ctx, self.designer.capabilities())
        };

        self.emit(
            session_id,
            "live_draft_pin_started",
            0,
            json!({
                "threadId": thread_id,
                "refName": ref_key,
                "prompt": clean_prompt,
                "target": target,
            }),
        );

        // 2. If no built-in LLM provider is configured, leave the pin open for MCP / external agents.
        if !caps.ready {
            return Ok(json!({
                "ok": true,
                "mode": "mcp_queued",
                "threadId": thread_id,
                "refName": ref_key,
                "designerReady": false,
                "reply": "Pin queued on WorkspaceChannel for your connected coding agent (MCP).",
            }));
        }

        let Some(ws_path) = target_ws_path else {
            return Ok(json!({
                "ok": true,
                "mode": "mcp_queued",
                "threadId": thread_id,
                "refName": ref_key,
                "designerReady": true,
                "reply": "Pinned element has no editable workspace file mapped yet; queued for external coding agent.",
            }));
        };
        let Some(file_content) = current_source else {
            return Ok(json!({
                "ok": true,
                "mode": "mcp_queued",
                "threadId": thread_id,
                "refName": ref_key,
                "designerReady": true,
                "reply": format!("Target file `{ws_path}` is outside the workspace TreeView; queued for external coding agent."),
            }));
        };

        // 3. Call the DesignerProvider strictly in draft mode (JSON response with full updated file).
        let is_pc = ws_path.ends_with(".pc");
        let system_prompt = if is_pc {
            "You are Dotwork Live Designer editing a Paperclip (.pc) file inside an in-memory live Draft Take.\n\
             Return ONLY valid JSON: {\"reply\": \"short 1-sentence summary\", \"content\": \"<complete updated .pc file>\", \"scope\": \"instance\" | \"component\" | \"system\"}.\n\
             Preserve existing component names, props, imports, and valid Paperclip syntax. Never drop unrelated components."
        } else {
            "You are Dotwork Live Designer editing a UI source file inside an in-memory live Draft Take.\n\
             Prefer surgical patches: return ONLY valid JSON: {\"reply\": \"short 1-sentence summary\", \"edits\": [{\"find\": \"exact existing snippet\", \"replace\": \"updated snippet\"}], \"scope\": \"instance\" | \"component\" | \"system\"} (or \"content\" for small files).\n\
             Preserve exports, types, and surrounding application logic."
        };
        let user_prompt = format!(
            "Target element metadata:\n{}\n\nFile `{ws_path}` current source:\n```\n{file_content}\n```\n\nUser request: {clean_prompt}",
            serde_json::to_string_pretty(&project_context).unwrap_or_default()
        );
        let images: Vec<VisionImageInput> = screenshot_base64
            .filter(|b| !b.trim().is_empty())
            .map(|data_base64| VisionImageInput {
                mime_type: "image/png".to_string(),
                data_base64,
            })
            .into_iter()
            .collect();

        let ai_val = match self
            .designer
            .vision_json(system_prompt, &user_prompt, &images)
            .await
        {
            Ok(v) => v,
            Err(err) => {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "error": err,
                }));
            }
        };

        let reply = ai_val
            .get("reply")
            .and_then(Value::as_str)
            .unwrap_or("Updated live draft.")
            .to_string();
        let next_content = if let Some(edits_val) = ai_val.get("edits") {
            // P2.5: Explicit `"edits": null` MUST fail closed rather than falling through to
            // whole-file `content` replacement (distinguish omitted vs malformed!).
            let Some(edits_arr) = edits_val.as_array() else {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "reply": reply,
                    "error": "Designer `edits` field must be an array.",
                }));
            };
            if edits_arr.is_empty() {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "reply": reply,
                    "error": "Designer `edits` array must not be empty.",
                }));
            }
            let mut patched = file_content.clone();
            for (idx, ed) in edits_arr.iter().enumerate() {
                let Some(find) = ed.get("find").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} is missing a non-empty `find` string."),
                    }));
                };
                let Some(replace) = ed.get("replace").and_then(Value::as_str) else {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} is missing a `replace` string."),
                    }));
                };
                let match_count = patched.matches(find).count();
                if match_count == 0 {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} did not match current file content."),
                    }));
                }
                if match_count > 1 {
                    return Ok(json!({
                        "ok": false,
                        "mode": "error",
                        "threadId": thread_id,
                        "refName": ref_key,
                        "reply": reply,
                        "error": format!("Designer edit #{idx} matched {match_count} locations ambiguously; provide more context."),
                    }));
                }
                patched = patched.replacen(find, replace, 1);
            }
            Some(patched)
        } else {
            None
        }
        .or_else(|| {
            ai_val
                .get("content")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .or_else(|| {
            ai_val
                .as_str()
                .and_then(extract_pc_code_block)
        });

        let Some(updated_src) = next_content.filter(|s| !s.trim().is_empty()) else {
            return Ok(json!({
                "ok": false,
                "mode": "error",
                "threadId": thread_id,
                "refName": ref_key,
                "reply": reply,
                "error": "Designer returned no updated file content.",
            }));
        };

        let req_scope = match (
            target.file.as_deref(),
            target.component_name.as_deref(),
            ai_val.get("scope").and_then(Value::as_str),
        ) {
            (Some(f), Some(c), Some("instance") | None) => Some(RequestedScope::InstanceOnly {
                file: self.normalize_session_pc_rel(session_id, f),
                component_name: c.to_string(),
            }),
            (Some(f), Some(c), Some("component")) => Some(RequestedScope::Component {
                file: self.normalize_session_pc_rel(session_id, f),
                component_name: c.to_string(),
            }),
            _ => Some(RequestedScope::SystemWide),
        };

        // Guard against overlapping AI pin turns or mid-flight IDE edits atomically under the
        // staging write lock (verifies BOTH in-session Take view AND live disk fingerprint!).
        let mut expected_base_hashes = BTreeMap::new();
        expected_base_hashes.insert(ws_path.clone(), crate::sessions::sha256_hex(file_content.as_bytes()));
        let mut expected_disk_fps = BTreeMap::new();
        if let Some(fp) = disk_fp_at_start {
            expected_disk_fps.insert(ws_path.clone(), fp);
        }

        let staged = match self.live_draft_stage_files_checked(
            session_id,
            Some(&ref_key),
            vec![(ws_path.clone(), updated_src)],
            Vec::new(),
            "designer",
            &format!("Pin: {}", clean_prompt.chars().take(48).collect::<String>()),
            req_scope.as_ref(),
            Some(&expected_base_hashes),
            if expected_disk_fps.is_empty() {
                None
            } else {
                Some(&expected_disk_fps)
            },
        ) {
            Ok(v) => v,
            Err(err) => {
                return Ok(json!({
                    "ok": false,
                    "mode": "error",
                    "threadId": thread_id,
                    "refName": ref_key,
                    "error": err,
                }));
            }
        };

        // Mirror assistant reply into the pin thread.
        {
            if let Some(mut s) = self.try_write_session(session_id) {
                let now = now_epoch_ms();
                let legacy_msg = ConversationMessage {
                    id: next_room_id("msg"),
                    at_ms: now,
                    role: "assistant".to_string(),
                    author: "Designer".to_string(),
                    text: reply.clone(),
                    source_ids: Vec::new(),
                    pc_files_touched: Vec::new(),
                    rev: None,
                    style_id: None,
                    quick_replies: Vec::new(),
                };
                let room_msg = RoomMessage::from_legacy(&thread_id, &legacy_msg);
                s.room.append_message(room_msg, now);
            }
        }

        let mut merged = staged;
        if let Some(obj) = merged.as_object_mut() {
            obj.insert("mode".to_string(), json!("applied"));
            obj.insert("threadId".to_string(), json!(thread_id));
            obj.insert("reply".to_string(), json!(reply));
        }
        Ok(merged)
    }
}
