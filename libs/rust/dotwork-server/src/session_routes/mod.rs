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
            "/api/dotwork/sessions/{id}/history/takes/confirm-metadata",
            post(post_history_confirm_take_metadata),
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
            "/api/dotwork/sessions/{id}/draft/live-manifest",
            get(get_live_draft_manifest_stream),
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
        .route(
            "/api/dotwork/sessions/{id}/draft/sync-disk",
            post(post_live_draft_sync_disk),
        )
        .route(
            "/api/dotwork/sessions/{id}/history/refresh-cas",
            post(post_history_refresh_cas),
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


mod handlers;
mod history_routes;
mod security;
mod sources_and_pc;
mod ws_routes;
#[cfg(test)]
mod tests;

use handlers::*;
pub(crate) use history_routes::parse_confirm_metadata_preconditions;
use history_routes::*;
use security::*;
use sources_and_pc::*;
use ws_routes::*;
pub use security::{
    attach_cors, extract_query_token, is_loopback_origin, is_mutating_method,
    is_public_unauthenticated_route, is_read_only_surface_route, is_surface_subdomain_host,
};
pub(crate) use security::{attach_security_headers, check_http_security_gate};
