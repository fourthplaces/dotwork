use super::super::*;
use super::prompt::{component_line_range_in_source, MAX_AGENT_STEPS};

pub(super) fn resolve_canonical_tool(action: &str) -> &str {
    match action {
        "pc_outline" | "dotwork_pc_outline" => "session_pc_outline",
        "pc_mutate" => "dotwork_pc_mutate",
        "pc_stream" => "dotwork_pc_stream",
        "select" => "session_select",
        "point" => "session_point",
        "read_code" => "dotwork_read_code",
        "write_code" => "dotwork_write_code",
        "paint_asset" | "dotwork_paint_asset" => "session_paint_asset",
        "provision_engine" => "dotwork_provision_engine",
        "craft_medium" => "dotwork_craft_medium",
        "simulate_input" => "session_simulate_input",
        "watch_motion" => "session_watch_motion",
        "propose_variations" => "session_propose_variations",
        other => other,
    }
}

pub(super) fn activity_status_for_tool(canonical_tool: &str) -> ActivityStatus {
    match canonical_tool {
        "session_pc_outline"
        | "dotwork_read_code"
        | "session_observe"
        | "session_simulate_input"
        | "session_watch_motion"
        | "room_thread_list" => ActivityStatus::Observing,
        "session_propose_variations" | "dotwork_pc_stream" | "dotwork_pc_mutate" => {
            ActivityStatus::Proposing
        }
        _ => ActivityStatus::Thinking,
    }
}

pub(super) struct AgentToolStepOutcome {
    pub(super) step_result: Result<(Value, Option<Vec<u8>>), String>,
    pub(super) mutated_doc: bool,
    pub(super) one_shot_finish: Option<(String, Vec<crate::dotproj::QuickReplyOption>)>,
}

impl SessionStore {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn commit_fast_lane_blocks(
        &self,
        session_id: &str,
        prompt: &str,
        chat_ctx: &crate::room::CallContext,
        live_stream_id: &str,
        fl: &crate::pc_stream_projector::FastLaneMultiParse,
        block_count: usize,
        file_order: &[String],
        blocks_by_file: &BTreeMap<String, Vec<&crate::pc_stream_projector::FastLaneBlock>>,
        streamed_paths: &mut Vec<String>,
        touched_pc: &mut Vec<String>,
    ) -> Result<Value, String> {
        if !fl.all_complete
            || fl.blocks.iter().any(|b| !b.code_complete || b.code.trim().is_empty())
        {
            Err("One or more Fast Lane ```pc blocks were incomplete or empty.".to_string())
        } else {
            // Phase 1: Apply all blocks per file first, then atomically validate the
            // entire batch in a single overlaid `PcGraph` so cross-file mixed-media mounts
            // (e.g. `@edit icon_lottie.pc` + `@edit app.pc` importing `./icon_lottie.pc`)
            // succeed in ONE turn without false unresolved-import errors.
            let mut candidate_files: Vec<(String, String)> = Vec::new();
            let mut validation_err: Option<String> = None;

            for clean_rel in file_order {
                let base_text: Option<String> = [
                    format!("pc/{clean_rel}"),
                    clean_rel.clone(),
                ]
                .iter()
                .find_map(|cand| {
                    self.read_workspace_doc(session_id, cand)
                        .ok()
                        .flatten()
                        .and_then(|(_, b)| String::from_utf8(b).ok())
                });
                let file_blocks = &blocks_by_file[clean_rel];
                match crate::pc_stream_projector::apply_fast_lane_blocks_to_source(
                    file_blocks,
                    base_text.as_deref(),
                    |src, comp| component_line_range_in_source(clean_rel, src, comp),
                ) {
                    Err(e) => {
                        validation_err = Some(e);
                        break;
                    }
                    Ok(None) => {
                        validation_err =
                            Some(format!("Fast Lane edit for `{clean_rel}` produced no content."));
                        break;
                    }
                    Ok(Some(final_source)) => {
                        candidate_files.push((clean_rel.clone(), final_source));
                    }
                }
            }

            let verified_files = if validation_err.is_none() && !candidate_files.is_empty() {
                match self.dry_run_verify_pc_batch(session_id, &candidate_files) {
                    Err(e) => {
                        validation_err = Some(e);
                        Vec::new()
                    }
                    Ok(check)
                        if check.get("ok").and_then(Value::as_bool) != Some(true) =>
                    {
                        validation_err = Some(format!(
                            "Off-screen schema check failed: {}",
                            check.get("diagnostics").cloned().unwrap_or(Value::Null)
                        ));
                        Vec::new()
                    }
                    Ok(_) => candidate_files,
                }
            } else {
                Vec::new()
            };

            if let Some(err) = validation_err {
                Err(err)
            } else {
                // Phase 2: All touched files verified — clear previews and commit!
                if !streamed_paths.is_empty() {
                    streamed_paths.clear();
                    self.clear_streaming_preview(session_id, &chat_ctx.actor.id, live_stream_id);
                }
                let mut last_compact = serde_json::Map::new();
                let mut commit_err: Option<String> = None;
                for (clean_rel, final_source) in verified_files {
                    let write_args = json!({
                        "sessionId": session_id,
                        "path": clean_rel,
                        "content": final_source,
                        "label": format!("Chat: {}", truncate_label(prompt, 36)),
                    });
                    match Box::pin(crate::mcp::dispatch_session_tool(
                        self,
                        chat_ctx,
                        "project_write_pc",
                        write_args,
                    ))
                    .await
                    {
                        Ok(reply) => {
                            if !touched_pc.iter().any(|x| x == &clean_rel) {
                                touched_pc.push(clean_rel.clone());
                            }
                            if let Value::Object(mut m) = reply.first_json() {
                                m.remove("snapshot");
                                last_compact = m;
                            }
                        }
                        Err(e) => {
                            commit_err = Some(e);
                            break;
                        }
                    }
                }
                if let Some(err) = commit_err {
                    Err(err)
                } else {
                    last_compact.insert("ok".to_string(), json!(true));
                    last_compact.insert("fastLane".to_string(), json!(true));
                    last_compact.insert("blocksCount".to_string(), json!(block_count));
                    last_compact.insert("files".to_string(), json!(file_order));
                    Ok(Value::Object(last_compact))
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_agent_tool_step(
        &self,
        session_id: &str,
        prompt: &str,
        turn_id: &str,
        step_idx: usize,
        has_doodles: bool,
        brief: &Value,
        chat_ctx: &crate::room::CallContext,
        target_scope: &Option<String>,
        live_stream_id: &str,
        action: &str,
        canonical_tool: &str,
        args: &mut Value,
        finish_reply_candidate: &Option<String>,
        finish_quick_replies: &[crate::dotproj::QuickReplyOption],
        turn_cancelled: &Arc<std::sync::atomic::AtomicBool>,
        cancel_notify: &Arc<tokio::sync::Notify>,
        streamed_paths: &mut Vec<String>,
        touched_pc: &mut Vec<String>,
        applied_patch: &mut DesignerPatch,
        last_checkpoint_id: &mut Option<String>,
        final_blocks: &mut Vec<crate::room::MessageBlock>,
    ) -> AgentToolStepOutcome {
        let mut mutated_doc = false;
        let mut one_shot_finish: Option<(String, Vec<crate::dotproj::QuickReplyOption>)> = None;

        let step_result: Result<(Value, Option<Vec<u8>>), String> = if canonical_tool == "set_patch" {
            match serde_json::from_value::<DesignerPatch>(args.clone()) {
                Ok(patch) => {
                    let lbl = format!("Chat: {}", truncate_label(prompt, 36));
                    self.apply_designer_patch_with_label(
                        session_id,
                        &patch,
                        &lbl,
                        &chat_ctx.actor.id,
                    )
                    .map(|(rev, _, cp)| {
                        *applied_patch = patch;
                        mutated_doc = true;
                        if cp.is_some() {
                            *last_checkpoint_id = cp;
                        }
                        (json!({ "ok": true, "rev": rev }), None)
                    })
                }
                Err(e) => Err(format!("Invalid set_patch args: {e}")),
            }
        } else if canonical_tool == "project_write_pc" {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .or_else(|| brief.get("pcEntry").and_then(Value::as_str))
                .unwrap_or("scene.pc")
                .to_string();
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| "project_write_pc requires string `content`.".to_string());
            match content {
                Err(e) => Err(e),
                Ok(src) => match self.dry_run_verify_pc_text(session_id, &path, src) {
                    Err(e) => Err(e),
                    Ok(check) if check.get("ok").and_then(Value::as_bool) != Some(true) => {
                        Err(format!(
                            "Off-screen schema check failed for `{path}`: {}",
                            check.get("diagnostics").cloned().unwrap_or(Value::Null)
                        ))
                    }
                    Ok(_) => {
                        if !streamed_paths.is_empty() {
                            streamed_paths.clear();
                            self.clear_streaming_preview(
                                session_id,
                                &chat_ctx.actor.id,
                                live_stream_id,
                            );
                        }
                        let mut write_args = args.clone();
                        if let Some(obj) = write_args.as_object_mut() {
                            obj.insert("sessionId".to_string(), json!(session_id));
                            obj.insert("path".to_string(), json!(path.clone()));
                        }
                        match Box::pin(crate::mcp::dispatch_session_tool(
                            self,
                            chat_ctx,
                            "project_write_pc",
                            write_args,
                        ))
                        .await
                        {
                            Ok(reply) => {
                                mutated_doc = true;
                                if !touched_pc.iter().any(|x| x == &path) {
                                    touched_pc.push(path.clone());
                                }
                                let val = reply.first_json();
                                let mut png = reply.first_png_bytes();
                                let mut post_edit_captured = png.is_some();
                                let can_one_shot =
                                    !has_doodles && finish_reply_candidate.is_some();
                                if can_one_shot {
                                    if let Some(fr) = finish_reply_candidate.clone() {
                                        one_shot_finish =
                                            Some((fr, finish_quick_replies.to_vec()));
                                    }
                                } else if png.is_none()
                                    && self.live_bridge.has_live_client(session_id)
                                    && !turn_cancelled.load(Ordering::SeqCst)
                                {
                                    self.set_agent_activity_connection(
                                        session_id,
                                        &chat_ctx.actor.id,
                                        Some(&chat_ctx.connection_id),
                                        &chat_ctx.actor.name,
                                        ParticipantActivity {
                                            status: ActivityStatus::Observing,
                                            label: Some("Visually verifying live render…".to_string()),
                                            target_scope: target_scope.clone(),
                                        },
                                        Some(90_000),
                                    );
                                    // Allow the attached Studio tab to hot-reload & paint a few frames.
                                    let settle_cancelled = tokio::select! {
                                        _ = cancel_notify.notified() => true,
                                        _ = tokio::time::sleep(std::time::Duration::from_millis(850)) => false,
                                    };
                                    if !settle_cancelled && !turn_cancelled.load(Ordering::SeqCst) {
                                        let plan = crate::observe::CapturePlan::Single {
                                            at_secs: None,
                                            preview_patch: None,
                                            pc_overrides: BTreeMap::new(),
                                        };
                                        let cap_res = tokio::select! {
                                            _ = cancel_notify.notified() => None,
                                            r = self.capture_visual(session_id, &plan) => Some(r),
                                        };
                                        if let Some(Ok(cap)) = cap_res {
                                            if let Some(post_png) = cap.contact_sheet_png {
                                                png = Some(post_png);
                                                post_edit_captured = true;
                                            }
                                        }
                                    }
                                }
                                let mut compact = match val {
                                    Value::Object(mut m) => {
                                        m.remove("snapshot");
                                        m
                                    }
                                    _ => serde_json::Map::new(),
                                };
                                compact.insert("ok".to_string(), json!(true));
                                compact.insert("published".to_string(), json!(true));
                                compact.insert("postEditCapture".to_string(), json!(post_edit_captured));
                                compact.insert(
                                    "nextStep".to_string(),
                                    if post_edit_captured {
                                        json!("Published live AND captured a fresh post-edit screenshot (attached as Image 2 alongside Image 1 BEFORE). Visually inspect Image 2: if it matches the request & doodles well, return {\"done\":true,\"reply\":\"...\"} confirming what you visually see in the updated canvas; if anything clearly missed the mark, make ONE concise refinement pass.")
                                    } else {
                                        json!("Published live! Return {\"done\":true,\"reply\":\"...\"} now.")
                                    },
                                );
                                Ok((Value::Object(compact), png))
                            }
                            Err(e) => Err(e),
                        }
                    }
                },
            }
        } else if canonical_tool == "verify_pc_draft" {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .or_else(|| brief.get("pcEntry").and_then(Value::as_str))
                .unwrap_or("scene.pc");
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| "verify_pc_draft requires string `content`.".to_string());
            content.and_then(|src| {
                self.dry_run_verify_pc_text(session_id, path, src)
                    .map(|v| (v, None))
            })
        } else if canonical_tool == "report_progress" {
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Working…")
                .to_string();
            let detail = args.get("detail").and_then(Value::as_str).map(str::to_string);
            let step_index = args.get("stepIndex").and_then(Value::as_u64).unwrap_or(step_idx as u64) as usize;
            let total_steps = args.get("totalSteps").and_then(Value::as_u64).unwrap_or(MAX_AGENT_STEPS as u64) as usize;
            let fraction = args
                .get("fraction")
                .and_then(Value::as_f64)
                .unwrap_or_else(|| ((step_index + 1) as f64 / total_steps.max(1) as f64).clamp(0.0, 1.0));
            let target_id = brief
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("engine")
                .to_string();
            let style_label = args
                .get("styleLabel")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let cur_rev = self
                .try_read_session(session_id)
                .map(|s| s.rev)
                .unwrap_or(0);
            self.emit(
                session_id,
                "synthesis_progress",
                cur_rev,
                json!({
                    "runId": turn_id,
                    "targetId": target_id,
                    "styleId": "",
                    "styleLabel": style_label,
                    "stepIndex": step_index,
                    "totalSteps": total_steps,
                    "steps": [],
                    "label": label,
                    "detail": detail,
                    "fraction": fraction,
                }),
            );
            Ok((json!({ "ok": true }), None))
        } else if canonical_tool == "ask_prompt" {
            let question = args
                .get("question")
                .and_then(Value::as_str)
                .unwrap_or("Choose an option")
                .to_string();
            let subtitle = args.get("subtitle").and_then(Value::as_str).map(str::to_string);
            let allow_custom = args.get("allowCustom").and_then(Value::as_bool).unwrap_or(false);
            let options: Vec<crate::room::PromptOption> = args
                .get("options")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| serde_json::from_value::<crate::room::PromptOption>(v.clone()).ok())
                        .collect()
                })
                .unwrap_or_default();
            let prompt_id = format!("prompt-{}-{}", turn_id, final_blocks.len() + 1);
            final_blocks.push(crate::room::MessageBlock::Prompt {
                prompt_id: prompt_id.clone(),
                kind: crate::room::PromptKind::SingleSelect,
                question: question.clone(),
                subtitle,
                multi_select: false,
                options,
                slider: None,
                allow_custom,
                default_ids: Vec::new(),
                answer: None,
                superseded: false,
            });
            Ok((json!({ "ok": true, "promptId": prompt_id, "question": question }), None))
        } else if action == "patch_pc_text" {
            let raw_path = args
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    brief
                        .get("pcEntry")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "index.pc".to_string());
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Patch Paperclip file")
                .to_string();

            let mut hunks: Vec<(String, String)> = Vec::new();
            if let Some(arr) = args.get("patches").and_then(Value::as_array) {
                for item in arr {
                    let o = item
                        .get("oldText")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let n = item
                        .get("newText")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if !o.is_empty() {
                        hunks.push((o, n));
                    }
                }
            }
            if hunks.is_empty() {
                let old_text = args
                    .get("oldText")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let new_text = args
                    .get("newText")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !old_text.is_empty() {
                    hunks.push((old_text, new_text));
                }
            }

            if hunks.is_empty() {
                Err("patch_pc_text requires non-empty \"oldText\" or \"patches\" array".to_string())
            } else {
                let clean_rel = raw_path
                    .trim_start_matches('/')
                    .trim_start_matches("pc/")
                    .to_string();
                let candidates = [
                    format!("pc/{clean_rel}"),
                    raw_path.clone(),
                    clean_rel.clone(),
                ];
                let mut found_text: Option<String> = None;
                for cand in &candidates {
                    if let Ok(Some((_, bytes))) = self.read_workspace_doc(session_id, cand) {
                        if let Ok(text) = String::from_utf8(bytes) {
                            found_text = Some(text);
                            break;
                        }
                    }
                }
                match found_text {
                    None => Err(format!(
                        "Could not find Paperclip file \"{raw_path}\" in session workspace. Call dotwork_workspace_docs to list exact paths."
                    )),
                    Some(full_text) => {
                        let scope_component = args
                            .get("component")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .or_else(|| {
                                brief
                                    .pointer("/focus/selectedLayerMeta/ownerComponentName")
                                    .and_then(Value::as_str)
                                    .map(str::to_string)
                            });
                        let mut working = full_text;
                        let mut hunk_err: Option<String> = None;
                        for (idx, (old_text, new_text)) in hunks.iter().enumerate() {
                            let match_count = working.matches(old_text.as_str()).count();
                            if match_count == 0 {
                                hunk_err = Some(format!(
                                    "patch #{} oldText was not found verbatim in \"{raw_path}\". Call dotwork_pc_read_component or dotwork_workspace_read to copy exact indentation/lines.",
                                    idx + 1
                                ));
                                break;
                            }
                            if match_count > 1 {
                                // Smart disambiguation: if the user/agent is scoped to a
                                // specific component and `oldText` appears uniquely inside
                                // that component's source span, apply it cleanly there!
                                let mut scoped_applied = false;
                                if let Some(ref comp_name) = scope_component {
                                    if let Ok(slice) =
                                        self.pc_read_component(session_id, &clean_rel, comp_name)
                                    {
                                        if slice.source.matches(old_text.as_str()).count() == 1
                                            && working.matches(slice.source.as_str()).count() == 1
                                        {
                                            let patched_slice = slice.source.replacen(
                                                old_text.as_str(),
                                                new_text.as_str(),
                                                1,
                                            );
                                            working = working.replacen(
                                                slice.source.as_str(),
                                                &patched_slice,
                                                1,
                                            );
                                            scoped_applied = true;
                                        }
                                    }
                                }
                                if !scoped_applied {
                                    hunk_err = Some(format!(
                                        "patch #{} oldText matched {match_count} locations in \"{raw_path}\"; include a couple more surrounding lines so the match is unique.",
                                        idx + 1
                                    ));
                                    break;
                                }
                            } else {
                                working = working.replacen(old_text.as_str(), new_text.as_str(), 1);
                            }
                        }
                        if let Some(err_msg) = hunk_err {
                            Err(err_msg)
                        } else {
                            match self.dry_run_verify_pc_text(session_id, &clean_rel, &working) {
                                Err(e) => Err(e),
                                Ok(check)
                                    if check.get("ok").and_then(Value::as_bool) != Some(true) =>
                                {
                                    Err(format!(
                                        "Off-screen schema check failed for `{clean_rel}`: {}",
                                        check.get("diagnostics").cloned().unwrap_or(Value::Null)
                                    ))
                                }
                                Ok(_) => {
                                    if !streamed_paths.is_empty() {
                                        streamed_paths.clear();
                                        self.clear_streaming_preview(
                                            session_id,
                                            &chat_ctx.actor.id,
                                            live_stream_id,
                                        );
                                    }
                                    let write_args = json!({
                                        "sessionId": session_id,
                                        "path": clean_rel,
                                        "content": working,
                                        "label": label,
                                    });
                                    match Box::pin(crate::mcp::dispatch_session_tool(
                                        self,
                                        chat_ctx,
                                        "project_write_pc",
                                        write_args,
                                    ))
                                    .await
                                    {
                                        Ok(reply) => {
                                            let val = reply.first_json();
                                            let png = reply.first_png_bytes();
                                            mutated_doc = true;
                                            if !touched_pc.iter().any(|x| x == &clean_rel) {
                                                touched_pc.push(clean_rel);
                                            }
                                            if !has_doodles {
                                                if let Some(fr) = finish_reply_candidate.clone()
                                                {
                                                    one_shot_finish = Some((
                                                        fr,
                                                        finish_quick_replies.to_vec(),
                                                    ));
                                                }
                                            }
                                            let compact_val = if let Some(obj) = val.as_object() {
                                                let mut trimmed = obj.clone();
                                                trimmed.remove("snapshot");
                                                Value::Object(trimmed)
                                            } else {
                                                val
                                            };
                                            Ok((compact_val, png))
                                        }
                                        Err(e) => Err(e),
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            if let Some(obj) = args.as_object_mut() {
                obj.entry("sessionId".to_string())
                    .or_insert_with(|| json!(session_id));
                if (canonical_tool == "dotwork_pc_mutate" || canonical_tool == "dotwork_pc_stream")
                    && !obj.contains_key("path")
                {
                    let fallback_path = brief
                        .get("pcEntry")
                        .and_then(Value::as_str)
                        .unwrap_or("brushwork.pc");
                    obj.insert("path".to_string(), json!(fallback_path));
                }
            }
            match Box::pin(crate::mcp::dispatch_session_tool(
                self,
                chat_ctx,
                canonical_tool,
                args.clone(),
            ))
            .await
            {
                Ok(reply) => {
                    let val = reply.first_json();
                    let png = reply.first_png_bytes();
                    if matches!(
                        canonical_tool,
                        "dotwork_pc_mutate"
                            | "dotwork_pc_stream"
                            | "project_write_pc"
                            | "dotwork_paint_asset"
                            | "dotwork_provision_engine"
                            | "dotwork_craft_medium"
                    ) {
                        mutated_doc = true;
                        if let Some(p) = args.get("path").and_then(Value::as_str) {
                            if !touched_pc.iter().any(|x| x == p) {
                                touched_pc.push(p.to_string());
                            }
                        }
                    }
                    // Compact large snapshot payloads before feeding back to LLM history.
                    let compact_val = if let Some(obj) = val.as_object() {
                        let mut trimmed = obj.clone();
                        trimmed.remove("snapshot");
                        Value::Object(trimmed)
                    } else {
                        val
                    };
                    Ok((compact_val, png))
                }
                Err(e) => {
                    if canonical_tool == "dotwork_pc_mutate" && e.contains("Invalid dotwork_pc_mutate") {
                        Err(format!(
                            "{e}. Hint: use Expr tags \"str\"/\"raw\"/\"number\"/\"hexColor\"/\"bool\" and ops like {{\"op\":\"setElementStyleDecl\",\"elementId\":\"...\",\"property\":\"...\",\"value\":{{\"kind\":\"str\",\"value\":\"...\"}}}}, OR use \"patch_pc_text\" for multi-line / variant / blend time motion edits."
                        ))
                    } else {
                        Err(e)
                    }
                }
            }
        };

        AgentToolStepOutcome {
            step_result,
            mutated_doc,
            one_shot_finish,
        }
    }
}
