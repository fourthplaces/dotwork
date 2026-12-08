//! Multiplayer Doodle & Motion-Arrow Board operations (`doodle.upsertStroke`,
//! `doodle.eraseStroke`, `doodle.clear`, `doodle.list`, and `doodle.commitToThread`).

use super::*;
use crate::doodle::{DoodleStroke, DoodleStrokeKind};
use crate::room::{BlobRef, MessageBlock};

impl SessionStore {
    /// List current strokes & motion arrows on the workspace's multiplayer doodle board.
    pub fn list_channel_doodle_strokes(
        &self,
        workspace_id: &str,
        document: Option<&str>,
    ) -> Result<Vec<DoodleStroke>, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(workspace_id)
            .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
        Ok(s.doodle.list(document))
    }

    /// Add or update a freehand stroke, directional motion arrow, or callout on the doodle board.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_channel_doodle_stroke(
        &self,
        workspace_id: &str,
        session_id: &str,
        stroke_id: Option<String>,
        kind: DoodleStrokeKind,
        color: Option<String>,
        width: Option<f64>,
        points: Vec<[f64; 2]>,
        point_times_ms: Vec<f64>,
        duration_ms: Option<f64>,
        target_id: Option<String>,
        target_label: Option<String>,
        label: Option<String>,
        document: Option<String>,
    ) -> Result<DoodleStroke, String> {
        let now_ms = now_epoch_ms();
        let (sess_color, author_id, author_name, is_delegated) = {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
            (
                sess.color.clone(),
                sess.principal.id.clone(),
                sess.name.clone(),
                sess.principal.is_delegated(),
            )
        };
        let (rev, stored) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            if !is_delegated {
                s.room.note_human_input(now_ms);
            }
            let id = stroke_id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("doodle-{now_ms}-{}", s.doodle.len() + 1));
            let stroke = DoodleStroke {
                id,
                kind,
                author_id,
                author_name,
                color: color
                    .filter(|c| !c.trim().is_empty())
                    .unwrap_or(sess_color),
                width: width.unwrap_or(3.0),
                points,
                point_times_ms,
                duration_ms,
                target_id: target_id.filter(|t| !t.trim().is_empty()),
                target_label: target_label.filter(|t| !t.trim().is_empty()),
                label: label.filter(|l| !l.trim().is_empty()),
                document: document.filter(|d| !d.trim().is_empty()),
                created_at_ms: now_ms,
                updated_at_ms: now_ms,
            };
            let stored = s.doodle.upsert(stroke)?;
            if let Some(ref sp) = s.source_path {
                s.doodle.persist_to_dotproj_dir(sp);
            }
            // Clear any in-progress volatile live_stroke on this session atomically.
            if let Some(entry) = s.roster.session_by_id(session_id) {
                let mut next = entry.presence.clone().unwrap_or_default();
                if next.live_stroke.is_some() {
                    next.live_stroke = None;
                    let epoch = s.epoch;
                    let _ = s.roster.update_volatile_presence(session_id, next, epoch, now_ms);
                }
            }
            (s.rev, stored)
        };
        self.emit(
            workspace_id,
            "doodle_stroke_upserted",
            rev,
            json!({ "stroke": stored }),
        );
        Ok(stored)
    }

    /// Erase a single stroke or motion arrow from the doodle board.
    pub fn erase_channel_doodle_stroke(
        &self,
        workspace_id: &str,
        session_id: &str,
        stroke_id: &str,
    ) -> Result<bool, String> {
        {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
        }
        let (rev, removed) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let removed = s.doodle.erase(stroke_id).is_some();
            if removed {
                if let Some(ref sp) = s.source_path {
                    s.doodle.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, removed)
        };
        if removed {
            self.emit(
                workspace_id,
                "doodle_stroke_erased",
                rev,
                json!({ "strokeId": stroke_id }),
            );
        }
        Ok(removed)
    }

    /// Clear all strokes on the workspace (or scoped to a single document).
    pub fn clear_channel_doodle_board(
        &self,
        workspace_id: &str,
        session_id: &str,
        document: Option<&str>,
    ) -> Result<usize, String> {
        {
            let guard = self.sessions.read();
            let s = guard
                .get(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let sess = s
                .roster
                .session_by_id(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(
                sess.principal.policy,
                WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
        }
        let (rev, cleared) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(workspace_id)
                .ok_or_else(|| format!("Workspace \"{workspace_id}\" not found."))?;
            let cleared = s.doodle.clear(document);
            if cleared > 0 {
                if let Some(ref sp) = s.source_path {
                    s.doodle.persist_to_dotproj_dir(sp);
                }
            }
            (s.rev, cleared)
        };
        if cleared > 0 {
            self.emit(
                workspace_id,
                "doodle_cleared",
                rev,
                json!({ "document": document, "cleared": cleared }),
            );
        }
        Ok(cleared)
    }

    /// Bundle active doodle strokes & motion arrows (plus optional raster `BlobRef` PNG) into
    /// a `RoomMessage` carrying `MessageBlock::Doodle` on `thread_id`, optionally clearing the board.
    #[allow(clippy::too_many_arguments)]
    pub fn commit_channel_doodle_to_thread(
        &self,
        workspace_id: &str,
        session_id: &str,
        thread_id: &str,
        title: Option<String>,
        text: Option<String>,
        document: Option<String>,
        blob: Option<BlobRef>,
        clear_board: bool,
    ) -> Result<RoomMessage, String> {
        let strokes = self.list_channel_doodle_strokes(workspace_id, document.as_deref())?;
        if strokes.is_empty() && blob.is_none() {
            return Err("Doodle board is empty; draw at least one stroke or attach a raster sketch.".to_string());
        }
        let arrow_count = strokes
            .iter()
            .filter(|s| s.kind == DoodleStrokeKind::Arrow)
            .count();
        let stroke_count = strokes.len().saturating_sub(arrow_count);
        let default_text = match (stroke_count, arrow_count) {
            (s, a) if s > 0 && a > 0 => {
                format!("Shared a doodle ({s} strokes, {a} motion arrows) on the canvas.")
            }
            (s, 0) if s > 0 => format!("Shared a doodle ({s} strokes) on the canvas."),
            (0, a) if a > 0 => format!("Shared {a} motion arrows on the canvas."),
            _ => "Shared a canvas doodle.".to_string(),
        };
        let now_ms = now_epoch_ms();
        let doodle_id = format!("doodle-snap-{now_ms}");
        let mut attachments = Vec::new();
        if let Some(ref b) = blob {
            attachments.push(b.clone());
        }
        let block = MessageBlock::Doodle {
            doodle_id,
            title,
            strokes,
            blob,
            document: document.clone(),
        };
        let msg = self.post_channel_entry_rich(
            workspace_id,
            session_id,
            thread_id,
            RoomEntryKind::Message,
            text.filter(|t| !t.trim().is_empty()).unwrap_or(default_text),
            None,
            None,
            Vec::new(),
            None,
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            attachments,
            vec![block],
        )?;
        if clear_board {
            let _ = self.clear_channel_doodle_board(workspace_id, session_id, document.as_deref());
        }
        Ok(msg)
    }
}
