use super::roster::{SessionEntry, SessionRoster};
use super::types::{
    next_id, sanitize_display_name, sanitize_pointer_caption, sanitize_window_id, ActivityScope,
    AttentionStop, CanvasSpotlight, CursorChatBubble, ParticipantSession, PointResult,
    PointerIntent, PresencePointer, PrincipalBadge, SessionActivity, SessionLifecycleState,
    TargetRef, TypingSignal, VolatilePresenceFrame, DEFAULT_ACTIVITY_TTL_MS,
    DEFAULT_CURSOR_CHAT_TTL_MS, DEFAULT_POINTER_TTL_MS, DEFAULT_SPOTLIGHT_TTL_MS,
    DEFAULT_TYPING_TTL_MS, MAX_CURSOR_CHAT_TTL_MS, MAX_POINTER_STOPS, MAX_POINTER_TTL_MS,
    MAX_SPOTLIGHT_TTL_MS, MAX_TYPING_TTL_MS,
};
use crate::observe::ActivityStatus;

impl SessionRoster {
    pub fn update_volatile_presence(
        &mut self,
        session_id: &str,
        mut frame: VolatilePresenceFrame,
        current_epoch: u64,
        now_ms: u64,
    ) -> Result<VolatilePresenceFrame, String> {
        if frame.epoch != 0 && frame.epoch != current_epoch {
            return Err(format!(
                "Stale volatile frame epoch {} (current {}).",
                frame.epoch, current_epoch
            ));
        }
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        // Preserve active server-TTL ephemeral signals when high-frequency cursor frames omit them.
        if let Some(ref prev) = entry.session.presence {
            if frame.typing.is_none() {
                if let Some(ref t) = prev.typing {
                    if t.expires_at_ms > now_ms {
                        frame.typing = Some(t.clone());
                    }
                }
            }
            if frame.cursor_chat.is_none() {
                if let Some(ref c) = prev.cursor_chat {
                    if c.expires_at_ms > now_ms {
                        frame.cursor_chat = Some(c.clone());
                    }
                }
            }
            if frame.spotlight.is_none() {
                if let Some(ref s) = prev.spotlight {
                    if s.expires_at_ms > now_ms {
                        frame.spotlight = Some(s.clone());
                    }
                }
            }
            // Security invariant: raw volatile presence frames can NEVER forge `pointer` (`intent: Show`
            // or `target_*`). Always preserve only the server-gated previous pointer if unexpired.
            frame.pointer = prev
                .pointer
                .as_ref()
                .filter(|p| p.expires_at_ms > now_ms)
                .cloned();
            if frame.following_session_id.is_none() {
                frame.following_session_id = prev.following_session_id.clone();
            }
        } else {
            frame.pointer = None;
        }
        // Assign default server-side heartbeat TTL to active non-idle activity if caller didn't set one.
        if !matches!(
            frame.activity.status,
            ActivityStatus::Idle | ActivityStatus::Viewing
        ) && frame.activity.expires_at_ms.is_none()
        {
            frame.activity.expires_at_ms = Some(now_ms.saturating_add(DEFAULT_ACTIVITY_TTL_MS));
        }
        frame.epoch = current_epoch;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok(frame)
    }

    /// Set or refresh a server-TTL typing indicator scoped to any `thread_id`
    /// (`"main"`, stage comment pin `"pin-..."`, or any messaging thread).
    /// Passing `ttl_ms == 0` clears typing immediately.
    pub fn set_typing(
        &mut self,
        session_id: &str,
        thread_id: &str,
        ttl_ms: Option<u64>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        let tid = thread_id.trim();
        let effective_ttl = match ttl_ms {
            Some(0) => 0,
            Some(ms) => ms.clamp(400, MAX_TYPING_TTL_MS),
            None => DEFAULT_TYPING_TTL_MS,
        };
        if tid.is_empty() || effective_ttl == 0 {
            frame.typing = None;
        } else {
            frame.typing = Some(TypingSignal {
                thread_id: tid.to_string(),
                expires_at_ms: now_ms.saturating_add(effective_ttl),
            });
        }
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok((frame, effective_ttl))
    }

    /// Immediately clear typing for `session_id` if currently typing in `thread_id`
    /// (called atomically when a participant posts a message to that thread).
    pub fn clear_typing_for_thread(
        &mut self,
        session_id: &str,
        thread_id: &str,
        now_ms: u64,
    ) -> Option<VolatilePresenceFrame> {
        let entry = self.sessions.get_mut(session_id)?;
        let pres = entry.session.presence.as_mut()?;
        let matches = pres
            .typing
            .as_ref()
            .is_some_and(|t| t.thread_id == thread_id);
        if !matches {
            return None;
        }
        pres.typing = None;
        pres.updated_at_ms = now_ms;
        Some(pres.clone())
    }

    /// Set or clear an ephemeral Figma-style `/` cursor chat bubble with server-side TTL.
    pub fn set_cursor_chat(
        &mut self,
        session_id: &str,
        text: &str,
        ttl_ms: Option<u64>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        let clean: String = sanitize_display_name(text, "")
            .chars()
            .take(140)
            .collect();
        let effective_ttl = match ttl_ms {
            Some(0) => 0,
            Some(ms) => ms.clamp(500, MAX_CURSOR_CHAT_TTL_MS),
            None => DEFAULT_CURSOR_CHAT_TTL_MS,
        };
        if clean.is_empty() || effective_ttl == 0 {
            frame.cursor_chat = None;
        } else {
            frame.cursor_chat = Some(CursorChatBubble {
                text: clean,
                expires_at_ms: now_ms.saturating_add(effective_ttl),
            });
        }
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok((frame, effective_ttl))
    }

    /// Drop an ephemeral canvas spotlight/ping ripple at `(x, y)` with server-side TTL.
    #[allow(clippy::too_many_arguments)]
    pub fn set_spotlight(
        &mut self,
        session_id: &str,
        x: f64,
        y: f64,
        document: Option<String>,
        label: Option<String>,
        ttl_ms: Option<u64>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        let effective_ttl = ttl_ms
            .unwrap_or(DEFAULT_SPOTLIGHT_TTL_MS)
            .clamp(500, MAX_SPOTLIGHT_TTL_MS);
        let doc = document.or_else(|| frame.active_document.clone());
        let clean_label = label
            .as_deref()
            .map(|l| sanitize_display_name(l, ""))
            .filter(|l| !l.is_empty());
        frame.spotlight = Some(CanvasSpotlight {
            x,
            y,
            document: doc,
            label: clean_label,
            expires_at_ms: now_ms.saturating_add(effective_ttl),
        });
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok((frame, effective_ttl))
    }

    fn is_live_ui_session(sess: &ParticipantSession) -> bool {
        if sess.state != SessionLifecycleState::Connected {
            return false;
        }
        if sess.capabilities.iter().any(|c| c == "ui") {
            return true;
        }
        if sess.capabilities.iter().any(|c| c == "headless") {
            return false;
        }
        matches!(
            sess.principal.badge,
            PrincipalBadge::Local | PrincipalBadge::Guest
        ) && !sess.principal.is_delegated()
    }

    /// Count live interactive UI sessions currently connected for `principal_id`.
    pub fn count_live_ui_sessions_for(&self, principal_id: &str) -> usize {
        self.sessions
            .values()
            .filter(|e| {
                e.session.principal.id == principal_id && Self::is_live_ui_session(&e.session)
            })
            .count()
    }

    /// Return the single most-recently-active live UI `sessionId` for `principal_id` (`E15`).
    pub fn most_recent_ui_session_for(&self, principal_id: &str) -> Option<String> {
        self.sessions
            .values()
            .filter(|e| {
                e.session.principal.id == principal_id && Self::is_live_ui_session(&e.session)
            })
            .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
            .map(|e| e.session.session_id.clone())
    }

    /// Update the `window_id` / `window_bound` metadata on an existing session (e.g. MCP session).
    pub fn set_session_window(
        &mut self,
        session_id: &str,
        window_id: Option<&str>,
        window_bound: bool,
    ) {
        if let Some(entry) = self.sessions.get_mut(session_id) {
            let clean = window_id.and_then(sanitize_window_id);
            entry.session.window_bound = window_bound && clean.is_some();
            entry.session.window_id = clean;
        }
    }

    /// Resolve the live connected UI session matching `window_id` (most recently active if duplicated).
    pub fn resolve_ui_session_for_window(&self, window_id: &str) -> Option<&ParticipantSession> {
        let clean = sanitize_window_id(window_id)?;
        self.sessions
            .values()
            .filter(|e| {
                Self::is_live_ui_session(&e.session)
                    && e.session.window_id.as_deref() == Some(clean.as_str())
            })
            .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
            .map(|e| &e.session)
    }

    /// Return true if at least one live connected UI session is present in the channel roster.
    pub fn has_any_live_ui_session(&self) -> bool {
        self.sessions
            .values()
            .any(|e| Self::is_live_ui_session(&e.session))
    }

    /// Resolve the single live connected UI session eligible for `caller_window_id` to observe or
    /// visually capture, using the same fail-closed isolation boundary as steering:
    /// 1. Exact `window_id` match when `caller_window_id` is set.
    /// 2. Unclaimed (`!window_bound`) live UI sessions:
    ///    - When `caller_window_id` is set: eligible ONLY when unambiguously 1 unclaimed tab exists
    ///      (0 or 2+ -> `None`, never borrowing a tab bound to another agent or guessing among tabs).
    ///    - When `caller_window_id` is `None`: most recently active unclaimed UI session (still never
    ///      borrowing a tab explicitly bound to an agent).
    pub fn resolve_ui_session_for_caller(
        &self,
        caller_window_id: Option<&str>,
    ) -> Option<&ParticipantSession> {
        let clean_caller = caller_window_id.and_then(sanitize_window_id);
        if let Some(ref cwid) = clean_caller {
            if let Some(matched) = self.resolve_ui_session_for_window(cwid) {
                return Some(matched);
            }
        }
        let unclaimed: Vec<&SessionEntry> = self
            .sessions
            .values()
            .filter(|e| Self::is_live_ui_session(&e.session) && !e.session.window_bound)
            .collect();
        if clean_caller.is_some() {
            if unclaimed.len() == 1 {
                Some(&unclaimed[0].session)
            } else {
                None
            }
        } else {
            unclaimed
                .into_iter()
                .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
                .map(|e| &e.session)
        }
    }

    /// Resolve the target live UI `sessionId` for a delegated personal agent (`Rule B`) using the
    /// fail-closed window-isolation ladder:
    /// 1. Live UI window owned by `owner_pid` whose `window_id` matches `caller_window_id`.
    /// 2. Live UI window owned by `owner_pid` (not bound to a *different* window) explicitly
    ///    following `caller_session_id`.
    /// 3. Unclaimed live UI windows owned by `owner_pid` (`!window_bound` and not following a
    ///    different peer):
    ///    - When `caller_window_id` is set: steer ONLY if unambiguously 1 unclaimed window exists
    ///      (0 -> `no_matching_window`, 2+ -> `ambiguous_target_window` so unrelated windows are
    ///      never hijacked).
    ///    - When `caller_window_id` is None (non-window-scoped personal agent): steer the most
    ///      recent unclaimed window (preserving Mac↔iPad handoff while still respecting windows
    ///      explicitly bound to other agents).
    fn resolve_delegated_ui_session(
        &self,
        owner_pid: &str,
        caller_session_id: &str,
        caller_window_id: Option<&str>,
    ) -> (Option<String>, Option<&'static str>) {
        let live_owned: Vec<&SessionEntry> = self
            .sessions
            .values()
            .filter(|e| e.session.principal.id == owner_pid && Self::is_live_ui_session(&e.session))
            .collect();
        if live_owned.is_empty() {
            return if caller_window_id.is_some() {
                (None, Some("no_matching_window"))
            } else {
                (None, None)
            };
        }

        // 1. Exact `windowId` match (hard window pairing).
        if let Some(cwid) = caller_window_id {
            if let Some(matched) = live_owned
                .iter()
                .filter(|e| e.session.window_id.as_deref() == Some(cwid))
                .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
            {
                return (Some(matched.session.session_id.clone()), None);
            }
        }

        // 2. Live UI window explicitly following this calling agent (and not bound to another window).
        if let Some(follower) = live_owned
            .iter()
            .filter(|e| {
                let bound_elsewhere = e.session.window_bound
                    && e.session.window_id.as_deref() != caller_window_id;
                !bound_elsewhere
                    && e.session
                        .presence
                        .as_ref()
                        .and_then(|p| p.following_session_id.as_deref())
                        == Some(caller_session_id)
            })
            .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
        {
            return (Some(follower.session.session_id.clone()), None);
        }

        // 3. Unclaimed live UI windows (never steal a window bound to a different agent or
        //    actively following a different peer).
        let unclaimed: Vec<&&SessionEntry> = live_owned
            .iter()
            .filter(|e| {
                if e.session.window_bound {
                    return false;
                }
                let following_other = e
                    .session
                    .presence
                    .as_ref()
                    .and_then(|p| p.following_session_id.as_deref())
                    .is_some_and(|fid| fid != caller_session_id);
                !following_other
            })
            .collect();

        if caller_window_id.is_some() {
            match unclaimed.len() {
                0 => (None, Some("no_matching_window")),
                1 => (Some(unclaimed[0].session.session_id.clone()), None),
                _ => (None, Some("ambiguous_target_window")),
            }
        } else {
            let best = unclaimed
                .into_iter()
                .max_by_key(|e| (e.session.last_seen_ms, e.session.joined_at_ms))
                .map(|e| e.session.session_id.clone());
            if best.is_some() {
                (best, None)
            } else {
                (None, Some("no_matching_window"))
            }
        }
    }

    /// Set a server-gated platform-agnostic [`PresencePointer`] on `session_id` with fail-closed
    /// requester scoping:
    /// - **Rule A (Thread asker):** If `thread_asker` `(principal_id, optional session_id)` is provided
    ///   (derived server-side from the Room log), `Show` targets strictly that asking user's session.
    /// - **Rule B (Delegated personal agent):** If caller has `on_behalf_of == Some(owner_pid)`,
    ///   `Show` targets strictly a live UI session owned by `owner_pid` (preferring an explicitly
    ///   requested session ONLY if owned by `owner_pid`, else the single most-recently-active UI session).
    /// - **Rule C (Self cross-device handoff):** If a human targets another live UI session owned by
    ///   their own `principal.id` (e.g., Mac → own iPad), `Show` is allowed strictly to that session.
    /// - **Rule D (Human-to-other or unscoped):** Downgraded to `Ambient` with `target_* = None`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_pointer(
        &mut self,
        session_id: &str,
        raw_stops: Vec<AttentionStop>,
        requested_intent: PointerIntent,
        requested_target_session_id: Option<&str>,
        thread_asker: Option<(String, Option<String>)>,
        ttl_ms: Option<u64>,
        rate_limited: bool,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<PointResult, String> {
        if raw_stops.is_empty() {
            return Err("Pointer requires at least 1 stop.".to_string());
        }
        let (caller_principal, caller_window_id) = {
            let entry = self
                .sessions
                .get(session_id)
                .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
            (
                entry.session.principal.clone(),
                entry.session.window_id.clone(),
            )
        };

        // Sanitize stops (cap count & caption length).
        let stops: Vec<AttentionStop> = raw_stops
            .into_iter()
            .take(MAX_POINTER_STOPS)
            .map(|mut st| {
                st.caption = st.caption.as_deref().and_then(sanitize_pointer_caption);
                st
            })
            .collect();

        let req_target_sid = requested_target_session_id
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut effective_intent = requested_intent;
        let mut target_principal_id: Option<String> = None;
        let mut target_session_id: Option<String> = None;
        let mut live_target_windows: usize = 0;
        let mut downgraded_reason: Option<&'static str> = None;

        if requested_intent == PointerIntent::Show {
            if rate_limited {
                effective_intent = PointerIntent::Ambient;
                downgraded_reason = Some("rate_limited");
            } else if let Some((asker_pid, asker_sid)) = thread_asker {
                // Rule A: Thread-scoped reply to a specific human's question.
                let allowed_check = req_target_sid.map(|ts| {
                    self.sessions.get(ts).is_some_and(|e| {
                        e.session.principal.id == asker_pid && Self::is_live_ui_session(&e.session)
                    })
                });
                if allowed_check == Some(false) {
                    effective_intent = PointerIntent::Ambient;
                    downgraded_reason = Some("target_not_thread_requester");
                } else {
                    live_target_windows = self.count_live_ui_sessions_for(&asker_pid);
                    let chosen_sid = req_target_sid
                        .map(str::to_string)
                        .or_else(|| {
                            asker_sid.filter(|sid| {
                                self.sessions.get(sid).is_some_and(|e| {
                                    e.session.principal.id == asker_pid
                                        && Self::is_live_ui_session(&e.session)
                                })
                            })
                        })
                        .or_else(|| self.most_recent_ui_session_for(&asker_pid));
                    target_principal_id = Some(asker_pid);
                    target_session_id = chosen_sid;
                }
            } else if let Some(owner_pid) = caller_principal.on_behalf_of.clone() {
                // Rule B: Delegated personal agent acting `onBehalfOf` owner_pid.
                if let Some(ts) = req_target_sid {
                    let owned_and_live = self.sessions.get(ts).is_some_and(|e| {
                        e.session.principal.id == owner_pid && Self::is_live_ui_session(&e.session)
                    });
                    if owned_and_live {
                        live_target_windows = self.count_live_ui_sessions_for(&owner_pid);
                        target_principal_id = Some(owner_pid);
                        target_session_id = Some(ts.to_string());
                    } else {
                        effective_intent = PointerIntent::Ambient;
                        downgraded_reason = Some("target_not_owned_by_delegator");
                    }
                } else {
                    live_target_windows = self.count_live_ui_sessions_for(&owner_pid);
                    let (chosen_sid, reason) = self.resolve_delegated_ui_session(
                        &owner_pid,
                        session_id,
                        caller_window_id.as_deref(),
                    );
                    if let Some(reason) = reason {
                        effective_intent = PointerIntent::Ambient;
                        downgraded_reason = Some(reason);
                    } else {
                        target_session_id = chosen_sid;
                        target_principal_id = Some(owner_pid);
                    }
                }
            } else if let Some(ts) = req_target_sid {
                // Rule C: Self cross-device handoff (human Mac → own iPad).
                let is_own_other_device = ts != session_id
                    && self.sessions.get(ts).is_some_and(|e| {
                        e.session.principal.id == caller_principal.id
                            && Self::is_live_ui_session(&e.session)
                    });
                if is_own_other_device {
                    live_target_windows = 1;
                    target_principal_id = Some(caller_principal.id.clone());
                    target_session_id = Some(ts.to_string());
                } else {
                    effective_intent = PointerIntent::Ambient;
                    downgraded_reason = Some("consent_required");
                }
            } else {
                // Rule D: Human-to-other or unscoped peer cannot force-steer.
                effective_intent = PointerIntent::Ambient;
                downgraded_reason = Some("consent_required");
            }
        } else if let Some(owner_pid) = caller_principal.on_behalf_of.as_deref() {
            live_target_windows = self.count_live_ui_sessions_for(owner_pid);
        }

        let effective_ttl = ttl_ms
            .unwrap_or(DEFAULT_POINTER_TTL_MS)
            .clamp(1_500, MAX_POINTER_TTL_MS);

        let pointer = PresencePointer {
            id: next_id("ptr"),
            stops: stops.clone(),
            intent: effective_intent,
            target_principal_id,
            target_session_id,
            at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(effective_ttl),
        };

        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        // Mirror first stop's document/node onto regular presence fields so Follow Mode & presence bar stay aligned.
        if let Some(first) = stops.first() {
            match &first.target {
                TargetRef::Node { file, id, .. } => {
                    if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        frame.active_document = Some(f.to_string());
                    }
                    if !id.trim().is_empty() {
                        frame.selection = vec![id.trim().to_string()];
                    }
                }
                TargetRef::Layer { file, id } => {
                    if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        frame.active_document = Some(f.to_string());
                    }
                    if !id.trim().is_empty() {
                        frame.selection = vec![id.trim().to_string()];
                    }
                }
                TargetRef::File { file } => {
                    if !file.trim().is_empty() {
                        frame.active_document = Some(file.trim().to_string());
                    }
                }
                TargetRef::Region { file, .. } | TargetRef::Control { file, .. } => {
                    if let Some(f) = file.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        frame.active_document = Some(f.to_string());
                    }
                }
            }
            let activity_label = if stops.len() > 1 {
                Some(format!("Walkthrough ({} stops)", stops.len()))
            } else {
                first.caption.clone()
            };
            if let Some(label) = activity_label {
                frame.activity = SessionActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(label),
                    scope: frame.active_document.clone().map(|document| ActivityScope::Document { document }),
                    expires_at_ms: Some(now_ms.saturating_add(DEFAULT_ACTIVITY_TTL_MS)),
                };
            }
        }
        frame.pointer = Some(pointer.clone());
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok(PointResult {
            frame,
            pointer,
            effective_ttl_ms: effective_ttl,
            live_target_windows,
            downgraded_reason,
        })
    }

    /// Set or clear who `session_id` is currently following (enables live follower badges).
    pub fn set_following(
        &mut self,
        session_id: &str,
        target_session_id: Option<String>,
        epoch: u64,
        rev: u64,
        now_ms: u64,
    ) -> Result<VolatilePresenceFrame, String> {
        let cleaned = target_session_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != session_id);
        let entry = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| format!("Unknown session \"{session_id}\"."))?;
        let mut frame = entry.session.presence.clone().unwrap_or_default();
        frame.epoch = epoch;
        frame.base_rev = rev;
        frame.session_id = Some(session_id.to_string());
        frame.updated_at_ms = now_ms;
        frame.following_session_id = cleaned;
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Ok(frame)
    }

    /// Sweep all connected sessions at `now_ms`, automatically clearing any expired `typing`,
    /// `cursor_chat`, `spotlight`, or `activity` heartbeat signals, and returning changed frames.
    pub fn prune_expired_volatile_signals(&mut self, now_ms: u64) -> Vec<VolatilePresenceFrame> {
        let mut changed = Vec::new();
        for entry in self.sessions.values_mut() {
            let Some(ref mut pres) = entry.session.presence else {
                continue;
            };
            let mut dirty = false;
            if pres
                .typing
                .as_ref()
                .is_some_and(|t| t.expires_at_ms <= now_ms)
            {
                pres.typing = None;
                dirty = true;
            }
            if pres
                .cursor_chat
                .as_ref()
                .is_some_and(|c| c.expires_at_ms <= now_ms)
            {
                pres.cursor_chat = None;
                dirty = true;
            }
            if pres
                .spotlight
                .as_ref()
                .is_some_and(|s| s.expires_at_ms <= now_ms)
            {
                pres.spotlight = None;
                dirty = true;
            }
            if pres
                .pointer
                .as_ref()
                .is_some_and(|p| p.expires_at_ms <= now_ms)
            {
                pres.pointer = None;
                dirty = true;
            }
            if pres
                .activity
                .expires_at_ms
                .is_some_and(|exp| exp <= now_ms)
            {
                pres.activity = SessionActivity::default();
                dirty = true;
            }
            if dirty {
                pres.updated_at_ms = now_ms;
                changed.push(pres.clone());
            }
        }
        changed
    }

    /// Implicit presence derived server-side whenever a session executes a document mutation.
    pub fn record_implicit_edit_presence(
        &mut self,
        session_id: &str,
        epoch: u64,
        rev: u64,
        document: &str,
        source_ids: Vec<String>,
        label: String,
        thread_id: Option<&str>,
        now_ms: u64,
    ) -> Option<VolatilePresenceFrame> {
        let entry = self.sessions.get_mut(session_id)?;
        let prev = entry.session.presence.clone().unwrap_or_default();
        let scope = if let Some(tid) = thread_id {
            Some(ActivityScope::Thread {
                thread_id: tid.to_string(),
            })
        } else if let Some(first) = source_ids.first() {
            Some(ActivityScope::Node {
                document: document.to_string(),
                source_id: first.clone(),
            })
        } else {
            Some(ActivityScope::Document {
                document: document.to_string(),
            })
        };
        let frame = VolatilePresenceFrame {
            epoch,
            base_rev: rev,
            session_id: Some(session_id.to_string()),
            active_document: Some(document.to_string()),
            viewport: prev.viewport,
            cursor: prev.cursor,
            selection: if source_ids.is_empty() {
                prev.selection
            } else {
                source_ids
            },
            hover_node_id: prev.hover_node_id,
            activity: SessionActivity {
                status: ActivityStatus::Working,
                label: Some(label),
                scope,
                expires_at_ms: Some(now_ms.saturating_add(DEFAULT_ACTIVITY_TTL_MS)),
            },
            ghost_tx_id: None,
            typing: prev.typing,
            cursor_chat: prev.cursor_chat,
            spotlight: prev.spotlight,
            pointer: prev.pointer,
            following_session_id: prev.following_session_id,
            live_stroke: prev.live_stroke,
            updated_at_ms: now_ms,
        };
        entry.session.last_seen_ms = now_ms;
        entry.session.presence = Some(frame.clone());
        Some(frame)
    }
}
