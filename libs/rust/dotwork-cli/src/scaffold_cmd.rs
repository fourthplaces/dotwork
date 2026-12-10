//! Developer ergonomics CLI subcommands:
//! - `dotwork new app <name> [--target swiftui|compose|html] [--dir <root>] [--json]`
//! - `dotwork new ios|android|web <name> [--dir <root>] [--json]`
//! - `dotwork new engine <name> [--dir <root>] [--label <Label>] [--json]`
//! - `dotwork init [<dir>] [--json]`
//! - `dotwork dev [--target <name>] [--json] [<dir>]`

use std::fs;
use std::path::{Path, PathBuf};

use dotwork_paperclip::scaffold::{
    find_app_starter, sanitize_slug, scaffold_app_files, title_from_slug,
};
use serde_json::json;

use crate::{build_cmd, exit};

const ENGINE_SPEC_MD: &str = include_str!("../../../../docs/ENGINE_SPEC.md");

const NEW_USAGE: &str = "\
Usage:
  dotwork new app <name> [--target swiftui|compose|html] [--dir <root>] [--json]
  dotwork new ios|android|web <name> [--dir <root>] [--json]
  dotwork new engine <name> [--dir <project-root>] [--label <Label>] [--json]";

const INIT_USAGE: &str = "\
Usage: dotwork init [<dir>] [--agent] [--no-hook] [--json]";

fn run_new_app_cli(default_target: Option<&str>, arguments: &[String]) -> u8 {
    let mut name: Option<String> = None;
    let mut target: Option<String> = default_target.map(str::to_string);
    let mut dir: Option<PathBuf> = None;
    let mut json_output = false;

    let mut i = 0;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--target" | "-t" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork new app: --target requires a target id (swiftui, compose, html).");
                    return exit::USAGE;
                };
                target = Some(val.clone());
            }
            "--dir" | "-d" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork new app: --dir requires a path.");
                    return exit::USAGE;
                };
                dir = Some(PathBuf::from(val));
            }
            "--json" => json_output = true,
            "-h" | "--help" => {
                println!("{NEW_USAGE}");
                return exit::DONE;
            }
            flag if flag.starts_with('-') => {
                eprintln!("dotwork new app: unknown flag `{flag}`.\n{NEW_USAGE}");
                return exit::USAGE;
            }
            pos => {
                if name.is_some() {
                    eprintln!("dotwork new app: unexpected extra argument `{pos}`.");
                    return exit::USAGE;
                }
                name = Some(pos.to_string());
            }
        }
        i += 1;
    }

    let Some(raw_name) = name else {
        eprintln!("dotwork new app: missing <name>.\n{NEW_USAGE}");
        return exit::USAGE;
    };
    let target_query = target.as_deref().unwrap_or("swiftui");
    let scaffold = match scaffold_app_files(target_query, &raw_name) {
        Ok(s) => s,
        Err(msg) => {
            eprintln!("dotwork new app: {msg}\n{NEW_USAGE}");
            return exit::USAGE;
        }
    };

    let root = dir.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let app_dir = root.join(&scaffold.slug);
    if app_dir.exists() {
        let non_empty = fs::read_dir(&app_dir)
            .map(|mut rd| rd.next().is_some())
            .unwrap_or(false);
        if non_empty {
            eprintln!(
                "dotwork new app: target directory {} already exists and is not empty.",
                app_dir.display()
            );
            return exit::COMMAND_ERROR;
        }
    }
    if let Err(e) = fs::create_dir_all(&app_dir) {
        eprintln!("dotwork new app: failed to create {}: {e}", app_dir.display());
        return exit::COMMAND_ERROR;
    }

    let mut written_paths = Vec::with_capacity(scaffold.files.len());
    for file in &scaffold.files {
        let dest = app_dir.join(&file.path);
        if let Some(parent) = dest.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("dotwork new app: failed to create {}: {e}", parent.display());
                return exit::COMMAND_ERROR;
            }
        }
        if let Err(e) = fs::write(&dest, &file.content) {
            eprintln!("dotwork new app: failed to write {}: {e}", dest.display());
            return exit::COMMAND_ERROR;
        }
        written_paths.push(dest.display().to_string());
    }

    let entry_abs = app_dir.join(&scaffold.entry_file);
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": true,
                "starterId": scaffold.starter_id,
                "targetId": scaffold.target_id,
                "slug": scaffold.slug,
                "title": scaffold.title,
                "componentName": scaffold.component_name,
                "dir": app_dir.display().to_string(),
                "entryFile": entry_abs.display().to_string(),
                "files": written_paths,
            }))
            .unwrap()
        );
    } else {
        println!(
            "Created `{}` ({}) app in {} (entry: {}).",
            scaffold.title,
            scaffold.target_id,
            app_dir.display(),
            entry_abs.display()
        );
    }
    exit::DONE
}

pub(crate) fn run_new_cli(arguments: &[String]) -> u8 {
    if arguments.is_empty() || matches!(arguments[0].as_str(), "-h" | "--help") {
        println!("{NEW_USAGE}");
        return exit::DONE;
    }
    if arguments[0] == "app" {
        return run_new_app_cli(None, &arguments[1..]);
    }
    if let Some(spec) = find_app_starter(&arguments[0]) {
        return run_new_app_cli(Some(spec.id), &arguments[1..]);
    }
    if arguments[0] != "engine" {
        eprintln!(
            "dotwork new: unknown generator `{}` (expected `app`, `ios`, `android`, `web`, or `engine`).\n{NEW_USAGE}",
            arguments[0]
        );
        return exit::USAGE;
    }
    let mut name: Option<String> = None;
    let mut dir: Option<PathBuf> = None;
    let mut label_override: Option<String> = None;
    let mut json_output = false;

    let mut i = 1;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--dir" | "-d" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork new engine: --dir requires a path.");
                    return exit::USAGE;
                };
                dir = Some(PathBuf::from(val));
            }
            "--label" | "-l" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork new engine: --label requires a string.");
                    return exit::USAGE;
                };
                label_override = Some(val.clone());
            }
            "--json" => json_output = true,
            "-h" | "--help" => {
                println!("{NEW_USAGE}");
                return exit::DONE;
            }
            flag if flag.starts_with('-') => {
                eprintln!("dotwork new engine: unknown flag `{flag}`.\n{NEW_USAGE}");
                return exit::USAGE;
            }
            pos => {
                if name.is_some() {
                    eprintln!("dotwork new engine: unexpected extra argument `{pos}`.");
                    return exit::USAGE;
                }
                name = Some(pos.to_string());
            }
        }
        i += 1;
    }

    let Some(raw_name) = name else {
        eprintln!("dotwork new engine: missing <name>.\n{NEW_USAGE}");
        return exit::USAGE;
    };
    let slug = sanitize_slug(&raw_name);
    if slug.is_empty() {
        eprintln!("dotwork new engine: invalid name `{raw_name}`.");
        return exit::USAGE;
    }

    let root = dir.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let engine_dir = root.join("engines").join(&slug);
    let label = label_override.unwrap_or_else(|| title_from_slug(&slug));
    let target_id = format!("custom/{slug}");
    let comp_name = label.replace(' ', "");

    let schema_json = serde_json::to_string_pretty(&json!({
        "id": target_id,
        "label": label,
        "description": format!("Custom Dotwork rendering engine ({target_id})."),
        "runtime": "web-dom",
        "mountable": true,
        "embedModes": ["layer"],
        "allowUnknownElements": false,
        "elements": [
            {
                "tag": "Stage",
                "description": "Root canvas stage",
                "allowedArgs": ["tint", "accent", "speed"],
                "args": [
                    { "name": "tint", "type": "color", "default": "#101218", "doc": "Background tint" },
                    { "name": "accent", "type": "color", "default": "#818cf8", "doc": "Accent pigment" },
                    { "name": "speed", "type": "number", "default": 1.0, "min": 0.0, "max": 4.0, "step": 0.05, "doc": "Animation speed" }
                ],
                "strictArgs": false
            }
        ],
        "pipeline": {
            "supportsDoodleInput": true,
            "supportsMotionArrows": true,
            "supportsLayerSlicing": false,
            "supportsPrivateDrafts": true,
            "promptGuide": format!("Map rough canvas doodles and hand-drawn directional arrows onto valid `{target_id}` elements and args from this schema.json, then verify off-screen via `staging.verifyDraft` before publishing."),
            "styles": [
                {
                    "id": format!("{slug}-default"),
                    "label": format!("{label} Studio"),
                    "description": "Balanced signature palette and motion feel",
                    "recommended": true
                },
                {
                    "id": format!("{slug}-vivid"),
                    "label": format!("{label} Vivid"),
                    "description": "High-contrast saturated look with energetic motion"
                }
            ],
            "stages": [
                { "id": "read-doodle", "label": "Inspecting Canvas Doodle" },
                { "id": "synthesize", "label": "Synthesizing Scene", "hostCapability": "ai_json" },
                { "id": "verify", "label": "Verifying Custom Engine Schema Off-Screen", "hostCapability": "draft_staging", "private": true },
                { "id": "publish", "label": "Publishing Live Scene" }
            ]
        }
    }))
    .unwrap_or_else(|_| "{}".to_string());

    let engine_ts = r#"import { defineWebEngine } from '@dotwork/engine-kit';
import schema from './schema.json';

interface EngineState {
  phase: number;
}

export const plugin = defineWebEngine<EngineState>({
  schema,
  init() {
    return { phase: 0 };
  },
  render({ ctx2d, width, height, dt, scene, state }) {
    if (!ctx2d) return;
    const stage = scene.firstTag('Stage');
    const tint = typeof stage?.args.tint === 'string' ? stage.args.tint : '#101218';
    const accent = typeof stage?.args.accent === 'string' ? stage.args.accent : '#818cf8';
    const speed = typeof stage?.args.speed === 'number' ? stage.args.speed : 1.0;
    state.phase += dt * speed;
    ctx2d.fillStyle = tint;
    ctx2d.fillRect(0, 0, width, height);
    const cx = width * (0.5 + Math.cos(state.phase) * 0.18);
    const cy = height * (0.5 + Math.sin(state.phase * 1.3) * 0.18);
    const r = Math.min(width, height) * 0.24;
    const grad = ctx2d.createRadialGradient(cx, cy, r * 0.1, cx, cy, r);
    grad.addColorStop(0, accent);
    grad.addColorStop(1, 'rgba(0,0,0,0)');
    ctx2d.fillStyle = grad;
    ctx2d.beginPath();
    ctx2d.arc(cx, cy, r, 0, Math.PI * 2);
    ctx2d.fill();
  },
  snapshot(state) {
    return { phase: state.phase };
  },
  restore(saved, state) {
    if (saved && typeof saved === 'object' && typeof (saved as { phase?: unknown }).phase === 'number') {
      state.phase = (saved as { phase: number }).phase;
    }
  },
});

export default plugin;
"#;

    let scene_pc = format!(
        "target {target_id}\n\npublic component {comp_name}Scene {{\n  render Stage root(tint: \"#101218\", accent: \"#818cf8\", speed: 1.0)\n}}\n"
    );

    if let Err(e) = fs::create_dir_all(&engine_dir) {
        eprintln!("dotwork new engine: failed to create {}: {e}", engine_dir.display());
        return exit::COMMAND_ERROR;
    }

    let files = [
        (engine_dir.join("schema.json"), schema_json),
        (engine_dir.join("engine.ts"), engine_ts.to_string()),
        (engine_dir.join("scene.pc"), scene_pc),
        (engine_dir.join("ENGINE_SPEC.md"), ENGINE_SPEC_MD.to_string()),
    ];

    for (path, content) in &files {
        if let Err(e) = fs::write(path, content) {
            eprintln!("dotwork new engine: failed to write {}: {e}", path.display());
            return exit::COMMAND_ERROR;
        }
    }

    if json_output {
        let paths: Vec<String> = files.iter().map(|(p, _)| p.display().to_string()).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": true,
                "targetId": target_id,
                "slug": slug,
                "dir": engine_dir.display().to_string(),
                "files": paths,
            }))
            .unwrap()
        );
    } else {
        println!(
            "Created custom engine `{target_id}` in {} (schema.json, engine.ts, scene.pc, ENGINE_SPEC.md).",
            engine_dir.display()
        );
    }
    exit::DONE
}

pub(crate) fn run_init_cli(arguments: &[String]) -> u8 {
    let mut dir: Option<PathBuf> = None;
    let mut json_output = false;
    let mut setup_agent = false;
    let mut include_hook = true;

    for arg in arguments {
        match arg.as_str() {
            "--json" => json_output = true,
            "--agent" => setup_agent = true,
            "--no-hook" => include_hook = false,
            "-h" | "--help" => {
                println!("{INIT_USAGE}");
                return exit::DONE;
            }
            flag if flag.starts_with('-') => {
                eprintln!("dotwork init: unknown flag `{flag}`.\n{INIT_USAGE}");
                return exit::USAGE;
            }
            pos => {
                if dir.is_some() {
                    eprintln!("dotwork init: unexpected extra argument `{pos}`.");
                    return exit::USAGE;
                }
                dir = Some(PathBuf::from(pos));
            }
        }
    }

    let root = dir.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let pc_dir = root.join("pc");
    if let Err(e) = fs::create_dir_all(&pc_dir) {
        eprintln!("dotwork init: failed to create {}: {e}", pc_dir.display());
        return exit::COMMAND_ERROR;
    }

    let toml_path = root.join("dotwork.toml");
    let tokens_path = pc_dir.join("tokens.pc");
    let app_path = pc_dir.join("app.pc");

    let mut created = Vec::new();
    let toml_content = r#"[paperclip]
dirs = ["pc"]
tokens_entry = "pc/tokens.pc"
token_prefix = "dw"

[[paperclip.targets]]
name = "web"
emit = ["react.tsx", "css", "react.d.ts"]
"#;
    let tokens_content = r#"target any

public token bg = #0a0a0d
public token surface = #181c26
public token ink = #f3f2ed
public token accent = #818cf8
public token spaceSm = 8px
public token spaceMd = 16px
public token radiusMd = 10px
"#;
    let app_content = r#"target html

import "./tokens.pc" as theme

public component AppCard {
  prop title: string = "Hello Dotwork"

  render div root {
    style {
      display: flex
      flexDirection: column
      gap: theme.spaceSm
      padding: theme.spaceMd
      background: theme.surface
      color: theme.ink
      borderRadius: theme.radiusMd
    }
    span heading {
      text title
    }
  }
}
"#;

    for (path, content) in [
        (&toml_path, toml_content),
        (&tokens_path, tokens_content),
        (&app_path, app_content),
    ] {
        if !Path::new(path).exists() {
            if let Err(e) = fs::write(path, content) {
                eprintln!("dotwork init: failed to write {}: {e}", path.display());
                return exit::COMMAND_ERROR;
            }
            created.push(path.display().to_string());
        }
    }

    let agent_sync = if setup_agent {
        match crate::agent_cmd::sync_agent_files(&root, include_hook) {
            Ok(val) => Some(val),
            Err(msg) => {
                eprintln!("dotwork init --agent: {msg}");
                return exit::COMMAND_ERROR;
            }
        }
    } else {
        None
    };

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": true,
                "root": root.display().to_string(),
                "created": created,
                "agent": agent_sync,
            }))
            .unwrap()
        );
    } else {
        println!(
            "Initialized Dotwork project in {} ({} file(s) created).{}",
            root.display(),
            created.len(),
            if setup_agent {
                " Agent context synced to `.dotwork/AGENT.md`."
            } else {
                " Run `dotwork dev` to watch & build (or `dotwork init --agent` to wire coding agents)."
            }
        );
    }
    exit::DONE
}

pub(crate) fn run_dev_cli(arguments: &[String]) -> u8 {
    let mut forwarded = vec!["--watch".to_string()];
    forwarded.extend(arguments.iter().cloned());
    build_cmd::run_build_cli(&forwarded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_app_scaffolds_swiftui_compose_and_html_and_refuses_clobber() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir_arg = tmp.path().to_string_lossy().into_owned();

        let code_ios = run_new_cli(&[
            "ios".into(),
            "Skyline Weather".into(),
            "--dir".into(),
            dir_arg.clone(),
            "--json".into(),
        ]);
        assert_eq!(code_ios, exit::DONE);
        let ios_dir = tmp.path().join("skyline-weather");
        assert!(ios_dir.join("dotwork.toml").is_file());
        assert!(ios_dir.join("tokens.pc").is_file());
        let ios_pc = fs::read_to_string(ios_dir.join("app.pc")).expect("read ios app.pc");
        assert!(ios_pc.starts_with("target swiftui"));

        // Non-empty directory must not be silently overwritten.
        let code_clobber = run_new_cli(&[
            "ios".into(),
            "Skyline Weather".into(),
            "--dir".into(),
            dir_arg.clone(),
        ]);
        assert_eq!(code_clobber, exit::COMMAND_ERROR);

        let code_android = run_new_cli(&[
            "android".into(),
            "Pulse Fit".into(),
            "--dir".into(),
            dir_arg.clone(),
        ]);
        assert_eq!(code_android, exit::DONE);
        let android_pc =
            fs::read_to_string(tmp.path().join("pulse-fit/app.pc")).expect("read android app.pc");
        assert!(android_pc.starts_with("target compose"));

        let code_web = run_new_cli(&[
            "app".into(),
            "Launch Hub".into(),
            "--target".into(),
            "html".into(),
            "--dir".into(),
            dir_arg,
        ]);
        assert_eq!(code_web, exit::DONE);
        let web_pc =
            fs::read_to_string(tmp.path().join("launch-hub/app.pc")).expect("read web app.pc");
        assert!(web_pc.starts_with("target html"));
    }
}
