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
pub const DEFAULT_POINTER_TTL_MS: u64 = 60_000;
pub const MAX_POINTER_TTL_MS: u64 = 120_000;
pub const MAX_POINTER_STOPS: usize = 12;
pub const THREAD_ASKER_FRESHNESS_MS: u64 = 10 * 60 * 1000;
pub const DEFAULT_ACTIVITY_TTL_MS: u64 = 30_000;

static NEXT_CHANNEL_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_id(prefix: &str) -> String {
    let seq = NEXT_CHANNEL_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{seq}")
}

fn next_resume_token(_session_id: &str, _now_ms: u64) -> String {
    collab_guard::random_hex_token("rtok_", 24)
        .expect("OS CSPRNG unavailable for session resume token")
}

/// Single-source calm muted editorial participant accent palette from `collab_guard`
/// (shared identically across Rust, `@fourthplaces/surface-port` TS, and `SurfacePort.swift`).
use collab_guard::{palette_color_for_slot, DEFAULT_PARTICIPANT_PALETTE as PARTICIPANT_PALETTE};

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
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    std::env::var("DOTWORK_SERVER_TOKEN")
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                }),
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
    fn to_guard(&self) -> collab_guard::LocalhostGuard {
        let bearer = self
            .bearer_token
            .as_deref()
            .and_then(|s| collab_guard::NonEmptySecret::new(s).ok());
        let mut guard = collab_guard::LocalhostGuard::local_only(bearer);
        for host in &self.allowed_hosts {
            guard = guard.allow_host(host);
        }
        for origin in &self.allowed_origins {
            guard = guard.allow_origin(origin);
        }
        guard
    }

    /// Reject DNS rebinding by ensuring the HTTP `Host` header matches an allowlisted host.
    pub fn validate_host(&self, host_header: Option<&str>) -> Result<(), String> {
        let Some(raw) = host_header.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err("Rejected missing or empty Host header.".to_string());
        };
        crate::config::parse_authority_host(raw)
            .map_err(|e| format!("Rejected malformed Host header: {e}"))?;
        self.to_guard()
            .validate_host(Some(raw))
            .map_err(|e| format!("Rejected disallowed Host header: {e}"))
    }

    /// Block cross-origin WebSocket hijacks from arbitrary browser tabs.
    /// Non-browser clients omit `Origin` and authenticate via bearer token (when configured).
    pub fn validate_ws_origin(&self, origin_header: Option<&str>) -> Result<(), String> {
        if let Some(raw) = origin_header {
            crate::config::parse_origin_host(raw)
                .map_err(|e| format!("Rejected malformed WebSocket Origin: {e}"))?;
        }
        self.to_guard()
            .validate_origin(origin_header)
            .map_err(|e| format!("Rejected cross-origin WebSocket Origin: {e}"))
    }

    /// Verify optional per-launch bearer token (supplied via `Authorization: Bearer ...` or legacy `?token=...`).
    pub fn verify_bearer(
        &self,
        auth_header: Option<&str>,
        query_token: Option<&str>,
    ) -> Result<(), String> {
        let Some(expected) = self.bearer_token.as_deref() else {
            return Ok(());
        };
        let presented = collab_guard::LocalhostGuard::extract_bearer(auth_header)
            .or_else(|| query_token.map(str::trim).filter(|s| !s.is_empty()));
        match presented {
            Some(tok) if collab_guard::constant_time_eq(tok.as_bytes(), expected.as_bytes()) => {
                Ok(())
            }
            _ => Err("Unauthorized: missing or invalid Dotwork bearer token.".to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RateBucketKind {
    DocMutate,
    ThreadPost,
    VolatilePresence,
    PointerShow,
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
            RateBucketKind::PointerShow => (10_000, 6usize),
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
                RateBucketKind::PointerShow => 10_000,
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
        let workspace_id = workspace_id.into();
        let token = collab_guard::random_hex_token("dwg_", 24)
            .expect("OS CSPRNG unavailable for channel grant token");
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
    /// Optional explicit idle TTL (ms) for ephemeral/stateless participants (HTTP/MCP callers,
    /// transient Swarm workers). `None` means persistent WS/gRPC lifecycle (or default stateless TTL).
    ttl_ms: Option<u64>,
    /// Optional rich `StudioFocus` snapshot (bounding `rects`, `live_ui`, `layers`, `locked_params`)
    /// co-located with `VolatilePresenceFrame` so every participant shares one backing store.
    focus_snapshot: Option<StudioFocus>,
    /// Optional connection discriminator for multi-tab / concurrent-turn ephemeral participants.
    connection_id: Option<String>,
    topics: HashSet<FeedTopic>,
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
                        let ch_id = next_id("ch");
                        entry.session.channel_id = Some(ch_id.clone());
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
            // Security invariant: raw volatile presence frames can NEVER forge `pointer` (`intent: Show`
            // or `target_*`). Always preserve only the server-gated previous pointer if unexpired.
            frame.pointer = prev
                .pointer
                .as_ref()
                .filter(|p| p.expires_at_ms > now_ms)
                .cloned();
            if frame.following_session_id.is_none() {
                frame.following_session_id = prev.following_session_id.clone();
            }
        } else {
            frame.pointer = None;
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

    fn is_live_ui_session(sess: &ParticipantSession) -> bool {
        if sess.state != SessionLifecycleState::Connected {
            return false;
        }
        if sess.capabilities.iter().any(|c| c == "ui") {
            return true;
        }
        if sess.capabilities.iter().any(|c| c == "headless") {
            return false;
        }
        matches!(
            sess.principal.badge,
            PrincipalBadge::Local | PrincipalBadge::Guest
        ) && !sess.principal.is_delegated()
    }

    /// Count live interactive UI sessions currently connected for `principal_id`.
    pub fn count_live_ui_sessions_for(&self, principal_id: &str) -> usize {
        self.sessions
            .values()
            .filter(|e| {
                e.session.principal.id == principal_id && Self::is_live_ui_session(&e.session)
            })
            .count()
    }

    /// Return the single most-recently-active live UI `sessionId` for `principal_id` (`E15`).
    pub fn most_recent_ui_session_for(&self, principal_id: &str) -> Option<String> {
        self.sessions
            .values()
            .filter(|e| {
                e.session.principal.id == principal_id && Self::is_live_ui_session(&e.session)
            })
            .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
            .map(|e| e.session.session_id.clone())
    }

    /// Update the `window_id` / `window_bound` metadata on an existing session (e.g. MCP session).
    pub fn set_session_window(
        &mut self,
        session_id: &str,
        window_id: Option<&str>,
        window_bound: bool,
    ) {
        if let Some(entry) = self.sessions.get_mut(session_id) {
            let clean = window_id.and_then(sanitize_window_id);
            entry.session.window_bound = window_bound && clean.is_some();
            entry.session.window_id = clean;
        }
    }

    /// Resolve the live connected UI session matching `window_id` (most recently active if duplicated).
    pub fn resolve_ui_session_for_window(&self, window_id: &str) -> Option<&ParticipantSession> {
        let clean = sanitize_window_id(window_id)?;
        self.sessions
            .values()
            .filter(|e| {
                Self::is_live_ui_session(&e.session)
                    && e.session.window_id.as_deref() == Some(clean.as_str())
            })
            .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
            .map(|e| &e.session)
    }

    /// Return true if at least one live connected UI session is present in the channel roster.
    pub fn has_any_live_ui_session(&self) -> bool {
        self.sessions
            .values()
            .any(|e| Self::is_live_ui_session(&e.session))
    }

    /// Resolve the single live connected UI session eligible for `caller_window_id` to observe or
    /// visually capture, using the same fail-closed isolation boundary as steering:
    /// 1. Exact `window_id` match when `caller_window_id` is set.
    /// 2. Unclaimed (`!window_bound`) live UI sessions:
    ///    - When `caller_window_id` is set: eligible ONLY when unambiguously 1 unclaimed tab exists
    ///      (0 or 2+ -> `None`, never borrowing a tab bound to another agent or guessing among tabs).
    ///    - When `caller_window_id` is `None`: most recently active unclaimed UI session (still never
    ///      borrowing a tab explicitly bound to an agent).
    pub fn resolve_ui_session_for_caller(
        &self,
        caller_window_id: Option<&str>,
    ) -> Option<&ParticipantSession> {
        let clean_caller = caller_window_id.and_then(sanitize_window_id);
        if let Some(ref cwid) = clean_caller {
            if let Some(matched) = self.resolve_ui_session_for_window(cwid) {
                return Some(matched);
            }
        }
        let unclaimed: Vec<&SessionEntry> = self
            .sessions
            .values()
            .filter(|e| Self::is_live_ui_session(&e.session) && !e.session.window_bound)
            .collect();
        if clean_caller.is_some() {
            if unclaimed.len() == 1 {
                Some(&unclaimed[0].session)
            } else {
                None
            }
        } else {
            unclaimed
                .into_iter()
                .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
                .map(|e| &e.session)
        }
    }

    /// Resolve the target live UI `sessionId` for a delegated personal agent (`Rule B`) using the
    /// fail-closed window-isolation ladder:
    /// 1. Live UI window owned by `owner_pid` whose `window_id` matches `caller_window_id`.
    /// 2. Live UI window owned by `owner_pid` (not bound to a *different* window) explicitly
    ///    following `caller_session_id`.
    /// 3. Unclaimed live UI windows owned by `owner_pid` (`!window_bound` and not following a
    ///    different peer):
    ///    - When `caller_window_id` is set: steer ONLY if unambiguously 1 unclaimed window exists
    ///      (0 -> `no_matching_window`, 2+ -> `ambiguous_target_window` so unrelated windows are
    ///      never hijacked).
    ///    - When `caller_window_id` is None (non-window-scoped personal agent): steer the most
    ///      recent unclaimed window (preserving Mac↔iPad handoff while still respecting windows
    ///      explicitly bound to other agents).
    fn resolve_delegated_ui_session(
        &self,
        owner_pid: &str,
        caller_session_id: &str,
        caller_window_id: Option<&str>,
    ) -> (Option<String>, Option<&'static str>) {
        let live_owned: Vec<&SessionEntry> = self
            .sessions
            .values()
            .filter(|e| e.session.principal.id == owner_pid && Self::is_live_ui_session(&e.session))
            .collect();
        if live_owned.is_empty() {
            return if caller_window_id.is_some() {
                (None, Some("no_matching_window"))
            } else {
                (None, None)
            };
        }

        // 1. Exact `windowId` match (hard window pairing).
        if let Some(cwid) = caller_window_id {
            if let Some(matched) = live_owned
                .iter()
                .filter(|e| e.session.window_id.as_deref() == Some(cwid))
                .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
            {
                return (Some(matched.session.session_id.clone()), None);
            }
        }

        // 2. Live UI window explicitly following this calling agent (and not bound to another window).
        if let Some(follower) = live_owned
            .iter()
            .filter(|e| {
                let bound_elsewhere = e.session.window_bound
                    && e.session.window_id.as_deref() != caller_window_id;
                !bound_elsewhere
                    && e.session
                        .presence
                        .as_ref()
                        .and_then(|p| p.following_session_id.as_deref())
                        == Some(caller_session_id)
            })
            .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
        {
            return (Some(follower.session.session_id.clone()), None);
        }

        // 3. Unclaimed live UI windows (never steal a window bound to a different agent or
        //    actively following a different peer).
        let unclaimed: Vec<&&SessionEntry> = live_owned
            .iter()
            .filter(|e| {
                if e.session.window_bound {
                    return false;
                }
                let following_other = e
                    .session
                    .presence
                    .as_ref()
                    .and_then(|p| p.following_session_id.as_deref())
                    .is_some_and(|fid| fid != caller_session_id);
                !following_other
            })
            .collect();

        if caller_window_id.is_some() {
            match unclaimed.len() {
                0 => (None, Some("no_matching_window")),
                1 => (Some(unclaimed[0].session.session_id.clone()), None),
                _ => (None, Some("ambiguous_target_window")),
            }
        } else {
            let best = unclaimed
                .into_iter()
                .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
                .map(|e| e.session.session_id.clone());
            if best.is_some() {
                (best, None)
            } else {
                (None, Some("no_matching_window"))
            }
        }
    }

    /// Set a server-gated platform-agnostic [`PresencePointer`] on `session_id` with fail-closed
    /// requester scoping:
    /// - **Rule A (Thread asker):** If `thread_asker` `(principal_id, optional session_id)` is provided
    ///   (derived server-side from the Room log), `Show` targets strictly that asking user's session.
    /// - **Rule B (Delegated personal agent):** If caller has `on_behalf_of == Some(owner_pid)`,
    ///   `Show` targets strictly a live UI session owned by `owner_pid` (preferring an explicitly
    ///   requested session ONLY if owned by `owner_pid`, else the single most-recently-active UI session).
    /// - **Rule C (Self cross-device handoff):** If a human targets another live UI session owned by
    ///   their own `principal.id` (e.g., Mac → own iPad), `Show` is allowed strictly to that session.
    /// - **Rule D (Human-to-other or unscoped):** Downgraded to `Ambient` with `target_* = None`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_pointer(
        &mut self,
        session_id: &str,
        raw_stops: Vec<AttentionStop>,
        requested_intent: PointerIntent,
        requested_target_session_id: Option<&str>,
        thread_asker: Option<(String, Option<String>)>,
        ttl_ms: Option<u64>,
        rate_limited: bool,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<PointResult, String> {
        if raw_stops.is_empty() {
            return Err("Pointer requires at least 1 stop.".to_string());
        }
        let (caller_principal, caller_window_id) = {
            let entry = self
                .sessions
                .get(session_id)
                .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
            (
                entry.session.principal.clone(),
                entry.session.window_id.clone(),
            )
        };

        // Sanitize stops (cap count & caption length).
        let stops: Vec<AttentionStop> = raw_stops
            .into_iter()
            .take(MAX_POINTER_STOPS)
            .map(|mut st| {
                st.caption = st.caption.as_deref().and_then(sanitize_pointer_caption);
                st
            })
            .collect();

        let req_target_sid = requested_target_session_id
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut effective_intent = requested_intent;
        let mut target_principal_id: Option<String> = None;
        let mut target_session_id: Option<String> = None;
        let mut live_target_windows: usize = 0;
        let mut downgraded_reason: Option<&'static str> = None;

        if requested_intent == PointerIntent::Show {
            if rate_limited {
                effective_intent = PointerIntent::Ambient;
                downgraded_reason = Some("rate_limited");
            } else if let Some((asker_pid, asker_sid)) = thread_asker {
                // Rule A: Thread-scoped reply to a specific human's question.
                let allowed_check = req_target_sid.map(|ts| {
                    self.sessions.get(ts).is_some_and(|e| {
                        e.session.principal.id == asker_pid && Self::is_live_ui_session(&e.session)
                    })
                });
                if allowed_check == Some(false) {
                    effective_intent = PointerIntent::Ambient;
                    downgraded_reason = Some("target_not_thread_requester");
                } else {
                    live_target_windows = self.count_live_ui_sessions_for(&asker_pid);
                    let chosen_sid = req_target_sid
                        .map(str::to_string)
                        .or_else(|| {
                            asker_sid.filter(|sid| {
                                self.sessions.get(sid).is_some_and(|e| {
                                    e.session.principal.id == asker_pid
                                        && Self::is_live_ui_session(&e.session)
                                })
                            })
                        })
                        .or_else(|| self.most_recent_ui_session_for(&asker_pid));
                    target_principal_id = Some(asker_pid);
                    target_session_id = chosen_sid;
                }
            } else if let Some(owner_pid) = caller_principal.on_behalf_of.clone() {
                // Rule B: Delegated personal agent acting `onBehalfOf` owner_pid.
                if let Some(ts) = req_target_sid {
                    let owned_and_live = self.sessions.get(ts).is_some_and(|e| {
                        e.session.principal.id == owner_pid && Self::is_live_ui_session(&e.session)
                    });
                    if owned_and_live {
                        live_target_windows = self.count_live_ui_sessions_for(&owner_pid);
                        target_principal_id = Some(owner_pid);
                        target_session_id = Some(ts.to_string());
                    } else {
                        effective_intent = PointerIntent::Ambient;
                        downgraded_reason = Some("target_not_owned_by_delegator");
                    }
                } else {
                    live_target_windows = self.count_live_ui_sessions_for(&owner_pid);
                    let (chosen_sid, reason) = self.resolve_delegated_ui_session(
                        &owner_pid,
                        session_id,
                        caller_window_id.as_deref(),
                    );
                    if let Some(reason) = reason {
                        effective_intent = PointerIntent::Ambient;
                        downgraded_reason = Some(reason);
                    } else {
                        target_session_id = chosen_sid;
                        target_principal_id = Some(owner_pid);
                    }
                }
            } else if let Some(ts) = req_target_sid {
                // Rule C: Self cross-device handoff (human Mac → own iPad).
                let is_own_other_device = ts != session_id
                    && self.sessions.get(ts).is_some_and(|e| {
                        e.session.principal.id == caller_principal.id
                            && Self::is_live_ui_session(&e.session)
                    });
                if is_own_other_device {
                    live_target_windows = 1;
                    target_principal_id = Some(caller_principal.id.clone());
                    target_session_id = Some(ts.to_string());
                } else {
                    effective_intent = PointerIntent::Ambient;
                    downgraded_reason = Some("consent_required");
                }
            } else {
                // Rule D: Human-to-other or unscoped peer cannot force-steer.
                effective_intent = PointerIntent::Ambient;
                downgraded_reason = Some("consent_required");
            }
        } else if let Some(owner_pid) = caller_principal.on_behalf_of.as_deref() {
            live_target_windows = self.count_live_ui_sessions_for(owner_pid);
        }

        let effective_ttl = ttl_ms
            .unwrap_or(DEFAULT_POINTER_TTL_MS)
            .clamp(1_500, MAX_POINTER_TTL_MS);

        let pointer = PresencePointer {
            id: next_id("ptr"),
            stops: stops.clone(),
            intent: effective_intent,
            target_principal_id,
            target_session_id,
            at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(effective_ttl),
        };

        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        // Mirror first stop's document/node onto regular presence fields so Follow Mode & presence bar stay aligned.
        if let Some(first) = stops.first() {
            match &first.target {
                TargetRef::Node { file, id, .. } => {
                    if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        frame.active_document = Some(f.to_string());
                    }
                    if !id.trim().is_empty() {
                        frame.selection = vec![id.trim().to_string()];
                    }
                }
                TargetRef::Layer { file, id } => {
                    if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        frame.active_document = Some(f.to_string());
                    }
                    if !id.trim().is_empty() {
                        frame.selection = vec![id.trim().to_string()];
                    }
                }
                TargetRef::File { file } => {
                    if !file.trim().is_empty() {
                        frame.active_document = Some(file.trim().to_string());
                    }
                }
                TargetRef::Region { file, .. } | TargetRef::Control { file, .. } => {
                    if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        frame.active_document = Some(f.to_string());
                    }
                }
            }
            let activity_label = if stops.len() > 1 {
                Some(format!("Walkthrough ({} stops)", stops.len()))
            } else {
                first.caption.clone()
            };
            if let Some(label) = activity_label {
                frame.activity = SessionActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(label),
                    scope: frame.active_document.clone().map(|document| ActivityScope::Document { document }),
                    expires_at_ms: Some(now_ms.saturating_add(DEFAULT_ACTIVITY_TTL_MS)),
                };
            }
        }
        frame.pointer = Some(pointer.clone());
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok(PointResult {
            frame,
            pointer,
            effective_ttl_ms: effective_ttl,
            live_target_windows,
            downgraded_reason,
        })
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
                .pointer
                .as_ref()
                .is_some_and(|p| p.expires_at_ms <= now_ms)
            {
                pres.pointer = None;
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
            pointer: prev.pointer,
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
                ..Default::default()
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

    #[test]
    fn pf1_pf2_pf3_pf4_pf5_pointer_scoping_fanout_and_uri_codec() {
        let mut roster = SessionRoster::new();
        let ui_hello = |name: &str| HelloRequest {
            protocol_version: 1,
            workspace_id: "ws-pf".into(),
            resume_token: None,
            profile: HelloProfile {
                name: name.into(),
                avatar_hash: None,
                capabilities: vec!["ui".into(), "followable".into()],
                features: ParticipantFeatures::default(),
                ..Default::default()
            },
            topics: default_topics(),
            cursors: BTreeMap::new(),
            stateless: false,
        };
        let agent_hello = |name: &str| HelloRequest {
            protocol_version: 1,
            workspace_id: "ws-pf".into(),
            resume_token: None,
            profile: HelloProfile {
                name: name.into(),
                avatar_hash: None,
                capabilities: vec!["headless".into()],
                features: ParticipantFeatures::default(),
                ..Default::default()
            },
            topics: default_topics(),
            cursors: BTreeMap::new(),
            stateless: true,
        };

        let claude = roster.join_or_resume(
            Principal::delegated("mcp:claude", "p:craig", ChannelPolicy::Owner),
            &agent_hello("Claude"),
            1_000,
        );
        let sample_stop = || AttentionStop {
            target: TargetRef::Node {
                file: Some("header.pc".into()),
                id: "NotificationBadge".into(),
                instance: Some(1),
            },
            caption: Some("Clips at 320px".into()),
            preview: Some(PreviewFrame {
                scene: Some("Dusk".into()),
                variant: None,
                cue: None,
                t: Some(1.4),
            }),
            select: Some(true),
        };

        // PF5: No live UI window open -> live_target_windows == 0, valid focusUrl & deepLink.
        let r0 = roster
            .set_pointer(
                &claude.session.session_id,
                vec![sample_stop()],
                PointerIntent::Show,
                None,
                None,
                None,
                false,
                1,
                1,
                1_100,
            )
            .expect("set_pointer with 0 windows");
        assert_eq!(r0.live_target_windows, 0);
        assert_eq!(r0.pointer.target_session_id, None);
        let (focus_url, deep_link) =
            build_focus_urls("http://127.0.0.1:8651/studio/?session=ws-pf", "ws-pf", &sample_stop());
        assert!(focus_url.contains("#file=header.pc&node=NotificationBadge&instance=1"));
        assert!(focus_url.contains("scene=Dusk&t=1.4&select=1&caption=Clips+at+320px"));
        assert!(deep_link.starts_with("dotwork://session/ws-pf?file=header.pc&node=NotificationBadge"));

        // Connect Craig on Mac (active at t=2000), Craig on iPad (active at t=1500), and Alex on iPad (t=2500).
        let craig_ipad = roster.join_or_resume(
            Principal::local_owner("p:craig"),
            &ui_hello("Craig iPad"),
            1_500,
        );
        let craig_mac = roster.join_or_resume(
            Principal::local_owner("p:craig"),
            &ui_hello("Craig Mac"),
            2_000,
        );
        let alex_ipad = roster.join_or_resume(
            Principal {
                id: "p:alex".into(),
                policy: ChannelPolicy::Editor,
                on_behalf_of: None,
                badge: PrincipalBadge::Guest,
            },
            &ui_hello("Alex"),
            2_500,
        );

        // PF1 + PF3: Claude (on_behalf_of: p:craig) steers Craig's most-recently-active Mac, NEVER Alex.
        let r1 = roster
            .set_pointer(
                &claude.session.session_id,
                vec![sample_stop()],
                PointerIntent::Show,
                None,
                None,
                None,
                false,
                1,
                2,
                3_000,
            )
            .expect("PF1/PF3");
        assert_eq!(r1.live_target_windows, 2);
        assert_eq!(r1.pointer.intent, PointerIntent::Show);
        assert_eq!(r1.pointer.target_principal_id.as_deref(), Some("p:craig"));
        assert_eq!(
            r1.pointer.target_session_id.as_deref(),
            Some(craig_mac.session.session_id.as_str())
        );

        // Fan-out privacy hygiene: Craig Mac sees Show; Alex sees Ambient with target_* stripped.
        let raw_payload = serde_json::json!({ "frame": r1.frame });
        let for_craig_mac = sanitize_volatile_payload_for_subscriber(
            &raw_payload,
            "p:craig",
            &craig_mac.session.session_id,
        );
        assert_eq!(for_craig_mac.pointer("/frame/pointer/intent").and_then(|v| v.as_str()), Some("show"));
        let for_alex = sanitize_volatile_payload_for_subscriber(
            &raw_payload,
            "p:alex",
            &alex_ipad.session.session_id,
        );
        assert_eq!(for_alex.pointer("/frame/pointer/intent").and_then(|v| v.as_str()), Some("ambient"));
        assert!(for_alex.pointer("/frame/pointer/targetSessionId").is_none());

        // PF3 part 2: Craig touches iPad -> next Show targets Craig's iPad!
        roster.touch(&craig_ipad.session.session_id, 3_500);
        let r3 = roster
            .set_pointer(
                &claude.session.session_id,
                vec![sample_stop()],
                PointerIntent::Show,
                None,
                None,
                None,
                false,
                1,
                2,
                3_600,
            )
            .expect("PF3 iPad switch");
        assert_eq!(
            r3.pointer.target_session_id.as_deref(),
            Some(craig_ipad.session.session_id.as_str())
        );

        // PF1 cross-peer rejection: Claude explicitly requesting Alex's session is downgraded to Ambient.
        let r_denied = roster
            .set_pointer(
                &claude.session.session_id,
                vec![sample_stop()],
                PointerIntent::Show,
                Some(&alex_ipad.session.session_id),
                None,
                None,
                false,
                1,
                2,
                3_700,
            )
            .expect("PF1 cross-peer downgrade");
        assert_eq!(r_denied.pointer.intent, PointerIntent::Ambient);
        assert_eq!(r_denied.downgraded_reason, Some("target_not_owned_by_delegator"));

        // PF2: Thread-scoped shared room agent replying to Alex targets strictly Alex.
        let shared_agent = roster.join_or_resume(
            Principal {
                id: "agent:shared".into(),
                policy: ChannelPolicy::Editor,
                on_behalf_of: None,
                badge: PrincipalBadge::Delegated,
            },
            &agent_hello("Shared Designer"),
            3_800,
        );
        let r2 = roster
            .set_pointer(
                &shared_agent.session.session_id,
                vec![sample_stop()],
                PointerIntent::Show,
                None,
                Some(("p:alex".into(), Some(alex_ipad.session.session_id.clone()))),
                None,
                false,
                1,
                2,
                3_900,
            )
            .expect("PF2 thread-scoped");
        assert_eq!(r2.pointer.intent, PointerIntent::Show);
        assert_eq!(
            r2.pointer.target_session_id.as_deref(),
            Some(alex_ipad.session.session_id.as_str())
        );

        // PF4: Self cross-device handoff (Craig Mac -> Craig iPad) succeeds; Craig Mac -> Alex downgrades.
        let r_self = roster
            .set_pointer(
                &craig_mac.session.session_id,
                vec![sample_stop()],
                PointerIntent::Show,
                Some(&craig_ipad.session.session_id),
                None,
                None,
                false,
                1,
                2,
                4_000,
            )
            .expect("PF4 self handoff");
        assert_eq!(r_self.pointer.intent, PointerIntent::Show);
        assert_eq!(
            r_self.pointer.target_session_id.as_deref(),
            Some(craig_ipad.session.session_id.as_str())
        );
        let r_other = roster
            .set_pointer(
                &craig_mac.session.session_id,
                vec![sample_stop()],
                PointerIntent::Show,
                Some(&alex_ipad.session.session_id),
                None,
                None,
                false,
                1,
                2,
                4_100,
            )
            .expect("PF4 peer rejection");
        assert_eq!(r_other.pointer.intent, PointerIntent::Ambient);
        assert_eq!(r_other.downgraded_reason, Some("consent_required"));
    }

    #[test]
    fn window_id_isolation_fail_closed_ladder_prevents_cross_stream_hijacking() {
        let mut roster = SessionRoster::default();
        let make_ui = |name: &str, wid: Option<&str>, bound: bool| HelloRequest {
            protocol_version: 1,
            workspace_id: "ws-win".into(),
            resume_token: None,
            profile: HelloProfile {
                name: name.into(),
                capabilities: vec!["ui".into(), "stage".into()],
                window_id: wid.map(str::to_string),
                window_bound: bound,
                ..Default::default()
            },
            topics: vec![FeedTopic::Presence],
            cursors: BTreeMap::new(),
            stateless: false,
        };
        let make_agent = |name: &str, wid: &str| HelloRequest {
            protocol_version: 1,
            workspace_id: "ws-win".into(),
            resume_token: None,
            profile: HelloProfile {
                name: name.into(),
                capabilities: vec!["headless".into()],
                window_id: Some(wid.into()),
                window_bound: true,
                ..Default::default()
            },
            topics: vec![FeedTopic::Presence],
            cursors: BTreeMap::new(),
            stateless: true,
        };
        let stop = || AttentionStop {
            target: TargetRef::Node {
                file: Some("spacing-variations.pc".into()),
                id: "Density01_Current".into(),
                instance: None,
            },
            caption: Some("Density card".into()),
            preview: None,
            select: Some(true),
        };

        let win_a_key = derive_mcp_window_id("mcp-chat-a");
        let win_b_key = derive_mcp_window_id("mcp-chat-b");
        assert_ne!(win_a_key, win_b_key);
        assert!(win_a_key.starts_with("win_"));
        assert!(!win_a_key.contains("mcp-chat-a"), "opaque windowId must not leak raw Mcp-Session-Id");
        assert_eq!(
            append_window_param("http://127.0.0.1:8651/studio/?session=s1&layout=slim#node=Hero", Some(&win_a_key)),
            format!("http://127.0.0.1:8651/studio/?session=s1&layout=slim&window={win_a_key}#node=Hero"),
        );

        let chat_a = roster.join_or_resume(
            Principal::delegated("mcp:chat-a", "p:local-owner", ChannelPolicy::Owner),
            &make_agent("Antigravity A", &win_a_key),
            1_000,
        );
        let chat_b = roster.join_or_resume(
            Principal::delegated("mcp:chat-b", "p:local-owner", ChannelPolicy::Owner),
            &make_agent("Antigravity B", &win_b_key),
            1_050,
        );

        // 1. Two URL-bound windows: even when Window B is touched MORE RECENTLY, Chat A steers ONLY Window A.
        let win_a = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_ui("Designer A", Some(&win_a_key), true),
            1_100,
        );
        let win_b = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_ui("Designer B", Some(&win_b_key), true),
            2_500,
        );
        roster.touch(&win_b.session.session_id, 3_000);

        let r_a = roster
            .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 1, 3_100)
            .expect("Chat A show");
        assert_eq!(r_a.pointer.intent, PointerIntent::Show);
        assert_eq!(r_a.pointer.target_session_id.as_deref(), Some(win_a.session.session_id.as_str()));

        let r_b = roster
            .set_pointer(&chat_b.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 2, 3_200)
            .expect("Chat B show");
        assert_eq!(r_b.pointer.intent, PointerIntent::Show);
        assert_eq!(r_b.pointer.target_session_id.as_deref(), Some(win_b.session.session_id.as_str()));

        // 2. Hard isolation: if Window A closes while Window B (bound to Chat B) stays open,
        //    Chat A MUST NOT hijack Window B — fails closed to Ambient (`no_matching_window`).
        roster.evict_session(&win_a.session.session_id);
        let r_closed = roster
            .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 3, 3_300)
            .expect("Chat A with closed window");
        assert_eq!(r_closed.pointer.intent, PointerIntent::Ambient);
        assert_eq!(r_closed.pointer.target_session_id, None);
        assert_eq!(r_closed.downgraded_reason, Some("no_matching_window"));

        // 3. Reopening Window A with the same `?window=` key immediately re-pairs to Chat A.
        let win_a_reopened = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_ui("Designer A2", Some(&win_a_key), true),
            3_400,
        );
        let r_reopened = roster
            .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 4, 3_500)
            .expect("Chat A after reopen");
        assert_eq!(r_reopened.pointer.intent, PointerIntent::Show);
        assert_eq!(
            r_reopened.pointer.target_session_id.as_deref(),
            Some(win_a_reopened.session.session_id.as_str()),
        );

        // 4. Close both bound windows -> test manual tabs (unclaimed `window_bound: false`).
        roster.evict_session(&win_a_reopened.session.session_id);
        roster.evict_session(&win_b.session.session_id);

        // 4a. Single manual tab -> zero-friction steering works!
        let tab1 = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_ui("Tab 1", Some("tab_111"), false),
            4_000,
        );
        let r_single = roster
            .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 5, 4_100)
            .expect("single unclaimed tab");
        assert_eq!(r_single.pointer.intent, PointerIntent::Show);
        assert_eq!(r_single.pointer.target_session_id.as_deref(), Some(tab1.session.session_id.as_str()));

        // 4b. Open a second manual tab -> 2 unclaimed tabs is AMBIGUOUS -> fail closed instead of hijacking!
        let tab2 = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_ui("Tab 2", Some("tab_222"), false),
            4_200,
        );
        let r_ambig = roster
            .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 6, 4_300)
            .expect("ambiguous unclaimed tabs");
        assert_eq!(r_ambig.pointer.intent, PointerIntent::Ambient);
        assert_eq!(r_ambig.pointer.target_session_id, None);
        assert_eq!(r_ambig.downgraded_reason, Some("ambiguous_target_window"));

        // 4c. User follows Chat A in Tab 1 while designing in Tab 2 (Tab 2 touched more recently):
        //     Chat A steers ONLY Tab 1, and Chat B steers ONLY Tab 2 (the sole tab not following Chat A)!
        roster
            .set_following(&tab1.session.session_id, Some(chat_a.session.session_id.clone()), 1, 6, 4_350)
            .expect("tab1 follows chat_a");
        roster.touch(&tab2.session.session_id, 4_400);

        let r_follow_a = roster
            .set_pointer(&chat_a.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 7, 4_500)
            .expect("Chat A steers follower Tab 1");
        assert_eq!(r_follow_a.pointer.intent, PointerIntent::Show);
        assert_eq!(r_follow_a.pointer.target_session_id.as_deref(), Some(tab1.session.session_id.as_str()));

        let r_chat_b_tab2 = roster
            .set_pointer(&chat_b.session.session_id, vec![stop()], PointerIntent::Show, None, None, None, false, 1, 8, 4_600)
            .expect("Chat B does not steal Tab 1 (following Chat A), steers unclaimed Tab 2");
        assert_eq!(r_chat_b_tab2.pointer.intent, PointerIntent::Show);
        assert_eq!(r_chat_b_tab2.pointer.target_session_id.as_deref(), Some(tab2.session.session_id.as_str()));
    }

    #[test]
    fn rejoining_same_window_id_evicts_prior_ghost_session() {
        let mut roster = SessionRoster::default();
        let make_hello = |window_id: &str| HelloRequest {
            protocol_version: 1,
            workspace_id: "ws-1".to_string(),
            resume_token: None,
            profile: HelloProfile {
                name: "Designer".to_string(),
                kind: Some(ParticipantKind::Human),
                capabilities: vec!["ui".to_string(), "presence".to_string()],
                window_id: Some(window_id.to_string()),
                window_bound: false,
                ..Default::default()
            },
            topics: vec![FeedTopic::Presence],
            cursors: BTreeMap::new(),
            stateless: false,
        };

        let first = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_hello("tab_reload_1"),
            1_000,
        );
        let second_tab = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_hello("tab_other_2"),
            1_100,
        );
        assert_eq!(roster.list().len(), 2);

        // Reloading tab_reload_1 without a clean bye replaces first in-place without touching tab_other_2.
        let reloaded = roster.join_or_resume(
            Principal::local_owner("p:local-owner"),
            &make_hello("tab_reload_1"),
            1_200,
        );
        let ids: Vec<String> = roster.list().into_iter().map(|s| s.session_id).collect();
        assert!(!ids.contains(&first.session.session_id), "old session for same window must be evicted");
        assert!(ids.contains(&reloaded.session.session_id));
        assert!(ids.contains(&second_tab.session.session_id));
        assert_eq!(ids.len(), 2);
    }
}
