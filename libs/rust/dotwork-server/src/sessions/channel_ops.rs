//! Participant-neutral Workspace Hub operations (`WorkspaceChannel` handshake, resumable sessions,
//! binary `Committed | Rejected` multi-file transactions, `txGroupId` group undo/redo, implicit
//! presence, server-minted revisions, loop-breaker room posts, and the `p:filesystem` Disk Participant).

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

fn collect_doc_source_ids(doc: &paperclip::Document) -> HashSet<String> {
    fn walk_el(el: &paperclip::ElementNode, out: &mut HashSet<String>) {
        if !el.id.is_empty() {
            out.insert(el.id.clone());
        }
        if let Some(ref name) = el.name {
            if !name.is_empty() {
                out.insert(name.clone());
            }
        }
        for child in &el.children {
            match child {
                paperclip::ChildNode::Element(c) => walk_el(c, out),
                paperclip::ChildNode::Text { id, name, .. } => {
                    if !id.is_empty() {
                        out.insert(id.clone());
                    }
                    if let Some(n) = name {
                        if !n.is_empty() {
                            out.insert(n.clone());
                        }
                    }
                }
                paperclip::ChildNode::Slot { id, children, .. }
                | paperclip::ChildNode::Insert { id, children, .. } => {
                    if !id.is_empty() {
                        out.insert(id.clone());
                    }
                    for c in children {
                        if let paperclip::ChildNode::Element(e) = c {
                            walk_el(e, out);
                        }
                    }
                }
            }
        }
    }
    let mut ids = HashSet::new();
    for comp in &doc.components {
        if !comp.id.is_empty() {
            ids.insert(comp.id.clone());
        }
        if let Some(ref root) = comp.render {
            walk_el(root, &mut ids);
        }
    }
    ids
}

/// Detect and deterministically reassign duplicate element names/IDs within a parsed `.pc` document,
/// returning an `idRemap` table (`old -> new`) for reassigned duplicates (Blueprint §6 & L7).
fn dedupe_element_names(doc: &mut paperclip::Document) -> BTreeMap<String, String> {
    fn walk_el(
        el: &mut paperclip::ElementNode,
        seen_names: &mut HashSet<String>,
        remap: &mut BTreeMap<String, String>,
    ) {
        if let Some(ref name) = el.name {
            if !name.is_empty() && !seen_names.insert(name.clone()) {
                let mut n = 2usize;
                loop {
                    let cand = format!("{name}_{n}");
                    if seen_names.insert(cand.clone()) {
                        remap.insert(format!("{name}#dup{n}"), cand.clone());
                        el.name = Some(cand);
                        break;
                    }
                    n += 1;
                }
            }
        }
        for child in &mut el.children {
            if let paperclip::ChildNode::Element(c) = child {
                walk_el(c, seen_names, remap);
            }
        }
    }

    let mut seen_names = HashSet::new();
    let mut remap = BTreeMap::new();
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            walk_el(root, &mut seen_names, &mut remap);
        }
    }
    remap
}

/// Lower simple external token/style edits between two parsed `.pc` documents into fine-grained
/// `MutationOp`s so concurrent disjoint edits survive cleanly (Blueprint §6 & PT-03).
/// Returns `None` when structural changes exceed fine-grained lowering (indicating a gross rewrite).
fn lower_ast_diff_to_ops(
    rel_file: &str,
    old_doc: &paperclip::Document,
    new_doc: &paperclip::Document,
) -> Option<Vec<StateOp>> {
    // Component set must match by name for fine-grained lowering; otherwise treat as structural/gross.
    let old_comp_names: Vec<&str> = old_doc.components.iter().map(|c| c.name.as_str()).collect();
    let new_comp_names: Vec<&str> = new_doc.components.iter().map(|c| c.name.as_str()).collect();
    if old_comp_names != new_comp_names {
        return None;
    }

    let mut ops = Vec::new();
    // 1. Token changes
    let old_tokens: BTreeMap<&str, &paperclip::Expr> = old_doc
        .tokens
        .iter()
        .map(|t| (t.name.as_str(), &t.value))
        .collect();
    for nt in &new_doc.tokens {
        if old_tokens.get(nt.name.as_str()) != Some(&&nt.value) {
            ops.push(StateOp::Pc {
                path: rel_file.to_string(),
                op: paperclip::MutationOp::SetToken {
                    name: nt.name.clone(),
                    value: nt.value.clone(),
                },
            });
        }
    }

    // 2. Root/named element style declaration changes per component
    fn diff_element(
        rel_file: &str,
        old_el: &paperclip::ElementNode,
        new_el: &paperclip::ElementNode,
        ops: &mut Vec<StateOp>,
    ) -> bool {
        if old_el.tag != new_el.tag || old_el.children.len() != new_el.children.len() {
            return false;
        }
        let target_id = if !old_el.id.is_empty() {
            old_el.id.clone()
        } else if let Some(ref name) = old_el.name {
            name.clone()
        } else {
            return old_el == new_el;
        };
        // Compare base style block declarations
        if old_el.styles != new_el.styles {
            if old_el.styles.len() != new_el.styles.len() {
                return false;
            }
            for (os, ns) in old_el.styles.iter().zip(new_el.styles.iter()) {
                if os.variant_combos != ns.variant_combos
                    || os.extends != ns.extends
                    || os.variant_combos.len() > 1
                {
                    return false;
                }
                let combo = ns.variant_combos.first().cloned().unwrap_or_default();
                let old_decls: BTreeMap<&str, &paperclip::Expr> = os
                    .declarations
                    .iter()
                    .map(|d| (d.name.as_str(), &d.value))
                    .collect();
                let new_decls: BTreeMap<&str, &paperclip::Expr> = ns
                    .declarations
                    .iter()
                    .map(|d| (d.name.as_str(), &d.value))
                    .collect();
                for (k, v) in &new_decls {
                    if old_decls.get(k) != Some(v) {
                        ops.push(StateOp::Pc {
                            path: rel_file.to_string(),
                            op: paperclip::MutationOp::SetElementStyleDecl {
                                element_id: target_id.clone(),
                                variant_combo: combo.clone(),
                                property: (*k).to_string(),
                                value: (*v).clone(),
                            },
                        });
                    }
                }
                for k in old_decls.keys() {
                    if !new_decls.contains_key(k) {
                        ops.push(StateOp::Pc {
                            path: rel_file.to_string(),
                            op: paperclip::MutationOp::RemoveElementStyleDecl {
                                element_id: target_id.clone(),
                                variant_combo: combo.clone(),
                                property: (*k).to_string(),
                            },
                        });
                    }
                }
            }
        }
        if old_el.args != new_el.args {
            return false;
        }
        for (oc, nc) in old_el.children.iter().zip(new_el.children.iter()) {
            match (oc, nc) {
                (paperclip::ChildNode::Element(oe), paperclip::ChildNode::Element(ne)) => {
                    if !diff_element(rel_file, oe, ne, ops) {
                        return false;
                    }
                }
                (a, b) if a == b => {}
                _ => return false,
            }
        }
        true
    }

    for (oc, nc) in old_doc.components.iter().zip(new_doc.components.iter()) {
        match (&oc.render, &nc.render) {
            (Some(or), Some(nr)) => {
                if !diff_element(rel_file, or, nr, &mut ops) {
                    return None;
                }
            }
            (None, None) => {}
            _ => return None,
        }
    }

    if ops.is_empty() {
        None
    } else {
        Some(ops)
    }
}

/// Compute transitive importing `.pc` files affected when `changed_files` are mutated (PT-09).
fn compute_affected_pc_files(s: &Session, changed_files: &[String]) -> Vec<String> {
    let changed_set: BTreeSet<String> = changed_files
        .iter()
        .map(|f| {
            paperclip::semantic::normalize_path(f.trim_start_matches('/').trim_start_matches("pc/"))
        })
        .collect();
    let mut affected = changed_set.clone();
    let pc_files = s.workspace.text_map_under("pc/");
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
            StateOp::Design { .. } => {}
        }
    }
    (first_doc, ids)
}

fn durable_event_topic(event_type: &str) -> Option<FeedTopic> {
    match event_type {
        "reconcile_committed"
        | "reconcile_reverted"
        | "pc_updated"
        | "pc_stream_chunk"
        | "undo"
        | "redo"
        | "epoch_bumped"
        | "command_applied"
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

fn record_studio_pc_hashes(s: &mut Session, hashes: Vec<(String, String)>, removed: &[String]) {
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
    /// Perform the `Hello → Welcome` handshake on a workspace channel (Blueprint §4.1).
    pub fn join_channel(
        &self,
        workspace_id: &str,
        principal: Principal,
        hello: &HelloRequest,
    ) -> Result<WelcomeResponse, String> {
        if hello.protocol_version != CHANNEL_PROTOCOL_VERSION {
            return Err(format!(
                "Unsupported protocolVersion {} (server supports {}).",
                hello.protocol_version, CHANNEL_PROTOCOL_VERSION
            ));
        }
        let now_ms = now_epoch_ms();
        let (welcome, evicted_leases, rev, joined_session) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let evicted = s.roster.prune_expired(now_ms);
            let mut revoked_leases = Vec::new();
            for ev in &evicted {
                revoked_leases.extend(s.reconciler.release_leases_for_session(&ev.session_id));
            }
            let joined = s.roster.join_or_resume(principal, hello, now_ms);
            let files: Vec<String> = s
                .workspace
                .text_map_under("pc/")
                .keys()
                .map(|k| format!("pc/{k}"))
                .collect();
            let durable_seq = s.durable_log.back().map(|e| e.seq).unwrap_or(0);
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
                    compute_durable_replay(&s.durable_log, last_seq, durable_seq, &subscribed_set)
                } else {
                    (Vec::new(), false)
                }
            } else if let Some(last_seq) = client_seq {
                compute_durable_replay(&s.durable_log, last_seq, durable_seq, &subscribed_set)
            } else {
                (Vec::new(), false)
            };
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
                roster: s.roster.list(),
                features: SurfaceFeatures::dotwork_studio(),
                durable_seq,
                missed_events,
                resync_required,
            };
            (welcome, revoked_leases, s.rev, joined)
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
        Ok(welcome)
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
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let susp = s.roster.suspend_channel(channel_id, grace, now_ms);
            (s.rev, susp, s.roster.list())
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

    /// Explicitly evict a session (on `Bye` or grace expiry), immediately releasing all leases.
    pub fn evict_channel_session(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> Result<Option<(ParticipantSession, Vec<FieldLease>)>, String> {
        let (rev, out, roster) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let evicted = s.roster.evict_session(session_id);
            let released = s.reconciler.release_leases_for_session(session_id);
            let roster = s.roster.list();
            (s.rev, evicted.map(|e| (e, released)), roster)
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
        Ok(out)
    }

    /// Prune expired suspended / stateless sessions at `now_ms`, releasing all their leases.
    pub fn prune_expired_channel_sessions(
        &self,
        workspace_id: &str,
        now_ms_override: Option<u64>,
    ) -> Result<Vec<(ParticipantSession, Vec<FieldLease>)>, String> {
        let now_ms = now_ms_override.unwrap_or_else(now_epoch_ms);
        let (rev, evicted_pairs, roster) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let evicted = s.roster.prune_expired(now_ms);
            let mut pairs = Vec::with_capacity(evicted.len());
            for sess in evicted {
                let leases = s.reconciler.release_leases_for_session(&sess.session_id);
                pairs.push((sess, leases));
            }
            (s.rev, pairs, s.roster.list())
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
        Ok(evicted_pairs)
    }

    /// Bulk-revoke every delegated session acting `onBehalfOf` `principal_id`.
    pub fn revoke_delegated_sessions(
        &self,
        workspace_id: &str,
        on_behalf_of_principal_id: &str,
    ) -> Result<Vec<ParticipantSession>, String> {
        let (rev, revoked, released_leases, roster) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let revoked = s.roster.revoke_delegated_for(on_behalf_of_principal_id);
            let mut leases = Vec::new();
            for r in &revoked {
                leases.extend(s.reconciler.release_leases_for_session(&r.session_id));
            }
            (s.rev, revoked, leases, s.roster.list())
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
        Ok(revoked)
    }

    pub fn list_channel_roster(&self, workspace_id: &str) -> Result<Vec<ParticipantSession>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(workspace_id)
            .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
        Ok(s.roster.list())
    }

    pub fn workspace_epoch_rev(&self, workspace_id: &str) -> Result<(u64, u64), String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(workspace_id)
            .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
        Ok((s.epoch, s.rev))
    }

    /// Publish a Volatile Lane presence frame (`(epoch, baseRev)` latest-wins, zero `rev` bump).
    pub fn publish_volatile_presence(
        &self,
        workspace_id: &str,
        session_id: &str,
        frame: VolatilePresenceFrame,
    ) -> Result<VolatilePresenceFrame, String> {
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
        self.rate_limiter
            .lock()
            .expect("rate_limiter lock")
            .check_and_record(&principal_id, RateBucketKind::VolatilePresence, now_ms)?;

        let (rev, stored, scoped_thread_id) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let current_epoch = s.epoch;
            let stored = s
                .roster
                .update_volatile_presence(session_id, frame, current_epoch, now_ms)?;
            let tid = match stored.activity.scope.as_ref() {
                Some(ActivityScope::Thread { thread_id }) => Some(thread_id.clone()),
                _ => None,
            };
            (s.rev, stored, tid)
        };
        // Strictly isolated Volatile Lane: never enters `durable_log` or durable broadcast ring.
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        if let Some(tid) = scoped_thread_id {
            self.emit_volatile(
                workspace_id,
                "room_thread_updated",
                rev,
                json!({ "threadId": tid, "reason": "presence_activity" }),
            );
        }
        Ok(stored)
    }

    /// Set or refresh a server-TTL typing indicator on any `thread_id` (`"main"`, `"pin-..."`, or DM/topic thread).
    /// Returns `(updated_frame, effective_ttl_ms)`.
    pub fn set_channel_typing(
        &self,
        workspace_id: &str,
        session_id: &str,
        thread_id: &str,
        ttl_ms: Option<u64>,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let now_ms = now_epoch_ms();
        let tid = if thread_id.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread_id.trim()
        };
        let (rev, stored, effective_ttl) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let (stored, effective_ttl) =
                s.roster
                    .set_typing(session_id, tid, ttl_ms, epoch, rev, now_ms)?;
            (rev, stored, effective_ttl)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok((stored, effective_ttl))
    }

    /// Set or clear an ephemeral Figma-style `/` cursor chat pill with server-side TTL.
    pub fn set_channel_cursor_chat(
        &self,
        workspace_id: &str,
        session_id: &str,
        text: &str,
        ttl_ms: Option<u64>,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let now_ms = now_epoch_ms();
        let (rev, stored, effective_ttl) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let (stored, effective_ttl) =
                s.roster
                    .set_cursor_chat(session_id, text, ttl_ms, epoch, rev, now_ms)?;
            (rev, stored, effective_ttl)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok((stored, effective_ttl))
    }

    /// Drop an ephemeral canvas spotlight/ping ripple at `(x, y)` with server-side TTL.
    #[allow(clippy::too_many_arguments)]
    pub fn set_channel_spotlight(
        &self,
        workspace_id: &str,
        session_id: &str,
        x: f64,
        y: f64,
        document: Option<String>,
        label: Option<String>,
        ttl_ms: Option<u64>,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let now_ms = now_epoch_ms();
        let (rev, stored, effective_ttl) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let (stored, effective_ttl) = s.roster.set_spotlight(
                session_id, x, y, document, label, ttl_ms, epoch, rev, now_ms,
            )?;
            (rev, stored, effective_ttl)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok((stored, effective_ttl))
    }

    /// Set or clear who `session_id` is currently following.
    pub fn set_channel_following(
        &self,
        workspace_id: &str,
        session_id: &str,
        target_session_id: Option<String>,
    ) -> Result<VolatilePresenceFrame, String> {
        let now_ms = now_epoch_ms();
        let (rev, stored) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let stored =
                s.roster
                    .set_following(session_id, target_session_id, epoch, rev, now_ms)?;
            (rev, stored)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok(stored)
    }

    /// Sweep expired server-TTL volatile signals (`typing`, `cursor_chat`, `spotlight`, `activity`)
    /// and broadcast updated frames so indicators disappear automatically with zero stale ghosts.
    pub fn prune_expired_volatile_signals(
        &self,
        workspace_id: &str,
        now_ms_override: Option<u64>,
    ) -> Result<usize, String> {
        let now_ms = now_ms_override.unwrap_or_else(now_epoch_ms);
        let (rev, changed) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let changed = s.roster.prune_expired_volatile_signals(now_ms);
            (s.rev, changed)
        };
        let count = changed.len();
        for frame in changed {
            self.emit_volatile(
                workspace_id,
                "presence_volatile",
                rev,
                json!({ "frame": frame }),
            );
        }
        Ok(count)
    }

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
            let guard = self.sessions.read().expect("session lock");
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
            .expect("rate_limiter lock")
            .check_and_record(&sess_snapshot.principal.id, RateBucketKind::DocMutate, now_ms)?;

        let (doc_hint, source_ids_hint) = extract_source_ids_from_ops(&ops);

        let (
            outcome,
            implicit_frame,
            minted_entries,
            reactor_events,
        ) = {
            let mut guard = self.sessions.write().expect("session lock");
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

            match s.reconciler.prepare_batch_for_session(
                &actor,
                Some(session_id),
                label,
                base_rev,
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
                        }
                    }

                    inverse_stack.reverse();
                    let mut doc_ops = Vec::new();
                    let mut changed_files = Vec::new();
                    let mut changed_full_paths = Vec::new();
                    let mut committed_pc_hashes: Vec<(String, String)> = Vec::new();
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

                    // Record SHA-256 hash frontier so disk watcher suppresses self-echoes.
                    record_studio_pc_hashes(s, committed_pc_hashes, &staged_pc_removed);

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
            let guard = self.sessions.read().expect("session lock");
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
            let guard = self.sessions.read().expect("session lock");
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
            let guard = self.sessions.read().expect("session lock");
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
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;

            match s.reconciler.prepare_batch_for_session(
                &actor,
                Some(session_id),
                label,
                base_rev,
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
                        }
                    }

                    inverse_stack.reverse();
                    let mut doc_ops = Vec::new();
                    let mut changed_files = Vec::new();
                    let mut changed_full_paths = Vec::new();
                    let mut committed_pc_hashes: Vec<(String, String)> = Vec::new();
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

                    record_studio_pc_hashes(s, committed_pc_hashes, &staged_pc_removed);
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

    /// `p:filesystem` Disk Participant ingestion (Blueprint §6 & Litmus L7):
    /// 1. Parses incoming `.pc` file, detects & deterministically reassigns duplicate IDs (`idRemap`).
    /// 2. Attempts AST tree-diff lowering into fine-grained `MutationOp`s (preserving disjoint edits!).
    /// 3. On gross external rewrites (`force_epoch_bump` or structural/branch switch), bumps workspace
    ///    `epoch`, revokes active leases, invalidates prior-epoch undo stacks, and re-resolves/orphans
    ///    comment anchors cleanly.
    pub fn ingest_disk_pc_change(
        &self,
        workspace_id: &str,
        rel_path: &str,
        content: &str,
        force_epoch_bump: bool,
    ) -> Result<DiskIngestOutcome, String> {
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        if clean.is_empty() || has_parent_dir_component(Path::new(clean)) {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }
        let now_ms = now_epoch_ms();
        let disk_actor = Actor::new("p:filesystem", ParticipantKind::Tool, "Disk");

        let (outcome, epoch_bumped, reactor_events) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let full = format!("pc/{clean}");
            let old_src = s.workspace.read_text(&full);
            let mut new_doc = paperclip::parse_document(content, clean)
                .map_err(|e| format!("Disk parse error in pc/{clean}: {e}"))?;
            // Compute non-destructive cross-file refactor suggestions (e.g. Card -> PanelCard)
            // from Old AST <-> New AST before committing the disk edit.
            let refactor_suggestions = {
                let pc_files = s.workspace.text_map_under("pc/");
                let mut docs = BTreeMap::new();
                for (rel, src) in &pc_files {
                    if let Ok(d) = paperclip::parse_document(src, rel) {
                        docs.insert(paperclip::semantic::normalize_path(rel), d);
                    }
                }
                let graph_before = paperclip::PcGraph {
                    entry: paperclip::semantic::normalize_path(clean),
                    documents: docs,
                    ..Default::default()
                };
                paperclip::suggest_graph_refactors(&graph_before, clean, &new_doc)
            };
            let id_remap = dedupe_element_names(&mut new_doc);
            let normalized_text = if id_remap.is_empty() {
                content.to_string()
            } else {
                paperclip::serialize_document(&new_doc)
            };

            let lowered_ops = if force_epoch_bump {
                None
            } else {
                old_src
                    .as_deref()
                    .and_then(|src| paperclip::parse_document(src, clean).ok())
                    .and_then(|old_doc| lower_ast_diff_to_ops(clean, &old_doc, &new_doc))
            };

            let is_gross_rewrite = force_epoch_bump || (old_src.is_some() && lowered_ops.is_none());
            let mut revoked_lease_count = 0usize;

            if is_gross_rewrite {
                s.epoch = s.epoch.saturating_add(1);
                revoked_lease_count = s.reconciler.invalidate_for_epoch_bump().len();
            }

            if !id_remap.is_empty() {
                s.roster.apply_id_remap(clean, &id_remap);
                s.reconciler.remap_paths_for_file(clean, &id_remap);
            }

            let present_ids = collect_doc_source_ids(&new_doc);
            s.room
                .reattach_or_remap_anchors(clean, &present_ids, &id_remap, now_ms);

            let lowered_count = lowered_ops.as_ref().map(|v| v.len()).unwrap_or(0);
            let forward_ops = lowered_ops.unwrap_or_else(|| {
                vec![StateOp::PcReplace {
                    path: clean.to_string(),
                    content: normalized_text.clone(),
                }]
            });

            let disk_label = if is_gross_rewrite {
                format!("Disk rewrite: {clean}")
            } else {
                format!("Disk edit: {clean}")
            };
            let mut disk_tx =
                WorkspaceTransaction::new(disk_actor.id.clone(), disk_actor.history_by(), disk_label);
            disk_tx.ops = vec![DocOp::PutText {
                path: full.clone(),
                content: normalized_text,
                media_type: None,
                retention: Some(RetentionPolicy::Versioned),
            }];
            disk_tx.next_meta = Some(s.capture_meta());
            s.workspace.commit(disk_tx)?;
            s.rev = s.rev.saturating_add(1);
            let rev = s.rev;
            let epoch = s.epoch;

            // External disk edit caught up: clear pending self-echo frontier for this file.
            s.recent_studio_pc_hashes.remove(clean);

            // Recompile HTML cache & compute live HMR patches for connected Studio tabs.
            let reactor_report = s.run_reactors(
                &self.reactors,
                &[full],
                WorkspaceChangeReason::Commit,
            );

            if !is_gross_rewrite {
                s.reconciler.record_committed_with_meta(
                    rev,
                    now_ms,
                    disk_actor,
                    Some("p:filesystem".to_string()),
                    None,
                    format!("Disk edit: {clean}"),
                    forward_ops,
                    Vec::new(),
                    None,
                );
            }

            let affected_files = compute_affected_pc_files(s, &[clean.to_string()]);
            (
                DiskIngestOutcome {
                    epoch,
                    rev,
                    epoch_bumped: is_gross_rewrite,
                    lowered_op_count: lowered_count,
                    id_remap,
                    affected_files,
                    revoked_lease_count,
                    refactor_suggestions,
                },
                is_gross_rewrite,
                reactor_report.events,
            )
        };

        if epoch_bumped {
            self.emit(
                workspace_id,
                "epoch_bumped",
                outcome.rev,
                json!({
                    "epoch": outcome.epoch,
                    "rev": outcome.rev,
                    "reason": "external_disk_rewrite",
                    "affectedFiles": outcome.affected_files,
                    "idRemap": outcome.id_remap,
                    "revokedLeaseCount": outcome.revoked_lease_count,
                }),
            );
        }
        let mut emitted_pc_updated = false;
        for ev in reactor_events {
            let mut payload = ev.payload;
            if ev.event_type == "pc_updated" {
                emitted_pc_updated = true;
                if !outcome.refactor_suggestions.is_empty() {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert(
                            "refactorSuggestions".to_string(),
                            json!(&outcome.refactor_suggestions),
                        );
                    }
                }
            }
            self.emit(workspace_id, &ev.event_type, outcome.rev, payload);
        }
        if !emitted_pc_updated {
            let mut payload = json!({
                "epoch": outcome.epoch,
                "rev": outcome.rev,
                "origin": "p:filesystem",
                "affectedFiles": outcome.affected_files,
                "idRemap": outcome.id_remap,
            });
            if !outcome.refactor_suggestions.is_empty() {
                payload["refactorSuggestions"] = json!(&outcome.refactor_suggestions);
            }
            self.emit(workspace_id, "pc_updated", outcome.rev, payload);
        }
        Ok(outcome)
    }

    /// Ensure an MCP client session (`Mcp-Session-Id`) is registered as a delegated
    /// `ParticipantSession` (`onBehalfOf: p:local-owner`) on `workspace_id`.
    pub fn ensure_mcp_channel_session(
        &self,
        workspace_id: &str,
        mcp_session_id: &str,
        client_name: &str,
        policy: ChannelPolicy,
    ) -> Result<String, String> {
        let key = (workspace_id.to_string(), mcp_session_id.to_string());
        if let Some(existing) = self
            .mcp_channel_sessions
            .lock()
            .expect("mcp_channel_sessions lock")
            .get(&key)
            .cloned()
        {
            let alive = self
                .sessions
                .read()
                .expect("session lock")
                .get(workspace_id)
                .is_some_and(|s| s.roster.session_by_id(&existing).is_some());
            if alive {
                if let Some(s) = self.sessions.write().expect("session lock").get_mut(workspace_id) {
                    s.roster.touch(&existing, now_epoch_ms());
                }
                return Ok(existing);
            }
        }
        let principal = Principal::delegated(
            format!("mcp:{mcp_session_id}"),
            "p:local-owner",
            policy,
        );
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
                },
                topics: vec![FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence],
                cursors: BTreeMap::new(),
                stateless: true,
            },
        )?;
        self.mcp_channel_sessions
            .lock()
            .expect("mcp_channel_sessions lock")
            .insert(key, welcome.session_id.clone());
        Ok(welcome.session_id)
    }
}
