use super::super::*;
use super::{require_privileged_write_principal, require_write_principal};

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(in crate::session_routes) struct SurfaceQuery {
    #[serde(default)]
    pub(in crate::session_routes) mode: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) parent_origin: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) token: Option<String>,
}

pub(in crate::session_routes) async fn serve_surface_runtime_js() -> Response {
    let mut resp = Response::new(axum::body::Body::from(
        crate::surface_html::SURFACE_RUNTIME_JS,
    ));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

pub(in crate::session_routes) const LIVE_BAR_JS: &str = include_str!("../../../assets/live-bar.js");

pub(in crate::session_routes) async fn serve_live_bar_js() -> Response {
    let mut resp = Response::new(axum::body::Body::from(LIVE_BAR_JS));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}

pub(in crate::session_routes) async fn serve_session_surface(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    Query(query): Query<SurfaceQuery>,
) -> Response {
    let opts = crate::surface_html::SurfaceRenderOptions {
        initial_mode: query.mode.as_deref(),
        parent_origin: query.parent_origin.as_deref(),
        bridge_token: query.token.as_deref(),
        ..Default::default()
    };
    let (status, html) = match store.render_session_surface_html(&id, &path, &opts) {
        Ok(doc) => (StatusCode::OK, doc),
        Err(e) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            crate::surface_html::render_surface_error_html(&path, &e),
        ),
    };
    let mut resp = Response::new(axum::body::Body::from(html));
    *resp.status_mut() = status;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "script-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'self' http://localhost:* http://127.0.0.1:* tauri://localhost",
        ),
    );
    resp
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(in crate::session_routes) struct NativePreviewQuery {
    #[serde(default)]
    pub(in crate::session_routes) component: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) width: Option<u32>,
    #[serde(default)]
    pub(in crate::session_routes) height: Option<u32>,
    #[serde(default)]
    pub(in crate::session_routes) scale: Option<f64>,
    #[serde(default)]
    pub(in crate::session_routes) color_scheme: Option<String>,
    #[serde(default, rename = "beatId")]
    pub(in crate::session_routes) beat_id: Option<String>,
    #[serde(default, rename = "spliceElement")]
    pub(in crate::session_routes) splice_element: Option<String>,
    #[serde(default, rename = "spliceFile")]
    pub(in crate::session_routes) splice_file: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) token: Option<String>,
    /// Optional SwiftUI preview runtime mode (`"auto"` | `"macos"` | `"ios-simulator"`).
    #[serde(default)]
    pub(in crate::session_routes) mode: Option<String>,
}

pub(in crate::session_routes) async fn serve_surface_stream(
    ws: Result<
        axum::extract::ws::WebSocketUpgrade,
        axum::extract::ws::rejection::WebSocketUpgradeRejection,
    >,
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    Query(query): Query<NativePreviewQuery>,
    headers: HeaderMap,
) -> Response {
    if ws.is_ok() {
        if let Err(resp) = verify_ws_handshake(&store, &headers, query.token.as_deref()) {
            return resp;
        }
    }
    let splice_el = query
        .splice_element
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let splice_file = query
        .splice_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&path);
    let compiled = match (
        query
            .beat_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        splice_el,
    ) {
        (Some(beat_id), Some(element_id)) => {
            store.history_compile_spliced_element(&id, beat_id, splice_file, element_id, Some(&path))
        }
        (Some(beat_id), None) => store.history_compile_beat(&id, beat_id, Some(&path)),
        (None, _) => store.compile_pc_engine(&id, &path),
    };
    let compiled = match compiled {
        Ok(c) => c,
        Err(e) => return err_json(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let target_id = compiled
        .get("targetId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut payload = compiled.get("payload").cloned().unwrap_or(Value::Null);
    if let (Some(obj), Some(mounted)) = (
        payload.as_object_mut(),
        compiled.get("mountedArtifacts").filter(|v| v.as_object().is_some_and(|m| !m.is_empty())),
    ) {
        obj.insert("mountedArtifacts".to_string(), mounted.clone());
    }
    let pc_path = store.resolve_pc_disk_path(&id, &path);
    let (width, height, scale) =
        crate::native_preview::clamp_dimensions(query.width, query.height, query.scale);
    let color_scheme =
        crate::native_preview::normalize_color_scheme(query.color_scheme.as_deref());
    let client_identity = match crate::channel_routes::verify_proxy_principal_strict(&headers) {
        crate::channel_routes::ProxyAuthResolution::Verified(p) => {
            crate::surface_runner::RunnerClientIdentity::from_proxy(p)
        }
        crate::channel_routes::ProxyAuthResolution::Standalone => Default::default(),
        crate::channel_routes::ProxyAuthResolution::Invalid(reason) => {
            return err_json(StatusCode::UNAUTHORIZED, reason);
        }
    };
    let launch = crate::surface_runner::SurfaceRunnerLaunch {
        session_id: id,
        target_id,
        compiled_payload: payload,
        pc_path,
        component: query.component,
        width,
        height,
        scale,
        color_scheme,
        client_identity,
    };
    crate::surface_runner::handle_surface_stream_request(ws.ok(), launch).await
}

pub(in crate::session_routes) async fn serve_native_preview(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    Query(query): Query<NativePreviewQuery>,
) -> Response {
    let splice_el = query
        .splice_element
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let splice_file = query
        .splice_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&path);
    let compiled = match (
        query
            .beat_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        splice_el,
    ) {
        (Some(beat_id), Some(element_id)) => {
            store.history_compile_spliced_element(&id, beat_id, splice_file, element_id, Some(&path))
        }
        (Some(beat_id), None) => store.history_compile_beat(&id, beat_id, Some(&path)),
        (None, _) => store.compile_pc_engine(&id, &path),
    };
    let compiled = match compiled {
        Ok(c) => c,
        Err(e) => return err_json(StatusCode::UNPROCESSABLE_ENTITY, e),
    };
    let target_id = compiled
        .get("targetId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut payload = compiled.get("payload").cloned().unwrap_or(Value::Null);
    if let (Some(obj), Some(mounted)) = (
        payload.as_object_mut(),
        compiled.get("mountedArtifacts").filter(|v| v.as_object().is_some_and(|m| !m.is_empty())),
    ) {
        obj.insert("mountedArtifacts".to_string(), mounted.clone());
    }
    let (width, height, scale) =
        crate::native_preview::clamp_dimensions(query.width, query.height, query.scale);
    let color_scheme =
        crate::native_preview::normalize_color_scheme(query.color_scheme.as_deref());

    let mut asset_files: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(blobs) = payload.get("assetBlobs").and_then(Value::as_object) {
        for (rel, sha_val) in blobs {
            if let Some(sha) = sha_val.as_str() {
                if let Ok(Some((bytes, _))) = store.history_blob(&id, sha) {
                    asset_files.push((rel.clone(), bytes));
                }
            }
        }
    }
    asset_files.sort_by(|a, b| a.0.cmp(&b.0));

    let req = crate::runners::NativeSnapshotRequest {
        target_id,
        payload,
        requested_component: query.component,
        width,
        height,
        scale,
        color_scheme,
        mode: query.mode,
        asset_files,
    };
    match crate::runners::render_native_snapshot(req).await {
        Ok(out) => ok_json(crate::runners::native_snapshot_response_json(&id, &path, out)),
        Err(crate::runners::NativeSnapshotError::UnsupportedTarget(msg)) => {
            err_json(StatusCode::BAD_REQUEST, msg)
        }
        Err(crate::runners::NativeSnapshotError::Preview(err)) => {
            let status = if err.unavailable {
                StatusCode::NOT_IMPLEMENTED
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            (
                status,
                Json(json!({
                    "ok": false,
                    "error": err.error,
                    "diagnostics": err.diagnostics,
                    "unavailable": err.unavailable,
                })),
            )
                .into_response()
        }
    }
}

pub(in crate::session_routes) async fn list_code_files(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match store.list_code_files(&id) {
        Ok(files) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "files": files,
        })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(in crate::session_routes) async fn read_code_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    match store.read_code_file(&id, &path) {
        Ok(Some(content)) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "path": path,
            "content": content,
        })),
        Ok(None) => err_json(StatusCode::NOT_FOUND, format!("Code file \"code/{path}\" not found.")),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(in crate::session_routes) async fn write_code_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let actor_id = match require_privileged_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(content) = val.get("content").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"content\" field.");
    };
    match store.write_code_file_as_actor(&id, &path, content, &actor_id) {
        Ok(res) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "result": res,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Debug, Deserialize, Default)]
pub(in crate::session_routes) struct CodeBundleQuery {
    #[serde(default, rename = "beatId")]
    pub(in crate::session_routes) beat_id: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) h: Option<String>,
}

pub(in crate::session_routes) async fn serve_code_esm(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    Query(query): Query<CodeBundleQuery>,
) -> Response {
    let beat_id = query
        .beat_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let is_immutable = beat_id.is_some()
        || query
            .h
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    match store.bundle_code_file_at_beat(
        &id,
        beat_id,
        &path,
        crate::code_bundler::BundleTarget::WebEsm,
    ) {
        Ok(out) if out.ok => {
            let mut resp = Response::new(axum::body::Body::from(out.js));
            *resp.status_mut() = StatusCode::OK;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/javascript; charset=utf-8"),
            );
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static(if is_immutable {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-store"
                }),
            );
            resp
        }
        Ok(out) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "ok": false,
                "error": "Failed to bundle code module",
                "bundler": out.bundler,
                "diagnostics": out.diagnostics,
            })),
        )
            .into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(in crate::session_routes) async fn list_session_engines(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match store.list_engine_files(&id) {
        Ok(data) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "engines": data,
        })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(in crate::session_routes) async fn read_engine_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    match store.read_engine_file(&id, &path) {
        Ok(Some(content)) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "path": path,
            "content": content,
        })),
        Ok(None) => err_json(StatusCode::NOT_FOUND, format!("Engine file \"engines/{path}\" not found.")),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(in crate::session_routes) async fn write_engine_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let actor_id = match require_privileged_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(content) = val.get("content").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"content\" field.");
    };
    match store.write_engine_file_as_actor(&id, &path, content, &actor_id) {
        Ok(res) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "result": res,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(in crate::session_routes) async fn serve_engine_esm(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    Query(query): Query<CodeBundleQuery>,
) -> Response {
    let beat_id = query
        .beat_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let is_immutable = beat_id.is_some()
        || query
            .h
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    match store.bundle_engine_file_at_beat(&id, beat_id, &path) {
        Ok(out) if out.ok => {
            let mut resp = Response::new(axum::body::Body::from(out.js));
            *resp.status_mut() = StatusCode::OK;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/javascript; charset=utf-8"),
            );
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static(if is_immutable {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-store"
                }),
            );
            resp
        }
        Ok(out) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "ok": false,
                "error": "Failed to bundle custom engine module",
                "bundler": out.bundler,
                "diagnostics": out.diagnostics,
            })),
        )
            .into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::session_routes) struct BriefQuery {
    #[serde(default)]
    pub(in crate::session_routes) focus: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) max_chars: Option<usize>,
    #[serde(default)]
    pub(in crate::session_routes) include_preview: Option<bool>,
}

pub(in crate::session_routes) async fn get_session_brief(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<BriefQuery>,
) -> Response {
    match store.brief_session(&id, query.focus.as_deref(), query.max_chars) {
        Ok((brief, preview_png)) => {
            let include_preview = query.include_preview.unwrap_or(false);
            let preview_b64 = if include_preview {
                preview_png.map(|bytes| B64.encode(bytes))
            } else {
                None
            };
            ok_json(json!({
                "ok": true,
                "brief": brief,
                "previewPngBase64": preview_b64,
            }))
        }
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(in crate::session_routes) fn resolve_standards_root(store: &SessionStore, session_id: Option<&str>) -> Option<PathBuf> {
    if let Some(sid) = session_id {
        if let Some(root) = store.session_workspace_root(sid) {
            return Some(root);
        }
    }
    store.allowed_roots().into_iter().next()
}

pub(in crate::session_routes) fn read_standards_payload(root: &std::path::Path) -> Value {
    let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut cfg = paperclip::DotworkProjectConfig::load(root);
    let inside = cfg.config_path.as_ref().is_some_and(|p| {
        let cp = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        cp.starts_with(&canon_root)
    });
    if !inside {
        cfg.config_path = None;
        cfg.paperclip.lint = Default::default();
    }
    let standards = paperclip::AiStandardsConfig::from_lint_config(&cfg.paperclip.lint);
    let toml_path = cfg.config_path.unwrap_or_else(|| canon_root.join("dotwork.toml"));
    json!({
        "ok": true,
        "standards": standards,
        "tomlSnippet": standards.to_toml_snippet(),
        "configPath": toml_path.display().to_string(),
        "exists": toml_path.is_file(),
    })
}

/// Format-preserving upsert of `[paperclip.lint]` and `[paperclip.lint.rules]` sections in `dotwork.toml`,
/// leaving all unrelated sections and comments intact.
pub(in crate::session_routes) fn upsert_paperclip_lint_toml_section(existing: &str, new_section: &str) -> String {
    let mut out_lines: Vec<&str> = Vec::new();
    let mut skipping = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        let no_comment = trimmed.split('#').next().unwrap_or(trimmed).trim();
        if no_comment.starts_with('[')
            && !no_comment.starts_with("[[")
            && no_comment.ends_with(']')
        {
            let header = no_comment.trim_start_matches('[').trim_end_matches(']').trim();
            if header == "paperclip.lint" || header == "paperclip.lint.rules" {
                skipping = true;
                continue;
            } else {
                skipping = false;
            }
        } else if no_comment.starts_with("[[") {
            skipping = false;
        }
        if !skipping {
            out_lines.push(line);
        }
    }
    while out_lines.last().is_some_and(|l| l.trim().is_empty()) {
        out_lines.pop();
    }
    let mut result = out_lines.join("\n");
    if !result.is_empty() {
        result.push_str("\n\n");
    }
    result.push_str(new_section.trim());
    result.push('\n');
    result
}

pub(in crate::session_routes) fn write_standards_for_root(
    store: &SessionStore,
    root: &std::path::Path,
    body: &Bytes,
) -> Response {
    let standards: paperclip::AiStandardsConfig = match serde_json::from_slice(body) {
        Ok(s) => s,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid AI Standards JSON: {e}")),
    };
    let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let existing_cfg = paperclip::DotworkProjectConfig::load(root);
    // Confine writes strictly inside `root` AND `store.allowed_roots`: never overwrite a walked
    // ancestor `dotwork.toml` outside the workspace root.
    let toml_path = match existing_cfg.config_path {
        Some(p) => {
            let canon_p = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if canon_p.starts_with(&canon_root) {
                p
            } else {
                root.join("dotwork.toml")
            }
        }
        None => root.join("dotwork.toml"),
    };
    if let Err(msg) = store.check_path_allowed(&toml_path) {
        return err_json(StatusCode::FORBIDDEN, msg);
    }
    let existing_text = match std::fs::read_to_string(&toml_path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            return err_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to read existing {}: {e}", toml_path.display()),
            );
        }
    };
    let snippet = standards.to_toml_snippet();
    let updated_text = upsert_paperclip_lint_toml_section(&existing_text, &snippet);
    if let Err(e) = crate::mutation::write_artifact_files_locked(&[(
        toml_path.clone(),
        updated_text.into_bytes(),
    )]) {
        return err_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to write {}: {e}", toml_path.display()),
        );
    }
    ok_json(read_standards_payload(root))
}

pub(in crate::session_routes) async fn get_session_standards(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match resolve_standards_root(&store, Some(&id)) {
        Some(root) => ok_json(read_standards_payload(&root)),
        None => err_json(StatusCode::NOT_FOUND, format!("No workspace root for session `{id}`.")),
    }
}

pub(in crate::session_routes) async fn update_session_standards(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_write_principal(&headers, None) {
        return resp;
    }
    match resolve_standards_root(&store, Some(&id)) {
        Some(root) => write_standards_for_root(&store, &root, &body),
        None => err_json(StatusCode::NOT_FOUND, format!("No workspace root for session `{id}`.")),
    }
}

pub(in crate::session_routes) async fn get_workspace_standards(State(store): State<Arc<SessionStore>>) -> Response {
    match resolve_standards_root(&store, None) {
        Some(root) => ok_json(read_standards_payload(&root)),
        None => ok_json(json!({
            "ok": true,
            "standards": paperclip::AiStandardsConfig::default(),
            "tomlSnippet": paperclip::AiStandardsConfig::default().to_toml_snippet(),
            "configPath": "dotwork.toml",
            "exists": false,
        })),
    }
}

pub(in crate::session_routes) async fn update_workspace_standards(
    State(store): State<Arc<SessionStore>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_write_principal(&headers, None) {
        return resp;
    }
    match resolve_standards_root(&store, None) {
        Some(root) => write_standards_for_root(&store, &root, &body),
        None => err_json(StatusCode::BAD_REQUEST, "No writable workspace root configured."),
    }
}

pub(in crate::session_routes) async fn simulate_session_input(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let steps_val = match val.get("steps").cloned() {
        Some(v) => v,
        None => return err_json(StatusCode::BAD_REQUEST, "Missing \"steps\" array."),
    };
    let steps: Vec<crate::observe::SimulatedInputStep> = match serde_json::from_value(steps_val) {
        Ok(s) => s,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid steps: {e}")),
    };
    let capture_after_each = val
        .get("captureAfterEach")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let preview_patch = val
        .get("previewPatch")
        .cloned()
        .and_then(|v| serde_json::from_value::<crate::designer::DesignerPatch>(v).ok());
    let plan = crate::observe::CapturePlan::SimulateInput {
        steps: steps.clone(),
        capture_after_each,
        preview_patch,
    };
    match store.capture_visual(&id, &plan).await {
        Ok(cap) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "source": cap.source,
            "stepCount": steps.len(),
            "frameCount": cap.frames.len(),
            "metrics": cap.metrics,
            "contactSheetPngBase64": cap.contact_sheet_png.map(|b| B64.encode(b)),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(in crate::session_routes) async fn paint_session_asset(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_write_principal(&headers, None) {
        return resp;
    }
    let req: crate::sessions::PaintAssetRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    match store.paint_asset(&id, req).await {
        Ok(result) => ok_json(json!({
            "ok": true,
            "result": result,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

