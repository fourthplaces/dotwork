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
    /// Read-only observer — strictly read/inspect/observe tools (zero thread or document mutations).
    Viewer,
    /// Autonomous agent reacting to room comments / chat — allowed to read, select, observe,
    /// edit `.pc`, propose variations, and reply/resolve threads, while privileged tools
    /// (`dotwork_write_code`, `session_delete`, arbitrary GitHub issue filing) require approval.
    ScopedAgent,
}

impl ToolPolicy {
    pub fn allows_tool(self, tool_name: &str) -> bool {
        if let Some(cap) = dotwork_mcp_schema::coding_tool_capability(tool_name) {
            use dotwork_mcp_schema::ToolCapability;
            return match self {
                ToolPolicy::Owner | ToolPolicy::Editor => true,
                ToolPolicy::Commenter => {
                    matches!(cap, ToolCapability::Read | ToolCapability::Comment)
                }
                ToolPolicy::Viewer => matches!(cap, ToolCapability::Read),
                ToolPolicy::ScopedAgent => matches!(
                    cap,
                    ToolCapability::Read | ToolCapability::Comment | ToolCapability::EditUi
                ),
            };
        }
        match self {
            ToolPolicy::Owner => true,
            ToolPolicy::Editor => !matches!(
                tool_name,
                "session_delete" | "designer_turn" | "session_designer_turn"
            ),
            ToolPolicy::Commenter => matches!(
                tool_name,
                "dotwork_capabilities"
                    | "dotwork_project_config"
                    | "sessions_list"
                    | "feedback_list"
                    | "session_snapshot"
                    | "session_observe"
                    | "session_brief"
                    | "session_select"
                    | "session_point"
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
                    | "dotwork_history_beats"
                    | "dotwork_history_element_beats"
                    | "dotwork_take_overlap"
                    | "dotwork_inspect_impact"
                    | "project_list_sources"
                    | "project_conversation_read"
                    | "room_thread_list"
                    | "room_thread_create"
                    | "room_message_post"
                    | "room_thread_resolve"
                    | "room_wait"
            ),
            // M28 (`P0-04`): Strictly read-only Viewer policy matching HTTP & `/channel` `ChannelPolicy::Viewer`.
            ToolPolicy::Viewer => matches!(
                tool_name,
                "dotwork_capabilities"
                    | "dotwork_project_config"
                    | "sessions_list"
                    | "feedback_list"
                    | "session_snapshot"
                    | "session_observe"
                    | "session_brief"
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
                    | "dotwork_history_beats"
                    | "dotwork_history_element_beats"
                    | "dotwork_take_overlap"
                    | "dotwork_inspect_impact"
                    | "project_list_sources"
                    | "project_conversation_read"
                    | "room_thread_list"
                    | "room_wait"
            ),
            // Strict explicit allowlist (replaces leaky denylist so arbitrary code writes,
            // workspace transactions, engine scaffolding, take commits, and external gh filing
            // cannot bypass `ScopedAgent` containment).
            ToolPolicy::ScopedAgent => matches!(
                tool_name,
                // Read / observation / inspection
                "dotwork_capabilities"
                    | "sessions_list"
                    | "session_brief"
                    | "session_observe"
                    | "session_select"
                    | "session_point"
                    | "session_watch_motion"
                    | "session_sweep_driver"
                    | "session_simulate_input"
                    | "session_snapshot"
                    | "session_pc_outline"
                    | "session_pc_interface"
                    | "session_pc_eval"
                    | "dotwork_pc_outline"
                    | "dotwork_pc_interface"
                    | "dotwork_pc_inspect"
                    | "dotwork_pc_find"
                    | "dotwork_pc_read_component"
                    | "dotwork_pc_compile"
                    | "paperclip_verify"
                    | "dotwork_target_schemas"
                    | "dotwork_engine_spec"
                    | "dotwork_workspace_docs"
                    | "dotwork_workspace_read"
                    | "dotwork_history_beats"
                    | "dotwork_history_element_beats"
                    | "dotwork_take_overlap"
                    | "dotwork_inspect_impact"
                    | "dotwork_live_draft_status"
                    | "project_list_sources"
                    | "project_conversation_read"
                    | "session_vision"
                    | "session_pipelines"
                    | "feedback_list"
                    // Safe UI-scoped mutations & variations
                    | "session_mutate"
                    | "session_revert_tx"
                    | "session_set_params"
                    | "session_set_roles"
                    | "session_select_trigger"
                    | "session_fire_cue"
                    | "session_undo"
                    | "session_redo"
                    | "session_propose_variations"
                    | "session_preview_variation"
                    | "session_apply_variation"
                    | "session_discard_variations"
                    | "dotwork_pc_stream"
                    | "dotwork_pc_mutate"
                    | "dotwork_pc_refactor"
                    | "dotwork_upsert_ui_slices"
                    | "dotwork_shotgun"
                    | "project_write_pc"
                    | "dotwork_craft_medium"
                    | "session_paint_asset"
                    // Room & collaboration
                    | "room_thread_list"
                    | "room_thread_create"
                    | "room_message_post"
                    | "room_thread_claim"
                    | "room_thread_resolve"
                    | "room_wait"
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
    pub principal_kind: collab_guard::PrincipalKind,
    pub on_behalf_of: Option<String>,
    /// Optional stable Studio `windowId` paired with this caller (from `X-Dotwork-Window` or derived
    /// opaquely from `Mcp-Session-Id`) so multi-window steering stays strictly isolated.
    pub window_id: Option<String>,
    /// Active MCP wire profile (`Coding` default | `Studio` opt-in).
    pub profile: dotwork_mcp_schema::ToolProfile,
}

impl CallContext {
    pub fn local_human() -> Self {
        Self {
            actor: Actor::new("human:designer", ParticipantKind::Human, "Designer"),
            connection_id: "local-studio".to_string(),
            policy: ToolPolicy::Owner,
            expected_rev: None,
            principal_kind: collab_guard::PrincipalKind::Human,
            on_behalf_of: None,
            window_id: None,
            profile: dotwork_mcp_schema::ToolProfile::Coding,
        }
    }

    pub fn chat_agent(turn_id: impl Into<String>, policy: ToolPolicy) -> Self {
        let turn = turn_id.into();
        Self {
            actor: Actor::new("agent:chat", ParticipantKind::Agent, "Chat Designer"),
            connection_id: format!("chat-turn:{turn}"),
            policy,
            expected_rev: None,
            principal_kind: collab_guard::PrincipalKind::PersonalAgent,
            on_behalf_of: Some("p:local-owner".to_string()),
            window_id: None,
            profile: dotwork_mcp_schema::ToolProfile::Coding,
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
            principal_kind: collab_guard::PrincipalKind::PersonalAgent,
            on_behalf_of: Some("p:local-owner".to_string()),
            window_id: None,
            profile: dotwork_mcp_schema::ToolProfile::Coding,
        }
    }

    pub fn with_window_id(mut self, window_id: Option<String>) -> Self {
        self.window_id = window_id
            .as_deref()
            .and_then(crate::channel::sanitize_window_id);
        self
    }

    pub fn with_profile(mut self, profile: dotwork_mcp_schema::ToolProfile) -> Self {
        self.profile = profile;
        self
    }

    /// Applies a verified [`collab_guard::ProxyPrincipal`] to this MCP/transport context so
    /// requester-scoped steering (`session_point`), FieldLock ownership (`actor.id`), and tool
    /// policies honor the transport-verified `PrincipalKind`, `principal_id`, and `on_behalf_of`.
    pub fn with_proxy_principal(mut self, proxy: &collab_guard::ProxyPrincipal) -> Self {
        use collab_guard::{PrincipalKind, ProxyRole};
        let verified_id = crate::channel_routes::dotwork_principal_id(&proxy.principal_id);
        if !verified_id.trim().is_empty() {
            self.actor.id = verified_id.clone();
        }
        match proxy.kind {
            PrincipalKind::Human => {
                // An MCP agent proxied inside a specific human's session acts on behalf of that human.
                self.principal_kind = PrincipalKind::PersonalAgent;
                self.on_behalf_of = Some(crate::channel_routes::dotwork_principal_id(&proxy.principal_id));
                self.policy = match proxy.role {
                    ProxyRole::Owner => ToolPolicy::Owner,
                    ProxyRole::Collaborator => ToolPolicy::Editor,
                    ProxyRole::Viewer | ProxyRole::Agent => ToolPolicy::Viewer,
                };
            }
            PrincipalKind::PersonalAgent => {
                self.principal_kind = PrincipalKind::PersonalAgent;
                self.on_behalf_of = proxy
                    .on_behalf_of
                    .as_deref()
                    .map(crate::channel_routes::dotwork_principal_id);
                self.policy = match proxy.role {
                    ProxyRole::Viewer => ToolPolicy::Viewer,
                    _ => ToolPolicy::ScopedAgent,
                };
            }
            PrincipalKind::ServiceAgent => {
                self.principal_kind = PrincipalKind::ServiceAgent;
                self.on_behalf_of = None;
                self.policy = match proxy.role {
                    ProxyRole::Viewer => ToolPolicy::Viewer,
                    _ => ToolPolicy::ScopedAgent,
                };
            }
        }
        self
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_file: Option<String>,
        #[serde(default)]
        component: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_id_hint: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instance_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        element_label: Option<String>,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        element_label: Option<String>,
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

/// Content-addressed attachment reference — 1:1 wire-isomorphic with Mothership's `BlobRef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobRef {
    pub sha256: String,
    pub media_type: String,
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PromptKind {
    #[default]
    SingleSelect,
    MultiSelect,
    Confirm,
    Slider,
    Palette,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swatch: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blob: Option<BlobRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptSliderSpec {
    pub min: f64,
    pub max: f64,
    #[serde(default = "default_slider_step")]
    pub step: f64,
    pub default_value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_label: Option<String>,
}

fn default_slider_step() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptAnswer {
    pub answered_by: String,
    pub actor_name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryItem {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blob: Option<BlobRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_ref: Option<String>,
}

/// Optional rich interactive UI blocks carried on any `RoomMessage` (always paired with plain `text`
/// fallback so simpler surfaces like Omono or CLI degrade gracefully).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MessageBlock {
    #[serde(rename_all = "camelCase")]
    Attachment { blob: BlobRef, #[serde(default, skip_serializing_if = "Option::is_none")] intent: Option<String> },
    #[serde(rename_all = "camelCase")]
    Prompt {
        prompt_id: String,
        #[serde(default)]
        kind: PromptKind,
        question: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        #[serde(default)]
        multi_select: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        options: Vec<PromptOption>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slider: Option<PromptSliderSpec>,
        #[serde(default)]
        allow_custom: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        default_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer: Option<PromptAnswer>,
        #[serde(default)]
        superseded: bool,
    },
    #[serde(rename_all = "camelCase")]
    Gallery {
        gallery_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default)]
        items: Vec<GalleryItem>,
        #[serde(default)]
        selectable: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Filmstrip {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default)]
        frames: Vec<BlobRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Doodle {
        doodle_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default)]
        strokes: Vec<crate::doodle::DoodleStroke>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blob: Option<BlobRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        document: Option<String>,
    },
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
    /// Per-participant read watermarks (`principalId -> lastSeenEntryId`) for "Seen by" & unread badges.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub read_cursors: BTreeMap<String, String>,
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
    /// Optional parent entry ID for quote/reply threading (Omono/Mothership parity).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// Optional explicit wake recipients (prevents broadcast storms in multi-participant rooms).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<String>,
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
    /// Content-addressed binary/image/PDF/audio attachments (Mothership `BlobRef` parity).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<BlobRef>,
    /// Optional typed interactive UI blocks (`Prompt`, `Gallery`, `Filmstrip`, `Attachment`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<MessageBlock>,
    /// Server-attested `WorkspaceChannel` sessionId of the author (used for requester-scoped pointing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_session_id: Option<String>,
    /// Emoji reactions (`emoji -> sorted participant IDs`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reactions: BTreeMap<String, Vec<String>>,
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
            reply_to: None,
            to: Vec::new(),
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
            attachments: Vec::new(),
            blocks: Vec::new(),
            author_session_id: None,
            reactions: BTreeMap::new(),
        }
    }
}

/// Complete Room thread + append-only message state held by each live `Session`.
#[derive(Debug, Clone)]
pub struct RoomState {
    pub threads: BTreeMap<String, RoomThread>,
    pub messages: Vec<RoomMessage>,
    seen_message_ids: HashSet<String>,
    /// Epoch timestamp of the latest non-text human interaction (e.g. canvas doodle stroke,
    /// prompt answer, or gallery selection) so visual-only workflows reset the loop breaker.
    last_human_input_ms: u64,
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
            last_human_input_ms: 0,
        };
        s.ensure_main_thread(now_epoch_ms());
        s
    }

    /// Record a direct human interaction on the canvas or room (doodle stroke, prompt answer, etc.)
    /// so delegated agents reacting to visual input do not trip the consecutive-reply loop breaker.
    pub fn note_human_input(&mut self, now_ms: u64) {
        self.last_human_input_ms = self.last_human_input_ms.max(now_ms);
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
                read_cursors: BTreeMap::new(),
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
            read_cursors: BTreeMap::new(),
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

    /// Return the server-attested `(author_principal_id, author_session_id)` of the latest human
    /// message in `thread_id` within `freshness_ms` (used for thread-scoped shared-agent pointing).
    pub fn latest_human_asker(
        &self,
        thread_id: &str,
        now_ms: u64,
        freshness_ms: u64,
    ) -> Option<(String, Option<String>)> {
        self.messages
            .iter()
            .rev()
            .find(|m| {
                m.thread_id == thread_id
                    && m.kind == RoomEntryKind::Message
                    && m.actor.kind == ParticipantKind::Human
                    && !m.delegated_origin
                    && now_ms.saturating_sub(m.at_ms) <= freshness_ms
            })
            .map(|m| (m.actor.id.clone(), m.author_session_id.clone()))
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
            if self.last_human_input_ms > 0 && m.at_ms < self.last_human_input_ms {
                break;
            }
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

    /// Record a deterministic first-wins answer on a `MessageBlock::Prompt` inside `entry_id`.
    /// Returns `(updated_entry, human_readable_summary)` so callers can also append a plain-text
    /// reply for agents that only read plain text.
    #[allow(clippy::too_many_arguments)]
    pub fn answer_prompt(
        &mut self,
        entry_id: &str,
        prompt_id: &str,
        answered_by: &str,
        actor_name: &str,
        selected_ids: Vec<String>,
        value: Option<f64>,
        note: Option<String>,
        now_ms: u64,
    ) -> Result<(RoomMessage, String), String> {
        let msg = self
            .messages
            .iter_mut()
            .find(|m| m.id == entry_id)
            .ok_or_else(|| format!("Entry \"{entry_id}\" not found."))?;
        let mut summary = String::new();
        let mut found = false;
        for block in &mut msg.blocks {
            if let MessageBlock::Prompt {
                prompt_id: pid,
                question,
                options,
                answer,
                superseded,
                ..
            } = block
            {
                if pid != prompt_id {
                    continue;
                }
                found = true;
                if *superseded {
                    return Err(format!("Prompt \"{prompt_id}\" has been superseded."));
                }
                if let Some(existing) = answer.as_ref() {
                    return Err(format!(
                        "Prompt \"{prompt_id}\" already answered by {}.",
                        existing.actor_name
                    ));
                }
                let labels: Vec<String> = selected_ids
                    .iter()
                    .map(|sid| {
                        options
                            .iter()
                            .find(|o| o.id == *sid)
                            .map(|o| o.label.clone())
                            .unwrap_or_else(|| sid.clone())
                    })
                    .collect();
                let mut parts = Vec::new();
                if !labels.is_empty() {
                    parts.push(labels.join(", "));
                }
                if let Some(v) = value {
                    parts.push(format!("{v}"));
                }
                if let Some(ref n) = note {
                    let trimmed = n.trim();
                    if !trimmed.is_empty() {
                        parts.push(trimmed.to_string());
                    }
                }
                if parts.is_empty() {
                    return Err("Prompt answer must include selectedIds, value, or note.".to_string());
                }
                summary = format!("{question}: {}", parts.join(" · "));
                *answer = Some(PromptAnswer {
                    answered_by: answered_by.to_string(),
                    actor_name: actor_name.to_string(),
                    selected_ids,
                    value,
                    note,
                    at_ms: now_ms,
                });
                break;
            }
        }
        if !found {
            return Err(format!(
                "Prompt \"{prompt_id}\" not found on entry \"{entry_id}\"."
            ));
        }
        let cloned = msg.clone();
        if let Some(t) = self.threads.get_mut(&cloned.thread_id) {
            t.updated_at_ms = now_ms;
        }
        Ok((cloned, summary))
    }

    /// Select an item inside a `MessageBlock::Gallery` on `entry_id`.
    pub fn select_gallery_item(
        &mut self,
        entry_id: &str,
        gallery_id: &str,
        item_id: &str,
        now_ms: u64,
    ) -> Result<RoomMessage, String> {
        let msg = self
            .messages
            .iter_mut()
            .find(|m| m.id == entry_id)
            .ok_or_else(|| format!("Entry \"{entry_id}\" not found."))?;
        let mut found = false;
        for block in &mut msg.blocks {
            if let MessageBlock::Gallery {
                gallery_id: gid,
                items,
                selected_id,
                ..
            } = block
            {
                if gid != gallery_id {
                    continue;
                }
                if !items.iter().any(|i| i.id == item_id) {
                    return Err(format!("Gallery item \"{item_id}\" not found."));
                }
                *selected_id = Some(item_id.to_string());
                found = true;
                break;
            }
        }
        if !found {
            return Err(format!(
                "Gallery \"{gallery_id}\" not found on entry \"{entry_id}\"."
            ));
        }
        let cloned = msg.clone();
        if let Some(t) = self.threads.get_mut(&cloned.thread_id) {
            t.updated_at_ms = now_ms;
        }
        Ok(cloned)
    }

    /// Toggle an emoji reaction for `principal_id` on `entry_id`.
    pub fn toggle_reaction(
        &mut self,
        entry_id: &str,
        emoji: &str,
        principal_id: &str,
        remove_only: Option<bool>,
        now_ms: u64,
    ) -> Result<RoomMessage, String> {
        let clean: String = emoji.trim().chars().take(16).collect();
        if clean.is_empty() {
            return Err("Reaction emoji cannot be empty.".to_string());
        }
        let msg = self
            .messages
            .iter_mut()
            .find(|m| m.id == entry_id)
            .ok_or_else(|| format!("Entry \"{entry_id}\" not found."))?;
        let list = msg.reactions.entry(clean.clone()).or_default();
        let has = list.iter().any(|id| id == principal_id);
        match (remove_only, has) {
            (Some(true), true) | (None, true) => {
                list.retain(|id| id != principal_id);
            }
            (Some(false), false) | (None, false) => {
                list.push(principal_id.to_string());
                list.sort();
            }
            _ => {}
        }
        if list.is_empty() {
            msg.reactions.remove(&clean);
        }
        let cloned = msg.clone();
        if let Some(t) = self.threads.get_mut(&cloned.thread_id) {
            t.updated_at_ms = now_ms;
        }
        Ok(cloned)
    }

    /// Record a participant's read watermark on `thread_id` (enables "Seen by" & unread badges).
    pub fn mark_read(
        &mut self,
        thread_id: &str,
        principal_id: &str,
        last_entry_id: &str,
        now_ms: u64,
    ) -> Result<BTreeMap<String, String>, String> {
        let tid = if thread_id.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread_id.trim()
        };
        if tid == MAIN_THREAD_ID {
            self.ensure_main_thread(now_ms);
        }
        let thread = self
            .threads
            .get_mut(tid)
            .ok_or_else(|| format!("Thread \"{tid}\" not found."))?;
        thread
            .read_cursors
            .insert(principal_id.to_string(), last_entry_id.trim().to_string());
        Ok(thread.read_cursors.clone())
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
                ref source_file,
                ref mut source_id_hint,
                ref mut orphaned,
                ..
            }) = thread.anchor
            {
                let target_file = source_file.as_deref().unwrap_or(file.as_str());
                let f_clean = target_file.trim_start_matches('/').trim_start_matches("pc/");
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
        // Single O(M) pre-pass over `self.messages` instead of O(T * M) nested scanning.
        let mut msg_stats: std::collections::HashMap<&str, (usize, &RoomMessage)> =
            std::collections::HashMap::with_capacity(self.threads.len());
        for m in &self.messages {
            msg_stats
                .entry(m.thread_id.as_str())
                .and_modify(|(count, last)| {
                    *count += 1;
                    *last = m;
                })
                .or_insert((1, m));
        }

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
                let (count, last) = msg_stats
                    .get(t.id.as_str())
                    .map(|&(c, m)| (c, Some(m)))
                    .unwrap_or((0, None));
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

    /// Project legacy `conversations/<thread>.jsonl` maps directly from `RoomState` (single SSOT,
    /// zero dual-write mirror on `Session`) for backward-compatible `.dotproj` archive export.
    pub fn to_legacy_conversations(&self) -> BTreeMap<String, Vec<ConversationMessage>> {
        let mut out: BTreeMap<String, Vec<ConversationMessage>> = BTreeMap::new();
        for msg in &self.messages {
            out.entry(msg.thread_id.clone())
                .or_default()
                .push(msg.to_legacy_conversation_message());
        }
        out
    }

    /// O(M) thread summary `(thread_id, count, last_at_ms)` projected directly from `RoomState`.
    pub fn legacy_conversation_summary(&self) -> Vec<(String, usize, Option<u64>)> {
        let mut stats: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
        for msg in &self.messages {
            stats
                .entry(msg.thread_id.as_str())
                .and_modify(|(count, last_at)| {
                    *count += 1;
                    *last_at = msg.at_ms;
                })
                .or_insert((1, msg.at_ms));
        }
        stats
            .into_iter()
            .map(|(thread, (count, last_at))| (thread.to_string(), count, Some(last_at)))
            .collect()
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
            match serde_json::from_str::<Vec<RoomThread>>(raw) {
                Ok(list) => {
                    for mut t in list {
                        t.active_claim = None;
                        self.threads.insert(t.id.clone(), t);
                    }
                }
                Err(err) => {
                    eprintln!(
                        "[dotwork-server] Warning: failed to parse room/threads.json (reconstructing from messages): {err}"
                    );
                }
            }
        }
        if let Some(raw) = messages_jsonl {
            for (line_no, line) in raw.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<RoomMessage>(line) {
                    Ok(msg) => {
                        self.append_message(msg, now);
                    }
                    Err(err) => {
                        eprintln!(
                            "[dotwork-server] Warning: skipped corrupt room/messages.jsonl line {}: {err}",
                            line_no + 1
                        );
                    }
                }
            }
        }
        self.ensure_main_thread(now);
    }

    /// Persist `room/threads.json` and `room/messages.jsonl` atomically (temp-file + rename)
    /// inside an exploded `.dotproj` folder so crashes never tear room logs.
    pub fn persist_to_dotproj_dir(&self, project_dir: &Path) -> Result<(), String> {
        static ROOM_TMP_SEQ: AtomicU64 = AtomicU64::new(1);
        if !project_dir.is_dir() || !project_dir.join("project.json").is_file() {
            return Ok(());
        }
        let room_dir = project_dir.join("room");
        fs::create_dir_all(&room_dir).map_err(|e| e.to_string())?;
        let threads_bytes = self.encode_threads_json()?;
        let messages_bytes = self.encode_messages_jsonl()?;
        let write_atomic = |name: &str, bytes: &[u8]| -> Result<(), String> {
            let dst = room_dir.join(name);
            let seq = ROOM_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp = room_dir.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
            if let Err(e) = fs::write(&tmp, bytes) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("write {}: {e}", tmp.display()));
            }
            if let Err(e) = fs::rename(&tmp, &dst) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("rename {} -> {}: {e}", tmp.display(), dst.display()));
            }
            Ok(())
        };
        // Write messages before threads metadata so threads never reference absent messages.
        write_atomic("messages.jsonl", &messages_bytes)?;
        write_atomic("threads.json", &threads_bytes)?;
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
                reply_to: None,
                to: Vec::new(),
                attachments: Vec::new(),
                blocks: Vec::new(),
                author_session_id: None,
                reactions: BTreeMap::new(),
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
                reply_to: None,
                to: Vec::new(),
                attachments: Vec::new(),
                blocks: Vec::new(),
                author_session_id: None,
                reactions: BTreeMap::new(),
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
                source_file: None,
                component: "HomeGalleryCanvas".to_string(),
                source_id_hint: Some("abc-1".to_string()),
                instance_path: Some("frame:4".to_string()),
                element_label: None,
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
