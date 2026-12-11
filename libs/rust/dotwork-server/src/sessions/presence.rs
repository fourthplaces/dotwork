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
                        let mut guard = self.sessions.write();
                        if let Some(s) = guard.get_mut(session_id) {
                            s.set_preview_png_silent(&first.png_bytes);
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
        let (entry_path, mut pc_files) = {
            let guard = self.sessions.read();
            let Some(s) = guard.get(session_id) else {
                return Ok(None);
            };
            let files = s.workspace.text_map_under("pc/");
            let entry = s
                .pc_entries
                .iter()
                .find(|e| e.active && e.target.eq_ignore_ascii_case("html"))
                .or_else(|| s.pc_entries.iter().find(|e| e.target.eq_ignore_ascii_case("html")))
                .map(|e| e.path.clone());
            (entry, files)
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
        let (html_doc, sheet_w, sheet_h) =
            paperclip_html::emit_html_matrix_sheet(&lowered, &cases, &entry);

        let is_candidate = pc_overrides.is_some_and(|m| !m.is_empty());
        let html_bytes = Arc::new(html_doc.into_bytes());

        // Serve matrix HTML over an ephemeral loopback listener (zero `file://`, zero cross-file bypass).
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("bind loopback capture server: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("loopback local_addr: {e}"))?;
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let html_for_srv = html_bytes.clone();
        let srv_handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    accept_res = listener.accept() => {
                        let Ok((mut sock, _)) = accept_res else { break };
                        let body = html_for_srv.clone();
                        tokio::spawn(async move {
                            use tokio::io::{AsyncReadExt, AsyncWriteExt};
                            let mut req_buf = [0u8; 1024];
                            let _ = sock.read(&mut req_buf).await;
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = sock.write_all(hdr.as_bytes()).await;
                            let _ = sock.write_all(&body).await;
                            let _ = sock.shutdown().await;
                        });
                    }
                }
            }
        });

        let tmp_dir = tempfile::tempdir().map_err(|e| format!("capture tempdir: {e}"))?;
        let profile_dir = tmp_dir.path().join("chrome-profile");
        let out_png = tmp_dir.path().join("capture.png");
        let url = format!("http://{addr}/matrix.html");

        // 1. Capture live browser DOM layout oracle (`#dw-matrix-report`) over loopback (8s timeout).
        let mut dump_cmd = tokio::process::Command::new(&chrome);
        dump_cmd
            .args([
                "--headless=new",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-gpu",
                "--virtual-time-budget=1200",
                &format!("--user-data-dir={}", profile_dir.display()),
                &format!("--window-size={sheet_w},{sheet_h}"),
                "--dump-dom",
                &url,
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        let layout_report = match tokio::time::timeout(
            std::time::Duration::from_secs(8),
            dump_cmd.output(),
        )
        .await
        {
            Ok(Ok(out)) if out.status.success() => {
                let dom = String::from_utf8_lossy(&out.stdout);
                extract_matrix_report_json_from_dom(&dom)
            }
            _ => None,
        };

        // 2. Capture crisp real-browser PNG contact sheet over loopback (8s timeout).
        let mut cmd = tokio::process::Command::new(&chrome);
        cmd.args([
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "--virtual-time-budget=1200",
            &format!("--user-data-dir={}", profile_dir.display()),
            &format!("--window-size={sheet_w},{sheet_h}"),
            &format!("--screenshot={}", out_png.display()),
            &url,
        ])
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
        let source = if is_candidate {
            "headless-chrome-candidate"
        } else {
            "headless-chrome"
        };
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

fn extract_matrix_report_json_from_dom(dom: &str) -> Option<Value> {
    let marker = "id=\"dw-matrix-report\"";
    let idx = dom.find(marker)?;
    let after_open = dom[idx..].find('>')? + idx + 1;
    let end = dom[after_open..].find("</script>")? + after_open;
    serde_json::from_str::<Value>(dom[after_open..end].trim()).ok()
}

fn discover_headless_chrome_bin() -> Option<PathBuf> {
    if std::env::var("DOTWORK_DISABLE_HEADLESS_CHROME").is_ok_and(|v| v == "1" || v == "true") {
        return None;
    }
    if let Ok(explicit) = std::env::var("CHROME_PATH") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    for candidate in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}
