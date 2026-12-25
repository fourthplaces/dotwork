//! Session command entry point (`dispatch_command*`), direct metadata/presence/variation handlers, and event emission.

use super::*;

impl SessionStore {
    pub fn dispatch_command(
        &self,
        session_id: &str,
        command: &str,
        params: &Value,
        origin: &str,
        expected_rev: Option<u64>,
    ) -> Result<(u64, Value), String> {
        self.dispatch_command_as_actor(session_id, command, params, origin, None, expected_rev)
    }

    /// Dispatch a session command with an optional transport-verified actor ID (`P0-5`).
    /// When `transport_actor_id` is `Some(tid)`, every reconciler, lock, lease, undo, and
    /// variation check uses `tid` instead of caller-supplied `origin`!
    pub fn dispatch_command_as_actor(
        &self,
        session_id: &str,
        command: &str,
        params: &Value,
        origin: &str,
        transport_actor_id: Option<&str>,
        expected_rev: Option<u64>,
    ) -> Result<(u64, Value), String> {
        let cmd_actor = if let Some(tid) = transport_actor_id.map(str::trim).filter(|s| !s.is_empty())
        {
            let base = Actor::from_origin(tid);
            Actor::new(tid, base.kind, origin)
        } else {
            Actor::from_origin(origin)
        };
        // Route history navigation commands directly through the atomic, OS-locked, freshness-guarded
        // implementations so `expectedRev` verification and state mutation hold one lock!
        match command {
            "undo" => {
                let (rev, _, snap) = self.undo_checked_with_rev(session_id, expected_rev)?;
                return Ok((rev, snap));
            }
            "redo" => {
                let (rev, _, snap) = self.redo_checked_with_rev(session_id, expected_rev)?;
                return Ok((rev, snap));
            }
            "history.restore" => {
                let cp_id = params.get("checkpointId").and_then(Value::as_str);
                let cursor = params
                    .get("cursor")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                let (rev, _, snap) =
                    self.restore_history_checked_with_rev(session_id, cp_id, cursor, expected_rev)?;
                return Ok((rev, snap));
            }
            "session.refreshFromCas" => {
                let _ = self.refresh_from_cas(session_id)?;
                let (rev, snap) = self.snapshot(session_id)?;
                return Ok((rev, snap));
            }
            _ => {}
        }
        if let Some(res) = self.dispatch_reconciled_command(
            session_id,
            command,
            params,
            origin,
            transport_actor_id,
            expected_rev,
            &cmd_actor,
        ) {
            return res;
        }
        let (rev, snap, restored_payload, restored_events) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if let Some(exp) = expected_rev {
                if exp == 0 {
                    return Err("Revision conflict: expectedRev must be >= 1.".to_string());
                }
                if s.rev != exp {
                    return Err(format!("Revision conflict: expected {exp}, session is at {}.", s.rev));
                }
            }

            let restored_cp: Option<ProjectCheckpointSummary> = None;
            let restored_events: Vec<crate::workspace_reactors::ReactorEvent> = Vec::new();
            let mut post_checkpoint: Option<(String, &str)> = None;
            // C9 (`P1-03`): Capture pre-command rollback snapshot BEFORE mutating any direct
            // metadata fields (`design.select`, `design.remove`, `cue.fire`, `pc.selectEntry`)
            // so persistence failure rolls back the exact pre-command session state!
            let direct_cmd_rollback = matches!(
                command,
                "design.select" | "design.remove" | "cue.fire" | "pc.selectEntry"
            )
            .then(|| s.capture_rollback_snapshot());

/// M28/M29 (`P0-12`, `P1-06`): Enforce BOTH `FieldLock` AND hierarchical `FieldLease` ownership
/// for direct metadata commands (`title.set`, `design.select`, `design.remove`, `driver.set`,
/// `cue.fire`, `pc.selectEntry`) via the single shared `SessionReconciler::check_paths_authorized`
/// gate BEFORE mutating session state.
fn check_direct_metadata_locks(
    s: &mut Session,
    actor_id: &str,
    touched_paths: &[String],
) -> Result<(), String> {
    let parsed: Vec<FieldPath> = touched_paths.iter().map(|raw| FieldPath::parse(raw)).collect();
    s.reconciler
        .check_paths_authorized(actor_id, None, &parsed, now_epoch_ms())
}

            match command {
                "title.set" => {
                    if let Some(t) = params.get("title").and_then(Value::as_str) {
                        check_direct_metadata_locks(
                            s,
                            &cmd_actor.id,
                            &["design/meta/title".to_string()],
                        )?;
                        crate::mutation::apply_title_set_via_installed(s, t);
                    }
                }
                "design.select" => {
                    let id = params
                        .get("designId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "design.select requires designId".to_string())?;
                    if !s.designs.iter().any(|d| d.id == id) {
                        return Err(format!("Unknown designId \"{id}\""));
                    }
                    check_direct_metadata_locks(
                        s,
                        &cmd_actor.id,
                        &["design/meta/activeDesignId".to_string()],
                    )?;
                    if crate::mutation::apply_design_select_via_installed(s, id) {
                        post_checkpoint = Some((format!("Selected design {id}"), "user"));
                    }
                }
                "design.remove" => {
                    let id = params
                        .get("designId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "design.remove requires designId".to_string())?;
                    check_direct_metadata_locks(
                        s,
                        &cmd_actor.id,
                        &[
                            "design/meta/activeDesignId".to_string(),
                            format!("design/{id}"),
                        ],
                    )?;
                    if crate::mutation::apply_design_remove_via_installed(s, id) {
                        post_checkpoint = Some((format!("Removed design {id}"), "user"));
                    }
                }
                "driver.set" => {
                    let design_id = s.active_design_id.clone();
                    if let (Some(id), Some(val)) = (
                        params.get("id").and_then(Value::as_str),
                        params.get("value").and_then(Value::as_f64),
                    ) {
                        check_direct_metadata_locks(
                            s,
                            &cmd_actor.id,
                            &[format!("design/{design_id}/driver/{id}")],
                        )?;
                        let d = s.active_design_mut()?;
                        d.drivers.insert(id.to_string(), val);
                    }
                }
                "cue.fire" => {
                    let design_id = s.active_design_id.clone();
                    if let Some(id) = params.get("id").and_then(Value::as_str) {
                        check_direct_metadata_locks(
                            s,
                            &cmd_actor.id,
                            &[format!("design/{design_id}/trigger")],
                        )?;
                        let d = s.active_design_mut()?;
                        if d.active_trigger.as_deref() != Some(id) {
                            d.active_trigger = Some(id.to_string());
                            post_checkpoint = Some((format!("Triggered cue {id}"), "user"));
                        }
                    }
                }
                "undo" | "redo" | "history.restore" => {
                    unreachable!("handled above before acquiring outer session lock");
                }
                "preview.set" => {
                    if let Some(b64) = params.get("pngBase64").and_then(Value::as_str) {
                        let clean = b64.split(',').next_back().unwrap_or(b64);
                        if let Ok(bytes) = B64.decode(clean) {
                            s.set_runtime_preview_png(
                                "public",
                                crate::history_engine::MAIN_REF,
                                &bytes,
                            );
                        }
                    }
                    // Gate A5 & B7: Class B ephemeral runtime captures live in PreviewCache and
                    // NEVER mutate `live_tree_sha256` or bump `main_rev`!
                    return Ok((s.rev, s.snapshot_json()));
                }
                "context.sync" => {
                    let parsed_focus = params
                        .get("focus")
                        .and_then(|v| serde_json::from_value::<StudioFocus>(v.clone()).ok());
                    if let Some(mut focus) = parsed_focus {
                        // Preserve server-cached geometry & UI maps when routine lightweight
                        // heartbeats omit them on the same active `.pc` document.
                        let same_doc = focus.active_pc_path == s.focus.active_pc_path;
                        if same_doc {
                            if focus.rects.is_empty() && !s.focus.rects.is_empty() {
                                focus.rects = s.focus.rects.clone();
                            }
                            if focus.layers.is_empty() && !s.focus.layers.is_empty() {
                                focus.layers = s.focus.layers.clone();
                            }
                            if focus.controls.is_empty() && !s.focus.controls.is_empty() {
                                focus.controls = s.focus.controls.clone();
                            }
                            if focus.live_ui.is_empty() && !s.focus.live_ui.is_empty() {
                                focus.live_ui = s.focus.live_ui.clone();
                            }
                        }
                        s.focus = focus.clone();
                        // M26 (`P0-4`): Always bind lock synchronization & presence ownership to
                        // the verified transport actor (`cmd_actor.id`), never untrusted JSON
                        // `participantId`.
                        let pid = cmd_actor.id.clone();
                        let pname = params
                            .get("participantName")
                            .and_then(Value::as_str)
                            .unwrap_or(&cmd_actor.name)
                            .to_string();
                        let lock_paths: Vec<FieldPath> = focus
                            .locked_params
                            .iter()
                            .map(|k| FieldPath::design_param(&s.active_design_id, k))
                            .collect();
                        s.reconciler.sync_owner_locks_under(
                            &pid,
                            &FieldPath::new(vec![
                                "design".into(),
                                s.active_design_id.clone(),
                                "param".into(),
                            ]),
                            lock_paths,
                        );
                        s.roster.get_mut().upsert_participant_presence(
                            ParticipantPresence {
                                id: pid,
                                connection_id: None,
                                kind: ParticipantKind::Human,
                                name: pname,
                                focus: Some(focus),
                                activity: None,
                                updated_at_ms: now_epoch_ms(),
                                ttl_ms: Some(120_000),
                            },
                            now_epoch_ms(),
                        );
                    }
                    if let Some(b64) = params.get("previewPngBase64").and_then(Value::as_str) {
                        let clean = b64.split(',').next_back().unwrap_or(b64);
                        if let Ok(bytes) = B64.decode(clean) {
                            s.set_runtime_preview_png(
                                "public",
                                crate::history_engine::MAIN_REF,
                                &bytes,
                            );
                        }
                    }
                    // Context heartbeats stay silent on rev/broadcast to avoid feedback loops.
                    return Ok((s.rev, s.snapshot_json()));
                }
                "presence.update" => {
                    let mut presence: ParticipantPresence = serde_json::from_value(params.clone())
                        .map_err(|e| format!("Invalid presence payload: {e}"))?;
                    // M26 (`P0-4`): Bind presence lock ownership to the verified actor identity
                    // (`cmd_actor.id`), never trusting caller-supplied `presence.id` to steal or
                    // clear another participant's FieldLocks.
                    let lock_owner = cmd_actor.id.clone();
                    if transport_actor_id.is_some() {
                        presence.id = lock_owner.clone();
                    }
                    let now = now_epoch_ms();
                    if presence.kind == ParticipantKind::Human {
                        if let Some(ref focus) = presence.focus {
                            s.focus = focus.clone();
                            let lock_paths: Vec<FieldPath> = focus
                                .locked_params
                                .iter()
                                .map(|k| FieldPath::design_param(&s.active_design_id, k))
                                .collect();
                            s.reconciler.sync_owner_locks_under(
                                &lock_owner,
                                &FieldPath::new(vec![
                                    "design".into(),
                                    s.active_design_id.clone(),
                                    "param".into(),
                                ]),
                                lock_paths,
                            );
                        }
                    }
                    s.roster.get_mut().upsert_participant_presence(presence, now);
                    let list: Vec<ParticipantPresence> = s
                        .unified_presence_list(now)
                        .into_iter()
                        .map(|p| p.lean_snapshot())
                        .collect();
                    let rev = s.rev;
                    let snap = s.snapshot_json();
                    drop(guard);
                    self.emit_ephemeral(
                        session_id,
                        "presence_changed",
                        rev,
                        json!({ "participants": list }),
                    );
                    return Ok((rev, snap));
                }
                "variations.propose" => {
                    let raw = params
                        .get("variations")
                        .and_then(Value::as_array)
                        .ok_or_else(|| "variations.propose requires a \"variations\" array".to_string())?;
                    let locked = s.focus.locked_params.clone();
                    let is_owner = collab_guard::is_local_owner_id(&cmd_actor.id)
                        || cmd_actor.id == "p:local-owner"
                        || cmd_actor.id == "human:designer";
                    // C7 (`P1-08`): Preserve other participants' private drafts AND their
                    // monotonic `staged_seqs` + `staged_receipts`, then install every new proposal
                    // through `install_staged_proposal_into_session` so zero proposals lack a seq/receipt!
                    let mut parsed_new: Vec<VariationProposal> = Vec::with_capacity(raw.len());
                    for (idx, item) in raw.iter().enumerate() {
                        let mut p: VariationProposal = serde_json::from_value(item.clone())
                            .map_err(|e| format!("invalid variation[{idx}]: {e}"))?;
                        if p.id.trim().is_empty() {
                            p.id = format!("var-{}", idx + 1);
                        }
                        if s.staging
                            .proposals
                            .iter()
                            .any(|v| v.id == p.id && v.private && v.origin != cmd_actor.id)
                            && !is_owner
                        {
                            return Err(format!(
                                "Permission denied: private draft \"{}\" belongs to another participant.",
                                p.id
                            ));
                        }
                        p.origin = cmd_actor.id.clone();
                        p.status = "pending".to_string();
                        let (filtered, _) = enforce_locks(&p.patch, &locked);
                        p.patch = filtered;
                        parsed_new.push(p);
                    }
                    let prev_staging = s.staging.clone();
                    s.staging
                        .proposals
                        .retain(|v| v.private && v.origin != cmd_actor.id);
                    let kept_ids: std::collections::BTreeSet<String> =
                        s.staging.proposals.iter().map(|v| v.id.clone()).collect();
                    s.staging.staged_seqs.retain(|k, _| kept_ids.contains(k));
                    s.staging.staged_receipts.retain(|k, _| kept_ids.contains(k));
                    s.staging.previewing_id = None;
                    for p in parsed_new {
                        if let Err(err) =
                            crate::sessions::channel_ops::staging::install_staged_proposal_into_session(
                                session_id, s, p,
                            )
                        {
                            s.staging = prev_staging;
                            return Err(err);
                        }
                    }
                }
                "variations.upsert" => {
                    let raw = params
                        .get("variation")
                        .ok_or_else(|| "variations.upsert requires a \"variation\" object".to_string())?;
                    let mut p: VariationProposal = serde_json::from_value(raw.clone())
                        .map_err(|e| format!("invalid variation: {e}"))?;
                    if p.id.trim().is_empty() {
                        p.id = format!("draft-{}", s.staging.proposals.len() + 1);
                    }
                    let is_owner = collab_guard::is_local_owner_id(&cmd_actor.id)
                        || cmd_actor.id == "p:local-owner"
                        || cmd_actor.id == "human:designer";
                    // M29 (`P1-03`): Enforce private draft ownership on legacy `variations.upsert`
                    // matching `channel_ops::staging_upsert_draft`!
                    if let Some(existing) = s.staging.proposals.iter().find(|v| v.id == p.id) {
                        if existing.private && existing.origin != cmd_actor.id && !is_owner {
                            return Err(format!(
                                "Permission denied: private draft \"{}\" belongs to another participant.",
                                p.id
                            ));
                        }
                        if p.base_rev.is_none() {
                            p.base_rev = existing.base_rev;
                        }
                    }
                    p.origin = cmd_actor.id.clone();
                    p.status = "pending".to_string();
                    let (filtered, _) = enforce_locks(&p.patch, &s.focus.locked_params);
                    p.patch = filtered;
                    let _ = crate::sessions::channel_ops::staging::install_staged_proposal_into_session(
                        session_id, s, p,
                    )?;
                }
                "variations.preview" => {
                    let vid = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .filter(|id| !id.is_empty())
                        .map(str::to_string);
                    let is_owner = collab_guard::is_local_owner_id(&cmd_actor.id)
                        || cmd_actor.id == "p:local-owner"
                        || cmd_actor.id == "human:designer";
                    if let Some(ref id) = vid {
                        let Some(proposal) = s.staging.find(id) else {
                            return Err(format!("Unknown staged variation \"{id}\"."));
                        };
                        if proposal.private && proposal.origin != cmd_actor.id && !is_owner {
                            return Err(format!(
                                "Permission denied: private draft \"{id}\" belongs to another participant."
                            ));
                        }
                    }
                    s.staging.previewing_id = vid;
                }
                "variations.apply" => {
                    // C7 (`P0-05`): Delegate legacy `variations.apply` directly through the ONE
                    // canonical actor reconciler kernel (`reconcile_actor_batch_with_epoch_inner`),
                    // guaranteeing identical stale-replace merging, intervening-write conflict
                    // detection, lock/lease enforcement, `attest` receipt + incarnation checks,
                    // `commit_pipeline` reactor validation, and `record_committed_with_meta`!
                    let vid = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "variations.apply requires \"variationId\"".to_string())?
                        .to_string();
                    let proposal = s
                        .staging
                        .find(&vid)
                        .cloned()
                        .ok_or_else(|| format!("Unknown staged variation \"{vid}\"."))?;
                    let is_owner = collab_guard::is_local_owner_id(&cmd_actor.id)
                        || cmd_actor.id == "p:local-owner"
                        || cmd_actor.id == "human:designer";
                    if proposal.private && proposal.origin != cmd_actor.id && !is_owner {
                        return Err(format!(
                            "Permission denied: private draft \"{vid}\" belongs to another participant."
                        ));
                    }
                    let (ops, _) = crate::sessions::channel_ops::staging::lower_variation_to_state_ops(
                        self,
                        session_id,
                        s,
                        &proposal,
                    )?;
                    if ops.is_empty() {
                        return Err(format!(
                            "Staged variation \"{vid}\" contains no applicable operations."
                        ));
                    }
                    let expected_incarnation = s.incarnation;
                    let expected_seq = s.staging.staged_seqs.get(&vid).copied();
                    let is_private = proposal.private;
                    let public_snapshot_seqs: BTreeMap<String, Option<u64>> = if is_private {
                        BTreeMap::new()
                    } else {
                        s.staging
                            .proposals
                            .iter()
                            .filter(|p| !p.private)
                            .map(|p| (p.id.clone(), s.staging.staged_seqs.get(&p.id).copied()))
                            .collect()
                    };
                    let attest_receipt = s.staging.staged_receipts.get(&vid).cloned();
                    let lbl = if proposal.label.trim().is_empty() {
                        "Applied variation".to_string()
                    } else {
                        format!("Variation: {}", proposal.label.trim())
                    };
                    let effective_base_rev = proposal.base_rev;
                    let effective_thread = proposal.thread_id.clone();
                    let effective_tx_group = proposal.tx_group_id.clone();
                    drop(guard);

                    let apply_guard = crate::sessions::channel_ops::reconcile::StagedProposalApplyGuard {
                        variation_id: &vid,
                        expected_seq,
                        is_private,
                        public_snapshot_seqs,
                        force: false,
                        expected_pc_existed: &proposal.staged_pc_target_existed,
                        expected_pc_incarnations: &proposal.staged_pc_target_incarnations,
                        attest_receipt,
                        proposal_base_rev: effective_base_rev.unwrap_or(0),
                        proposal_for_basis: &proposal,
                    };
                    let outcome = self.reconcile_actor_batch_with_epoch_inner(
                        session_id,
                        None,
                        Some(expected_incarnation),
                        false,
                        &cmd_actor,
                        &lbl,
                        None,
                        effective_base_rev,
                        ops,
                        effective_tx_group,
                        effective_thread,
                        true,
                        Some(apply_guard),
                    )?;
                    match outcome {
                        crate::sessions::ChannelBatchOutcome::Committed { rev, .. } => {
                            let snap = {
                                let g = self.read_session(session_id)?;
                                g.snapshot_json()
                            };
                            self.emit(
                                session_id,
                                "session_updated",
                                rev,
                                json!({
                                    "origin": origin,
                                    "command": command,
                                    "snapshot": snap,
                                }),
                            );
                            return Ok((rev, snap));
                        }
                        crate::sessions::ChannelBatchOutcome::Rejected { conflicts, .. } => {
                            let summary: Vec<String> = conflicts
                                .iter()
                                .map(|c| format!("{} ({:?})", c.path, c.detail))
                                .collect();
                            return Err(format!(
                                "Staged variation \"{vid}\" rejected by concurrency/lock check: {}",
                                summary.join(", ")
                            ));
                        }
                    }
                }
                "variations.discard" => {
                    let is_owner = collab_guard::is_local_owner_id(&cmd_actor.id)
                        || cmd_actor.id == "p:local-owner"
                        || cmd_actor.id == "human:designer";
                    if let Some(vid) = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .filter(|id| !id.is_empty())
                    {
                        if let Some(existing) = s.staging.proposals.iter().find(|v| v.id == vid) {
                            if existing.private && existing.origin != cmd_actor.id && !is_owner {
                                return Err(format!(
                                    "Permission denied: private draft \"{vid}\" belongs to another participant."
                                ));
                            }
                        }
                        s.staging.proposals.retain(|v| v.id != vid);
                        s.staging.staged_seqs.remove(vid);
                        s.staging.staged_receipts.remove(vid);
                    } else {
                        // M29 (`P1-03`): Bulk discard NEVER wipes another collaborator's private drafts.
                        s.staging
                            .proposals
                            .retain(|v| v.private && v.origin != cmd_actor.id);
                        let kept_ids: std::collections::BTreeSet<String> =
                            s.staging.proposals.iter().map(|v| v.id.clone()).collect();
                        s.staging.staged_seqs.retain(|k, _| kept_ids.contains(k));
                        s.staging.staged_receipts.retain(|k, _| kept_ids.contains(k));
                    }
                    if !s
                        .staging
                        .proposals
                        .iter()
                        .any(|v| Some(v.id.as_str()) == s.staging.previewing_id.as_deref())
                    {
                        s.staging.previewing_id = None;
                    }
                }
                "pc.selectEntry" => {
                    let raw_path = params
                        .get("path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "pc.selectEntry requires \"path\".".to_string())?;
                    let clean = s.normalize_pc_rel(raw_path);
                    let Some(src) = s.workspace.read_text(&format!("pc/{clean}")) else {
                        return Err(format!("Paperclip file \"pc/{clean}\" not found."));
                    };
                    // M34 (`P1-02`): Derive authorization paths from the proposed metadata projection
                    // via `collect_meta_changed_field_paths` so holding `design/meta/activePcEntry`
                    // (or any `design/meta/pcEntries/{path}`) uniformly blocks `pc.selectEntry`!
                    let pre_meta = s.capture_meta();
                    let mut candidate_entries = s.pc_entries.clone();
                    if !candidate_entries.iter().any(|e| e.path == clean) {
                        let target = paperclip::parse_document(&src, &clean)
                            .map(|d| d.effective_target().to_string())
                            .unwrap_or_else(|_| "any".to_string());
                        let stem = Path::new(&clean)
                            .file_stem()
                            .and_then(|st| st.to_str())
                            .unwrap_or("main")
                            .to_string();
                        candidate_entries.push(PcEntrypoint {
                            id: clean.trim_end_matches(".pc").replace('/', "-"),
                            path: clean.clone(),
                            target,
                            label: stem,
                            active: false,
                        });
                    }
                    for entry in &mut candidate_entries {
                        entry.active = entry.path == clean;
                    }
                    let mut candidate_meta = pre_meta.clone();
                    candidate_meta.pc_entries = candidate_entries.clone();
                    let touched_meta_paths =
                        crate::history_engine::compose::collect_meta_changed_field_paths(
                            &pre_meta,
                            &candidate_meta,
                        );
                    check_direct_metadata_locks(s, &cmd_actor.id, &touched_meta_paths)?;
                    if !touched_meta_paths.is_empty() {
                        s.pc_entries = candidate_entries;
                        post_checkpoint = Some((format!("Selected {clean}"), "user"));
                    }
                }
                other => {
                    return Err(format!("Unknown session command \"{other}\"."));
                }
            }
            if let Some((label, by)) = post_checkpoint {
                // C7 (`P1-15`) + C9 (`P1-03`): Commit direct metadata mutations into workspace
                // history, persist disk-backed history fail-closed (rolling back in-memory state
                // on persistence error instead of swallowing errors!), and record in reconciler!
                let rollback_snap = direct_cmd_rollback
                    .unwrap_or_else(|| s.capture_rollback_snapshot());
                let pre_meta = s.workspace.meta().clone();
                let next_meta = s.capture_meta();
                let touched_meta =
                    crate::history_engine::compose::collect_meta_changed_field_paths(
                        &pre_meta,
                        &next_meta,
                    );
                let mut tx = WorkspaceTransaction::new(cmd_actor.id.clone(), by, label.clone());
                tx.actor_id = Some(cmd_actor.id.clone());
                tx.style_id = s.last_style_id.clone();
                tx.next_meta = Some(next_meta);
                let commit = match s.commit_workspace_preserving_provenance(tx) {
                    Ok(c) => c,
                    Err(err) => {
                        s.restore_rollback_snapshot(rollback_snap);
                        return Err(err);
                    }
                };
                s.rev = commit.rev;
                if let Err(err) = self.persist_live_draft_store_if_disk_backed(s) {
                    s.restore_rollback_snapshot(rollback_snap);
                    return Err(format!("Failed to persist direct metadata checkpoint: {err}"));
                }
                if !touched_meta.is_empty() {
                    s.record_workspace_publication(s.rev, &cmd_actor.id, &label, &[], &touched_meta);
                }
            } else if restored_cp.is_none() {
                s.rev = s.workspace.bump_rev();
            }
            let restored_payload = restored_cp.as_ref().map(|cp| {
                json!({
                    "rev": s.rev,
                    "cursor": s.workspace.history_cursor(),
                    "canUndo": s.workspace.can_undo(),
                    "canRedo": s.workspace.can_redo(),
                    "checkpoint": cp,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.workspace.history_summaries(),
                })
            });
            (s.rev, s.snapshot_json(), restored_payload, restored_events)
        };

        for ev in restored_events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        // C9 (`P0-03`): Never echo private variation payloads into the durable `command_applied`
        // event feed or replay log!
        let public_params = redact_private_variation_command_params(command, params);
        self.emit(
            session_id,
            "command_applied",
            rev,
            json!({ "command": command, "origin": origin, "rev": rev, "params": public_params }),
        );
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }
        Ok((rev, snap))
    }
}

/// C9 (`P0-03`): Strip private variation payloads from `command_applied` durable events so
/// private proposals staged via legacy commands can NEVER leak across public Docs/replay feeds!
fn redact_private_variation_command_params(command: &str, params: &Value) -> Value {
    match command {
        "variations.upsert" => {
            if params
                .get("variation")
                .and_then(|v| v.get("private"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                return json!({ "redactedPrivate": true });
            }
            params.clone()
        }
        "variations.propose" => {
            if let Some(arr) = params.get("variations").and_then(Value::as_array) {
                let has_private = arr
                    .iter()
                    .any(|v| v.get("private").and_then(Value::as_bool) == Some(true));
                if has_private {
                    let public_only: Vec<Value> = arr
                        .iter()
                        .filter(|v| v.get("private").and_then(Value::as_bool) != Some(true))
                        .cloned()
                        .collect();
                    return json!({
                        "variations": public_only,
                        "redactedPrivateCount": arr.len().saturating_sub(public_only.len()),
                    });
                }
            }
            params.clone()
        }
        _ => params.clone(),
    }
}
