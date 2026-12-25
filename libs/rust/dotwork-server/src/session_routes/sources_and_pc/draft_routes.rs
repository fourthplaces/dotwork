use super::super::*;
use super::require_write_principal_json;

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(in crate::session_routes) struct LiveDraftRefQuery {
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) path: Option<String>,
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

pub(in crate::session_routes) async fn get_live_draft_manifest(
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
pub(in crate::session_routes) struct LiveDraftManifestStreamQuery {
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) since: Option<String>,
}

pub(in crate::session_routes) async fn get_live_draft_manifest_stream(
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

pub(in crate::session_routes) async fn get_live_draft_source_map(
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
pub(in crate::session_routes) struct LiveDraftCompilePcRequest {
    pub(in crate::session_routes) pc_path: String,
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) css_import_path: Option<String>,
    #[serde(default = "default_true")]
    pub(in crate::session_routes) emit_dev_provenance: bool,
    #[serde(default)]
    pub(in crate::session_routes) token_prefix: Option<String>,
}

pub(in crate::session_routes) fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(in crate::session_routes) struct LiveDraftCompilePcQuery {
    #[serde(default, alias = "strictRef")]
    pub(in crate::session_routes) strict_ref: Option<String>,
}

pub(in crate::session_routes) async fn post_live_draft_compile_pc(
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

pub(in crate::session_routes) async fn get_live_draft_file(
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
pub(in crate::session_routes) struct LiveDraftStageWrite {
    pub(in crate::session_routes) path: String,
    pub(in crate::session_routes) content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::session_routes) struct LiveDraftStageRequest {
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) writes: Vec<LiveDraftStageWrite>,
    #[serde(default)]
    pub(in crate::session_routes) deletes: Vec<String>,
    #[serde(default)]
    pub(in crate::session_routes) author: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) label: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) requested_scope: Option<crate::history_engine::RequestedScope>,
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

pub(in crate::session_routes) async fn post_live_draft_stage(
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
pub(in crate::session_routes) struct LiveDraftSyncDiskRequest {
    pub(in crate::session_routes) pc_path: String,
}

pub(in crate::session_routes) async fn post_live_draft_sync_disk(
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
pub(in crate::session_routes) struct LiveDraftPrepareRequest {
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) strategy: Option<crate::sessions::LiveDraftStrategyInput>,
    #[serde(default)]
    pub(in crate::session_routes) requested_scope: Option<crate::history_engine::RequestedScope>,
}

pub(in crate::session_routes) async fn post_live_draft_prepare(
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
pub(in crate::session_routes) struct LiveDraftSaveRequest {
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) strategy: Option<crate::sessions::LiveDraftStrategyInput>,
    #[serde(default)]
    pub(in crate::session_routes) allow_warnings: bool,
    #[serde(default)]
    pub(in crate::session_routes) allow_disk_overwrite: bool,
    #[serde(default = "default_true")]
    pub(in crate::session_routes) regenerate_compiled: bool,
    #[serde(default)]
    pub(in crate::session_routes) expected_beat_id: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) expected_tree_sha256: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) expected_main_tree_sha256: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) author: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) label: Option<String>,
}

pub(in crate::session_routes) async fn post_live_draft_save(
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
pub(in crate::session_routes) struct LiveDraftDiscardRequest {
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) expected_beat_id: Option<String>,
    #[serde(default, alias = "expectedDraftTreeSha256")]
    pub(in crate::session_routes) expected_tree_sha256: Option<String>,
}

pub(in crate::session_routes) async fn post_live_draft_discard(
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
pub(in crate::session_routes) struct LiveDraftPinTurnRequest {
    pub(in crate::session_routes) prompt: String,
    #[serde(default)]
    pub(in crate::session_routes) target: crate::sessions::LivePinTarget,
    #[serde(default, alias = "ref")]
    pub(in crate::session_routes) ref_name: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) screenshot_base64: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) author: Option<String>,
}

pub(in crate::session_routes) async fn post_live_draft_pin_turn(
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

