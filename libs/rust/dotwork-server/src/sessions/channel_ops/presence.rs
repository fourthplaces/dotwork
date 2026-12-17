//! Volatile Lane presence & server-managed TTL ephemeral signals (`typing`, `cursorChat`, `spotlight`, `follow`).

use super::*;
use crate::channel::{
    AttentionStop, PointResult, PointerIntent, THREAD_ASKER_FRESHNESS_MS,
};

impl SessionStore {
    /// Publish a Volatile Lane presence frame (`(epoch, baseRev)` latest-wins, zero `rev` bump).
    pub fn publish_volatile_presence(
        &self,
        workspace_id: &str,
        session_id: &str,
        frame: VolatilePresenceFrame,
    ) -> Result<VolatilePresenceFrame, String> {
        let now_ms = now_epoch_ms();
        let principal_id = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let roster = s.roster.read();
            let sess = roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            sess.principal.id.clone()
        };
        self.rate_limiter
            .lock()
            .check_and_record(&principal_id, RateBucketKind::VolatilePresence, now_ms)?;

        let (rev, stored, scoped_thread_id) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let current_epoch = s.epoch;
            let stored = s
                .roster
                .write()
                .update_volatile_presence(session_id, frame, current_epoch, now_ms)?;
            let tid = match stored.activity.scope.as_ref() {
                Some(ActivityScope::Thread { thread_id }) => Some(thread_id.clone()),
                _ => None,
            };
            (s.rev, stored, tid)
        };
        // Strictly isolated Volatile Lane: never enters `durable_log` or durable broadcast ring.
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        if let Some(tid) = scoped_thread_id {
            self.emit_volatile(
                workspace_id,
                "room_thread_updated",
                rev,
                json!({ "threadId": tid, "reason": "presence_activity" }),
            );
        }
        Ok(stored)
    }

    /// Set or refresh a server-TTL typing indicator on any `thread_id` (`"main"`, `"pin-..."`, or DM/topic thread).
    /// Returns `(updated_frame, effective_ttl_ms)`.
    pub fn set_channel_typing(
        &self,
        workspace_id: &str,
        session_id: &str,
        thread_id: &str,
        ttl_ms: Option<u64>,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let now_ms = now_epoch_ms();
        let tid = if thread_id.trim().is_empty() {
            MAIN_THREAD_ID
        } else {
            thread_id.trim()
        };
        let (rev, stored, effective_ttl) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let (stored, effective_ttl) =
                s.roster
                    .write()
                    .set_typing(session_id, tid, ttl_ms, epoch, rev, now_ms)?;
            (rev, stored, effective_ttl)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok((stored, effective_ttl))
    }

    /// Set or clear an ephemeral Figma-style `/` cursor chat pill with server-side TTL.
    pub fn set_channel_cursor_chat(
        &self,
        workspace_id: &str,
        session_id: &str,
        text: &str,
        ttl_ms: Option<u64>,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let now_ms = now_epoch_ms();
        let (rev, stored, effective_ttl) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let (stored, effective_ttl) =
                s.roster
                    .write()
                    .set_cursor_chat(session_id, text, ttl_ms, epoch, rev, now_ms)?;
            (rev, stored, effective_ttl)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok((stored, effective_ttl))
    }

    /// Drop an ephemeral canvas spotlight/ping ripple at `(x, y)` with server-side TTL.
    #[allow(clippy::too_many_arguments)]
    pub fn set_channel_spotlight(
        &self,
        workspace_id: &str,
        session_id: &str,
        x: f64,
        y: f64,
        document: Option<String>,
        label: Option<String>,
        ttl_ms: Option<u64>,
    ) -> Result<(VolatilePresenceFrame, u64), String> {
        let now_ms = now_epoch_ms();
        let (rev, stored, effective_ttl) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let (stored, effective_ttl) = s.roster.write().set_spotlight(
                session_id, x, y, document, label, ttl_ms, epoch, rev, now_ms,
            )?;
            (rev, stored, effective_ttl)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok((stored, effective_ttl))
    }

    /// Set a server-gated, platform-agnostic [`PresencePointer`] on `session_id` (single stop or
    /// multi-stop walkthrough) with fail-closed requester scoping and rate limiting on `Show`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_channel_pointer(
        &self,
        workspace_id: &str,
        session_id: &str,
        stops: Vec<AttentionStop>,
        intent: PointerIntent,
        requested_target_session_id: Option<&str>,
        thread_id: Option<&str>,
        ttl_ms: Option<u64>,
    ) -> Result<PointResult, String> {
        let now_ms = now_epoch_ms();
        let principal_id = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let roster = s.roster.read();
            let sess = roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            sess.principal.id.clone()
        };
        let rate_limited = if intent == PointerIntent::Show {
            self.rate_limiter
                .lock()
                .check_and_record(&principal_id, RateBucketKind::PointerShow, now_ms)
                .is_err()
        } else {
            false
        };
        let (rev, result) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let thread_asker = thread_id
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .and_then(|tid| s.room.latest_human_asker(tid, now_ms, THREAD_ASKER_FRESHNESS_MS));
            let res = s.roster.write().set_pointer(
                session_id,
                stops,
                intent,
                requested_target_session_id,
                thread_asker,
                ttl_ms,
                rate_limited,
                epoch,
                rev,
                now_ms,
            )?;
            (rev, res)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": result.frame }),
        );
        Ok(result)
    }

    /// Set or clear who `session_id` is currently following.
    pub fn set_channel_following(
        &self,
        workspace_id: &str,
        session_id: &str,
        target_session_id: Option<String>,
    ) -> Result<VolatilePresenceFrame, String> {
        let now_ms = now_epoch_ms();
        let (rev, stored) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let (epoch, rev) = (s.epoch, s.rev);
            let stored =
                s.roster
                    .write()
                    .set_following(session_id, target_session_id, epoch, rev, now_ms)?;
            (rev, stored)
        };
        self.emit_volatile(
            workspace_id,
            "presence_volatile",
            rev,
            json!({ "frame": stored }),
        );
        Ok(stored)
    }

    /// Sweep expired server-TTL volatile signals (`typing`, `cursor_chat`, `spotlight`, `activity`)
    /// and broadcast updated frames so indicators disappear automatically with zero stale ghosts.
    pub fn prune_expired_volatile_signals(
        &self,
        workspace_id: &str,
        now_ms_override: Option<u64>,
    ) -> Result<usize, String> {
        let now_ms = now_ms_override.unwrap_or_else(now_epoch_ms);
        let (rev, changed) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let changed = s.roster.write().prune_expired_volatile_signals(now_ms);
            (s.rev, changed)
        };
        let count = changed.len();
        for frame in changed {
            self.emit_volatile(
                workspace_id,
                "presence_volatile",
                rev,
                json!({ "frame": frame }),
            );
        }
        Ok(count)
    }

}
