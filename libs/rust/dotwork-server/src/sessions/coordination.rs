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
        if ops.is_empty() {
            return Err("reconcile_batch requires at least one StateOp.".to_string());
        }
        let now_ms = now_epoch_ms();
        let (rev, status, snap, reactor_events, write_outcome) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;

            let (ops, effective_base_rev) =
                match resolve_stale_pc_replace_ops(s, base_rev, ops, policy) {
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

            match s.reconciler.prepare_batch(
                &actor,
                label,
                effective_base_rev,
                s.rev,
                &ops,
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
                    // Stage PC document edits per file so errors remain 100% atomic.
                    let mut staged_pc: BTreeMap<String, paperclip::Document> = BTreeMap::new();
                    let mut staged_pc_raw: BTreeMap<String, String> = BTreeMap::new();
                    let mut staged_pc_removed: Vec<String> = Vec::new();
                    let mut staged_designs = s.designs.clone();
                    let mut forward_applied: Vec<StateOp> = Vec::with_capacity(validated_ops.len());
                    let mut inverse_stack: Vec<StateOp> = Vec::with_capacity(validated_ops.len());

                    for op in validated_ops {
                        match op {
                            StateOp::Pc { path, op: pc_op } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                if clean.is_empty() || clean.contains("..") {
                                    return Err(format!("Invalid .pc path \"{path}\"."));
                                }
                                let doc = match staged_pc.entry(clean.clone()) {
                                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                                    std::collections::btree_map::Entry::Vacant(e) => {
                                        let full = format!("pc/{clean}");
                                        let src = staged_pc_raw
                                            .remove(&clean)
                                            .or_else(|| s.workspace.read_text(&full))
                                            .ok_or_else(|| {
                                                format!("Paperclip file \"{full}\" not found in session.")
                                            })?;
                                        let parsed = paperclip::parse_document(&src, &clean)
                                            .map_err(|err| err.to_string())?;
                                        e.insert(parsed)
                                    }
                                };
                                let inv_pc = paperclip::apply_mutation_with_inverse(doc, &pc_op)
                                    .ok_or_else(|| {
                                        format!(
                                            "Mutation op did not match any node in \"pc/{clean}\": {pc_op:?}"
                                        )
                                    })?;
                                forward_applied.push(StateOp::Pc {
                                    path: clean.clone(),
                                    op: pc_op,
                                });
                                inverse_stack.push(StateOp::Pc {
                                    path: clean,
                                    op: inv_pc,
                                });
                            }
                            StateOp::PcReplace { path, content } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                if clean.is_empty() || clean.contains("..") {
                                    return Err(format!("Invalid .pc path \"{path}\"."));
                                }
                                let _parsed = paperclip::parse_document(&content, &clean)
                                    .map_err(|err| err.to_string())?;
                                let full = format!("pc/{clean}");
                                let prev = staged_pc
                                    .remove(&clean)
                                    .map(|d| paperclip::serialize_document(&d))
                                    .or_else(|| staged_pc_raw.get(&clean).cloned())
                                    .or_else(|| s.workspace.read_text(&full));
                                staged_pc_removed.retain(|p| p != &clean);
                                staged_pc_raw.insert(clean.clone(), content.clone());
                                forward_applied.push(StateOp::PcReplace {
                                    path: clean.clone(),
                                    content,
                                });
                                match prev {
                                    Some(old_text) => inverse_stack.push(StateOp::PcReplace {
                                        path: clean,
                                        content: old_text,
                                    }),
                                    None => inverse_stack.push(StateOp::PcRemove { path: clean }),
                                }
                            }
                            StateOp::PcRemove { path } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                if clean.is_empty() || clean.contains("..") {
                                    return Err(format!("Invalid .pc path \"{path}\"."));
                                }
                                let full = format!("pc/{clean}");
                                let prev = staged_pc
                                    .remove(&clean)
                                    .map(|d| paperclip::serialize_document(&d))
                                    .or_else(|| staged_pc_raw.remove(&clean))
                                    .or_else(|| s.workspace.read_text(&full));
                                staged_pc_removed.push(clean.clone());
                                forward_applied.push(StateOp::PcRemove { path: clean.clone() });
                                if let Some(old_text) = prev {
                                    inverse_stack.push(StateOp::PcReplace {
                                        path: clean,
                                        content: old_text,
                                    });
                                }
                            }
                            StateOp::Design {
                                design_id,
                                op: d_op,
                            } => {
                                let target_id = if design_id.trim().is_empty() {
                                    s.active_design_id.clone()
                                } else {
                                    design_id
                                };
                                let idx = staged_designs
                                    .iter()
                                    .position(|d| d.id == target_id)
                                    .or((!staged_designs.is_empty()).then_some(0))
                                    .ok_or_else(|| {
                                        format!("Design \"{target_id}\" not found in session.")
                                    })?;
                                let d = &mut staged_designs[idx];
                                let real_id = d.id.clone();
                                let inv_d = apply_design_op_with_inverse(d, &d_op);
                                forward_applied.push(StateOp::Design {
                                    design_id: real_id.clone(),
                                    op: d_op,
                                });
                                if let Some(inv) = inv_d {
                                    inverse_stack.push(StateOp::Design {
                                        design_id: real_id,
                                        op: inv,
                                    });
                                }
                            }
                            StateOp::WorkspaceText { .. }
                            | StateOp::WorkspaceBlob { .. }
                            | StateOp::WorkspaceRemove { .. } => {
                                return Err(
                                    "WorkspaceText/Blob/Remove ops are supported via channel reconciler batches."
                                        .to_string(),
                                );
                            }
                        }
                    }

                    // All ops validated & staged cleanly -> commit atomically!
                    s.designs = staged_designs;
                    let mut tx =
                        WorkspaceTransaction::new(actor.id.clone(), actor.history_by(), label);
                    tx.style_id = s.last_style_id.clone();
                    let mut changed_paths = Vec::new();
                    let mut committed_pc_hashes: Vec<(String, String)> = Vec::new();
                    let mut written_pc_files: Vec<(String, String)> = Vec::new();
                    let mut touched_pc_paths: Vec<String> = Vec::new();
                    for (clean, doc) in &staged_pc {
                        let full = format!("pc/{clean}");
                        let target = doc.effective_target().to_string();
                        let stem = Path::new(clean)
                            .file_stem()
                            .and_then(OsStr::to_str)
                            .unwrap_or("main")
                            .to_string();
                        if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == *clean) {
                            existing.target = target;
                        } else {
                            s.pc_entries.push(PcEntrypoint {
                                id: stem.clone(),
                                path: clean.clone(),
                                target,
                                label: stem,
                                active: false,
                            });
                        }
                        let serialized = paperclip::serialize_document(doc);
                        touched_pc_paths.push(clean.clone());
                        if actor.id != "tool:fs-watch" && actor.id != "p:filesystem" {
                            committed_pc_hashes.push((
                                clean.clone(),
                                crate::dotproj::sha256_hex(serialized.as_bytes()),
                            ));
                            written_pc_files.push((clean.clone(), serialized.clone()));
                        }
                        tx.ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: serialized,
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        changed_paths.push(full);
                    }
                    for (clean, raw) in &staged_pc_raw {
                        let full = format!("pc/{clean}");
                        if let Ok(parsed) = paperclip::parse_document(raw, clean) {
                            let target = parsed.effective_target().to_string();
                            let stem = Path::new(clean)
                                .file_stem()
                                .and_then(OsStr::to_str)
                                .unwrap_or("main")
                                .to_string();
                            if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == *clean) {
                                existing.target = target;
                            } else {
                                s.pc_entries.push(PcEntrypoint {
                                    id: stem.clone(),
                                    path: clean.clone(),
                                    target,
                                    label: stem,
                                    active: false,
                                });
                            }
                        }
                        touched_pc_paths.push(clean.clone());
                        if actor.id != "tool:fs-watch" && actor.id != "p:filesystem" {
                            committed_pc_hashes.push((
                                clean.clone(),
                                crate::dotproj::sha256_hex(raw.as_bytes()),
                            ));
                            written_pc_files.push((clean.clone(), raw.clone()));
                        }
                        tx.ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: raw.clone(),
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        changed_paths.push(full);
                    }
                    for clean in &staged_pc_removed {
                        let full = format!("pc/{clean}");
                        s.pc_entries.retain(|e| e.path != *clean);
                        touched_pc_paths.push(clean.clone());
                        tx.ops.push(DocOp::Delete { path: full.clone() });
                        changed_paths.push(full);
                    }
                    tx.next_meta = Some(s.capture_meta());
                    let commit = s.workspace.commit(tx)?;
                    s.rev = commit.rev;
                    s.snapshot_pc_files_at_current_rev(&touched_pc_paths);

                    // Update pending Studio hash frontier ONLY AFTER `workspace.commit` succeeded,
                    // then flush committed `.pc` edits back to disk so changes survive restarts.
                    if actor.id == "tool:fs-watch" || actor.id == "p:filesystem" {
                        for clean in touched_pc_paths {
                            s.recent_studio_pc_hashes.remove(&clean);
                        }
                    } else {
                        for clean in &staged_pc_removed {
                            s.recent_studio_pc_hashes.remove(clean);
                        }
                        for (clean, h) in committed_pc_hashes {
                            let hist = s
                                .recent_studio_pc_hashes
                                .entry(clean)
                                .or_default();
                            if hist.back() != Some(&h) {
                                hist.push_back(h);
                                while hist.len() > 16 {
                                    hist.pop_front();
                                }
                            }
                        }
                        let allowed = self.allowed_roots();
                        s.persist_pc_changes_to_disk(&written_pc_files, &staged_pc_removed, &allowed);
                    }

                    let report = if changed_paths.is_empty() {
                        ReactorReport::default()
                    } else {
                        s.run_reactors(
                            &self.reactors,
                            &changed_paths,
                            WorkspaceChangeReason::Commit,
                        )
                    };

                    // Re-resolve HTML Room comment anchors after any `.pc` commit so deleted
                    // components/targets explicitly become `orphaned` instead of silently drifting.
                    let anchors_changed = if !changed_paths.is_empty() {
                        s.reconcile_room_anchors()
                    } else {
                        false
                    };
                    if anchors_changed {
                        if let Some(ref sp) = s.source_path {
                            let _ = s.room.persist_to_dotproj_dir(sp);
                        }
                    }

                    inverse_stack.reverse();
                    if let Some((target_tx_id, flag)) = mark_undone {
                        s.reconciler.mark_undone(&target_tx_id, flag);
                    }
                    let entry = s.reconciler.record_committed(
                        s.rev,
                        now_ms,
                        actor.clone(),
                        label,
                        forward_applied,
                        inverse_stack,
                        reverts_tx_id,
                    );
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    let pc_touched = !staged_pc.is_empty() || !staged_pc_raw.is_empty() || !staged_pc_removed.is_empty();
                    let write_out = if !pc_touched {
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
                    if anchors_changed {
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
                        "tx": tx,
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

        Ok(ReconcileOutcome {
            rev,
            status,
            snapshot: snap,
            write_outcome,
        })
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
        let (rev, lease) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let lease = s
                .reconciler
                .acquire_lease(actor.id.clone(), path, ttl_ms, now_ms)
                .map_err(|c| format!("Field \"{}\" is already held: {:?}", c.path, c.detail))?;
            (s.rev, lease)
        };
        self.emit(session_id, "lease_acquired", rev, json!({ "lease": lease }));
        Ok(lease)
    }

    /// Release an active lease and automatically replay any deferred batches queued against it!
    pub fn release_lease(
        &self,
        session_id: &str,
        lease_id: &str,
    ) -> Result<Vec<ReconcileOutcome>, String> {
        let (rev, lease, deferred) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let (lease, deferred) = s
                .reconciler
                .release_lease(lease_id)
                .ok_or_else(|| format!("Unknown lease \"{lease_id}\"."))?;
            (s.rev, lease, deferred)
        };
        self.emit(
            session_id,
            "lease_released",
            rev,
            json!({ "leaseId": lease.id, "path": lease.path.display(), "deferredCount": deferred.len() }),
        );
        let mut replayed = Vec::with_capacity(deferred.len());
        for batch in deferred {
            let outcome = self.reconcile_batch(
                session_id,
                batch.actor,
                &batch.label,
                None,
                batch.ops,
                ConflictPolicy::DeferOnLease,
            )?;
            replayed.push(outcome);
        }
        Ok(replayed)
    }

    /// Set or clear a hard [`FieldLock`] on any [`FieldPath`].
    pub fn set_field_lock(
        &self,
        session_id: &str,
        path: FieldPath,
        owner: Option<String>,
        locked: bool,
    ) -> Result<(u64, Value), String> {
        let (rev, snap) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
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

    /// Per-actor Undo: reverses ONLY `actor`'s most recent non-undone transaction via its exact
    /// inverse ops through the same reconciler — preserving concurrent peer/AI work cleanly!
    pub fn undo_actor(
        &self,
        session_id: &str,
        actor: Actor,
    ) -> Result<Option<ReconcileOutcome>, String> {
        let target = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.reconciler.latest_undoable_for_actor(&actor.id).cloned()
        };
        let Some(entry) = target else {
            return Ok(None);
        };
        let label = format!("Undo: {}", entry.label);
        let outcome = self.reconcile_batch_inner(
            session_id,
            actor,
            &label,
            None,
            entry.inverse_ops,
            ConflictPolicy::RejectOnConflict,
            Some(entry.id.clone()),
            Some((entry.id, true)),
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
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.reconciler.latest_redoable_for_actor(&actor.id).cloned()
        };
        let Some(entry) = target else {
            return Ok(None);
        };
        let label = format!("Redo: {}", entry.label);
        let outcome = self.reconcile_batch_inner(
            session_id,
            actor,
            &label,
            None,
            entry.forward_ops,
            ConflictPolicy::RejectOnConflict,
            None,
            Some((entry.id, false)),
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
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.reconciler
                .entry_by_id(tx_id)
                .cloned()
                .ok_or_else(|| format!("Transaction \"{tx_id}\" not found."))?
        };
        if entry.inverse_ops.is_empty() {
            return Err(format!("Transaction \"{tx_id}\" has no revertible operations."));
        }
        let label = format!("Revert: {}", entry.label);
        self.reconcile_batch_inner(
            session_id,
            by_actor,
            &label,
            None,
            entry.inverse_ops,
            ConflictPolicy::RejectOnConflict,
            Some(entry.id.clone()),
            Some((entry.id, true)),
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
                    "tx": tx,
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

