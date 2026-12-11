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
use serde_json::{json, Value};

use crate::{build_cmd, exit};

const ENGINE_SPEC_MD: &str = include_str!("../../../../docs/ENGINE_SPEC.md");

const NEW_USAGE: &str = "\
Usage:
  dotwork new app <name> [--target swiftui|compose|html] [--dir <root>] [--no-agent] [--no-hook] [--json]
  dotwork new ios|android|web <name> [--dir <root>] [--no-agent] [--no-hook] [--json]
  dotwork new engine <name> [--dir <project-root>] [--label <Label>] [--json]";

const INIT_USAGE: &str = "\
Usage: dotwork init [<dir>] [--no-agent] [--no-hook] [--json]";

fn run_new_app_cli(default_target: Option<&str>, arguments: &[String]) -> u8 {
    let mut name: Option<String> = None;
    let mut target: Option<String> = default_target.map(str::to_string);
    let mut dir: Option<PathBuf> = None;
    let mut json_output = false;
    let mut setup_agent = true;
    let mut include_hook = true;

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
            "--agent" => setup_agent = true,
            "--no-agent" => setup_agent = false,
            "--no-hook" => include_hook = false,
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

    let agent_sync = if setup_agent {
        match crate::agent_cmd::sync_agent_files(&app_dir, include_hook) {
            Ok(val) => Some(val),
            Err(msg) => {
                eprintln!("dotwork new app: failed to sync agent files: {msg}");
                return exit::COMMAND_ERROR;
            }
        }
    } else {
        None
    };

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
                "agent": agent_sync,
            }))
            .unwrap()
        );
    } else {
        println!(
            "Created `{}` ({}) app in {} (entry: {}).{}",
            scaffold.title,
            scaffold.target_id,
            app_dir.display(),
            entry_abs.display(),
            if setup_agent {
                " Agent context synced to `.dotwork/AGENT.md`."
            } else {
                ""
            }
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
    run_new_engine_cli(&arguments[1..])
}

pub(crate) struct EngineScaffoldOpts {
    pub name: String,
    pub dir: Option<PathBuf>,
    pub label: Option<String>,
    pub surface: Option<String>,
    pub wrapper: bool,
    pub bleed: Option<u32>,
}

pub(crate) fn scaffold_custom_engine(opts: &EngineScaffoldOpts) -> Result<Value, String> {
    let slug = sanitize_slug(&opts.name);
    if slug.is_empty() {
        return Err(format!("invalid engine name `{}`", opts.name));
    }
    let root = opts
        .dir
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let engine_dir = root.join("engines").join(&slug);
    let label = opts.label.clone().unwrap_or_else(|| title_from_slug(&slug));
    let target_id = format!("custom/{slug}");
    let comp_name = label.replace(' ', "");
    let surface = opts
        .surface
        .as_deref()
        .unwrap_or(if opts.wrapper { "webgl2" } else { "2d" });
    if !matches!(
        surface,
        "2d" | "webgl2" | "webgpu" | "dom" | "custom" | "portable-gpu"
    ) {
        return Err(format!(
            "unsupported --surface `{surface}` (expected 2d | webgl2 | webgpu | dom | custom | portable-gpu)"
        ));
    }
    let is_portable = surface == "portable-gpu";
    let bleed = opts.bleed.unwrap_or(if opts.wrapper { 12 } else { 0 });
    let embed_modes: Vec<&str> = if opts.wrapper {
        vec!["wrapper", "layer"]
    } else {
        vec!["layer"]
    };
    let primary_tag = if opts.wrapper { "Surface" } else { "Stage" };

    let mut schema_obj = json!({
        "id": target_id,
        "label": label,
        "description": if opts.wrapper {
            format!("Mixed-media {surface} wrapper renderer ({target_id}) around real interactive HTML children.")
        } else {
            format!("Custom Dotwork rendering engine ({target_id}).")
        },
        "runtime": if is_portable { "portable-gpu" } else { "web-dom" },
        "mountable": true,
        "embedModes": embed_modes,
        "allowUnknownElements": false,
        "elements": [
            {
                "tag": primary_tag,
                "description": if opts.wrapper { "Mixed-media wrapper surface" } else { "Root canvas stage" },
                "allowedArgs": ["tint", "accent", "intensity", "radius"],
                "args": [
                    { "name": "tint", "type": "color", "default": "#101422", "doc": "Surface tint" },
                    { "name": "accent", "type": "color", "default": "#52ffd8", "doc": "Accent pigment" },
                    { "name": "intensity", "type": "number", "default": 0.75, "min": 0.0, "max": 2.0, "step": 0.05, "doc": "Effect intensity" },
                    { "name": "radius", "type": "number", "default": 14, "min": 0, "max": 48, "step": 1, "unit": "px", "doc": "Corner radius" }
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
    });
    if let Some(map) = schema_obj.as_object_mut() {
        if !is_portable {
            map.insert("surface".to_string(), json!(surface));
        }
        if bleed > 0 {
            map.insert("bleed".to_string(), json!(bleed));
        }
        if opts.wrapper {
            map.insert("acceptsChildrenFrom".to_string(), json!(["html"]));
        }
    }
    let schema_json = serde_json::to_string_pretty(&schema_obj).unwrap_or_else(|_| "{}".to_string());

    let engine_ts = match surface {
        "webgl2" => format!(
            r#"import {{ defineShaderEngine }} from '@dotwork/engine-kit';
import schema from './schema.json';

// Pooled 1-context WebGL2 shader engine: auto-binds uSize, uBleed, uDpr, uTime, uPointer,
// uState (hover, press, focus, ripple), uChildRects[0..7], and all schema.json args/tokens.
export const plugin = defineShaderEngine({{
  schema,
  bleed: {bleed},
  fragment: `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;

uniform vec2 uSize;
uniform float uBleed;
uniform float uDpr;
uniform float uTime;
uniform float uIntensity;
uniform float uRadius;
uniform vec2 uPointer;
uniform vec4 uState;
uniform vec3 uTint;
uniform vec3 uAccent;

float sdRoundRect(vec2 p, vec2 b, float r) {{
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}}

void main() {{
  vec2 px = vUv * uSize;
  vec2 inner = max(vec2(4.0), uSize - vec2(uBleed * 2.0));
  vec2 p = px - uSize * 0.5;
  float r = min(uRadius * uDpr, min(inner.x, inner.y) * 0.5);
  float d = sdRoundRect(p, inner * 0.5, r);
  float body = 1.0 - smoothstep(-1.0, 1.0, d);
  float rim = exp(-abs(d) * 0.35) * (0.45 + 0.55 * uState.x) * uIntensity;
  float ptr = exp(-length(px - (vec2(uBleed) + uPointer * inner)) / max(36.0, length(inner) * 0.35));
  vec3 col = mix(uTint, uAccent, 0.16 + 0.35 * ptr * (0.3 + 0.7 * uState.x)) * body + uAccent * rim;
  float alpha = clamp(body * 0.9 + rim * 0.7, 0.0, 1.0);
  outColor = vec4(col * alpha, alpha);
}}`,
}});

export default plugin;
"#
        ),
        "webgpu" => format!(
            r#"import {{ defineWebEngine }} from '@dotwork/engine-kit';
import schema from './schema.json';

export const plugin = defineWebEngine({{
  schema,
  surface: 'webgpu',
  bleed: {bleed},
  render({{ gpu, ui, width, height }}) {{
    if (!gpu || width <= 0 || height <= 0) return;
    // WebGPU device, configured canvas context, and preferred format are ready in `gpu`.
    void ui;
  }},
}});

export default plugin;
"#
        ),
        "dom" | "custom" => format!(
            r#"import {{ defineWebEngine }} from '@dotwork/engine-kit';
import schema from './schema.json';

export const plugin = defineWebEngine({{
  schema,
  surface: '{surface}',
  bleed: {bleed},
  animate: false,
  render({{ underlayEl, ui, scene }}) {{
    if (!underlayEl) return;
    const accent = String(ui.tokens.accent ?? scene.params.accent ?? '#52ffd8');
    const tint = String(ui.tokens.tint ?? scene.params.tint ?? '#101422');
    const glow = ui.interaction.hovered ? 0.38 : 0.18;
    underlayEl.style.borderRadius = '14px';
    underlayEl.style.background = `radial-gradient(circle at ${{Math.round(ui.pointer.nx * 100)}}% ${{Math.round(ui.pointer.ny * 100)}}%, ${{accent}}, ${{tint}} 72%)`;
    underlayEl.style.opacity = String(0.75 + glow * 0.5);
  }},
}});

export default plugin;
"#
        ),
        _ => r#"import { defineWebEngine } from '@dotwork/engine-kit';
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
    const stage = scene.firstTag('Stage') ?? scene.firstTag('Surface');
    const tint = typeof stage?.args.tint === 'string' ? stage.args.tint : '#101422';
    const accent = typeof stage?.args.accent === 'string' ? stage.args.accent : '#52ffd8';
    const intensity = typeof stage?.args.intensity === 'number' ? stage.args.intensity : 0.75;
    state.phase += dt * Math.max(0.2, intensity);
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
"#
        .to_string(),
    };

    let scene_pc = if opts.wrapper {
        format!(
            "target {target_id}\n\npublic component {comp_name}Surface {{\n  prop tint: color = #101422\n  prop accent: color = #52ffd8\n  prop intensity: number = 0.75 {{ range: 0..2, step: 0.05 }}\n  prop radius: number = 14 {{ range: 0..48, step: 1 }}\n  render {primary_tag}(tint: tint, accent: accent, intensity: intensity, radius: radius)\n}}\n"
        )
    } else {
        format!(
            "target {target_id}\n\npublic component {comp_name}Scene {{\n  render {primary_tag} root(tint: \"#101422\", accent: \"#52ffd8\", intensity: 0.75)\n}}\n"
        )
    };

    fs::create_dir_all(&engine_dir)
        .map_err(|e| format!("failed to create {}: {e}", engine_dir.display()))?;

    let mut files = vec![
        (engine_dir.join("schema.json"), schema_json),
        (engine_dir.join("engine.ts"), engine_ts),
        (engine_dir.join("scene.pc"), scene_pc),
        (engine_dir.join("ENGINE_SPEC.md"), ENGINE_SPEC_MD.to_string()),
    ];

    if opts.wrapper {
        let wrapper_pc = format!(
            "target html\n\nimport \"./scene.pc\" as fx\n\n/**\n * Mixed-media wrapper demo for `{target_id}`.\n * @frame(x: 40, y: 40, width: 260, height: 64)\n */\npublic component {comp_name}Button {{\n  prop label: string = \"{label}\"\n  prop intensity: number = 0.85\n\n  render fx.{comp_name}Surface shell(intensity: intensity, radius: 14) {{\n    style {{\n      display: inline-flex\n      borderRadius: 14px\n    }}\n    button trigger(type: \"button\") {{\n      style {{\n        appearance: none\n        background: transparent\n        border: none\n        color: #f8fafc\n        padding: 12px 24px\n        minHeight: 44px\n        fontSize: 15px\n        fontWeight: 600\n        cursor: pointer\n      }}\n      slot children {{\n        text label\n      }}\n    }}\n  }}\n}}\n"
        );
        files.push((engine_dir.join("wrapper.pc"), wrapper_pc));
    }

    for (path, content) in &files {
        fs::write(path, content)
            .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    }

    let paths: Vec<String> = files.iter().map(|(p, _)| p.display().to_string()).collect();
    Ok(json!({
        "ok": true,
        "targetId": target_id,
        "slug": slug,
        "surface": surface,
        "wrapper": opts.wrapper,
        "dir": engine_dir.display().to_string(),
        "files": paths,
    }))
}

pub(crate) fn run_new_engine_cli(arguments: &[String]) -> u8 {
    let mut name: Option<String> = None;
    let mut dir: Option<PathBuf> = None;
    let mut label_override: Option<String> = None;
    let mut surface: Option<String> = None;
    let mut wrapper = false;
    let mut bleed: Option<u32> = None;
    let mut json_output = false;

    let mut i = 0usize;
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
            "--surface" | "-s" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork new engine: --surface requires 2d|webgl2|webgpu|dom|custom|portable-gpu.");
                    return exit::USAGE;
                };
                surface = Some(val.clone());
            }
            "--wrapper" => wrapper = true,
            "--bleed" => {
                i += 1;
                let Some(val) = arguments.get(i).and_then(|s| s.parse::<u32>().ok()) else {
                    eprintln!("dotwork new engine: --bleed requires a non-negative integer (px).");
                    return exit::USAGE;
                };
                bleed = Some(val);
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

    match scaffold_custom_engine(&EngineScaffoldOpts {
        name: raw_name,
        dir,
        label: label_override,
        surface,
        wrapper,
        bleed,
    }) {
        Ok(receipt) => {
            if json_output {
                println!("{}", serde_json::to_string_pretty(&receipt).unwrap());
            } else {
                println!(
                    "Created custom engine `{}` ({}) in {}.",
                    receipt["targetId"].as_str().unwrap_or(""),
                    receipt["surface"].as_str().unwrap_or("2d"),
                    receipt["dir"].as_str().unwrap_or("")
                );
            }
            exit::DONE
        }
        Err(msg) => {
            eprintln!("dotwork new engine: {msg}");
            exit::COMMAND_ERROR
        }
    }
}

pub(crate) fn run_init_cli(arguments: &[String]) -> u8 {
    let mut dir: Option<PathBuf> = None;
    let mut json_output = false;
    let mut setup_agent = true;
    let mut include_hook = true;

    for arg in arguments {
        match arg.as_str() {
            "--json" => json_output = true,
            "--agent" => setup_agent = true,
            "--no-agent" => setup_agent = false,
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
        assert!(
            tmp.path().join("launch-hub/.dotwork/AGENT.md").is_file(),
            "`dotwork new app` should wire agent context by default"
        );
        assert!(tmp.path().join("launch-hub/.mcp.json").is_file());
        assert!(tmp.path().join("launch-hub/.cursor/mcp.json").is_file());
        assert!(tmp.path().join("launch-hub/.cursor/rules/paperclip.mdc").is_file());
    }

    #[test]
    fn init_wires_agent_context_by_default_and_respects_no_agent() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let default_dir = tmp.path().join("default-proj");
        let opt_out_dir = tmp.path().join("opt-out-proj");

        let code_default = run_init_cli(&[default_dir.to_string_lossy().into_owned(), "--json".into()]);
        assert_eq!(code_default, exit::DONE);
        assert!(default_dir.join("dotwork.toml").is_file());
        assert!(default_dir.join(".dotwork/AGENT.md").is_file());
        assert!(default_dir.join(".mcp.json").is_file());
        assert!(default_dir.join(".cursor/mcp.json").is_file());
        let cursor_rule =
            fs::read_to_string(default_dir.join(".cursor/rules/paperclip.mdc")).expect("cursor rule");
        assert!(cursor_rule.contains("**/*.tsx"));
        assert!(cursor_rule.contains("**/*.swift"));
        assert!(cursor_rule.contains("**/*.kt"));
        let claude_settings =
            fs::read_to_string(default_dir.join(".claude/settings.json")).expect("claude settings");
        assert!(claude_settings.contains("PostToolUse"));
        assert!(claude_settings.contains("UserPromptSubmit"));

        let code_opt_out = run_init_cli(&[
            opt_out_dir.to_string_lossy().into_owned(),
            "--no-agent".into(),
            "--json".into(),
        ]);
        assert_eq!(code_opt_out, exit::DONE);
        assert!(opt_out_dir.join("dotwork.toml").is_file());
        assert!(!opt_out_dir.join(".dotwork/AGENT.md").exists());
        assert!(!opt_out_dir.join(".mcp.json").exists());
        assert!(!opt_out_dir.join(".cursor/mcp.json").exists());
    }
}
