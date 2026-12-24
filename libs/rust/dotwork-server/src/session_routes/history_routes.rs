use super::*;

pub(super) async fn get_history(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.history(&id) {
        Ok(hist) => ok_json(json!({ "ok": true, "history": hist })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) fn parse_optional_expected_rev(val: &Value) -> Result<Option<u64>, String> {
    match val.get("expectedRev") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .filter(|&n| n > 0)
            .map(Some)
            .ok_or_else(|| "`expectedRev` must be a positive integer (>= 1).".to_string()),
    }
}

fn parse_optional_body_expected_rev(body: &Bytes) -> Result<Option<u64>, String> {
    if body.is_empty() || body.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(None);
    }
    let val: Value = serde_json::from_slice(body).map_err(|e| format!("Invalid JSON: {e}"))?;
    parse_optional_expected_rev(&val)
}

pub(super) async fn undo_history(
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
    let expected_rev = match parse_optional_body_expected_rev(&body) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    match store.undo_checked_with_rev(&id, expected_rev) {
        Ok((rev, cp, snapshot)) => ok_json(json!({
            "ok": true,
            "rev": rev,
            "restored": cp,
            "snapshot": snapshot,
        })),
        Err(e) if e.starts_with("Revision conflict:") => err_json(StatusCode::CONFLICT, e),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn redo_history(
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
    let expected_rev = match parse_optional_body_expected_rev(&body) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    match store.redo_checked_with_rev(&id, expected_rev) {
        Ok((rev, cp, snapshot)) => ok_json(json!({
            "ok": true,
            "rev": rev,
            "restored": cp,
            "snapshot": snapshot,
        })),
        Err(e) if e.starts_with("Revision conflict:") => err_json(StatusCode::CONFLICT, e),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn restore_history(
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
    let expected_rev = match parse_optional_expected_rev(&val) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    let checkpoint_id = val.get("checkpointId").and_then(Value::as_str);
    let cursor = val
        .get("cursor")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    match store.restore_history_checked_with_rev(&id, checkpoint_id, cursor, expected_rev) {
        Ok((rev, cp, snapshot)) => ok_json(json!({
            "ok": true,
            "rev": rev,
            "restored": cp,
            "snapshot": snapshot,
        })),
        Err(e) if e.starts_with("Revision conflict:") => err_json(StatusCode::CONFLICT, e),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn get_history_beats(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match store.history_beats(&id) {
        Ok(data) => ok_json(json!({ "ok": true, "dag": data })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

/// Explicit non-clobbering CAS refresh route (`POST /api/dotwork/sessions/{id}/history/refresh-cas`,
/// Gate E2 / P1-4) so stale hydrated sessions can recover in place without clobbering host edits.
pub(super) async fn post_history_refresh_cas(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    match store.refresh_from_cas(&id) {
        Ok(report) => ok_json(json!({ "ok": true, "refresh": report })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Debug, Deserialize, Default)]
pub(super) struct HistoryBlobQuery {
    #[serde(default)]
    pub(super) name: Option<String>,
}

pub(super) async fn get_history_blob(
    State(store): State<Arc<SessionStore>>,
    Path((id, sha256)): Path<(String, String)>,
    Query(query): Query<HistoryBlobQuery>,
) -> Response {
    match store.history_blob(&id, &sha256) {
        Ok(Some((bytes, mut media_type))) => {
            if let Some(ref name) = query.name {
                let inferred = paperclip::mime_for_path(name);
                if inferred != "application/octet-stream" || media_type == "application/octet-stream" {
                    media_type = match inferred {
                        "application/json" => "application/json; charset=utf-8".to_string(),
                        "text/css" => "text/css; charset=utf-8".to_string(),
                        other => other.to_string(),
                    };
                }
            }
            let is_svg = media_type.starts_with("image/svg+xml");
            let mut resp = (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, media_type),
                    (
                        header::CACHE_CONTROL,
                        "public, max-age=31536000, immutable".to_string(),
                    ),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
                ],
                bytes,
            )
                .into_response();
            if is_svg {
                resp.headers_mut().insert(
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static("default-src 'none'; sandbox"),
                );
            }
            resp
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, format!("Blob `{sha256}` not found.")),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn post_history_tape(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(canvas_path) = val.get("canvasPath").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `canvasPath`.");
    };
    let beat_ids: Option<Vec<String>> = val.get("beatIds").and_then(|v| {
        v.as_array().map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
    });
    match store.history_patch_tape(&id, canvas_path, beat_ids) {
        Ok(tape) => ok_json(json!({ "ok": true, "tape": tape })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_element_beats(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let (Some(file), Some(element_id)) = (
        val.get("file").and_then(Value::as_str),
        val.get("elementId").and_then(Value::as_str),
    ) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `file` or `elementId`.");
    };
    let ref_name: Option<&str> = match val.get("refName") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    "`refName` must not be empty or whitespace.",
                );
            }
            Some(trimmed)
        }
        Some(_) => return err_json(StatusCode::BAD_REQUEST, "`refName` must be a string."),
    };
    match store.history_element_beats_on_ref(&id, file, element_id, ref_name) {
        Ok(beat_ids) => ok_json(json!({ "ok": true, "beatIds": beat_ids })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_element_preview(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let (Some(beat_id), Some(file), Some(element_id)) = (
        val.get("beatId").and_then(Value::as_str),
        val.get("file").and_then(Value::as_str),
        val.get("elementId").and_then(Value::as_str),
    ) else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "Missing `beatId`, `file`, or `elementId`.",
        );
    };
    let canvas_path = val.get("canvasPath").and_then(Value::as_str);
    match store.history_element_preview(&id, beat_id, file, element_id, canvas_path) {
        Ok(preview) => ok_json(json!({ "ok": true, "preview": preview })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_create_take(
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
    let Some(ref_name) = val.get("refName").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `refName`.");
    };
    let from_beat_id = match val.get("fromBeatId") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return err_json(StatusCode::BAD_REQUEST, "`fromBeatId` must be a string."),
    };
    let from_ref = match val.get("fromRef") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return err_json(StatusCode::BAD_REQUEST, "`fromRef` must be a string."),
    };
    match store.history_create_take_with_source_ref(&id, ref_name, from_beat_id, from_ref) {
        Ok(res) => ok_json(json!({ "ok": true, "take": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn delete_history_take(
    State(store): State<Arc<SessionStore>>,
    Path((id, ref_name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if let Err((status, msg)) =
        crate::channel_routes::require_http_write_principal(&headers, None, "human:designer")
    {
        return err_json(status, msg);
    }
    match store.history_delete_take(&id, &ref_name) {
        Ok(res) => ok_json(json!({ "ok": true, "take": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_commit_take(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let author = match crate::channel_routes::require_http_write_principal(
        &headers,
        None,
        "agent",
    ) {
        Ok(pid) => pid,
        Err((status, msg)) => return err_json(status, msg),
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(ref_name) = val.get("refName").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `refName`.");
    };
    let confirm_metadata = val
        .get("confirmMetadata")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let has_ops = val
        .get("ops")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    if confirm_metadata && !has_ops {
        let parsed = match parse_confirm_metadata_preconditions(&val) {
            Ok(p) => p,
            Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
        };
        return match store.history_confirm_take_metadata(
            &id,
            ref_name,
            &author,
            parsed.label,
            parsed.expected_beat_id,
            parsed.expected_tree_sha256,
            parsed.resolve_paths.as_deref(),
        ) {
            Ok(res) => ok_json(json!({ "ok": true, "commit": res })),
            Err(e) => err_json(StatusCode::BAD_REQUEST, e),
        };
    }
    let external_ref = val
        .get("externalRef")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut tx = match crate::workspace_store::parse_workspace_tx_from_json(&val, &author, "ai") {
        Ok(t) => t,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    // M30 (`P1-05`): Bind BOTH durable `tx.author` AND `tx.actor_id` to the verified HTTP
    // principal (matching `post_workspace_tx`) so client JSON cannot spoof beat authorship!
    tx.author = author.clone();
    tx.actor_id = Some(author);
    match store.history_commit_on_take(&id, ref_name, tx, external_ref) {
        Ok(res) => ok_json(json!({ "ok": true, "commit": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

/// Shared typed precondition parser for Take metadata confirmation across HTTP `/commit`,
/// HTTP `/confirm-metadata`, and MCP (`M35 P1-07`): rejects non-string or blank supplied
/// `expectedBeatId` / `expectedTreeSha256` and malformed `resolvePaths` fail-closed!
pub(crate) struct ParsedConfirmMetaPreconditions<'a> {
    pub label: Option<&'a str>,
    pub expected_beat_id: Option<&'a str>,
    pub expected_tree_sha256: Option<&'a str>,
    pub resolve_paths: Option<Vec<String>>,
}

pub(crate) fn parse_confirm_metadata_preconditions(
    val: &Value,
) -> Result<ParsedConfirmMetaPreconditions<'_>, String> {
    let label = match val.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return Err("`label` must be a string.".to_string()),
    };
    let expected_beat_id = match val.get("expectedBeatId") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err("`expectedBeatId` must not be blank when supplied.".to_string());
            }
            Some(trimmed)
        }
        Some(_) => return Err("`expectedBeatId` must be a non-empty string.".to_string()),
    };
    let expected_tree_sha256 = match val.get("expectedTreeSha256") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err("`expectedTreeSha256` must not be blank when supplied.".to_string());
            }
            Some(trimmed)
        }
        Some(_) => return Err("`expectedTreeSha256` must be a non-empty string.".to_string()),
    };
    let resolve_paths = match val.get("resolvePaths") {
        None | Some(Value::Null) => None,
        Some(Value::Array(arr)) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(s) = item.as_str() else {
                    return Err("`resolvePaths` entries must be strings.".to_string());
                };
                out.push(s.to_string());
            }
            Some(out)
        }
        Some(_) => return Err("`resolvePaths` must be an array of strings.".to_string()),
    };
    Ok(ParsedConfirmMetaPreconditions {
        label,
        expected_beat_id,
        expected_tree_sha256,
        resolve_paths,
    })
}

pub(super) async fn post_history_confirm_take_metadata(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let author = match crate::channel_routes::require_http_write_principal(
        &headers,
        None,
        "agent",
    ) {
        Ok(pid) => pid,
        Err((status, msg)) => return err_json(status, msg),
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(ref_name) = val.get("refName").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `refName`.");
    };
    let parsed = match parse_confirm_metadata_preconditions(&val) {
        Ok(p) => p,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    match store.history_confirm_take_metadata(
        &id,
        ref_name,
        &author,
        parsed.label,
        parsed.expected_beat_id,
        parsed.expected_tree_sha256,
        parsed.resolve_paths.as_deref(),
    ) {
        Ok(res) => ok_json(json!({ "ok": true, "commit": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_take_overlap(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let (Some(ref_a), Some(ref_b)) = (
        val.get("refA").and_then(Value::as_str),
        val.get("refB").and_then(Value::as_str),
    ) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `refA` or `refB`.");
    };
    match store.history_check_take_overlap(&id, ref_a, ref_b) {
        Ok(report) => ok_json(json!({ "ok": true, "overlap": report })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_prepare(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let target_ref = match val.get("targetRef") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return err_json(StatusCode::BAD_REQUEST, "`targetRef` must be a string."),
    };
    let picks: Vec<crate::history_engine::DraftPick> = match val
        .get("picks")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
    {
        Ok(Some(p)) => p,
        Ok(None) => return err_json(StatusCode::BAD_REQUEST, "Missing `picks` array."),
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid `picks`: {e}")),
    };
    let requested_scope: Option<crate::history_engine::RequestedScope> = match val
        .get("requestedScope")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
    {
        Ok(s) => s,
        Err(e) => {
            return err_json(
                StatusCode::BAD_REQUEST,
                format!("Invalid `requestedScope`: {e}"),
            )
        }
    };
    let include_gallery = val
        .get("includeGallery")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    match store.history_prepare(&id, target_ref, &picks, requested_scope.as_ref(), include_gallery)
    {
        Ok(prepared) => ok_json(json!({ "ok": true, "prepared": prepared })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_apply(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let verified_author = match crate::channel_routes::require_http_write_principal(
        &headers,
        None,
        "designer",
    ) {
        Ok(pid) => pid,
        Err((status, msg)) => return err_json(status, msg),
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let target_ref = match val.get("targetRef") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return err_json(StatusCode::BAD_REQUEST, "`targetRef` must be a string."),
    };
    let raw_picks_val = match val.get("picks") {
        Some(v) => v,
        None => return err_json(StatusCode::BAD_REQUEST, "Missing `picks` array."),
    };
    let picks: Vec<crate::history_engine::DraftPick> = match serde_json::from_value(raw_picks_val.clone()) {
        Ok(p) => p,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid `picks`: {e}")),
    };
    let mut expected_pick_trees: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut has_expected_pick_trees = false;
    match val.get("expectedPickTrees") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            has_expected_pick_trees = true;
            for (k, v) in map {
                let Some(sha) = v.as_str() else {
                    return err_json(
                        StatusCode::BAD_REQUEST,
                        "`expectedPickTrees` values must be strings.",
                    );
                };
                expected_pick_trees.insert(k.clone(), sha.to_string());
            }
        }
        Some(_) => {
            return err_json(
                StatusCode::BAD_REQUEST,
                "`expectedPickTrees` must be an object mapping beatId to treeSha256.",
            )
        }
    }
    // M31/M32 (`P1-08`, `P2-02`): Strictly reject malformed `pickGuards` (including explicit `null`
    // and non-string `sourceRef` values) instead of silently weakening or disabling review guards!
    match val.get("pickGuards") {
        None => {}
        Some(Value::Array(arr)) => {
            has_expected_pick_trees = true;
            for item in arr {
                let Some(beat_id) = item.get("beatId").and_then(Value::as_str) else {
                    return err_json(
                        StatusCode::BAD_REQUEST,
                        "`pickGuards` entries require a string `beatId`.",
                    );
                };
                let Some(sha) = item
                    .get("effectiveTreeSha256")
                    .or_else(|| item.get("expectedTreeSha256"))
                    .and_then(Value::as_str)
                else {
                    return err_json(
                        StatusCode::BAD_REQUEST,
                        "`pickGuards` entries require a string `effectiveTreeSha256`.",
                    );
                };
                let source_ref = match item.get("sourceRef") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => {
                        let trimmed = s.trim();
                        if trimmed.is_empty() {
                            return err_json(
                                StatusCode::BAD_REQUEST,
                                "`pickGuards[].sourceRef` must not be blank when provided.",
                            );
                        }
                        Some(trimmed)
                    }
                    Some(_) => {
                        return err_json(
                            StatusCode::BAD_REQUEST,
                            "`pickGuards[].sourceRef` must be a string when provided.",
                        );
                    }
                };
                let key = match source_ref {
                    Some(src_ref) => format!("{beat_id}@{src_ref}"),
                    None => beat_id.to_string(),
                };
                if let Some(prev) = expected_pick_trees.get(&key) {
                    if prev != sha {
                        return err_json(
                            StatusCode::BAD_REQUEST,
                            format!(
                                "Conflicting expected tree hash for pick `{key}` between `expectedPickTrees` (`{prev}`) and `pickGuards` (`{sha}`)."
                            ),
                        );
                    }
                }
                expected_pick_trees.insert(key, sha.to_string());
            }
        }
        Some(_) => {
            return err_json(
                StatusCode::BAD_REQUEST,
                "`pickGuards` must be an array of `{ beatId, effectiveTreeSha256, sourceRef? }` entries.",
            );
        }
    }
    if let Some(arr) = raw_picks_val.as_array() {
        for (item, pick) in arr.iter().zip(picks.iter()) {
            match item.get("expectedTreeSha256") {
                None | Some(Value::Null) => {}
                Some(Value::String(s)) => {
                    has_expected_pick_trees = true;
                    let key = crate::sessions::history::pick_guard_key(pick);
                    if let Some(prev) = expected_pick_trees.get(&key) {
                        if prev != s {
                            return err_json(
                                StatusCode::BAD_REQUEST,
                                format!(
                                    "Conflicting `expectedTreeSha256` for pick `{key}` between `expectedPickTrees` (`{prev}`) and pick entry (`{s}`)."
                                ),
                            );
                        }
                    }
                    expected_pick_trees.insert(key, s.clone());
                }
                Some(_) => {
                    return err_json(
                        StatusCode::BAD_REQUEST,
                        "`expectedTreeSha256` on a pick must be a string.",
                    )
                }
            }
        }
    }
    let expected_target_tree = match val.get("expectedTargetTreeSha256") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => {
            return err_json(
                StatusCode::BAD_REQUEST,
                "`expectedTargetTreeSha256` must be a string.",
            )
        }
    };
    let author = verified_author.as_str();
    let label = val
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("Apply history commit");
    let allow_warnings = val
        .get("allowWarnings")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let allow_disk_overwrite = match val.get("allowDiskOverwrite") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return err_json(
                StatusCode::BAD_REQUEST,
                "`allowDiskOverwrite` must be a boolean.",
            )
        }
    };
    match store.history_apply_with_guards(
        &id,
        target_ref,
        &picks,
        author,
        label,
        allow_warnings,
        allow_disk_overwrite,
        if has_expected_pick_trees {
            Some(&expected_pick_trees)
        } else {
            None
        },
        expected_target_tree,
    ) {
        Ok(res) => ok_json(json!({ "ok": true, "applied": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_bookmark(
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
    let Some(beat_id) = val.get("beatId").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `beatId`.");
    };
    let bookmarked = val
        .get("bookmarked")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let note = val.get("note").and_then(Value::as_str).map(str::to_string);
    match store.history_bookmark_beat(&id, beat_id, bookmarked, note) {
        Ok(updated) => ok_json(json!({ "ok": true, "updated": updated })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn post_history_note(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let author = match crate::channel_routes::require_http_write_principal(
        &headers,
        None,
        "designer",
    ) {
        Ok(pid) => pid,
        Err((status, msg)) => return err_json(status, msg),
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(beat_id) = val.get("beatId").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `beatId`.");
    };
    let Some(text) = val
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return err_json(StatusCode::BAD_REQUEST, "Missing non-empty `text`.");
    };
    let note_id = val
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            format!("note-{ms}")
        });
    let note = crate::history_engine::BeatNote {
        id: note_id.clone(),
        author,
        at_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        text: text.to_string(),
        source_id: val.get("sourceId").and_then(Value::as_str).map(str::to_string),
        path: val.get("path").and_then(Value::as_str).map(str::to_string),
    };
    match store.history_add_beat_note(&id, beat_id, note) {
        Ok(added) => ok_json(json!({ "ok": true, "added": added, "noteId": note_id })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn post_history_compile_beat(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(beat_id) = val.get("beatId").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `beatId`.");
    };
    let path = val
        .get("path")
        .or_else(|| val.get("canvasPath"))
        .and_then(Value::as_str);
    match store.history_compile_beat(&id, beat_id, path) {
        Ok(compiled) => ok_json(json!({ "ok": true, "compiled": compiled })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn post_history_import_git(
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
    let mut opts = crate::history_engine::GitHistoryOptions::default();
    if let Some(n) = val.get("maxCommits").and_then(Value::as_u64) {
        opts.max_commits = (n as usize).clamp(1, 500);
    }
    if let Some(b) = val.get("includeBranches").and_then(Value::as_bool) {
        opts.include_branches = b;
    }
    let dir_override = val
        .get("root")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from);
    if let Some(ref dir) = dir_override {
        let roots = store.allowed_roots();
        if !roots.is_empty() {
            let Ok(canon) = dir.canonicalize() else {
                return err_json(StatusCode::FORBIDDEN, "Git root path does not exist.");
            };
            let allowed = roots
                .iter()
                .filter_map(|r| r.canonicalize().ok())
                .any(|r| canon.starts_with(&r));
            if !allowed {
                return err_json(
                    StatusCode::FORBIDDEN,
                    "Git root path is outside server allowed roots.",
                );
            }
        }
    }
    match store.history_import_git(&id, dir_override.as_deref(), &opts) {
        Ok(res) => ok_json(json!({ "ok": true, "result": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn list_workspace_docs(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match store.list_workspace_docs(&id) {
        Ok(docs) => ok_json(json!({ "ok": true, "docs": docs })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn read_workspace_doc(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    match store.read_workspace_doc(&id, &path) {
        Ok(Some((doc_ref, bytes))) => {
            if doc_ref.kind == crate::workspace_store::DocKind::Text {
                let text = String::from_utf8_lossy(&bytes).to_string();
                ok_json(json!({
                    "ok": true,
                    "path": path,
                    "doc": doc_ref,
                    "content": text,
                }))
            } else {
                ok_json(json!({
                    "ok": true,
                    "path": path,
                    "doc": doc_ref,
                    "dataBase64": B64.encode(&bytes),
                }))
            }
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, format!("Document \"{path}\" not found.")),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

pub(super) async fn apply_workspace_tx(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    proxy: Option<axum::Extension<collab_guard::ProxyPrincipal>>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let resolved_actor_id = match crate::channel_routes::require_http_write_principal(
        &headers,
        proxy.as_ref().map(|axum::Extension(p)| p),
        "http:local",
    ) {
        Ok(pid) => pid,
        Err((status, msg)) => return err_json(status, msg),
    };
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let mut tx = match crate::workspace_store::parse_workspace_tx_from_json(
        &val,
        &resolved_actor_id,
        "user",
    ) {
        Ok(t) => t,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    // M29 (`P1-05`): Bind durable commit authorship strictly to the verified transport principal.
    tx.author = resolved_actor_id.clone();
    tx.actor_id = Some(resolved_actor_id);
    match store.apply_workspace_transaction(&id, tx) {
        Ok((commit, report, snapshot)) => ok_json(json!({
            "ok": true,
            "rev": commit.rev,
            "checkpointId": commit.checkpoint_id,
            "changedPaths": commit.changed_paths,
            "hotReloaded": report.hot_reloaded,
            "bundleOk": report.bundle_ok,
            "pcDiagnostics": report.pc_diagnostics,
            "codeDiagnostics": report.code_diagnostics,
            "snapshot": snapshot,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

