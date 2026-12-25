//! Participant-neutral Workspace Hub operations split by domain:
//! - `mod.rs`: shared outcome types, helpers, and session lifecycle (`join`, `suspend`, `evict`, `mcp`).
//! - `presence.rs`: Volatile Lane frames and server-TTL ephemeral signals (`typing`, `cursorChat`, `spotlight`, `follow`).
//! - `reconcile.rs`: atomic multi-file `Committed | Rejected` batches and per-session `txGroupId` undo/redo.
//! - `room.rs`: unified Room entries, `Prompt` first-wins answers, `Gallery`, `Reactions`, `ReadCursors`, claims, leases, cancel.
//! - `disk.rs`: `p:filesystem` Disk Participant AST-diff lowering & epoch-bump ingestion.

mod disk;
mod doodle;
mod presence;
pub(super) mod reconcile;
mod room;
pub(super) mod staging;

pub(in crate::sessions) use disk::{collect_doc_source_ids, dedupe_element_names};
pub(in crate::sessions) use reconcile::sanitize_workspace_write_path;

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::*;
use crate::channel::{
    authorize_command, ActivityScope, ChannelPolicy, FeedTopic, HelloRequest, ParticipantSession,
    Principal, RateBucketKind, VolatilePresenceFrame, WelcomeResponse, WorkspaceCommandKind,
    WorkspaceManifestSummary, CHANNEL_PROTOCOL_VERSION, DEFAULT_SUSPEND_GRACE_MS,
};
use crate::room::{
    RoomEntryKind, RoomMessage, RoomRef, RoomStepMeta, StepStatus,
    MAX_CONSECUTIVE_DELEGATED_REPLIES,
};

/// Binary transaction outcome for `WorkspaceChannel` commands (Blueprint §3 — no `Deferred`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum ChannelBatchOutcome {
    #[serde(rename_all = "camelCase")]
    Committed {
        epoch: u64,
        rev: u64,
        tx_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tx_group_id: Option<String>,
        merged_over_revs: u64,
        changed_files: Vec<String>,
        affected_files: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        id_remap: BTreeMap<String, String>,
    },
    #[serde(rename_all = "camelCase")]
    Rejected {
        epoch: u64,
        rev: u64,
        conflicts: Vec<FieldConflict>,
    },
}

/// Outcome of the `p:filesystem` Disk Participant ingesting an external `.pc` change (Blueprint §6 & L7).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskIngestOutcome {
    pub epoch: u64,
    pub rev: u64,
    pub epoch_bumped: bool,
    pub lowered_op_count: usize,
    pub id_remap: BTreeMap<String, String>,
    pub affected_files: Vec<String>,
    pub revoked_lease_count: usize,
    #[serde(default)]
    pub merged_with_studio_head: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refactor_suggestions: Vec<paperclip::RefactorSuggestion>,
}

fn actor_from_session(sess: &ParticipantSession) -> Actor {
    let kind = match sess.principal.badge {
        crate::channel::PrincipalBadge::Disk => ParticipantKind::Tool,
        crate::channel::PrincipalBadge::Delegated => ParticipantKind::Agent,
        crate::channel::PrincipalBadge::Local | crate::channel::PrincipalBadge::Guest => {
            ParticipantKind::Human
        }
    };
    Actor::new(sess.principal.id.clone(), kind, sess.name.clone())
}

/// Compute transitive importing `.pc` files affected when `changed_files` are mutated (PT-09).
/// M35 (`P2-03`): Strip at most ONE workspace `"pc/"` namespace prefix ONLY if `f` is not already
/// a canonical `.pc`-relative path (preserving nested `"pc/card.pc"` for physical `pc/pc/card.pc`!).
fn compute_affected_pc_files(s: &Session, changed_files: &[String]) -> Vec<String> {
    let pc_files = s.workspace.text_map_under("pc/");
    let changed_set: BTreeSet<String> = changed_files
        .iter()
        .map(|f| {
            let trimmed = f.trim_start_matches('/');
            // Preserve canonical relative paths (`pc/card.pc` when `pc/pc/card.pc` exists in workspace!).
            if pc_files.contains_key(trimmed) {
                paperclip::semantic::normalize_path(trimmed)
            } else {
                let stripped = trimmed.strip_prefix("pc/").unwrap_or(trimmed);
                paperclip::semantic::normalize_path(stripped)
            }
        })
        .collect();
    let mut affected = changed_set.clone();
    // Parse imports across workspace files and transitively include importers of changed files.
    let mut reverse_deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (rel, src) in &pc_files {
        let norm_rel = paperclip::semantic::normalize_path(rel);
        if let Ok(doc) = paperclip::parse_document(src, &norm_rel) {
            for imp in &doc.imports {
                let target = paperclip::semantic::normalize_path(
                    imp.path.trim_start_matches("./").trim_start_matches('/'),
                );
                reverse_deps
                    .entry(target)
                    .or_default()
                    .push(norm_rel.clone());
            }
        }
    }
    let mut queue: std::collections::VecDeque<String> = changed_set.into_iter().collect();
    while let Some(cur) = queue.pop_front() {
        if let Some(importers) = reverse_deps.get(&cur) {
            for imp in importers {
                if affected.insert(imp.clone()) {
                    queue.push_back(imp.clone());
                }
            }
        }
    }
    affected.into_iter().collect()
}

fn extract_source_ids_from_ops(ops: &[StateOp]) -> (Option<String>, Vec<String>) {
    let mut first_doc: Option<String> = None;
    let mut ids = Vec::new();
    for op in ops {
        match op {
            StateOp::Pc { path, op } => {
                let clean = path.trim_start_matches('/').trim_start_matches("pc/");
                if first_doc.is_none() {
                    first_doc = Some(clean.to_string());
                }
                let segs = op.address_segments();
                if segs.len() >= 2 && segs[0] == "el" {
                    let sid = segs[1].clone();
                    if !ids.contains(&sid) {
                        ids.push(sid);
                    }
                }
            }
            StateOp::PcReplace { path, .. } | StateOp::PcRemove { path } => {
                if first_doc.is_none() {
                    first_doc = Some(
                        path.trim_start_matches('/')
                            .trim_start_matches("pc/")
                            .to_string(),
                    );
                }
            }
            StateOp::Design { .. }
            | StateOp::WorkspaceText { .. }
            | StateOp::WorkspaceBlob { .. }
            | StateOp::WorkspaceRemove { .. } => {}
        }
    }
    (first_doc, ids)
}

pub(crate) fn durable_event_topic(event_type: &str) -> Option<FeedTopic> {
    match event_type {
        "reconcile_committed"
        | "reconcile_reverted"
        | "deferred_batch_rejected"
        | "pc_updated"
        | "pc_stream_chunk"
        | "pc_streaming_overlay"
        | "shotgun_started"
        | "shotgun_plan"
        | "shotgun_worker_started"
        | "shotgun_slice_ready"
        | "shotgun_worker_done"
        | "shotgun_worker_cancelled"
        | "shotgun_worker_failed"
        | "shotgun_completed"
        | "shotgun_slice_streaming"
        | "agent_frame_started"
        | "agent_frame_settled"
        | "undo"
        | "redo"
        | "epoch_bumped"
        | "command_applied"
        | "doodle_stroke_upserted"
        | "doodle_stroke_erased"
        | "doodle_cleared"
        | "session_opened"
        | "session_restored" => Some(FeedTopic::Docs),
        "room_thread_created"
        | "room_thread_updated"
        | "room_message_appended"
        | "room_entry_updated"
        | "room_read_updated"
        | "room_thread_cancel_requested"
        | "room_anchors_updated"
        | "lease_acquired"
        | "lease_released" => Some(FeedTopic::Threads),
        "participant_joined"
        | "participant_resumed"
        | "participant_suspended"
        | "participant_left"
        | "presence_changed" => Some(FeedTopic::Presence),
        "staging_updated"
        | "variation_proposed"
        | "variation_previewed"
        | "variation_applied"
        | "variation_dismissed" => Some(FeedTopic::Staging),
        _ => None,
    }
}

fn compute_durable_replay(
    log: &std::collections::VecDeque<SessionEvent>,
    last_seq: u64,
    durable_seq: u64,
    subscribed_topics: &HashSet<FeedTopic>,
) -> (Vec<Value>, bool) {
    if last_seq >= durable_seq {
        return (Vec::new(), false);
    }
    if let Some(first) = log.front() {
        // If any event strictly after `last_seq` was already evicted from the ring buffer,
        // force a full snapshot resync instead of silently skipping durable mutations.
        if last_seq.saturating_add(1) < first.seq {
            return (Vec::new(), true);
        }
    }
    let mut missed = Vec::new();
    for ev in log {
        if ev.seq <= last_seq {
            continue;
        }
        if let Some(topic) = durable_event_topic(&ev.event_type) {
            if !subscribed_topics.contains(&topic) {
                continue;
            }
            missed.push(json!({
                "type": "feed",
                "lane": "durable",
                "topic": topic,
                "seq": ev.seq,
                "eventType": ev.event_type,
                "rev": ev.rev,
                "payload": ev.payload,
            }));
        }
    }
    (missed, false)
}

pub(in crate::sessions) fn record_studio_pc_hashes(
    s: &mut Session,
    hashes: Vec<(String, String)>,
    removed: &[String],
) {
    for clean in removed {
        s.recent_studio_pc_hashes.remove(clean);
    }
    for (clean, h) in hashes {
        let hist = s.recent_studio_pc_hashes.entry(clean).or_default();
        if hist.back() != Some(&h) {
            hist.push_back(h);
            while hist.len() > 16 {
                hist.pop_front();
            }
        }
    }
}

impl SessionStore {
    /// Verify that `channel_id` is still the active transport socket for `session_id` (`P0-01`).
    pub fn channel_is_active_for_session(
        &self,
        workspace_id: &str,
        session_id: &str,
        channel_id: &str,
    ) -> bool {
        let Some(s) = self.try_read_session(workspace_id) else {
            return false;
        };
        let active = s.roster.read().is_channel_active(session_id, channel_id);
        active
    }

    /// Perform the `Hello → Welcome` handshake on a workspace channel (Blueprint §4.1).
    pub fn join_channel(
        &self,
        workspace_id: &str,
        principal: Principal,
        hello: &HelloRequest,
    ) -> Result<WelcomeResponse, String> {
        let (welcome, _) = self.join_channel_inner(workspace_id, principal, hello, false)?;
        Ok(welcome)
    }

    /// M31 (`P2-04`): Atomic channel admission + capture bridge registration under the SAME
    /// `write_session` lock so two concurrent resumptions are strictly serialized and an earlier
    /// join can NEVER overwrite a newer channel's capture sender!
    pub fn join_channel_with_capture(
        &self,
        workspace_id: &str,
        principal: Principal,
        hello: &HelloRequest,
    ) -> Result<
        (
            WelcomeResponse,
            Option<tokio::sync::mpsc::UnboundedReceiver<crate::observe::OutboundCaptureRequest>>,
        ),
        String,
    > {
        self.join_channel_inner(
            workspace_id,
            principal,
            hello,
            hello.profile.features.can_render_capture,
        )
    }

    fn join_channel_inner(
        &self,
        workspace_id: &str,
        principal: Principal,
        hello: &HelloRequest,
        attach_capture: bool,
    ) -> Result<
        (
            WelcomeResponse,
            Option<tokio::sync::mpsc::UnboundedReceiver<crate::observe::OutboundCaptureRequest>>,
        ),
        String,
    > {
        if hello.protocol_version != CHANNEL_PROTOCOL_VERSION {
            return Err(format!(
                "Unsupported protocolVersion {} (server supports {}).",
                hello.protocol_version, CHANNEL_PROTOCOL_VERSION
            ));
        }
        let now_ms = now_epoch_ms();
        let (welcome, cap_rx, evicted_leases, rev, joined_session) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;
            let evicted = s.roster.get_mut().prune_expired(now_ms);
            let mut revoked_leases = Vec::new();
            for ev in &evicted {
                revoked_leases.extend(s.reconciler.release_leases_for_session(&ev.session_id));
            }
            let joined = s.roster.get_mut().join_or_resume(principal, hello, now_ms);
            if joined.downgraded {
                revoked_leases.extend(
                    s.reconciler
                        .release_leases_for_session(&joined.session.session_id),
                );
            }
            let cap_rx = if attach_capture {
                Some(self.live_bridge().attach_client_for_channel(
                    workspace_id,
                    &joined.session.session_id,
                    &joined.channel_id,
                ))
            } else {
                None
            };
            let files: Vec<String> = s
                .workspace
                .text_map_under("pc/")
                .keys()
                .map(|k| format!("pc/{k}"))
                .collect();
            let (durable_seq, missed_events, resync_required) =
                s.outbox.with_durable_log(|durable_log, durable_seq| {
                    let subscribed_set: HashSet<FeedTopic> = if hello.topics.is_empty() {
                        [FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence]
                            .into_iter()
                            .collect()
                    } else {
                        hello.topics.iter().copied().collect()
                    };
                    let client_epoch = hello
                        .cursors
                        .get("epoch")
                        .and_then(|v| v.parse::<u64>().ok());
                    let client_seq = hello
                        .cursors
                        .get("durable")
                        .and_then(|v| v.parse::<u64>().ok());
                    let (missed_events, resync_required) = if let Some(ce) = client_epoch {
                        if ce != s.epoch {
                            (Vec::new(), true)
                        } else if let Some(last_seq) = client_seq {
                            compute_durable_replay(
                                durable_log,
                                last_seq,
                                durable_seq,
                                &subscribed_set,
                            )
                        } else {
                            (Vec::new(), false)
                        }
                    } else if let Some(last_seq) = client_seq {
                        compute_durable_replay(
                            durable_log,
                            last_seq,
                            durable_seq,
                            &subscribed_set,
                        )
                    } else {
                        (Vec::new(), false)
                    };
                    (durable_seq, missed_events, resync_required)
                });
            let welcome = WelcomeResponse {
                protocol_version: CHANNEL_PROTOCOL_VERSION,
                principal: joined.session.principal.clone(),
                session_id: joined.session.session_id.clone(),
                resume_token: joined.resume_token.clone(),
                channel_id: joined.channel_id.clone(),
                name: joined.session.name.clone(),
                color: joined.session.color.clone(),
                avatar_hash: joined.session.avatar_hash.clone(),
                resumed: joined.resumed,
                workspace: WorkspaceManifestSummary {
                    id: workspace_id.to_string(),
                    epoch: s.epoch,
                    rev: s.rev,
                    files,
                },
                roster: s.roster.read().list(),
                features: SurfaceFeatures::dotwork_studio(),
                doodle_strokes: s.doodle.list(None),
                durable_seq,
                missed_events,
                resync_required,
            };
            (welcome, cap_rx, revoked_leases, s.rev, joined)
        };
        let event_name = if joined_session.resumed {
            "participant_resumed"
        } else {
            "participant_joined"
        };
        self.emit(
            workspace_id,
            event_name,
            rev,
            json!({
                "session": joined_session.session,
                "roster": welcome.roster,
            }),
        );
        for lease in evicted_leases {
            self.emit(
                workspace_id,
                "lease_released",
                rev,
                json!({ "leaseId": lease.id, "path": lease.path.display(), "reason": "session_evicted" }),
            );
        }
        Ok((welcome, cap_rx))
    }

    /// Suspend a disconnected channel's session into the 15s grace window (`Connected → Suspended`).
    pub fn suspend_channel(
        &self,
        workspace_id: &str,
        channel_id: &str,
        grace_ms: Option<u64>,
    ) -> Result<Option<ParticipantSession>, String> {
        let now_ms = now_epoch_ms();
        let grace = grace_ms.unwrap_or(DEFAULT_SUSPEND_GRACE_MS);
        let (rev, suspended, roster) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let mut roster = s.roster.write();
            let susp = roster.suspend_channel(channel_id, grace, now_ms);
            (s.rev, susp, roster.list())
        };
        if let Some(ref sess) = suspended {
            self.emit(
                workspace_id,
                "participant_suspended",
                rev,
                json!({ "session": sess, "roster": roster }),
            );
        }
        Ok(suspended)
    }

    /// M30 (`P1-06`): Channel-incarnation-gated eviction for graceful `"bye"` teardown so a
    /// superseded transport closing AFTER a lossless resume can NEVER evict the resumed session
    /// or release its active leases (check + eviction + lease release run atomically under ONE
    /// workspace write guard!).
    pub fn evict_channel_session_if_active(
        &self,
        workspace_id: &str,
        session_id: &str,
        channel_id: &str,
    ) -> Result<Option<(ParticipantSession, Vec<FieldLease>)>, String> {
        let (rev, out, roster, pending_deferred) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;
            let is_active = s.roster.read().is_channel_active(session_id, channel_id);
            if !is_active {
                return Ok(None);
            }
            let evicted = s.roster.get_mut().evict_session(session_id);
            let released = s.reconciler.release_leases_for_session(session_id);
            let pending_deferred = s.reconciler.take_pending_deferred(now_epoch_ms());
            let roster = s.roster.read().list();
            (s.rev, evicted.map(|e| (e, released)), roster, pending_deferred)
        };
        if let Some((ref sess, ref leases)) = out {
            self.emit(
                workspace_id,
                "participant_left",
                rev,
                json!({ "sessionId": sess.session_id, "roster": roster }),
            );
            for lease in leases {
                self.emit(
                    workspace_id,
                    "lease_released",
                    rev,
                    json!({ "leaseId": lease.id, "path": lease.path.display(), "reason": "session_evicted" }),
                );
            }
        }
        if !pending_deferred.is_empty() {
            let _ = self.replay_deferred_batches(workspace_id, pending_deferred);
        }
        Ok(out)
    }

    /// Explicitly evict a session (on `Bye` or grace expiry), immediately releasing all leases.
    pub fn evict_channel_session(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> Result<Option<(ParticipantSession, Vec<FieldLease>)>, String> {
        let (rev, out, roster, pending_deferred) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;
            let evicted = s.roster.get_mut().evict_session(session_id);
            let released = s.reconciler.release_leases_for_session(session_id);
            let pending_deferred = s.reconciler.take_pending_deferred(now_epoch_ms());
            let roster = s.roster.read().list();
            (s.rev, evicted.map(|e| (e, released)), roster, pending_deferred)
        };
        if let Some((ref sess, ref leases)) = out {
            self.emit(
                workspace_id,
                "participant_left",
                rev,
                json!({ "sessionId": sess.session_id, "roster": roster }),
            );
            for lease in leases {
                self.emit(
                    workspace_id,
                    "lease_released",
                    rev,
                    json!({ "leaseId": lease.id, "path": lease.path.display(), "reason": "session_evicted" }),
                );
            }
        }
        if !pending_deferred.is_empty() {
            let _ = self.replay_deferred_batches(workspace_id, pending_deferred);
        }
        Ok(out)
    }

    /// Prune expired suspended / stateless sessions at `now_ms`, releasing all their leases.
    pub fn prune_expired_channel_sessions(
        &self,
        workspace_id: &str,
        now_ms_override: Option<u64>,
    ) -> Result<Vec<(ParticipantSession, Vec<FieldLease>)>, String> {
        let now_ms = now_ms_override.unwrap_or_else(now_epoch_ms);
        let (rev, evicted_pairs, roster, pending_deferred) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;
            let evicted = s.roster.get_mut().prune_expired(now_ms);
            let mut pairs = Vec::with_capacity(evicted.len());
            for sess in evicted {
                let leases = s.reconciler.release_leases_for_session(&sess.session_id);
                pairs.push((sess, leases));
            }
            let pending_deferred = s.reconciler.take_pending_deferred(now_ms);
            let roster = s.roster.read().list();
            (s.rev, pairs, roster, pending_deferred)
        };
        for (sess, leases) in &evicted_pairs {
            self.emit(
                workspace_id,
                "participant_left",
                rev,
                json!({ "sessionId": sess.session_id, "roster": roster }),
            );
            for lease in leases {
                self.emit(
                    workspace_id,
                    "lease_released",
                    rev,
                    json!({ "leaseId": lease.id, "path": lease.path.display(), "reason": "session_expired" }),
                );
            }
        }
        if !pending_deferred.is_empty() {
            let _ = self.replay_deferred_batches(workspace_id, pending_deferred);
        }
        Ok(evicted_pairs)
    }

    /// Bulk-revoke every delegated session acting `onBehalfOf` `principal_id`.
    pub fn revoke_delegated_sessions(
        &self,
        workspace_id: &str,
        on_behalf_of_principal_id: &str,
    ) -> Result<Vec<ParticipantSession>, String> {
        let (rev, revoked, released_leases, roster, pending_deferred) = {
            let mut guard = self.write_session(workspace_id)?;
            let s = &mut *guard;
            let revoked = s.roster.get_mut().revoke_delegated_for(on_behalf_of_principal_id);
            let mut leases = Vec::new();
            for r in &revoked {
                leases.extend(s.reconciler.release_leases_for_session(&r.session_id));
            }
            let pending_deferred = s.reconciler.take_pending_deferred(now_epoch_ms());
            let roster = s.roster.read().list();
            (s.rev, revoked, leases, roster, pending_deferred)
        };
        for r in &revoked {
            self.emit(
                workspace_id,
                "participant_left",
                rev,
                json!({ "sessionId": r.session_id, "reason": "delegation_revoked", "roster": roster }),
            );
        }
        for lease in released_leases {
            self.emit(
                workspace_id,
                "lease_released",
                rev,
                json!({ "leaseId": lease.id, "path": lease.path.display(), "reason": "delegation_revoked" }),
            );
        }
        if !pending_deferred.is_empty() {
            let _ = self.replay_deferred_batches(workspace_id, pending_deferred);
        }
        Ok(revoked)
    }

    pub fn list_channel_roster(&self, workspace_id: &str) -> Result<Vec<ParticipantSession>, String> {
        let guard = self.read_session(workspace_id)?;
        let s = &*guard;
        let roster = s.roster.read().list();
        Ok(roster)
    }

    pub fn workspace_epoch_rev(&self, workspace_id: &str) -> Result<(u64, u64), String> {
        let guard = self.read_session(workspace_id)?;
        let s = &*guard;
        Ok((s.epoch, s.rev))
    }

    /// Ensure an MCP client session (`Mcp-Session-Id`) is registered as a delegated
    /// `ParticipantSession` on `workspace_id`, defaulting to `PersonalAgent` acting
    /// `onBehalfOf: p:local-owner` when standalone.
    pub fn ensure_mcp_channel_session(
        &self,
        workspace_id: &str,
        mcp_session_id: &str,
        client_name: &str,
        policy: ChannelPolicy,
    ) -> Result<String, String> {
        self.ensure_mcp_channel_session_for(
            workspace_id,
            mcp_session_id,
            client_name,
            policy,
            collab_guard::PrincipalKind::PersonalAgent,
            Some("p:local-owner"),
        )
    }

    /// Ensure an MCP client session (`Mcp-Session-Id`) is registered as a `ParticipantSession`
    /// honoring verified `PrincipalKind` (`PersonalAgent` with `on_behalf_of` vs room-owned
    /// `ServiceAgent` with `on_behalf_of: None`) so requester-scoped steering (`Rule A` / `Rule B`)
    /// targets strictly the asking human's window instead of hardcoding `p:local-owner`.
    pub fn ensure_mcp_channel_session_for(
        &self,
        workspace_id: &str,
        mcp_session_id: &str,
        client_name: &str,
        policy: ChannelPolicy,
        principal_kind: collab_guard::PrincipalKind,
        on_behalf_of: Option<&str>,
    ) -> Result<String, String> {
        self.ensure_mcp_channel_session_with_window(
            workspace_id,
            mcp_session_id,
            client_name,
            policy,
            principal_kind,
            on_behalf_of,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ensure_mcp_channel_session_with_window(
        &self,
        workspace_id: &str,
        mcp_session_id: &str,
        client_name: &str,
        policy: ChannelPolicy,
        principal_kind: collab_guard::PrincipalKind,
        on_behalf_of: Option<&str>,
        window_id: Option<&str>,
    ) -> Result<String, String> {
        let clean_window_id = window_id.and_then(crate::channel::sanitize_window_id);
        let obo_key = on_behalf_of
            .map(crate::channel_routes::dotwork_principal_id)
            .unwrap_or_default();
        let scoped_mcp_id = if obo_key.is_empty() {
            mcp_session_id.to_string()
        } else {
            format!("{mcp_session_id}@{obo_key}")
        };
        let key = (workspace_id.to_string(), scoped_mcp_id.clone());
        if let Some(existing) = self
            .mcp_channel_sessions
            .lock()
            .get(&key)
            .cloned()
        {
            let alive = {
                if let Some(s) = self.try_read_session(workspace_id) {
                    let mut roster = s.roster.write();
                    if roster.session_by_id(&existing).is_some() {
                        roster.touch(&existing, now_epoch_ms());
                        if let Some(ref wid) = clean_window_id {
                            roster.set_session_window(&existing, Some(wid), true);
                        }
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            if alive {
                return Ok(existing);
            }
        }
        let principal = match principal_kind {
            collab_guard::PrincipalKind::ServiceAgent => Principal {
                id: format!("mcp:{scoped_mcp_id}"),
                policy,
                on_behalf_of: None,
                badge: crate::channel::PrincipalBadge::Delegated,
            },
            collab_guard::PrincipalKind::PersonalAgent | collab_guard::PrincipalKind::Human => {
                let owner = if obo_key.is_empty() {
                    "p:local-owner".to_string()
                } else {
                    obo_key
                };
                Principal::delegated(format!("mcp:{scoped_mcp_id}"), owner, policy)
            }
        };
        let welcome = self.join_channel(
            workspace_id,
            principal,
            &HelloRequest {
                protocol_version: CHANNEL_PROTOCOL_VERSION,
                workspace_id: workspace_id.to_string(),
                resume_token: None,
                profile: crate::channel::HelloProfile {
                    name: if client_name.trim().is_empty() {
                        "MCP Client".to_string()
                    } else {
                        client_name.to_string()
                    },
                    avatar_hash: None,
                    capabilities: vec!["headless".to_string()],
                    features: crate::channel::ParticipantFeatures {
                        can_edit: true,
                        can_stream_steps: true,
                        can_handle_cancel: true,
                        ..Default::default()
                    },
                    window_bound: clean_window_id.is_some(),
                    window_id: clean_window_id,
                    ..Default::default()
                },
                topics: vec![FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence],
                cursors: BTreeMap::new(),
                stateless: true,
            },
        )?;
        self.mcp_channel_sessions
            .lock()
            .insert(key, welcome.session_id.clone());
        Ok(welcome.session_id)
    }
}
