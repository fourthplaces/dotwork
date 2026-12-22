use super::super::*;
use super::prompt::{
    build_agent_step_user_prompt, classify_studio_chat_route,
    prompt_explicitly_requests_visual_inspection, prompt_needs_vision, StudioChatRoute,
    MAX_AGENT_STEPS,
};
use super::tools::{activity_status_for_tool, resolve_canonical_tool};

impl SessionStore {
    /// Bounded multi-step tool-calling loop for the built-in Studio Chat Designer.
    /// Runs as a first-class Room member (`CallContext::chat_agent(turn_id)`) dispatching every
    /// action through the EXACT same canonical `crate::mcp::dispatch_session_tool` seam as `/mcp`
    /// (including `session_select` for Follow gliding, `dotwork_pc_stream`, `dotwork_pc_mutate`,
    /// `room_thread_*`, and `ToolPolicy::ScopedAgent` safety).
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn run_chat_agent_loop(
        &self,
        session_id: &str,
        prompt: &str,
        frames_base64: &[String],
        target_scope: Option<String>,
        current_engine: Option<String>,
        thread_id: Option<&str>,
        run_settings: Option<&ChatRunSettings>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        let turn_id = next_room_id("turn");
        let active_thread_id = thread_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(MAIN_THREAD_ID);
        // Direct owner-initiated Studio Chat runs with Editor policy; autonomous comment-triggered
        // agents run with ScopedAgent policy (gating write_code & GitHub issue filing).
        let chat_ctx = crate::room::CallContext::chat_agent(&turn_id, crate::room::ToolPolicy::Editor);
        let caps = self.designer.capabilities();

        // Persist the user's request BEFORE the agent loop starts (unless this pinned comment
        // thread already recorded the exact prompt message on pin creation/reply).
        let already_recorded = active_thread_id != MAIN_THREAD_ID
            && self
                .list_room_messages(session_id, Some(active_thread_id))
                .ok()
                .and_then(|msgs| msgs.last().cloned())
                .is_some_and(|m| {
                    m.actor.kind == ParticipantKind::Human
                        && prompt.trim().ends_with(m.text.trim())
                });
        if !already_recorded {
            let _ = self.post_room_message(
                session_id,
                active_thread_id,
                Actor::new("human:designer", ParticipantKind::Human, "Designer"),
                prompt.to_string(),
                None,
                None,
                Vec::new(),
                Vec::new(),
            );
        }

        let recent_history: Vec<Value> = self
            .list_room_messages(session_id, Some(active_thread_id))
            .unwrap_or_default()
            .into_iter()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| {
                json!({
                    "author": m.actor.name,
                    "kind": m.actor.kind,
                    "text": truncate_label(&m.text, 240),
                })
            })
            .collect();

        let (mut brief, cached_preview) = self.brief_session(session_id, None, Some(5_000))?;
        let mut current_images: Vec<crate::designer::VisionImageInput> = Vec::new();
        for raw in frames_base64.iter().take(2) {
            let clean = raw.split(',').next_back().unwrap_or(raw).trim();
            if !clean.is_empty() {
                current_images.push(crate::designer::VisionImageInput {
                    mime_type: "image/png".to_string(),
                    data_base64: clean.to_string(),
                });
            }
        }
        let has_doodles = brief
            .get("doodleStrokes")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        let brief_target = brief
            .get("target")
            .and_then(Value::as_str)
            .unwrap_or("html");
        let has_selection = brief.get("focus").is_some_and(|f| {
            f.get("selectedLayerName").and_then(Value::as_str).is_some()
                || f.get("selectedEntityId").and_then(Value::as_str).is_some()
                || f.get("selectedNodes")
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty())
        });
        let raw_route = classify_studio_chat_route(
            prompt,
            brief_target,
            has_doodles,
            !frames_base64.is_empty(),
            has_selection,
        );
        // Never hijack interactive-pipeline engines (e.g. Brushwork layer-slicing / ai_image or
        // custom engines declaring `intakeQuestions`) into text-only Shotgun fan-out.
        let target_requires_interactive = brief
            .get("pipelines")
            .and_then(Value::as_array)
            .is_some_and(|pipes| {
                pipes.iter().any(|p| {
                    p.get("targetId").and_then(Value::as_str) == Some(brief_target)
                        && super::super::shotgun::pipeline_json_requires_interactive(p)
                })
            });
        let explicit_swarm_mode = run_settings.and_then(ChatRunSettings::explicit_shotgun_mode);
        let chat_route = if explicit_swarm_mode.is_some() && !target_requires_interactive {
            StudioChatRoute::Shotgun
        } else if target_requires_interactive
            && matches!(raw_route, StudioChatRoute::Shotgun)
        {
            StudioChatRoute::FullAgent
        } else {
            raw_route
        };

        // Register cooperative SteeringMailbox + Cancellation handle for this turn BEFORE any
        // fast-path execution (including parallel Shotgun) so Studio's Stop button cancels cleanly
        // and RAII drop guards immediately clear any active ghost artboards!
        let turn_cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_notify = Arc::new(tokio::sync::Notify::new());
        let (steer_tx, mut steer_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        {
            let mut guard = self.active_turns.lock();
            guard.insert(
                session_id.to_string(),
                ActiveTurnHandle {
                    turn_id: turn_id.clone(),
                    cancelled: turn_cancelled.clone(),
                    cancel_notify: cancel_notify.clone(),
                    steer_tx,
                },
            );
        }
        let _turn_guard = ActiveTurnGuard {
            store: self,
            session_id: session_id.to_string(),
            turn_id: turn_id.clone(),
        };

        // Tier 2 Fast Path: automatically route multi-component / greenfield Studio Chat prompts
        // on `.pc` sessions to parallel pipelined Shotgun (with instant ghost artboards + 30fps
        // per-slice streaming + full conversation history & non-overlapping `nextFrameOrigin`).
        // Falls through seamlessly to the standard agent loop if Shotgun fails or commits 0 slices.
        if chat_route == StudioChatRoute::Shotgun {
            if let Some(active_pc_file) = brief
                .get("pcEntry")
                .and_then(Value::as_str)
                .map(str::to_string)
            {
                let mut ctx_parts: Vec<String> = Vec::new();
                if recent_history.len() > 1 {
                    let prior = &recent_history[..recent_history.len().saturating_sub(1)];
                    let tail: Vec<String> = prior
                        .iter()
                        .rev()
                        .take(4)
                        .rev()
                        .filter_map(|m| {
                            let role = m
                                .get("author")
                                .or_else(|| m.get("role"))
                                .and_then(Value::as_str)
                                .unwrap_or("user");
                            let text = m.get("text").and_then(Value::as_str)?.trim();
                            if text.is_empty() {
                                None
                            } else {
                                Some(format!("{role}: {}", truncate_label(text, 140)))
                            }
                        })
                        .collect();
                    if !tail.is_empty() {
                        ctx_parts.push(format!("Recent chat:\n{}", tail.join("\n")));
                    }
                }
                if let Some(origin) = brief.get("nextFrameOrigin") {
                    ctx_parts.push(format!(
                        "Start new artboard @frame origins at or right of nextFrameOrigin={origin} so frames never overlap existing artboards."
                    ));
                }
                let shotgun_context = if ctx_parts.is_empty() {
                    None
                } else {
                    Some(ctx_parts.join("\n"))
                };
                let swarm_mode = explicit_swarm_mode.unwrap_or(ShotgunMode::DivideAndConquer);
                let swarm_count = run_settings
                    .and_then(|rs| rs.count)
                    .or(Some(match swarm_mode {
                        ShotgunMode::SeparateVersions => 2,
                        ShotgunMode::ExploreVariations => 3,
                        ShotgunMode::DivideAndConquer => 4,
                    }));
                let swarm_axis = run_settings
                    .and_then(|rs| rs.variation_axis)
                    .unwrap_or_default();
                let swarm_models = run_settings
                    .map(|rs| rs.worker_models.clone())
                    .unwrap_or_default();
                let swarm_bold = run_settings.is_some_and(|rs| rs.experiment_bold);
                let planning_label = match swarm_mode {
                    ShotgunMode::DivideAndConquer => "Planning parallel UI slices…".to_string(),
                    ShotgunMode::SeparateVersions => format!(
                        "Running {} competing versions…",
                        swarm_count.unwrap_or(2)
                    ),
                    ShotgunMode::ExploreVariations => format!(
                        "Exploring {} variations…",
                        swarm_axis.as_str()
                    ),
                };
                self.set_agent_activity_connection(
                    session_id,
                    &chat_ctx.actor.id,
                    Some(&chat_ctx.connection_id),
                    &chat_ctx.actor.name,
                    ParticipantActivity {
                        status: ActivityStatus::Thinking,
                        label: Some(planning_label),
                        target_scope: target_scope.clone(),
                    },
                    Some(90_000),
                );
                let shotgun_fut = self.run_shotgun(
                    session_id,
                    ShotgunRequest {
                        prompt: prompt.to_string(),
                        mode: swarm_mode,
                        target: Some(brief_target.to_string()),
                        file: Some(active_pc_file),
                        max_workers: swarm_count,
                        worker_models: swarm_models,
                        variation_axis: swarm_axis,
                        experiment_bold: swarm_bold,
                        context: shotgun_context,
                        ..Default::default()
                    },
                );
                let shotgun_res = tokio::select! {
                    biased;
                    _ = cancel_notify.notified() => None,
                    res = shotgun_fut => Some(res),
                };
                if shotgun_res.is_none() || turn_cancelled.load(Ordering::SeqCst) {
                    self.remove_presence_connection(
                        session_id,
                        &chat_ctx.actor.id,
                        Some(&chat_ctx.connection_id),
                    );
                    let reply = "Stopped — ready for your next direction.".to_string();
                    let (rev, snap) = self.snapshot(session_id)?;
                    let _ = self.post_room_message_with_blocks(
                        session_id,
                        active_thread_id,
                        chat_ctx.actor.clone(),
                        reply.clone(),
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    );
                    self.emit(
                        session_id,
                        "designer_turn",
                        rev,
                        json!({
                            "threadId": active_thread_id,
                            "provider": caps.provider,
                            "model": caps.model,
                            "reply": reply,
                            "patch": {},
                            "resynthesized": false,
                            "cancelled": true,
                            "agentSteps": [],
                        }),
                    );
                    return Ok((
                        ChatTurnOutcome {
                            provider: caps.provider,
                            model: caps.model,
                            reply,
                            patch: DesignerPatch::default(),
                            resynthesized: false,
                            style_id: None,
                            engine: current_engine,
                            render_module_id: snap
                                .get("renderModuleId")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            checkpoint_id: None,
                            quick_replies: Vec::new(),
                            agent_steps: Vec::new(),
                        },
                        snap,
                    ));
                }
                if let Some(Ok(outcome)) = shotgun_res {
                    if !outcome.committed_components.is_empty() {
                        self.remove_presence_connection(
                            session_id,
                            &chat_ctx.actor.id,
                            Some(&chat_ctx.connection_id),
                        );
                        let reply = format!(
                            "Built {} component{} in parallel ({:.1}s): {}.",
                            outcome.committed_components.len(),
                            if outcome.committed_components.len() == 1 { "" } else { "s" },
                            outcome.elapsed_ms as f64 / 1000.0,
                            outcome.committed_components.join(", "),
                        );
                        let (rev, snap) = self.snapshot(session_id)?;
                        let agent_steps = vec![json!({
                            "step": 1,
                            "action": "dotwork_shotgun",
                            "thought": format!(
                                "Parallel Shotgun ({}, pipelined={}): {} slices in {}ms",
                                outcome.worker_model,
                                outcome.pipelined,
                                outcome.committed_components.len(),
                                outcome.elapsed_ms
                            ),
                            "ok": true,
                            "result": {
                                "file": outcome.file,
                                "committedComponents": outcome.committed_components,
                                "elapsedMs": outcome.elapsed_ms,
                            },
                        })];
                        let _ = self.post_room_message_with_blocks(
                            session_id,
                            active_thread_id,
                            chat_ctx.actor.clone(),
                            reply.clone(),
                            None,
                            None,
                            vec![outcome.file.clone()],
                            Vec::new(),
                            Vec::new(),
                        );
                        self.emit(
                            session_id,
                            "designer_turn",
                            rev,
                            json!({
                                "threadId": active_thread_id,
                                "provider": caps.provider,
                                "model": outcome.worker_model,
                                "reply": reply,
                                "patch": {},
                                "resynthesized": false,
                                "shotgun": true,
                                "pipelined": outcome.pipelined,
                                "elapsedMs": outcome.elapsed_ms,
                                "committedComponents": outcome.committed_components,
                                "agentSteps": agent_steps,
                            }),
                        );
                        return Ok((
                            ChatTurnOutcome {
                                provider: caps.provider,
                                model: outcome.worker_model,
                                reply,
                                patch: DesignerPatch::default(),
                                resynthesized: false,
                                style_id: None,
                                engine: current_engine,
                                render_module_id: snap
                                    .get("renderModuleId")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                                checkpoint_id: None,
                                quick_replies: Vec::new(),
                                agent_steps,
                            },
                            snap,
                        ));
                    }
                }
            }
        }

        let needs_vision = prompt_needs_vision(prompt, brief_target, has_doodles);
        let explicit_visual = prompt_explicitly_requests_visual_inspection(prompt);
        let live_attached = brief
            .get("liveStudioAttached")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if needs_vision {
            if current_images.is_empty() && !has_doodles {
                if let Some(png) = cached_preview.clone() {
                    current_images.push(crate::designer::VisionImageInput {
                        mime_type: "image/png".to_string(),
                        data_base64: B64.encode(png),
                    });
                }
            }
            // Zero-Wait Pre-Turn Capture: NEVER block up to 1.5s on a live WS screenshot unless
            // doodles must be composited OR no cached preview exists AND the user explicitly asked
            // for visual inspection!
            let must_capture_fresh =
                has_doodles || (current_images.is_empty() && explicit_visual);
            if live_attached && must_capture_fresh {
                let plan = CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: BTreeMap::new(),
                };
                if let Ok(Ok(cap)) = tokio::time::timeout(
                    std::time::Duration::from_millis(1_500),
                    self.capture_visual(session_id, &plan),
                )
                .await
                {
                    if let Some(png) = cap.contact_sheet_png {
                        current_images.insert(
                            0,
                            crate::designer::VisionImageInput {
                                mime_type: "image/png".to_string(),
                                data_base64: B64.encode(png),
                            },
                        );
                    }
                }
            }
            if current_images.is_empty() {
                if let Some(png) = cached_preview {
                    current_images.push(crate::designer::VisionImageInput {
                        mime_type: "image/png".to_string(),
                        data_base64: B64.encode(png),
                    });
                }
            }
        } else {
            // Skip ~1,600 vision tokens on pure declarative `.pc` edits when no doodles exist.
            current_images.clear();
        }

        let short_label = truncate_label(prompt, 42);
        self.set_agent_activity_connection(
            session_id,
            &chat_ctx.actor.id,
            Some(&chat_ctx.connection_id),
            &chat_ctx.actor.name,
            ParticipantActivity {
                status: ActivityStatus::Thinking,
                label: Some(short_label),
                target_scope: target_scope.clone(),
            },
            Some(90_000),
        );

        let mut agent_steps: Vec<Value> = Vec::new();
        let mut touched_pc: Vec<String> = Vec::new();
        let mut applied_patch = DesignerPatch::default();
        let mut last_checkpoint_id: Option<String> = None;
        let mut final_reply: Option<String> = None;
        let mut quick_replies: Vec<crate::dotproj::QuickReplyOption> = Vec::new();
        let mut final_blocks: Vec<crate::room::MessageBlock> = Vec::new();
        let mut steering_notes: Vec<String> = Vec::new();

        for step_idx in 0..MAX_AGENT_STEPS {
            if turn_cancelled.load(Ordering::SeqCst) {
                final_reply = Some("Stopped — ready for your next direction.".to_string());
                break;
            }
            while let Ok(note) = steer_rx.try_recv() {
                steering_notes.push(note);
            }


            let user_prompt = build_agent_step_user_prompt(
                &brief,
                prompt,
                has_doodles,
                &recent_history,
                &agent_steps,
                step_idx,
                &steering_notes,
                current_images.len(),
            );

            let default_pc_entry = brief
                .get("pcEntry")
                .and_then(Value::as_str)
                .map(str::to_string);
            let live_stream_id = format!("agent:{turn_id}:s{step_idx}");

            let stream_outcome = self
                .stream_agent_step_response(
                    session_id,
                    &turn_id,
                    step_idx,
                    chat_route,
                    needs_vision,
                    has_doodles,
                    &current_images,
                    &user_prompt,
                    &default_pc_entry,
                    &chat_ctx,
                    &target_scope,
                    &live_stream_id,
                    &cancel_notify,
                )
                .await;
            let raw_text_opt = stream_outcome.raw_text;
            let mut streamed_paths = stream_outcome.streamed_paths;
            let stream_preview_frames = stream_outcome.stream_preview_frames;

            if turn_cancelled.load(Ordering::SeqCst) || raw_text_opt.is_none() {
                self.abort_streamed_previews(
                    session_id,
                    &chat_ctx,
                    &live_stream_id,
                    &mut streamed_paths,
                );
                final_reply = Some("Stopped — ready for your next direction.".to_string());
                break;
            }
            let raw_text = match raw_text_opt.unwrap() {
                Ok(v) => v,
                Err(e) => {
                    self.abort_streamed_previews(
                        session_id,
                        &chat_ctx,
                        &live_stream_id,
                        &mut streamed_paths,
                    );
                    self.remove_presence_connection(
                        session_id,
                        &chat_ctx.actor.id,
                        Some(&chat_ctx.connection_id),
                    );
                    if agent_steps.is_empty() {
                        return Err(e);
                    }
                    final_reply = Some(format!(
                        "Completed {} step(s), then paused because the model returned an error: {e}",
                        agent_steps.len()
                    ));
                    break;
                }
            };

            // --- FAST LANE COMMIT SEAM (single- or multi-block `@edit` / `@append` + raw ```pc) ---
            if let Some(fl) = crate::pc_stream_projector::parse_fast_lane_blocks(
                &raw_text,
                default_pc_entry.as_deref(),
            ) {
                let block_count = fl.blocks.len();
                let mut file_order: Vec<String> = Vec::new();
                let mut blocks_by_file: BTreeMap<
                    String,
                    Vec<&crate::pc_stream_projector::FastLaneBlock>,
                > = BTreeMap::new();
                for b in &fl.blocks {
                    let clean_rel = b
                        .path
                        .trim_start_matches('/')
                        .trim_start_matches("pc/")
                        .to_string();
                    if !blocks_by_file.contains_key(&clean_rel) {
                        file_order.push(clean_rel.clone());
                    }
                    blocks_by_file.entry(clean_rel).or_default().push(b);
                }

                let fl_res = self
                    .commit_fast_lane_blocks(
                        session_id,
                        prompt,
                        &chat_ctx,
                        &live_stream_id,
                        &fl,
                        block_count,
                        &file_order,
                        &blocks_by_file,
                        &mut streamed_paths,
                        &mut touched_pc,
                    )
                    .await;

                self.abort_streamed_previews(
                    session_id,
                    &chat_ctx,
                    &live_stream_id,
                    &mut streamed_paths,
                );

                let (ok, result_val) = match fl_res {
                    Ok(v) => (true, v),
                    Err(e) => (false, json!({ "error": e })),
                };
                let thought_summary = if block_count == 1 {
                    format!("{:?} {}", fl.blocks[0].target, file_order[0])
                } else {
                    format!("{block_count} edits across {}", file_order.join(", "))
                };
                let step_record = json!({
                    "step": step_idx + 1,
                    "action": "fast_edit",
                    "tool": "fast_edit",
                    "thought": thought_summary,
                    "ok": ok,
                    "blocksCount": block_count,
                    "streamPreviewFrames": stream_preview_frames,
                    "result": result_val,
                });
                agent_steps.push(step_record.clone());
                let cur_rev = self
                    .try_read_session(session_id)
                    .map(|s| s.rev)
                    .unwrap_or(0);
                self.emit(session_id, "agent_step", cur_rev, step_record);

                if ok {
                    let reply_str = if fl.reply.is_empty() {
                        format!("Updated {}.", file_order.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", "))
                    } else {
                        fl.reply
                    };
                    self.emit_ephemeral(
                        session_id,
                        "chat_delta",
                        cur_rev,
                        json!({
                            "turnId": turn_id,
                            "text": reply_str,
                            "streaming": false,
                        }),
                    );
                    let mut late_steered = false;
                    while let Ok(note) = steer_rx.try_recv() {
                        steering_notes.push(note);
                        late_steered = true;
                    }
                    if (!late_steered && !has_doodles) || step_idx + 1 >= MAX_AGENT_STEPS {
                        final_reply = Some(reply_str);
                        break;
                    }
                    if let Ok((fresh_brief, _)) = self.brief_session(session_id, None, Some(5_000)) {
                        brief = fresh_brief;
                    }
                }
                continue;
            }

            let decision = match crate::designer::extract_json_value(&raw_text) {
                Ok(v) => v,
                Err(_) => {
                    // Plain natural-language answer without an edit or JSON wrapper — treat cleanly as done!
                    self.abort_streamed_previews(session_id, &chat_ctx, &live_stream_id, &mut streamed_paths);
                    let trimmed = raw_text.trim();
                    final_reply = Some(if trimmed.is_empty() {
                        "Done.".to_string()
                    } else {
                        trimmed.to_string()
                    });
                    break;
                }
            };

            let is_done = decision
                .get("done")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || decision
                    .get("action")
                    .and_then(Value::as_str)
                    .is_some_and(|a| a.eq_ignore_ascii_case("done"));

            if is_done {
                self.abort_streamed_previews(session_id, &chat_ctx, &live_stream_id, &mut streamed_paths);
                // If a mid-turn steering update arrived while the model was finalizing,
                // absorb it and take one more step instead of silently dropping it!
                let mut late_steered = false;
                while let Ok(note) = steer_rx.try_recv() {
                    steering_notes.push(note);
                    late_steered = true;
                }
                if late_steered && step_idx + 1 < MAX_AGENT_STEPS {
                    continue;
                }
                final_reply = decision
                    .get("reply")
                    .or_else(|| decision.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| Some("Done.".to_string()));
                if let Some(qrs) = decision.get("quickReplies") {
                    if let Ok(parsed) =
                        serde_json::from_value::<Vec<crate::dotproj::QuickReplyOption>>(qrs.clone())
                    {
                        quick_replies = parsed;
                    }
                }
                break;
            }

            let action = decision
                .get("action")
                .or_else(|| decision.get("tool"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let mut args = decision
                .get("args")
                .or_else(|| decision.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let thought = decision
                .get("thought")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            if action.is_empty() {
                self.abort_streamed_previews(session_id, &chat_ctx, &live_stream_id, &mut streamed_paths);
                final_reply = decision
                    .get("reply")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| Some("Finished reviewing the project.".to_string()));
                break;
            }


            // Map short legacy aliases onto canonical MCP tool names (ONE execution seam!).
            let canonical_tool = resolve_canonical_tool(action.as_str());
            let activity_status = activity_status_for_tool(canonical_tool);
            self.set_agent_activity_connection(
                session_id,
                &chat_ctx.actor.id,
                Some(&chat_ctx.connection_id),
                &chat_ctx.actor.name,
                ParticipantActivity {
                    status: activity_status,
                    label: Some(if thought.is_empty() {
                        format!("Running {canonical_tool}")
                    } else {
                        truncate_label(&thought, 42)
                    }),
                    target_scope: target_scope.clone(),
                },
                Some(90_000),
            );

            let finish_reply_candidate = args
                .get("finishReply")
                .or_else(|| decision.get("finishReply"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let finish_quick_replies: Vec<crate::dotproj::QuickReplyOption> = args
                .get("quickReplies")
                .or_else(|| decision.get("quickReplies"))
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();

            let tool_outcome = self
                .execute_agent_tool_step(
                    session_id,
                    prompt,
                    &turn_id,
                    step_idx,
                    has_doodles,
                    &brief,
                    &chat_ctx,
                    &target_scope,
                    &live_stream_id,
                    &action,
                    canonical_tool,
                    &mut args,
                    &finish_reply_candidate,
                    &finish_quick_replies,
                    &turn_cancelled,
                    &cancel_notify,
                    &mut streamed_paths,
                    &mut touched_pc,
                    &mut applied_patch,
                    &mut last_checkpoint_id,
                    &mut final_blocks,
                )
                .await;
            let step_result = tool_outcome.step_result;
            let mutated_doc = tool_outcome.mutated_doc;
            let one_shot_finish = tool_outcome.one_shot_finish;

            // If we opened an ephemeral live-stream preview during this step and the commit did
            // not consume it (e.g. off-screen validation failed), abort cleanly back to baseline!
            self.abort_streamed_previews(session_id, &chat_ctx, &live_stream_id, &mut streamed_paths);

            let (ok, result_val) = match step_result {
                Ok((val, maybe_png)) => {
                    if let Some(png) = maybe_png {
                        current_images.truncate(1);
                        current_images.push(crate::designer::VisionImageInput {
                            mime_type: "image/png".to_string(),
                            data_base64: B64.encode(png),
                        });
                    }
                    if mutated_doc && one_shot_finish.is_none() {
                        if let Ok((fresh_brief, _)) = self.brief_session(session_id, None, Some(5_000)) {
                            brief = fresh_brief;
                        }
                    }
                    (true, val)
                }
                Err(e) => (false, json!({ "error": e })),
            };

            let step_record = json!({
                "step": step_idx + 1,
                "action": action,
                "tool": canonical_tool,
                "thought": thought,
                "ok": ok,
                "streamPreviewFrames": stream_preview_frames,
                "result": result_val,
            });
            agent_steps.push(step_record.clone());

            let cur_rev = self
                .try_read_session(session_id)
                .map(|s| s.rev)
                .unwrap_or(0);
            self.emit(session_id, "agent_step", cur_rev, step_record);

            if let Some((reply_str, qrs)) = one_shot_finish {
                let mut late_steered = false;
                while let Ok(note) = steer_rx.try_recv() {
                    steering_notes.push(note);
                    late_steered = true;
                }
                if !late_steered || step_idx + 1 >= MAX_AGENT_STEPS {
                    final_reply = Some(reply_str);
                    if !qrs.is_empty() {
                        quick_replies = qrs;
                    }
                    break;
                }
                // Late steering arrived while finishing: refresh brief before taking one more step.
                if let Ok((fresh_brief, _)) = self.brief_session(session_id, None, Some(5_000)) {
                    brief = fresh_brief;
                }
            }
        }

        self.remove_presence_connection(
            session_id,
            &chat_ctx.actor.id,
            Some(&chat_ctx.connection_id),
        );

        let reply = final_reply.unwrap_or_else(|| {
            if agent_steps.is_empty() {
                "Reviewed the project.".to_string()
            } else {
                format!("Completed {} step(s) on the project.", agent_steps.len())
            }
        });
        let (rev, snap) = self.snapshot(session_id)?;

        // Persist assistant reply (with any structured Prompt/Doodle/Gallery blocks) into the originating Room thread.
        let _ = self.post_room_message_with_blocks(
            session_id,
            active_thread_id,
            chat_ctx.actor.clone(),
            reply.clone(),
            None,
            last_checkpoint_id.clone(),
            touched_pc,
            quick_replies.clone(),
            final_blocks,
        );

        self.emit(
            session_id,
            "designer_turn",
            rev,
            json!({
                "threadId": active_thread_id,
                "provider": caps.provider,
                "model": caps.model,
                "reply": reply,
                "patch": applied_patch,
                "resynthesized": false,
                "checkpointId": last_checkpoint_id,
                "quickReplies": quick_replies,
                "agentSteps": agent_steps,
            }),
        );

        Ok((
            ChatTurnOutcome {
                provider: caps.provider,
                model: caps.model,
                reply,
                patch: applied_patch,
                resynthesized: false,
                style_id: None,
                engine: current_engine,
                render_module_id: snap
                    .get("renderModuleId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                checkpoint_id: last_checkpoint_id,
                quick_replies,
                agent_steps,
            },
            snap,
        ))
    }
}
