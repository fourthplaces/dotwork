//! Reusable HTTP + SSE + WebSocket + MCP session router over [`SessionStore`].
//!
//! Can be mounted inside `dotwork-server`'s main router OR embedded directly inside a host
//! application (such as Tauri's Rust backend) so `<DotworkStudio sessionId endpoint />` talks
//! to a clean per-session route with CORS/loopback safety.

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{DefaultBodyLimit, Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use futures_util::stream::{self, Stream, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;

use crate::dotproj::SourceRole;
use crate::ingest::AttachmentInput;
use crate::mcp;
use crate::sessions::{OpenSessionInput, SessionStore};
use crate::vision::VisionOp;

pub const MAX_SESSION_BODY: usize = 64 * 1024 * 1024;
static NEXT_MCP_SESSION_ID: AtomicU64 = AtomicU64::new(1);

/// Configuration for mounting [`session_router_with_config`] in local or remote environments.
#[derive(Debug, Clone, Default)]
pub struct SessionRouterConfig {
    /// Additional remote CORS origins to admit alongside loopback (`http://localhost`, `tauri://localhost`).
    /// Also populated automatically from `DOTWORK_ALLOW_ORIGINS` (comma-separated) via [`Self::from_env`].
    pub allowed_origins: Vec<String>,
    /// Maximum HTTP request body size in bytes (defaults to [`MAX_SESSION_BODY`]).
    pub max_body_bytes: Option<usize>,
}

impl SessionRouterConfig {
    pub fn from_env() -> Self {
        let allowed_origins = std::env::var("DOTWORK_ALLOW_ORIGINS")
            .ok()
            .map(|raw| {
                raw.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            allowed_origins,
            max_body_bytes: None,
        }
    }
}

/// Standalone router for session, drag-drop `.dotwork`, LLM Designer, Vision, and MCP endpoints.
/// Suitable for embedding directly in Tauri or any local/remote Axum host server.
pub fn standalone_session_router(store: Arc<SessionStore>) -> Router {
    session_router_with_config(store, SessionRouterConfig::from_env())
}

/// Generalized session router supporting explicit remote CORS allowlists and body limits.
pub fn session_router_with_config(store: Arc<SessionStore>, config: SessionRouterConfig) -> Router {
    let limit = config.max_body_bytes.unwrap_or(MAX_SESSION_BODY);
    let extra_origins = Arc::new(config.allowed_origins);
    let sec_store = store.clone();
    let sec_extra = extra_origins.clone();
    let health_store = store.clone();
    let health_route = Router::new()
        .route("/api/dotwork/health", get(standalone_health))
        .with_state(health_store);
    session_routes_inner(store)
        .merge(health_route)
        .layer(DefaultBodyLimit::max(limit))
        .layer(axum::middleware::from_fn(move |req, next| {
            let st = sec_store.clone();
            let extra = sec_extra.clone();
            standalone_security_middleware(req, next, st, extra)
        }))
}

/// Session routes without outer guard middleware (for merging into [`crate::routes::router`]).
pub fn session_routes_inner(store: Arc<SessionStore>) -> Router {
    Router::new()
        .route("/ws", get(bridge_ws))
        .route("/api/dotwork/sessions/ws", get(bridge_ws))
        .route("/api/dotwork/projects", get(list_gallery_projects))
        .route("/api/dotwork/sessions", get(list_sessions).post(open_session))
        .route("/api/dotwork/sessions/capabilities", get(capabilities))
        .route("/api/dotwork/schemas", get(list_target_schemas))
        .route("/api/dotwork/engines", get(list_engines))
        .route("/api/dotwork/surface-runtime.js", get(serve_surface_runtime_js))
        .route("/api/dotwork/live-bar.js", get(serve_live_bar_js))
        .route(
            "/api/dotwork/sessions/{id}",
            get(get_snapshot).delete(close_session),
        )
        .route("/api/dotwork/sessions/{id}/command", post(dispatch_command))
        .route("/api/dotwork/sessions/{id}/import-dotwork", post(import_dotwork))
        .route("/api/dotwork/sessions/{id}/export-dotwork", post(export_dotwork))
        .route("/api/dotwork/sessions/{id}/export", post(export_media))
        .route("/api/dotwork/sessions/{id}/export-dotproj", post(export_dotproj))
        .route("/api/dotwork/sessions/{id}/designer/turn", post(designer_turn))
        .route("/api/dotwork/sessions/{id}/designer/steer", post(designer_steer))
        .route("/api/dotwork/sessions/{id}/designer/cancel", post(designer_cancel))
        .route("/api/dotwork/sessions/{id}/ui-slices", post(post_upsert_ui_slices))
        .route("/api/dotwork/sessions/{id}/shotgun", post(post_shotgun))
        .route("/api/dotwork/sessions/{id}/shotgun/cancel", post(post_shotgun_cancel))
        .route("/api/dotwork/sessions/{id}/history", get(get_history))
        .route("/api/dotwork/sessions/{id}/history/beats", get(get_history_beats))
        .route(
            "/api/dotwork/sessions/{id}/history/blobs/{sha256}",
            get(get_history_blob),
        )
        .route(
            "/api/dotwork/sessions/{id}/history/blob/{sha256}",
            get(get_history_blob),
        )
        .route("/api/dotwork/sessions/{id}/history/tape", post(post_history_tape))
        .route(
            "/api/dotwork/sessions/{id}/history/element/beats",
            post(post_history_element_beats),
        )
        .route(
            "/api/dotwork/sessions/{id}/history/element/preview",
            post(post_history_element_preview),
        )
        .route("/api/dotwork/sessions/{id}/history/takes", post(post_history_create_take))
        .route(
            "/api/dotwork/sessions/{id}/history/takes/commit",
            post(post_history_commit_take),
        )
        .route(
            "/api/dotwork/sessions/{id}/history/takes/overlap",
            post(post_history_take_overlap),
        )
        .route(
            "/api/dotwork/sessions/{id}/history/takes/{*ref_name}",
            delete(delete_history_take),
        )
        .route("/api/dotwork/sessions/{id}/history/prepare", post(post_history_prepare))
        .route("/api/dotwork/sessions/{id}/history/apply", post(post_history_apply))
        .route("/api/dotwork/sessions/{id}/history/bookmark", post(post_history_bookmark))
        .route("/api/dotwork/sessions/{id}/history/note", post(post_history_note))
        .route(
            "/api/dotwork/sessions/{id}/history/beat/compile",
            post(post_history_compile_beat),
        )
        .route(
            "/api/dotwork/sessions/{id}/history/import-git",
            post(post_history_import_git),
        )
        .route("/api/dotwork/sessions/{id}/history/undo", post(undo_history))
        .route("/api/dotwork/sessions/{id}/history/redo", post(redo_history))
        .route("/api/dotwork/sessions/{id}/history/restore", post(restore_history))
        .route(
            "/api/dotwork/sessions/{id}/draft/manifest",
            get(get_live_draft_manifest),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/source-map",
            get(get_live_draft_source_map),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/compile-pc",
            post(post_live_draft_compile_pc),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/file",
            get(get_live_draft_file),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/stage",
            post(post_live_draft_stage),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/prepare",
            post(post_live_draft_prepare),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/save",
            post(post_live_draft_save),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/discard",
            post(post_live_draft_discard),
        )
        .route(
            "/api/dotwork/sessions/{id}/draft/pin-turn",
            post(post_live_draft_pin_turn),
        )
        .route("/api/dotwork/sessions/{id}/docs", get(list_workspace_docs))
        .route("/api/dotwork/sessions/{id}/docs/{*path}", get(read_workspace_doc))
        .route("/api/dotwork/sessions/{id}/tx", post(apply_workspace_tx))
        .route("/api/dotwork/sessions/{id}/vision", post(run_vision))
        .route("/api/dotwork/sessions/{id}/events", get(session_events))
        .route("/api/dotwork/sessions/{id}/ws", get(session_ws))
        .route("/api/dotwork/sessions/{id}/assets/{*key}", get(get_session_asset))
        .route(
            "/api/dotwork/sessions/{id}/sources",
            get(list_sources).post(ingest_sources),
        )
        .route(
            "/api/dotwork/sessions/{id}/sources/{source_id}/role",
            post(set_source_role),
        )
        .route(
            "/api/dotwork/sessions/{id}/source-files/{*path}",
            get(get_source_file),
        )
        .route("/api/dotwork/sessions/{id}/synthesize", post(synthesize_style))
        .route(
            "/api/dotwork/sessions/{id}/explorations/describe",
            get(get_exploration_describe),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/start",
            post(post_exploration_start),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/taste",
            get(get_exploration_taste).post(post_exploration_approve_taste),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/artifacts/{digest}",
            get(get_exploration_artifact),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/register-remote",
            post(post_exploration_register_remote),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/{exp_id}",
            get(get_exploration_snapshot),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/{exp_id}/cancel",
            post(post_exploration_cancel),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/{exp_id}/retry",
            post(post_exploration_retry),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/{exp_id}/favorite",
            post(post_exploration_favorite),
        )
        .route(
            "/api/dotwork/sessions/{id}/explorations/{exp_id}/promote",
            post(post_exploration_promote),
        )
        .route("/api/dotwork/sessions/{id}/pc", get(list_pc_files))
        .route("/api/dotwork/sessions/{id}/pc/outline", get(get_pc_outline))
        .route(
            "/api/dotwork/sessions/{id}/pc/interface",
            get(get_pc_interface),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc/compile",
            get(get_pc_compile),
        )
        .route("/api/dotwork/sessions/{id}/pc/eval", post(eval_pc_node))
        .route(
            "/api/dotwork/sessions/{id}/pc/inspect",
            get(inspect_pc_node),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc/inspect-style",
            get(inspect_pc_style_mixin),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc/override-slot",
            post(override_pc_slot),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc/canvas",
            post(create_canvas_pc),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc/validate",
            post(validate_pc_workspace),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc/stream",
            post(stream_pc_chunk),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc/{*path}",
            get(read_pc_file).put(write_pc_file),
        )
        .route(
            "/api/dotwork/sessions/{id}/pc-compile/{*path}",
            get(compile_pc_file),
        )
        .route(
            "/api/dotwork/sessions/{id}/surface/{*path}",
            get(serve_session_surface),
        )
        .route(
            "/api/dotwork/sessions/{id}/surface-stream/{*path}",
            get(serve_surface_stream),
        )
        .route(
            "/api/dotwork/sessions/{id}/native-preview/{*path}",
            get(serve_native_preview),
        )
        .route("/api/dotwork/sessions/{id}/code", get(list_code_files))
        .route(
            "/api/dotwork/sessions/{id}/runtime-errors",
            get(get_runtime_errors)
                .post(post_runtime_error)
                .delete(delete_runtime_errors),
        )
        .route(
            "/api/dotwork/sessions/{id}/code/{*path}",
            get(read_code_file).put(write_code_file),
        )
        .route(
            "/api/dotwork/sessions/{id}/code-esm/{*path}",
            get(serve_code_esm),
        )
        .route("/api/dotwork/sessions/{id}/engines", get(list_session_engines))
        .route(
            "/api/dotwork/sessions/{id}/engines/{*path}",
            get(read_engine_file).put(write_engine_file),
        )
        .route(
            "/api/dotwork/sessions/{id}/engines-esm/{*path}",
            get(serve_engine_esm),
        )
        .route(
            "/api/dotwork/sessions/{id}/room/threads",
            get(list_room_threads).post(create_room_thread),
        )
        .route(
            "/api/dotwork/sessions/{id}/room/threads/{thread_id}/messages",
            get(list_room_messages).post(post_room_message),
        )
        .route(
            "/api/dotwork/sessions/{id}/room/threads/{thread_id}/claim",
            post(claim_room_thread),
        )
        .route(
            "/api/dotwork/sessions/{id}/room/threads/{thread_id}/resolve",
            post(resolve_room_thread),
        )
        .route(
            "/api/dotwork/sessions/{id}/room/threads/{thread_id}/cancel",
            post(crate::channel_routes::cancel_room_thread_http),
        )
        .route(
            "/api/dotwork/workspaces/{id}/channel",
            get(crate::channel_routes::workspace_channel_ws),
        )
        .route(
            "/api/dotwork/workspaces/{id}/roster",
            get(crate::channel_routes::workspace_roster_http),
        )
        .route(
            "/api/dotwork/workspaces/{id}/grants",
            post(crate::channel_routes::create_workspace_grant_http),
        )
        .route(
            "/api/dotwork/workspaces/{id}/blobs",
            post(crate::channel_routes::upload_workspace_blob),
        )
        .route(
            "/api/dotwork/workspaces/{id}/blobs/{sha256}",
            get(crate::channel_routes::serve_workspace_blob),
        )
        .route(
            "/api/dotwork/avatars",
            post(crate::channel_routes::upload_avatar),
        )
        .route(
            "/api/dotwork/avatars/{hash}",
            get(crate::channel_routes::serve_avatar),
        )
        .route(
            "/api/dotwork/channel/schema",
            get(|| async { Json(crate::channel_routes::channel_protocol_schema_summary()) }),
        )
        .route("/api/dotwork/sessions/{id}/brief", get(get_session_brief))
        .route(
            "/api/dotwork/sessions/{id}/standards",
            get(get_session_standards).post(update_session_standards),
        )
        .route(
            "/api/dotwork/standards",
            get(get_workspace_standards).post(update_workspace_standards),
        )
        .route(
            "/api/dotwork/sessions/{id}/simulate-input",
            post(simulate_session_input),
        )
        .route(
            "/api/dotwork/sessions/{id}/paint-asset",
            post(paint_session_asset),
        )
        .route(
            "/api/dotwork/feedback",
            get(list_feedback).post(submit_feedback),
        )
        .route("/api/dotwork/feedback/events", get(feedback_events))
        .route("/api/dotwork/feedback/{id}/status", post(update_feedback_status))
        .route("/api/dotwork/feedback/{id}/github", post(file_feedback_github))
        .route(
            "/api/dotwork/live/sessions/{id}/conversation",
            get(live_session_conversation),
        )
        .route(
            "/api/dotwork/live/sessions/{id}/room/threads",
            get(live_session_room_threads),
        )
        .route(
            "/api/dotwork/live/sessions/{id}/room/messages",
            get(live_session_room_messages),
        )
        .route(
            "/api/dotwork/live/sessions/{id}/staging",
            get(live_session_staging),
        )
        .route(
            "/api/dotwork/live/sessions/{id}/pc-tree",
            get(live_session_pc_tree),
        )
        .route("/api/dotwork/live/feedback", get(live_feedback_queue))
        .route("/api/dotwork/mcp", post(mcp_rpc).get(mcp_sse))
        .route("/mcp", post(mcp_rpc).get(mcp_sse))
        .route("/studio", get(studio_redirect))
        .route("/studio/", get(studio_index))
        .route("/studio/{*path}", get(studio_asset))
        .with_state(store.clone())
        .layer(axum::middleware::from_fn(gzip_response_middleware))
        .layer(axum::middleware::from_fn(move |req, next| {
            let st = store.clone();
            surface_host_isolation_middleware(req, next, st)
        }))
}

async fn gzip_response_middleware(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let accepts_gzip = req
        .headers()
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|part| part.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("gzip"))
        });
    let is_upgrade = req.headers().contains_key(header::UPGRADE);
    let resp = next.run(req).await;
    if !accepts_gzip || is_upgrade || resp.status() != StatusCode::OK {
        return resp;
    }
    if resp.headers().contains_key(header::CONTENT_ENCODING) {
        return resp;
    }
    let is_compressible = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| {
            let mime = ct.split(';').next().unwrap_or("").trim();
            mime.eq_ignore_ascii_case("application/json")
                || mime.eq_ignore_ascii_case("text/javascript")
                || mime.eq_ignore_ascii_case("application/javascript")
                || mime.eq_ignore_ascii_case("text/css")
                || mime.eq_ignore_ascii_case("text/html")
        });
    if !is_compressible {
        return resp;
    }
    let (mut parts, body) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 64 * 1024 * 1024).await else {
        return Response::from_parts(parts, axum::body::Body::empty());
    };
    if bytes.len() < 1024 {
        return Response::from_parts(parts, axum::body::Body::from(bytes));
    }
    let compressed = {
        use flate2::{write::GzEncoder, Compression};
        use std::io::Write as _;
        let mut enc = GzEncoder::new(Vec::with_capacity(bytes.len() / 4), Compression::fast());
        if enc.write_all(&bytes).is_ok() {
            enc.finish().ok()
        } else {
            None
        }
    };
    match compressed {
        Some(gz) if gz.len() < bytes.len() => {
            parts
                .headers
                .insert(header::CONTENT_ENCODING, header::HeaderValue::from_static("gzip"));
            parts
                .headers
                .append(header::VARY, header::HeaderValue::from_static("accept-encoding"));
            if let Ok(len_val) = header::HeaderValue::from_str(&gz.len().to_string()) {
                parts.headers.insert(header::CONTENT_LENGTH, len_val);
            }
            Response::from_parts(parts, axum::body::Body::from(gz))
        }
        _ => Response::from_parts(parts, axum::body::Body::from(bytes)),
    }
}

fn extract_host_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains("://") {
        crate::config::parse_origin_host(trimmed).unwrap_or_default()
    } else {
        crate::config::parse_authority_host(trimmed).unwrap_or_default()
    }
}

pub fn is_surface_subdomain_host(host_or_origin: &str) -> bool {
    let host = extract_host_name(host_or_origin);
    host.starts_with("dw-surface-") && host.ends_with(".localhost")
}

/// Routes intentionally readable without a Dotwork bearer token when `DOTWORK_AUTH_TOKEN` is set.
pub fn is_public_unauthenticated_route(method: &Method, path: &str) -> bool {
    if !matches!(*method, Method::GET | Method::HEAD) {
        return false;
    }
    path == "/api/dotwork/health"
        || path == "/api/dotwork/surface-runtime.js"
        || path == "/api/dotwork/live-bar.js"
        || path.starts_with("/api/dotwork/avatars/")
        || path == "/studio"
        || path == "/studio/"
        || path.starts_with("/studio/")
}

fn percent_decode_query_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extract optional `?token=...` query parameter (percent-decoded, used by WS/SSE/iframe requests).
pub fn extract_query_token(query: Option<&str>) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "token" {
                let decoded = percent_decode_query_value(v);
                let trimmed = decoded.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

/// Shared cross-site check: only allow `Sec-Fetch-Site: cross-site` for read-only iframe
/// navigations to isolated `dw-surface-*.localhost` hosts (and never from a disallowed `Referer`).
pub(crate) fn is_allowed_cross_site_surface_iframe(
    method: &Method,
    path: &str,
    host: Option<&str>,
    headers: &HeaderMap,
    admit_referer: impl FnOnce(&str) -> bool,
) -> bool {
    *method == Method::GET
        && host.is_some_and(is_surface_subdomain_host)
        && is_read_only_surface_route(method, path)
        && headers
            .get(header::HeaderName::from_static("sec-fetch-dest"))
            .and_then(|v| v.to_str().ok())
            == Some("iframe")
        && headers
            .get(header::HeaderName::from_static("sec-fetch-mode"))
            .and_then(|v| v.to_str().ok())
            == Some("navigate")
        && headers
            .get(header::REFERER)
            .and_then(|v| v.to_str().ok())
            .is_none_or(admit_referer)
}

/// Shared centralized bearer check invoked by both `routes::guard` and `standalone_security_middleware`.
pub(crate) fn enforce_request_bearer(
    sec: &crate::channel::ChannelSecurityConfig,
    method: &Method,
    uri: &axum::http::Uri,
    headers: &HeaderMap,
) -> Result<(), String> {
    if is_public_unauthenticated_route(method, uri.path()) {
        return Ok(());
    }
    let auth_hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    let q_tok = extract_query_token(uri.query());
    sec.verify_bearer(auth_hdr, q_tok.as_deref())
}

pub fn is_read_only_surface_route(method: &Method, path: &str) -> bool {
    if !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    if path == "/api/dotwork/surface-runtime.js" {
        return true;
    }
    let Some(rest) = path.strip_prefix("/api/dotwork/sessions/") else {
        return false;
    };
    let Some((session_id, tail)) = rest.split_once('/') else {
        return false;
    };
    if session_id.is_empty() {
        return false;
    }
    tail == "events"
        || tail.starts_with("surface/")
        || tail.starts_with("engines-esm/")
        || tail.starts_with("code-esm/")
        || tail.starts_with("assets/")
        || tail.starts_with("pc-compile/")
}

pub fn is_mutating_method(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn extract_session_id_from_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/api/dotwork/sessions/")?;
    let (sid, _) = rest.split_once('/')?;
    if sid.is_empty() { None } else { Some(sid) }
}

fn extract_referer_session_id(referer: &str) -> Option<&str> {
    let after_scheme = referer.split_once("://").map(|(_, r)| r).unwrap_or(referer);
    let path_start = after_scheme.find('/')?;
    let path = after_scheme[path_start..].split('?').next().unwrap_or("");
    extract_session_id_from_path(path)
}

/// Shared strict POST Content-Type guard invoked by both `routes::guard` and `standalone_security_middleware`.
/// Blocks browser simple-request CSRF (`text/plain`, `application/x-www-form-urlencoded`,
/// `multipart/form-data`) while admitting `application/json`, explicit binary upload/import MIME
/// types, and authenticated zero-length empty-body POSTs (no `Content-Type` + `Content-Length: 0`).
pub(crate) fn validate_post_content_type(
    method: &Method,
    path: &str,
    headers: &HeaderMap,
) -> Result<(), &'static str> {
    if *method != Method::POST {
        return Ok(());
    }
    let raw_ct = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
    if raw_ct.is_none() {
        let zero_len = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            == Some("0");
        if zero_len {
            return Ok(());
        }
    }
    let ct = raw_ct.unwrap_or("");
    let essence = ct.split(';').next().unwrap_or("").trim();
    let is_binary_import = path.ends_with("/import-dotwork");
    let is_binary_upload = path.ends_with("/blobs") || path.ends_with("/avatars");
    let is_safe_blob_ct = matches!(
        essence.to_ascii_lowercase().as_str(),
        "application/octet-stream"
            | "image/png"
            | "image/jpeg"
            | "image/webp"
            | "image/gif"
            | "application/pdf"
            | "audio/mpeg"
            | "audio/wav"
            | "video/mp4"
    );
    let ok_type = essence.eq_ignore_ascii_case("application/json")
        || (is_binary_import && essence.eq_ignore_ascii_case("application/octet-stream"))
        || (is_binary_upload && is_safe_blob_ct);
    if !ok_type {
        return Err("Send the body as Content-Type: application/json.");
    }
    Ok(())
}

/// Shared security response headers attached by both `routes::guard` and `standalone_security_middleware`.
pub(crate) fn attach_security_headers(headers: &mut HeaderMap) {
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

/// Single unified HTTP security gate shared by `routes::guard` (full server) and
/// `standalone_security_middleware` (embedded/Tauri/standalone router).
///
/// Enforces Host (DNS-rebinding), Origin allowlist, Sec-Fetch-Site cross-site refusal,
/// bearer token auth (when `sec` is provided), and strict POST Content-Type validation.
pub(crate) fn check_http_security_gate<H, O>(
    method: &Method,
    uri: &axum::http::Uri,
    headers: &HeaderMap,
    sec: Option<&crate::channel::ChannelSecurityConfig>,
    allow_null_origin_on_readonly: bool,
    validate_host: H,
    admits_origin: O,
) -> Option<(StatusCode, &'static str, String)>
where
    H: FnOnce(Option<&str>) -> Result<(), String>,
    O: Fn(&str) -> bool,
{
    let host_hdr = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| uri.authority().map(|a| a.as_str()));
    if let Err(err) = validate_host(host_hdr) {
        return Some((StatusCode::FORBIDDEN, "denied", err));
    }
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let null_allowed =
            allow_null_origin_on_readonly && origin.eq_ignore_ascii_case("null") && !is_mutating_method(method);
        if !null_allowed && !admits_origin(origin) {
            return Some((
                StatusCode::FORBIDDEN,
                "denied",
                format!("Rejected disallowed Origin \"{origin}\"."),
            ));
        }
    }
    let sec_fetch_site = headers
        .get(header::HeaderName::from_static("sec-fetch-site"))
        .and_then(|v| v.to_str().ok());
    if sec_fetch_site == Some("cross-site")
        && !is_allowed_cross_site_surface_iframe(
            method,
            uri.path(),
            host_hdr,
            headers,
            |referer| {
                // Extract exact `scheme://authority` origin from full Referer URL so allowlists
                // match exact origins (never vulnerable to `https://ok.com.evil.com` prefix bugs).
                let origin_part = if let Some((scheme, rest)) = referer.split_once("://") {
                    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
                    format!("{scheme}://{authority}")
                } else {
                    referer.to_string()
                };
                admits_origin(&origin_part)
            },
        )
    {
        return Some((
            StatusCode::FORBIDDEN,
            "denied",
            "This server refuses cross-site requests.".to_string(),
        ));
    }
    if let Some(sec_cfg) = sec {
        if let Err(err) = enforce_request_bearer(sec_cfg, method, uri, headers) {
            return Some((StatusCode::UNAUTHORIZED, "unauthorized", err));
        }
    }
    if let Err(msg) = validate_post_content_type(method, uri.path(), headers) {
        return Some((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "bad_request",
            msg.to_string(),
        ));
    }
    None
}

async fn standalone_security_middleware(
    request: axum::extract::Request,
    next: axum::middleware::Next,
    store: Arc<SessionStore>,
    extra_origins: Arc<Vec<String>>,
) -> Response {
    let sec = store.security_config();
    let admits_origin = |o: &str| -> bool {
        is_loopback_origin(o)
            || sec
                .allowed_origins
                .iter()
                .any(|a| a.eq_ignore_ascii_case(o))
            || extra_origins
                .iter()
                .any(|a| a == "*" || a.eq_ignore_ascii_case(o))
    };
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let allowed_origin = origin.as_deref().filter(|o| admits_origin(o));

    if request.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        attach_cors(resp.headers_mut(), allowed_origin);
        return resp;
    }

    let mut resp = match check_http_security_gate(
        request.method(),
        request.uri(),
        request.headers(),
        Some(&sec),
        true,
        |h| sec.validate_host(h),
        &admits_origin,
    ) {
        Some((status, _code, msg)) => err_json(status, msg),
        None => next.run(request).await,
    };
    attach_cors(resp.headers_mut(), allowed_origin);
    attach_security_headers(resp.headers_mut());
    resp
}

async fn surface_host_isolation_middleware(
    request: axum::extract::Request,
    next: axum::middleware::Next,
    store: Arc<SessionStore>,
) -> Response {
    let host_header = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::trim);
    let host_is_surface = host_header.map(is_surface_subdomain_host).unwrap_or(false);
    let origin_header = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim);
    let origin_is_surface = origin_header.map(is_surface_subdomain_host).unwrap_or(false);
    let origin_is_null = origin_header
        .map(|o| o.eq_ignore_ascii_case("null"))
        .unwrap_or(false);

    if origin_is_null && is_mutating_method(request.method()) {
        return err_json(
            StatusCode::FORBIDDEN,
            "Sandboxed null origins may not invoke mutating session or workspace routes.",
        );
    }

    if host_is_surface || origin_is_surface {
        if !is_read_only_surface_route(request.method(), request.uri().path()) {
            return err_json(
                StatusCode::FORBIDDEN,
                "Isolated surface origins may only access read-only surface, ESM, asset, and event routes.",
            );
        }
        // Server-bound `dw-surface-<token>.localhost` -> `session_id` isolation (immune to
        // `Referrer-Policy: no-referrer` stripping the `Referer` header).
        let surface_host = if origin_is_surface {
            origin_header.map(extract_host_name).unwrap_or_default()
        } else {
            host_header.map(extract_host_name).unwrap_or_default()
        };
        if let Some(target_sid) = extract_session_id_from_path(request.uri().path()) {
            let is_surface_doc = request
                .uri()
                .path()
                .strip_prefix(&format!("/api/dotwork/sessions/{target_sid}/"))
                .is_some_and(|tail| tail.starts_with("surface/"));
            if is_surface_doc {
                if let Err(msg) = store.bind_surface_host(&surface_host, target_sid) {
                    return err_json(StatusCode::FORBIDDEN, msg);
                }
            } else if let Err(msg) = store.check_surface_host_session(&surface_host, target_sid) {
                return err_json(StatusCode::FORBIDDEN, msg);
            }
            // Defense-in-depth Referer check when present.
            if let Some(referer) = request
                .headers()
                .get(header::REFERER)
                .and_then(|v| v.to_str().ok())
            {
                if is_surface_subdomain_host(referer) {
                    if let Some(ref_sid) = extract_referer_session_id(referer) {
                        if ref_sid != target_sid {
                            return err_json(
                                StatusCode::FORBIDDEN,
                                "Isolated surface origin may not read resources from another session.",
                            );
                        }
                    }
                }
            }
        }
    }

    next.run(request).await
}

pub fn is_loopback_origin(origin: &str) -> bool {
    let Ok(host) = crate::config::parse_origin_host(origin) else {
        return false;
    };
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == "tauri.localhost"
        || host.ends_with(".localhost")
}

pub fn attach_cors(headers: &mut HeaderMap, origin: Option<&str>) {
    if let Some(o) = origin {
        if let Ok(val) = HeaderValue::from_str(o) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
            );
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("Content-Type, Authorization, X-Dotwork-Filename, X-Dotwork-Window, Mcp-Session-Id"),
            );
            headers.insert(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                HeaderValue::from_static("Mcp-Session-Id"),
            );
        }
    }
}

fn ok_json(val: Value) -> Response {
    (StatusCode::OK, Json(val)).into_response()
}

fn err_json(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "ok": false, "error": msg.into() }))).into_response()
}

async fn standalone_health(State(store): State<Arc<SessionStore>>) -> Response {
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

fn studio_asset_content_type(path: &std::path::Path) -> &'static str {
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

async fn studio_redirect(uri: axum::http::Uri) -> Response {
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

fn serve_studio_file(store: &SessionStore, rel: &str) -> Response {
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

async fn studio_index(State(store): State<Arc<SessionStore>>) -> Response {
    serve_studio_file(&store, "")
}

async fn studio_asset(
    State(store): State<Arc<SessionStore>>,
    Path(path): Path<String>,
) -> Response {
    serve_studio_file(&store, &path)
}

async fn capabilities(State(store): State<Arc<SessionStore>>) -> Response {
    ok_json(json!({ "ok": true, "capabilities": store.capabilities() }))
}

async fn list_target_schemas() -> Response {
    let reg = dotwork_paperclip::dotwork_schema_registry();
    ok_json(json!({ "ok": true, "schemas": reg.list() }))
}

async fn list_engines() -> Response {
    let reg = dotwork_paperclip::dotwork_engine_registry();
    ok_json(json!({ "ok": true, "engines": reg.capabilities_list() }))
}

async fn list_sessions(State(store): State<Arc<SessionStore>>) -> Response {
    ok_json(json!({ "ok": true, "sessions": store.list_sessions() }))
}

async fn open_session(State(store): State<Arc<SessionStore>>, body: Bytes) -> Response {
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

async fn get_snapshot(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.snapshot(&id) {
        Ok((rev, snapshot)) => ok_json(json!({ "ok": true, "sessionId": id, "rev": rev, "snapshot": snapshot })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

#[derive(Debug, Deserialize, Default)]
struct AssetQuery {
    #[serde(default, rename = "beatId")]
    beat_id: Option<String>,
}

async fn get_session_asset(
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

async fn close_session(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.close_session(&id) {
        Ok(()) => ok_json(json!({ "ok": true })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn dispatch_command(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(command) = val.get("command").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"command\" field.");
    };
    let params = val.get("params").cloned().unwrap_or_else(|| json!({}));
    let origin = val.get("origin").and_then(Value::as_str).unwrap_or("designer");
    let expected = val.get("expectedRev").and_then(Value::as_u64);

    match store.dispatch_command(&id, command, &params, origin, expected) {
        Ok((rev, snapshot)) => ok_json(json!({ "ok": true, "sessionId": id, "rev": rev, "snapshot": snapshot })),
        Err(e) => err_json(StatusCode::OK, e),
    }
}

async fn import_dotwork(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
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

async fn export_dotwork(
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

async fn export_media(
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

async fn export_dotproj(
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

async fn post_upsert_ui_slices(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let req: crate::UpsertUiSlicesRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return err_json(
                StatusCode::BAD_REQUEST,
                format!("Invalid UpsertUiSlicesRequest JSON: {e}"),
            )
        }
    };
    let actor = crate::Actor::new("agent:ui-slices", crate::ParticipantKind::Agent, "UI Slices");
    match store.upsert_ui_slices(&id, req, actor) {
        Ok(outcome) => ok_json(json!({
            "ok": true,
            "result": outcome,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn post_shotgun(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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

async fn post_shotgun_cancel(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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

async fn designer_turn(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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

async fn designer_steer(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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

async fn designer_cancel(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match store.cancel_designer_turn(&id) {
        Ok(out) => ok_json(out),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn get_history(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.history(&id) {
        Ok(hist) => ok_json(json!({ "ok": true, "history": hist })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn undo_history(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.undo(&id) {
        Ok((cp, snapshot)) => ok_json(json!({
            "ok": true,
            "restored": cp,
            "snapshot": snapshot,
        })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn redo_history(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
    match store.redo(&id) {
        Ok((cp, snapshot)) => ok_json(json!({
            "ok": true,
            "restored": cp,
            "snapshot": snapshot,
        })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn restore_history(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let checkpoint_id = val.get("checkpointId").and_then(Value::as_str);
    let cursor = val
        .get("cursor")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    match store.restore_history(&id, checkpoint_id, cursor) {
        Ok((cp, snapshot)) => ok_json(json!({
            "ok": true,
            "restored": cp,
            "snapshot": snapshot,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn get_history_beats(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match store.history_beats(&id) {
        Ok(data) => ok_json(json!({ "ok": true, "dag": data })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

#[derive(Debug, Deserialize, Default)]
struct HistoryBlobQuery {
    #[serde(default)]
    name: Option<String>,
}

async fn get_history_blob(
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

async fn post_history_tape(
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

async fn post_history_element_beats(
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
    let ref_name = val.get("refName").and_then(Value::as_str);
    match store.history_element_beats_on_ref(&id, file, element_id, ref_name) {
        Ok(beat_ids) => ok_json(json!({ "ok": true, "beatIds": beat_ids })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn post_history_element_preview(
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

async fn post_history_create_take(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(ref_name) = val.get("refName").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `refName`.");
    };
    let from_beat_id = val.get("fromBeatId").and_then(Value::as_str);
    match store.history_create_take(&id, ref_name, from_beat_id) {
        Ok(res) => ok_json(json!({ "ok": true, "take": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn delete_history_take(
    State(store): State<Arc<SessionStore>>,
    Path((id, ref_name)): Path<(String, String)>,
) -> Response {
    match store.history_delete_take(&id, &ref_name) {
        Ok(res) => ok_json(json!({ "ok": true, "take": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn post_history_commit_take(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(ref_name) = val.get("refName").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing `refName`.");
    };
    let external_ref = val
        .get("externalRef")
        .and_then(Value::as_str)
        .map(str::to_string);
    let tx = match crate::workspace_store::parse_workspace_tx_from_json(&val, "agent", "ai") {
        Ok(t) => t,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
    match store.history_commit_on_take(&id, ref_name, tx, external_ref) {
        Ok(res) => ok_json(json!({ "ok": true, "commit": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn post_history_take_overlap(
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

async fn post_history_prepare(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let target_ref = val.get("targetRef").and_then(Value::as_str);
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

async fn post_history_apply(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let target_ref = val.get("targetRef").and_then(Value::as_str);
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
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("designer");
    let label = val
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("Apply history commit");
    let allow_warnings = val
        .get("allowWarnings")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match store.history_apply(&id, target_ref, &picks, author, label, allow_warnings) {
        Ok(res) => ok_json(json!({ "ok": true, "applied": res })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn post_history_bookmark(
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

async fn post_history_note(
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
    let Some(text) = val
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return err_json(StatusCode::BAD_REQUEST, "Missing non-empty `text`.");
    };
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("designer")
        .to_string();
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

async fn post_history_compile_beat(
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

async fn post_history_import_git(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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

async fn list_workspace_docs(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match store.list_workspace_docs(&id) {
        Ok(docs) => ok_json(json!({ "ok": true, "docs": docs })),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn read_workspace_doc(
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

async fn apply_workspace_tx(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let tx = match crate::workspace_store::parse_workspace_tx_from_json(&val, "designer", "user") {
        Ok(t) => t,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, e),
    };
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

async fn run_vision(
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

async fn session_events(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = store.subscribe();
    let ready_id = id.clone();
    let ready = stream::once(async move {
        Ok(Event::default().data(json!({ "type": "ready", "sessionId": ready_id }).to_string()))
    });
    let filter_id = id;
    let updates = stream::unfold(rx, move |mut rx| {
        let filter_id = filter_id.clone();
        async move {
            loop {
                match rx.recv().await {
                    Ok(ev) if ev.session_id == filter_id => {
                        let data = serde_json::to_string(&ev).unwrap_or_default();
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
    Sse::new(ready.chain(updates)).keep_alive(KeepAlive::default())
}

#[derive(Debug, Default, Deserialize)]
struct WsAuthQuery {
    #[serde(default)]
    token: Option<String>,
}

fn verify_ws_handshake(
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

async fn session_ws(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<WsAuthQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(resp) = verify_ws_handshake(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    ws.on_upgrade(move |socket| drive_session_ws(socket, store, id))
}

static NEXT_WS_PARTICIPANT: AtomicU64 = AtomicU64::new(1);

async fn drive_session_ws(mut socket: WebSocket, store: Arc<SessionStore>, session_id: String) {
    let ws_num = NEXT_WS_PARTICIPANT.fetch_add(1, Ordering::Relaxed);
    let participant_id = format!("ws:human-{ws_num}");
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
                        let text = serde_json::to_string(&ev).unwrap_or_default();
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
                            let cmd = req.get("command").and_then(Value::as_str).unwrap_or("");
                            let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                            let origin = req.get("origin").and_then(Value::as_str).unwrap_or("designer");
                            let expected = req.get("expectedRev").and_then(Value::as_u64);
                            let reply = match store.dispatch_command(&session_id, cmd, &params, origin, expected) {
                                Ok((rev, snapshot)) => json!({ "type": "reply", "id": req_id, "ok": true, "rev": rev, "snapshot": snapshot }),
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
}

async fn bridge_ws(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<WsAuthQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(resp) = verify_ws_handshake(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    ws.on_upgrade(move |socket| drive_bridge_ws(socket, store))
}

async fn drive_bridge_ws(mut socket: WebSocket, store: Arc<SessionStore>) {
    let mut active_streams: std::collections::HashMap<
        (String, String, String),
        crate::reconciler::Actor,
    > = std::collections::HashMap::new();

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
                let session_id = req
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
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
                let actor = crate::reconciler::Actor::from_origin(origin);
                let sid_opt = req
                    .get("streamId")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let base_rev = req
                    .get("baseRev")
                    .and_then(Value::as_u64)
                    .filter(|v| *v > 0);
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
                            active_streams.insert(key, actor);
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
            "refactor_pc" => {
                let session_id = req
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let op_val = req.get("op").cloned().unwrap_or(Value::Null);
                let op_res: Result<paperclip::GraphMutationOp, String> =
                    serde_json::from_value(op_val).map_err(|e| format!("Invalid op: {e}"));
                let origin = req
                    .get("origin")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("lsp");
                let actor = crate::reconciler::Actor::from_origin(origin);
                let expected_rev = req
                    .get("expectedRev")
                    .and_then(Value::as_u64)
                    .filter(|v| *v > 0);
                let dry_run = req.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
                let include_snapshot = req
                    .get("includeSnapshot")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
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
            _ => {
                let session_id = req
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let cmd = req.get("command").and_then(Value::as_str).unwrap_or("");
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                let origin = req.get("origin").and_then(Value::as_str).unwrap_or("designer");
                let expected = req.get("expectedRev").and_then(Value::as_u64);
                match store.dispatch_command(&session_id, cmd, &params, origin, expected) {
                    Ok((rev, snapshot)) => json!({ "type": "reply", "id": req_id, "ok": true, "rev": rev, "snapshot": snapshot }),
                    Err(error) => json!({ "type": "reply", "id": req_id, "ok": false, "error": error }),
                }
            }
        };
        if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
            break;
        }
    }

    // Abort any uncommitted ephemeral stream buffers when the LSP/client disconnects cleanly
    for ((session_id, path, stream_id), actor) in active_streams {
        let store_c = store.clone();
        let _ = tokio::task::spawn_blocking(move || {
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
        })
        .await;
    }
}

async fn list_gallery_projects(State(store): State<Arc<SessionStore>>) -> Response {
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
struct McpQuery {
    #[serde(default)]
    profile: Option<String>,
    #[serde(default)]
    session_id: Option<String>,
}

/// Streamable HTTP MCP `GET /mcp` SSE push channel.
/// Streams unsolicited JSON-RPC 2.0 `notifications/dotwork/inbox` notifications whenever a human
/// posts a Room message/pin, draws a doodle, or the dev app emits a runtime error — enabling
/// zero-polling reactive agent wake-up over both HTTP MCP and `dotwork mcp --url` stdio bridges.
async fn mcp_sse(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<McpQuery>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let rx = store.subscribe();
    let filter_sid = query
        .session_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let ready = stream::once(async move {
        Ok(Event::default().comment("dotwork-mcp-sse-ready"))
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
                        let push_worthy = matches!(
                            ev.event_type.as_str(),
                            "room_message"
                                | "room_message_appended"
                                | "room_thread_created"
                                | "doodle_updated"
                                | "runtime_error"
                                | "live_draft_pin_started"
                        );
                        if !push_worthy {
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
    Sse::new(ready.chain(updates)).keep_alive(KeepAlive::default())
}

async fn mcp_rpc(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<McpQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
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

    let mut issued_sid: Option<String> = None;
    let session_client_name = if method == "initialize" {
        let client_name = val
            .get("params")
            .and_then(|p| p.get("clientInfo"))
            .and_then(|c| c.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let sid = incoming_sid.clone().unwrap_or_else(|| {
            let n = NEXT_MCP_SESSION_ID.fetch_add(1, Ordering::Relaxed);
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            format!("mcp-sess-{ts:x}-{}-{n}", std::process::id())
        });
        if let Some(ref name) = client_name {
            store.register_mcp_client(sid.clone(), name.clone());
        }
        issued_sid = Some(sid);
        client_name
    } else {
        incoming_sid
            .as_deref()
            .and_then(|sid| store.mcp_client_name(sid))
    };

    let effective_mcp_sid = issued_sid.as_deref().or(incoming_sid.as_deref());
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
    let verified_proxy = crate::channel_routes::resolve_verified_proxy_principal(&headers);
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

async fn list_sources(State(store): State<Arc<SessionStore>>, Path(id): Path<String>) -> Response {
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

async fn ingest_sources(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("designer")
        .to_string();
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

async fn set_source_role(
    State(store): State<Arc<SessionStore>>,
    Path((id, source_id)): Path<(String, String)>,
    body: Bytes,
) -> Response {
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

async fn get_source_file(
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

async fn synthesize_style(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(style_id) = val.get("styleId").and_then(Value::as_str).map(str::to_string) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"styleId\" field.");
    };
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("designer")
        .to_string();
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
struct ListPcFilesQuery {
    include_files: Option<String>,
}

async fn list_pc_files(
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
struct PcOutlineQuery {
    entry: Option<String>,
    focus: Option<String>,
    max_depth: Option<usize>,
    include_styles: Option<bool>,
    include_args: Option<bool>,
}

async fn get_pc_outline(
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
struct PcInterfaceQuery {
    entry: Option<String>,
}

#[derive(Deserialize)]
struct PcCompileQuery {
    entry: Option<String>,
    target: Option<String>,
    package: Option<String>,
}

async fn get_pc_compile(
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

async fn get_pc_interface(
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

async fn eval_pc_node(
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
struct PcInspectQuery {
    entry: Option<String>,
    virt_id: String,
    variants: Option<String>,
    appearance: Option<String>,
    text_scale: Option<String>,
    contrast: Option<String>,
    reduced_motion: Option<bool>,
    reduced_transparency: Option<bool>,
    layout_direction: Option<String>,
    device_class: Option<String>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    theme_seed: Option<String>,
}

async fn inspect_pc_node(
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
struct PcInspectStyleQuery {
    entry: Option<String>,
    file: String,
    name: String,
    variants: Option<String>,
}

async fn inspect_pc_style_mixin(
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

async fn override_pc_slot(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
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
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("designer");
    match store.pc_override_slot_with_fallback(&id, entry, instance_id, slot_name, author) {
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

async fn create_canvas_pc(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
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
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("designer");
    match store.create_canvas_pc(&id, target, name, author) {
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

async fn read_pc_file(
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

async fn write_pc_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(content) = val.get("content").and_then(Value::as_str).map(str::to_string) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"content\" field.");
    };
    let author = val
        .get("author")
        .and_then(Value::as_str)
        .unwrap_or("designer")
        .to_string();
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

async fn compile_pc_file(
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
struct SurfaceQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    parent_origin: Option<String>,
    #[serde(default)]
    token: Option<String>,
}

async fn serve_surface_runtime_js() -> Response {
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

const LIVE_BAR_JS: &str = include_str!("../assets/live-bar.js");

async fn serve_live_bar_js() -> Response {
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
struct LiveDraftRefQuery {
    #[serde(default, alias = "ref")]
    ref_name: Option<String>,
    #[serde(default)]
    path: Option<String>,
}

async fn get_live_draft_manifest(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftRefQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    store
        .live_draft_manifest(&id, query.ref_name.as_deref())
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

async fn get_live_draft_source_map(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftRefQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    store
        .live_draft_source_map(&id, query.ref_name.as_deref())
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiveDraftCompilePcRequest {
    pc_path: String,
    #[serde(default, alias = "ref")]
    ref_name: Option<String>,
    #[serde(default)]
    css_import_path: Option<String>,
    #[serde(default = "default_true")]
    emit_dev_provenance: bool,
    #[serde(default)]
    token_prefix: Option<String>,
}

fn default_true() -> bool {
    true
}

async fn post_live_draft_compile_pc(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<LiveDraftCompilePcRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    store
        .live_draft_compile_pc(
            &id,
            &body.pc_path,
            body.ref_name.as_deref(),
            body.css_import_path.as_deref(),
            body.emit_dev_provenance,
            body.token_prefix.as_deref(),
        )
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

async fn get_live_draft_file(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(query): Query<LiveDraftRefQuery>,
) -> Response {
    let Some(path) = query.path.as_deref().filter(|p| !p.trim().is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Missing `path` query parameter." })),
        )
            .into_response();
    };
    match store.live_draft_read_file(&id, path, query.ref_name.as_deref()) {
        Ok(Some((bytes, media_type, sha256))) => {
            let mut resp = Response::new(axum::body::Body::from(bytes));
            *resp.status_mut() = StatusCode::OK;
            if let Ok(val) = HeaderValue::from_str(&media_type) {
                resp.headers_mut().insert(header::CONTENT_TYPE, val);
            }
            if let Ok(val) = HeaderValue::from_str(&sha256) {
                resp.headers_mut()
                    .insert(header::HeaderName::from_static("x-dotwork-sha256"), val);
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
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiveDraftStageWrite {
    path: String,
    content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiveDraftStageRequest {
    #[serde(default, alias = "ref")]
    ref_name: Option<String>,
    #[serde(default)]
    writes: Vec<LiveDraftStageWrite>,
    #[serde(default)]
    deletes: Vec<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    requested_scope: Option<crate::history_engine::RequestedScope>,
}

async fn post_live_draft_stage(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<LiveDraftStageRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let writes: Vec<(String, String)> = body
        .writes
        .into_iter()
        .map(|w| (w.path, w.content))
        .collect();
    store
        .live_draft_stage_files(
            &id,
            body.ref_name.as_deref(),
            writes,
            body.deletes,
            body.author.as_deref().unwrap_or("live-bar"),
            body.label.as_deref().unwrap_or("Live draft edit"),
            body.requested_scope.as_ref(),
        )
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct LiveDraftPrepareRequest {
    #[serde(default, alias = "ref")]
    ref_name: Option<String>,
    #[serde(default)]
    strategy: Option<crate::sessions::LiveDraftStrategyInput>,
    #[serde(default)]
    requested_scope: Option<crate::history_engine::RequestedScope>,
}

async fn post_live_draft_prepare(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<LiveDraftPrepareRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    store
        .live_draft_prepare(
            &id,
            body.ref_name.as_deref(),
            body.strategy.as_ref(),
            body.requested_scope.as_ref(),
        )
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct LiveDraftSaveRequest {
    #[serde(default, alias = "ref")]
    ref_name: Option<String>,
    #[serde(default)]
    strategy: Option<crate::sessions::LiveDraftStrategyInput>,
    #[serde(default)]
    allow_warnings: bool,
    #[serde(default = "default_true")]
    regenerate_compiled: bool,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    label: Option<String>,
}

async fn post_live_draft_save(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<LiveDraftSaveRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    store
        .live_draft_save(
            &id,
            body.ref_name.as_deref(),
            body.strategy.as_ref(),
            body.allow_warnings,
            body.regenerate_compiled,
            body.author.as_deref().unwrap_or("live-bar"),
            body.label.as_deref().unwrap_or("Save live design bar draft"),
        )
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct LiveDraftDiscardRequest {
    #[serde(default, alias = "ref")]
    ref_name: Option<String>,
}

async fn post_live_draft_discard(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<LiveDraftDiscardRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    store
        .live_draft_discard(&id, body.ref_name.as_deref())
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LiveDraftPinTurnRequest {
    prompt: String,
    #[serde(default)]
    target: crate::sessions::LivePinTarget,
    #[serde(default, alias = "ref")]
    ref_name: Option<String>,
    #[serde(default)]
    screenshot_base64: Option<String>,
    #[serde(default)]
    author: Option<String>,
}

async fn post_live_draft_pin_turn(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    proxy: Option<axum::Extension<collab_guard::ProxyPrincipal>>,
    Json(body): Json<LiveDraftPinTurnRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // Derive author strictly from transport/proxy principal — never trust untrusted JSON body `author`.
    let transport_author = proxy
        .as_ref()
        .and_then(|axum::Extension(p)| {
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
    let _ = &body.author;
    store
        .live_draft_pin_turn(
            &id,
            &body.prompt,
            body.target,
            body.ref_name.as_deref(),
            body.screenshot_base64,
            Some(&transport_author),
        )
        .await
        .map(Json)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))))
}

async fn serve_session_surface(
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
struct NativePreviewQuery {
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    scale: Option<f64>,
    #[serde(default)]
    color_scheme: Option<String>,
    #[serde(default, rename = "beatId")]
    beat_id: Option<String>,
    #[serde(default, rename = "spliceElement")]
    splice_element: Option<String>,
    #[serde(default, rename = "spliceFile")]
    splice_file: Option<String>,
    #[serde(default)]
    token: Option<String>,
    /// Optional SwiftUI preview runtime mode (`"auto"` | `"macos"` | `"ios-simulator"`).
    #[serde(default)]
    mode: Option<String>,
}

async fn serve_surface_stream(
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
    let client_identity = crate::channel_routes::resolve_verified_proxy_principal(&headers)
        .map(crate::surface_runner::RunnerClientIdentity::from_proxy)
        .unwrap_or_default();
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

async fn serve_native_preview(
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

async fn stream_pc_chunk(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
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
    let author = val.get("author").and_then(Value::as_str).unwrap_or("stream");
    match store.stream_pc_chunk(&id, path, mode, chunk, author) {
        Ok(result) => ok_json(result),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn validate_pc_workspace(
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

async fn list_code_files(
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

async fn read_code_file(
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

async fn write_code_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(content) = val.get("content").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"content\" field.");
    };
    match store.write_code_file(&id, &path, content) {
        Ok(res) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "result": res,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Debug, Deserialize, Default)]
struct CodeBundleQuery {
    #[serde(default, rename = "beatId")]
    beat_id: Option<String>,
    #[serde(default)]
    h: Option<String>,
}

async fn serve_code_esm(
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

async fn list_session_engines(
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

async fn read_engine_file(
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

async fn write_engine_file(
    State(store): State<Arc<SessionStore>>,
    Path((id, path)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("Invalid JSON: {e}")),
    };
    let Some(content) = val.get("content").and_then(Value::as_str) else {
        return err_json(StatusCode::BAD_REQUEST, "Missing \"content\" field.");
    };
    match store.write_engine_file(&id, &path, content) {
        Ok(res) => ok_json(json!({
            "ok": true,
            "sessionId": id,
            "result": res,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, e),
    }
}

async fn serve_engine_esm(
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
struct BriefQuery {
    #[serde(default)]
    focus: Option<String>,
    #[serde(default)]
    max_chars: Option<usize>,
    #[serde(default)]
    include_preview: Option<bool>,
}

async fn get_session_brief(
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

fn resolve_standards_root(store: &SessionStore, session_id: Option<&str>) -> Option<PathBuf> {
    if let Some(sid) = session_id {
        if let Some(root) = store.session_workspace_root(sid) {
            return Some(root);
        }
    }
    store.allowed_roots().into_iter().next()
}

fn read_standards_payload(root: &std::path::Path) -> Value {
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
fn upsert_paperclip_lint_toml_section(existing: &str, new_section: &str) -> String {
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

fn write_standards_for_root(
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
    let existing_text = std::fs::read_to_string(&toml_path).unwrap_or_default();
    let snippet = standards.to_toml_snippet();
    let updated_text = upsert_paperclip_lint_toml_section(&existing_text, &snippet);
    if let Err(e) = std::fs::write(&toml_path, &updated_text) {
        return err_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to write {}: {e}", toml_path.display()),
        );
    }
    ok_json(read_standards_payload(root))
}

async fn get_session_standards(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> Response {
    match resolve_standards_root(&store, Some(&id)) {
        Some(root) => ok_json(read_standards_payload(&root)),
        None => err_json(StatusCode::NOT_FOUND, format!("No workspace root for session `{id}`.")),
    }
}

async fn update_session_standards(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    match resolve_standards_root(&store, Some(&id)) {
        Some(root) => write_standards_for_root(&store, &root, &body),
        None => err_json(StatusCode::NOT_FOUND, format!("No workspace root for session `{id}`.")),
    }
}

async fn get_workspace_standards(State(store): State<Arc<SessionStore>>) -> Response {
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

async fn update_workspace_standards(
    State(store): State<Arc<SessionStore>>,
    body: Bytes,
) -> Response {
    match resolve_standards_root(&store, None) {
        Some(root) => write_standards_for_root(&store, &root, &body),
        None => err_json(StatusCode::BAD_REQUEST, "No writable workspace root configured."),
    }
}

async fn simulate_session_input(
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

async fn paint_session_asset(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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
struct FeedbackListQuery {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

async fn list_feedback(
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

async fn submit_feedback(State(store): State<Arc<SessionStore>>, body: Bytes) -> Response {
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

async fn update_feedback_status(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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

async fn file_feedback_github(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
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

async fn feedback_events(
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
struct LiveRoomThreadsParams {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    since: Option<String>,
}

#[derive(Deserialize)]
struct LiveRoomMessagesParams {
    #[serde(default, alias = "threadId")]
    thread_id: Option<String>,
    #[serde(default)]
    since: Option<String>,
}

fn parse_thread_status_opt(raw: Option<&str>) -> Option<crate::room::ThreadStatus> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("open") => Some(crate::room::ThreadStatus::Open),
        Some("resolved") => Some(crate::room::ThreadStatus::Resolved),
        _ => None,
    }
}

async fn live_session_room_threads(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveRoomThreadsParams>,
    headers: HeaderMap,
) -> Response {
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let view = crate::live_views::room_threads_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::RoomThreadsQuery {
            session_id: id,
            status: parse_thread_status_opt(params.status.as_deref()),
        },
        since,
        &headers,
    )
    .await
}

async fn live_session_room_messages(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveRoomMessagesParams>,
    headers: HeaderMap,
) -> Response {
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let view = crate::live_views::room_messages_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::RoomMessagesQuery {
            session_id: id,
            thread_id: params.thread_id.filter(|s| !s.trim().is_empty()),
        },
        since,
        &headers,
    )
    .await
}

async fn list_room_threads(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveRoomThreadsParams>,
) -> impl IntoResponse {
    match store.list_room_threads(&id, parse_thread_status_opt(params.status.as_deref())) {
        Ok(threads) => (StatusCode::OK, Json(json!({ "ok": true, "threads": threads }))),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "ok": false, "error": e }))),
    }
}

async fn create_room_thread(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let ctx = crate::room::CallContext::local_human();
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
    match store.create_room_thread(&id, thread_id, anchor, ctx.actor, text, message_id) {
        Ok((thread, message)) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "thread": thread, "message": message })),
        ),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))),
    }
}

async fn list_room_messages(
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

async fn post_room_message(
    State(store): State<Arc<SessionStore>>,
    Path((id, thread_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let ctx = crate::room::CallContext::local_human();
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
        ctx.actor,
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

async fn claim_room_thread(
    State(store): State<Arc<SessionStore>>,
    Path((id, thread_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let ctx = crate::room::CallContext::local_human();
    let ttl_ms = body.get("ttlMs").and_then(Value::as_u64).unwrap_or(60_000);
    match store.claim_room_thread(&id, &thread_id, &ctx.actor, ttl_ms) {
        Ok(lease) => (StatusCode::OK, Json(json!({ "ok": true, "lease": lease }))),
        Err(e) => (StatusCode::CONFLICT, Json(json!({ "ok": false, "error": e }))),
    }
}

async fn resolve_room_thread(
    State(store): State<Arc<SessionStore>>,
    Path((id, thread_id)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let ctx = crate::room::CallContext::local_human();
    let status = parse_thread_status_opt(body.get("status").and_then(Value::as_str))
        .unwrap_or(crate::room::ThreadStatus::Resolved);
    let expected_version = body.get("expectedVersion").and_then(Value::as_u64);
    let lease_token = body.get("leaseToken").and_then(Value::as_u64);
    match store.resolve_room_thread(&id, &thread_id, &ctx.actor, status, expected_version, lease_token) {
        Ok(thread) => (StatusCode::OK, Json(json!({ "ok": true, "thread": thread }))),
        Err(e) => (StatusCode::CONFLICT, Json(json!({ "ok": false, "error": e }))),
    }
}

#[derive(Deserialize)]
struct LiveConversationParams {
    #[serde(default)]
    thread: Option<String>,
    #[serde(default)]
    since: Option<String>,
}

async fn live_session_conversation(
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
    let view = crate::live_views::conversation_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::ConversationQuery {
            session_id: id,
            thread,
        },
        since,
        &headers,
    )
    .await
}

#[derive(Deserialize)]
struct LiveSinceParams {
    #[serde(default)]
    since: Option<String>,
}

async fn live_session_staging(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Query(params): Query<LiveSinceParams>,
    headers: HeaderMap,
) -> Response {
    let since = params
        .since
        .filter(|s| !s.trim().is_empty())
        .map(live_view::Cursor);
    let view = crate::live_views::staging_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::StagingQuery { session_id: id },
        since,
        &headers,
    )
    .await
}

#[derive(Deserialize)]
struct LivePcTreeParams {
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    since: Option<String>,
}

async fn live_session_pc_tree(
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
    let view = crate::live_views::pc_tree_live_view(store);
    crate::live_views::deliver_live_view(
        view,
        crate::live_views::PcTreeQuery {
            session_id: id,
            entry,
        },
        since,
        &headers,
    )
    .await
}

#[derive(Deserialize)]
struct LiveFeedbackParams {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    since: Option<String>,
}

async fn live_feedback_queue(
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
struct RuntimeErrorBody {
    #[serde(default)]
    kind: String,
    message: String,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    line: Option<u32>,
    #[serde(default)]
    col: Option<u32>,
    #[serde(default)]
    stack: Option<String>,
}

async fn get_runtime_errors(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let errors = store.recent_runtime_errors(&id, 20);
    (StatusCode::OK, Json(json!({ "ok": true, "runtimeErrors": errors })))
}

async fn post_runtime_error(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    Json(body): Json<RuntimeErrorBody>,
) -> impl IntoResponse {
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

async fn delete_runtime_errors(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match store.clear_runtime_errors(&id) {
        Ok(cleared) => (StatusCode::OK, Json(json!({ "ok": true, "cleared": cleared }))),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "error": e }))),
    }
}

fn resolve_exploration_http_principal(
    store: &SessionStore,
    headers: &HeaderMap,
) -> Result<String, (StatusCode, Json<Value>)> {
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

fn map_exploration_http_err(err: String) -> (StatusCode, Json<Value>) {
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

async fn get_exploration_describe(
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

async fn post_exploration_start(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<crate::exploration::StartExplorationRequest>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    match store.exploration_start(&id, &principal, req) {
        Ok(ack) => (StatusCode::ACCEPTED, Json(serde_json::to_value(&ack).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

async fn get_exploration_snapshot(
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

async fn post_exploration_cancel(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_principal(&store, &headers) {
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

async fn post_exploration_retry(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_principal(&store, &headers) {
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

async fn post_exploration_favorite(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_principal(&store, &headers) {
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

async fn post_exploration_promote(
    State(store): State<Arc<SessionStore>>,
    Path((id, exp_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(mut req): Json<crate::exploration::PromoteCandidateRequest>,
) -> impl IntoResponse {
    let principal = match resolve_exploration_http_principal(&store, &headers) {
        Ok(p) => p,
        Err(err) => return err,
    };
    req.exploration_id = exp_id;
    match store.exploration_promote(&id, &principal, &principal, req) {
        Ok(receipt) => (StatusCode::OK, Json(serde_json::to_value(&receipt).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

async fn get_exploration_taste(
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

async fn post_exploration_approve_taste(
    State(store): State<Arc<SessionStore>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(delta): Json<crate::exploration::TasteDelta>,
) -> impl IntoResponse {
    if let Err(err) = resolve_exploration_http_principal(&store, &headers) {
        return err;
    }
    match store.exploration_approve_taste(&id, &delta) {
        Ok(taste) => (StatusCode::OK, Json(serde_json::to_value(&taste).unwrap_or_default())),
        Err(e) => map_exploration_http_err(e),
    }
}

async fn post_exploration_register_remote(
    State(store): State<Arc<SessionStore>>,
    Path(_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    if let Err(err) = resolve_exploration_http_principal(&store, &headers) {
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

async fn get_exploration_artifact(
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
                (header::CACHE_CONTROL, "private, immutable, max-age=31536000".to_string()),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => map_exploration_http_err(e).into_response(),
    }
}

#[cfg(test)]
mod surface_isolation_tests {
    use super::*;

    #[test]
    fn surface_subdomains_are_restricted_to_read_only_surface_routes() {
        assert!(is_surface_subdomain_host("dw-surface-main.localhost:8659"));
        assert!(is_surface_subdomain_host("http://dw-surface-s1.localhost:8659"));
        assert!(!is_surface_subdomain_host("localhost:5185"));
        assert!(!is_surface_subdomain_host("127.0.0.1:8659"));

        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/surface-runtime.js"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/surface/scene.pc"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/engines-esm/pixel-platformer/engine.ts"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/code-esm/interactive-map.ts"));
        assert!(is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/events"));

        // Mutations, MCP, Studio, and workspace transactions MUST be blocked for surface origins
        assert!(!is_read_only_surface_route(&Method::POST, "/api/dotwork/sessions/sess-1/tx"));
        assert!(!is_read_only_surface_route(&Method::POST, "/api/dotwork/sessions/sess-1/command"));
        assert!(!is_read_only_surface_route(&Method::GET, "/api/dotwork/sessions/sess-1/tx"));
        assert!(!is_read_only_surface_route(&Method::GET, "/studio/"));
        assert!(!is_read_only_surface_route(&Method::POST, "/mcp"));
        assert!(!is_read_only_surface_route(&Method::GET, "/mcp"));
        assert!(!is_read_only_surface_route(&Method::GET, "/api/dotwork/mcp"));
        assert!(!is_read_only_surface_route(
            &Method::GET,
            "/api/dotwork/sessions/sess-1/runtime-errors"
        ));
        assert!(is_mutating_method(&Method::POST));
        assert!(is_mutating_method(&Method::PUT));
        assert!(is_mutating_method(&Method::DELETE));
        assert!(!is_mutating_method(&Method::GET));
    }

    #[tokio::test]
    async fn middleware_blocks_null_origin_and_surface_host_mutations_while_serving_runtime() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        let app = standalone_session_router(store);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();

        // 1. Sandboxed `Origin: null` POST to /tx MUST be 403 Forbidden
        let resp = client
            .post(format!("http://{addr}/api/dotwork/sessions/sess-1/tx"))
            .header("Origin", "null")
            .header("Content-Type", "application/json")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FORBIDDEN);

        // 2. Surface subdomain Origin POST to /tx MUST be 403 Forbidden
        let resp = client
            .post(format!("http://{addr}/api/dotwork/sessions/sess-1/tx"))
            .header("Origin", format!("http://dw-surface-main.localhost:{}", addr.port()))
            .header("Content-Type", "application/json")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FORBIDDEN);

        // 3. Surface subdomain Host GET /api/dotwork/surface-runtime.js MUST be 200 OK
        let resp = client
            .get(format!("http://{addr}/api/dotwork/surface-runtime.js"))
            .header("Host", format!("dw-surface-main.localhost:{}", addr.port()))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        assert!(resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .contains("javascript"));

        server.abort();
    }

    #[test]
    fn upsert_paperclip_lint_toml_section_preserves_unrelated_sections_and_comments() {
        let existing = r#"# Workspace header comment
[workspace]
name = "demo"

[paperclip]
entry = "src/app.pc"

[paperclip.lint] # old standards
preset = "relaxed"
contrast_policy = "off"

[paperclip.lint.rules]
"no-magic-color" = "off"

[build]
target = "web"
"#;

        let next_section = r#"[paperclip.lint]
preset = "strict"
contrast_policy = "wcag-aaa"

[paperclip.lint.rules]
"optical-concentric-radius" = "warn"
"#;

        let updated = upsert_paperclip_lint_toml_section(existing, next_section);
        assert!(updated.contains("# Workspace header comment"));
        assert!(updated.contains("[workspace]\nname = \"demo\""));
        assert!(updated.contains("[paperclip]\nentry = \"src/app.pc\""));
        assert!(updated.contains("[build]\ntarget = \"web\""));
        assert!(!updated.contains("preset = \"relaxed\""));
        assert!(!updated.contains("contrast_policy = \"off\""));
        assert!(!updated.contains("\"no-magic-color\" = \"off\""));
        assert!(updated.contains("preset = \"strict\""));
        assert!(updated.contains("contrast_policy = \"wcag-aaa\""));
        assert!(updated.contains("\"optical-concentric-radius\" = \"warn\""));
        assert_eq!(updated.matches("[paperclip.lint]").count(), 1);
        assert_eq!(updated.matches("[paperclip.lint.rules]").count(), 1);
        assert!(updated.ends_with('\n'));
    }
}
