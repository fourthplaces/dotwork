//! `.dotproj` — deterministic ZIP (or exploded Git-friendly folder) project archive for
//! Dotwork Desktop & Studio hosts.
//!
//! Layout inside a `.dotproj` archive (or directory):
//! - `project.json` — project manifest (`format: "dotwork.project"`, `version: 1`, designs, sources, `.pc` entrypoints, conversation threads)
//! - `preview.png` — optional thumbnail stored uncompressed (`Stored`) for instant Gallery previews
//! - `sources/<path>` — immutable dropped attachments & `sources/derived/<path>` machine caches (cutouts, video contact sheets)
//! - `pc/<path>` — authored Paperclip `.pc` source files (`theme.pc`, `brushwork.pc`, `skin.pc`, `card.pc`)
//! - `conversations/<thread>.jsonl` — lightweight reference-based Designer + MCP chat history (never inlines raw media blobs)
//! - `designs/<id>.dotwork` — compiled portable `.dotwork` runtime bundles (JSON or ZIP)
//! - `assets/<key>` — embedded runtime project assets (e.g. `assets/book.json` for Brushwork books)

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

pub const DOTPROJ_FORMAT: &str = "dotwork.project";
pub const DOTPROJ_VERSION: u32 = 1;
pub const DOTPROJ_EXTENSION: &str = "dotproj";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceRole {
    #[default]
    Subject,
    StyleRef,
    MotionRef,
    PaletteRef,
    Audio,
    Note,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceStorage {
    #[default]
    Embedded,
    Linked,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DerivedArtifact {
    /// e.g. `"thumbnail"`, `"contact-sheet"`, `"cutout"`, `"mask"`, `"layer"`, `"painting"`
    pub kind: String,
    /// Relative path inside `sources/` (e.g. `"derived/<id>-sheet.png"`).
    pub path: String,
    pub media_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSourceItem {
    pub id: String,
    pub filename: String,
    pub media_type: String,
    pub sha256: String,
    pub bytes_len: u64,
    #[serde(default)]
    pub role: SourceRole,
    #[serde(default)]
    pub storage: SourceStorage,
    /// Relative path inside `sources/` when embedded (e.g. `"src-a1b2-sketch.png"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedded_path: Option<String>,
    /// Original disk path when `storage == Linked` (for heavy movies/audio).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived: Vec<DerivedArtifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub added_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PcEntrypoint {
    pub id: String,
    /// Relative path under `pc/` (e.g. `"theme.pc"`, `"brushwork.pc"`, `"skin.pc"`).
    pub path: String,
    /// Effective Paperclip target (`"any"`, `"dotwork/brushwork"`, `"dotwork/skin"`, `"html"`).
    pub target: String,
    pub label: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuickReplyOption {
    pub label: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMessage {
    pub id: String,
    pub at_ms: u64,
    /// `"user"` | `"assistant"` | `"system"` | `"mcp"`
    pub role: String,
    pub author: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pc_files_touched: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quick_replies: Vec<QuickReplyOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DotprojDesignEntry {
    pub id: String,
    pub name: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DotprojManifest {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// Optional explicit Studio engine (`"render-module"` or `"particle"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Optional starter render module ID (e.g. `"currents-wgsl"`, `"tide-wgsl"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_module_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_design_id: Option<String>,
    #[serde(default)]
    pub designs: Vec<DotprojDesignEntry>,
    /// Multi-media source attachments (images, sketches, videos, audio, notes).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ProjectSourceItem>,
    /// Authored Paperclip `.pc` entrypoints inside `pc/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pc_entries: Vec<PcEntrypoint>,
    /// Named conversation thread logs stored under `conversations/<thread>.jsonl`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conversations: Vec<String>,
    /// Project-level font declarations (web stylesheets or local fonts under `assets/`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<paperclip::FontConfig>,
    /// Project-level global stylesheet URLs or inline CSS paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global_styles: Vec<String>,
    /// Optional asset resolution/embedding policy shared with `dotwork.toml`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets: Option<paperclip::AssetPolicy>,
    /// Optional multi-target emit profiles shared with `dotwork.toml`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<paperclip::TargetEmitConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// Fast gallery summary read from `project.json` + `preview.png` without unpacking embedded `.dotwork`s.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotprojSummary {
    pub manifest: DotprojManifest,
    #[serde(skip_serializing)]
    pub preview_png: Option<Vec<u8>>,
}

/// Full in-memory `.dotproj` archive (works identically for single-file ZIP and exploded folder).
#[derive(Debug, Clone)]
pub struct DotprojArchive {
    pub manifest: DotprojManifest,
    pub preview_png: Option<Vec<u8>>,
    /// Map of design id -> raw `.dotwork` bundle bytes (JSON or ZIP).
    pub design_bundles: BTreeMap<String, Vec<u8>>,
    /// Map of relative path under `assets/` -> raw asset bytes (e.g. `book.json`).
    pub assets: BTreeMap<String, Vec<u8>>,
    /// Map of relative path under `sources/` -> raw source or `derived/` bytes.
    pub sources_files: BTreeMap<String, Vec<u8>>,
    /// Map of relative path under `pc/` -> UTF-8 Paperclip `.pc` source text.
    pub pc_files: BTreeMap<String, String>,
    /// Map of relative path under `code/` -> UTF-8 backing component / behavior script source (`*.ts`, `*.tsx`, `*.js`).
    pub code_files: BTreeMap<String, String>,
    /// Map of relative path under `engines/` -> custom vibe-coded engine files (`<name>/schema.json`, `<name>/engine.ts`).
    pub engine_files: BTreeMap<String, String>,
    /// Map of thread name -> reference-based chat messages (`conversations/<thread>.jsonl`).
    pub conversation_logs: BTreeMap<String, Vec<ConversationMessage>>,
    /// Unified Multiplayer Design Room threads (`room/threads.json`), append-only messages
    /// (`room/messages.jsonl`), and persistent multiplayer canvas doodle board (`room/doodle.json`).
    pub room_threads_json: Option<String>,
    pub room_messages_jsonl: Option<String>,
    pub room_doodle_json: Option<String>,
}

fn fixed_time() -> DateTime {
    DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).expect("valid ZIP epoch")
}

fn sanitize_rel_subpath(raw: &str, expected_prefix: &str) -> Result<String, String> {
    let mut cur = raw.trim();
    loop {
        let next = cur.trim_start_matches('/').trim_start_matches("./");
        let next = if !expected_prefix.is_empty() {
            next.strip_prefix(expected_prefix).unwrap_or(next)
        } else {
            next
        };
        if next == cur {
            break;
        }
        cur = next;
    }
    if cur.is_empty()
        || cur.starts_with('/')
        || cur.contains('\\')
        || Path::new(cur)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(format!("unsafe archive path \"{raw}\""));
    }
    Ok(cur.to_string())
}

fn sanitize_entry_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "design".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn encode_jsonl(messages: &[ConversationMessage]) -> Result<Vec<u8>, String> {
    let mut out = String::new();
    for msg in messages {
        let line = serde_json::to_string(msg).map_err(|e| e.to_string())?;
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn decode_jsonl(text: &str) -> Vec<ConversationMessage> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<ConversationMessage>(l).ok())
        .collect()
}

/// Controls whether `DotprojArchive::write_dir_with_options` updates on-disk active entry / design
/// pointers (`ExplicitSave`) or preserves the existing manifest's active selection during implicit
/// autosaves so read-only preview switches do not dirty tracked fixture manifests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePreservation {
    ExplicitSave,
    PreserveExisting,
}

impl DotprojArchive {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            manifest: DotprojManifest {
                format: DOTPROJ_FORMAT.to_string(),
                version: DOTPROJ_VERSION,
                id: id.into(),
                title: title.into(),
                about: None,
                engine: None,
                render_module_id: None,
                active_design_id: None,
                designs: Vec::new(),
                sources: Vec::new(),
                pc_entries: Vec::new(),
                conversations: Vec::new(),
                fonts: Vec::new(),
                global_styles: Vec::new(),
                assets: None,
                targets: Vec::new(),
                created_at: None,
                updated_at: None,
            },
            preview_png: None,
            design_bundles: BTreeMap::new(),
            assets: BTreeMap::new(),
            sources_files: BTreeMap::new(),
            pc_files: BTreeMap::new(),
            code_files: BTreeMap::new(),
            engine_files: BTreeMap::new(),
            conversation_logs: BTreeMap::new(),
            room_threads_json: None,
            room_messages_jsonl: None,
            room_doodle_json: None,
        }
    }

    pub fn add_design(
        &mut self,
        id: impl Into<String>,
        name: impl Into<String>,
        dotwork_bytes: Vec<u8>,
        skin_hash: Option<String>,
    ) {
        let id = sanitize_entry_name(&id.into());
        let file = format!("designs/{id}.dotwork");
        self.manifest.designs.retain(|d| d.id != id);
        self.manifest.designs.push(DotprojDesignEntry {
            id: id.clone(),
            name: name.into(),
            file,
            skin_hash,
            updated_at: None,
        });
        if self.manifest.active_design_id.is_none() {
            self.manifest.active_design_id = Some(id.clone());
        }
        self.design_bundles.insert(id, dotwork_bytes);
    }

    /// Encode this archive as deterministic ZIP bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let mut manifest = self.manifest.clone();
        if manifest.conversations.is_empty() && !self.conversation_logs.is_empty() {
            manifest.conversations = self.conversation_logs.keys().cloned().collect();
        }

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let stored = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .last_modified_time(fixed_time())
                .unix_permissions(0o644);
            let deflated = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .last_modified_time(fixed_time())
                .unix_permissions(0o644);

            // 1. Store preview.png uncompressed first for fast Gallery reads.
            if let Some(ref png) = self.preview_png {
                zip.start_file("preview.png", stored).map_err(|e| e.to_string())?;
                zip.write_all(png).map_err(|e| e.to_string())?;
            }

            // 2. Manifest
            let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
            zip.start_file("project.json", deflated).map_err(|e| e.to_string())?;
            zip.write_all(&manifest_json).map_err(|e| e.to_string())?;

            // 3. Embedded .dotwork bundles (deterministic sorted order)
            for (id, bytes) in &self.design_bundles {
                let entry_path = manifest
                    .designs
                    .iter()
                    .find(|d| &d.id == id)
                    .map(|d| d.file.clone())
                    .unwrap_or_else(|| format!("designs/{id}.dotwork"));
                let opts = if bytes.starts_with(b"PK\x03\x04") {
                    stored
                } else {
                    deflated
                };
                zip.start_file(entry_path, opts).map_err(|e| e.to_string())?;
                zip.write_all(bytes).map_err(|e| e.to_string())?;
            }

            // 4. Embedded Paperclip `.pc` source files
            for (rel, text) in &self.pc_files {
                let clean = rel.trim_start_matches('/');
                if clean.contains("..") || clean.is_empty() {
                    continue;
                }
                let path = if clean.starts_with("pc/") {
                    clean.to_string()
                } else {
                    format!("pc/{clean}")
                };
                zip.start_file(path, deflated).map_err(|e| e.to_string())?;
                zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            }

            // 4b. Embedded backing component / behavior script files under `code/`
            for (rel, text) in &self.code_files {
                let clean = rel.trim_start_matches('/');
                if clean.contains("..") || clean.is_empty() {
                    continue;
                }
                let path = if clean.starts_with("code/") {
                    clean.to_string()
                } else {
                    format!("code/{clean}")
                };
                zip.start_file(path, deflated).map_err(|e| e.to_string())?;
                zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            }

            // 4c. Embedded custom rendering engines under `engines/`
            for (rel, text) in &self.engine_files {
                let clean = rel.trim_start_matches('/');
                if clean.contains("..") || clean.is_empty() {
                    continue;
                }
                let path = if clean.starts_with("engines/") {
                    clean.to_string()
                } else {
                    format!("engines/{clean}")
                };
                zip.start_file(path, deflated).map_err(|e| e.to_string())?;
                zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            }

            // 5. Embedded conversation JSONL logs + unified Room state (`room/`)
            for (thread, msgs) in &self.conversation_logs {
                let clean = sanitize_entry_name(thread);
                let path = format!("conversations/{clean}.jsonl");
                let bytes = encode_jsonl(msgs)?;
                zip.start_file(path, deflated).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
            }
            if let Some(ref raw) = self.room_threads_json {
                zip.start_file("room/threads.json", deflated).map_err(|e| e.to_string())?;
                zip.write_all(raw.as_bytes()).map_err(|e| e.to_string())?;
            }
            if let Some(ref raw) = self.room_messages_jsonl {
                zip.start_file("room/messages.jsonl", deflated).map_err(|e| e.to_string())?;
                zip.write_all(raw.as_bytes()).map_err(|e| e.to_string())?;
            }
            if let Some(ref raw) = self.room_doodle_json {
                zip.start_file("room/doodle.json", deflated).map_err(|e| e.to_string())?;
                zip.write_all(raw.as_bytes()).map_err(|e| e.to_string())?;
            }

            // 6. Embedded sources & derived intermediates
            for (rel, bytes) in &self.sources_files {
                let clean = rel.trim_start_matches('/');
                if clean.contains("..") || clean.is_empty() {
                    continue;
                }
                let path = if clean.starts_with("sources/") {
                    clean.to_string()
                } else {
                    format!("sources/{clean}")
                };
                let opts = if clean.ends_with(".json") || clean.ends_with(".svg") || clean.ends_with(".txt") || clean.ends_with(".md") {
                    deflated
                } else {
                    stored
                };
                zip.start_file(path, opts).map_err(|e| e.to_string())?;
                zip.write_all(bytes).map_err(|e| e.to_string())?;
            }

            // 7. Embedded runtime project assets (e.g. `assets/book.json`)
            for (rel, bytes) in &self.assets {
                let clean = rel.trim_start_matches('/');
                if clean.contains("..") || clean.is_empty() {
                    continue;
                }
                let path = if clean.starts_with("assets/") {
                    clean.to_string()
                } else {
                    format!("assets/{clean}")
                };
                let opts = if clean.ends_with(".json") { deflated } else { stored };
                zip.start_file(path, opts).map_err(|e| e.to_string())?;
                zip.write_all(bytes).map_err(|e| e.to_string())?;
            }

            zip.finish().map_err(|e| e.to_string())?;
        }
        Ok(cursor.into_inner())
    }

    pub fn write_file(&self, path: &Path) -> Result<(), String> {
        static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let bytes = self.to_bytes()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!("dotproj.{}.{seq}.tmp", std::process::id()));
        if let Err(e) = std::fs::write(&tmp, &bytes) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("write {}: {e}", tmp.display()));
        }
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("rename to {}: {e}", path.display()));
        }
        Ok(())
    }

    /// Write this project as an exploded, Git-friendly directory with identical layout.
    pub fn write_dir(&self, dir: &Path) -> Result<(), String> {
        self.write_dir_with_options(dir, ActivePreservation::ExplicitSave)
    }

    /// Write this project as an exploded directory. Under [`ActivePreservation::PreserveExisting`],
    /// existing `pcEntries[].active` flags (and `activeDesignId`) are preserved when the previously
    /// active entry/design still exists and no brand-new entry was added as active.
    pub fn write_dir_with_options(
        &self,
        dir: &Path,
        preservation: ActivePreservation,
    ) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
        let mut manifest = self.manifest.clone();
        if manifest.conversations.is_empty() && !self.conversation_logs.is_empty() {
            manifest.conversations = self.conversation_logs.keys().cloned().collect();
        }
        if preservation == ActivePreservation::PreserveExisting {
            if let Ok(raw) = std::fs::read_to_string(dir.join("project.json")) {
                if let Ok(existing) = serde_json::from_str::<DotprojManifest>(&raw) {
                    let existing_active: std::collections::HashMap<&str, bool> = existing
                        .pc_entries
                        .iter()
                        .map(|e| (e.path.as_str(), e.active))
                        .collect();
                    let has_surviving_old_active = manifest
                        .pc_entries
                        .iter()
                        .any(|e| existing_active.get(e.path.as_str()).copied() == Some(true));
                    let has_new_active = manifest
                        .pc_entries
                        .iter()
                        .any(|e| !existing_active.contains_key(e.path.as_str()) && e.active);
                    if has_surviving_old_active && !has_new_active {
                        for entry in &mut manifest.pc_entries {
                            entry.active = existing_active
                                .get(entry.path.as_str())
                                .copied()
                                .unwrap_or(false);
                        }
                    }
                    if let Some(ref prev_design_id) = existing.active_design_id {
                        let prev_survives = manifest.designs.iter().any(|d| &d.id == prev_design_id);
                        let active_is_new_design = manifest
                            .active_design_id
                            .as_ref()
                            .is_some_and(|id| !existing.designs.iter().any(|d| &d.id == id));
                        if prev_survives && !active_is_new_design {
                            manifest.active_design_id = Some(prev_design_id.clone());
                        }
                    }
                }
            }
        }
        static DIR_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        let manifest_dst = dir.join("project.json");
        let seq = DIR_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let manifest_tmp = dir.join(format!("project.json.{}.{seq}.tmp", std::process::id()));
        if let Err(e) = std::fs::write(&manifest_tmp, manifest_json) {
            let _ = std::fs::remove_file(&manifest_tmp);
            return Err(e.to_string());
        }
        if let Err(e) = std::fs::rename(&manifest_tmp, &manifest_dst) {
            let _ = std::fs::remove_file(&manifest_tmp);
            return Err(e.to_string());
        }
        if let Some(ref png) = self.preview_png {
            std::fs::write(dir.join("preview.png"), png).map_err(|e| e.to_string())?;
        }
        for (id, bytes) in &self.design_bundles {
            let entry_path = manifest
                .designs
                .iter()
                .find(|d| &d.id == id)
                .map(|d| d.file.clone())
                .unwrap_or_else(|| format!("designs/{id}.dotwork"));
            let safe = sanitize_rel_subpath(&entry_path, "")?;
            let dst = dir.join(safe);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, bytes).map_err(|e| e.to_string())?;
        }
        for (rel, text) in &self.pc_files {
            let Ok(clean) = sanitize_rel_subpath(rel, "pc/") else {
                continue;
            };
            let dst = dir.join("pc").join(clean);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        for (rel, text) in &self.code_files {
            let Ok(clean) = sanitize_rel_subpath(rel, "code/") else {
                continue;
            };
            let dst = dir.join("code").join(clean);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        for (rel, text) in &self.engine_files {
            let Ok(clean) = sanitize_rel_subpath(rel, "engines/") else {
                continue;
            };
            let dst = dir.join("engines").join(clean);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        for (thread, msgs) in &self.conversation_logs {
            let dst = dir
                .join("conversations")
                .join(format!("{}.jsonl", sanitize_entry_name(thread)));
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, encode_jsonl(msgs)?).map_err(|e| e.to_string())?;
        }
        if let Some(ref raw) = self.room_threads_json {
            let dst = dir.join("room").join("threads.json");
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, raw.as_bytes()).map_err(|e| e.to_string())?;
        }
        if let Some(ref raw) = self.room_messages_jsonl {
            let dst = dir.join("room").join("messages.jsonl");
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, raw.as_bytes()).map_err(|e| e.to_string())?;
        }
        if let Some(ref raw) = self.room_doodle_json {
            let dst = dir.join("room").join("doodle.json");
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, raw.as_bytes()).map_err(|e| e.to_string())?;
        }
        for (rel, bytes) in &self.sources_files {
            let Ok(clean) = sanitize_rel_subpath(rel, "sources/") else {
                continue;
            };
            let dst = dir.join("sources").join(clean);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, bytes).map_err(|e| e.to_string())?;
        }
        for (rel, bytes) in &self.assets {
            let Ok(clean) = sanitize_rel_subpath(rel, "assets/") else {
                continue;
            };
            let dst = dir.join("assets").join(clean);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(dst, bytes).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn read_file(path: &Path) -> Result<Self, String> {
        if path.is_dir() {
            return Self::from_dir(path);
        }
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        Self::from_bytes(&bytes)
    }

    /// Read an exploded project directory containing `project.json`.
    pub fn from_dir(dir: &Path) -> Result<Self, String> {
        let raw_manifest = std::fs::read_to_string(dir.join("project.json"))
            .map_err(|e| format!("read project.json: {e}"))?;
        let manifest: DotprojManifest =
            serde_json::from_str(&raw_manifest).map_err(|e| format!("invalid project.json: {e}"))?;
        if manifest.format != DOTPROJ_FORMAT {
            return Err(format!("unexpected project format \"{}\"", manifest.format));
        }
        let preview_png = std::fs::read(dir.join("preview.png")).ok();
        let mut design_bundles = BTreeMap::new();
        for entry in &manifest.designs {
            let safe = sanitize_rel_subpath(&entry.file, "")
                .map_err(|_| format!("invalid design path \"{}\"", entry.file))?;
            let bytes = std::fs::read(dir.join(&safe))
                .map_err(|e| format!("read {}: {e}", entry.file))?;
            design_bundles.insert(entry.id.clone(), bytes);
        }
        let assets = collect_dir_files(&dir.join("assets"))?;
        let sources_files = collect_dir_files(&dir.join("sources"))?;
        let pc_raw = collect_dir_files(&dir.join("pc"))?;
        let mut pc_files = BTreeMap::new();
        for (k, v) in pc_raw {
            if let Ok(s) = String::from_utf8(v) {
                pc_files.insert(k, s);
            }
        }
        let code_raw = collect_dir_files(&dir.join("code"))?;
        let mut code_files = BTreeMap::new();
        for (k, v) in code_raw {
            if let Ok(s) = String::from_utf8(v) {
                code_files.insert(k, s);
            }
        }
        let engine_raw = collect_dir_files(&dir.join("engines"))?;
        let mut engine_files = BTreeMap::new();
        for (k, v) in engine_raw {
            if let Ok(s) = String::from_utf8(v) {
                engine_files.insert(k, s);
            }
        }
        let conv_raw = collect_dir_files(&dir.join("conversations"))?;
        let mut conversation_logs = BTreeMap::new();
        for (k, v) in conv_raw {
            if let Some(stem) = k.strip_suffix(".jsonl") {
                if let Ok(text) = String::from_utf8(v) {
                    conversation_logs.insert(stem.to_string(), decode_jsonl(&text));
                }
            }
        }
        let room_threads_json = std::fs::read_to_string(dir.join("room").join("threads.json")).ok();
        let room_messages_jsonl = std::fs::read_to_string(dir.join("room").join("messages.jsonl")).ok();
        let room_doodle_json = std::fs::read_to_string(dir.join("room").join("doodle.json")).ok();
        Ok(Self {
            manifest,
            preview_png,
            design_bundles,
            assets,
            sources_files,
            pc_files,
            code_files,
            engine_files,
            conversation_logs,
            room_threads_json,
            room_messages_jsonl,
            room_doodle_json,
        })
    }

    pub fn read_summary(path: &Path) -> Result<DotprojSummary, String> {
        if path.is_dir() {
            let raw = std::fs::read_to_string(path.join("project.json"))
                .map_err(|e| format!("read project.json: {e}"))?;
            let manifest: DotprojManifest =
                serde_json::from_str(&raw).map_err(|e| format!("invalid project.json: {e}"))?;
            if manifest.format != DOTPROJ_FORMAT {
                return Err(format!("unexpected project format \"{}\"", manifest.format));
            }
            let preview_png = std::fs::read(path.join("preview.png")).ok();
            return Ok(DotprojSummary {
                manifest,
                preview_png,
            });
        }
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
        const MAX_PREVIEW_BYTES: u64 = 32 * 1024 * 1024;
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("invalid .dotproj ZIP: {e}"))?;
        let manifest: DotprojManifest = {
            let file = archive
                .by_name("project.json")
                .map_err(|_| "missing project.json inside .dotproj".to_string())?;
            let mut raw = Vec::new();
            let n = file
                .take(MAX_MANIFEST_BYTES + 1)
                .read_to_end(&mut raw)
                .map_err(|e| e.to_string())? as u64;
            if n > MAX_MANIFEST_BYTES {
                return Err(format!(
                    "project.json exceeds maximum allowed size ({MAX_MANIFEST_BYTES} bytes)"
                ));
            }
            serde_json::from_slice(&raw).map_err(|e| format!("invalid project.json: {e}"))?
        };
        if manifest.format != DOTPROJ_FORMAT {
            return Err(format!("unexpected project format \"{}\"", manifest.format));
        }
        let preview_png = archive.by_name("preview.png").ok().and_then(|f| {
            let mut buf = Vec::new();
            let n = f.take(MAX_PREVIEW_BYTES + 1).read_to_end(&mut buf).ok()? as u64;
            (n <= MAX_PREVIEW_BYTES).then_some(buf)
        });
        Ok(DotprojSummary {
            manifest,
            preview_png,
        })
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("invalid .dotproj ZIP: {e}"))?;
        let manifest: DotprojManifest = {
            let file = archive
                .by_name("project.json")
                .map_err(|_| "missing project.json inside .dotproj".to_string())?;
            let mut raw = Vec::new();
            let n = file
                .take(MAX_MANIFEST_BYTES + 1)
                .read_to_end(&mut raw)
                .map_err(|e| e.to_string())? as u64;
            if n > MAX_MANIFEST_BYTES {
                return Err(format!(
                    "project.json exceeds maximum allowed size ({MAX_MANIFEST_BYTES} bytes)"
                ));
            }
            serde_json::from_slice(&raw).map_err(|e| format!("invalid project.json: {e}"))?
        };
        if manifest.format != DOTPROJ_FORMAT {
            return Err(format!("unexpected project format \"{}\"", manifest.format));
        }

        const MAX_ZIP_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
        const MAX_ZIP_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
        let mut total_extracted: u64 = 0;

        let read_bounded = |f: &mut zip::read::ZipFile<'_, Cursor<&[u8]>>,
                            total: &mut u64|
         -> Result<Vec<u8>, String> {
            let mut buf = Vec::new();
            let n = f
                .take(MAX_ZIP_ENTRY_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| e.to_string())? as u64;
            if n > MAX_ZIP_ENTRY_BYTES {
                return Err("archive entry exceeds 64 MiB limit".to_string());
            }
            *total = total.saturating_add(n);
            if *total > MAX_ZIP_TOTAL_BYTES {
                return Err("archive exceeds 256 MiB extracted limit".to_string());
            }
            Ok(buf)
        };

        let preview_png = archive
            .by_name("preview.png")
            .ok()
            .and_then(|mut f| read_bounded(&mut f, &mut total_extracted).ok());

        let mut design_bundles = BTreeMap::new();
        for entry in &manifest.designs {
            let _ = sanitize_rel_subpath(&entry.file, "")
                .map_err(|_| format!("invalid design path \"{}\"", entry.file))?;
            let mut file = archive
                .by_name(&entry.file)
                .map_err(|_| format!("missing design bundle \"{}\" in .dotproj", entry.file))?;
            let buf = read_bounded(&mut file, &mut total_extracted)?;
            design_bundles.insert(entry.id.clone(), buf);
        }

        let mut assets = BTreeMap::new();
        let mut sources_files = BTreeMap::new();
        let mut pc_files = BTreeMap::new();
        let mut code_files = BTreeMap::new();
        let mut engine_files = BTreeMap::new();
        let mut conversation_logs = BTreeMap::new();
        let mut room_threads_json: Option<String> = None;
        let mut room_messages_jsonl: Option<String> = None;
        let mut room_doodle_json: Option<String> = None;

        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
            if file.is_dir() {
                continue;
            }
            let name = file.name().to_string();
            if sanitize_rel_subpath(&name, "").is_err() {
                continue;
            }
            if let Some(rel) = name.strip_prefix("assets/") {
                if !rel.is_empty() {
                    let buf = read_bounded(&mut file, &mut total_extracted)?;
                    assets.insert(rel.to_string(), buf);
                }
            } else if let Some(rel) = name.strip_prefix("sources/") {
                if !rel.is_empty() {
                    let buf = read_bounded(&mut file, &mut total_extracted)?;
                    sources_files.insert(rel.to_string(), buf);
                }
            } else if let Some(rel) = name.strip_prefix("pc/") {
                if !rel.is_empty() {
                    let buf = read_bounded(&mut file, &mut total_extracted)?;
                    if let Ok(text) = String::from_utf8(buf) {
                        pc_files.insert(rel.to_string(), text);
                    }
                }
            } else if let Some(rel) = name.strip_prefix("code/") {
                if !rel.is_empty() {
                    let buf = read_bounded(&mut file, &mut total_extracted)?;
                    if let Ok(text) = String::from_utf8(buf) {
                        code_files.insert(rel.to_string(), text);
                    }
                }
            } else if let Some(rel) = name.strip_prefix("engines/") {
                if !rel.is_empty() {
                    let buf = read_bounded(&mut file, &mut total_extracted)?;
                    if let Ok(text) = String::from_utf8(buf) {
                        engine_files.insert(rel.to_string(), text);
                    }
                }
            } else if let Some(rel) = name.strip_prefix("conversations/") {
                if let Some(stem) = rel.strip_suffix(".jsonl") {
                    if !stem.is_empty() {
                        let buf = read_bounded(&mut file, &mut total_extracted)?;
                        if let Ok(text) = String::from_utf8(buf) {
                            conversation_logs.insert(stem.to_string(), decode_jsonl(&text));
                        }
                    }
                }
            } else if name == "room/threads.json" {
                let buf = read_bounded(&mut file, &mut total_extracted)?;
                if let Ok(text) = String::from_utf8(buf) {
                    room_threads_json = Some(text);
                }
            } else if name == "room/messages.jsonl" {
                let buf = read_bounded(&mut file, &mut total_extracted)?;
                if let Ok(text) = String::from_utf8(buf) {
                    room_messages_jsonl = Some(text);
                }
            } else if name == "room/doodle.json" {
                let buf = read_bounded(&mut file, &mut total_extracted)?;
                if let Ok(text) = String::from_utf8(buf) {
                    room_doodle_json = Some(text);
                }
            }
        }

        Ok(Self {
            manifest,
            preview_png,
            design_bundles,
            assets,
            sources_files,
            pc_files,
            code_files,
            engine_files,
            conversation_logs,
            room_threads_json,
            room_messages_jsonl,
            room_doodle_json,
        })
    }
}

const MAX_DOTPROJ_DIR_DEPTH: usize = 32;
const MAX_DOTPROJ_DIR_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

fn collect_dir_files(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    let root_meta = match std::fs::symlink_metadata(root) {
        Ok(m) => m,
        Err(_) => return Ok(out),
    };
    if root_meta.file_type().is_symlink() {
        return Err(format!(
            "Refusing symlink directory \"{}\" while reading .dotproj.",
            root.display()
        ));
    }
    if !root_meta.is_dir() {
        return Ok(out);
    }
    fn walk(
        base: &Path,
        cur: &Path,
        depth: usize,
        total_bytes: &mut u64,
        out: &mut BTreeMap<String, Vec<u8>>,
    ) -> Result<(), String> {
        if depth > MAX_DOTPROJ_DIR_DEPTH {
            return Err(format!(
                ".dotproj directory exceeds max recursion depth ({MAX_DOTPROJ_DIR_DEPTH})."
            ));
        }
        for entry in std::fs::read_dir(cur).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let ft = entry.file_type().map_err(|e| e.to_string())?;
            let path = entry.path();
            if ft.is_symlink() {
                return Err(format!(
                    "Refusing symlink \"{}\" inside .dotproj directory.",
                    path.display()
                ));
            }
            if ft.is_dir() {
                walk(base, &path, depth + 1, total_bytes, out)?;
            } else if ft.is_file() {
                if let Ok(rel) = path.strip_prefix(base) {
                    let meta = entry.metadata().map_err(|e| e.to_string())?;
                    *total_bytes = total_bytes.saturating_add(meta.len());
                    if *total_bytes > MAX_DOTPROJ_DIR_TOTAL_BYTES {
                        return Err(format!(
                            ".dotproj directory exceeds max total size ({MAX_DOTPROJ_DIR_TOTAL_BYTES} bytes)."
                        ));
                    }
                    let key = rel.to_string_lossy().replace('\\', "/");
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    out.insert(key, bytes);
                }
            }
        }
        Ok(())
    }
    let mut total_bytes = 0u64;
    walk(root, root, 0, &mut total_bytes, &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotproj_zip_and_dir_round_trip_sources_pc_and_conversations() {
        let mut proj = DotprojArchive::new("proj-1", "Currents Exploration");
        proj.preview_png = Some(vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        proj.add_design(
            "currents",
            "Currents",
            br#"{"format":"dotwork.bundle"}"#.to_vec(),
            Some("sha256:abc".into()),
        );
        proj.assets.insert("photo.png".to_string(), vec![1, 2, 3, 4]);
        proj.sources_files
            .insert("src-1-sketch.png".to_string(), vec![9, 8, 7]);
        proj.pc_files.insert(
            "theme.pc".to_string(),
            "public token ink #c9a3ea\n".to_string(),
        );
        proj.code_files.insert(
            "orb-snap.ts".to_string(),
            "export function onTick() {}\n".to_string(),
        );
        proj.manifest.pc_entries.push(PcEntrypoint {
            id: "theme".to_string(),
            path: "theme.pc".to_string(),
            target: "any".to_string(),
            label: "Theme".to_string(),
            active: false,
        });
        proj.conversation_logs.insert(
            "main".to_string(),
            vec![ConversationMessage {
                id: "msg-1".to_string(),
                at_ms: 1700000000000,
                role: "user".to_string(),
                author: "Craig".to_string(),
                text: "Turn this sketch into a painterly Brushwork scene".to_string(),
                source_ids: vec!["src-1".to_string()],
                pc_files_touched: vec!["pc/theme.pc".to_string()],
                rev: Some(1),
                style_id: Some("brushwork-painting".to_string()),
                quick_replies: vec![],
            }],
        );

        let bytes_a = proj.to_bytes().unwrap();
        let bytes_b = proj.to_bytes().unwrap();
        assert_eq!(bytes_a, bytes_b, ".dotproj ZIP encoding must be byte-deterministic");

        let restored = DotprojArchive::from_bytes(&bytes_a).unwrap();
        assert_eq!(restored.manifest.title, "Currents Exploration");
        assert_eq!(restored.sources_files["src-1-sketch.png"], vec![9, 8, 7]);
        assert_eq!(restored.pc_files["theme.pc"], "public token ink #c9a3ea\n");
        assert_eq!(
            restored.code_files["orb-snap.ts"],
            "export function onTick() {}\n"
        );
        assert_eq!(restored.conversation_logs["main"].len(), 1);
        assert_eq!(
            restored.conversation_logs["main"][0].source_ids,
            vec!["src-1"]
        );

        // Exploded folder roundtrip matches byte-for-byte
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("exploded.dotproj");
        restored.write_dir(&dir).unwrap();
        let from_dir = DotprojArchive::from_dir(&dir).unwrap();
        assert_eq!(from_dir.pc_files, restored.pc_files);
        assert_eq!(from_dir.code_files, restored.code_files);
        assert_eq!(from_dir.conversation_logs, restored.conversation_logs);
        assert_eq!(from_dir.sources_files, restored.sources_files);
    }

    #[test]
    fn write_dir_preserves_existing_active_flags_unless_explicit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("fixture.dotproj");

        let mut initial = DotprojArchive::new("fixture", "Fixture");
        initial.manifest.pc_entries = vec![
            PcEntrypoint {
                id: "a".into(),
                path: "a.pc".into(),
                target: "html".into(),
                label: "A".into(),
                active: true,
            },
            PcEntrypoint {
                id: "b".into(),
                path: "b.pc".into(),
                target: "html".into(),
                label: "B".into(),
                active: false,
            },
        ];
        initial.write_dir(&dir).unwrap();

        // Simulate preview switch to b.pc followed by implicit autosave.
        let mut switched = initial.clone();
        switched.manifest.pc_entries[0].active = false;
        switched.manifest.pc_entries[1].active = true;
        switched
            .write_dir_with_options(&dir, ActivePreservation::PreserveExisting)
            .unwrap();

        let after_implicit = DotprojArchive::from_dir(&dir).unwrap();
        assert!(after_implicit.manifest.pc_entries[0].active);
        assert!(!after_implicit.manifest.pc_entries[1].active);

        // Deleting the previously active entry must NOT leave zero active entries.
        let mut deleted_old_active = switched.clone();
        deleted_old_active.manifest.pc_entries.retain(|e| e.path != "a.pc");
        deleted_old_active
            .write_dir_with_options(&dir, ActivePreservation::PreserveExisting)
            .unwrap();
        let after_del = DotprojArchive::from_dir(&dir).unwrap();
        assert_eq!(after_del.manifest.pc_entries.len(), 1);
        assert!(
            after_del.manifest.pc_entries[0].active,
            "surviving entry must remain active when prior active entry was deleted"
        );

        // Restore baseline, then verify a newly created active entry is not forced inactive.
        initial.write_dir(&dir).unwrap();
        let mut with_new_active = initial.clone();
        with_new_active.manifest.pc_entries[0].active = false;
        with_new_active.manifest.pc_entries.push(PcEntrypoint {
            id: "c".into(),
            path: "c.pc".into(),
            target: "html".into(),
            label: "C".into(),
            active: true,
        });
        with_new_active
            .write_dir_with_options(&dir, ActivePreservation::PreserveExisting)
            .unwrap();
        let after_new = DotprojArchive::from_dir(&dir).unwrap();
        assert!(after_new.manifest.pc_entries.iter().any(|e| e.path == "c.pc" && e.active));

        // Explicit save updates the active flag on disk.
        switched
            .write_dir_with_options(&dir, ActivePreservation::ExplicitSave)
            .unwrap();
        let after_explicit = DotprojArchive::from_dir(&dir).unwrap();
        assert!(!after_explicit.manifest.pc_entries[0].active);
        assert!(after_explicit.manifest.pc_entries[1].active);
    }
}
