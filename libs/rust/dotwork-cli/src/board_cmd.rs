//! `dotwork board` — Multi-Screen Infinite Studio Board Renderer & Live Layout Auditor.
//!
//! Scans all screen/component `.pc` files in a workspace (or `pc/screens`), lowers every screen
//! including all composed child components (`AppSidebar`, `MetricTile`, etc.), and renders all
//! screens side-by-side onto ONE high-DPI Studio Board PNG in ~1s via headless Chrome with live
//! overflow & touch-target audit badges.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use paperclip::{
    collect_document_frames, parse_document, MemoryFileLoader, PcFileKind, PcGraph,
};
use paperclip_html::{emit_html_preview, lower_html_css};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent_cmd::{collect_workspace_pc_and_schemas, resolve_project_root_or};
use crate::exit;

const BOARD_USAGE: &str = "\
Usage: dotwork board [<dir>] [--out <board.png>] [--width <px>] [--cols <n>] [--theme dark|light] [--json]

Renders every Paperclip screen/component in `<dir>` (defaulting to `pc/screens` if present,
otherwise all HTML `.pc` components) side-by-side onto ONE Infinite Studio Board PNG with live
Chrome layout audit badges.";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BoardArtboardAudit {
    path: String,
    component: String,
    width: u32,
    height: u32,
    horizontal_overflow: bool,
    overflow_px: i32,
    small_touch_targets: usize,
    passed: bool,
}

pub fn run_board_cli(args: &[String]) -> u8 {
    let mut target_dir: Option<String> = None;
    let mut out_png: Option<String> = None;
    let mut default_width: u32 = 960;
    let mut cols_override: Option<usize> = None;
    let mut theme_variant: Option<String> = None;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{BOARD_USAGE}");
                return exit::DONE;
            }
            "--out" | "-o" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork board: --out requires a PNG path.");
                    return exit::USAGE;
                }
                out_png = Some(args[i].clone());
            }
            "--width" | "-w" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse::<u32>().ok()) {
                    default_width = v.clamp(320, 1600);
                }
            }
            "--cols" => {
                i += 1;
                if let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) {
                    cols_override = Some(v.clamp(1, 4));
                }
            }
            "--theme" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork board: --theme requires dark or light.");
                    return exit::USAGE;
                }
                theme_variant = Some(args[i].clone());
            }
            "--json" => as_json = true,
            flag if flag.starts_with('-') => {
                eprintln!("dotwork board: unknown flag `{flag}`.\n{BOARD_USAGE}");
                return exit::USAGE;
            }
            pos => target_dir = Some(pos.to_string()),
        }
        i += 1;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match execute_board_local(
        &cwd,
        target_dir.as_deref(),
        out_png.as_deref(),
        default_width,
        cols_override,
        theme_variant.as_deref(),
    ) {
        Ok(val) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                );
            } else {
                let count = val.get("screenCount").and_then(Value::as_u64).unwrap_or(0);
                let passed = val.get("passedCount").and_then(Value::as_u64).unwrap_or(0);
                let out = val.get("boardPngPath").and_then(Value::as_str).unwrap_or("");
                println!("OK Rendered Studio Board ({passed}/{count} screens layout-clean) -> {out}");
            }
            if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                exit::DONE
            } else {
                exit::COMMAND_ERROR
            }
        }
        Err(msg) => {
            if as_json {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("dotwork board: {msg}");
            }
            exit::COMMAND_ERROR
        }
    }
}

pub(crate) fn execute_board_local(
    cwd: &Path,
    target_dir: Option<&str>,
    out_png: Option<&str>,
    default_width: u32,
    cols_override: Option<usize>,
    theme_variant: Option<&str>,
) -> Result<Value, String> {
    let chrome = crate::visual_matrix::discover_chrome_binary()
        .ok_or_else(|| "Chrome/Chromium not found for `dotwork board`.".to_string())?;
    let root = resolve_project_root_or(cwd, cwd);
    let (pc_files, _) = collect_workspace_pc_and_schemas(&root);

    let prefix = if let Some(dir) = target_dir {
        let p = PathBuf::from(dir);
        let full = if p.is_absolute() { p } else { cwd.join(p) };
        full.strip_prefix(&root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| dir.replace('\\', "/"))
    } else if pc_files.keys().any(|k| k.starts_with("pc/screens/")) {
        "pc/screens/".to_string()
    } else {
        String::new()
    };

    let mut loader = MemoryFileLoader::default();
    for (k, v) in &pc_files {
        loader = loader.with_file(k.clone(), v.clone());
    }

    struct ArtboardEntry {
        path: String,
        component: String,
        width: u32,
        height: u32,
        srcdoc: String,
    }

    let mut entries: Vec<ArtboardEntry> = Vec::new();
    for (rel, src) in &pc_files {
        if !prefix.is_empty() && !rel.starts_with(&prefix) {
            continue;
        }
        let Ok(doc) = parse_document(src, rel) else {
            continue;
        };
        if doc.classify_kind() == PcFileKind::TokenFile || doc.components.is_empty() {
            continue;
        }
        if doc.effective_target() != "html" {
            continue;
        }
        let Ok(graph) = PcGraph::load(rel, &loader) else {
            continue;
        };
        let Ok(output) = lower_html_css(&graph) else {
            continue;
        };
        let frames = collect_document_frames(&doc);
        let first_comp = doc
            .components
            .iter()
            .find(|c| c.is_public)
            .or_else(|| doc.components.first());
        let Some(comp) = first_comp else {
            continue;
        };
        let (fw, fh) = frames
            .first()
            .map(|f| ((f.width.round() as u32).clamp(320, 1440), (f.height.round() as u32).clamp(240, 1200)))
            .unwrap_or((default_width, 640));

        let mut preview_html = emit_html_preview(&output, &comp.name);
        if let Some(theme) = theme_variant {
            preview_html = preview_html.replace(
                "<html",
                &format!("<html data-pc-variant=\"{}\"", escape_html(theme)),
            );
        }
        // Keep page clean without extra outer body padding on full-screen artboards.
        preview_html = preview_html.replace(
            "</head>",
            "<style>html,body{margin:0;padding:0;min-height:100%;}*{box-sizing:border-box;}</style></head>",
        );

        entries.push(ArtboardEntry {
            path: rel.clone(),
            component: comp.name.clone(),
            width: fw,
            height: fh,
            srcdoc: preview_html,
        });
    }

    if entries.is_empty() {
        return Err(format!(
            "No `target html` Paperclip screens/components found under `{}`.",
            if prefix.is_empty() { "." } else { &prefix }
        ));
    }

    let cols = cols_override.unwrap_or_else(|| if entries.len() <= 2 { entries.len() } else { 2 });
    let max_artboard_w = entries.iter().map(|e| e.width).max().unwrap_or(default_width);
    let max_artboard_h = entries.iter().map(|e| e.height).max().unwrap_or(640);
    let rows = (entries.len() + cols - 1) / cols;
    let canvas_w = (cols as u32) * (max_artboard_w + 36) + 72;
    let canvas_h = (rows as u32) * (max_artboard_h + 76) + 120;

    let mut tiles_html = String::new();
    for entry in &entries {
        tiles_html.push_str(&format!(
            r#"
            <section class="artboard" data-path="{path}" data-component="{comp}" data-width="{w}" data-height="{h}">
              <div class="artboard-bar">
                <div class="artboard-title"><strong>{comp}</strong> <span>{path} · {w}×{h}</span></div>
                <span class="badge ok" data-badge>OK</span>
              </div>
              <iframe width="{w}" height="{h}" srcdoc="{srcdoc}"></iframe>
            </section>
            "#,
            path = escape_html(&entry.path),
            comp = escape_html(&entry.component),
            w = entry.width,
            h = entry.height,
            srcdoc = escape_html(&entry.srcdoc),
        ));
    }

    let board_html = format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><style>
* {{ box-sizing: border-box; }}
body {{
  margin: 0;
  padding: 28px 36px 40px;
  background-color: #070a10;
  background-image: radial-gradient(rgba(148,163,184,0.16) 1px, transparent 1px);
  background-size: 20px 20px;
  color: #f8fafc;
  font-family: -apple-system, BlinkMacSystemFont, "Inter", sans-serif;
}}
header {{
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 22px;
  padding-bottom: 12px;
  border-bottom: 1px solid #1e2638;
}}
header h1 {{ margin: 0; font-size: 16px; font-weight: 700; letter-spacing: -0.01em; }}
header .meta {{ font-size: 12px; color: #94a3b8; font-family: ui-monospace, SFMono-Regular, monospace; }}
.board-grid {{
  display: grid;
  grid-template-columns: repeat({cols}, max-content);
  gap: 28px 36px;
  align-items: start;
}}
.artboard {{
  background: #0d121d;
  border: 1px solid #222c42;
  border-radius: 14px;
  overflow: hidden;
  box-shadow: 0 18px 42px rgba(0, 0, 0, 0.45);
}}
.artboard-bar {{
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 10px 14px;
  background: #111827;
  border-bottom: 1px solid #222c42;
  font-size: 12px;
}}
.artboard-title strong {{ color: #f8fafc; margin-right: 8px; }}
.artboard-title span {{ color: #94a3b8; font-family: ui-monospace, SFMono-Regular, monospace; font-size: 11px; }}
.badge {{ padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 700; font-family: ui-monospace, SFMono-Regular, monospace; }}
.badge.ok {{ background: rgba(16,185,129,0.18); color: #34d399; }}
.badge.fail {{ background: rgba(244,63,94,0.22); color: #fb7185; }}
iframe {{ display: block; border: 0; background: #0a0d14; }}
</style></head><body>
<header>
  <h1>Dotwork Infinite Studio Board</h1>
  <span class="meta">{count} screen(s) · live Paperclip composition</span>
</header>
<main class="board-grid">{tiles_html}</main>
<script>
(function() {{
  function runAudit() {{
    var boards = document.querySelectorAll('.artboard');
    var out = [];
    for (var i = 0; i < boards.length; i++) {{
      var b = boards[i];
      var ifr = b.querySelector('iframe');
      var badge = b.querySelector('[data-badge]');
      var w = parseInt(b.getAttribute('data-width') || '960', 10);
      var h = parseInt(b.getAttribute('data-height') || '640', 10);
      var item = {{
        path: b.getAttribute('data-path') || '',
        component: b.getAttribute('data-component') || '',
        width: w,
        height: h,
        horizontalOverflow: false,
        overflowPx: 0,
        verticalClipped: false,
        smallTouchTargets: 0,
        passed: true
      }};
      try {{
        var doc = ifr && ifr.contentDocument;
        if (doc && doc.body) {{
          var sw = doc.documentElement.scrollWidth;
          if (sw > w + 2) {{
            item.horizontalOverflow = true;
            item.overflowPx = sw - w;
          }}
          var first = doc.body.firstElementChild;
          if (first) {{
            var fcs = doc.defaultView.getComputedStyle(first);
            if ((fcs.overflowY === 'hidden' || fcs.overflowY === 'clip') && first.scrollHeight > first.clientHeight + 4 && first.clientHeight > 0) {{
              item.verticalClipped = true;
            }}
          }}
          var sh = Math.ceil(Math.max(doc.body.scrollHeight, 320));
          ifr.style.height = Math.min(sh, Math.max(h, 820)) + 'px';
          item.height = Math.min(sh, Math.max(h, 820));
          var minHit = w >= 960 ? 24 : 43;
          var btns = doc.querySelectorAll('button,a,[role="button"]');
          for (var j = 0; j < btns.length; j++) {{
            var r = btns[j].getBoundingClientRect();
            if (r.width > 0 && r.height > 0 && (r.width < minHit || r.height < minHit)) {{
              item.smallTouchTargets++;
            }}
          }}
          item.passed = !item.horizontalOverflow && !item.verticalClipped && item.smallTouchTargets === 0;
        }}
      }} catch (e) {{}}
      if (badge) {{
        if (item.passed) {{
          badge.textContent = 'OK';
          badge.className = 'badge ok';
        }} else {{
          var parts = [];
          if (item.horizontalOverflow) parts.push('OVERFLOW +' + item.overflowPx + 'px');
          if (item.verticalClipped) parts.push('V-CLIP');
          if (item.smallTouchTargets > 0) parts.push((w >= 960 ? '<24px HIT (' : '<44px HIT (') + item.smallTouchTargets + ')');
          badge.textContent = parts.join(' · ');
          badge.className = 'badge fail';
        }}
      }}
      out.push(item);
    }}
    var script = document.createElement('script');
    script.id = 'dw-board-report';
    script.type = 'application/json';
    script.textContent = JSON.stringify(out);
    document.body.appendChild(script);
  }}
  window.addEventListener('load', function() {{ setTimeout(runAudit, 120); }});
}})();
</script>
</body></html>"#,
        cols = cols,
        count = entries.len(),
        tiles_html = tiles_html,
    );

    let target_png = out_png
        .map(|p| {
            let pb = PathBuf::from(p);
            if pb.is_absolute() { pb } else { cwd.join(pb) }
        })
        .unwrap_or_else(|| root.join(".dotwork/visual/studio-board.png"));
    if let Some(parent) = target_png.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }

    let tmp = tempfile::Builder::new()
        .prefix("dw-board-")
        .suffix(".html")
        .tempfile()
        .map_err(|e| format!("create temp board html: {e}"))?;
    fs::write(tmp.path(), &board_html).map_err(|e| format!("write temp board html: {e}"))?;
    let file_url = format!("file://{}", tmp.path().display());

    // 1. Dump DOM to read exact audited layout report + actual content heights.
    let dump = Command::new(&chrome)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--virtual-time-budget=1200",
            &format!("--window-size={canvas_w},{canvas_h}"),
            "--dump-dom",
            &file_url,
        ])
        .output()
        .map_err(|e| format!("launch Chrome dump-dom: {e}"))?;
    if !dump.status.success() {
        return Err(format!(
            "Chrome dump-dom failed (exit {:?}): {}",
            dump.status.code(),
            String::from_utf8_lossy(&dump.stderr)
        ));
    }
    let dumped_html = String::from_utf8_lossy(&dump.stdout);
    let audits: Vec<BoardArtboardAudit> = extract_board_report(&dumped_html).ok_or_else(|| {
        "Chrome dump-dom succeeded but did not emit a #dw-board-report audit payload.".to_string()
    })?;

    // Compute exact screenshot height from audited board heights.
    let measured_max_h = audits.iter().map(|a| a.height).max().unwrap_or(max_artboard_h);
    let final_h = ((rows as u32) * (measured_max_h + 76) + 120).clamp(480, 3200);

    // 2. Capture crisp high-DPI Studio Board PNG.
    let shot = Command::new(&chrome)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--hide-scrollbars",
            "--virtual-time-budget=1200",
            &format!("--window-size={canvas_w},{final_h}"),
            &format!("--screenshot={}", target_png.display()),
            &file_url,
        ])
        .output()
        .map_err(|e| format!("launch Chrome screenshot: {e}"))?;
    if !shot.status.success() {
        return Err(format!(
            "Chrome screenshot failed: {}",
            String::from_utf8_lossy(&shot.stderr)
        ));
    }

    let passed_count = audits.iter().filter(|a| a.passed).count();
    let failed_count = audits.len().saturating_sub(passed_count);

    Ok(json!({
        "ok": failed_count == 0,
        "screenCount": entries.len(),
        "passedCount": passed_count,
        "failedCount": failed_count,
        "boardWidth": canvas_w,
        "boardHeight": final_h,
        "boardPngPath": target_png.display().to_string(),
        "screens": audits,
    }))
}

fn extract_board_report(dom: &str) -> Option<Vec<BoardArtboardAudit>> {
    let marker = "id=\"dw-board-report\"";
    let idx = dom.find(marker)?;
    let after = &dom[idx..];
    let start = after.find('>')? + 1;
    let end = after[start..].find("</script>")?;
    let raw = &after[start..start + end];
    serde_json::from_str(raw).ok()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
