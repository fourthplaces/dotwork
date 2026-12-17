//! Tauri v2 Desktop Host backend.
//!
//! Embeds [`dotwork_server::EmbeddedSessionServer`] directly in-process (zero Axum/Tonic/Tokio
//! boilerplate in the desktop shell) and owns the Figma-style Gallery, persistent Recents
//! (`recents.json`), native macOS File menu, and native Open/Save dialogs for `.dotproj` ZIP
//! projects and `.dotwork` bundles.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use dotwork_server::{
    app_starters, find_app_starter, scaffold_app_files, AppStarterInfo, AttachmentInput,
    DotprojArchive, ExportProgress, ExportRequest, OpenSessionInput, ProjectSourceItem,
    ServerCapabilities, SessionBackend, SessionStore, SourceRole, StyleSuggestionSet,
    DOTPROJ_EXTENSION,
};
use serde::{Deserialize, Serialize};
use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::{Emitter, Manager, State};

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

#[derive(Clone, PartialEq, Eq)]
enum GalleryPathStamp {
    File(FileStamp),
    Dir {
        manifest: FileStamp,
        preview: Option<FileStamp>,
    },
}

#[derive(Clone)]
struct CachedGallerySummary {
    stamp: GalleryPathStamp,
    id: String,
    title: String,
    design_count: usize,
    source_count: usize,
    pc_count: usize,
    engine_badge: String,
    render_module_id: Option<String>,
    preview_data_url: Option<String>,
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

fn gallery_path_stamp(path: &Path) -> Option<GalleryPathStamp> {
    if path.is_dir() {
        Some(GalleryPathStamp::Dir {
            manifest: file_stamp(&path.join("project.json"))?,
            preview: file_stamp(&path.join("preview.png")),
        })
    } else {
        Some(GalleryPathStamp::File(file_stamp(path)?))
    }
}

struct DesktopState {
    server: SessionBackend,
    projects_dir: PathBuf,
    recents_file: PathBuf,
    recents: Mutex<Vec<String>>,
    archived: Mutex<Vec<String>>,
    /// Cached gallery metadata + preview URLs keyed by `(path, mtime, len)` so Home/Cmd+Tab
    /// does zero `.dotproj` archive reads for unchanged projects.
    gallery_cache: Mutex<HashMap<PathBuf, CachedGallerySummary>>,
    /// Canonical paths explicitly dropped onto the native window via OS drag-and-drop.
    /// Prevents untrusted webview JS from supplying arbitrary disk paths to IPC commands.
    dropped_paths: Mutex<HashSet<PathBuf>>,
    starter_modules_dir: Option<PathBuf>,
    initial_open_path: Option<String>,
    initial_deep_link: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopInfo {
    http_base: String,
    ws_url: String,
    mcp_url: String,
    projects_dir: String,
    capabilities: ServerCapabilities,
    initial_open_path: Option<String>,
    initial_deep_link: Option<String>,
    app_starters: Vec<AppStarterInfo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GalleryProjectCard {
    id: String,
    title: String,
    path: String,
    display_dir: String,
    design_count: usize,
    source_count: usize,
    pc_count: usize,
    is_recent: bool,
    is_local: bool,
    is_archived: bool,
    engine_badge: String,
    render_module_id: Option<String>,
    preview_data_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentPayload {
    filename: String,
    data_base64: Option<String>,
    path: Option<String>,
    media_type: Option<String>,
    role: Option<SourceRole>,
    note: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreatedFromMediaReply {
    opened: OpenedSession,
    sources: Vec<ProjectSourceItem>,
    style_suggestions: StyleSuggestionSet,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenedSession {
    path: String,
    title: String,
    session_id: String,
    endpoint: String,
    render_module_id: Option<String>,
    engine: String,
    target_id: Option<String>,
    active_pc_path: Option<String>,
}

fn active_pc_path_from_snapshot(snap: &serde_json::Value) -> Option<String> {
    snap.get("activePcPath")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

fn target_id_from_snapshot(snap: &serde_json::Value) -> Option<String> {
    snap.get("targetId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedDeepLink {
    url: String,
    session_id: String,
    query: Option<String>,
}

fn is_valid_deep_link_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !id.contains("..")
}

/// Parse and validate an OS-dispatched `dotwork://session/<id>[?query][#fragment]` deep link.
fn parse_dotwork_deep_link(raw: &str) -> Option<ParsedDeepLink> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    let prefix = "dotwork://session/";
    if trimmed.len() <= prefix.len()
        || !trimmed[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        return None;
    }
    let rest = &trimmed[prefix.len()..];
    let (raw_sid, tail) = match rest.find(['?', '#', '/']) {
        Some(idx) => {
            if rest.as_bytes()[idx] == b'/' {
                return None;
            }
            (&rest[..idx], Some(&rest[idx..]))
        }
        None => (rest, None),
    };
    if !is_valid_deep_link_session_id(raw_sid) {
        return None;
    }
    let query = tail
        .map(|t| t.trim_start_matches(['?', '#']).to_string())
        .filter(|q| !q.is_empty());
    let canonical_url = match tail {
        Some(t) => format!("dotwork://session/{raw_sid}{t}"),
        None => format!("dotwork://session/{raw_sid}"),
    };
    Some(ParsedDeepLink {
        url: canonical_url,
        session_id: raw_sid.to_string(),
        query,
    })
}

fn unique_app_dir(projects_dir: &Path, slug: &str) -> PathBuf {
    let base = if slug.is_empty() { "dotwork-app" } else { slug };
    let first = projects_dir.join(base);
    if !first.exists() {
        return first;
    }
    for n in 2..=999 {
        let candidate = projects_dir.join(format!("{base}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    projects_dir.join(format!("{base}-{}", std::process::id()))
}

fn scaffold_app_into_dir(
    projects_dir: &Path,
    starter_id: &str,
    title: &str,
) -> Result<(PathBuf, dotwork_server::ScaffoldedApp), String> {
    let scaffold = scaffold_app_files(starter_id, title)?;
    let app_dir = unique_app_dir(projects_dir, &scaffold.slug);
    std::fs::create_dir_all(&app_dir)
        .map_err(|e| format!("create {}: {e}", app_dir.display()))?;
    for file in &scaffold.files {
        let dst = app_dir.join(&file.path);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        std::fs::write(&dst, &file.content)
            .map_err(|e| format!("write {}: {e}", dst.display()))?;
    }
    let entry_path = app_dir.join(&scaffold.entry_file);
    Ok((entry_path, scaffold))
}

fn read_pc_project_card(
    entry_path: &Path,
    projects_dir: &Path,
    recent_set: &HashSet<String>,
    archived_set: &HashSet<String>,
) -> Option<GalleryProjectCard> {
    if entry_path.extension().and_then(OsStr::to_str) != Some("pc") || !entry_path.is_file() {
        return None;
    }
    let src = std::fs::read_to_string(entry_path).ok()?;
    let target = src
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("target "))
        .map(str::trim)
        .unwrap_or("html");
    let badge = find_app_starter(target)
        .map(|s| s.category_badge.to_string())
        .unwrap_or_else(|| target.to_uppercase());
    let dir = entry_path.parent()?;
    let pc_count = std::fs::read_dir(dir)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(OsStr::to_str) == Some("pc"))
                .count()
        })
        .unwrap_or(1);
    let folder_name = dir
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("App");
    let title = folder_name
        .split(['-', '_'])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut ch = p.chars();
            match ch.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), ch.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let path_str = entry_path.display().to_string();
    Some(GalleryProjectCard {
        id: format!("pc:{path_str}"),
        title: if title.is_empty() {
            "Dotwork App".to_string()
        } else {
            title
        },
        path: path_str.clone(),
        display_dir: display_dir_for(entry_path),
        design_count: 1,
        source_count: 0,
        pc_count,
        is_recent: recent_set.contains(&path_str),
        is_local: entry_path.starts_with(projects_dir),
        is_archived: archived_set.contains(&path_str),
        engine_badge: badge,
        render_module_id: None,
        preview_data_url: None,
    })
}

#[derive(Serialize, Deserialize, Default)]
struct RecentsFile {
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    archived: Vec<String>,
}

fn default_projects_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("DOTWORK_PROJECTS_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join("Documents/Dotwork Projects");
    }
    std::env::temp_dir().join("dotwork-projects")
}

fn default_recents_file() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join("Library/Application Support/Dotwork Desktop/recents.json");
    }
    std::env::temp_dir().join("dotwork-desktop-recents.json")
}

/// Locate bundled assets (`modules` or `thumbnails`) at runtime without `CARGO_MANIFEST_DIR`:
/// checks `DOTWORK_ASSETS_DIR`, macOS `.app/Contents/Resources/assets/`, sibling `assets/`,
/// and upward workspace `libs/render-host/assets/` in dev mode.
fn find_render_assets_subdir(subdir: &str) -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("DOTWORK_ASSETS_DIR") {
        let p = PathBuf::from(explicit).join(subdir);
        if p.is_dir() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let macos_res = dir.join("../Resources/assets").join(subdir);
            if macos_res.is_dir() {
                return Some(macos_res);
            }
            let sibling = dir.join("assets").join(subdir);
            if sibling.is_dir() {
                return Some(sibling);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut cur = Some(cwd.as_path());
        while let Some(dir) = cur {
            let dev = dir.join("libs/render-host/assets").join(subdir);
            if dev.is_dir() {
                return Some(dev);
            }
            cur = dir.parent();
        }
    }
    None
}

fn find_starter_modules_dir() -> Option<PathBuf> {
    find_render_assets_subdir("modules")
}

fn find_starter_thumbnails_dir() -> Option<PathBuf> {
    find_render_assets_subdir("thumbnails")
}

fn is_valid_render_module_id(mod_id: &str) -> bool {
    !mod_id.is_empty()
        && mod_id.len() <= 128
        && mod_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn fallback_thumbnail_data_url(render_module_id: Option<&str>) -> Option<String> {
    let mod_id = render_module_id?;
    if !is_valid_render_module_id(mod_id) {
        return None;
    }
    let dir = find_starter_thumbnails_dir()?;
    let jpg = dir.join(format!("{mod_id}.jpg"));
    if let Ok(bytes) = std::fs::read(&jpg) {
        return Some(format!("data:image/jpeg;base64,{}", B64.encode(bytes)));
    }
    let png = dir.join(format!("{mod_id}.png"));
    if let Ok(bytes) = std::fs::read(&png) {
        return Some(format!("data:image/png;base64,{}", B64.encode(bytes)));
    }
    None
}

static NEXT_SAVE_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn write_dotproj_bytes_atomic(dst: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let seq = NEXT_SAVE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dst.with_extension(format!("dotproj.{}.{seq}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, dst).map_err(|e| format!("rename to {}: {e}", dst.display()))?;
    Ok(())
}

/// Resolve a path to its canonical form when it exists, or canonical parent + safe file name
/// when creating a new `.dotproj` inside an existing parent directory.
fn resolve_canonical_path(p: &Path) -> Option<PathBuf> {
    if let Ok(canon) = p.canonicalize() {
        return Some(canon);
    }
    let parent = p.parent()?.canonicalize().ok()?;
    let name = p.file_name()?;
    let name_str = name.to_str()?;
    if name_str.is_empty() || name_str == "." || name_str == ".." || name_str.contains('/') || name_str.contains('\\') {
        return None;
    }
    Some(parent.join(name))
}

fn authorize_dotproj_path(
    projects_dir: &Path,
    initial_open_path: Option<&str>,
    recents: &[String],
    archived: &[String],
    raw_path: &str,
) -> Result<PathBuf, String> {
    let p = PathBuf::from(raw_path);
    if p.extension().and_then(OsStr::to_str) != Some(DOTPROJ_EXTENSION) {
        return Err(format!("Refusing non-.dotproj path: {raw_path}"));
    }
    let Some(canon) = resolve_canonical_path(&p) else {
        return Err(format!("Refusing unresolved .dotproj path: {raw_path}"));
    };
    if let Ok(projects_canon) = projects_dir.canonicalize() {
        if canon.starts_with(&projects_canon) {
            return Ok(canon);
        }
    }
    if let Some(init) = initial_open_path {
        if resolve_canonical_path(Path::new(init)).as_ref() == Some(&canon) {
            return Ok(canon);
        }
    }
    if recents
        .iter()
        .any(|r| resolve_canonical_path(Path::new(r)).as_ref() == Some(&canon))
    {
        return Ok(canon);
    }
    if archived
        .iter()
        .any(|a| resolve_canonical_path(Path::new(a)).as_ref() == Some(&canon))
    {
        return Ok(canon);
    }
    Err(format!(
        "Refusing .dotproj path outside workspace/registered gallery handles: {raw_path}"
    ))
}

/// Confine destructive/write `.dotproj` IPC operations (`gallery_delete_permanent`, `gallery_save`)
/// to canonicalized paths inside `state.projects_dir` OR already registered in `recents`/`archived`
/// (or `initial_open_path`). Prevents a compromised webview from deleting or overwriting arbitrary
/// `.dotproj` files elsewhere on disk.
fn ensure_authorized_dotproj_path(state: &DesktopState, raw_path: &str) -> Result<PathBuf, String> {
    let recents = state.recents.lock().unwrap_or_else(|e| e.into_inner());
    let archived = state.archived.lock().unwrap_or_else(|e| e.into_inner());
    authorize_dotproj_path(
        &state.projects_dir,
        state.initial_open_path.as_deref(),
        &recents,
        &archived,
        raw_path,
    )
}

fn load_gallery_state(path: &Path) -> RecentsFile {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<RecentsFile>(&s).ok())
        .unwrap_or_default()
}

fn save_gallery_state(path: &Path, recents: &[String], archived: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = RecentsFile {
        paths: recents.to_vec(),
        archived: archived.to_vec(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&file) {
        let _ = std::fs::write(path, text);
    }
}

fn record_recent(state: &DesktopState, file_path: &str) {
    let mut recents = state.recents.lock().unwrap_or_else(|e| e.into_inner());
    let archived = state.archived.lock().unwrap_or_else(|e| e.into_inner());
    recents.retain(|p| p != file_path);
    recents.insert(0, file_path.to_string());
    recents.truncate(30);
    save_gallery_state(&state.recents_file, &recents, &archived);
}

fn display_dir_for(path: &Path) -> String {
    let parent = path.parent().unwrap_or(path);
    let raw = parent.display().to_string();
    if let Ok(home) = std::env::var("HOME") {
        if let Some(rest) = raw.strip_prefix(&home) {
            return format!("~{rest}");
        }
    }
    raw
}

fn slugify(title: &str) -> String {
    let s: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "project".to_string()
    } else {
        trimmed.to_string()
    }
}

fn unique_dotproj_path(dir: &Path, title: &str) -> PathBuf {
    let base = slugify(title);
    let mut candidate = dir.join(format!("{base}.{DOTPROJ_EXTENSION}"));
    let mut i = 2usize;
    while candidate.exists() {
        candidate = dir.join(format!("{base}-{i}.{DOTPROJ_EXTENSION}"));
        i += 1;
    }
    candidate
}

fn seed_starter(
    dir: &Path,
    store: &SessionStore,
    module_dir: &Path,
    module_id: &str,
    filename: &str,
    title: &str,
) {
    let dst = dir.join(format!("{filename}.{DOTPROJ_EXTENSION}"));
    if dst.exists() || !module_dir.is_dir() {
        return;
    }
    if let Ok((sid, _, _)) = store.open_session(OpenSessionInput {
        title: Some(title.to_string()),
        engine: Some("render-module".to_string()),
        render_module_id: Some(module_id.to_string()),
        source_path: Some(module_dir.to_path_buf()),
        ..Default::default()
    }) {
        if let Ok(bytes) = store.export_dotproj(&sid, None) {
            let _ = std::fs::write(dst, bytes);
        }
        let _ = store.close_session(&sid);
    }
}

fn ensure_starter_projects(dir: &Path, store: &SessionStore, modules_dir: Option<&Path>) {
    let _ = std::fs::create_dir_all(dir);
    let has_any = std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().and_then(OsStr::to_str) == Some(DOTPROJ_EXTENSION));
    if has_any {
        return;
    }
    if let Some(root) = modules_dir {
        seed_starter(dir, store, &root.join("currents-wgsl"), "currents-wgsl", "currents-starter", "Currents");
        seed_starter(dir, store, &root.join("tide-wgsl"), "tide-wgsl", "tide-study", "Tide");
        seed_starter(dir, store, &root.join("specks-wgsl"), "specks-wgsl", "specks-field", "Specks");
        seed_starter(dir, store, &root.join("omono-icon-wgsl"), "omono-icon-wgsl", "omono-icon", "Omono Icon");
    }
}

#[tauri::command]
fn desktop_info(state: State<'_, DesktopState>) -> DesktopInfo {
    DesktopInfo {
        http_base: state.server.http_base(),
        ws_url: state.server.ws_url(),
        mcp_url: state.server.mcp_url(),
        projects_dir: display_dir_for(&state.projects_dir.join("x")),
        capabilities: state.server.capabilities(),
        initial_open_path: state.initial_open_path.clone(),
        initial_deep_link: state.initial_deep_link.clone(),
        app_starters: app_starters().iter().map(AppStarterInfo::from).collect(),
    }
}

async fn run_blocking<T: Send + 'static>(
    app: tauri::AppHandle,
    f: impl FnOnce(&DesktopState) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<DesktopState>();
        f(&state)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn gallery_list(app: tauri::AppHandle) -> Result<Vec<GalleryProjectCard>, String> {
    run_blocking(app, gallery_list_blocking).await
}

fn gallery_list_blocking(state: &DesktopState) -> Result<Vec<GalleryProjectCard>, String> {
    let _ = std::fs::create_dir_all(&state.projects_dir);
    let recents = state.recents.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let archived = state.archived.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let recent_set: HashSet<String> = recents.iter().cloned().collect();
    let archived_set: HashSet<String> = archived.iter().cloned().collect();

    let mut ordered_paths: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // 1. Recents first (preserving MRU order, from anywhere on disk)
    for r in &recents {
        let p = PathBuf::from(r);
        if (p.is_file() || p.is_dir()) && seen.insert(r.clone()) {
            ordered_paths.push(p);
        }
    }

    // 2. Local Projects folder (.dotproj files + scaffolded .pc app directories)
    let mut local_paths = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&state.projects_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(OsStr::to_str) == Some(DOTPROJ_EXTENSION) {
                local_paths.push(p);
            } else if p.is_dir() {
                let app_pc = p.join("app.pc");
                if app_pc.is_file() {
                    local_paths.push(app_pc);
                }
            }
        }
    }
    local_paths.sort();
    for p in local_paths {
        let key = p.display().to_string();
        if seen.insert(key) {
            ordered_paths.push(p);
        }
    }

    // 3. Any archived external projects still present on disk
    for a in &archived {
        let p = PathBuf::from(a);
        if (p.is_file() || p.is_dir()) && seen.insert(a.clone()) {
            ordered_paths.push(p);
        }
    }

    let mut cards = Vec::new();
    for path in ordered_paths {
        if path.extension().and_then(OsStr::to_str) == Some("pc") {
            if let Some(card) = read_pc_project_card(&path, &state.projects_dir, &recent_set, &archived_set) {
                cards.push(card);
            }
            continue;
        }
        let path_str = path.display().to_string();
        let is_local = path.starts_with(&state.projects_dir);
        let is_archived = archived_set.contains(&path_str);
        let stamp = gallery_path_stamp(&path);
        let cached = stamp.as_ref().and_then(|st| {
            let guard = state.gallery_cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.get(&path).filter(|entry| &entry.stamp == st).cloned()
        });
        let entry = if let Some(hit) = cached {
            Some(hit)
        } else if let Ok(summary) = DotprojArchive::read_summary(&path) {
            let render_module_id = summary.manifest.render_module_id.clone();
            let preview_data_url = summary
                .preview_png
                .as_ref()
                .map(|png| format!("data:image/png;base64,{}", B64.encode(png)))
                .or_else(|| fallback_thumbnail_data_url(render_module_id.as_deref()));
            let engine_badge = if render_module_id.is_some() {
                "WGSL".to_string()
            } else if summary.manifest.engine.as_deref() == Some("html") {
                "HTML".to_string()
            } else if summary.manifest.engine.as_deref() == Some("particle") {
                "Brushwork".to_string()
            } else {
                "Dotwork".to_string()
            };
            let built = CachedGallerySummary {
                stamp: stamp.unwrap_or(GalleryPathStamp::File(FileStamp {
                    modified: None,
                    len: 0,
                })),
                id: summary.manifest.id,
                title: summary.manifest.title,
                design_count: summary.manifest.designs.len(),
                source_count: summary.manifest.sources.len(),
                pc_count: summary.manifest.pc_entries.len(),
                engine_badge,
                render_module_id,
                preview_data_url,
            };
            let mut guard = state.gallery_cache.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(path.clone(), built.clone());
            Some(built)
        } else {
            None
        };
        if let Some(entry) = entry {
            cards.push(GalleryProjectCard {
                id: entry.id,
                title: entry.title,
                path: path_str.clone(),
                display_dir: display_dir_for(&path),
                design_count: entry.design_count,
                source_count: entry.source_count,
                pc_count: entry.pc_count,
                is_recent: recent_set.contains(&path_str),
                is_local,
                is_archived,
                engine_badge: entry.engine_badge,
                render_module_id: entry.render_module_id,
                preview_data_url: entry.preview_data_url,
            });
        }
    }
    Ok(cards)
}

#[tauri::command]
fn gallery_archive(state: State<'_, DesktopState>, path: String) -> Result<(), String> {
    let recents = state.recents.lock().unwrap_or_else(|e| e.into_inner());
    let mut archived = state.archived.lock().unwrap_or_else(|e| e.into_inner());
    if !archived.iter().any(|p| p == &path) {
        archived.insert(0, path);
    }
    save_gallery_state(&state.recents_file, &recents, &archived);
    Ok(())
}

#[tauri::command]
fn gallery_restore(state: State<'_, DesktopState>, path: String) -> Result<(), String> {
    let recents = state.recents.lock().unwrap_or_else(|e| e.into_inner());
    let mut archived = state.archived.lock().unwrap_or_else(|e| e.into_inner());
    archived.retain(|p| p != &path);
    save_gallery_state(&state.recents_file, &recents, &archived);
    Ok(())
}

#[tauri::command]
async fn gallery_delete_permanent(app: tauri::AppHandle, path: String) -> Result<(), String> {
    run_blocking(app, move |state| {
        let p = ensure_authorized_dotproj_path(state, &path)?;
        if p.is_file() {
            std::fs::remove_file(&p).map_err(|e| format!("delete {path}: {e}"))?;
        } else if p.is_dir() {
            std::fs::remove_dir_all(&p).map_err(|e| format!("delete {path}: {e}"))?;
        }
        let mut recents = state.recents.lock().unwrap_or_else(|e| e.into_inner());
        let mut archived = state.archived.lock().unwrap_or_else(|e| e.into_inner());
        recents.retain(|x| x != &path && resolve_canonical_path(Path::new(x)).as_ref() != Some(&p));
        archived.retain(|x| x != &path && resolve_canonical_path(Path::new(x)).as_ref() != Some(&p));
        save_gallery_state(&state.recents_file, &recents, &archived);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn gallery_open(app: tauri::AppHandle, path: String) -> Result<OpenedSession, String> {
    run_blocking(app, move |state| gallery_open_blocking(state, path)).await
}

fn gallery_open_blocking(state: &DesktopState, path: String) -> Result<OpenedSession, String> {
    let file = PathBuf::from(&path);
    let is_pc = file.extension().and_then(OsStr::to_str) == Some("pc");
    let (session_id, _, snap) = if is_pc || file.is_dir() {
        state.server.open_session(OpenSessionInput {
            source_path: Some(file),
            ..Default::default()
        })?
    } else {
        let bytes = std::fs::read(&file).map_err(|e| format!("read {path}: {e}"))?;
        state.server.open_session(OpenSessionInput {
            dotproj_bytes: Some(bytes),
            source_path: Some(file),
            ..Default::default()
        })?
    };
    if !is_pc {
        record_recent(state, &path);
    }
    let title = snap
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Dotwork Project")
        .to_string();
    let raw_engine = snap.get("engine").and_then(|v| v.as_str());
    let render_module_id = snap
        .get("renderModuleId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let engine = raw_engine
        .map(str::to_string)
        .unwrap_or_else(|| {
            if render_module_id.is_some() {
                "render-module".to_string()
            } else {
                "particle".to_string()
            }
        });
    let endpoint = state.server.session_endpoint(&session_id);
    let active_pc_path = active_pc_path_from_snapshot(&snap);
    let target_id = target_id_from_snapshot(&snap);
    Ok(OpenedSession {
        path,
        title,
        session_id,
        endpoint,
        render_module_id,
        engine,
        target_id,
        active_pc_path,
    })
}

#[tauri::command]
async fn gallery_attach_session(
    app: tauri::AppHandle,
    session_id: String,
) -> Result<OpenedSession, String> {
    run_blocking(app, move |state| gallery_attach_session_blocking(state, session_id)).await
}

fn gallery_attach_session_blocking(
    state: &DesktopState,
    session_id: String,
) -> Result<OpenedSession, String> {
    if !is_valid_deep_link_session_id(&session_id) {
        return Err(format!("Invalid session id: {session_id}"));
    }
    let (sid, _, snap) = state.server.open_session(OpenSessionInput {
        session_id: Some(session_id),
        ..Default::default()
    })?;
    let title = snap
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Dotwork Session")
        .to_string();
    let render_module_id = snap
        .get("renderModuleId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let target_id = target_id_from_snapshot(&snap);
    let engine = snap
        .get("engine")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| target_id.clone())
        .unwrap_or_else(|| {
            if render_module_id.is_some() {
                "render-module".to_string()
            } else {
                "particle".to_string()
            }
        });
    let endpoint = state.server.session_endpoint(&sid);
    let active_pc_path = active_pc_path_from_snapshot(&snap);
    let path = snap
        .get("sourcePath")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("session:{sid}"));
    Ok(OpenedSession {
        path,
        title,
        session_id: sid,
        endpoint,
        render_module_id,
        engine,
        target_id,
        active_pc_path,
    })
}

#[tauri::command]
async fn pick_open_dotproj(app: tauri::AppHandle) -> Result<Option<OpenedSession>, String> {
    let projects_dir = app.state::<DesktopState>().projects_dir.clone();
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Open Dotwork Project or Paperclip (.pc)")
        .set_directory(&projects_dir)
        .add_filter("Dotwork / Paperclip", &[DOTPROJ_EXTENSION, "pc"])
        .pick_file()
        .await;
    let Some(handle) = picked else {
        return Ok(None);
    };
    let path = handle.path().display().to_string();
    run_blocking(app, move |state| gallery_open_blocking(state, path))
        .await
        .map(Some)
}

#[tauri::command]
async fn pick_import_dotwork(app: tauri::AppHandle) -> Result<Option<OpenedSession>, String> {
    let projects_dir = app.state::<DesktopState>().projects_dir.clone();
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Import .dotwork as New Project")
        .set_directory(&projects_dir)
        .add_filter("Dotwork Bundle", &["dotwork"])
        .pick_file()
        .await;
    let Some(handle) = picked else {
        return Ok(None);
    };
    let file = handle.path().to_path_buf();
    run_blocking(app, move |state| {
        let raw = std::fs::read(&file).map_err(|e| format!("read {}: {e}", file.display()))?;
        let filename = file
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or("imported.dotwork")
            .to_string();
        gallery_create_from_dotwork_blocking(state, filename, B64.encode(raw))
    })
    .await
    .map(Some)
}

#[tauri::command]
async fn gallery_create(
    app: tauri::AppHandle,
    title: String,
    starter: Option<String>,
) -> Result<OpenedSession, String> {
    run_blocking(app, move |state| gallery_create_blocking(state, title, starter)).await
}

fn gallery_create_blocking(
    state: &DesktopState,
    title: String,
    starter: Option<String>,
) -> Result<OpenedSession, String> {
    let _ = std::fs::create_dir_all(&state.projects_dir);

    // First-party Paperclip app starters (SwiftUI / Compose / HTML) from the single-source catalog.
    if let Some(spec) = starter.as_deref().and_then(find_app_starter) {
        let (entry_path, scaffold) = scaffold_app_into_dir(&state.projects_dir, spec.id, &title)?;
        let (session_id, _, snap) = state.server.open_session(OpenSessionInput {
            title: Some(scaffold.title.clone()),
            source_path: Some(entry_path.clone()),
            ..Default::default()
        })?;
        let path_str = entry_path.display().to_string();
        record_recent(state, &path_str);
        let endpoint = state.server.session_endpoint(&session_id);
        let active_pc_path =
            active_pc_path_from_snapshot(&snap).or_else(|| Some(scaffold.entry_file.clone()));
        let target_id =
            target_id_from_snapshot(&snap).or_else(|| Some(scaffold.target_id.clone()));
        let engine = snap
            .get("engine")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| scaffold.target_id.clone());
        return Ok(OpenedSession {
            path: path_str,
            title: scaffold.title,
            session_id,
            endpoint,
            render_module_id: None,
            engine,
            target_id,
            active_pc_path,
        });
    }

    let (source_path, render_module_id) = match (starter.as_deref(), &state.starter_modules_dir) {
        (Some("currents"), Some(root)) => (Some(root.join("currents-wgsl")), Some("currents-wgsl".to_string())),
        (Some("tide"), Some(root)) => (Some(root.join("tide-wgsl")), Some("tide-wgsl".to_string())),
        (Some("specks"), Some(root)) => (Some(root.join("specks-wgsl")), Some("specks-wgsl".to_string())),
        (Some("omono"), Some(root)) => (Some(root.join("omono-icon-wgsl")), Some("omono-icon-wgsl".to_string())),
        _ => (None, None),
    };
    let engine = if render_module_id.is_some() {
        "render-module".to_string()
    } else {
        "particle".to_string()
    };
    let (session_id, _, snap) = state.server.open_session(OpenSessionInput {
        title: Some(title.clone()),
        engine: Some(engine.clone()),
        render_module_id: render_module_id.clone(),
        source_path,
        ..Default::default()
    })?;
    let proj_path = unique_dotproj_path(&state.projects_dir, &title);
    let bytes = state.server.export_dotproj(&session_id, None)?;
    std::fs::write(&proj_path, bytes).map_err(|e| format!("write {}: {e}", proj_path.display()))?;
    let path_str = proj_path.display().to_string();
    record_recent(state, &path_str);
    let endpoint = state.server.session_endpoint(&session_id);
    let active_pc_path = active_pc_path_from_snapshot(&snap);
    let target_id = target_id_from_snapshot(&snap);
    Ok(OpenedSession {
        path: path_str,
        title,
        session_id,
        endpoint,
        render_module_id,
        engine,
        target_id,
        active_pc_path,
    })
}

#[tauri::command]
async fn gallery_create_from_dotwork(
    app: tauri::AppHandle,
    filename: String,
    dotwork_base64: String,
) -> Result<OpenedSession, String> {
    run_blocking(app, move |state| {
        gallery_create_from_dotwork_blocking(state, filename, dotwork_base64)
    })
    .await
}

fn gallery_create_from_dotwork_blocking(
    state: &DesktopState,
    filename: String,
    dotwork_base64: String,
) -> Result<OpenedSession, String> {
    let _ = std::fs::create_dir_all(&state.projects_dir);
    let clean = dotwork_base64.split(',').next_back().unwrap_or(&dotwork_base64);
    let raw = B64.decode(clean).map_err(|e| format!("invalid base64: {e}"))?;
    let title = Path::new(&filename)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("Imported Design")
        .to_string();
    let (session_id, _, snap) = state.server.open_session(OpenSessionInput {
        title: Some(title.clone()),
        dotwork_bytes: Some(raw),
        filename: Some(filename),
        ..Default::default()
    })?;
    let proj_path = unique_dotproj_path(&state.projects_dir, &title);
    let bytes = state.server.export_dotproj(&session_id, None)?;
    std::fs::write(&proj_path, bytes).map_err(|e| format!("write {}: {e}", proj_path.display()))?;
    let path_str = proj_path.display().to_string();
    record_recent(state, &path_str);
    let endpoint = state.server.session_endpoint(&session_id);
    let render_module_id = snap
        .get("renderModuleId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let engine = snap
        .get("engine")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if render_module_id.is_some() {
                "render-module".to_string()
            } else {
                "particle".to_string()
            }
        });
    let active_pc_path = active_pc_path_from_snapshot(&snap);
    let target_id = target_id_from_snapshot(&snap);
    Ok(OpenedSession {
        path: path_str,
        title,
        session_id,
        endpoint,
        render_module_id,
        engine,
        target_id,
        active_pc_path,
    })
}

fn create_from_attachment_inputs(
    state: &DesktopState,
    title_override: Option<String>,
    inputs: Vec<AttachmentInput>,
) -> Result<CreatedFromMediaReply, String> {
    if inputs.is_empty() {
        return Err("Provide at least one attachment file.".to_string());
    }
    let _ = std::fs::create_dir_all(&state.projects_dir);
    let title = title_override
        .filter(|t| !t.trim().is_empty())
        .or_else(|| {
            inputs.first().and_then(|i| {
                Path::new(&i.filename)
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .map(|s| s.replace(['-', '_'], " "))
            })
        })
        .unwrap_or_else(|| "Media Study".to_string());

    let (session_id, _, _) = state.server.open_session(OpenSessionInput {
        title: Some(title.clone()),
        engine: Some("particle".to_string()),
        ..Default::default()
    })?;
    let (sources, style_suggestions, snap) =
        state
            .server
            .ingest_attachments(&session_id, inputs, "designer")?;

    let proj_path = unique_dotproj_path(&state.projects_dir, &title);
    let bytes = state.server.export_dotproj(&session_id, None)?;
    std::fs::write(&proj_path, bytes).map_err(|e| format!("write {}: {e}", proj_path.display()))?;
    let path_str = proj_path.display().to_string();
    record_recent(state, &path_str);

    let endpoint = state.server.session_endpoint(&session_id);
    let render_module_id = snap
        .get("renderModuleId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let engine = snap
        .get("engine")
        .and_then(|v| v.as_str())
        .unwrap_or("particle")
        .to_string();

    let active_pc_path = active_pc_path_from_snapshot(&snap);
    let target_id = target_id_from_snapshot(&snap);
    Ok(CreatedFromMediaReply {
        opened: OpenedSession {
            path: path_str,
            title,
            session_id,
            endpoint,
            render_module_id,
            engine,
            target_id,
            active_pc_path,
        },
        sources,
        style_suggestions,
    })
}

fn write_dotproj_atomic(server: &SessionBackend, session_id: &str, path: &str) -> Result<(), String> {
    let dst = PathBuf::from(path);
    if dst.is_dir() {
        return server.save_dotproj_dir(
            session_id,
            &dst,
            None,
            dotwork_server::dotproj::ActivePreservation::PreserveExisting,
        );
    }
    let bytes = server.export_dotproj(session_id, None)?;
    write_dotproj_bytes_atomic(&dst, &bytes)?;
    Ok(())
}

#[tauri::command]
async fn gallery_create_from_attachments(
    app: tauri::AppHandle,
    title: Option<String>,
    files: Vec<AttachmentPayload>,
) -> Result<CreatedFromMediaReply, String> {
    run_blocking(app, move |state| gallery_create_from_attachments_blocking(state, title, files))
        .await
}

fn gallery_create_from_attachments_blocking(
    state: &DesktopState,
    title: Option<String>,
    files: Vec<AttachmentPayload>,
) -> Result<CreatedFromMediaReply, String> {
    let projects_canon = state.projects_dir.canonicalize().ok();
    let mut inputs = Vec::with_capacity(files.len());
    for f in files {
        let bytes = if let Some(b64) = f.data_base64.filter(|s| !s.is_empty()) {
            let clean = b64.split(',').next_back().unwrap_or(&b64);
            Some(B64.decode(clean).map_err(|e| format!("invalid base64 for {}: {e}", f.filename))?)
        } else {
            None
        };
        let disk_path = match f.path.filter(|s| !s.trim().is_empty()) {
            Some(raw) => {
                let canon = PathBuf::from(&raw)
                    .canonicalize()
                    .map_err(|_| format!("Refusing unreadable attachment path: {raw}"))?;
                let in_dropped = state
                    .dropped_paths
                    .lock()
                    .expect("dropped_paths lock")
                    .contains(&canon);
                let in_projects = projects_canon
                    .as_ref()
                    .is_some_and(|root| canon.starts_with(root));
                if !in_dropped && !in_projects {
                    return Err(format!(
                        "Refusing unauthorized disk_path in gallery_create_from_attachments: {raw}"
                    ));
                }
                Some(canon)
            }
            None => None,
        };
        inputs.push(AttachmentInput {
            filename: f.filename,
            bytes,
            disk_path,
            media_type: f.media_type,
            role: f.role,
            note: f.note,
        });
    }
    create_from_attachment_inputs(state, title, inputs)
}

#[tauri::command]
async fn pick_create_from_media(
    state: State<'_, DesktopState>,
) -> Result<Option<CreatedFromMediaReply>, String> {
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Create Project From Media (Images, Videos, SVGs, Audio, Notes, .pc)")
        .add_filter(
            "Inspiration Media",
            &[
                "png", "jpg", "jpeg", "webp", "gif", "svg", "pdf", "mov", "mp4", "m4v", "webm",
                "mp3", "wav", "m4a", "pc", "md", "txt",
            ],
        )
        .pick_files()
        .await;
    let Some(handles) = picked else {
        return Ok(None);
    };
    if handles.is_empty() {
        return Ok(None);
    }
    let inputs: Vec<AttachmentInput> = handles
        .into_iter()
        .map(|h| {
            let p = h.path().to_path_buf();
            let filename = p
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("attachment.bin")
                .to_string();
            AttachmentInput {
                filename,
                bytes: None,
                disk_path: Some(p),
                media_type: None,
                role: None,
                note: None,
            }
        })
        .collect();
    create_from_attachment_inputs(&state, None, inputs).map(Some)
}

#[tauri::command]
async fn pick_add_media_to_session(
    state: State<'_, DesktopState>,
    session_id: String,
    path: String,
) -> Result<Option<serde_json::Value>, String> {
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Add Inspiration Media to Project")
        .add_filter(
            "Inspiration Media",
            &[
                "png", "jpg", "jpeg", "webp", "gif", "svg", "pdf", "mov", "mp4", "m4v", "webm",
                "mp3", "wav", "m4a", "pc", "md", "txt",
            ],
        )
        .pick_files()
        .await;
    let Some(handles) = picked else {
        return Ok(None);
    };
    if handles.is_empty() {
        return Ok(None);
    }
    let inputs: Vec<AttachmentInput> = handles
        .into_iter()
        .map(|h| {
            let p = h.path().to_path_buf();
            let filename = p
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("attachment.bin")
                .to_string();
            AttachmentInput {
                filename,
                bytes: None,
                disk_path: Some(p),
                media_type: None,
                role: None,
                note: None,
            }
        })
        .collect();
    let (added, suggestions, snap) =
        state
            .server
            .ingest_attachments(&session_id, inputs, "designer")?;
    if path.ends_with(".dotproj") {
        let _ = write_dotproj_atomic(&state.server, &session_id, &path);
    }
    Ok(Some(serde_json::json!({
        "added": added,
        "styleSuggestions": suggestions,
        "snapshot": snap,
    })))
}

#[tauri::command]
async fn project_apply_style_and_save(
    state: State<'_, DesktopState>,
    session_id: String,
    path: String,
    style_id: String,
    art_direction: Option<String>,
) -> Result<OpenedSession, String> {
    let (synth, snap) = state
        .server
        .synthesize_style_with_options(&session_id, &style_id, "designer", art_direction)
        .await?;
    if path.ends_with(".dotproj") {
        write_dotproj_atomic(&state.server, &session_id, &path)?;
        record_recent(&state, &path);
    }
    let title = snap
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Dotwork Project")
        .to_string();
    let endpoint = state.server.session_endpoint(&session_id);
    let active_pc_path = active_pc_path_from_snapshot(&snap);
    let target_id = target_id_from_snapshot(&snap);
    Ok(OpenedSession {
        path,
        title,
        session_id,
        endpoint,
        render_module_id: synth.render_module_id,
        engine: synth.engine,
        target_id,
        active_pc_path,
    })
}

#[tauri::command]
async fn gallery_save(
    app: tauri::AppHandle,
    session_id: String,
    path: String,
    preview_png_base64: Option<String>,
    explicit: Option<bool>,
) -> Result<(), String> {
    run_blocking(app, move |state| {
        let preview = preview_png_base64.and_then(|b64| {
            let clean = b64.split(',').next_back().unwrap_or(&b64);
            B64.decode(clean).ok()
        });
        let dst = ensure_authorized_dotproj_path(state, &path)?;
        if dst.is_dir() {
            let preservation = if explicit.unwrap_or(false) {
                dotwork_server::dotproj::ActivePreservation::ExplicitSave
            } else {
                dotwork_server::dotproj::ActivePreservation::PreserveExisting
            };
            state
                .server
                .save_dotproj_dir(&session_id, &dst, preview, preservation)?;
        } else {
            let bytes = state.server.export_dotproj(&session_id, preview)?;
            write_dotproj_bytes_atomic(&dst, &bytes)?;
        }
        record_recent(state, &path);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn gallery_close(app: tauri::AppHandle, session_id: String) -> Result<(), String> {
    run_blocking(app, move |state| state.server.close_session(&session_id)).await
}

static NEXT_EXPORT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartedExportReply {
    export_id: String,
    path: String,
    filename: String,
}

#[tauri::command]
async fn export_session_artifact(
    state: State<'_, DesktopState>,
    session_id: String,
    request: ExportRequest,
) -> Result<Option<StartedExportReply>, String> {
    let embedded_store = state.server.embedded_store();
    let remote_base = state.server.http_base();
    let ext = request.format.extension();
    let suggested = match embedded_store.as_ref() {
        Some(store) => store.suggested_export_filename(&session_id, request.format)?,
        None => format!("export.{ext}"),
    };
    let label = match request.format {
        dotwork_server::ExportFormat::Dotwork => "Dotwork Bundle",
        dotwork_server::ExportFormat::PortableHtml => "Portable HTML",
        dotwork_server::ExportFormat::Paperclip => "Paperclip Source",
        dotwork_server::ExportFormat::Png => "PNG Image",
        dotwork_server::ExportFormat::SvgGlyph => "SVG Glyph",
        dotwork_server::ExportFormat::Gif => "Animated GIF",
        dotwork_server::ExportFormat::Mov => "QuickTime Movie",
        dotwork_server::ExportFormat::Mp4 => "MP4 Video",
        dotwork_server::ExportFormat::SpriteSheet => "Sprite Sheet PNG",
    };

    // Pick destination FIRST with non-blocking async file dialog so cancel costs zero render work
    // and the UI unblocks immediately once the path is chosen.
    let picked = rfd::AsyncFileDialog::new()
        .set_title(format!("Export {label}"))
        .set_directory(&state.projects_dir)
        .set_file_name(&suggested)
        .add_filter(label, &[ext])
        .save_file()
        .await;

    let Some(handle) = picked else {
        return Ok(None);
    };
    let dst = handle.path().to_path_buf();
    let filename = dst
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or(&suggested)
        .to_string();
    let path_str = dst.display().to_string();
    let export_id = format!("exp-{}", NEXT_EXPORT_ID.fetch_add(1, Ordering::Relaxed));

    // Run export + disk write entirely in the background; all progress streams cleanly through
    // `dotwork-server` -> `<DotworkStudio onExportProgress={...} />`.
    let bg_export_id = export_id.clone();
    let bg_filename = filename.clone();
    let bg_path = path_str.clone();
    let bg_format = request.format;
    tauri::async_runtime::spawn(async move {
        let Some(store) = embedded_store else {
            if let Ok(artifact) =
                SessionBackend::export_media_remote(&remote_base, &session_id, &request).await
            {
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    std::fs::write(&dst, &artifact.bytes)
                })
                .await;
            }
            return;
        };
        match store
            .export_media_with_id(&session_id, request, Some(&bg_export_id))
            .await
        {
            Ok(artifact) => {
                store.emit_export_progress(ExportProgress {
                    export_id: bg_export_id.clone(),
                    session_id: session_id.clone(),
                    format: bg_format,
                    phase: "writing".to_string(),
                    progress: 0.94,
                    completed_frames: Some(artifact.frame_count),
                    total_frames: Some(artifact.frame_count),
                    filename: Some(bg_filename.clone()),
                    path: Some(bg_path.clone()),
                    bytes: Some(artifact.bytes.len()),
                    message: format!("Saving {bg_filename}…"),
                });
                let total_bytes = artifact.bytes.len();
                let frame_count = artifact.frame_count;
                let write_res = tauri::async_runtime::spawn_blocking(move || {
                    std::fs::write(&dst, &artifact.bytes)
                        .map_err(|e| format!("write {}: {e}", dst.display()))
                })
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r);

                match write_res {
                    Ok(()) => {
                        let kb = (total_bytes / 1024).max(1);
                        let size_str = if kb >= 1024 {
                            format!("{:.1} MB", kb as f64 / 1024.0)
                        } else {
                            format!("{kb} KB")
                        };
                        store.emit_export_progress(ExportProgress {
                            export_id: bg_export_id,
                            session_id,
                            format: bg_format,
                            phase: "done".to_string(),
                            progress: 1.0,
                            completed_frames: Some(frame_count),
                            total_frames: Some(frame_count),
                            filename: Some(bg_filename.clone()),
                            path: Some(bg_path),
                            bytes: Some(total_bytes),
                            message: format!("Exported {bg_filename} ({size_str})"),
                        });
                    }
                    Err(err) => {
                        store.emit_export_progress(ExportProgress {
                            export_id: bg_export_id,
                            session_id,
                            format: bg_format,
                            phase: "error".to_string(),
                            progress: 1.0,
                            completed_frames: None,
                            total_frames: None,
                            filename: Some(bg_filename),
                            path: None,
                            bytes: None,
                            message: err,
                        });
                    }
                }
            }
            Err(_) => {
                // `export_media_with_id` already emitted the terminal `error` progress event.
            }
        }
    });

    Ok(Some(StartedExportReply {
        export_id,
        path: path_str,
        filename,
    }))
}

fn canonicalize_reveal_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err("Refusing invalid reveal path".to_string());
    }
    Path::new(trimmed)
        .canonicalize()
        .map_err(|e| format!("Refusing non-existent reveal path {raw}: {e}"))
}

#[tauri::command]
fn reveal_in_finder(path: String) -> Result<(), String> {
    let canon = canonicalize_reveal_path(&path)?;
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg("--")
            .arg(&canon)
            .spawn()
            .map_err(|e| format!("reveal {}: {e}", canon.display()))?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = canon;
    }
    Ok(())
}

#[tauri::command]
fn save_exported_dotwork(
    state: State<'_, DesktopState>,
    filename: String,
    dotwork_base64: String,
) -> Result<Option<String>, String> {
    let clean = dotwork_base64.split(',').next_back().unwrap_or(&dotwork_base64);
    let bytes = B64.decode(clean).map_err(|e| format!("invalid base64: {e}"))?;
    let safe_name = Path::new(&filename)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("artwork.dotwork");

    let picked = rfd::FileDialog::new()
        .set_title("Export .dotwork Bundle")
        .set_directory(&state.projects_dir)
        .set_file_name(safe_name)
        .add_filter("Dotwork Bundle", &["dotwork"])
        .save_file();

    let Some(dst) = picked else {
        return Ok(None);
    };
    std::fs::write(&dst, bytes).map_err(|e| format!("write {}: {e}", dst.display()))?;
    Ok(Some(dst.display().to_string()))
}

pub fn run() {
    let server = SessionBackend::connect_or_spawn_from_env()
        .expect("dotwork-server backend initialized");
    let projects_dir = default_projects_dir();
    let mut lock_roots = vec![projects_dir.clone()];
    if let Ok(cwd) = std::env::current_dir() {
        if cwd != projects_dir {
            lock_roots.push(cwd);
        }
    }
    let _daemon_lock = dotwork_server::register_daemon_lockfiles(
        &server.http_base(),
        &lock_roots,
        None,
        "dotwork-desktop",
    );
    let recents_file = default_recents_file();
    let saved_state = load_gallery_state(&recents_file);
    let starter_modules_dir = find_starter_modules_dir();
    if saved_state.archived.is_empty() {
        if let Some(store) = server.embedded_store() {
            let bg_projects_dir = projects_dir.clone();
            let bg_modules_dir = starter_modules_dir.clone();
            std::thread::spawn(move || {
                ensure_starter_projects(&bg_projects_dir, &store, bg_modules_dir.as_deref());
            });
        }
    }

    let initial_open_path = std::env::var("DOTWORK_OPEN_PROJECT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::args().skip(1).find(|arg| {
                (arg.ends_with(".dotproj") || arg.ends_with(".pc")) && Path::new(arg).exists()
            })
        });
    let initial_deep_link = std::env::var("DOTWORK_DEEP_LINK")
        .ok()
        .and_then(|s| parse_dotwork_deep_link(&s))
        .map(|d| d.url)
        .or_else(|| {
            std::env::args()
                .skip(1)
                .find_map(|arg| parse_dotwork_deep_link(&arg).map(|d| d.url))
        });

    let state = DesktopState {
        server,
        projects_dir,
        recents_file,
        recents: Mutex::new(saved_state.paths),
        archived: Mutex::new(saved_state.archived),
        gallery_cache: Mutex::new(HashMap::new()),
        dropped_paths: Mutex::new(HashSet::new()),
        starter_modules_dir,
        initial_open_path,
        initial_deep_link,
    };

    tauri::Builder::default()
        .manage(state)
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                let state = window.state::<DesktopState>();
                let mut dropped = state.dropped_paths.lock().unwrap_or_else(|e| e.into_inner());
                if dropped.len() > 256 {
                    dropped.clear();
                }
                for p in paths {
                    if let Ok(canon) = p.canonicalize() {
                        dropped.insert(canon);
                    }
                }
            }
        })
        .setup(|app| {
            let app_menu = SubmenuBuilder::new(app, "Dotwork Desktop")
                .item(&PredefinedMenuItem::about(app, None, None)?)
                .separator()
                .item(&PredefinedMenuItem::services(app, None)?)
                .separator()
                .item(&PredefinedMenuItem::hide(app, None)?)
                .item(&PredefinedMenuItem::hide_others(app, None)?)
                .item(&PredefinedMenuItem::show_all(app, None)?)
                .separator()
                .item(&PredefinedMenuItem::quit(app, None)?)
                .build()?;

            let new_proj = MenuItemBuilder::with_id("file.new", "New Project")
                .accelerator("CmdOrCtrl+N")
                .build(app)?;
            let new_from_media = MenuItemBuilder::with_id("file.new_from_media", "New From Media…")
                .accelerator("CmdOrCtrl+Shift+N")
                .build(app)?;
            let open_proj = MenuItemBuilder::with_id("file.open", "Open Project…")
                .accelerator("CmdOrCtrl+O")
                .build(app)?;
            let import_dw = MenuItemBuilder::with_id("file.import_dotwork", "Import .dotwork…")
                .accelerator("CmdOrCtrl+I")
                .build(app)?;
            let save_proj = MenuItemBuilder::with_id("file.save", "Save Project")
                .accelerator("CmdOrCtrl+S")
                .build(app)?;
            let export_proj = MenuItemBuilder::with_id("file.export", "Export…")
                .accelerator("CmdOrCtrl+Shift+E")
                .build(app)?;
            let go_home = MenuItemBuilder::with_id("view.home", "Home")
                .accelerator("CmdOrCtrl+1")
                .build(app)?;
            let close_tab = MenuItemBuilder::with_id("file.close_tab", "Close Tab")
                .accelerator("CmdOrCtrl+W")
                .build(app)?;

            let file_menu = SubmenuBuilder::new(app, "File")
                .item(&new_proj)
                .item(&new_from_media)
                .separator()
                .item(&open_proj)
                .item(&import_dw)
                .separator()
                .item(&save_proj)
                .item(&export_proj)
                .separator()
                .item(&go_home)
                .item(&close_tab)
                .build()?;

            let edit_menu = SubmenuBuilder::new(app, "Edit")
                .item(&PredefinedMenuItem::undo(app, None)?)
                .item(&PredefinedMenuItem::redo(app, None)?)
                .separator()
                .item(&PredefinedMenuItem::cut(app, None)?)
                .item(&PredefinedMenuItem::copy(app, None)?)
                .item(&PredefinedMenuItem::paste(app, None)?)
                .item(&PredefinedMenuItem::select_all(app, None)?)
                .build()?;

            let zoom_in = MenuItemBuilder::with_id("view.zoom_in", "Zoom In")
                .accelerator("CmdOrCtrl+=")
                .build(app)?;
            let zoom_out = MenuItemBuilder::with_id("view.zoom_out", "Zoom Out")
                .accelerator("CmdOrCtrl+-")
                .build(app)?;
            let zoom_reset = MenuItemBuilder::with_id("view.zoom_reset", "Actual Size")
                .accelerator("CmdOrCtrl+0")
                .build(app)?;
            let toggle_left = MenuItemBuilder::with_id("view.toggle_left_panel", "Toggle Layers Sidebar")
                .accelerator("CmdOrCtrl+[")
                .build(app)?;
            let toggle_right = MenuItemBuilder::with_id("view.toggle_right_panel", "Toggle Design / Chat Sidebar")
                .accelerator("CmdOrCtrl+]")
                .build(app)?;
            let toggle_all = MenuItemBuilder::with_id("view.toggle_all_panels", "Toggle All Panels")
                .accelerator("CmdOrCtrl+\\")
                .build(app)?;
            let shortcuts_item = MenuItemBuilder::with_id("view.shortcuts", "Keyboard Shortcuts")
                .accelerator("CmdOrCtrl+/")
                .build(app)?;

            let view_menu = SubmenuBuilder::new(app, "View")
                .item(&zoom_in)
                .item(&zoom_out)
                .item(&zoom_reset)
                .separator()
                .item(&toggle_left)
                .item(&toggle_right)
                .item(&toggle_all)
                .separator()
                .item(&shortcuts_item)
                .build()?;

            let window_menu = SubmenuBuilder::new(app, "Window")
                .item(&PredefinedMenuItem::minimize(app, None)?)
                .item(&PredefinedMenuItem::maximize(app, None)?)
                .build()?;

            let menu = MenuBuilder::new(app)
                .items(&[&app_menu, &file_menu, &edit_menu, &view_menu, &window_menu])
                .build()?;
            app.set_menu(menu)?;

            app.on_menu_event(|app_handle, event| {
                let id = event.id().as_ref();
                let _ = app_handle.emit("menu-action", id);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_info,
            gallery_list,
            gallery_open,
            gallery_attach_session,
            gallery_archive,
            gallery_restore,
            gallery_delete_permanent,
            pick_open_dotproj,
            pick_import_dotwork,
            pick_create_from_media,
            pick_add_media_to_session,
            gallery_create,
            gallery_create_from_dotwork,
            gallery_create_from_attachments,
            project_apply_style_and_save,
            gallery_save,
            gallery_close,
            export_session_artifact,
            reveal_in_finder,
            save_exported_dotwork,
        ])
        .build(tauri::generate_context!())
        .expect("error building Dotwork Desktop")
        .run(|app_handle, event| {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            if let tauri::RunEvent::Opened { urls } = event {
                for url in urls {
                    let raw = url.as_str();
                    if let Some(parsed) = parse_dotwork_deep_link(raw) {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.unminimize();
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                        let _ = app_handle.emit("dotwork://open-url", parsed.url);
                    } else if url.scheme() == "file" {
                        if let Ok(path) = url.to_file_path() {
                            let ext = path.extension().and_then(OsStr::to_str);
                            if matches!(ext, Some(DOTPROJ_EXTENSION) | Some("pc")) && path.exists() {
                                if let Some(win) = app_handle.get_webview_window("main") {
                                    let _ = win.unminimize();
                                    let _ = win.show();
                                    let _ = win.set_focus();
                                }
                                let _ = app_handle.emit(
                                    "dotwork://open-file",
                                    path.display().to_string(),
                                );
                            }
                        }
                    }
                }
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            let _ = (app_handle, event);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_module_id_validation_blocks_path_traversal() {
        assert!(is_valid_render_module_id("currents-wgsl"));
        assert!(is_valid_render_module_id("my_mod_01"));
        assert!(!is_valid_render_module_id(""));
        assert!(!is_valid_render_module_id("../secrets"));
        assert!(!is_valid_render_module_id("a/b"));
        assert!(!is_valid_render_module_id("a\\b"));
        assert!(!is_valid_render_module_id("foo.jpg"));
    }

    #[test]
    fn dotproj_path_authorization_confines_to_projects_dir_and_registered_handles() {
        let base = std::env::temp_dir().join(format!("dw-desktop-t42-{}", std::process::id()));
        let projects_dir = base.join("projects");
        let outside_dir = base.join("outside");
        std::fs::create_dir_all(&projects_dir).unwrap();
        std::fs::create_dir_all(&outside_dir).unwrap();

        let inside_proj = projects_dir.join("ok.dotproj");
        let outside_proj = outside_dir.join("other.dotproj");
        let registered_proj = outside_dir.join("recent.dotproj");
        let non_dotproj = projects_dir.join("readme.txt");
        std::fs::write(&inside_proj, b"zip").unwrap();
        std::fs::write(&outside_proj, b"zip").unwrap();
        std::fs::write(&registered_proj, b"zip").unwrap();
        std::fs::write(&non_dotproj, b"txt").unwrap();

        let recents = vec![registered_proj.to_string_lossy().to_string()];

        // Allowed: inside projects_dir
        assert!(authorize_dotproj_path(&projects_dir, None, &recents, &[], &inside_proj.to_string_lossy()).is_ok());
        // Allowed: registered recent handle
        assert!(authorize_dotproj_path(&projects_dir, None, &recents, &[], &registered_proj.to_string_lossy()).is_ok());
        // Refused: unregistered outside .dotproj
        assert!(authorize_dotproj_path(&projects_dir, None, &recents, &[], &outside_proj.to_string_lossy()).is_err());
        // Refused: traversal escaping projects_dir to outside .dotproj
        let traversal = projects_dir.join("../outside/other.dotproj");
        assert!(authorize_dotproj_path(&projects_dir, None, &recents, &[], &traversal.to_string_lossy()).is_err());
        // Refused: non-.dotproj file even inside projects_dir
        assert!(authorize_dotproj_path(&projects_dir, None, &recents, &[], &non_dotproj.to_string_lossy()).is_err());

        // Reveal path rejects flag-like non-existent strings & control chars, accepts real file
        assert!(canonicalize_reveal_path("-a /Applications/Calculator.app").is_err());
        assert!(canonicalize_reveal_path("bad\npath").is_err());
        assert!(canonicalize_reveal_path(&inside_proj.to_string_lossy()).is_ok());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn parses_valid_dotwork_deep_links_and_rejects_malformed() {
        let parsed = parse_dotwork_deep_link(
            "dotwork://session/sess_01?file=app.pc&node=HeroCard&select=1",
        )
        .expect("valid deep link");
        assert_eq!(parsed.session_id, "sess_01");
        assert_eq!(
            parsed.query.as_deref(),
            Some("file=app.pc&node=HeroCard&select=1")
        );
        assert_eq!(
            parsed.url,
            "dotwork://session/sess_01?file=app.pc&node=HeroCard&select=1"
        );

        let bare = parse_dotwork_deep_link("DOTWORK://SESSION/abc-123.v2").expect("case insensitive");
        assert_eq!(bare.session_id, "abc-123.v2");
        assert!(bare.query.is_none());

        assert!(parse_dotwork_deep_link("https://example.com/session/1").is_none());
        assert!(parse_dotwork_deep_link("dotwork://session/").is_none());
        assert!(parse_dotwork_deep_link("dotwork://session/../etc").is_none());
        assert!(parse_dotwork_deep_link("dotwork://session/a/b").is_none());
        assert!(parse_dotwork_deep_link("dotwork://session/ok\nnewline").is_none());
    }

    #[test]
    fn scaffolds_native_app_into_gallery_dir_and_reads_card() {
        let base = std::env::temp_dir().join(format!("dw-desktop-scaffold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let (entry_path, scaffold) =
            scaffold_app_into_dir(&base, "swiftui", "Skyline Weather").expect("scaffold ios");
        assert_eq!(scaffold.target_id, "swiftui");
        assert!(entry_path.is_file());
        assert!(entry_path.parent().unwrap().join("tokens.pc").is_file());

        let card = read_pc_project_card(&entry_path, &base, &HashSet::new(), &HashSet::new())
            .expect("gallery card");
        assert_eq!(card.engine_badge, "SwiftUI");
        assert_eq!(card.pc_count, 2);
        assert!(card.is_local);

        let _ = std::fs::remove_dir_all(&base);
    }
}
