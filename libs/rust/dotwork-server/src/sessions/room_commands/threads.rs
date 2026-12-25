//! Conversation, Room thread/message lifecycle, thread claims/resolution, long-poll wait, and staging reads.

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
}
