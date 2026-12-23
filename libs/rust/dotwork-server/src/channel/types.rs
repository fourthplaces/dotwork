use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::observe::{ActivityStatus, ParticipantKind};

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
pub const DEFAULT_POINTER_TTL_MS: u64 = 60_000;
pub const MAX_POINTER_TTL_MS: u64 = 120_000;
pub const MAX_POINTER_STOPS: usize = 12;
pub const THREAD_ASKER_FRESHNESS_MS: u64 = 10 * 60 * 1000;
pub const DEFAULT_ACTIVITY_TTL_MS: u64 = 30_000;

static NEXT_CHANNEL_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_id(prefix: &str) -> String {
    let seq = NEXT_CHANNEL_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{seq}")
}

pub(super) fn next_resume_token(_session_id: &str, _now_ms: u64) -> String {
    collab_guard::random_hex_token("rtok_", 24)
        .expect("OS CSPRNG unavailable for session resume token")
}

/// Single-source calm muted editorial participant accent palette from `collab_guard`
/// (shared identically across Rust, `@fourthplaces/surface-port` TS, and `SurfacePort.swift`).
pub(super) use collab_guard::{palette_color_for_slot, DEFAULT_PARTICIPANT_PALETTE as PARTICIPANT_PALETTE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ChannelPolicy {
    #[default]
    Owner,
    Editor,
    Commenter,
    Viewer,
}

impl ChannelPolicy {
    /// Monotonic privilege rank (`Viewer < Commenter < Editor < Owner`).
    pub fn rank(self) -> u8 {
        match self {
            ChannelPolicy::Viewer => 0,
            ChannelPolicy::Commenter => 1,
            ChannelPolicy::Editor => 2,
            ChannelPolicy::Owner => 3,
        }
    }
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

/// Platform-agnostic spatial target address (shared across Rust, TypeScript, and Swift `Codable`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TargetRef {
    #[serde(rename_all = "camelCase")]
    Node {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instance: Option<usize>,
    },
    #[serde(rename_all = "camelCase")]
    Region {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        /// Either `[x, y]` pinpoint or `[x, y, width, height]` box.
        rect: Vec<f64>,
        /// `"norm"` (0..1 stage space, default) or `"world"` (canvas pixel space).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        space: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Layer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        id: String,
    },
    #[serde(rename_all = "camelCase")]
    Control {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        node_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    File { file: String },
}

/// Strictly read-only ephemeral runtime preview hint attached to an [`AttentionStop`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFrame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
}

/// One stop in a single pointer cue or multi-stop guided walkthrough.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttentionStop {
    pub target: TargetRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<PreviewFrame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<bool>,
}

/// Intent attached to a [`PresencePointer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PointerIntent {
    /// Passive highlight/presence — never moves a viewer's camera unless they enabled Auto-Follow.
    #[default]
    Ambient,
    /// Explicit "show me" request — steers ONLY `target_session_id` / `target_principal_id`.
    Show,
}

/// Platform-agnostic spatial attention pointer riding on [`VolatilePresenceFrame`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresencePointer {
    pub id: String,
    pub stops: Vec<AttentionStop>,
    #[serde(default)]
    pub intent: PointerIntent,
    /// Strictly server-derived principal allowed to auto-glide on `Show` (never client-supplied).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_principal_id: Option<String>,
    /// Strictly server-derived single most-recently-active `"ui"` session for `target_principal_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_session_id: Option<String>,
    pub at_ms: u64,
    pub expires_at_ms: u64,
}

/// Result returned by `SessionRoster::set_pointer` / `SessionStore::set_channel_pointer`.
#[derive(Debug, Clone)]
pub struct PointResult {
    pub frame: VolatilePresenceFrame,
    pub pointer: PresencePointer,
    pub effective_ttl_ms: u64,
    pub live_target_windows: usize,
    pub downgraded_reason: Option<&'static str>,
}

fn percent_encode_param(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b',' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Sanitize a plain-text pointer caption (strip bidi/control chars, cap at 140 chars).
pub fn sanitize_pointer_caption(raw: &str) -> Option<String> {
    let clean: String = sanitize_display_name(raw, "")
        .chars()
        .take(140)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Encode a canonical [`AttentionStop`] to a lossless query/fragment string shared across Web & Native.
pub fn encode_attention_params(stop: &AttentionStop) -> String {
    let mut pairs: Vec<(&str, String)> = Vec::new();
    match &stop.target {
        TargetRef::Node { file, id, instance } => {
            if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                pairs.push(("file", f.to_string()));
            }
            pairs.push(("node", id.trim().to_string()));
            if let Some(idx) = instance {
                pairs.push(("instance", idx.to_string()));
            }
        }
        TargetRef::Region { file, rect, space } => {
            if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                pairs.push(("file", f.to_string()));
            }
            let nums: Vec<String> = rect
                .iter()
                .filter(|v| v.is_finite())
                .take(4)
                .map(|v| format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string())
                .collect();
            if nums.len() >= 2 {
                pairs.push(("region", nums.join(",")));
            }
            if let Some(sp) = space.as_deref().filter(|s| *s == "world" || *s == "norm") {
                pairs.push(("space", sp.to_string()));
            }
        }
        TargetRef::Layer { file, id } => {
            if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                pairs.push(("file", f.to_string()));
            }
            pairs.push(("layer", id.trim().to_string()));
        }
        TargetRef::Control { id, file, node_id } => {
            if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                pairs.push(("file", f.to_string()));
            }
            pairs.push(("control", id.trim().to_string()));
            if let Some(nid) = node_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                pairs.push(("node", nid.to_string()));
            }
        }
        TargetRef::File { file } => {
            pairs.push(("file", file.trim().to_string()));
        }
    }
    if let Some(ref pv) = stop.preview {
        if let Some(sc) = pv.scene.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            pairs.push(("scene", sc.to_string()));
        }
        if let Some(v) = pv.variant.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            pairs.push(("variant", v.to_string()));
        }
        if let Some(c) = pv.cue.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            pairs.push(("cue", c.to_string()));
        }
        if let Some(t) = pv.t.filter(|v| v.is_finite() && *v >= 0.0) {
            let ts = format!("{t:.3}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string();
            pairs.push(("t", ts));
        }
    }
    if stop.select == Some(true) {
        pairs.push(("select", "1".to_string()));
    }
    if let Some(cap) = stop.caption.as_deref().and_then(sanitize_pointer_caption) {
        pairs.push(("caption", cap));
    }
    pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={}", percent_encode_param(&v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Sanitize a caller- or host-supplied Studio `windowId` (1..=64 ASCII `[A-Za-z0-9_.-]`).
pub fn sanitize_window_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clean: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(64)
        .collect();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

/// Derive a deterministic opaque public `windowId` (`win_<12 hex>`) from a private `Mcp-Session-Id`
/// so browser URLs (`?window=...`) pair cleanly with an MCP session without ever leaking the raw
/// `Mcp-Session-Id` into URLs, bookmarks, or referrer headers.
pub fn derive_mcp_window_id(mcp_session_id: &str) -> String {
    let digest = Sha256::digest(format!("dotwork-window-v1:{mcp_session_id}").as_bytes());
    let mut hex = String::with_capacity(12);
    for b in &digest[..6] {
        hex.push_str(&format!("{b:02x}"));
    }
    format!("win_{hex}")
}

/// Append `&window=<windowId>` (or `?window=<windowId>`) to a Studio URL, preserving any `#hash`
/// fragment and replacing any prior `window=` query parameter cleanly.
pub fn append_window_param(studio_url: &str, window_id: Option<&str>) -> String {
    let Some(wid) = window_id.and_then(sanitize_window_id) else {
        return studio_url.to_string();
    };
    let (without_hash, hash) = match studio_url.split_once('#') {
        Some((pre, frag)) => (pre, Some(frag)),
        None => (studio_url, None),
    };
    let (base, existing_q) = match without_hash.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (without_hash, None),
    };
    let mut params: Vec<String> = existing_q
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with("window="))
        .map(str::to_string)
        .collect();
    params.push(format!("window={}", percent_encode_param(&wid)));
    let rebuilt = format!("{base}?{}", params.join("&"));
    match hash {
        Some(frag) => format!("{rebuilt}#{frag}"),
        None => rebuilt,
    }
}

/// Build both the Web `#hash` URL (`focusUrl`) and native `dotwork://` deep link (`deepLink`).
pub fn build_focus_urls(
    studio_url: &str,
    session_id: &str,
    stop: &AttentionStop,
) -> (String, String) {
    let params = encode_attention_params(stop);
    let base_web = studio_url.split('#').next().unwrap_or(studio_url);
    let focus_url = if params.is_empty() {
        base_web.to_string()
    } else {
        format!("{base_web}#{params}")
    };
    let deep_link = if params.is_empty() {
        format!("dotwork://session/{}", percent_encode_param(session_id))
    } else {
        format!(
            "dotwork://session/{}?{params}",
            percent_encode_param(session_id)
        )
    };
    (focus_url, deep_link)
}

/// Privacy hygiene on volatile fan-out: strip `Show` intent and target identity for non-matching peers
/// so untargeted collaborators never receive a steering directive.
pub fn sanitize_volatile_payload_for_subscriber(
    payload: &serde_json::Value,
    subscriber_principal_id: &str,
    subscriber_session_id: &str,
) -> serde_json::Value {
    let Some(pointer) = payload.pointer("/frame/pointer").and_then(|v| v.as_object()) else {
        return payload.clone();
    };
    let is_show = pointer.get("intent").and_then(|v| v.as_str()) == Some("show");
    if !is_show {
        return payload.clone();
    }
    let target_sess = pointer.get("targetSessionId").and_then(|v| v.as_str());
    let target_prin = pointer.get("targetPrincipalId").and_then(|v| v.as_str());
    let matches = match (target_sess, target_prin) {
        (Some(ts), _) => ts == subscriber_session_id,
        (None, Some(tp)) => tp == subscriber_principal_id,
        (None, None) => false,
    };
    if matches {
        return payload.clone();
    }
    let mut cloned = payload.clone();
    if let Some(ptr_obj) = cloned
        .pointer_mut("/frame/pointer")
        .and_then(|v| v.as_object_mut())
    {
        ptr_obj.insert("intent".to_string(), serde_json::json!("ambient"));
        ptr_obj.remove("targetPrincipalId");
        ptr_obj.remove("targetSessionId");
    }
    cloned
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
    /// Platform-agnostic spatial attention pointer (single stop or guided walkthrough).
    /// Strictly written by server-gated `presence.point`; never trusted from raw presence frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer: Option<PresencePointer>,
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
fn default_participant_kind() -> ParticipantKind {
    ParticipantKind::Human
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantSession {
    pub session_id: String,
    pub principal: Principal,
    /// Explicit participant role enum (`human` | `agent` | `tool`) — all participants share one
    /// unified roster, cursor, spotlight, and presence protocol regardless of kind.
    #[serde(default = "default_participant_kind")]
    pub kind: ParticipantKind,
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
    /// Stable per-window identity (`?window=<id>` or tab-minted on load, or agent's paired window key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_id: Option<String>,
    /// True when this window was explicitly bound via `?window=<id>` (or belongs to an agent's window key),
    /// preventing unrelated agents from hijacking it.
    #[serde(default)]
    pub window_bound: bool,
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
    /// Optional self-announced participant kind (`human` | `agent` | `tool`). Note: authorization
    /// (`ChannelPolicy` / `ToolPolicy`) is ALWAYS derived from the transport/auth boundary, never
    /// from this display/presence role enum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ParticipantKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_hash: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub features: ParticipantFeatures,
    /// Stable per-window identity (`?window=<id>` or tab-minted on load).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_id: Option<String>,
    /// True when `window_id` came from an explicit `?window=<id>` URL/host binding rather than a
    /// local load-time tab ID.
    #[serde(default)]
    pub window_bound: bool,
    /// Server-attested palette slot from a verified `X-Fourthplaces-Principal` proxy header
    /// (skipped during JSON deserialization so untrusted clients can never spoof colors).
    #[serde(skip)]
    pub attested_palette_slot: Option<u8>,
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

pub(super) fn default_topics() -> Vec<FeedTopic> {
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
