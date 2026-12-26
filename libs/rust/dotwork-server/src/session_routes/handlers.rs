use super::*;

pub(super) fn ok_json(val: Value) -> Response {
    (StatusCode::OK, Json(val)).into_response()
}

pub(super) fn err_json(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "ok": false, "error": msg.into() }))).into_response()
}

pub(super) async fn standalone_health(State(store): State<Arc<SessionStore>>) -> Response {
    let http_base = store.http_base();
    let mcp_url = http_base.as_ref().map(|b| format!("{b}/mcp"));
    let studio_url = http_base.as_ref().map(|b| format!("{b}/studio/"));
    let roots: Vec<String> = store
        .allowed_roots()
        .iter()
        .map(|r| r.display().to_string())
        .collect();
    ok_json(json!({
        "ok": true,
        "result": {
            "server": "dotwork-server",
            "version": env!("CARGO_PKG_VERSION"),
            "mode": store.server_mode(),
            "address": http_base,
            "mcpUrl": mcp_url,
            "studioUrl": studio_url,
            "roots": roots,
            "sessions": store.list_sessions().len(),
        }
    }))
}

pub(super) fn studio_asset_content_type(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") | Some("map") => "application/json; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        _ => "application/octet-stream",
    }
}

pub(super) async fn root_redirect(
    State(store): State<Arc<SessionStore>>,
    uri: axum::http::Uri,
) -> Response {
    if store.studio_ui_dir().is_some() {
        studio_redirect(uri).await
    } else {
        err_json(
            StatusCode::NOT_FOUND,
            "No route /. GET /api/dotwork/health lists them.",
        )
    }
}

pub(super) async fn studio_redirect(uri: axum::http::Uri) -> Response {
    let target = match uri.query() {
        Some(q) if !q.is_empty() => format!("/studio/?{q}"),
        _ => "/studio/".to_string(),
    };
    let mut resp = StatusCode::TEMPORARY_REDIRECT.into_response();
    if let Ok(loc) = HeaderValue::from_str(&target) {
        resp.headers_mut().insert(header::LOCATION, loc);
    }
    resp
}

pub(super) fn serve_studio_file(store: &SessionStore, rel: &str) -> Response {
    let Some(root) = store.studio_ui_dir() else {
        return err_json(
            StatusCode::NOT_FOUND,
            "Built Studio UI assets not found. Run `pnpm --filter @dotwork/desktop build:embed` (or `build`) or pass --studio DIR.",
        );
    };
    let root_canon = std::fs::canonicalize(&root).unwrap_or(root);
    let clean = rel.trim_start_matches('/');
    let rel_path = if clean.is_empty() {
        if root_canon.join("embed.html").is_file() {
            "embed.html"
        } else {
            "index.html"
        }
    } else {
        clean
    };
    if rel_path.contains("..") || rel_path.contains('\\') {
        return err_json(StatusCode::BAD_REQUEST, "Invalid asset path.");
    }
    let candidate = root_canon.join(rel_path);
    let target = match std::fs::canonicalize(&candidate) {
        Ok(p) if p.starts_with(&root_canon) && p.is_file() => p,
        _ => return err_json(StatusCode::NOT_FOUND, format!("Studio asset not found: {rel_path}")),
    };
    match std::fs::read(&target) {
        Ok(bytes) => {
            let mut resp = axum::body::Body::from(bytes).into_response();
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(studio_asset_content_type(&target)),
            );
            resp
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("read asset: {e}")),
    }
}

pub(super) async fn studio_index(State(store): State<Arc<SessionStore>>) -> Response {
    serve_studio_file(&store, "")
}

pub(super) async fn studio_asset(
    State(store): State<Arc<SessionStore>>,
    Path(path): Path<String>,
) -> Response {
    serve_studio_file(&store, &path)
}

pub(super) async fn capabilities(State(store): State<Arc<SessionStore>>) -> Response {
    ok_json(json!({ "ok": true, "capabilities": store.capabilities() }))
}

pub(super) async fn list_target_schemas() -> Response {
    let reg = dotwork_paperclip::dotwork_schema_registry();
    ok_json(json!({ "ok": true, "schemas": reg.list() }))
}

pub(super) async fn list_engines() -> Response {
    let reg = dotwork_paperclip::dotwork_engine_registry();
    ok_json(json!({ "ok": true, "engines": reg.capabilities_list() }))
}

pub(super) async fn list_sessions(State(store): State<Arc<SessionStore>>) -> Response {
    ok_json(json!({ "ok": true, "sessions": store.list_sessions() }))
}

pub(super) async fn open_session(
    State(store): State<Arc<SessionStore>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "p:local-owner")
    {
        return err_json(status, msg);
    }
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let decode_opt_b64 = |key: &str| -> Result<Option<Vec<u8>>, String> {
        let Some(raw) = val.get(key).and_then(Value::as_str) else {
            return Ok(None);
        };
        if raw.is_empty() {
            return Ok(None);
        }
        let clean = raw.split(',').next_back().unwrap_or(raw);
        B64.decode(clean).map(Some).map_err(|e| format!("invalid base64 in {key}: {e}"))
    };
    let dotwork_bytes = match decode_opt_b64("dotworkBase64") {
        Ok(b) => b,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    let dotproj_bytes = match decode_opt_b64("dotprojBase64") {
        Ok(b) => b,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    let input = OpenSessionInput {
        title: val.get("title").and_then(Value::as_str).map(str::to_string),
        engine: val.get("engine").and_then(Value::as_str).map(str::to_string),
        render_module_id: val
            .get("renderModuleId")
            .and_then(Value::as_str)
            .map(str::to_string),
        dotwork_bytes,
        filename: val.get("filename").and_then(Value::as_str).map(str::to_string),
        dotproj_bytes,
        source_path: val.get("sourcePath").and_then(Value::as_str).map(PathBuf::from),
        session_id: val.get("sessionId").and_then(Value::as_str).map(str::to_string),
    };
    let store_bg = store.clone();
    let res = tokio::task::spawn_blocking(move || store_bg.open_session(input)).await;
    match res {
        Ok(Ok((session_id, rev, snapshot))) => {
            let endpoint = store
                .session_endpoint_for(&session_id)
                .unwrap_or_else(|| format!("/api/dotwork/sessions/{session_id}"));
            let studio_url = store
                .studio_url_for(&session_id)
                .unwrap_or_else(|| format!("/studio/?session={session_id}&layout=slim"));
            ok_json(json!({
                "ok": true,
                "sessionId": session_id,
                "rev": rev,
                "endpoint": endpoint,
                "studioUrl": studio_url,
                "snapshot": snapshot,
            }))
        }
        Ok(Err(e)) => {
            let status = if e.contains("outside allowed workspace roots") {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::BAD_REQUEST
            };
            err_json(status, e)
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn get_snapshot(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.snapshot(&id) {
        Ok((rev, snapshot)) => ok_json(json!({ "ok": true, "sessionId": id, "rev": rev, "snapshot": snapshot })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

#[derive(Debug, Deserialize, Default)]
pub(super) struct AssetQuery {
    #[serde(default, rename = "beatId")]
    pub(super) beat_id: Option<String>,
}

pub(super) async fn get_session_asset(
    State(store): State<Arc<SessionStore>>,
    Path((id, key)): Path<(String, String)>,
    Query(query): Query<AssetQuery>,
) -> Response {
    let beat_id = query
        .beat_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let fetched = match beat_id {
        Some(bid) => store.history_asset_at_beat(&id, bid, &key),
        None => store.get_asset(&id, &key),
    };
    match fetched {
        Ok(Some(bytes)) => {
            let content_type = match paperclip::mime_for_path(&key) {
                "application/json" => "application/json; charset=utf-8",
                "text/css" => "text/css; charset=utf-8",
                other => other,
            };
            let cache_control = if beat_id.is_some() {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            let mut resp = (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::CACHE_CONTROL, cache_control),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                ],
                bytes,
            )
                .into_response();
            if content_type == "image/svg+xml" {
                resp.headers_mut().insert(
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static("default-src 'none'; sandbox"),
                );
            }
            resp
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, format!("Asset \"{key}\" not found.")),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn close_session(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    match store.close_session(&id) {
        Ok(()) => ok_json(json!({ "ok": true })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn dispatch_command(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let transport_actor_id = match crate::channel_routes::require_http_write_principal(
        &headers,
        None,
        "human:designer",
    ) {
        Ok(pid) => pid,
        Err((status, msg)) => return err_json(status, msg),
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(command) = val.get("command").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"command\" field.");
    };
    let params = val.get("params").cloned().unwrap_or_else(|| json!({}));
    let origin = val.get("origin").and_then(Value::as_str).unwrap_or("designer");
    let expected = match history_routes::parse_optional_expected_rev(&val) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };

    match store.dispatch_command_as_actor(
        &id,
        command,
        &params,
        origin,
        Some(&transport_actor_id),
        expected,
    ) {
        Ok((rev, snapshot)) => {
            if command == "lease.acquire" {
                let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(5_000);
                crate::channel_routes::schedule_volatile_expiry(
                    store.clone(),
                    id.clone(),
                    ttl_ms.clamp(1_000, 300_000),
                );
            }
            ok_json(json!({ "ok": true, "sessionId": id, "rev": rev, "snapshot": snapshot }))
        }
        Err(e) if e.starts_with("Revision conflict:") => err_json(StatusCode::CONFLICT, e),
        Err(e) => err_json(StatusCode::OK, e),
    }
}

pub(super) async fn import_dotwork(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().contains("application/json"));

    let (raw_bytes, filename, activate) = if is_json {
        let val: Value = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
        };
        let filename = val
            .get("filename")
            .and_then(Value::as_str)
            .map(str::to_string);
        let activate = val.get("activate").and_then(Value::as_bool).unwrap_or(true);
        let bytes = if let Some(b64) = val.get("dotworkBase64").and_then(Value::as_str) {
            let clean = b64.split(',').next_back().unwrap_or(b64);
            match B64.decode(clean) {
                Ok(b) => b,
                Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid dotworkBase64: {e}")),
            }
        } else if let Some(json_str) = val.get("dotworkJson").and_then(Value::as_str) {
            json_str.as_bytes().to_vec()
        } else {
            // Allow dropping a raw JSON .dotwork bundle directly as the POST body!
            body.to_vec()
        };
        (bytes, filename, activate)
    } else {
        let filename = headers
            .get("x-dotwork-filename")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        (body.to_vec(), filename, true)
    };

    let sid = id.clone();
    let res = tokio::task::spawn_blocking(move || {
        store.import_dotwork(&sid, &raw_bytes, filename.as_deref(), activate)
    })
    .await;
    match res {
        Ok(Ok((rev, snapshot))) => ok_json(json!({ "ok": true, "sessionId": id, "rev": rev, "snapshot": snapshot })),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn export_dotwork(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
    let design_id = val.get("designId").and_then(Value::as_str).map(str::to_string);
    let targets = val.get("targets").and_then(Value::as_array).map(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    });
    let res = tokio::task::spawn_blocking(move || store.export_dotwork(&id, design_id.as_deref(), targets)).await;
    match res {
        Ok(Ok(exp)) => ok_json(json!({
            "ok": true,
            "filename": exp.filename,
            "skinHash": exp.skin_hash,
            "bytes": exp.bytes.len(),
            "dotworkBase64": B64.encode(&exp.bytes),
        })),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn export_media(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let req: crate::media_export::ExportRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid ExportRequest JSON: {e}")),
    };
    match store.export_media(&id, req).await {
        Ok(art) => ok_json(json!({
            "ok": true,
            "filename": art.filename,
            "mimeType": art.mime_type,
            "format": art.format,
            "bytes": art.bytes.len(),
            "frameCount": art.frame_count,
            "width": art.width,
            "height": art.height,
            "loopMode": art.loop_mode,
            "dataBase64": B64.encode(&art.bytes),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn export_dotproj(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
    let preview_png = val
        .get("previewPngBase64")
        .and_then(Value::as_str)
        .map(|s| s.split(',').next_back().unwrap_or(s))
        .and_then(|s| B64.decode(s).ok());
    let res = tokio::task::spawn_blocking(move || store.export_dotproj(&id, preview_png)).await;
    match res {
        Ok(Ok(bytes)) => ok_json(json!({
            "ok": true,
            "bytes": bytes.len(),
            "dotprojBase64": B64.encode(&bytes),
        })),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn post_upsert_ui_slices(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let actor_id = match crate::channel_routes::require_http_write_principal(
        &headers,
        None,
        "agent:ui-slices",
    ) {
        Ok(pid) => pid,
        Err((status, msg)) => return err_json(status, msg),
    };
    let req: crate::UpsertUiSlicesRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return err_json(
                StatusCode::BAD_REQUEST,
                format!("Invalid UpsertUiSlicesRequest JSON: {e}"),
            )
        }
    };
    let actor = crate::Actor::new(actor_id, crate::ParticipantKind::Agent, "UI Slices");
    match store.upsert_ui_slices(&id, req, actor) {
        Ok(outcome) => ok_json(json!({
            "ok": true,
            "result": outcome,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_shotgun(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    let req: crate::ShotgunRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid ShotgunRequest JSON: {e}")),
    };
    match store.run_shotgun(&id, req).await {
        Ok(outcome) => ok_json(json!({
            "ok": true,
            "shotgun": outcome,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_shotgun_cancel(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    let val: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
        }
    };
    let run_id = val.get("runId").and_then(Value::as_str);
    let worker_id = val.get("workerId").and_then(Value::as_str);
    match store.cancel_shotgun(&id, run_id, worker_id) {
        Ok(out) => ok_json(out),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn designer_turn(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(prompt) = val.get("prompt").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"prompt\" field.");
    };
    let frames: Vec<String> = val
        .get("framesBase64")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let mode = val.get("mode").and_then(Value::as_str);
    let style_id = val.get("styleId").and_then(Value::as_str);
    let thread_id = val
        .get("threadId")
        .or_else(|| val.get("pinId"))
        .and_then(Value::as_str);
    let run_settings: Option<crate::ChatRunSettings> = val
        .get("runSettings")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value(v.clone()).ok());

    match store
        .designer_turn_with_run_settings(
            &id,
            prompt.to_string(),
            frames,
            mode,
            style_id,
            thread_id,
            run_settings,
        )
        .await
    {
        Ok((out, snapshot)) => ok_json(json!({
            "ok": true,
            "provider": out.provider,
            "model": out.model,
            "reply": out.reply,
            "patch": out.patch,
            "resynthesized": out.resynthesized,
            "styleId": out.style_id,
            "engine": out.engine,
            "renderModuleId": out.render_module_id,
            "checkpointId": out.checkpoint_id,
            "quickReplies": out.quick_replies,
            "agentSteps": out.agent_steps,
            "snapshot": snapshot,
        })),
        Err(e) => err_json(StatusCode::OK, e),
    }
}

pub(super) async fn designer_steer(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(text) = val
        .get("text")
        .or_else(|| val.get("prompt"))
        .and_then(Value::as_str)
    else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"text\" field.");
    };
    let thread_id = val.get("threadId").and_then(Value::as_str);
    match store.steer_designer_turn(&id, text.to_string(), thread_id) {
        Ok(out) => ok_json(out),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn designer_cancel(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    match store.cancel_designer_turn(&id) {
        Ok(out) => ok_json(out),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

