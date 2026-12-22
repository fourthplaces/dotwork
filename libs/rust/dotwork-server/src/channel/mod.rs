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

mod presence;
mod roster;
mod security;
mod storage;
mod types;
#[cfg(test)]
mod tests;

pub use roster::{JoinedChannel, SessionRoster, ThreadParticipantActivity, UpsertedPresence};
pub use security::{ChannelGrant, ChannelGrantRegistry, ChannelSecurityConfig, RateBucketKind, RateLimiter};
pub use storage::{AvatarStore, BlobStore};
pub use types::{
    append_window_param, authorize_command, build_focus_urls, derive_mcp_window_id,
    encode_attention_params, sanitize_display_name, sanitize_pointer_caption,
    sanitize_volatile_payload_for_subscriber, sanitize_window_id, ActivityScope, AttentionStop,
    CanvasSpotlight, ChannelPolicy, CursorChatBubble, CursorState, FeedTopic, HelloProfile,
    HelloRequest, ParticipantFeatures, ParticipantSession, PointResult, PointerIntent,
    PresencePointer, PreviewFrame, Principal, PrincipalBadge, SessionActivity,
    SessionLifecycleState, SurfaceFeatures, TargetRef, TypingSignal, ViewportState,
    VolatilePresenceFrame, WelcomeResponse, WorkspaceCommandKind, WorkspaceManifestSummary,
    CHANNEL_PROTOCOL_VERSION, DEFAULT_ACTIVITY_TTL_MS, DEFAULT_CURSOR_CHAT_TTL_MS,
    DEFAULT_GRANT_TTL_MS, DEFAULT_POINTER_TTL_MS, DEFAULT_SPOTLIGHT_TTL_MS,
    DEFAULT_SUSPEND_GRACE_MS, DEFAULT_TYPING_TTL_MS, MAX_AVATAR_ENTRIES, MAX_AVATAR_INPUT_DIM,
    MAX_AVATAR_OUTPUT_DIM, MAX_AVATAR_UPLOAD_BYTES, MAX_BLOB_BYTES, MAX_BLOB_ENTRIES,
    MAX_CHANNEL_GRANTS, MAX_CURSOR_CHAT_TTL_MS, MAX_DURABLE_REPLAY_EVENTS, MAX_POINTER_STOPS,
    MAX_POINTER_TTL_MS, MAX_RATE_BUCKETS, MAX_SPOTLIGHT_TTL_MS, MAX_TYPING_TTL_MS,
    STATELESS_EVICT_TTL_MS, STATELESS_IDLE_DECAY_MS, THREAD_ASKER_FRESHNESS_MS,
};

#[cfg(test)]
use types::default_topics;
