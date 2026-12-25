use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

use super::err_json;

mod draft_routes;
mod pc_routes;
mod room_and_exploration;
mod surface_and_standards;

pub(super) use draft_routes::{
    get_live_draft_file, get_live_draft_manifest, get_live_draft_manifest_stream,
    get_live_draft_source_map, post_live_draft_compile_pc, post_live_draft_discard,
    post_live_draft_pin_turn, post_live_draft_prepare, post_live_draft_save,
    post_live_draft_stage, post_live_draft_sync_disk,
};
pub(super) use pc_routes::{
    compile_pc_file, create_canvas_pc, eval_pc_node, get_pc_compile, get_pc_interface,
    get_pc_outline, get_source_file, ingest_sources, inspect_pc_node, inspect_pc_style_mixin,
    list_pc_files, list_sources, override_pc_slot, read_pc_file, set_source_role, stream_pc_chunk,
    synthesize_style, validate_pc_workspace, write_pc_file,
};
pub(super) use room_and_exploration::{
    claim_room_thread, create_room_thread, delete_runtime_errors, feedback_events,
    file_feedback_github, get_exploration_artifact, get_exploration_describe,
    get_exploration_snapshot, get_exploration_taste, get_runtime_errors, list_feedback,
    list_room_messages, list_room_threads, live_feedback_queue, live_session_conversation,
    live_session_pc_tree, live_session_room_messages, live_session_room_threads,
    live_session_staging, post_exploration_approve_taste, post_exploration_cancel,
    post_exploration_favorite, post_exploration_promote, post_exploration_register_remote,
    post_exploration_retry, post_exploration_start, post_room_message, post_runtime_error,
    resolve_room_thread, submit_feedback, update_feedback_status,
};
pub(super) use surface_and_standards::{
    get_session_brief, get_session_standards, get_workspace_standards, list_code_files,
    list_session_engines, paint_session_asset, read_code_file, read_engine_file, serve_code_esm,
    serve_engine_esm, serve_live_bar_js, serve_native_preview, serve_session_surface,
    serve_surface_runtime_js, serve_surface_stream, simulate_session_input,
    update_session_standards, update_workspace_standards, write_code_file, write_engine_file,
};
#[cfg(test)]
pub(super) use surface_and_standards::upsert_paperclip_lint_toml_section;

/// Single verified HTTP transport principal authority for `/sources`, `/pc`,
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

