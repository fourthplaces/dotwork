//! Atomic multi-file `Committed | Rejected` reconciliation and per-session `txGroupId` undo/redo/revert.

use super::*;
use crate::sessions::tx_commit::{commit_validated_state_ops, StateOpCommitOptions};

/// Validate a non-`.pc` workspace path for `WorkspaceText` / `WorkspaceBlob` / `WorkspaceRemove`.
/// Strictly forbids `..`, backslashes, `pc/` (must go through Paperclip AST validation),
/// `room/`, `blobs/`, and when `allow_code == false` also forbids `code/`.
pub(in crate::sessions) fn sanitize_workspace_write_path(raw: &str, allow_code: bool) -> Result<String, String> {
    let clean = raw.trim().trim_start_matches('/');
    if clean.is_empty()
        || clean.contains("..")
        || clean.contains('\\')
        || clean == "pc"
        || clean.starts_with("pc/")
        || clean == "room"
        || clean.starts_with("room/")
        || clean == "blobs"
        || clean.starts_with("blobs/")
        || (!allow_code && (clean == "code" || clean.starts_with("code/")))
    {
        return Err(format!(
            "Invalid or protected workspace path \"{raw}\" (`.pc` files must use pcOps; `code/` must use codeWrites)."
        ));
    }
    Ok(clean.to_string())
}

impl SessionStore {
    /// Execute a multi-file atomic `StateOp` batch for a channel `Session`:
    /// - Strictly binary `Committed | Rejected` (NO server-side `Deferred`).
    /// - Enforces `ChannelPolicy::DocMutate` and server-side rate budgets.
    /// - Implicitly updates session Volatile presence (`activeDocument`, `selection`, `activity`).
    /// - Deterministically mints `Step` + `Revision` entries when explicit `thread_id` is supplied.
    #[allow(clippy::too_many_arguments)]
    pub fn reconcile_channel_batch(
        &self,
        workspace_id: &str,
        session_id: &str,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        tx_group_id: Option<String>,
        thread_id: Option<String>,
    ) -> Result<ChannelBatchOutcome, String> {
        self.reconcile_channel_batch_with_epoch(
            workspace_id,
            session_id,
            label,
            None,
            base_rev,
            ops,
            tx_group_id,
            thread_id,
        )
    }

    /// Variant of [`Self::reconcile_channel_batch`] that additionally enforces `base_epoch`
    /// so stale edits across an external `git checkout` / epoch bump are cleanly rejected.
    #[allow(clippy::too_many_arguments)]
    pub fn reconcile_channel_batch_with_epoch(
        &self,
        workspace_id: &str,
        session_id: &str,
        label: &str,
        base_epoch: Option<u64>,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        tx_group_id: Option<String>,
        thread_id: Option<String>,
    ) -> Result<ChannelBatchOutcome, String> {
        self.reconcile_channel_batch_with_epoch_inner(
            workspace_id,
            session_id,
            label,
            base_epoch,
            base_rev,
            ops,
            tx_group_id,
            thread_id,
            false,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn reconcile_channel_batch_with_epoch_inner(
        &self,
        workspace_id: &str,
        session_id: &str,
        label: &str,
        base_epoch: Option<u64>,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        tx_group_id: Option<String>,
        thread_id: Option<String>,
        pc_paths_normalized: bool,
        expected_pc_targets: Option<(
            &std::collections::BTreeMap<String, bool>,
            &std::collections::BTreeMap<String, Option<u64>>,
        )>,
    ) -> Result<ChannelBatchOutcome, String> {
        if ops.is_empty() {
            return Err("reconcile_channel_batch requires at least one StateOp.".to_string());
        }
        let now_ms = now_epoch_ms();
        let (sess_snapshot, actor) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?
                .clone();
            authorize_command(sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
            let actor = actor_from_session(&sess);
            (sess, actor)
        };
        self.rate_limiter
            .lock()
            .check_and_record(&sess_snapshot.principal.id, RateBucketKind::DocMutate, now_ms)?;

        let (doc_hint, source_ids_hint) = extract_source_ids_from_ops(&ops);

        let (
            outcome,
            implicit_frame,
            minted_entries,
            reactor_events,
        ) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;
            s.roster.get_mut().touch(session_id, now_ms);

            if let Some(exp_epoch) = base_epoch {
                if exp_epoch != s.epoch {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts: vec![FieldConflict {
                            path: "workspace.epoch".to_string(),
                            detail: crate::reconciler::ConflictReason::EpochMismatch {
                                expected_epoch: exp_epoch,
                                current_epoch: s.epoch,
                            },
                        }],
                    });
                }
            }

            // M35 (`P1-02`): Validate staged `.pc` target existence AND per-file `IncarnationId`
            // ATOMICALLY under the write lock immediately before staging/publication!
            if let Some((expected_existed, expected_incarnations)) = expected_pc_targets {
                let target_drift = super::staging::detect_staged_target_existence_drift_maps(
                    s,
                    expected_existed,
                    expected_incarnations,
                );
                if !target_drift.is_empty() {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts: target_drift,
                    });
                }
            }

            // M33/M34 (`P0-02`, `P1-05`): Canonicalize client-supplied `StateOp::Pc*` paths BEFORE
            // stale-replace resolution and reconciler conflict/lease admission; skip if the caller
            // already canonicalized via `lower_variation_to_state_ops` (`pc_paths_normalized: true`).
            let ops = if pc_paths_normalized {
                ops
            } else {
                s.canonicalize_state_op_pc_paths(ops)
            };
            let (ops, effective_base_rev) = match resolve_stale_pc_replace_ops(
                s,
                base_rev,
                ops,
                ConflictPolicy::RejectOnConflict,
                true,
            ) {
                Ok(pair) => pair,
                Err(conflicts) => {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts,
                    });
                }
            };

            let induced_meta_paths = s.compute_induced_meta_field_paths(&ops, true);
            match s.reconciler.prepare_batch_for_session_with_extra_paths(
                &actor,
                Some(session_id),
                label,
                effective_base_rev,
                s.rev,
                &ops,
                &induced_meta_paths,
                ConflictPolicy::RejectOnConflict,
                now_ms,
            ) {
                ReconcileDecision::Blocked { conflicts } => {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts,
                    });
                }
                ReconcileDecision::Deferred { .. } => {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts: Vec::new(),
                    });
                }
                ReconcileDecision::Apply {
                    ops: validated_ops,
                    merged_over_revs,
                } => {
                    let allowed = self.allowed_roots();
                    let committed = commit_validated_state_ops(
                        s,
                        workspace_id,
                        &self.blobs,
                        &self.reactors,
                        &allowed,
                        &actor,
                        Some(session_id),
                        label,
                        validated_ops,
                        now_ms,
                        StateOpCommitOptions {
                            allow_workspace_ops: true,
                            strict_design_ops: true,
                            require_existing_pc_on_remove: true,
                            validate_pc_replace_syntax: true,
                            dedupe_element_names: true,
                            reattach_room_anchors: true,
                            pc_paths_normalized: true,
                        },
                    )?;
                    let rev = committed.rev;
                    let epoch = committed.epoch;
                    let changed_files = committed.changed_files;
                    let combined_remap = committed.combined_remap;
                    let reactor_report = committed.reactor_report;

                    let entry = s.reconciler.record_committed_with_meta(
                        rev,
                        now_ms,
                        actor.clone(),
                        Some(session_id.to_string()),
                        tx_group_id.clone(),
                        label,
                        committed.forward_applied,
                        committed.inverse_stack,
                        None,
                    );
                    s.reconciler
                        .extend_entry_touched_paths(&entry.id, committed.induced_meta_paths);

                    let affected_files = compute_affected_pc_files(s, &changed_files);

                    // Implicit presence derived server-side from document mutation (Blueprint §7.1).
                    let implicit_doc = changed_files
                        .first()
                        .cloned()
                        .or(doc_hint)
                        .unwrap_or_else(|| "workspace".to_string());
                    let implicit_frame = s.roster.get_mut().record_implicit_edit_presence(
                        session_id,
                        epoch,
                        rev,
                        &implicit_doc,
                        source_ids_hint,
                        label.to_string(),
                        thread_id.as_deref(),
                        now_ms,
                    );

                    // Deterministic server-minted Step + Revision entries when `thread_id` is explicit.
                    let mut minted = Vec::new();
                    if let Some(ref tid) = thread_id {
                        let step_msg = RoomMessage {
                            id: next_room_id("step"),
                            thread_id: tid.clone(),
                            actor: actor.clone(),
                            kind: RoomEntryKind::Step,
                            text: label.to_string(),
                            at_ms: now_ms,
                            client_msg_id: None,
                            tx_id: Some(entry.id.clone()),
                            tx_group_id: tx_group_id.clone(),
                            rev: Some(rev),
                            step: Some(RoomStepMeta {
                                action: "doc.mutate".to_string(),
                                summary: label.to_string(),
                                detail: if changed_files.is_empty() {
                                    None
                                } else {
                                    Some(changed_files.join(", "))
                                },
                                status: StepStatus::Ok,
                                duration_ms: Some(0),
                            }),
                            streaming: false,
                            refs: changed_files
                                .iter()
                                .map(|f| RoomRef {
                                    kind: "file".to_string(),
                                    value: f.clone(),
                                })
                                .collect(),
                            mentions: Vec::new(),
                            delegated_origin: sess_snapshot.principal.is_delegated(),
                            source_ids: Vec::new(),
                            pc_files_touched: changed_files.clone(),
                            quick_replies: Vec::new(),
                            reply_to: None,
                            to: Vec::new(),
                            attachments: Vec::new(),
                            blocks: Vec::new(),
                            author_session_id: Some(session_id.to_string()),
                            reactions: BTreeMap::new(),
                        };
                        let (stored_step, ins_s) = s.room.append_message(step_msg, now_ms);
                        if ins_s {
                            minted.push(stored_step);
                        }

                        let rev_msg = RoomMessage {
                            id: next_room_id("rev"),
                            thread_id: tid.clone(),
                            actor: actor.clone(),
                            kind: RoomEntryKind::Revision,
                            text: format!("Applied rev {rev}: {label}"),
                            at_ms: now_ms,
                            client_msg_id: None,
                            tx_id: Some(entry.id.clone()),
                            tx_group_id: tx_group_id.clone(),
                            rev: Some(rev),
                            step: None,
                            streaming: false,
                            refs: vec![RoomRef {
                                kind: "tx".to_string(),
                                value: entry.id.clone(),
                            }],
                            mentions: Vec::new(),
                            delegated_origin: sess_snapshot.principal.is_delegated(),
                            source_ids: Vec::new(),
                            pc_files_touched: changed_files.clone(),
                            quick_replies: Vec::new(),
                            reply_to: None,
                            to: Vec::new(),
                            attachments: Vec::new(),
                            blocks: Vec::new(),
                            author_session_id: Some(session_id.to_string()),
                            reactions: BTreeMap::new(),
                        };
                        let (stored_rev, ins_r) = s.room.append_message(rev_msg, now_ms);
                        if ins_r {
                            minted.push(stored_rev);
                        }
                    }

                    if !minted.is_empty() {
                        if let Some(ref sp) = s.source_path {
                            let _ = s.room.persist_to_dotproj_dir(sp);
                        }
                    }

                    let outcome = ChannelBatchOutcome::Committed {
                        epoch,
                        rev,
                        tx_id: entry.id,
                        tx_group_id,
                        merged_over_revs,
                        changed_files,
                        affected_files,
                        id_remap: combined_remap,
                    };
                    (outcome, implicit_frame, minted, reactor_report.events)
                }
            }
        };

        if let ChannelBatchOutcome::Committed {
            epoch,
            rev,
            ref tx_id,
            ref tx_group_id,
            ref changed_files,
            ref affected_files,
            ref id_remap,
            ..
        } = outcome
        {
            self.emit(
                workspace_id,
                "reconcile_committed",
                rev,
                json!({
                    "epoch": epoch,
                    "rev": rev,
                    "txId": tx_id,
                    "txGroupId": tx_group_id,
                    "sessionId": session_id,
                    "changedFiles": changed_files,
                    "affectedFiles": affected_files,
                    "idRemap": id_remap,
                }),
            );
            if let Some(frame) = implicit_frame {
                self.emit_volatile(
                    workspace_id,
                    "presence_volatile",
                    rev,
                    json!({ "frame": frame }),
                );
            }
            for m in minted_entries {
                self.emit(
                    workspace_id,
                    "room_message_appended",
                    rev,
                    json!({ "threadId": m.thread_id, "message": m }),
                );
            }
            for ev in reactor_events {
                self.emit(workspace_id, &ev.event_type, rev, ev.payload);
            }
        }

        Ok(outcome)
    }

    /// All-or-nothing per-Session group Undo checking `base_rev = Some(min_group_rev)` (Blueprint §3 & L5/L8).
    pub fn undo_channel_session(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> Result<Option<ChannelBatchOutcome>, String> {
        let (actor, group_entries, min_rev) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::UndoSelf)?;
            let Some((entries, min_rev)) =
                s.reconciler.latest_undoable_group(Some(session_id), &sess.principal.id)
            else {
                return Ok(None);
            };
            (actor_from_session(&sess), entries, min_rev)
        };

        let mut combined_inverse = Vec::new();
        let entry_ids: Vec<String> = group_entries.iter().map(|e| e.id.clone()).collect();
        let label = if group_entries.len() == 1 {
            format!("Undo: {}", group_entries[0].label)
        } else {
            format!("Undo group ({} steps)", group_entries.len())
        };
        for e in &group_entries {
            combined_inverse.extend(e.inverse_ops.clone());
        }

        let outcome = self.reconcile_channel_undo_or_redo(
            workspace_id,
            session_id,
            actor,
            &label,
            Some(min_rev),
            combined_inverse,
            entry_ids,
            true,
        )?;
        Ok(Some(outcome))
    }

    /// All-or-nothing per-Session group Redo checking `base_rev = Some(undo_rev)`.
    pub fn redo_channel_session(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> Result<Option<ChannelBatchOutcome>, String> {
        let (actor, group_entries, undo_rev) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::UndoSelf)?;
            let Some((entries, undo_rev)) =
                s.reconciler.latest_redoable_group(Some(session_id), &sess.principal.id)
            else {
                return Ok(None);
            };
            (actor_from_session(&sess), entries, undo_rev)
        };

        let mut combined_forward = Vec::new();
        let entry_ids: Vec<String> = group_entries.iter().map(|e| e.id.clone()).collect();
        let label = if group_entries.len() == 1 {
            format!("Redo: {}", group_entries[0].label)
        } else {
            format!("Redo group ({} steps)", group_entries.len())
        };
        for e in &group_entries {
            combined_forward.extend(e.forward_ops.clone());
        }

        let outcome = self.reconcile_channel_undo_or_redo(
            workspace_id,
            session_id,
            actor,
            &label,
            Some(undo_rev),
            combined_forward,
            entry_ids,
            false,
        )?;
        Ok(Some(outcome))
    }

    /// Revert an entire `tx_group_id` (invoked from a server-minted "Undo turn" chip).
    pub fn revert_channel_tx_group(
        &self,
        workspace_id: &str,
        session_id: &str,
        tx_group_id: &str,
    ) -> Result<ChannelBatchOutcome, String> {
        let (actor, group_entries, min_rev) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::RevertOtherTx)?;
            let (entries, min_rev) = s
                .reconciler
                .undoable_group_by_id(tx_group_id)
                .ok_or_else(|| format!("Transaction group \"{tx_group_id}\" not found or already reverted."))?;
            (actor_from_session(&sess), entries, min_rev)
        };
        let mut combined_inverse = Vec::new();
        let entry_ids: Vec<String> = group_entries.iter().map(|e| e.id.clone()).collect();
        for e in &group_entries {
            combined_inverse.extend(e.inverse_ops.clone());
        }
        self.reconcile_channel_undo_or_redo(
            workspace_id,
            session_id,
            actor,
            &format!("Revert group {tx_group_id}"),
            Some(min_rev),
            combined_inverse,
            entry_ids,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn reconcile_channel_undo_or_redo(
        &self,
        workspace_id: &str,
        session_id: &str,
        actor: Actor,
        label: &str,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        target_entry_ids: Vec<String>,
        mark_undone: bool,
    ) -> Result<ChannelBatchOutcome, String> {
        let now_ms = now_epoch_ms();
        let (outcome, reactor_events) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;

            let (ops, effective_base_rev) = match resolve_stale_pc_replace_ops(
                s,
                base_rev,
                ops,
                ConflictPolicy::RejectOnConflict,
                true,
            ) {
                Ok(pair) => pair,
                Err(conflicts) => {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts,
                    });
                }
            };

            let induced_meta_paths = s.compute_induced_meta_field_paths(&ops, true);
            match s.reconciler.prepare_batch_for_session_with_extra_paths(
                &actor,
                Some(session_id),
                label,
                effective_base_rev,
                s.rev,
                &ops,
                &induced_meta_paths,
                ConflictPolicy::RejectOnConflict,
                now_ms,
            ) {
                ReconcileDecision::Blocked { conflicts } => {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts,
                    });
                }
                ReconcileDecision::Deferred { .. } => {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts: Vec::new(),
                    });
                }
                ReconcileDecision::Apply {
                    ops: validated_ops,
                    merged_over_revs,
                } => {
                    let allowed = self.allowed_roots();
                    let committed = commit_validated_state_ops(
                        s,
                        workspace_id,
                        &self.blobs,
                        &self.reactors,
                        &allowed,
                        &actor,
                        Some(session_id),
                        label,
                        validated_ops,
                        now_ms,
                        StateOpCommitOptions {
                            allow_workspace_ops: true,
                            strict_design_ops: true,
                            require_existing_pc_on_remove: true,
                            validate_pc_replace_syntax: false,
                            dedupe_element_names: false,
                            reattach_room_anchors: true,
                            // M32 (`P0-01`): Channel Undo/Redo replays already-canonical inverse/
                            // forward ops — NEVER re-parse them through client-input normalization!
                            pc_paths_normalized: true,
                        },
                    )?;
                    let rev = committed.rev;
                    let epoch = committed.epoch;
                    let changed_files = committed.changed_files;
                    let reactor_report = committed.reactor_report;

                    for tid in &target_entry_ids {
                        s.reconciler.mark_undone(tid, mark_undone);
                    }
                    let reverts = if mark_undone {
                        target_entry_ids.first().cloned()
                    } else {
                        None
                    };
                    let rec = s.reconciler.record_committed_with_meta(
                        rev,
                        now_ms,
                        actor,
                        Some(session_id.to_string()),
                        None,
                        label,
                        committed.forward_applied,
                        committed.inverse_stack,
                        reverts,
                    );
                    s.reconciler
                        .extend_entry_touched_paths(&rec.id, committed.induced_meta_paths);
                    let affected_files = compute_affected_pc_files(s, &changed_files);
                    (
                        ChannelBatchOutcome::Committed {
                            epoch,
                            rev,
                            tx_id: rec.id,
                            tx_group_id: None,
                            merged_over_revs,
                            changed_files,
                            affected_files,
                            id_remap: BTreeMap::new(),
                        },
                        reactor_report.events,
                    )
                }
            }
        };

        if let ChannelBatchOutcome::Committed {
            epoch,
            rev,
            ref tx_id,
            ref changed_files,
            ref affected_files,
            ..
        } = outcome
        {
            self.emit(
                workspace_id,
                if mark_undone { "undo" } else { "redo" },
                rev,
                json!({
                    "epoch": epoch,
                    "rev": rev,
                    "txId": tx_id,
                    "sessionId": session_id,
                    "changedFiles": changed_files,
                    "affectedFiles": affected_files,
                }),
            );
            for ev in reactor_events {
                self.emit(workspace_id, &ev.event_type, rev, ev.payload);
            }
        }
        Ok(outcome)
    }

}
