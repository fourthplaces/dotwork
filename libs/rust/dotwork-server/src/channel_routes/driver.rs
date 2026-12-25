use std::collections::HashSet;
use std::sync::Arc;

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
use crate::sessions::SessionStore;

use super::commands::handle_channel_command;
use super::{
    channel_policy_rank, event_topic, principal_from_proxy, verify_proxy_principal_strict,
    ChannelQuery, ProxyAuthResolution,
};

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
        deadlines_ms: std::collections::BTreeSet<u64>,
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
            let prev_earliest = entry.deadlines_ms.first().copied();
            entry.deadlines_ms.insert(target_ms);
            if prev_earliest.is_none_or(|e| target_ms < e) {
                entry.notify.notify_one();
            }
            None
        } else {
            let notify = Arc::new(Notify::new());
            let mut deadlines_ms = std::collections::BTreeSet::new();
            deadlines_ms.insert(target_ms);
            guard.insert(
                workspace_id.clone(),
                SweepEntry {
                    deadlines_ms,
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
                guard
                    .get(&workspace_id)
                    .and_then(|e| e.deadlines_ms.first().copied())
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
                    entry.deadlines_ms.retain(|&ts| ts > after_now);
                    if entry.deadlines_ms.is_empty() {
                        guard.remove(&workspace_id);
                        break;
                    }
                }
                None => break,
            }
        }
    });
}

