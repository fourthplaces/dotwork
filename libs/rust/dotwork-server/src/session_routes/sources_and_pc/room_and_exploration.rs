use super::super::*;
use super::{
    require_privileged_write_principal, require_write_principal, require_write_principal_json,
    require_write_room_actor,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::session_routes) struct FeedbackListQuery {
    #[serde(default)]
    pub(in crate::session_routes) status: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) limit: Option<usize>,
}

pub(in crate::session_routes) async fn list_feedback(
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

pub(in crate::session_routes) async fn submit_feedback(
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

pub(in crate::session_routes) async fn update_feedback_status(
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

pub(in crate::session_routes) async fn file_feedback_github(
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

pub(in crate::session_routes) async fn feedback_events(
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
pub(in crate::session_routes) struct LiveRoomThreadsParams {
    #[serde(default)]
    pub(in crate::session_routes) status: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) since: Option<String>,
}

#[derive(Deserialize)]
pub(in crate::session_routes) struct LiveRoomMessagesParams {
    #[serde(default, alias = "threadId")]
    pub(in crate::session_routes) thread_id: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) since: Option<String>,
}

pub(in crate::session_routes) fn parse_thread_status_opt(raw: Option<&str>) -> Option<crate::room::ThreadStatus> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("open") => Some(crate::room::ThreadStatus::Open),
        Some("resolved") => Some(crate::room::ThreadStatus::Resolved),
        _ => None,
    }
}

pub(in crate::session_routes) async fn live_session_room_threads(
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

pub(in crate::session_routes) async fn live_session_room_messages(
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

pub(in crate::session_routes) async fn list_room_threads(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveRoomThreadsParams>,
) -> impl IntoResponse {
    match store.list_room_threads(&id, parse_thread_status_opt(params.status.as_deref())) {
        Ok(threads) => (StatusCode::OK, Json(json!({ "ok": true, "threads": threads }))),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "ok": false, "error": e }))),
    }
}

pub(in crate::session_routes) async fn create_room_thread(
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

pub(in crate::session_routes) async fn list_room_messages(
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

pub(in crate::session_routes) async fn post_room_message(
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

pub(in crate::session_routes) async fn claim_room_thread(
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

pub(in crate::session_routes) async fn resolve_room_thread(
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
pub(in crate::session_routes) struct LiveConversationParams {
    #[serde(default)]
    pub(in crate::session_routes) thread: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) since: Option<String>,
}

pub(in crate::session_routes) async fn live_session_conversation(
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
pub(in crate::session_routes) struct LiveSinceParams {
    #[serde(default)]
    pub(in crate::session_routes) since: Option<String>,
}

pub(in crate::session_routes) async fn live_session_staging(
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
pub(in crate::session_routes) struct LivePcTreeParams {
    #[serde(default)]
    pub(in crate::session_routes) entry: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) since: Option<String>,
}

pub(in crate::session_routes) async fn live_session_pc_tree(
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
pub(in crate::session_routes) struct LiveFeedbackParams {
    #[serde(default)]
    pub(in crate::session_routes) status: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) limit: Option<usize>,
    #[serde(default)]
    pub(in crate::session_routes) since: Option<String>,
}

pub(in crate::session_routes) async fn live_feedback_queue(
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
pub(in crate::session_routes) struct RuntimeErrorBody {
    #[serde(default)]
    pub(in crate::session_routes) kind: String,
    pub(in crate::session_routes) message: String,
    #[serde(default)]
    pub(in crate::session_routes) source: Option<String>,
    #[serde(default)]
    pub(in crate::session_routes) line: Option<u32>,
    #[serde(default)]
    pub(in crate::session_routes) col: Option<u32>,
    #[serde(default)]
    pub(in crate::session_routes) stack: Option<String>,
}

pub(in crate::session_routes) async fn get_runtime_errors(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let errors = store.recent_runtime_errors(&id, 20);
    (StatusCode::OK, Json(json!({ "ok": true, "runtimeErrors": errors })))
}

pub(in crate::session_routes) async fn post_runtime_error(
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

pub(in crate::session_routes) async fn delete_runtime_errors(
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

pub(in crate::session_routes) fn resolve_exploration_http_principal(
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

pub(in crate::session_routes) fn map_exploration_http_err(err: String) -> (StatusCode, Json<Value>) {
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

pub(in crate::session_routes) async fn get_exploration_describe(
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

pub(in crate::session_routes) fn resolve_exploration_http_write_principal(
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

pub(in crate::session_routes) async fn post_exploration_start(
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

pub(in crate::session_routes) async fn get_exploration_snapshot(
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

pub(in crate::session_routes) async fn post_exploration_cancel(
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

pub(in crate::session_routes) async fn post_exploration_retry(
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

pub(in crate::session_routes) async fn post_exploration_favorite(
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

pub(in crate::session_routes) async fn post_exploration_promote(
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

pub(in crate::session_routes) async fn get_exploration_taste(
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

pub(in crate::session_routes) async fn post_exploration_approve_taste(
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

pub(in crate::session_routes) async fn post_exploration_register_remote(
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

pub(in crate::session_routes) async fn get_exploration_artifact(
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

