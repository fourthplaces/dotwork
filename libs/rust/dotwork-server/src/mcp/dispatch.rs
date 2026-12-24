use super::*;

/// Canonical, transport-agnostic tool dispatcher shared identically by `/mcp`, in-app Studio Chat
/// (`agent:chat#<turnId>`), and future remote rooms. Caller identity (`ctx.actor`) and capability
/// tier (`ctx.policy`) ALWAYS come from the transport/session boundary, never from tool arguments.
pub async fn dispatch_session_tool(
    store: &SessionStore,
    ctx: &CallContext,
    name: &str,
    args: Value,
) -> Result<ToolReply, String> {
    if !ctx.policy.allows_tool(name) {
        return Err(format!(
            "Tool \"{name}\" is not permitted under policy {:?} for actor \"{}\".",
            ctx.policy, ctx.actor.id
        ));
    }

    let str_arg = |k: &str| {
        if k == "sessionId" {
            if let Some(val) = args
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Ok(val.to_string());
            }
            let sessions = store.list_sessions();
            return match sessions.as_slice() {
                [only] => Ok(only.session_id.clone()),
                [] => Err(
                    "Missing required argument \"sessionId\" (no active sessions open on dotwork-server; call session_open first)."
                        .to_string(),
                ),
                many => {
                    let listed: Vec<String> = many
                        .iter()
                        .map(|s| format!("{} ({})", s.session_id, s.title))
                        .collect();
                    Err(format!(
                        "Missing required argument \"sessionId\" ({} active sessions: {}). Pass sessionId or call sessions_list.",
                        many.len(),
                        listed.join(", ")
                    ))
                }
            };
        }
        args.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("Missing required argument \"{k}\""))
    };

    let mcp_client_name = ctx.actor.name.clone();
    let mcp_agent_id = ctx.actor.id.clone();
    let conn_id = Some(ctx.connection_id.as_str());

    match name {
        "dotwork_capabilities" => {
            let val = serde_json::to_value(store.capabilities()).unwrap_or(Value::Null);
            Ok(ToolReply::json(&val))
        }
        "sessions_list" => Ok(ToolReply::json(&json!({ "sessions": store.list_sessions() }))),
        "session_open" => {
            let text = |key: &str| {
                args.get(key)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            let raw_path = text("path");
            let input = OpenSessionInput {
                title: text("title"),
                source_path: raw_path.as_ref().map(PathBuf::from),
                session_id: text("sessionId"),
                ..Default::default()
            };
            let (session_id, rev, snapshot) = run_blocking_store_op(|| store.open_session(input))?;
            let endpoint = store
                .session_endpoint_for(&session_id)
                .unwrap_or_else(|| format!("/api/dotwork/sessions/{session_id}"));
            let raw_studio_url = store
                .studio_url_for(&session_id)
                .unwrap_or_else(|| format!("/studio/?session={session_id}&layout=slim"));
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            Ok(ToolReply::json(&json!({
                "sessionId": session_id,
                "rev": rev,
                "title": snapshot.get("title").cloned().unwrap_or(Value::Null),
                "engine": snapshot.get("engine").and_then(Value::as_str),
                "sourcePath": raw_path,
                "endpoint": endpoint,
                "studioUrl": studio_url,
                "windowId": effective_window_id,
            })))
        }
        "session_brief" => {
            let sid = str_arg("sessionId")?;
            let focus = args.get("focus").and_then(Value::as_str);
            let include_image = args.get("includeImage").and_then(Value::as_bool).unwrap_or(true);
            let max_chars = args.get("maxChars").and_then(Value::as_u64).map(|n| n as usize);
            let (mut brief, cached_png) = store.brief_session(&sid, focus, max_chars)?;
            if let Some(obj) = brief.as_object_mut() {
                let raw_studio_url = store
                    .studio_url_for(&sid)
                    .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
                let studio_url = crate::channel::append_window_param(
                    &raw_studio_url,
                    ctx.window_id.as_deref(),
                );
                obj.insert("studioUrl".to_string(), json!(studio_url));
                obj.insert("windowId".to_string(), json!(ctx.window_id));
                obj.insert("deepLinkBase".to_string(), json!(format!("dotwork://session/{sid}")));
                obj.insert("pairedPrincipalId".to_string(), json!("p:local-owner"));
                if let Some(hist) = store.history_brief_summary(&sid) {
                    obj.insert("history".to_string(), hist);
                }
            }
            let mut png_out = cached_png;
            if include_image && brief.get("liveStudioAttached").and_then(Value::as_bool) == Some(true) {
                let plan = CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                };
                if let Ok(cap) = store
                    .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                    .await
                {
                    if let Some(png) = cap.contact_sheet_png {
                        png_out = Some(png);
                    }
                }
            }
            let mut reply = ToolReply::json(&brief);
            if include_image {
                if let Some(ref png) = png_out {
                    reply = reply.with_png(png);
                }
            }
            Ok(reply)
        }
        "session_select" => {
            let sid = str_arg("sessionId")?;
            let target_id = args
                .get("targetId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let status = match args.get("status").and_then(Value::as_str) {
                Some("idle") => ActivityStatus::Idle,
                Some("observing") => ActivityStatus::Observing,
                Some("thinking") => ActivityStatus::Thinking,
                Some("previewing") => ActivityStatus::Previewing,
                _ => ActivityStatus::Proposing,
            };
            let focus_user = args
                .get("focusUser")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let explicit_path = args
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let thread_id = args.get("threadId").and_then(Value::as_str);
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                explicit_path.clone(),
                target_id.clone(),
                label.clone().or_else(|| target_id.clone()),
                ParticipantActivity {
                    status,
                    label: label
                        .clone()
                        .or_else(|| target_id.as_ref().map(|t| format!("Selected {t}"))),
                    target_scope: target_id.clone(),
                },
                Some(300_000),
            );
            let requested_target_session_id = args
                .get("targetSessionId")
                .or_else(|| args.get("forSessionId"))
                .and_then(Value::as_str);
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let raw_studio_url = store
                .studio_url_for(&sid)
                .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            let mut pointer_id: Option<String> = None;
            let mut target_session_id: Option<String> = None;
            let mut live_target_windows: usize = 0;
            let mut downgraded_reason: Option<&'static str> = None;
            let mut effective_intent = if focus_user { "show" } else { "ambient" };
            let mut focus_url = studio_url.clone();
            let mut deep_link = format!("dotwork://session/{sid}");

            if let Some(ref tid) = target_id {
                let stop = crate::channel::AttentionStop {
                    target: crate::channel::TargetRef::Node {
                        file: explicit_path.clone(),
                        id: tid.clone(),
                        instance: None,
                    },
                    caption: label.clone(),
                    preview: None,
                    select: Some(focus_user),
                };
                let (fu, dl) = crate::channel::build_focus_urls(&studio_url, &sid, &stop);
                focus_url = fu;
                deep_link = dl;
                let mcp_key = conn_id.unwrap_or(&mcp_agent_id);
                if let Ok(ch_sid) = store.ensure_mcp_channel_session_with_window(
                    &sid,
                    mcp_key,
                    &mcp_client_name,
                    crate::channel::ChannelPolicy::Owner,
                    ctx.principal_kind,
                    ctx.on_behalf_of.as_deref(),
                    effective_window_id.as_deref(),
                ) {
                    let intent = if focus_user {
                        crate::channel::PointerIntent::Show
                    } else {
                        crate::channel::PointerIntent::Ambient
                    };
                    if let Ok(res) = store.set_channel_pointer(
                        &sid,
                        &ch_sid,
                        vec![stop],
                        intent,
                        requested_target_session_id,
                        thread_id,
                        None,
                    ) {
                        pointer_id = Some(res.pointer.id.clone());
                        target_session_id = res.pointer.target_session_id.clone();
                        live_target_windows = res.live_target_windows;
                        downgraded_reason = res.downgraded_reason;
                        effective_intent = match res.pointer.intent {
                            crate::channel::PointerIntent::Show => "show",
                            crate::channel::PointerIntent::Ambient => "ambient",
                        };
                    }
                }
            }
            let awareness = store.awareness(&sid).unwrap_or_default();
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "selectedTarget": target_id,
                "focusedUser": effective_intent == "show" && target_session_id.is_some(),
                "pointerId": pointer_id,
                "intent": effective_intent,
                "targetSessionId": target_session_id,
                "windowId": effective_window_id,
                "liveTargetWindows": live_target_windows,
                "downgradedReason": downgraded_reason,
                "focusUrl": focus_url,
                "deepLink": deep_link,
                "awareness": awareness,
            })))
        }
        "session_point" => {
            let sid = str_arg("sessionId")?;
            let stops: Vec<crate::channel::AttentionStop> = args
                .get("stops")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .ok_or_else(|| "Missing or invalid \"stops\" array.".to_string())?;
            let intent = match args.get("intent").and_then(Value::as_str) {
                Some("ambient") => crate::channel::PointerIntent::Ambient,
                _ => crate::channel::PointerIntent::Show,
            };
            let target_session_id = args
                .get("targetSessionId")
                .or_else(|| args.get("forSessionId"))
                .and_then(Value::as_str);
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let thread_id = args.get("threadId").and_then(Value::as_str);
            let ttl_ms = args.get("ttlMs").and_then(Value::as_u64);
            let mcp_key = conn_id.unwrap_or(&mcp_agent_id);
            let ch_sid = store.ensure_mcp_channel_session_with_window(
                &sid,
                mcp_key,
                &mcp_client_name,
                crate::channel::ChannelPolicy::Owner,
                ctx.principal_kind,
                ctx.on_behalf_of.as_deref(),
                effective_window_id.as_deref(),
            )?;
            let res = store.set_channel_pointer(
                &sid,
                &ch_sid,
                stops,
                intent,
                target_session_id,
                thread_id,
                ttl_ms,
            )?;
            let raw_studio_url = store
                .studio_url_for(&sid)
                .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            let (focus_url, deep_link) = res
                .pointer
                .stops
                .first()
                .map(|st| crate::channel::build_focus_urls(&studio_url, &sid, st))
                .unwrap_or_else(|| (studio_url.clone(), format!("dotwork://session/{sid}")));
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "pointerId": res.pointer.id,
                "intent": res.pointer.intent,
                "targetPrincipalId": res.pointer.target_principal_id,
                "targetSessionId": res.pointer.target_session_id,
                "windowId": effective_window_id,
                "liveTargetWindows": res.live_target_windows,
                "downgradedReason": res.downgraded_reason,
                "focusUrl": focus_url,
                "deepLink": deep_link,
                "stops": res.pointer.stops,
            })))
        }
        "session_observe" => {
            let sid = str_arg("sessionId")?;
            let include_image = args.get("includeImage").and_then(Value::as_bool).unwrap_or(true);
            let effective_window_id = args
                .get("windowId")
                .and_then(Value::as_str)
                .and_then(crate::channel::sanitize_window_id)
                .or_else(|| ctx.window_id.clone());
            let mut obs = store.observe_for_window(&sid, effective_window_id.as_deref())?;
            let target_scope = obs
                .focus
                .selected_layer_name
                .clone()
                .or_else(|| obs.focus.active_state_label.clone());
            store.set_agent_activity_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some("Observing canvas & selection".to_string()),
                    target_scope,
                },
                Some(300_000),
            );
            let mut image_source = if obs.preview_png.is_some() { "cached-preview" } else { "none" };
            if include_image && obs.live_studio_attached {
                let plan = CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                };
                if let Ok(cap) = store
                    .capture_visual_for_window(&sid, effective_window_id.as_deref(), &plan)
                    .await
                {
                    if let Some(png) = cap.contact_sheet_png {
                        obs.preview_png = Some(png);
                        image_source = "live-studio";
                    }
                }
            }
            let awareness = store.awareness(&sid).unwrap_or(obs.awareness);
            let doodle_strokes: Vec<Value> = store
                .list_channel_doodle_strokes(&sid, None)
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.to_ai_json())
                .collect();
            let raw_studio_url = store
                .studio_url_for(&sid)
                .unwrap_or_else(|| format!("/studio/?session={sid}&layout=slim"));
            let studio_url = crate::channel::append_window_param(
                &raw_studio_url,
                effective_window_id.as_deref(),
            );
            let payload = json!({
                "sessionId": sid,
                "studioUrl": studio_url,
                "windowId": effective_window_id,
                "deepLinkBase": format!("dotwork://session/{sid}"),
                "pairedPrincipalId": "p:local-owner",
                "liveStudioAttached": obs.live_studio_attached,
                "imageSource": image_source,
                "focus": obs.focus,
                "awareness": awareness,
                "doodleStrokes": doodle_strokes,
                "staging": obs.staging,
                "activeDesign": obs.snapshot.get("activeDesign").cloned().unwrap_or(Value::Null),
                "rev": obs.snapshot.get("rev").cloned().unwrap_or(Value::Null),
                "canUndo": obs.snapshot.get("canUndo").cloned().unwrap_or(Value::Bool(false)),
                "canRedo": obs.snapshot.get("canRedo").cloned().unwrap_or(Value::Bool(false)),
            });
            let mut reply = ToolReply::json(&payload);
            if include_image {
                if let Some(ref png) = obs.preview_png {
                    reply = reply.with_png(png);
                }
            }
            Ok(reply)
        }
        "session_watch_motion" => {
            let sid = str_arg("sessionId")?;
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some("Watching motion filmstrip".to_string()),
                    target_scope: args
                        .get("toState")
                        .or_else(|| args.get("cue"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                },
                Some(120_000),
            );
            let times: Vec<f32> = args
                .get("times")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                .filter(|v: &Vec<f32>| !v.is_empty())
                .unwrap_or_else(|| vec![0.0, 0.5, 1.0, 1.5]);
            let cue = args.get("cue").and_then(Value::as_str).map(str::to_string);
            let from_state = args.get("fromState").and_then(Value::as_str).map(str::to_string);
            let to_state = args.get("toState").and_then(Value::as_str).map(str::to_string);
            let preview_patch = args
                .get("previewPatch")
                .cloned()
                .and_then(|v| serde_json::from_value::<DesignerPatch>(v).ok());

            let plan = CapturePlan::Filmstrip {
                times: times.clone(),
                cue: cue.clone(),
                from_state: from_state.clone(),
                to_state: to_state.clone(),
                loop_period_secs: None,
                preview_patch,
                pc_overrides: std::collections::BTreeMap::new(),
            };
            let cap = store
                .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                .await?;
            let meta = json!({
                "sessionId": sid,
                "source": cap.source,
                "times": times,
                "cue": cue,
                "fromState": from_state,
                "toState": to_state,
                "metrics": cap.metrics,
            });
            let mut reply = ToolReply::json(&meta);
            if let Some(ref png) = cap.contact_sheet_png {
                reply = reply.with_png(png);
            }
            Ok(reply)
        }
        "session_sweep_driver" => {
            let sid = str_arg("sessionId")?;
            let driver = str_arg("driver")?;
            let samples: Vec<f32> = args
                .get("samples")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                .filter(|v: &Vec<f32>| !v.is_empty())
                .unwrap_or_else(|| vec![0.0, 0.25, 0.5, 0.75, 1.0]);
            let preview_patch = args
                .get("previewPatch")
                .cloned()
                .and_then(|v| serde_json::from_value::<DesignerPatch>(v).ok());

            let plan = CapturePlan::DriverSweep {
                driver: driver.clone(),
                samples: samples.clone(),
                preview_patch,
            };
            let cap = store
                .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                .await?;
            let meta = json!({
                "sessionId": sid,
                "driver": driver,
                "samples": samples,
                "source": cap.source,
                "metrics": cap.metrics,
            });
            let mut reply = ToolReply::json(&meta);
            if let Some(ref png) = cap.contact_sheet_png {
                reply = reply.with_png(png);
            }
            Ok(reply)
        }
        "session_simulate_input" => {
            let sid = str_arg("sessionId")?;
            let steps_val = args
                .get("steps")
                .cloned()
                .ok_or_else(|| "Missing \"steps\" array.".to_string())?;
            let steps: Vec<crate::observe::SimulatedInputStep> = serde_json::from_value(steps_val)
                .map_err(|e| format!("Invalid simulated input steps: {e}"))?;
            let capture_after_each = args
                .get("captureAfterEach")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let preview_patch = args
                .get("previewPatch")
                .cloned()
                .and_then(|v| serde_json::from_value::<DesignerPatch>(v).ok());
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some(format!("Simulating {} interactive steps", steps.len())),
                    target_scope: None,
                },
                Some(120_000),
            );
            let plan = CapturePlan::SimulateInput {
                steps: steps.clone(),
                capture_after_each,
                preview_patch,
            };
            let cap = store
                .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                .await?;
            let meta = json!({
                "sessionId": sid,
                "source": cap.source,
                "stepCount": steps.len(),
                "frameCount": cap.frames.len(),
                "metrics": cap.metrics,
            });
            let mut reply = ToolReply::json(&meta);
            if let Some(ref png) = cap.contact_sheet_png {
                reply = reply.with_png(png);
            }
            Ok(reply)
        }
        "session_propose_variations" => {
            let sid = str_arg("sessionId")?;
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some("Staging variations for review".to_string()),
                    target_scope: None,
                },
                Some(45_000),
            );
            let variations = args
                .get("variations")
                .cloned()
                .ok_or_else(|| "Missing required argument \"variations\"".to_string())?;
            let render_previews = args
                .get("renderPreviews")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.propose",
                &json!({ "variations": variations }),
                "mcp",
                None,
            )?;

            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "staging": snap.get("staging").cloned().unwrap_or(Value::Null),
                "message": "Variations staged non-destructively. Ask the user which one to preview or apply."
            }));

            if render_previews && store.live_bridge().has_live_client(&sid) {
                let obs = store.observe(&sid)?;
                let mut frames = Vec::new();
                for p in obs.staging.public_only_projection().proposals {
                    let plan = CapturePlan::Single {
                        at_secs: None,
                        preview_patch: Some(p.patch.clone()),
                        pc_overrides: std::collections::BTreeMap::new(),
                    };
                    if let Ok(cap) = store
                        .capture_visual_for_window(&sid, ctx.window_id.as_deref(), &plan)
                        .await
                    {
                        if let Some(png) = cap.contact_sheet_png {
                            frames.push(crate::filmstrip::CapturedFrame {
                                label: p.label.clone(),
                                png_bytes: png,
                            });
                        }
                    }
                }
                if !frames.is_empty() {
                    if let Ok((sheet, _)) = crate::filmstrip::stitch_contact_sheet(&frames, 360) {
                        reply = reply.with_png(&sheet);
                    }
                }
            }
            Ok(reply)
        }
        "session_preview_variation" => {
            let sid = str_arg("sessionId")?;
            let vid = args.get("variationId").cloned().unwrap_or(Value::Null);
            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.preview",
                &json!({ "variationId": vid }),
                "mcp",
                None,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "staging": snap.get("staging").cloned().unwrap_or(Value::Null),
            })))
        }
        "session_apply_variation" => {
            let sid = str_arg("sessionId")?;
            let vid = str_arg("variationId")?;
            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.apply",
                &json!({ "variationId": vid }),
                "mcp",
                None,
            )?;
            Ok(ToolReply::json(&snap))
        }
        "session_discard_variations" => {
            let sid = str_arg("sessionId")?;
            let (_, snap) = store.dispatch_command(
                &sid,
                "variations.discard",
                &json!({}),
                "mcp",
                None,
            )?;
            Ok(ToolReply::json(&snap))
        }
        "session_snapshot" => {
            let sid = str_arg("sessionId")?;
            let (_, snap) = store.snapshot(&sid)?;
            Ok(ToolReply::json(&snap))
        }
        "session_pc_outline" | "dotwork_pc_outline" => {
            let sid = str_arg("sessionId")?;
            let entry = args.get("entry").and_then(Value::as_str);
            let mut opts = paperclip::OutlineOptions {
                focus: args.get("focus").and_then(Value::as_str).map(str::to_string),
                ..Default::default()
            };
            if let Some(d) = args.get("maxDepth").and_then(Value::as_u64) {
                opts.max_depth = d as usize;
            }
            if let Some(s) = args.get("includeStyles").and_then(Value::as_bool) {
                opts.include_styles = s;
            }
            if let Some(a) = args.get("includeArgs").and_then(Value::as_bool) {
                opts.include_args = a;
            }
            let outline = store.pc_outline(&sid, entry, &opts)?;
            Ok(ToolReply::json(&json!(outline)))
        }
        "session_pc_interface" => {
            let sid = str_arg("sessionId")?;
            let entry = args.get("entry").and_then(Value::as_str);
            let iface = store.pc_interface(&sid, entry)?;
            Ok(ToolReply::json(&json!(iface)))
        }
        "session_pc_eval" => {
            let sid = str_arg("sessionId")?;
            let target = str_arg("target")?;
            let entry = args.get("entry").and_then(Value::as_str);
            let active_variants: Vec<String> = args
                .get("activeVariants")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let instance_args = args
                .get("instanceArgs")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let evaluated = store.pc_eval_node(&sid, entry, &target, &active_variants, &instance_args)?;
            Ok(ToolReply::json(&json!(evaluated)))
        }
        "session_mutate" => {
            let sid = str_arg("sessionId")?;
            let raw_ops = args
                .get("ops")
                .ok_or_else(|| "Missing required argument \"ops\"".to_string())?;
            let ops: Vec<crate::reconciler::StateOp> = serde_json::from_value(raw_ops.clone())
                .map_err(|e| format!("Invalid ops: {e}"))?;
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Edit");
            let base_rev = match args.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => return Err("Invalid `baseRev`: must be a positive integer.".to_string()),
                },
            };
            let tx_group_id = args
                .get("txGroupId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let thread_id = args
                .get("threadId")
                .and_then(Value::as_str)
                .map(str::to_string);
            let channel_policy = match ctx.policy {
                crate::room::ToolPolicy::Owner => crate::channel::ChannelPolicy::Owner,
                crate::room::ToolPolicy::Editor | crate::room::ToolPolicy::ScopedAgent => {
                    crate::channel::ChannelPolicy::Editor
                }
                crate::room::ToolPolicy::Commenter => crate::channel::ChannelPolicy::Commenter,
                crate::room::ToolPolicy::Viewer => crate::channel::ChannelPolicy::Viewer,
            };
            let _ = store.ensure_mcp_channel_session_with_window(
                &sid,
                &ctx.connection_id,
                &ctx.actor.name,
                channel_policy,
                ctx.principal_kind,
                ctx.on_behalf_of.as_deref(),
                ctx.window_id.as_deref(),
            );
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if tx_group_id.is_some() || thread_id.is_some() {
                let ch_sess = store.ensure_mcp_channel_session_with_window(
                    &sid,
                    &ctx.connection_id,
                    &ctx.actor.name,
                    channel_policy,
                    ctx.principal_kind,
                    ctx.on_behalf_of.as_deref(),
                    ctx.window_id.as_deref(),
                )?;
                let out = store.reconcile_channel_batch(
                    &sid,
                    &ch_sess,
                    label,
                    base_rev,
                    ops,
                    tx_group_id,
                    thread_id,
                )?;
                let mut payload = json!({ "result": out });
                if include_snapshot {
                    if let Ok((_, snap)) = store.snapshot(&sid) {
                        payload["snapshot"] = snap;
                    }
                }
                return Ok(ToolReply::json(&payload));
            }
            let actor = ctx.actor.clone();
            let policy = args
                .get("policy")
                .and_then(|v| serde_json::from_value::<crate::reconciler::ConflictPolicy>(v.clone()).ok())
                .unwrap_or(crate::reconciler::ConflictPolicy::DeferOnLease);
            let outcome = store.reconcile_batch(&sid, actor, label, base_rev, ops, policy)?;
            let mut payload = json!({
                "rev": outcome.rev,
                "result": outcome.status,
            });
            if include_snapshot {
                payload["snapshot"] = outcome.snapshot;
            }
            Ok(ToolReply::json(&payload))
        }
        "session_revert_tx" => {
            let sid = str_arg("sessionId")?;
            let tx_id = str_arg("txId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let outcome = store.revert_tx(&sid, &tx_id, ctx.actor.clone())?;
            let mut payload = json!({
                "rev": outcome.rev,
                "result": outcome.status,
            });
            if include_snapshot {
                payload["snapshot"] = outcome.snapshot;
            }
            Ok(ToolReply::json(&payload))
        }
        "session_set_params" => {
            let sid = str_arg("sessionId")?;
            let values = args.get("values").cloned().unwrap_or_else(|| json!({}));
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) =
                store.dispatch_command(&sid, "params.set", &json!({ "values": values }), &ctx.actor.id, None)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_set_roles" => {
            let sid = str_arg("sessionId")?;
            let roles = args.get("roles").cloned().unwrap_or_else(|| json!({}));
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) =
                store.dispatch_command(&sid, "roles.set", &json!({ "roles": roles }), &ctx.actor.id, None)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_select_trigger" => {
            let sid = str_arg("sessionId")?;
            let trigger = str_arg("trigger")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) = store.dispatch_command(
                &sid,
                "trigger.select",
                &json!({ "trigger": trigger }),
                &ctx.actor.id,
                None,
            )?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev, "trigger": trigger })))
            }
        }
        "session_fire_cue" => {
            let sid = str_arg("sessionId")?;
            let cue_id = str_arg("cueId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (rev, snap) = store.dispatch_command(
                &sid,
                "cue.fire",
                &json!({ "id": cue_id }),
                &ctx.actor.id,
                None,
            )?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev, "cueId": cue_id })))
            }
        }
        "session_undo" => {
            let sid = str_arg("sessionId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let expected_rev = match args.get("expectedRev") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_u64()
                        .filter(|&n| n > 0)
                        .ok_or_else(|| "`expectedRev` must be a positive integer (>= 1).".to_string())?,
                ),
            };
            let (rev, snap) =
                store.dispatch_command(&sid, "undo", &json!({}), &ctx.actor.id, expected_rev)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_redo" => {
            let sid = str_arg("sessionId")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let expected_rev = match args.get("expectedRev") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_u64()
                        .filter(|&n| n > 0)
                        .ok_or_else(|| "`expectedRev` must be a positive integer (>= 1).".to_string())?,
                ),
            };
            let (rev, snap) =
                store.dispatch_command(&sid, "redo", &json!({}), &ctx.actor.id, expected_rev)?;
            if include_snapshot {
                Ok(ToolReply::json(&snap))
            } else {
                Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "rev": rev })))
            }
        }
        "session_designer_turn" => {
            let sid = str_arg("sessionId")?;
            let prompt = str_arg("prompt")?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (out, snap) = store.designer_turn(&sid, prompt, Vec::new()).await?;
            let mut payload = json!({
                "provider": out.provider,
                "model": out.model,
                "reply": out.reply,
                "patch": out.patch,
            });
            if include_snapshot {
                payload["snapshot"] = snap;
            }
            Ok(ToolReply::json(&payload))
        }
        "session_export" => {
            let sid = str_arg("sessionId")?;
            let fmt_str = str_arg("format")?;
            let inline_base64 = args
                .get("inlineBase64")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let format: crate::media_export::ExportFormat =
                serde_json::from_value(Value::String(fmt_str))
                    .map_err(|e| format!("Invalid export format: {e}"))?;
            let loop_mode = match args.get("loopMode").and_then(Value::as_str).unwrap_or("none") {
                "native" => crate::media_export::LoopMode::Native,
                "crossfade" => crate::media_export::LoopMode::Crossfade { overlap_ratio: 0.2 },
                "ping-pong" => crate::media_export::LoopMode::PingPong,
                _ => crate::media_export::LoopMode::None,
            };
            let req = crate::media_export::ExportRequest {
                format,
                design_id: args.get("designId").and_then(Value::as_str).map(str::to_string),
                timeline: crate::media_export::TimelineSpec {
                    duration_secs: args.get("durationSecs").and_then(Value::as_f64).unwrap_or(3.0) as f32,
                    fps: args.get("fps").and_then(Value::as_u64).unwrap_or(24) as u32,
                    warmup_secs: 0.5,
                    loop_mode,
                    cue: args.get("cue").and_then(Value::as_str).map(str::to_string),
                    from_state: args.get("fromState").and_then(Value::as_str).map(str::to_string),
                    to_state: args.get("toState").and_then(Value::as_str).map(str::to_string),
                },
                max_width: args.get("maxWidth").and_then(Value::as_u64).map(|v| v as u32),
                include_controls: args.get("includeControls").and_then(Value::as_bool).unwrap_or(true),
                glyph_threshold: args.get("glyphThreshold").and_then(Value::as_f64).map(|v| v as f32),
            };
            let art = store.export_media(&sid, req).await?;
            let export_dir = std::env::temp_dir().join("dotwork-exports").join(&sid);
            let _ = std::fs::create_dir_all(&export_dir);
            let safe_name: String = art
                .filename
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
                .collect();
            let export_path = export_dir.join(if safe_name.is_empty() { "export.bin" } else { &safe_name });
            let _ = std::fs::write(&export_path, &art.bytes);
            let mut meta = json!({
                "ok": true,
                "filename": art.filename,
                "exportPath": export_path.display().to_string(),
                "mimeType": art.mime_type,
                "format": art.format,
                "bytes": art.bytes.len(),
                "frameCount": art.frame_count,
                "width": art.width,
                "height": art.height,
                "loopMode": art.loop_mode,
            });
            if inline_base64 {
                meta["dataBase64"] = json!(B64.encode(&art.bytes));
            }
            let mut reply = ToolReply::json(&meta);
            if matches!(
                art.format,
                crate::media_export::ExportFormat::Png | crate::media_export::ExportFormat::SpriteSheet
            ) {
                reply = reply.with_png(&art.bytes);
            }
            Ok(reply)
        }
        "session_paint_asset" => {
            let sid = str_arg("sessionId")?;
            let req: crate::sessions::PaintAssetRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Invalid session_paint_asset args: {e}"))?;
            store.set_agent_activity(
                &sid,
                &mcp_agent_id,
                &mcp_client_name,
                ParticipantActivity {
                    status: ActivityStatus::Thinking,
                    label: Some(format!("Painting \"{}\"", req.name)),
                    target_scope: req.insert_into_scene.clone(),
                },
                Some(45_000),
            );
            let res = store.paint_asset(&sid, req).await?;
            let mut reply = ToolReply::json(&json!(res));
            reply = reply.with_png(&res.png_bytes);
            Ok(reply)
        }
        "session_vision" => {
            let sid = str_arg("sessionId")?;
            let raw_b64 = str_arg("imageBase64")?;
            let clean = raw_b64.split(',').next_back().unwrap_or(&raw_b64);
            let bytes = B64.decode(clean).map_err(|e| format!("invalid base64 image: {e}"))?;
            let op = VisionOp::parse(args.get("op").and_then(Value::as_str).unwrap_or("cutout"));
            let slot = args.get("slotId").and_then(Value::as_str);
            let res = store.run_vision(&sid, op, &bytes, slot).await?;
            Ok(ToolReply::json(&json!({
                "provider": res.provider,
                "hasMask": res.mask_png.is_some(),
                "hasCutout": res.cutout_png.is_some(),
                "layerCount": res.layers.len(),
            })))
        }
        "project_create_from_attachments" => {
            let paths: Vec<PathBuf> = args
                .get("paths")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(PathBuf::from)
                        .collect()
                })
                .unwrap_or_default();
            if paths.is_empty() {
                return Err("Missing non-empty \"paths\" array.".to_string());
            }
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    paths
                        .first()
                        .and_then(|p| p.file_stem().and_then(|s| s.to_str()))
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "Untitled Project".to_string());
            let default_role = args
                .get("role")
                .and_then(|r| serde_json::from_value::<SourceRole>(r.clone()).ok());
            let style_id = args
                .get("styleId")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);
            let include_images = args
                .get("includeImages")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            let inputs: Vec<AttachmentInput> = paths
                .into_iter()
                .map(|p| {
                    let filename = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("attachment.bin")
                        .to_string();
                    AttachmentInput {
                        filename,
                        bytes: None,
                        disk_path: Some(p),
                        media_type: None,
                        role: default_role,
                        note: None,
                    }
                })
                .collect();

            let (sid, _, _) = run_blocking_store_op(|| {
                store.open_session(OpenSessionInput {
                    title: Some(title),
                    ..Default::default()
                })
            })?;
            let (added, suggestions, mut snap) =
                store.ingest_attachments(&sid, inputs, &mcp_agent_id)?;
            let listing = store.list_sources(&sid)?;
            let mut derived_pngs = Vec::new();
            for item in &added {
                if let Some(d) = item
                    .derived
                    .iter()
                    .find(|d| d.kind == "contact-sheet" || d.kind == "thumbnail")
                {
                    if let Some(bytes) = listing.files.get(&d.path) {
                        derived_pngs.push(bytes.clone());
                    }
                }
            }
            let mut synth_summary = None;
            if let Some(ref style) = style_id {
                let (synth, new_snap) = store
                    .synthesize_style_with_options(&sid, style, &mcp_agent_id, None)
                    .await?;
                synth_summary = Some(synth.summary);
                snap = new_snap;
            }

            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "sources": added,
                "styleSuggestions": suggestions,
                "synthesized": synth_summary,
                "nextStep": if synth_summary.is_some() {
                    "Project synthesized and ready in Studio."
                } else {
                    "Ask the user which option from styleSuggestions they prefer, then call project_apply_style."
                },
                "snapshot": snap,
            }));
            if include_images {
                for png in derived_pngs.iter().take(4) {
                    reply = reply.with_png(png);
                }
            }
            Ok(reply)
        }
        "project_add_attachment" => {
            let sid = str_arg("sessionId")?;
            let disk_path = args
                .get("path")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            let bytes = if let Some(b64) = args.get("dataBase64").and_then(Value::as_str) {
                let clean = b64.split(',').next_back().unwrap_or(b64);
                Some(B64.decode(clean).map_err(|e| format!("Invalid dataBase64: {e}"))?)
            } else {
                None
            };
            let filename = args
                .get("filename")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    disk_path
                        .as_ref()
                        .and_then(|p| p.file_name().and_then(|n| n.to_str()))
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "attachment.bin".to_string());
            let role = args
                .get("role")
                .and_then(|r| serde_json::from_value::<SourceRole>(r.clone()).ok());
            let note = args.get("note").and_then(Value::as_str).map(str::to_string);
            let input = AttachmentInput {
                filename,
                bytes,
                disk_path,
                media_type: None,
                role,
                note,
            };
            let (added, suggestions, snap) =
                store.ingest_attachments(&sid, vec![input], &mcp_agent_id)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "added": added,
                "styleSuggestions": suggestions,
                "snapshot": snap,
            })))
        }
        "project_list_sources" => {
            let sid = str_arg("sessionId")?;
            let include_images = args
                .get("includeImages")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let listing = store.list_sources(&sid)?;
            let (pc_entries, _) = store.list_pc_files(&sid)?;
            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "sources": listing.sources,
                "styleSuggestions": listing.suggestions,
                "pcEntries": pc_entries,
            }));
            if include_images {
                let mut count = 0usize;
                for item in &listing.sources {
                    if count >= 4 {
                        break;
                    }
                    if let Some(d) = item
                        .derived
                        .iter()
                        .find(|d| d.kind == "contact-sheet" || d.kind == "thumbnail")
                    {
                        if let Some(bytes) = listing.files.get(&d.path) {
                            reply = reply.with_png(bytes);
                            count += 1;
                        }
                    }
                }
            }
            Ok(reply)
        }
        "dotwork_target_schemas" => {
            let sid_opt = args
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let allowed = store.allowed_roots();
            let mut reg = if let Some(sid) = sid_opt {
                if let Some(root) = store.session_workspace_root(sid) {
                    dotwork_paperclip::dotwork_schema_registry_for_dir_bounded(&root, &allowed)
                } else {
                    dotwork_paperclip::dotwork_schema_registry()
                }
            } else {
                let mut r = dotwork_paperclip::dotwork_schema_registry();
                for root in &allowed {
                    let engines_dir = root.join("engines");
                    if let Ok(entries) = std::fs::read_dir(&engines_dir) {
                        for entry in entries.flatten() {
                            let sp = entry.path().join("schema.json");
                            if let Ok(raw) = std::fs::read_to_string(&sp) {
                                let _ = r.register_json(&raw);
                            }
                        }
                    }
                }
                r
            };
            if let Some(sid) = sid_opt {
                for raw in store.session_engine_schema_jsons(sid) {
                    let _ = reg.register_json(&raw);
                }
            }
            Ok(ToolReply::json(&json!({
                "ok": true,
                "schemas": reg.list(),
            })))
        }
        "project_write_pc" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let content = str_arg("content")?;
            let active_target = extract_last_component_name(&content).unwrap_or_else(|| path.clone());
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(path.clone()),
                Some(active_target.clone()),
                Some(active_target.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(format!("Editing {path}")),
                    target_scope: Some(active_target),
                },
                Some(300_000),
            );
            let parsed_arg_base_rev = match args.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => return Err("Invalid `baseRev`: must be a positive integer.".to_string()),
                },
            };
            let base_rev = ctx.expected_rev.or(parsed_arg_base_rev);
            let policy = if base_rev.is_some() {
                crate::reconciler::ConflictPolicy::RejectOnConflict
            } else {
                crate::reconciler::ConflictPolicy::LastWriteWins
            };
            let outcome = store.write_pc_file_reconciled(
                &sid,
                &path,
                &content,
                ctx.actor.clone(),
                base_rev,
                policy,
            )?;
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut resp = json!({
                "ok": true,
                "sessionId": sid,
                "path": path,
                "hotReloaded": outcome.hot_reloaded,
                "diagnostics": outcome.diagnostics,
                "refactorSuggestions": outcome.refactor_suggestions,
            });
            if include_snapshot {
                resp["snapshot"] = outcome.snapshot;
            }
            Ok(ToolReply::json(&resp))
        }
        "project_conversation_read" => {
            let sid = str_arg("sessionId")?;
            let thread = args.get("thread").and_then(Value::as_str).unwrap_or("main");
            let messages = store.read_conversation(&sid, thread)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "thread": thread,
                "messages": messages,
            })))
        }
        "room_thread_list" => {
            let sid = str_arg("sessionId")?;
            let status = match args.get("status").and_then(Value::as_str) {
                Some("open") => Some(ThreadStatus::Open),
                Some("resolved") => Some(ThreadStatus::Resolved),
                _ => None,
            };
            let threads = store.list_room_threads(&sid, status)?;
            let doodle_strokes: Vec<Value> = store
                .list_channel_doodle_strokes(&sid, None)
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.to_ai_json())
                .collect();
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "surfaceFeatures": crate::channel::SurfaceFeatures::dotwork_studio(),
                "threads": threads,
                "doodleStrokes": doodle_strokes,
            })))
        }
        "session_pipelines" => {
            let sid = str_arg("sessionId")?;
            let described = store.describe_session_pipelines(&sid)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "pipelines": described.get("pipelines").cloned().unwrap_or_else(|| json!([])),
                "activeTarget": described.get("activeTarget").cloned().unwrap_or(Value::Null),
                "doodleStrokeCount": described.get("doodleStrokeCount").cloned().unwrap_or(json!(0)),
                "hostCapabilities": described.get("hostCapabilities").cloned().unwrap_or_else(|| json!({})),
            })))
        }
        "session_promote_blob" => {
            let sid = str_arg("sessionId")?;
            let sha256 = str_arg("sha256")?;
            let filename = args.get("filename").and_then(Value::as_str);
            let (sources, suggestions, _) =
                store.promote_blob_to_source(&sid, &sha256, filename, &ctx.actor.name)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "sources": sources,
                "suggestions": suggestions,
            })))
        }
        "exploration_describe" => {
            let sid = str_arg("sessionId")?;
            let profiles: Vec<String> = args
                .get("outputProfiles")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let described = store.exploration_describe(&sid, profiles)?;
            Ok(ToolReply::json(&described))
        }
        "exploration_start" => {
            let sid = str_arg("sessionId")?;
            let req: crate::exploration::StartExplorationRequest =
                serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid exploration_start arguments: {e}"))?;
            let ack = store.exploration_start(&sid, &ctx.actor.id, req)?;
            Ok(ToolReply::json(&serde_json::to_value(&ack).unwrap_or_default()))
        }
        "exploration_get" => {
            let sid = str_arg("sessionId")?;
            let exp_id = str_arg("explorationId")?;
            let after_seq = args.get("afterSequence").and_then(Value::as_u64);
            let snap = store.exploration_get(&sid, &ctx.actor.id, &exp_id, after_seq)?;
            Ok(ToolReply::json(&serde_json::to_value(&snap).unwrap_or_default()))
        }
        "exploration_retry" => {
            let sid = str_arg("sessionId")?;
            let exp_id = str_arg("explorationId")?;
            let run_id = str_arg("runId")?;
            let slot = args
                .get("slot")
                .and_then(Value::as_u64)
                .ok_or_else(|| "Missing `slot`".to_string())? as usize;
            let ack = store.exploration_retry(&sid, &ctx.actor.id, &exp_id, &run_id, slot)?;
            Ok(ToolReply::json(&serde_json::to_value(&ack).unwrap_or_default()))
        }
        "exploration_cancel" => {
            let sid = str_arg("sessionId")?;
            let exp_id = str_arg("explorationId")?;
            let run_id = args.get("runId").and_then(Value::as_str);
            let slot = args.get("slot").and_then(Value::as_u64).map(|v| v as usize);
            let cancelled =
                store.exploration_cancel(&sid, &ctx.actor.id, &exp_id, run_id, slot)?;
            Ok(ToolReply::json(&json!({ "ok": true, "cancelled": cancelled })))
        }
        "exploration_promote" => {
            let sid = str_arg("sessionId")?;
            let req: crate::exploration::PromoteCandidateRequest =
                serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid exploration_promote arguments: {e}"))?;
            let receipt =
                store.exploration_promote(&sid, &ctx.actor.id, &ctx.actor.name, req)?;
            Ok(ToolReply::json(&serde_json::to_value(&receipt).unwrap_or_default()))
        }
        "room_thread_create" => {
            let sid = str_arg("sessionId")?;
            let thread_id = args.get("threadId").and_then(Value::as_str).map(str::to_string);
            let anchor = args
                .get("anchor")
                .filter(|v| !v.is_null())
                .and_then(|v| serde_json::from_value::<ThreadAnchor>(v.clone()).ok());
            let text = args.get("text").and_then(Value::as_str).map(str::to_string);
            let message_id = args.get("messageId").and_then(Value::as_str).map(str::to_string);
            let (thread, message) = store.create_room_thread(
                &sid,
                thread_id,
                anchor,
                ctx.actor.clone(),
                text,
                message_id,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "thread": thread,
                "message": message,
            })))
        }
        "room_message_post" => {
            let sid = str_arg("sessionId")?;
            let thread_id = str_arg("threadId")?;
            let text = str_arg("text")?;
            let message_id = args.get("messageId").and_then(Value::as_str).map(str::to_string);
            let tx_id = args.get("txId").and_then(Value::as_str).map(str::to_string);
            let reply_to = args.get("replyTo").and_then(Value::as_str).map(str::to_string);
            let to: Vec<String> = args
                .get("to")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let pc_files_touched: Vec<String> = args
                .get("pcFilesTouched")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let attachments: Vec<crate::room::BlobRef> = args
                .get("attachments")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let blocks: Vec<crate::room::MessageBlock> = args
                .get("blocks")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let message = store.post_room_message_rich(
                &sid,
                &thread_id,
                ctx.actor.clone(),
                text,
                message_id,
                tx_id,
                pc_files_touched,
                Vec::new(),
                reply_to,
                to,
                attachments,
                blocks,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "message": message,
            })))
        }
        "room_thread_claim" => {
            let sid = str_arg("sessionId")?;
            let thread_id = str_arg("threadId")?;
            let ttl_ms = args.get("ttlMs").and_then(Value::as_u64).unwrap_or(60_000);
            let lease = store.claim_room_thread(&sid, &thread_id, &ctx.actor, ttl_ms)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "threadId": thread_id,
                "lease": lease,
            })))
        }
        "room_thread_resolve" => {
            let sid = str_arg("sessionId")?;
            let thread_id = str_arg("threadId")?;
            let status = match args.get("status").and_then(Value::as_str) {
                Some("open") => ThreadStatus::Open,
                _ => ThreadStatus::Resolved,
            };
            let expected_version = args.get("expectedVersion").and_then(Value::as_u64);
            let lease_token = args.get("leaseToken").and_then(Value::as_u64);
            let thread = store.resolve_room_thread(
                &sid,
                &thread_id,
                &ctx.actor,
                status,
                expected_version,
                lease_token,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "thread": thread,
            })))
        }
        "room_wait" => {
            let sid = str_arg("sessionId")?;
            let since_id = args.get("sinceMessageId").and_then(Value::as_str);
            let timeout_ms = args.get("timeoutMs").and_then(Value::as_u64).unwrap_or(15_000);
            let res = store.wait_room_update(&sid, since_id, timeout_ms).await?;
            Ok(ToolReply::json(&res))
        }
        "dotwork_workspace_docs" => {
            let sid = str_arg("sessionId")?;
            let docs = store.list_workspace_docs(&sid)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "docs": docs,
            })))
        }
        "dotwork_read_code" => {
            let sid = str_arg("sessionId")?;
            let path = args.get("path").and_then(Value::as_str).unwrap_or("behavior.js");
            let content = store.read_code_file(&sid, path)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "path": path,
                "content": content,
            })))
        }
        "dotwork_write_code" => {
            let sid = str_arg("sessionId")?;
            let path = args.get("path").and_then(Value::as_str).unwrap_or("behavior.js");
            let content = str_arg("content")?;
            let out = store.write_code_file_as_actor(&sid, path, &content, &ctx.actor.id)?;
            Ok(ToolReply::json(&out))
        }
        "dotwork_workspace_read" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let Some((doc_ref, bytes)) = store.read_workspace_doc(&sid, &path)? else {
                return Err(format!("Document \"{path}\" not found in session \"{sid}\"."));
            };
            if doc_ref.kind == crate::workspace_store::DocKind::Text {
                Ok(ToolReply::json(&json!({
                    "ok": true,
                    "sessionId": sid,
                    "path": path,
                    "doc": doc_ref,
                    "content": String::from_utf8_lossy(&bytes),
                })))
            } else {
                let mut reply = ToolReply::json(&json!({
                    "ok": true,
                    "sessionId": sid,
                    "path": path,
                    "doc": doc_ref,
                }));
                if doc_ref.media_type == "image/png" {
                    reply = reply.with_png(&bytes);
                }
                Ok(reply)
            }
        }
        "dotwork_engine_spec" => {
            const ENGINE_SPEC_MD: &str = include_str!("../../../../../docs/ENGINE_SPEC.md");
            Ok(ToolReply::json(&json!({
                "ok": true,
                "spec": ENGINE_SPEC_MD,
            })))
        }
        "dotwork_engine_scaffold" | "dotwork_scaffold_engine" => {
            let sid = str_arg("sessionId")?;
            let raw_name = str_arg("name")?;
            let plan = dotwork_paperclip::plan_custom_engine_scaffold(
                &dotwork_paperclip::CustomEngineScaffoldSpec {
                    name: &raw_name,
                    label: args.get("label").and_then(Value::as_str),
                    description: args.get("description").and_then(Value::as_str),
                    surface: args.get("surface").and_then(Value::as_str),
                    wrapper: args.get("wrapper").and_then(Value::as_bool).unwrap_or(false),
                    bleed: args
                        .get("bleed")
                        .and_then(Value::as_u64)
                        .and_then(|v| u32::try_from(v).ok()),
                },
            )?;
            let mut ops = vec![
                json!({ "op": "put_text", "path": format!("engines/{}/schema.json", plan.slug), "content": plan.schema_json }),
                json!({ "op": "put_text", "path": format!("engines/{}/engine.ts", plan.slug), "content": plan.engine_ts }),
                json!({ "op": "put_text", "path": format!("pc/{}.pc", plan.slug), "content": plan.scene_pc }),
            ];
            let mut file_paths = vec![
                format!("engines/{}/schema.json", plan.slug),
                format!("engines/{}/engine.ts", plan.slug),
                format!("pc/{}.pc", plan.slug),
            ];
            if let Some(wrapper_pc) = plan.wrapper_pc {
                let scene_local = format!("engines/{}/scene.pc", plan.slug);
                ops.push(json!({ "op": "put_text", "path": scene_local, "content": plan.scene_pc }));
                file_paths.push(scene_local);
                let p = format!("engines/{}/wrapper.pc", plan.slug);
                ops.push(json!({ "op": "put_text", "path": p, "content": wrapper_pc }));
                file_paths.push(p);
            }
            let tx_json = json!({
                "label": format!("Scaffold custom engine {}", plan.target_id),
                "ops": ops
            });
            let mut tx = crate::workspace_store::parse_workspace_tx_from_json(
                &tx_json,
                &mcp_client_name,
                "ai",
            )?;
            tx.actor_id = Some(ctx.actor.id.clone());
            let (commit, report, snap) = store.apply_workspace_transaction(&sid, tx)?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "targetId": plan.target_id,
                "slug": plan.slug,
                "surface": plan.surface,
                "wrapper": plan.wrapper,
                "files": file_paths,
                "rev": commit.rev,
                "bundleOk": report.bundle_ok,
                "pcDiagnostics": report.pc_diagnostics,
                "codeDiagnostics": report.code_diagnostics,
                "snapshot": snap,
            })))
        }
        "dotwork_provision_engine" => {
            let sid = str_arg("sessionId")?;
            let catalog_id = args
                .get("catalogId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let (slug, target_id, label, schema_json, engine_ts, scene_pc) = if let Some(cid) =
                catalog_id
            {
                let Some(bundle) = crate::engine_catalog::resolve_catalog_bundle(cid) else {
                    let available: Vec<String> = crate::engine_catalog::builtin_catalog_bundles()
                        .into_iter()
                        .map(|b| b.target_id)
                        .collect();
                    return Err(format!(
                        "Unknown catalog engine \"{cid}\". Available catalog engines: {}",
                        available.join(", ")
                    ));
                };
                (
                    bundle.slug,
                    bundle.target_id,
                    bundle.label,
                    bundle.schema_json,
                    bundle.engine_ts,
                    bundle.scene_pc,
                )
            } else {
                let raw_name = str_arg("name")?;
                let slug: String = raw_name
                    .trim()
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>()
                    .trim_matches('-')
                    .to_string();
                if slug.is_empty() {
                    return Err(
                        "Engine `name` must contain at least one ASCII letter or digit."
                            .to_string(),
                    );
                }
                let schema_json = str_arg("schemaJson")?;
                let engine_ts = str_arg("engineTs")?;
                let parsed_schema: Value = serde_json::from_str(&schema_json)
                    .map_err(|e| format!("Invalid schemaJson: {e}"))?;
                let spec = crate::synthesis::parse_custom_engine_pipeline(&schema_json)
                    .ok_or_else(|| "schemaJson must include a non-empty \"id\" field.".to_string())?;
                // Validate custom TypeScript syntax in-process via oxc before touching the workspace!
                let mut virtual_files = std::collections::BTreeMap::new();
                virtual_files.insert(format!("{slug}/schema.json"), schema_json.clone());
                virtual_files.insert(format!("{slug}/engine.ts"), engine_ts.clone());
                let check_res = crate::code_bundler::bundle_code_entry(
                    &virtual_files,
                    &format!("{slug}/engine.ts"),
                    crate::code_bundler::BundleTarget::WebEsm,
                );
                if !check_res.ok {
                    let msg = check_res
                        .diagnostics
                        .iter()
                        .map(|d| d.message.as_str())
                        .collect::<Vec<_>>()
                        .join("; ");
                    return Err(format!("Custom engine TypeScript validation failed: {msg}"));
                }
                let first_tag = parsed_schema
                    .get("elements")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|el| el.get("tag").or_else(|| el.get("name")))
                    .and_then(Value::as_str)
                    .unwrap_or("Stage");
                let comp_name: String = slug
                    .split('-')
                    .filter(|p| !p.is_empty())
                    .map(|p| {
                        let mut chars = p.chars();
                        match chars.next() {
                            Some(first) => {
                                format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
                            }
                            None => String::new(),
                        }
                    })
                    .collect();
                let scene_pc = args
                    .get("scenePc")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        format!(
                            "target {}\n\npublic component {}Scene {{\n  render {first_tag} root\n}}\n",
                            spec.target_id, comp_name
                        )
                    });
                (slug, spec.target_id, spec.label, schema_json, engine_ts, scene_pc)
            };

            let tx_json = json!({
                "label": format!("Install {label}"),
                "ops": [
                    { "op": "put_text", "path": format!("engines/{slug}/schema.json"), "content": schema_json },
                    { "op": "put_text", "path": format!("engines/{slug}/engine.ts"), "content": engine_ts },
                    { "op": "put_text", "path": format!("pc/{slug}.pc"), "content": scene_pc }
                ]
            });
            let mut tx = crate::workspace_store::parse_workspace_tx_from_json(
                &tx_json,
                &mcp_client_name,
                "ai",
            )?;
            tx.actor_id = Some(ctx.actor.id.clone());
            let (commit, report, snap) = store.apply_workspace_transaction(&sid, tx)?;
            let alias = slug.replace('-', "_");
            let scene_comp = extract_last_component_name(&scene_pc).unwrap_or_else(|| "Scene".to_string());
            Ok(ToolReply::json(&json!({
                "ok": true,
                "targetId": target_id,
                "slug": slug,
                "label": label,
                "files": [
                    format!("engines/{slug}/schema.json"),
                    format!("engines/{slug}/engine.ts"),
                    format!("pc/{slug}.pc"),
                ],
                "mountHint": {
                    "importLine": format!("import \"./{slug}.pc\" as {alias}"),
                    "component": format!("{alias}.{scene_comp}"),
                },
                "rev": commit.rev,
                "bundleOk": report.bundle_ok,
                "pcDiagnostics": report.pc_diagnostics,
                "codeDiagnostics": report.code_diagnostics,
                "snapshot": snap,
            })))
        }
        "dotwork_craft_medium" => {
            let sid = str_arg("sessionId")?;
            let explicit_style = args
                .get("styleId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let target_id = args
                .get("targetId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let style_id = match (explicit_style, target_id) {
                (Some(s), _) => s.to_string(),
                (None, Some("dotwork/brushwork")) | (None, Some("brushwork")) => {
                    "brushwork-abstract".to_string()
                }
                (None, Some("dotwork/skin")) | (None, Some("skin")) => "skin-currents".to_string(),
                (None, Some("html")) => "html-card".to_string(),
                (None, Some(other)) => {
                    return Err(format!(
                        "No built-in synthesizer owns target \"{other}\". For custom engines use dotwork_provision_engine + project_write_pc."
                    ));
                }
                (None, None) => {
                    return Err("dotwork_craft_medium requires either \"styleId\" or \"targetId\".".to_string());
                }
            };
            let art_direction = args
                .get("artDirection")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let (synth, snap) = store
                .synthesize_style_with_options(&sid, &style_id, &mcp_agent_id, art_direction)
                .await?;
            let mut reply = ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "styleId": synth.style_id,
                "engine": synth.engine,
                "renderModuleId": synth.render_module_id,
                "summary": synth.summary,
                "quickReplies": synth.quick_replies,
                "pcEntries": synth.pc_entries,
                "snapshot": snap,
            }));
            if let Some(ref png) = synth.preview_png {
                reply = reply.with_png(png);
            }
            Ok(reply)
        }
        "dotwork_history_beats" => {
            let sid = str_arg("sessionId")?;
            let dag = store.history_beats(&sid)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "dag": dag })))
        }
        "dotwork_history_element_beats" => {
            let sid = str_arg("sessionId")?;
            let file = str_arg("file")?;
            let element_id = str_arg("elementId")?;
            let ref_name = match args.get("refName").or_else(|| args.get("ref")) {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => {
                    let trimmed = s.trim();
                    if trimmed.is_empty() {
                        return Err("`refName` must not be empty.".to_string());
                    }
                    Some(trimmed)
                }
                Some(_) => return Err("`refName` must be a string.".to_string()),
            };
            let beats = store.history_element_beats_on_ref(&sid, &file, &element_id, ref_name)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "beats": beats })))
        }
        "dotwork_take_create" => {
            let sid = str_arg("sessionId")?;
            let ref_name = str_arg("refName")?;
            let from_beat_id = match args.get("fromBeatId") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.as_str()),
                Some(_) => return Err("`fromBeatId` must be a string.".to_string()),
            };
            let take = store.history_create_take(&sid, &ref_name, from_beat_id)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "take": take })))
        }
        "dotwork_take_commit" => {
            let sid = str_arg("sessionId")?;
            let ref_name = str_arg("refName")?;
            let confirm_metadata = args
                .get("confirmMetadata")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let has_ops = args
                .get("ops")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty());
            if confirm_metadata && !has_ops {
                let parsed =
                    crate::session_routes::parse_confirm_metadata_preconditions(&args)?;
                let commit = store.history_confirm_take_metadata(
                    &sid,
                    &ref_name,
                    &ctx.actor.id,
                    parsed.label,
                    parsed.expected_beat_id,
                    parsed.expected_tree_sha256,
                    parsed.resolve_paths.as_deref(),
                )?;
                return Ok(ToolReply::json(
                    &json!({ "ok": true, "sessionId": sid, "commit": commit }),
                ));
            }
            let external_ref = args
                .get("externalRef")
                .and_then(Value::as_str)
                .map(str::to_string);
            let mut tx = crate::workspace_store::parse_workspace_tx_from_json(
                &args,
                &ctx.actor.id,
                "ai",
            )?;
            // M29 (`P1-05`): Bind durable commit authorship strictly to the verified MCP principal.
            tx.author = ctx.actor.id.clone();
            tx.actor_id = Some(ctx.actor.id.clone());
            let commit = store.history_commit_on_take(&sid, &ref_name, tx, external_ref)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "commit": commit })))
        }
        "dotwork_take_delete" => {
            let sid = str_arg("sessionId")?;
            let raw_ref = str_arg("refName")?;
            let ref_name = raw_ref.trim();
            if ref_name.is_empty() {
                return Err("`refName` must not be empty or whitespace.".to_string());
            }
            let res = store.live_draft_discard(&sid, Some(ref_name))?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "take": res })))
        }
        "dotwork_take_overlap" => {
            let sid = str_arg("sessionId")?;
            let ref_a = str_arg("refA")?;
            let ref_b = str_arg("refB")?;
            let overlap = store.history_check_take_overlap(&sid, &ref_a, &ref_b)?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "overlap": overlap })))
        }
        "dotwork_inspect_impact" => {
            let sid = str_arg("sessionId")?;
            let target_ref = match args.get("targetRef") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.as_str()),
                Some(_) => return Err("`targetRef` must be a string.".to_string()),
            };
            let picks: Vec<crate::history_engine::DraftPick> = args
                .get("picks")
                .cloned()
                .ok_or_else(|| "Missing `picks` array.".to_string())
                .and_then(|v| serde_json::from_value(v).map_err(|e| format!("Invalid `picks`: {e}")))?;
            let requested_scope: Option<crate::history_engine::RequestedScope> = match args
                .get("requestedScope")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
            {
                Ok(s) => s,
                Err(e) => return Err(format!("Invalid `requestedScope`: {e}")),
            };
            let include_gallery = args
                .get("includeGallery")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let prepared = store.history_prepare(
                &sid,
                target_ref,
                &picks,
                requested_scope.as_ref(),
                include_gallery,
            )?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "prepared": prepared })))
        }
        "dotwork_history_apply" => {
            let sid = str_arg("sessionId")?;
            let target_ref = match args.get("targetRef") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.as_str()),
                Some(_) => return Err("`targetRef` must be a string.".to_string()),
            };
            let raw_picks_val = args
                .get("picks")
                .ok_or_else(|| "Missing `picks` array.".to_string())?;
            let picks: Vec<crate::history_engine::DraftPick> =
                serde_json::from_value(raw_picks_val.clone())
                    .map_err(|e| format!("Invalid `picks`: {e}"))?;
            let mut expected_pick_trees: std::collections::BTreeMap<String, String> =
                std::collections::BTreeMap::new();
            let mut has_expected_pick_trees = false;
            match args.get("expectedPickTrees") {
                None | Some(Value::Null) => {}
                Some(Value::Object(map)) => {
                    has_expected_pick_trees = true;
                    for (k, v) in map {
                        let Some(sha) = v.as_str() else {
                            return Err("`expectedPickTrees` values must be strings.".to_string());
                        };
                        expected_pick_trees.insert(k.clone(), sha.to_string());
                    }
                }
                Some(_) => {
                    return Err(
                        "`expectedPickTrees` must be an object mapping beatId to treeSha256."
                            .to_string(),
                    )
                }
            }
            // C6 (`P1-07`): Support `pickGuards` identically to HTTP AND key inline pick
            // `expectedTreeSha256` by `pick_guard_key(pick)` so two picks sharing a beatId with
            // distinct ref-specific pending deletions never collide!
            match args.get("pickGuards") {
                None | Some(Value::Null) => {}
                Some(Value::Array(arr)) => {
                    has_expected_pick_trees = true;
                    for item in arr {
                        let Some(obj) = item.as_object() else {
                            return Err("`pickGuards` entries must be objects.".to_string());
                        };
                        let beat_id = obj
                            .get("beatId")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                "`pickGuards` entries require a non-empty `beatId` string."
                                    .to_string()
                            })?;
                        let source_ref = obj
                            .get("sourceRef")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        let sha = obj
                            .get("effectiveTreeSha256")
                            .or_else(|| obj.get("expectedTreeSha256"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                "`pickGuards` entries require a non-empty `effectiveTreeSha256` or `expectedTreeSha256` string."
                                    .to_string()
                            })?;
                        let guard_key = match source_ref {
                            Some(sr) => format!("{beat_id}@{sr}"),
                            None => beat_id.to_string(),
                        };
                        if let Some(prev) = expected_pick_trees.get(&guard_key) {
                            if prev != sha {
                                return Err(format!(
                                    "Conflicting `expectedTreeSha256` for `{guard_key}` (`{prev}` vs `{sha}`)."
                                ));
                            }
                        }
                        expected_pick_trees.insert(guard_key, sha.to_string());
                    }
                }
                Some(_) => return Err("`pickGuards` must be an array.".to_string()),
            }
            if let Some(arr) = raw_picks_val.as_array() {
                for (item, pick) in arr.iter().zip(picks.iter()) {
                    match item.get("expectedTreeSha256") {
                        None | Some(Value::Null) => {}
                        Some(Value::String(s)) => {
                            has_expected_pick_trees = true;
                            let guard_key = crate::sessions::history::pick_guard_key(pick);
                            if let Some(prev) = expected_pick_trees.get(&guard_key) {
                                if prev != s {
                                    return Err(format!(
                                        "Conflicting `expectedTreeSha256` for `{guard_key}` (`{prev}` vs `{s}`)."
                                    ));
                                }
                            }
                            expected_pick_trees.insert(guard_key, s.clone());
                        }
                        Some(_) => {
                            return Err(
                                "`expectedTreeSha256` on a pick must be a string.".to_string()
                            )
                        }
                    }
                }
            }
            let expected_target_tree = match args.get("expectedTargetTreeSha256") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.as_str()),
                Some(_) => return Err("`expectedTargetTreeSha256` must be a string.".to_string()),
            };
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("Apply history commit");
            let allow_warnings = args
                .get("allowWarnings")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let allow_disk_overwrite = match args.get("allowDiskOverwrite") {
                None | Some(Value::Null) => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("`allowDiskOverwrite` must be a boolean.".to_string()),
            };
            let applied = store.history_apply_with_guards(
                &sid,
                target_ref,
                &picks,
                &mcp_client_name,
                label,
                allow_warnings,
                allow_disk_overwrite,
                if has_expected_pick_trees {
                    Some(&expected_pick_trees)
                } else {
                    None
                },
                expected_target_tree,
            )?;
            Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "applied": applied })))
        }
        "dotwork_live_draft_status" => {
            let sid = str_arg("sessionId")?;
            let ref_name: Option<&str> = match args.get("refName") {
                None | Some(Value::Null) => None,
                Some(Value::String(raw)) => {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        return Err("`refName` must not be empty or whitespace.".to_string());
                    }
                    Some(trimmed)
                }
                Some(_) => return Err("`refName` must be a string.".to_string()),
            };
            let include_source_map = args
                .get("includeSourceMap")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut manifest = store.live_draft_manifest(&sid, ref_name)?;
            if include_source_map {
                let sm = store.live_draft_source_map(&sid, ref_name)?;
                if let Some(obj) = manifest.as_object_mut() {
                    obj.insert("sourceMap".to_string(), sm["sourceMap"].clone());
                }
            }
            Ok(ToolReply::json(&manifest))
        }
        "dotwork_live_draft_stage" => {
            let sid = str_arg("sessionId")?;
            let ref_name: Option<&str> = match args.get("refName") {
                None | Some(Value::Null) => None,
                Some(Value::String(raw)) => {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        return Err("`refName` must not be empty or whitespace.".to_string());
                    }
                    Some(trimmed)
                }
                Some(_) => return Err("`refName` must be a string.".to_string()),
            };
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("MCP live draft edit");
            let raw_files = args
                .get("files")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing `files` array.".to_string())?;
            let mut files: Vec<(String, String)> = Vec::with_capacity(raw_files.len());
            for (idx, item) in raw_files.iter().enumerate() {
                let obj = item
                    .as_object()
                    .ok_or_else(|| format!("`files[{idx}]` must be an object with `path` and `content`."))?;
                let p = obj
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("`files[{idx}].path` must be a non-empty string."))?;
                let c = obj
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("`files[{idx}].content` must be a string."))?;
                files.push((p.to_string(), c.to_string()));
            }
            let deletes: Vec<String> = match args.get("deletes") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(arr)) => {
                    let mut out = Vec::with_capacity(arr.len());
                    for (idx, v) in arr.iter().enumerate() {
                        let s = v
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                format!("`deletes[{idx}]` must be a non-empty string.")
                            })?;
                        out.push(s.to_string());
                    }
                    out
                }
                Some(_) => return Err("`deletes` must be an array of strings.".to_string()),
            };
            let staged = store.live_draft_stage_files(
                &sid,
                ref_name,
                files,
                deletes,
                &mcp_client_name,
                label,
                None,
            )?;
            Ok(ToolReply::json(&staged))
        }
        "dotwork_workspace_tx" => {
            let sid = str_arg("sessionId")?;
            let mut tx = crate::workspace_store::parse_workspace_tx_from_json(
                &args,
                &ctx.actor.id,
                "ai",
            )?;
            // M29 (`P1-05`): Bind both FieldLock ownership AND durable commit authorship strictly
            // to the authenticated MCP principal actor ID!
            tx.author = ctx.actor.id.clone();
            tx.actor_id = Some(ctx.actor.id.clone());
            let tx_label = tx.label.clone();
            let (commit, report, snap) = store.apply_workspace_transaction(&sid, tx)?;
            if let Some(pc_file) = commit
                .changed_paths
                .iter()
                .find_map(|p| SessionStore::normalize_pc_focus_path(p))
            {
                store.set_agent_focus_connection(
                    &sid,
                    &mcp_agent_id,
                    conn_id,
                    &mcp_client_name,
                    Some(pc_file.clone()),
                    Some(pc_file.clone()),
                    Some(pc_file.clone()),
                    ParticipantActivity {
                        status: ActivityStatus::Proposing,
                        label: Some(if tx_label.trim().is_empty() {
                            format!("Updated {pc_file}")
                        } else {
                            tx_label
                        }),
                        target_scope: Some(pc_file),
                    },
                    Some(300_000),
                );
            }
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "rev": commit.rev,
                "checkpointId": commit.checkpoint_id,
                "changedPaths": commit.changed_paths,
                "hotReloaded": report.hot_reloaded,
                "bundleOk": report.bundle_ok,
                "pcDiagnostics": report.pc_diagnostics,
                "codeDiagnostics": report.code_diagnostics,
                "snapshot": snap,
            })))
        }
        "dotwork_pc_stream" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let mode = str_arg("mode")?;
            let chunk = args.get("chunk").and_then(Value::as_str).unwrap_or("");
            let stream_id = args.get("streamId").and_then(Value::as_str);
            let parsed_arg_base_rev = match args.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => return Err("Invalid `baseRev`: must be a positive integer.".to_string()),
                },
            };
            let base_rev = ctx.expected_rev.or(parsed_arg_base_rev);
            let active_target = extract_last_component_name(chunk).unwrap_or_else(|| path.clone());
            let activity_label = match mode.as_str() {
                "commit" => format!("Committed {active_target}"),
                "abort" => format!("Aborted {path}"),
                _ => format!("Streaming {active_target}"),
            };
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(path.clone()),
                if mode == "abort" { None } else { Some(active_target.clone()) },
                Some(active_target.clone()),
                ParticipantActivity {
                    status: if mode == "abort" {
                        ActivityStatus::Idle
                    } else {
                        ActivityStatus::Proposing
                    },
                    label: Some(activity_label),
                    target_scope: Some(active_target),
                },
                Some(300_000),
            );
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let result = store.stream_pc_chunk_with_options(
                &sid,
                &path,
                &mode,
                chunk,
                ctx.actor.clone(),
                stream_id,
                base_rev,
                include_snapshot,
            )?;
            Ok(ToolReply::json(&result))
        }
        "dotwork_pc_mutate" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let ops = args
                .get("ops")
                .cloned()
                .ok_or_else(|| "dotwork_pc_mutate requires \"ops\" array".to_string())?;
            let pc_ops: Vec<paperclip::MutationOp> = serde_json::from_value(ops.clone())
                .map_err(|e| format!("Invalid dotwork_pc_mutate ops: {e}"))?;
            let label = args.get("label").and_then(Value::as_str);
            let parsed_arg_base_rev = match args.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => return Err("Invalid `baseRev`: must be a positive integer.".to_string()),
                },
            };
            let base_rev = ctx.expected_rev.or(parsed_arg_base_rev);
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let target_id = extract_first_op_target(&ops).or_else(|| Some(path.clone()));
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(path.clone()),
                target_id.clone(),
                label.map(str::to_string).or_else(|| target_id.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(
                        label
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("Editing {}", target_id.as_deref().unwrap_or(&path))),
                    ),
                    target_scope: target_id,
                },
                Some(300_000),
            );
            let state_ops: Vec<crate::reconciler::StateOp> = pc_ops
                .into_iter()
                .map(|op| crate::reconciler::StateOp::Pc {
                    path: path.clone(),
                    op,
                })
                .collect();
            let lbl = label
                .map(str::to_string)
                .unwrap_or_else(|| format!("Mutated pc/{path}"));
            let policy = if base_rev.is_some() {
                crate::reconciler::ConflictPolicy::RejectOnConflict
            } else {
                crate::reconciler::ConflictPolicy::LastWriteWins
            };
            let outcome = store.reconcile_batch(
                &sid,
                ctx.actor.clone(),
                &lbl,
                base_rev,
                state_ops,
                policy,
            )?;
            let mut resp = match outcome.status {
                crate::sessions::ReconcileStatus::Committed { .. } => {
                    let write_out = outcome.write_outcome;
                    let patch_count: usize = write_out
                        .as_ref()
                        .map(|w| w.html_patches_by_canvas.values().map(Vec::len).sum())
                        .unwrap_or(0);
                    let mut r = json!({
                        "ok": true,
                        "sessionId": sid,
                        "path": path,
                        "rev": outcome.rev,
                        "hotReloaded": write_out.as_ref().is_some_and(|w| w.hot_reloaded),
                        "patchCount": patch_count,
                        "diagnostics": write_out.as_ref().map(|w| json!(w.diagnostics)).unwrap_or_else(|| json!([])),
                    });
                    if include_snapshot {
                        if let Some(w) = write_out {
                            r["snapshot"] = w.snapshot;
                        }
                    }
                    r
                }
                crate::sessions::ReconcileStatus::Blocked { conflicts } => {
                    return Err(format!("dotwork_pc_mutate blocked by conflict: {conflicts:?}"));
                }
                crate::sessions::ReconcileStatus::Deferred { holder, lease_id, .. } => {
                    return Err(format!(
                        "dotwork_pc_mutate deferred: path leased by {holder} ({lease_id})"
                    ));
                }
            };
            if let Some(obj) = resp.as_object_mut() {
                obj.entry("diagnostics").or_insert_with(|| json!([]));
            }
            Ok(ToolReply::json(&resp))
        }
        "dotwork_pc_refactor" => {
            let sid = str_arg("sessionId")?;
            let op_val = args
                .get("op")
                .filter(|v| v.is_object())
                .ok_or_else(|| "dotwork_pc_refactor requires an \"op\" object".to_string())?;
            let op: paperclip::GraphMutationOp = serde_json::from_value(op_val.clone())
                .map_err(|e| format!("Invalid dotwork_pc_refactor op: {e}"))?;
            // P1.4: Strict boolean parsing — reject non-boolean AND explicit `null`!
            let dry_run = match args.get("dryRun") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("`dryRun` must be a boolean.".to_string()),
            };
            let parsed_arg_base_rev = match args.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => return Err("Invalid `baseRev`: must be a positive integer.".to_string()),
                },
            };
            let base_rev = ctx.expected_rev.or(parsed_arg_base_rev);
            let policy = args
                .get("policy")
                .and_then(|v| {
                    serde_json::from_value::<crate::reconciler::ConflictPolicy>(v.clone()).ok()
                })
                .unwrap_or(crate::reconciler::ConflictPolicy::LastWriteWins);
            let include_snapshot = match args.get("includeSnapshot") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("`includeSnapshot` must be a boolean.".to_string()),
            };
            let target_file = op.primary_file();
            if !dry_run {
                store.set_agent_focus_connection(
                    &sid,
                    &mcp_agent_id,
                    conn_id,
                    &mcp_client_name,
                    Some(target_file.clone()),
                    Some(target_file.clone()),
                    Some(target_file.clone()),
                    ParticipantActivity {
                        status: ActivityStatus::Proposing,
                        label: Some(format!("Refactoring {target_file}")),
                        target_scope: Some(target_file),
                    },
                    Some(300_000),
                );
            }
            let result = store.apply_pc_graph_op_with_options(
                &sid,
                op,
                ctx.actor.clone(),
                base_rev,
                policy,
                dry_run,
                include_snapshot,
            )?;
            Ok(ToolReply::json(&result))
        }
        "dotwork_pc_find" => {
            let sid = str_arg("sessionId")?;
            let query = str_arg("query")?;
            let limit = args.get("limit").and_then(Value::as_u64).map(|n| n as usize);
            let include_tokens = args
                .get("includeTokens")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let result = store.pc_find(&sid, &query, limit, include_tokens)?;
            Ok(ToolReply::json(&serde_json::to_value(result).unwrap_or(Value::Null)))
        }
        "dotwork_reserve_frame" => {
            let sid = str_arg("sessionId")?;
            let name = str_arg("name")?;
            let req_file = args.get("file").and_then(Value::as_str);
            let worker_name = args
                .get("workerName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let model = args
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let label = args.get("label").and_then(Value::as_str);
            let req_frame: Option<[f64; 4]> = args.get("frame").and_then(|v| {
                let arr = v.as_array()?;
                if arr.len() == 4 {
                    Some([
                        arr[0].as_f64()?,
                        arr[1].as_f64()?,
                        arr[2].as_f64()?,
                        arr[3].as_f64()?,
                    ])
                } else {
                    None
                }
            });
            let (agent_id, conn_id, display_name) = if let Some(wn) = worker_name {
                let slug: String = wn
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
                    .take(32)
                    .collect();
                (
                    format!("{}:{slug}", ctx.actor.id),
                    format!("{}:{slug}", ctx.connection_id),
                    wn.to_string(),
                )
            } else {
                (ctx.actor.id.clone(), ctx.connection_id.clone(), ctx.actor.name.clone())
            };
            let (file, placed) = store.reserve_agent_frame(
                &sid,
                &name,
                req_file,
                req_frame,
                &agent_id,
                Some(conn_id.as_str()),
                &display_name,
                model,
                label,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "id": name,
                "name": name,
                "file": file,
                "frame": placed,
                "agentName": display_name,
            })))
        }
        "dotwork_upsert_ui_slices" => {
            let sid = str_arg("sessionId")?;
            let worker_name = args
                .get("workerName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let (effective_actor, effective_conn) = if let Some(wn) = worker_name {
                let slug: String = wn
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() {
                            c.to_ascii_lowercase()
                        } else {
                            '-'
                        }
                    })
                    .take(32)
                    .collect();
                (
                    crate::reconciler::Actor::new(
                        format!("{}:{slug}", ctx.actor.id),
                        crate::observe::ParticipantKind::Agent,
                        wn.to_string(),
                    ),
                    format!("{}:{slug}", ctx.connection_id),
                )
            } else {
                (ctx.actor.clone(), ctx.connection_id.clone())
            };
            let req: crate::UpsertUiSlicesRequest = serde_json::from_value(args.clone())
                .map_err(|e| format!("Invalid dotwork_upsert_ui_slices args: {e}"))?;
            // Project agent selection & focus before committing so Follow Mode stays anchored.
            if let Some(first_slice) = req.slices.first() {
                let pre_cursor = first_slice
                    .frame
                    .map(|[fx, fy, fw, fh]| [fx + fw * 0.25, fy + fh * 0.16]);
                store.set_agent_cursor_connection(
                    &sid,
                    &effective_actor.id,
                    Some(effective_conn.as_str()),
                    &effective_actor.name,
                    req.file.clone(),
                    Some(first_slice.name.clone()),
                    Some(first_slice.name.clone()),
                    pre_cursor,
                    ParticipantActivity {
                        status: ActivityStatus::Editing,
                        label: Some(format!("Designing {}…", first_slice.name)),
                        target_scope: Some(first_slice.name.clone()),
                    },
                    Some(20_000),
                );
            }
            let outcome = store.upsert_ui_slices(&sid, req, effective_actor.clone())?;
            for committed in outcome.slices.iter().filter(|s| s.status == "committed") {
                store.settle_agent_frame(
                    &sid,
                    &committed.name,
                    &outcome.file,
                    committed.frame,
                    &effective_actor.name,
                );
            }
            if let Some(last_ok) = outcome
                .slices
                .iter()
                .rev()
                .find(|s| s.status == "committed")
            {
                let explicit_cursor = last_ok
                    .frame
                    .map(|[fx, fy, fw, fh]| [fx + fw * 0.58, fy + fh * 0.28]);
                store.set_agent_cursor_connection(
                    &sid,
                    &effective_actor.id,
                    Some(effective_conn.as_str()),
                    &effective_actor.name,
                    Some(outcome.file.clone()),
                    Some(last_ok.name.clone()),
                    Some(last_ok.name.clone()),
                    explicit_cursor,
                    ParticipantActivity {
                        status: ActivityStatus::Editing,
                        label: Some(format!("Committed {}", last_ok.name)),
                        target_scope: Some(last_ok.name.clone()),
                    },
                    Some(20_000),
                );
            }
            Ok(ToolReply::json(
                &serde_json::to_value(outcome).unwrap_or(Value::Null),
            ))
        }
        "dotwork_shotgun" => {
            let sid = str_arg("sessionId")?;
            let prompt = str_arg("prompt")?;
            let mode = args
                .get("mode")
                .and_then(|v| serde_json::from_value::<crate::ShotgunMode>(v.clone()).ok())
                .unwrap_or_default();
            let variation_axis = args
                .get("variationAxis")
                .and_then(|v| serde_json::from_value::<crate::VariationAxis>(v.clone()).ok())
                .unwrap_or_default();
            let worker_models: Vec<String> = args
                .get("workerModels")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let req = crate::ShotgunRequest {
                prompt,
                mode,
                target: args.get("target").and_then(Value::as_str).map(str::to_string),
                file: args.get("file").and_then(Value::as_str).map(str::to_string),
                tokens_file: args
                    .get("tokensFile")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                dialect: args
                    .get("dialect")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                max_workers: args
                    .get("maxWorkers")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                worker_models,
                variation_axis,
                experiment_bold: args
                    .get("experimentBold")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                plan_only: args
                    .get("planOnly")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                base_rev: match args.get("baseRev") {
                    None | Some(Value::Null) => None,
                    Some(v) => match v.as_u64() {
                        Some(n) if n > 0 => Some(n),
                        _ => {
                            return Err(
                                "Invalid `baseRev`: must be a positive integer.".to_string()
                            )
                        }
                    },
                },
                context: args
                    .get("context")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            };
            let outcome = store.run_shotgun(&sid, req).await?;
            Ok(ToolReply::json(
                &serde_json::to_value(outcome).unwrap_or(Value::Null),
            ))
        }
        "dotwork_shotgun_cancel" => {
            let sid = str_arg("sessionId")?;
            let run_id = args.get("runId").and_then(Value::as_str);
            let worker_id = args.get("workerId").and_then(Value::as_str);
            let out = store.cancel_shotgun(&sid, run_id, worker_id)?;
            Ok(ToolReply::json(&out))
        }
        "dotwork_pc_read_component" => {
            let sid = str_arg("sessionId")?;
            let file = str_arg("file")?;
            let component = str_arg("component")?;
            store.set_agent_focus_connection(
                &sid,
                &mcp_agent_id,
                conn_id,
                &mcp_client_name,
                Some(file.clone()),
                Some(component.clone()),
                Some(component.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Observing,
                    label: Some(format!("Inspecting {component}")),
                    target_scope: Some(component.clone()),
                },
                Some(300_000),
            );
            let slice = store.pc_read_component(&sid, &file, &component)?;
            Ok(ToolReply::json(&serde_json::to_value(slice).unwrap_or(Value::Null)))
        }
        "dotwork_pc_compile" => {
            let sid = str_arg("sessionId")?;
            let target = args
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("react");
            let entry = args.get("entry").and_then(Value::as_str);
            let package = args.get("package").and_then(Value::as_str);
            let compiled = store.compile_pc_target(&sid, entry, target, package)?;
            Ok(ToolReply::json(&compiled))
        }
        "dotwork_context" => {
            let sid = str_arg("sessionId")?;
            let target_filter = args.get("target").and_then(Value::as_str);
            let include_map = args
                .get("includeMap")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (mut brief, _) = store.brief_session(&sid, None, Some(6000))?;
            if let Some(obj) = brief.as_object_mut() {
                if include_map {
                    if let Ok((_, pc_files)) = store.list_pc_files(&sid) {
                        let ast_map = dotwork_paperclip::synthesize_live_ast_map(&pc_files);
                        obj.insert(
                            "liveAstMap".to_string(),
                            serde_json::to_value(ast_map).unwrap_or(Value::Null),
                        );
                    }
                }
                let allowed = store.allowed_roots();
                let mut reg = if let Some(root) = store.session_workspace_root(&sid) {
                    dotwork_paperclip::dotwork_schema_registry_for_dir_bounded(&root, &allowed)
                } else {
                    dotwork_paperclip::dotwork_schema_registry()
                };
                for raw in store.session_engine_schema_jsons(&sid) {
                    let _ = reg.register_json(&raw);
                }
                let mut schemas = reg.list();
                if let Some(tf) = target_filter.filter(|s| !s.trim().is_empty()) {
                    schemas.retain(|s| s.id == tf || s.id.starts_with("custom/"));
                }
                obj.insert("targetSchemas".to_string(), json!(schemas));
                if let Some(inbox) = store.unread_room_inbox_summary(&sid) {
                    obj.insert("inbox".to_string(), inbox);
                }
                let runtime_errors = store.recent_runtime_errors(&sid, 20);
                obj.insert("runtimeErrors".to_string(), json!(runtime_errors));
            }
            Ok(ToolReply::json(&brief))
        }
        "dotwork_inspect" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let focus = args.get("focus").and_then(Value::as_str);
            let node_id = args.get("nodeId").and_then(Value::as_str);
            let include_source = args
                .get("includeSource")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let outline_opts = paperclip::OutlineOptions {
                focus: focus.map(str::to_string),
                ..Default::default()
            };
            let outline = store.pc_outline(&sid, Some(&path), &outline_opts)?;
            let mut out = json!({
                "ok": true,
                "sessionId": sid,
                "path": path,
                "outline": outline,
            });
            if let Some(nid) = node_id {
                if let Ok(node_info) = store.pc_inspect_node(&sid, Some(&path), nid, &[]) {
                    out["node"] = serde_json::to_value(node_info).unwrap_or(Value::Null);
                }
            }
            if include_source {
                if let Ok(Some(src)) = store.read_pc_file(&sid, &path) {
                    let lines: Vec<&str> = src.lines().collect();
                    let start = args
                        .get("startLine")
                        .and_then(Value::as_u64)
                        .map(|n| n.saturating_sub(1) as usize)
                        .unwrap_or(0)
                        .min(lines.len());
                    let end = args
                        .get("endLine")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize)
                        .unwrap_or((start + 200).min(lines.len()))
                        .min(lines.len());
                    out["source"] = json!(lines[start..end].join("\n"));
                    out["lineRange"] = json!([start + 1, end]);
                    out["totalLines"] = json!(lines.len());
                }
            }
            let runtime_errors = store.recent_runtime_errors(&sid, 20);
            if !runtime_errors.is_empty() {
                out["runtimeErrors"] = json!(runtime_errors);
            }
            Ok(ToolReply::json(&out))
        }
        "dotwork_verify" => handle_paperclip_verify(store, ctx, args, true).await,
        "paperclip_verify" => handle_paperclip_verify(store, ctx, args, false).await,
        "dotwork_apply_slices" => {
            let sid = str_arg("sessionId")?;
            let default_file = args.get("file").and_then(Value::as_str);
            let default_target = args.get("target").and_then(Value::as_str);
            let tokens_file = args.get("tokensFile").and_then(Value::as_str);
            let parsed_arg_base_rev = match args.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => return Err("Invalid `baseRev`: must be a positive integer.".to_string()),
                },
            };
            let base_rev = ctx.expected_rev.or(parsed_arg_base_rev);
            let take_id: Option<&str> = match args.get("takeId") {
                None | Some(Value::Null) => None,
                Some(Value::String(raw)) => {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        return Err("`takeId` must not be empty or whitespace.".to_string());
                    }
                    Some(trimmed)
                }
                Some(_) => return Err("`takeId` must be a string.".to_string()),
            };
            let include_snapshot = args
                .get("includeSnapshot")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            // ScopedAgent containment: strictly `.pc` files only.
            let check_pc_path = |p: &str| -> Result<(), String> {
                if ctx.policy == ToolPolicy::ScopedAgent && !p.trim().ends_with(".pc") {
                    return Err(format!(
                        "ScopedAgent may only write `.pc` files via dotwork_apply_slices (rejected \"{p}\")."
                    ));
                }
                Ok(())
            };
            if let Some(f) = default_file {
                check_pc_path(f)?;
            }
            if let Some(tf) = tokens_file {
                check_pc_path(tf)?;
            }

            let raw_slices = args
                .get("slices")
                .and_then(Value::as_array)
                .ok_or_else(|| "dotwork_apply_slices requires a `slices` array.".to_string())?;
            let mut lens_slices: Vec<(Option<String>, String, String)> = Vec::new();
            let mut slices_by_file: std::collections::BTreeMap<
                Option<String>,
                Vec<dotwork_paperclip::slice::UiSliceSpec>,
            > = std::collections::BTreeMap::new();
            for item in raw_slices {
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Each slice requires `name`.".to_string())?
                    .to_string();
                let source_raw = item
                    .get("source")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("Slice \"{name}\" requires `source`."))?;
                let slice_file = item
                    .get("file")
                    .and_then(Value::as_str)
                    .or(default_file)
                    .map(str::to_string);
                if let Some(ref f) = slice_file {
                    check_pc_path(f)?;
                }
                let fmt = item.get("format").and_then(Value::as_str);
                if take_id.is_none()
                    && fmt == Some("html")
                    && source_raw.contains("data-pc-id")
                {
                    lens_slices.push((slice_file, name, source_raw.to_string()));
                    continue;
                }
                let spec = dotwork_paperclip::slice::parse_ui_slice_spec_json(
                    item,
                    default_target.unwrap_or(""),
                )?;
                slices_by_file.entry(slice_file).or_default().push(spec);
            }

            let foundation =
                dotwork_paperclip::slice::parse_ui_foundation_tokens_json(&args, default_target);

            if let Some(ref_name) = take_id {
                if foundation.is_some() {
                    return Err(
                        "`foundation` token edits cannot be staged into a Take directly; apply foundation tokens on `main` or stage `pc/tokens.pc` explicitly."
                            .to_string(),
                    );
                }
                let mut staged_files: Vec<(String, String)> = Vec::new();
                let mut expected_base_hashes = std::collections::BTreeMap::new();
                let mut expected_disk_fps = std::collections::BTreeMap::new();
                for (opt_file, specs) in slices_by_file {
                    let rel = opt_file.unwrap_or_else(|| "app.pc".to_string());
                    let rel_clean = rel
                        .trim_start_matches('/')
                        .trim_start_matches("pc/")
                        .to_string();
                    let ws_path = format!("pc/{rel_clean}");
                    let existing = store.read_pc_file_on_ref(&sid, Some(ref_name), &rel_clean)?;
                    let base_hash = match &existing {
                        Some(src) => crate::dotproj::sha256_hex(src.as_bytes()),
                        None => "__MISSING__".to_string(),
                    };
                    expected_base_hashes.insert(ws_path.clone(), base_hash);
                    if let Some(disk_fp) = store.read_pc_disk_fingerprint(&sid, &rel_clean)? {
                        expected_disk_fps.insert(ws_path.clone(), disk_fp);
                    }
                    let mut doc_src = existing.unwrap_or_else(|| {
                        format!("target {}\n", default_target.unwrap_or("html"))
                    });
                    for spec in specs {
                        let compiled = dotwork_paperclip::slice::compile_ui_slice(
                            &spec,
                            None,
                            &rel_clean,
                            &std::collections::BTreeMap::new(),
                        )?;
                        let mut doc = paperclip::parse_document(&doc_src, &rel_clean)
                            .map_err(|e| format!("Failed to parse `{rel_clean}` before applying slice `{}`: {e}", spec.name))?;
                        if !paperclip::apply_mutation(&mut doc, &compiled.op) {
                            return Err(format!(
                                "Failed to apply slice `{}` to `{rel_clean}`.",
                                spec.name
                            ));
                        }
                        doc_src = paperclip::serialize_document(&doc);
                    }
                    staged_files.push((ws_path, doc_src));
                }
                let staged = store.live_draft_stage_files_checked(
                    &sid,
                    Some(ref_name),
                    staged_files,
                    Vec::new(),
                    &ctx.actor.name,
                    "dotwork_apply_slices",
                    None,
                    Some(&expected_base_hashes),
                    if expected_disk_fps.is_empty() {
                        None
                    } else {
                        Some(&expected_disk_fps)
                    },
                )?;
                if staged.get("ok").and_then(Value::as_bool) != Some(true) {
                    let msg = staged
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("Pre-flight validation rejected staged slices.");
                    return Err(msg.to_string());
                }
                return Ok(ToolReply::json(&json!({
                    "ok": true,
                    "sessionId": sid,
                    "takeId": ref_name,
                    "staged": staged,
                })));
            }

            let mut outcomes = Vec::new();
            let mut foundation_once = foundation;
            let mut latest_rev = 0u64;

            // Lossless `data-pc-id` HTML lens slices: diff into granular `MutationOp`s via
            // `SessionReconciler` so `@frame`, `style extends`, `transition`, scripts, and mounted
            // custom engines suffer 0% attrition!
            for (opt_file, comp_name, edited_html) in lens_slices {
                let rel_clean = opt_file
                    .as_deref()
                    .unwrap_or("app.pc")
                    .trim_start_matches('/')
                    .trim_start_matches("pc/")
                    .to_string();
                let current_pc = store
                    .read_pc_file(&sid, &rel_clean)?
                    .ok_or_else(|| format!("pc/{rel_clean} not found for HTML lens slice \"{comp_name}\"."))?;
                let base_pc = paperclip_html::lens::extract_lens_base_hash(&edited_html)
                    .and_then(|h| {
                        store
                            .find_pc_snapshot_by_lens_hash(&sid, &rel_clean, &h)
                            .ok()
                            .flatten()
                    })
                    .unwrap_or_else(|| current_pc.clone());
                let mut opts = paperclip_html::import::ImportOptions::default();
                if let Some(tf) = tokens_file.or(Some("tokens.pc")) {
                    let tf_clean = tf.trim_start_matches('/').trim_start_matches("pc/");
                    if let Ok(Some(tok_src)) = store.read_pc_file(&sid, tf_clean) {
                        opts.tokens = paperclip_html::import::TokenCatalog::from_tokens_pc(&tok_src);
                    }
                }
                let lens_res = paperclip_html::lens::apply_html_lens_three_way_for_path(
                    &base_pc,
                    &current_pc,
                    &rel_clean,
                    &edited_html,
                    Some(&comp_name),
                    &opts,
                )?;
                let state_ops: Vec<crate::reconciler::StateOp> = if !lens_res.mutation_ops.is_empty() {
                    lens_res
                        .mutation_ops
                        .iter()
                        .cloned()
                        .map(|op| crate::reconciler::StateOp::Pc {
                            path: rel_clean.clone(),
                            op,
                        })
                        .collect()
                } else {
                    vec![crate::reconciler::StateOp::PcReplace {
                        path: rel_clean.clone(),
                        content: lens_res.pc_source.clone(),
                    }]
                };
                let policy = if base_rev.is_some() {
                    crate::reconciler::ConflictPolicy::RejectOnConflict
                } else {
                    crate::reconciler::ConflictPolicy::LastWriteWins
                };
                let rec = store.reconcile_batch(
                    &sid,
                    ctx.actor.clone(),
                    &format!("HTML lens slice ({comp_name})"),
                    base_rev,
                    state_ops,
                    policy,
                )?;
                latest_rev = rec.rev;
                outcomes.push(json!({
                    "file": rel_clean,
                    "componentName": lens_res.component_name,
                    "losslessLens": true,
                    "mergedThreeWay": lens_res.merged_three_way,
                    "mutationOpCount": lens_res.mutation_ops.len(),
                    "rev": rec.rev,
                    "status": rec.status,
                }));
            }

            for (opt_file, specs) in slices_by_file {
                let req = crate::UpsertUiSlicesRequest {
                    target: default_target.map(str::to_string),
                    file: opt_file,
                    tokens_file: tokens_file.map(str::to_string),
                    foundation: foundation_once.take(),
                    slices: specs,
                    base_rev,
                };
                let outcome = store.upsert_ui_slices(&sid, req, ctx.actor.clone())?;
                latest_rev = outcome.rev;
                outcomes.push(serde_json::to_value(outcome).unwrap_or(Value::Null));
            }
            if let Some(found) = foundation_once.take() {
                let req = crate::UpsertUiSlicesRequest {
                    target: default_target.map(str::to_string),
                    file: default_file.map(str::to_string),
                    tokens_file: tokens_file.map(str::to_string),
                    foundation: Some(found),
                    slices: Vec::new(),
                    base_rev,
                };
                let outcome = store.upsert_ui_slices(&sid, req, ctx.actor.clone())?;
                latest_rev = outcome.rev;
                outcomes.push(serde_json::to_value(outcome).unwrap_or(Value::Null));
            }
            let mut resp = json!({
                "ok": true,
                "sessionId": sid,
                "rev": latest_rev,
                "outcomes": outcomes,
            });
            if include_snapshot {
                if let Ok((_, snap)) = store.snapshot(&sid) {
                    resp["snapshot"] = snap;
                }
            }
            Ok(ToolReply::json(&resp))
        }
        "dotwork_project_html" => {
            let sid = str_arg("sessionId")?;
            let path = str_arg("path")?;
            let component = args.get("component").and_then(Value::as_str);
            // M29 (`P1-08`): Use session-aware PC path normalization (handles multi-dir `dirs = ["pc", "ui"]`).
            let clean = store.normalize_session_pc_rel(&sid, &path);
            let pc_src = store
                .read_pc_file(&sid, &clean)?
                .ok_or_else(|| format!("pc/{clean} not found in session \"{sid}\"."))?;
            let projected = paperclip_html::lens::project_pc_to_html_lens_for_path(
                &pc_src, &clean, component,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "path": clean,
                "componentName": projected.component_name,
                "baseHash": projected.base_hash,
                "html": projected.html,
                "nodeCount": projected.node_count,
                "opaqueAnchors": projected.opaque_anchors,
                "preservedFeatures": projected.preserved_features,
            })))
        }
        "dotwork_refactor" => {
            let sid = str_arg("sessionId")?;
            let op_val = dotwork_mcp_schema::build_graph_mutation_op_json(&args)?;
            let op: paperclip::GraphMutationOp = serde_json::from_value(op_val)
                .map_err(|e| format!("Invalid dotwork_refactor op: {e}"))?;
            let dry_run = match args.get("dryRun") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("`dryRun` must be a boolean.".to_string()),
            };
            let parsed_arg_base_rev = match args.get("baseRev") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64() {
                    Some(n) if n > 0 => Some(n),
                    _ => return Err("Invalid `baseRev`: must be a positive integer.".to_string()),
                },
            };
            let base_rev = ctx.expected_rev.or(parsed_arg_base_rev);
            let policy = args
                .get("policy")
                .and_then(|v| {
                    serde_json::from_value::<crate::reconciler::ConflictPolicy>(v.clone()).ok()
                })
                .unwrap_or(crate::reconciler::ConflictPolicy::DeferOnLease);
            let include_snapshot = match args.get("includeSnapshot") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("`includeSnapshot` must be a boolean.".to_string()),
            };
            let result = store.apply_pc_graph_op_with_options(
                &sid,
                op,
                ctx.actor.clone(),
                base_rev,
                policy,
                dry_run,
                include_snapshot,
            )?;
            Ok(ToolReply::json(&result))
        }
        "dotwork_take" => {
            let sid = str_arg("sessionId")?;
            let action = str_arg("action")?;
            let ref_name: &str = match args.get("refName") {
                None | Some(Value::Null) => "take/agent/default",
                Some(Value::String(raw)) => {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        return Err("`refName` must not be empty or whitespace.".to_string());
                    }
                    trimmed
                }
                Some(_) => return Err("`refName` must be a string.".to_string()),
            };
            match action.as_str() {
                "create" => {
                    let from_ref: Option<&str> = match args.get("fromRef") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(raw)) => {
                            let trimmed = raw.trim();
                            if trimmed.is_empty() {
                                return Err(
                                    "`fromRef` must not be empty or whitespace.".to_string()
                                );
                            }
                            Some(trimmed)
                        }
                        Some(_) => return Err("`fromRef` must be a string.".to_string()),
                    };
                    let take = store.history_create_take_with_source_ref(
                        &sid,
                        ref_name,
                        None,
                        from_ref,
                    )?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "take": take })))
                }
                "inspect_impact" => {
                    let ref_b = match args.get("fromRef") {
                        None | Some(Value::Null) => "main",
                        Some(Value::String(raw)) => {
                            let trimmed = raw.trim();
                            if trimmed.is_empty() {
                                return Err(
                                    "`fromRef` must not be empty or whitespace.".to_string()
                                );
                            }
                            trimmed
                        }
                        Some(_) => return Err("`fromRef` must be a string.".to_string()),
                    };
                    let overlap = store.history_check_take_overlap(&sid, ref_name, ref_b)?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "overlap": overlap })))
                }
                "commit" => {
                    let message = args
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Commit take");
                    let allow_warnings = args
                        .get("allowWarnings")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let allow_disk_overwrite = args
                        .get("allowDiskOverwrite")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let expected_beat_id: Option<&str> = match args.get("expectedBeatId") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(raw)) => {
                            let trimmed = raw.trim();
                            if trimmed.is_empty() {
                                return Err(
                                    "`expectedBeatId` must not be empty or whitespace.".to_string()
                                );
                            }
                            Some(trimmed)
                        }
                        Some(_) => return Err("`expectedBeatId` must be a string.".to_string()),
                    };
                    let expected_tree_sha256: Option<&str> = match args.get("expectedTreeSha256") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(raw)) => {
                            let trimmed = raw.trim();
                            if trimmed.is_empty() {
                                return Err(
                                    "`expectedTreeSha256` must not be empty or whitespace."
                                        .to_string(),
                                );
                            }
                            Some(trimmed)
                        }
                        Some(_) => {
                            return Err("`expectedTreeSha256` must be a string.".to_string())
                        }
                    };
                    let strategy_file = match args.get("file") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(s)) => Some(s.clone()),
                        Some(_) => return Err("`file` must be a string.".to_string()),
                    };
                    let strategy_elem = match args.get("elementId") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(s)) => Some(s.clone()),
                        Some(_) => return Err("`elementId` must be a string.".to_string()),
                    };
                    let include_shared_tokens = match args.get("includeSharedTokens") {
                        None | Some(Value::Null) => None,
                        Some(Value::Bool(b)) => Some(*b),
                        Some(_) => {
                            return Err("`includeSharedTokens` must be a boolean.".to_string())
                        }
                    };
                    let strategy = match args.get("strategy") {
                        None | Some(Value::Null) => {
                            if include_shared_tokens == Some(false) {
                                Some(crate::sessions::LiveDraftStrategyInput {
                                    kind: "upstream".to_string(),
                                    file: strategy_file.clone(),
                                    element_id: strategy_elem.clone(),
                                    preserve_head_props: None,
                                    component_name: None,
                                    include_shared_tokens: Some(false),
                                })
                            } else {
                                None
                            }
                        }
                        Some(Value::String(raw)) => {
                            let trimmed = raw.trim();
                            if trimmed.is_empty() {
                                return Err(
                                    "`strategy` must not be empty or whitespace.".to_string()
                                );
                            }
                            Some(crate::sessions::LiveDraftStrategyInput {
                                kind: trimmed.to_string(),
                                file: strategy_file.clone(),
                                element_id: strategy_elem.clone(),
                                preserve_head_props: None,
                                component_name: None,
                                include_shared_tokens,
                            })
                        }
                        Some(_) => {
                            return Err(
                                "`strategy` must be a string (\"upstream\", \"detach\", or \"fork\")."
                                    .to_string(),
                            )
                        }
                    };
                    let expected_main_tree_sha256 = match args.get("expectedMainTreeSha256") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(s)) => Some(s.as_str()),
                        Some(_) => {
                            return Err("`expectedMainTreeSha256` must be a string.".to_string())
                        }
                    };
                    let saved = store.live_draft_save_with_full_guards(
                        &sid,
                        Some(ref_name),
                        strategy.as_ref(),
                        allow_warnings,
                        allow_disk_overwrite,
                        true,
                        expected_beat_id,
                        expected_tree_sha256,
                        expected_main_tree_sha256,
                        &ctx.actor.name,
                        message,
                    )?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "saved": saved })))
                }
                "discard" => {
                    let expected_beat_id = match args.get("expectedBeatId") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim()),
                        Some(Value::String(_)) => {
                            return Err("`expectedBeatId` must not be empty.".to_string());
                        }
                        Some(_) => return Err("`expectedBeatId` must be a string.".to_string()),
                    };
                    let expected_tree_sha256 = match args
                        .get("expectedTreeSha256")
                        .or_else(|| args.get("expectedDraftTreeSha256"))
                    {
                        None | Some(Value::Null) => None,
                        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim()),
                        Some(Value::String(_)) => {
                            return Err("`expectedTreeSha256` must not be empty.".to_string());
                        }
                        Some(_) => return Err("`expectedTreeSha256` must be a string.".to_string()),
                    };
                    let res = store.live_draft_discard_checked(
                        &sid,
                        Some(ref_name),
                        expected_beat_id,
                        expected_tree_sha256,
                    )?;
                    Ok(ToolReply::json(&json!({ "ok": true, "sessionId": sid, "discarded": res })))
                }
                "status" => {
                    // Hydrate persisted Takes FIRST before reading DAG beats so both snapshots agree!
                    let draft = store.live_draft_manifest(&sid, Some(ref_name))?;
                    let dag = store.history_beats(&sid)?;
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "sessionId": sid,
                        "dag": dag,
                        "draft": draft,
                    })))
                }
                other => Err(format!("Unsupported dotwork_take action \"{other}\".")),
            }
        }
        "dotwork_kit" => {
            let action = str_arg("action")?;
            match action.as_str() {
                "list" => {
                    let items = dotwork_paperclip::kit_primitives();
                    Ok(ToolReply::json(&json!({ "ok": true, "primitives": items })))
                }
                "add" => {
                    let sid = str_arg("sessionId")?;
                    let name = str_arg("name")?;
                    let primitives: Vec<String> = name
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    let target = args
                        .get("target")
                        .and_then(Value::as_str)
                        .unwrap_or("html");
                    let targets = dotwork_paperclip::KitTarget::parse_list(target)?;
                    // P1.4: Strict boolean parsing on `dotwork_kit` `dryRun`!
                    let dry_run = match args.get("dryRun") {
                        None => false,
                        Some(Value::Bool(b)) => *b,
                        Some(_) => return Err("`dryRun` must be a boolean.".to_string()),
                    };
                    let existing_map = store
                        .list_pc_files(&sid)
                        .map(|(_, m)| m)
                        .unwrap_or_default();
                    let existing_token_file =
                        dotwork_paperclip::detect_workspace_token_file(&existing_map);
                    let plan = dotwork_paperclip::plan_kit_install(&dotwork_paperclip::KitInstallRequest {
                        primitives,
                        targets,
                        out_dir: args
                            .get("dir")
                            .and_then(Value::as_str)
                            .unwrap_or("pc/primitives")
                            .to_string(),
                        existing_token_file,
                    })?;
                    if !dry_run {
                        if let Some(ref token_content) = plan.token_file_content {
                            let tok_rel = plan
                                .token_file_path
                                .trim_start_matches('/')
                                .trim_start_matches("pc/");
                            let _ = store.write_pc_file_reconciled(
                                &sid,
                                tok_rel,
                                token_content,
                                ctx.actor.clone(),
                                None,
                                crate::reconciler::ConflictPolicy::LastWriteWins,
                            )?;
                        }
                        for f in &plan.files {
                            let rel = f.path.trim_start_matches('/').trim_start_matches("pc/");
                            if f.path.ends_with(".pc") {
                                let _ = store.write_pc_file_reconciled(
                                    &sid,
                                    rel,
                                    &f.content,
                                    ctx.actor.clone(),
                                    None,
                                    crate::reconciler::ConflictPolicy::LastWriteWins,
                                )?;
                            } else {
                                let _ = store.write_code_file_as_actor(
                                    &sid,
                                    rel,
                                    &f.content,
                                    &ctx.actor.id,
                                )?;
                            }
                        }
                    }
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "dryRun": dry_run,
                        "tokenFile": plan.token_file_path,
                        "updatedTokenFile": plan.token_file_content.is_some(),
                        "plannedFiles": plan.files.iter().map(|f| &f.path).collect::<Vec<_>>(),
                    })))
                }
                other => Err(format!("Unsupported dotwork_kit action \"{other}\".")),
            }
        }
        "dotwork_import_html" => {
            let html = args
                .get("html")
                .and_then(Value::as_str)
                .ok_or_else(|| "dotwork_import_html requires `html` in live session mode.".to_string())?;
            let sid = args.get("sessionId").and_then(Value::as_str);
            let component_name = args.get("component").and_then(Value::as_str).map(str::to_string);
            let mut opts = paperclip_html::import::ImportOptions::default();
            if let Some(c) = component_name {
                opts.component_name = Some(c);
            }
            let imported = paperclip_html::import::import_html_to_pc(html, &opts);
            let mut written_path: Option<String> = None;
            if let (Some(sid), Some(out_path)) = (sid, args.get("outPath").and_then(Value::as_str)) {
                let rel = out_path.trim_start_matches('/').trim_start_matches("pc/");
                store.write_pc_file_reconciled(
                    sid,
                    rel,
                    &imported.pc_source,
                    ctx.actor.clone(),
                    None,
                    crate::reconciler::ConflictPolicy::LastWriteWins,
                )?;
                written_path = Some(rel.to_string());
            }
            Ok(ToolReply::json(&json!({
                "ok": true,
                "componentName": imported.component_name,
                "pcSource": imported.pc_source,
                "writtenPath": written_path,
                "snappedTokens": imported.snapped_tokens,
            })))
        }
        "dotwork_point" => {
            let sid = str_arg("sessionId")?;
            let stops: Vec<crate::channel::AttentionStop> = if let Some(arr) = args.get("stops") {
                serde_json::from_value(arr.clone())
                    .map_err(|e| format!("Invalid dotwork_point stops: {e}"))?
            } else {
                let file = args.get("file").and_then(Value::as_str).map(str::to_string);
                let id = args
                    .get("nodeId")
                    .or_else(|| args.get("component"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let target = if let Some(id) = id {
                    crate::channel::TargetRef::Node {
                        file,
                        id,
                        instance: None,
                    }
                } else if let Some(file) = file {
                    crate::channel::TargetRef::File { file }
                } else {
                    return Err("dotwork_point requires `nodeId`, `component`, `file`, or `stops`.".to_string());
                };
                vec![crate::channel::AttentionStop {
                    target,
                    caption: args.get("label").and_then(Value::as_str).map(str::to_string),
                    preview: None,
                    select: Some(true),
                }]
            };
            let mcp_key = conn_id.unwrap_or(&mcp_agent_id);
            let ch_sid = store.ensure_mcp_channel_session_with_window(
                &sid,
                mcp_key,
                &mcp_client_name,
                crate::channel::ChannelPolicy::Owner,
                ctx.principal_kind,
                ctx.on_behalf_of.as_deref(),
                ctx.window_id.as_deref(),
            )?;
            let res = store.set_channel_pointer(
                &sid,
                &ch_sid,
                stops,
                crate::channel::PointerIntent::Show,
                None,
                None,
                None,
            )?;
            Ok(ToolReply::json(&json!({
                "ok": true,
                "sessionId": sid,
                "pointerId": res.pointer.id,
                "liveTargetWindows": res.live_target_windows,
                "stops": res.pointer.stops,
            })))
        }
        "dotwork_reply" => {
            let sid = str_arg("sessionId")?;
            let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
            match action {
                "list" => {
                    let threads = store.list_room_threads(&sid, Some(ThreadStatus::Open))?;
                    let thread_filter = args.get("threadId").and_then(Value::as_str);
                    let messages = store.list_room_messages(&sid, thread_filter)?;
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "sessionId": sid,
                        "threads": threads,
                        "messages": messages,
                    })))
                }
                "post" => {
                    let thread_id = args.get("threadId").and_then(Value::as_str).unwrap_or("main");
                    let text = str_arg("text")?;
                    // Never auto-resolve canvas pins on reply.
                    let msg = store.post_room_message(
                        &sid,
                        thread_id,
                        ctx.actor.clone(),
                        text,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    )?;
                    Ok(ToolReply::json(&json!({
                        "ok": true,
                        "sessionId": sid,
                        "threadId": thread_id,
                        "message": msg,
                    })))
                }
                "wait" => {
                    let since_id = args.get("sinceMessageId").and_then(Value::as_str);
                    let wait_ms = args
                        .get("waitMs")
                        .and_then(Value::as_u64)
                        .unwrap_or(15_000)
                        .min(18_000);
                    let res = store.wait_room_update(&sid, since_id, wait_ms).await?;
                    Ok(ToolReply::json(&res))
                }
                other => Err(format!("Unsupported dotwork_reply action \"{other}\".")),
            }
        }
        "feedback_submit" => {
            let allow_github = matches!(ctx.policy, ToolPolicy::Owner | ToolPolicy::Editor);
            let input = crate::feedback::SubmitFeedbackInput {
                message: str_arg("message")?,
                category: args.get("category").and_then(Value::as_str).map(str::to_string),
                source: Some(ctx.actor.id.clone()),
                session_id: args.get("sessionId").and_then(Value::as_str).map(str::to_string),
                project_title: args.get("projectTitle").and_then(Value::as_str).map(str::to_string),
                engine: args.get("engine").and_then(Value::as_str).map(str::to_string),
                selected_entity: args.get("selectedEntity").and_then(Value::as_str).map(str::to_string),
                context_text: args.get("contextText").and_then(Value::as_str).map(str::to_string),
                file_github_issue: allow_github
                    && args
                        .get("fileGithubIssue")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                github_repo: if allow_github {
                    args.get("githubRepo").and_then(Value::as_str).map(str::to_string)
                } else {
                    None
                },
            };
            let item = store.submit_feedback(input).await?;
            Ok(ToolReply::json(&json!({ "ok": true, "item": item })))
        }
        "feedback_list" => {
            let status = args
                .get("status")
                .and_then(Value::as_str)
                .and_then(crate::feedback::FeedbackStatus::parse_loose);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(30) as usize;
            let items = store.feedback().list(status, limit);
            Ok(ToolReply::json(&json!({
                "ok": true,
                "summary": store.feedback().summary_json(),
                "items": items,
            })))
        }
        "feedback_resolve" => {
            let id = str_arg("id")?;
            let status_raw = str_arg("status")?;
            let status = crate::feedback::FeedbackStatus::parse_loose(&status_raw)
                .ok_or_else(|| format!("Invalid status \"{status_raw}\""))?;
            let note = args
                .get("resolutionNote")
                .and_then(Value::as_str)
                .map(str::to_string);
            let mut item = store.feedback().update_status(&id, status, note)?;
            if args.get("fileGithubIssue").and_then(Value::as_bool).unwrap_or(false)
                && item.github_issue_url.is_none()
            {
                let fb = store.feedback().clone();
                let fb_id = id.clone();
                if let Ok(Ok(with_gh)) =
                    tokio::task::spawn_blocking(move || fb.file_github_issue(&fb_id, None)).await
                {
                    item = with_gh;
                }
            }
            Ok(ToolReply::json(&json!({ "ok": true, "item": item })))
        }
        other => Err(format!("Unknown MCP tool \"{other}\"")),
    }
}

