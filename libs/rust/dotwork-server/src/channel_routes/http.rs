use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::channel::{ChannelPolicy, Principal, DEFAULT_SUSPEND_GRACE_MS};
use crate::sessions::SessionStore;

use super::{
    channel_policy_rank, dotwork_principal_id, require_http_write_principal,
    resolve_http_principal, verify_http_security, SecurityTokenQuery,
};

/// `POST /api/dotwork/avatars` — Ingest raster avatar (PNG/JPEG/WebP only), re-encode ≤128×128 PNG.
pub async fn upload_avatar(
    State(store): State<Arc<SessionStore>>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    if let Err((status, msg)) = require_http_write_principal(&headers, None, "p:local-owner") {
        return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
    }
    match store.avatars().ingest_raster(&body) {
        Ok(hash) => Json(json!({
            "ok": true,
            "avatarHash": hash,
            "url": format!("/api/dotwork/avatars/{hash}"),
        }))
        .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response(),
    }
}

/// `GET /api/dotwork/avatars/{hash}` — Serve content-addressed re-encoded PNG avatar.
pub async fn serve_avatar(
    State(store): State<Arc<SessionStore>>,
    Path(hash): Path<String>,
) -> Response {
    match store.avatars().get(&hash) {
        Some(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Avatar not found." })),
        )
            .into_response(),
    }
}

/// `POST /api/dotwork/sessions/{id}/room/threads/{thread_id}/cancel` — Cooperative cancel HTTP route.
pub async fn cancel_room_thread_http(
    State(store): State<Arc<SessionStore>>,
    Path((workspace_id, thread_id)): Path<(String, String)>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let (principal, _) = match resolve_http_principal(&headers, None) {
        Ok(p) => p,
        Err((status, msg)) => {
            return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
        }
    };
    match store.cancel_channel_thread_with_policy(
        &workspace_id,
        None,
        Some(principal.policy),
        &thread_id,
    ) {
        Ok(rev) => Json(json!({ "ok": true, "threadId": thread_id, "rev": rev })).into_response(),
        Err(err) => {
            let status = if err.to_ascii_lowercase().contains("permission denied") {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::BAD_REQUEST
            };
            (status, Json(json!({ "ok": false, "error": err }))).into_response()
        }
    }
}

/// `GET /api/dotwork/workspaces/{id}/roster` — Current live `ParticipantSession` roster + `(epoch, rev)`.
pub async fn workspace_roster_http(
    State(store): State<Arc<SessionStore>>,
    Path(workspace_id): Path<String>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let roster = match store.list_channel_roster(&workspace_id) {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": err })),
            )
                .into_response();
        }
    };
    let (epoch, rev) = store.workspace_epoch_rev(&workspace_id).unwrap_or((1, 1));
    Json(json!({
        "ok": true,
        "workspaceId": workspace_id,
        "epoch": epoch,
        "rev": rev,
        "roster": roster,
    }))
    .into_response()
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGrantRequest {
    #[serde(default)]
    pub principal_id: Option<String>,
    #[serde(default)]
    pub policy: Option<ChannelPolicy>,
    #[serde(default)]
    pub on_behalf_of: Option<String>,
    #[serde(default)]
    pub ttl_ms: Option<u64>,
}

/// `POST /api/dotwork/workspaces/{id}/grants` — Mint a server-signed capability/delegation token
/// bound to a workspace and verified `Principal`. Protected by the localhost security gate.
pub async fn create_workspace_grant_http(
    State(store): State<Arc<SessionStore>>,
    Path(workspace_id): Path<String>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
    Json(body): Json<CreateGrantRequest>,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    // M28 (`P0-02`): Require an authenticated grant-issuing capability and strictly bound
    // delegated privileges to the issuer's own authority (Viewer/Commenter cannot issue grants;
    // Editor may issue at most Commenter/Viewer grants and never Owner/Editor or foreign OBO).
    let (issuer, _) = match resolve_http_principal(&headers, None) {
        Ok(p) => p,
        Err((status, msg)) => {
            return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
        }
    };
    let policy = body.policy.unwrap_or(ChannelPolicy::Viewer);
    match issuer.policy {
        ChannelPolicy::Viewer | ChannelPolicy::Commenter => {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "ok": false,
                    "error": format!(
                        "Forbidden: {:?} principals cannot issue workspace capability grants.",
                        issuer.policy
                    )
                })),
            )
                .into_response();
        }
        ChannelPolicy::Editor => {
            if channel_policy_rank(policy) >= channel_policy_rank(ChannelPolicy::Editor) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!(
                            "Forbidden: Editor principals cannot issue {:?} workspace grants (max Commenter).",
                            policy
                        )
                    })),
                )
                    .into_response();
            }
            if let Some(obo) = body
                .on_behalf_of
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if dotwork_principal_id(obo) != issuer.id {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(json!({
                            "ok": false,
                            "error": "Forbidden: Editor principals may only delegate on behalf of themselves."
                        })),
                    )
                        .into_response();
                }
            }
        }
        ChannelPolicy::Owner => {}
    }
    let principal_id = body
        .principal_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("p:guest")
        .to_string();
    let principal = if let Some(obo) = body
        .on_behalf_of
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Principal::delegated(principal_id, obo.to_string(), policy)
    } else {
        Principal {
            id: principal_id,
            policy,
            on_behalf_of: None,
            badge: if matches!(policy, ChannelPolicy::Viewer | ChannelPolicy::Commenter) {
                crate::channel::PrincipalBadge::Guest
            } else {
                crate::channel::PrincipalBadge::Local
            },
        }
    };
    match store.issue_channel_grant(&workspace_id, principal, body.ttl_ms) {
        Ok(grant) => Json(json!({ "ok": true, "grant": grant })).into_response(),
        Err(err) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response(),
    }
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobUploadQuery {
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
}

/// `POST /api/dotwork/workspaces/{id}/blobs` — Upload content-addressed Room attachment blob
/// (PNG/JPEG/WebP/GIF/PDF/audio/JSON/text; SVG/HTML/JS XSS rejected). Returns content-addressed `BlobRef`.
pub async fn upload_workspace_blob(
    State(store): State<Arc<SessionStore>>,
    Path(workspace_id): Path<String>,
    Query(query): Query<BlobUploadQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    if let Err((status, msg)) = require_http_write_principal(&headers, None, "p:local-owner") {
        return (status, Json(json!({ "ok": false, "error": msg }))).into_response();
    }
    let header_ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_string());
    let declared_mt = query.media_type.as_deref().or(header_ct.as_deref());
    let name = query.name.as_deref().unwrap_or("attachment");
    let persist_dir = store.workspace_source_dir(&workspace_id);
    match store
        .blobs()
        .put_in_dir(&workspace_id, &body, name, declared_mt, persist_dir.as_deref())
    {
        Ok(blob) => {
            let url = format!("/api/dotwork/workspaces/{workspace_id}/blobs/{}", blob.sha256);
            Json(json!({
                "ok": true,
                "blob": blob,
                "url": url,
            }))
            .into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": err })),
        )
            .into_response(),
    }
}

/// `GET /api/dotwork/workspaces/{id}/blobs/{sha256}` — Serve immutable, workspace-scoped,
/// auth-gated content-addressed Room attachment blob (`Authorization: Bearer` or `?token=`).
pub async fn serve_workspace_blob(
    State(store): State<Arc<SessionStore>>,
    Path((workspace_id, sha256)): Path<(String, String)>,
    Query(query): Query<SecurityTokenQuery>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = verify_http_security(&store, &headers, query.token.as_deref()) {
        return resp;
    }
    let persist_dir = store.workspace_source_dir(&workspace_id);
    match store
        .blobs()
        .get_with_dir(&workspace_id, &sha256, persist_dir.as_deref())
    {
        Some((media_type, bytes)) => {
            let ct = axum::http::HeaderValue::from_str(&media_type)
                .unwrap_or_else(|_| axum::http::HeaderValue::from_static("application/octet-stream"));
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, ct),
                    (
                        header::CACHE_CONTROL,
                        axum::http::HeaderValue::from_static("public, max-age=31536000, immutable"),
                    ),
                    (
                        header::X_CONTENT_TYPE_OPTIONS,
                        axum::http::HeaderValue::from_static("nosniff"),
                    ),
                ],
                bytes,
            )
                .into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Attachment blob not found." })),
        )
            .into_response(),
    }
}

/// Export minimal canonical channel protocol JSON Schema metadata for single-source Rust/TS/Swift sync.
pub fn channel_protocol_schema_summary() -> Value {
    let mut commands: BTreeMap<&str, &str> = BTreeMap::new();
    commands.insert("doc.mutate", "Atomic multi-file StateOp batch (binary Committed | Rejected, optional txGroupId & threadId)");
    commands.insert("history.undoSelf", "All-or-nothing per-Session group Undo checking baseRev = target.rev");
    commands.insert("history.redoSelf", "All-or-nothing per-Session group Redo checking baseRev = undo.rev");
    commands.insert("history.revertGroup", "Server-authorized revert of a txGroupId");
    commands.insert("thread.create", "Create anchored stage comment pin or main thread");
    commands.insert("thread.postEntry", "Post message/step entry (revision & system are strictly server-minted)");
    commands.insert("thread.upsertEntry", "Update in-flight step or streaming message entry in place");
    commands.insert("thread.claim", "Atomic fenced FieldLease claim on a thread");
    commands.insert("thread.resolve", "CAS-guarded resolve/reopen of a thread");
    commands.insert("thread.requestCancel", "Cooperative cancel signal on an active thread");
    commands.insert("lease.acquire", "Acquire session-bound FieldLease (enforces breadth cap)");
    commands.insert("lease.steal", "Owner override/steal of stuck FieldLease");
    commands.insert("presence.typing", "Set/refresh server-TTL typing indicator on any threadId (main, stage pin, or messaging thread)");
    commands.insert("presence.cursorChat", "Set/clear ephemeral Figma-style cursor chat pill with server-side TTL");
    commands.insert("presence.spotlight", "Drop an ephemeral canvas spotlight/ping ripple at (x, y) with server-side TTL");
    commands.insert("presence.point", "Set a platform-agnostic spatial attention pointer (1..12 stops) with fail-closed requester scoping");
    commands.insert("presence.follow", "Set/clear live follow target sessionId for follower counts");
    commands.insert("presence.read", "Update participant read cursor watermark on any threadId");
    commands.insert("thread.answerPrompt", "Lock a first-wins answer on a MessageBlock::Prompt and optionally append plain-text reply");
    commands.insert("thread.selectGallery", "Select an item inside a MessageBlock::Gallery");
    commands.insert("thread.react", "Toggle an emoji reaction on any RoomMessage entry");
    commands.insert("doodle.list", "List active strokes & motion arrows on the multiplayer doodle board");
    commands.insert("doodle.upsertStroke", "Add or update a freehand stroke, directional motion arrow, or callout");
    commands.insert("doodle.eraseStroke", "Erase a single stroke or motion arrow from the doodle board");
    commands.insert("doodle.clear", "Clear active strokes on the doodle board (optionally per document)");
    commands.insert("doodle.commitToThread", "Bundle active doodle strokes + optional PNG BlobRef into a RoomMessage MessageBlock::Doodle");
    commands.insert("media.generate", "Engine-agnostic image generation conditioned on optional workspace BlobRefs -> BlobRef");
    commands.insert("media.vision", "Engine-agnostic Vision ML (CoreML/Qwen cutout or layer decomposition) on a workspace BlobRef -> BlobRefs");
    commands.insert("pipeline.describe", "Discover all built-in AND custom engine (engines/*/schema.json) pipelines and host capabilities");
    commands.insert("pipeline.progress", "Stream live synthesis_progress stage updates for any built-in or custom engine pipeline");
    commands.insert("pipeline.run", "Execute a built-in engine pipeline or return an agent_driven handoff for a custom engine");
    commands.insert("sources.promoteBlob", "Promote a workspace-scoped BlobStore blob into immutable sources/*");
    commands.insert("staging.list", "Inspect currently staged variations and caller-owned private drafts");
    commands.insert("staging.upsertDraft", "Stage or refine a private/public multi-file draft (.pc + codeWrites + assetWrites)");
    commands.insert("staging.verifyDraft", "Off-screen dry-run verifying a draft against custom engine schemas, blobs, and stale conflicts");
    commands.insert("staging.apply", "Atomically publish a staged variation/draft through SessionReconciler with stale-base checks & txGroupId Undo");
    commands.insert("staging.discard", "Discard caller-owned draft(s) without disturbing other participants' private drafts");
    json!({
        "protocolVersion": crate::channel::CHANNEL_PROTOCOL_VERSION,
        "suspendGraceMs": DEFAULT_SUSPEND_GRACE_MS,
        "topics": ["docs", "threads", "presence", "staging"],
        "entryKinds": ["message", "step", "revision", "system"],
        "serverMintedEntryKinds": ["revision", "system"],
        "surfaceFeatures": crate::channel::SurfaceFeatures::dotwork_studio(),
        "commands": commands,
    })
}

