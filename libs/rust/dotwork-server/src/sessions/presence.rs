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
    ///
    /// Gate G12 (Surface #9): projects staged variations through [`crate::projection::SessionProjection`]
    /// for the public/default reader so private proposals NEVER leak via `observe_for_window` or MCP!
    pub fn observe_for_window(
        &self,
        session_id: &str,
        window_id: Option<&str>,
    ) -> Result<SessionObservation, String> {
        let reader = self.public_reader_context(session_id)?;
        self.observe_for_window_as_reader(session_id, window_id, &reader)
    }

    /// Reader-authorized observation of live Studio state (Contract 4.2, Surface #9).
    pub fn observe_for_window_as_reader(
        &self,
        session_id: &str,
        window_id: Option<&str>,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<SessionObservation, String> {
        let now = now_epoch_ms();
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let mut focus = s.focus.clone();
        let mut live_studio_attached = self.live_bridge.has_live_client(session_id);
        {
            let roster = s.roster.read();
            if roster.has_any_live_ui_session() {
                if let Some(sess) = roster.resolve_ui_session_for_caller(window_id) {
                    live_studio_attached = self.live_bridge.has_client(session_id, &sess.session_id);
                    if let Some(tab_focus) = roster.participant_focus(&sess.session_id, now) {
                        focus = tab_focus;
                    }
                    if let Some(pres) = sess.presence.as_ref() {
                        if let Some(ref doc) = pres.active_document {
                            let norm =
                                Self::normalize_pc_focus_path(doc).unwrap_or_else(|| doc.clone());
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
        }
        let projected_staging = crate::projection::SessionProjection::new(s, reader).staging();
        Ok(SessionObservation {
            snapshot: s.snapshot_json(),
            focus,
            awareness: s.unified_presence_list(now),
            staging: projected_staging,
            preview_png: s.preview_png(),
            live_studio_attached,
        })
    }

    /// Broadcast a unified roster upsert across BOTH transports:
    /// 1. Canonical `/channel` (`participant_joined` when new + 60Hz Volatile Lane `presence_volatile`)
    /// 2. Legacy `/ws` (`presence_changed`)
    fn emit_unified_presence_upsert(
        &self,
        session_id: &str,
        rev: u64,
        upserted: crate::channel::UpsertedPresence,
        roster_snapshot: Vec<crate::channel::ParticipantSession>,
        legacy_list: Vec<ParticipantPresence>,
    ) {
        if upserted.joined {
            self.emit_ephemeral(
                session_id,
                "participant_joined",
                rev,
                json!({
                    "session": upserted.session,
                    "roster": roster_snapshot,
                }),
            );
        }
        if let Some(frame) = upserted.frame {
            self.emit_volatile(
                session_id,
                "presence_volatile",
                rev,
                json!({ "frame": frame }),
            );
        }
        let lean_list: Vec<ParticipantPresence> =
            legacy_list.into_iter().map(|p| p.lean_snapshot()).collect();
        self.emit_ephemeral(
            session_id,
            "presence_changed",
            rev,
            json!({ "participants": lean_list }),
        );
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
        let needs_session_write = preview_png.is_some()
            || (presence.kind == ParticipantKind::Human && presence.focus.is_some());
        let (rev, upserted, roster_snapshot, list) = if needs_session_write {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if presence.kind == ParticipantKind::Human {
                if let Some(ref focus) = presence.focus {
                    s.focus = focus.clone();
                }
            }
            if let Some(png) = preview_png {
                s.set_runtime_preview_png("public", crate::history_engine::MAIN_REF, &png);
            }
            let roster = s.roster.get_mut();
            let upserted = roster.upsert_participant_presence(presence, now);
            let roster_snapshot = if upserted.joined {
                roster.list()
            } else {
                Vec::new()
            };
            let list = roster.to_participant_presences(now);
            (s.rev, upserted, roster_snapshot, list)
        } else {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let mut roster = s.roster.write();
            let upserted = roster.upsert_participant_presence(presence, now);
            let roster_snapshot = if upserted.joined {
                roster.list()
            } else {
                Vec::new()
            };
            let list = roster.to_participant_presences(now);
            (s.rev, upserted, roster_snapshot, list)
        };
        self.emit_unified_presence_upsert(session_id, rev, upserted, roster_snapshot, list.clone());
        Ok(list)
    }

    /// Remove a participant from a session's ephemeral awareness table (e.g. on WS disconnect).
    pub fn remove_presence(&self, session_id: &str, participant_id: &str) {
        let now = now_epoch_ms();
        let changed = {
            if let Some(mut s) = self.try_write_session(session_id) {
                let roster = s.roster.get_mut();
                let removed = roster.remove_participant(participant_id);
                let pruned = !roster.prune_expired(now).is_empty();
                if removed || pruned {
                    let human_focus = roster.primary_human_focus(now);
                    let list = roster.list();
                    let unified: Vec<ParticipantPresence> = roster
                        .to_participant_presences(now)
                        .into_iter()
                        .map(|p| p.lean_snapshot())
                        .collect();
                    if let Some(hf) = human_focus {
                        s.focus = hf;
                    }
                    Some((s.rev, list, unified))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((rev, roster_snapshot, list)) = changed {
            self.emit_ephemeral(
                session_id,
                "participant_left",
                rev,
                json!({
                    "sessionId": participant_id,
                    "roster": roster_snapshot,
                }),
            );
            self.emit_ephemeral(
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
            if let Some(mut s) = self.try_write_session(session_id) {
                let roster = s.roster.get_mut();
                let removed = roster.remove_participant_connection(participant_id, connection_id);
                let pruned = !roster.prune_expired(now).is_empty();
                if removed || pruned {
                    let human_focus = roster.primary_human_focus(now);
                    let list = roster.list();
                    let unified: Vec<ParticipantPresence> = roster
                        .to_participant_presences(now)
                        .into_iter()
                        .map(|p| p.lean_snapshot())
                        .collect();
                    if let Some(hf) = human_focus {
                        s.focus = hf;
                    }
                    Some((s.rev, list, unified))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((rev, roster_snapshot, list)) = changed {
            self.emit_ephemeral(
                session_id,
                "participant_left",
                rev,
                json!({
                    "sessionId": participant_id,
                    "roster": roster_snapshot,
                }),
            );
            self.emit_ephemeral(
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
            self.try_read_session(session_id).map(|s| {
                let mut roster = s.roster.write();
                let upserted = roster.patch_participant_activity(
                    agent_id,
                    connection_id,
                    ParticipantKind::Agent,
                    name.to_string(),
                    activity,
                    ttl_ms,
                    now,
                );
                let roster_snapshot = if upserted.joined {
                    roster.list()
                } else {
                    Vec::new()
                };
                let list = roster.to_participant_presences(now);
                (s.rev, upserted, roster_snapshot, list)
            })
        };
        if let Some((rev, upserted, roster_snapshot, list)) = emitted {
            self.emit_unified_presence_upsert(session_id, rev, upserted, roster_snapshot, list);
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
        let s = self.try_read_session(session_id)?;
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

    /// Resolve a world-space canvas cursor `[x, y]` for a component/node target without needing
    /// any extra LLM tokens:
    /// 1. Live Studio bounding boxes (`s.focus.rects[target_id]`, handling both world-pixel boxes
    ///    and normalized `0..1` stage rects when `viewport` is known).
    /// 2. Parsed `@frame(x, y, width, height)` annotation on `component <target_id>` in `.pc`.
    /// 3. Existing agent cursor if still on the same `.pc` file.
    pub fn resolve_target_cursor_point(
        &self,
        session_id: &str,
        target_id: Option<&str>,
        resolved_pc_path: Option<&str>,
    ) -> Option<[f64; 2]> {
        let tid = target_id?.trim();
        if tid.is_empty() {
            return None;
        }
        let s = self.try_read_session(session_id)?;

        // 1. Live Studio `focus.rects` (exact rendered bounding box for entities, layers, artboards).
        let rect_lookup = s.focus.rects.get(tid).or_else(|| {
            // Also check `pc:ComponentName` or trailing segment match if `tid` is a bare component name.
            s.focus.rects.iter().find_map(|(k, v)| {
                let tail = k.rsplit(':').next().unwrap_or(k);
                (k == tid || tail == tid).then_some(v)
            })
        });
        if let Some(rect) = rect_lookup {
            let x = rect.get("x").and_then(Value::as_f64);
            let y = rect.get("y").and_then(Value::as_f64);
            let w = rect
                .get("w")
                .or_else(|| rect.get("width"))
                .and_then(Value::as_f64);
            let h = rect
                .get("h")
                .or_else(|| rect.get("height"))
                .and_then(Value::as_f64);
            if let (Some(x), Some(y), Some(w), Some(h)) = (x, y, w, h) {
                if x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() {
                    let is_normalized =
                        (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && w <= 1.0 && h <= 1.0;
                    if is_normalized {
                        if let Some(vp) = s.focus.viewport.as_ref() {
                            let vw = vp.get("width").and_then(Value::as_f64).unwrap_or(0.0);
                            let vh = vp.get("height").and_then(Value::as_f64).unwrap_or(0.0);
                            if vw > 1.0 && vh > 1.0 {
                                return Some([(x + w * 0.5) * vw, (y + h * 0.25) * vh]);
                            }
                        }
                    }
                    return Some([x + w * 0.5, y + h * 0.25]);
                }
            }
        }

        // 2. Parsed `@frame(x, y, width, height)` directly from session `.pc` files.
        let files = s.effective_pc_files();
        let target_norm = resolved_pc_path.and_then(Self::normalize_pc_focus_path);
        for (path, src) in &files {
            if let Some(ref want) = target_norm {
                let norm = Self::normalize_pc_focus_path(path);
                if norm.as_deref() != Some(want.as_str()) {
                    continue;
                }
            }
            if !src.contains(tid) {
                continue;
            }
            let Ok(doc) = paperclip::parse_document(src, path) else {
                continue;
            };
            for comp in &doc.components {
                if comp.name == tid {
                    if let Some(ann) = comp.doc.as_ref().and_then(|d| d.annotation("frame")) {
                        let get = |k: &str, default: f64| -> f64 {
                            ann.args
                                .iter()
                                .find(|a| a.name.as_deref() == Some(k))
                                .and_then(|a| a.value.as_f64())
                                .unwrap_or(default)
                        };
                        let fx = get("x", 40.0);
                        let fy = get("y", 40.0);
                        let fw = get("width", 400.0).max(80.0);
                        let fh = get("height", 300.0).max(60.0);
                        return Some([fx + fw * 0.5, fy + fh * 0.22]);
                    }
                }
            }
        }
        None
    }

    /// Publish an AI agent's live canvas cursor + focus + activity onto the unified presence plane.
    /// Used by parallel Swarm/Shotgun workers and explicit pointing helpers so agents visibly glide
    /// across their target artboards without bumping document rev or undo history.
    #[allow(clippy::too_many_arguments)]
    pub fn set_agent_cursor_connection(
        &self,
        session_id: &str,
        agent_id: &str,
        connection_id: Option<&str>,
        name: &str,
        active_pc_path: Option<String>,
        target_id: Option<String>,
        target_label: Option<String>,
        cursor: Option<[f64; 2]>,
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
            });
        let resolved_cursor = cursor.or_else(|| {
            self.resolve_target_cursor_point(
                session_id,
                target_id.as_deref(),
                resolved_pc_path.as_deref(),
            )
        });
        let focus = if target_id.is_some()
            || resolved_pc_path.is_some()
            || resolved_cursor.is_some()
        {
            Some(StudioFocus {
                active_pc_path: resolved_pc_path,
                selected_layer_id: target_id.clone(),
                selected_entity_id: target_id.clone(),
                selected_layer_name: target_label.clone().or(target_id),
                cursor: resolved_cursor,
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
                self.try_read_session(session_id).and_then(|s| {
                    s.roster
                        .read()
                        .participant_focus(agent_id, now)
                        .and_then(|f| f.active_pc_path)
                })
            });

        let resolved_cursor = if target_id.is_none() && resolved_pc_path.is_none() {
            None
        } else {
            self.resolve_target_cursor_point(
                session_id,
                target_id.as_deref(),
                resolved_pc_path.as_deref(),
            )
            .or_else(|| {
                let now = now_epoch_ms();
                self.try_read_session(session_id).and_then(|s| {
                    s.roster
                        .read()
                        .participant_focus(agent_id, now)
                        .filter(|f| {
                            f.active_pc_path.is_none()
                                || resolved_pc_path.is_none()
                                || f.active_pc_path == resolved_pc_path
                        })
                        .and_then(|f| f.cursor)
                })
            })
        };

        let focus = if target_id.is_some()
            || resolved_pc_path.is_some()
            || resolved_cursor.is_some()
        {
            Some(StudioFocus {
                active_pc_path: resolved_pc_path,
                selected_layer_id: target_id.clone(),
                selected_entity_id: target_id.clone(),
                selected_layer_name: target_label.clone().or(target_id),
                cursor: resolved_cursor,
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
        let guard = self.read_session(session_id)?;
        let s = &*guard;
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
            self.try_read_session(session_id)
                .map(|s| {
                    let roster = s.roster.read();
                    let has_ui = roster.has_any_live_ui_session();
                    let eligible = if has_ui {
                        roster
                            .resolve_ui_session_for_caller(window_id)
                            .map(|sess| sess.session_id.clone())
                    } else {
                        None
                    };
                    (has_ui, eligible)
                })
                .unwrap_or((false, None))
        };
        let has_pc_overrides = plan.has_pc_overrides();
        let can_capture_live = !has_pc_overrides
            && if has_channel_ui {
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
                    if matches!(
                        plan,
                        CapturePlan::Single {
                            preview_patch: None,
                            ..
                        }
                    ) && !has_pc_overrides
                    {
                        if let Some(s) = self.try_read_session(session_id) {
                            s.set_runtime_preview_png(
                                "public",
                                crate::history_engine::MAIN_REF,
                                &first.png_bytes,
                            );
                        }
                    }
                }
                return Ok(out);
            }
        }
        // Pluggable remote/headless renderer fallback (e.g. offscreen wgpu or test renderer).
        if let Some(ref renderer) = self.fallback_renderer {
            if let Ok(out) = renderer.capture(session_id, plan).await {
                return Ok(out);
            }
        }
        // Isolated loopback headless Chrome HTML fallback for Paperclip `target html` sessions
        // (supports uncommitted candidate `pc_overrides` without touching committed session state).
        if let Ok(Some(out)) = self
            .render_pc_html_headless_loopback(session_id, plan.pc_overrides())
            .await
        {
            return Ok(out);
        }
        // Invariant I3: NEVER fall back to stale `cached-preview` for uncommitted candidate edits.
        if has_pc_overrides {
            return Err(
                "Candidate visual capture unavailable (no headless renderer or Chrome binary available for uncommitted pc_overrides)."
                    .to_string(),
            );
        }
        // Final fallback: return cached preview_png when available so offline/headless MCP calls still have eyes.
        let cached = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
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
                layout_report: None,
            })
        } else {
            Err("No live Studio canvas attached and no cached preview available yet. Open this project in Dotwork Studio first.".to_string())
        }
    }

    async fn render_pc_html_headless_loopback(
        &self,
        session_id: &str,
        pc_overrides: Option<&BTreeMap<String, String>>,
    ) -> Result<Option<CaptureOutput>, String> {
        let Some(chrome) = discover_headless_chrome_bin() else {
            return Ok(None);
        };
        let (entry_path, mut pc_files, session_root_dir) = {
            let Some(s) = self.try_read_session(session_id) else {
                return Ok(None);
            };
            let files = s.workspace.text_map_under("pc/");
            let entry = s
                .pc_entries
                .iter()
                .find(|e| e.active && e.target.eq_ignore_ascii_case("html"))
                .or_else(|| s.pc_entries.iter().find(|e| e.target.eq_ignore_ascii_case("html")))
                .map(|e| e.path.clone());
            let root_dir = s.source_path.as_ref().and_then(|p| {
                if p.is_dir() {
                    Some(p.clone())
                } else {
                    p.parent().map(|pp| pp.to_path_buf())
                }
            });
            (entry, files, root_dir)
        };
        let mut target_entry = entry_path;
        if let Some(overrides) = pc_overrides {
            for (k, v) in overrides {
                let rel = k.trim_start_matches('/').trim_start_matches("pc/").to_string();
                if !rel.is_empty() && !rel.contains("..") {
                    if target_entry.is_none() {
                        target_entry = Some(rel.clone());
                    }
                    pc_files.insert(rel, v.clone());
                }
            }
        }
        let Some(entry) = target_entry else {
            return Ok(None);
        };
        let loader = paperclip::MemoryFileLoader { files: pc_files };
        let Ok(graph) = paperclip::PcGraph::load(&entry, &loader) else {
            return Ok(None);
        };
        let Ok(doc) = graph.entry_doc() else {
            return Ok(None);
        };
        if doc.target.as_deref().unwrap_or("html") != "html" {
            return Ok(None);
        }
        let Ok(lowered) = paperclip_html::lower_html_css(&graph) else {
            return Ok(None);
        };
        let cases = paperclip::enumerate_document_matrix(
            &graph,
            &entry,
            &paperclip::MatrixOptions::default(),
        );
        if cases.is_empty() {
            return Ok(None);
        }
        let (mut html_doc, sheet_w, sheet_h) =
            paperclip_html::emit_html_matrix_sheet(&lowered, &cases, &entry);

        let is_candidate = pc_overrides.is_some_and(|m| !m.is_empty());
        let tmp_dir = tempfile::tempdir().map_err(|e| format!("capture tempdir: {e}"))?;

        // Bundle any mounted custom web engines via `oxc` + `surface-runtime.js` for parity with CLI `visual_matrix.rs`.
        let (has_custom_engines, bundle_errors) = if let Some(ref root) = session_root_dir {
            prepare_server_matrix_custom_engines(root, &lowered, tmp_dir.path(), &mut html_doc)
        } else {
            (false, Vec::new())
        };
        std::fs::write(tmp_dir.path().join("matrix.html"), html_doc.as_bytes())
            .map_err(|e| format!("write matrix.html: {e}"))?;

        // Serve `tmp_dir` over an ephemeral loopback listener (zero `file://`, zero cross-file bypass).
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("bind loopback capture server: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("loopback local_addr: {e}"))?;
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let serve_root = tmp_dir.path().to_path_buf();
        let srv_handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    accept_res = listener.accept() => {
                        let Ok((mut sock, _)) = accept_res else { break };
                        let root = serve_root.clone();
                        tokio::spawn(async move {
                            use tokio::io::{AsyncReadExt, AsyncWriteExt};
                            let mut req_buf = [0u8; 2048];
                            let n = tokio::time::timeout(
                                std::time::Duration::from_secs(3),
                                sock.read(&mut req_buf),
                            )
                            .await
                            .ok()
                            .and_then(|r| r.ok())
                            .unwrap_or(0);
                            if n == 0 {
                                let _ = sock.shutdown().await;
                                return;
                            }
                            let req_str = String::from_utf8_lossy(&req_buf[..n]);
                            let raw_path = req_str
                                .lines()
                                .next()
                                .and_then(|l| l.split_whitespace().nth(1))
                                .unwrap_or("/matrix.html");
                            let clean = raw_path
                                .split('?')
                                .next()
                                .unwrap_or("/matrix.html")
                                .trim_start_matches('/');
                            let clean = if clean.is_empty() { "matrix.html" } else { clean };
                            if clean.contains("..") {
                                let _ = sock
                                    .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                    .await;
                                let _ = sock.shutdown().await;
                                return;
                            }
                            let file_path = root.join(clean);
                            if let Ok(body) = tokio::fs::read(&file_path).await {
                                let mime = if clean.ends_with(".js") || clean.ends_with(".mjs") {
                                    "application/javascript; charset=utf-8"
                                } else if clean.ends_with(".json") {
                                    "application/json; charset=utf-8"
                                } else if clean.ends_with(".css") {
                                    "text/css; charset=utf-8"
                                } else {
                                    "text/html; charset=utf-8"
                                };
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = sock.write_all(hdr.as_bytes()).await;
                                let _ = sock.write_all(&body).await;
                            } else {
                                let _ = sock
                                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                    .await;
                            }
                            let _ = sock.shutdown().await;
                        });
                    }
                }
            }
        });

        let url = format!("http://{addr}/matrix.html");
        let source = if is_candidate {
            "headless-chrome-candidate"
        } else {
            "headless-chrome"
        };

        // Fast path (T64 Wave 2): render in an isolated BrowserContext on the warm persistent
        // Chrome CDP pool (1 page load -> both JSON oracle reports + PNG in ~100-180ms).
        let cdp_req = crate::cdp_pool::CdpRenderRequest::new(
            url.clone(),
            sheet_w as u32,
            sheet_h as u32,
            has_custom_engines,
        );
        if let Ok(Some(cdp_out)) = self.cdp_pool.render(&cdp_req).await {
            let _ = shutdown_tx.send(());
            let _ = srv_handle.await;
            let layout_report = merge_engine_into_layout_report(
                cdp_out.matrix_report,
                cdp_out.engine_report,
                has_custom_engines,
                &bundle_errors,
            );
            return Ok(Some(CaptureOutput {
                frames: vec![crate::filmstrip::CapturedFrame {
                    label: if is_candidate {
                        "candidate".to_string()
                    } else {
                        "matrix".to_string()
                    },
                    png_bytes: cdp_out.png_bytes.clone(),
                }],
                contact_sheet_png: Some(cdp_out.png_bytes),
                metrics: None,
                source: source.to_string(),
                layout_report,
            }));
        }

        // Resilient fallback: one-shot headless Chrome CLI (`--dump-dom` + `--screenshot`)
        // when CDP fails to connect on unusual sandboxed hosts.
        let profile_dir = tmp_dir.path().join("chrome-profile");
        let out_png = tmp_dir.path().join("capture.png");

        let mut base_chrome_args: Vec<String> = vec![
            "--headless=new".to_string(),
            "--no-first-run".to_string(),
            "--no-default-browser-check".to_string(),
            format!("--virtual-time-budget={}", if has_custom_engines { 1600 } else { 1200 }),
            format!("--user-data-dir={}", profile_dir.display()),
            format!("--window-size={sheet_w},{sheet_h}"),
        ];
        if has_custom_engines {
            base_chrome_args.extend([
                "--enable-webgl".to_string(),
                "--use-gl=angle".to_string(),
                "--use-angle=swiftshader-webgl".to_string(),
                "--enable-unsafe-swiftshader".to_string(),
            ]);
        } else {
            base_chrome_args.push("--disable-gpu".to_string());
        }

        // 1. Capture live browser DOM layout & custom-engine sentinel (`#dw-matrix-report` + `#dw-engine-report`) over loopback (8s timeout).
        let mut dump_cmd = tokio::process::Command::new(&chrome);
        dump_cmd
            .args(&base_chrome_args)
            .args(["--dump-dom", &url])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        let (dom_rep, dom_eng) = match tokio::time::timeout(
            std::time::Duration::from_secs(8),
            dump_cmd.output(),
        )
        .await
        {
            Ok(Ok(out)) if out.status.success() => {
                let dom = String::from_utf8_lossy(&out.stdout);
                (
                    extract_matrix_report_json_from_dom(&dom),
                    extract_dom_json_script(&dom, "dw-engine-report"),
                )
            }
            _ => (None, None),
        };
        let layout_report = merge_engine_into_layout_report(
            dom_rep,
            dom_eng,
            has_custom_engines,
            &bundle_errors,
        );

        // 2. Capture crisp real-browser PNG contact sheet over loopback (8s timeout).
        let mut cmd = tokio::process::Command::new(&chrome);
        cmd.args(&base_chrome_args)
            .args([&format!("--screenshot={}", out_png.display()), &url])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);

        let run_res = tokio::time::timeout(std::time::Duration::from_secs(8), cmd.status()).await;
        let _ = shutdown_tx.send(());
        let _ = srv_handle.await;

        let Ok(Ok(status)) = run_res else {
            return Ok(None);
        };
        if !status.success() || !out_png.is_file() {
            return Ok(None);
        }
        let png = std::fs::read(&out_png).map_err(|e| format!("read capture png: {e}"))?;
        Ok(Some(CaptureOutput {
            frames: vec![crate::filmstrip::CapturedFrame {
                label: if is_candidate { "candidate".to_string() } else { "matrix".to_string() },
                png_bytes: png.clone(),
            }],
            contact_sheet_png: Some(png),
            metrics: None,
            source: source.to_string(),
            layout_report,
        }))
    }
}

fn merge_engine_into_layout_report(
    mut rep: Option<Value>,
    eng: Option<Value>,
    has_custom_engines: bool,
    bundle_errors: &[Value],
) -> Option<Value> {
    if has_custom_engines || !bundle_errors.is_empty() || eng.is_some() {
        let eng_passed = eng
            .as_ref()
            .and_then(|e| e.get("passed").and_then(|v| v.as_bool()))
            .unwrap_or(!has_custom_engines)
            && bundle_errors.is_empty();
        if rep.is_none() && (!eng_passed || !bundle_errors.is_empty() || eng.is_some()) {
            rep = Some(json!({
                "failedCount": if eng_passed { 0 } else { 1 },
            }));
        }
        if let Some(Value::Object(ref mut map)) = rep {
            if let Some(e) = eng {
                map.insert("engineReport".to_string(), e);
            }
            if !bundle_errors.is_empty() {
                map.insert("engineBundleErrors".to_string(), json!(bundle_errors));
            }
            if !eng_passed {
                let prev = map.get("failedCount").and_then(|v| v.as_u64()).unwrap_or(0);
                map.insert("failedCount".to_string(), json!(prev.max(1)));
            }
        }
    }
    rep
}

fn extract_matrix_report_json_from_dom(dom: &str) -> Option<Value> {
    extract_dom_json_script(dom, "dw-matrix-report")
}

fn extract_dom_json_script(dom: &str, script_id: &str) -> Option<Value> {
    let marker = format!("id=\"{script_id}\"");
    let idx = dom.find(&marker)?;
    let after_open = dom[idx..].find('>')? + idx + 1;
    let end = dom[after_open..].find("</script>")? + after_open;
    serde_json::from_str::<Value>(dom[after_open..end].trim()).ok()
}

fn collect_server_mounted_custom_engines(
    node: &paperclip_html::HtmlNode,
    out: &mut BTreeMap<String, String>,
) {
    match node {
        paperclip_html::HtmlNode::MountedTarget {
            target,
            source_file,
            children,
            ..
        } => {
            if !matches!(target.as_str(), "dotwork/skin" | "dotwork/brushwork" | "html") {
                out.entry(target.clone())
                    .or_insert_with(|| source_file.clone());
            }
            for ch in children {
                collect_server_mounted_custom_engines(ch, out);
            }
        }
        paperclip_html::HtmlNode::Element { children, .. } => {
            for ch in children {
                collect_server_mounted_custom_engines(ch, out);
            }
        }
        _ => {}
    }
}

fn prepare_server_matrix_custom_engines(
    root: &Path,
    lowered: &paperclip_html::HtmlCssOutput,
    tmp_dir: &Path,
    html_doc: &mut String,
) -> (bool, Vec<Value>) {
    let mut targets = BTreeMap::new();
    for comp in &lowered.components {
        collect_server_mounted_custom_engines(&comp.root, &mut targets);
    }
    if targets.is_empty() {
        return (false, Vec::new());
    }

    let engines_out_dir = tmp_dir.join("engines");
    let _ = std::fs::create_dir_all(&engines_out_dir);
    let mut bundle_errors = Vec::new();
    let mut manifest_engines = serde_json::Map::new();

    for (target_id, source_file) in &targets {
        let scene_path = root.join(source_file);
        let Some(engine_dir) = scene_path.parent() else {
            continue;
        };
        let entry_name = ["engine.ts", "engine.tsx", "engine.js", "engine.mjs"]
            .into_iter()
            .find(|name| engine_dir.join(name).is_file());
        let Some(entry_name) = entry_name else {
            continue;
        };
        let mut engine_files = BTreeMap::new();
        if let Ok(entries) = std::fs::read_dir(engine_dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_file() {
                    if let (Some(fname), Ok(content)) = (
                        p.file_name().and_then(|s| s.to_str()),
                        std::fs::read_to_string(&p),
                    ) {
                        if matches!(
                            p.extension().and_then(|e| e.to_str()),
                            Some("ts" | "tsx" | "js" | "mjs" | "json" | "glsl" | "wgsl")
                        ) {
                            engine_files.insert(fname.to_string(), content);
                        }
                    }
                }
            }
        }
        let bundled = dotwork_compiler::code_bundler::bundle_code_entry(
            &engine_files,
            entry_name,
            dotwork_compiler::code_bundler::BundleTarget::WebEsm,
        );
        let rel_engine = engine_dir
            .join(entry_name)
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| entry_name.to_string());
        if !bundled.ok {
            for d in bundled.diagnostics {
                bundle_errors.push(json!({
                    "target": target_id,
                    "phase": "bundle",
                    "file": d.file.unwrap_or_else(|| rel_engine.clone()),
                    "line": d.line,
                    "column": d.column,
                    "message": d.message,
                }));
            }
            continue;
        }
        let slug: String = target_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let out_js = engines_out_dir.join(format!("{slug}.mjs"));
        if std::fs::write(&out_js, &bundled.js).is_ok() {
            manifest_engines.insert(
                target_id.clone(),
                json!({
                    "url": format!("./engines/{slug}.mjs"),
                    "sourceFile": rel_engine,
                }),
            );
        }
    }

    if manifest_engines.is_empty() && bundle_errors.is_empty() {
        return (false, Vec::new());
    }

    let runtime_js = include_str!("../../assets/surface-runtime.js");
    let _ = std::fs::write(tmp_dir.join("surface-runtime.js"), runtime_js);
    let manifest_json = serde_json::to_string(&json!({ "engines": manifest_engines }))
        .unwrap_or_else(|_| "{\"engines\":{}}".to_string());
    let inject = format!(
        "\n<script type=\"application/json\" id=\"dw-matrix-engines\">{manifest_json}</script>\n<script type=\"module\" src=\"./surface-runtime.js\"></script>\n"
    );
    if let Some(pos) = html_doc.rfind("</body>") {
        html_doc.insert_str(pos, &inject);
    } else {
        html_doc.push_str(&inject);
    }
    (true, bundle_errors)
}

fn discover_headless_chrome_bin() -> Option<PathBuf> {
    crate::cdp_pool::discover_headless_chrome_bin()
}
