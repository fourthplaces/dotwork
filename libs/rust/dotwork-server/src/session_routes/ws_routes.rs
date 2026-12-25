use super::*;

pub(super) async fn run_vision(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(raw_b64) = val.get("imageBase64").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"imageBase64\" field.");
    };
    let clean = raw_b64.split(',').next_back().unwrap_or(raw_b64);
    let bytes = match B64.decode(clean) {
        Ok(b) => b,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid imageBase64: {e}")),
    };
    let op = VisionOp::parse(val.get("op").and_then(Value::as_str).unwrap_or("cutout"));
    let slot_id = val.get("slotId").and_then(Value::as_str);

    match store.run_vision(&id, op, &bytes, slot_id).await {
        Ok(res) => {
            let layers: Vec<Value> = res
                .layers
                .iter()
                .map(|l| {
                    json!({
                        "id": l.id,
                        "label": l.label,
                        "mimeType": l.mime_type,
                        "dataUrl": format!("data:{};base64,{}", l.mime_type, B64.encode(&l.bytes)),
                    })
                })
                .collect();
            ok_json(json!({
                "ok": true,
                "provider": res.provider,
                "maskDataUrl": res.mask_png.as_ref().map(|b| format!("data:image/png;base64,{}", B64.encode(b))),
                "cutoutDataUrl": res.cutout_png.as_ref().map(|b| format!("data:image/png;base64,{}", B64.encode(b))),
                "layers": layers,
            }))
        }
        Err(e) => err_json(StatusCode::OK, e),
    }
}

pub(super) async fn session_events(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    if store.session_incarnation(&id).is_none() {
        return err_json(StatusCode::NOT_FOUND, format!("Session `{id}` not found."));
    }
    let rx = store.subscribe();
    let ready_id = id.clone();
    let ready = stream::once(async move {
        Ok::<Event, Infallible>(
            Event::default().data(json!({ "type": "ready", "sessionId": ready_id }).to_string()),
        )
    });
    let filter_id = id;
    let store_for_sse = store.clone();
    let updates = stream::unfold(rx, move |mut rx| {
        let filter_id = filter_id.clone();
        let store_for_sse = store_for_sse.clone();
        async move {
            loop {
                match rx.recv().await {
                    Ok(ev) if ev.session_id == filter_id => {
                        let Some(projected) =
                            store_for_sse.project_event_for_public(&filter_id, &ev)
                        else {
                            continue;
                        };
                        let data = serde_json::to_string(&projected).unwrap_or_default();
                        return Some((Ok(Event::default().data(data)), rx));
                    }
                    Ok(_) => continue,
                    Err(RecvError::Lagged(missed)) => {
                        let data = json!({
                            "eventType": "resync_required",
                            "sessionId": filter_id,
                            "missed": missed,
                        })
                        .to_string();
                        return Some((Ok(Event::default().data(data)), rx));
                    }
                    Err(RecvError::Closed) => return None,
                }
            }
        }
    });
    Sse::new(ready.chain(updates))
        .keep_alive(KeepAlive::default())
        .into_response()
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct WsAuthQuery {
    #[serde(default)]
    pub(super) token: Option<String>,
}

pub(super) fn verify_ws_handshake(
    store: &SessionStore,
    headers: &HeaderMap,
    query_token: Option<&str>,
) -> Result<(), Response> {
    let sec = store.security_config();
    let host_hdr = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    if let Err(err) = sec.validate_host(host_hdr) {
        return Err(err_json(StatusCode::FORBIDDEN, err));
    }
    let origin_hdr = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if let Err(err) = sec.validate_ws_origin(origin_hdr) {
        return Err(err_json(StatusCode::FORBIDDEN, err));
    }
    let auth_hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if let Err(err) = sec.verify_bearer(auth_hdr, query_token) {
        return Err(err_json(StatusCode::UNAUTHORIZED, err));
    }
    Ok(())
}

pub(super) async fn session_ws(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<WsAuthQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(resp) = verify_ws_handshake(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let verified_proxy = match crate::channel_routes::verify_proxy_principal_strict(&headers) {
        crate::channel_routes::ProxyAuthResolution::Verified(p) => Some(p),
        crate::channel_routes::ProxyAuthResolution::Standalone => None,
        crate::channel_routes::ProxyAuthResolution::Invalid(reason) => {
            return err_json(StatusCode::UNAUTHORIZED, reason);
        }
    };
    ws.on_upgrade(move |socket| drive_session_ws(socket, store, id, verified_proxy))
}

static NEXT_WS_PARTICIPANT: AtomicU64 = AtomicU64::new(1);

pub(super) async fn drive_session_ws(
    mut socket: WebSocket,
    store: Arc<SessionStore>,
    session_id: String,
    verified_proxy: Option<collab_guard::ProxyPrincipal>,
) {
    let ws_num = NEXT_WS_PARTICIPANT.fetch_add(1, Ordering::Relaxed);
    let participant_id = format!("ws:human-{ws_num}");
    // P0-5: Bind command actor identity strictly to the server-verified transport principal
    // (verified proxy principal when proxied, else this connection's server-assigned participant_id),
    // NEVER allowing caller-supplied JSON `origin` fields to impersonate another actor!
    let transport_actor_id = verified_proxy
        .as_ref()
        .map(|p| crate::channel_routes::dotwork_principal_id(&p.principal_id))
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| participant_id.clone());
    let is_read_only_viewer = crate::channel_routes::is_proxy_read_only(verified_proxy.as_ref());
    let mut rx = store.subscribe();
    let mut cap_rx = store.live_bridge().attach_client(&session_id, &participant_id);
    let initial_awareness = store.awareness(&session_id).unwrap_or_default();
    let _ = socket
        .send(Message::Text(
            json!({
                "type": "ready",
                "sessionId": session_id,
                "participantId": participant_id,
                "participants": initial_awareness,
            })
            .to_string()
            .into(),
        ))
        .await;

    loop {
        tokio::select! {
            Some(cap_req) = cap_rx.recv() => {
                if socket.send(Message::Text(cap_req.payload_json.into())).await.is_err() {
                    break;
                }
            }
            ev = rx.recv() => {
                match ev {
                    Ok(ev) if ev.session_id == session_id => {
                        let Some(projected) = store.project_event_for_public(&session_id, &ev)
                        else {
                            continue;
                        };
                        let text = serde_json::to_string(&projected).unwrap_or_default();
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Ok(_) => continue,
                    Err(RecvError::Lagged(skipped)) => {
                        let lag = json!({
                            "type": "lagged",
                            "sessionId": session_id,
                            "skipped": skipped,
                        });
                        if socket.send(Message::Text(lag.to_string().into())).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Closed) => break,
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(req) = serde_json::from_str::<Value>(&text) {
                            let msg_type = req.get("type").and_then(Value::as_str).unwrap_or("");
                            if msg_type == "presence_update" {
                                let name = req
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Designer")
                                    .to_string();
                                let focus = req
                                    .get("focus")
                                    .cloned()
                                    .and_then(|v| serde_json::from_value::<crate::observe::StudioFocus>(v).ok());
                                let activity = req
                                    .get("activity")
                                    .cloned()
                                    .and_then(|v| serde_json::from_value::<crate::observe::ParticipantActivity>(v).ok());
                                let preview_png = req
                                    .get("previewPngBase64")
                                    .and_then(Value::as_str)
                                    .and_then(|raw| {
                                        let clean = raw.split(',').next_back().unwrap_or(raw);
                                        B64.decode(clean).ok()
                                    });
                                let presence = crate::observe::ParticipantPresence {
                                    id: participant_id.clone(),
                                    connection_id: Some(participant_id.clone()),
                                    kind: crate::observe::ParticipantKind::Human,
                                    name,
                                    focus,
                                    activity,
                                    updated_at_ms: crate::observe::now_epoch_ms(),
                                    ttl_ms: None,
                                };
                                let _ = store.update_presence(&session_id, presence, preview_png);
                                continue;
                            }
                            if msg_type == "capture_progress" {
                                let completed = req
                                    .get("completed")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0) as usize;
                                let total = req
                                    .get("total")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0) as usize;
                                store.emit_capture_progress(&session_id, completed, total);
                                continue;
                            }
                            if msg_type == "capture_response" {
                                if let Some(req_id) = req.get("requestId").and_then(Value::as_str) {
                                    if let Some(err) = req.get("error").and_then(Value::as_str) {
                                        store.live_bridge().resolve(req_id, Err(err.to_string()));
                                    } else {
                                        let frames: Vec<crate::filmstrip::CapturedFrame> = req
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
                                continue;
                            }
                            let req_id = req.get("id").cloned().unwrap_or(Value::Null);
                            if is_read_only_viewer {
                                let reply = json!({
                                    "type": "reply",
                                    "id": req_id,
                                    "ok": false,
                                    "error": "Forbidden: Viewer role is read-only and cannot execute mutating commands."
                                });
                                if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                                    break;
                                }
                                continue;
                            }
                            let cmd = req.get("command").and_then(Value::as_str).unwrap_or("");
                            let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                            let origin = req.get("origin").and_then(Value::as_str).unwrap_or("designer");
                            let expected = match history_routes::parse_optional_expected_rev(&req) {
                                Ok(r) => r,
                                Err(error) => {
                                    let reply = json!({ "type": "reply", "id": req_id, "ok": false, "error": error });
                                    if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                                        break;
                                    }
                                    continue;
                                }
                            };
                            let reply = match store.dispatch_command_as_actor(
                                &session_id,
                                cmd,
                                &params,
                                origin,
                                Some(&transport_actor_id),
                                expected,
                            ) {
                                Ok((rev, snapshot)) => {
                                    if cmd == "lease.acquire" {
                                        let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(5_000);
                                        crate::channel_routes::schedule_volatile_expiry(
                                            store.clone(),
                                            session_id.clone(),
                                            ttl_ms.clamp(1_000, 300_000),
                                        );
                                    }
                                    json!({ "type": "reply", "id": req_id, "ok": true, "rev": rev, "snapshot": snapshot })
                                }
                                Err(error) => json!({ "type": "reply", "id": req_id, "ok": false, "error": error }),
                            };
                            if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    _ => {}
                }
            }
        }
    }

    store.live_bridge().detach_client(&session_id, &participant_id);
    store.remove_presence(&session_id, &participant_id);
    // M26 (`P1-5`): Ephemeral per-connection `ws:human-N` actors cannot be reclaimed after
    // disconnect, so release their FieldLocks on close while leaving verified proxy principal locks
    // intact across reconnects.
    if verified_proxy.is_none() {
        store.clear_locks_for_owner(&session_id, &transport_actor_id);
    }
}

pub(super) async fn bridge_ws(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<WsAuthQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(resp) = verify_ws_handshake(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let verified_proxy = match crate::channel_routes::verify_proxy_principal_strict(&headers) {
        crate::channel_routes::ProxyAuthResolution::Verified(p) => Some(p),
        crate::channel_routes::ProxyAuthResolution::Standalone => None,
        crate::channel_routes::ProxyAuthResolution::Invalid(reason) => {
            return err_json(StatusCode::UNAUTHORIZED, reason);
        }
    };
    ws.on_upgrade(move |socket| drive_bridge_ws(socket, store, verified_proxy))
}

pub(super) async fn drive_bridge_ws(
    mut socket: WebSocket,
    store: Arc<SessionStore>,
    verified_proxy: Option<collab_guard::ProxyPrincipal>,
) {
    let bridge_num = NEXT_WS_PARTICIPANT.fetch_add(1, Ordering::Relaxed);
    let bridge_actor_id = verified_proxy
        .as_ref()
        .map(|p| crate::channel_routes::dotwork_principal_id(&p.principal_id))
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| format!("ws:bridge-{bridge_num}"));
    let is_read_only_viewer = crate::channel_routes::is_proxy_read_only(verified_proxy.as_ref());
    let mut active_streams: std::collections::HashMap<
        (String, String, String),
        (crate::reconciler::Actor, Option<u64>),
    > = std::collections::HashMap::new();
    let mut touched_sessions: std::collections::HashSet<String> = std::collections::HashSet::new();

    while let Some(msg) = socket.recv().await {
        let text = match msg {
            Ok(Message::Text(t)) => t,
            Ok(Message::Close(_)) | Err(_) => break,
            _ => continue,
        };
        let Ok(req) = serde_json::from_str::<Value>(&text) else {
            let _ = socket
                .send(Message::Text(
                    json!({ "type": "error", "ok": false, "error": "invalid JSON frame" })
                        .to_string()
                        .into(),
                ))
                .await;
            continue;
        };
        let req_id = req.get("id").cloned().unwrap_or(Value::Null);
        let msg_type = req.get("type").and_then(Value::as_str).unwrap_or("");
        let reply = match msg_type {
            "list_sessions" => {
                let sessions: Vec<Value> = store
                    .list_sessions()
                    .into_iter()
                    .map(|s| {
                        json!({
                            "id": s.session_id,
                            "title": s.title,
                            "sourcePath": s.source_path,
                            "rev": s.rev,
                        })
                    })
                    .collect();
                json!({
                    "type": "list_sessions_reply",
                    "id": req_id,
                    "ok": true,
                    "sessions": sessions,
                })
            }
            "stream_pc" => {
                if is_read_only_viewer {
                    json!({
                        "type": "stream_pc_ack",
                        "id": req_id,
                        "ok": false,
                        "error": "Forbidden: Viewer role is read-only and cannot stream .pc writes.",
                    })
                } else {
                let session_id = req
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !session_id.is_empty() {
                    touched_sessions.insert(session_id.clone());
                }
                let path = req
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let mode = req
                    .get("mode")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("replace")
                    .to_string();
                let chunk = req
                    .get("chunk")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let origin = req
                    .get("origin")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("lsp");
                let actor = crate::reconciler::Actor::new(
                    bridge_actor_id.clone(),
                    crate::observe::ParticipantKind::Tool,
                    origin,
                );
                let sid_opt = req
                    .get("streamId")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let parsed_base_rev: Result<Option<u64>, &'static str> = match req.get("baseRev") {
                    None | Some(Value::Null) => Ok(None),
                    Some(v) => match v.as_u64() {
                        Some(n) if n > 0 => Ok(Some(n)),
                        _ => Err("Invalid `baseRev`: must be a positive integer."),
                    },
                };
                if let Err(err) = parsed_base_rev {
                    json!({
                        "type": "stream_pc_ack",
                        "id": req_id,
                        "ok": false,
                        "error": err,
                    })
                } else {
                let base_rev = parsed_base_rev.unwrap();
                let include_snapshot = req
                    .get("includeSnapshot")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);

                let store_c = store.clone();
                let s_id = session_id.clone();
                let p_c = path.clone();
                let m_c = mode.clone();
                let a_c = actor.clone();
                let sid_c = sid_opt.clone();
                let res = tokio::task::spawn_blocking(move || {
                    store_c.stream_pc_chunk_with_options(
                        &s_id,
                        &p_c,
                        &m_c,
                        &chunk,
                        a_c,
                        sid_c.as_deref(),
                        base_rev,
                        include_snapshot,
                    )
                })
                .await;

                match res {
                    Ok(Ok(val)) => {
                        let resolved_stream_id = val
                            .get("streamId")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                sid_opt.unwrap_or_else(|| format!("{}:{}", actor.id, path))
                            });
                        let key = (session_id.clone(), path.clone(), resolved_stream_id.clone());
                        if mode == "commit" || mode == "abort" {
                            active_streams.remove(&key);
                        } else {
                            let stream_gen = val.get("generation").and_then(Value::as_u64);
                            active_streams.insert(key, (actor, stream_gen));
                        }
                        json!({
                            "type": "stream_pc_ack",
                            "id": req_id,
                            "ok": true,
                            "sessionId": session_id,
                            "streamId": resolved_stream_id,
                            "path": val.get("path").and_then(Value::as_str).unwrap_or(&path),
                            "mode": mode,
                            "rev": val.get("rev").and_then(Value::as_u64).unwrap_or(0),
                            "applied": val.get("applied").and_then(Value::as_bool).unwrap_or(false),
                            "hotReloaded": val.get("hotReloaded").and_then(Value::as_bool).unwrap_or(false),
                            "patchCount": val.get("patchCount").and_then(Value::as_u64).unwrap_or(0),
                            "diagnostics": val.get("diagnostics").cloned().unwrap_or_else(|| json!([])),
                            "refactorSuggestions": val.get("refactorSuggestions").cloned().unwrap_or_else(|| json!([])),
                        })
                    }
                    Ok(Err(err)) => json!({
                        "type": "stream_pc_ack",
                        "id": req_id,
                        "ok": false,
                        "error": err,
                    }),
                    Err(e) => json!({
                        "type": "stream_pc_ack",
                        "id": req_id,
                        "ok": false,
                        "error": e.to_string(),
                    }),
                }
                }
                }
            }
            "refactor_pc" => {
                if is_read_only_viewer {
                    json!({
                        "type": "refactor_pc_reply",
                        "id": req_id,
                        "ok": false,
                        "error": "Forbidden: Viewer role is read-only and cannot refactor .pc files.",
                    })
                } else {
                let session_id = req
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !session_id.is_empty() {
                    touched_sessions.insert(session_id.clone());
                }
                let op_val = req.get("op").cloned().unwrap_or(Value::Null);
                let op_res: Result<paperclip::GraphMutationOp, String> =
                    serde_json::from_value(op_val).map_err(|e| format!("Invalid op: {e}"));
                let origin = req
                    .get("origin")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("lsp");
                let actor = crate::reconciler::Actor::new(
                    bridge_actor_id.clone(),
                    crate::observe::ParticipantKind::Tool,
                    origin,
                );
                let dry_run = match req.get("dryRun") {
                    None => false,
                    Some(Value::Bool(b)) => *b,
                    Some(_) => {
                        let reply = json!({
                            "type": "refactor_pc_reply",
                            "id": req_id,
                            "ok": false,
                            "error": "`dryRun` must be a boolean.",
                        });
                        if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                            break;
                        }
                        continue;
                    }
                };
                // `paperclip-lsp`'s `/ws` `refactor_pc` bridge encodes an unset `expectedRev`
                // as `0u64` (e.g., `didRenameFiles` and dry-run previews); treat `0` as `None`
                // while rejecting negative/non-integer values.
                let expected_rev = if req.get("expectedRev").and_then(Value::as_u64) == Some(0) {
                    None
                } else {
                    match history_routes::parse_optional_expected_rev(&req) {
                        Ok(r) => r,
                        Err(err) => {
                            let reply = json!({
                                "type": "refactor_pc_reply",
                                "id": req_id,
                                "ok": false,
                                "error": err,
                            });
                            if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                                break;
                            }
                            continue;
                        }
                    }
                };
                let include_snapshot = match req.get("includeSnapshot") {
                    None => false,
                    Some(Value::Bool(b)) => *b,
                    Some(_) => {
                        let reply = json!({
                            "type": "refactor_pc_reply",
                            "id": req_id,
                            "ok": false,
                            "error": "`includeSnapshot` must be a boolean.",
                        });
                        if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                            break;
                        }
                        continue;
                    }
                };
                match op_res {
                    Err(err) => json!({
                        "type": "refactor_pc_reply",
                        "id": req_id,
                        "ok": false,
                        "error": err,
                    }),
                    Ok(op) => {
                        let store_c = store.clone();
                        let s_id = session_id.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            store_c.apply_pc_graph_op_with_options(
                                &s_id,
                                op,
                                actor,
                                expected_rev,
                                crate::reconciler::ConflictPolicy::LastWriteWins,
                                dry_run,
                                include_snapshot,
                            )
                        })
                        .await;
                        match res {
                            Ok(Ok(val)) => json!({
                                "type": "refactor_pc_reply",
                                "id": req_id,
                                "ok": true,
                                "rev": val.get("rev").and_then(Value::as_u64).unwrap_or(0),
                                "dryRun": dry_run,
                                "changedFiles": val.get("changedFiles").cloned().unwrap_or_else(|| json!([])),
                                "addedFiles": val.get("addedFiles").cloned().unwrap_or_else(|| json!([])),
                                "removedFiles": val.get("removedFiles").cloned().unwrap_or_else(|| json!([])),
                            }),
                            Ok(Err(err)) => json!({
                                "type": "refactor_pc_reply",
                                "id": req_id,
                                "ok": false,
                                "error": err,
                            }),
                            Err(e) => json!({
                                "type": "refactor_pc_reply",
                                "id": req_id,
                                "ok": false,
                                "error": e.to_string(),
                            }),
                        }
                    }
                }
                }
            }
            _ => {
                if is_read_only_viewer {
                    json!({
                        "type": "reply",
                        "id": req_id,
                        "ok": false,
                        "error": "Forbidden: Viewer role is read-only and cannot execute mutating commands.",
                    })
                } else {
                let session_id = req
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !session_id.is_empty() {
                    touched_sessions.insert(session_id.clone());
                }
                let cmd = req.get("command").and_then(Value::as_str).unwrap_or("");
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                let origin = req.get("origin").and_then(Value::as_str).unwrap_or("designer");
                let expected = match history_routes::parse_optional_expected_rev(&req) {
                    Ok(r) => r,
                    Err(error) => {
                        let reply = json!({ "type": "reply", "id": req_id, "ok": false, "error": error });
                        if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                            break;
                        }
                        continue;
                    }
                };
                match store.dispatch_command_as_actor(
                    &session_id,
                    cmd,
                    &params,
                    origin,
                    Some(&bridge_actor_id),
                    expected,
                ) {
                    Ok((rev, snapshot)) => {
                        if cmd == "lease.acquire" {
                            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(5_000);
                            crate::channel_routes::schedule_volatile_expiry(
                                store.clone(),
                                session_id.clone(),
                                ttl_ms.clamp(1_000, 300_000),
                            );
                        }
                        json!({ "type": "reply", "id": req_id, "ok": true, "rev": rev, "snapshot": snapshot })
                    }
                    Err(error) => json!({ "type": "reply", "id": req_id, "ok": false, "error": error }),
                }
                }
            }
        };
        if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
            break;
        }
    }

    // M29 (`P2-02`): Abort any uncommitted ephemeral stream buffers ONLY if their monotonic
    // generation still matches what this socket last wrote, so an older same-actor connection
    // closing can NEVER abort a newer connection's live stream buffer.
    for ((session_id, path, stream_id), (actor, stream_gen)) in active_streams {
        let store_c = store.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Some(expected_gen) = stream_gen {
                let _ = store_c.abort_pc_stream_if_generation(
                    &session_id,
                    &path,
                    actor,
                    &stream_id,
                    expected_gen,
                );
            } else {
                let _ = store_c.stream_pc_chunk_with_options(
                    &session_id,
                    &path,
                    "abort",
                    "",
                    actor,
                    Some(&stream_id),
                    None,
                    false,
                );
            }
        })
        .await;
    }
    // M27 (`P1-9`): Ephemeral per-connection `ws:bridge-N` actors cannot be reclaimed after
    // disconnect, so release their FieldLocks across all touched sessions on close while
    // preserving verified proxy principal locks across reconnects.
    if verified_proxy.is_none() {
        for sid in touched_sessions {
            store.clear_locks_for_owner(&sid, &bridge_actor_id);
        }
    }
}

pub(super) async fn list_gallery_projects(State(store): State<Arc<SessionStore>>) -> Response {
    let roots = store.allowed_roots();
    let mut projects: Vec<Value> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    for root in &roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            let mut paths: Vec<std::path::PathBuf> = entries
                .filter_map(|e| e.ok().map(|ent| ent.path()))
                .collect();
            paths.sort();
            for p in paths {
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
                let kind = if ext == "dotproj" {
                    Some("dotproj")
                } else if ext == "dotwork" {
                    Some("dotwork")
                } else if ext == "pc" {
                    Some("pc")
                } else {
                    None
                };
                if let Some(kind) = kind {
                    let full = p.display().to_string();
                    if seen.insert(full.clone()) {
                        let title = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or(name)
                            .to_string();
                        projects.push(json!({
                            "id": full,
                            "path": full,
                            "title": title,
                            "kind": kind,
                        }));
                    }
                }
            }
        }
    }

    let sessions: Vec<Value> = store
        .list_sessions()
        .into_iter()
        .map(|s| {
            json!({
                "id": s.session_id,
                "title": s.title,
                "sourcePath": s.source_path,
                "rev": s.rev,
            })
        })
        .collect();

    Json(json!({
        "ok": true,
        "projects": projects,
        "sessions": sessions,
    }))
    .into_response()
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct McpQuery {
    #[serde(default)]
    pub(super) profile: Option<String>,
    #[serde(default)]
    pub(super) session_id: Option<String>,
}

/// Streamable HTTP MCP `GET /mcp` SSE push channel.
/// Streams unsolicited JSON-RPC 2.0 `notifications/dotwork/inbox` notifications whenever a human
/// posts a Room message/pin, draws a doodle, or the dev app emits a runtime error — enabling
/// zero-polling reactive agent wake-up over both HTTP MCP and `dotwork mcp --url` stdio bridges.
pub(super) async fn mcp_sse(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<McpQuery>,
    headers: HeaderMap,
) -> Response {
    // M29 (`P2-01`): Enforce strict proxy authentication before subscribing to MCP SSE push events.
    if let crate::channel_routes::ProxyAuthResolution::Invalid(reason) =
        crate::channel_routes::verify_proxy_principal_strict(&headers)
    {
        return err_json(StatusCode::UNAUTHORIZED, reason);
    }
    let rx = store.subscribe();
    let filter_sid = query
        .session_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let ready = stream::once(async move {
        Ok::<Event, Infallible>(Event::default().comment("dotwork-mcp-sse-ready"))
    });
    let updates = stream::unfold(rx, move |mut rx| {
        let filter_sid = filter_sid.clone();
        async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        if let Some(ref want) = filter_sid {
                            if ev.session_id != *want {
                                continue;
                            }
                        }
                        if !is_mcp_push_worthy(&ev.event_type) {
                            continue;
                        }
                        // Suppress agent self-echoes so agents don't wake themselves on their own replies.
                        if matches!(
                            ev.event_type.as_str(),
                            "room_message" | "room_message_appended"
                        ) {
                            let is_agent = ev
                                .payload
                                .get("message")
                                .and_then(|m| m.get("actor").or_else(|| m.get("author")))
                                .and_then(|a| a.get("kind"))
                                .and_then(Value::as_str)
                                == Some("agent");
                            if is_agent {
                                continue;
                            }
                        }
                        let notif = json!({
                            "jsonrpc": "2.0",
                            "method": "notifications/dotwork/inbox",
                            "params": {
                                "sessionId": ev.session_id,
                                "eventType": ev.event_type,
                                "rev": ev.rev,
                                "payload": ev.payload,
                            }
                        })
                        .to_string();
                        return Some((Ok(Event::default().event("message").data(notif)), rx));
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                }
            }
        }
    });
    Sse::new(ready.chain(updates))
        .keep_alive(KeepAlive::default())
        .into_response()
}

pub(super) async fn mcp_rpc(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<McpQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // M29 (`P2-01`): Authenticate BEFORE parsing JSON or registering any MCP session state so
    // unauthenticated `initialize` requests can never leak/bloat `mcp_issued_sessions`.
    let verified_proxy = match crate::channel_routes::verify_proxy_principal_strict(&headers) {
        crate::channel_routes::ProxyAuthResolution::Verified(p) => Some(p),
        crate::channel_routes::ProxyAuthResolution::Standalone => None,
        crate::channel_routes::ProxyAuthResolution::Invalid(reason) => {
            return err_json(StatusCode::UNAUTHORIZED, reason);
        }
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("Parse error: {e}") } })),
            )
                .into_response()
        }
    };

    // Streamable HTTP MCP spec: JSON-RPC notifications (requests omitting "id")
    // receive 202 Accepted with an empty body.
    if val.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }

    let method = val.get("method").and_then(Value::as_str).unwrap_or("");
    let incoming_sid = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let alloc_server_mcp_id = |prefix: &str| -> String {
        let n = NEXT_MCP_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let entropy = crate::dotproj::sha256_hex(
            format!("{prefix}:{ts}:{}:{n}", std::process::id()).as_bytes(),
        );
        format!("{prefix}-{}-{n}", &entropy[..32])
    };

    // P0.6: Unproxied HTTP MCP actor identity MUST NEVER be caller-controlled, AND the private
    // `mcp-session-id` bearer token MUST NEVER be leaked into public actor/awareness/lock state!
    // - On `initialize`, ALWAYS mint a fresh opaque private token (`mcp-tok-...`), register it in
    //   `SessionStore` mapped to a distinct public actor slug (`actor-N`), return the private token
    //   ONLY in the `mcp-session-id` response header, and pass ONLY `actor-N` into MCP RPC context.
    // - On subsequent requests, resolve `incoming_sid` -> `public_actor_slug` ONLY via server-side
    //   lookup; missing, forged, or public-slug (`actor-N` / `mcp:actor-N`) replay inputs receive
    //   a fresh ephemeral per-request `mcp-anon-...` identity!
    let mut issued_sid: Option<String> = None;
    let (verified_public_actor, session_client_name) = if method == "initialize" {
        let client_name = val
            .get("params")
            .and_then(|p| p.get("clientInfo"))
            .and_then(|c| c.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let private_token = alloc_server_mcp_id("mcp-tok");
        let public_actor_slug = store.register_mcp_session(private_token.clone(), client_name.clone());
        issued_sid = Some(private_token);
        (public_actor_slug, client_name)
    } else if let Some(ref sid) = incoming_sid {
        if let Some(public_actor_slug) = store.mcp_public_actor_for_session(sid) {
            (public_actor_slug, store.mcp_client_name(sid))
        } else {
            (alloc_server_mcp_id("mcp-anon"), None)
        }
    } else {
        (alloc_server_mcp_id("mcp-anon"), None)
    };

    let effective_mcp_sid = Some(verified_public_actor.as_str());
    let explicit_window_id = headers
        .get("x-dotwork-window")
        .and_then(|v| v.to_str().ok())
        .and_then(crate::channel::sanitize_window_id);
    let profile = query
        .profile
        .as_deref()
        .or_else(|| headers.get("x-dotwork-profile").and_then(|v| v.to_str().ok()))
        .and_then(dotwork_mcp_schema::ToolProfile::parse)
        .unwrap_or(dotwork_mcp_schema::ToolProfile::Coding);
    let reply = mcp::handle_rpc_with_proxy_window_profile(
        store,
        session_client_name.as_deref(),
        effective_mcp_sid,
        verified_proxy.as_ref(),
        explicit_window_id.as_deref(),
        profile,
        val,
    )
    .await;
    let mut resp = ok_json(reply);
    if let Some(sid) = issued_sid {
        if let Ok(hdr) = HeaderValue::from_str(&sid) {
            resp.headers_mut()
                .insert(header::HeaderName::from_static("mcp-session-id"), hdr);
        }
    }
    resp
}

pub(crate) fn is_mcp_push_worthy(event_type: &str) -> bool {
    matches!(
        event_type,
        "room_message"
            | "room_message_appended"
            | "room_thread_created"
            | "doodle_updated"
            | "runtime_error"
            | "live_draft_pin_started"
            | "deferred_batch_rejected"
    )
}

#[cfg(test)]
mod tests {
    use super::is_mcp_push_worthy;
    use crate::channel::FeedTopic;

    #[test]
    fn deferred_batch_rejected_reaches_mcp_push_and_channel_topics() {
        assert!(
            is_mcp_push_worthy("deferred_batch_rejected"),
            "MCP SSE push stream must forward deferred_batch_rejected to waiting agents"
        );
        assert_eq!(
            crate::sessions::channel_ops::durable_event_topic("deferred_batch_rejected"),
            Some(FeedTopic::Docs),
            "channel reconnect replay must include deferred_batch_rejected under Docs"
        );
        assert_eq!(
            crate::channel_routes::event_topic("deferred_batch_rejected"),
            Some(FeedTopic::Docs),
            "live /channel WS forwarding must include deferred_batch_rejected under Docs"
        );
    }

    #[tokio::test]
    async fn session_events_returns_404_for_unknown_session() {
        use axum::extract::{Path, State};
        use axum::http::StatusCode;

        let store = crate::sessions::SessionStore::new(
            crate::LlmDesignerProvider::from_env(),
            crate::AutoVisionProvider::disabled(),
            false,
        );
        let resp = super::session_events(State(store), Path("nonexistent-session".to_string())).await;
        assert_eq!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "GET /events for a missing session (e.g. after daemon restart) must return 404"
        );
    }
}

