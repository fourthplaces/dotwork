//! Lightweight zero-dependency loader for `dotwork.toml`.
//!
//! Shares the exact same schema as `scripts/dotwork-config.mjs`:
//! - `[paperclip]`: `dirs`, `entries`, `watch`, `tokens_entry`, `target`, `emit_dts`
//! - `[export]`: `player_js`
//! - `[mcp]`: `url`

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

pub const CONFIG_FILENAME: &str = "dotwork.toml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperclipConfig {
    pub dirs: Vec<String>,
    pub entries: Vec<String>,
    pub watch: Vec<String>,
    pub tokens_entry: Option<String>,
    pub target: String,
    pub emit_dts: bool,
}

impl Default for PaperclipConfig {
    fn default() -> Self {
        Self {
            dirs: Vec::new(),
            entries: Vec::new(),
            watch: Vec::new(),
            tokens_entry: None,
            target: "react".to_string(),
            emit_dts: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportConfig {
    pub player_js: String,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            player_js: "libs/player/dist/dotwork-player.js".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpConfig {
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DotworkConfig {
    pub config_path: Option<PathBuf>,
    pub root_dir: PathBuf,
    pub paperclip: PaperclipConfig,
    pub export: ExportConfig,
    pub mcp: McpConfig,
}

impl DotworkConfig {
    /// Locate `dotwork.toml` walking upward from `start_dir`.
    pub fn find(start_dir: &Path) -> Option<PathBuf> {
        let mut dir = if start_dir.is_file() {
            start_dir.parent()?.to_path_buf()
        } else {
            start_dir.to_path_buf()
        };
        loop {
            let candidate = dir.join(CONFIG_FILENAME);
            if candidate.is_file() {
                return Some(candidate);
            }
            if !dir.pop() {
                return None;
            }
        }
    }

    /// Load `dotwork.toml` starting from `start_dir` (or an explicit `dotwork.toml` file path).
    pub fn load(start_dir: &Path) -> Self {
        let config_path = if start_dir.is_file()
            && start_dir.file_name().and_then(|s| s.to_str()) == Some(CONFIG_FILENAME)
        {
            Some(start_dir.to_path_buf())
        } else {
            Self::find(start_dir)
        };

        let root_dir = config_path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| start_dir.to_path_buf());

        let mut cfg = Self {
            config_path: config_path.clone(),
            root_dir,
            paperclip: PaperclipConfig::default(),
            export: ExportConfig::default(),
            mcp: McpConfig::default(),
        };

        if let Some(ref path) = config_path {
            if let Ok(text) = fs::read_to_string(path) {
                cfg.apply_toml(&text);
            }
        }

        if cfg.paperclip.watch.is_empty() {
            let mut derived = cfg.paperclip.dirs.clone();
            for entry in &cfg.paperclip.entries {
                if let Some(parent) = Path::new(entry).parent() {
                    let s = parent.to_string_lossy().into_owned();
                    if !s.is_empty() && !derived.contains(&s) {
                        derived.push(s);
                    }
                }
            }
            cfg.paperclip.watch = derived;
        }

        cfg
    }

    /// Parse a subset of TOML (tables, scalars, multi-line string arrays, comments) into `self`.
    pub fn apply_toml(&mut self, text: &str) {
        let lines: Vec<&str> = text.lines().collect();
        let mut section = String::new();
        let mut idx = 0;

        while idx < lines.len() {
            let cleaned = strip_comment(lines[idx]).trim();
            if cleaned.is_empty() {
                idx += 1;
                continue;
            }
            if cleaned.starts_with('[') && cleaned.ends_with(']') && !cleaned.starts_with("[[") {
                section = cleaned[1..cleaned.len() - 1].trim().to_string();
                idx += 1;
                continue;
            }
            if let Some((raw_k, raw_v)) = cleaned.split_once('=') {
                let key = raw_k.trim();
                let mut val = raw_v.trim().to_string();
                if val.starts_with('[') {
                    while bracket_depth(&val) > 0 && idx + 1 < lines.len() {
                        idx += 1;
                        let part = strip_comment(lines[idx]).trim();
                        if !part.is_empty() {
                            val.push(' ');
                            val.push_str(part);
                        }
                    }
                    let items = parse_string_array(&val);
                    if section == "paperclip" {
                        match key {
                            "dirs" => self.paperclip.dirs = items,
                            "entries" => self.paperclip.entries = items,
                            "watch" => self.paperclip.watch = items,
                            _ => {}
                        }
                    }
                } else {
                    match (section.as_str(), key) {
                        ("paperclip", "tokens_entry") => {
                            let s = parse_string_scalar(&val);
                            self.paperclip.tokens_entry = if s.is_empty() { None } else { Some(s) };
                        }
                        ("paperclip", "target") => {
                            let s = parse_string_scalar(&val);
                            if !s.is_empty() {
                                self.paperclip.target = s;
                            }
                        }
                        ("paperclip", "emit_dts") => {
                            self.paperclip.emit_dts = val.trim() == "true";
                        }
                        ("export", "player_js") => {
                            let s = parse_string_scalar(&val);
                            if !s.is_empty() {
                                self.export.player_js = s;
                            }
                        }
                        ("mcp", "url") => {
                            let s = parse_string_scalar(&val);
                            self.mcp.url = if s.is_empty() { None } else { Some(s) };
                        }
                        _ => {}
                    }
                }
            }
            idx += 1;
        }
    }

    /// Resolve all Paperclip `.pc` files declared by `[paperclip].dirs` and `[paperclip].entries`.
    pub fn collect_paperclip_files(&self) -> Result<Vec<PathBuf>, String> {
        let mut out = Vec::new();
        for dir in &self.paperclip.dirs {
            let resolved = self.resolve_path(dir);
            if resolved.is_dir() {
                collect_pc_recursive(&resolved, &mut out)?;
            }
        }
        for entry in &self.paperclip.entries {
            let resolved = self.resolve_path(entry);
            if resolved.is_file() && !out.contains(&resolved) {
                out.push(resolved);
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    pub fn resolve_path(&self, rel_or_abs: &str) -> PathBuf {
        let p = Path::new(rel_or_abs);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.root_dir.join(p)
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "configPath": self.config_path.as_ref().map(|p| p.display().to_string()),
            "rootDir": self.root_dir.display().to_string(),
            "paperclip": {
                "dirs": self.paperclip.dirs,
                "entries": self.paperclip.entries,
                "watch": self.paperclip.watch,
                "tokensEntry": self.paperclip.tokens_entry,
                "target": self.paperclip.target,
                "emitDts": self.paperclip.emit_dts,
            },
            "export": {
                "playerJs": self.export.player_js,
            },
            "mcp": {
                "url": self.mcp.url,
            },
        })
    }
}

fn collect_pc_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|ent| ent.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_pc_recursive(&p, out)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("pc") {
            out.push(p);
        }
    }
    Ok(())
}

fn strip_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' => return &line[..i],
            _ => {}
        }
    }
    line
}

fn bracket_depth(text: &str) -> i32 {
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for ch in text.chars() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn parse_string_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        serde_json::from_str::<String>(trimmed)
            .unwrap_or_else(|_| trimmed[1..trimmed.len() - 1].to_string())
    } else if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2 {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or("");
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    for ch in inner.chars() {
        match in_quote {
            Some('"') => {
                if escaped {
                    cur.push(ch);
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    out.push(std::mem::take(&mut cur));
                    in_quote = None;
                } else {
                    cur.push(ch);
                }
            }
            Some('\'') => {
                if ch == '\'' {
                    out.push(std::mem::take(&mut cur));
                    in_quote = None;
                } else {
                    cur.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    in_quote = Some(ch);
                }
            }
            _ => {}
        }
    }
    out
}
