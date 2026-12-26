use super::super::*;
use super::require_write_principal;

pub(in crate::session_routes) async fn list_sources(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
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

pub(in crate::session_routes) async fn ingest_sources(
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

pub(in crate::session_routes) async fn set_source_role(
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

pub(in crate::session_routes) async fn get_source_file(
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

pub(in crate::session_routes) async fn synthesize_style(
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
pub(in crate::session_routes) struct ListPcFilesQuery {
    pub(in crate::session_routes) include_files: Option<String>,
}

pub(in crate::session_routes) async fn list_pc_files(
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
pub(in crate::session_routes) struct PcOutlineQuery {
    pub(in crate::session_routes) entry: Option<String>,
    pub(in crate::session_routes) focus: Option<String>,
    pub(in crate::session_routes) max_depth: Option<usize>,
    pub(in crate::session_routes) include_styles: Option<bool>,
    pub(in crate::session_routes) include_args: Option<bool>,
}

pub(in crate::session_routes) async fn get_pc_outline(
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
pub(in crate::session_routes) struct PcInterfaceQuery {
    pub(in crate::session_routes) entry: Option<String>,
}

#[derive(Deserialize)]
pub(in crate::session_routes) struct PcCompileQuery {
    pub(in crate::session_routes) entry: Option<String>,
    pub(in crate::session_routes) target: Option<String>,
    pub(in crate::session_routes) package: Option<String>,
}

pub(in crate::session_routes) async fn get_pc_compile(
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

pub(in crate::session_routes) async fn get_pc_interface(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(q): Query<PcInterfaceQuery>,
) -> Response {
    let store_bg = store.clone();
    let id_bg = id.clone();
    let entry_bg = q.entry.clone();
    let res =
        tokio::task::spawn_blocking(move || store_bg.pc_interface_json(&id_bg, entry_bg.as_deref()))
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

pub(in crate::session_routes) async fn eval_pc_node(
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
pub(in crate::session_routes) struct PcInspectQuery {
    pub(in crate::session_routes) entry: Option<String>,
    pub(in crate::session_routes) virt_id: String,
    pub(in crate::session_routes) variants: Option<String>,
    pub(in crate::session_routes) appearance: Option<String>,
    pub(in crate::session_routes) text_scale: Option<String>,
    pub(in crate::session_routes) contrast: Option<String>,
    pub(in crate::session_routes) reduced_motion: Option<bool>,
    pub(in crate::session_routes) reduced_transparency: Option<bool>,
    pub(in crate::session_routes) layout_direction: Option<String>,
    pub(in crate::session_routes) device_class: Option<String>,
    pub(in crate::session_routes) viewport_width: Option<f64>,
    pub(in crate::session_routes) viewport_height: Option<f64>,
    pub(in crate::session_routes) theme_seed: Option<String>,
}

pub(in crate::session_routes) async fn inspect_pc_node(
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
pub(in crate::session_routes) struct PcInspectStyleQuery {
    pub(in crate::session_routes) entry: Option<String>,
    pub(in crate::session_routes) file: String,
    pub(in crate::session_routes) name: String,
    pub(in crate::session_routes) variants: Option<String>,
}

pub(in crate::session_routes) async fn inspect_pc_style_mixin(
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

pub(in crate::session_routes) async fn override_pc_slot(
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

pub(in crate::session_routes) async fn create_canvas_pc(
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

pub(in crate::session_routes) async fn read_pc_file(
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

pub(in crate::session_routes) async fn write_pc_file(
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

pub(in crate::session_routes) async fn compile_pc_file(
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

pub(in crate::session_routes) async fn stream_pc_chunk(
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

pub(in crate::session_routes) async fn validate_pc_workspace(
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

