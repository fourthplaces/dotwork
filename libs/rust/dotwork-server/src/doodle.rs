//! Participant-neutral Multiplayer Doodle & Motion-Arrow Board (Wave 3C).
//!
//! A generic spatial communication layer on top of any Dotwork canvas:
//! - Freehand sketch strokes (`Stroke`), directional motion arrows (`Arrow`), and callout boxes (`Callout`)
//! - Live 60Hz in-progress `LiveDoodleStroke` carried on the Volatile presence lane
//! - Durable `DoodleBoard` persisted in workspace state and committable directly into any `RoomThread`
//!   as a `MessageBlock::Doodle` (carrying both structured vectors + optional raster `BlobRef` PNG)
//!   so any human peer or connected AI agent can read and interpret intent losslessly.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const MAX_DOODLE_STROKES: usize = 256;
pub const MAX_POINTS_PER_STROKE: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DoodleStrokeKind {
    /// Freehand sketch stroke (e.g. rough silhouette, composition, subject placement).
    #[default]
    Stroke,
    /// Directional motion arrow (head at final point) expressing flow, wind, entrance, or camera drift.
    Arrow,
    /// Lightweight region callout / bounding outline with optional text label.
    Callout,
}

/// Pure motion-tempo profile derived from a stroke's `[x, y]` points and relative `point_times_ms`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoodleMotionProfile {
    pub duration_ms: f64,
    pub path_length_px: f64,
    pub avg_speed_px_per_sec: f64,
    /// `"snappy"` (< 450ms), `"steady"` (450–1300ms), or `"slow"` (> 1300ms).
    pub pacing: String,
    /// `"ease-out"` | `"ease-in"` | `"ease-in-out"` | `"hold-mid"` | `"linear"`.
    pub easing_hint: String,
    /// Normalized start→end direction `[dx, dy]` (or `[0, 0]` for closed/stationary shapes).
    pub direction: [f64; 2],
    /// Whether start and end points close back near each other (e.g. a hand-drawn circle/loop).
    pub closed_loop: bool,
}

/// Durable stroke or motion arrow pinned in workspace canvas coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoodleStroke {
    pub id: String,
    #[serde(default)]
    pub kind: DoodleStrokeKind,
    pub author_id: String,
    pub author_name: String,
    pub color: String,
    #[serde(default = "default_stroke_width")]
    pub width: f64,
    /// Ordered `[x, y]` canvas points (clamped to `MAX_POINTS_PER_STROKE`).
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    /// Optional relative timestamps in milliseconds from stroke start (1:1 with `points`),
    /// capturing hand-drawn velocity, pauses, and easing curves for motion direction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub point_times_ms: Vec<f64>,
    /// Optional total duration in milliseconds (convenience summary for tempo/easing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    /// Optional selected layer/component/entity ID bound when this stroke was drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    /// Human-readable label of the bound layer/component (e.g. `"Wash lagoon"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

impl DoodleStroke {
    /// Compute a compact motion-tempo & easing profile from `points` + `point_times_ms`.
    pub fn motion_profile(&self) -> Option<DoodleMotionProfile> {
        if self.points.len() < 2 {
            return None;
        }
        let duration_ms = self
            .duration_ms
            .or_else(|| self.point_times_ms.last().copied())
            .filter(|d| d.is_finite() && *d >= 10.0)?;
        let mut total_len = 0.0f64;
        for w in self.points.windows(2) {
            total_len += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        }
        if total_len < 4.0 {
            return None;
        }
        let first = self.points[0];
        let last = self.points[self.points.len() - 1];
        let end_dist = (last[0] - first[0]).hypot(last[1] - first[1]);
        let closed_loop = total_len > 36.0 && end_dist < total_len * 0.22;
        let direction = if closed_loop || end_dist < 1e-3 {
            [0.0, 0.0]
        } else {
            [
                ((last[0] - first[0]) / end_dist * 1000.0).round() / 1000.0,
                ((last[1] - first[1]) / end_dist * 1000.0).round() / 1000.0,
            ]
        };

        let avg_speed = total_len / (duration_ms / 1000.0);
        let pacing = if duration_ms < 450.0 {
            "snappy"
        } else if duration_ms <= 1300.0 {
            "steady"
        } else {
            "slow"
        };

        // Derive easing curve by comparing average speeds across early / mid / late thirds.
        let easing_hint = if self.point_times_ms.len() == self.points.len()
            && self.points.len() >= 6
        {
            let t1 = duration_ms / 3.0;
            let t2 = (duration_ms * 2.0) / 3.0;
            let (mut d_early, mut dt_early) = (0.0, 0.0);
            let (mut d_mid, mut dt_mid) = (0.0, 0.0);
            let (mut d_late, mut dt_late) = (0.0, 0.0);
            for i in 1..self.points.len() {
                let seg_d = (self.points[i][0] - self.points[i - 1][0])
                    .hypot(self.points[i][1] - self.points[i - 1][1]);
                let seg_dt = (self.point_times_ms[i] - self.point_times_ms[i - 1]).max(0.0);
                let t_mid = (self.point_times_ms[i] + self.point_times_ms[i - 1]) * 0.5;
                if t_mid < t1 {
                    d_early += seg_d;
                    dt_early += seg_dt;
                } else if t_mid < t2 {
                    d_mid += seg_d;
                    dt_mid += seg_dt;
                } else {
                    d_late += seg_d;
                    dt_late += seg_dt;
                }
            }
            let v_early = if dt_early > 1.0 { d_early / dt_early } else { 0.0 };
            let v_mid = if dt_mid > 1.0 { d_mid / dt_mid } else { 0.0 };
            let v_late = if dt_late > 1.0 { d_late / dt_late } else { 0.0 };
            if v_mid < v_early * 0.45 && v_mid < v_late * 0.45 {
                "hold-mid"
            } else if v_early > v_late * 1.45 && v_early >= v_mid * 0.9 {
                "ease-out"
            } else if v_late > v_early * 1.45 && v_late >= v_mid * 0.9 {
                "ease-in"
            } else if v_mid > v_early * 1.3 && v_mid > v_late * 1.3 {
                "ease-in-out"
            } else {
                "linear"
            }
        } else {
            "linear"
        };

        Some(DoodleMotionProfile {
            duration_ms: duration_ms.round(),
            path_length_px: total_len.round(),
            avg_speed_px_per_sec: avg_speed.round(),
            pacing: pacing.to_string(),
            easing_hint: easing_hint.to_string(),
            direction,
            closed_loop,
        })
    }

    /// Serialize this stroke for AI briefs / `session_observe`, attaching the derived
    /// `motionProfile` (`durationMs`, `pacing`, `easingHint`, `direction`) when timing data exists.
    pub fn to_ai_json(&self) -> serde_json::Value {
        let mut val = serde_json::to_value(self).unwrap_or(serde_json::Value::Null);
        if let (Some(obj), Some(profile)) = (val.as_object_mut(), self.motion_profile()) {
            if let Ok(p_val) = serde_json::to_value(profile) {
                obj.insert("motionProfile".to_string(), p_val);
            }
        }
        val
    }
}

/// Ephemeral in-progress stroke streamed over the Volatile presence lane while drawing at 60Hz.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDoodleStroke {
    pub stroke_id: String,
    #[serde(default)]
    pub kind: DoodleStrokeKind,
    pub color: String,
    #[serde(default = "default_stroke_width")]
    pub width: f64,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<String>,
}

fn default_stroke_width() -> f64 {
    3.0
}

/// Per-workspace durable multiplayer doodle board.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoodleBoard {
    strokes: BTreeMap<String, DoodleStroke>,
}

impl DoodleBoard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn list(&self, document: Option<&str>) -> Vec<DoodleStroke> {
        let doc_filter = document
            .map(|d| d.trim().trim_start_matches('/').trim_start_matches("pc/"))
            .filter(|d| !d.is_empty());
        let mut out: Vec<DoodleStroke> = self
            .strokes
            .values()
            .filter(|s| match doc_filter {
                Some(filter) => s
                    .document
                    .as_deref()
                    .map(|d| d.trim_start_matches('/').trim_start_matches("pc/") == filter)
                    .unwrap_or(true),
                None => true,
            })
            .cloned()
            .collect();
        out.sort_by_key(|s| (s.created_at_ms, s.id.clone()));
        out
    }

    pub fn upsert(&mut self, mut stroke: DoodleStroke) -> Result<DoodleStroke, String> {
        if stroke.id.trim().is_empty() {
            return Err("Doodle stroke id cannot be empty.".to_string());
        }
        if stroke.points.is_empty() {
            return Err("Doodle stroke must contain at least one point.".to_string());
        }
        if stroke.points.len() > MAX_POINTS_PER_STROKE {
            stroke.points.truncate(MAX_POINTS_PER_STROKE);
        }
        if !stroke.point_times_ms.is_empty() {
            if stroke.point_times_ms.len() > stroke.points.len() {
                stroke.point_times_ms.truncate(stroke.points.len());
            }
            if stroke
                .point_times_ms
                .iter()
                .any(|t| !t.is_finite() || *t < 0.0)
            {
                stroke.point_times_ms.clear();
            }
        }
        if let Some(d) = stroke.duration_ms {
            if !d.is_finite() || d < 0.0 {
                stroke.duration_ms = None;
            }
        }
        if stroke.duration_ms.is_none() {
            stroke.duration_ms = stroke.point_times_ms.last().copied().filter(|d| *d > 0.0);
        }
        for pt in &stroke.points {
            if !pt[0].is_finite() || !pt[1].is_finite() {
                return Err("Doodle stroke points must be finite numbers.".to_string());
            }
        }
        stroke.width = stroke.width.clamp(1.0, 32.0);
        if !self.strokes.contains_key(&stroke.id) && self.strokes.len() >= MAX_DOODLE_STROKES {
            // Evict oldest stroke to keep the board bounded cleanly.
            if let Some(oldest_id) = self
                .strokes
                .values()
                .min_by_key(|s| s.created_at_ms)
                .map(|s| s.id.clone())
            {
                self.strokes.remove(&oldest_id);
            }
        }
        if let Some(existing) = self.strokes.get(&stroke.id) {
            stroke.created_at_ms = existing.created_at_ms;
        }
        self.strokes.insert(stroke.id.clone(), stroke.clone());
        Ok(stroke)
    }

    pub fn erase(&mut self, stroke_id: &str) -> Option<DoodleStroke> {
        self.strokes.remove(stroke_id)
    }

    pub fn clear(&mut self, document: Option<&str>) -> usize {
        let doc_filter = document
            .map(|d| d.trim().trim_start_matches('/').trim_start_matches("pc/"))
            .filter(|d| !d.is_empty());
        match doc_filter {
            Some(filter) => {
                let before = self.strokes.len();
                self.strokes.retain(|_, s| {
                    s.document
                        .as_deref()
                        .map(|d| d.trim_start_matches('/').trim_start_matches("pc/") != filter)
                        .unwrap_or(false)
                });
                before.saturating_sub(self.strokes.len())
            }
            None => {
                let count = self.strokes.len();
                self.strokes.clear();
                count
            }
        }
    }

    pub fn len(&self) -> usize {
        self.strokes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
    }

    pub fn encode_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("encode doodle.json: {e}"))
    }

    pub fn hydrate_from_json(&mut self, raw: &str) {
        if let Ok(parsed) = serde_json::from_str::<DoodleBoard>(raw) {
            self.strokes = parsed.strokes;
        }
    }

    pub fn load_from_dotproj_dir(&mut self, dir: &std::path::Path) {
        if !dir.is_dir() {
            return;
        }
        let path = dir.join("room").join("doodle.json");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            self.hydrate_from_json(&raw);
        }
    }

    pub fn persist_to_dotproj_dir(&self, dir: &std::path::Path) {
        if !dir.is_dir() {
            return;
        }
        let room_dir = dir.join("room");
        let path = room_dir.join("doodle.json");
        if self.strokes.is_empty() {
            let _ = std::fs::remove_file(&path);
            return;
        }
        if std::fs::create_dir_all(&room_dir).is_ok() {
            if let Ok(encoded) = self.encode_json() {
                let _ = std::fs::write(&path, encoded.as_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_profile_detects_snappy_ease_out_and_layer_binding() {
        // Fast start (0..100ms covers 220px), decelerating tail (100..320ms covers 40px)
        let stroke = DoodleStroke {
            id: "st-1".to_string(),
            kind: DoodleStrokeKind::Stroke,
            author_id: "human:craig".to_string(),
            author_name: "Craig".to_string(),
            color: "#f472b6".to_string(),
            width: 3.0,
            points: vec![
                [0.0, 0.0],
                [110.0, 0.0],
                [210.0, 0.0],
                [235.0, 0.0],
                [250.0, 0.0],
                [260.0, 0.0],
            ],
            point_times_ms: vec![0.0, 45.0, 95.0, 175.0, 250.0, 320.0],
            duration_ms: Some(320.0),
            target_id: Some("lagoon".to_string()),
            target_label: Some("Wash lagoon".to_string()),
            label: None,
            document: Some("scene.pc".to_string()),
            created_at_ms: 1,
            updated_at_ms: 1,
        };

        let profile = stroke.motion_profile().expect("motion profile");
        assert_eq!(profile.pacing, "snappy");
        assert_eq!(profile.easing_hint, "ease-out");
        assert_eq!(profile.closed_loop, false);
        assert!((profile.direction[0] - 1.0).abs() < 0.01);

        let ai = stroke.to_ai_json();
        assert_eq!(ai["targetId"], "lagoon");
        assert_eq!(ai["targetLabel"], "Wash lagoon");
        assert_eq!(ai["motionProfile"]["easingHint"], "ease-out");
        assert_eq!(ai["motionProfile"]["pacing"], "snappy");
    }
}
