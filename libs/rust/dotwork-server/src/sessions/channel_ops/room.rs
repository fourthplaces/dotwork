//! Unified Room thread entries, interactive `Prompt`/`Gallery` blocks, reactions, read watermarks, claims, leases, and cancel.

use super::*;

impl SessionStore {
    /// Post a timeline entry (`Message` or `Step`) from a channel `Session`.
    /// Enforces:
    /// - `Revision` and `System` entries are STRICTLY server-minted (rejected with 403/permission error!).
    /// - Per-principal rate limits (`ThreadPost`).
    /// - Automated-mention loop breaker (`MAX_CONSECUTIVE_DELEGATED_REPLIES`) for delegated sessions (`L9`).
    #[allow(clippy::too_many_arguments)]
    pub fn post_channel_entry(
        &self,
        workspace_id: &str,
        session_id: &str,
        thread_id: &str,
        kind: RoomEntryKind,
        text: String,
        client_msg_id: Option<String>,
        step: Option<RoomStepMeta>,
        streaming: bool,
        mentions: Vec<String>,
        refs: Vec<RoomRef>,
        quick_replies: Vec<crate::dotproj::QuickReplyOption>,
    ) -> Result<RoomMessage, String> {
        self.post_channel_entry_rich(
            workspace_id,
            session_id,
            thread_id,
            kind,
            text,
            client_msg_id,
            None,
            Vec::new(),
            step,
            streaming,
            mentions,
            refs,
            quick_replies,
            Vec::new(),
            Vec::new(),
        )
    }

    /// Rich variant of [`Self::post_channel_entry`] carrying `reply_to`, explicit `to` recipients,
    /// content-addressed `BlobRef` attachments, and typed interactive `MessageBlock`s.
    #[allow(clippy::too_many_arguments)]
    pub fn post_channel_entry_rich(
        &self,
        workspace_id: &str,
        session_id: &str,
        thread_id: &str,
        kind: RoomEntryKind,
        text: String,
        client_msg_id: Option<String>,
        reply_to: Option<String>,
        to: Vec<String>,
        step: Option<RoomStepMeta>,
        streaming: bool,
        mentions: Vec<String>,
        refs: Vec<RoomRef>,
        quick_replies: Vec<crate::dotproj::QuickReplyOption>,
        attachments: Vec<crate::room::BlobRef>,
        blocks: Vec<crate::room::MessageBlock>,
    ) -> Result<RoomMessage, String> {
        let now_ms = now_epoch_ms();
        let (sess, actor) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?
                .clone();
            if kind.is_server_minted_only() {
                authorize_command(
                    sess.principal.policy,
                    WorkspaceCommandKind::ThreadPostServerEntry,
                )?;
            }
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
            let actor = actor_from_session(&sess);
            (sess, actor)
        };
        self.rate_limiter
            .lock()
            .expect("rate_limiter lock")
            .check_and_record(&sess.principal.id, RateBucketKind::ThreadPost, now_ms)?;

        let tid = if thread_id.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread_id.trim()
        };
        let (rev, stored, inserted, cleared_typing) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            if sess.principal.is_delegated() && kind == RoomEntryKind::Message {
                s.room
                    .check_delegated_loop_breaker(tid, MAX_CONSECUTIVE_DELEGATED_REPLIES)?;
            }
            let (stored, inserted) = s.room.append_message(
                RoomMessage {
                    id: next_room_id("msg"),
                    thread_id: tid.to_string(),
                    actor,
                    kind,
                    text,
                    at_ms: now_ms,
                    client_msg_id,
                    reply_to,
                    to,
                    tx_id: None,
                    tx_group_id: None,
                    rev: Some(s.rev),
                    step,
                    streaming,
                    refs,
                    mentions,
                    delegated_origin: sess.principal.is_delegated(),
                    source_ids: Vec::new(),
                    pc_files_touched: Vec::new(),
                    quick_replies,
                    attachments,
                    blocks,
                    reactions: BTreeMap::new(),
                },
                now_ms,
            );
            let cleared_typing = if inserted && kind == RoomEntryKind::Message {
                s.roster.clear_typing_for_thread(session_id, tid, now_ms)
            } else {
                None
            };
            if inserted {
                if let Some(ref sp) = s.source_path {
                    let _ = s.room.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, stored, inserted, cleared_typing)
        };
        if let Some(frame) = cleared_typing {
            self.emit_volatile(
                workspace_id,
                "presence_volatile",
                rev,
                json!({ "frame": frame }),
            );
        }
        if inserted {
            self.emit(
                workspace_id,
                "room_message_appended",
                rev,
                json!({ "threadId": stored.thread_id, "message": stored }),
            );
        }
        Ok(stored)
    }

    /// Answer a structured `MessageBlock::Prompt` on `entry_id` (first-wins lock) and optionally
    /// append a plain-text reply entry so text-only participants always see the decision.
    #[allow(clippy::too_many_arguments)]
    pub fn answer_channel_prompt(
        &self,
        workspace_id: &str,
        session_id: &str,
        entry_id: &str,
        prompt_id: &str,
        selected_ids: Vec<String>,
        value: Option<f64>,
        note: Option<String>,
        append_reply: bool,
    ) -> Result<(RoomMessage, Option<RoomMessage>), String> {
        let now_ms = now_epoch_ms();
        let (sess, actor) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?
                .clone();
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
            (sess.clone(), actor_from_session(&sess))
        };
        let (rev, updated, reply_msg) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (updated, summary) = s.room.answer_prompt(
                entry_id,
                prompt_id,
                &sess.principal.id,
                &sess.name,
                selected_ids,
                value,
                note,
                now_ms,
            )?;
            if !sess.principal.is_delegated() {
                s.room.note_human_input(now_ms);
            }
            let reply_msg = if append_reply {
                let (m, _) = s.room.append_message(
                    RoomMessage {
                        id: next_room_id("msg"),
                        thread_id: updated.thread_id.clone(),
                        actor,
                        kind: RoomEntryKind::Message,
                        text: summary,
                        at_ms: now_ms,
                        client_msg_id: None,
                        reply_to: Some(updated.id.clone()),
                        to: vec![updated.actor.id.clone()],
                        tx_id: None,
                        tx_group_id: None,
                        rev: Some(s.rev),
                        step: None,
                        streaming: false,
                        refs: vec![RoomRef {
                            kind: "prompt".to_string(),
                            value: prompt_id.to_string(),
                        }],
                        mentions: Vec::new(),
                        delegated_origin: sess.principal.is_delegated(),
                        source_ids: Vec::new(),
                        pc_files_touched: Vec::new(),
                        quick_replies: Vec::new(),
                        attachments: Vec::new(),
                        blocks: Vec::new(),
                        reactions: BTreeMap::new(),
                    },
                    now_ms,
                );
                Some(m)
            } else {
                None
            };
            if let Some(ref sp) = s.source_path {
                let _ = s.room.persist_to_dotproj_dir(sp);
            }
            (s.rev, updated, reply_msg)
        };
        self.emit(
            workspace_id,
            "room_entry_updated",
            rev,
            json!({ "threadId": updated.thread_id, "message": updated }),
        );
        if let Some(ref rm) = reply_msg {
            self.emit(
                workspace_id,
                "room_message_appended",
                rev,
                json!({ "threadId": rm.thread_id, "message": rm }),
            );
        }
        Ok((updated, reply_msg))
    }

    /// Select an item inside a `MessageBlock::Gallery` on `entry_id`.
    pub fn select_channel_gallery_item(
        &self,
        workspace_id: &str,
        session_id: &str,
        entry_id: &str,
        gallery_id: &str,
        item_id: &str,
    ) -> Result<RoomMessage, String> {
        let now_ms = now_epoch_ms();
        {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
        }
        let (rev, updated) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let updated = s
                .room
                .select_gallery_item(entry_id, gallery_id, item_id, now_ms)?;
            if let Some(ref sp) = s.source_path {
                let _ = s.room.persist_to_dotproj_dir(sp);
            }
            (s.rev, updated)
        };
        self.emit(
            workspace_id,
            "room_entry_updated",
            rev,
            json!({ "threadId": updated.thread_id, "message": updated }),
        );
        Ok(updated)
    }

    /// Toggle an emoji reaction on `entry_id`.
    pub fn react_channel_entry(
        &self,
        workspace_id: &str,
        session_id: &str,
        entry_id: &str,
        emoji: &str,
        remove_only: Option<bool>,
    ) -> Result<RoomMessage, String> {
        let now_ms = now_epoch_ms();
        let principal_id = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
            sess.principal.id.clone()
        };
        let (rev, updated) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let updated =
                s.room
                    .toggle_reaction(entry_id, emoji, &principal_id, remove_only, now_ms)?;
            if let Some(ref sp) = s.source_path {
                let _ = s.room.persist_to_dotproj_dir(sp);
            }
            (s.rev, updated)
        };
        self.emit(
            workspace_id,
            "room_entry_updated",
            rev,
            json!({ "threadId": updated.thread_id, "message": updated }),
        );
        Ok(updated)
    }

    /// Update a participant's read cursor on `thread_id` (enables "Seen by" & unread badges).
    pub fn mark_channel_read(
        &self,
        workspace_id: &str,
        session_id: &str,
        thread_id: &str,
        last_entry_id: &str,
    ) -> Result<BTreeMap<String, String>, String> {
        let now_ms = now_epoch_ms();
        let principal_id = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            sess.principal.id.clone()
        };
        let (rev, cursors) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let cursors = s
                .room
                .mark_read(thread_id, &principal_id, last_entry_id, now_ms)?;
            (s.rev, cursors)
        };
        self.emit(
            workspace_id,
            "room_read_updated",
            rev,
            json!({ "threadId": thread_id, "principalId": principal_id, "lastEntryId": last_entry_id, "readCursors": cursors }),
        );
        Ok(cursors)
    }

    /// Update an in-flight `Step` or `streaming` `Message` entry in place by `entry_id`.
    pub fn upsert_channel_entry(
        &self,
        workspace_id: &str,
        session_id: &str,
        entry_id: &str,
        text: Option<String>,
        step: Option<RoomStepMeta>,
        streaming: Option<bool>,
    ) -> Result<RoomMessage, String> {
        let now_ms = now_epoch_ms();
        let (rev, updated) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?
                .clone();
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
            let updated =
                s.room
                    .upsert_entry(entry_id, &sess.principal.id, text, step, streaming, now_ms)?;
            (s.rev, updated)
        };
        self.emit(
            workspace_id,
            "room_message_appended",
            rev,
            json!({ "threadId": updated.thread_id, "message": updated, "upserted": true }),
        );
        Ok(updated)
    }

    /// Atomically claim a Room thread bound to a resumable `session_id` (`FieldLease`).
    pub fn claim_channel_thread(
        &self,
        workspace_id: &str,
        session_id: &str,
        thread_id: &str,
        ttl_ms: u64,
    ) -> Result<FieldLease, String> {
        let now_ms = now_epoch_ms();
        let path = FieldPath::room_thread(thread_id);
        let (rev, lease) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?
                .clone();
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::LeaseAcquireThread,
            )?;
            if !s.room.threads.contains_key(thread_id) {
                return Err(format!("Thread \"{thread_id}\" not found."));
            }
            let lease = s
                .reconciler
                .acquire_lease_for_session(
                    sess.principal.id.clone(),
                    Some(sess.session_id.clone()),
                    sess.channel_id.clone(),
                    path,
                    ttl_ms.clamp(1_000, 300_000),
                    now_ms,
                )
                .map_err(|conflict| {
                    format!(
                        "Thread \"{thread_id}\" is already claimed: {:?}",
                        conflict.detail
                    )
                })?;
            (s.rev, lease)
        };
        self.emit(
            workspace_id,
            "lease_acquired",
            rev,
            json!({ "threadId": thread_id, "lease": lease }),
        );
        Ok(lease)
    }

    /// Acquire a document/field `FieldLease` bound to a resumable `session_id` (enforces breadth cap).
    pub fn acquire_channel_lease(
        &self,
        workspace_id: &str,
        session_id: &str,
        path: FieldPath,
        ttl_ms: u64,
    ) -> Result<FieldLease, String> {
        let now_ms = now_epoch_ms();
        let (rev, lease) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?
                .clone();
            authorize_command(sess.principal.policy, WorkspaceCommandKind::LeaseAcquireDoc)?;
            let lease = s
                .reconciler
                .acquire_lease_for_session(
                    sess.principal.id.clone(),
                    Some(sess.session_id.clone()),
                    sess.channel_id.clone(),
                    path,
                    ttl_ms.clamp(500, 300_000),
                    now_ms,
                )
                .map_err(|c| format!("Lease rejected on \"{}\": {:?}", c.path, c.detail))?;
            (s.rev, lease)
        };
        self.emit(workspace_id, "lease_acquired", rev, json!({ "lease": lease }));
        Ok(lease)
    }

    /// Owner override/steal: break stuck leases on `path` (`ChannelPolicy::Owner` only).
    pub fn steal_channel_lease(
        &self,
        workspace_id: &str,
        session_id: &str,
        path: &FieldPath,
    ) -> Result<Vec<FieldLease>, String> {
        let (rev, stolen) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::LeaseSteal)?;
            let stolen = s.reconciler.steal_leases_on_path(path);
            (s.rev, stolen)
        };
        for lease in &stolen {
            self.emit(
                workspace_id,
                "lease_released",
                rev,
                json!({ "leaseId": lease.id, "path": lease.path.display(), "reason": "owner_steal" }),
            );
        }
        Ok(stolen)
    }

    /// Cooperative cancellation signal on an active thread (`thread.requestCancel`).
    pub fn cancel_channel_thread(
        &self,
        workspace_id: &str,
        session_id: Option<&str>,
        thread_id: &str,
    ) -> Result<u64, String> {
        let rev = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            if let Some(sid) = session_id {
                let sess = s
                    .roster
                    .session_by_id(sid)
                    .ok_or_else(|| format!("Unknown channel session \"{sid}\"."))?;
                authorize_command(sess.principal.policy, WorkspaceCommandKind::ThreadCancel)?;
            }
            s.rev
        };
        self.emit(
            workspace_id,
            "room_thread_cancel_requested",
            rev,
            json!({ "threadId": thread_id, "bySessionId": session_id }),
        );
        Ok(rev)
    }

}
