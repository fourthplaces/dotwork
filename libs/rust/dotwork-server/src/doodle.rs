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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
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
