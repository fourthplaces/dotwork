//! Atomic multi-file `Committed | Rejected` reconciliation and per-session `txGroupId` undo/redo/revert.

use super::disk::{collect_doc_source_ids, dedupe_element_names};
use super::*;

/// Validate a non-`.pc` workspace path for `WorkspaceText` / `WorkspaceBlob` / `WorkspaceRemove`.
/// Strictly forbids `..`, backslashes, `pc/` (must go through Paperclip AST validation),
/// `room/`, `blobs/`, and when `allow_code == false` also forbids `code/`.
pub(super) fn sanitize_workspace_write_path(raw: &str, allow_code: bool) -> Result<String, String> {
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
        if ops.is_empty() {
            return Err("reconcile_channel_batch requires at least one StateOp.".to_string());
        }
        let now_ms = now_epoch_ms();
        let (sess_snapshot, actor) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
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
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            s.roster.touch(session_id, now_ms);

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

            let (ops, effective_base_rev) = match resolve_stale_pc_replace_ops(
                s,
                base_rev,
                ops,
                ConflictPolicy::RejectOnConflict,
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

            match s.reconciler.prepare_batch_for_session(
                &actor,
                Some(session_id),
                label,
                effective_base_rev,
                s.rev,
                &ops,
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
                    let mut staged_pc: BTreeMap<String, paperclip::Document> = BTreeMap::new();
                    let mut staged_pc_raw: BTreeMap<String, String> = BTreeMap::new();
                    let mut staged_pc_removed: Vec<String> = Vec::new();
                    let mut staged_ws_text: BTreeMap<String, String> = BTreeMap::new();
                    let mut staged_ws_blob: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
                    let mut staged_ws_removed: Vec<String> = Vec::new();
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
                                                format!("Paperclip file \"{full}\" not found.")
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
                                let full = format!("pc/{clean}");
                                let prev = staged_pc
                                    .remove(&clean)
                                    .map(|d| paperclip::serialize_document(&d))
                                    .or_else(|| staged_pc_raw.remove(&clean))
                                    .or_else(|| s.workspace.read_text(&full))
                                    .ok_or_else(|| {
                                        format!("Paperclip file \"{full}\" not found to remove.")
                                    })?;
                                staged_pc_removed.push(clean.clone());
                                forward_applied.push(StateOp::PcRemove { path: clean.clone() });
                                inverse_stack.push(StateOp::PcReplace {
                                    path: clean,
                                    content: prev,
                                });
                            }
                            StateOp::Design { design_id, op: dop } => {
                                let idx = staged_designs
                                    .iter()
                                    .position(|d| d.id == design_id)
                                    .unwrap_or(0);
                                let d = staged_designs
                                    .get_mut(idx)
                                    .ok_or_else(|| {
                                        format!("Design \"{design_id}\" not found.")
                                    })?;
                                let actual_id = d.id.clone();
                                let inv_d = coordination::apply_design_op_with_inverse(d, &dop)
                                    .ok_or_else(|| format!("Design op failed: {dop:?}"))?;
                                forward_applied.push(StateOp::Design {
                                    design_id: actual_id.clone(),
                                    op: dop,
                                });
                                inverse_stack.push(StateOp::Design {
                                    design_id: actual_id,
                                    op: inv_d,
                                });
                            }
                            StateOp::WorkspaceText { path, content } => {
                                let clean = sanitize_workspace_write_path(&path, true)?;
                                let prev = staged_ws_text
                                    .get(&clean)
                                    .cloned()
                                    .or_else(|| s.workspace.read_text(&clean));
                                staged_ws_removed.retain(|p| p != &clean);
                                staged_ws_blob.remove(&clean);
                                staged_ws_text.insert(clean.clone(), content.clone());
                                forward_applied.push(StateOp::WorkspaceText {
                                    path: clean.clone(),
                                    content,
                                });
                                match prev {
                                    Some(old) => inverse_stack.push(StateOp::WorkspaceText {
                                        path: clean,
                                        content: old,
                                    }),
                                    None => inverse_stack.push(StateOp::WorkspaceRemove {
                                        path: clean,
                                    }),
                                }
                            }
                            StateOp::WorkspaceBlob { path, sha256 } => {
                                let clean = sanitize_workspace_write_path(&path, false)?;
                                let (mime, bytes) = self
                                    .blobs
                                    .get_with_dir(workspace_id, &sha256, s.source_path.as_deref())
                                    .ok_or_else(|| {
                                        format!(
                                            "Workspace blob \"{sha256}\" for \"{clean}\" not found in workspace."
                                        )
                                    })?;
                                let prev_blob = staged_ws_blob
                                    .get(&clean)
                                    .cloned()
                                    .or_else(|| {
                                        s.workspace.read_bytes(&clean).map(|b| {
                                            let prev_mime = s
                                                .workspace
                                                .doc_ref(&clean)
                                                .map(|r| r.media_type.clone())
                                                .unwrap_or_else(|| "application/octet-stream".to_string());
                                            (prev_mime, b.to_vec())
                                        })
                                    });
                                staged_ws_removed.retain(|p| p != &clean);
                                staged_ws_text.remove(&clean);
                                staged_ws_blob.insert(clean.clone(), (mime, bytes));
                                forward_applied.push(StateOp::WorkspaceBlob {
                                    path: clean.clone(),
                                    sha256,
                                });
                                match prev_blob {
                                    Some((prev_mime, prev_bytes)) => {
                                        let prev_ref = self.blobs.put_in_dir(
                                            workspace_id,
                                            &prev_bytes,
                                            &clean,
                                            Some(&prev_mime),
                                            s.source_path.as_deref(),
                                        )?;
                                        inverse_stack.push(StateOp::WorkspaceBlob {
                                            path: clean,
                                            sha256: prev_ref.sha256,
                                        });
                                    }
                                    None => inverse_stack.push(StateOp::WorkspaceRemove {
                                        path: clean,
                                    }),
                                }
                            }
                            StateOp::WorkspaceRemove { path } => {
                                let clean = sanitize_workspace_write_path(&path, true)?;
                                let prev_text = staged_ws_text
                                    .remove(&clean)
                                    .or_else(|| s.workspace.read_text(&clean));
                                let prev_blob = if prev_text.is_none() {
                                    staged_ws_blob.remove(&clean).or_else(|| {
                                        s.workspace.read_bytes(&clean).map(|b| {
                                            let prev_mime = s
                                                .workspace
                                                .doc_ref(&clean)
                                                .map(|r| r.media_type.clone())
                                                .unwrap_or_else(|| "application/octet-stream".to_string());
                                            (prev_mime, b.to_vec())
                                        })
                                    })
                                } else {
                                    None
                                };
                                staged_ws_removed.push(clean.clone());
                                forward_applied.push(StateOp::WorkspaceRemove {
                                    path: clean.clone(),
                                });
                                if let Some(old_text) = prev_text {
                                    inverse_stack.push(StateOp::WorkspaceText {
                                        path: clean,
                                        content: old_text,
                                    });
                                } else if let Some((prev_mime, prev_bytes)) = prev_blob {
                                    let prev_ref = self.blobs.put_in_dir(
                                        workspace_id,
                                        &prev_bytes,
                                        &clean,
                                        Some(&prev_mime),
                                        s.source_path.as_deref(),
                                    )?;
                                    inverse_stack.push(StateOp::WorkspaceBlob {
                                        path: clean,
                                        sha256: prev_ref.sha256,
                                    });
                                }
                            }
                        }
                    }

                    inverse_stack.reverse();
                    let mut doc_ops = Vec::new();
                    let mut changed_files = Vec::new();
                    let mut changed_full_paths = Vec::new();
                    let mut committed_pc_hashes: Vec<(String, String)> = Vec::new();
                    let mut written_pc_files: Vec<(String, String)> = Vec::new();
                    let mut combined_remap = BTreeMap::new();

                    for (clean, mut doc) in staged_pc {
                        let remap = dedupe_element_names(&mut doc);
                        let present_ids = collect_doc_source_ids(&doc);
                        if !remap.is_empty() {
                            s.roster.apply_id_remap(&clean, &remap);
                            s.reconciler.remap_paths_for_file(&clean, &remap);
                            combined_remap.extend(remap.clone());
                        }
                        s.room
                            .reattach_or_remap_anchors(&clean, &present_ids, &remap, now_ms);
                        let serialized = paperclip::serialize_document(&doc);
                        let full = format!("pc/{clean}");
                        committed_pc_hashes.push((
                            clean.clone(),
                            crate::dotproj::sha256_hex(serialized.as_bytes()),
                        ));
                        written_pc_files.push((clean.clone(), serialized.clone()));
                        doc_ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: serialized,
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        changed_files.push(clean);
                        changed_full_paths.push(full);
                    }
                    for (clean, raw) in staged_pc_raw {
                        if let Ok(doc) = paperclip::parse_document(&raw, &clean) {
                            let present_ids = collect_doc_source_ids(&doc);
                            s.room.reattach_or_remap_anchors(
                                &clean,
                                &present_ids,
                                &BTreeMap::new(),
                                now_ms,
                            );
                        }
                        let full = format!("pc/{clean}");
                        committed_pc_hashes.push((
                            clean.clone(),
                            crate::dotproj::sha256_hex(raw.as_bytes()),
                        ));
                        written_pc_files.push((clean.clone(), raw.clone()));
                        doc_ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: raw,
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        if !changed_files.contains(&clean) {
                            changed_files.push(clean);
                        }
                        if !changed_full_paths.contains(&full) {
                            changed_full_paths.push(full);
                        }
                    }
                    for clean in &staged_pc_removed {
                        let full = format!("pc/{clean}");
                        s.pc_entries.retain(|e| e.path != *clean);
                        doc_ops.push(DocOp::Delete {
                            path: full.clone(),
                        });
                        if !changed_files.contains(clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(&full) {
                            changed_full_paths.push(full);
                        }
                    }
                    for (clean, content) in staged_ws_text {
                        let media_type = if clean.ends_with(".js") || clean.ends_with(".ts") {
                            Some("text/javascript".to_string())
                        } else if clean.ends_with(".json") {
                            Some("application/json".to_string())
                        } else {
                            Some("text/plain".to_string())
                        };
                        doc_ops.push(DocOp::PutText {
                            path: clean.clone(),
                            content,
                            media_type,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        if !changed_files.contains(&clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(&clean) {
                            changed_full_paths.push(clean);
                        }
                    }
                    for (clean, (mime, bytes)) in staged_ws_blob {
                        doc_ops.push(DocOp::PutBlob {
                            path: clean.clone(),
                            bytes,
                            media_type: Some(mime),
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        if !changed_files.contains(&clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(&clean) {
                            changed_full_paths.push(clean);
                        }
                    }
                    for clean in &staged_ws_removed {
                        doc_ops.push(DocOp::Delete {
                            path: clean.clone(),
                        });
                        if !changed_files.contains(clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(clean) {
                            changed_full_paths.push(clean.clone());
                        }
                    }

                    s.designs = staged_designs;
                    let next_meta = s.capture_meta();
                    let mut tx_ws =
                        WorkspaceTransaction::new(actor.id.clone(), actor.history_by(), label);
                    tx_ws.ops = doc_ops;
                    tx_ws.next_meta = Some(next_meta);
                    let _commit = s.workspace.commit(tx_ws)?;
                    s.rev = s.rev.saturating_add(1);
                    let rev = s.rev;
                    let epoch = s.epoch;
                    let pc_changed_rel: Vec<String> = changed_full_paths
                        .iter()
                        .filter_map(|p| p.strip_prefix("pc/").map(str::to_string))
                        .collect();
                    s.snapshot_pc_files_at_current_rev(&pc_changed_rel);

                    // Record SHA-256 hash frontier so disk watcher suppresses self-echoes,
                    // then flush committed `.pc` files to disk.
                    record_studio_pc_hashes(s, committed_pc_hashes, &staged_pc_removed);
                    if actor.id != "tool:fs-watch" && actor.id != "p:filesystem" {
                        let allowed = self.allowed_roots();
                        s.persist_pc_changes_to_disk(&written_pc_files, &staged_pc_removed, &allowed);
                    }

                    // Run workspace reactors so live Studio tabs receive `pc_updated` HMR patches.
                    let reactor_report = if changed_full_paths.is_empty() {
                        ReactorReport::default()
                    } else {
                        s.run_reactors(
                            &self.reactors,
                            &changed_full_paths,
                            WorkspaceChangeReason::Commit,
                        )
                    };

                    let entry = s.reconciler.record_committed_with_meta(
                        rev,
                        now_ms,
                        actor.clone(),
                        Some(session_id.to_string()),
                        tx_group_id.clone(),
                        label,
                        forward_applied,
                        inverse_stack,
                        None,
                    );

                    let affected_files = compute_affected_pc_files(s, &changed_files);

                    // Implicit presence derived server-side from document mutation (Blueprint §7.1).
                    let implicit_doc = changed_files
                        .first()
                        .cloned()
                        .or(doc_hint)
                        .unwrap_or_else(|| "workspace".to_string());
                    let implicit_frame = s.roster.record_implicit_edit_presence(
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
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::UndoSelf)?;
            let Some((entries, min_rev)) =
                s.reconciler.latest_undoable_group(Some(session_id), &sess.principal.id)
            else {
                return Ok(None);
            };
            (actor_from_session(sess), entries, min_rev)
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
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::UndoSelf)?;
            let Some((entries, undo_rev)) =
                s.reconciler.latest_redoable_group(Some(session_id), &sess.principal.id)
            else {
                return Ok(None);
            };
            (actor_from_session(sess), entries, undo_rev)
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
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::RevertOtherTx)?;
            let (entries, min_rev) = s
                .reconciler
                .undoable_group_by_id(tx_group_id)
                .ok_or_else(|| format!("Transaction group \"{tx_group_id}\" not found or already reverted."))?;
            (actor_from_session(sess), entries, min_rev)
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
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;

            let (ops, effective_base_rev) = match resolve_stale_pc_replace_ops(
                s,
                base_rev,
                ops,
                ConflictPolicy::RejectOnConflict,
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

            match s.reconciler.prepare_batch_for_session(
                &actor,
                Some(session_id),
                label,
                effective_base_rev,
                s.rev,
                &ops,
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
                    let mut staged_pc: BTreeMap<String, paperclip::Document> = BTreeMap::new();
                    let mut staged_pc_raw: BTreeMap<String, String> = BTreeMap::new();
                    let mut staged_pc_removed: Vec<String> = Vec::new();
                    let mut staged_ws_text: BTreeMap<String, String> = BTreeMap::new();
                    let mut staged_ws_blob: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
                    let mut staged_ws_removed: Vec<String> = Vec::new();
                    let mut staged_designs = s.designs.clone();
                    let mut forward_applied = Vec::new();
                    let mut inverse_stack = Vec::new();

                    for op in validated_ops {
                        match op {
                            StateOp::Pc { path, op: pc_op } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                let doc = match staged_pc.entry(clean.clone()) {
                                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                                    std::collections::btree_map::Entry::Vacant(e) => {
                                        let full = format!("pc/{clean}");
                                        let src = staged_pc_raw
                                            .remove(&clean)
                                            .or_else(|| s.workspace.read_text(&full))
                                            .ok_or_else(|| format!("File \"{full}\" not found."))?;
                                        e.insert(
                                            paperclip::parse_document(&src, &clean)
                                                .map_err(|err| err.to_string())?,
                                        )
                                    }
                                };
                                let inv_pc = paperclip::apply_mutation_with_inverse(doc, &pc_op)
                                    .ok_or_else(|| format!("Undo op failed in pc/{clean}"))?;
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
                                let full = format!("pc/{clean}");
                                let prev = s.workspace.read_text(&full);
                                staged_pc.remove(&clean);
                                staged_pc_raw.insert(clean.clone(), content.clone());
                                forward_applied.push(StateOp::PcReplace {
                                    path: clean.clone(),
                                    content,
                                });
                                match prev {
                                    Some(old) => inverse_stack.push(StateOp::PcReplace {
                                        path: clean,
                                        content: old,
                                    }),
                                    None => inverse_stack.push(StateOp::PcRemove { path: clean }),
                                }
                            }
                            StateOp::PcRemove { path } => {
                                let clean = path
                                    .trim_start_matches('/')
                                    .trim_start_matches("pc/")
                                    .to_string();
                                let full = format!("pc/{clean}");
                                let prev = s
                                    .workspace
                                    .read_text(&full)
                                    .ok_or_else(|| format!("File \"{full}\" not found."))?;
                                staged_pc_removed.push(clean.clone());
                                forward_applied.push(StateOp::PcRemove { path: clean.clone() });
                                inverse_stack.push(StateOp::PcReplace {
                                    path: clean,
                                    content: prev,
                                });
                            }
                            StateOp::Design { design_id, op: dop } => {
                                let idx = staged_designs
                                    .iter()
                                    .position(|d| d.id == design_id)
                                    .unwrap_or(0);
                                let d = staged_designs
                                    .get_mut(idx)
                                    .ok_or_else(|| format!("Design \"{design_id}\" not found."))?;
                                let actual_id = d.id.clone();
                                let inv_d = coordination::apply_design_op_with_inverse(d, &dop)
                                    .ok_or_else(|| format!("Design undo op failed: {dop:?}"))?;
                                forward_applied.push(StateOp::Design {
                                    design_id: actual_id.clone(),
                                    op: dop,
                                });
                                inverse_stack.push(StateOp::Design {
                                    design_id: actual_id,
                                    op: inv_d,
                                });
                            }
                            StateOp::WorkspaceText { path, content } => {
                                let clean = sanitize_workspace_write_path(&path, true)?;
                                let prev = staged_ws_text
                                    .get(&clean)
                                    .cloned()
                                    .or_else(|| s.workspace.read_text(&clean));
                                staged_ws_removed.retain(|p| p != &clean);
                                staged_ws_blob.remove(&clean);
                                staged_ws_text.insert(clean.clone(), content.clone());
                                forward_applied.push(StateOp::WorkspaceText {
                                    path: clean.clone(),
                                    content,
                                });
                                match prev {
                                    Some(old) => inverse_stack.push(StateOp::WorkspaceText {
                                        path: clean,
                                        content: old,
                                    }),
                                    None => inverse_stack.push(StateOp::WorkspaceRemove {
                                        path: clean,
                                    }),
                                }
                            }
                            StateOp::WorkspaceBlob { path, sha256 } => {
                                let clean = sanitize_workspace_write_path(&path, false)?;
                                let (mime, bytes) = self
                                    .blobs
                                    .get_with_dir(workspace_id, &sha256, s.source_path.as_deref())
                                    .ok_or_else(|| {
                                        format!(
                                            "Workspace blob \"{sha256}\" for \"{clean}\" not found in workspace."
                                        )
                                    })?;
                                let prev_blob = staged_ws_blob
                                    .get(&clean)
                                    .cloned()
                                    .or_else(|| {
                                        s.workspace.read_bytes(&clean).map(|b| {
                                            let prev_mime = s
                                                .workspace
                                                .doc_ref(&clean)
                                                .map(|r| r.media_type.clone())
                                                .unwrap_or_else(|| "application/octet-stream".to_string());
                                            (prev_mime, b.to_vec())
                                        })
                                    });
                                staged_ws_removed.retain(|p| p != &clean);
                                staged_ws_text.remove(&clean);
                                staged_ws_blob.insert(clean.clone(), (mime, bytes));
                                forward_applied.push(StateOp::WorkspaceBlob {
                                    path: clean.clone(),
                                    sha256,
                                });
                                match prev_blob {
                                    Some((prev_mime, prev_bytes)) => {
                                        let prev_ref = self.blobs.put_in_dir(
                                            workspace_id,
                                            &prev_bytes,
                                            &clean,
                                            Some(&prev_mime),
                                            s.source_path.as_deref(),
                                        )?;
                                        inverse_stack.push(StateOp::WorkspaceBlob {
                                            path: clean,
                                            sha256: prev_ref.sha256,
                                        });
                                    }
                                    None => inverse_stack.push(StateOp::WorkspaceRemove {
                                        path: clean,
                                    }),
                                }
                            }
                            StateOp::WorkspaceRemove { path } => {
                                let clean = sanitize_workspace_write_path(&path, true)?;
                                let prev_text = staged_ws_text
                                    .remove(&clean)
                                    .or_else(|| s.workspace.read_text(&clean));
                                let prev_blob = if prev_text.is_none() {
                                    staged_ws_blob.remove(&clean).or_else(|| {
                                        s.workspace.read_bytes(&clean).map(|b| {
                                            let prev_mime = s
                                                .workspace
                                                .doc_ref(&clean)
                                                .map(|r| r.media_type.clone())
                                                .unwrap_or_else(|| "application/octet-stream".to_string());
                                            (prev_mime, b.to_vec())
                                        })
                                    })
                                } else {
                                    None
                                };
                                staged_ws_removed.push(clean.clone());
                                forward_applied.push(StateOp::WorkspaceRemove {
                                    path: clean.clone(),
                                });
                                if let Some(old_text) = prev_text {
                                    inverse_stack.push(StateOp::WorkspaceText {
                                        path: clean,
                                        content: old_text,
                                    });
                                } else if let Some((prev_mime, prev_bytes)) = prev_blob {
                                    let prev_ref = self.blobs.put_in_dir(
                                        workspace_id,
                                        &prev_bytes,
                                        &clean,
                                        Some(&prev_mime),
                                        s.source_path.as_deref(),
                                    )?;
                                    inverse_stack.push(StateOp::WorkspaceBlob {
                                        path: clean,
                                        sha256: prev_ref.sha256,
                                    });
                                }
                            }
                        }
                    }

                    inverse_stack.reverse();
                    let mut doc_ops = Vec::new();
                    let mut changed_files = Vec::new();
                    let mut changed_full_paths = Vec::new();
                    let mut committed_pc_hashes: Vec<(String, String)> = Vec::new();
                    let mut written_pc_files: Vec<(String, String)> = Vec::new();
                    for (clean, doc) in staged_pc {
                        let present_ids = collect_doc_source_ids(&doc);
                        s.room.reattach_or_remap_anchors(
                            &clean,
                            &present_ids,
                            &BTreeMap::new(),
                            now_ms,
                        );
                        let serialized = paperclip::serialize_document(&doc);
                        let full = format!("pc/{clean}");
                        committed_pc_hashes.push((
                            clean.clone(),
                            crate::dotproj::sha256_hex(serialized.as_bytes()),
                        ));
                        written_pc_files.push((clean.clone(), serialized.clone()));
                        doc_ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: serialized,
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        changed_files.push(clean);
                        changed_full_paths.push(full);
                    }
                    for (clean, raw) in staged_pc_raw {
                        if let Ok(doc) = paperclip::parse_document(&raw, &clean) {
                            let present_ids = collect_doc_source_ids(&doc);
                            s.room.reattach_or_remap_anchors(
                                &clean,
                                &present_ids,
                                &BTreeMap::new(),
                                now_ms,
                            );
                        }
                        let full = format!("pc/{clean}");
                        committed_pc_hashes.push((
                            clean.clone(),
                            crate::dotproj::sha256_hex(raw.as_bytes()),
                        ));
                        written_pc_files.push((clean.clone(), raw.clone()));
                        doc_ops.push(DocOp::PutText {
                            path: full.clone(),
                            content: raw,
                            media_type: None,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        if !changed_files.contains(&clean) {
                            changed_files.push(clean);
                        }
                        if !changed_full_paths.contains(&full) {
                            changed_full_paths.push(full);
                        }
                    }
                    for clean in &staged_pc_removed {
                        let full = format!("pc/{clean}");
                        s.pc_entries.retain(|e| e.path != *clean);
                        doc_ops.push(DocOp::Delete {
                            path: full.clone(),
                        });
                        if !changed_files.contains(clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(&full) {
                            changed_full_paths.push(full);
                        }
                    }
                    for (clean, content) in staged_ws_text {
                        let media_type = if clean.ends_with(".js") || clean.ends_with(".ts") {
                            Some("text/javascript".to_string())
                        } else if clean.ends_with(".json") {
                            Some("application/json".to_string())
                        } else {
                            Some("text/plain".to_string())
                        };
                        doc_ops.push(DocOp::PutText {
                            path: clean.clone(),
                            content,
                            media_type,
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        if !changed_files.contains(&clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(&clean) {
                            changed_full_paths.push(clean);
                        }
                    }
                    for (clean, (mime, bytes)) in staged_ws_blob {
                        doc_ops.push(DocOp::PutBlob {
                            path: clean.clone(),
                            bytes,
                            media_type: Some(mime),
                            retention: Some(RetentionPolicy::Versioned),
                        });
                        if !changed_files.contains(&clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(&clean) {
                            changed_full_paths.push(clean);
                        }
                    }
                    for clean in &staged_ws_removed {
                        doc_ops.push(DocOp::Delete {
                            path: clean.clone(),
                        });
                        if !changed_files.contains(clean) {
                            changed_files.push(clean.clone());
                        }
                        if !changed_full_paths.contains(clean) {
                            changed_full_paths.push(clean.clone());
                        }
                    }

                    s.designs = staged_designs;
                    let next_meta = s.capture_meta();
                    let mut tx_ws =
                        WorkspaceTransaction::new(actor.id.clone(), actor.history_by(), label);
                    tx_ws.ops = doc_ops;
                    tx_ws.next_meta = Some(next_meta);
                    s.workspace.commit(tx_ws)?;
                    s.rev = s.rev.saturating_add(1);
                    let rev = s.rev;
                    let epoch = s.epoch;
                    let pc_changed_rel: Vec<String> = changed_full_paths
                        .iter()
                        .filter_map(|p| p.strip_prefix("pc/").map(str::to_string))
                        .collect();
                    s.snapshot_pc_files_at_current_rev(&pc_changed_rel);

                    record_studio_pc_hashes(s, committed_pc_hashes, &staged_pc_removed);
                    if actor.id != "tool:fs-watch" && actor.id != "p:filesystem" {
                        let allowed = self.allowed_roots();
                        s.persist_pc_changes_to_disk(&written_pc_files, &staged_pc_removed, &allowed);
                    }
                    let reactor_report = if changed_full_paths.is_empty() {
                        ReactorReport::default()
                    } else {
                        s.run_reactors(
                            &self.reactors,
                            &changed_full_paths,
                            WorkspaceChangeReason::Commit,
                        )
                    };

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
                        forward_applied,
                        inverse_stack,
                        reverts,
                    );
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
