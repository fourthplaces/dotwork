use super::*;

impl SessionStore {
    pub fn append_conversation(
        &self,
        session_id: &str,
        thread: &str,
        mut msg: ConversationMessage,
    ) -> Result<ConversationMessage, String> {
        let thread_name = if thread.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread.trim()
        };
        let now = now_epoch_ms();
        if msg.id.trim().is_empty() {
            msg.id = next_room_id("msg");
        }
        if msg.at_ms == 0 {
            msg.at_ms = now;
        }
        let (rev, inserted, legacy_out) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if msg.rev.is_none() {
                msg.rev = Some(s.rev);
            }
            let room_msg = RoomMessage::from_legacy(thread_name, &msg);
            let (stored, inserted) = s.room.append_message(room_msg, now);
            let legacy = stored.to_legacy_conversation_message();
            if inserted {
                if let Some(ref sp) = s.source_path {
                    let _ = s.room.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, inserted, legacy)
        };
        if inserted {
            self.emit(
                session_id,
                "conversation_appended",
                rev,
                json!({ "thread": thread_name, "message": legacy_out }),
            );
            self.emit(
                session_id,
                "room_message_appended",
                rev,
                json!({ "threadId": thread_name, "messageId": legacy_out.id }),
            );
        }
        Ok(legacy_out)
    }

    pub fn read_conversation(
        &self,
        session_id: &str,
        thread: &str,
    ) -> Result<Vec<ConversationMessage>, String> {
        let thread_name = if thread.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread.trim()
        };
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.room
            .messages_for(Some(thread_name))
            .iter()
            .map(RoomMessage::to_legacy_conversation_message)
            .collect())
    }

    /// List Room threads (both unanchored Chat `"main"` and anchored canvas comment pins) with
    /// live `SessionReconciler` leases and `SessionRoster` thread-scoped activity projected on read.
    pub fn list_room_threads(
        &self,
        session_id: &str,
        status_filter: Option<ThreadStatus>,
    ) -> Result<Vec<RoomThread>, String> {
        let now = now_epoch_ms();
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let leases = s.reconciler.active_leases();
        let roster = s.roster.read();
        Ok(s.room
            .project_threads_with_roster(status_filter, &leases, Some(&*roster), now))
    }

    /// List immutable append-only Room messages (all threads or one `thread_id`).
    pub fn list_room_messages(
        &self,
        session_id: &str,
        thread_id: Option<&str>,
    ) -> Result<Vec<RoomMessage>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.room.messages_for(thread_id))
    }

    /// Create a Room thread (optionally anchored to a canvas node/location) and optionally append
    /// its initial message atomically. Idempotent on `thread_id` and `message_id`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_room_thread(
        &self,
        session_id: &str,
        thread_id: Option<String>,
        anchor: Option<ThreadAnchor>,
        actor: Actor,
        initial_text: Option<String>,
        message_id: Option<String>,
    ) -> Result<(RoomThread, Option<RoomMessage>), String> {
        let now = now_epoch_ms();
        let (rev, thread, initial_msg, inserted_msg) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let thread = s.room.create_thread(thread_id, anchor, actor.clone(), now);
            let mut inserted_msg = false;
            let initial_msg = if let Some(text) = initial_text.filter(|t| !t.trim().is_empty()) {
                let (m, ins) = s.room.append_message(
                    RoomMessage {
                        id: message_id
                            .filter(|id| !id.trim().is_empty())
                            .unwrap_or_else(|| next_room_id("msg")),
                        thread_id: thread.id.clone(),
                        actor,
                        kind: crate::room::RoomEntryKind::Message,
                        text,
                        at_ms: now,
                        client_msg_id: None,
                        tx_id: None,
                        tx_group_id: None,
                        rev: Some(s.rev),
                        step: None,
                        streaming: false,
                        refs: Vec::new(),
                        mentions: Vec::new(),
                        delegated_origin: false,
                        source_ids: Vec::new(),
                        pc_files_touched: Vec::new(),
                        quick_replies: Vec::new(),
                        reply_to: None,
                        to: Vec::new(),
                        attachments: Vec::new(),
                        blocks: Vec::new(),
                        author_session_id: None,
                        reactions: BTreeMap::new(),
                    },
                    now,
                );
                inserted_msg = ins;
                Some(m)
            } else {
                None
            };
            if let Some(ref sp) = s.source_path {
                let _ = s.room.persist_to_dotproj_dir(sp);
            }
            (s.rev, thread, initial_msg, inserted_msg)
        };
        self.emit(
            session_id,
            "room_thread_created",
            rev,
            json!({ "thread": thread }),
        );
        if inserted_msg {
            if let Some(ref m) = initial_msg {
                self.emit(
                    session_id,
                    "room_message_appended",
                    rev,
                    json!({ "threadId": m.thread_id, "message": m }),
                );
            }
        }
        Ok((thread, initial_msg))
    }

    /// Append an immutable Room message to any thread (idempotent by `message_id`).
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    pub fn post_room_message(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: Actor,
        text: String,
        message_id: Option<String>,
        tx_id: Option<String>,
        pc_files_touched: Vec<String>,
        quick_replies: Vec<crate::dotproj::QuickReplyOption>,
    ) -> Result<RoomMessage, String> {
        self.post_room_message_with_blocks(
            session_id,
            thread_id,
            actor,
            text,
            message_id,
            tx_id,
            pc_files_touched,
            quick_replies,
            Vec::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn post_room_message_with_blocks(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: Actor,
        text: String,
        message_id: Option<String>,
        tx_id: Option<String>,
        pc_files_touched: Vec<String>,
        quick_replies: Vec<crate::dotproj::QuickReplyOption>,
        blocks: Vec<crate::room::MessageBlock>,
    ) -> Result<RoomMessage, String> {
        let tid = if thread_id.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread_id.trim()
        };
        let now = now_epoch_ms();
        let (rev, stored, inserted) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let (stored, inserted) = s.room.append_message(
                RoomMessage {
                    id: message_id
                        .filter(|id| !id.trim().is_empty())
                        .unwrap_or_else(|| next_room_id("msg")),
                    thread_id: tid.to_string(),
                    actor,
                    kind: crate::room::RoomEntryKind::Message,
                    text,
                    at_ms: now,
                    client_msg_id: None,
                    tx_id,
                    tx_group_id: None,
                    rev: Some(s.rev),
                    step: None,
                    streaming: false,
                    refs: Vec::new(),
                    mentions: Vec::new(),
                    delegated_origin: false,
                    source_ids: Vec::new(),
                    pc_files_touched,
                    quick_replies,
                    reply_to: None,
                    to: Vec::new(),
                    attachments: Vec::new(),
                    blocks,
                    author_session_id: None,
                    reactions: BTreeMap::new(),
                },
                now,
            );
            if inserted {
                if let Some(ref sp) = s.source_path {
                    let _ = s.room.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, stored, inserted)
        };
        if inserted {
            self.emit(
                session_id,
                "room_message_appended",
                rev,
                json!({ "threadId": stored.thread_id, "message": stored }),
            );
        }
        Ok(stored)
    }

    /// Post a rich Room message carrying optional Wave 3A/3C `reply_to`, `to`, `attachments`, and `blocks`.
    #[allow(clippy::too_many_arguments)]
    pub fn post_room_message_rich(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: Actor,
        text: String,
        message_id: Option<String>,
        tx_id: Option<String>,
        pc_files_touched: Vec<String>,
        quick_replies: Vec<crate::dotproj::QuickReplyOption>,
        reply_to: Option<String>,
        to: Vec<String>,
        attachments: Vec<crate::room::BlobRef>,
        blocks: Vec<crate::room::MessageBlock>,
    ) -> Result<RoomMessage, String> {
        let tid = if thread_id.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread_id.trim()
        };
        let now = now_epoch_ms();
        let (rev, stored, inserted) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let (stored, inserted) = s.room.append_message(
                RoomMessage {
                    id: message_id
                        .filter(|id| !id.trim().is_empty())
                        .unwrap_or_else(|| next_room_id("msg")),
                    thread_id: tid.to_string(),
                    actor,
                    kind: crate::room::RoomEntryKind::Message,
                    text,
                    at_ms: now,
                    client_msg_id: None,
                    tx_id,
                    tx_group_id: None,
                    rev: Some(s.rev),
                    step: None,
                    streaming: false,
                    refs: Vec::new(),
                    mentions: Vec::new(),
                    delegated_origin: false,
                    source_ids: Vec::new(),
                    pc_files_touched,
                    quick_replies,
                    reply_to,
                    to,
                    attachments,
                    blocks,
                    author_session_id: None,
                    reactions: BTreeMap::new(),
                },
                now,
            );
            if inserted {
                if let Some(ref sp) = s.source_path {
                    let _ = s.room.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, stored, inserted)
        };
        if inserted {
            self.emit(
                session_id,
                "room_message_appended",
                rev,
                json!({ "threadId": stored.thread_id, "message": stored }),
            );
        }
        Ok(stored)
    }

    /// Atomically claim a Room thread using the unified [`SessionReconciler`] fenced [`FieldLease`]
    /// on `FieldPath::room_thread(thread_id)`. Returns the active lease (including fencing `lease_token`).
    pub fn claim_room_thread(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: &Actor,
        ttl_ms: u64,
    ) -> Result<FieldLease, String> {
        let now = now_epoch_ms();
        let path = FieldPath::room_thread(thread_id);
        let (rev, lease) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if !s.room.threads.contains_key(thread_id) {
                return Err(format!("Thread \"{thread_id}\" not found."));
            }
            let lease = s
                .reconciler
                .acquire_lease(actor.id.clone(), path, ttl_ms.clamp(1_000, 300_000), now)
                .map_err(|conflict| format!("Thread \"{thread_id}\" is already claimed: {:?}", conflict.detail))?;
            (s.rev, lease)
        };
        self.emit(
            session_id,
            "lease_acquired",
            rev,
            json!({ "threadId": thread_id, "lease": lease }),
        );
        Ok(lease)
    }

    /// Resolve or reopen a Room thread with optional CAS `expected_version` and fencing `lease_token`.
    /// If another actor holds an active claim lease on this thread, resolution is rejected cleanly.
    pub fn resolve_room_thread(
        &self,
        session_id: &str,
        thread_id: &str,
        actor: &Actor,
        status: ThreadStatus,
        expected_version: Option<u64>,
        lease_token: Option<u64>,
    ) -> Result<RoomThread, String> {
        let now = now_epoch_ms();
        let path = FieldPath::room_thread(thread_id);
        let (rev, updated, released_lease) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if let Some(token) = lease_token {
                s.reconciler
                    .verify_lease(&path, &actor.id, token, now)
                    .map_err(|c| format!("Lease fencing mismatch on thread \"{thread_id}\": {:?}", c.detail))?;
            } else if let Some(active) = s.reconciler.active_lease_for(&path, now) {
                return Err(format!(
                    "Thread \"{thread_id}\" is currently claimed by {} — supply matching leaseToken to resolve.",
                    active.holder
                ));
            }
            let updated = s
                .room
                .set_thread_status(thread_id, status, expected_version, now)?;
            let released_lease = if let Some(token) = lease_token {
                s.reconciler
                    .release_fenced_lease(&path, &actor.id, token, now)
                    .ok()
                    .map(|(l, _)| l)
            } else if let Some(active) = s.reconciler.active_lease_for(&path, now) {
                if active.holder == actor.id {
                    s.reconciler.release_lease(&active.id).map(|(l, _)| l)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(ref sp) = s.source_path {
                let _ = s.room.persist_to_dotproj_dir(sp);
            }
            (s.rev, updated, released_lease)
        };
        if let Some(lease) = released_lease {
            self.emit(
                session_id,
                "lease_released",
                rev,
                json!({ "threadId": thread_id, "leaseId": lease.id }),
            );
        }
        self.emit(
            session_id,
            "room_thread_updated",
            rev,
            json!({ "thread": updated }),
        );
        Ok(updated)
    }

    /// Long-poll helper (`room_wait`) for stateless MCP agents without persistent SSE connections.
    /// Returns immediately when a new room thread/message arrives after `since_message_id` or on timeout.
    pub async fn wait_room_update(
        &self,
        session_id: &str,
        since_message_id: Option<&str>,
        timeout_ms: u64,
    ) -> Result<Value, String> {
        let check_new = || -> Result<(Vec<RoomThread>, Vec<RoomMessage>, bool), String> {
            let threads = self.list_room_threads(session_id, Some(ThreadStatus::Open))?;
            let msgs = self.list_room_messages(session_id, None)?;
            let has_new = match since_message_id.filter(|s| !s.trim().is_empty()) {
                Some(since) => msgs.last().map(|m| m.id.as_str() != since).unwrap_or(false),
                None => !threads.is_empty() || !msgs.is_empty(),
            };
            Ok((threads, msgs, has_new))
        };

        // Subscribe BEFORE checking current state so events published during `check_new()` are never missed.
        let mut rx = self.subscribe();
        let (threads, msgs, has_new) = check_new()?;
        if has_new || timeout_ms == 0 {
            return Ok(json!({
                "changed": has_new,
                "openThreads": threads,
                "latestMessageId": msgs.last().map(|m| m.id.clone()),
                "messages": msgs.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
            }));
        }

        let deadline = tokio::time::Instant::now()
            + std::time::Duration::from_millis(timeout_ms.clamp(100, 30_000));
        loop {
            let recv_fut = tokio::time::timeout_at(deadline, rx.recv());
            match recv_fut.await {
                Ok(Ok(ev)) if ev.session_id == session_id => {
                    if ev.event_type == "room_thread_cancel_requested" {
                        let (threads, msgs, _) = check_new()?;
                        return Ok(json!({
                            "changed": true,
                            "cancelled": true,
                            "cancelledThreadId": ev.payload.get("threadId").cloned().unwrap_or(Value::Null),
                            "openThreads": threads,
                            "latestMessageId": msgs.last().map(|m| m.id.clone()),
                            "messages": msgs.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
                        }));
                    }
                    if matches!(
                        ev.event_type.as_str(),
                        "room_thread_created"
                            | "room_thread_updated"
                            | "room_message_appended"
                            | "room_entry_updated"
                            | "conversation_appended"
                            | "doodle_stroke_upserted"
                            | "doodle_cleared"
                            | "lease_acquired"
                            | "lease_released"
                    ) {
                        let (threads, msgs, _) = check_new()?;
                        let doodle_strokes = self
                            .list_channel_doodle_strokes(session_id, None)
                            .unwrap_or_default();
                        return Ok(json!({
                            "changed": true,
                            "cancelled": false,
                            "eventType": ev.event_type,
                            "openThreads": threads,
                            "doodleStrokes": doodle_strokes,
                            "latestMessageId": msgs.last().map(|m| m.id.clone()),
                            "messages": msgs.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
                        }));
                    }
                }
                Ok(Ok(_)) => continue,
                Ok(Err(_)) | Err(_) => {
                    let (threads, msgs, changed) = check_new()?;
                    return Ok(json!({
                        "changed": changed,
                        "openThreads": threads,
                        "latestMessageId": msgs.last().map(|m| m.id.clone()),
                        "messages": msgs.into_iter().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
                    }));
                }
            }
        }
    }

    pub fn read_staging(&self, session_id: &str) -> Result<StagingSet, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.staging.clone())
    }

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
            _ => {}
        }
        let (rev, snap, restored_payload, restored_events) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let reconciled_cmd = matches!(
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
            if !reconciled_cmd {
                if let Some(exp) = expected_rev {
                    if exp == 0 {
                        return Err("Revision conflict: expectedRev must be >= 1.".to_string());
                    }
                    if s.rev != exp {
                        return Err(format!("Revision conflict: expected {exp}, session is at {}.", s.rev));
                    }
                }
            }

            let restored_cp: Option<ProjectCheckpointSummary> = None;
            let restored_events: Vec<crate::workspace_reactors::ReactorEvent> = Vec::new();
            let mut post_checkpoint: Option<(String, &str)> = None;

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
                        s.title = t.to_string();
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
                    s.active_design_id = id.to_string();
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
                    s.designs.retain(|d| d.id != id);
                    if s.active_design_id == id {
                        s.active_design_id = s.designs.first().map(|d| d.id.clone()).unwrap_or_default();
                    }
                }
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
                        d.active_trigger = Some(id.to_string());
                    }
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
                "undo" | "redo" | "history.restore" => {
                    unreachable!("handled above before acquiring outer session lock");
                }
                "preview.set" => {
                    if let Some(b64) = params.get("pngBase64").and_then(Value::as_str) {
                        let clean = b64.split(',').next_back().unwrap_or(b64);
                        if let Ok(bytes) = B64.decode(clean) {
                            s.set_preview_png_silent(&bytes);
                        }
                    }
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
                            s.set_preview_png_silent(&bytes);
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
                    let preserved_private: Vec<VariationProposal> = s
                        .staging
                        .proposals
                        .iter()
                        .filter(|v| v.private && v.origin != cmd_actor.id)
                        .cloned()
                        .collect();
                    let mut proposals = preserved_private;
                    for (idx, item) in raw.iter().enumerate() {
                        let mut p: VariationProposal = serde_json::from_value(item.clone())
                            .map_err(|e| format!("invalid variation[{idx}]: {e}"))?;
                        if p.id.trim().is_empty() {
                            p.id = format!("var-{}", idx + 1);
                        }
                        if proposals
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
                        if let Some(existing) = proposals.iter_mut().find(|v| v.id == p.id) {
                            *existing = p;
                        } else {
                            proposals.push(p);
                        }
                    }
                    let next_seq = s.staging.next_staged_seq.saturating_add(1);
                    s.staging = StagingSet {
                        proposals,
                        previewing_id: None,
                        next_staged_seq: next_seq,
                        ..Default::default()
                    };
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
                    }
                    p.origin = cmd_actor.id.clone();
                    p.status = "pending".to_string();
                    if p.base_rev.is_none() {
                        p.base_rev = Some(s.rev);
                    }
                    let (filtered, _) = enforce_locks(&p.patch, &s.focus.locked_params);
                    p.patch = filtered;
                    // C6 audit (`P0-06`): Normalize `pc_ops`, capture target existence +
                    // `IncarnationId`, bump monotonic `staged_seq`, and mint an `attest` receipt
                    // identically to `upsert_channel_draft` so legacy upserts can NEVER defeat the
                    // staging identity fence!
                    let mut normalized_pc_ops = Vec::with_capacity(p.pc_ops.len());
                    let mut target_existed: BTreeMap<String, bool> = BTreeMap::new();
                    let mut target_incarnations: BTreeMap<String, Option<u64>> = BTreeMap::new();
                    for sop in &p.pc_ops {
                        match sop {
                            StateOp::Pc { path, op } => {
                                let rel = if p.pc_paths_normalized {
                                    path.clone()
                                } else {
                                    s.normalize_pc_rel(path)
                                };
                                target_existed.entry(rel.clone()).or_insert_with(|| {
                                    s.workspace.read_text(&format!("pc/{rel}")).is_some()
                                });
                                target_incarnations.entry(rel.clone()).or_insert_with(|| {
                                    s.pc_current_incarnation(&rel).map(|id| id.0)
                                });
                                normalized_pc_ops.push(StateOp::Pc {
                                    path: rel,
                                    op: op.clone(),
                                });
                            }
                            StateOp::PcReplace { path, content } => {
                                let rel = if p.pc_paths_normalized {
                                    path.clone()
                                } else {
                                    s.normalize_pc_rel(path)
                                };
                                target_existed.entry(rel.clone()).or_insert_with(|| {
                                    s.workspace.read_text(&format!("pc/{rel}")).is_some()
                                });
                                target_incarnations.entry(rel.clone()).or_insert_with(|| {
                                    s.pc_current_incarnation(&rel).map(|id| id.0)
                                });
                                normalized_pc_ops.push(StateOp::PcReplace {
                                    path: rel,
                                    content: content.clone(),
                                });
                            }
                            StateOp::PcRemove { path } => {
                                let rel = if p.pc_paths_normalized {
                                    path.clone()
                                } else {
                                    s.normalize_pc_rel(path)
                                };
                                target_existed.entry(rel.clone()).or_insert_with(|| {
                                    s.workspace.read_text(&format!("pc/{rel}")).is_some()
                                });
                                target_incarnations.entry(rel.clone()).or_insert_with(|| {
                                    s.pc_current_incarnation(&rel).map(|id| id.0)
                                });
                                normalized_pc_ops.push(StateOp::PcRemove { path: rel });
                            }
                            other => normalized_pc_ops.push(other.clone()),
                        }
                    }
                    p.pc_ops = normalized_pc_ops;
                    p.pc_paths_normalized = true;
                    p.staged_pc_target_existed = target_existed;
                    p.staged_pc_target_incarnations = target_incarnations;
                    s.staging.next_staged_seq = s.staging.next_staged_seq.saturating_add(1);
                    let seq = s.staging.next_staged_seq;
                    s.staging.staged_seqs.insert(p.id.clone(), seq);
                    if let Some(receipt) =
                        super::channel_ops::staging::build_staged_proposal_attest_receipt(
                            session_id,
                            &p,
                        )
                    {
                        s.staging.staged_receipts.insert(p.id.clone(), receipt);
                    } else {
                        s.staging.staged_receipts.remove(&p.id);
                    }
                    if let Some(existing) = s.staging.proposals.iter_mut().find(|v| v.id == p.id) {
                        *existing = p;
                    } else {
                        s.staging.proposals.push(p);
                    }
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
                    let vid = params
                        .get("variationId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "variations.apply requires \"variationId\"".to_string())?;
                    let proposal = s
                        .staging
                        .find(vid)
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
                    // C6 audit (`P0-04`): Enforce staged target existence, `IncarnationId`,
                    // `attest` receipt, and stale-base incarnation checks on legacy
                    // `variations.apply` matching `apply_channel_draft`!
                    let target_drift =
                        super::channel_ops::staging::detect_staged_target_existence_drift(
                            s, &proposal,
                        );
                    if !target_drift.is_empty() {
                        return Err(format!(
                            "Staged variation \"{vid}\" rejected due to target incarnation drift."
                        ));
                    }
                    if let Some(receipt) = s.staging.staged_receipts.get(vid).cloned() {
                        if let Some(live_basis) =
                            super::channel_ops::staging::build_live_staged_proposal_basis(
                                session_id,
                                s,
                                &proposal,
                                proposal.base_rev.unwrap_or(0),
                            )
                        {
                            if let Err(err) = dotwork_workspace_core::verify_staged_draft_receipt(
                                &receipt,
                                &live_basis,
                            ) {
                                return Err(format!(
                                    "Staged variation \"{vid}\" failed attest receipt verification: {err}"
                                ));
                            }
                        }
                    }
                    if let Some(br) = proposal.base_rev {
                        if br > s.rev {
                            return Err(format!(
                                "Staged variation \"{vid}\" has future baseRev {br} > current rev {}.",
                                s.rev
                            ));
                        }
                        if br > 0 && br < s.rev {
                            for sop in &proposal.pc_ops {
                                let raw_p = match sop {
                                    StateOp::Pc { path, .. }
                                    | StateOp::PcReplace { path, .. }
                                    | StateOp::PcRemove { path } => path,
                                    _ => continue,
                                };
                                let clean = if proposal.pc_paths_normalized {
                                    raw_p.clone()
                                } else {
                                    s.normalize_pc_rel(raw_p)
                                };
                                if s.pc_had_absence_between(&clean, br, s.rev) {
                                    return Err(format!(
                                        "Staged variation \"{vid}\" rejected: `pc/{clean}` was deleted or recreated since rev {br}."
                                    ));
                                }
                            }
                        }
                    }
                    let (patch, _) = enforce_locks(&proposal.patch, &s.focus.locked_params);
                    let lbl = if proposal.label.trim().is_empty() {
                        "Applied variation".to_string()
                    } else {
                        format!("Variation: {}", proposal.label.trim())
                    };

                    // P1-9: Stage ALL candidate doc/code/asset ops AND collect ALL touched design
                    // & document FieldPaths BEFORE mutating `s.designs`, `s.staging`, history, or
                    // disk, enforcing active foreign FieldLocks + disk freshness + atomic `.pc`
                    // disk publication with rollback!
                    let active_design_id = s.active_design_id.clone();
                    let mut candidate_lock_paths: Vec<String> = Vec::new();
                    for k in patch.set_params.keys() {
                        candidate_lock_paths.push(
                            FieldPath::design_param(&active_design_id, k).display(),
                        );
                    }
                    for k in patch.set_roles.keys() {
                        candidate_lock_paths
                            .push(FieldPath::design_role(&active_design_id, k).display());
                    }
                    if patch.set_scene.is_some() {
                        candidate_lock_paths
                            .push(FieldPath::design_scene(&active_design_id).display());
                        candidate_lock_paths
                            .push(FieldPath::design_trigger(&active_design_id).display());
                    } else if patch.fire_cue.is_some() {
                        candidate_lock_paths
                            .push(FieldPath::design_trigger(&active_design_id).display());
                    }

                    let has_doc_writes = !proposal.pc_ops.is_empty()
                        || !proposal.code_writes.is_empty()
                        || !proposal.asset_writes.is_empty();
                    let mut staged_ops: Vec<DocOp> = Vec::new();
                    if has_doc_writes {
                        let mut pc_docs: BTreeMap<String, paperclip::Document> = BTreeMap::new();
                        for sop in &proposal.pc_ops {
                            match sop {
                                StateOp::Pc { path, op } => {
                                    let rel = s.normalize_pc_rel(path);
                                    if rel.is_empty() || rel.contains("..") {
                                        return Err(format!("Invalid .pc path \"{path}\"."));
                                    }
                                    candidate_lock_paths.push(FieldPath::pc_field(&rel, op).display());
                                    let full = format!("pc/{rel}");
                                    let doc = if let Some(existing) = pc_docs.get_mut(&rel) {
                                        existing
                                    } else {
                                        let src = s
                                            .workspace
                                            .read_text(&full)
                                            .ok_or_else(|| format!("Paperclip file \"{rel}\" not found."))?;
                                        let parsed = paperclip::parse_document(&src, &rel)
                                            .map_err(|e| format!("Parse error in {rel}: {e}"))?;
                                        pc_docs.insert(rel.clone(), parsed);
                                        pc_docs.get_mut(&rel).unwrap()
                                    };
                                    if !paperclip::apply_mutation(doc, op) {
                                        return Err(format!(
                                            "Variation AST mutation failed on \"{rel}\"."
                                        ));
                                    }
                                }
                                StateOp::PcReplace { path, content } => {
                                    let rel = if proposal.pc_paths_normalized {
                                        path.clone()
                                    } else {
                                        s.normalize_pc_rel(path)
                                    };
                                    if rel.is_empty() || rel.contains("..") {
                                        return Err(format!("Invalid .pc path \"{path}\"."));
                                    }
                                    candidate_lock_paths.push(format!("pc/{rel}"));
                                    let parsed = paperclip::parse_document(content, &rel)
                                        .map_err(|e| format!("Parse error in {rel}: {e}"))?;
                                    pc_docs.insert(rel, parsed);
                                }
                                StateOp::PcRemove { path } => {
                                    let rel = if proposal.pc_paths_normalized {
                                        path.clone()
                                    } else {
                                        s.normalize_pc_rel(path)
                                    };
                                    if !rel.is_empty() && !rel.contains("..") {
                                        candidate_lock_paths.push(format!("pc/{rel}"));
                                        pc_docs.remove(&rel);
                                        staged_ops.push(DocOp::Delete {
                                            path: format!("pc/{rel}"),
                                        });
                                    }
                                }
                                StateOp::Design { .. }
                                | StateOp::WorkspaceText { .. }
                                | StateOp::WorkspaceBlob { .. }
                                | StateOp::WorkspaceRemove { .. } => {}
                            }
                        }
                        for (rel, doc) in pc_docs {
                            let full = format!("pc/{rel}");
                            if !candidate_lock_paths.contains(&full) {
                                candidate_lock_paths.push(full.clone());
                            }
                            staged_ops.push(DocOp::PutText {
                                path: full,
                                content: paperclip::serialize_document(&doc),
                                media_type: Some("text/plain".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                        }
                        for (raw_code_path, content) in &proposal.code_writes {
                            let rel = crate::code_bundler::normalize_code_path(raw_code_path)?;
                            let full = format!("code/{rel}");
                            candidate_lock_paths.push(full.clone());
                            staged_ops.push(DocOp::PutText {
                                path: full,
                                content: content.clone(),
                                media_type: Some("text/javascript".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                        }
                        for (raw_asset_path, sha256) in &proposal.asset_writes {
                            let clean = raw_asset_path.trim().trim_start_matches('/');
                            if clean.is_empty()
                                || clean.contains("..")
                                || clean.contains('\\')
                                || clean.starts_with("room/")
                                || clean.starts_with("blobs/")
                            {
                                return Err(format!("Invalid draft asset path \"{raw_asset_path}\"."));
                            }
                            let (mime, bytes) = self
                                .blobs
                                .get_with_dir(session_id, sha256, s.source_path.as_deref())
                                .ok_or_else(|| {
                                    format!(
                                        "Draft asset blob \"{sha256}\" for \"{clean}\" not found in workspace."
                                    )
                                })?;
                            candidate_lock_paths.push(clean.to_string());
                            staged_ops.push(DocOp::PutBlob {
                                path: clean.to_string(),
                                bytes,
                                media_type: Some(mime),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                        }
                    }

                    // M30 (`P1-04`): Enforce BOTH active foreign FieldLocks AND active foreign
                    // FieldLeases uniformly BEFORE any state mutation!
                    let blocking_paths = s
                        .reconciler
                        .blocking_paths_for_actor(Some(cmd_actor.id.as_str()), now_epoch_ms());
                    let lock_hits = crate::history_engine::compose::find_locked_path_conflicts(
                        &candidate_lock_paths,
                        &blocking_paths,
                    );
                    if !lock_hits.is_empty() {
                        return Err(format!(
                            "Variation apply blocked by active FieldLock/FieldLease(s): {}",
                            lock_hits.join(", ")
                        ));
                    }

                    // Snapshot designs & staging so ANY commit or disk-flush failure rolls back cleanly!
                    let prev_designs = s.designs.clone();
                    let prev_staging = s.staging.clone();
                    let apply_design_patch = |designs: &mut [SessionDesign], active_id: &str| {
                        if let Some(d) = designs.iter_mut().find(|d| d.id == active_id) {
                            for (k, v) in &patch.set_params {
                                d.params.insert(k.clone(), v.clone());
                            }
                            for (k, hex) in &patch.set_roles {
                                d.roles.insert(k.clone(), hex.clone());
                            }
                            if let Some(ref sc) = patch.set_scene {
                                d.scene = Some(sc.clone());
                                d.active_trigger = Some(sc.clone());
                            }
                            if let Some(ref cue) = patch.fire_cue {
                                d.active_trigger = Some(cue.clone());
                            }
                        }
                    };

                    if has_doc_writes {
                        // M28 (`P0-01`): Acquire ONE persist lock covering both disk freshness
                        // verification and checked publication (eliminating the M27 double-lock
                        // self-deadlock on the same thread!).
                        let held_persist_lock = if !s.is_archive_session() {
                            if let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) {
                                let dir = super::live_draft::live_draft_persist_dir(&root);
                                Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        let pc_tx_paths: Vec<String> = staged_ops
                            .iter()
                            .filter_map(|op| match op {
                                DocOp::PutText { path, .. }
                                | DocOp::PutBlob { path, .. }
                                | DocOp::PatchText { path, .. }
                                | DocOp::Delete { path } => {
                                    crate::workspace_store::normalize_doc_path(path)
                                        .ok()
                                        .filter(|p| p.starts_with("pc/"))
                                }
                                DocOp::Move { to, .. } => {
                                    crate::workspace_store::normalize_doc_path(to)
                                        .ok()
                                        .filter(|p| p.starts_with("pc/"))
                                }
                            })
                            .collect();
                        let verified_prior_fps = if !s.is_archive_session() && !pc_tx_paths.is_empty()
                        {
                            let pre_fps: BTreeMap<String, String> = pc_tx_paths
                                .iter()
                                .filter_map(|p| s.observed_pc_disk_fp(p).map(|fp| (p.clone(), fp)))
                                .collect();
                            Some(super::live_draft::verify_disk_matches_snapshot_fps(
                                s,
                                &pc_tx_paths,
                                &pre_fps,
                            )?)
                        } else {
                            None
                        };
                        let prev_meta = s.workspace.meta().clone();
                        apply_design_patch(&mut s.designs, &active_design_id);
                        let mut tx = WorkspaceTransaction::new(cmd_actor.id.clone(), "ai", lbl);
                        tx.ops = staged_ops;
                        tx.next_meta = Some(s.capture_meta());
                        let prev_rev = s.workspace.history().rev();
                        let prev_undo = s.workspace.history().undo_snapshot();
                        let pre_mutation_tree_sha =
                            s.workspace.history().live_tree_sha256().to_string();
                        s.workspace.history_mut().begin_deferred_compaction();
                        let commit = match s.workspace.commit(tx) {
                            Ok(c) => c,
                            Err(err) => {
                                s.designs = prev_designs;
                                s.staging = prev_staging;
                                s.maybe_auto_compact_and_prune();
                                return Err(err);
                            }
                        };
                        let allowed_roots = self.allowed_roots();
                        let durability_warning = match s.persist_changed_workspace_pc_to_disk_checked(
                            &commit.changed_paths,
                            &allowed_roots,
                            verified_prior_fps.as_ref(),
                            &pre_mutation_tree_sha,
                            Some(&prev_meta),
                            held_persist_lock.as_ref(),
                        ) {
                            Ok((_, warn)) => warn,
                            Err(err) => {
                                let _ = s
                                    .workspace
                                    .history_mut()
                                    .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                                s.designs = prev_designs;
                                s.staging = prev_staging;
                                s.rev = prev_rev;
                                s.maybe_auto_compact_and_prune();
                                return Err(format!("Variation apply failed to persist `.pc` files: {err}"));
                            }
                        };
                        s.maybe_auto_compact_and_prune();
                        // M29 (`P1-03`): Preserve other collaborators' private drafts when applying.
                        s.staging
                            .proposals
                            .retain(|v| v.id != vid && v.private && v.origin != cmd_actor.id);
                        if !s
                            .staging
                            .proposals
                            .iter()
                            .any(|v| Some(v.id.as_str()) == s.staging.previewing_id.as_deref())
                        {
                            s.staging.previewing_id = None;
                        }
                        s.rev = s.workspace.rev();
                        let report = s.run_reactors(
                            &self.reactors,
                            &commit.changed_paths,
                            WorkspaceChangeReason::Commit,
                        );
                        let rev = s.rev;
                        let mut snap = s.snapshot_json();
                        if let (Some(warn), Some(obj)) =
                            (durability_warning.as_ref(), snap.as_object_mut())
                        {
                            obj.insert("durabilityWarning".to_string(), json!(warn));
                        }
                        let reactor_events = report.events;
                        // M29 (`P0-04`): ALWAYS release `held_persist_lock` BEFORE releasing
                        // `guard` and BEFORE calling `self.emit(...)` (which reacquires the
                        // session lock) so concurrent `undo`/`redo`/`live_draft` can NEVER deadlock!
                        drop(held_persist_lock);
                        drop(guard);
                        if let Some(ref warn) = durability_warning {
                            self.emit(
                                session_id,
                                "durability_warning",
                                rev,
                                json!({ "warning": warn, "command": command }),
                            );
                        }
                        for ev in reactor_events {
                            self.emit(session_id, &ev.event_type, rev, ev.payload);
                        }
                        self.emit(
                            session_id,
                            "session_updated",
                            rev,
                            json!({
                                "origin": origin,
                                "command": command,
                                "snapshot": snap,
                                "durabilityWarning": durability_warning,
                            }),
                        );
                        return Ok((rev, snap));
                    }
                    apply_design_patch(&mut s.designs, &active_design_id);
                    s.staging
                        .proposals
                        .retain(|v| v.id != vid && v.private && v.origin != cmd_actor.id);
                    if !s
                        .staging
                        .proposals
                        .iter()
                        .any(|v| Some(v.id.as_str()) == s.staging.previewing_id.as_deref())
                    {
                        s.staging.previewing_id = None;
                    }
                    post_checkpoint = Some((lbl, "ai"));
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
                    } else {
                        // M29 (`P1-03`): Bulk discard NEVER wipes another collaborator's private drafts.
                        s.staging
                            .proposals
                            .retain(|v| v.private && v.origin != cmd_actor.id);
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
                    s.pc_entries = candidate_entries;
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
                other => {
                    return Err(format!("Unknown session command \"{other}\"."));
                }
            }
            if let Some((label, by)) = post_checkpoint {
                let mut tx = WorkspaceTransaction::new(cmd_actor.id.clone(), by, label);
                tx.actor_id = Some(cmd_actor.id.clone());
                tx.style_id = s.last_style_id.clone();
                tx.next_meta = Some(s.capture_meta());
                let commit = s.commit_workspace_preserving_provenance(tx)?;
                s.rev = commit.rev;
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
        self.emit(
            session_id,
            "command_applied",
            rev,
            json!({ "command": command, "origin": origin, "rev": rev, "params": params }),
        );
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }
        Ok((rev, snap))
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
        let allowed_roots = self.allowed_roots();
        let (rev, cp, payload, events, snap) = {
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
            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(std::path::Path::to_path_buf)
            {
                let dir = super::live_draft::live_draft_persist_dir(&root);
                Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
            } else {
                None
            };
            let prev_rev = s.workspace.history().rev();
            let prev_undo = s.workspace.history().undo_snapshot();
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
            let cp = if let Some(res) = s.workspace.undo() {
                let nav_changed_paths =
                    s.collect_nav_changed_paths(&prev_live_beat_id, &res.changed_paths);
                // P1-7 + P1.3: Enforce active FieldLocks (both document paths AND design metadata
                // params/roles/scene/trigger!) on global Undo before mutating disk!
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
                    let _ = s
                        .workspace
                        .history_mut()
                        .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                    let next_meta = s.workspace.meta().clone();
                    s.apply_meta(&next_meta);
                    s.rev = prev_rev;
                    return Err(format!(
                        "Undo blocked by active FieldLock/FieldLease(s): {}",
                        lock_hits.join(", ")
                    ));
                }
                let verified_fps = if !s.is_archive_session() {
                    match super::live_draft::verify_disk_matches_snapshot_fps(
                        s,
                        &nav_changed_paths,
                        &pre_fps,
                    ) {
                        Ok(fps) => Some(fps),
                        Err(err) => {
                            let _ = s
                                .workspace
                                .history_mut()
                                .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                            let next_meta = s.workspace.meta().clone();
                            s.apply_meta(&next_meta);
                            s.rev = prev_rev;
                            return Err(format!("Undo blocked by newer disk edits: {err}"));
                        }
                    }
                } else {
                    None
                };
                s.apply_meta(&res.meta);
                s.rev = res.rev;
                match s.persist_changed_workspace_pc_to_disk_for_navigation(
                    &nav_changed_paths,
                    &allowed_roots,
                    verified_fps.as_ref(),
                    &pre_mutation_tree_sha,
                    &prev_live_beat_id,
                    held_persist_lock.as_ref(),
                ) {
                    Ok((_, warn)) => {
                        if let Some(w) = warn {
                            durability_warnings.push(w);
                        }
                    }
                    Err(err) => {
                        let _ = s
                            .workspace
                            .history_mut()
                            .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                        let next_meta = s.workspace.meta().clone();
                        s.apply_meta(&next_meta);
                        s.rev = prev_rev;
                        return Err(format!("Undo failed to persist files to disk: {err}"));
                    }
                }
                // M33/M35 (`P0-03`, `P1-02`): Complete any deferred compaction after navigation
                // succeeds, then refresh `s.rev` and checkpoint from final post-sync state!
                s.maybe_auto_compact_and_prune();
                s.rev = s.workspace.rev();
                s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
                let report =
                    s.run_reactors(&self.reactors, &nav_changed_paths, WorkspaceChangeReason::Undo);
                events = report.events;
                for w in &durability_warnings {
                    events.push(crate::workspace_reactors::ReactorEvent {
                        event_type: "durability_warning".to_string(),
                        payload: json!({ "warning": w, "source": "undo" }),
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
        let allowed_roots = self.allowed_roots();
        let (rev, cp, payload, events, snap) = {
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
            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(std::path::Path::to_path_buf)
            {
                let dir = super::live_draft::live_draft_persist_dir(&root);
                Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
            } else {
                None
            };
            let prev_rev = s.workspace.history().rev();
            let prev_undo = s.workspace.history().undo_snapshot();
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
            let cp = if let Some(res) = s.workspace.redo() {
                let nav_changed_paths =
                    s.collect_nav_changed_paths(&prev_live_beat_id, &res.changed_paths);
                // P1-7 + P1.3: Enforce active FieldLocks (both document paths AND design metadata!)
                // on global Redo before mutating disk!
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
                    let _ = s
                        .workspace
                        .history_mut()
                        .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                    let next_meta = s.workspace.meta().clone();
                    s.apply_meta(&next_meta);
                    s.rev = prev_rev;
                    return Err(format!(
                        "Redo blocked by active FieldLock/FieldLease(s): {}",
                        lock_hits.join(", ")
                    ));
                }
                let verified_fps = if !s.is_archive_session() {
                    match super::live_draft::verify_disk_matches_snapshot_fps(
                        s,
                        &nav_changed_paths,
                        &pre_fps,
                    ) {
                        Ok(fps) => Some(fps),
                        Err(err) => {
                            let _ = s
                                .workspace
                                .history_mut()
                                .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                            let next_meta = s.workspace.meta().clone();
                            s.apply_meta(&next_meta);
                            s.rev = prev_rev;
                            return Err(format!("Redo blocked by newer disk edits: {err}"));
                        }
                    }
                } else {
                    None
                };
                s.apply_meta(&res.meta);
                s.rev = res.rev;
                match s.persist_changed_workspace_pc_to_disk_for_navigation(
                    &nav_changed_paths,
                    &allowed_roots,
                    verified_fps.as_ref(),
                    &pre_mutation_tree_sha,
                    &prev_live_beat_id,
                    held_persist_lock.as_ref(),
                ) {
                    Ok((_, warn)) => {
                        if let Some(w) = warn {
                            durability_warnings.push(w);
                        }
                    }
                    Err(err) => {
                        let _ = s
                            .workspace
                            .history_mut()
                            .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                        let next_meta = s.workspace.meta().clone();
                        s.apply_meta(&next_meta);
                        s.rev = prev_rev;
                        return Err(format!("Redo failed to persist files to disk: {err}"));
                    }
                }
                // M33/M35 (`P0-03`, `P1-02`): Complete any deferred compaction after navigation
                // succeeds, then refresh `s.rev` and checkpoint from final post-sync state!
                s.maybe_auto_compact_and_prune();
                s.rev = s.workspace.rev();
                s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
                let report =
                    s.run_reactors(&self.reactors, &nav_changed_paths, WorkspaceChangeReason::Redo);
                events = report.events;
                for w in &durability_warnings {
                    events.push(crate::workspace_reactors::ReactorEvent {
                        event_type: "durability_warning".to_string(),
                        payload: json!({ "warning": w, "source": "redo" }),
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
        let allowed_roots = self.allowed_roots();
        let (rev, cp, payload, events, snap) = {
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
            if let Some(cid) = checkpoint_id.map(str::trim).filter(|c| !c.is_empty()) {
                if !s.workspace.history().undo_stack_contains(cid) {
                    return Err(format!(
                        "Checkpoint `{cid}` is not on `main`'s undo stack; use `history_apply` or Keep to publish a Take beat."
                    ));
                }
            }
            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(std::path::Path::to_path_buf)
            {
                let dir = super::live_draft::live_draft_persist_dir(&root);
                Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
            } else {
                None
            };
            let prev_rev = s.workspace.history().rev();
            let prev_undo = s.workspace.history().undo_snapshot();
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
            let res = s
                .workspace
                .restore(checkpoint_id, cursor)
                .ok_or_else(|| "Requested history checkpoint not found.".to_string())?;
            let nav_changed_paths =
                s.collect_nav_changed_paths(&prev_live_beat_id, &res.changed_paths);
            // P1-7 + P1.3: Enforce active FieldLocks (both document paths AND design metadata!)
            // on global Restore before mutating disk!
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
                let _ = s
                    .workspace
                    .history_mut()
                    .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                let next_meta = s.workspace.meta().clone();
                s.apply_meta(&next_meta);
                s.rev = prev_rev;
                return Err(format!(
                    "Restore blocked by active FieldLock/FieldLease(s): {}",
                    lock_hits.join(", ")
                ));
            }
            let verified_fps = if !s.is_archive_session() {
                match super::live_draft::verify_disk_matches_snapshot_fps(
                    s,
                    &nav_changed_paths,
                    &pre_fps,
                ) {
                    Ok(fps) => Some(fps),
                    Err(err) => {
                        let _ = s
                            .workspace
                            .history_mut()
                            .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                        let next_meta = s.workspace.meta().clone();
                        s.apply_meta(&next_meta);
                        s.rev = prev_rev;
                        return Err(format!("Restore blocked by newer disk edits: {err}"));
                    }
                }
            } else {
                None
            };
            s.apply_meta(&res.meta);
            s.rev = res.rev;
            let mut durability_warnings: Vec<String> = Vec::new();
            match s.persist_changed_workspace_pc_to_disk_for_navigation(
                &nav_changed_paths,
                &allowed_roots,
                verified_fps.as_ref(),
                &pre_mutation_tree_sha,
                &prev_live_beat_id,
                held_persist_lock.as_ref(),
            ) {
                Ok((_, warn)) => {
                    if let Some(w) = warn {
                        durability_warnings.push(w);
                    }
                }
                Err(err) => {
                    let _ = s
                        .workspace
                        .history_mut()
                        .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                    let next_meta = s.workspace.meta().clone();
                    s.apply_meta(&next_meta);
                    s.rev = prev_rev;
                    return Err(format!("Restore failed to persist files to disk: {err}"));
                }
            }
            // M33/M35 (`P0-03`, `P1-02`): Complete any deferred compaction after navigation
            // succeeds, then refresh `s.rev` and checkpoint from final post-sync state!
            s.maybe_auto_compact_and_prune();
            s.rev = s.workspace.rev();
            s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
            let mut report =
                s.run_reactors(&self.reactors, &nav_changed_paths, WorkspaceChangeReason::Restore);
            for w in &durability_warnings {
                report.events.push(crate::workspace_reactors::ReactorEvent {
                    event_type: "durability_warning".to_string(),
                    payload: json!({ "warning": w, "source": "restore" }),
                });
            }
            let cp = s.workspace.current_checkpoint_summary().unwrap_or(res.checkpoint);
            let payload = json!({
                "rev": s.rev,
                "cursor": s.workspace.history_cursor(),
                "canUndo": s.workspace.can_undo(),
                "canRedo": s.workspace.can_redo(),
                "checkpoint": cp,
                "engine": s.engine,
                "renderModuleId": s.render_module_id,
                "history": s.workspace.history_summaries(),
                "durabilityWarnings": durability_warnings,
            });
            (s.rev, cp, payload, report.events, s.snapshot_json())
        };
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(session_id, "project_restored", rev, payload);
        Ok((rev, cp, snap))
    }

}
