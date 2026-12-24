//! Cursor-resumable [`live_view::LiveView`] streams over [`SessionStore`] and [`FeedbackStore`].
//!
//! Uses `fourthplaces/shared`'s `live-view` crate directly so Dotwork speaks the exact same
//! wire contract as Omono and `@fourthplaces/live-view`:
//! - `Accept: application/json` → `Snapshot<S>` (`{ cursor, value }`)
//! - `Accept: text/event-stream` (+ optional `?since=<cursor>`) → SSE `Frame<S, P>`
//!   (`replace`, `patch` via `ordered_list` splices, `unchanged`, `revoke`).
//!
//! Because `LiveView` is transport-agnostic, these exact view definitions can also back gRPC
//! server-streaming RPCs or WebSocket channels without duplicating any business logic.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::{header, HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::StreamExt;
use live_view::{
    ordered_list, Binding, Cursor, Defined, Frame, HmacSigner, Host, LiveView, LiveViewError,
    Never, ReadError, Splice, Wakeup, Wakeups,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::broadcast::error::RecvError;

use crate::dotproj::ConversationMessage;
use crate::feedback::{FeedbackItem, FeedbackStatus};
use crate::observe::StagingSet;
use crate::room::{RoomMessage, RoomThread, ThreadStatus};
use crate::sessions::SessionStore;

/// Derives a 32-byte HMAC-SHA256 cursor signing key from `DOTWORK_CURSOR_KEY` (if set)
/// or a process-unique fallback seed.
pub fn derive_cursor_key() -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"dotwork/live-view-cursor/v1:");
    if let Ok(secret) = std::env::var("DOTWORK_CURSOR_KEY") {
        if !secret.trim().is_empty() {
            hasher.update(secret.as_bytes());
            return hasher.finalize().into();
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(nanos.to_le_bytes());
    hasher.finalize().into()
}

pub fn build_live_host() -> Host {
    let key = derive_cursor_key();
    Host::new(HmacSigner::new(&key))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationQuery {
    pub session_id: String,
    pub thread: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_incarnation: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagingQuery {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_incarnation: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PcTreeQuery {
    pub session_id: String,
    pub entry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_incarnation: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftManifestQuery {
    pub session_id: String,
    pub ref_name: Option<String>,
    /// Session incarnation captured when the stream/query starts so closing and reopening a
    /// caller-chosen session ID revokes the stale subscription instead of silently crossing
    /// session lifetimes (kills C4 audit P1-09 & C6 audit P1-11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_incarnation: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomThreadsQuery {
    pub session_id: String,
    pub status: Option<ThreadStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_incarnation: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomMessagesQuery {
    pub session_id: String,
    pub thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_incarnation: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackQuery {
    pub status: Option<FeedbackStatus>,
    pub limit: usize,
}

fn is_room_topic(event_type: &str) -> bool {
    matches!(
        event_type,
        "room_thread_created"
            | "room_thread_updated"
            | "room_message_appended"
            | "room_thread_cancel_requested"
            | "room_anchors_updated"
            | "conversation_appended"
            | "lease_acquired"
            | "lease_released"
            | "participant_joined"
            | "participant_suspended"
            | "participant_left"
            | "epoch_bumped"
            | "session_opened"
            | "session_restored"
            | "designer_turn"
    )
}

fn is_pc_topic(event_type: &str) -> bool {
    matches!(
        event_type,
        "pc_updated"
            | "pc_stream_chunk"
            | "reconcile_committed"
            | "reconcile_reverted"
            | "undo"
            | "redo"
            | "session_opened"
            | "session_restored"
            | "style_synthesized"
            | "command"
    )
}

fn is_staging_topic(event_type: &str) -> bool {
    matches!(
        event_type,
        "staging_updated"
            | "variation_proposed"
            | "variation_previewed"
            | "variation_applied"
            | "variation_dismissed"
            | "session_opened"
            | "session_restored"
    )
}

fn is_draft_manifest_topic(event_type: &str) -> bool {
    matches!(
        event_type,
        "live_draft_updated"
            | "live_draft_saved"
            | "live_draft_discarded"
            | "takes_updated"
            | "workspace_changed"
            | "reconcile_committed"
            | "pc_updated"
            | "pc_files_changed"
            | "room_thread_created"
            | "room_thread_updated"
            | "room_message_appended"
            | "undo"
            | "redo"
            | "project_restored"
            | "session_opened"
            | "session_restored"
            | "session_closed"
    )
}

fn session_wakeups_for_incarnation(
    store: Arc<SessionStore>,
    session_id: String,
    expected_incarnation: Option<u64>,
    matches_topic: fn(&str) -> bool,
) -> Wakeups {
    let rx = store.subscribe();
    let pinned_incarnation = expected_incarnation.or_else(|| store.session_incarnation(&session_id));
    Box::pin(futures_util::stream::unfold(
        (rx, store, session_id, pinned_incarnation, matches_topic),
        |(mut rx, st, sid, pinned, topic)| async move {
            loop {
                match rx.recv().await {
                    Ok(ev) if ev.session_id == sid => {
                        if ev.event_type == "session_closed" {
                            // Wake once so `read` observes revocation and emits `Frame::Revoke`!
                            return Some((Wakeup::Changed, (rx, st, sid, pinned, topic)));
                        }
                        if let Some(exp) = pinned {
                            if st.session_incarnation(&sid) != Some(exp) {
                                return Some((Wakeup::Changed, (rx, st, sid, pinned, topic)));
                            }
                        }
                        if topic(ev.event_type.as_str()) {
                            return Some((Wakeup::Changed, (rx, st, sid, pinned, topic)));
                        }
                    }
                    Ok(_) => continue,
                    Err(RecvError::Lagged(_)) => {
                        return Some((Wakeup::CatchUp, (rx, st, sid, pinned, topic)));
                    }
                    Err(RecvError::Closed) => return None,
                }
            }
        },
    ))
}

fn feedback_wakeups(store: Arc<SessionStore>) -> Wakeups {
    let rx = store.feedback().subscribe();
    Box::pin(futures_util::stream::unfold(rx, |mut rx| async move {
        match rx.recv().await {
            Ok(_) => Some((Wakeup::Changed, rx)),
            Err(RecvError::Lagged(_)) => Some((Wakeup::CatchUp, rx)),
            Err(RecvError::Closed) => None,
        }
    }))
}

/// Cursor-resumable LiveView of Room threads (both unanchored Chat `"main"` and anchored canvas
/// comment pins) with live reconciler lease claims projected on read.
pub fn room_threads_live_view(
    store: Arc<SessionStore>,
) -> Defined<RoomThreadsQuery, Vec<RoomThread>, Vec<Splice<RoomThread>>> {
    let host = store.live_host().clone();
    let read_store = store.clone();
    let topic_store = store;
    host.define(
        Binding {
            reader: "dotwork-local".to_string(),
            authority_scope: "session".to_string(),
            representation: "dotwork/room-threads/v1".to_string(),
        },
        move |q: RoomThreadsQuery| {
            let st = read_store.clone();
            Box::pin(async move {
                st.list_room_threads_for_incarnation(
                    &q.session_id,
                    q.status,
                    q.session_incarnation,
                )
                .map_err(|_| ReadError::Revoked)
            })
        },
        move |q: &RoomThreadsQuery| {
            session_wakeups_for_incarnation(
                topic_store.clone(),
                q.session_id.clone(),
                q.session_incarnation,
                is_room_topic,
            )
        },
        Some(Arc::new(ordered_list(|t: &RoomThread| t.id.clone()))),
    )
}

/// Cursor-resumable LiveView of immutable Room messages (optionally filtered to one `thread_id`)
/// with `ordered_list` splice diffs. Never wakes on presence/camera/PC ticks.
pub fn room_messages_live_view(
    store: Arc<SessionStore>,
) -> Defined<RoomMessagesQuery, Vec<RoomMessage>, Vec<Splice<RoomMessage>>> {
    let host = store.live_host().clone();
    let read_store = store.clone();
    let topic_store = store;
    host.define(
        Binding {
            reader: "dotwork-local".to_string(),
            authority_scope: "session".to_string(),
            representation: "dotwork/room-messages/v1".to_string(),
        },
        move |q: RoomMessagesQuery| {
            let st = read_store.clone();
            Box::pin(async move {
                st.list_room_messages_for_incarnation(
                    &q.session_id,
                    q.thread_id.as_deref(),
                    q.session_incarnation,
                )
                .map_err(|_| ReadError::Revoked)
            })
        },
        move |q: &RoomMessagesQuery| {
            session_wakeups_for_incarnation(
                topic_store.clone(),
                q.session_id.clone(),
                q.session_incarnation,
                is_room_topic,
            )
        },
        Some(Arc::new(ordered_list(|m: &RoomMessage| m.id.clone()))),
    )
}

/// Cursor-resumable LiveView of a session conversation thread with `ordered_list` splice diffs.
pub fn conversation_live_view(
    store: Arc<SessionStore>,
) -> Defined<ConversationQuery, Vec<ConversationMessage>, Vec<Splice<ConversationMessage>>> {
    let host = store.live_host().clone();
    let read_store = store.clone();
    let topic_store = store;
    host.define(
        Binding {
            reader: "dotwork-local".to_string(),
            authority_scope: "session".to_string(),
            representation: "dotwork/conversation/v1".to_string(),
        },
        move |q: ConversationQuery| {
            let st = read_store.clone();
            Box::pin(async move {
                st.read_conversation_for_incarnation(
                    &q.session_id,
                    &q.thread,
                    q.session_incarnation,
                )
                .map_err(|_| ReadError::Revoked)
            })
        },
        move |q: &ConversationQuery| {
            session_wakeups_for_incarnation(
                topic_store.clone(),
                q.session_id.clone(),
                q.session_incarnation,
                is_room_topic,
            )
        },
        Some(Arc::new(ordered_list(|m: &ConversationMessage| m.id.clone()))),
    )
}

/// Cursor-resumable LiveView of a session's AI variation staging tray.
pub fn staging_live_view(store: Arc<SessionStore>) -> Defined<StagingQuery, StagingSet, Never> {
    let host = store.live_host().clone();
    let read_store = store.clone();
    let topic_store = store;
    host.define(
        Binding {
            reader: "dotwork-local".to_string(),
            authority_scope: "session".to_string(),
            representation: "dotwork/staging/v1".to_string(),
        },
        move |q: StagingQuery| {
            let st = read_store.clone();
            Box::pin(async move {
                st.read_staging_for_incarnation(&q.session_id, q.session_incarnation)
                    .map_err(|_| ReadError::Revoked)
            })
        },
        move |q: &StagingQuery| {
            session_wakeups_for_incarnation(
                topic_store.clone(),
                q.session_id.clone(),
                q.session_incarnation,
                is_staging_topic,
            )
        },
        None,
    )
}

/// Cursor-resumable LiveView of a session's Paperclip Layers tree (Components, Instances, Slots, Inserts, Scenes).
pub fn pc_tree_live_view(
    store: Arc<SessionStore>,
) -> Defined<PcTreeQuery, paperclip::PcLayerTree, Never> {
    let host = store.live_host().clone();
    let read_store = store.clone();
    let topic_store = store;
    host.define(
        Binding {
            reader: "dotwork-local".to_string(),
            authority_scope: "session".to_string(),
            representation: "dotwork/pc-tree/v1".to_string(),
        },
        move |q: PcTreeQuery| {
            let st = read_store.clone();
            Box::pin(async move {
                st.pc_layer_tree_for_incarnation(
                    &q.session_id,
                    q.entry.as_deref(),
                    q.session_incarnation,
                )
                .map_err(|_| ReadError::Revoked)
            })
        },
        move |q: &PcTreeQuery| {
            session_wakeups_for_incarnation(
                topic_store.clone(),
                q.session_id.clone(),
                q.session_incarnation,
                is_pc_topic,
            )
        },
        None,
    )
}

/// Cursor-resumable LiveView of a session's Live Draft Take manifest (HMAC-signed cursor +
/// automatic `replace` / `unchanged` / `revoke` SSE frames speaking `@fourthplaces/live-view`).
pub fn draft_manifest_live_view(
    store: Arc<SessionStore>,
) -> Defined<DraftManifestQuery, serde_json::Value, Never> {
    let host = store.live_host().clone();
    let read_store = store.clone();
    let topic_store = store;
    host.define(
        Binding {
            reader: "dotwork-local".to_string(),
            authority_scope: "session".to_string(),
            representation: "dotwork/draft-manifest/v1".to_string(),
        },
        move |q: DraftManifestQuery| {
            let st = read_store.clone();
            Box::pin(async move {
                st.live_draft_manifest_for_incarnation(
                    &q.session_id,
                    q.ref_name.as_deref(),
                    q.session_incarnation,
                )
                .map_err(|_| ReadError::Revoked)
            })
        },
        move |q: &DraftManifestQuery| {
            session_wakeups_for_incarnation(
                topic_store.clone(),
                q.session_id.clone(),
                q.session_incarnation,
                is_draft_manifest_topic,
            )
        },
        None,
    )
}

/// Cursor-resumable LiveView of the universal feedback/refinement queue with `ordered_list` splice diffs.
pub fn feedback_live_view(
    store: Arc<SessionStore>,
) -> Defined<FeedbackQuery, Vec<FeedbackItem>, Vec<Splice<FeedbackItem>>> {
    let host = store.live_host().clone();
    let read_store = store.clone();
    let topic_store = store;
    host.define(
        Binding {
            reader: "dotwork-local".to_string(),
            authority_scope: "feedback".to_string(),
            representation: "dotwork/feedback/v1".to_string(),
        },
        move |q: FeedbackQuery| {
            let st = read_store.clone();
            Box::pin(async move { Ok(st.feedback().list(q.status, q.limit)) })
        },
        move |_q: &FeedbackQuery| feedback_wakeups(topic_store.clone()),
        Some(Arc::new(ordered_list(|item: &FeedbackItem| item.id.clone()))),
    )
}

fn wants_event_stream(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|part| part.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("text/event-stream"))
        })
}

fn error_status(err: LiveViewError) -> StatusCode {
    match err {
        LiveViewError::NotFound => StatusCode::NOT_FOUND,
        LiveViewError::Unauthenticated => StatusCode::UNAUTHORIZED,
        LiveViewError::Refused => StatusCode::FORBIDDEN,
        LiveViewError::Transport => StatusCode::BAD_GATEWAY,
    }
}

/// Content-negotiated HTTP/SSE delivery for any [`LiveView`] matching `@fourthplaces/live-view`.
pub async fn deliver_live_view<Q, S, P>(
    view: impl LiveView<Q, S, P> + 'static,
    query: Q,
    since: Option<Cursor>,
    headers: &HeaderMap,
) -> Response
where
    Q: Send + 'static,
    S: Serialize + Send + 'static,
    P: Serialize + Send + 'static,
{
    if !wants_event_stream(headers) {
        return match view.read(query).await {
            Ok(snapshot) => Json(snapshot).into_response(),
            Err(err) => (
                error_status(err),
                Json(serde_json::json!({ "ok": false, "error": format!("{err:?}") })),
            )
                .into_response(),
        };
    }

    let frames = view.watch(query, since);
    let stream = futures_util::stream::unfold(Some(frames), |state| async move {
        let mut frames = state?;
        match frames.next().await? {
            Ok(frame) => {
                let is_revoke = matches!(frame, Frame::Revoke);
                let data = serde_json::to_string(&frame).ok()?;
                let ev = Ok::<Event, Infallible>(Event::default().data(data));
                let next_state = if is_revoke { None } else { Some(frames) };
                Some((ev, next_state))
            }
            Err(_) => None,
        }
    });

    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}
