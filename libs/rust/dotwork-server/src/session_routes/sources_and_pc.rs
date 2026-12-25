use super::*;

/// M27 (`P0-5`): Single verified HTTP transport principal authority for legacy `/sources`, `/pc`,
/// `/synthesize`, and `/draft` write endpoints. Enforces read-only `Viewer` denial (`403 Forbidden`)
/// matching `/channel` `ChannelPolicy` and never trusts caller-supplied JSON `author`/`origin`.
fn require_write_principal(
    headers: &HeaderMap,
    proxy_ext: Option<&collab_guard::ProxyPrincipal>,
) -> Result<String, Response> {
    crate::channel_routes::require_http_write_principal(headers, proxy_ext, "human:designer")
        .map_err(|(status, msg)| err_json(status, msg))
}

fn require_privileged_write_principal(
    headers: &HeaderMap,
    proxy_ext: Option<&collab_guard::ProxyPrincipal>,
) -> Result<String, Response> {
    crate::channel_routes::require_http_privileged_write_principal(
        headers,
        proxy_ext,
        "human:designer",
    )
    .map_err(|(status, msg)| err_json(status, msg))
}

fn require_write_principal_json(
    headers: &HeaderMap,
    proxy_ext: Option<&collab_guard::ProxyPrincipal>,
) -> Result<String, (StatusCode, Json<Value>)> {
    crate::channel_routes::require_http_write_principal(headers, proxy_ext, "human:designer")
        .map_err(|(status, msg)| (status, Json(json!({ "error": msg }))))
}

/// M28 (`P0-05`): Derive a transport-verified room [`crate::reconciler::Actor`] for HTTP room
/// mutations (`create`, `post`, `claim`, `resolve`), rejecting invalid proxy headers (`401`) and
/// read-only Viewers (`403`) so distinct HTTP collaborators never collapse into `human:designer`.
fn require_write_room_actor(
    headers: &HeaderMap,
) -> Result<crate::reconciler::Actor, (StatusCode, Json<Value>)> {
    let (principal, verified_proxy) = crate::channel_routes::resolve_http_principal(headers, None)
        .map_err(|(status, msg)| (status, Json(json!({ "ok": false, "error": msg }))))?;
    if principal.policy == crate::channel::ChannelPolicy::Viewer {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "ok": false,
                "error": "Forbidden: Viewer role is read-only and cannot mutate room threads."
            })),
        ));
    }
    if let Some(proxy) = verified_proxy {
        let kind = match proxy.kind {
            collab_guard::PrincipalKind::Human => crate::observe::ParticipantKind::Human,
            collab_guard::PrincipalKind::PersonalAgent
            | collab_guard::PrincipalKind::ServiceAgent => crate::observe::ParticipantKind::Agent,
        };
        let label = if !proxy.label.trim().is_empty() {
            proxy.label.trim().to_string()
        } else {
            principal.id.clone()
        };
        Ok(crate::reconciler::Actor::new(principal.id, kind, label))
    } else {
        Ok(crate::room::CallContext::local_human().actor)
    }
}

pub(super) async fn list_sources(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.list_sources(&id) {
        Ok(listing) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "sources": listing.sources,
            "styleSuggestions": listing.suggestions,
        })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn ingest_sources(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let author = match require_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let replace = val
        .get("replace")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let arr = match val.get("attachments").and_then(Value::as_array) {
        Some(a) if !a.is_empty() || replace => a,
        _ => return err_json(StatusCode::BAD_REQUEST, "Missing non-empty \"attachments\" array."),
    };
    let mut inputs = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let filename = item
            .get("filename")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                item.get("path")
                    .and_then(Value::as_str)
                    .and_then(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()))
                    .map(str::to_string)
            })
            .unwrap_or_else(|| format!("attachment-{}.bin", idx + 1));
        let bytes = if let Some(b64) = item.get("dataBase64").and_then(Value::as_str) {
            let clean = b64.split(',').next_back().unwrap_or(b64);
            match B64.decode(clean) {
                Ok(b) => Some(b),
                Err(e) => {
                    return err_json(
                        StatusCode::BAD_REQUEST,
                        format!("Invalid base64 in attachments[{idx}]: {e}"),
                    );
                }
            }
        } else {
            None
        };
        let disk_path = item
            .get("path")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let media_type = item
            .get("mediaType")
            .and_then(Value::as_str)
            .map(str::to_string);
        let role = item
            .get("role")
            .and_then(|r| serde_json::from_value::<SourceRole>(r.clone()).ok());
        let note = item.get("note").and_then(Value::as_str).map(str::to_string);
        inputs.push(AttachmentInput {
            filename,
            bytes,
            disk_path,
            media_type,
            role,
            note,
        });
    }
    let sid = id.clone();
    let res = tokio::task::spawn_blocking(move || {
        store.ingest_attachments_with_replace(&sid, inputs, &author, replace)
    })
    .await;
    match res {
        Ok(Ok((added, suggestions, snapshot))) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "added": added,
            "styleSuggestions": suggestions,
            "snapshot": snapshot,
        })),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn set_source_role(
    State(store): State<Arc<SessionStore>>,
    Path((id, source_id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_write_principal(&headers, None) {
        return resp;
    }
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(role) = val
        .get("role")
        .and_then(|r| serde_json::from_value::<SourceRole>(r.clone()).ok())
    else {
        return err_json(StatusCode::BAD_REQUEST, "Missing or invalid \"role\" field.");
    };
    match store.set_source_role(&id, &source_id, role) {
        Ok(snapshot) => ok_json(json!({ "ok": true, "sessionId": id, "snapshot": snapshot })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn get_source_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    match store.get_source_file(&id, &path) {
        Ok(Some(bytes)) => {
            let content_type = crate::ingest::infer_media_type(&path, None);
            let mut resp = (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, content_type.as_str()),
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
        Ok(None) => err_json(StatusCode::NOT_FOUND, format!("Source file \"{path}\" not found.")),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn synthesize_style(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(style_id) = val.get("styleId").and_then(Value::as_str).map(str::to_string) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"styleId\" field.");
    };
    let author = match require_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let art_direction = val
        .get("artDirection")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    match store
        .synthesize_style_with_options(&id, &style_id, &author, art_direction)
        .await
    {
        Ok((synth, snapshot)) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "styleId": synth.style_id,
            "engine": synth.engine,
            "renderModuleId": synth.render_module_id,
            "summary": synth.summary,
            "quickReplies": synth.quick_replies,
            "pcEntries": synth.pc_entries,
            "snapshot": snapshot,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct ListPcFilesQuery {
    pub(super) include_files: Option<String>,
}

pub(super) async fn list_pc_files(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(q): Query<ListPcFilesQuery>,
) -> Response {
    let omit_files = matches!(
        q.include_files.as_deref(),
        Some("0" | "false" | "False" | "FALSE")
    );
    match store.list_pc_files(&id) {
        Ok((entries, files)) => {
            let index = store.project_pc_index(&id).unwrap_or_else(|_| json!({}));
            ok_json(json!({
                "ok": true,
                "sessionId": id,
                "entries": entries,
                "files": if omit_files { json!({}) } else { json!(files) },
                "index": index,
            }))
        }
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PcOutlineQuery {
    pub(super) entry: Option<String>,
    pub(super) focus: Option<String>,
    pub(super) max_depth: Option<usize>,
    pub(super) include_styles: Option<bool>,
    pub(super) include_args: Option<bool>,
}

pub(super) async fn get_pc_outline(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(q): Query<PcOutlineQuery>,
) -> Response {
    let mut opts = paperclip::OutlineOptions {
        focus: q.focus,
        ..Default::default()
    };
    if let Some(d) = q.max_depth {
        opts.max_depth = d;
    }
    if let Some(s) = q.include_styles {
        opts.include_styles = s;
    }
    if let Some(a) = q.include_args {
        opts.include_args = a;
    }
    match store.pc_outline(&id, q.entry.as_deref(), &opts) {
        Ok(outline) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "outline": outline,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(super) struct PcInterfaceQuery {
    pub(super) entry: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct PcCompileQuery {
    pub(super) entry: Option<String>,
    pub(super) target: Option<String>,
    pub(super) package: Option<String>,
}

pub(super) async fn get_pc_compile(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(q): Query<PcCompileQuery>,
) -> Response {
    let target = q.target.as_deref().unwrap_or("react");
    match store.compile_pc_target(&id, q.entry.as_deref(), target, q.package.as_deref()) {
        Ok(result) => ok_json(result),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn get_pc_interface(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(q): Query<PcInterfaceQuery>,
) -> Response {
    let store_bg = store.clone();
    let id_bg = id.clone();
    let entry_bg = q.entry.clone();
    let res = tokio::task::spawn_blocking(move || store_bg.pc_interface(&id_bg, entry_bg.as_deref()))
        .await;
    match res {
        Ok(Ok(interface)) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "interface": interface,
        })),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn eval_pc_node(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(target) = val
        .get("target")
        .or_else(|| val.get("nodeId"))
        .or_else(|| val.get("component"))
        .and_then(Value::as_str)
    else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"target\" (component name or AST sourceId).");
    };
    let entry = val
        .get("entry")
        .or_else(|| val.get("file"))
        .and_then(Value::as_str);
    let active_variants: Vec<String> = val
        .get("activeVariants")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let instance_args = val
        .get("instanceArgs")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    match store.pc_eval_node(&id, entry, target, &active_variants, &instance_args) {
        Ok(evaluated) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "evaluated": evaluated,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PcInspectQuery {
    pub(super) entry: Option<String>,
    pub(super) virt_id: String,
    pub(super) variants: Option<String>,
    pub(super) appearance: Option<String>,
    pub(super) text_scale: Option<String>,
    pub(super) contrast: Option<String>,
    pub(super) reduced_motion: Option<bool>,
    pub(super) reduced_transparency: Option<bool>,
    pub(super) layout_direction: Option<String>,
    pub(super) device_class: Option<String>,
    pub(super) viewport_width: Option<f64>,
    pub(super) viewport_height: Option<f64>,
    pub(super) theme_seed: Option<String>,
}

pub(super) async fn inspect_pc_node(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(q): Query<PcInspectQuery>,
) -> Response {
    let active_variants: Vec<String> = q
        .variants
        .as_deref()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let env = paperclip::EnvironmentContext {
        appearance: match q.appearance.as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some("dark") => paperclip::Appearance::Dark,
            _ => paperclip::Appearance::Light,
        },
        text_scale: q
            .text_scale
            .as_deref()
            .map(paperclip::TextScale::parse_loose)
            .unwrap_or_default(),
        contrast: match q.contrast.as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some("increased" | "high") => paperclip::ContrastLevel::Increased,
            _ => paperclip::ContrastLevel::Standard,
        },
        reduced_motion: q.reduced_motion.unwrap_or(false),
        reduced_transparency: q.reduced_transparency.unwrap_or(false),
        layout_direction: match q
            .layout_direction
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("rtl") => paperclip::LayoutDir::Rtl,
            _ => paperclip::LayoutDir::Ltr,
        },
        device_class: q.device_class.clone(),
        viewport_size: match (q.viewport_width, q.viewport_height) {
            (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some((w, h)),
            _ => None,
        },
        theme_seed: q.theme_seed.clone(),
    };
    match store.pc_inspect_node_with_env(&id, q.entry.as_deref(), &q.virt_id, &active_variants, env)
    {
        Ok(inspected) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "inspected": inspected,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PcInspectStyleQuery {
    pub(super) entry: Option<String>,
    pub(super) file: String,
    pub(super) name: String,
    pub(super) variants: Option<String>,
}

pub(super) async fn inspect_pc_style_mixin(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(q): Query<PcInspectStyleQuery>,
) -> Response {
    let active_variants: Vec<String> = q
        .variants
        .as_deref()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    match store.pc_inspect_style_mixin(&id, q.entry.as_deref(), &q.file, &q.name, &active_variants)
    {
        Ok((rev, target, reuse_count, inspected)) => {
            let mut val = serde_json::to_value(&inspected).unwrap_or_else(|_| json!({}));
            if let Some(obj) = val.as_object_mut() {
                obj.insert("revision".to_string(), json!(rev));
                obj.insert("target".to_string(), json!(target));
                obj.insert("reuseCount".to_string(), json!(reuse_count));
            }
            ok_json(json!({
                "ok": true,
                "sessionId": id,
                "inspected": val,
            }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn override_pc_slot(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(instance_id) = val.get("instanceId").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"instanceId\".");
    };
    let Some(slot_name) = val.get("slotName").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"slotName\".");
    };
    let entry = val
        .get("entry")
        .or_else(|| val.get("path"))
        .and_then(Value::as_str);
    let author = match require_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match store.pc_override_slot_with_fallback(&id, entry, instance_id, slot_name, &author) {
        Ok((rev, outcome, id_remap)) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "rev": rev,
            "snapshot": outcome.snapshot,
            "idRemap": id_remap,
            "diagnostics": outcome.diagnostics,
            "hotReloaded": outcome.hot_reloaded,
            "htmlPatches": outcome.html_patches,
            "htmlPatchesByCanvas": outcome.html_patches_by_canvas,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn create_canvas_pc(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(target) = val.get("target").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"target\" field.");
    };
    let name = val.get("name").and_then(Value::as_str);
    let author = match require_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match store.create_canvas_pc(&id, target, name, &author) {
        Ok((path, outcome)) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "path": path,
            "hotReloaded": outcome.hot_reloaded,
            "diagnostics": outcome.diagnostics,
            "htmlOutput": outcome.html_output,
            "htmlPatches": outcome.html_patches,
            "htmlPatchesByCanvas": outcome.html_patches_by_canvas,
            "nodes": outcome.nodes,
            "snapshot": outcome.snapshot,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn read_pc_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    match store.read_pc_file(&id, &path) {
        Ok(Some(content)) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "path": path,
            "content": content,
        })),
        Ok(None) => err_json(StatusCode::NOT_FOUND, format!("Paperclip file \"{path}\" not found.")),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn write_pc_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(content) = val.get("content").and_then(Value::as_str).map(str::to_string) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"content\" field.");
    };
    let author = match require_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match store.write_pc_file(&id, &path, &content, &author) {
        Ok(outcome) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "path": path,
            "hotReloaded": outcome.hot_reloaded,
            "diagnostics": outcome.diagnostics,
            "htmlOutput": outcome.html_output,
            "htmlPatches": outcome.html_patches,
            "htmlPatchesByCanvas": outcome.html_patches_by_canvas,
            "nodes": outcome.nodes,
            "refactorSuggestions": outcome.refactor_suggestions,
            "snapshot": outcome.snapshot,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn compile_pc_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    let store_bg = store.clone();
    let id_bg = id.clone();
    let path_bg = path.clone();
    let res = tokio::task::spawn_blocking(move || store_bg.compile_pc_engine_arc(&id_bg, &path_bg)).await;
    match res {
        Ok(Ok(compiled)) => {
            #[derive(serde::Serialize)]
            #[serde(rename_all = "camelCase")]
            struct CompilePcResponse<'a> {
                ok: bool,
                session_id: &'a str,
                path: &'a str,
                compiled: &'a Value,
            }
            let body = CompilePcResponse {
                ok: true,
                session_id: &id,
                path: &path,
                compiled: compiled.as_ref(),
            };
            match serde_json::to_vec(&body) {
                Ok(bytes) => (
                    StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/json")],
                    bytes,
                )
                    .into_response(),
                Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            }
        }
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct SurfaceQuery {
    #[serde(default)]
    pub(super) mode: Option<String>,
    #[serde(default)]
    pub(super) parent_origin: Option<String>,
    #[serde(default)]
    pub(super) token: Option<String>,
}

pub(super) async fn serve_surface_runtime_js() -> Response {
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

pub(super) const LIVE_BAR_JS: &str = include_str!("../../assets/live-bar.js");

pub(super) async fn serve_live_bar_js() -> Response {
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

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftRefQuery {
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) path: Option<String>,
}

fn parse_optional_draft_ref(raw: Option<&str>) -> Result<Option<&str>, String> {
    match raw {
        None => Ok(None),
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Err("`refName` must not be blank or whitespace.".to_string())
            } else {
                Ok(Some(trimmed))
            }
        }
    }
}

pub(super) async fn get_live_draft_manifest(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftRefQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ref_name = parse_optional_draft_ref(query.ref_name.as_deref())
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))?;
    store
        .live_draft_manifest(&id, ref_name)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftManifestStreamQuery {
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) since: Option<String>,
}

pub(super) async fn get_live_draft_manifest_stream(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftManifestStreamQuery>,
    headers: HeaderMap,
) -> Response {
    let ref_name = match parse_optional_draft_ref(query.ref_name.as_deref()) {
        Ok(r) => r.map(str::to_string),
        Err(e) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e })))
                .into_response();
        }
    };
    let since = query
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let session_incarnation = store.session_incarnation(&id);
    let view = crate::live_views::draft_manifest_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::DraftManifestQuery {
            session_id: id,
            ref_name,
            session_incarnation,
        },
        since,
        &headers,
    )
    .await
}

pub(super) async fn get_live_draft_source_map(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftRefQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ref_name = parse_optional_draft_ref(query.ref_name.as_deref())
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))?;
    store
        .live_draft_source_map(&id, ref_name)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftCompilePcRequest {
    pub(super) pc_path: String,
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) css_import_path: Option<String>,
    #[serde(default = "default_true")]
    pub(super) emit_dev_provenance: bool,
    #[serde(default)]
    pub(super) token_prefix: Option<String>,
}

pub(super) fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftCompilePcQuery {
    #[serde(default, alias = "strictRef")]
    pub(super) strict_ref: Option<String>,
}

pub(super) async fn post_live_draft_compile_pc(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftCompilePcQuery>,
    Json(body): Json<LiveDraftCompilePcRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ref_name = parse_optional_draft_ref(body.ref_name.as_deref())
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))?;
    let strict_ref = matches!(
        query.strict_ref.as_deref().map(str::trim),
        Some("1" | "true" | "TRUE" | "yes")
    );
    store
        .live_draft_compile_pc_with_options(
            &id,
            &body.pc_path,
            ref_name,
            body.css_import_path.as_deref(),
            body.emit_dev_provenance,
            body.token_prefix.as_deref(),
            strict_ref,
        )
        .map(Json)
        .map_err(|e| match e {
            crate::sessions::DraftCompileError::RefNotFound { ref_name } => (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "ok": false,
                    "code": "RefNotFound",
                    "refName": ref_name,
                    "error": format!("Draft ref `{ref_name}` not found."),
                })),
            ),
            crate::sessions::DraftCompileError::Other(msg) => {
                (StatusCode::BAD_REQUEST, Json(json!({ "error": msg })))
            }
        })
}

pub(super) async fn get_live_draft_file(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftRefQuery>,
) -> Response {
    let ref_name = match parse_optional_draft_ref(query.ref_name.as_deref()) {
        Ok(r) => r,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
        }
    };
    let Some(path) = query.path.as_deref().filter(|p| !p.trim().is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing `path` query parameter." })),
        )
            .into_response();
    };
    match store.live_draft_read_file_with_revision(&id, path, ref_name) {
        Ok(Some((bytes, media_type, sha256, resolved_ref, effective_tree_sha))) => {
            let mut resp = Response::new(axum::body::Body::from(bytes));
            *resp.status_mut() = StatusCode::OK;
            if let Ok(val) = HeaderValue::from_str(&media_type) {
                resp.headers_mut().insert(header::CONTENT_TYPE, val);
            }
            if let Ok(val) = HeaderValue::from_str(&sha256) {
                resp.headers_mut()
                    .insert(header::HeaderName::from_static("x-dotwork-sha256"), val);
            }
            if let Ok(val) = HeaderValue::from_str(&resolved_ref) {
                resp.headers_mut()
                    .insert(header::HeaderName::from_static("x-dotwork-ref"), val);
            }
            if let Ok(val) = HeaderValue::from_str(&effective_tree_sha) {
                resp.headers_mut().insert(
                    header::HeaderName::from_static("x-dotwork-tree-sha256"),
                    val,
                );
            }
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store"),
            );
            resp
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("File `{path}` not found in draft tree.") })),
        )
            .into_response(),
        Err(e) if e.starts_with("Corrupt/missing blob bytes") => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e })),
        )
            .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftStageWrite {
    pub(super) path: String,
    pub(super) content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftStageRequest {
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) writes: Vec<LiveDraftStageWrite>,
    #[serde(default)]
    pub(super) deletes: Vec<String>,
    #[serde(default)]
    pub(super) author: Option<String>,
    #[serde(default)]
    pub(super) label: Option<String>,
    #[serde(default)]
    pub(super) requested_scope: Option<crate::history_engine::RequestedScope>,
}

fn validate_optional_ref_name(
    raw: Option<&str>,
) -> Result<Option<&str>, (StatusCode, Json<Value>)> {
    match raw {
        None => Ok(None),
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Err((
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "`refName` must not be empty or whitespace." })),
                ))
            } else {
                Ok(Some(trimmed))
            }
        }
    }
}

pub(super) async fn post_live_draft_stage(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<LiveDraftStageRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let author = require_write_principal_json(&headers, None)?;
    let ref_name = validate_optional_ref_name(body.ref_name.as_deref())?;
    let writes: Vec<(String, String)> = body
        .writes
        .into_iter()
        .map(|w| (w.path, w.content))
        .collect();
    let _ = &body.author;
    store
        .live_draft_stage_files(
            &id,
            ref_name,
            writes,
            body.deletes,
            &author,
            body.label.as_deref().unwrap_or("Live draft edit"),
            body.requested_scope.as_ref(),
        )
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftSyncDiskRequest {
    pub(super) pc_path: String,
}

pub(super) async fn post_live_draft_sync_disk(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<LiveDraftSyncDiskRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let _ = require_write_principal_json(&headers, None)?;
    store
        .live_draft_sync_disk_pc(&id, &body.pc_path)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftPrepareRequest {
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) strategy: Option<crate::sessions::LiveDraftStrategyInput>,
    #[serde(default)]
    pub(super) requested_scope: Option<crate::history_engine::RequestedScope>,
}

pub(super) async fn post_live_draft_prepare(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<LiveDraftPrepareRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ref_name = validate_optional_ref_name(body.ref_name.as_deref())?;
    store
        .live_draft_prepare(
            &id,
            ref_name,
            body.strategy.as_ref(),
            body.requested_scope.as_ref(),
        )
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftSaveRequest {
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) strategy: Option<crate::sessions::LiveDraftStrategyInput>,
    #[serde(default)]
    pub(super) allow_warnings: bool,
    #[serde(default)]
    pub(super) allow_disk_overwrite: bool,
    #[serde(default = "default_true")]
    pub(super) regenerate_compiled: bool,
    #[serde(default)]
    pub(super) expected_beat_id: Option<String>,
    #[serde(default)]
    pub(super) expected_tree_sha256: Option<String>,
    #[serde(default)]
    pub(super) expected_main_tree_sha256: Option<String>,
    #[serde(default)]
    pub(super) author: Option<String>,
    #[serde(default)]
    pub(super) label: Option<String>,
}

pub(super) async fn post_live_draft_save(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<LiveDraftSaveRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let author = require_write_principal_json(&headers, None)?;
    let ref_name = validate_optional_ref_name(body.ref_name.as_deref())?;
    let _ = &body.author;
    store
        .live_draft_save_with_full_guards(
            &id,
            ref_name,
            body.strategy.as_ref(),
            body.allow_warnings,
            body.allow_disk_overwrite,
            body.regenerate_compiled,
            body.expected_beat_id.as_deref(),
            body.expected_tree_sha256.as_deref(),
            body.expected_main_tree_sha256.as_deref(),
            &author,
            body.label.as_deref().unwrap_or("Save live design bar draft"),
        )
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftDiscardRequest {
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) expected_beat_id: Option<String>,
    #[serde(default, alias = "expectedDraftTreeSha256")]
    pub(super) expected_tree_sha256: Option<String>,
}

pub(super) async fn post_live_draft_discard(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<LiveDraftDiscardRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let _ = require_write_principal_json(&headers, None)?;
    let ref_name = validate_optional_ref_name(body.ref_name.as_deref())?;
    let expected_beat_id = match body.expected_beat_id.as_deref() {
        None => None,
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "`expectedBeatId` must not be empty." })),
                ));
            }
            Some(trimmed)
        }
    };
    let expected_tree_sha256 = match body.expected_tree_sha256.as_deref() {
        None => None,
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "`expectedTreeSha256` must not be empty." })),
                ));
            }
            Some(trimmed)
        }
    };
    store
        .live_draft_discard_checked(&id, ref_name, expected_beat_id, expected_tree_sha256)
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LiveDraftPinTurnRequest {
    pub(super) prompt: String,
    #[serde(default)]
    pub(super) target: crate::sessions::LivePinTarget,
    #[serde(default, alias = "ref")]
    pub(super) ref_name: Option<String>,
    #[serde(default)]
    pub(super) screenshot_base64: Option<String>,
    #[serde(default)]
    pub(super) author: Option<String>,
}

pub(super) async fn post_live_draft_pin_turn(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    proxy: Option<axum::Extension<collab_guard::ProxyPrincipal>>,
    headers: HeaderMap,
    Json(body): Json<LiveDraftPinTurnRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (_, verified_proxy) = crate::channel_routes::resolve_http_principal(
        &headers,
        proxy.as_ref().map(|axum::Extension(p)| p),
    )
    .map_err(|(status, msg)| (status, Json(json!({ "error": msg }))))?;
    let _ = require_write_principal_json(
        &headers,
        proxy.as_ref().map(|axum::Extension(p)| p),
    )?;
    // Derive author strictly from transport/proxy principal — never trust untrusted JSON body `author`.
    let transport_author = verified_proxy
        .as_ref()
        .and_then(|p| {
            let trimmed = p.label.trim();
            if !trimmed.is_empty() {
                Some(trimmed.to_string())
            } else if !p.principal_id.trim().is_empty() {
                Some(p.principal_id.trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| "Designer".to_string());
    let ref_name = validate_optional_ref_name(body.ref_name.as_deref())?;
    let _ = &body.author;
    store
        .live_draft_pin_turn(
            &id,
            &body.prompt,
            body.target,
            ref_name,
            body.screenshot_base64,
            Some(&transport_author),
        )
        .await
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

pub(super) async fn serve_session_surface(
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
pub(super) struct NativePreviewQuery {
    #[serde(default)]
    pub(super) component: Option<String>,
    #[serde(default)]
    pub(super) width: Option<u32>,
    #[serde(default)]
    pub(super) height: Option<u32>,
    #[serde(default)]
    pub(super) scale: Option<f64>,
    #[serde(default)]
    pub(super) color_scheme: Option<String>,
    #[serde(default, rename = "beatId")]
    pub(super) beat_id: Option<String>,
    #[serde(default, rename = "spliceElement")]
    pub(super) splice_element: Option<String>,
    #[serde(default, rename = "spliceFile")]
    pub(super) splice_file: Option<String>,
    #[serde(default)]
    pub(super) token: Option<String>,
    /// Optional SwiftUI preview runtime mode (`"auto"` | `"macos"` | `"ios-simulator"`).
    #[serde(default)]
    pub(super) mode: Option<String>,
}

pub(super) async fn serve_surface_stream(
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

pub(super) async fn serve_native_preview(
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

pub(super) async fn stream_pc_chunk(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(path) = val.get("path").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"path\" field.");
    };
    let mode = val
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("replace");
    let chunk = val.get("chunk").and_then(Value::as_str).unwrap_or("");
    let author = match require_write_principal(&headers, None) {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match store.stream_pc_chunk(&id, path, mode, chunk, &author) {
        Ok(result) => ok_json(result),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn validate_pc_workspace(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let check_code = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v.get("checkCode").and_then(Value::as_bool))
        .unwrap_or(true);
    match store.validate_pc_workspace(&id, check_code) {
        Ok(result) => ok_json(result),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn list_code_files(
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

pub(super) async fn read_code_file(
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

pub(super) async fn write_code_file(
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
pub(super) struct CodeBundleQuery {
    #[serde(default, rename = "beatId")]
    pub(super) beat_id: Option<String>,
    #[serde(default)]
    pub(super) h: Option<String>,
}

pub(super) async fn serve_code_esm(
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

pub(super) async fn list_session_engines(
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

pub(super) async fn read_engine_file(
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

pub(super) async fn write_engine_file(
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

pub(super) async fn serve_engine_esm(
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
pub(super) struct BriefQuery {
    #[serde(default)]
    pub(super) focus: Option<String>,
    #[serde(default)]
    pub(super) max_chars: Option<usize>,
    #[serde(default)]
    pub(super) include_preview: Option<bool>,
}

pub(super) async fn get_session_brief(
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

pub(super) fn resolve_standards_root(store: &SessionStore, session_id: Option<&str>) -> Option<PathBuf> {
    if let Some(sid) = session_id {
        if let Some(root) = store.session_workspace_root(sid) {
            return Some(root);
        }
    }
    store.allowed_roots().into_iter().next()
}

pub(super) fn read_standards_payload(root: &std::path::Path) -> Value {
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
pub(super) fn upsert_paperclip_lint_toml_section(existing: &str, new_section: &str) -> String {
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

pub(super) fn write_standards_for_root(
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

pub(super) async fn get_session_standards(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match resolve_standards_root(&store, Some(&id)) {
        Some(root) => ok_json(read_standards_payload(&root)),
        None => err_json(StatusCode::NOT_FOUND, format!("No workspace root for session `{id}`.")),
    }
}

pub(super) async fn update_session_standards(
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

pub(super) async fn get_workspace_standards(State(store): State<Arc<SessionStore>>) -> Response {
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

pub(super) async fn update_workspace_standards(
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

pub(super) async fn simulate_session_input(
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

pub(super) async fn paint_session_asset(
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FeedbackListQuery {
    #[serde(default)]
    pub(super) status: Option<String>,
    #[serde(default)]
    pub(super) limit: Option<usize>,
}

pub(super) async fn list_feedback(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<FeedbackListQuery>,
) -> Response {
    let status = query
        .status
        .as_deref()
        .and_then(crate::feedback::FeedbackStatus::parse_loose);
    let items = store.feedback().list(status, query.limit.unwrap_or(50));
    ok_json(json!({
        "ok": true,
        "summary": store.feedback().summary_json(),
        "items": items,
    }))
}

pub(super) async fn submit_feedback(
    State(store): State<Arc<SessionStore>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_write_principal(&headers, None) {
        return resp;
    }
    let input: crate::feedback::SubmitFeedbackInput = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    match store.submit_feedback(input).await {
        Ok(item) => ok_json(json!({
            "ok": true,
            "item": item,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn update_feedback_status(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_write_principal(&headers, None) {
        return resp;
    }
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(status) = val
        .get("status")
        .and_then(Value::as_str)
        .and_then(crate::feedback::FeedbackStatus::parse_loose)
    else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "Missing or invalid \"status\" (open | in_progress | resolved | dismissed).",
        );
    };
    let note = val
        .get("resolutionNote")
        .and_then(Value::as_str)
        .map(str::to_string);
    match store.feedback().update_status(&id, status, note) {
        Ok(item) => ok_json(json!({ "ok": true, "item": item })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn file_feedback_github(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = require_privileged_write_principal(&headers, None) {
        return resp;
    }
    let repo = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v.get("repo").and_then(Value::as_str).map(str::to_string));
    let fb = store.feedback().clone();
    let res = tokio::task::spawn_blocking(move || fb.file_github_issue(&id, repo.as_deref())).await;
    match res {
        Ok(Ok(item)) => ok_json(json!({ "ok": true, "item": item })),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn feedback_events(
    State(store): State<Arc<SessionStore>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = store.feedback().subscribe();
    let ready_payload = json!({
        "type": "ready",
        "summary": store.feedback().summary_json(),
    })
    .to_string();
    let ready = stream::once(async move { Ok(Event::default().data(ready_payload)) });
    let updates = stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).unwrap_or_default();
                    return Some((Ok(Event::default().event(ev.event_type).data(data)), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(ready.chain(updates)).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)]
pub(super) struct LiveRoomThreadsParams {
    #[serde(default)]
    pub(super) status: Option<String>,
    #[serde(default)]
    pub(super) since: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct LiveRoomMessagesParams {
    #[serde(default, alias = "threadId")]
    pub(super) thread_id: Option<String>,
    #[serde(default)]
    pub(super) since: Option<String>,
}

pub(super) fn parse_thread_status_opt(raw: Option<&str>) -> Option<crate::room::ThreadStatus> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("open") => Some(crate::room::ThreadStatus::Open),
        Some("resolved") => Some(crate::room::ThreadStatus::Resolved),
        _ => None,
    }
}

pub(super) async fn live_session_room_threads(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveRoomThreadsParams>,
    headers: HeaderMap,
) -> Response {
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let session_incarnation = store.session_incarnation(&id);
    let view = crate::live_views::room_threads_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::RoomThreadsQuery {
            session_id: id,
            status: parse_thread_status_opt(params.status.as_deref()),
            session_incarnation,
        },
        since,
        &headers,
    )
    .await
}

pub(super) async fn live_session_room_messages(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveRoomMessagesParams>,
    headers: HeaderMap,
) -> Response {
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let session_incarnation = store.session_incarnation(&id);
    let view = crate::live_views::room_messages_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::RoomMessagesQuery {
            session_id: id,
            thread_id: params.thread_id.filter(|s| !s.trim().is_empty()),
            session_incarnation,
        },
        since,
        &headers,
    )
    .await
}

pub(super) async fn list_room_threads(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveRoomThreadsParams>,
) -> impl IntoResponse {
    match store.list_room_threads(&id, parse_thread_status_opt(params.status.as_deref())) {
        Ok(threads) => (StatusCode::OK, Json(json!({ "ok": true, "threads": threads }))),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "ok": false, "error": e }))),
    }
}

pub(super) async fn create_room_thread(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let actor = match require_write_room_actor(&headers) {
        Ok(a) => a,
        Err(err) => return err,
    };
    let thread_id = body
        .get("id")
        .or_else(|| body.get("threadId"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let anchor = body
        .get("anchor")
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::from_value::<crate::room::ThreadAnchor>(v.clone()).ok());
    let text = body
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string);
    let message_id = body
        .get("messageId")
        .and_then(Value::as_str)
        .map(str::to_string);
    match store.create_room_thread(&id, thread_id, anchor, actor, text, message_id) {
        Ok((thread, message)) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "thread": thread, "message": message })),
        ),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))),
    }
}

pub(super) async fn list_room_messages(
    State(store): State<Arc<SessionStore>>,
    Path((id, thread_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let filter = if thread_id == "*" || thread_id == "all" {
        None
    } else {
        Some(thread_id.as_str())
    };
    match store.list_room_messages(&id, filter) {
        Ok(messages) => (StatusCode::OK, Json(json!({ "ok": true, "messages": messages }))),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "ok": false, "error": e }))),
    }
}

pub(super) async fn post_room_message(
    State(store): State<Arc<SessionStore>>,
    Path((id, thread_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let actor = match require_write_room_actor(&headers) {
        Ok(a) => a,
        Err(err) => return err,
    };
    let text = body
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "text is required" })),
        );
    }
    let message_id = body
        .get("id")
        .or_else(|| body.get("messageId"))
        .and_then(Value::as_str)
        .map(str::to_string);
    match store.post_room_message(
        &id,
        &thread_id,
        actor,
        text,
        message_id,
        None,
        Vec::new(),
        Vec::new(),
    ) {
        Ok(message) => (StatusCode::OK, Json(json!({ "ok": true, "message": message }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))),
    }
}

pub(super) async fn claim_room_thread(
    State(store): State<Arc<SessionStore>>,
    Path((id, thread_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let actor = match require_write_room_actor(&headers) {
        Ok(a) => a,
        Err(err) => return err,
    };
    let ttl_ms = body.get("ttlMs").and_then(Value::as_u64).unwrap_or(60_000);
    match store.claim_room_thread(&id, &thread_id, &actor, ttl_ms) {
        Ok(lease) => (StatusCode::OK, Json(json!({ "ok": true, "lease": lease }))),
        Err(e) => (StatusCode::CONFLICT, Json(json!({ "ok": false, "error": e }))),
    }
}

pub(super) async fn resolve_room_thread(
    State(store): State<Arc<SessionStore>>,
    Path((id, thread_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let actor = match require_write_room_actor(&headers) {
        Ok(a) => a,
        Err(err) => return err,
    };
    let status = parse_thread_status_opt(body.get("status").and_then(Value::as_str))
        .unwrap_or(crate::room::ThreadStatus::Resolved);
    let expected_version = body.get("expectedVersion").and_then(Value::as_u64);
    let lease_token = body.get("leaseToken").and_then(Value::as_u64);
    match store.resolve_room_thread(&id, &thread_id, &actor, status, expected_version, lease_token) {
        Ok(thread) => (StatusCode::OK, Json(json!({ "ok": true, "thread": thread }))),
        Err(e) => (StatusCode::CONFLICT, Json(json!({ "ok": false, "error": e }))),
    }
}

#[derive(Deserialize)]
pub(super) struct LiveConversationParams {
    #[serde(default)]
    pub(super) thread: Option<String>,
    #[serde(default)]
    pub(super) since: Option<String>,
}

pub(super) async fn live_session_conversation(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveConversationParams>,
    headers: HeaderMap,
) -> Response {
    let thread = params
        .thread
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("main")
        .to_string();
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let session_incarnation = store.session_incarnation(&id);
    let view = crate::live_views::conversation_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::ConversationQuery {
            session_id: id,
            thread,
            session_incarnation,
        },
        since,
        &headers,
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct LiveSinceParams {
    #[serde(default)]
    pub(super) since: Option<String>,
}

pub(super) async fn live_session_staging(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveSinceParams>,
    headers: HeaderMap,
) -> Response {
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let session_incarnation = store.session_incarnation(&id);
    let view = crate::live_views::staging_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::StagingQuery {
            session_id: id,
            session_incarnation,
        },
        since,
        &headers,
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct LivePcTreeParams {
    #[serde(default)]
    pub(super) entry: Option<String>,
    #[serde(default)]
    pub(super) since: Option<String>,
}

pub(super) async fn live_session_pc_tree(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LivePcTreeParams>,
    headers: HeaderMap,
) -> Response {
    let entry = params
        .entry
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let session_incarnation = store.session_incarnation(&id);
    let view = crate::live_views::pc_tree_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::PcTreeQuery {
            session_id: id,
            entry,
            session_incarnation,
        },
        since,
        &headers,
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct LiveFeedbackParams {
    #[serde(default)]
    pub(super) status: Option<String>,
    #[serde(default)]
    pub(super) limit: Option<usize>,
    #[serde(default)]
    pub(super) since: Option<String>,
}

pub(super) async fn live_feedback_queue(
    State(store): State<Arc<SessionStore>>,
    Query(params): Query<LiveFeedbackParams>,
    headers: HeaderMap,
) -> Response {
    let status = params
        .status
        .as_deref()
        .and_then(crate::feedback::FeedbackStatus::parse_loose);
    let limit = params.limit.unwrap_or(100);
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let view = crate::live_views::feedback_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::FeedbackQuery { status, limit },
        since,
        &headers,
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RuntimeErrorBody {
    #[serde(default)]
    pub(super) kind: String,
    pub(super) message: String,
    #[serde(default)]
    pub(super) source: Option<String>,
    #[serde(default)]
    pub(super) line: Option<u32>,
    #[serde(default)]
    pub(super) col: Option<u32>,
    #[serde(default)]
    pub(super) stack: Option<String>,
}

pub(super) async fn get_runtime_errors(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let errors = store.recent_runtime_errors(&id, 20);
    (StatusCode::OK, Json(json!({ "ok": true, "runtimeErrors": errors })))
}

pub(super) async fn post_runtime_error(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<RuntimeErrorBody>,
) -> impl IntoResponse {
    if let Err(err) = require_write_principal_json(&headers, None) {
        return err;
    }
    match store.record_runtime_error(
        &id,
        &body.kind,
        &body.message,
        body.source,
        body.line,
        body.col,
        body.stack,
    ) {
        Ok(entry) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "entry": entry,
                "count": store.recent_runtime_errors(&id, 20).len(),
            })),
        ),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))),
    }
}

pub(super) async fn delete_runtime_errors(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(err) = require_write_principal_json(&headers, None) {
        return err;
    }
    match store.clear_runtime_errors(&id) {
        Ok(cleared) => (StatusCode::OK, Json(json!({ "ok": true, "cleared": cleared }))),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))),
    }
}

pub(super) fn resolve_exploration_http_principal(
    store: &SessionStore,
    headers: &HeaderMap,
) -> Result<String, (StatusCode, Json<Value>)> {
    // M29 (`P0-03`): When proxy authentication is enabled, ownership and attribution MUST come
    // strictly from the cryptographically verified proxy principal — NEVER `x-dotwork-principal`.
    let (verified_principal, verified_proxy) =
        crate::channel_routes::resolve_http_principal(headers, None)
            .map_err(|(status, msg)| (status, Json(json!({ "error": msg }))))?;
    if verified_proxy.is_some() {
        return Ok(verified_principal.id);
    }
    let sec = store.security_config();
    if sec.bearer_token.is_some() {
        let auth_hdr = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        if let Err(err) = sec.verify_bearer(auth_hdr, None) {
            return Err((StatusCode::UNAUTHORIZED, Json(json!({ "error": err }))));
        }
        let Some(principal) = headers
            .get("x-dotwork-principal")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "Forbidden: x-dotwork-principal header required when auth is enabled." })),
            ));
        };
        return Ok(principal.to_string());
    }
    Ok(headers
        .get("x-dotwork-principal")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("local-owner")
        .to_string())
}

pub(super) fn map_exploration_http_err(err: String) -> (StatusCode, Json<Value>) {
    let status = if err.starts_with("Forbidden") || err.starts_with("Permission denied") {
        StatusCode::FORBIDDEN
    } else if err.starts_with("Stale promotion conflict") {
        StatusCode::CONFLICT
    } else if err.contains("not found") {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::BAD_REQUEST
    };
    (status, Json(json!({ "error": err })))
}

pub(super) async fn get_exploration_describe(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    if let Err(err) = resolve_exploration_http_principal(&store, &headers) {
        return err;
    }
    let profiles: Vec<String> = query
        .get("profiles")
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    match store.exploration_describe(&id, profiles) {
        Ok(val) => (StatusCode::OK, Json(val)),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) fn resolve_exploration_http_write_principal(
    store: &SessionStore,
    headers: &HeaderMap,
) -> Result<String, (StatusCode, Json<Value>)> {
    let (verified_principal, verified_proxy) =
        crate::channel_routes::resolve_http_principal(headers, None)
            .map_err(|(status, msg)| (status, Json(json!({ "error": msg }))))?;
    if verified_principal.policy == crate::channel::ChannelPolicy::Viewer {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "Forbidden: Viewer role is read-only and cannot mutate explorations."
            })),
        ));
    }
    if verified_proxy.is_some() {
        return Ok(verified_principal.id);
    }
    resolve_exploration_http_principal(store, headers)
}

pub(super) async fn post_exploration_start(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<crate::exploration::StartExplorationRequest>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_write_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    match store.exploration_start(&id, &principal, req) {
        Ok(ack) => (StatusCode::ACCEPTED, Json(serde_json::to_value(&ack).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn get_exploration_snapshot(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    let after_seq = query.get("afterSequence").and_then(|s| s.parse::<u64>().ok());
    match store.exploration_get(&id, &principal, &exp_id, after_seq) {
        Ok(snap) => (StatusCode::OK, Json(serde_json::to_value(&snap).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn post_exploration_cancel(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_write_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    let run_id = body.get("runId").and_then(Value::as_str);
    let slot = body.get("slot").and_then(Value::as_u64).map(|v| v as usize);
    match store.exploration_cancel(&id, &principal, &exp_id, run_id, slot) {
        Ok(cancelled) => (StatusCode::OK, Json(json!({ "ok": true, "cancelled": cancelled }))),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn post_exploration_retry(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_write_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    let Some(run_id) = body.get("runId").and_then(Value::as_str) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Missing runId." })));
    };
    let Some(slot) = body.get("slot").and_then(Value::as_u64).map(|v| v as usize) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Missing slot." })));
    };
    match store.exploration_retry(&id, &principal, &exp_id, run_id, slot) {
        Ok(ack) => (StatusCode::ACCEPTED, Json(serde_json::to_value(&ack).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn post_exploration_favorite(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_write_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    let Some(candidate_id) = body.get("candidateId").and_then(Value::as_str) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Missing candidateId." })));
    };
    let favorited = body.get("favorited").and_then(Value::as_bool).unwrap_or(true);
    match store.exploration_favorite(&id, &principal, &exp_id, candidate_id, favorited) {
        Ok(favorites) => (StatusCode::OK, Json(json!({ "ok": true, "favorites": favorites }))),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn post_exploration_promote(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(mut req): Json<crate::exploration::PromoteCandidateRequest>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_write_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    req.exploration_id = exp_id;
    match store.exploration_promote(&id, &principal, &principal, req) {
        Ok(receipt) => (StatusCode::OK, Json(serde_json::to_value(&receipt).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn get_exploration_taste(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(err) = resolve_exploration_http_principal(&store, &headers) {
        return err;
    }
    match store.exploration_get_taste(&id) {
        Ok(taste) => (StatusCode::OK, Json(serde_json::to_value(&taste).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn post_exploration_approve_taste(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(delta): Json<crate::exploration::TasteDelta>,
) -> impl IntoResponse {
    if let Err(err) = resolve_exploration_http_write_principal(&store, &headers) {
        return err;
    }
    match store.exploration_approve_taste(&id, &delta) {
        Ok(taste) => (StatusCode::OK, Json(serde_json::to_value(&taste).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

pub(super) async fn post_exploration_register_remote(
    State(store): State<Arc<SessionStore>>,
    Path(_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    if let Err(err) = resolve_exploration_http_write_principal(&store, &headers) {
        return err;
    }
    let Some(endpoint) = body.get("endpointUrl").and_then(Value::as_str) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Missing endpointUrl." })));
    };
    let bearer = body
        .get("bearerToken")
        .and_then(Value::as_str)
        .map(str::to_string);
    let ctx = store.exploration_describe_context(vec![]);
    match crate::exploration::RemoteCreativeEngine::connect(endpoint, bearer, &ctx).await {
        Ok(engine) => {
            let offer = crate::exploration::CreativeEngine::describe(&engine, &ctx);
            store.exploration().registry().register(Arc::new(engine));
            (StatusCode::OK, Json(json!({ "ok": true, "offer": offer })))
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))),
    }
}

pub(super) async fn get_exploration_artifact(
    State(store): State<Arc<SessionStore>>,
    Path((id, digest)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if let Err(err) = resolve_exploration_http_principal(&store, &headers) {
        return err.into_response();
    }
    match store.exploration_get_artifact(&id, &digest) {
        Ok((media_type, bytes)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, media_type),
                (
                    header::CACHE_CONTROL,
                    crate::projection::cache_control_for_artifact(false).to_string(),
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => map_exploration_http_err(e).into_response(),
    }
}

