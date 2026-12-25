//! Two-Lane `WorkspaceChannel` WebSocket endpoint (`/api/dotwork/workspaces/{id}/channel`),
//! content-addressed raster Avatar endpoints (`/api/dotwork/avatars`), and Room cancel/roster
//! HTTP routes enforcing Blueprint §4 & §5 (Origin/Host/Bearer localhost threat model).

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde_json::{json, Value};

use crate::channel::{
    ChannelPolicy, FeedTopic, HelloRequest, Principal, VolatilePresenceFrame,
    DEFAULT_SUSPEND_GRACE_MS,
};
use crate::reconciler::{FieldPath, StateOp};
use crate::room::{RoomEntryKind, RoomRef, RoomStepMeta, ThreadAnchor, ThreadStatus};
use crate::sessions::SessionStore;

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

fn event_topic(event_type: &str) -> Option<FeedTopic> {
    match event_type {
        "reconcile_committed"
        | "reconcile_reverted"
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
        | "synthesis_progress"
        | "exploration_event"
        | "exploration_promoted"
        | "taste_memory_updated"
        | "export_progress"
        | "session_opened"
        | "session_restored" => Some(FeedTopic::Docs),
        "room_thread_created"
        | "room_thread_updated"
        | "room_message_appended"
        | "room_entry_updated"
        | "room_read_updated"
        | "room_thread_cancel_requested"
        | "room_anchors_updated"
        | "agent_step"
        | "chat_delta"
        | "lease_acquired"
        | "lease_released" => Some(FeedTopic::Threads),
        "participant_joined"
        | "participant_resumed"
        | "participant_suspended"
        | "participant_left"
        | "presence_volatile"
        | "presence_changed" => Some(FeedTopic::Presence),
        "staging_updated"
        | "variation_proposed"
        | "variation_previewed"
        | "variation_applied"
        | "variation_dismissed" => Some(FeedTopic::Staging),
        _ => None,
    }
}

/// `GET /api/dotwork/workspaces/{id}/channel` — Two-Lane WorkspaceChannel WebSocket upgrade.
/// Enforces Blueprint §5 localhost threat model: `Host` validation, WS `Origin` allowlist,
/// and optional per-launch bearer token.
pub async fn workspace_channel_ws(
    State(store): State<Arc<SessionStore>>,
    Path(workspace_id): Path<String>,
    Query(query): Query<ChannelQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let sec = store.security_config();
    let host_hdr = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    if let Err(err) = sec.validate_host(host_hdr) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response();
    }
    let origin_hdr = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if let Err(err) = sec.validate_ws_origin(origin_hdr) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response();
    }
    let auth_hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if let Err(err) = sec.verify_bearer(auth_hdr, query.token.as_deref()) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response();
    }

    // Derive transport-level Principal strictly from server-verified capability grant or
    // signed `X-Fourthplaces-Principal` proxy header (never trusted from WS JSON frames or
    // untrusted query-string policy/principal params).
    // M28/M29 (`P0-02`, `P0-03`, `P1-01`): Fail closed on missing/invalid/expired proxy assertions
    // whenever `FOURTHPLACES_PROXY_SECRET` is configured (unless an explicit grant-only mode env
    // opt-in is enabled), and prevent capability grants from elevating verified proxy principals.
    let proxy_res = verify_proxy_principal_strict(&headers);
    let allow_grant_only_in_proxy_mode =
        std::env::var("DOTWORK_ALLOW_GRANT_ONLY_IN_PROXY_MODE").ok().as_deref() == Some("1");
    let has_proxy_header = headers
        .get(collab_guard::PROXY_IDENTITY_HEADER)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| !s.trim().is_empty());
    if has_proxy_header || !allow_grant_only_in_proxy_mode {
        if let ProxyAuthResolution::Invalid(reason) = &proxy_res {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "ok": false, "error": reason })),
            )
                .into_response();
        }
    }
    let verified_proxy = match &proxy_res {
        ProxyAuthResolution::Verified(p) => Some(p.clone()),
        _ => None,
    };
    let principal = if let Some(grant_tok) = query
        .grant
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let grant_principal = match store.resolve_channel_grant(&workspace_id, grant_tok) {
            Some(p) => p,
            None => {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": "Invalid, expired, or workspace-mismatched channel capability grant."
                    })),
                )
                    .into_response();
            }
        };
        if let Some(ref proxy) = verified_proxy {
            let proxy_principal = principal_from_proxy(proxy);
            if channel_policy_rank(grant_principal.policy) > channel_policy_rank(proxy_principal.policy) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": "Forbidden: channel capability grant cannot elevate verified proxy principal policy."
                    })),
                )
                    .into_response();
            }
            if proxy_principal.policy != ChannelPolicy::Owner && grant_principal.id != proxy_principal.id {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": "Forbidden: channel capability grant principal does not match verified proxy identity."
                    })),
                )
                    .into_response();
            }
        }
        grant_principal
    } else {
        match proxy_res {
            ProxyAuthResolution::Verified(ref proxy) => principal_from_proxy(proxy),
            ProxyAuthResolution::Standalone => Principal::local_owner("p:local-owner"),
            ProxyAuthResolution::Invalid(reason) => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "ok": false, "error": reason })),
                )
                    .into_response();
            }
        }
    };
    let attested_label = verified_proxy.as_ref().map(|p| p.label.clone());
    let attested_palette_slot = verified_proxy.as_ref().and_then(|p| p.palette_slot);
    let grace_ms = query.grace_ms.unwrap_or(DEFAULT_SUSPEND_GRACE_MS);

    ws.on_upgrade(move |socket| {
        drive_workspace_channel(
            socket,
            store,
            workspace_id,
            principal,
            attested_label,
            attested_palette_slot,
            grace_ms,
        )
    })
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

async fn drive_workspace_channel(
    mut socket: WebSocket,
    store: Arc<SessionStore>,
    workspace_id: String,
    principal: Principal,
    attested_label: Option<String>,
    attested_palette_slot: Option<u8>,
    grace_ms: u64,
) {
    // 1. Await initial `Hello` handshake frame.
    let hello: HelloRequest = loop {
        match socket.recv().await {
            Some(Ok(Message::Text(text))) => {
                let Ok(val) = serde_json::from_str::<Value>(&text) else {
                    let _ = socket
                        .send(Message::Text(
                            json!({ "type": "error", "error": "Invalid JSON in handshake." })
                                .to_string()
                                .into(),
                        ))
                        .await;
                    return;
                };
                let frame_type = val.get("type").and_then(Value::as_str).unwrap_or("hello");
                if frame_type != "hello" {
                    let _ = socket
                        .send(Message::Text(
                            json!({ "type": "error", "error": "First frame must be `hello`." })
                                .to_string()
                                .into(),
                        ))
                        .await;
                    return;
                }
                match serde_json::from_value::<HelloRequest>(val) {
                    Ok(mut req) => {
                        if req.workspace_id.is_empty() {
                            req.workspace_id = workspace_id.clone();
                        }
                        if let Some(ref label) = attested_label {
                            if !label.trim().is_empty() {
                                req.profile.name = label.clone();
                            }
                        }
                        req.profile.attested_palette_slot = attested_palette_slot;
                        break req;
                    }
                    Err(e) => {
                        let _ = socket
                            .send(Message::Text(
                                json!({ "type": "error", "error": format!("Invalid hello payload: {e}") })
                                    .to_string()
                                    .into(),
                            ))
                            .await;
                        return;
                    }
                }
            }
            Some(Ok(Message::Ping(p))) => {
                let _ = socket.send(Message::Pong(p)).await;
            }
            _ => return,
        }
    };

    let subscribed_topics: HashSet<FeedTopic> = if hello.topics.is_empty() {
        [FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence]
            .into_iter()
            .collect()
    } else {
        hello.topics.iter().copied().collect()
    };

    // Subscribe to both lanes BEFORE joining so zero events emitted between `join_channel`
    // and loop entry can ever be lost. Events with `seq <= welcome.durable_seq` are already
    // reflected in `welcome` + `welcome.missed_events` and are deduplicated below.
    let mut durable_rx = store.subscribe();
    let mut volatile_rx = store.subscribe_volatile();

    // M31 (`P2-04`): Admit channel AND attach its capture bridge atomically under the same
    // session write guard so two concurrent resumptions can never attach out of order!
    let (welcome, mut cap_rx) =
        match store.join_channel_with_capture(&workspace_id, principal.clone(), &hello) {
            Ok(pair) => pair,
            Err(err) => {
                let _ = socket
                    .send(Message::Text(
                        json!({ "type": "error", "error": err }).to_string().into(),
                    ))
                    .await;
                return;
            }
        };

    let welcome_durable_seq = welcome.durable_seq;
    let session_id = welcome.session_id.clone();
    let channel_id = welcome.channel_id.clone();

    if socket
        .send(Message::Text(
            json!({ "type": "welcome", "welcome": welcome })
                .to_string()
                .into(),
        ))
        .await
        .is_err()
    {
        if cap_rx.is_some() {
            store
                .live_bridge()
                .detach_client_for_channel(&workspace_id, &session_id, &channel_id);
        }
        let _ = store.suspend_channel(&workspace_id, &channel_id, Some(grace_ms));
        return;
    }

    let mut clean_bye = false;
    let mut skipped_self_join = false;
    loop {
        tokio::select! {
            Some(cap_req) = async {
                match cap_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                if socket.send(Message::Text(cap_req.payload_json.into())).await.is_err() {
                    break;
                }
            }
            ev = durable_rx.recv() => {
                match ev {
                    Ok(event) if event.session_id == workspace_id => {
                        if !event.ephemeral && event.seq > 0 && event.seq <= welcome_durable_seq {
                            continue;
                        }
                        if !skipped_self_join
                            && matches!(
                                event.event_type.as_str(),
                                "participant_joined" | "participant_resumed"
                            )
                            && event
                                .payload
                                .get("session")
                                .and_then(|s| s.get("sessionId"))
                                .and_then(Value::as_str)
                                == Some(session_id.as_str())
                        {
                            skipped_self_join = true;
                            continue;
                        }
                        if let Some(topic) = event_topic(&event.event_type) {
                            if !subscribed_topics.contains(&topic) {
                                continue;
                            }
                            let channel_reader = dotwork_workspace_core::ReaderContext {
                                authority_instance_id: store.authority_instance_id().to_string(),
                                workspace_incarnation: store
                                    .session_incarnation(&workspace_id)
                                    .unwrap_or(0),
                                auth: dotwork_workspace_core::ReaderAuth::VerifiedHttpPrincipal {
                                    principal_id: principal.id.clone(),
                                    policy: match principal.policy {
                                        crate::channel::ChannelPolicy::Owner => {
                                            dotwork_workspace_core::ChannelPolicy::Owner
                                        }
                                        crate::channel::ChannelPolicy::Editor => {
                                            dotwork_workspace_core::ChannelPolicy::Editor
                                        }
                                        crate::channel::ChannelPolicy::Commenter => {
                                            dotwork_workspace_core::ChannelPolicy::Commenter
                                        }
                                        crate::channel::ChannelPolicy::Viewer => {
                                            dotwork_workspace_core::ChannelPolicy::Viewer
                                        }
                                    },
                                },
                            };
                            let Some(projected) = store.project_event_for_reader(
                                &workspace_id,
                                &event,
                                &channel_reader,
                            ) else {
                                continue;
                            };
                            let wire_seq = if projected.ephemeral { 0 } else { projected.seq };
                            let wire = json!({
                                "type": "feed",
                                "lane": "durable",
                                "durable": !projected.ephemeral,
                                "topic": topic,
                                "seq": wire_seq,
                                "eventType": projected.event_type,
                                "rev": projected.rev,
                                "payload": projected.payload,
                            });
                            if socket.send(Message::Text(wire.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        if let Ok((epoch, rev)) = store.workspace_epoch_rev(&workspace_id) {
                            if socket.send(Message::Text(
                                json!({ "type": "resync_required", "epoch": epoch, "rev": rev })
                                    .to_string()
                                    .into(),
                            )).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            vev = volatile_rx.recv() => {
                match vev {
                    Ok(event) if event.session_id == workspace_id => {
                        if subscribed_topics.contains(&FeedTopic::Presence) {
                            // Never echo a subscriber's own volatile cursor/presence frame back to itself.
                            if event.event_type == "presence_volatile"
                                && event
                                    .payload
                                    .get("frame")
                                    .and_then(|f| f.get("sessionId"))
                                    .and_then(Value::as_str)
                                    == Some(session_id.as_str())
                            {
                                continue;
                            }
                            let safe_payload = crate::channel::sanitize_volatile_payload_for_subscriber(
                                &event.payload,
                                &principal.id,
                                &session_id,
                            );
                            let wire = json!({
                                "type": "feed",
                                "lane": "volatile",
                                "topic": FeedTopic::Presence,
                                "seq": 0,
                                "eventType": event.event_type,
                                "rev": event.rev,
                                "payload": safe_payload,
                            });
                            if socket.send(Message::Text(wire.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Ok(_) => {}
                    // Best-effort volatile lane: silently drop stale cursor frames without ever
                    // affecting the durable lane or forcing a snapshot resync.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        let Ok(val) = serde_json::from_str::<Value>(&text) else {
                            continue;
                        };
                        let kind = val.get("type").and_then(Value::as_str).unwrap_or("");
                        match kind {
                            "bye" => {
                                clean_bye = true;
                                break;
                            }
                            _ if !store.channel_is_active_for_session(
                                &workspace_id,
                                &session_id,
                                &channel_id,
                            ) =>
                            {
                                let _ = socket
                                    .send(Message::Text(
                                        json!({
                                            "type": "error",
                                            "error": "Channel superseded by a newer resumed connection."
                                        })
                                        .to_string()
                                        .into(),
                                    ))
                                    .await;
                                break;
                            }
                            "volatile" => {
                                let frame_val = val.get("frame").cloned().unwrap_or(val.clone());
                                match serde_json::from_value::<VolatilePresenceFrame>(frame_val) {
                                    Ok(frame) => {
                                        match store.publish_volatile_presence(&workspace_id, &session_id, frame) {
                                            Ok(stored) => {
                                                if let Some(exp) = stored.activity.expires_at_ms {
                                                    let now = crate::observe::now_epoch_ms();
                                                    if exp > now {
                                                        schedule_volatile_expiry(store.clone(), workspace_id.clone(), exp - now);
                                                    }
                                                }
                                            }
                                            Err(err) => {
                                                let _ = socket.send(Message::Text(
                                                    json!({ "type": "error", "error": err }).to_string().into()
                                                )).await;
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        let _ = socket.send(Message::Text(
                                            json!({ "type": "error", "error": format!("Invalid volatile frame: {e}") }).to_string().into()
                                        )).await;
                                    }
                                }
                            }
                            "command" => {
                                let req_id = val.get("id").cloned().unwrap_or(Value::Null);
                                let cmd = val.get("command").and_then(Value::as_str).unwrap_or("");
                                let params = val.get("params").cloned().unwrap_or_else(|| json!({}));
                                let reply = handle_channel_command(&store, &workspace_id, &session_id, cmd, &params).await;
                                let resp = match reply {
                                    Ok(data) => json!({ "type": "reply", "id": req_id, "ok": true, "result": data }),
                                    Err((status, err)) => json!({ "type": "reply", "id": req_id, "ok": false, "status": status.as_u16(), "error": err }),
                                };
                                if socket.send(Message::Text(resp.to_string().into())).await.is_err() {
                                    break;
                                }
                            }
                            "capture_progress" => {
                                let completed = val.get("completed").and_then(Value::as_u64).unwrap_or(0) as usize;
                                let total = val.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
                                store.emit_capture_progress(&workspace_id, completed, total);
                            }
                            "capture_response" => {
                                if let Some(req_id) = val.get("requestId").and_then(Value::as_str) {
                                    if let Some(err) = val.get("error").and_then(Value::as_str) {
                                        store.live_bridge().resolve(req_id, Err(err.to_string()));
                                    } else {
                                        let frames: Vec<crate::filmstrip::CapturedFrame> = val
                                            .get("frames")
                                            .and_then(Value::as_array)
                                            .map(|arr| {
                                                arr.iter()
                                                    .filter_map(|item| {
                                                        let label = item
                                                            .get("label")
                                                            .and_then(Value::as_str)
                                                            .unwrap_or("frame")
                                                            .to_string();
                                                        let raw = item.get("pngBase64").and_then(Value::as_str)?;
                                                        let clean = raw.split(',').next_back().unwrap_or(raw);
                                                        let bytes = B64.decode(clean).ok()?;
                                                        Some(crate::filmstrip::CapturedFrame {
                                                            label,
                                                            png_bytes: bytes,
                                                        })
                                                    })
                                                    .collect()
                                            })
                                            .unwrap_or_default();
                                        store.live_bridge().resolve(req_id, Ok(frames));
                                    }
                                }
                            }
                            "presence_update" => {
                                let name = val
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or(&welcome.name)
                                    .to_string();
                                let focus = val
                                    .get("focus")
                                    .cloned()
                                    .and_then(|v| serde_json::from_value::<crate::observe::StudioFocus>(v).ok());
                                let activity = val
                                    .get("activity")
                                    .cloned()
                                    .and_then(|v| serde_json::from_value::<crate::observe::ParticipantActivity>(v).ok());
                                let preview_png = val
                                    .get("previewPngBase64")
                                    .and_then(Value::as_str)
                                    .and_then(|raw| {
                                        let clean = raw.split(',').next_back().unwrap_or(raw);
                                        B64.decode(clean).ok()
                                    });
                                let presence = crate::observe::ParticipantPresence {
                                    id: session_id.clone(),
                                    connection_id: Some(channel_id.clone()),
                                    kind: if principal.is_delegated() {
                                        crate::observe::ParticipantKind::Agent
                                    } else {
                                        crate::observe::ParticipantKind::Human
                                    },
                                    name,
                                    focus,
                                    activity,
                                    updated_at_ms: crate::observe::now_epoch_ms(),
                                    ttl_ms: None,
                                };
                                let _ = store.update_presence(&workspace_id, presence, preview_png);
                            }
                            _ => {}
                        }
                    }
                    Some(Ok(Message::Ping(p))) => {
                        let _ = socket.send(Message::Pong(p)).await;
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }

    if cap_rx.is_some() {
        store
            .live_bridge()
            .detach_client_for_channel(&workspace_id, &session_id, &channel_id);
    }
    if clean_bye {
        let _ = store.evict_channel_session_if_active(&workspace_id, &session_id, &channel_id);
    } else {
        let _ = store.suspend_channel(&workspace_id, &channel_id, Some(grace_ms));
        let store_bg = store.clone();
        let ws_bg = workspace_id.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(grace_ms.saturating_add(50))).await;
            let _ = store_bg.prune_expired_channel_sessions(&ws_bg, None);
        });
    }
}

/// Coalesced per-workspace volatile expiry sweeper: at most ONE background timer task per workspace
/// regardless of how many 60 Hz volatile presence frames arrive, waking early via `Notify` whenever
/// a shorter-TTL volatile signal arrives while a longer sleep is pending.
pub(crate) fn schedule_volatile_expiry(store: Arc<SessionStore>, workspace_id: String, ttl_ms: u64) {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    use tokio::sync::Notify;

    struct SweepEntry {
        earliest_ms: u64,
        latest_ms: u64,
        notify: Arc<Notify>,
    }

    static SCHEDULED_SWEEPERS: OnceLock<parking_lot::Mutex<HashMap<String, SweepEntry>>> =
        OnceLock::new();

    if ttl_ms == 0 {
        return;
    }
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let now_ms = crate::observe::now_epoch_ms();
    let target_ms = now_ms.saturating_add(ttl_ms.saturating_add(30));
    let map = SCHEDULED_SWEEPERS.get_or_init(|| parking_lot::Mutex::new(HashMap::new()));
    let spawn_notify = {
        let mut guard = map.lock();
        if let Some(entry) = guard.get_mut(&workspace_id) {
            if target_ms > entry.latest_ms {
                entry.latest_ms = target_ms;
            }
            if target_ms < entry.earliest_ms {
                entry.earliest_ms = target_ms;
                entry.notify.notify_one();
            }
            None
        } else {
            let notify = Arc::new(Notify::new());
            guard.insert(
                workspace_id.clone(),
                SweepEntry {
                    earliest_ms: target_ms,
                    latest_ms: target_ms,
                    notify: notify.clone(),
                },
            );
            Some(notify)
        }
    };
    let Some(notify) = spawn_notify else {
        return;
    };
    handle.spawn(async move {
        loop {
            let next_wake = {
                let guard = map.lock();
                guard.get(&workspace_id).map(|e| e.earliest_ms)
            };
            let Some(earliest_ms) = next_wake else {
                break;
            };
            let now = crate::observe::now_epoch_ms();
            if earliest_ms > now {
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_millis(earliest_ms - now)) => {}
                    _ = notify.notified() => {
                        continue;
                    }
                }
            }
            let _ = store.prune_expired_volatile_signals(&workspace_id, None);
            let _ = store.drive_expired_deadlines(&workspace_id, crate::observe::now_epoch_ms());
            let after_now = crate::observe::now_epoch_ms();
            let mut guard = map.lock();
            match guard.get_mut(&workspace_id) {
                Some(entry) => {
                    if entry.latest_ms <= after_now {
                        guard.remove(&workspace_id);
                        break;
                    }
                    if entry.earliest_ms <= after_now {
                        entry.earliest_ms = entry.latest_ms;
                    }
                }
                None => break,
            }
        }
    });
}

async fn handle_channel_command(
    store: &Arc<SessionStore>,
    workspace_id: &str,
    session_id: &str,
    command: &str,
    params: &Value,
) -> Result<Value, (StatusCode, String)> {
    let map_err = |err: String| {
        let code = if err.starts_with("Permission denied") || err.starts_with("Forbidden") {
            StatusCode::FORBIDDEN
        } else if err.starts_with("Stale promotion conflict") {
            StatusCode::CONFLICT
        } else if err.starts_with("Rate limit") {
            StatusCode::TOO_MANY_REQUESTS
        } else {
            StatusCode::BAD_REQUEST
        };
        (code, err)
    };
    match command {
        "doc.mutate" => {
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Edit");
            let base_rev = match params.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => {
                        return Err((
                            StatusCode::BAD_REQUEST,
                            "Invalid `baseRev`: must be a positive integer.".to_string(),
                        ))
                    }
                },
            };
            let base_epoch = match params.get("baseEpoch") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => {
                        return Err((
                            StatusCode::BAD_REQUEST,
                            "Invalid `baseEpoch`: must be a positive integer.".to_string(),
                        ))
                    }
                },
            };
            let tx_group_id = params
                .get("txGroupId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let ops: Vec<StateOp> = serde_json::from_value(
                params.get("ops").cloned().unwrap_or_else(|| json!([])),
            )
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid ops: {e}")))?;
            let out = store
                .reconcile_channel_batch_with_epoch(
                    workspace_id,
                    session_id,
                    label,
                    base_epoch,
                    base_rev,
                    ops,
                    tx_group_id,
                    thread_id,
                )
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "history.undoSelf" => {
            let out = store
                .undo_channel_session(workspace_id, session_id)
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "history.redoSelf" => {
            let out = store
                .redo_channel_session(workspace_id, session_id)
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "history.revertGroup" => {
            let gid = params
                .get("txGroupId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing txGroupId.".to_string()))?;
            let out = store
                .revert_channel_tx_group(workspace_id, session_id, gid)
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "thread.create" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::ThreadCreate,
            )
            .map_err(map_err)?;
            let tid = params
                .get("threadId")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let anchor = params
                .get("anchor")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value::<ThreadAnchor>(v.clone()))
                .transpose()
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid anchor: {e}")))?;
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string);
            let msg_id = params
                .get("messageId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let is_delegated = sess.principal.is_delegated();
            let actor = crate::reconciler::Actor::new(
                sess.principal.id,
                if is_delegated {
                    crate::observe::ParticipantKind::Agent
                } else {
                    crate::observe::ParticipantKind::Human
                },
                sess.name,
            );
            let (thread, msg) = store
                .create_room_thread(workspace_id, tid, anchor, actor, text, msg_id)
                .map_err(map_err)?;
            Ok(json!({ "thread": thread, "message": msg }))
        }
        "thread.postEntry" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let kind: RoomEntryKind = params
                .get("kind")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or(RoomEntryKind::Message);
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let client_msg_id = params
                .get("clientMsgId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let reply_to = params
                .get("replyTo")
                .and_then(Value::as_str)
                .map(str::to_string);
            let to: Vec<String> = params
                .get("to")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let step: Option<RoomStepMeta> = params
                .get("step")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            let streaming = params
                .get("streaming")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mentions: Vec<String> = params
                .get("mentions")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let refs: Vec<RoomRef> = params
                .get("refs")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let quick_replies: Vec<crate::dotproj::QuickReplyOption> = params
                .get("quickReplies")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let attachments: Vec<crate::room::BlobRef> = params
                .get("attachments")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let blocks: Vec<crate::room::MessageBlock> = params
                .get("blocks")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let msg = store
                .post_channel_entry_rich(
                    workspace_id,
                    session_id,
                    thread_id,
                    kind,
                    text,
                    client_msg_id,
                    reply_to,
                    to,
                    step,
                    streaming,
                    mentions,
                    refs,
                    quick_replies,
                    attachments,
                    blocks,
                )
                .map_err(map_err)?;
            Ok(json!({ "message": msg }))
        }
        "thread.answerPrompt" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let prompt_id = params
                .get("promptId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing promptId.".to_string()))?;
            let selected_ids: Vec<String> = params
                .get("selectedIds")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let value = params.get("value").and_then(Value::as_f64);
            let note = params
                .get("note")
                .and_then(Value::as_str)
                .map(str::to_string);
            let append_reply = params
                .get("appendReply")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (updated, reply) = store
                .answer_channel_prompt(
                    workspace_id,
                    session_id,
                    entry_id,
                    prompt_id,
                    selected_ids,
                    value,
                    note,
                    append_reply,
                )
                .map_err(map_err)?;
            Ok(json!({ "message": updated, "reply": reply }))
        }
        "thread.selectGallery" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let gallery_id = params
                .get("galleryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing galleryId.".to_string()))?;
            let item_id = params
                .get("itemId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing itemId.".to_string()))?;
            let updated = store
                .select_channel_gallery_item(workspace_id, session_id, entry_id, gallery_id, item_id)
                .map_err(map_err)?;
            Ok(json!({ "message": updated }))
        }
        "thread.react" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let emoji = params
                .get("emoji")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing emoji.".to_string()))?;
            let remove = params.get("remove").and_then(Value::as_bool);
            let updated = store
                .react_channel_entry(workspace_id, session_id, entry_id, emoji, remove)
                .map_err(map_err)?;
            Ok(json!({ "message": updated }))
        }
        "presence.read" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let last_entry_id = params
                .get("lastEntryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing lastEntryId.".to_string()))?;
            let cursors = store
                .mark_channel_read(workspace_id, session_id, thread_id, last_entry_id)
                .map_err(map_err)?;
            Ok(json!({ "readCursors": cursors }))
        }
        "thread.upsertEntry" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let text = params.get("text").and_then(Value::as_str).map(str::to_string);
            let step: Option<RoomStepMeta> = params
                .get("step")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            let streaming = params.get("streaming").and_then(Value::as_bool);
            let msg = store
                .upsert_channel_entry(workspace_id, session_id, entry_id, text, step, streaming)
                .map_err(map_err)?;
            Ok(json!({ "message": msg }))
        }
        "thread.claim" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing threadId.".to_string()))?;
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(60_000);
            let lease = store
                .claim_channel_thread(workspace_id, session_id, thread_id, ttl_ms)
                .map_err(map_err)?;
            Ok(json!({ "lease": lease }))
        }
        "thread.resolve" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing threadId.".to_string()))?;
            let resolved = params
                .get("resolved")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let expected_version = params.get("expectedVersion").and_then(Value::as_u64);
            let lease_token = params.get("leaseToken").and_then(Value::as_u64);
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            // Enforce Command x Policy matrix: Owner/Editor may resolve any thread;
            // Commenter may only resolve threads they created; Viewer is always denied.
            if crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::ThreadResolveAny,
            )
            .is_err()
            {
                crate::channel::authorize_command(
                    sess.principal.policy,
                    crate::channel::WorkspaceCommandKind::ThreadResolveOwn,
                )
                .map_err(map_err)?;
                let created_by_me = store
                    .list_room_threads(workspace_id, None)
                    .map_err(map_err)?
                    .into_iter()
                    .find(|t| t.id == thread_id)
                    .is_some_and(|t| t.created_by.id == sess.principal.id);
                if !created_by_me {
                    return Err((
                        StatusCode::FORBIDDEN,
                        format!(
                            "Permission denied: policy {:?} may only resolve threads it created.",
                            sess.principal.policy
                        ),
                    ));
                }
            }
            let kind = match sess.principal.badge {
                crate::channel::PrincipalBadge::Disk => crate::observe::ParticipantKind::Tool,
                crate::channel::PrincipalBadge::Delegated => crate::observe::ParticipantKind::Agent,
                crate::channel::PrincipalBadge::Local | crate::channel::PrincipalBadge::Guest => {
                    crate::observe::ParticipantKind::Human
                }
            };
            let actor = crate::reconciler::Actor::new(sess.principal.id, kind, sess.name);
            let thread = store
                .resolve_room_thread(
                    workspace_id,
                    thread_id,
                    &actor,
                    if resolved {
                        ThreadStatus::Resolved
                    } else {
                        ThreadStatus::Open
                    },
                    expected_version,
                    lease_token,
                )
                .map_err(map_err)?;
            Ok(json!({ "thread": thread }))
        }
        "thread.requestCancel" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing threadId.".to_string()))?;
            let rev = store
                .cancel_channel_thread(workspace_id, Some(session_id), thread_id)
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "rev": rev }))
        }
        "lease.acquire" => {
            let path_str = params
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing path.".to_string()))?;
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(15_000);
            let lease = store
                .acquire_channel_lease(workspace_id, session_id, FieldPath::parse(path_str), ttl_ms)
                .map_err(map_err)?;
            schedule_volatile_expiry(store.clone(), workspace_id.to_string(), ttl_ms.clamp(1_000, 300_000));
            Ok(json!({ "lease": lease }))
        }
        "lease.steal" => {
            let path_str = params
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing path.".to_string()))?;
            let stolen = store
                .steal_channel_lease(workspace_id, session_id, &FieldPath::parse(path_str))
                .map_err(map_err)?;
            Ok(json!({ "stolen": stolen }))
        }
        "presence.typing" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let (frame, effective_ttl) = store
                .set_channel_typing(workspace_id, session_id, thread_id, ttl_ms)
                .map_err(map_err)?;
            if effective_ttl > 0 {
                schedule_volatile_expiry(store.clone(), workspace_id.to_string(), effective_ttl);
            }
            Ok(json!({ "frame": frame, "ttlMs": effective_ttl }))
        }
        "presence.cursorChat" => {
            let text = params.get("text").and_then(Value::as_str).unwrap_or("");
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let (frame, effective_ttl) = store
                .set_channel_cursor_chat(workspace_id, session_id, text, ttl_ms)
                .map_err(map_err)?;
            if effective_ttl > 0 {
                schedule_volatile_expiry(store.clone(), workspace_id.to_string(), effective_ttl);
            }
            Ok(json!({ "frame": frame, "ttlMs": effective_ttl }))
        }
        "presence.spotlight" => {
            let x = params
                .get("x")
                .and_then(Value::as_f64)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing numeric x.".to_string()))?;
            let y = params
                .get("y")
                .and_then(Value::as_f64)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing numeric y.".to_string()))?;
            let document = params
                .get("document")
                .and_then(Value::as_str)
                .map(str::to_string);
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .map(str::to_string);
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let (frame, effective_ttl) = store
                .set_channel_spotlight(workspace_id, session_id, x, y, document, label, ttl_ms)
                .map_err(map_err)?;
            schedule_volatile_expiry(store.clone(), workspace_id.to_string(), effective_ttl);
            Ok(json!({ "frame": frame, "ttlMs": effective_ttl }))
        }
        "presence.point" => {
            let stops: Vec<crate::channel::AttentionStop> = params
                .get("stops")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .ok_or_else(|| {
                    (
                        StatusCode::BAD_REQUEST,
                        "Missing or invalid stops array.".to_string(),
                    )
                })?;
            let intent = match params.get("intent").and_then(Value::as_str) {
                Some("show") => crate::channel::PointerIntent::Show,
                _ => crate::channel::PointerIntent::Ambient,
            };
            let target_session_id = params
                .get("targetSessionId")
                .or_else(|| params.get("forSessionId"))
                .and_then(Value::as_str);
            let thread_id = params.get("threadId").and_then(Value::as_str);
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let res = store
                .set_channel_pointer(
                    workspace_id,
                    session_id,
                    stops,
                    intent,
                    target_session_id,
                    thread_id,
                    ttl_ms,
                )
                .map_err(map_err)?;
            schedule_volatile_expiry(store.clone(), workspace_id.to_string(), res.effective_ttl_ms);
            let studio_url = store
                .studio_url_for(workspace_id)
                .unwrap_or_else(|| format!("/studio/?session={workspace_id}&layout=slim"));
            let (focus_url, deep_link) = res
                .pointer
                .stops
                .first()
                .map(|st| crate::channel::build_focus_urls(&studio_url, workspace_id, st))
                .unwrap_or_else(|| (studio_url.clone(), format!("dotwork://session/{workspace_id}")));
            Ok(json!({
                "frame": res.frame,
                "pointer": res.pointer,
                "ttlMs": res.effective_ttl_ms,
                "liveTargetWindows": res.live_target_windows,
                "downgradedReason": res.downgraded_reason,
                "focusUrl": focus_url,
                "deepLink": deep_link,
            }))
        }
        "presence.follow" => {
            let target = params
                .get("targetSessionId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let frame = store
                .set_channel_following(workspace_id, session_id, target)
                .map_err(map_err)?;
            Ok(json!({ "frame": frame }))
        }
        "doodle.list" => {
            let document = params.get("document").and_then(Value::as_str);
            let strokes = store
                .list_channel_doodle_strokes(workspace_id, document)
                .map_err(map_err)?;
            Ok(json!({ "strokes": strokes }))
        }
        "doodle.upsertStroke" => {
            let stroke_id = params
                .get("strokeId")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let kind: crate::doodle::DoodleStrokeKind = params
                .get("kind")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let color = params
                .get("color")
                .and_then(Value::as_str)
                .map(str::to_string);
            let width = params.get("width").and_then(Value::as_f64);
            let points: Vec<[f64; 2]> = params
                .get("points")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .ok_or_else(|| {
                    (
                        StatusCode::BAD_REQUEST,
                        "Missing points array `[[x, y], ...]`.".to_string(),
                    )
                })?;
            let point_times_ms: Vec<f64> = params
                .get("pointTimesMs")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let duration_ms = params.get("durationMs").and_then(Value::as_f64);
            let target_id = params
                .get("targetId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let target_label = params
                .get("targetLabel")
                .and_then(Value::as_str)
                .map(str::to_string);
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .map(str::to_string);
            let document = params
                .get("document")
                .and_then(Value::as_str)
                .map(str::to_string);
            let stroke = store
                .upsert_channel_doodle_stroke(
                    workspace_id,
                    session_id,
                    stroke_id,
                    kind,
                    color,
                    width,
                    points,
                    point_times_ms,
                    duration_ms,
                    target_id,
                    target_label,
                    label,
                    document,
                )
                .map_err(map_err)?;
            Ok(json!({ "stroke": stroke }))
        }
        "doodle.eraseStroke" => {
            let stroke_id = params
                .get("strokeId")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing strokeId.".to_string()))?;
            let erased = store
                .erase_channel_doodle_stroke(workspace_id, session_id, stroke_id)
                .map_err(map_err)?;
            Ok(json!({ "erased": erased }))
        }
        "doodle.clear" => {
            let document = params.get("document").and_then(Value::as_str);
            let cleared = store
                .clear_channel_doodle_board(workspace_id, session_id, document)
                .map_err(map_err)?;
            Ok(json!({ "cleared": cleared }))
        }
        "doodle.commitToThread" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let title = params
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string);
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string);
            let document = params
                .get("document")
                .and_then(Value::as_str)
                .map(str::to_string);
            let blob: Option<crate::room::BlobRef> = params
                .get("blob")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value(v.clone()))
                .transpose()
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid blob: {e}")))?;
            let clear_board = params
                .get("clearBoard")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let msg = store
                .commit_channel_doodle_to_thread(
                    workspace_id,
                    session_id,
                    thread_id,
                    title,
                    text,
                    document,
                    blob,
                    clear_board,
                )
                .map_err(map_err)?;
            Ok(json!({ "message": msg }))
        }
        "pipeline.describe" => {
            store
                .describe_session_pipelines(workspace_id)
                .map_err(map_err)
        }
        "exploration.describe" => {
            let profiles: Vec<String> = params
                .get("outputProfiles")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            store
                .exploration_describe(workspace_id, profiles)
                .map_err(map_err)
        }
        "exploration.start" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let req: crate::exploration::StartExplorationRequest =
                serde_json::from_value(params.clone()).map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        format!("Invalid exploration.start payload: {e}"),
                    )
                })?;
            let ack = store
                .exploration_start(workspace_id, &sess.principal.id, req)
                .map_err(map_err)?;
            serde_json::to_value(&ack)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.cancel" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let run_id = params.get("runId").and_then(Value::as_str);
            let slot = params
                .get("slot")
                .and_then(Value::as_u64)
                .map(|v| v as usize);
            let cancelled = store
                .exploration_cancel(workspace_id, &sess.principal.id, exploration_id, run_id, slot)
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "cancelled": cancelled }))
        }
        "exploration.retry" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let run_id = params
                .get("runId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing runId.".to_string()))?;
            let slot = params
                .get("slot")
                .and_then(Value::as_u64)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing slot.".to_string()))?
                as usize;
            let ack = store
                .exploration_retry(workspace_id, &sess.principal.id, exploration_id, run_id, slot)
                .map_err(map_err)?;
            serde_json::to_value(&ack)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.get" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let after_seq = params.get("afterSequence").and_then(Value::as_u64);
            let snap = store
                .exploration_get(workspace_id, &sess.principal.id, exploration_id, after_seq)
                .map_err(map_err)?;
            serde_json::to_value(&snap)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.favorite" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let candidate_id = params
                .get("candidateId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing candidateId.".to_string()))?;
            let favorited = params
                .get("favorited")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let favorites = store
                .exploration_favorite(
                    workspace_id,
                    &sess.principal.id,
                    exploration_id,
                    candidate_id,
                    favorited,
                )
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "favorites": favorites }))
        }
        "exploration.promote" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let req: crate::exploration::PromoteCandidateRequest =
                serde_json::from_value(params.clone()).map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        format!("Invalid exploration.promote payload: {e}"),
                    )
                })?;
            let receipt = store
                .exploration_promote(workspace_id, &sess.principal.id, &sess.name, req)
                .map_err(map_err)?;
            serde_json::to_value(&receipt)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.taste.get" => {
            let taste = store.exploration_get_taste(workspace_id).map_err(map_err)?;
            serde_json::to_value(&taste)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.taste.approve" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let delta: crate::exploration::TasteDelta =
                serde_json::from_value(params.clone()).map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        format!("Invalid exploration.taste.approve payload: {e}"),
                    )
                })?;
            let taste = store
                .exploration_approve_taste(workspace_id, &delta)
                .map_err(map_err)?;
            serde_json::to_value(&taste)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "pipeline.progress" => {
            let progress: crate::synthesis::SynthesisProgress =
                serde_json::from_value(params.clone())
                    .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid pipeline.progress: {e}")))?;
            let emitted = store
                .report_channel_pipeline_progress(workspace_id, session_id, progress)
                .map_err(map_err)?;
            Ok(json!({ "progress": emitted }))
        }
        "pipeline.run" => {
            let style_id = params.get("styleId").and_then(Value::as_str);
            let target_id = params.get("targetId").and_then(Value::as_str);
            let art_direction = params.get("artDirection").and_then(Value::as_str);
            let blob_shas: Vec<String> = params
                .get("blobShas")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let author = store
                .list_channel_roster(workspace_id)
                .ok()
                .and_then(|r| r.into_iter().find(|s| s.session_id == session_id))
                .map(|s| s.name)
                .unwrap_or_else(|| "participant".to_string());
            store
                .run_channel_pipeline(
                    workspace_id,
                    Some(session_id),
                    style_id,
                    target_id,
                    art_direction,
                    &blob_shas,
                    &author,
                )
                .await
                .map_err(map_err)
        }
        "sources.promoteBlob" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let sha256 = params
                .get("sha256")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing sha256.".to_string()))?;
            let filename = params.get("filename").and_then(Value::as_str);
            let (sources, suggestions, _) = store
                .promote_blob_to_source(workspace_id, sha256, filename, &sess.name)
                .map_err(map_err)?;
            Ok(json!({ "sources": sources, "suggestions": suggestions }))
        }
        "media.vision" => {
            let sha256 = params
                .get("blobSha256")
                .or_else(|| params.get("sha256"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing blobSha256.".to_string()))?;
            let op_str = params.get("op").and_then(Value::as_str).unwrap_or("cutout");
            let op = crate::vision::VisionOp::parse(op_str);
            store
                .run_channel_media_vision(workspace_id, session_id, op, sha256)
                .await
                .map_err(map_err)
        }
        "media.generate" => {
            let prompt = params
                .get("prompt")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing prompt.".to_string()))?;
            let ref_shas: Vec<String> = params
                .get("referenceBlobShas")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let name = params.get("name").and_then(Value::as_str);
            store
                .run_channel_media_generate(workspace_id, session_id, prompt, &ref_shas, name)
                .await
                .map_err(map_err)
        }
        "staging.list" => {
            let include_private = params
                .get("includePrivate")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let staging = store
                .list_channel_staging(workspace_id, session_id, include_private)
                .map_err(map_err)?;
            Ok(json!({ "staging": staging }))
        }
        "staging.upsertDraft" => {
            let raw = params
                .get("variation")
                .cloned()
                .unwrap_or_else(|| params.clone());
            let proposal: crate::observe::VariationProposal = serde_json::from_value(raw)
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid variation draft: {e}")))?;
            let (rev, stored) = store
                .upsert_channel_draft(workspace_id, session_id, proposal)
                .map_err(map_err)?;
            Ok(json!({ "rev": rev, "variation": stored }))
        }
        "staging.verifyDraft" => {
            let variation_id = params
                .get("variationId")
                .or_else(|| params.get("draftId"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing variationId.".to_string()))?;
            store
                .verify_channel_draft(workspace_id, session_id, variation_id)
                .map_err(map_err)
        }
        "staging.apply" => {
            let variation_id = params
                .get("variationId")
                .or_else(|| params.get("draftId"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing variationId.".to_string()))?;
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let tx_group_id = params
                .get("txGroupId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
            let outcome = store
                .apply_channel_draft(
                    workspace_id,
                    session_id,
                    variation_id,
                    thread_id,
                    tx_group_id,
                    force,
                )
                .map_err(map_err)?;
            serde_json::to_value(outcome)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "staging.discard" => {
            let variation_id = params
                .get("variationId")
                .or_else(|| params.get("draftId"))
                .and_then(Value::as_str);
            let (rev, removed) = store
                .discard_channel_drafts(workspace_id, session_id, variation_id)
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "rev": rev, "removed": removed }))
        }
        other => Err((
            StatusCode::BAD_REQUEST,
            format!("Unknown WorkspaceChannel command \"{other}\"."),
        )),
    }
}

/// `POST /api/dotwork/avatars` — Ingest raster avatar (PNG/JPEG/WebP only), re-encode ≤128×128 PNG.
pub async fn upload_avatar(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    if let Err((status, msg)) = require_http_write_principal(&headers, None, "p:local-owner") {
        return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
    }
    match store.avatars().ingest_raster(&body) {
        Ok(hash) => Json(json!({
            "ok": true,
            "avatarHash": hash,
            "url": format!("/api/dotwork/avatars/{hash}"),
        }))
        .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response(),
    }
}

/// `GET /api/dotwork/avatars/{hash}` — Serve content-addressed re-encoded PNG avatar.
pub async fn serve_avatar(
    State(store): State<Arc<SessionStore>>,
    Path(hash): Path<String>,
) -> Response {
    match store.avatars().get(&hash) {
        Some(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Avatar not found." })),
        )
            .into_response(),
    }
}

/// `POST /api/dotwork/sessions/{id}/room/threads/{thread_id}/cancel` — Cooperative cancel HTTP route.
pub async fn cancel_room_thread_http(
    State(store): State<Arc<SessionStore>>,
    Path((workspace_id, thread_id)): Path<(String, String)>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let (principal, _) = match resolve_http_principal(&headers, None) {
        Ok(p) => p,
        Err((status, msg)) => {
            return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
        }
    };
    match store.cancel_channel_thread_with_policy(
        &workspace_id,
        None,
        Some(principal.policy),
        &thread_id,
    ) {
        Ok(rev) => Json(json!({ "ok": true, "threadId": thread_id, "rev": rev })).into_response(),
        Err(err) => {
            let status = if err.to_ascii_lowercase().contains("permission denied") {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::BAD_REQUEST
            };
            (status, Json(json!({ "ok": false, "error": err }))).into_response()
        }
    }
}

/// `GET /api/dotwork/workspaces/{id}/roster` — Current live `ParticipantSession` roster + `(epoch, rev)`.
pub async fn workspace_roster_http(
    State(store): State<Arc<SessionStore>>,
    Path(workspace_id): Path<String>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let roster = match store.list_channel_roster(&workspace_id) {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": err })),
            )
                .into_response();
        }
    };
    let (epoch, rev) = store.workspace_epoch_rev(&workspace_id).unwrap_or((1, 1));
    Json(json!({
        "ok": true,
        "workspaceId": workspace_id,
        "epoch": epoch,
        "rev": rev,
        "roster": roster,
    }))
    .into_response()
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGrantRequest {
    #[serde(default)]
    pub principal_id: Option<String>,
    #[serde(default)]
    pub policy: Option<ChannelPolicy>,
    #[serde(default)]
    pub on_behalf_of: Option<String>,
    #[serde(default)]
    pub ttl_ms: Option<u64>,
}

/// `POST /api/dotwork/workspaces/{id}/grants` — Mint a server-signed capability/delegation token
/// bound to a workspace and verified `Principal`. Protected by the localhost security gate.
pub async fn create_workspace_grant_http(
    State(store): State<Arc<SessionStore>>,
    Path(workspace_id): Path<String>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
    Json(body): Json<CreateGrantRequest>,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    // M28 (`P0-02`): Require an authenticated grant-issuing capability and strictly bound
    // delegated privileges to the issuer's own authority (Viewer/Commenter cannot issue grants;
    // Editor may issue at most Commenter/Viewer grants and never Owner/Editor or foreign OBO).
    let (issuer, _) = match resolve_http_principal(&headers, None) {
        Ok(p) => p,
        Err((status, msg)) => {
            return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
        }
    };
    let policy = body.policy.unwrap_or(ChannelPolicy::Viewer);
    match issuer.policy {
        ChannelPolicy::Viewer | ChannelPolicy::Commenter => {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "ok": false,
                    "error": format!(
                        "Forbidden: {:?} principals cannot issue workspace capability grants.",
                        issuer.policy
                    )
                })),
            )
                .into_response();
        }
        ChannelPolicy::Editor => {
            if channel_policy_rank(policy) >= channel_policy_rank(ChannelPolicy::Editor) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!(
                            "Forbidden: Editor principals cannot issue {:?} workspace grants (max Commenter).",
                            policy
                        )
                    })),
                )
                    .into_response();
            }
            if let Some(obo) = body
                .on_behalf_of
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if dotwork_principal_id(obo) != issuer.id {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(json!({
                            "ok": false,
                            "error": "Forbidden: Editor principals may only delegate on behalf of themselves."
                        })),
                    )
                        .into_response();
                }
            }
        }
        ChannelPolicy::Owner => {}
    }
    let principal_id = body
        .principal_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("p:guest")
        .to_string();
    let principal = if let Some(obo) = body
        .on_behalf_of
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Principal::delegated(principal_id, obo.to_string(), policy)
    } else {
        Principal {
            id: principal_id,
            policy,
            on_behalf_of: None,
            badge: if matches!(policy, ChannelPolicy::Viewer | ChannelPolicy::Commenter) {
                crate::channel::PrincipalBadge::Guest
            } else {
                crate::channel::PrincipalBadge::Local
            },
        }
    };
    match store.issue_channel_grant(&workspace_id, principal, body.ttl_ms) {
        Ok(grant) => Json(json!({ "ok": true, "grant": grant })).into_response(),
        Err(err) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response(),
    }
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobUploadQuery {
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
}

/// `POST /api/dotwork/workspaces/{id}/blobs` — Upload content-addressed Room attachment blob
/// (PNG/JPEG/WebP/GIF/PDF/audio/JSON/text; SVG/HTML/JS XSS rejected). Returns content-addressed `BlobRef`.
pub async fn upload_workspace_blob(
    State(store): State<Arc<SessionStore>>,
    Path(workspace_id): Path<String>,
    Query(query): Query<BlobUploadQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    if let Err((status, msg)) = require_http_write_principal(&headers, None, "p:local-owner") {
        return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
    }
    let header_ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_string());
    let declared_mt = query.media_type.as_deref().or(header_ct.as_deref());
    let name = query.name.as_deref().unwrap_or("attachment");
    let persist_dir = store.workspace_source_dir(&workspace_id);
    match store
        .blobs()
        .put_in_dir(&workspace_id, &body, name, declared_mt, persist_dir.as_deref())
    {
        Ok(blob) => {
            let url = format!("/api/dotwork/workspaces/{workspace_id}/blobs/{}", blob.sha256);
            Json(json!({
                "ok": true,
                "blob": blob,
                "url": url,
            }))
            .into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response(),
    }
}

/// `GET /api/dotwork/workspaces/{id}/blobs/{sha256}` — Serve immutable, workspace-scoped,
/// auth-gated content-addressed Room attachment blob (`Authorization: Bearer` or `?token=`).
pub async fn serve_workspace_blob(
    State(store): State<Arc<SessionStore>>,
    Path((workspace_id, sha256)): Path<(String, String)>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let persist_dir = store.workspace_source_dir(&workspace_id);
    match store
        .blobs()
        .get_with_dir(&workspace_id, &sha256, persist_dir.as_deref())
    {
        Some((media_type, bytes)) => {
            let ct = axum::http::HeaderValue::from_str(&media_type)
                .unwrap_or_else(|_| axum::http::HeaderValue::from_static("application/octet-stream"));
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, ct),
                    (
                        header::CACHE_CONTROL,
                        axum::http::HeaderValue::from_static("public, max-age=31536000, immutable"),
                    ),
                    (
                        header::X_CONTENT_TYPE_OPTIONS,
                        axum::http::HeaderValue::from_static("nosniff"),
                    ),
                ],
                bytes,
            )
                .into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Attachment blob not found." })),
        )
            .into_response(),
    }
}

/// Export minimal canonical channel protocol JSON Schema metadata for single-source Rust/TS/Swift sync.
pub fn channel_protocol_schema_summary() -> Value {
    let mut commands: BTreeMap<&str, &str> = BTreeMap::new();
    commands.insert("doc.mutate", "Atomic multi-file StateOp batch (binary Committed | Rejected, optional txGroupId & threadId)");
    commands.insert("history.undoSelf", "All-or-nothing per-Session group Undo checking baseRev = target.rev");
    commands.insert("history.redoSelf", "All-or-nothing per-Session group Redo checking baseRev = undo.rev");
    commands.insert("history.revertGroup", "Server-authorized revert of a txGroupId");
    commands.insert("thread.create", "Create anchored stage comment pin or main thread");
    commands.insert("thread.postEntry", "Post message/step entry (revision & system are strictly server-minted)");
    commands.insert("thread.upsertEntry", "Update in-flight step or streaming message entry in place");
    commands.insert("thread.claim", "Atomic fenced FieldLease claim on a thread");
    commands.insert("thread.resolve", "CAS-guarded resolve/reopen of a thread");
    commands.insert("thread.requestCancel", "Cooperative cancel signal on an active thread");
    commands.insert("lease.acquire", "Acquire session-bound FieldLease (enforces breadth cap)");
    commands.insert("lease.steal", "Owner override/steal of stuck FieldLease");
    commands.insert("presence.typing", "Set/refresh server-TTL typing indicator on any threadId (main, stage pin, or messaging thread)");
    commands.insert("presence.cursorChat", "Set/clear ephemeral Figma-style cursor chat pill with server-side TTL");
    commands.insert("presence.spotlight", "Drop an ephemeral canvas spotlight/ping ripple at (x, y) with server-side TTL");
    commands.insert("presence.point", "Set a platform-agnostic spatial attention pointer (1..12 stops) with fail-closed requester scoping");
    commands.insert("presence.follow", "Set/clear live follow target sessionId for follower counts");
    commands.insert("presence.read", "Update participant read cursor watermark on any threadId");
    commands.insert("thread.answerPrompt", "Lock a first-wins answer on a MessageBlock::Prompt and optionally append plain-text reply");
    commands.insert("thread.selectGallery", "Select an item inside a MessageBlock::Gallery");
    commands.insert("thread.react", "Toggle an emoji reaction on any RoomMessage entry");
    commands.insert("doodle.list", "List active strokes & motion arrows on the multiplayer doodle board");
    commands.insert("doodle.upsertStroke", "Add or update a freehand stroke, directional motion arrow, or callout");
    commands.insert("doodle.eraseStroke", "Erase a single stroke or motion arrow from the doodle board");
    commands.insert("doodle.clear", "Clear active strokes on the doodle board (optionally per document)");
    commands.insert("doodle.commitToThread", "Bundle active doodle strokes + optional PNG BlobRef into a RoomMessage MessageBlock::Doodle");
    commands.insert("media.generate", "Engine-agnostic image generation conditioned on optional workspace BlobRefs -> BlobRef");
    commands.insert("media.vision", "Engine-agnostic Vision ML (CoreML/Qwen cutout or layer decomposition) on a workspace BlobRef -> BlobRefs");
    commands.insert("pipeline.describe", "Discover all built-in AND custom engine (engines/*/schema.json) pipelines and host capabilities");
    commands.insert("pipeline.progress", "Stream live synthesis_progress stage updates for any built-in or custom engine pipeline");
    commands.insert("pipeline.run", "Execute a built-in engine pipeline or return an agent_driven handoff for a custom engine");
    commands.insert("sources.promoteBlob", "Promote a workspace-scoped BlobStore blob into immutable sources/*");
    commands.insert("staging.list", "Inspect currently staged variations and caller-owned private drafts");
    commands.insert("staging.upsertDraft", "Stage or refine a private/public multi-file draft (.pc + codeWrites + assetWrites)");
    commands.insert("staging.verifyDraft", "Off-screen dry-run verifying a draft against custom engine schemas, blobs, and stale conflicts");
    commands.insert("staging.apply", "Atomically publish a staged variation/draft through SessionReconciler with stale-base checks & txGroupId Undo");
    commands.insert("staging.discard", "Discard caller-owned draft(s) without disturbing other participants' private drafts");
    json!({
        "protocolVersion": crate::channel::CHANNEL_PROTOCOL_VERSION,
        "suspendGraceMs": DEFAULT_SUSPEND_GRACE_MS,
        "topics": ["docs", "threads", "presence", "staging"],
        "entryKinds": ["message", "step", "revision", "system"],
        "serverMintedEntryKinds": ["revision", "system"],
        "surfaceFeatures": crate::channel::SurfaceFeatures::dotwork_studio(),
        "commands": commands,
    })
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
