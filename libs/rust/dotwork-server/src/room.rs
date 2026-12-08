//! Unified Multiplayer Design Room primitives (`RoomThread`, `RoomMessage`, `CallContext`,
//! `ToolPolicy`, and `ThreadAnchor`).
//!
//! Design invariants:
//! 1. **Threads hold mutable work state; messages are strictly immutable & append-only.**
//!    Chat is simply the unanchored thread (`id == "main"`, `anchor == None`). Canvas comments
//!    are anchored threads (`anchor == Some(...)`). Replies live as messages with matching
//!    `thread_id` — no `parentId` indirection and no status rewrites inside message logs.
//! 2. **Server-enforced idempotency:** Every `RoomMessage` carries a unique `id` (caller
//!    operation ID or server monotonic sequence ID). Re-posting an existing `id` returns the
//!    existing message without duplicating entries in `LiveView` `ordered_list` diffs.
//! 3. **Claims reuse `SessionReconciler` leases:** Active claims are projected live from
//!    `FieldLease` on `FieldPath::room_thread(id)` with monotonic fencing `lease_token`.
//! 4. **Transport-derived identity:** `CallContext` carries `reconciler::Actor`, `connection_id`,
//!    and `ToolPolicy` derived from the transport/auth boundary — never from tool arguments.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::channel::{SessionRoster, ThreadParticipantActivity};
use crate::dotproj::{ConversationMessage, QuickReplyOption};
use crate::observe::{now_epoch_ms, ParticipantKind};
use crate::reconciler::{Actor, FieldLease, FieldPath};

pub const MAIN_THREAD_ID: &str = "main";
/// Default loop-breaker cap: max consecutive delegated replies in a thread without human input.
pub const MAX_CONSECUTIVE_DELEGATED_REPLIES: usize = 2;

static NEXT_ROOM_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn next_room_id(prefix: &str) -> String {
    let seq = NEXT_ROOM_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", now_epoch_ms())
}

/// Capability tier enforced identically across `/mcp`, in-app Studio Chat, and remote rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ToolPolicy {
    /// Trusted local desktop owner or authenticated room owner — full access.
    #[default]
    Owner,
    /// Authenticated human collaborator or trusted editor agent — full document & thread writes.
    Editor,
    /// Review-only collaborator — read, observe, presence, and thread/comment posts only.
    Commenter,
    /// Autonomous agent reacting to room comments / chat — allowed to read, select, observe,
    /// edit `.pc`, propose variations, and reply/resolve threads, while privileged tools
    /// (`dotwork_write_code`, `session_delete`, arbitrary GitHub issue filing) require approval.
    ScopedAgent,
}

impl ToolPolicy {
    pub fn allows_tool(self, tool_name: &str) -> bool {
        match self {
            ToolPolicy::Owner => true,
            ToolPolicy::Editor => !matches!(
                tool_name,
                "session_delete" | "designer_turn" | "session_designer_turn"
            ),
            ToolPolicy::Commenter => matches!(
                tool_name,
                "dotwork_capabilities"
                    | "dotwork_commands"
                    | "dotwork_project_config"
                    | "sessions_list"
                    | "feedback_list"
                    | "session_snapshot"
                    | "session_observe"
                    | "session_brief"
                    | "session_select"
                    | "session_watch_motion"
                    | "session_pc_outline"
                    | "session_pc_interface"
                    | "dotwork_pc_outline"
                    | "dotwork_pc_interface"
                    | "dotwork_pc_inspect"
                    | "dotwork_pc_find"
                    | "dotwork_pc_read_component"
                    | "dotwork_target_schemas"
                    | "dotwork_workspace_docs"
                    | "dotwork_workspace_read"
                    | "project_list_sources"
                    | "project_conversation_read"
                    | "project_conversation_append"
                    | "room_thread_list"
                    | "room_thread_create"
                    | "room_message_post"
                    | "room_thread_resolve"
                    | "room_wait"
            ),
            ToolPolicy::ScopedAgent => !matches!(
                tool_name,
                "dotwork_write_code"
                    | "write_code"
                    | "session_delete"
                    | "session_export"
                    | "session_export_dotwork"
                    | "export_media"
                    | "designer_turn"
                    | "session_designer_turn"
            ),
        }
    }
}

/// Transport-derived caller identity and capability context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallContext {
    pub actor: Actor,
    pub connection_id: String,
    pub policy: ToolPolicy,
    pub expected_rev: Option<u64>,
}

impl CallContext {
    pub fn local_human() -> Self {
        Self {
            actor: Actor::new("human:designer", ParticipantKind::Human, "Designer"),
            connection_id: "local-studio".to_string(),
            policy: ToolPolicy::Owner,
            expected_rev: None,
        }
    }

    pub fn chat_agent(turn_id: impl Into<String>, policy: ToolPolicy) -> Self {
        let turn = turn_id.into();
        Self {
            actor: Actor::new("agent:chat", ParticipantKind::Agent, "Chat Designer"),
            connection_id: format!("chat-turn:{turn}"),
            policy,
            expected_rev: None,
        }
    }

    pub fn mcp_agent(client_slug: &str, display_name: &str, connection_id: impl Into<String>, policy: ToolPolicy) -> Self {
        let clean_slug: String = client_slug
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
            .collect();
        let slug = clean_slug.trim_matches('-');
        let slug = if slug.is_empty() { "mcp-agent" } else { slug };
        let name = if display_name.trim().is_empty() { "MCP Agent" } else { display_name.trim() };
        Self {
            actor: Actor::new(format!("mcp:{slug}"), ParticipantKind::Agent, name),
            connection_id: connection_id.into(),
            policy,
            expected_rev: None,
        }
    }
}

/// Surface-typed spatial anchor for a canvas comment thread.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "surface", rename_all = "camelCase")]
pub enum ThreadAnchor {
    /// Paperclip HTML multi-artboard canvas anchor.
    /// Re-resolved after every `.pc` commit; if its target cannot be matched, `orphaned` becomes
    /// `true` and the pin remains visible at `world_fallback` instead of drifting onto another node.
    #[serde(rename_all = "camelCase")]
    Html {
        #[serde(default)]
        file: String,
        #[serde(default)]
        component: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_id_hint: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instance_path: Option<String>,
        /// Normalized `[u, v]` inside the anchored element/artboard bounding box (`0..=1`).
        local_uv: [f64; 2],
        /// Fallback infinite-canvas world coordinates `[x, y]` if the target node is deleted.
        world_fallback: [f64; 2],
        #[serde(default)]
        orphaned: bool,
    },
    /// Particle / WGSL single-stage anchor.
    #[serde(rename_all = "camelCase")]
    Stage {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entity_id: Option<String>,
        local_uv: [f64; 2],
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ThreadStatus {
    #[default]
    Open,
    Resolved,
}

/// Live view of the reconciler lease currently claiming a thread (projected on read, never duplicated).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadClaimView {
    pub holder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub lease_id: String,
    pub lease_token: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum RoomEntryKind {
    #[default]
    Message,
    Step,
    /// Strictly server-minted when a transaction commits with an explicit `thread_id`.
    Revision,
    /// Strictly server-minted lifecycle record (resolved, reopened, claim stolen, epoch bump).
    System,
}

impl RoomEntryKind {
    pub fn is_server_minted_only(self) -> bool {
        matches!(self, RoomEntryKind::Revision | RoomEntryKind::System)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepStatus {
    Running,
    Ok,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomStepMeta {
    pub action: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub status: StepStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomRef {
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadEntryPreview {
    pub id: String,
    pub actor_name: String,
    pub kind: RoomEntryKind,
    pub text: String,
    pub at_ms: u64,
}

/// Mutable Room thread metadata. Chat is `id == "main"` with `anchor: None`; canvas comments have
/// `anchor: Some(...)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomThread {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<ThreadAnchor>,
    #[serde(default)]
    pub status: ThreadStatus,
    #[serde(default = "default_thread_version")]
    pub version: u64,
    pub created_by: Actor,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(default)]
    pub note_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_claim: Option<ThreadClaimView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_participants: Vec<ThreadParticipantActivity>,
    #[serde(default)]
    pub entry_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_entry_preview: Option<ThreadEntryPreview>,
}

fn default_thread_version() -> u64 {
    1
}

/// Strictly immutable (except in-place `Step` / `streaming` completion), append-only timeline entry
/// belonging to a [`RoomThread`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomMessage {
    pub id: String,
    pub thread_id: String,
    pub actor: Actor,
    #[serde(default)]
    pub kind: RoomEntryKind,
    pub text: String,
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_msg_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx_group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<RoomStepMeta>,
    #[serde(default)]
    pub streaming: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<RoomRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    #[serde(default)]
    pub delegated_origin: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pc_files_touched: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quick_replies: Vec<QuickReplyOption>,
}

impl RoomMessage {
    pub fn to_legacy_conversation_message(&self) -> ConversationMessage {
        let role = match self.actor.kind {
            ParticipantKind::Human => "user",
            ParticipantKind::Agent => "assistant",
            ParticipantKind::Tool => "system",
        };
        ConversationMessage {
            id: self.id.clone(),
            at_ms: self.at_ms,
            role: role.to_string(),
            author: self.actor.name.clone(),
            text: self.text.clone(),
            source_ids: self.source_ids.clone(),
            pc_files_touched: self.pc_files_touched.clone(),
            rev: self.rev,
            style_id: None,
            quick_replies: self.quick_replies.clone(),
        }
    }

    pub fn from_legacy(thread_id: &str, legacy: &ConversationMessage) -> Self {
        let kind = match legacy.role.as_str() {
            "user" => ParticipantKind::Human,
            "system" => ParticipantKind::Tool,
            _ => ParticipantKind::Agent,
        };
        let id_prefix = match kind {
            ParticipantKind::Human => "human",
            ParticipantKind::Agent => "agent",
            ParticipantKind::Tool => "tool",
        };
        let author_clean = if legacy.author.trim().is_empty() {
            if kind == ParticipantKind::Human { "Designer" } else { "Assistant" }
        } else {
            legacy.author.trim()
        };
        let actor_id = if author_clean.contains(':') {
            author_clean.to_string()
        } else {
            format!("{id_prefix}:{}", author_clean.to_ascii_lowercase().replace(' ', "-"))
        };
        Self {
            id: if legacy.id.trim().is_empty() {
                next_room_id("msg")
            } else {
                legacy.id.clone()
            },
            thread_id: thread_id.to_string(),
            actor: Actor::new(actor_id, kind, author_clean),
            kind: RoomEntryKind::Message,
            text: legacy.text.clone(),
            at_ms: legacy.at_ms,
            client_msg_id: None,
            tx_id: None,
            tx_group_id: None,
            rev: legacy.rev,
            step: None,
            streaming: false,
            refs: Vec::new(),
            mentions: Vec::new(),
            delegated_origin: false,
            source_ids: legacy.source_ids.clone(),
            pc_files_touched: legacy.pc_files_touched.clone(),
            quick_replies: legacy.quick_replies.clone(),
        }
    }
}

/// Complete Room thread + append-only message state held by each live `Session`.
#[derive(Debug, Clone)]
pub struct RoomState {
    pub threads: BTreeMap<String, RoomThread>,
    pub messages: Vec<RoomMessage>,
    seen_message_ids: HashSet<String>,
}

impl Default for RoomState {
    fn default() -> Self {
        Self::new()
    }
}

impl RoomState {
    pub fn new() -> Self {
        let mut s = Self {
            threads: BTreeMap::new(),
            messages: Vec::new(),
            seen_message_ids: HashSet::new(),
        };
        s.ensure_main_thread(now_epoch_ms());
        s
    }

    pub fn ensure_main_thread(&mut self, now_ms: u64) {
        self.threads
            .entry(MAIN_THREAD_ID.to_string())
            .or_insert_with(|| RoomThread {
                id: MAIN_THREAD_ID.to_string(),
                anchor: None,
                status: ThreadStatus::Open,
                version: 1,
                created_by: Actor::new("human:designer", ParticipantKind::Human, "Designer"),
                created_at_ms: now_ms,
                updated_at_ms: now_ms,
                note_only: false,
                active_claim: None,
                active_participants: Vec::new(),
                entry_count: 0,
                last_entry_preview: None,
            });
    }

    /// Create or return an existing thread (idempotent when caller supplies `thread_id`).
    pub fn create_thread(
        &mut self,
        thread_id: Option<String>,
        anchor: Option<ThreadAnchor>,
        created_by: Actor,
        now_ms: u64,
    ) -> RoomThread {
        let id = thread_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| next_room_id("thread"));
        if let Some(existing) = self.threads.get(&id) {
            return existing.clone();
        }
        let thread = RoomThread {
            id: id.clone(),
            anchor,
            status: ThreadStatus::Open,
            version: 1,
            created_by,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
            note_only: false,
            active_claim: None,
            active_participants: Vec::new(),
            entry_count: 0,
            last_entry_preview: None,
        };
        self.threads.insert(id, thread.clone());
        thread
    }

    /// Append a message with server-enforced idempotency on `msg.id` and `(thread_id, actor, client_msg_id)`.
    /// Returns `(message, inserted)` where `inserted == false` means a duplicate was deduped.
    pub fn append_message(&mut self, mut msg: RoomMessage, now_ms: u64) -> (RoomMessage, bool) {
        let thread_id = if msg.thread_id.trim().is_empty() {
            MAIN_THREAD_ID.to_string()
        } else {
            msg.thread_id.trim().to_string()
        };
        msg.thread_id = thread_id.clone();
        if msg.id.trim().is_empty() {
            msg.id = next_room_id("msg");
        }
        if msg.at_ms == 0 {
            msg.at_ms = now_ms;
        }
        if self.seen_message_ids.contains(&msg.id) {
            if let Some(existing) = self.messages.iter().find(|m| m.id == msg.id) {
                return (existing.clone(), false);
            }
        }
        if let Some(ref ckey) = msg.client_msg_id {
            if !ckey.trim().is_empty() {
                if let Some(existing) = self.messages.iter().find(|m| {
                    m.thread_id == thread_id
                        && m.actor.id == msg.actor.id
                        && m.client_msg_id.as_deref() == Some(ckey.as_str())
                }) {
                    return (existing.clone(), false);
                }
            }
        }
        if !self.threads.contains_key(&thread_id) {
            self.create_thread(Some(thread_id.clone()), None, msg.actor.clone(), now_ms);
        }
        if let Some(t) = self.threads.get_mut(&thread_id) {
            t.updated_at_ms = now_ms;
        }
        self.seen_message_ids.insert(msg.id.clone());
        self.messages.push(msg.clone());
        (msg, true)
    }

    /// Update an existing in-flight `Step` or `streaming` `Message` entry in place by `entry_id`
    /// (so `LiveView` `ordered_list` diffs emit a clean in-place replace splice).
    pub fn upsert_entry(
        &mut self,
        entry_id: &str,
        actor_id: &str,
        text: Option<String>,
        step: Option<RoomStepMeta>,
        streaming: Option<bool>,
        now_ms: u64,
    ) -> Result<RoomMessage, String> {
        let entry = self
            .messages
            .iter_mut()
            .find(|m| m.id == entry_id)
            .ok_or_else(|| format!("Room entry \"{entry_id}\" not found."))?;
        if entry.actor.id != actor_id {
            return Err(format!(
                "Only author \"{}\" may update entry \"{entry_id}\".",
                entry.actor.id
            ));
        }
        if entry.kind != RoomEntryKind::Step && !entry.streaming {
            return Err(format!(
                "Room entry \"{entry_id}\" is finalized and immutable."
            ));
        }
        if let Some(t) = text {
            entry.text = t;
        }
        if let Some(s) = step {
            entry.step = Some(s);
        }
        if let Some(st) = streaming {
            entry.streaming = st;
        }
        let tid = entry.thread_id.clone();
        let out = entry.clone();
        if let Some(t) = self.threads.get_mut(&tid) {
            t.updated_at_ms = now_ms;
        }
        Ok(out)
    }

    /// Loop-breaker guard (Blueprint §5 & Litmus L9): prevents two delegated/automated participants
    /// from ping-ponging infinitely in a thread without human input.
    pub fn check_delegated_loop_breaker(
        &self,
        thread_id: &str,
        max_consecutive: usize,
    ) -> Result<(), String> {
        let mut consecutive = 0usize;
        for m in self
            .messages
            .iter()
            .rev()
            .filter(|m| m.thread_id == thread_id && m.kind == RoomEntryKind::Message)
        {
            if m.delegated_origin {
                consecutive += 1;
                if consecutive >= max_consecutive {
                    return Err(format!(
                        "Loop breaker: thread \"{thread_id}\" reached {max_consecutive} consecutive delegated replies without human input."
                    ));
                }
            } else {
                break;
            }
        }
        Ok(())
    }

    /// Automatically re-attach orphaned HTML pin anchors when a deleted node is restored via undo
    /// or a structural `idRemap` maps its `source_id_hint`.
    pub fn reattach_or_remap_anchors(
        &mut self,
        rel_file: &str,
        present_source_ids: &HashSet<String>,
        id_remap: &BTreeMap<String, String>,
        now_ms: u64,
    ) -> bool {
        let clean = rel_file.trim_start_matches('/').trim_start_matches("pc/");
        let mut changed = false;
        for thread in self.threads.values_mut() {
            if let Some(ThreadAnchor::Html {
                ref file,
                ref mut source_id_hint,
                ref mut orphaned,
                ..
            }) = thread.anchor
            {
                let f_clean = file.trim_start_matches('/').trim_start_matches("pc/");
                if f_clean != clean {
                    continue;
                }
                if let Some(ref mut sid) = source_id_hint {
                    if let Some(next) = id_remap.get(sid.as_str()) {
                        *sid = next.clone();
                        changed = true;
                    }
                    let exists = present_source_ids.contains(sid.as_str());
                    if *orphaned && exists {
                        *orphaned = false;
                        thread.updated_at_ms = now_ms;
                        changed = true;
                    } else if !*orphaned && !exists && !present_source_ids.is_empty() {
                        *orphaned = true;
                        thread.updated_at_ms = now_ms;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// Atomically update thread status (`Open` / `Resolved`) with optional CAS on `expected_version`.
    pub fn set_thread_status(
        &mut self,
        thread_id: &str,
        status: ThreadStatus,
        expected_version: Option<u64>,
        now_ms: u64,
    ) -> Result<RoomThread, String> {
        let thread = self
            .threads
            .get_mut(thread_id)
            .ok_or_else(|| format!("Thread \"{thread_id}\" not found."))?;
        if let Some(exp) = expected_version {
            if thread.version != exp {
                return Err(format!(
                    "Thread \"{thread_id}\" version conflict (expected {exp}, current {}).",
                    thread.version
                ));
            }
        }
        thread.status = status;
        thread.version = thread.version.saturating_add(1);
        thread.updated_at_ms = now_ms;
        Ok(thread.clone())
    }

    /// Project all threads with live `active_claim`, `active_participants`, `entry_count`, and
    /// `last_entry_preview` hydrated on read (never stale on disconnect).
    pub fn project_threads(
        &self,
        status_filter: Option<ThreadStatus>,
        leases: &[FieldLease],
        now_ms: u64,
    ) -> Vec<RoomThread> {
        self.project_threads_with_roster(status_filter, leases, None, now_ms)
    }

    pub fn project_threads_with_roster(
        &self,
        status_filter: Option<ThreadStatus>,
        leases: &[FieldLease],
        roster: Option<&SessionRoster>,
        now_ms: u64,
    ) -> Vec<RoomThread> {
        let mut out: Vec<RoomThread> = self
            .threads
            .values()
            .filter(|t| status_filter.map(|s| t.status == s).unwrap_or(true))
            .map(|t| {
                let mut cloned = t.clone();
                let path = FieldPath::room_thread(&t.id);
                cloned.active_claim = leases
                    .iter()
                    .find(|l| {
                        l.path == path && (l.expires_at_ms == 0 || now_ms < l.expires_at_ms)
                    })
                    .map(|l| ThreadClaimView {
                        holder: l.holder.clone(),
                        session_id: l.session_id.clone(),
                        lease_id: l.id.clone(),
                        lease_token: l.lease_token,
                        expires_at_ms: l.expires_at_ms,
                    });
                cloned.active_participants = roster
                    .map(|r| r.active_for_thread(&t.id))
                    .unwrap_or_default();
                let mut count = 0usize;
                let mut last: Option<&RoomMessage> = None;
                for m in &self.messages {
                    if m.thread_id == t.id {
                        count += 1;
                        last = Some(m);
                    }
                }
                cloned.entry_count = count;
                cloned.last_entry_preview = last.map(|m| ThreadEntryPreview {
                    id: m.id.clone(),
                    actor_name: m.actor.name.clone(),
                    kind: m.kind,
                    text: m.text.chars().take(120).collect(),
                    at_ms: m.at_ms,
                });
                cloned
            })
            .collect();
        out.sort_by(|a, b| {
            let a_main = a.id == MAIN_THREAD_ID;
            let b_main = b.id == MAIN_THREAD_ID;
            b_main
                .cmp(&a_main)
                .then_with(|| a.created_at_ms.cmp(&b.created_at_ms))
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    pub fn messages_for(&self, thread_id: Option<&str>) -> Vec<RoomMessage> {
        match thread_id {
            Some(tid) if !tid.trim().is_empty() => self
                .messages
                .iter()
                .filter(|m| m.thread_id == tid)
                .cloned()
                .collect(),
            _ => self.messages.clone(),
        }
    }

    pub fn open_anchored_thread_count(&self) -> usize {
        self.threads
            .values()
            .filter(|t| t.anchor.is_some() && t.status == ThreadStatus::Open)
            .count()
    }

    /// Re-hydrate RoomState from legacy `conversations/<thread>.jsonl` maps.
    pub fn hydrate_from_legacy(&mut self, logs: &BTreeMap<String, Vec<ConversationMessage>>) {
        let now = now_epoch_ms();
        for (thread_id, msgs) in logs {
            for m in msgs {
                let rm = RoomMessage::from_legacy(thread_id, m);
                self.append_message(rm, now);
            }
        }
        self.ensure_main_thread(now);
    }

    /// Encode threads JSON + messages JSONL for `.dotproj` archive or disk persistence.
    pub fn encode_threads_json(&self) -> Result<Vec<u8>, String> {
        let list: Vec<&RoomThread> = self.threads.values().collect();
        serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())
    }

    pub fn encode_messages_jsonl(&self) -> Result<Vec<u8>, String> {
        let mut out = String::new();
        for msg in &self.messages {
            let line = serde_json::to_string(msg).map_err(|e| e.to_string())?;
            out.push_str(&line);
            out.push('\n');
        }
        Ok(out.into_bytes())
    }

    pub fn hydrate_from_encoded(&mut self, threads_json: Option<&str>, messages_jsonl: Option<&str>) {
        let now = now_epoch_ms();
        if let Some(raw) = threads_json {
            if let Ok(list) = serde_json::from_str::<Vec<RoomThread>>(raw) {
                for mut t in list {
                    t.active_claim = None;
                    self.threads.insert(t.id.clone(), t);
                }
            }
        }
        if let Some(raw) = messages_jsonl {
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                if let Ok(msg) = serde_json::from_str::<RoomMessage>(line) {
                    self.append_message(msg, now);
                }
            }
        }
        self.ensure_main_thread(now);
    }

    /// Persist `room/threads.json` and `room/messages.jsonl` durably inside an exploded `.dotproj` folder.
    pub fn persist_to_dotproj_dir(&self, project_dir: &Path) -> Result<(), String> {
        if !project_dir.is_dir() || !project_dir.join("project.json").is_file() {
            return Ok(());
        }
        let room_dir = project_dir.join("room");
        fs::create_dir_all(&room_dir).map_err(|e| e.to_string())?;
        let threads_bytes = self.encode_threads_json()?;
        let messages_bytes = self.encode_messages_jsonl()?;
        fs::write(room_dir.join("threads.json"), threads_bytes).map_err(|e| e.to_string())?;
        fs::write(room_dir.join("messages.jsonl"), messages_bytes).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_from_dotproj_dir(&mut self, project_dir: &Path) {
        if !project_dir.is_dir() {
            return;
        }
        let room_dir = project_dir.join("room");
        let threads_raw = fs::read_to_string(room_dir.join("threads.json")).ok();
        let messages_raw = fs::read_to_string(room_dir.join("messages.jsonl")).ok();
        if threads_raw.is_some() || messages_raw.is_some() {
            self.hydrate_from_encoded(threads_raw.as_deref(), messages_raw.as_deref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_messages_are_idempotent_by_id_and_never_collide() {
        let mut room = RoomState::new();
        let actor = Actor::new("human:craig", ParticipantKind::Human, "Craig");
        let (m1, ins1) = room.append_message(
            RoomMessage {
                id: "op-1".to_string(),
                thread_id: "main".to_string(),
                actor: actor.clone(),
                kind: RoomEntryKind::Message,
                text: "Hello room".to_string(),
                at_ms: 100,
                client_msg_id: None,
                tx_id: None,
                tx_group_id: None,
                rev: Some(1),
                step: None,
                streaming: false,
                refs: Vec::new(),
                mentions: Vec::new(),
                delegated_origin: false,
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                quick_replies: Vec::new(),
            },
            100,
        );
        let (m2, ins2) = room.append_message(
            RoomMessage {
                id: "op-1".to_string(),
                thread_id: "main".to_string(),
                actor,
                kind: RoomEntryKind::Message,
                text: "Duplicate retry".to_string(),
                at_ms: 105,
                client_msg_id: None,
                tx_id: None,
                tx_group_id: None,
                rev: Some(1),
                step: None,
                streaming: false,
                refs: Vec::new(),
                mentions: Vec::new(),
                delegated_origin: false,
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                quick_replies: Vec::new(),
            },
            105,
        );
        assert!(ins1);
        assert!(!ins2);
        assert_eq!(m1.text, m2.text);
        assert_eq!(room.messages.len(), 1);
    }

    #[test]
    fn thread_status_uses_version_cas_and_projects_live_reconciler_lease() {
        let mut room = RoomState::new();
        let actor = Actor::new("human:craig", ParticipantKind::Human, "Craig");
        let t = room.create_thread(
            Some("pin-1".to_string()),
            Some(ThreadAnchor::Html {
                file: "studio-showcase.pc".to_string(),
                component: "HomeGalleryCanvas".to_string(),
                source_id_hint: Some("abc-1".to_string()),
                instance_path: Some("frame:4".to_string()),
                local_uv: [0.5, 0.25],
                world_fallback: [320.0, 540.0],
                orphaned: false,
            }),
            actor,
            1_000,
        );
        assert_eq!(t.version, 1);

        let lease = FieldLease {
            id: "lease-1".to_string(),
            path: FieldPath::room_thread("pin-1"),
            holder: "mcp:antigravity".to_string(),
            session_id: Some("sess-1".to_string()),
            channel_id: Some("ch-1".to_string()),
            lease_token: 7,
            expires_at_ms: 5_000,
            deferred: Vec::new(),
        };
        let projected = room.project_threads(Some(ThreadStatus::Open), &[lease], 2_000);
        let pin = projected.iter().find(|x| x.id == "pin-1").unwrap();
        assert_eq!(pin.active_claim.as_ref().unwrap().lease_token, 7);

        // Wrong CAS version must fail
        assert!(room
            .set_thread_status("pin-1", ThreadStatus::Resolved, Some(99), 2_100)
            .is_err());
        let resolved = room
            .set_thread_status("pin-1", ThreadStatus::Resolved, Some(1), 2_100)
            .unwrap();
        assert_eq!(resolved.status, ThreadStatus::Resolved);
        assert_eq!(resolved.version, 2);
    }
}
