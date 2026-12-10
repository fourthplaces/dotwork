//! `dotwork explore` — 0->1 Multi-Direction Taste Explorer & Theme Locker.
//!
//! Renders 3-6 curated WCAG-AA design directions side-by-side onto a single headless-Chrome
//! contact sheet PNG in ~0.7s (`dotwork explore --visual`), and locks the chosen aesthetic into
//! the workspace's single canonical `tokens.pc` + `.dotwork/AGENT.md` (`dotwork explore --apply <preset>`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use dotwork_paperclip::detect_workspace_token_file;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent_cmd::{collect_workspace_pc_and_schemas, resolve_project_root_or, sync_agent_files};
use crate::exit;

const EXPLORE_USAGE: &str = "\
Usage: dotwork explore [--presets obsidian,editorial,swiss] [--visual] [--out <sheet.png>] [--json]
       dotwork explore --apply <preset> [--tokens <pc/tokens.pc>] [--json]
       dotwork explore --list [--json]

Curated 0->1 design directions:
  obsidian   Linear-inspired crisp dark slate + electric indigo, 10px radii
  editorial  Warm ivory paper + charcoal ink + terracotta accent, 4px radii
  swiss      Stark white/black high-contrast grid + vermilion accent, 2px radii
  aurora     Deep midnight navy + luminous cyan/emerald accents, 14px radii
  forest     Deep pine charcoal + warm sage & amber accents, 12px radii
  latte      Soft warm alabaster + espresso ink + cobalt accent, 12px radii";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub vibe: &'static str,
    pub base_mode: &'static str, // "dark" | "light"
    pub bg_canvas: &'static str,
    pub surface: &'static str,
    pub surface_alt: &'static str,
    pub ink: &'static str,
    pub ink_muted: &'static str,
    pub border: &'static str,
    pub accent: &'static str,
    pub accent_ink: &'static str,
    pub danger: &'static str,
    pub danger_ink: &'static str,
    pub warning: &'static str,
    pub success: &'static str,
    pub scrim: &'static str,
    // Opposite mode palette
    pub alt_surface: &'static str,
    pub alt_surface_alt: &'static str,
    pub alt_ink: &'static str,
    pub alt_ink_muted: &'static str,
    pub alt_border: &'static str,
    pub alt_accent: &'static str,
    pub alt_accent_ink: &'static str,
    pub alt_danger: &'static str,
    pub alt_warning: &'static str,
    pub alt_success: &'static str,
    // Geometry & type rhythm
    pub radius_sm: &'static str,
    pub radius_md: &'static str,
    pub radius_pill: &'static str,
    pub font_sm: &'static str,
    pub font_md: &'static str,
    pub font_lg: &'static str,
}

const PRESETS: &[ThemePreset] = &[
    ThemePreset {
        id: "obsidian",
        label: "Obsidian",
        vibe: "Linear-style dark slate, electric indigo accent, crisp 10px corners",
        base_mode: "dark",
        bg_canvas: "#0a0d14",
        surface: "#121621",
        surface_alt: "#1b2131",
        ink: "#f8fafc",
        ink_muted: "#94a3b8",
        border: "#2a3347",
        accent: "#818cf8",
        accent_ink: "#090d16",
        danger: "#f87171",
        danger_ink: "#090d16",
        warning: "#fbbf24",
        success: "#34d399",
        scrim: "rgba(2, 6, 23, 0.74)",
        alt_surface: "#ffffff",
        alt_surface_alt: "#f1f5f9",
        alt_ink: "#0f172a",
        alt_ink_muted: "#475569",
        alt_border: "#cbd5e1",
        alt_accent: "#4f46e5",
        alt_accent_ink: "#ffffff",
        alt_danger: "#b91c1c",
        alt_warning: "#b45309",
        alt_success: "#047857",
        radius_sm: "6px",
        radius_md: "10px",
        radius_pill: "999px",
        font_sm: "13px",
        font_md: "15px",
        font_lg: "18px",
    },
    ThemePreset {
        id: "editorial",
        label: "Editorial",
        vibe: "Warm ivory paper, deep charcoal ink, terracotta accent, sharp 4px craft",
        base_mode: "light",
        bg_canvas: "#f5f1e8",
        surface: "#fdfbf7",
        surface_alt: "#efe9dc",
        ink: "#1c1917",
        ink_muted: "#57534e",
        border: "#d6cec0",
        accent: "#c2410c",
        accent_ink: "#fffaf5",
        danger: "#b91c1c",
        danger_ink: "#fffaf5",
        warning: "#a16207",
        success: "#15803d",
        scrim: "rgba(28, 25, 23, 0.45)",
        alt_surface: "#1c1917",
        alt_surface_alt: "#292524",
        alt_ink: "#fafaf9",
        alt_ink_muted: "#a8a29e",
        alt_border: "#44403c",
        alt_accent: "#fb923c",
        alt_accent_ink: "#1c1917",
        alt_danger: "#f87171",
        alt_warning: "#fbbf24",
        alt_success: "#4ade80",
        radius_sm: "2px",
        radius_md: "4px",
        radius_pill: "999px",
        font_sm: "13px",
        font_md: "15px",
        font_lg: "20px",
    },
    ThemePreset {
        id: "swiss",
        label: "Swiss",
        vibe: "Stark white/black international typographic grid, vermilion accent, 2px edges",
        base_mode: "light",
        bg_canvas: "#f4f4f5",
        surface: "#ffffff",
        surface_alt: "#ececef",
        ink: "#09090b",
        ink_muted: "#3f3f46",
        border: "#18181b",
        accent: "#dc2626",
        accent_ink: "#ffffff",
        danger: "#991b1b",
        danger_ink: "#ffffff",
        warning: "#b45309",
        success: "#047857",
        scrim: "rgba(9, 9, 11, 0.55)",
        alt_surface: "#09090b",
        alt_surface_alt: "#18181b",
        alt_ink: "#fafafa",
        alt_ink_muted: "#a1a1aa",
        alt_border: "#52525b",
        alt_accent: "#f87171",
        alt_accent_ink: "#09090b",
        alt_danger: "#ef4444",
        alt_warning: "#fbbf24",
        alt_success: "#34d399",
        radius_sm: "0px",
        radius_md: "2px",
        radius_pill: "999px",
        font_sm: "13px",
        font_md: "15px",
        font_lg: "19px",
    },
    ThemePreset {
        id: "aurora",
        label: "Aurora",
        vibe: "Deep midnight navy, luminous sky-cyan accent, generous 14px softness",
        base_mode: "dark",
        bg_canvas: "#050b16",
        surface: "#0c1526",
        surface_alt: "#15233b",
        ink: "#f0f9ff",
        ink_muted: "#93c5fd",
        border: "#1e3a5f",
        accent: "#38bdf8",
        accent_ink: "#05101c",
        danger: "#fb7185",
        danger_ink: "#05101c",
        warning: "#fbbf24",
        success: "#2dd4bf",
        scrim: "rgba(5, 11, 22, 0.74)",
        alt_surface: "#f8fafc",
        alt_surface_alt: "#e0f2fe",
        alt_ink: "#0c1526",
        alt_ink_muted: "#334155",
        alt_border: "#bae6fd",
        alt_accent: "#0284c7",
        alt_accent_ink: "#ffffff",
        alt_danger: "#be123c",
        alt_warning: "#b45309",
        alt_success: "#0f766e",
        radius_sm: "8px",
        radius_md: "14px",
        radius_pill: "999px",
        font_sm: "13px",
        font_md: "15px",
        font_lg: "18px",
    },
    ThemePreset {
        id: "forest",
        label: "Forest",
        vibe: "Deep pine charcoal, warm sage accent, organic 12px corners",
        base_mode: "dark",
        bg_canvas: "#09110e",
        surface: "#111c17",
        surface_alt: "#1a2a23",
        ink: "#ecfdf5",
        ink_muted: "#a7c4b5",
        border: "#284035",
        accent: "#34d399",
        accent_ink: "#061510",
        danger: "#f87171",
        danger_ink: "#061510",
        warning: "#fbbf24",
        success: "#6ee7b7",
        scrim: "rgba(6, 21, 16, 0.74)",
        alt_surface: "#f7faf8",
        alt_surface_alt: "#e6f2ec",
        alt_ink: "#0f1f18",
        alt_ink_muted: "#3f5b4e",
        alt_border: "#b8d4c6",
        alt_accent: "#047857",
        alt_accent_ink: "#ffffff",
        alt_danger: "#b91c1c",
        alt_warning: "#b45309",
        alt_success: "#047857",
        radius_sm: "8px",
        radius_md: "12px",
        radius_pill: "999px",
        font_sm: "13px",
        font_md: "15px",
        font_lg: "18px",
    },
    ThemePreset {
        id: "latte",
        label: "Latte",
        vibe: "Warm alabaster light surface, espresso ink, crisp cobalt accent, 12px radii",
        base_mode: "light",
        bg_canvas: "#f7f5f2",
        surface: "#ffffff",
        surface_alt: "#f0ece6",
        ink: "#1e1b18",
        ink_muted: "#625b52",
        border: "#ddd6cc",
        accent: "#2563eb",
        accent_ink: "#ffffff",
        danger: "#dc2626",
        danger_ink: "#ffffff",
        warning: "#b45309",
        success: "#15803d",
        scrim: "rgba(30, 27, 24, 0.42)",
        alt_surface: "#1b1917",
        alt_surface_alt: "#282421",
        alt_ink: "#f7f5f2",
        alt_ink_muted: "#b5aca0",
        alt_border: "#423c35",
        alt_accent: "#60a5fa",
        alt_accent_ink: "#0f172a",
        alt_danger: "#f87171",
        alt_warning: "#fbbf24",
        alt_success: "#4ade80",
        radius_sm: "8px",
        radius_md: "12px",
        radius_pill: "999px",
        font_sm: "13px",
        font_md: "15px",
        font_lg: "18px",
    },
];

pub fn find_preset(id: &str) -> Option<&'static ThemePreset> {
    let needle = id.trim().to_ascii_lowercase();
    PRESETS.iter().find(|p| p.id == needle)
}

pub fn render_preset_tokens_pc(p: &ThemePreset) -> String {
    let opp = if p.base_mode == "dark" { "light" } else { "dark" };
    let alt_scrim = if p.base_mode == "dark" {
        "rgba(15, 23, 42, 0.45)"
    } else {
        "rgba(2, 6, 23, 0.72)"
    };
    let accent_ink_base = if p.accent_ink.eq_ignore_ascii_case(p.surface) {
        "surface".to_string()
    } else if p.accent_ink.eq_ignore_ascii_case(p.ink) {
        "ink".to_string()
    } else {
        p.accent_ink.to_string()
    };
    let danger_ink_base = if p.danger_ink.eq_ignore_ascii_case(p.accent_ink) {
        "accentInk".to_string()
    } else {
        p.danger_ink.to_string()
    };
    let alt_danger_ink = p.alt_accent_ink;
    format!(
        r#"// Canonical WCAG-AA design system tokens — `{label}` preset ({vibe}).
// Generated by `dotwork explore --apply {id}` ({mode} base + `{opp}` theme variant).

public token surface = {surface}
public token surfaceAlt = {surface_alt}
public token ink = {ink}
public token inkMuted = {ink_muted}
public token border = {border}
public token accent = {accent}
public token accentInk = {accent_ink_base}
public token danger = {danger}
public token dangerInk = {danger_ink_base}
public token warning = {warning}
public token success = {success}
public token scrim = {scrim}
public token spaceXs = 4px
public token spaceSm = 8px
public token spaceMd = 16px
public token spaceLg = 24px
public token radiusSm = {radius_sm}
public token radiusMd = {radius_md}
public token radiusPill = {radius_pill}
public token fontSm = {font_sm}
public token fontMd = {font_md}
public token fontLg = {font_lg}
public token fontXl = 24px
public token fontDisplay = 32px
public token focusWidth = 2px
public token opacityHover = 0.92
public token opacityDisabled = 0.5

public variant {opp}
token variant {opp} {{
  surface: {alt_surface}
  surfaceAlt: {alt_surface_alt}
  ink: {alt_ink}
  inkMuted: {alt_ink_muted}
  border: {alt_border}
  accent: {alt_accent}
  accentInk: {alt_accent_ink}
  danger: {alt_danger}
  dangerInk: {alt_danger_ink}
  warning: {alt_warning}
  success: {alt_success}
  scrim: {alt_scrim}
}}
"#,
        id = p.id,
        label = p.label,
        vibe = p.vibe,
        mode = p.base_mode,
        opp = opp,
        surface = p.surface,
        surface_alt = p.surface_alt,
        ink = p.ink,
        ink_muted = p.ink_muted,
        border = p.border,
        accent = p.accent,
        accent_ink_base = accent_ink_base,
        danger = p.danger,
        danger_ink_base = danger_ink_base,
        warning = p.warning,
        success = p.success,
        scrim = p.scrim,
        radius_sm = p.radius_sm,
        radius_md = p.radius_md,
        radius_pill = p.radius_pill,
        font_sm = p.font_sm,
        font_md = p.font_md,
        font_lg = p.font_lg,
        alt_surface = p.alt_surface,
        alt_surface_alt = p.alt_surface_alt,
        alt_ink = p.alt_ink,
        alt_ink_muted = p.alt_ink_muted,
        alt_border = p.alt_border,
        alt_accent = p.alt_accent,
        alt_accent_ink = p.alt_accent_ink,
        alt_danger = p.alt_danger,
        alt_danger_ink = alt_danger_ink,
        alt_warning = p.alt_warning,
        alt_success = p.alt_success,
        alt_scrim = alt_scrim,
    )
}

pub fn run_explore_cli(args: &[String]) -> u8 {
    let mut preset_ids: Vec<String> = Vec::new();
    let mut apply_id: Option<String> = None;
    let mut tokens_path: Option<String> = None;
    let mut out_png: Option<String> = None;
    let mut visual = false;
    let mut list_only = false;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{EXPLORE_USAGE}");
                return exit::DONE;
            }
            "--list" => list_only = true,
            "--visual" => visual = true,
            "--json" => as_json = true,
            "--presets" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork explore: --presets requires comma-separated preset ids.");
                    return exit::USAGE;
                }
                preset_ids.extend(
                    args[i]
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                );
            }
            "--apply" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork explore: --apply requires a preset id.");
                    return exit::USAGE;
                }
                apply_id = Some(args[i].clone());
            }
            "--tokens" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork explore: --tokens requires a path.");
                    return exit::USAGE;
                }
                tokens_path = Some(args[i].clone());
            }
            "--out" | "-o" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork explore: --out requires a PNG file path.");
                    return exit::USAGE;
                }
                out_png = Some(args[i].clone());
                visual = true;
            }
            flag if flag.starts_with('-') => {
                eprintln!("dotwork explore: unknown flag `{flag}`.\n{EXPLORE_USAGE}");
                return exit::USAGE;
            }
            pos => preset_ids.push(pos.to_string()),
        }
        i += 1;
    }

    if list_only {
        if as_json {
            println!("{}", serde_json::to_string_pretty(&PRESETS).unwrap_or_else(|_| "[]".into()));
        } else {
            for p in PRESETS {
                println!("{:<10} ({:<5})  {}", p.id, p.base_mode, p.vibe);
            }
        }
        return exit::DONE;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    if let Some(ref pid) = apply_id {
        match apply_preset_local(&cwd, pid, tokens_path.as_deref()) {
            Ok(val) => {
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into()));
                } else {
                    let tp = val.get("tokenFile").and_then(Value::as_str).unwrap_or("pc/tokens.pc");
                    println!("OK Applied `{pid}` preset -> `{tp}` and synced `.dotwork/AGENT.md`");
                }
                return exit::DONE;
            }
            Err(msg) => {
                if as_json {
                    println!("{}", json!({ "ok": false, "error": msg }));
                } else {
                    eprintln!("dotwork explore: {msg}");
                }
                return exit::COMMAND_ERROR;
            }
        }
    }

    let selected: Vec<&ThemePreset> = if preset_ids.is_empty() {
        vec![&PRESETS[0], &PRESETS[1], &PRESETS[2]]
    } else {
        let mut out = Vec::new();
        for id in &preset_ids {
            match find_preset(id) {
                Some(p) => out.push(p),
                None => {
                    eprintln!("dotwork explore: unknown preset `{id}`. Available: obsidian, editorial, swiss, aurora, forest, latte.");
                    return exit::USAGE;
                }
            }
        }
        out
    };

    let mut sheet_path: Option<String> = None;
    if visual {
        let target_png = out_png
            .map(PathBuf::from)
            .unwrap_or_else(|| cwd.join(".dotwork/visual/explore-directions.png"));
        match render_explore_sheet_png(&selected, &target_png) {
            Ok(()) => {
                sheet_path = Some(target_png.to_string_lossy().into_owned());
            }
            Err(msg) => {
                if as_json {
                    println!("{}", json!({ "ok": false, "error": msg }));
                } else {
                    eprintln!("dotwork explore: {msg}");
                }
                return exit::COMMAND_ERROR;
            }
        }
    }

    let val = json!({
        "ok": true,
        "presets": selected,
        "sheetPath": sheet_path,
        "nextStep": "Pick a direction and run `dotwork explore --apply <preset>` to lock tokens.pc.",
    });
    if as_json {
        println!("{}", serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into()));
    } else {
        for p in &selected {
            println!("• {:<10} ({:<5}) — {}", p.id, p.base_mode, p.vibe);
        }
        if let Some(ref sp) = sheet_path {
            println!("\nRendered specimen sheet -> {sp}");
        }
        println!("Run `dotwork explore --apply <preset>` to lock your chosen direction.");
    }
    exit::DONE
}

pub(crate) fn apply_preset_local(
    cwd: &Path,
    preset_id: &str,
    explicit_tokens_path: Option<&str>,
) -> Result<Value, String> {
    let preset = find_preset(preset_id).ok_or_else(|| {
        format!(
            "Unknown theme preset `{preset_id}`. Available: obsidian, editorial, swiss, aurora, forest, latte."
        )
    })?;
    let root = resolve_project_root_or(cwd, cwd);
    let (pc_files, _) = collect_workspace_pc_and_schemas(&root);
    let tok_rel = if let Some(explicit) = explicit_tokens_path {
        explicit.to_string()
    } else if let Some((existing_rel, _)) = detect_workspace_token_file(&pc_files) {
        existing_rel.to_string()
    } else {
        "pc/tokens.pc".to_string()
    };

    let full = if Path::new(&tok_rel).is_absolute() {
        PathBuf::from(&tok_rel)
    } else {
        root.join(&tok_rel)
    };
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let tokens_pc = render_preset_tokens_pc(preset);
    fs::write(&full, &tokens_pc).map_err(|e| format!("write {}: {e}", full.display()))?;

    // Refresh `.dotwork/AGENT.md` automatically if `.dotwork` exists or project has dotwork.toml.
    let _ = sync_agent_files(&root, false);

    Ok(json!({
        "ok": true,
        "preset": preset.id,
        "label": preset.label,
        "vibe": preset.vibe,
        "tokenFile": tok_rel,
        "tokensPc": tokens_pc,
    }))
}

fn render_explore_sheet_png(presets: &[&ThemePreset], out_png: &Path) -> Result<(), String> {
    let chrome = crate::visual_matrix::discover_chrome_binary()
        .ok_or_else(|| "Chrome/Chromium not found for `dotwork explore --visual`.".to_string())?;
    if let Some(parent) = out_png.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }

    let cols = presets.len().min(3).max(1);
    let rows = (presets.len() + cols - 1) / cols;
    let width = (cols as u32) * 440 + 64;
    let height = (rows as u32) * 430 + 96;

    let mut cards_html = String::new();
    for p in presets {
        cards_html.push_str(&format!(
            r#"
            <section class="dir-tile" style="background:{bg}; color:{ink}; border:1px solid {bdr}; border-radius:14px;">
              <div class="dir-head" style="border-bottom:1px solid {bdr};">
                <div>
                  <div class="dir-title" style="color:{ink};">{label} <span class="dir-id" style="color:{muted};">--apply {id}</span></div>
                  <div class="dir-vibe" style="color:{muted};">{vibe}</div>
                </div>
                <div class="swatches">
                  <span style="background:{surface};border:1px solid {bdr};"></span>
                  <span style="background:{accent};"></span>
                  <span style="background:{success};"></span>
                  <span style="background:{warning};"></span>
                  <span style="background:{danger};"></span>
                </div>
              </div>
              <div class="specimen" style="background:{surface}; border:1px solid {bdr}; border-radius:{rmd};">
                <div class="spec-top">
                  <span style="font-size:{flg}; font-weight:700; color:{ink};">Q4 Revenue</span>
                  <span class="pill" style="background:{accent}; color:{aink}; border-radius:{rpill}; font-size:{fsm};">+18.4%</span>
                </div>
                <div style="font-size:28px; font-weight:800; letter-spacing:-0.02em; color:{ink}; margin:4px 0;">$142,800</div>
                <div style="font-size:{fsm}; color:{muted}; margin-bottom:14px;">Recurring MRR across 1,284 active teams</div>
                <div class="kpi-row">
                  <div class="kpi" style="background:{salt}; border-radius:{rsm}; border:1px solid {bdr};">
                    <div style="font-size:11px; color:{muted};">Uptime</div>
                    <div style="font-size:{fmd}; font-weight:700; color:{success};">99.98%</div>
                  </div>
                  <div class="kpi" style="background:{salt}; border-radius:{rsm}; border:1px solid {bdr};">
                    <div style="font-size:11px; color:{muted};">Latency</div>
                    <div style="font-size:{fmd}; font-weight:700; color:{warning};">42 ms</div>
                  </div>
                  <div class="kpi" style="background:{salt}; border-radius:{rsm}; border:1px solid {bdr};">
                    <div style="font-size:11px; color:{muted};">Errors</div>
                    <div style="font-size:{fmd}; font-weight:700; color:{danger};">0.02%</div>
                  </div>
                </div>
                <div class="btn-row">
                  <button style="background:{accent}; color:{aink}; border-radius:{rmd}; font-size:{fsm}; border:0;">Deploy</button>
                  <button style="background:{salt}; color:{ink}; border:1px solid {bdr}; border-radius:{rmd}; font-size:{fsm};">Preview</button>
                  <button style="background:{danger}; color:{dink}; border-radius:{rmd}; font-size:{fsm}; border:0;">Rollback</button>
                </div>
              </div>
            </section>
            "#,
            bg = p.bg_canvas,
            surface = p.surface,
            salt = p.surface_alt,
            ink = p.ink,
            muted = p.ink_muted,
            bdr = p.border,
            accent = p.accent,
            aink = p.accent_ink,
            danger = p.danger,
            dink = p.danger_ink,
            warning = p.warning,
            success = p.success,
            rsm = p.radius_sm,
            rmd = p.radius_md,
            rpill = p.radius_pill,
            fsm = p.font_sm,
            fmd = p.font_md,
            flg = p.font_lg,
            id = p.id,
            label = p.label,
            vibe = p.vibe,
        ));
    }

    let html = format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><style>
* {{ box-sizing: border-box; }}
body {{ margin: 0; padding: 24px 32px; background: #07090e; color: #f8fafc; font-family: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif; }}
header {{ display:flex; justify-content:space-between; align-items:baseline; margin-bottom:18px; border-bottom:1px solid #1e2433; padding-bottom:10px; }}
header h1 {{ margin:0; font-size:16px; font-weight:700; }}
header span {{ font-size:12px; color:#94a3b8; font-family:ui-monospace, SFMono-Regular, monospace; }}
.grid {{ display:grid; grid-template-columns:repeat({cols}, 416px); gap:20px; }}
.dir-tile {{ padding:16px; display:flex; flex-direction:column; gap:14px; }}
.dir-head {{ display:flex; justify-content:space-between; align-items:flex-start; gap:8px; padding-bottom:10px; }}
.dir-title {{ font-size:15px; font-weight:700; }}
.dir-id {{ font-size:11px; font-weight:500; font-family:ui-monospace, SFMono-Regular, monospace; margin-left:6px; }}
.dir-vibe {{ font-size:11px; margin-top:3px; line-height:1.35; }}
.swatches {{ display:flex; gap:4px; flex-shrink:0; }}
.swatches span {{ width:14px; height:14px; border-radius:4px; display:inline-block; }}
.specimen {{ padding:18px; display:flex; flex-direction:column; }}
.spec-top {{ display:flex; justify-content:space-between; align-items:center; }}
.pill {{ padding:3px 9px; font-weight:700; }}
.kpi-row {{ display:grid; grid-template-columns:repeat(3, 1fr); gap:8px; margin-bottom:14px; }}
.kpi {{ padding:8px 10px; }}
.btn-row {{ display:flex; gap:8px; }}
.btn-row button {{ flex:1; min-height:38px; font-weight:600; padding:0 12px; }}
</style></head><body>
<header><h1>Dotwork 0→1 Design Direction Explorer</h1><span>dotwork explore --apply &lt;preset&gt;</span></header>
<div class="grid">{cards_html}</div>
</body></html>"#
    );

    let tmp = tempfile::Builder::new()
        .prefix("dw-explore-")
        .suffix(".html")
        .tempfile()
        .map_err(|e| format!("create temp html: {e}"))?;
    fs::write(tmp.path(), &html).map_err(|e| format!("write temp html: {e}"))?;
    let file_url = format!("file://{}", tmp.path().display());

    let out = Command::new(&chrome)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--hide-scrollbars",
            &format!("--window-size={width},{height}"),
            &format!("--screenshot={}", out_png.display()),
            &file_url,
        ])
        .output()
        .map_err(|e| format!("launch Chrome: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Chrome screenshot failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use dotwork_paperclip::{verify_pc_workspace, VerifyRequest};
    use paperclip::LintConfig;

    #[test]
    fn all_six_explore_presets_pass_strict_lint_with_zero_errors() {
        for preset in PRESETS {
            let src = render_preset_tokens_pc(preset);
            let mut files = BTreeMap::new();
            files.insert("pc/tokens.pc".to_string(), src.clone());
            let res = verify_pc_workspace(&VerifyRequest {
                path: "pc/tokens.pc".to_string(),
                source: src,
                files,
                extra_schema_jsons: BTreeMap::new(),
                lint_config: LintConfig::strict(),
                auto_fix: false,
                variants: Vec::new(),
            });
            assert!(
                res.valid && res.error_count == 0,
                "preset `{}` failed strict lint: {:?}",
                preset.id,
                res.diagnostics
            );
        }
    }
}
