//! Developer ergonomics CLI subcommands:
//! - `dotwork new engine <name> [--dir <root>] [--label <Label>] [--json]`
//! - `dotwork init [<dir>] [--json]`
//! - `dotwork dev [--target <name>] [--json] [<dir>]`

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::{build_cmd, exit};

const ENGINE_SPEC_MD: &str = include_str!("../../../../docs/ENGINE_SPEC.md");

const NEW_USAGE: &str = "\
Usage: dotwork new engine <name> [--dir <project-root>] [--label <Label>] [--json]";

const INIT_USAGE: &str = "\
Usage: dotwork init [<dir>] [--json]";

fn sanitize_slug(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

fn title_from_slug(slug: &str) -> String {
    slug.split('-')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chars = p.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn run_new_cli(arguments: &[String]) -> u8 {
    if arguments.is_empty() || matches!(arguments[0].as_str(), "-h" | "--help") {
        println!("{NEW_USAGE}");
        return exit::DONE;
    }
    if arguments[0] != "engine" {
        eprintln!("dotwork new: unknown generator `{}` (expected `engine`).\n{NEW_USAGE}", arguments[0]);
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

    for arg in arguments {
        match arg.as_str() {
            "--json" => json_output = true,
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

public token {
  bg: #0a0a0d
  surface: #121216
  ink: #f3f2ed
  accent: #818cf8
  spaceMd: 16px
  radiusMd: 10px
}
"#;
    let app_content = r#"target html

import "./tokens.pc" as theme

public component AppCard {
  prop title: string = "Hello Dotwork"

  render div root {
    style {
      display: flex
      flex-direction: column
      gap: 8px
      padding: theme.spaceMd
      background: theme.surface
      color: theme.ink
      border-radius: theme.radiusMd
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

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": true,
                "root": root.display().to_string(),
                "created": created,
            }))
            .unwrap()
        );
    } else {
        println!(
            "Initialized Dotwork project in {} ({} file(s) created). Run `dotwork dev` to watch & build.",
            root.display(),
            created.len()
        );
    }
    exit::DONE
}

pub(crate) fn run_dev_cli(arguments: &[String]) -> u8 {
    let mut forwarded = vec!["--watch".to_string()];
    forwarded.extend(arguments.iter().cloned());
    build_cmd::run_build_cli(&forwarded)
}
