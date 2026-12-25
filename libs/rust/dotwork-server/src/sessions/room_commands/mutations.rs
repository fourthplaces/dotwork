//! Reconciled session command mutations and unified `main` history navigation (Undo, Redo, Restore).

use super::*;

impl SessionStore {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dispatch_reconciled_command(
        &self,
        session_id: &str,
        command: &str,
        params: &Value,
        origin: &str,
        transport_actor_id: Option<&str>,
        expected_rev: Option<u64>,
        cmd_actor: &Actor,
    ) -> Option<Result<(u64, Value), String>> {
        let is_reconciled = matches!(
            command,
            "doc.mutate"
                | "pc.mutate"
                | "pc.refactor"
                | "brushwork.entity.transform"
                | "params.set"
                | "roles.set"
                | "scene.set"
                | "trigger.select"
                | "params.reset"
                | "lease.acquire"
                | "lease.release"
                | "lock.set"
                | "lock.clear"
                | "undo.actor"
                | "redo.actor"
                | "tx.revert"
        );
        if !is_reconciled {
            return None;
        }
        Some(self.dispatch_reconciled_command_inner(
            session_id,
            command,
            params,
            origin,
            transport_actor_id,
            expected_rev,
            cmd_actor,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_reconciled_command_inner(
        &self,
        session_id: &str,
        command: &str,
        params: &Value,
        origin: &str,
        transport_actor_id: Option<&str>,
        expected_rev: Option<u64>,
        cmd_actor: &Actor,
    ) -> Result<(u64, Value), String> {
        let mut guard = self.write_session(session_id)?;
        let s = &mut *guard;
        match command {
            "params.set" => {
                let values = params
                    .get("values")
                    .and_then(Value::as_object)
                    .or_else(|| params.as_object())
                    .ok_or_else(|| "params.set requires an object of values".to_string())?;
                let design_id = s.active_design_id.clone();
                let mut ops = Vec::new();
                let mut keys_changed = Vec::new();
                for (k, v) in values {
                    if k == "values" {
                        continue;
                    }
                    let bare = k.strip_prefix("param.").unwrap_or(k);
                    ops.push(StateOp::Design {
                        design_id: design_id.clone(),
                        op: DesignFieldOp::SetParam {
                            key: k.clone(),
                            value: v.clone(),
                        },
                    });
                    keys_changed.push(bare.to_string());
                }
                let label = if keys_changed.len() == 1 {
                    format!("Adjusted {}", keys_changed[0])
                } else {
                    "Adjusted parameters".to_string()
                };
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                drop(guard);
                let outcome = self.reconcile_batch_inner(
                    session_id,
                    actor,
                    &label,
                    expected_rev,
                    ops,
                    policy,
                    None,
                    None,
                    false,
                )?;
                return finish_reconciled_command(self, session_id, command, origin, params, outcome);
            }
            "roles.set" => {
                let values = params
                    .get("roles")
                    .and_then(Value::as_object)
                    .or_else(|| params.as_object())
                    .ok_or_else(|| "roles.set requires role hex colors".to_string())?;
                let design_id = s.active_design_id.clone();
                let mut ops = Vec::new();
                for (k, v) in values {
                    if let Some(hex) = v.as_str() {
                        ops.push(StateOp::Design {
                            design_id: design_id.clone(),
                            op: DesignFieldOp::SetRole {
                                key: k.clone(),
                                hex: hex.to_string(),
                            },
                        });
                    }
                }
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                drop(guard);
                let outcome = self.reconcile_batch_inner(
                    session_id,
                    actor,
                    "Updated palette roles",
                    expected_rev,
                    ops,
                    policy,
                    None,
                    None,
                    false,
                )?;
                return finish_reconciled_command(self, session_id, command, origin, params, outcome);
            }
            "scene.set" | "trigger.select" => {
                // P1-9: Route scene/trigger selection through the canonical reconciler so
                // FieldLocks, FieldLeases, and per-actor Undo/Redo apply uniformly!
                let design_id = s.active_design_id.clone();
                let d = s.active_design_mut()?;
                let mut ops = Vec::new();
                let mut chosen = None;
                if let Some(id) = params
                    .get("scene")
                    .or_else(|| params.get("trigger"))
                    .or_else(|| params.get("id"))
                    .and_then(Value::as_str)
                {
                    chosen = Some(id.to_string());
                    ops.push(StateOp::Design {
                        design_id: design_id.clone(),
                        op: DesignFieldOp::SetTrigger {
                            trigger: id.to_string(),
                        },
                    });
                    if d.triggers.iter().any(|t| t.id == id && t.kind == "scene") {
                        ops.push(StateOp::Design {
                            design_id,
                            op: DesignFieldOp::SetScene {
                                scene: id.to_string(),
                            },
                        });
                    }
                }
                let label = chosen
                    .map(|id| format!("State: {id}"))
                    .unwrap_or_else(|| "Changed state".to_string());
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                drop(guard);
                let outcome = self.reconcile_batch_inner(
                    session_id,
                    actor,
                    &label,
                    expected_rev,
                    ops,
                    policy,
                    None,
                    None,
                    false,
                )?;
                return finish_reconciled_command(self, session_id, command, origin, params, outcome);
            }
            "params.reset" => {
                // P1-9: Route `params.reset` through canonical reconciler FieldLock/Lease checks!
                let design_id = s.active_design_id.clone();
                let d = s.active_design_mut()?;
                let mut ops = Vec::new();
                for k in d.params.keys().cloned().collect::<Vec<_>>() {
                    ops.push(StateOp::Design {
                        design_id: design_id.clone(),
                        op: DesignFieldOp::RemoveParam { key: k },
                    });
                }
                for k in d.roles.keys().cloned().collect::<Vec<_>>() {
                    ops.push(StateOp::Design {
                        design_id: design_id.clone(),
                        op: DesignFieldOp::RemoveRole { key: k },
                    });
                }
                if d.scene.is_some() {
                    ops.push(StateOp::Design {
                        design_id: design_id.clone(),
                        op: DesignFieldOp::ClearScene,
                    });
                }
                if ops.is_empty() {
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    return Ok((rev, snap));
                }
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                drop(guard);
                let outcome = self.reconcile_batch_inner(
                    session_id,
                    actor,
                    "Reset parameters",
                    expected_rev,
                    ops,
                    policy,
                    None,
                    None,
                    false,
                )?;
                return finish_reconciled_command(self, session_id, command, origin, params, outcome);
            }
            "doc.mutate" => {
                let raw_ops = params
                    .get("ops")
                    .ok_or_else(|| "doc.mutate requires an \"ops\" array.".to_string())?;
                let ops: Vec<StateOp> = serde_json::from_value(raw_ops.clone())
                    .map_err(|e| format!("Invalid doc.mutate ops: {e}"))?;
                let label = params
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("Updated document")
                    .to_string();
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                drop(guard);
                let outcome = self.reconcile_batch_inner(
                    session_id,
                    actor,
                    &label,
                    expected_rev,
                    ops,
                    policy,
                    None,
                    None,
                    false,
                )?;
                return finish_reconciled_command(self, session_id, command, origin, params, outcome);
            }
            "pc.mutate" => {
                let path = params
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| s.pc_entries.first().map(|e| e.path.clone()))
                    .ok_or_else(|| "pc.mutate requires \"path\" (no .pc file in session).".to_string())?;
                let raw_ops = params
                    .get("ops")
                    .ok_or_else(|| "pc.mutate requires an \"ops\" array.".to_string())?;
                let pc_ops: Vec<paperclip::MutationOp> = serde_json::from_value(raw_ops.clone())
                    .map_err(|e| format!("Invalid pc.mutate ops: {e}"))?;
                let ops: Vec<StateOp> = pc_ops
                    .into_iter()
                    .map(|op| StateOp::Pc {
                        path: path.clone(),
                        op,
                    })
                    .collect();
                let label = params
                    .get("label")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Mutated pc/{path}"));
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                drop(guard);
                let old_tree = self.pc_layer_tree(session_id, Some(&path)).ok();
                let outcome = self.reconcile_batch_inner(
                    session_id,
                    actor,
                    &label,
                    expected_rev,
                    ops,
                    policy,
                    None,
                    None,
                    false,
                )?;
                let (rev, mut snap) =
                    finish_reconciled_command(self, session_id, command, origin, params, outcome)?;
                if let (Some(old_t), Ok(new_t)) = (old_tree, self.pc_layer_tree(session_id, Some(&path))) {
                    let id_remap = compute_layer_tree_id_remap(&old_t, &new_t);
                    if !id_remap.is_empty() {
                        if let Some(obj) = snap.as_object_mut() {
                            obj.insert("idRemap".to_string(), json!(id_remap));
                        }
                    }
                }
                return Ok((rev, snap));
            }
            "pc.refactor" => {
                let op_val = params
                    .get("op")
                    .filter(|v| v.is_object())
                    .unwrap_or(params);
                let op: paperclip::GraphMutationOp = serde_json::from_value(op_val.clone())
                    .map_err(|e| format!("Invalid pc.refactor op: {e}"))?;
                let dry_run = params
                    .get("dryRun")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                drop(guard);
                let mut res = self.apply_pc_graph_op_with_options(
                    session_id,
                    op,
                    actor,
                    expected_rev,
                    policy,
                    dry_run,
                    true,
                )?;
                let rev = res.get("rev").and_then(Value::as_u64).unwrap_or(0);
                let mut snap = res
                    .as_object_mut()
                    .and_then(|o| o.remove("snapshot"))
                    .unwrap_or_else(|| json!({}));
                if let Some(obj) = snap.as_object_mut() {
                    obj.insert("refactorResult".to_string(), res.clone());
                }
                if !dry_run {
                    self.emit(
                        session_id,
                        "command_applied",
                        rev,
                        json!({
                            "command": command,
                            "origin": origin,
                            "rev": rev,
                            "params": params,
                            "refactorResult": res,
                        }),
                    );
                }
                return Ok((rev, snap));
            }
            "brushwork.entity.transform" => {
                // Hold resolution loads from `pc/`-relative sources; accept `pc/x.pc` too.
                let path = params
                    .get("path")
                    .and_then(Value::as_str)
                    .map(|p| p.trim().trim_start_matches('/').trim_start_matches("pc/").to_string())
                    .or_else(|| {
                        s.pc_entries
                            .iter()
                            .find(|e| e.target == "dotwork/brushwork")
                            .map(|e| e.path.clone())
                    })
                    .unwrap_or_else(|| "brushwork.pc".to_string());
                let plan =
                    brushwork_transforms::build_transform_plan(&s.workspace, &path, params)?;
                let ops: Vec<StateOp> = plan
                    .pc_ops
                    .into_iter()
                    .map(|op| StateOp::Pc {
                        path: path.clone(),
                        op,
                    })
                    .collect();
                let label = plan.label;
                let policy = parse_conflict_policy(params);
                let actor = cmd_actor.clone();
                let resolved_rev = expected_rev.or(Some(s.rev));
                drop(guard);
                let old_tree = self.pc_layer_tree(session_id, Some(&path)).ok();
                let outcome = self.reconcile_batch_inner(
                    session_id,
                    actor,
                    &label,
                    resolved_rev,
                    ops,
                    policy,
                    None,
                    None,
                    false,
                )?;
                let (rev, mut snap) =
                    finish_reconciled_command(self, session_id, command, origin, params, outcome)?;
                if let (Some(old_t), Ok(new_t)) = (old_tree, self.pc_layer_tree(session_id, Some(&path))) {
                    let id_remap = compute_layer_tree_id_remap(&old_t, &new_t);
                    if !id_remap.is_empty() {
                        if let Some(obj) = snap.as_object_mut() {
                            obj.insert("idRemap".to_string(), json!(id_remap));
                        }
                    }
                }
                return Ok((rev, snap));
            }
            "lease.acquire" => {
                let raw_path = params
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "lease.acquire requires \"path\".".to_string())?;
                let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(5_000);
                let actor = cmd_actor.clone();
                drop(guard);
                let _ = self.acquire_lease(session_id, &actor, FieldPath::parse(raw_path), ttl_ms)?;
                return self.snapshot(session_id);
            }
            "lease.release" => {
                let lease_id = params
                    .get("leaseId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "lease.release requires \"leaseId\".".to_string())?
                    .to_string();
                if let Some(tid) = transport_actor_id.map(str::trim).filter(|s| !s.is_empty()) {
                    if let Some(lease) = s
                        .reconciler
                        .active_leases()
                        .into_iter()
                        .find(|l| l.id == lease_id)
                    {
                        if lease.holder != tid {
                            return Err(format!(
                                "FieldLease \"{lease_id}\" is owned by \"{}\" (cannot be released by \"{tid}\").",
                                lease.holder
                            ));
                        }
                    }
                }
                drop(guard);
                let _ = self.release_lease(session_id, &lease_id)?;
                return self.snapshot(session_id);
            }
            "lock.set" | "lock.clear" => {
                let raw_path = params
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("{command} requires \"path\"."))?;
                let actor = cmd_actor.clone();
                let field_path = FieldPath::parse(raw_path);
                let locked = command == "lock.set";
                drop(guard);
                // M26 (`P1-4`): Verify foreign-lock conflicts and mutate atomically inside one
                // `write_session` critical section.
                return self.set_field_lock_checked(
                    session_id,
                    field_path,
                    Some(actor.id),
                    transport_actor_id,
                    locked,
                );
            }
            "undo.actor" => {
                let actor = cmd_actor.clone();
                drop(guard);
                return match self.undo_actor(session_id, actor)? {
                    Some(outcome) => finish_reconciled_command(self, session_id, command, origin, params, outcome),
                    None => self.snapshot(session_id),
                };
            }
            "redo.actor" => {
                let actor = cmd_actor.clone();
                drop(guard);
                return match self.redo_actor(session_id, actor)? {
                    Some(outcome) => finish_reconciled_command(self, session_id, command, origin, params, outcome),
                    None => self.snapshot(session_id),
                };
            }
            "tx.revert" => {
                let tx_id = params
                    .get("txId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "tx.revert requires \"txId\".".to_string())?
                    .to_string();
                let actor = cmd_actor.clone();
                drop(guard);
                let outcome = self.revert_tx(session_id, &tx_id, actor)?;
                return finish_reconciled_command(self, session_id, command, origin, params, outcome);
            }
            _ => unreachable!("checked by dispatch_reconciled_command"),
        }
    }

    pub fn history(&self, session_id: &str) -> Result<Value, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(json!({
            "rev": s.rev,
            "cursor": s.workspace.history_cursor(),
            "canUndo": s.workspace.can_undo(),
            "canRedo": s.workspace.can_redo(),
            "entries": s.workspace.history_summaries(),
            "blobCount": s.workspace.blob_count(),
        }))
    }

    pub fn undo(&self, session_id: &str) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        self.undo_checked(session_id, None)
    }

    pub fn undo_checked(
        &self,
        session_id: &str,
        expected_rev: Option<u64>,
    ) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        let (_rev, cp, snap) = self.undo_checked_with_rev(session_id, expected_rev)?;
        Ok((cp, snap))
    }

    pub fn undo_checked_with_rev(
        &self,
        session_id: &str,
        expected_rev: Option<u64>,
    ) -> Result<(u64, Option<ProjectCheckpointSummary>, Value), String> {
        self.execute_main_navigation(session_id, MainNavigationOp::Undo, expected_rev)
    }

    pub fn redo(&self, session_id: &str) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        self.redo_checked(session_id, None)
    }

    pub fn redo_checked(
        &self,
        session_id: &str,
        expected_rev: Option<u64>,
    ) -> Result<(Option<ProjectCheckpointSummary>, Value), String> {
        let (_rev, cp, snap) = self.redo_checked_with_rev(session_id, expected_rev)?;
        Ok((cp, snap))
    }

    pub fn redo_checked_with_rev(
        &self,
        session_id: &str,
        expected_rev: Option<u64>,
    ) -> Result<(u64, Option<ProjectCheckpointSummary>, Value), String> {
        self.execute_main_navigation(session_id, MainNavigationOp::Redo, expected_rev)
    }

    pub fn restore_history(
        &self,
        session_id: &str,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
    ) -> Result<(ProjectCheckpointSummary, Value), String> {
        self.restore_history_checked(session_id, checkpoint_id, cursor, None)
    }

    pub fn restore_history_checked(
        &self,
        session_id: &str,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
        expected_rev: Option<u64>,
    ) -> Result<(ProjectCheckpointSummary, Value), String> {
        let (_rev, cp, snap) =
            self.restore_history_checked_with_rev(session_id, checkpoint_id, cursor, expected_rev)?;
        Ok((cp, snap))
    }

    pub fn restore_history_checked_with_rev(
        &self,
        session_id: &str,
        checkpoint_id: Option<&str>,
        cursor: Option<usize>,
        expected_rev: Option<u64>,
    ) -> Result<(u64, ProjectCheckpointSummary, Value), String> {
        let (rev, cp_opt, snap) = self.execute_main_navigation(
            session_id,
            MainNavigationOp::Restore {
                checkpoint_id,
                cursor,
            },
            expected_rev,
        )?;
        let cp = cp_opt.ok_or_else(|| "Requested history checkpoint not found.".to_string())?;
        Ok((rev, cp, snap))
    }

    /// Single unified `main` history navigation executor shared by Undo, Redo, and Restore:
    /// enforces `expectedRev`, `undo_stack` containment (blocking Take bypasses), active
    /// `FieldLock`/`FieldLease`s, host-disk freshness, atomic rollback via `SessionRollbackSnapshot`,
    /// and metadata-preserving reactor projection (`allow_meta_mutation = false`, fixing C6 `P1-04`).
    fn execute_main_navigation(
        &self,
        session_id: &str,
        op: MainNavigationOp<'_>,
        expected_rev: Option<u64>,
    ) -> Result<(u64, Option<ProjectCheckpointSummary>, Value), String> {
        let (op_label, warn_source, reactor_reason) = match op {
            MainNavigationOp::Undo => ("Undo", "undo", WorkspaceChangeReason::Undo),
            MainNavigationOp::Redo => ("Redo", "redo", WorkspaceChangeReason::Redo),
            MainNavigationOp::Restore { .. } => {
                ("Restore", "restore", WorkspaceChangeReason::Restore)
            }
        };
        let allowed_roots = self.allowed_roots();
        let (rev, cp, payload, events, snap) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            // C7 (`P1-02`): Hydrate any persisted local history DAG on direct navigation (Undo /
            // Redo / Restore) without requiring callers to hit `/draft/manifest` first!
            self.hydrate_persisted_live_draft_if_present(s, crate::history_engine::MAIN_REF)?;
            if let Some(exp) = expected_rev {
                if exp == 0 {
                    return Err("Revision conflict: expectedRev must be >= 1.".to_string());
                }
                if s.rev != exp {
                    return Err(format!(
                        "Revision conflict: expected {exp}, session is at {}.",
                        s.rev
                    ));
                }
            }
            if let MainNavigationOp::Restore {
                checkpoint_id: Some(cid_raw),
                ..
            } = op
            {
                let cid = cid_raw.trim();
                if !cid.is_empty() && !s.workspace.history().undo_stack_contains(cid) {
                    return Err(format!(
                        "Checkpoint `{cid}` is not on `main`'s undo stack; use `history_apply` or Keep to publish a Take beat."
                    ));
                }
            }
            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(std::path::Path::to_path_buf)
            {
                let dir = crate::sessions::live_draft::live_draft_persist_dir(&root);
                let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
                // Phase 5 (Contract 2.2 Rule 2 — Behavioral Migration Ledger ruling):
                // If an already-hydrated session has `observed_cas_gen != disk_cas_gen`, fail
                // closed BEFORE mutating host files (eliminating split-brain host-write + warning).
                // Callers explicitly reload via `SessionStore::refresh_from_cas`.
                self.verify_persisted_generation_for_write(s, &dir)?;
                Some(lock)
            } else {
                None
            };
            let rollback_snap = s.capture_rollback_snapshot();
            let prev_live_beat_id = s.workspace.history().live_beat_id().to_string();
            let pre_fps: BTreeMap<String, String> = s
                .workspace
                .history()
                .live_docs()
                .keys()
                .filter_map(|p| s.observed_pc_disk_fp(p).map(|fp| (p.clone(), fp)))
                .collect();
            let prev_meta = s.workspace.meta().clone();
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            let mut events = Vec::new();
            let mut durability_warnings: Vec<String> = Vec::new();
            let nav_res = match op {
                MainNavigationOp::Undo => s.workspace.undo(),
                MainNavigationOp::Redo => s.workspace.redo(),
                MainNavigationOp::Restore {
                    checkpoint_id,
                    cursor,
                } => s.workspace.restore(checkpoint_id, cursor),
            };
            let cp = if let Some(res) = nav_res {
                let nav_changed_paths =
                    s.collect_nav_changed_paths(&prev_live_beat_id, &res.changed_paths);
                let mut lock_check_paths = nav_changed_paths.clone();
                lock_check_paths.extend(
                    crate::history_engine::compose::collect_meta_changed_field_paths(
                        &prev_meta,
                        &res.meta,
                    ),
                );
                let active_locks = s.reconciler.blocking_paths_for_actor(None, now_epoch_ms());
                let lock_hits = crate::history_engine::compose::find_locked_path_conflicts(
                    &lock_check_paths,
                    &active_locks,
                );
                if !lock_hits.is_empty() {
                    s.restore_rollback_snapshot(rollback_snap);
                    return Err(format!(
                        "{op_label} blocked by active FieldLock/FieldLease(s): {}",
                        lock_hits.join(", ")
                    ));
                }
                let verified_fps = if !s.is_archive_session() {
                    match crate::sessions::live_draft::verify_disk_matches_snapshot_fps(
                        s,
                        &nav_changed_paths,
                        &pre_fps,
                    ) {
                        Ok(fps) => Some(fps),
                        Err(err) => {
                            s.restore_rollback_snapshot(rollback_snap);
                            return Err(format!("{op_label} blocked by newer disk edits: {err}"));
                        }
                    }
                } else {
                    None
                };
                s.apply_meta(&res.meta);
                s.rev = res.rev;
                let nav_tx_id = format!(
                    "nav-{}-{}-{}",
                    std::process::id(),
                    now_epoch_ms(),
                    s.rev
                );
                let nav_cas_marker = match held_persist_lock.as_ref() {
                    Some(lock) => {
                        let Some(root) = s.draft_persist_anchor().map(std::path::Path::to_path_buf)
                        else {
                            s.restore_rollback_snapshot(rollback_snap);
                            return Err(format!("{op_label} missing persist anchor for held lock."));
                        };
                        let dir = crate::sessions::live_draft::live_draft_persist_dir(&root);
                        match crate::history_engine::persist::next_head_generation_strict(&dir) {
                            Ok(target_gen) => Some(DiskTxCasCommitMarker {
                                cas_dir: lock.dir().to_string_lossy().to_string(),
                                target_generation: target_gen,
                                tx_id: nav_tx_id.clone(),
                            }),
                            Err(err) => {
                                s.restore_rollback_snapshot(rollback_snap);
                                return Err(format!("{op_label} failed reading CAS head: {err}"));
                            }
                        }
                    }
                    None => None,
                };
                let (prepared_nav, disk_guard_opt) = match s
                    .persist_changed_workspace_pc_to_disk_for_navigation_two_phase(
                        &nav_changed_paths,
                        &allowed_roots,
                        verified_fps.as_ref(),
                        &pre_mutation_tree_sha,
                        &prev_live_beat_id,
                        held_persist_lock.as_ref(),
                        nav_cas_marker,
                    ) {
                    Ok(pair) => pair,
                    Err(err) => {
                        s.restore_rollback_snapshot(rollback_snap);
                        return Err(format!("{op_label} failed to persist files to disk: {err}"));
                    }
                };
                s.maybe_auto_compact_and_prune();
                let final_meta = s.workspace.meta().clone();
                s.apply_meta(&final_meta);
                s.rev = s.workspace.rev();
                let prev_last_disk_flushed_non_pc = s.last_disk_flushed_non_pc.clone();
                prepared_nav.apply_non_pc_flushed_fps_for_cas(s);
                // Audit P1-6 + C9 (`P1-02`): Two-phase atomic host + CAS head commit!
                // Install CAS `head.json` carrying `nav_tx_id` BEFORE unlinking `pending.json`.
                // If CAS head persistence fails BEFORE head rename, roll back BOTH host files
                // AND in-memory state cleanly (ZERO split-brain host-write + warning!).
                let cas_warn = if let Some(ref lock) = held_persist_lock {
                    if let Some(root) = s.draft_persist_anchor().map(std::path::Path::to_path_buf) {
                        let dir = crate::sessions::live_draft::live_draft_persist_dir(&root);
                        let tx_arg = disk_guard_opt.as_ref().map(|_| nav_tx_id.as_str());
                        match self.persist_live_draft_store_full_with_held_lock_and_tx(
                            s, &dir, lock, tx_arg,
                        ) {
                            Ok(warn) => warn,
                            Err(err) => {
                                let final_err = if let Some(guard) = disk_guard_opt {
                                    match guard.rollback(format!(
                                        "{op_label} failed to persist history head after staging host files: {err}"
                                    )) {
                                        Err(rb_err) => rb_err,
                                        Ok(_) => format!(
                                            "{op_label} rolled back host files because history head persistence failed: {err}"
                                        ),
                                    }
                                } else {
                                    format!("{op_label} failed to persist history head: {err}")
                                };
                                s.last_disk_flushed_non_pc = prev_last_disk_flushed_non_pc;
                                s.restore_rollback_snapshot(rollback_snap);
                                return Err(final_err);
                            }
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(w) = cas_warn.as_ref() {
                    durability_warnings.push(w.clone());
                }
                if let Some(guard) = disk_guard_opt {
                    let disk_finalize_warn = if held_persist_lock.is_some() {
                        guard.finalize_after_cas_commit(cas_warn.is_none())
                    } else {
                        match guard.finalize_disk_only() {
                            Ok(w) => w,
                            Err(e) => Some(e),
                        }
                    };
                    if let Some(w) = disk_finalize_warn {
                        durability_warnings.push(w);
                    }
                }
                let _ = prepared_nav.commit_session_trackers(s);
                // Invalidate actor-undo entries ONLY AFTER both host disk & CAS head succeed!
                s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
                // C6 (`P1-04`): Rebuild derived projections (`html_cache`, bundler HMR) WITHOUT
                // mutating authoritative restored checkpoint metadata (`allow_meta_mutation = false`)!
                let report = s.run_reactors_with_meta_policy(
                    &self.reactors,
                    &nav_changed_paths,
                    reactor_reason,
                    false,
                );
                events = report.events;
                for w in &durability_warnings {
                    events.push(crate::workspace_reactors::ReactorEvent {
                        event_type: "durability_warning".to_string(),
                        payload: json!({ "warning": w, "source": warn_source }),
                    });
                }
                Some(s.workspace.current_checkpoint_summary().unwrap_or(res.checkpoint))
            } else {
                None
            };
            let payload = cp.as_ref().map(|c| {
                json!({
                    "rev": s.rev,
                    "cursor": s.workspace.history_cursor(),
                    "canUndo": s.workspace.can_undo(),
                    "canRedo": s.workspace.can_redo(),
                    "checkpoint": c,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.workspace.history_summaries(),
                    "durabilityWarnings": durability_warnings,
                })
            });
            (s.rev, cp, payload, events, s.snapshot_json())
        };
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        if let Some(p) = payload {
            self.emit(session_id, "project_restored", rev, p);
        }
        Ok((rev, cp, snap))
    }
}

enum MainNavigationOp<'a> {
    Undo,
    Redo,
    Restore {
        checkpoint_id: Option<&'a str>,
        cursor: Option<usize>,
    },
}
