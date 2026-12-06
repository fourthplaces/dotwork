//! Engine-agnostic Feedback & Refinement Flywheel for Dotwork.
//!
//! Captures structured user & AI feedback from Studio Chat, MCP agents, or HTTP callers,
//! enriches each item with live session telemetry + canvas screenshot path, persists to a
//! portable local JSONL log (`~/.dotwork/feedback.jsonl` or `DOTWORK_FEEDBACK_FILE`),
//! streams live SSE updates to any sidecar agent ("ear"), and optionally files labeled
//! GitHub Issues via `gh issue create`.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::observe::now_epoch_ms;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackStatus {
    Open,
    InProgress,
    Resolved,
    Dismissed,
}

impl FeedbackStatus {
    pub fn parse_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" => Some(Self::Open),
            "in_progress" | "in-progress" | "inprogress" | "working" => Some(Self::InProgress),
            "resolved" | "done" | "fixed" | "closed" => Some(Self::Resolved),
            "dismissed" | "wontfix" | "ignored" => Some(Self::Dismissed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackItem {
    pub id: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub status: FeedbackStatus,
    pub message: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_entity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perf: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtime_errors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_issue_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_note: Option<String>,
}

fn default_category() -> String {
    "studio-feedback".to_string()
}

fn default_source() -> String {
    "studio".to_string()
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitFeedbackInput {
    pub message: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub project_title: Option<String>,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub selected_entity: Option<String>,
    #[serde(default)]
    pub context_text: Option<String>,
    #[serde(default)]
    pub file_github_issue: bool,
    #[serde(default)]
    pub github_repo: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackEvent {
    pub event_type: String,
    pub item: FeedbackItem,
}

static NEXT_FEEDBACK_SEQ: AtomicU64 = AtomicU64::new(1);

fn default_feedback_paths() -> (PathBuf, PathBuf) {
    if let Ok(custom) = std::env::var("DOTWORK_FEEDBACK_FILE") {
        let p = PathBuf::from(custom);
        let shots = p
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("feedback-shots");
        return (p, shots);
    }
    // Keep automated `cargo test` runs completely isolated from the developer's `~/.dotwork/feedback.jsonl`.
    if let Ok(exe) = std::env::current_exe() {
        let s = exe.to_string_lossy();
        if s.contains("/target/debug/deps/") || s.contains("/target/release/deps/") {
            let dir = std::env::temp_dir().join(format!("dotwork-test-feedback-{}", std::process::id()));
            return (dir.join("feedback.jsonl"), dir.join("feedback-shots"));
        }
    }
    let home = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let base = home.join(".dotwork");
    (base.join("feedback.jsonl"), base.join("feedback-shots"))
}

pub struct FeedbackStore {
    log_path: PathBuf,
    shots_dir: PathBuf,
    items: RwLock<Vec<FeedbackItem>>,
    events: broadcast::Sender<FeedbackEvent>,
}

impl FeedbackStore {
    pub fn from_env() -> Self {
        let (log_path, shots_dir) = default_feedback_paths();
        Self::at_paths(log_path, shots_dir)
    }

    pub fn at_paths(log_path: PathBuf, shots_dir: PathBuf) -> Self {
        let loaded = load_jsonl(&log_path);
        let (events, _) = broadcast::channel(128);
        Self {
            log_path,
            shots_dir,
            items: RwLock::new(loaded),
            events,
        }
    }

    pub fn log_path(&self) -> &PathBuf {
        &self.log_path
    }

    pub fn subscribe(&self) -> broadcast::Receiver<FeedbackEvent> {
        self.events.subscribe()
    }

    pub fn save_screenshot(&self, feedback_id: &str, png_bytes: &[u8]) -> Option<String> {
        if png_bytes.is_empty() {
            return None;
        }
        let _ = fs::create_dir_all(&self.shots_dir);
        let path = self.shots_dir.join(format!("{feedback_id}.png"));
        if fs::write(&path, png_bytes).is_ok() {
            Some(path.to_string_lossy().to_string())
        } else {
            None
        }
    }

    pub fn next_id(&self) -> String {
        let seq = NEXT_FEEDBACK_SEQ.fetch_add(1, Ordering::Relaxed);
        format!("fb-{}-{seq}", now_epoch_ms())
    }

    pub fn record(&self, item: FeedbackItem) -> Result<FeedbackItem, String> {
        {
            let mut guard = self.items.write().expect("feedback lock");
            guard.push(item.clone());
            append_jsonl(&self.log_path, &item)?;
        }
        let _ = self.events.send(FeedbackEvent {
            event_type: "feedback_created".to_string(),
            item: item.clone(),
        });
        Ok(item)
    }

    pub fn list(&self, status_filter: Option<FeedbackStatus>, limit: usize) -> Vec<FeedbackItem> {
        let guard = self.items.read().expect("feedback lock");
        guard
            .iter()
            .rev()
            .filter(|i| status_filter.map(|s| i.status == s).unwrap_or(true))
            .take(limit.clamp(1, 200))
            .cloned()
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<FeedbackItem> {
        let guard = self.items.read().expect("feedback lock");
        guard.iter().find(|i| i.id == id).cloned()
    }

    pub fn update_status(
        &self,
        id: &str,
        status: FeedbackStatus,
        resolution_note: Option<String>,
    ) -> Result<FeedbackItem, String> {
        let updated = {
            let mut guard = self.items.write().expect("feedback lock");
            let Some(item) = guard.iter_mut().find(|i| i.id == id) else {
                return Err(format!("Feedback item \"{id}\" not found."));
            };
            item.status = status;
            item.updated_at_ms = now_epoch_ms();
            if let Some(note) = resolution_note {
                let clean = note.trim().to_string();
                if !clean.is_empty() {
                    item.resolution_note = Some(clean);
                }
            }
            let cloned = item.clone();
            rewrite_jsonl(&self.log_path, &guard)?;
            cloned
        };
        let _ = self.events.send(FeedbackEvent {
            event_type: "feedback_updated".to_string(),
            item: updated.clone(),
        });
        Ok(updated)
    }

    pub fn set_github_issue_url(&self, id: &str, url: String) -> Result<FeedbackItem, String> {
        let updated = {
            let mut guard = self.items.write().expect("feedback lock");
            let Some(item) = guard.iter_mut().find(|i| i.id == id) else {
                return Err(format!("Feedback item \"{id}\" not found."));
            };
            item.github_issue_url = Some(url);
            item.updated_at_ms = now_epoch_ms();
            let cloned = item.clone();
            rewrite_jsonl(&self.log_path, &guard)?;
            cloned
        };
        let _ = self.events.send(FeedbackEvent {
            event_type: "feedback_updated".to_string(),
            item: updated.clone(),
        });
        Ok(updated)
    }

    /// File an existing feedback item as a labeled GitHub Issue using the authenticated `gh` CLI.
    pub fn file_github_issue(
        &self,
        id: &str,
        repo_override: Option<&str>,
    ) -> Result<FeedbackItem, String> {
        let item = self
            .get(id)
            .ok_or_else(|| format!("Feedback item \"{id}\" not found."))?;
        if item.github_issue_url.is_some() {
            return Ok(item);
        }
        let repo = repo_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                std::env::var("DOTWORK_FEEDBACK_GITHUB_REPO")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| "fourthplaces/dotwork".to_string());

        let short_title: String = item
            .message
            .lines()
            .next()
            .unwrap_or("Dotwork Studio feedback")
            .trim()
            .chars()
            .take(72)
            .collect();
        let title = format!("[Dotwork Feedback] {short_title}");

        let mut body = format!("### Feedback\n{}\n\n### Context\n", item.message);
        body.push_str(&format!("- **Feedback ID:** `{}`\n", item.id));
        body.push_str(&format!("- **Category:** `{}`\n", item.category));
        body.push_str(&format!("- **Source:** `{}`\n", item.source));
        if let Some(ref proj) = item.project_title {
            body.push_str(&format!("- **Project:** {proj}\n"));
        }
        if let Some(ref eng) = item.engine {
            body.push_str(&format!("- **Engine:** `{eng}`\n"));
        }
        if let Some(ref ent) = item.selected_entity {
            body.push_str(&format!("- **Selected Entity:** `{ent}`\n"));
        }
        if let Some(ref perf) = item.perf {
            body.push_str(&format!("- **Live Perf:** `{}`\n", perf));
        }
        if let Some(ref ctx) = item.context_text {
            body.push_str(&format!("\n### Related Chat Context\n> {}\n", ctx.replace('\n', "\n> ")));
        }
        if !item.runtime_errors.is_empty() {
            body.push_str("\n### Runtime Errors\n```\n");
            for e in &item.runtime_errors {
                body.push_str(e);
                body.push('\n');
            }
            body.push_str("```\n");
        }

        let gh_bin = find_gh_binary().ok_or_else(|| {
            "GitHub CLI (`gh`) not found on PATH. Install & run `gh auth login` to file issues."
                .to_string()
        })?;

        // Try with label first; if the repo doesn't have the label yet, fall back cleanly without it.
        let run_create = |with_label: bool| {
            let mut cmd = std::process::Command::new(&gh_bin);
            cmd.args(["issue", "create", "--repo", &repo, "--title", &title, "--body", &body]);
            if with_label {
                cmd.args(["--label", "dotwork-feedback"]);
            }
            cmd.output()
        };

        let out = match run_create(true) {
            Ok(o) if o.status.success() => o,
            _ => run_create(false).map_err(|e| format!("Failed to invoke gh: {e}"))?,
        };
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("gh issue create failed: {stderr}"));
        }
        let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
        self.set_github_issue_url(id, url)
    }

    pub fn summary_json(&self) -> Value {
        let guard = self.items.read().expect("feedback lock");
        let open_count = guard
            .iter()
            .filter(|i| i.status == FeedbackStatus::Open || i.status == FeedbackStatus::InProgress)
            .count();
        json!({
            "logPath": self.log_path.to_string_lossy(),
            "total": guard.len(),
            "open": open_count,
        })
    }
}

fn find_gh_binary() -> Option<PathBuf> {
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let cand = dir.join("gh");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    for cand in ["/opt/homebrew/bin/gh", "/usr/local/bin/gh", "/usr/bin/gh"] {
        let p = PathBuf::from(cand);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn load_jsonl(path: &PathBuf) -> Vec<FeedbackItem> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<FeedbackItem>(l).ok())
        .collect()
}

fn append_jsonl(path: &PathBuf, item: &FeedbackItem) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create feedback dir: {e}"))?;
    }
    let line = serde_json::to_string(item).map_err(|e| format!("serialize feedback: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("open feedback log: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("write feedback log: {e}"))
}

fn rewrite_jsonl(path: &PathBuf, items: &[FeedbackItem]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create feedback dir: {e}"))?;
    }
    let mut buf = String::new();
    for item in items {
        let line = serde_json::to_string(item).map_err(|e| format!("serialize feedback: {e}"))?;
        buf.push_str(&line);
        buf.push('\n');
    }
    fs::write(path, buf).map_err(|e| format!("rewrite feedback log: {e}"))
}
