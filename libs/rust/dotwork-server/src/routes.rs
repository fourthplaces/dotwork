//! The routes (axum): see the crate's contract. Studio work runs on Tokio's blocking pool
//! ([`StudioHost`] is synchronous); events stream from the [`Hub`] over SSE or WebSocket.

use std::collections::HashMap;
use std::convert::Infallible;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{DefaultBodyLimit, FromRequestParts, Query, Request, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use dotwork_studio::{catalog, Rev};
use futures_util::stream::{self, Stream, StreamExt};
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;

use crate::config::ServerConfig;
use crate::designer::LlmDesignerProvider;
use crate::events::Hub;
use crate::host::{CallError, CallRequest, StudioHost, ADAPTER_COMMANDS};
use crate::session_routes::{attach_cors, is_loopback_origin, session_routes_inner};
use crate::sessions::SessionStore;
use crate::vision::AutoVisionProvider;

/// The largest request body: a call can carry a board's worth of mutations.
pub const MAX_BODY: usize = 32 * 1024 * 1024;

/// What every route shares.
#[derive(Clone)]
pub struct App {
    config: Arc<ServerConfig>,
    host: StudioHost,
    hub: Hub,
    /// Polls the watcher finished (0 and staying 0 when it is off).
    ticks: Arc<AtomicU64>,
    sessions: Arc<SessionStore>,
}

impl App {
    pub fn new(config: Arc<ServerConfig>, host: StudioHost, ticks: Arc<AtomicU64>) -> App {
        let sessions = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), false);
        App::with_sessions(config, host, ticks, sessions)
    }

    pub fn with_sessions(
        config: Arc<ServerConfig>,
        host: StudioHost,
        ticks: Arc<AtomicU64>,
        sessions: Arc<SessionStore>,
    ) -> App {
        let hub = host.hub().clone();
        App { config, host, hub, ticks, sessions }
    }

    pub fn config(&self) -> &ServerConfig {
        &self.config
    }

    pub fn host(&self) -> &StudioHost {
        &self.host
    }

    pub fn sessions(&self) -> &Arc<SessionStore> {
        &self.sessions
    }
}

/// The `/api/dotwork/...` routes over `app`, with the request guard (loopback `Host` and
/// `Origin`, no cross-site requests, JSON POST bodies) and `Cache-Control: no-store` on every
/// answer. Mount it in a larger router with `Router::merge`.
pub fn router(app: App) -> Router {
    let sessions = app.sessions.clone();
    Router::new()
        .route("/api/dotwork/call", post(call))
        .route("/api/dotwork/events", get(events))
        .route("/api/dotwork/ws", get(events))
        .route("/api/dotwork/snapshot", get(snapshot))
        .route("/api/dotwork/revert", post(revert))
        .route("/api/dotwork/file", get(file))
        .route("/api/dotwork/commands", get(commands))
        .route("/api/dotwork/health", get(health))
        .route("/studio", get(|uri: Uri| async move { studio_redirect(&uri) }))
        .route("/studio/", get(studio_file))
        .route("/studio/{*path}", get(studio_file))
        .with_state(app.clone())
        .merge(session_routes_inner(sessions))
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(app, guard))
}

// MARK: - Answers

fn json_response(status: StatusCode, body: Value) -> Response {
    (status, Json(body)).into_response()
}

fn refusal(status: StatusCode, error: CallError) -> Response {
    json_response(status, error.to_json())
}

/// `/call` and `/revert`: a refused command is still a well-formed answer (200).
fn call_status(error: &CallError) -> StatusCode {
    match error.code {
        "unavailable" => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::OK,
    }
}

/// `/snapshot` and `/file`: a resource, so the status says what went wrong.
fn resource_status(error: &CallError) -> StatusCode {
    match error.code {
        "denied" => StatusCode::FORBIDDEN,
        "not_found" | "unreadable" => StatusCode::NOT_FOUND,
        "conflict" => StatusCode::CONFLICT,
        "unavailable" => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::BAD_REQUEST,
    }
}

/// Runs studio work on the blocking pool.
async fn blocking<T, F>(job: F) -> Result<T, CallError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, CallError> + Send + 'static,
{
    tokio::task::spawn_blocking(job)
        .await
        .unwrap_or_else(|_| Err(CallError::unavailable("The studio failed while answering; see the server's log.")))
}

// MARK: - The guard

fn header_text(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// Why a request is refused before any route sees it, if it is.
fn refuse(config: &ServerConfig, method: &Method, uri: &Uri, headers: &HeaderMap) -> Option<Response> {
    let host = header_text(headers, header::HOST).or_else(|| uri.authority().map(|authority| authority.as_str()));
    if !host.is_some_and(|host| config.admits_host(host)) {
        return Some(refusal(
            StatusCode::FORBIDDEN,
            CallError::denied(format!(
                "This server answers only requests for localhost (Host was {}). Start it with --allow-host to add a name.",
                host.unwrap_or("missing")
            )),
        ));
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        let origin = origin.to_str().unwrap_or("");
        if !config.admits_origin(origin) {
            return Some(refusal(
                StatusCode::FORBIDDEN,
                CallError::denied(format!("This server answers only pages from localhost, not {origin}.")),
            ));
        }
    }
    if header_text(headers, header::HeaderName::from_static("sec-fetch-site")) == Some("cross-site") {
        return Some(refusal(StatusCode::FORBIDDEN, CallError::denied("This server answers no cross-site requests.")));
    }
    if method == Method::POST {
        let is_binary_import = uri.path().ends_with("/import-dotwork");
        let ct = header_text(headers, header::CONTENT_TYPE).unwrap_or("");
        let essence = ct.split(';').next().unwrap_or("").trim();
        let ok_type = essence.eq_ignore_ascii_case("application/json")
            || (is_binary_import && essence.eq_ignore_ascii_case("application/octet-stream"));
        if !ok_type {
            return Some(refusal(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                CallError::bad_request("Send the body as Content-Type: application/json."),
            ));
        }
    }
    None
}

async fn guard(State(app): State<App>, request: Request, next: Next) -> Response {
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let allowed_origin = origin.as_deref().filter(|o| is_loopback_origin(o));

    if request.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        attach_cors(resp.headers_mut(), allowed_origin);
        return resp;
    }

    let mut response = match refuse(&app.config, request.method(), request.uri(), request.headers()) {
        Some(refused) => refused,
        None => next.run(request).await,
    };
    let headers = response.headers_mut();
    attach_cors(headers, allowed_origin);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

async fn not_found(uri: Uri) -> Response {
    refusal(
        StatusCode::NOT_FOUND,
        CallError::not_found(format!("No route {}. GET /api/dotwork/health lists them.", uri.path())),
    )
}

// MARK: - Calls

/// A JSON body, or the 400 that says why not.
fn json_body(body: &[u8]) -> Result<Value, Response> {
    serde_json::from_slice(body).map_err(|error| {
        refusal(StatusCode::BAD_REQUEST, CallError::bad_request(format!("The body isn't JSON: {error}.")))
    })
}

async fn call(State(app): State<App>, body: Bytes) -> Response {
    let request = match json_body(&body).and_then(|body| {
        CallRequest::from_json(&body).map_err(|error| refusal(StatusCode::BAD_REQUEST, error))
    }) {
        Ok(request) => request,
        Err(response) => return response,
    };
    let host = app.host.clone();
    match blocking(move || host.call(request)).await {
        Ok(reply) => json_response(StatusCode::OK, reply.to_json()),
        Err(error) => refusal(call_status(&error), error),
    }
}

async fn revert(State(app): State<App>, body: Bytes) -> Response {
    let body = match json_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let field = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_string);
    let (Some(board), Some(id)) = (field("board"), field("id")) else {
        return refusal(
            StatusCode::BAD_REQUEST,
            CallError::bad_request("Send {board, id}: the board's absolute path and the activity entry to revert."),
        );
    };
    let host = app.host.clone();
    match blocking(move || host.revert(&board, &id)).await {
        Ok(reply) => json_response(StatusCode::OK, reply.to_json()),
        Err(error) => refusal(call_status(&error), error),
    }
}

async fn snapshot(State(app): State<App>, Query(query): Query<HashMap<String, String>>) -> Response {
    let Some(board) = query.get("board").cloned() else {
        return refusal(
            StatusCode::BAD_REQUEST,
            CallError::bad_request("Give board, the board file's absolute path: /api/dotwork/snapshot?board=/..."),
        );
    };
    let host = app.host.clone();
    match blocking(move || host.snapshot(&board)).await {
        Ok(snapshot) => json_response(StatusCode::OK, snapshot),
        Err(error) => refusal(resource_status(&error), error),
    }
}

fn adapter_spec(name: &str, summary: &str, read_only: bool) -> Value {
    let mut properties = serde_json::Map::new();
    properties.insert(
        "board".into(),
        json!({ "type": "string", "description": "The board file's absolute path (or an open board's name). Missing means the only open board." }),
    );
    let mut required: Vec<&str> = Vec::new();
    if name == "activity.revert" {
        properties.insert("id".into(), json!({ "type": "string", "description": "The activity entry's id (activity.list)." }));
        required.push("id");
    }
    json!({
        "name": name,
        "tool": name.replace('.', "_"),
        "summary": summary,
        "params": { "type": "object", "properties": properties, "required": required },
        "readOnly": read_only,
        "destructive": false,
        "kind": "server",
    })
}

async fn commands() -> Response {
    let mut commands: Vec<Value> = catalog::all().iter().map(|spec| spec.to_json()).collect();
    for (name, summary, read_only) in ADAPTER_COMMANDS {
        if catalog::named(name).is_none() {
            commands.push(adapter_spec(name, summary, read_only));
        }
    }
    json_response(StatusCode::OK, json!({ "ok": true, "result": { "commands": commands } }))
}

async fn health(State(app): State<App>) -> Response {
    let roots: Vec<String> = app.host.roots().iter().map(|root| root.display().to_string()).collect();
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "result": {
                "server": "dotwork-server",
                "version": env!("CARGO_PKG_VERSION"),
                "policy": "roots_only",
                "roots": roots,
                "routes": crate::ROUTES,
                "subscribers": app.hub.subscribers(),
                "watching": app.config.poll_interval.is_some(),
                "ticks": app.ticks.load(Ordering::Relaxed),
            }
        }),
    )
}

// MARK: - Studio page

fn studio_redirect(uri: &Uri) -> Response {
    let target = match uri.query() {
        Some(q) => format!("/studio/?{q}"),
        None => "/studio/".to_string(),
    };
    (StatusCode::PERMANENT_REDIRECT, [(header::LOCATION, target)]).into_response()
}

/// The built single-session Studio page (`--studio DIR`). `/studio/` is its `embed.html`.
async fn studio_file(State(app): State<App>, uri: Uri, path: Option<axum::extract::Path<String>>) -> Response {
    let Some(dir) = app.config.studio_dir.clone() else {
        return json_response(
            StatusCode::NOT_FOUND,
            json!({ "ok": false, "error": "No Studio page here: start dotwork-serve with --studio DIR." }),
        );
    };
    let rel = path.map(|p| p.0).filter(|p| !p.is_empty()).unwrap_or_else(|| "embed.html".into());
    let Some(file) = studio_path(&dir, &rel) else {
        return not_found(uri).await;
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => {
            let kind = match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
                "html" => "text/html; charset=utf-8",
                "js" | "mjs" => "text/javascript; charset=utf-8",
                "css" => "text/css; charset=utf-8",
                "wasm" => "application/wasm",
                _ => content_type(&file, &bytes),
            };
            ([(header::CONTENT_TYPE, kind)], bytes).into_response()
        }
        Err(_) => not_found(uri).await,
    }
}

/// `rel` inside `dir`, refusing anything that climbs out of it.
fn studio_path(dir: &Path, rel: &str) -> Option<std::path::PathBuf> {
    let rel = Path::new(rel);
    if rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    let path = dir.join(rel);
    path.is_file().then_some(path)
}

// MARK: - Files

/// What to call a file's bytes. Nothing here is served as HTML or script.
fn content_type(path: &Path, bytes: &[u8]) -> &'static str {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "dotwork" | "dotwork-board" => {
            if bytes.starts_with(b"PK") {
                "application/zip"
            } else {
                "application/json"
            }
        }
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "metal" | "wgsl" | "glsl" | "frag" | "vert" | "txt" | "md" | "csv" | "yaml" | "yml" | "toml" => {
            "text/plain; charset=utf-8"
        }
        _ => "application/octet-stream",
    }
}

fn not_modified(headers: &HeaderMap, etag: &str) -> bool {
    header_text(headers, header::IF_NONE_MATCH).is_some_and(|wanted| {
        wanted.split(',').map(str::trim).any(|tag| tag == "*" || tag == etag || tag.strip_prefix("W/") == Some(etag))
    })
}

fn file_response(headers: &HeaderMap, path: &Path, bytes: Vec<u8>, rev: &Rev) -> Response {
    let etag = format!("\"{}\"", rev.as_str());
    let mut response = if not_modified(headers, &etag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let kind = content_type(path, &bytes);
        let mut response = Body::from(bytes).into_response();
        response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
        response
    };
    let out = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&etag) {
        out.insert(header::ETAG, value);
    }
    if let Ok(value) = HeaderValue::from_str(rev.as_str()) {
        out.insert("x-dotwork-rev", value);
    }
    out.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox"));
    response
}

async fn file(State(app): State<App>, Query(query): Query<HashMap<String, String>>, headers: HeaderMap) -> Response {
    let host = app.host.clone();
    if let Some(path) = query.get("path").cloned() {
        return match blocking(move || host.read_file(&path)).await {
            Ok((path, stored)) => file_response(&headers, &path, stored.bytes, &stored.rev),
            Err(error) => refusal(resource_status(&error), error),
        };
    }
    if let (Some(board), Some(entry)) = (query.get("board").cloned(), query.get("entry").cloned()) {
        let name = entry.clone();
        return match blocking(move || host.embedded(&board, &entry)).await {
            Ok(bytes) => {
                let rev = Rev::of(&bytes);
                file_response(&headers, Path::new(&name), bytes, &rev)
            }
            Err(error) => refusal(resource_status(&error), error),
        };
    }
    refusal(
        StatusCode::BAD_REQUEST,
        CallError::bad_request("Give path (an absolute path), or board and entry (an entry inside a .dotwork-board)."),
    )
}

// MARK: - Events

fn ready_event() -> String {
    json!({ "type": "ready", "server": "dotwork-server", "version": env!("CARGO_PKG_VERSION") }).to_string()
}

fn lagged_event(skipped: u64) -> String {
    json!({ "type": "lagged", "skipped": skipped }).to_string()
}

/// `GET /api/dotwork/events` (and `/ws`): a WebSocket when the request asks to upgrade, otherwise
/// Server-Sent Events.
async fn events(State(app): State<App>, request: Request) -> Response {
    if app.hub.subscribers() >= app.config.max_connections {
        return refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            CallError::unavailable("Too many event streams are open; close one and try again."),
        );
    }
    let upgrade = header_text(request.headers(), header::UPGRADE).is_some_and(|word| word.eq_ignore_ascii_case("websocket"));
    if upgrade {
        let (mut parts, _) = request.into_parts();
        return match WebSocketUpgrade::from_request_parts(&mut parts, &app).await {
            Ok(socket) => socket.on_upgrade(move |socket| websocket(app, socket)).into_response(),
            Err(rejection) => rejection.into_response(),
        };
    }
    if request.uri().path().ends_with("/ws") {
        return refusal(
            StatusCode::UPGRADE_REQUIRED,
            CallError::bad_request("/api/dotwork/ws is a WebSocket; GET /api/dotwork/events for Server-Sent Events."),
        );
    }
    sse(&app.hub).into_response()
}

fn sse(hub: &Hub) -> Sse<impl Stream<Item = Result<Event, Infallible>> + Send + 'static> {
    let subscription = hub.subscribe();
    let ready = stream::once(async { Ok::<Event, Infallible>(Event::default().data(ready_event())) });
    let changes = stream::unfold(subscription, |mut subscription| async move {
        let text = match subscription.recv().await {
            Ok(text) => text.to_string(),
            Err(RecvError::Lagged(skipped)) => lagged_event(skipped),
            Err(RecvError::Closed) => return None,
        };
        Some((Ok(Event::default().data(text)), subscription))
    });
    Sse::new(ready.chain(changes)).keep_alive(KeepAlive::default())
}

/// One WebSocket: every event as a text frame; every text frame a call, answered by
/// `{type: "reply", id, ...}`.
async fn websocket(app: App, mut socket: WebSocket) {
    let mut subscription = app.hub.subscribe();
    if socket.send(Message::Text(ready_event().into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            event = subscription.recv() => {
                let text = match event {
                    Ok(text) => text.to_string(),
                    Err(RecvError::Lagged(skipped)) => lagged_event(skipped),
                    Err(RecvError::Closed) => {
                        let _ = socket.send(Message::Close(None)).await;
                        break;
                    }
                };
                if socket.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    let answer = answer_frame(&app, &text).await;
                    if socket.send(Message::Text(answer.to_string().into())).await.is_err() {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                // Pings are answered by axum; binary frames mean nothing here.
                Some(Ok(_)) => {}
            },
        }
    }
}

async fn answer_frame(app: &App, text: &str) -> Value {
    let frame: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let id = frame.get("id").cloned().unwrap_or(Value::Null);
    let answer = match CallRequest::from_json(&frame) {
        Ok(request) => {
            let host = app.host.clone();
            match blocking(move || host.call(request)).await {
                Ok(reply) => reply.to_json(),
                Err(error) => error.to_json(),
            }
        }
        Err(error) => error.to_json(),
    };
    let mut answer = match answer {
        Value::Object(fields) => fields,
        _ => serde_json::Map::new(),
    };
    answer.insert("type".into(), Value::from("reply"));
    answer.insert("id".into(), id);
    Value::Object(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_never_served_as_pages_or_scripts() {
        assert_eq!(content_type(Path::new("/r/a.dotwork-board"), b"PK\x03\x04"), "application/zip");
        assert_eq!(content_type(Path::new("/r/a.dotwork-board"), b"{}"), "application/json");
        assert_eq!(content_type(Path::new("/r/look.metal"), b""), "text/plain; charset=utf-8");
        for page in ["index.html", "app.js", "x.mjs", "frame.htm", "none"] {
            assert_eq!(content_type(Path::new(page), b"<script>"), "application/octet-stream", "{page}");
        }
    }

    #[test]
    fn etags_match_strong_weak_and_lists() {
        let mut headers = HeaderMap::new();
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"a\", W/\"b\""));
        assert!(not_modified(&headers, "\"a\"") && not_modified(&headers, "\"b\""));
        assert!(!not_modified(&headers, "\"c\"") && !not_modified(&HeaderMap::new(), "\"a\""));
    }
}
