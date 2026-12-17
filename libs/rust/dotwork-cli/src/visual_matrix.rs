//! Headless variant-matrix visual contact-sheet renderer, live browser layout oracle,
//! pure-Rust perceptual PNG snapshot differ, and `dotwork test [--visual] [--update]` CLI (`T61`).
//!
//! Zero Playwright / zero Node server / zero `.stories.tsx`:
//! - Uses `paperclip::enumerate_document_matrix` + `paperclip_html::emit_html_matrix_sheet`.
//! - Drives local Chrome/Chromium `--headless=new` (~0.7s) to capture both:
//!   1. A labeled multi-state PNG contact sheet (`Default | Light/Dark | Mobile 390px | Variants`),
//!   2. Real DOM layout measurements (`horizontalOverflow`, `clippedNodes`, `smallTouchTargets`, `zeroSize`).
//! - Performs pure-Rust PNG regression diffing against `.dotwork/snapshots/*.png` and emits
//!   3-up `Expected | Actual | Diff Heatmap` PNGs on visual regressions.

use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use dotwork_paperclip::sanitize_rel_pc_path;
use image::{ImageFormat, Rgba, RgbaImage};
use paperclip::{
    enumerate_document_matrix, LintPreset, MatrixCase, MatrixOptions, MemoryFileLoader, PcFileKind,
    PcGraph,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent_cmd::{
    collect_workspace_pc_and_schemas, execute_verify_local, resolve_project_root_or,
};
use crate::exit;

/// Measured browser layout audit for one contact-sheet tile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileLayoutAudit {
    pub id: String,
    pub component: String,
    pub label: String,
    pub viewport_width: u32,
    pub content_height: u32,
    pub horizontal_overflow: bool,
    pub overflow_px: i64,
    #[serde(default)]
    pub vertical_clipped: bool,
    pub zero_size: bool,
    #[serde(default)]
    pub clipped_nodes: Vec<String>,
    #[serde(default)]
    pub small_touch_targets: Vec<Value>,
    #[serde(default)]
    pub overflow_node_ids: Vec<String>,
    #[serde(default)]
    pub small_touch_node_ids: Vec<String>,
    #[serde(default)]
    pub low_contrast_nodes: Vec<Value>,
    #[serde(default)]
    pub missing_accessible_names: Vec<Value>,
    #[serde(default)]
    pub complex_bg_text_nodes: Vec<Value>,
    pub passed: bool,
}

/// Aggregated live layout audit extracted from Chrome `--dump-dom`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixLayoutReport {
    pub tile_count: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub tiles: Vec<TileLayoutAudit>,
}

/// Perceptual PNG snapshot diff result.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDiffReport {
    pub baseline_path: String,
    pub status: String, // "matched" | "updated" | "created" | "diff_exceeded"
    pub diff_percent: f64,
    pub threshold_percent: f64,
    pub changed_pixels: u64,
    pub total_pixels: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff_png_path: Option<String>,
    pub passed: bool,
}

/// Custom engine shader/runtime/pixel sentinel report extracted from headless Chrome (`#dw-engine-report`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineVisualAudit {
    #[serde(default)]
    pub mounted_count: usize,
    #[serde(default)]
    pub bundle_errors: Vec<Value>,
    #[serde(default)]
    pub shader_errors: Vec<Value>,
    #[serde(default)]
    pub runtime_errors: Vec<Value>,
    #[serde(default)]
    pub overlay_pointer_blocks: Vec<String>,
    #[serde(default)]
    pub canvas_audits: Vec<Value>,
    #[serde(default = "default_true")]
    pub passed: bool,
}

fn default_true() -> bool {
    true
}

/// Complete visual matrix capture & layout audit result for one `.pc` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualMatrixOutcome {
    pub available: bool,
    pub backend: String,
    pub target: String,
    pub path: String,
    pub case_count: usize,
    pub cases: Vec<MatrixCase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_sheet_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet_height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_report: Option<MatrixLayoutReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_report: Option<EngineVisualAudit>,
    pub layout_passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_diff: Option<SnapshotDiffReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Raw contact-sheet PNG bytes (omitted from JSON; attached as MCP `image/png` block).
    #[serde(skip)]
    pub png_bytes: Option<Vec<u8>>,
}

/// Locate a local Chrome or Chromium binary for zero-dependency headless rendering.
pub(crate) fn discover_chrome_binary() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("CHROME_PATH") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    const CANDIDATES: &[&str] = &[
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
    ];
    for c in CANDIDATES {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    for name in ["chromium", "google-chrome", "chromium-browser"] {
        if let Ok(out) = Command::new("which").arg(name).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() && Path::new(&s).is_file() {
                    return Some(PathBuf::from(s));
                }
            }
        }
    }
    None
}

fn sanitize_snapshot_stem(rel_path: &str) -> String {
    rel_path
        .trim_end_matches(".pc")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Render a real headless-browser variant-matrix contact sheet and live layout audit for `rel_path`.
pub(crate) fn run_visual_matrix_for_file(
    root: &Path,
    rel_path: &str,
    inline_source: Option<&str>,
    extra_files: &BTreeMap<String, String>,
    explicit_out_png: Option<&Path>,
    component_filter: Option<String>,
) -> Result<VisualMatrixOutcome, String> {
    run_visual_matrix_for_file_with_fuzz(
        root,
        rel_path,
        inline_source,
        extra_files,
        explicit_out_png,
        component_filter,
        false,
    )
}

pub(crate) fn run_visual_matrix_for_file_with_fuzz(
    root: &Path,
    rel_path: &str,
    inline_source: Option<&str>,
    extra_files: &BTreeMap<String, String>,
    explicit_out_png: Option<&Path>,
    component_filter: Option<String>,
    fuzz: bool,
) -> Result<VisualMatrixOutcome, String> {
    let clean_rel = sanitize_rel_pc_path(rel_path)?;
    let (mut files, _) = collect_workspace_pc_and_schemas(root);
    for (k, v) in extra_files {
        if let Ok(clean) = sanitize_rel_pc_path(k) {
            files.insert(clean, v.clone());
        }
    }
    if let Some(src) = inline_source {
        files.insert(clean_rel.clone(), src.to_string());
    }
    if !files.contains_key(&clean_rel) {
        let disk_p = root.join(&clean_rel);
        let src = fs::read_to_string(&disk_p)
            .map_err(|e| format!("Failed to read {}: {e}", disk_p.display()))?;
        files.insert(clean_rel.clone(), src);
    }

    let mut loader = MemoryFileLoader::default();
    for (k, v) in &files {
        loader = loader.with_file(k.clone(), v.clone());
    }
    let graph = PcGraph::load(&clean_rel, &loader)
        .map_err(|e| format!("Failed to load `.pc` graph for `{clean_rel}`: {e}"))?;
    let target = graph
        .documents
        .get(&clean_rel)
        .map(|d| d.effective_target().to_string())
        .unwrap_or_else(|| "html".to_string());

    let opts = MatrixOptions {
        component_filter,
        fuzz,
        ..Default::default()
    };
    let cases = enumerate_document_matrix(&graph, &clean_rel, &opts);

    if cases.is_empty() {
        return Ok(VisualMatrixOutcome {
            available: false,
            backend: "none".to_string(),
            target,
            path: clean_rel,
            case_count: 0,
            cases,
            contact_sheet_path: None,
            sheet_width: None,
            sheet_height: None,
            layout_report: None,
            engine_report: None,
            layout_passed: true,
            snapshot_diff: None,
            note: Some("No components found to render in matrix (token/style file).".to_string()),
            png_bytes: None,
        });
    }

    if target != "html" {
        return Ok(VisualMatrixOutcome {
            available: false,
            backend: format!("static-matrix-{target}"),
            target: target.clone(),
            path: clean_rel,
            case_count: cases.len(),
            cases,
            contact_sheet_path: None,
            sheet_width: None,
            sheet_height: None,
            layout_report: None,
            engine_report: None,
            layout_passed: true,
            snapshot_diff: None,
            note: Some(format!(
                "Enumerated variant matrix for `target {target}`; headless pixel rendering currently uses Chrome for `target html`."
            )),
            png_bytes: None,
        });
    }

    let Some(chrome) = discover_chrome_binary() else {
        return Ok(VisualMatrixOutcome {
            available: false,
            backend: "chrome-unavailable".to_string(),
            target,
            path: clean_rel,
            case_count: cases.len(),
            cases,
            contact_sheet_path: None,
            sheet_width: None,
            sheet_height: None,
            layout_report: None,
            engine_report: None,
            layout_passed: true,
            snapshot_diff: None,
            note: Some(
                "Chrome/Chromium binary not found (set `CHROME_PATH` to enable headless visual contact sheets)."
                    .to_string(),
            ),
            png_bytes: None,
        });
    };

    let lowered = paperclip_html::lower_html_css(&graph)
        .map_err(|e| format!("Failed to lower `{clean_rel}` to HTML/CSS: {e}"))?;
    let (mut html_doc, sheet_w, sheet_h) =
        paperclip_html::emit_html_matrix_sheet(&lowered, &cases, &clean_rel);

    let tmp_dir = tempfile::tempdir().map_err(|e| format!("Failed to create temp dir: {e}"))?;

    // Bundle any referenced custom web engines in-process via `oxc` and hydrate them inside Chrome
    // with SwiftShader WebGL2 + the single-source `surface-runtime.js` shader/pixel sentinel.
    let (has_custom_engines, bundle_errors) =
        prepare_matrix_custom_engines(root, &lowered, tmp_dir.path(), &mut html_doc);

    let html_path = tmp_dir.path().join("matrix.html");
    fs::write(&html_path, &html_doc)
        .map_err(|e| format!("Failed to write matrix HTML: {e}"))?;

    // Serve matrix HTML + bundled custom engine modules over an ephemeral loopback listener
    // (eliminating `file://` and `--allow-file-access-from-files`).
    let loopback = LoopbackDirServer::start(tmp_dir.path().to_path_buf())?;
    let matrix_url = format!("{}/matrix.html", loopback.base_url);

    let out_png = match explicit_out_png {
        Some(p) => p.to_path_buf(),
        None => root
            .join(".dotwork/visual")
            .join(format!("{}.matrix.png", sanitize_snapshot_stem(&clean_rel))),
    };
    if let Some(parent) = out_png.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }

    let profile_dir = tmp_dir.path().join("chrome-profile");
    let mut base_chrome_args: Vec<String> = vec![
        "--headless=new".to_string(),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--virtual-time-budget=1600".to_string(),
        format!("--user-data-dir={}", profile_dir.display()),
    ];
    if has_custom_engines {
        base_chrome_args.extend([
            "--enable-webgl".to_string(),
            "--use-gl=angle".to_string(),
            "--use-angle=swiftshader-webgl".to_string(),
            "--enable-unsafe-swiftshader".to_string(),
        ]);
    } else {
        base_chrome_args.push("--disable-gpu".to_string());
    }

    // 1. Capture live browser layout & custom-engine sentinel telemetry via `--dump-dom` (8s timeout).
    let mut dump_cmd = Command::new(&chrome);
    dump_cmd.args(&base_chrome_args).args([
        &format!("--window-size={sheet_w},{sheet_h}"),
        "--dump-dom",
        &matrix_url,
    ]);
    let dump_out = run_command_with_timeout(dump_cmd, std::time::Duration::from_secs(8))
        .map_err(|e| format!("Failed to launch headless Chrome for layout audit: {e}"))?;
    let dom_str = String::from_utf8_lossy(&dump_out.stdout);
    let layout_report = extract_matrix_report_from_dom(&dom_str);
    let mut engine_report = extract_engine_report_from_dom(&dom_str);
    if !bundle_errors.is_empty() {
        let rep = engine_report.get_or_insert_with(EngineVisualAudit::default);
        rep.bundle_errors = bundle_errors;
        rep.passed = false;
    }

    // Adjust final screenshot height cleanly to actual rendered rows when known.
    let final_h = layout_report
        .as_ref()
        .map(|rep| {
            let max_tile_h = rep
                .tiles
                .iter()
                .map(|t| t.content_height.clamp(96, 460))
                .max()
                .unwrap_or(240);
            let cols = if rep.tile_count <= 1 { 1 } else { 2 };
            let rows = (rep.tile_count as u32).div_ceil(cols).max(1);
            (rows * (max_tile_h + 56) + 84).clamp(240, 3200)
        })
        .unwrap_or(sheet_h);

    // 2. Capture crisp real-browser PNG contact sheet via `--screenshot` (8s timeout).
    let mut shot_cmd = Command::new(&chrome);
    shot_cmd.args(&base_chrome_args).args([
        &format!("--window-size={sheet_w},{final_h}"),
        &format!("--screenshot={}", out_png.display()),
        &matrix_url,
    ]);
    let shot_out = run_command_with_timeout(shot_cmd, std::time::Duration::from_secs(8))
        .map_err(|e| format!("Failed to launch headless Chrome for screenshot: {e}"))?;

    drop(loopback);

    if !shot_out.status.success() || !out_png.is_file() {
        let stderr = String::from_utf8_lossy(&shot_out.stderr);
        return Err(format!("Headless Chrome screenshot failed: {stderr}"));
    }

    let png_bytes =
        fs::read(&out_png).map_err(|e| format!("Failed to read {}: {e}", out_png.display()))?;
    let mut layout_report = layout_report;
    if let Some(ref mut rep) = layout_report {
        let project_cfg = paperclip::DotworkProjectConfig::load(root);
        let lint_cfg = &project_cfg.paperclip.lint;
        let policy = lint_cfg.contrast_policy;
        let check_rendered_contrast = policy != paperclip::ContrastPolicy::Off
            && lint_cfg.effective_level("a11y-rendered-contrast", &clean_rel)
                != paperclip::LintLevel::Off;
        if check_rendered_contrast {
            audit_complex_bg_pixels_on_sheet(&png_bytes, rep, policy);
        }
        let check_overflow = lint_cfg.effective_level("visual-horizontal-overflow", &clean_rel)
            != paperclip::LintLevel::Off;
        let check_clipping = lint_cfg.effective_level("visual-text-clipping", &clean_rel)
            != paperclip::LintLevel::Off;
        let check_touch = lint_cfg.effective_level("visual-touch-target", &clean_rel)
            != paperclip::LintLevel::Off;
        let check_a11y_name = lint_cfg.effective_level("a11y-accessible-name", &clean_rel)
            != paperclip::LintLevel::Off;
        let mut passed_count = 0usize;
        let mut failed_count = 0usize;
        for tile in &mut rep.tiles {
            if !check_overflow {
                tile.horizontal_overflow = false;
                tile.overflow_node_ids.clear();
            }
            if !check_clipping {
                tile.vertical_clipped = false;
                tile.clipped_nodes.clear();
            }
            if !check_touch {
                tile.small_touch_targets.clear();
                tile.small_touch_node_ids.clear();
            }
            if !check_a11y_name {
                tile.missing_accessible_names.clear();
            }
            let tile_failed = tile.zero_size
                || (check_overflow && tile.horizontal_overflow)
                || (check_clipping && (tile.vertical_clipped || !tile.clipped_nodes.is_empty()))
                || (check_touch && !tile.small_touch_targets.is_empty())
                || (check_a11y_name && !tile.missing_accessible_names.is_empty());
            tile.passed = !tile_failed;
            if tile.passed {
                passed_count += 1;
            } else {
                failed_count += 1;
            }
        }
        rep.passed_count = passed_count;
        rep.failed_count = failed_count;
    }
    // Fail closed if the browser layout oracle did not produce a report.
    let dom_layout_passed = layout_report
        .as_ref()
        .is_some_and(|r| r.failed_count == 0);
    let engine_passed = engine_report.as_ref().map(|r| r.passed).unwrap_or(!has_custom_engines);
    let layout_passed = dom_layout_passed && engine_passed;

    Ok(VisualMatrixOutcome {
        available: true,
        backend: if has_custom_engines {
            "chrome-headless-webgl".to_string()
        } else {
            "chrome-headless".to_string()
        },
        target,
        path: clean_rel,
        case_count: cases.len(),
        cases,
        contact_sheet_path: Some(out_png.display().to_string()),
        sheet_width: Some(sheet_w),
        sheet_height: Some(final_h),
        layout_report,
        engine_report,
        layout_passed,
        snapshot_diff: None,
        note: None,
        png_bytes: Some(png_bytes),
    })
}

struct LoopbackDirServer {
    base_url: String,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl LoopbackDirServer {
    fn start(root_dir: PathBuf) -> Result<Self, String> {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;

        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed to bind loopback visual server: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("Failed to read loopback addr: {e}"))?;
        let _ = listener.set_nonblocking(true);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();

        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let raw_path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/matrix.html");
                        let rel = raw_path
                            .split('?')
                            .next()
                            .unwrap_or("/matrix.html")
                            .trim_start_matches('/');
                        let safe = !rel.is_empty() && !rel.contains("..");
                        let file_path = root_dir.join(if rel.is_empty() { "matrix.html" } else { rel });
                        if safe && file_path.is_file() {
                            if let Ok(bytes) = fs::read(&file_path) {
                                let mime = match file_path.extension().and_then(|e| e.to_str()) {
                                    Some("html") => "text/html; charset=utf-8",
                                    Some("js" | "mjs") => "application/javascript; charset=utf-8",
                                    Some("css") => "text/css; charset=utf-8",
                                    Some("json") => "application/json; charset=utf-8",
                                    Some("svg") => "image/svg+xml",
                                    Some("png") => "image/png",
                                    _ => "application/octet-stream",
                                };
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    bytes.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                let _ = stream.write_all(&bytes);
                            }
                        } else {
                            let _ = stream.write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found",
                            );
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            base_url: format!("http://{addr}"),
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for LoopbackDirServer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_command_with_timeout(
    mut cmd: Command,
    timeout: std::time::Duration,
) -> Result<std::process::Output, String> {
    use std::io::Read;
    use std::process::Stdio;
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut s) = stdout_pipe {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let stderr_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut s) = stderr_pipe {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });

    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_thread.join();
                    let _ = stderr_thread.join();
                    return Err(format!("timed out after {}s", timeout.as_secs()));
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    Ok(std::process::Output {
        status,
        stdout,
        stderr,
    })
}

fn collect_mounted_custom_engines(
    node: &paperclip_html::HtmlNode,
    out: &mut BTreeMap<String, String>,
) {
    match node {
        paperclip_html::HtmlNode::MountedTarget {
            target,
            source_file,
            children,
            ..
        } => {
            if !matches!(target.as_str(), "dotwork/skin" | "dotwork/brushwork" | "html") {
                out.entry(target.clone()).or_insert_with(|| source_file.clone());
            }
            for ch in children {
                collect_mounted_custom_engines(ch, out);
            }
        }
        paperclip_html::HtmlNode::Element { children, .. } => {
            for ch in children {
                collect_mounted_custom_engines(ch, out);
            }
        }
        _ => {}
    }
}

fn prepare_matrix_custom_engines(
    root: &Path,
    lowered: &paperclip_html::HtmlCssOutput,
    tmp_dir: &Path,
    html_doc: &mut String,
) -> (bool, Vec<Value>) {
    let mut targets = BTreeMap::new();
    for comp in &lowered.components {
        collect_mounted_custom_engines(&comp.root, &mut targets);
    }
    if targets.is_empty() {
        return (false, Vec::new());
    }

    let engines_out_dir = tmp_dir.join("engines");
    let _ = fs::create_dir_all(&engines_out_dir);
    let mut bundle_errors = Vec::new();
    let mut manifest_engines = serde_json::Map::new();

    for (target_id, source_file) in &targets {
        let scene_path = root.join(source_file);
        let Some(engine_dir) = scene_path.parent() else {
            continue;
        };
        let entry_name = ["engine.ts", "engine.tsx", "engine.js", "engine.mjs"]
            .into_iter()
            .find(|name| engine_dir.join(name).is_file());
        let Some(entry_name) = entry_name else {
            continue;
        };
        let mut engine_files = BTreeMap::new();
        if let Ok(entries) = fs::read_dir(engine_dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_file() {
                    if let (Some(fname), Ok(content)) = (
                        p.file_name().and_then(|s| s.to_str()),
                        fs::read_to_string(&p),
                    ) {
                        if matches!(
                            p.extension().and_then(|e| e.to_str()),
                            Some("ts" | "tsx" | "js" | "mjs" | "json" | "glsl" | "wgsl")
                        ) {
                            engine_files.insert(fname.to_string(), content);
                        }
                    }
                }
            }
        }
        let bundled = dotwork_compiler::code_bundler::bundle_code_entry(
            &engine_files,
            entry_name,
            dotwork_compiler::code_bundler::BundleTarget::WebEsm,
        );
        let rel_engine = engine_dir
            .join(entry_name)
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| entry_name.to_string());
        if !bundled.ok {
            for d in bundled.diagnostics {
                bundle_errors.push(json!({
                    "target": target_id,
                    "phase": "bundle",
                    "file": d.file.unwrap_or_else(|| rel_engine.clone()),
                    "line": d.line,
                    "column": d.column,
                    "message": d.message,
                }));
            }
            continue;
        }
        let slug: String = target_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let out_js = engines_out_dir.join(format!("{slug}.mjs"));
        if fs::write(&out_js, &bundled.js).is_ok() {
            manifest_engines.insert(
                target_id.clone(),
                json!({
                    "url": format!("./engines/{slug}.mjs"),
                    "sourceFile": rel_engine,
                }),
            );
        }
    }

    if manifest_engines.is_empty() && bundle_errors.is_empty() {
        return (false, Vec::new());
    }

    let runtime_js = include_str!("../../dotwork-server/assets/surface-runtime.js");
    let _ = fs::write(tmp_dir.join("surface-runtime.js"), runtime_js);
    let manifest_json = serde_json::to_string(&json!({ "engines": manifest_engines }))
        .unwrap_or_else(|_| "{\"engines\":{}}".to_string());
    let inject = format!(
        "\n<script type=\"application/json\" id=\"dw-matrix-engines\">{manifest_json}</script>\n<script type=\"module\" src=\"./surface-runtime.js\"></script>\n"
    );
    if let Some(pos) = html_doc.rfind("</body>") {
        html_doc.insert_str(pos, &inject);
    } else {
        html_doc.push_str(&inject);
    }
    (true, bundle_errors)
}

fn extract_engine_report_from_dom(dom: &str) -> Option<EngineVisualAudit> {
    let marker = "id=\"dw-engine-report\"";
    let idx = dom.find(marker)?;
    let after_open = dom[idx..].find('>')? + idx + 1;
    let end = dom[after_open..].find("</script>")? + after_open;
    let raw_json = dom[after_open..end].trim();
    serde_json::from_str::<EngineVisualAudit>(raw_json).ok()
}

fn extract_matrix_report_from_dom(dom: &str) -> Option<MatrixLayoutReport> {
    let marker = "id=\"dw-matrix-report\"";
    let idx = dom.find(marker)?;
    let after_open = dom[idx..].find('>')? + idx + 1;
    let end = dom[after_open..].find("</script>")? + after_open;
    let raw_json = dom[after_open..end].trim();
    serde_json::from_str::<MatrixLayoutReport>(raw_json).ok()
}

/// Evaluate rendered pixel readability behind `complexBgTextNodes` (gradients, frosted glass,
/// images, and mounted shader/brushwork canvases) directly against the captured contact-sheet PNG.
/// Samples the immediate non-foreground background band around each text box to avoid anti-aliased
/// glyph contamination, then computes worst-patch WCAG/APCA scores and recommended scrim opacity.
fn audit_complex_bg_pixels_on_sheet(
    png_bytes: &[u8],
    report: &mut MatrixLayoutReport,
    policy: paperclip::ContrastPolicy,
) {
    let Ok(img) = image::load_from_memory(png_bytes).map(|i| i.to_rgba8()) else {
        return;
    };
    let (img_w, img_h) = img.dimensions();
    if img_w == 0 || img_h == 0 {
        return;
    }

    for tile in &mut report.tiles {
        if tile.complex_bg_text_nodes.is_empty() {
            continue;
        }
        for node in &tile.complex_bg_text_nodes {
            let Some(rect) = node.get("rect") else { continue };
            let rx = rect.get("x").and_then(Value::as_i64).unwrap_or(-1);
            let ry = rect.get("y").and_then(Value::as_i64).unwrap_or(-1);
            let rw = rect.get("w").and_then(Value::as_i64).unwrap_or(0);
            let rh = rect.get("h").and_then(Value::as_i64).unwrap_or(0);
            if rx < 0 || ry < 0 || rw < 4 || rh < 4 {
                continue;
            }
            let Some(fg_arr) = node.get("fg").and_then(Value::as_array) else {
                continue;
            };
            if fg_arr.len() < 4 {
                continue;
            }
            let fg = paperclip::Rgba {
                r: fg_arr[0].as_f64().unwrap_or(255.0) / 255.0,
                g: fg_arr[1].as_f64().unwrap_or(255.0) / 255.0,
                b: fg_arr[2].as_f64().unwrap_or(255.0) / 255.0,
                a: fg_arr[3].as_f64().unwrap_or(1.0),
            };
            let font_px = node.get("fontSize").and_then(Value::as_f64).unwrap_or(14.0);
            let font_weight = node
                .get("fontWeight")
                .and_then(Value::as_u64)
                .unwrap_or(400) as u16;

            // Sample background pixels along the 2px perimeter ring immediately outside the text
            // glyph box (filtering pixels close to `fg` to eliminate glyph/AA bleed).
            let x0 = (rx - 2).clamp(0, (img_w as i64) - 1) as u32;
            let y0 = (ry - 2).clamp(0, (img_h as i64) - 1) as u32;
            let x1 = (rx + rw + 1).clamp(0, (img_w as i64) - 1) as u32;
            let y1 = (ry + rh + 1).clamp(0, (img_h as i64) - 1) as u32;

            let mut samples: Vec<paperclip::Rgba> = Vec::new();
            let step_x = ((x1 - x0) / 16).max(1);
            for x in (x0..=x1).step_by(step_x as usize) {
                for y in [y0, y1] {
                    let p = img.get_pixel(x, y).0;
                    let bg = paperclip::Rgba {
                        r: p[0] as f64 / 255.0,
                        g: p[1] as f64 / 255.0,
                        b: p[2] as f64 / 255.0,
                        a: 1.0,
                    };
                    if bg.delta_e(fg) > 10.0 {
                        samples.push(bg);
                    }
                }
            }
            if samples.is_empty() {
                continue;
            }

            let mut verdicts: Vec<(f64, paperclip::ReadabilityVerdict, paperclip::Rgba)> = samples
                .iter()
                .map(|&bg| {
                    let v = paperclip::evaluate_readability(fg, bg, font_px, font_weight, policy);
                    (v.wcag_ratio, v, bg)
                })
                .collect();
            verdicts.sort_by(|a, b| a.0.total_cmp(&b.0));

            // Use 5th-percentile worst patch so a single 1px sparkle doesn't false-alarm.
            let p5_idx = (verdicts.len() / 20).min(verdicts.len() - 1);
            let (_, ref worst_verdict, worst_bg) = verdicts[p5_idx];

            if !worst_verdict.passed && tile.low_contrast_nodes.len() < 12 {
                let min_l = samples
                    .iter()
                    .map(|c| c.relative_luminance())
                    .fold(1.0f64, f64::min);
                let max_l = samples
                    .iter()
                    .map(|c| c.relative_luminance())
                    .fold(0.0f64, f64::max);
                let high_variance = (max_l - min_l) >= 0.25;
                let scrim_rgb = if fg.relative_luminance() >= 0.45 {
                    paperclip::Rgba { r: 0.035, g: 0.043, b: 0.07, a: 1.0 }
                } else {
                    paperclip::Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }
                };
                let recommended_scrim = paperclip::solve_scrim_opacity(
                    fg,
                    &samples,
                    scrim_rgb,
                    font_px,
                    font_weight,
                    policy,
                );
                let suggested_hex = if !high_variance {
                    paperclip::solve_minimal_lightness(fg, worst_bg, font_px, font_weight, policy)
                        .map(|c| c.canonical_key())
                } else {
                    None
                };

                tile.low_contrast_nodes.push(json!({
                    "pcId": node.get("pcId").and_then(Value::as_str).unwrap_or(""),
                    "text": node.get("text").and_then(Value::as_str).unwrap_or(""),
                    "surface": "complex-pixel",
                    "contrastRatio": (worst_verdict.wcag_ratio * 100.0).round() / 100.0,
                    "requiredRatio": worst_verdict.required_wcag,
                    "apcaLc": (worst_verdict.apca_lc.abs() * 10.0).round() / 10.0,
                    "requiredApcaLc": worst_verdict.required_apca_lc,
                    "highVariance": high_variance,
                    "recommendedScrimOpacity": recommended_scrim,
                    "suggestedHex": suggested_hex,
                }));
            }
        }
    }
}

/// Compare two PNGs pixel-by-pixel with ±3 channel antialiasing tolerance.
/// Returns `(diff_percent, changed_pixels, total_pixels, optional_3up_diff_png_bytes)`.
pub(crate) fn diff_png_images(
    expected_png: &[u8],
    actual_png: &[u8],
    threshold_percent: f64,
) -> Result<(f64, u64, u64, Option<Vec<u8>>), String> {
    let exp = image::load_from_memory(expected_png)
        .map_err(|e| format!("decode baseline PNG: {e}"))?
        .to_rgba8();
    let act = image::load_from_memory(actual_png)
        .map_err(|e| format!("decode actual PNG: {e}"))?
        .to_rgba8();

    let (ew, eh) = exp.dimensions();
    let (aw, ah) = act.dimensions();
    let w = ew.max(aw);
    let h = eh.max(ah);
    let total = (w as u64) * (h as u64);
    if total == 0 {
        return Ok((0.0, 0, 0, None));
    }

    let mut changed = 0u64;
    let mut heatmap = RgbaImage::from_pixel(w, h, Rgba([14, 16, 22, 255]));

    for y in 0..h {
        for x in 0..w {
            let p1 = if x < ew && y < eh {
                exp.get_pixel(x, y).0
            } else {
                [0, 0, 0, 0]
            };
            let p2 = if x < aw && y < ah {
                act.get_pixel(x, y).0
            } else {
                [0, 0, 0, 0]
            };
            let dr = (p1[0] as i16 - p2[0] as i16).abs();
            let dg = (p1[1] as i16 - p2[1] as i16).abs();
            let db = (p1[2] as i16 - p2[2] as i16).abs();
            let da = (p1[3] as i16 - p2[3] as i16).abs();
            if dr > 3 || dg > 3 || db > 3 || da > 3 {
                changed += 1;
                heatmap.put_pixel(x, y, Rgba([255, 56, 96, 255]));
            } else {
                // Dimmed grayscale context so diff pixels pop clearly.
                let lum = ((p2[0] as u16 + p2[1] as u16 + p2[2] as u16) / 6) as u8;
                heatmap.put_pixel(x, y, Rgba([lum, lum, lum, 255]));
            }
        }
    }

    let diff_percent = (changed as f64 / total as f64) * 100.0;
    if diff_percent <= threshold_percent {
        return Ok((diff_percent, changed, total, None));
    }

    // Build 3-up side-by-side comparison PNG: Expected | Actual | Diff Heatmap.
    let gap = 6u32;
    let mut composite = RgbaImage::from_pixel(w * 3 + gap * 2, h, Rgba([24, 28, 38, 255]));
    image::imageops::overlay(&mut composite, &exp, 0, 0);
    image::imageops::overlay(&mut composite, &act, (w + gap) as i64, 0);
    image::imageops::overlay(&mut composite, &heatmap, ((w + gap) * 2) as i64, 0);

    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(composite)
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| format!("encode diff PNG: {e}"))?;

    Ok((diff_percent, changed, total, Some(buf.into_inner())))
}

/// Compare or update a snapshot baseline at `.dotwork/snapshots/<stem>.png`.
pub(crate) fn compare_or_update_snapshot(
    root: &Path,
    rel_path: &str,
    actual_png: &[u8],
    update: bool,
    threshold_percent: f64,
) -> Result<SnapshotDiffReport, String> {
    let stem = sanitize_snapshot_stem(rel_path);
    let snap_dir = root.join(".dotwork/snapshots");
    let baseline_path = snap_dir.join(format!("{stem}.png"));

    let existed_before = baseline_path.is_file();
    if update || !existed_before {
        fs::create_dir_all(&snap_dir)
            .map_err(|e| format!("Failed to create {}: {e}", snap_dir.display()))?;
        fs::write(&baseline_path, actual_png)
            .map_err(|e| format!("Failed to write baseline {}: {e}", baseline_path.display()))?;
        let status = if update && existed_before {
            "updated"
        } else {
            "created"
        };
        return Ok(SnapshotDiffReport {
            baseline_path: baseline_path.display().to_string(),
            status: status.to_string(),
            diff_percent: 0.0,
            threshold_percent,
            changed_pixels: 0,
            total_pixels: 0,
            diff_png_path: None,
            passed: true,
        });
    }

    let expected_png = fs::read(&baseline_path)
        .map_err(|e| format!("Failed to read baseline {}: {e}", baseline_path.display()))?;
    let (diff_percent, changed_pixels, total_pixels, diff_png_opt) =
        diff_png_images(&expected_png, actual_png, threshold_percent)?;
    let passed = diff_percent <= threshold_percent;
    let diff_png_path = if let Some(diff_bytes) = diff_png_opt {
        let diff_out = root.join(".dotwork/visual").join(format!("{stem}.diff.png"));
        if let Some(parent) = diff_out.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&diff_out, diff_bytes)
            .map_err(|e| format!("Failed to write diff PNG {}: {e}", diff_out.display()))?;
        Some(diff_out.display().to_string())
    } else {
        None
    };

    Ok(SnapshotDiffReport {
        baseline_path: baseline_path.display().to_string(),
        status: if passed {
            "matched".to_string()
        } else {
            "diff_exceeded".to_string()
        },
        diff_percent: (diff_percent * 1000.0).round() / 1000.0,
        threshold_percent,
        changed_pixels,
        total_pixels,
        diff_png_path,
        passed,
    })
}

/// Shared execution for `dotwork test [--visual] [--update]` CLI and MCP `dotwork_test_matrix`.
pub(crate) fn execute_test_matrix_local(
    cwd: &Path,
    target_path: Option<&str>,
    visual: bool,
    update: bool,
    threshold_percent: f64,
    strict: bool,
) -> Result<(Value, Option<Vec<u8>>), String> {
    execute_test_matrix_local_with_fuzz(cwd, target_path, visual, update, threshold_percent, strict, false)
}

pub(crate) fn execute_test_matrix_local_with_fuzz(
    cwd: &Path,
    target_path: Option<&str>,
    visual: bool,
    update: bool,
    threshold_percent: f64,
    strict: bool,
    fuzz: bool,
) -> Result<(Value, Option<Vec<u8>>), String> {
    let anchor = target_path
        .map(|p| {
            let pb = PathBuf::from(p);
            if pb.is_absolute() {
                pb
            } else {
                cwd.join(pb)
            }
        })
        .unwrap_or_else(|| cwd.to_path_buf());
    let root = resolve_project_root_or(&anchor, cwd);

    let (all_pc, _) = collect_workspace_pc_and_schemas(&root);
    let target_files: Vec<String> = if let Some(raw_p) = target_path {
        let pb = PathBuf::from(raw_p);
        let full = if pb.is_absolute() { pb } else { cwd.join(&pb) };
        if full.is_file() {
            let rel = full
                .strip_prefix(&root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| raw_p.to_string());
            vec![rel]
        } else {
            let prefix = full
                .strip_prefix(&root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            all_pc
                .keys()
                .filter(|k| prefix.is_empty() || k.starts_with(&prefix))
                .cloned()
                .collect()
        }
    } else {
        all_pc.keys().cloned().collect()
    };

    let preset = if strict {
        Some(LintPreset::Strict)
    } else {
        None
    };

    let mut results = Vec::new();
    let mut passed_files = 0usize;
    let mut failed_files = 0usize;
    let mut first_sheet_png: Option<Vec<u8>> = None;

    for rel in &target_files {
        let Some(src) = all_pc.get(rel) else {
            continue;
        };
        if let Ok(doc) = paperclip::parse_document(src, rel) {
            if doc.classify_kind() == PcFileKind::TokenFile || doc.components.is_empty() {
                continue;
            }
        }

        let verify_res = execute_verify_local(
            &root,
            Some(rel),
            None,
            &BTreeMap::new(),
            false,
            false,
            preset,
            Vec::new(),
        )?;

        let mut visual_outcome = if visual && verify_res.valid {
            let mut vm = run_visual_matrix_for_file_with_fuzz(
                &root,
                rel,
                None,
                &BTreeMap::new(),
                None,
                None,
                fuzz,
            )?;
            if !fuzz {
                if let Some(ref png) = vm.png_bytes {
                    let snap =
                        compare_or_update_snapshot(&root, rel, png, update, threshold_percent)?;
                    vm.snapshot_diff = Some(snap);
                    if first_sheet_png.is_none() {
                        first_sheet_png = Some(png.clone());
                    }
                }
            } else if let Some(ref png) = vm.png_bytes {
                if first_sheet_png.is_none() {
                    first_sheet_png = Some(png.clone());
                }
            }
            Some(vm)
        } else {
            None
        };

        let layout_ok = visual_outcome
            .as_ref()
            .map(|v| v.layout_passed)
            .unwrap_or(true);
        let snap_ok = visual_outcome
            .as_ref()
            .and_then(|v| v.snapshot_diff.as_ref())
            .map(|s| s.passed)
            .unwrap_or(true);
        let file_passed = verify_res.valid && layout_ok && snap_ok;
        if file_passed {
            passed_files += 1;
        } else {
            failed_files += 1;
        }

        if let Some(ref mut v) = visual_outcome {
            v.png_bytes = None;
        }
        results.push(json!({
            "path": rel,
            "passed": file_passed,
            "valid": verify_res.valid,
            "errorCount": verify_res.error_count,
            "warningCount": verify_res.warning_count,
            "visual": visual_outcome,
            "diagnostics": if verify_res.valid { json!([]) } else { json!(verify_res.diagnostics) },
        }));
    }

    let summary = json!({
        "ok": failed_files == 0,
        "visual": visual,
        "updated": update,
        "filesTested": results.len(),
        "passedFiles": passed_files,
        "failedFiles": failed_files,
        "results": results,
    });
    Ok((summary, first_sheet_png))
}

pub(crate) fn run_test_cli(args: &[String]) -> u8 {
    let mut target: Option<String> = None;
    let mut visual = true;
    let mut update = false;
    let mut strict = false;
    let mut fuzz = false;
    let mut json_output = false;
    let mut threshold = 0.05f64;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork test [<file.pc | dir>] [--visual | --no-visual] [--fuzz] [--update] [--threshold <pct>] [--strict] [--json]"
                );
                return exit::DONE;
            }
            "--visual" => visual = true,
            "--no-visual" => visual = false,
            "--fuzz" => {
                fuzz = true;
                visual = true;
            }
            "--update" | "-u" => update = true,
            "--strict" => strict = true,
            "--json" => json_output = true,
            "--threshold" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    if let Ok(parsed) = v.parse::<f64>() {
                        threshold = parsed.max(0.0);
                    }
                }
            }
            other if !other.starts_with('-') && target.is_none() => {
                target = Some(other.to_string());
            }
            other => {
                eprintln!("dotwork test: unknown argument `{other}`");
                return exit::USAGE;
            }
        }
        i += 1;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (summary, _) = match execute_test_matrix_local_with_fuzz(
        &cwd,
        target.as_deref(),
        visual,
        update,
        threshold,
        strict,
        fuzz,
    ) {
            Ok(pair) => pair,
            Err(msg) => {
                if json_output {
                    println!("{}", json!({ "ok": false, "error": msg }));
                } else {
                    eprintln!("dotwork test: {msg}");
                }
                return exit::COMMAND_ERROR;
            }
        };

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        let tested = summary["filesTested"].as_u64().unwrap_or(0);
        let passed = summary["passedFiles"].as_u64().unwrap_or(0);
        let failed = summary["failedFiles"].as_u64().unwrap_or(0);
        println!(
            "dotwork test: {passed}/{tested} file(s) passed ({failed} failed){}",
            if visual { " [headless visual matrix]" } else { "" }
        );
        if let Some(arr) = summary["results"].as_array() {
            for r in arr {
                let p = r["path"].as_str().unwrap_or("");
                let ok = r["passed"].as_bool().unwrap_or(false);
                let sheet = r
                    .pointer("/visual/contactSheetPath")
                    .and_then(Value::as_str)
                    .unwrap_or("-");
                let tile_info = r
                    .pointer("/visual/layoutReport")
                    .map(|lr| {
                        format!(
                            "tiles {}/{} ok",
                            lr["passedCount"].as_u64().unwrap_or(0),
                            lr["tileCount"].as_u64().unwrap_or(0)
                        )
                    })
                    .unwrap_or_else(|| "static".to_string());
                let snap_info = r
                    .pointer("/visual/snapshotDiff")
                    .map(|sd| {
                        format!(
                            "snapshot={} ({:.2}%)",
                            sd["status"].as_str().unwrap_or("-"),
                            sd["diffPercent"].as_f64().unwrap_or(0.0)
                        )
                    })
                    .unwrap_or_default();
                println!(
                    "  [{}] {} — {} {} (sheet: {})",
                    if ok { "PASS" } else { "FAIL" },
                    p,
                    tile_info,
                    snap_info,
                    sheet
                );
                if let Some(tiles) = r.pointer("/visual/layoutReport/tiles").and_then(Value::as_array)
                {
                    for t in tiles {
                        if !t["passed"].as_bool().unwrap_or(true) {
                            println!(
                                "    ! {} — overflow={} (+{}px) clipped={} smallTargets={}",
                                t["label"].as_str().unwrap_or(""),
                                t["horizontalOverflow"],
                                t["overflowPx"],
                                t["clippedNodes"],
                                t["smallTouchTargets"]
                            );
                        }
                    }
                }
            }
        }
    }

    if summary["ok"].as_bool().unwrap_or(false) {
        exit::DONE
    } else {
        exit::COMMAND_ERROR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_diff_detects_identical_and_changed_images_and_emits_3up_diff() {
        let img_a = RgbaImage::from_pixel(32, 32, Rgba([20, 24, 32, 255]));
        let mut img_b = img_a.clone();
        for y in 0..16 {
            for x in 0..16 {
                img_b.put_pixel(x, y, Rgba([255, 60, 100, 255]));
            }
        }
        let mut buf_a = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img_a)
            .write_to(&mut buf_a, ImageFormat::Png)
            .unwrap();
        let mut buf_b = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img_b)
            .write_to(&mut buf_b, ImageFormat::Png)
            .unwrap();

        let (pct_same, ch_same, _, diff_same) =
            diff_png_images(buf_a.get_ref(), buf_a.get_ref(), 0.5).unwrap();
        assert_eq!(pct_same, 0.0);
        assert_eq!(ch_same, 0);
        assert!(diff_same.is_none());

        let (pct_diff, ch_diff, total, diff_png) =
            diff_png_images(buf_a.get_ref(), buf_b.get_ref(), 0.5).unwrap();
        assert_eq!(ch_diff, 256);
        assert_eq!(total, 1024);
        assert!((pct_diff - 25.0).abs() < 0.01);
        let rendered_diff = image::load_from_memory(&diff_png.expect("3-up diff png")).unwrap();
        assert_eq!(rendered_diff.width(), 32 * 3 + 12);
        assert_eq!(rendered_diff.height(), 32);
    }
}
