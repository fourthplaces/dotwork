use super::*;

impl SessionStore {
    pub fn live_bridge(&self) -> &Arc<LiveStudioBridge> {
        &self.live_bridge
    }

    /// Observe live Studio focus/selection, collaborator awareness, staged variations, and latest canvas preview PNG.
    pub fn observe(&self, session_id: &str) -> Result<SessionObservation, String> {
        self.observe_for_window(session_id, None)
    }

    /// Observe live Studio state, strictly scoping focus & `live_studio_attached` to the
    /// live UI window eligible for `window_id` so headless/paired agents never read another
    /// bound window's active file, selection, or canvas.
    pub fn observe_for_window(
        &self,
        session_id: &str,
        window_id: Option<&str>,
    ) -> Result<SessionObservation, String> {
        let now = now_epoch_ms();
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let mut focus = s.focus.clone();
        let mut live_studio_attached = self.live_bridge.has_live_client(session_id);
        if s.roster.has_any_live_ui_session() {
            if let Some(sess) = s.roster.resolve_ui_session_for_caller(window_id) {
                live_studio_attached = self.live_bridge.has_client(session_id, &sess.session_id);
                if let Some(tab_focus) = s
                    .awareness
                    .active_list(now)
                    .into_iter()
                    .find(|p| p.id == sess.session_id)
                    .and_then(|p| p.focus)
                {
                    focus = tab_focus;
                }
                if let Some(pres) = sess.presence.as_ref() {
                    if let Some(ref doc) = pres.active_document {
                        let norm = Self::normalize_pc_focus_path(doc).unwrap_or_else(|| doc.clone());
                        focus.active_pc_path = Some(norm);
                    }
                    if !pres.selection.is_empty() {
                        focus.selected_entity_ids = pres.selection.clone();
                        focus.selected_entity_id = pres.selection.first().cloned();
                        focus.selected_layer_id = pres.selection.first().cloned();
                    }
                }
            } else {
                // Fail closed: live UI windows exist, but none belong to `window_id` (e.g. all
                // open tabs are bound to other agents or 2+ manual tabs are ambiguous).
                live_studio_attached = false;
                focus = StudioFocus::default();
            }
        }
        Ok(SessionObservation {
            snapshot: s.snapshot_json(),
            focus,
            awareness: s.unified_presence_list(now),
            staging: s.staging.clone(),
            preview_png: s.preview_png(),
            live_studio_attached,
        })
    }

    /// Upsert one participant's ephemeral presence on a session (never bumps `rev` or undo).
    /// Also syncs `Session.focus` when a `Human` participant publishes focus state, and optionally
    /// updates the cached `preview_png`.
    pub fn update_presence(
        &self,
        session_id: &str,
        presence: ParticipantPresence,
        preview_png: Option<Vec<u8>>,
    ) -> Result<Vec<ParticipantPresence>, String> {
        let now = now_epoch_ms();
        let (rev, list) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if presence.kind == ParticipantKind::Human {
                if let Some(ref focus) = presence.focus {
                    s.focus = focus.clone();
                }
            }
            if let Some(png) = preview_png {
                s.set_preview_png_silent(&png);
            }
            s.awareness.upsert(presence, now);
            (s.rev, s.unified_presence_list(now))
        };
        self.emit(
            session_id,
            "presence_changed",
            rev,
            json!({ "participants": list }),
        );
        Ok(list)
    }

    /// Remove a participant from a session's ephemeral awareness table (e.g. on WS disconnect).
    pub fn remove_presence(&self, session_id: &str, participant_id: &str) {
        let now = now_epoch_ms();
        let changed = {
            let mut guard = self.sessions.write();
            if let Some(s) = guard.get_mut(session_id) {
                let removed = s.awareness.remove(participant_id);
                let pruned = s.awareness.prune_expired(now);
                if removed || pruned {
                    if let Some(human_focus) = s.awareness.primary_human_focus(now).cloned() {
                        s.focus = human_focus;
                    }
                    Some((s.rev, s.unified_presence_list(now)))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((rev, list)) = changed {
            self.emit(
                session_id,
                "presence_changed",
                rev,
                json!({ "participants": list }),
            );
        }
    }

    /// Remove a connection-scoped presence entry (never drops sibling tabs or concurrent turns).
    pub fn remove_presence_connection(
        &self,
        session_id: &str,
        participant_id: &str,
        connection_id: Option<&str>,
    ) {
        let now = now_epoch_ms();
        let changed = {
            let mut guard = self.sessions.write();
            if let Some(s) = guard.get_mut(session_id) {
                let removed = s.awareness.remove_connection(participant_id, connection_id);
                let pruned = s.awareness.prune_expired(now);
                if removed || pruned {
                    if let Some(human_focus) = s.awareness.primary_human_focus(now).cloned() {
                        s.focus = human_focus;
                    }
                    Some((s.rev, s.unified_presence_list(now)))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((rev, list)) = changed {
            self.emit(
                session_id,
                "presence_changed",
                rev,
                json!({ "participants": list }),
            );
        }
    }

    /// Convenience helper for AI agents (built-in Chat, MCP callers, CLI tools) to publish live
    /// co-presence activity atomically under one lock without wiping existing canvas selection.
    pub fn set_agent_activity(
        &self,
        session_id: &str,
        agent_id: &str,
        name: &str,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        self.set_agent_activity_connection(session_id, agent_id, None, name, activity, ttl_ms);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_activity_connection(
        &self,
        session_id: &str,
        agent_id: &str,
        connection_id: Option<&str>,
        name: &str,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        let now = now_epoch_ms();
        let emitted = {
            let mut guard = self.sessions.write();
            guard.get_mut(session_id).map(|s| {
                s.awareness.patch_activity_connection(
                    agent_id,
                    connection_id,
                    ParticipantKind::Agent,
                    name.to_string(),
                    activity,
                    ttl_ms,
                    now,
                );
                (s.rev, s.unified_presence_list(now))
            })
        };
        if let Some((rev, list)) = emitted {
            self.emit(
                session_id,
                "presence_changed",
                rev,
                json!({ "participants": list }),
            );
        }
    }

    /// Unified multiplayer selection + activity publisher for AI agents — uses the EXACT same
    /// `ParticipantPresence` + `StudioFocus` + `presence_changed` seam as human collaborators.
    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_selection(
        &self,
        session_id: &str,
        agent_id: &str,
        name: &str,
        target_id: Option<String>,
        target_label: Option<String>,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        self.set_agent_selection_connection(
            session_id,
            agent_id,
            None,
            name,
            target_id,
            target_label,
            activity,
            ttl_ms,
        );
    }

    /// Normalize a `.pc` path (stripping leading `/`, `./`, or `pc/`) for cross-file Follow Mode.
    pub fn normalize_pc_focus_path(raw: &str) -> Option<String> {
        let trimmed = raw
            .trim()
            .trim_start_matches('/')
            .trim_start_matches("./")
            .trim_start_matches("pc/")
            .trim_start_matches("./");
        if trimmed.is_empty() || !trimmed.ends_with(".pc") {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    /// Resolve which `.pc` file in the session defines component `target_id` (or matches a `.pc` path).
    pub fn resolve_pc_file_for_target(&self, session_id: &str, target_id: &str) -> Option<String> {
        let tid = target_id.trim();
        if tid.is_empty() {
            return None;
        }
        if let Some(norm) = Self::normalize_pc_focus_path(tid) {
            return Some(norm);
        }
        let guard = self.sessions.read();
        let s = guard.get(session_id)?;
        let files = s.effective_pc_files();
        let needle_pub = format!("public component {tid}");
        let needle_priv = format!("component {tid}");
        for (path, src) in &files {
            if src.lines().any(|line| {
                let l = line.trim_start();
                let matches = |prefix: &str| {
                    l.strip_prefix(prefix).is_some_and(|rest| {
                        rest.is_empty()
                            || rest.starts_with(' ')
                            || rest.starts_with('{')
                            || rest.starts_with('(')
                    })
                };
                matches(&needle_pub) || matches(&needle_priv)
            }) {
                return Self::normalize_pc_focus_path(path);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_selection_connection(
        &self,
        session_id: &str,
        agent_id: &str,
        connection_id: Option<&str>,
        name: &str,
        target_id: Option<String>,
        target_label: Option<String>,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        self.set_agent_focus_connection(
            session_id,
            agent_id,
            connection_id,
            name,
            None,
            target_id,
            target_label,
            activity,
            ttl_ms,
        );
    }

    /// Unified multiplayer focus + file + selection publisher for AI agents — shares the exact
    /// same `ParticipantPresence` + `StudioFocus` + `presence_changed` plane as human collaborators
    /// so clicking an agent's avatar follows them across files, artboards, and edits seamlessly.
    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_focus_connection(
        &self,
        session_id: &str,
        agent_id: &str,
        connection_id: Option<&str>,
        name: &str,
        active_pc_path: Option<String>,
        target_id: Option<String>,
        target_label: Option<String>,
        activity: ParticipantActivity,
        ttl_ms: Option<u64>,
    ) {
        let resolved_pc_path = active_pc_path
            .as_deref()
            .and_then(Self::normalize_pc_focus_path)
            .or_else(|| {
                target_id
                    .as_deref()
                    .and_then(|tid| self.resolve_pc_file_for_target(session_id, tid))
            })
            .or_else(|| {
                if target_id.is_none() {
                    return None;
                }
                let now = now_epoch_ms();
                let guard = self.sessions.read();
                guard.get(session_id).and_then(|s| {
                    s.awareness
                        .active_list(now)
                        .into_iter()
                        .find(|p| p.id == agent_id)
                        .and_then(|p| p.focus)
                        .and_then(|f| f.active_pc_path)
                })
            });

        let focus = if target_id.is_some() || resolved_pc_path.is_some() {
            Some(StudioFocus {
                active_pc_path: resolved_pc_path,
                selected_layer_id: target_id.clone(),
                selected_entity_id: target_id.clone(),
                selected_layer_name: target_label.clone().or(target_id),
                ..StudioFocus::default()
            })
        } else {
            None
        };
        let presence = ParticipantPresence {
            id: agent_id.to_string(),
            connection_id: connection_id.map(str::to_string),
            kind: ParticipantKind::Agent,
            name: name.to_string(),
            focus,
            activity: Some(activity),
            updated_at_ms: now_epoch_ms(),
            ttl_ms,
        };
        let _ = self.update_presence(session_id, presence, None);
    }

    /// Retired unscoped broadcast helper (replaced by server-scoped `set_channel_pointer` on
    /// `WorkspaceChannel` so one requester never hijacks unrelated peers' screens).
    pub fn emit_stage_focus(&self, _session_id: &str, _target_id: &str, _label: Option<&str>) {}

    pub fn emit_stage_focus_with_path(
        &self,
        _session_id: &str,
        _target_id: &str,
        _label: Option<&str>,
        _active_pc_path: Option<&str>,
    ) {
        // Intentionally retired: forced cross-peer broadcast violates multiplayer isolation (E6).
        // Use `set_channel_pointer` so steering is strictly scoped to the asking principal/session.
    }

    /// Return the current active collaborator & agent presence list for a session.
    pub fn awareness(&self, session_id: &str) -> Result<Vec<ParticipantPresence>, String> {
        let now = now_epoch_ms();
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.unified_presence_list(now))
    }

    /// Capture live single frame, animation filmstrip, or driver sweep via attached Studio (with
    /// graceful single-frame fallback to cached `preview_png` when no live Studio is connected).
    pub async fn capture_visual(
        &self,
        session_id: &str,
        plan: &CapturePlan,
    ) -> Result<CaptureOutput, String> {
        self.capture_visual_for_window(session_id, None, plan).await
    }

    /// Capture live visual frames strictly from the live Studio tab eligible for `window_id`
    /// (falling back to headless/cached renderers rather than borrowing another agent's bound tab).
    pub async fn capture_visual_for_window(
        &self,
        session_id: &str,
        window_id: Option<&str>,
        plan: &CapturePlan,
    ) -> Result<CaptureOutput, String> {
        let (has_channel_ui, eligible_client_id) = {
            let guard = self.sessions.read();
            guard
                .get(session_id)
                .map(|s| {
                    let has_ui = s.roster.has_any_live_ui_session();
                    let eligible = if has_ui {
                        s.roster
                            .resolve_ui_session_for_caller(window_id)
                            .map(|sess| sess.session_id.clone())
                    } else {
                        None
                    };
                    (has_ui, eligible)
                })
                .unwrap_or((false, None))
        };
        let can_capture_live = if has_channel_ui {
            eligible_client_id
                .as_deref()
                .is_some_and(|cid| self.live_bridge.has_client(session_id, cid))
        } else {
            self.live_bridge.has_live_client(session_id)
        };
        if can_capture_live {
            if let Ok(out) = self
                .live_bridge
                .capture_for_client(
                    session_id,
                    eligible_client_id.as_deref(),
                    has_channel_ui,
                    plan,
                )
                .await
            {
                if let Some(first) = out.frames.first() {
                    if matches!(plan, CapturePlan::Single { preview_patch: None, .. }) {
                        let mut guard = self.sessions.write();
                        if let Some(s) = guard.get_mut(session_id) {
                            s.set_preview_png_silent(&first.png_bytes);
                        }
                    }
                }
                return Ok(out);
            }
        }
        // Pluggable remote/headless renderer fallback (e.g. offscreen wgpu or remote render worker).
        if let Some(ref renderer) = self.fallback_renderer {
            if let Ok(out) = renderer.capture(session_id, plan).await {
                return Ok(out);
            }
        }
        // Final fallback: return cached preview_png when available so offline/headless MCP calls still have eyes.
        let cached = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.preview_png()
        };
        if let Some(png) = cached {
            Ok(CaptureOutput {
                frames: vec![crate::filmstrip::CapturedFrame {
                    label: "cached".to_string(),
                    png_bytes: png.clone(),
                }],
                contact_sheet_png: Some(png),
                metrics: None,
                source: "cached-preview".to_string(),
            })
        } else {
            Err("No live Studio canvas attached and no cached preview available yet. Open this project in Dotwork Studio first.".to_string())
        }
    }

}
