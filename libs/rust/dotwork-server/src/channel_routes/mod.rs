//! Two-Lane `WorkspaceChannel` WebSocket endpoint (`/api/dotwork/workspaces/{id}/channel`),
//! content-addressed raster Avatar endpoints (`/api/dotwork/avatars`), and Room cancel/roster
//! HTTP routes enforcing Blueprint §4 & §5 (Origin/Host/Bearer localhost threat model).

use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use crate::channel::{ChannelPolicy, FeedTopic, Principal};
use crate::sessions::SessionStore;

mod commands;
mod driver;
mod http;

pub(crate) use driver::schedule_volatile_expiry;
pub use driver::workspace_channel_ws;
pub use http::{
    cancel_room_thread_http, channel_protocol_schema_summary, create_workspace_grant_http,
    serve_avatar, serve_workspace_blob, upload_avatar, upload_workspace_blob,
    workspace_roster_http, BlobUploadQuery, CreateGrantRequest,
};

#[derive(Debug, Default, serde::Deserialize)]
pub struct ChannelQuery {
    #[serde(default)]
    pub token: Option<String>,
    /// Server-minted capability/delegation grant token (`dwg_...`) binding this connection to a
    /// verified `Principal` & `ChannelPolicy`. Untrusted query params may never self-declare
    /// `principal`, `policy`, or `on_behalf_of`.
    #[serde(default)]
    pub grant: Option<String>,
    #[serde(default)]
    pub grace_ms: Option<u64>,
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct SecurityTokenQuery {
    #[serde(default)]
    pub token: Option<String>,
}

fn verify_http_security(
    store: &SessionStore,
    headers: &HeaderMap,
    query_token: Option<&str>,
) -> Result<(), Response> {
    let sec = store.security_config();
    let host_hdr = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    if let Err(err) = sec.validate_host(host_hdr) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response());
    }
    let auth_hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if let Err(err) = sec.verify_bearer(auth_hdr, query_token) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response());
    }
    Ok(())
}

pub(crate) fn event_topic(event_type: &str) -> Option<FeedTopic> {
    if let Some(topic) = crate::sessions::channel_ops::durable_event_topic(event_type) {
        return Some(topic);
    }
    match event_type {
        "synthesis_progress"
        | "exploration_event"
        | "exploration_promoted"
        | "taste_memory_updated"
        | "export_progress" => Some(FeedTopic::Docs),
        "agent_step" | "chat_delta" => Some(FeedTopic::Threads),
        "presence_volatile" => Some(FeedTopic::Presence),
        _ => None,
    }
}

/// Canonicalizes a principal ID into Dotwork's local-owner convention (`"local"` -> `"p:local-owner"`).
pub fn dotwork_principal_id(raw: &str) -> String {
    if collab_guard::is_local_owner_id(raw) {
        "p:local-owner".to_string()
    } else {
        raw.trim().to_string()
    }
}

/// M28 (`P0-03`): Typed proxy-authentication resolution separating explicit standalone local
/// deployment (`FOURTHPLACES_PROXY_SECRET` unset), verified proxy identity, and fail-closed
/// invalid/missing assertions when proxy authentication is configured.
#[derive(Debug, Clone)]
pub enum ProxyAuthResolution {
    Standalone,
    Verified(collab_guard::ProxyPrincipal),
    Invalid(String),
}

/// Strict proxy-identity verification shared by HTTP, legacy WS, `/channel`, and `/mcp`.
pub fn verify_proxy_principal_strict(headers: &HeaderMap) -> ProxyAuthResolution {
    let Some(secret) = collab_guard::proxy_secret_from_env() else {
        return ProxyAuthResolution::Standalone;
    };
    let Some(raw) = headers
        .get(collab_guard::PROXY_IDENTITY_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return ProxyAuthResolution::Invalid(
            "Unauthorized: missing required X-Fourthplaces-Principal header while proxy authentication is enabled."
                .to_string(),
        );
    };
    let now_ms = crate::observe::now_epoch_ms();
    match collab_guard::verify_proxy_identity(
        &secret,
        raw,
        None,
        now_ms,
        collab_guard::DEFAULT_PROXY_IDENTITY_MAX_AGE_MS,
    ) {
        Ok(principal) => ProxyAuthResolution::Verified(principal),
        Err(err) => ProxyAuthResolution::Invalid(format!(
            "Unauthorized: invalid or expired X-Fourthplaces-Principal header ({err})."
        )),
    }
}

/// Monotonic privilege rank for [`ChannelPolicy`] (`Viewer < Commenter < Editor < Owner`).
pub fn channel_policy_rank(policy: ChannelPolicy) -> u8 {
    policy.rank()
}

/// Fail-closed verification of `X-Fourthplaces-Principal` against `FOURTHPLACES_PROXY_SECRET`.
/// Prefer [`verify_proxy_principal_strict`] at transport boundaries so invalid assertions return `401`.
pub fn resolve_verified_proxy_principal(
    headers: &HeaderMap,
) -> Option<collab_guard::ProxyPrincipal> {
    match verify_proxy_principal_strict(headers) {
        ProxyAuthResolution::Verified(p) => Some(p),
        ProxyAuthResolution::Standalone | ProxyAuthResolution::Invalid(_) => None,
    }
}

/// Maps a verified [`collab_guard::ProxyPrincipal`] (Omono-aligned `Human | PersonalAgent | ServiceAgent`)
/// onto Dotwork's transport-level [`Principal`].
pub fn principal_from_proxy(proxy: &collab_guard::ProxyPrincipal) -> Principal {
    use crate::channel::PrincipalBadge;
    use collab_guard::{PrincipalKind, ProxyRole};

    let pid = dotwork_principal_id(&proxy.principal_id);
    match proxy.kind {
        PrincipalKind::Human => match proxy.role {
            ProxyRole::Owner => Principal::local_owner(pid),
            ProxyRole::Collaborator => Principal {
                id: pid,
                policy: ChannelPolicy::Editor,
                on_behalf_of: None,
                badge: PrincipalBadge::Guest,
            },
            ProxyRole::Viewer | ProxyRole::Agent => Principal {
                id: pid,
                policy: ChannelPolicy::Viewer,
                on_behalf_of: None,
                badge: PrincipalBadge::Guest,
            },
        },
        PrincipalKind::PersonalAgent => {
            let obo = proxy
                .on_behalf_of
                .as_deref()
                .map(dotwork_principal_id)
                .unwrap_or_else(|| "p:local-owner".to_string());
            let policy = match proxy.role {
                ProxyRole::Viewer => ChannelPolicy::Viewer,
                _ => ChannelPolicy::Editor,
            };
            Principal::delegated(pid, obo, policy)
        }
        PrincipalKind::ServiceAgent => Principal {
            id: pid,
            policy: match proxy.role {
                ProxyRole::Viewer => ChannelPolicy::Viewer,
                _ => ChannelPolicy::Editor,
            },
            on_behalf_of: None,
            badge: PrincipalBadge::Delegated,
        },
    }
}

/// M27 (`P0-5`): Returns `true` when a verified proxy principal is read-only (`ChannelPolicy::Viewer`).
pub fn is_proxy_read_only(proxy: Option<&collab_guard::ProxyPrincipal>) -> bool {
    proxy.is_some_and(|p| principal_from_proxy(p).policy == ChannelPolicy::Viewer)
}

/// M28 (`P0-02`, `P0-03`, `P0-04`): Resolve the transport-verified [`Principal`] for any HTTP route.
/// Fails closed with `401 Unauthorized` when `FOURTHPLACES_PROXY_SECRET` is configured and the
/// proxy header is absent, malformed, tampered, or expired.
pub fn resolve_http_principal(
    headers: &HeaderMap,
    proxy_ext: Option<&collab_guard::ProxyPrincipal>,
) -> Result<(Principal, Option<collab_guard::ProxyPrincipal>), (axum::http::StatusCode, String)> {
    if let Some(p) = proxy_ext {
        return Ok((principal_from_proxy(p), Some(p.clone())));
    }
    match verify_proxy_principal_strict(headers) {
        ProxyAuthResolution::Verified(p) => Ok((principal_from_proxy(&p), Some(p))),
        ProxyAuthResolution::Standalone => Ok((Principal::local_owner("p:local-owner"), None)),
        ProxyAuthResolution::Invalid(reason) => Err((axum::http::StatusCode::UNAUTHORIZED, reason)),
    }
}

/// M27/M28 (`P0-03`, `P0-04`): Single verified HTTP write-principal authority shared across all
/// mutating session HTTP routes. Rejects invalid/missing proxy headers with `401 Unauthorized`
/// when proxy auth is active, and rejects read-only `Viewer` principals with `403 Forbidden`.
pub fn require_http_write_principal(
    headers: &HeaderMap,
    proxy_ext: Option<&collab_guard::ProxyPrincipal>,
    default_local_id: &str,
) -> Result<String, (axum::http::StatusCode, String)> {
    let (principal, verified_proxy) = resolve_http_principal(headers, proxy_ext)?;
    if principal.policy == ChannelPolicy::Viewer {
        return Err((
            axum::http::StatusCode::FORBIDDEN,
            "Forbidden: Viewer role is read-only and cannot mutate this session.".to_string(),
        ));
    }
    if let Some(p) = verified_proxy {
        let pid = dotwork_principal_id(&p.principal_id);
        if !pid.trim().is_empty() {
            return Ok(pid);
        }
    }
    Ok(default_local_id.to_string())
}

/// M29 (`P0-02`, `P1-04`): Privileged write authority for host code/engine writes and external
/// side-effect routes (GitHub issue filing). Rejects BOTH `Viewer` AND delegated agents
/// (`PersonalAgent`/`ServiceAgent`, matching MCP `ScopedAgent` policy) with `403 Forbidden`.
pub fn require_http_privileged_write_principal(
    headers: &HeaderMap,
    proxy_ext: Option<&collab_guard::ProxyPrincipal>,
    default_local_id: &str,
) -> Result<String, (axum::http::StatusCode, String)> {
    let (principal, verified_proxy) = resolve_http_principal(headers, proxy_ext)?;
    if principal.policy == ChannelPolicy::Viewer {
        return Err((
            axum::http::StatusCode::FORBIDDEN,
            "Forbidden: Viewer role is read-only and cannot mutate this session.".to_string(),
        ));
    }
    if principal.is_delegated() {
        return Err((
            axum::http::StatusCode::FORBIDDEN,
            "Forbidden: scoped/delegated agent principals cannot invoke privileged host code, engine, or external-side-effect routes."
                .to_string(),
        ));
    }
    if let Some(p) = verified_proxy {
        let pid = dotwork_principal_id(&p.principal_id);
        if !pid.trim().is_empty() {
            return Ok(pid);
        }
    }
    Ok(default_local_id.to_string())
}

#[cfg(test)]
mod proxy_wire_tests {
    use super::*;
    use crate::channel::{ChannelPolicy, PrincipalBadge};
    use collab_guard::{
        derive_scoped_proxy_secret, palette_color_for_slot, sign_proxy_identity,
        verify_proxy_identity, NonEmptySecret, PrincipalKind, ProxyPrincipal, ProxyRole,
        DEFAULT_PROXY_IDENTITY_MAX_AGE_MS, PROXY_IDENTITY_VERSION,
    };

    #[test]
    fn mothership_signed_proxy_principal_roundtrips_into_dotwork_principal_and_palette() {
        let master = NonEmptySecret::new("mothership-test-master-secret-32b").unwrap();
        let surface_secret = derive_scoped_proxy_secret(&master, "port:8651");
        let other_surface_secret = derive_scoped_proxy_secret(&master, "port:9999");
        let now_ms = 1_700_000_000_000u64;

        // 1. Human collaborator with attested warm ochre palette slot 1
        let alex = ProxyPrincipal {
            v: PROXY_IDENTITY_VERSION,
            principal_id: "grant:g_alex".into(),
            label: "Alex".into(),
            role: ProxyRole::Collaborator,
            kind: PrincipalKind::Human,
            on_behalf_of: None,
            palette_slot: Some(1),
            avatar_hash: None,
            surface_id: "surf-dotwork".into(),
            issued_at_ms: now_ms,
        };
        let wire = sign_proxy_identity(&surface_secret, &alex).unwrap();
        let verified = verify_proxy_identity(
            &surface_secret,
            &wire,
            Some("surf-dotwork"),
            now_ms + 500,
            DEFAULT_PROXY_IDENTITY_MAX_AGE_MS,
        )
        .expect("valid signed header must verify");
        assert_eq!(verified.palette_slot, Some(1));
        assert_eq!(palette_color_for_slot(verified.palette_slot.unwrap()), "#C67D3B");
        let dp = principal_from_proxy(&verified);
        assert_eq!(dp.id, "grant:g_alex");
        assert_eq!(dp.policy, ChannelPolicy::Editor);
        assert_eq!(dp.badge, PrincipalBadge::Guest);
        assert_eq!(dp.on_behalf_of, None);

        // Wrong surface secret or tampered header fails closed.
        assert!(verify_proxy_identity(
            &other_surface_secret,
            &wire,
            Some("surf-dotwork"),
            now_ms + 500,
            DEFAULT_PROXY_IDENTITY_MAX_AGE_MS,
        )
        .is_err());

        // 2. Omono-aligned PersonalAgent acting on_behalf_of Alex -> delegated Editor
        let personal_agent = ProxyPrincipal {
            v: PROXY_IDENTITY_VERSION,
            principal_id: "agent:alex-claude".into(),
            label: "@claude".into(),
            role: ProxyRole::Agent,
            kind: PrincipalKind::PersonalAgent,
            on_behalf_of: Some("grant:g_alex".into()),
            palette_slot: Some(1),
            avatar_hash: None,
            surface_id: "surf-dotwork".into(),
            issued_at_ms: now_ms,
        };
        let wire_pa = sign_proxy_identity(&surface_secret, &personal_agent).unwrap();
        let verified_pa = verify_proxy_identity(
            &surface_secret,
            &wire_pa,
            Some("surf-dotwork"),
            now_ms + 500,
            DEFAULT_PROXY_IDENTITY_MAX_AGE_MS,
        )
        .unwrap();
        let dp_pa = principal_from_proxy(&verified_pa);
        assert_eq!(dp_pa.id, "agent:alex-claude");
        assert_eq!(dp_pa.policy, ChannelPolicy::Editor);
        assert_eq!(dp_pa.badge, PrincipalBadge::Delegated);
        assert_eq!(dp_pa.on_behalf_of.as_deref(), Some("grant:g_alex"));

        // 3. ServiceAgent has no human owner (`on_behalf_of: None`)
        let service_agent = ProxyPrincipal {
            v: PROXY_IDENTITY_VERSION,
            principal_id: "agent:ci-bot".into(),
            label: "CI Bot".into(),
            role: ProxyRole::Agent,
            kind: PrincipalKind::ServiceAgent,
            on_behalf_of: None,
            palette_slot: None,
            avatar_hash: None,
            surface_id: "surf-dotwork".into(),
            issued_at_ms: now_ms,
        };
        let dp_sa = principal_from_proxy(&service_agent);
        assert_eq!(dp_sa.id, "agent:ci-bot");
        assert_eq!(dp_sa.badge, PrincipalBadge::Delegated);
        assert_eq!(dp_sa.on_behalf_of, None);

        // 4. Local owner canonicalizes `"local"` -> `"p:local-owner"`
        let owner = ProxyPrincipal {
            v: PROXY_IDENTITY_VERSION,
            principal_id: "local".into(),
            label: "Craig".into(),
            role: ProxyRole::Owner,
            kind: PrincipalKind::Human,
            on_behalf_of: None,
            palette_slot: Some(0),
            avatar_hash: None,
            surface_id: "surf-dotwork".into(),
            issued_at_ms: now_ms,
        };
        let dp_owner = principal_from_proxy(&owner);
        assert_eq!(dp_owner.id, "p:local-owner");
        assert_eq!(dp_owner.policy, ChannelPolicy::Owner);
    }
}
