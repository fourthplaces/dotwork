use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{json, Value};

use crate::reconciler::{FieldPath, StateOp};
use crate::room::{RoomEntryKind, RoomRef, RoomStepMeta, ThreadAnchor, ThreadStatus};
use crate::sessions::SessionStore;

use super::schedule_volatile_expiry;

pub(super) async fn handle_channel_command(
    store: &Arc<SessionStore>,
    workspace_id: &str,
    session_id: &str,
    command: &str,
    params: &Value,
) -> Result<Value, (StatusCode, String)> {
    let map_err = |err: String| {
        let code = if err.starts_with("Permission denied") || err.starts_with("Forbidden") {
            StatusCode::FORBIDDEN
        } else if err.starts_with("Stale promotion conflict") {
            StatusCode::CONFLICT
        } else if err.starts_with("Rate limit") {
            StatusCode::TOO_MANY_REQUESTS
        } else {
            StatusCode::BAD_REQUEST
        };
        (code, err)
    };
    match command {
        "doc.mutate" => {
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Edit");
            let base_rev = match params.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => {
                        return Err((
                            StatusCode::BAD_REQUEST,
                            "Invalid `baseRev`: must be a positive integer.".to_string(),
                        ))
                    }
                },
            };
            let base_epoch = match params.get("baseEpoch") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => {
                        return Err((
                            StatusCode::BAD_REQUEST,
                            "Invalid `baseEpoch`: must be a positive integer.".to_string(),
                        ))
                    }
                },
            };
            let tx_group_id = params
                .get("txGroupId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let ops: Vec<StateOp> = serde_json::from_value(
                params.get("ops").cloned().unwrap_or_else(|| json!([])),
            )
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid ops: {e}")))?;
            let out = store
                .reconcile_channel_batch_with_epoch(
                    workspace_id,
                    session_id,
                    label,
                    base_epoch,
                    base_rev,
                    ops,
                    tx_group_id,
                    thread_id,
                )
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "history.undoSelf" => {
            let out = store
                .undo_channel_session(workspace_id, session_id)
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "history.redoSelf" => {
            let out = store
                .redo_channel_session(workspace_id, session_id)
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "history.revertGroup" => {
            let gid = params
                .get("txGroupId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing txGroupId.".to_string()))?;
            let out = store
                .revert_channel_tx_group(workspace_id, session_id, gid)
                .map_err(map_err)?;
            Ok(serde_json::to_value(out).unwrap_or(Value::Null))
        }
        "thread.create" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::ThreadCreate,
            )
            .map_err(map_err)?;
            let tid = params
                .get("threadId")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let anchor = params
                .get("anchor")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value::<ThreadAnchor>(v.clone()))
                .transpose()
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid anchor: {e}")))?;
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string);
            let msg_id = params
                .get("messageId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let is_delegated = sess.principal.is_delegated();
            let actor = crate::reconciler::Actor::new(
                sess.principal.id,
                if is_delegated {
                    crate::observe::ParticipantKind::Agent
                } else {
                    crate::observe::ParticipantKind::Human
                },
                sess.name,
            );
            let (thread, msg) = store
                .create_room_thread(workspace_id, tid, anchor, actor, text, msg_id)
                .map_err(map_err)?;
            Ok(json!({ "thread": thread, "message": msg }))
        }
        "thread.postEntry" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let kind: RoomEntryKind = params
                .get("kind")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or(RoomEntryKind::Message);
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let client_msg_id = params
                .get("clientMsgId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let reply_to = params
                .get("replyTo")
                .and_then(Value::as_str)
                .map(str::to_string);
            let to: Vec<String> = params
                .get("to")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let step: Option<RoomStepMeta> = params
                .get("step")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            let streaming = params
                .get("streaming")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mentions: Vec<String> = params
                .get("mentions")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let refs: Vec<RoomRef> = params
                .get("refs")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let quick_replies: Vec<crate::dotproj::QuickReplyOption> = params
                .get("quickReplies")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let attachments: Vec<crate::room::BlobRef> = params
                .get("attachments")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let blocks: Vec<crate::room::MessageBlock> = params
                .get("blocks")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let msg = store
                .post_channel_entry_rich(
                    workspace_id,
                    session_id,
                    thread_id,
                    kind,
                    text,
                    client_msg_id,
                    reply_to,
                    to,
                    step,
                    streaming,
                    mentions,
                    refs,
                    quick_replies,
                    attachments,
                    blocks,
                )
                .map_err(map_err)?;
            Ok(json!({ "message": msg }))
        }
        "thread.answerPrompt" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let prompt_id = params
                .get("promptId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing promptId.".to_string()))?;
            let selected_ids: Vec<String> = params
                .get("selectedIds")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let value = params.get("value").and_then(Value::as_f64);
            let note = params
                .get("note")
                .and_then(Value::as_str)
                .map(str::to_string);
            let append_reply = params
                .get("appendReply")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (updated, reply) = store
                .answer_channel_prompt(
                    workspace_id,
                    session_id,
                    entry_id,
                    prompt_id,
                    selected_ids,
                    value,
                    note,
                    append_reply,
                )
                .map_err(map_err)?;
            Ok(json!({ "message": updated, "reply": reply }))
        }
        "thread.selectGallery" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let gallery_id = params
                .get("galleryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing galleryId.".to_string()))?;
            let item_id = params
                .get("itemId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing itemId.".to_string()))?;
            let updated = store
                .select_channel_gallery_item(workspace_id, session_id, entry_id, gallery_id, item_id)
                .map_err(map_err)?;
            Ok(json!({ "message": updated }))
        }
        "thread.react" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let emoji = params
                .get("emoji")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing emoji.".to_string()))?;
            let remove = params.get("remove").and_then(Value::as_bool);
            let updated = store
                .react_channel_entry(workspace_id, session_id, entry_id, emoji, remove)
                .map_err(map_err)?;
            Ok(json!({ "message": updated }))
        }
        "presence.read" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let last_entry_id = params
                .get("lastEntryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing lastEntryId.".to_string()))?;
            let cursors = store
                .mark_channel_read(workspace_id, session_id, thread_id, last_entry_id)
                .map_err(map_err)?;
            Ok(json!({ "readCursors": cursors }))
        }
        "thread.upsertEntry" => {
            let entry_id = params
                .get("entryId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing entryId.".to_string()))?;
            let text = params.get("text").and_then(Value::as_str).map(str::to_string);
            let step: Option<RoomStepMeta> = params
                .get("step")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            let streaming = params.get("streaming").and_then(Value::as_bool);
            let msg = store
                .upsert_channel_entry(workspace_id, session_id, entry_id, text, step, streaming)
                .map_err(map_err)?;
            Ok(json!({ "message": msg }))
        }
        "thread.claim" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing threadId.".to_string()))?;
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(60_000);
            let lease = store
                .claim_channel_thread(workspace_id, session_id, thread_id, ttl_ms)
                .map_err(map_err)?;
            Ok(json!({ "lease": lease }))
        }
        "thread.resolve" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing threadId.".to_string()))?;
            let resolved = params
                .get("resolved")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let expected_version = params.get("expectedVersion").and_then(Value::as_u64);
            let lease_token = params.get("leaseToken").and_then(Value::as_u64);
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            // Enforce Command x Policy matrix: Owner/Editor may resolve any thread;
            // Commenter may only resolve threads they created; Viewer is always denied.
            if crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::ThreadResolveAny,
            )
            .is_err()
            {
                crate::channel::authorize_command(
                    sess.principal.policy,
                    crate::channel::WorkspaceCommandKind::ThreadResolveOwn,
                )
                .map_err(map_err)?;
                let created_by_me = store
                    .list_room_threads(workspace_id, None)
                    .map_err(map_err)?
                    .into_iter()
                    .find(|t| t.id == thread_id)
                    .is_some_and(|t| t.created_by.id == sess.principal.id);
                if !created_by_me {
                    return Err((
                        StatusCode::FORBIDDEN,
                        format!(
                            "Permission denied: policy {:?} may only resolve threads it created.",
                            sess.principal.policy
                        ),
                    ));
                }
            }
            let kind = match sess.principal.badge {
                crate::channel::PrincipalBadge::Disk => crate::observe::ParticipantKind::Tool,
                crate::channel::PrincipalBadge::Delegated => crate::observe::ParticipantKind::Agent,
                crate::channel::PrincipalBadge::Local | crate::channel::PrincipalBadge::Guest => {
                    crate::observe::ParticipantKind::Human
                }
            };
            let actor = crate::reconciler::Actor::new(sess.principal.id, kind, sess.name);
            let thread = store
                .resolve_room_thread(
                    workspace_id,
                    thread_id,
                    &actor,
                    if resolved {
                        ThreadStatus::Resolved
                    } else {
                        ThreadStatus::Open
                    },
                    expected_version,
                    lease_token,
                )
                .map_err(map_err)?;
            Ok(json!({ "thread": thread }))
        }
        "thread.requestCancel" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing threadId.".to_string()))?;
            let rev = store
                .cancel_channel_thread(workspace_id, Some(session_id), thread_id)
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "rev": rev }))
        }
        "lease.acquire" => {
            let path_str = params
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing path.".to_string()))?;
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64).unwrap_or(15_000);
            let lease = store
                .acquire_channel_lease(workspace_id, session_id, FieldPath::parse(path_str), ttl_ms)
                .map_err(map_err)?;
            schedule_volatile_expiry(store.clone(), workspace_id.to_string(), ttl_ms.clamp(1_000, 300_000));
            Ok(json!({ "lease": lease }))
        }
        "lease.steal" => {
            let path_str = params
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing path.".to_string()))?;
            let stolen = store
                .steal_channel_lease(workspace_id, session_id, &FieldPath::parse(path_str))
                .map_err(map_err)?;
            Ok(json!({ "stolen": stolen }))
        }
        "presence.typing" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let (frame, effective_ttl) = store
                .set_channel_typing(workspace_id, session_id, thread_id, ttl_ms)
                .map_err(map_err)?;
            if effective_ttl > 0 {
                schedule_volatile_expiry(store.clone(), workspace_id.to_string(), effective_ttl);
            }
            Ok(json!({ "frame": frame, "ttlMs": effective_ttl }))
        }
        "presence.cursorChat" => {
            let text = params.get("text").and_then(Value::as_str).unwrap_or("");
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let (frame, effective_ttl) = store
                .set_channel_cursor_chat(workspace_id, session_id, text, ttl_ms)
                .map_err(map_err)?;
            if effective_ttl > 0 {
                schedule_volatile_expiry(store.clone(), workspace_id.to_string(), effective_ttl);
            }
            Ok(json!({ "frame": frame, "ttlMs": effective_ttl }))
        }
        "presence.spotlight" => {
            let x = params
                .get("x")
                .and_then(Value::as_f64)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing numeric x.".to_string()))?;
            let y = params
                .get("y")
                .and_then(Value::as_f64)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing numeric y.".to_string()))?;
            let document = params
                .get("document")
                .and_then(Value::as_str)
                .map(str::to_string);
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .map(str::to_string);
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let (frame, effective_ttl) = store
                .set_channel_spotlight(workspace_id, session_id, x, y, document, label, ttl_ms)
                .map_err(map_err)?;
            schedule_volatile_expiry(store.clone(), workspace_id.to_string(), effective_ttl);
            Ok(json!({ "frame": frame, "ttlMs": effective_ttl }))
        }
        "presence.point" => {
            let stops: Vec<crate::channel::AttentionStop> = params
                .get("stops")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .ok_or_else(|| {
                    (
                        StatusCode::BAD_REQUEST,
                        "Missing or invalid stops array.".to_string(),
                    )
                })?;
            let intent = match params.get("intent").and_then(Value::as_str) {
                Some("show") => crate::channel::PointerIntent::Show,
                _ => crate::channel::PointerIntent::Ambient,
            };
            let target_session_id = params
                .get("targetSessionId")
                .or_else(|| params.get("forSessionId"))
                .and_then(Value::as_str);
            let thread_id = params.get("threadId").and_then(Value::as_str);
            let ttl_ms = params.get("ttlMs").and_then(Value::as_u64);
            let res = store
                .set_channel_pointer(
                    workspace_id,
                    session_id,
                    stops,
                    intent,
                    target_session_id,
                    thread_id,
                    ttl_ms,
                )
                .map_err(map_err)?;
            schedule_volatile_expiry(store.clone(), workspace_id.to_string(), res.effective_ttl_ms);
            let studio_url = store
                .studio_url_for(workspace_id)
                .unwrap_or_else(|| format!("/studio/?session={workspace_id}&layout=slim"));
            let (focus_url, deep_link) = res
                .pointer
                .stops
                .first()
                .map(|st| crate::channel::build_focus_urls(&studio_url, workspace_id, st))
                .unwrap_or_else(|| (studio_url.clone(), format!("dotwork://session/{workspace_id}")));
            Ok(json!({
                "frame": res.frame,
                "pointer": res.pointer,
                "ttlMs": res.effective_ttl_ms,
                "liveTargetWindows": res.live_target_windows,
                "downgradedReason": res.downgraded_reason,
                "focusUrl": focus_url,
                "deepLink": deep_link,
            }))
        }
        "presence.follow" => {
            let target = params
                .get("targetSessionId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let frame = store
                .set_channel_following(workspace_id, session_id, target)
                .map_err(map_err)?;
            Ok(json!({ "frame": frame }))
        }
        "doodle.list" => {
            let document = params.get("document").and_then(Value::as_str);
            let strokes = store
                .list_channel_doodle_strokes(workspace_id, document)
                .map_err(map_err)?;
            Ok(json!({ "strokes": strokes }))
        }
        "doodle.upsertStroke" => {
            let stroke_id = params
                .get("strokeId")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let kind: crate::doodle::DoodleStrokeKind = params
                .get("kind")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let color = params
                .get("color")
                .and_then(Value::as_str)
                .map(str::to_string);
            let width = params.get("width").and_then(Value::as_f64);
            let points: Vec<[f64; 2]> = params
                .get("points")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .ok_or_else(|| {
                    (
                        StatusCode::BAD_REQUEST,
                        "Missing points array `[[x, y], ...]`.".to_string(),
                    )
                })?;
            let point_times_ms: Vec<f64> = params
                .get("pointTimesMs")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let duration_ms = params.get("durationMs").and_then(Value::as_f64);
            let target_id = params
                .get("targetId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let target_label = params
                .get("targetLabel")
                .and_then(Value::as_str)
                .map(str::to_string);
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .map(str::to_string);
            let document = params
                .get("document")
                .and_then(Value::as_str)
                .map(str::to_string);
            let stroke = store
                .upsert_channel_doodle_stroke(
                    workspace_id,
                    session_id,
                    stroke_id,
                    kind,
                    color,
                    width,
                    points,
                    point_times_ms,
                    duration_ms,
                    target_id,
                    target_label,
                    label,
                    document,
                )
                .map_err(map_err)?;
            Ok(json!({ "stroke": stroke }))
        }
        "doodle.eraseStroke" => {
            let stroke_id = params
                .get("strokeId")
                .or_else(|| params.get("id"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing strokeId.".to_string()))?;
            let erased = store
                .erase_channel_doodle_stroke(workspace_id, session_id, stroke_id)
                .map_err(map_err)?;
            Ok(json!({ "erased": erased }))
        }
        "doodle.clear" => {
            let document = params.get("document").and_then(Value::as_str);
            let cleared = store
                .clear_channel_doodle_board(workspace_id, session_id, document)
                .map_err(map_err)?;
            Ok(json!({ "cleared": cleared }))
        }
        "doodle.commitToThread" => {
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .unwrap_or("main");
            let title = params
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string);
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string);
            let document = params
                .get("document")
                .and_then(Value::as_str)
                .map(str::to_string);
            let blob: Option<crate::room::BlobRef> = params
                .get("blob")
                .filter(|v| !v.is_null())
                .map(|v| serde_json::from_value(v.clone()))
                .transpose()
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid blob: {e}")))?;
            let clear_board = params
                .get("clearBoard")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let msg = store
                .commit_channel_doodle_to_thread(
                    workspace_id,
                    session_id,
                    thread_id,
                    title,
                    text,
                    document,
                    blob,
                    clear_board,
                )
                .map_err(map_err)?;
            Ok(json!({ "message": msg }))
        }
        "pipeline.describe" => {
            store
                .describe_session_pipelines(workspace_id)
                .map_err(map_err)
        }
        "exploration.describe" => {
            let profiles: Vec<String> = params
                .get("outputProfiles")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            store
                .exploration_describe(workspace_id, profiles)
                .map_err(map_err)
        }
        "exploration.start" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let req: crate::exploration::StartExplorationRequest =
                serde_json::from_value(params.clone()).map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        format!("Invalid exploration.start payload: {e}"),
                    )
                })?;
            let ack = store
                .exploration_start(workspace_id, &sess.principal.id, req)
                .map_err(map_err)?;
            serde_json::to_value(&ack)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.cancel" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let run_id = params.get("runId").and_then(Value::as_str);
            let slot = params
                .get("slot")
                .and_then(Value::as_u64)
                .map(|v| v as usize);
            let cancelled = store
                .exploration_cancel(workspace_id, &sess.principal.id, exploration_id, run_id, slot)
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "cancelled": cancelled }))
        }
        "exploration.retry" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let run_id = params
                .get("runId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing runId.".to_string()))?;
            let slot = params
                .get("slot")
                .and_then(Value::as_u64)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing slot.".to_string()))?
                as usize;
            let ack = store
                .exploration_retry(workspace_id, &sess.principal.id, exploration_id, run_id, slot)
                .map_err(map_err)?;
            serde_json::to_value(&ack)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.get" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let after_seq = params.get("afterSequence").and_then(Value::as_u64);
            let snap = store
                .exploration_get(workspace_id, &sess.principal.id, exploration_id, after_seq)
                .map_err(map_err)?;
            serde_json::to_value(&snap)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.favorite" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let exploration_id = params
                .get("explorationId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing explorationId.".to_string()))?;
            let candidate_id = params
                .get("candidateId")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing candidateId.".to_string()))?;
            let favorited = params
                .get("favorited")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let favorites = store
                .exploration_favorite(
                    workspace_id,
                    &sess.principal.id,
                    exploration_id,
                    candidate_id,
                    favorited,
                )
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "favorites": favorites }))
        }
        "exploration.promote" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let req: crate::exploration::PromoteCandidateRequest =
                serde_json::from_value(params.clone()).map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        format!("Invalid exploration.promote payload: {e}"),
                    )
                })?;
            let receipt = store
                .exploration_promote(workspace_id, &sess.principal.id, &sess.name, req)
                .map_err(map_err)?;
            serde_json::to_value(&receipt)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.taste.get" => {
            let taste = store.exploration_get_taste(workspace_id).map_err(map_err)?;
            serde_json::to_value(&taste)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "exploration.taste.approve" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let delta: crate::exploration::TasteDelta =
                serde_json::from_value(params.clone()).map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        format!("Invalid exploration.taste.approve payload: {e}"),
                    )
                })?;
            let taste = store
                .exploration_approve_taste(workspace_id, &delta)
                .map_err(map_err)?;
            serde_json::to_value(&taste)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "pipeline.progress" => {
            let progress: crate::synthesis::SynthesisProgress =
                serde_json::from_value(params.clone())
                    .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid pipeline.progress: {e}")))?;
            let emitted = store
                .report_channel_pipeline_progress(workspace_id, session_id, progress)
                .map_err(map_err)?;
            Ok(json!({ "progress": emitted }))
        }
        "pipeline.run" => {
            let style_id = params.get("styleId").and_then(Value::as_str);
            let target_id = params.get("targetId").and_then(Value::as_str);
            let art_direction = params.get("artDirection").and_then(Value::as_str);
            let blob_shas: Vec<String> = params
                .get("blobShas")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let author = store
                .list_channel_roster(workspace_id)
                .ok()
                .and_then(|r| r.into_iter().find(|s| s.session_id == session_id))
                .map(|s| s.name)
                .unwrap_or_else(|| "participant".to_string());
            store
                .run_channel_pipeline(
                    workspace_id,
                    Some(session_id),
                    style_id,
                    target_id,
                    art_direction,
                    &blob_shas,
                    &author,
                )
                .await
                .map_err(map_err)
        }
        "sources.promoteBlob" => {
            let sess = store
                .list_channel_roster(workspace_id)
                .map_err(map_err)?
                .into_iter()
                .find(|s| s.session_id == session_id)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown session.".to_string()))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )
            .map_err(map_err)?;
            let sha256 = params
                .get("sha256")
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing sha256.".to_string()))?;
            let filename = params.get("filename").and_then(Value::as_str);
            let (sources, suggestions, _) = store
                .promote_blob_to_source(workspace_id, sha256, filename, &sess.name)
                .map_err(map_err)?;
            Ok(json!({ "sources": sources, "suggestions": suggestions }))
        }
        "media.vision" => {
            let sha256 = params
                .get("blobSha256")
                .or_else(|| params.get("sha256"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing blobSha256.".to_string()))?;
            let op_str = params.get("op").and_then(Value::as_str).unwrap_or("cutout");
            let op = crate::vision::VisionOp::parse(op_str);
            store
                .run_channel_media_vision(workspace_id, session_id, op, sha256)
                .await
                .map_err(map_err)
        }
        "media.generate" => {
            let prompt = params
                .get("prompt")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing prompt.".to_string()))?;
            let ref_shas: Vec<String> = params
                .get("referenceBlobShas")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let name = params.get("name").and_then(Value::as_str);
            store
                .run_channel_media_generate(workspace_id, session_id, prompt, &ref_shas, name)
                .await
                .map_err(map_err)
        }
        "staging.list" => {
            let include_private = params
                .get("includePrivate")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let staging = store
                .list_channel_staging(workspace_id, session_id, include_private)
                .map_err(map_err)?;
            Ok(json!({ "staging": staging }))
        }
        "staging.upsertDraft" => {
            let raw = params
                .get("variation")
                .cloned()
                .unwrap_or_else(|| params.clone());
            let proposal: crate::observe::VariationProposal = serde_json::from_value(raw)
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid variation draft: {e}")))?;
            let (rev, stored) = store
                .upsert_channel_draft(workspace_id, session_id, proposal)
                .map_err(map_err)?;
            Ok(json!({ "rev": rev, "variation": stored }))
        }
        "staging.verifyDraft" => {
            let variation_id = params
                .get("variationId")
                .or_else(|| params.get("draftId"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing variationId.".to_string()))?;
            store
                .verify_channel_draft(workspace_id, session_id, variation_id)
                .map_err(map_err)
        }
        "staging.apply" => {
            let variation_id = params
                .get("variationId")
                .or_else(|| params.get("draftId"))
                .and_then(Value::as_str)
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing variationId.".to_string()))?;
            let thread_id = params
                .get("threadId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let tx_group_id = params
                .get("txGroupId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
            let outcome = store
                .apply_channel_draft(
                    workspace_id,
                    session_id,
                    variation_id,
                    thread_id,
                    tx_group_id,
                    force,
                )
                .map_err(map_err)?;
            serde_json::to_value(outcome)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        "staging.discard" => {
            let variation_id = params
                .get("variationId")
                .or_else(|| params.get("draftId"))
                .and_then(Value::as_str);
            let (rev, removed) = store
                .discard_channel_drafts(workspace_id, session_id, variation_id)
                .map_err(map_err)?;
            Ok(json!({ "ok": true, "rev": rev, "removed": removed }))
        }
        other => Err((
            StatusCode::BAD_REQUEST,
            format!("Unknown WorkspaceChannel command \"{other}\"."),
        )),
    }
}

