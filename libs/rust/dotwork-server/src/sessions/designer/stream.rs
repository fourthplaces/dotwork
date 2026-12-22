use super::super::*;
use super::prompt::{component_line_range_in_source, StudioChatRoute, AGENT_SYSTEM_PROMPT};

pub(super) struct StreamStepOutcome {
    pub(super) raw_text: Option<Result<String, String>>,
    pub(super) streamed_paths: Vec<String>,
    pub(super) stream_preview_frames: usize,
}

impl SessionStore {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn stream_agent_step_response(
        &self,
        session_id: &str,
        turn_id: &str,
        step_idx: usize,
        chat_route: StudioChatRoute,
        needs_vision: bool,
        has_doodles: bool,
        current_images: &[crate::designer::VisionImageInput],
        user_prompt: &str,
        default_pc_entry: &Option<String>,
        chat_ctx: &crate::room::CallContext,
        target_scope: &Option<String>,
        live_stream_id: &str,
        cancel_notify: &Arc<tokio::sync::Notify>,
    ) -> StreamStepOutcome {
        let mut streamed_paths: Vec<String> = Vec::new();
        let mut stream_preview_frames: usize = 0;
        let mut last_chat_delta_sent = String::new();

        let raw_text_opt = {
            let step_images: &[crate::designer::VisionImageInput] =
                if (step_idx == 0 && needs_vision) || has_doodles || current_images.len() >= 2 {
                    &current_images
                } else {
                    &[]
                };

            let (delta_tx, mut delta_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
            let on_delta: crate::designer::TokenDeltaCallback = Arc::new(move |chunk: &str| {
                let _ = delta_tx.send(chunk.to_string());
            });

            // Tier 1 Fast Path: quick direct `.pc` edits on step 0 without vision/doodles use
            // `fast_text_stream` (`thinkingBudget: 0`, fast tier, warm CLI pool) for ~300ms TTFT!
            let use_fast_tier =
                step_idx == 0 && chat_route == StudioChatRoute::FastEdit && step_images.is_empty();
            let vision_fut = if use_fast_tier {
                self.designer
                    .fast_text_stream(AGENT_SYSTEM_PROMPT, user_prompt, on_delta)
            } else {
                self.designer.vision_text_stream(
                    AGENT_SYSTEM_PROMPT,
                    user_prompt,
                    step_images,
                    on_delta,
                )
            };
            tokio::pin!(vision_fut);

            let mut raw_stream_buf = String::new();
            let mut last_pc_emit: Option<std::time::Instant> = None;
            let mut last_thought_emit: Option<std::time::Instant> = None;
            let mut last_chat_emit: Option<std::time::Instant> = None;
            let mut last_thought_sent = String::new();
            let mut last_projected_by_path: BTreeMap<String, String> = BTreeMap::new();
            let mut base_file_cache: BTreeMap<String, String> = BTreeMap::new();

            let load_base = |target_path: &str, cache: &mut BTreeMap<String, String>| -> Option<String> {
                if let Some(cached) = cache.get(target_path) {
                    return Some(cached.clone());
                }
                let clean_rel = target_path.trim_start_matches('/').trim_start_matches("pc/");
                for cand in [
                    format!("pc/{clean_rel}"),
                    target_path.to_string(),
                    clean_rel.to_string(),
                ] {
                    if let Ok(Some((_, bytes))) = self.read_workspace_doc(session_id, &cand) {
                        if let Ok(txt) = String::from_utf8(bytes) {
                            cache.insert(target_path.to_string(), txt.clone());
                            return Some(txt);
                        }
                    }
                }
                None
            };

            loop {
                tokio::select! {
                    biased;
                    _ = cancel_notify.notified() => break None,
                    res = &mut vision_fut => break Some(res),
                    maybe_delta = delta_rx.recv() => {
                        let Some(delta) = maybe_delta else {
                            break tokio::select! {
                                _ = cancel_notify.notified() => None,
                                res = &mut vision_fut => Some(res),
                            };
                        };
                        raw_stream_buf.push_str(&delta);
                        while let Ok(more) = delta_rx.try_recv() {
                            raw_stream_buf.push_str(&more);
                        }

                        let now = std::time::Instant::now();

                        // --- FAST LANE: single- or multi-block `@edit` / `@append` + ```pc streaming ---
                        if let Some(fl) = crate::pc_stream_projector::parse_fast_lane_blocks(
                            &raw_stream_buf,
                            default_pc_entry.as_deref(),
                        ) {
                            if let Some(active_block) = fl.blocks.last() {
                                let block_count = fl.blocks.len();
                                let label = match &active_block.target {
                                    crate::pc_stream_projector::FastLaneTarget::Component(c) => {
                                        if block_count > 1 {
                                            format!("Streaming edits to {c} (#{block_count})…")
                                        } else {
                                            format!("Streaming edits to {c}…")
                                        }
                                    }
                                    crate::pc_stream_projector::FastLaneTarget::Append => {
                                        format!("Streaming new artboard into {}…", active_block.path)
                                    }
                                    _ => {
                                        if block_count > 1 {
                                            format!("Streaming live patch #{block_count} to {}…", active_block.path)
                                        } else {
                                            format!("Streaming live patch to {}…", active_block.path)
                                        }
                                    }
                                };
                                if label != last_thought_sent {
                                    last_thought_sent = label.clone();
                                    self.set_agent_activity_connection(
                                        session_id,
                                        &chat_ctx.actor.id,
                                        Some(&chat_ctx.connection_id),
                                        &chat_ctx.actor.name,
                                        ParticipantActivity {
                                            status: ActivityStatus::Proposing,
                                            label: Some(label),
                                            target_scope: target_scope.clone(),
                                        },
                                        Some(90_000),
                                    );
                                }

                                // Stream raw `.pc` lines directly into Studio's Shadow DOM at ~25fps!
                                if last_pc_emit.is_none_or(|t| {
                                    now.duration_since(t) >= std::time::Duration::from_millis(40)
                                }) {
                                    let active_clean = active_block
                                        .path
                                        .trim_start_matches('/')
                                        .trim_start_matches("pc/");
                                    let file_blocks: Vec<&crate::pc_stream_projector::FastLaneBlock> =
                                        fl.blocks
                                            .iter()
                                            .filter(|b| {
                                                b.path
                                                    .trim_start_matches('/')
                                                    .trim_start_matches("pc/")
                                                    == active_clean
                                            })
                                            .collect();
                                    let base = load_base(active_clean, &mut base_file_cache);
                                    if let Ok(Some(projected_src)) =
                                        crate::pc_stream_projector::apply_fast_lane_blocks_to_source(
                                            &file_blocks,
                                            base.as_deref(),
                                            |src, comp| {
                                                component_line_range_in_source(active_clean, src, comp)
                                            },
                                        )
                                    {
                                        if last_projected_by_path.get(active_clean).map(String::as_str)
                                            != Some(projected_src.as_str())
                                        {
                                            last_pc_emit = Some(now);
                                            if let Ok(ack) = self.stream_pc_preview_chunk(
                                                session_id,
                                                active_clean,
                                                &projected_src,
                                                chat_ctx.actor.clone(),
                                                live_stream_id,
                                            ) {
                                                if !streamed_paths.iter().any(|p| p == active_clean) {
                                                    streamed_paths.push(active_clean.to_string());
                                                }
                                                if ack.get("applied").and_then(Value::as_bool)
                                                    == Some(true)
                                                {
                                                    last_projected_by_path.insert(
                                                        active_clean.to_string(),
                                                        projected_src,
                                                    );
                                                    stream_preview_frames += 1;
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // Stream plain reply text live into Studio's Chat bubble ONLY once
                            // all `@edit`/`@append` blocks are complete and we aren't mid-directive!
                            if fl.all_complete
                                && !fl.reply.is_empty()
                                && fl.reply != last_chat_delta_sent
                                && last_chat_emit.is_none_or(|t| {
                                    now.duration_since(t) >= std::time::Duration::from_millis(45)
                                })
                            {
                                last_chat_emit = Some(now);
                                last_chat_delta_sent = fl.reply.clone();
                                let cur_rev = self
                                    .try_read_session(session_id)
                                    .map(|s| s.rev)
                                    .unwrap_or(0);
                                self.emit_ephemeral(
                                    session_id,
                                    "chat_delta",
                                    cur_rev,
                                    json!({
                                        "turnId": turn_id,
                                        "text": fl.reply,
                                        "streaming": true,
                                    }),
                                );
                            }
                            continue;
                        }

                        // --- TOOL LANE: JSON `thought`, `patch_pc_text`, `reply` streaming ---
                        if last_thought_emit
                            .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(180))
                        {
                            if let Some(th) = crate::pc_stream_projector::extract_partial_json_string(
                                &raw_stream_buf,
                                "thought",
                            ) {
                                let clean_th = th.value.trim();
                                if clean_th.len() >= 8 && clean_th != last_thought_sent {
                                    last_thought_sent = clean_th.to_string();
                                    last_thought_emit = Some(now);
                                    self.set_agent_activity_connection(
                                        session_id,
                                        &chat_ctx.actor.id,
                                        Some(&chat_ctx.connection_id),
                                        &chat_ctx.actor.name,
                                        ParticipantActivity {
                                            status: ActivityStatus::Proposing,
                                            label: Some(truncate_label(clean_th, 46)),
                                            target_scope: target_scope.clone(),
                                        },
                                        Some(90_000),
                                    );
                                }
                            }
                        }

                        if last_chat_emit
                            .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(55))
                        {
                            let maybe_reply = crate::pc_stream_projector::extract_partial_json_string(
                                &raw_stream_buf,
                                "finishReply",
                            )
                            .or_else(|| {
                                crate::pc_stream_projector::extract_partial_json_string(
                                    &raw_stream_buf,
                                    "reply",
                                )
                            });
                            if let Some(rep) = maybe_reply {
                                let clean_rep = rep.value.trim();
                                if clean_rep.len() >= 6 && clean_rep != last_chat_delta_sent {
                                    last_chat_emit = Some(now);
                                    last_chat_delta_sent = clean_rep.to_string();
                                    let cur_rev = self
                                        .try_read_session(session_id)
                                        .map(|s| s.rev)
                                        .unwrap_or(0);
                                    self.emit_ephemeral(
                                        session_id,
                                        "chat_delta",
                                        cur_rev,
                                        json!({
                                            "turnId": turn_id,
                                            "text": clean_rep,
                                            "streaming": true,
                                        }),
                                    );
                                }
                            }
                        }

                        if last_pc_emit
                            .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(45))
                        {
                            let projected = crate::pc_stream_projector::project_streaming_pc(
                                &raw_stream_buf,
                                default_pc_entry.as_deref(),
                                |target_path| load_base(target_path, &mut base_file_cache),
                            );
                            if let Some(proj) = projected {
                                if let Some(ref proj_path) = proj.path {
                                    if last_projected_by_path.get(proj_path).map(String::as_str)
                                        != Some(proj.pc_source.as_str())
                                    {
                                        last_pc_emit = Some(now);
                                        if let Ok(ack) = self.stream_pc_preview_chunk(
                                            session_id,
                                            proj_path,
                                            &proj.pc_source,
                                            chat_ctx.actor.clone(),
                                            live_stream_id,
                                        ) {
                                            if !streamed_paths.iter().any(|p| p == proj_path) {
                                                streamed_paths.push(proj_path.clone());
                                            }
                                            if ack.get("applied").and_then(Value::as_bool)
                                                == Some(true)
                                            {
                                                last_projected_by_path.insert(
                                                    proj_path.clone(),
                                                    proj.pc_source,
                                                );
                                                stream_preview_frames += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        };

        StreamStepOutcome {
            raw_text: raw_text_opt,
            streamed_paths,
            stream_preview_frames,
        }
    }

    pub(super) fn abort_streamed_previews(
        &self,
        session_id: &str,
        chat_ctx: &crate::room::CallContext,
        live_stream_id: &str,
        paths: &mut Vec<String>,
    ) {
        for sp in paths.drain(..) {
            let _ = self.stream_pc_chunk_with_options(
                session_id,
                &sp,
                "abort",
                "",
                chat_ctx.actor.clone(),
                Some(live_stream_id),
                None,
                false,
            );
        }
    }
}
