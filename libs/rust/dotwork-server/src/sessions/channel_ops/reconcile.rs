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

/// Atomic write-lock guard carried from `apply_channel_draft` into
/// `reconcile_channel_batch_with_epoch_inner` so staged proposal identity, replacement/discard
/// races, `attest` incarnation receipts, and post-commit staging cleanup ALL execute inside ONE
/// session write lock (kills C4 audit P0-02 + wires `dotwork-workspace-core` receipts live!).
pub(in crate::sessions) struct StagedProposalApplyGuard<'a> {
    pub variation_id: &'a str,
    pub expected_seq: Option<u64>,
    pub is_private: bool,
    pub public_snapshot_seqs: std::collections::BTreeMap<String, Option<u64>>,
    pub force: bool,
    pub expected_pc_existed: &'a std::collections::BTreeMap<String, bool>,
    pub expected_pc_incarnations: &'a std::collections::BTreeMap<String, Option<u64>>,
    pub attest_receipt: Option<dotwork_workspace_core::SerializedReceipt>,
    pub proposal_base_rev: u64,
    pub proposal_for_basis: &'a crate::observe::VariationProposal,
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
        staged_guard: Option<StagedProposalApplyGuard<'_>>,
    ) -> Result<ChannelBatchOutcome, String> {
        if ops.is_empty() {
            return Err("reconcile_channel_batch requires at least one StateOp.".to_string());
        }
        let now_ms = now_epoch_ms();
        let (sess_snapshot, actor, expected_incarnation) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?
                .clone();
            authorize_command(sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
            let actor = actor_from_session(&sess);
            (sess, actor, s.incarnation)
        };
        self.rate_limiter
            .lock()
            .check_and_record(&sess_snapshot.principal.id, RateBucketKind::DocMutate, now_ms)?;

        self.reconcile_actor_batch_with_epoch_inner(
            workspace_id,
            Some(session_id),
            Some(expected_incarnation),
            sess_snapshot.principal.is_delegated(),
            &actor,
            label,
            base_epoch,
            base_rev,
            ops,
            tx_group_id,
            thread_id,
            pc_paths_normalized,
            staged_guard,
        )
    }

    /// Canonical actor-level reconciled commit kernel shared by BOTH `/channel` batch mutations
    /// AND legacy `variations.apply` (`C7 P0-05`, `P1-10`):
    /// - Fences read->write handoff on `expected_incarnation` AND re-verifies live channel session
    ///   membership & policy under the write lock
    /// - Enforces non-null monotonic `staged_seq` + `attest` receipt + incarnation drift guard
    /// - Runs `resolve_stale_pc_replace`, `prepare_batch_for_session_with_extra_paths`,
    ///   `commit_validated_state_ops`, and `record_committed_with_meta` uniformly!
    #[allow(clippy::too_many_arguments)]
    pub(in crate::sessions) fn reconcile_actor_batch_with_epoch_inner(
        &self,
        workspace_id: &str,
        channel_session_id: Option<&str>,
        expected_incarnation: Option<u64>,
        delegated_origin: bool,
        actor: &Actor,
        label: &str,
        base_epoch: Option<u64>,
        base_rev: Option<u64>,
        ops: Vec<StateOp>,
        tx_group_id: Option<String>,
        thread_id: Option<String>,
        pc_paths_normalized: bool,
        staged_guard: Option<StagedProposalApplyGuard<'_>>,
    ) -> Result<ChannelBatchOutcome, String> {
        if ops.is_empty() {
            return Err("reconcile_channel_batch requires at least one StateOp.".to_string());
        }
        let now_ms = now_epoch_ms();
        let (doc_hint, source_ids_hint) = extract_source_ids_from_ops(&ops);

        let (
            outcome,
            implicit_frame,
            minted_entries,
            reactor_events,
        ) = {
            let mut guard =
                self.write_session_for_incarnation(workspace_id, expected_incarnation)?;
            let s = &mut *guard;
            if let Some(sid) = channel_session_id {
                let live_sess = s
                    .roster_session(sid)
                    .ok_or_else(|| format!("Unknown channel session \"{sid}\"."))?;
                authorize_command(live_sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
                if live_sess.principal.id != actor.id {
                    return Err(format!(
                        "Channel session \"{sid}\" identity changed before mutation."
                    ));
                }
                s.roster.get_mut().touch(sid, now_ms);
            }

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

            // C6 (`P0-02` + `P1-01`) + C7 (`P1-08`): Validate staged proposal identity requiring
            // a real non-null monotonic `staged_seq` (NEVER matching `None == None`!), target
            // existence, per-file `IncarnationId`, AND `dotwork-workspace-core` (`attest`) receipt!
            if let Some(ref sg) = staged_guard {
                let current_prop = s.staging.find(sg.variation_id);
                let live_seq = s.staging.staged_seqs.get(sg.variation_id).copied();
                let identity_matches = current_prop
                    .is_some_and(|p| p.private == sg.is_private)
                    && live_seq.is_some()
                    && live_seq == sg.expected_seq;
                if !identity_matches {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts: vec![FieldConflict {
                            path: format!("staging/{}", sg.variation_id),
                            detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                                conflicting_rev: s.rev,
                                by_actor: "staging".to_string(),
                                conflicting_path: format!(
                                    "staged proposal `{}` was updated or discarded before apply",
                                    sg.variation_id
                                ),
                            },
                        }],
                    });
                }
                if !sg.force {
                    let target_drift = super::staging::detect_staged_target_existence_drift_maps(
                        s,
                        sg.expected_pc_existed,
                        sg.expected_pc_incarnations,
                    );
                    if !target_drift.is_empty() {
                        return Ok(ChannelBatchOutcome::Rejected {
                            epoch: s.epoch,
                            rev: s.rev,
                            conflicts: target_drift,
                        });
                    }
                    let Some(ref receipt) = sg.attest_receipt else {
                        return Ok(ChannelBatchOutcome::Rejected {
                            epoch: s.epoch,
                            rev: s.rev,
                            conflicts: vec![FieldConflict {
                                path: format!("staging/{}", sg.variation_id),
                                detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                                    conflicting_rev: s.rev,
                                    by_actor: "workspace:attest".to_string(),
                                    conflicting_path:
                                        "Staged proposal is missing its server attest receipt."
                                            .to_string(),
                                },
                            }],
                        });
                    };
                    let live_basis = super::staging::build_live_staged_proposal_basis(
                        workspace_id,
                        s,
                        sg.proposal_for_basis,
                        sg.proposal_base_rev,
                    )?;
                    if let Err(err) = dotwork_workspace_core::verify_staged_draft_receipt(
                        receipt,
                        &live_basis,
                    ) {
                        return Ok(ChannelBatchOutcome::Rejected {
                            epoch: s.epoch,
                            rev: s.rev,
                            conflicts: vec![FieldConflict {
                                path: format!("staging/{}", sg.variation_id),
                                detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                                    conflicting_rev: s.rev,
                                    by_actor: "workspace:attest".to_string(),
                                    conflicting_path: err.to_string(),
                                },
                            }],
                        });
                    }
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
                actor,
                channel_session_id,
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
                        actor,
                        channel_session_id,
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
                        channel_session_id.map(str::to_string),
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
                    let implicit_frame = channel_session_id.and_then(|sid| {
                        s.roster.get_mut().record_implicit_edit_presence(
                            sid,
                            epoch,
                            rev,
                            &implicit_doc,
                            source_ids_hint,
                            label.to_string(),
                            thread_id.as_deref(),
                            now_ms,
                        )
                    });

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
                            delegated_origin,
                            source_ids: Vec::new(),
                            pc_files_touched: changed_files.clone(),
                            quick_replies: Vec::new(),
                            reply_to: None,
                            to: Vec::new(),
                            attachments: Vec::new(),
                            blocks: Vec::new(),
                            author_session_id: channel_session_id.map(str::to_string),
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
                            delegated_origin,
                            source_ids: Vec::new(),
                            pc_files_touched: changed_files.clone(),
                            quick_replies: Vec::new(),
                            reply_to: None,
                            to: Vec::new(),
                            attachments: Vec::new(),
                            blocks: Vec::new(),
                            author_session_id: channel_session_id.map(str::to_string),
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

                    // C6 (`P0-02`): Clean up ONLY the exact verified proposal (or exact snapshotted
                    // public proposals) INSIDE THE SAME WRITE LOCK so no concurrent replacement
                    // (`V1 -> V2`) or newly submitted public proposal can ever be deleted!
                    if let Some(ref sg) = staged_guard {
                        if sg.is_private {
                            s.staging.proposals.retain(|p| p.id != sg.variation_id);
                            s.staging.staged_seqs.remove(sg.variation_id);
                            s.staging.staged_receipts.remove(sg.variation_id);
                        } else {
                            // C6 audit (`P0-05`) + C7 (`P1-08`): Remove ONLY public proposals whose
                            // exact non-null `(id, staged_seq)` matches the pre-apply snapshot!
                            let mut removed_ids = Vec::new();
                            s.staging.proposals.retain(|p| {
                                if p.private {
                                    return true;
                                }
                                let live_seq = s.staging.staged_seqs.get(&p.id).copied();
                                let matches_snap = live_seq.is_some()
                                    && sg
                                        .public_snapshot_seqs
                                        .get(&p.id)
                                        .is_some_and(|exp_seq| *exp_seq == live_seq);
                                if matches_snap {
                                    removed_ids.push(p.id.clone());
                                    false
                                } else {
                                    true
                                }
                            });
                            for removed_id in removed_ids {
                                s.staging.staged_seqs.remove(&removed_id);
                                s.staging.staged_receipts.remove(&removed_id);
                            }
                        }
                        if s.staging.previewing_id.as_deref() == Some(sg.variation_id)
                            || !s.staging.proposals.iter().any(|p| {
                                Some(p.id.as_str()) == s.staging.previewing_id.as_deref()
                            })
                        {
                            s.staging.previewing_id = None;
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
                    "sessionId": channel_session_id,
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
                        s.reconciler.mark_undone(tid, mark_undone, Some(rev));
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
