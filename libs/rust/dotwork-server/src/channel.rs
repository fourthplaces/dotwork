//! Participant-neutral Workspace Channel gatekeeper (`Principal → Session → Channel`),
//! localhost threat-model guards, content-addressed raster avatar store, and Volatile
//! Presence switchboard.
//!
//! Implements Normative Specs 2 & 3 from `docs/multiplayer-studio-blueprint.md`:
//! - Zero concept of an "agent" inside the core: only `Principal` (with optional server-attested
//!   `onBehalfOf`), resumable `ParticipantSession` (owning leases & undo across 15s grace
//!   suspensions), and transient `Channel` sockets.
//! - Localhost security gate: strict `Host` validation, WS `Origin` allowlist, and optional
//!   per-launch bearer token for non-browser clients.
//! - Safe raster-only avatars: SVG and remote `https://` URLs are rejected; uploaded PNG/JPEG/WebP
//!   is validated against decompression bombs, resized to ≤128×128, re-encoded to PNG, and addressed
//!   by SHA-256 `avatarHash`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::Cursor as IoCursor;
use std::sync::atomic::{AtomicU64, Ordering};
use parking_lot::RwLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::observe::{
    ActivityStatus, ParticipantActivity, ParticipantKind, ParticipantPresence, StudioFocus,
};

pub const CHANNEL_PROTOCOL_VERSION: u32 = 1;
pub const DEFAULT_SUSPEND_GRACE_MS: u64 = 15_000;
pub const STATELESS_IDLE_DECAY_MS: u64 = 30_000;
pub const STATELESS_EVICT_TTL_MS: u64 = 90_000;
pub const MAX_AVATAR_UPLOAD_BYTES: usize = 512 * 1024;
pub const MAX_AVATAR_INPUT_DIM: u32 = 4096;
pub const MAX_AVATAR_OUTPUT_DIM: u32 = 128;
pub const MAX_AVATAR_ENTRIES: usize = 512;
pub const MAX_BLOB_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_BLOB_ENTRIES: usize = 512;
pub const MAX_RATE_BUCKETS: usize = 4096;
pub const MAX_DURABLE_REPLAY_EVENTS: usize = 512;
pub const MAX_CHANNEL_GRANTS: usize = 2048;
pub const DEFAULT_GRANT_TTL_MS: u64 = 3_600_000;
pub const DEFAULT_TYPING_TTL_MS: u64 = 3_500;
pub const MAX_TYPING_TTL_MS: u64 = 15_000;
pub const DEFAULT_CURSOR_CHAT_TTL_MS: u64 = 6_000;
pub const MAX_CURSOR_CHAT_TTL_MS: u64 = 20_000;
pub const DEFAULT_SPOTLIGHT_TTL_MS: u64 = 4_000;
pub const MAX_SPOTLIGHT_TTL_MS: u64 = 15_000;
pub const DEFAULT_ACTIVITY_TTL_MS: u64 = 30_000;

static NEXT_CHANNEL_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_id(prefix: &str) -> String {
    let seq = NEXT_CHANNEL_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{seq}")
}

fn next_resume_token(session_id: &str, now_ms: u64) -> String {
    let seq = NEXT_CHANNEL_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut hasher = Sha256::new();
    hasher.update(b"dotwork/session-resume/v1:");
    hasher.update(session_id.as_bytes());
    hasher.update(now_ms.to_le_bytes());
    hasher.update(seq.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("rtok_{hex}")
}

/// Server-assigned non-colliding participant accent palette.
const PARTICIPANT_PALETTE: [&str; 10] = [
    "#7dd3fc", // sky
    "#6ee7b7", // emerald
    "#c4b5fd", // violet
    "#fcd34d", // amber
    "#fda4af", // rose
    "#67e8f9", // cyan
    "#a7f3d0", // mint
    "#f9a8d4", // pink
    "#fdba74", // orange
    "#93c5fd", // blue
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ChannelPolicy {
    #[default]
    Owner,
    Editor,
    Commenter,
    Viewer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PrincipalBadge {
    #[default]
    Local,
    Delegated,
    Guest,
    Disk,
}

/// Accountable identity derived strictly at the transport/auth boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Principal {
    pub id: String,
    pub policy: ChannelPolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_behalf_of: Option<String>,
    #[serde(default)]
    pub badge: PrincipalBadge,
}

impl Principal {
    pub fn local_owner(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            policy: ChannelPolicy::Owner,
            on_behalf_of: None,
            badge: PrincipalBadge::Local,
        }
    }

    pub fn delegated(
        id: impl Into<String>,
        on_behalf_of: impl Into<String>,
        policy: ChannelPolicy,
    ) -> Self {
        Self {
            id: id.into(),
            policy,
            on_behalf_of: Some(on_behalf_of.into()),
            badge: PrincipalBadge::Delegated,
        }
    }

    pub fn filesystem() -> Self {
        Self {
            id: "p:filesystem".to_string(),
            policy: ChannelPolicy::Owner,
            on_behalf_of: None,
            badge: PrincipalBadge::Disk,
        }
    }

    pub fn is_delegated(&self) -> bool {
        self.on_behalf_of.is_some() || self.badge == PrincipalBadge::Delegated
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionLifecycleState {
    Connected,
    Suspended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FeedTopic {
    Docs,
    Threads,
    Presence,
    Staging,
}

/// Typed activity scope (replaces overloaded string scopes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ActivityScope {
    #[serde(rename_all = "camelCase")]
    Thread { thread_id: String },
    #[serde(rename_all = "camelCase")]
    Node { document: String, source_id: String },
    #[serde(rename_all = "camelCase")]
    Document { document: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewportState {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorState {
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_true")]
    pub visible: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActivity {
    pub status: ActivityStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<ActivityScope>,
    /// Optional server-enforced expiry timestamp (ms). Non-idle activity auto-decays to `Idle`
    /// after this deadline even if the client disconnects or never clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
}

impl Default for SessionActivity {
    fn default() -> Self {
        Self {
            status: ActivityStatus::Idle,
            label: None,
            scope: None,
            expires_at_ms: None,
        }
    }
}

/// Ephemeral server-TTL typing indicator scoped to any `threadId` (`"main"`, `"pin-..."`, or DM/topic thread).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypingSignal {
    pub thread_id: String,
    pub expires_at_ms: u64,
}

/// Ephemeral Figma-style `/` cursor chat pill attached to a live cursor (auto-expires server-side).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorChatBubble {
    pub text: String,
    pub expires_at_ms: u64,
}

/// Ephemeral canvas spotlight/ping ripple at `(x, y)` on `document` (auto-expires server-side).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasSpotlight {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub expires_at_ms: u64,
}

/// Volatile latest-wins presence frame tagged with `(epoch, baseRev)` for Durable↔Volatile causality.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VolatilePresenceFrame {
    pub epoch: u64,
    pub base_rev: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_document: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<ViewportState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<CursorState>,
    #[serde(default)]
    pub selection: Vec<String>,
    /// Subtle hover target (`sourceId` / `virtId`) on `active_document` before clicking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover_node_id: Option<String>,
    #[serde(default)]
    pub activity: SessionActivity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ghost_tx_id: Option<String>,
    /// Server-managed TTL typing indicator (any `threadId`: `"main"`, stage pin, or messaging thread).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typing: Option<TypingSignal>,
    /// Server-managed TTL ephemeral cursor chat bubble (`/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_chat: Option<CursorChatBubble>,
    /// Server-managed TTL canvas spotlight ping at `(x, y)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spotlight: Option<CanvasSpotlight>,
    /// Session ID this participant is currently following (enables live follower awareness).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub following_session_id: Option<String>,
    /// Live in-progress doodle stroke or motion arrow streamed at 60Hz while drawing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_stroke: Option<crate::doodle::LiveDoodleStroke>,
    #[serde(default)]
    pub updated_at_ms: u64,
}

/// Two-way boolean host surface capability flags advertised in `Welcome.features`.
/// Allows any participant or agent to adapt cleanly across full canvas studios, minimal
/// chat drawers, or plain-text CLIs without host-specific branching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceFeatures {
    pub blocks_attachments: bool,
    pub blocks_quick_replies: bool,
    pub blocks_prompt: bool,
    pub blocks_gallery: bool,
    pub blocks_filmstrip: bool,
    pub blocks_steps: bool,
    pub blocks_revisions: bool,
    pub blocks_reactions: bool,
    pub presence_typing: bool,
    pub presence_cursors: bool,
    pub presence_selections: bool,
    pub presence_hover: bool,
    pub presence_cursor_chat: bool,
    pub presence_spotlights: bool,
    pub presence_follow: bool,
    pub presence_read_receipts: bool,
    pub spatial_doodles: bool,
}

impl Default for SurfaceFeatures {
    fn default() -> Self {
        Self::dotwork_studio()
    }
}

impl SurfaceFeatures {
    /// Full Dotwork Studio feature set advertised by `dotwork-server`.
    pub fn dotwork_studio() -> Self {
        Self {
            blocks_attachments: true,
            blocks_quick_replies: true,
            blocks_prompt: true,
            blocks_gallery: true,
            blocks_filmstrip: true,
            blocks_steps: true,
            blocks_revisions: true,
            blocks_reactions: true,
            presence_typing: true,
            presence_cursors: true,
            presence_selections: true,
            presence_hover: true,
            presence_cursor_chat: true,
            presence_spotlights: true,
            presence_follow: true,
            presence_read_receipts: true,
            spatial_doodles: true,
        }
    }
}

/// Optional participant-declared boolean abilities advertised in `Hello.profile.features`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantFeatures {
    #[serde(default)]
    pub can_edit: bool,
    #[serde(default)]
    pub can_stream_steps: bool,
    #[serde(default)]
    pub can_handle_cancel: bool,
    #[serde(default)]
    pub can_render_capture: bool,
    #[serde(default)]
    pub can_propose_options: bool,
    #[serde(default)]
    pub can_ask_prompts: bool,
    #[serde(default)]
    pub can_interpret_doodles: bool,
}

/// Public snapshot of a live (Connected or Suspended) ParticipantSession in the workspace roster.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantSession {
    pub session_id: String,
    pub principal: Principal,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_hash: Option<String>,
    pub color: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub features: ParticipantFeatures,
    pub state: SessionLifecycleState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    pub joined_at_ms: u64,
    pub last_seen_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<VolatilePresenceFrame>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelloProfile {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_hash: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub features: ParticipantFeatures,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelloRequest {
    #[serde(default = "default_protocol_version")]
    pub protocol_version: u32,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_token: Option<String>,
    #[serde(default)]
    pub profile: HelloProfile,
    #[serde(default = "default_topics")]
    pub topics: Vec<FeedTopic>,
    #[serde(default)]
    pub cursors: BTreeMap<String, String>,
    /// True for stateless request-only transports (e.g. HTTP MCP without SSE) that use idle TTLs.
    #[serde(default)]
    pub stateless: bool,
}

fn default_protocol_version() -> u32 {
    CHANNEL_PROTOCOL_VERSION
}

fn default_topics() -> Vec<FeedTopic> {
    vec![FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceManifestSummary {
    pub id: String,
    pub epoch: u64,
    pub rev: u64,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WelcomeResponse {
    pub protocol_version: u32,
    pub principal: Principal,
    pub session_id: String,
    pub resume_token: String,
    pub channel_id: String,
    pub name: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_hash: Option<String>,
    pub resumed: bool,
    pub workspace: WorkspaceManifestSummary,
    pub roster: Vec<ParticipantSession>,
    /// Host surface boolean feature flags negotiated at handshake time.
    #[serde(default)]
    pub features: SurfaceFeatures,
    /// Current durable strokes and motion arrows on the shared multiplayer doodle board.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doodle_strokes: Vec<crate::doodle::DoodleStroke>,
    /// Current durable feed sequence watermark at handshake time.
    #[serde(default)]
    pub durable_seq: u64,
    /// Ordered durable events replayed from the workspace ring buffer when `hello.cursors["durable"]`
    /// is within range and the workspace `epoch` has not changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missed_events: Vec<serde_json::Value>,
    /// True when the client's supplied `epoch` or `durable` cursor fell behind the ring buffer
    /// and the client must fetch a full workspace snapshot before applying deltas.
    #[serde(default)]
    pub resync_required: bool,
}

/// Strip Unicode bidirectional override/control characters and bound display name length.
pub fn sanitize_display_name(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{200E}'
                        | '\u{200F}'
                        | '\u{061C}'
                        | '\u{FEFF}'
                )
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

/// Command classes for permission matrix enforcement and per-principal rate budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkspaceCommandKind {
    SubscribeDocs,
    SubscribeThreads,
    SubscribePresence,
    PresenceUpdate,
    DocMutate,
    DocFileOp,
    UndoSelf,
    RevertOtherTx,
    LeaseAcquireDoc,
    LeaseAcquireThread,
    LeaseSteal,
    LockSetOwn,
    LockSetAny,
    ThreadCreate,
    ThreadPostMessageOrStep,
    ThreadPostServerEntry,
    ThreadResolveOwn,
    ThreadResolveAny,
    ThreadCancel,
    RuntimePreview,
}

/// Enforce the normative Command × Policy permission matrix (Blueprint §4.2).
pub fn authorize_command(policy: ChannelPolicy, kind: WorkspaceCommandKind) -> Result<(), String> {
    let allowed = match kind {
        WorkspaceCommandKind::SubscribeDocs
        | WorkspaceCommandKind::SubscribeThreads
        | WorkspaceCommandKind::SubscribePresence
        | WorkspaceCommandKind::PresenceUpdate => true,
        WorkspaceCommandKind::DocMutate
        | WorkspaceCommandKind::DocFileOp
        | WorkspaceCommandKind::UndoSelf
        | WorkspaceCommandKind::RevertOtherTx
        | WorkspaceCommandKind::LeaseAcquireDoc
        | WorkspaceCommandKind::LockSetOwn
        | WorkspaceCommandKind::ThreadResolveAny
        | WorkspaceCommandKind::RuntimePreview => {
            matches!(policy, ChannelPolicy::Owner | ChannelPolicy::Editor)
        }
        WorkspaceCommandKind::LeaseSteal | WorkspaceCommandKind::LockSetAny => {
            matches!(policy, ChannelPolicy::Owner)
        }
        WorkspaceCommandKind::LeaseAcquireThread
        | WorkspaceCommandKind::ThreadCreate
        | WorkspaceCommandKind::ThreadPostMessageOrStep
        | WorkspaceCommandKind::ThreadResolveOwn
        | WorkspaceCommandKind::ThreadCancel => matches!(
            policy,
            ChannelPolicy::Owner | ChannelPolicy::Editor | ChannelPolicy::Commenter
        ),
        // `revision` and `system` entries are strictly server-minted; never accepted from clients.
        WorkspaceCommandKind::ThreadPostServerEntry => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(format!(
            "Permission denied: policy {:?} is not permitted to perform {:?}.",
            policy, kind
        ))
    }
}

/// Localhost threat-model security configuration (Blueprint §5).
#[derive(Debug, Clone)]
pub struct ChannelSecurityConfig {
    /// Optional per-launch bearer token required for non-browser clients when set.
    pub bearer_token: Option<String>,
    /// Allowed `Host` hostnames (port stripped). Defaults to loopback (`localhost`, `127.0.0.1`, `[::1]`).
    pub allowed_hosts: Vec<String>,
    /// Extra explicitly allowed WS `Origin` prefixes (in addition to loopback origins and `tauri://localhost`).
    pub allowed_origins: Vec<String>,
}

impl Default for ChannelSecurityConfig {
    fn default() -> Self {
        Self {
            bearer_token: std::env::var("DOTWORK_AUTH_TOKEN")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            allowed_hosts: vec![
                "127.0.0.1".to_string(),
                "localhost".to_string(),
                "[::1]".to_string(),
            ],
            allowed_origins: vec![
                "tauri://localhost".to_string(),
                "https://tauri.localhost".to_string(),
            ],
        }
    }
}

impl ChannelSecurityConfig {
    /// Reject DNS rebinding by ensuring the HTTP `Host` header matches an allowlisted host.
    pub fn validate_host(&self, host_header: Option<&str>) -> Result<(), String> {
        let Some(raw) = host_header.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        let host_only = if raw.starts_with('[') {
            raw.find(']')
                .map(|i| &raw[..=i])
                .unwrap_or(raw)
                .to_ascii_lowercase()
        } else {
            raw.split(':')
                .next()
                .unwrap_or(raw)
                .trim_end_matches('.')
                .to_ascii_lowercase()
        };
        if self
            .allowed_hosts
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(&host_only))
            || host_only.ends_with(".localhost")
        {
            Ok(())
        } else {
            Err(format!("Rejected disallowed Host header \"{raw}\"."))
        }
    }

    /// Block cross-origin WebSocket hijacks from arbitrary browser tabs.
    /// Non-browser clients omit `Origin` and authenticate via bearer token (when configured).
    pub fn validate_ws_origin(&self, origin_header: Option<&str>) -> Result<(), String> {
        let Some(origin) = origin_header.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        if self
            .allowed_origins
            .iter()
            .any(|allowed| origin.eq_ignore_ascii_case(allowed))
        {
            return Ok(());
        }
        // Parse scheme://host[:port]
        let rest = origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"));
        let Some(authority) = rest.and_then(|r| r.split('/').next()) else {
            return Err(format!("Rejected cross-origin WebSocket Origin \"{origin}\"."));
        };
        self.validate_host(Some(authority))
            .map_err(|_| format!("Rejected cross-origin WebSocket Origin \"{origin}\"."))
    }

    /// Verify optional per-launch bearer token (supplied via `Authorization: Bearer ...` or `?token=...`).
    pub fn verify_bearer(
        &self,
        auth_header: Option<&str>,
        query_token: Option<&str>,
    ) -> Result<(), String> {
        let Some(expected) = self.bearer_token.as_deref() else {
            return Ok(());
        };
        let presented = auth_header
            .and_then(|h| h.trim().strip_prefix("Bearer ").or_else(|| h.trim().strip_prefix("bearer ")))
            .map(str::trim)
            .or_else(|| query_token.map(str::trim).filter(|s| !s.is_empty()));
        match presented {
            Some(tok) if constant_time_eq(tok.as_bytes(), expected.as_bytes()) => Ok(()),
            _ => Err("Unauthorized: missing or invalid Dotwork bearer token.".to_string()),
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RateBucketKind {
    DocMutate,
    ThreadPost,
    VolatilePresence,
}

/// Simple per-principal sliding-window rate limiter enforced server-side with bounded memory.
#[derive(Debug, Default)]
pub struct RateLimiter {
    windows: HashMap<(String, RateBucketKind), VecDeque<u64>>,
    ops_since_prune: u64,
}

impl RateLimiter {
    pub fn check_and_record(
        &mut self,
        principal_id: &str,
        kind: RateBucketKind,
        now_ms: u64,
    ) -> Result<(), String> {
        self.ops_since_prune = self.ops_since_prune.saturating_add(1);
        if self.ops_since_prune >= 256 || self.windows.len() > MAX_RATE_BUCKETS {
            self.prune_expired(now_ms);
            self.ops_since_prune = 0;
        }
        let (window_ms, limit) = match kind {
            RateBucketKind::DocMutate => (1_000, 60usize),
            RateBucketKind::ThreadPost => (60_000, 120usize),
            RateBucketKind::VolatilePresence => (1_000, 60usize),
        };
        let queue = self
            .windows
            .entry((principal_id.to_string(), kind))
            .or_default();
        while let Some(&ts) = queue.front() {
            if now_ms.saturating_sub(ts) > window_ms {
                queue.pop_front();
            } else {
                break;
            }
        }
        if queue.len() >= limit {
            return Err(format!(
                "Rate limit exceeded for principal \"{principal_id}\" on {:?} (max {limit}/{window_ms}ms).",
                kind
            ));
        }
        queue.push_back(now_ms);
        Ok(())
    }

    pub fn prune_expired(&mut self, now_ms: u64) {
        self.windows.retain(|(_, kind), queue| {
            let window_ms = match kind {
                RateBucketKind::DocMutate | RateBucketKind::VolatilePresence => 1_000,
                RateBucketKind::ThreadPost => 60_000,
            };
            while let Some(&ts) = queue.front() {
                if now_ms.saturating_sub(ts) > window_ms {
                    queue.pop_front();
                } else {
                    break;
                }
            }
            !queue.is_empty()
        });
        while self.windows.len() > MAX_RATE_BUCKETS {
            if let Some(oldest_key) = self
                .windows
                .iter()
                .min_by_key(|(_, q)| q.back().copied().unwrap_or(0))
                .map(|(k, _)| k.clone())
            {
                self.windows.remove(&oldest_key);
            } else {
                break;
            }
        }
    }

    pub fn bucket_count(&self) -> usize {
        self.windows.len()
    }
}

/// Server-minted capability/delegation grant binding an opaque token to a workspace and [`Principal`].
/// Prevents clients from self-declaring `principal`, `policy`, or `onBehalfOf` on untrusted WS upgrades.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelGrant {
    pub token: String,
    pub workspace_id: String,
    pub principal: Principal,
    pub issued_at_ms: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Default)]
pub struct ChannelGrantRegistry {
    grants: RwLock<HashMap<String, ChannelGrant>>,
    order: RwLock<VecDeque<String>>,
}

impl ChannelGrantRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn issue(
        &self,
        workspace_id: impl Into<String>,
        principal: Principal,
        ttl_ms: u64,
        now_ms: u64,
    ) -> ChannelGrant {
        static GRANT_SECRET: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
        let secret = GRANT_SECRET.get_or_init(|| {
            let mut key = [0u8; 32];
            #[cfg(unix)]
            {
                use std::io::Read;
                if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
                    if f.read_exact(&mut key).is_ok() {
                        return key;
                    }
                }
            }
            let mut h = Sha256::new();
            h.update(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos().to_le_bytes())
                    .unwrap_or([0u8; 16]),
            );
            h.update(std::process::id().to_le_bytes());
            let stack_addr = (&key as *const [u8; 32] as usize).to_le_bytes();
            h.update(stack_addr);
            key.copy_from_slice(&h.finalize());
            key
        });
        let workspace_id = workspace_id.into();
        let seq = NEXT_CHANNEL_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut hasher = Sha256::new();
        hasher.update(b"dotwork/channel-grant/v1:");
        hasher.update(secret);
        hasher.update(workspace_id.as_bytes());
        hasher.update(principal.id.as_bytes());
        hasher.update(now_ms.to_le_bytes());
        hasher.update(seq.to_le_bytes());
        hasher.update(std::process::id().to_le_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().take(20).map(|b| format!("{b:02x}")).collect();
        let token = format!("dwg_{hex}");
        let grant = ChannelGrant {
            token: token.clone(),
            workspace_id,
            principal,
            issued_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(ttl_ms.max(1_000)),
        };
        let mut map = self.grants.write();
        let mut order = self.order.write();
        map.retain(|_, g| g.expires_at_ms > now_ms);
        order.retain(|tok| map.contains_key(tok));
        while map.len() >= MAX_CHANNEL_GRANTS {
            if let Some(evict) = order.pop_front() {
                map.remove(&evict);
            } else {
                break;
            }
        }
        map.insert(token.clone(), grant.clone());
        order.push_back(token);
        grant
    }

    pub fn resolve(&self, workspace_id: &str, token: &str, now_ms: u64) -> Option<Principal> {
        let map = self.grants.read();
        let grant = map.get(token)?;
        if grant.workspace_id != workspace_id || grant.expires_at_ms <= now_ms {
            return None;
        }
        Some(grant.principal.clone())
    }

    pub fn revoke(&self, token: &str) -> bool {
        self.grants
            .write()
            .remove(token)
            .is_some()
    }
}

/// Safe content-addressed raster avatar store (PNG/JPEG/WebP only; SVG & bombs rejected; bounded LRU cap).
#[derive(Debug, Default)]
pub struct AvatarStore {
    blobs: RwLock<HashMap<String, Vec<u8>>>,
    order: RwLock<VecDeque<String>>,
}

impl AvatarStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate raw uploaded raster bytes, resize to ≤128×128, re-encode to clean PNG,
    /// store by SHA-256 hash, and return `avatarHash` (`sha256:<hex>`).
    pub fn ingest_raster(&self, raw: &[u8]) -> Result<String, String> {
        if raw.is_empty() {
            return Err("Avatar upload is empty.".to_string());
        }
        if raw.len() > MAX_AVATAR_UPLOAD_BYTES {
            return Err(format!(
                "Avatar upload exceeds {} byte limit.",
                MAX_AVATAR_UPLOAD_BYTES
            ));
        }
        // Reject SVG/XML/HTML payloads explicitly before sniffing.
        let prefix = raw
            .iter()
            .copied()
            .skip_while(|b| b.is_ascii_whitespace())
            .take(16)
            .collect::<Vec<_>>();
        if prefix.starts_with(b"<") {
            return Err("SVG and markup avatars are not permitted; upload PNG, JPEG, or WebP.".to_string());
        }
        let format = image::guess_format(raw)
            .map_err(|_| "Unsupported avatar image format; upload PNG, JPEG, or WebP.".to_string())?;
        if !matches!(
            format,
            image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
        ) {
            return Err("Only PNG, JPEG, and WebP avatars are permitted.".to_string());
        }
        let reader = image::ImageReader::with_format(IoCursor::new(raw), format);
        let (w, h) = reader
            .into_dimensions()
            .map_err(|e| format!("Failed to read avatar dimensions: {e}"))?;
        if w == 0 || h == 0 || w > MAX_AVATAR_INPUT_DIM || h > MAX_AVATAR_INPUT_DIM {
            return Err(format!(
                "Avatar dimensions {w}x{h} exceed maximum allowed {}x{}.",
                MAX_AVATAR_INPUT_DIM, MAX_AVATAR_INPUT_DIM
            ));
        }
        let decoded = image::load_from_memory_with_format(raw, format)
            .map_err(|e| format!("Failed to decode raster avatar: {e}"))?;
        let resized = if w > MAX_AVATAR_OUTPUT_DIM || h > MAX_AVATAR_OUTPUT_DIM {
            decoded.thumbnail(MAX_AVATAR_OUTPUT_DIM, MAX_AVATAR_OUTPUT_DIM)
        } else {
            decoded
        };
        let mut encoded = Vec::new();
        resized
            .write_to(&mut IoCursor::new(&mut encoded), image::ImageFormat::Png)
            .map_err(|e| format!("Failed to encode PNG avatar: {e}"))?;

        let digest = Sha256::digest(&encoded);
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let hash = format!("sha256:{hex}");
        let mut blobs = self.blobs.write();
        let mut order = self.order.write();
        if !blobs.contains_key(&hash) {
            while blobs.len() >= MAX_AVATAR_ENTRIES {
                if let Some(evict) = order.pop_front() {
                    blobs.remove(&evict);
                } else {
                    break;
                }
            }
            blobs.insert(hash.clone(), encoded);
            order.push_back(hash.clone());
        }
        Ok(hash)
    }

    pub fn len(&self) -> usize {
        self.blobs.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, avatar_hash: &str) -> Option<Vec<u8>> {
        self.blobs
            .read()
            .get(avatar_hash)
            .cloned()
    }

    pub fn contains(&self, avatar_hash: &str) -> bool {
        self.blobs
            .read()
            .contains_key(avatar_hash)
    }
}

/// Safe content-addressed binary/image/PDF/audio blob store for Room attachments (`BlobRef`).
/// Scoped strictly per `(workspace_id, sha256)` to prevent cross-workspace leakage, persisted
/// under `<dotproj>/blobs/<sha256>` when a workspace directory exists, and explicitly rejecting
/// SVG/HTML/JS active-content uploads to prevent stored XSS on localhost.
#[derive(Debug, Default)]
pub struct BlobStore {
    blobs: RwLock<HashMap<(String, String), (String, Vec<u8>)>>,
    order: RwLock<VecDeque<(String, String)>>,
}

impl BlobStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(
        &self,
        raw: &[u8],
        name: &str,
        declared_media_type: Option<&str>,
    ) -> Result<crate::room::BlobRef, String> {
        self.put_in_dir("_default", raw, name, declared_media_type, None)
    }

    /// Store a safe content-addressed blob scoped to `workspace_id` in RAM and optionally persist
    /// under `<dotproj_dir>/blobs/<sha256>`.
    pub fn put_in_dir(
        &self,
        workspace_id: &str,
        raw: &[u8],
        name: &str,
        declared_media_type: Option<&str>,
        persist_dir: Option<&std::path::Path>,
    ) -> Result<crate::room::BlobRef, String> {
        if raw.is_empty() {
            return Err("Attachment blob is empty.".to_string());
        }
        if raw.len() > MAX_BLOB_BYTES {
            return Err(format!(
                "Attachment blob exceeds {} byte limit.",
                MAX_BLOB_BYTES
            ));
        }
        let media_type = Self::validate_safe_media_type(raw, declared_media_type)?;
        let clean_name = sanitize_display_name(name, "attachment");
        let digest = Sha256::digest(raw);
        let sha256: String = digest.iter().map(|b| format!("{b:02x}")).collect();

        if let Some(dir) = persist_dir.filter(|p| p.is_dir()) {
            let blobs_dir = dir.join("blobs");
            if std::fs::create_dir_all(&blobs_dir).is_ok() {
                let data_path = blobs_dir.join(&sha256);
                let mime_path = blobs_dir.join(format!("{sha256}.mime"));
                if !data_path.exists() {
                    let _ = std::fs::write(&data_path, raw);
                }
                if !mime_path.exists() {
                    let _ = std::fs::write(&mime_path, media_type.as_bytes());
                }
            }
        }

        let key = (workspace_id.to_string(), sha256.clone());
        let mut map = self.blobs.write();
        let mut order = self.order.write();
        if !map.contains_key(&key) {
            while map.len() >= MAX_BLOB_ENTRIES {
                if let Some(evict) = order.pop_front() {
                    map.remove(&evict);
                } else {
                    break;
                }
            }
            map.insert(key.clone(), (media_type.clone(), raw.to_vec()));
            order.push_back(key);
        }
        Ok(crate::room::BlobRef {
            sha256,
            media_type,
            name: clean_name,
            size: raw.len() as u64,
        })
    }

    fn is_valid_sha256_hex(s: &str) -> bool {
        s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    pub fn get(&self, sha256: &str) -> Option<(String, Vec<u8>)> {
        self.get_with_dir("_default", sha256, None)
    }

    /// Retrieve a blob scoped to `workspace_id` from RAM, falling back to
    /// `<dotproj_dir>/blobs/<sha256>` on disk (with SHA-256 verification).
    pub fn get_with_dir(
        &self,
        workspace_id: &str,
        sha256: &str,
        persist_dir: Option<&std::path::Path>,
    ) -> Option<(String, Vec<u8>)> {
        let key = (workspace_id.to_string(), sha256.to_string());
        if let Some(found) = self
            .blobs
            .read()
            .get(&key)
            .cloned()
        {
            return Some(found);
        }
        if !Self::is_valid_sha256_hex(sha256) {
            return None;
        }
        let dir = persist_dir.filter(|p| p.is_dir())?;
        let data_path = dir.join("blobs").join(sha256);
        let raw = std::fs::read(&data_path).ok()?;
        if raw.is_empty() || raw.len() > MAX_BLOB_BYTES {
            return None;
        }
        let digest = Sha256::digest(&raw);
        let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if actual != sha256 {
            return None;
        }
        let mime_path = dir.join("blobs").join(format!("{sha256}.mime"));
        let declared = std::fs::read_to_string(&mime_path).ok();
        let media_type = Self::validate_safe_media_type(&raw, declared.as_deref()).ok()?;

        let mut map = self.blobs.write();
        let mut order = self.order.write();
        if !map.contains_key(&key) {
            while map.len() >= MAX_BLOB_ENTRIES {
                if let Some(evict) = order.pop_front() {
                    map.remove(&evict);
                } else {
                    break;
                }
            }
            map.insert(key.clone(), (media_type.clone(), raw.clone()));
            order.push_back(key);
        }
        Some((media_type, raw))
    }

    fn validate_safe_media_type(raw: &[u8], declared: Option<&str>) -> Result<String, String> {
        let trimmed_prefix: Vec<u8> = raw
            .iter()
            .copied()
            .skip_while(|b| b.is_ascii_whitespace())
            .take(32)
            .collect();
        let lower_prefix = String::from_utf8_lossy(&trimmed_prefix).to_ascii_lowercase();
        if lower_prefix.starts_with("<svg")
            || lower_prefix.starts_with("<?xml")
            || lower_prefix.starts_with("<!doctype html")
            || lower_prefix.starts_with("<html")
            || lower_prefix.starts_with("<script")
        {
            return Err(
                "Active markup/SVG/HTML attachments are not permitted; upload PNG/JPEG/WebP/PDF/JSON/text."
                    .to_string(),
            );
        }
        if let Some(decl) = declared.map(|s| s.trim().to_ascii_lowercase()) {
            if decl.contains("svg") || decl.contains("html") || decl.contains("javascript") {
                return Err(format!(
                    "Disallowed active content MIME type \"{decl}\"."
                ));
            }
        }
        if let Ok(fmt) = image::guess_format(raw) {
            return match fmt {
                image::ImageFormat::Png => Ok("image/png".to_string()),
                image::ImageFormat::Jpeg => Ok("image/jpeg".to_string()),
                image::ImageFormat::WebP => Ok("image/webp".to_string()),
                image::ImageFormat::Gif => Ok("image/gif".to_string()),
                _ => Err("Unsupported image attachment format.".to_string()),
            };
        }
        if raw.starts_with(b"%PDF-") {
            return Ok("application/pdf".to_string());
        }
        let mt = declared
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_ascii_lowercase();
        if matches!(
            mt.as_str(),
            "text/plain"
                | "text/markdown"
                | "application/json"
                | "audio/mpeg"
                | "audio/wav"
                | "audio/ogg"
                | "audio/webm"
                | "video/mp4"
                | "video/webm"
                | "application/octet-stream"
        ) {
            Ok(mt)
        } else {
            Ok("application/octet-stream".to_string())
        }
    }
}

#[derive(Debug, Clone)]
struct SessionEntry {
    session: ParticipantSession,
    resume_token: String,
    suspended_until_ms: Option<u64>,
    stateless: bool,
    topics: HashSet<FeedTopic>,
}

/// Per-workspace live `SessionRoster` managing `Principal → Session → Channel` lifecycle,
/// name/color disambiguation, 15s grace suspensions, and volatile presence projections.
#[derive(Debug, Clone, Default)]
pub struct SessionRoster {
    sessions: BTreeMap<String, SessionEntry>,
    channel_to_session: HashMap<String, String>,
    resume_to_session: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct JoinedChannel {
    pub session: ParticipantSession,
    pub resume_token: String,
    pub channel_id: String,
    pub resumed: bool,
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

        // Attempt lossless resume if token matches and principal matches.
        if let Some(tok) = hello.resume_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(sid) = self.resume_to_session.get(tok).cloned() {
                if let Some(entry) = self.sessions.get_mut(&sid) {
                    if entry.session.principal.id == principal.id {
                        if let Some(old_ch) = entry.session.channel_id.take() {
                            self.channel_to_session.remove(&old_ch);
                        }
                        let ch_id = next_id("ch");
                        entry.session.channel_id = Some(ch_id.clone());
                        entry.session.state = SessionLifecycleState::Connected;
                        entry.session.last_seen_ms = now_ms;
                        entry.suspended_until_ms = None;
                        entry.topics = topics;
                        self.channel_to_session.insert(ch_id.clone(), sid.clone());
                        return JoinedChannel {
                            session: entry.session.clone(),
                            resume_token: entry.resume_token.clone(),
                            channel_id: ch_id,
                            resumed: true,
                        };
                    }
                }
            }
        }

        let session_id = next_id("sess");
        let channel_id = next_id("ch");
        let resume_token = next_resume_token(&session_id, now_ms);
        let sanitized = sanitize_display_name(&hello.profile.name, &principal.id);
        let name = self.disambiguate_name(&sanitized, None);
        let color = self.pick_color(&format!("{}:{session_id}", principal.id));

        let session = ParticipantSession {
            session_id: session_id.clone(),
            principal,
            name,
            avatar_hash: hello.profile.avatar_hash.clone(),
            color,
            capabilities: hello.profile.capabilities.clone(),
            features: hello.profile.features.clone(),
            state: SessionLifecycleState::Connected,
            channel_id: Some(channel_id.clone()),
            joined_at_ms: now_ms,
            last_seen_ms: now_ms,
            presence: None,
        };
        let entry = SessionEntry {
            session: session.clone(),
            resume_token: resume_token.clone(),
            suspended_until_ms: None,
            stateless: hello.stateless,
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
        }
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
            if entry.stateless {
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

    pub fn update_volatile_presence(
        &mut self,
        session_id: &str,
        mut frame: VolatilePresenceFrame,
        current_epoch: u64,
        now_ms: u64,
    ) -> Result<VolatilePresenceFrame, String> {
        if frame.epoch != 0 && frame.epoch != current_epoch {
            return Err(format!(
                "Stale volatile frame epoch {} (current {}).",
                frame.epoch, current_epoch
            ));
        }
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        // Preserve active server-TTL ephemeral signals when high-frequency cursor frames omit them.
        if let Some(ref prev) = entry.session.presence {
            if frame.typing.is_none() {
                if let Some(ref t) = prev.typing {
                    if t.expires_at_ms > now_ms {
                        frame.typing = Some(t.clone());
                    }
                }
            }
            if frame.cursor_chat.is_none() {
                if let Some(ref c) = prev.cursor_chat {
                    if c.expires_at_ms > now_ms {
                        frame.cursor_chat = Some(c.clone());
                    }
                }
            }
            if frame.spotlight.is_none() {
                if let Some(ref s) = prev.spotlight {
                    if s.expires_at_ms > now_ms {
                        frame.spotlight = Some(s.clone());
                    }
                }
            }
            if frame.following_session_id.is_none() {
                frame.following_session_id = prev.following_session_id.clone();
            }
        }
        // Assign default server-side heartbeat TTL to active non-idle activity if caller didn't set one.
        if !matches!(
            frame.activity.status,
            ActivityStatus::Idle | ActivityStatus::Viewing
        ) && frame.activity.expires_at_ms.is_none()
        {
            frame.activity.expires_at_ms = Some(now_ms.saturating_add(DEFAULT_ACTIVITY_TTL_MS));
        }
        frame.epoch = current_epoch;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok(frame)
    }

    /// Set or refresh a server-TTL typing indicator scoped to any `thread_id`
    /// (`"main"`, stage comment pin `"pin-..."`, or any messaging thread).
    /// Passing `ttl_ms == 0` clears typing immediately.
    pub fn set_typing(
        &mut self,
        session_id: &str,
        thread_id: &str,
        ttl_ms: Option<u64>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        let tid = thread_id.trim();
        let effective_ttl = match ttl_ms {
            Some(0) => 0,
            Some(ms) => ms.clamp(400, MAX_TYPING_TTL_MS),
            None => DEFAULT_TYPING_TTL_MS,
        };
        if tid.is_empty() || effective_ttl == 0 {
            frame.typing = None;
        } else {
            frame.typing = Some(TypingSignal {
                thread_id: tid.to_string(),
                expires_at_ms: now_ms.saturating_add(effective_ttl),
            });
        }
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok((frame, effective_ttl))
    }

    /// Immediately clear typing for `session_id` if currently typing in `thread_id`
    /// (called atomically when a participant posts a message to that thread).
    pub fn clear_typing_for_thread(
        &mut self,
        session_id: &str,
        thread_id: &str,
        now_ms: u64,
    ) -> Option<VolatilePresenceFrame> {
        let entry = self.sessions.get_mut(session_id)?;
        let pres = entry.session.presence.as_mut()?;
        let matches = pres
            .typing
            .as_ref()
            .is_some_and(|t| t.thread_id == thread_id);
        if !matches {
            return None;
        }
        pres.typing = None;
        pres.updated_at_ms = now_ms;
        Some(pres.clone())
    }

    /// Set or clear an ephemeral Figma-style `/` cursor chat bubble with server-side TTL.
    pub fn set_cursor_chat(
        &mut self,
        session_id: &str,
        text: &str,
        ttl_ms: Option<u64>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        let clean: String = sanitize_display_name(text, "")
            .chars()
            .take(140)
            .collect();
        let effective_ttl = match ttl_ms {
            Some(0) => 0,
            Some(ms) => ms.clamp(500, MAX_CURSOR_CHAT_TTL_MS),
            None => DEFAULT_CURSOR_CHAT_TTL_MS,
        };
        if clean.is_empty() || effective_ttl == 0 {
            frame.cursor_chat = None;
        } else {
            frame.cursor_chat = Some(CursorChatBubble {
                text: clean,
                expires_at_ms: now_ms.saturating_add(effective_ttl),
            });
        }
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok((frame, effective_ttl))
    }

    /// Drop an ephemeral canvas spotlight/ping ripple at `(x, y)` with server-side TTL.
    #[allow(clippy::too_many_arguments)]
    pub fn set_spotlight(
        &mut self,
        session_id: &str,
        x: f64,
        y: f64,
        document: Option<String>,
        label: Option<String>,
        ttl_ms: Option<u64>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        let effective_ttl = ttl_ms
            .unwrap_or(DEFAULT_SPOTLIGHT_TTL_MS)
            .clamp(500, MAX_SPOTLIGHT_TTL_MS);
        let doc = document.or_else(|| frame.active_document.clone());
        let clean_label = label
            .as_deref()
            .map(|l| sanitize_display_name(l, ""))
            .filter(|l| !l.is_empty());
        frame.spotlight = Some(CanvasSpotlight {
            x,
            y,
            document: doc,
            label: clean_label,
            expires_at_ms: now_ms.saturating_add(effective_ttl),
        });
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok((frame, effective_ttl))
    }

    /// Set or clear who `session_id` is currently following (enables live follower badges).
    pub fn set_following(
        &mut self,
        session_id: &str,
        target_session_id: Option<String>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<VolatilePresenceFrame, String> {
        let cleaned = target_session_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != session_id);
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        frame.following_session_id = cleaned;
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok(frame)
    }

    /// Sweep all connected sessions at `now_ms`, automatically clearing any expired `typing`,
    /// `cursor_chat`, `spotlight`, or `activity` heartbeat signals, and returning changed frames.
    pub fn prune_expired_volatile_signals(&mut self, now_ms: u64) -> Vec<VolatilePresenceFrame> {
        let mut changed = Vec::new();
        for entry in self.sessions.values_mut() {
            let Some(ref mut pres) = entry.session.presence else {
                continue;
            };
            let mut dirty = false;
            if pres
                .typing
                .as_ref()
                .is_some_and(|t| t.expires_at_ms <= now_ms)
            {
                pres.typing = None;
                dirty = true;
            }
            if pres
                .cursor_chat
                .as_ref()
                .is_some_and(|c| c.expires_at_ms <= now_ms)
            {
                pres.cursor_chat = None;
                dirty = true;
            }
            if pres
                .spotlight
                .as_ref()
                .is_some_and(|s| s.expires_at_ms <= now_ms)
            {
                pres.spotlight = None;
                dirty = true;
            }
            if pres
                .activity
                .expires_at_ms
                .is_some_and(|exp| exp <= now_ms)
            {
                pres.activity = SessionActivity::default();
                dirty = true;
            }
            if dirty {
                pres.updated_at_ms = now_ms;
                changed.push(pres.clone());
            }
        }
        changed
    }

    /// Implicit presence derived server-side whenever a session executes a document mutation.
    pub fn record_implicit_edit_presence(
        &mut self,
        session_id: &str,
        epoch: u64,
        rev: u64,
        document: &str,
        source_ids: Vec<String>,
        label: String,
        thread_id: Option<&str>,
        now_ms: u64,
    ) -> Option<VolatilePresenceFrame> {
        let entry = self.sessions.get_mut(session_id)?;
        let prev = entry.session.presence.clone().unwrap_or_default();
        let scope = if let Some(tid) = thread_id {
            Some(ActivityScope::Thread {
                thread_id: tid.to_string(),
            })
        } else if let Some(first) = source_ids.first() {
            Some(ActivityScope::Node {
                document: document.to_string(),
                source_id: first.clone(),
            })
        } else {
            Some(ActivityScope::Document {
                document: document.to_string(),
            })
        };
        let frame = VolatilePresenceFrame {
            epoch,
            base_rev: rev,
            session_id: Some(session_id.to_string()),
            active_document: Some(document.to_string()),
            viewport: prev.viewport,
            cursor: prev.cursor,
            selection: if source_ids.is_empty() {
                prev.selection
            } else {
                source_ids
            },
            hover_node_id: prev.hover_node_id,
            activity: SessionActivity {
                status: ActivityStatus::Working,
                label: Some(label),
                scope,
                expires_at_ms: Some(now_ms.saturating_add(DEFAULT_ACTIVITY_TTL_MS)),
            },
            ghost_tx_id: None,
            typing: prev.typing,
            cursor_chat: prev.cursor_chat,
            spotlight: prev.spotlight,
            following_session_id: prev.following_session_id,
            live_stroke: prev.live_stroke,
            updated_at_ms: now_ms,
        };
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Some(frame)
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

    /// Project all connected `ParticipantSession`s into the unified `ParticipantPresence`
    /// plane so `observe`, `session_brief`, Follow Mode, and canvas cursors share one truth.
    pub fn to_participant_presences(&self) -> Vec<ParticipantPresence> {
        let mut out = Vec::new();
        for entry in self.sessions.values() {
            if entry.session.state != SessionLifecycleState::Connected {
                continue;
            }
            let kind = match entry.session.principal.badge {
                PrincipalBadge::Disk => ParticipantKind::Tool,
                PrincipalBadge::Delegated => ParticipantKind::Agent,
                PrincipalBadge::Local | PrincipalBadge::Guest => ParticipantKind::Human,
            };
            let (focus, activity, updated_at_ms) = if let Some(ref pres) = entry.session.presence {
                let focus = StudioFocus {
                    active_pc_path: pres.active_document.clone(),
                    selected_entity_id: pres.selection.first().cloned(),
                    cursor: pres
                        .cursor
                        .as_ref()
                        .filter(|c| c.visible)
                        .map(|c| [c.x, c.y]),
                    viewport: pres
                        .viewport
                        .as_ref()
                        .and_then(|vp| serde_json::to_value(vp).ok()),
                    ..StudioFocus::default()
                };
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
                    Some(focus),
                    Some(act),
                    pres.updated_at_ms.max(entry.session.last_seen_ms),
                )
            } else {
                (None, None, entry.session.last_seen_ms)
            };
            out.push(ParticipantPresence {
                id: entry.session.session_id.clone(),
                connection_id: entry.session.channel_id.clone(),
                kind,
                name: entry.session.name.clone(),
                focus,
                activity,
                updated_at_ms,
                ttl_ms: None,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_bidi_and_disambiguates_duplicate_names_and_colors() {
        let mut roster = SessionRoster::new();
        let h1 = HelloRequest {
            protocol_version: 1,
            workspace_id: "ws-1".into(),
            resume_token: None,
            profile: HelloProfile {
                name: "Craig\u{202E}evil".into(),
                avatar_hash: None,
                capabilities: vec!["ui".into()],
                features: ParticipantFeatures::default(),
            },
            topics: vec![FeedTopic::Docs, FeedTopic::Threads],
            cursors: BTreeMap::new(),
            stateless: false,
        };
        let j1 = roster.join_or_resume(Principal::local_owner("p:craig"), &h1, 1_000);
        assert_eq!(j1.session.name, "Craigevil");

        let h2 = HelloRequest {
            profile: HelloProfile {
                name: "Craigevil".into(),
                ..Default::default()
            },
            ..h1.clone()
        };
        let j2 = roster.join_or_resume(
            Principal::delegated("p:mcp-1", "p:craig", ChannelPolicy::Editor),
            &h2,
            1_010,
        );
        assert_eq!(j2.session.name, "Craigevil (2)");
        assert_ne!(j1.session.color, j2.session.color);

        // Bulk revoke delegated sessions for p:craig leaves owner intact!
        let revoked = roster.revoke_delegated_for("p:craig");
        assert_eq!(revoked.len(), 1);
        assert_eq!(revoked[0].session_id, j2.session.session_id);
        assert_eq!(roster.list().len(), 1);
    }

    #[test]
    fn session_suspends_resumes_within_grace_and_evicts_after_grace() {
        let mut roster = SessionRoster::new();
        let hello = HelloRequest {
            protocol_version: 1,
            workspace_id: "ws-1".into(),
            resume_token: None,
            profile: HelloProfile {
                name: "Alice".into(),
                ..Default::default()
            },
            topics: default_topics(),
            cursors: BTreeMap::new(),
            stateless: false,
        };
        let j1 = roster.join_or_resume(Principal::local_owner("p:alice"), &hello, 1_000);
        let susp = roster
            .suspend_channel(&j1.channel_id, DEFAULT_SUSPEND_GRACE_MS, 2_000)
            .expect("suspend");
        assert_eq!(susp.state, SessionLifecycleState::Suspended);

        // Reconnect within 15s grace using resume_token -> same session_id, new channel_id!
        let resume_hello = HelloRequest {
            resume_token: Some(j1.resume_token.clone()),
            ..hello.clone()
        };
        let j2 = roster.join_or_resume(Principal::local_owner("p:alice"), &resume_hello, 10_000);
        assert!(j2.resumed);
        assert_eq!(j2.session.session_id, j1.session.session_id);
        assert_ne!(j2.channel_id, j1.channel_id);

        // Suspend again and let grace expire -> evicted cleanly
        roster.suspend_channel(&j2.channel_id, DEFAULT_SUSPEND_GRACE_MS, 11_000);
        assert!(roster.prune_expired(20_000).is_empty());
        let evicted = roster.prune_expired(26_001);
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].session_id, j1.session.session_id);
        assert!(roster.list().is_empty());
    }

    #[test]
    fn security_gate_blocks_cross_origin_ws_dns_rebinding_and_bad_bearer() {
        let sec = ChannelSecurityConfig {
            bearer_token: Some("secret-launch-tok".into()),
            ..Default::default()
        };
        assert!(sec.validate_host(Some("127.0.0.1:18651")).is_ok());
        assert!(sec.validate_host(Some("localhost:18651")).is_ok());
        assert!(sec.validate_host(Some("evil.attacker.com:18651")).is_err());

        assert!(sec.validate_ws_origin(Some("http://127.0.0.1:18651")).is_ok());
        assert!(sec.validate_ws_origin(Some("tauri://localhost")).is_ok());
        assert!(sec.validate_ws_origin(Some("https://evil.example")).is_err());

        assert!(sec.verify_bearer(Some("Bearer secret-launch-tok"), None).is_ok());
        assert!(sec.verify_bearer(None, Some("secret-launch-tok")).is_ok());
        assert!(sec.verify_bearer(Some("Bearer wrong"), None).is_err());
        assert!(sec.verify_bearer(None, None).is_err());

        // Server-minted entry kinds can never be posted by any client policy.
        assert!(authorize_command(ChannelPolicy::Owner, WorkspaceCommandKind::ThreadPostServerEntry).is_err());
        assert!(authorize_command(ChannelPolicy::Commenter, WorkspaceCommandKind::DocMutate).is_err());
        assert!(authorize_command(ChannelPolicy::Viewer, WorkspaceCommandKind::ThreadCreate).is_err());
    }

    #[test]
    fn avatar_store_rejects_svg_and_reencodes_valid_png_to_128px_max() {
        let store = AvatarStore::new();
        assert!(store.ingest_raster(b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>").is_err());

        // Create a valid 256x256 PNG and ensure it is downscaled & content-addressed.
        let img = image::RgbaImage::from_pixel(256, 256, image::Rgba([40, 180, 240, 255]));
        let mut raw = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut IoCursor::new(&mut raw), image::ImageFormat::Png)
            .expect("encode png");

        let hash = store.ingest_raster(&raw).expect("ingest raster");
        assert!(hash.starts_with("sha256:"));
        let stored = store.get(&hash).expect("stored bytes");
        let decoded = image::load_from_memory(&stored).expect("decode stored");
        assert!(decoded.width() <= MAX_AVATAR_OUTPUT_DIM);
        assert!(decoded.height() <= MAX_AVATAR_OUTPUT_DIM);
    }
}
