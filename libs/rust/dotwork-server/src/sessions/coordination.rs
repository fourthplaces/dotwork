use super::*;

impl SessionStore {
    /// Unified multiplayer & AI mutation pipeline: validates locks, leases, and path-level
    /// commutative merges against `base_rev`, applies every [`StateOp`] atomically while recording
    /// exact algebraic `inverse_ops`, commits ONE [`WorkspaceTransaction`], and triggers all
    /// interested [`WorkspaceReactor`]s.
    pub fn reconcile_batch(
        &self,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        policy: ConflictPolicy,
    ) -> Result<ReconcileOutcome, String> {
        self.reconcile_batch_inner(session_id, actor, label, base_rev, ops, policy, None, None, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn reconcile_batch_inner(
        &self,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        policy: ConflictPolicy,
        reverts_tx_id: Option<String>,
        mark_undone: Option<(String, bool)>,
        emit_tx_event: bool,
    ) -> Result<ReconcileOutcome, String> {
        self.reconcile_batch_core(
            session_id,
            actor,
            label,
            base_rev,
            ops,
            policy,
            reverts_tx_id,
            mark_undone,
            emit_tx_event,
            Vec::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn reconcile_batch_core(
        &self,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        policy: ConflictPolicy,
        reverts_tx_id: Option<String>,
        mark_undone: Option<(String, bool)>,
        emit_tx_event: bool,
        refactor_suggestions: Vec<paperclip::RefactorSuggestion>,
    ) -> Result<ReconcileOutcome, String> {
        self.reconcile_batch_core_inner(
            session_id,
            actor,
            label,
            base_rev,
            ops,
            policy,
            reverts_tx_id,
            mark_undone,
            emit_tx_event,
            refactor_suggestions,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn reconcile_batch_core_inner(
        &self,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        policy: ConflictPolicy,
        reverts_tx_id: Option<String>,
        mark_undone: Option<(String, bool)>,
        emit_tx_event: bool,
        refactor_suggestions: Vec<paperclip::RefactorSuggestion>,
        pc_paths_normalized: bool,
    ) -> Result<ReconcileOutcome, String> {
        if ops.is_empty() {
            return Err("reconcile_batch requires at least one StateOp.".to_string());
        }
        let now_ms = now_epoch_ms();
        let (rev, status, snap, reactor_events, write_outcome) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;

            // M33 (`P0-02`): Canonicalize client-supplied `StateOp::Pc*` paths ONCE BEFORE
            // stale-replace resolution and reconciler lease/lock admission so admission and commit
            // always target the exact same canonical relative path. Already-canonical replay
            // batches (`pc_paths_normalized == true`) bypass client normalization completely.
            let ops = if pc_paths_normalized {
                ops
            } else {
                s.canonicalize_state_op_pc_paths(ops)
            };
            let (ops, effective_base_rev) =
                match resolve_stale_pc_replace_ops(s, base_rev, ops, policy, true) {
                    Ok(pair) => pair,
                    Err(conflicts) => {
                        let rev = s.rev;
                        let snap = s.snapshot_json();
                        return Ok(ReconcileOutcome {
                            rev,
                            status: ReconcileStatus::Blocked { conflicts },
                            snapshot: snap,
                            write_outcome: None,
                        });
                    }
                };

            let induced_meta_paths = s.compute_induced_meta_field_paths(&ops, true);
            match s.reconciler.prepare_batch_for_session_with_extra_paths(
                &actor,
                None,
                label,
                effective_base_rev,
                s.rev,
                &ops,
                &induced_meta_paths,
                policy,
                now_ms,
            ) {
                ReconcileDecision::Deferred {
                    lease_id,
                    holder,
                    paths,
                } => {
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    (
                        rev,
                        ReconcileStatus::Deferred {
                            lease_id,
                            holder,
                            paths,
                        },
                        snap,
                        Vec::new(),
                        None,
                    )
                }
                ReconcileDecision::Blocked { conflicts } => {
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    (
                        rev,
                        ReconcileStatus::Blocked { conflicts },
                        snap,
                        Vec::new(),
                        None,
                    )
                }
                ReconcileDecision::Apply {
                    ops: validated_ops,
                    merged_over_revs,
                } => {
                    let allowed = self.allowed_roots();
                    let committed = super::tx_commit::commit_validated_state_ops(
                        s,
                        session_id,
                        &self.blobs,
                        &self.reactors,
                        &allowed,
                        &actor,
                        None,
                        label,
                        validated_ops,
                        now_ms,
                        super::tx_commit::StateOpCommitOptions {
                            allow_workspace_ops: false,
                            strict_design_ops: false,
                            require_existing_pc_on_remove: false,
                            validate_pc_replace_syntax: true,
                            dedupe_element_names: false,
                            reattach_room_anchors: false,
                            pc_paths_normalized: true,
                        },
                    )?;

                    if let Some((target_tx_id, flag)) = mark_undone {
                        s.reconciler
                            .mark_undone(&target_tx_id, flag, Some(committed.rev));
                    }
                    let entry = s.reconciler.record_committed(
                        committed.rev,
                        now_ms,
                        actor.clone(),
                        label,
                        committed.forward_applied,
                        committed.inverse_stack,
                        reverts_tx_id,
                    );
                    s.reconciler
                        .extend_entry_touched_paths(&entry.id, committed.induced_meta_paths);
                    let rev = committed.rev;
                    let snap = s.snapshot_json();
                    let report = committed.reactor_report;
                    let write_out = if !committed.pc_touched {
                        None
                    } else {
                        Some(WritePcOutcome {
                            snapshot: snap.clone(),
                            diagnostics: report.pc_diagnostics,
                            hot_reloaded: report.hot_reloaded,
                            html_output: report.html_output,
                            html_patches: report.html_patches,
                            html_patches_by_canvas: report.html_patches_by_canvas,
                            mounted_artifacts_updated: report.mounted_artifacts_updated,
                            nodes: report.nodes,
                            refactor_suggestions: refactor_suggestions.clone(),
                        })
                    };
                    let mut all_events = report.events;
                    if committed.anchors_changed {
                        all_events.push(crate::workspace_reactors::ReactorEvent {
                            event_type: "room_anchors_updated".to_string(),
                            payload: json!({ "rev": rev }),
                        });
                    }
                    (
                        rev,
                        ReconcileStatus::Committed {
                            tx: entry,
                            merged_over_revs,
                        },
                        snap,
                        all_events,
                        write_out,
                    )
                }
            }
        };

        for ev in &reactor_events {
            let mut payload = ev.payload.clone();
            if ev.event_type == "pc_updated" && !refactor_suggestions.is_empty() {
                if let Some(obj) = payload.as_object_mut() {
                    obj.insert(
                        "refactorSuggestions".to_string(),
                        json!(&refactor_suggestions),
                    );
                }
            }
            self.emit(session_id, &ev.event_type, rev, payload);
        }
        match &status {
            ReconcileStatus::Committed {
                tx,
                merged_over_revs,
            } if emit_tx_event => {
                self.emit(
                    session_id,
                    "tx_committed",
                    rev,
                    json!({
                        "tx": tx.summary(),
                        "mergedOverRevs": merged_over_revs,
                    }),
                );
            }
            ReconcileStatus::Committed { .. } => {}
            ReconcileStatus::Deferred {
                lease_id,
                holder,
                paths,
            } => {
                self.emit(
                    session_id,
                    "batch_deferred",
                    rev,
                    json!({
                        "leaseId": lease_id,
                        "holder": holder,
                        "paths": paths,
                    }),
                );
            }
            ReconcileStatus::Blocked { .. } => {}
        }

        // Drain and replay any deferred batches rescued from expired/stolen/evicted leases so
        // accepted deferred work always reaches an explicit committed or blocked outcome.
        let expired_deferred = {
            self.try_write_session(session_id)
                .map(|mut s| s.reconciler.take_pending_deferred(now_epoch_ms()))
                .unwrap_or_default()
        };
        if !expired_deferred.is_empty() {
            let _ = self.replay_deferred_batches(session_id, expired_deferred);
        }

        Ok(ReconcileOutcome {
            rev,
            status,
            snapshot: snap,
            write_outcome,
        })
    }

    pub(crate) fn replay_deferred_batches_pub(
        &self,
        session_id: &str,
        deferred: Vec<crate::reconciler::DeferredBatch>,
    ) -> Result<Vec<ReconcileOutcome>, String> {
        self.replay_deferred_batches(session_id, deferred)
    }

    pub(super) fn replay_deferred_batches(
        &self,
        session_id: &str,
        deferred: Vec<crate::reconciler::DeferredBatch>,
    ) -> Result<Vec<ReconcileOutcome>, String> {
        let mut replayed = Vec::with_capacity(deferred.len());
        for batch in deferred {
            let actor = batch.actor;
            let label = batch.label;
            let base_rev = batch.base_rev;
            match self.reconcile_batch_core_inner(
                session_id,
                actor.clone(),
                &label,
                base_rev,
                batch.ops,
                ConflictPolicy::DeferOnLease,
                None,
                None,
                true,
                Vec::new(),
                // M33 (`P0-01`/`P0-02`): Deferred batches were already canonicalized before
                // deferral; replay them verbatim without re-normalizing paths.
                true,
            ) {
                Ok(outcome) => {
                    if let ReconcileStatus::Blocked { ref conflicts } = outcome.status {
                        self.emit(
                            session_id,
                            "deferred_batch_rejected",
                            outcome.rev,
                            json!({
                                "actor": actor,
                                "label": label,
                                "baseRev": base_rev,
                                "conflicts": conflicts,
                            }),
                        );
                    }
                    replayed.push(outcome);
                }
                Err(err) => {
                    let cur_rev = self
                        .read_session(session_id)
                        .map(|s| s.rev)
                        .unwrap_or_else(|_| base_rev.unwrap_or(0));
                    self.emit(
                        session_id,
                        "deferred_batch_rejected",
                        cur_rev,
                        json!({
                            "actor": actor,
                            "label": label,
                            "baseRev": base_rev,
                            "reason": err,
                        }),
                    );
                }
            }
        }
        Ok(replayed)
    }

    /// Acquire an ephemeral drag/edit lease on a [`FieldPath`] for any participant.
    pub fn acquire_lease(
        &self,
        session_id: &str,
        actor: &Actor,
        path: FieldPath,
        ttl_ms: u64,
    ) -> Result<FieldLease, String> {
        let now_ms = now_epoch_ms();
        let (rev, lease, expired_deferred) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let lease = s
                .reconciler
                .acquire_lease(actor.id.clone(), path, ttl_ms, now_ms)
                .map_err(|c| format!("Field \"{}\" is already held: {:?}", c.path, c.detail))?;
            let expired = s.reconciler.take_pending_deferred(now_ms);
            (s.rev, lease, expired)
        };
        self.emit(session_id, "lease_acquired", rev, json!({ "lease": lease }));
        if !expired_deferred.is_empty() {
            let _ = self.replay_deferred_batches(session_id, expired_deferred);
        }
        Ok(lease)
    }

    /// Inspect currently active leases on `session_id`.
    pub fn list_active_leases(
        &self,
        session_id: &str,
    ) -> Result<Vec<crate::reconciler::FieldLease>, String> {
        let guard = self.read_session(session_id)?;
        Ok(guard.reconciler.active_leases())
    }

    /// Release an active lease and automatically replay any deferred batches queued against it!
    pub fn release_lease(
        &self,
        session_id: &str,
        lease_id: &str,
    ) -> Result<Vec<ReconcileOutcome>, String> {
        let now_ms = now_epoch_ms();
        let (rev, lease, mut deferred) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let (lease, mut deferred) = s
                .reconciler
                .release_lease(lease_id)
                .ok_or_else(|| format!("Unknown lease \"{lease_id}\"."))?;
            deferred.extend(s.reconciler.take_pending_deferred(now_ms));
            (s.rev, lease, deferred)
        };
        self.emit(
            session_id,
            "lease_released",
            rev,
            json!({ "leaseId": lease.id, "path": lease.path.display(), "deferredCount": deferred.len() }),
        );
        self.replay_deferred_batches(session_id, std::mem::take(&mut deferred))
    }

    /// Set or clear a hard [`FieldLock`] on any [`FieldPath`].
    pub fn set_field_lock(
        &self,
        session_id: &str,
        path: FieldPath,
        owner: Option<String>,
        locked: bool,
    ) -> Result<(u64, Value), String> {
        self.set_field_lock_checked(session_id, path, owner, None, locked)
    }

    /// Atomically verify foreign-lock ownership and set or clear a hard [`FieldLock`] inside ONE
    /// `write_session` critical section (`P1-4`, eliminating check-then-act TOCTOU races).
    pub fn set_field_lock_checked(
        &self,
        session_id: &str,
        path: FieldPath,
        owner: Option<String>,
        enforcing_actor: Option<&str>,
        locked: bool,
    ) -> Result<(u64, Value), String> {
        let (rev, snap) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if let Some(tid) = enforcing_actor.map(str::trim).filter(|id| !id.is_empty()) {
                for existing in s.reconciler.active_locks() {
                    if existing.path.conflicts_with(&path)
                        && existing.owner.as_deref() != Some(tid)
                    {
                        let existing_owner = existing.owner.as_deref().unwrap_or("system");
                        return Err(format!(
                            "FieldLock on \"{}\" is owned by \"{existing_owner}\" (cannot be {} by \"{tid}\").",
                            existing.path.display(),
                            if locked { "overwritten" } else { "cleared" }
                        ));
                    }
                }
            }
            if locked {
                s.reconciler.set_lock(path.clone(), owner.clone());
            } else {
                s.reconciler.clear_lock(&path);
            }
            (s.rev, s.snapshot_json())
        };
        self.emit(
            session_id,
            "lock_changed",
            rev,
            json!({ "path": path.display(), "owner": owner, "locked": locked }),
        );
        Ok((rev, snap))
    }

    /// Release all [`FieldLock`]s owned by `owner` (used on ephemeral `ws:human-N` disconnect — `P1-5`).
    pub fn clear_locks_for_owner(&self, session_id: &str, owner: &str) {
        let cleared = {
            let Ok(mut guard) = self.write_session(session_id) else {
                return;
            };
            let s = &mut *guard;
            let paths = s.reconciler.clear_locks_for_owner(owner);
            (s.rev, paths)
        };
        let (rev, paths) = cleared;
        for path in paths {
            self.emit(
                session_id,
                "lock_changed",
                rev,
                json!({ "path": path.display(), "owner": owner, "locked": false }),
            );
        }
    }

    /// Per-actor Undo: reverses ONLY `actor`'s most recent non-undone transaction via its exact
    /// inverse ops through the same reconciler — preserving concurrent peer/AI work cleanly!
    pub fn undo_actor(
        &self,
        session_id: &str,
        actor: Actor,
    ) -> Result<Option<ReconcileOutcome>, String> {
        let target = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.reconciler.latest_undoable_for_actor(&actor.id).cloned()
        };
        let Some(entry) = target else {
            return Ok(None);
        };
        let label = format!("Undo: {}", entry.label);
        // C7 (`P1-09`): Supply `Some(entry.rev)` as concurrency base so `RejectOnConflict`
        // detects any intervening peer edit to the same field instead of overwriting it!
        let outcome = self.reconcile_batch_core_inner(
            session_id,
            actor,
            &label,
            Some(entry.rev),
            entry.inverse_ops,
            ConflictPolicy::RejectOnConflict,
            Some(entry.id.clone()),
            Some((entry.id, true)),
            true,
            Vec::new(),
            true,
        )?;
        Ok(Some(outcome))
    }

    /// Per-actor Redo: reapplies `actor`'s most recently undone transaction cleanly.
    pub fn redo_actor(
        &self,
        session_id: &str,
        actor: Actor,
    ) -> Result<Option<ReconcileOutcome>, String> {
        let target = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.reconciler.latest_redoable_for_actor(&actor.id).cloned()
        };
        let Some(entry) = target else {
            return Ok(None);
        };
        let label = format!("Redo: {}", entry.label);
        // C9 (`P1-01`): Use `undone_at_rev` (the revision produced by Undo) as the concurrency
        // base for Redo so legitimate create -> Undo -> Redo is never blocked by its own Undo,
        // while any peer edit after Undo STILL conflicts!
        let redo_base_rev = entry.undone_at_rev.or(Some(entry.rev));
        let outcome = self.reconcile_batch_core_inner(
            session_id,
            actor,
            &label,
            redo_base_rev,
            entry.forward_ops,
            ConflictPolicy::RejectOnConflict,
            None,
            Some((entry.id, false)),
            true,
            Vec::new(),
            true,
        )?;
        Ok(Some(outcome))
    }

    /// Selective Revert: reverts any specific transaction `tx_id` (authored by self, another human,
    /// or an AI agent) without rewinding unrelated edits.
    pub fn revert_tx(
        &self,
        session_id: &str,
        tx_id: &str,
        by_actor: Actor,
    ) -> Result<ReconcileOutcome, String> {
        let entry = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.reconciler
                .entry_by_id(tx_id)
                .cloned()
                .ok_or_else(|| format!("Transaction \"{tx_id}\" not found."))?
        };
        if entry.inverse_ops.is_empty() {
            return Err(format!("Transaction \"{tx_id}\" has no revertible operations."));
        }
        let label = format!("Revert: {}", entry.label);
        // C7 (`P1-09`): Supply `Some(entry.rev)` so selective Revert detects intervening edits!
        self.reconcile_batch_core_inner(
            session_id,
            by_actor,
            &label,
            Some(entry.rev),
            entry.inverse_ops,
            ConflictPolicy::RejectOnConflict,
            Some(entry.id.clone()),
            Some((entry.id, true)),
            true,
            Vec::new(),
            true,
        )
    }

}

pub(super) fn parse_conflict_policy(params: &Value) -> ConflictPolicy {
    params
        .get("policy")
        .or_else(|| params.get("conflictPolicy"))
        .and_then(|v| serde_json::from_value::<ConflictPolicy>(v.clone()).ok())
        .unwrap_or(ConflictPolicy::RejectOnConflict)
}

pub(super) fn finish_reconciled_command(
    store: &SessionStore,
    session_id: &str,
    command: &str,
    origin: &str,
    params: &Value,
    outcome: ReconcileOutcome,
) -> Result<(u64, Value), String> {
    match outcome.status {
        ReconcileStatus::Committed {
            tx,
            merged_over_revs,
        } => {
            store.emit(
                session_id,
                "command_applied",
                outcome.rev,
                json!({
                    "command": command,
                    "origin": origin,
                    "rev": outcome.rev,
                    "params": params,
                    "tx": tx.summary(),
                    "mergedOverRevs": merged_over_revs,
                }),
            );
            Ok((outcome.rev, outcome.snapshot))
        }
        ReconcileStatus::Deferred {
            holder,
            lease_id,
            ..
        } => Err(format!(
            "Deferred: field is currently held by active lease `{lease_id}` ({holder})."
        )),
        ReconcileStatus::Blocked { conflicts } => Err(format!(
            "Conflict: {}",
            serde_json::to_string(&conflicts).unwrap_or_else(|_| format!("{conflicts:?}"))
        )),
    }
}

pub(super) fn apply_design_op_with_inverse(
    d: &mut SessionDesign,
    op: &DesignFieldOp,
) -> Option<DesignFieldOp> {
    match op {
        DesignFieldOp::SetParam { key, value } => {
            let prev = d.params.insert(key.clone(), value.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetParam {
                    key: key.clone(),
                    value: old,
                },
                None => DesignFieldOp::RemoveParam { key: key.clone() },
            })
        }
        DesignFieldOp::RemoveParam { key } => {
            let old = d.params.remove(key)?;
            Some(DesignFieldOp::SetParam {
                key: key.clone(),
                value: old,
            })
        }
        DesignFieldOp::SetRole { key, hex } => {
            let prev = d.roles.insert(key.clone(), hex.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetRole {
                    key: key.clone(),
                    hex: old,
                },
                None => DesignFieldOp::RemoveRole { key: key.clone() },
            })
        }
        DesignFieldOp::RemoveRole { key } => {
            let old = d.roles.remove(key)?;
            Some(DesignFieldOp::SetRole {
                key: key.clone(),
                hex: old,
            })
        }
        DesignFieldOp::SetScene { scene } => {
            let prev = d.scene.replace(scene.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetScene { scene: old },
                None => DesignFieldOp::ClearScene,
            })
        }
        DesignFieldOp::ClearScene => {
            let old = d.scene.take()?;
            Some(DesignFieldOp::SetScene { scene: old })
        }
        DesignFieldOp::SetTrigger { trigger } => {
            let prev = d.active_trigger.replace(trigger.clone());
            Some(match prev {
                Some(old) => DesignFieldOp::SetTrigger { trigger: old },
                None => DesignFieldOp::ClearTrigger,
            })
        }
        DesignFieldOp::ClearTrigger => {
            let old = d.active_trigger.take()?;
            Some(DesignFieldOp::SetTrigger { trigger: old })
        }
    }
}

