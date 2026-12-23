use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::observe::{
    ActivityStatus, ParticipantActivity, ParticipantKind, ParticipantPresence, StudioFocus,
};

use super::types::{
    default_topics, next_id, next_resume_token, palette_color_for_slot, sanitize_display_name,
    sanitize_window_id, ActivityScope, ChannelPolicy, CursorState, FeedTopic, HelloRequest,
    ParticipantFeatures, ParticipantSession, Principal, PrincipalBadge, SessionActivity,
    SessionLifecycleState, ViewportState, VolatilePresenceFrame, PARTICIPANT_PALETTE,
    STATELESS_EVICT_TTL_MS, STATELESS_IDLE_DECAY_MS,
};

#[derive(Debug, Clone)]
pub(super) struct SessionEntry {
    pub(super) session: ParticipantSession,
    pub(super) resume_token: String,
    pub(super) suspended_until_ms: Option<u64>,
    pub(super) stateless: bool,
    /// Optional explicit idle TTL (ms) for ephemeral/stateless participants (HTTP/MCP callers,
    /// transient Swarm workers). `None` means persistent WS/gRPC lifecycle (or default stateless TTL).
    pub(super) ttl_ms: Option<u64>,
    /// Optional rich `StudioFocus` snapshot (bounding `rects`, `live_ui`, `layers`, `locked_params`)
    /// co-located with `VolatilePresenceFrame` so every participant shares one backing store.
    pub(super) focus_snapshot: Option<StudioFocus>,
    /// Optional connection discriminator for multi-tab / concurrent-turn ephemeral participants.
    pub(super) connection_id: Option<String>,
    pub(super) topics: HashSet<FeedTopic>,
}

fn ephemeral_roster_key(participant_id: &str, connection_id: Option<&str>) -> String {
    match connection_id.filter(|c| !c.is_empty()) {
        Some(conn) => format!("eph:{participant_id}::{conn}"),
        None => format!("eph:{participant_id}"),
    }
}

fn kind_from_badge(badge: PrincipalBadge) -> ParticipantKind {
    match badge {
        PrincipalBadge::Disk => ParticipantKind::Tool,
        PrincipalBadge::Delegated => ParticipantKind::Agent,
        PrincipalBadge::Local | PrincipalBadge::Guest => ParticipantKind::Human,
    }
}

fn badge_from_kind(kind: ParticipantKind) -> PrincipalBadge {
    match kind {
        ParticipantKind::Human => PrincipalBadge::Local,
        ParticipantKind::Agent => PrincipalBadge::Delegated,
        ParticipantKind::Tool => PrincipalBadge::Disk,
    }
}

fn build_volatile_frame_from_presence(
    participant_id: &str,
    focus: Option<&StudioFocus>,
    activity: Option<&ParticipantActivity>,
    now_ms: u64,
) -> Option<VolatilePresenceFrame> {
    if focus.is_none() && activity.is_none() {
        return None;
    }
    let active_document = focus.and_then(|f| f.active_pc_path.clone());
    let selection: Vec<String> = focus
        .map(|f| {
            if !f.selected_entity_ids.is_empty() {
                f.selected_entity_ids.clone()
            } else if let Some(ref eid) = f.selected_entity_id {
                vec![eid.clone()]
            } else if let Some(ref lid) = f.selected_layer_id {
                vec![lid.clone()]
            } else {
                Vec::new()
            }
        })
        .unwrap_or_default();
    let cursor = focus.and_then(|f| f.cursor).map(|[x, y]| CursorState {
        x,
        y,
        visible: true,
    });
    let viewport = focus
        .and_then(|f| f.viewport.as_ref())
        .and_then(|v| serde_json::from_value::<ViewportState>(v.clone()).ok());
    let session_activity = if let Some(act) = activity {
        SessionActivity {
            status: act.status,
            scope: act.target_scope.as_ref().map(|scope| ActivityScope::Node {
                document: active_document.clone().unwrap_or_default(),
                source_id: scope.clone(),
            }),
            label: act.label.clone(),
            expires_at_ms: None,
        }
    } else {
        SessionActivity::default()
    };
    Some(VolatilePresenceFrame {
        session_id: Some(participant_id.to_string()),
        active_document,
        selection,
        cursor,
        viewport,
        activity: session_activity,
        updated_at_ms: now_ms,
        ..VolatilePresenceFrame::default()
    })
}

/// Per-workspace live `SessionRoster` managing `Principal → Session → Channel` lifecycle,
/// name/color disambiguation, 15s grace suspensions, and volatile presence projections.
#[derive(Debug, Clone, Default)]
pub struct SessionRoster {
    pub(super) sessions: BTreeMap<String, SessionEntry>,
    pub(super) channel_to_session: HashMap<String, String>,
    pub(super) resume_to_session: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct JoinedChannel {
    pub session: ParticipantSession,
    pub resume_token: String,
    pub channel_id: String,
    pub resumed: bool,
    /// True when resuming an existing session rebound its `Principal` to a lower privilege level
    /// or changed delegation/badge authority, requiring immediate lease revocation (`P0-01`).
    pub downgraded: bool,
}

/// Result of upserting an ephemeral or persistent participant's presence in [`SessionRoster`].
/// Carries the exact `/channel` broadcast artifacts (`participant_joined` when newly inserted
/// plus the canonical `VolatilePresenceFrame` for the 60Hz Volatile Lane).
#[derive(Debug, Clone)]
pub struct UpsertedPresence {
    pub joined: bool,
    pub session: ParticipantSession,
    pub frame: Option<VolatilePresenceFrame>,
}

impl SessionRoster {
    pub fn new() -> Self {
        Self::default()
    }

    fn pick_color(&self, preferred_seed: &str) -> String {
        let used: HashSet<&str> = self
            .sessions
            .values()
            .map(|e| e.session.color.as_str())
            .collect();
        let mut hash = 2166136261u32;
        for b in preferred_seed.bytes() {
            hash ^= u32::from(b);
            hash = hash.wrapping_mul(16777619);
        }
        let start = (hash as usize) % PARTICIPANT_PALETTE.len();
        for offset in 0..PARTICIPANT_PALETTE.len() {
            let cand = PARTICIPANT_PALETTE[(start + offset) % PARTICIPANT_PALETTE.len()];
            if !used.contains(cand) {
                return cand.to_string();
            }
        }
        PARTICIPANT_PALETTE[start].to_string()
    }

    fn disambiguate_name(&self, desired: &str, exclude_session_id: Option<&str>) -> String {
        let existing: HashSet<String> = self
            .sessions
            .values()
            .filter(|e| Some(e.session.session_id.as_str()) != exclude_session_id)
            .map(|e| e.session.name.to_ascii_lowercase())
            .collect();
        if !existing.contains(&desired.to_ascii_lowercase()) {
            return desired.to_string();
        }
        for n in 2..=999 {
            let cand = format!("{desired} ({n})");
            if !existing.contains(&cand.to_ascii_lowercase()) {
                return cand;
            }
        }
        format!("{desired} ({})", next_id("n"))
    }

    /// Join a new session OR seamlessly resume a `Suspended` session using `resume_token`.
    pub fn join_or_resume(
        &mut self,
        principal: Principal,
        hello: &HelloRequest,
        now_ms: u64,
    ) -> JoinedChannel {
        self.prune_expired(now_ms);
        let topics: HashSet<FeedTopic> = if hello.topics.is_empty() {
            default_topics().into_iter().collect()
        } else {
            hello.topics.iter().copied().collect()
        };

        let sanitized_window_id = hello
            .profile
            .window_id
            .as_deref()
            .and_then(sanitize_window_id);
        let window_bound = hello.profile.window_bound && sanitized_window_id.is_some();

        // Attempt lossless resume if token matches and principal matches.
        if let Some(tok) = hello.resume_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(sid) = self.resume_to_session.get(tok).cloned() {
                if let Some(entry) = self.sessions.get_mut(&sid) {
                    if entry.session.principal.id == principal.id {
                        if let Some(old_ch) = entry.session.channel_id.take() {
                            self.channel_to_session.remove(&old_ch);
                        }
                        // M29 (`P0-01`): Rebind live session principal on resume so role/policy
                        // downgrades or delegation changes take immediate effect instead of
                        // carrying forward stale elevated privileges from the prior connection.
                        let prev_principal = entry.session.principal.clone();
                        let downgraded = principal.policy.rank() < prev_principal.policy.rank()
                            || prev_principal.on_behalf_of != principal.on_behalf_of
                            || prev_principal.badge != principal.badge;
                        entry.session.principal = principal;
                        let ch_id = next_id("ch");
                        entry.session.channel_id = Some(ch_id.clone());
                        entry.connection_id = Some(ch_id.clone());
                        entry.session.state = SessionLifecycleState::Connected;
                        entry.session.last_seen_ms = now_ms;
                        if sanitized_window_id.is_some() {
                            entry.session.window_id = sanitized_window_id;
                            entry.session.window_bound = window_bound;
                        }
                        entry.suspended_until_ms = None;
                        entry.topics = topics;
                        self.channel_to_session.insert(ch_id.clone(), sid.clone());
                        return JoinedChannel {
                            session: entry.session.clone(),
                            resume_token: entry.resume_token.clone(),
                            channel_id: ch_id,
                            resumed: true,
                            downgraded,
                        };
                    }
                }
            }
        }

        // If this browser tab / window already has a prior session under the same principal
        // (e.g. hard reload or reconnect before the previous socket closed), evict the stale
        // window session so one tab can never appear as a ghost peer of itself.
        if !hello.stateless {
            if let Some(ref wid) = sanitized_window_id {
                let stale_same_window: Vec<String> = self
                    .sessions
                    .values()
                    .filter(|e| {
                        !e.stateless
                            && e.session.principal.id == principal.id
                            && e.session.window_id.as_deref() == Some(wid.as_str())
                    })
                    .map(|e| e.session.session_id.clone())
                    .collect();
                for stale_sid in stale_same_window {
                    self.evict_session(&stale_sid);
                }
            }
        }

        let session_id = next_id("sess");
        let channel_id = next_id("ch");
        let resume_token = next_resume_token(&session_id, now_ms);
        let sanitized = sanitize_display_name(&hello.profile.name, &principal.id);
        let name = self.disambiguate_name(&sanitized, None);
        let color = if let Some(slot) = hello.profile.attested_palette_slot {
            palette_color_for_slot(slot).to_string()
        } else {
            self.pick_color(&format!("{}:{session_id}", principal.id))
        };

        let kind = hello
            .profile
            .kind
            .unwrap_or_else(|| kind_from_badge(principal.badge));
        let session = ParticipantSession {
            session_id: session_id.clone(),
            principal,
            kind,
            name,
            avatar_hash: hello.profile.avatar_hash.clone(),
            color,
            capabilities: hello.profile.capabilities.clone(),
            features: hello.profile.features.clone(),
            state: SessionLifecycleState::Connected,
            channel_id: Some(channel_id.clone()),
            window_id: sanitized_window_id,
            window_bound,
            joined_at_ms: now_ms,
            last_seen_ms: now_ms,
            presence: None,
        };
        let entry = SessionEntry {
            session: session.clone(),
            resume_token: resume_token.clone(),
            suspended_until_ms: None,
            stateless: hello.stateless,
            ttl_ms: None,
            focus_snapshot: None,
            connection_id: Some(channel_id.clone()),
            topics,
        };
        self.sessions.insert(session_id.clone(), entry);
        self.channel_to_session
            .insert(channel_id.clone(), session_id.clone());
        self.resume_to_session
            .insert(resume_token.clone(), session_id);

        JoinedChannel {
            session,
            resume_token,
            channel_id,
            resumed: false,
            downgraded: false,
        }
    }

    /// Returns true iff `channel_id` is still the currently active transport connection for
    /// `session_id` (fences superseded sockets after a resume takes over the session).
    pub fn is_channel_active(&self, session_id: &str, channel_id: &str) -> bool {
        self.sessions
            .get(session_id)
            .is_some_and(|e| e.session.channel_id.as_deref() == Some(channel_id))
    }

    /// Transition a disconnected channel's session into `Suspended` (15s grace window).
    pub fn suspend_channel(
        &mut self,
        channel_id: &str,
        grace_ms: u64,
        now_ms: u64,
    ) -> Option<ParticipantSession> {
        let sid = self.channel_to_session.remove(channel_id)?;
        let entry = self.sessions.get_mut(&sid)?;
        if entry.session.channel_id.as_deref() == Some(channel_id) {
            entry.session.channel_id = None;
            entry.connection_id = None;
            entry.session.state = SessionLifecycleState::Suspended;
            entry.session.last_seen_ms = now_ms;
            entry.suspended_until_ms = Some(now_ms.saturating_add(grace_ms));
            if let Some(ref mut pres) = entry.session.presence {
                pres.activity.status = ActivityStatus::Idle;
                pres.activity.label = Some("Away".to_string());
                if let Some(ref mut cur) = pres.cursor {
                    cur.visible = false;
                }
            }
        }
        Some(entry.session.clone())
    }

    /// Explicitly evict a session (on `Bye`, revocation, or grace expiry).
    pub fn evict_session(&mut self, session_id: &str) -> Option<ParticipantSession> {
        let entry = self.sessions.remove(session_id)?;
        if let Some(ch) = entry.session.channel_id.as_deref() {
            self.channel_to_session.remove(ch);
        }
        self.resume_to_session.remove(&entry.resume_token);
        Some(entry.session)
    }

    /// Evict all suspended sessions past their grace period and stateless sessions past 90s TTL.
    /// Returns the evicted sessions so the caller can release their `FieldLease`s.
    pub fn prune_expired(&mut self, now_ms: u64) -> Vec<ParticipantSession> {
        let mut to_evict = Vec::new();
        for (sid, entry) in &mut self.sessions {
            if let Some(until) = entry.suspended_until_ms {
                if now_ms >= until {
                    to_evict.push(sid.clone());
                    continue;
                }
            }
            if let Some(ttl) = entry.ttl_ms {
                if now_ms.saturating_sub(entry.session.last_seen_ms) > ttl {
                    to_evict.push(sid.clone());
                }
            } else if entry.stateless {
                let idle = now_ms.saturating_sub(entry.session.last_seen_ms);
                if idle >= STATELESS_EVICT_TTL_MS {
                    to_evict.push(sid.clone());
                } else if idle >= STATELESS_IDLE_DECAY_MS {
                    if let Some(ref mut pres) = entry.session.presence {
                        pres.activity.status = ActivityStatus::Idle;
                        pres.activity.label = None;
                    }
                }
            }
        }
        to_evict
            .into_iter()
            .filter_map(|sid| self.evict_session(&sid))
            .collect()
    }

    /// Bulk-revoke every delegated session acting `onBehalfOf` `principal_id`.
    pub fn revoke_delegated_for(&mut self, principal_id: &str) -> Vec<ParticipantSession> {
        let targets: Vec<String> = self
            .sessions
            .values()
            .filter(|e| e.session.principal.on_behalf_of.as_deref() == Some(principal_id))
            .map(|e| e.session.session_id.clone())
            .collect();
        targets
            .into_iter()
            .filter_map(|sid| self.evict_session(&sid))
            .collect()
    }

    /// Apply structural `idRemap` to all live session selections & node activity scopes server-side.
    pub fn apply_id_remap(&mut self, document: &str, remap: &BTreeMap<String, String>) {
        if remap.is_empty() {
            return;
        }
        for entry in self.sessions.values_mut() {
            if let Some(ref mut pres) = entry.session.presence {
                if pres.active_document.as_deref() == Some(document) {
                    for id in &mut pres.selection {
                        if let Some(next) = remap.get(id) {
                            *id = next.clone();
                        }
                    }
                }
                if let Some(ActivityScope::Node {
                    document: ref doc,
                    source_id: ref mut sid,
                }) = pres.activity.scope
                {
                    if doc == document {
                        if let Some(next) = remap.get(sid) {
                            *sid = next.clone();
                        }
                    }
                }
            }
        }
    }

    pub fn session_by_id(&self, session_id: &str) -> Option<&ParticipantSession> {
        self.sessions.get(session_id).map(|e| &e.session)
    }

    pub fn session_by_channel(&self, channel_id: &str) -> Option<&ParticipantSession> {
        let sid = self.channel_to_session.get(channel_id)?;
        self.session_by_id(sid)
    }

    pub fn subscribes_to(&self, session_id: &str, topic: FeedTopic) -> bool {
        self.sessions
            .get(session_id)
            .is_some_and(|e| e.topics.contains(&topic))
    }

    pub fn touch(&mut self, session_id: &str, now_ms: u64) {
        if let Some(e) = self.sessions.get_mut(session_id) {
            e.session.last_seen_ms = now_ms;
        }
    }

    pub fn list(&self) -> Vec<ParticipantSession> {
        self.sessions.values().map(|e| e.session.clone()).collect()
    }

    /// Project live activity (including active `typing` signals) scoped to `thread_id` across all connected sessions.
    pub fn active_for_thread(&self, thread_id: &str) -> Vec<ThreadParticipantActivity> {
        let mut out = Vec::new();
        for entry in self.sessions.values() {
            if entry.session.state != SessionLifecycleState::Connected {
                continue;
            }
            let Some(ref pres) = entry.session.presence else {
                continue;
            };
            // Explicit live typing signal scoped to `thread_id` takes priority so UI shows "X is typing…".
            if let Some(ref typing) = pres.typing {
                if typing.thread_id == thread_id {
                    out.push(ThreadParticipantActivity {
                        session_id: entry.session.session_id.clone(),
                        principal_id: entry.session.principal.id.clone(),
                        name: entry.session.name.clone(),
                        color: entry.session.color.clone(),
                        avatar_hash: entry.session.avatar_hash.clone(),
                        status: ActivityStatus::Typing,
                        label: Some(format!("{} is typing…", entry.session.name)),
                        updated_at_ms: pres.updated_at_ms,
                    });
                    continue;
                }
            }
            if pres.activity.status == ActivityStatus::Idle {
                continue;
            }
            let matches_thread = matches!(
                pres.activity.scope.as_ref(),
                Some(ActivityScope::Thread { thread_id: tid }) if tid == thread_id
            );
            if matches_thread {
                out.push(ThreadParticipantActivity {
                    session_id: entry.session.session_id.clone(),
                    principal_id: entry.session.principal.id.clone(),
                    name: entry.session.name.clone(),
                    color: entry.session.color.clone(),
                    avatar_hash: entry.session.avatar_hash.clone(),
                    status: pres.activity.status,
                    label: pres.activity.label.clone(),
                    updated_at_ms: pres.updated_at_ms,
                });
            }
        }
        out
    }

    /// Convert into legacy `ParticipantActivity` compatibility views where needed.
    pub fn to_legacy_activity(act: &SessionActivity) -> ParticipantActivity {
        let target_scope = match act.scope.as_ref() {
            Some(ActivityScope::Thread { thread_id }) => Some(thread_id.clone()),
            Some(ActivityScope::Node { source_id, .. }) => Some(source_id.clone()),
            Some(ActivityScope::Document { document }) => Some(document.clone()),
            None => None,
        };
        ParticipantActivity {
            status: act.status,
            label: act.label.clone(),
            target_scope,
        }
    }

    /// Upsert an ephemeral/stateless participant (or enrich a matching live WS session's
    /// `StudioFocus` snapshot in place) directly inside the unified `SessionRoster`.
    pub fn upsert_participant_presence(
        &mut self,
        presence: ParticipantPresence,
        now_ms: u64,
    ) -> UpsertedPresence {
        self.prune_expired(now_ms);
        // If `presence.id` matches an already-connected persistent WS session, enrich it in place
        // instead of creating a duplicate entry!
        if let Some(entry) = self.sessions.get_mut(&presence.id) {
            if !entry.stateless {
                entry.session.last_seen_ms = now_ms;
                if !presence.name.trim().is_empty() {
                    entry.session.name = presence.name.clone();
                }
                if let Some(ref f) = presence.focus {
                    entry.focus_snapshot = Some(f.clone());
                }
                if let Some(frame) = build_volatile_frame_from_presence(
                    &entry.session.session_id,
                    presence.focus.as_ref(),
                    presence.activity.as_ref(),
                    now_ms,
                ) {
                    if let Some(ref mut prev) = entry.session.presence {
                        if frame.active_document.is_some() {
                            prev.active_document = frame.active_document;
                        }
                        if !frame.selection.is_empty() {
                            prev.selection = frame.selection;
                        }
                        if frame.cursor.is_some() {
                            prev.cursor = frame.cursor;
                        }
                        if frame.viewport.is_some() {
                            prev.viewport = frame.viewport;
                        }
                        if presence.activity.is_some() {
                            prev.activity = frame.activity;
                        }
                        prev.updated_at_ms = now_ms;
                    } else {
                        entry.session.presence = Some(frame);
                    }
                }
                return UpsertedPresence {
                    joined: false,
                    session: entry.session.clone(),
                    frame: entry.session.presence.clone(),
                };
            }
        }

        let key = ephemeral_roster_key(&presence.id, presence.connection_id.as_deref());
        let joined = !self.sessions.contains_key(&key);
        let color = self
            .sessions
            .get(&key)
            .map(|e| e.session.color.clone())
            .unwrap_or_else(|| self.pick_color(&format!("{}:{}", presence.id, presence.name)));
        let joined_at_ms = self
            .sessions
            .get(&key)
            .map(|e| e.session.joined_at_ms)
            .unwrap_or(now_ms);
        let badge = badge_from_kind(presence.kind);
        let policy = match presence.kind {
            ParticipantKind::Human => ChannelPolicy::Owner,
            ParticipantKind::Agent | ParticipantKind::Tool => ChannelPolicy::Editor,
        };
        let frame = build_volatile_frame_from_presence(
            &presence.id,
            presence.focus.as_ref(),
            presence.activity.as_ref(),
            now_ms,
        );
        let session = ParticipantSession {
            session_id: presence.id.clone(),
            principal: Principal {
                id: presence.id.clone(),
                policy,
                on_behalf_of: None,
                badge,
            },
            kind: presence.kind,
            name: presence.name,
            avatar_hash: None,
            color,
            capabilities: vec!["headless".to_string()],
            features: ParticipantFeatures::default(),
            state: SessionLifecycleState::Connected,
            channel_id: presence.connection_id.clone(),
            window_id: None,
            window_bound: false,
            joined_at_ms,
            last_seen_ms: now_ms,
            presence: frame.clone(),
        };
        self.sessions.insert(
            key,
            SessionEntry {
                session: session.clone(),
                resume_token: String::new(),
                suspended_until_ms: None,
                stateless: true,
                ttl_ms: presence.ttl_ms,
                focus_snapshot: presence.focus,
                connection_id: presence.connection_id,
                topics: default_topics().into_iter().collect(),
            },
        );
        UpsertedPresence {
            joined,
            session,
            frame,
        }
    }

    /// Atomically update a participant's activity while preserving any active canvas focus/cursor.
    #[allow(clippy::too_many_arguments)]
    pub fn patch_participant_activity(
        &mut self,
        participant_id: &str,
        connection_id: Option<&str>,
        kind: ParticipantKind,
        name: String,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
        now_ms: u64,
    ) -> UpsertedPresence {
        self.prune_expired(now_ms);
        let key = ephemeral_roster_key(participant_id, connection_id);
        let existing_focus = self
            .sessions
            .get(&key)
            .or_else(|| self.sessions.get(participant_id))
            .and_then(|e| e.focus_snapshot.clone());
        self.upsert_participant_presence(
            ParticipantPresence {
                id: participant_id.to_string(),
                connection_id: connection_id.map(str::to_string),
                kind,
                name,
                focus: existing_focus,
                activity: Some(activity),
                updated_at_ms: now_ms,
                ttl_ms,
            },
            now_ms,
        )
    }

    /// Remove all roster entries belonging to `participant_id` (both persistent & ephemeral).
    pub fn remove_participant(&mut self, participant_id: &str) -> bool {
        let keys: Vec<String> = self
            .sessions
            .iter()
            .filter(|(k, e)| k.as_str() == participant_id || e.session.session_id == participant_id)
            .map(|(k, _)| k.clone())
            .collect();
        let mut removed = false;
        for k in keys {
            if self.evict_session(&k).is_some() {
                removed = true;
            }
        }
        removed
    }

    /// Remove one connection-scoped ephemeral participant entry without disturbing sibling turns/tabs.
    pub fn remove_participant_connection(
        &mut self,
        participant_id: &str,
        connection_id: Option<&str>,
    ) -> bool {
        let key = ephemeral_roster_key(participant_id, connection_id);
        if self.evict_session(&key).is_some() {
            return true;
        }
        if connection_id.is_none() && self.evict_session(participant_id).is_some() {
            return true;
        }
        false
    }

    /// Return the most recently active human participant's `StudioFocus`, if any.
    pub fn primary_human_focus(&self, now_ms: u64) -> Option<StudioFocus> {
        self.sessions
            .values()
            .filter(|e| {
                e.session.state == SessionLifecycleState::Connected
                    && e.session.kind == ParticipantKind::Human
                    && !Self::is_entry_expired(e, now_ms)
                    && (e.focus_snapshot.is_some() || e.session.presence.is_some())
            })
            .max_by_key(|e| e.session.last_seen_ms)
            .and_then(|e| Self::entry_focus(e))
    }

    /// Return the current `StudioFocus` for one participant `id` (if connected & non-expired).
    pub fn participant_focus(&self, participant_id: &str, now_ms: u64) -> Option<StudioFocus> {
        self.sessions
            .values()
            .filter(|e| {
                e.session.session_id == participant_id
                    && e.session.state == SessionLifecycleState::Connected
                    && !Self::is_entry_expired(e, now_ms)
            })
            .max_by_key(|e| e.session.last_seen_ms)
            .and_then(Self::entry_focus)
    }

    fn is_entry_expired(entry: &SessionEntry, now_ms: u64) -> bool {
        if let Some(ttl) = entry.ttl_ms {
            return now_ms.saturating_sub(entry.session.last_seen_ms) > ttl;
        }
        if entry.stateless {
            return now_ms.saturating_sub(entry.session.last_seen_ms) >= STATELESS_EVICT_TTL_MS;
        }
        false
    }

    fn entry_focus(entry: &SessionEntry) -> Option<StudioFocus> {
        let has_pres_focus = entry.session.presence.as_ref().is_some_and(|pres| {
            pres.active_document.is_some()
                || !pres.selection.is_empty()
                || pres.cursor.as_ref().is_some_and(|c| c.visible)
                || pres.viewport.is_some()
        });
        let mut focus = match &entry.focus_snapshot {
            Some(snap) => snap.clone(),
            None if has_pres_focus => StudioFocus::default(),
            None => return None,
        };
        if let Some(ref pres) = entry.session.presence {
            if let Some(ref doc) = pres.active_document {
                focus.active_pc_path = Some(doc.clone());
            }
            if !pres.selection.is_empty() && focus.selected_entity_id.is_none() {
                focus.selected_entity_id = pres.selection.first().cloned();
            }
            if let Some(ref cur) = pres.cursor {
                if cur.visible {
                    focus.cursor = Some([cur.x, cur.y]);
                }
            }
            if focus.viewport.is_none() {
                focus.viewport = pres
                    .viewport
                    .as_ref()
                    .and_then(|vp| serde_json::to_value(vp).ok());
            }
        }
        Some(focus)
    }

    /// Project all active `ParticipantSession`s (humans, AI agents, MCP subagents, Swarm workers,
    /// and tools) from ONE unified `SessionRoster` into `ParticipantPresence`.
    pub fn to_participant_presences(&self, now_ms: u64) -> Vec<ParticipantPresence> {
        let mut out = Vec::new();
        for entry in self.sessions.values() {
            if entry.session.state != SessionLifecycleState::Connected {
                continue;
            }
            if Self::is_entry_expired(entry, now_ms) {
                continue;
            }
            let focus = Self::entry_focus(entry);
            let (activity, updated_at_ms) = if let Some(ref pres) = entry.session.presence {
                let act = if let Some(ref typing) = pres.typing {
                    ParticipantActivity {
                        status: ActivityStatus::Typing,
                        label: Some(format!("{} is typing…", entry.session.name)),
                        target_scope: Some(typing.thread_id.clone()),
                    }
                } else {
                    Self::to_legacy_activity(&pres.activity)
                };
                (
                    Some(act),
                    pres.updated_at_ms.max(entry.session.last_seen_ms),
                )
            } else {
                (None, entry.session.last_seen_ms)
            };
            out.push(ParticipantPresence {
                id: entry.session.session_id.clone(),
                connection_id: entry
                    .connection_id
                    .clone()
                    .or_else(|| entry.session.channel_id.clone()),
                kind: entry.session.kind,
                name: entry.session.name.clone(),
                focus,
                activity,
                updated_at_ms,
                ttl_ms: entry.ttl_ms,
            });
        }
        out
    }
}

/// Live activity projection attached onto a `RoomThread` (computed on read, never stale).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadParticipantActivity {
    pub session_id: String,
    pub principal_id: String,
    pub name: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_hash: Option<String>,
    pub status: ActivityStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub updated_at_ms: u64,
}
