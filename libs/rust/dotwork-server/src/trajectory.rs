//! Opt-in local trajectory logger for AI Paperclip authoring & visual verification evals.
//!
//! Strictly opt-in: does nothing unless `DOTWORK_LOG_TRAJECTORIES=1` (or `DOTWORK_TRAJECTORY_FILE`
//! / an explicit path) is configured. When enabled, appends compact JSONL records of accepted
//! `(request, before_pc, after_pc, screenshot_path)` trajectories to `~/.dotwork/trajectories.jsonl`
//! (or the configured path).

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::observe::now_epoch_ms;

static NEXT_TRAJ_SEQ: AtomicU64 = AtomicU64::new(1);

/// One accepted Paperclip authoring trajectory record persisted as a single JSONL line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrajectoryRecord {
    pub timestamp_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub request: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_pc: Option<String>,
    pub after_pc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot_path: Option<String>,
}

/// Resolve the active trajectory log path if opt-in logging is enabled; returns `None` by default.
pub fn resolve_trajectory_log_path(explicit_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit_path {
        if !p.as_os_str().is_empty() {
            return Some(p.to_path_buf());
        }
    }
    if let Ok(custom) = std::env::var("DOTWORK_TRAJECTORY_FILE") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if let Ok(flag) = std::env::var("DOTWORK_LOG_TRAJECTORIES") {
        let enabled = matches!(
            flag.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        );
        if enabled {
            let home = std::env::var("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("."));
            return Some(home.join(".dotwork").join("trajectories.jsonl"));
        }
    }
    None
}

/// Save an optional screenshot PNG next to `log_path` under `trajectory-shots/` and return its path.
pub fn save_trajectory_screenshot(log_path: &Path, png_bytes: &[u8]) -> Option<String> {
    if png_bytes.is_empty() {
        return None;
    }
    let dir = log_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("trajectory-shots");
    let _ = fs::create_dir_all(&dir);
    let seq = NEXT_TRAJ_SEQ.fetch_add(1, Ordering::Relaxed);
    let file = dir.join(format!("traj-{}-{seq}.png", now_epoch_ms()));
    fs::write(&file, png_bytes)
        .ok()
        .map(|()| file.to_string_lossy().to_string())
}

/// Append one [`TrajectoryRecord`] as a compact JSON line to `log_path`.
pub fn append_trajectory_record(log_path: &Path, record: &TrajectoryRecord) -> Result<(), String> {
    if let Some(parent) = log_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
    }
    let mut line = serde_json::to_string(record)
        .map_err(|e| format!("failed to serialize trajectory record: {e}"))?;
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|e| format!("failed to open {}: {e}", log_path.display()))?;
    file.write_all(line.as_bytes())
        .map_err(|e| format!("failed to append {}: {e}", log_path.display()))
}

/// Opt-in helper: if logging is enabled via `explicit_path` or env vars, persists the screenshot
/// (if provided) and appends a [`TrajectoryRecord`] to the JSONL file.
#[allow(clippy::too_many_arguments)]
pub fn maybe_log_trajectory(
    explicit_path: Option<&Path>,
    session_id: Option<String>,
    pc_path: Option<String>,
    request: String,
    before_pc: Option<String>,
    after_pc: String,
    png_bytes: Option<&[u8]>,
) -> Result<Option<PathBuf>, String> {
    let Some(log_path) = resolve_trajectory_log_path(explicit_path) else {
        return Ok(None);
    };
    let screenshot_path = png_bytes.and_then(|b| save_trajectory_screenshot(&log_path, b));
    let record = TrajectoryRecord {
        timestamp_ms: now_epoch_ms(),
        session_id,
        path: pc_path,
        request,
        before_pc,
        after_pc,
        screenshot_path,
    };
    append_trajectory_record(&log_path, &record)?;
    Ok(Some(log_path))
}
