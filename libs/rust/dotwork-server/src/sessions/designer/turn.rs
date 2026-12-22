use super::super::*;

impl SessionStore {
    /// AND persist it to the Room thread so external MCP agents (`room_wait`) also wake immediately.
    pub fn steer_designer_turn(
        &self,
        session_id: &str,
        text: String,
        thread_id: Option<&str>,
    ) -> Result<Value, String> {
        let clean = text.trim().to_string();
        if clean.is_empty() {
            return Err("Steering message cannot be empty.".to_string());
        }
        let target_thread = thread_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(MAIN_THREAD_ID);

        let posted = self.post_room_message(
            session_id,
            target_thread,
            Actor::new("human:designer", ParticipantKind::Human, "Designer"),
            clean.clone(),
            None,
            None,
            Vec::new(),
            Vec::new(),
        )?;

        let (steered_active_turn, active_turn_id) = {
            let guard = self.active_turns.lock();
            if let Some(handle) = guard.get(session_id) {
                let sent = handle.steer_tx.send(clean.clone()).is_ok();
                (sent, Some(handle.turn_id.clone()))
            } else {
                (false, None)
            }
        };

        let rev = self
            .try_read_session(session_id)
            .map(|s| s.rev)
            .unwrap_or(0);
        self.emit(
            session_id,
            "agent_steered",
            rev,
            json!({
                "threadId": target_thread,
                "messageId": posted.id,
                "text": clean,
                "steeredActiveTurn": steered_active_turn,
                "activeTurnId": active_turn_id,
            }),
        );

        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "threadId": target_thread,
            "messageId": posted.id,
            "steeredActiveTurn": steered_active_turn,
            "activeTurnId": active_turn_id,
        }))
    }

    /// Cooperatively cancel any active built-in designer turn on `session_id`.
    /// Cancels LLM network waits immediately while never aborting mid-`reconcile_batch`.
    pub fn cancel_designer_turn(&self, session_id: &str) -> Result<Value, String> {
        let turn_id = {
            let guard = self.active_turns.lock();
            if let Some(handle) = guard.get(session_id) {
                handle.cancelled.store(true, Ordering::SeqCst);
                handle.cancel_notify.notify_waiters();
                Some(handle.turn_id.clone())
            } else {
                None
            }
        };
        let _ = self.cancel_shotgun(session_id, None, None);
        let rev = self
            .try_read_session(session_id)
            .map(|s| s.rev)
            .unwrap_or(0);
        if let Some(ref tid) = turn_id {
            self.emit(
                session_id,
                "designer_turn_cancelled",
                rev,
                json!({ "turnId": tid }),
            );
        }
        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "cancelled": turn_id.is_some(),
            "turnId": turn_id,
        }))
    }

    pub async fn designer_turn(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
    ) -> Result<(DesignerTurnOutput, Value), String> {
        let (outcome, snap) = self
            .designer_turn_with_options(session_id, prompt, frames_base64, None, None, None)
            .await?;
        Ok((
            DesignerTurnOutput {
                provider: outcome.provider,
                model: outcome.model,
                reply: outcome.reply,
                patch: outcome.patch,
            },
            snap,
        ))
    }

    /// Unified Chat turn supporting BOTH:
    /// 1. Full re-render / direction change from the project's immutable `sources/` (across ANY
    ///    engine — Brushwork, HTML/React, WGSL Skin — with real engine-streamed progress & full
    ///    undoable checkpointing).
    /// 2. Conversational parameter/role/scene refinements on active GPU Skin designs.
    pub async fn designer_turn_with_options(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
        mode: Option<&str>,
        explicit_style_id: Option<&str>,
        thread_id: Option<&str>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        self.designer_turn_with_run_settings(
            session_id,
            prompt,
            frames_base64,
            mode,
            explicit_style_id,
            thread_id,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn designer_turn_with_run_settings(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
        mode: Option<&str>,
        explicit_style_id: Option<&str>,
        thread_id: Option<&str>,
        run_settings: Option<ChatRunSettings>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        let now = now_epoch_ms();
        let (
            has_design,
            has_pc_files,
            has_sources,
            has_illustrated_sketch,
            last_assistant_invited_style,
            current_engine,
            last_style,
            target_scope,
        ) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let scope = s
                .focus
                .selected_layer_name
                .clone()
                .or_else(|| s.focus.active_state_label.clone())
                .or_else(|| s.active_design().map(|d| d.name.clone()))
                .or_else(|| Some(s.title.clone()));
            let has_ill = s
                .sources
                .iter()
                .any(|src| src.derived.iter().any(|d| d.kind == "illustration"));
            let invited = s
                .room
                .messages_for(Some(MAIN_THREAD_ID))
                .into_iter()
                .rev()
                .find(|m| m.actor.kind != ParticipantKind::Human)
                .is_some_and(|m| !m.quick_replies.is_empty() || m.text.trim_end().ends_with('?'));
            (
                s.active_design().is_some(),
                !s.pc_entries.is_empty(),
                !s.sources.is_empty(),
                has_ill,
                invited,
                s.engine.clone(),
                s.last_style_id.clone(),
                scope,
            )
        };

        let explicit_resynth = mode == Some("resynthesize") || explicit_style_id.is_some();
        let is_pure_dial = prompt_is_pure_dial_tweak(&prompt);
        let sketch_style_reply = has_illustrated_sketch
            && !is_pure_dial
            && (last_assistant_invited_style || prompt_requests_illustration_refinement(&prompt));
        let wants_resynth = explicit_resynth
            || (has_sources && !is_pure_dial && prompt_requests_resynthesis(&prompt))
            || sketch_style_reply
            || (!has_design
                && !has_pc_files
                && last_style.is_none()
                && !is_pure_dial
                && (has_sources || prompt_mentions_target_style(&prompt).is_some()));

        let short_label = truncate_label(&prompt, 42);

        if wants_resynth {
            let resolved_style = explicit_style_id
                .map(str::to_string)
                .or_else(|| prompt_mentions_target_style(&prompt))
                .or(last_style)
                .unwrap_or_else(|| match current_engine.as_deref() {
                    Some("html") => "html-card".to_string(),
                    Some("render-module") => "skin-currents".to_string(),
                    _ if !has_sources => "brushwork-abstract".to_string(),
                    _ => "brushwork-painting".to_string(),
                });

            self.set_agent_activity(
                session_id,
                "agent:chat",
                "Chat Designer",
                ParticipantActivity {
                    status: ActivityStatus::Thinking,
                    label: Some(format!("Re-rendering: {short_label}")),
                    target_scope,
                },
                Some(90_000),
            );

            // Persist user's prompt first so conversation order is always User -> AI
            let user_msg_rev = self
                .try_read_session(session_id)
                .map(|s| s.rev);
            let _ = self.append_conversation(
                session_id,
                "main",
                ConversationMessage {
                    id: format!("msg-u-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "user".to_string(),
                    author: "designer".to_string(),
                    text: prompt.clone(),
                    source_ids: Vec::new(),
                    pc_files_touched: Vec::new(),
                    rev: user_msg_rev,
                    style_id: Some(resolved_style.clone()),
                    quick_replies: Vec::new(),
                },
            );

            let cp_label = if prompt.trim().is_empty() {
                format!("Re-rendered {}", friendly_style_label(&resolved_style))
            } else {
                format!("Chat: {}", truncate_label(&prompt, 36))
            };
            let res = self
                .synthesize_style_with_options_and_label(
                    session_id,
                    &resolved_style,
                    "ai",
                    Some(prompt.clone()),
                    Some(cp_label),
                )
                .await;
            self.remove_presence(session_id, "agent:chat");

            let (synth, snap, cp_id) = res?;
            let reply = synth.summary.clone();
            let rev = snap.get("rev").and_then(Value::as_u64).unwrap_or(0);
            self.emit(
                session_id,
                "designer_turn",
                rev,
                json!({
                    "provider": "engine-synthesizer",
                    "model": resolved_style,
                    "reply": reply,
                    "patch": {},
                    "resynthesized": true,
                    "styleId": synth.style_id,
                    "engine": synth.engine,
                    "renderModuleId": synth.render_module_id,
                    "checkpointId": cp_id,
                    "quickReplies": synth.quick_replies,
                }),
            );
            return Ok((
                ChatTurnOutcome {
                    provider: "engine-synthesizer".to_string(),
                    model: synth.style_id.clone(),
                    reply,
                    patch: DesignerPatch::default(),
                    resynthesized: true,
                    style_id: Some(synth.style_id),
                    engine: Some(synth.engine),
                    render_module_id: synth.render_module_id,
                    checkpoint_id: Some(cp_id),
                    quick_replies: synth.quick_replies,
                    agent_steps: Vec::new(),
                },
                snap,
            ));
        }

        // Multi-step tool-calling Chat Agent loop (full parity with MCP: AST outline/mutate,
        // behavior.js read/write, style-matched paint_asset, live simulate_input / watch_motion,
        // structural staged variations, and knob patches).
        let use_agent_loop =
            mode == Some("agent") || (has_pc_files && mode != Some("patch"));
        if use_agent_loop {
            match self
                .run_chat_agent_loop(
                    session_id,
                    &prompt,
                    &frames_base64,
                    target_scope.clone(),
                    current_engine.clone(),
                    thread_id,
                    run_settings.as_ref(),
                )
                .await
            {
                Ok(res) => return Ok(res),
                Err(err) if !has_design => return Err(err),
                Err(_) => {
                    // Graceful fallback to legacy single-shot DesignerPatch for providers
                    // that don't implement `vision_json` on GPU Skin sessions.
                }
            }
        }

        let input = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let d = s.active_design().ok_or_else(|| {
                "Drop media onto the canvas or attach a source file first so I can synthesize or re-render from it."
                    .to_string()
            })?;
            let awareness = s.unified_presence_list(now);
            DesignerTurnInput {
                prompt: prompt.clone(),
                frames_base64,
                design_name: d.name.clone(),
                interface: d.interface.clone(),
                current_params: d.params.clone(),
                current_roles: d.roles.clone(),
                current_scene: d.scene.clone(),
                studio_focus: serde_json::to_value(&s.focus).ok(),
                awareness: serde_json::to_value(&awareness).ok(),
            }
        };

        self.set_agent_activity(
            session_id,
            "agent:chat",
            "Chat Designer",
            ParticipantActivity {
                status: ActivityStatus::Thinking,
                label: Some(short_label),
                target_scope,
            },
            Some(60_000),
        );

        let res = self.designer.turn(&input).await;
        self.remove_presence(session_id, "agent:chat");

        let output = res?;
        let cp_label = format!("Chat: {}", truncate_label(&prompt, 36));
        let (rev, snap, cp_id) = self.apply_designer_patch_with_label(
            session_id,
            &output.patch,
            &cp_label,
            &format!("{}:{}", output.provider, output.model),
        )?;
        // Persist both user prompt and designer reply inside the project's conversation log
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-u-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "user".to_string(),
                author: "designer".to_string(),
                text: prompt,
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
                quick_replies: Vec::new(),
            },
        );
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-a-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "assistant".to_string(),
                author: format!("{}:{}", output.provider, output.model),
                text: output.reply.clone(),
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
                quick_replies: Vec::new(),
            },
        );
        self.emit(
            session_id,
            "designer_turn",
            rev,
            json!({
                "provider": output.provider,
                "model": output.model,
                "reply": output.reply,
                "patch": output.patch,
                "resynthesized": false,
                "checkpointId": cp_id,
            }),
        );
        Ok((
            ChatTurnOutcome {
                provider: output.provider,
                model: output.model,
                reply: output.reply,
                patch: output.patch,
                resynthesized: false,
                style_id: None,
                engine: current_engine,
                render_module_id: snap
                    .get("renderModuleId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                checkpoint_id: cp_id,
                quick_replies: Vec::new(),
                agent_steps: Vec::new(),
            },
            snap,
        ))
    }
}
