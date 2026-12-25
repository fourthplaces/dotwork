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
        self.read_conversation_for_incarnation(session_id, thread, None)
    }

    pub fn read_conversation_for_incarnation(
        &self,
        session_id: &str,
        thread: &str,
        expected_incarnation: Option<u64>,
    ) -> Result<Vec<ConversationMessage>, String> {
        let thread_name = if thread.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread.trim()
        };
        let guard = self.read_session_for_incarnation(session_id, expected_incarnation)?;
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
        self.list_room_threads_for_incarnation(session_id, status_filter, None)
    }

    pub fn list_room_threads_for_incarnation(
        &self,
        session_id: &str,
        status_filter: Option<ThreadStatus>,
        expected_incarnation: Option<u64>,
    ) -> Result<Vec<RoomThread>, String> {
        let now = now_epoch_ms();
        let guard = self.read_session_for_incarnation(session_id, expected_incarnation)?;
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
        self.list_room_messages_for_incarnation(session_id, thread_id, None)
    }

    pub fn list_room_messages_for_incarnation(
        &self,
        session_id: &str,
        thread_id: Option<&str>,
        expected_incarnation: Option<u64>,
    ) -> Result<Vec<RoomMessage>, String> {
        let guard = self.read_session_for_incarnation(session_id, expected_incarnation)?;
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
                            | "deferred_batch_rejected"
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
        self.read_staging_for_incarnation(session_id, None)
    }

    pub fn read_staging_for_incarnation(
        &self,
        session_id: &str,
        expected_incarnation: Option<u64>,
    ) -> Result<StagingSet, String> {
        let guard = self.read_session_for_incarnation(session_id, expected_incarnation)?;
        let s = &*guard;
        // C9 (`P0-03`): Public/unfiltered LiveView projection excludes `private: true` proposals!
        Ok(s.staging.public_only_projection())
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
            "session.refreshFromCas" => {
                let _ = self.refresh_from_cas(session_id)?;
                let (rev, snap) = self.snapshot(session_id)?;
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
                        if d.active_trigger.as_deref() != Some(id) {
                            d.active_trigger = Some(id.to_string());
                            post_checkpoint = Some((format!("Triggered cue {id}"), "user"));
                        }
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
                            super::channel_ops::staging::install_staged_proposal_into_session(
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
                    let _ = super::channel_ops::staging::install_staged_proposal_into_session(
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
                    let (ops, _) = super::channel_ops::staging::lower_variation_to_state_ops(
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

                    let apply_guard = super::channel_ops::reconcile::StagedProposalApplyGuard {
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
                        super::ChannelBatchOutcome::Committed { rev, .. } => {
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
                        super::ChannelBatchOutcome::Rejected { conflicts, .. } => {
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
                    if !touched_meta_paths.is_empty() {
                        s.pc_entries = candidate_entries;
                        post_checkpoint = Some((format!("Selected {clean}"), "user"));
                    }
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
                let dir = super::live_draft::live_draft_persist_dir(&root);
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
                    match super::live_draft::verify_disk_matches_snapshot_fps(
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
                        let dir = super::live_draft::live_draft_persist_dir(&root);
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
                        let dir = super::live_draft::live_draft_persist_dir(&root);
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
