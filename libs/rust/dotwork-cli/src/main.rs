//! `dotwork`: the command line over the Dotwork Rust core.
//!
//! stdout carries only results; everything else goes to stderr.

#![forbid(unsafe_code)]

mod agent_cmd;
mod board_cmd;
mod build_cmd;
mod catalog;
mod config;
mod explore_cmd;
mod export_cmd;
mod heal_cmd;
mod import_cmd;
mod lint_cmd;
mod mcp_cmd;
mod mount_cmd;
mod preview_cmd;
mod rail_adapter;
mod render_cmd;
mod scaffold_cmd;
mod shotgun_cmd;
mod visual_matrix;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dotwork_compiler::export::{
    bundle_from_module_dir, bundle_from_skin_source_with_remix, compile as compile_bundle, kotlin,
    parse_platforms, swift, typescript, write_atomic, BuildOptions, Container, ExportError,
    PackedBundle, Remix, Runners, SlotFill,
};
use dotwork_runtime::schema::skin::{Skin, Validation, SKIN_FILE};
use dotwork_runtime::schema::Platform;
use serde_json::{json, Map, Value};

use crate::config::DotworkConfig;

const USAGE: &str = "\
dotwork: compile, export, render, check, and drive Dotwork skins, Paperclip projects, and studio sessions.

  dotwork build [--package] [--lib] [--a2ui [<catalog.json>]] [--a2ui-allow <A,B>] [--a2ui-hide-prop <p1,p2>] [--out <dir>] [--target <name>] [--check] [--watch] [--json] [<dir-or-file.pc>]
                                         Build all configured [[paperclip.targets]], consumer `--lib` (ESM+d.ts+atomic CSS + SwiftPM + A2UI), or `--a2ui` catalog.json
  dotwork dev [--target <name>] [--json] [<dir>]
                                         Incremental watch mode (`dotwork build --watch`)
  dotwork prepare [<dir>] [--yes|-y] [--status] [--clean] [--json]
                                         Inspect or install encapsulated surface/engine dependencies (`surfaces/*`, `engines/*`)
  dotwork init [<dir>] [--no-agent] [--no-hook] [--json]
                                         Initialize a new Dotwork project (auto-wires `.dotwork/AGENT.md`, IDE rules, `.mcp.json`, `.cursor/mcp.json`, and Claude hooks unless `--no-agent`)
  dotwork agent sync [<dir>] [--no-hook] [--json]
                                         Refresh `.dotwork/AGENT.md` and non-destructive agent pointers/hooks from live workspace tokens & components
  dotwork verify [<file.pc>] [--fix] [--visual] [--out <sheet.png>] [--strict|--relaxed] [--variants a,b] [--json]
                                         Single-call Paperclip verify loop (LLM slip normalizer, project lint, auto-fix, lowering, host call-sites, optional headless visual matrix)
  dotwork test [<file.pc | dir>] [--visual | --no-visual] [--update] [--threshold <pct>] [--strict] [--json]
                                         Zero-config variant-matrix visual regression & browser layout oracle (overflow, clipping, <44px touch targets, PNG snapshot diff)
  dotwork import [<file.html|tsx|css|->] [--out <file.pc>] [--target html|swiftui|compose] [--tokens <tokens.pc>] [--strict] [--visual] [--json]
                                         Deterministically translate constrained HTML/JSX + Tailwind + CSS (or CSS `:root` tokens) into canonical tokenized `.pc`
  dotwork project <file.pc> [--component <Name>] [--out <lens.tw.html>] [--json]
                                         Forward Lens: project an existing `.pc` component to editable `data-pc-id` HTML + Tailwind
  dotwork apply <file.pc> --from <edited.tw.html|-> [--component <Name>] [--strict] [--visual] [--dry-run] [--json]
                                         Backward Projection: diff-patch HTML + Tailwind edits back onto `<file.pc>` preserving `@frame`, mixins, transitions, and mounts
  dotwork explore [--presets obsidian,editorial,swiss] [--visual] [--apply <preset>] [--list] [--json]
                                         0->1 multi-direction taste explorer: render side-by-side design directions & lock `tokens.pc` in one command
  dotwork board [<dir>] [--out <board.png>] [--width <px>] [--cols <n>] [--theme dark|light] [--json]
                                         Render all Paperclip screens side-by-side onto ONE Infinite Studio Board PNG with live layout audit badges
  dotwork heal <file.pc> [--fuzz] [--out <sheet.png>] [--dry-run] [--json]
                                         Zero-LLM deterministic layout & Chaos Monkey self-healer (auto-fixes overflow/clipping/<44px defects on the `.pc` AST)
  dotwork map [<dir>] [--json]           Emit the <20ms deterministic Zoom-0 Live AST Map (tokens, contracts, components, usedBy edges & hashes)
  dotwork shotgun <prompt> [--url <http://...>] [--session <id>] [--target html|swiftui|compose] [--file <app.pc>] [--plan-only] [--json]
                                         Parallel Architect -> Fast-Model fan-out -> strict `.pc` lowering -> live Studio UpsertComponentSource streaming
  dotwork add <primitive...> [--target html|swiftui|compose|all] [--dir <dir>] [--list] [--dry-run] [--overwrite] [--json]
                                         Install strict-lint multi-target starter primitives adapted to your single canonical `tokens.pc`
  dotwork new app <name> [--target swiftui|compose|html] [--dir <root>] [--json]
  dotwork new ios|android|web <name> [--dir <root>] [--json]
                                         Scaffold a native SwiftUI/Compose or Web Paperclip app
  dotwork new engine <name> [--dir <root>] [--label <Label>] [--json]
                                         Scaffold a custom rendering engine (`engines/<name>/{schema.json,engine.ts,scene.pc,ENGINE_SPEC.md}`)
  dotwork compile <in> [--targets web,ios,android] [--set k=v] [--role r=#hex] [--slot k=v]
                       [--scene <id>] [--seed <seed>] [--spices <dir>] [--container auto|json|zip]
                       --out <file.dotwork> [--swift <Art.swift>] [--types <art.d.ts>]
                       [--kotlin <Art.kt>] [--kotlin-package <pkg>] [--name <Name>] [--receipt]
                                         Compile a skin or remix a .dotwork bundle
  dotwork commands [--json]              List the commands (--json: the full catalog with params)
  dotwork check [<skin, look, .dotwork, or .pc>] [--targets [html,swiftui,compose]]
                                         Check a skin, look, .dotwork bundle, .pc file, or dotwork.toml project
  dotwork config                         Print resolved dotwork.toml project configuration as JSON
  dotwork export <in>... --target web --to <folder> [--title <Title>] [--name <stem>]
                         [--player <dotwork-player.js>] [--spices <dir>] [--container auto|json|zip]
                                         Export a standalone web player folder
  dotwork render <in> --out <file.png> [--width <px>] [--height <px>] [--time <secs>]
                      [--seed <seed>] [--scene <id>] [--frames <n>] [--set k=v] [--role r=#hex]
                                         Render a skin, .dotwork bundle, image, look, or .pc file to PNG
  dotwork preview <in.dotwork> --metal [--ws <url>] [--headless] [--width <px>] [--height <px>] [--frames <n>] [--out <png>]
  dotwork preview <in.dotwork> --diff [--width <px>] [--height <px>] [--frames <n>] [--out-diff <png>] [--json]
                                         Preview natively on Apple Metal or diff Metal vs reference GPU parity
  dotwork mount <file.pcm> [--ui <ui.manifest.v1.json>]* [--machine <machine.manifest.v1.json>]* [--target react|dom] [--out <dir>]
                                         Compile a Paperclip Mount (.pcm) file into React/Direct-DOM bindings + binding.evidence.v1
  dotwork mcp [--url <http://...>] [--standalone]
                                         Serve JSON-RPC 2.0 MCP on stdin/stdout (standalone + HTTP bridge)

Exit codes: 0 done, 1 command failed (or check found problems), 2 usage.";

mod exit {
    pub const DONE: u8 = 0;
    pub const COMMAND_ERROR: u8 = 1;
    pub const USAGE: u8 = 2;
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let rest = arguments.get(1..).unwrap_or(&[]);
    let code = match arguments.first().map(String::as_str) {
        Some("build") => build_cmd::run_build_cli(rest),
        Some("dev") => scaffold_cmd::run_dev_cli(rest),
        Some("prepare") => run_prepare_cli(rest),
        Some("init") => scaffold_cmd::run_init_cli(rest),
        Some("agent") => agent_cmd::run_agent_cli(rest),
        Some("verify") => agent_cmd::run_verify_cli(rest),
        Some("test") => visual_matrix::run_test_cli(rest),
        Some("import") => import_cmd::run_import_cli(rest),
        Some("project") => import_cmd::run_project_cli(rest),
        Some("apply") => import_cmd::run_apply_cli(rest),
        Some("explore") => explore_cmd::run_explore_cli(rest),
        Some("board") => board_cmd::run_board_cli(rest),
        Some("heal") => heal_cmd::run_heal_cli(rest),
        Some("map") => agent_cmd::run_map_cli(rest),
        Some("shotgun") => shotgun_cmd::run_shotgun_cli(rest),
        Some("add") => agent_cmd::run_add_cli(rest),
        Some("new") => scaffold_cmd::run_new_cli(rest),
        Some("pc-compile") => run_pc_compile_cli(rest),
        Some("pc-dom") => rail_adapter::run_pc_dom_cli(rest),
        Some("ui-manifest") => rail_adapter::run_ui_manifest_cli(rest),
        Some("rail-scaffold") => rail_adapter::run_rail_scaffold_cli(rest),
        Some("rail-mounts") => rail_adapter::run_rail_mounts_cli(rest),
        Some("mount") => mount_cmd::run_mount_cli(rest),
        Some("compile") => run_compile(rest),
        Some("commands") => list_commands(rest),
        Some("check") => check(rest),
        Some("lint") => lint_cmd::run_lint_cli(rest),
        Some("config") => show_config(rest),
        Some("export") => export_cmd::run_export_cli(rest),
        Some("render") => render_cmd::run_render_cli(rest),
        Some("preview") => preview_cmd::run_preview_cli(rest),
        Some("mcp") => mcp_cmd::run_mcp_cli(rest),
        None | Some("help" | "-h" | "--help") => {
            println!("{USAGE}");
            exit::DONE
        }
        Some(other) => {
            eprintln!("Unknown subcommand \"{other}\".\n\n{USAGE}");
            exit::USAGE
        }
    };
    ExitCode::from(code)
}

pub(crate) fn infer_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

pub(crate) fn parse_kv(raw: &str) -> Result<(&str, &str), String> {
    raw.split_once('=')
        .filter(|(k, _)| !k.trim().is_empty())
        .ok_or_else(|| format!("Expected key=value, got \"{raw}\"."))
}

pub(crate) fn parse_scalar(raw: &str) -> Value {
    serde_json::from_str::<Value>(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
}

pub(crate) fn discover_spices(input_dir: &Path, explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    let mut cur = Some(input_dir);
    while let Some(dir) = cur {
        let candidate = dir.join("libs/spices");
        if candidate.is_dir() {
            return Some(candidate);
        }
        let sibling = dir.join("spices");
        if sibling.is_dir() {
            return Some(sibling);
        }
        cur = dir.parent();
    }
    None
}

fn run_prepare_cli(arguments: &[String]) -> u8 {
    let mut dir: Option<PathBuf> = None;
    let mut yes = false;
    let mut status_only = false;
    let mut clean = false;
    let mut json_out = false;

    for arg in arguments {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork prepare [<dir>] [--yes|-y] [--status] [--clean] [--json]\n\
                     Inspect or install encapsulated project dependencies across surfaces/* and engines/*."
                );
                return exit::DONE;
            }
            "-y" | "--yes" => yes = true,
            "--status" => status_only = true,
            "--clean" => clean = true,
            "--json" => json_out = true,
            other if !other.starts_with('-') => dir = Some(PathBuf::from(other)),
            other => {
                eprintln!("Unknown flag for `dotwork prepare`: {other}");
                return exit::USAGE;
            }
        }
    }

    let root = dir.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let report = if status_only {
        Ok(dotwork_env::inspect_project_env(&root))
    } else {
        let opts = dotwork_env::PrepareOptions::from_cli(yes, clean);
        dotwork_env::prepare_project_env(&root, &opts)
    };

    match report {
        Ok(rep) => {
            if json_out {
                println!("{}", serde_json::to_string_pretty(&rep).unwrap_or_default());
            } else if rep.units.is_empty() {
                println!("dotwork prepare: no external surface or engine dependencies detected (ready).");
            } else {
                for u in &rep.units {
                    let state = match &u.readiness {
                        dotwork_env::UnitReadiness::Ready { toolchain } => {
                            format!("READY ({toolchain})")
                        }
                        dotwork_env::UnitReadiness::NeedsSetup { reason, .. } => {
                            format!("NEEDS SETUP ({reason})")
                        }
                        dotwork_env::UnitReadiness::MissingToolchain { tool, hint } => {
                            format!("MISSING `{tool}` — {hint}")
                        }
                        dotwork_env::UnitReadiness::UnsupportedOs { reason } => {
                            format!("UNSUPPORTED OS ({reason})")
                        }
                    };
                    println!(
                        "  {} [{}] -> {}",
                        u.unit.rel_dir, u.unit.detected.display_name, state
                    );
                }
            }
            if status_only && !rep.all_ready() {
                exit::COMMAND_ERROR
            } else {
                exit::DONE
            }
        }
        Err(e) => {
            if json_out {
                println!("{}", json!({ "ok": false, "error": e }));
            } else {
                eprintln!("dotwork prepare: {e}");
            }
            exit::COMMAND_ERROR
        }
    }
}

fn show_config(arguments: &[String]) -> u8 {
    let start = match arguments {
        [] => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        [dir] if !dir.starts_with('-') => PathBuf::from(dir),
        [flag] if flag == "-h" || flag == "--help" => {
            println!("Usage: dotwork config [<dir-or-dotwork.toml>]");
            return exit::DONE;
        }
        _ => {
            eprintln!("Usage: dotwork config [<dir-or-dotwork.toml>]");
            return exit::USAGE;
        }
    };
    let cfg = DotworkConfig::load(&start);
    match serde_json::to_string_pretty(&cfg.to_json()) {
        Ok(text) => {
            println!("{text}");
            exit::DONE
        }
        Err(e) => {
            eprintln!("{e}");
            exit::COMMAND_ERROR
        }
    }
}

fn run_compile(arguments: &[String]) -> u8 {
    let mut input: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut targets_arg: Option<String> = None;
    let mut spices_arg: Option<PathBuf> = None;
    let mut swift_path: Option<PathBuf> = None;
    let mut types_path: Option<PathBuf> = None;
    let mut kotlin_path: Option<PathBuf> = None;
    let mut kotlin_package: Option<String> = None;
    let mut type_name: Option<String> = None;
    let mut container = Container::Auto;
    let mut print_receipt = false;
    let mut remix = Remix::default();

    let mut i = 0;
    while i < arguments.len() {
        let arg = arguments[i].as_str();
        let next = |idx: &mut usize, flag: &str| -> Result<&str, u8> {
            *idx += 1;
            arguments.get(*idx).map(String::as_str).ok_or_else(|| {
                eprintln!("{flag} requires a value.");
                exit::USAGE
            })
        };
        match arg {
            "--out" | "-o" => match next(&mut i, arg) {
                Ok(v) => out_path = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--targets" => match next(&mut i, arg) {
                Ok(v) => targets_arg = Some(v.to_string()),
                Err(c) => return c,
            },
            "--spices" => match next(&mut i, arg) {
                Ok(v) => spices_arg = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--swift" => match next(&mut i, arg) {
                Ok(v) => swift_path = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--types" => match next(&mut i, arg) {
                Ok(v) => types_path = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--kotlin" => match next(&mut i, arg) {
                Ok(v) => kotlin_path = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--kotlin-package" => match next(&mut i, arg) {
                Ok(v) => kotlin_package = Some(v.to_string()),
                Err(c) => return c,
            },
            "--name" => match next(&mut i, arg) {
                Ok(v) => type_name = Some(v.to_string()),
                Err(c) => return c,
            },
            "--scene" => match next(&mut i, arg) {
                Ok(v) => remix.scene = Some(v.to_string()),
                Err(c) => return c,
            },
            "--seed" => match next(&mut i, arg) {
                Ok(v) => remix.seed = Some(v.to_string()),
                Err(c) => return c,
            },
            "--container" => match next(&mut i, arg) {
                Ok("auto") => container = Container::Auto,
                Ok("json") => container = Container::Json,
                Ok("zip") => container = Container::Zip,
                Ok(other) => {
                    eprintln!("Unknown container \"{other}\". Use auto, json, or zip.");
                    return exit::USAGE;
                }
                Err(c) => return c,
            },
            "--set" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.params.insert(k.to_string(), parse_scalar(v));
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return exit::USAGE;
                    }
                }
            }
            "--role" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.roles.insert(k.to_string(), v.to_string());
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return exit::USAGE;
                    }
                }
            }
            "--slot" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        let p = Path::new(v);
                        let fill = if p.is_file() {
                            match std::fs::read(p) {
                                Ok(bytes) => SlotFill::Asset {
                                    mime_type: infer_mime(p).to_string(),
                                    bytes,
                                },
                                Err(e) => {
                                    eprintln!("read {}: {e}", p.display());
                                    return exit::COMMAND_ERROR;
                                }
                            }
                        } else {
                            SlotFill::Text(v.to_string())
                        };
                        remix.slots.insert(k.to_string(), fill);
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return exit::USAGE;
                    }
                }
            }
            "--receipt" => print_receipt = true,
            flag if flag.starts_with('-') => {
                eprintln!("Unknown flag \"{flag}\".");
                return exit::USAGE;
            }
            positional => {
                if input.is_some() {
                    eprintln!("Unexpected extra argument \"{positional}\".");
                    return exit::USAGE;
                }
                input = Some(PathBuf::from(positional));
            }
        }
        i += 1;
    }

    let Some(input_path) = input else {
        eprintln!("Usage: dotwork compile <skin dir, .pc, or .dotwork> --out <file.dotwork> [--swift <out.swift>] [--kotlin <out.kt>] [options]");
        return exit::USAGE;
    };
    let is_pc_file =
        input_path.is_file() && input_path.extension().and_then(OsStr::to_str) == Some("pc");

    // Native Portable Core compilation path for non-skin `.pc` files (`--swift`, `--kotlin`, or `.swift`/`.kt` `--out`).
    if is_pc_file {
        let out_ext = out_path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(OsStr::to_str);
        let wants_native_swift = swift_path.is_some() || out_ext == Some("swift");
        let wants_native_kotlin = kotlin_path.is_some() || out_ext == Some("kt");
        if wants_native_swift || wants_native_kotlin {
            if let Ok(graph) = paperclip::PcGraph::load_fs(&input_path) {
                let target_id = graph
                    .entry_doc()
                    .ok()
                    .and_then(|d| d.target.as_deref())
                    .unwrap_or("html");
                if target_id != "dotwork/skin" {
                    return run_compile_pc_native(
                        &input_path,
                        &graph,
                        swift_path
                            .as_deref()
                            .or_else(|| (out_ext == Some("swift")).then_some(out_path.as_deref()).flatten()),
                        kotlin_path
                            .as_deref()
                            .or_else(|| (out_ext == Some("kt")).then_some(out_path.as_deref()).flatten()),
                        kotlin_package.as_deref(),
                        print_receipt,
                    );
                }
            }
        }
    }

    let Some(out_path) = out_path else {
        eprintln!("Missing required --out <file.dotwork>.");
        return exit::USAGE;
    };

    // Portable-GPU custom engine compilation (`engines/<name>/` with `schema.json` runtime == "portable-gpu").
    let portable_engine_dir = if input_path.is_dir() && input_path.join("schema.json").is_file() {
        Some(input_path.clone())
    } else if input_path.is_file()
        && input_path.file_name() == Some(OsStr::new("schema.json"))
    {
        input_path.parent().map(Path::to_path_buf)
    } else {
        None
    };
    if let Some(ref eng_dir) = portable_engine_dir {
        if let Ok(raw) = std::fs::read_to_string(eng_dir.join("schema.json")) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if val.get("runtime").and_then(Value::as_str) == Some("portable-gpu") {
                    return match dotwork_compiler::shader::compile_portable_gpu_engine_dir(eng_dir) {
                        Ok(bundle_json) => {
                            let bytes = match serde_json::to_vec_pretty(&bundle_json) {
                                Ok(b) => b,
                                Err(e) => {
                                    eprintln!("Failed to serialize portable-gpu bundle: {e}");
                                    return exit::COMMAND_ERROR;
                                }
                            };
                            if let Err(e) = write_atomic(&out_path, &bytes) {
                                eprintln!("Failed to write {}: {e}", out_path.display());
                                return exit::COMMAND_ERROR;
                            }
                            if print_receipt {
                                println!(
                                    "{}",
                                    json!({
                                        "ok": true,
                                        "runtimeClass": "portable-gpu",
                                        "out": out_path.display().to_string(),
                                        "bytes": bytes.len(),
                                    })
                                );
                            }
                            exit::DONE
                        }
                        Err(diags) => {
                            for d in &diags {
                                eprintln!("{}", d.format_one_line());
                            }
                            exit::COMMAND_ERROR
                        }
                    };
                }
            }
        }
    }

    let platforms = match targets_arg.as_deref() {
        Some(list) => match parse_platforms(list) {
            Ok(p) => Some(p),
            Err(e) => {
                eprintln!("{e}");
                return exit::USAGE;
            }
        },
        None => None,
    };
    remix.platforms = platforms.clone();

    let is_skin_file =
        input_path.is_file() && input_path.file_name() == Some(OsStr::new(SKIN_FILE));
    let is_module_file =
        input_path.is_file() && input_path.file_name() == Some(OsStr::new("module.json"));

    let compiled: Result<(PackedBundle, dotwork_compiler::export::CompileReport), String> = if is_pc_file {
        let build_platforms =
            platforms.unwrap_or_else(|| vec![Platform::Web, Platform::Ios, Platform::Android]);
        export_cmd::load_or_compile_bundle(
            &input_path,
            build_platforms,
            spices_arg.as_deref(),
            &remix,
        )
        .map(|packed| (packed, dotwork_compiler::export::CompileReport::default()))
    } else if input_path.is_file() && !is_skin_file && !is_module_file {
        PackedBundle::read_file(&input_path)
            .and_then(|base| compile_bundle(&base, &remix, &Runners::new()))
            .map_err(|e| e.to_string())
    } else {
        let dir = if input_path.is_dir() {
            input_path.clone()
        } else {
            input_path.parent().unwrap_or(Path::new(".")).to_path_buf()
        };
        let spices = discover_spices(&dir, spices_arg.as_deref());
        let build_platforms =
            platforms.unwrap_or_else(|| vec![Platform::Web, Platform::Ios, Platform::Android]);
        let options = BuildOptions {
            platforms: build_platforms,
            ..BuildOptions::default()
        };
        if dir.join(SKIN_FILE).is_file() {
            let read = |path: &Path| {
                std::fs::read(path).map_err(|e| ExportError::Io {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                })
            };
            bundle_from_skin_source_with_remix(
                &dir,
                &read,
                spices.as_deref(),
                &options,
                &remix,
                Runners::new(),
            )
            .map_err(|e| e.to_string())
        } else {
            bundle_from_module_dir(&dir, spices.as_deref(), &options, Runners::new()).and_then(
                |(base, mut report)| {
                    if !remix.params.is_empty()
                        || !remix.roles.is_empty()
                        || !remix.slots.is_empty()
                        || remix.scene.is_some()
                        || remix.seed.is_some()
                    {
                        let (remixed, r2) = compile_bundle(&base, &remix, &Runners::new())?;
                        report.ran.extend(r2.ran);
                        report.kept.extend(r2.kept);
                        Ok((remixed, report))
                    } else {
                        Ok((base, report))
                    }
                },
            )
            .map_err(|e| e.to_string())
        }
    };

    let (packed, report) = match compiled {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("Compile failed: {e}");
            return exit::COMMAND_ERROR;
        }
    };

    if let Err(e) = packed.write_file(&out_path, container) {
        eprintln!("Failed to write {}: {e}", out_path.display());
        return exit::COMMAND_ERROR;
    }
    let raw_written = std::fs::read(&out_path).unwrap_or_default();
    let written_container = if raw_written.starts_with(b"PK\x03\x04") {
        "zip"
    } else {
        "json"
    };
    let written_bytes = raw_written.len();

    let name = type_name.unwrap_or_else(|| {
        if !packed.bundle.skin.document.id.is_empty() {
            packed
                .bundle
                .skin
                .document
                .id
                .strip_prefix("doc-")
                .unwrap_or(&packed.bundle.skin.document.id)
                .to_string()
        } else {
            input_path
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or("Dotwork")
                .to_string()
        }
    });

    let mut generated = Map::new();
    if let Some(ref ts_path) = types_path {
        match typescript(&packed.bundle, &name)
            .and_then(|code| write_atomic(ts_path, code.as_bytes()))
        {
            Ok(()) => {
                generated.insert("types".to_string(), json!(ts_path.display().to_string()));
            }
            Err(e) => {
                eprintln!("Failed to write TypeScript declarations: {e}");
                return exit::COMMAND_ERROR;
            }
        }
    }
    if let Some(ref sw_path) = swift_path {
        match swift(&packed.bundle, &name).and_then(|code| write_atomic(sw_path, code.as_bytes())) {
            Ok(()) => {
                generated.insert("swift".to_string(), json!(sw_path.display().to_string()));
            }
            Err(e) => {
                eprintln!("Failed to write Swift declarations: {e}");
                return exit::COMMAND_ERROR;
            }
        }
    }
    if let Some(ref kt_path) = kotlin_path {
        match kotlin(&packed.bundle, &name, kotlin_package.as_deref())
            .and_then(|code| write_atomic(kt_path, code.as_bytes()))
        {
            Ok(()) => {
                generated.insert("kotlin".to_string(), json!(kt_path.display().to_string()));
            }
            Err(e) => {
                eprintln!("Failed to write Kotlin declarations: {e}");
                return exit::COMMAND_ERROR;
            }
        }
    }

    let summary = if print_receipt {
        json!({
            "ok": true,
            "out": out_path.display().to_string(),
            "container": written_container,
            "bytes": written_bytes,
            "skinHash": packed.bundle.skin_hash,
            "ran": report.ran,
            "kept": report.kept,
            "generated": generated,
            "receipt": packed.bundle.receipt,
        })
    } else {
        json!({
            "ok": true,
            "out": out_path.display().to_string(),
            "container": written_container,
            "bytes": written_bytes,
            "skinHash": packed.bundle.skin_hash,
            "ran": report.ran,
            "kept": report.kept,
            "generated": generated,
        })
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&summary).unwrap_or_default()
    );
    exit::DONE
}

fn list_commands(arguments: &[String]) -> u8 {
    let all = catalog::all();
    match arguments {
        [] => {
            let width = all.iter().map(|spec| spec.name.len()).max().unwrap_or(0);
            for spec in all {
                println!("{:<width$}{}", spec.name, spec.summary, width = width + 2);
            }
            exit::DONE
        }
        [flag] if flag == "--json" => {
            let list: Vec<serde_json::Value> = all.iter().map(|spec| spec.to_json()).collect();
            match serde_json::to_string_pretty(&list) {
                Ok(text) => {
                    println!("{text}");
                    exit::DONE
                }
                Err(error) => {
                    eprintln!("{error}");
                    exit::COMMAND_ERROR
                }
            }
        }
        _ => {
            eprintln!("Usage: dotwork commands [--json]");
            exit::USAGE
        }
    }
}

fn check(arguments: &[String]) -> u8 {
    let mut check_targets = false;
    let mut portable_mode = false;
    let mut explicit_targets: Vec<String> = Vec::new();
    let mut target_path: Option<String> = None;

    let mut i = 0;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--portable" => {
                portable_mode = true;
            }
            "--targets" => {
                check_targets = true;
                if let Some(next_arg) = arguments.get(i + 1) {
                    if !next_arg.starts_with('-')
                        && !Path::new(next_arg).exists()
                        && (next_arg.contains(',')
                            || matches!(
                                next_arg.to_ascii_lowercase().as_str(),
                                "html" | "web" | "react" | "swiftui" | "ios" | "compose" | "android"
                            ))
                    {
                        i += 1;
                        explicit_targets.extend(
                            next_arg
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty()),
                        );
                    }
                }
            }
            arg if arg.starts_with("--targets=") => {
                check_targets = true;
                let rest = &arg["--targets=".len()..];
                explicit_targets.extend(
                    rest.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                );
            }
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork check [--portable] [<skin, look, .dotwork, .pc, or engine dir>] [--targets [html,swiftui,compose]]"
                );
                return exit::DONE;
            }
            flag if flag.starts_with('-') => {
                eprintln!(
                    "dotwork check: unknown flag `{flag}`.\nUsage: dotwork check [--portable] [<skin, look, .dotwork, .pc, or engine dir>] [--targets [html,swiftui,compose]]"
                );
                return exit::USAGE;
            }
            pos => {
                if target_path.is_none() {
                    target_path = Some(pos.to_string());
                } else {
                    eprintln!(
                        "Usage: dotwork check [--portable] [<skin, look, .dotwork, .pc, or engine dir>] [--targets [html,swiftui,compose]]"
                    );
                    return exit::USAGE;
                }
            }
        }
        i += 1;
    }

    let result = if portable_mode {
        let Some(ref target) = target_path else {
            eprintln!("Usage: dotwork check --portable <engines/<name>>");
            return exit::USAGE;
        };
        check_engine_portability(Path::new(target))
    } else if check_targets {
        let start = target_path
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        check_project_targets(&start, &explicit_targets)
    } else if let Some(ref folder) = target_path {
        check_path_value(Path::new(folder))
    } else {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        check_project_paperclip(&cwd)
    };
    match serde_json::to_string_pretty(&result) {
        Ok(text) => println!("{text}"),
        Err(error) => {
            eprintln!("{error}");
            return exit::COMMAND_ERROR;
        }
    }
    if result["ok"] == true {
        exit::DONE
    } else {
        exit::COMMAND_ERROR
    }
}

/// Build the canonical `TargetSchemaRegistry` for a project root, deterministically loading
/// all custom engine `schema.json` manifests alongside built-in Dotwork/Paperclip targets.
pub(crate) fn load_project_schema_registry(root_dir: &Path) -> paperclip::TargetSchemaRegistry {
    let mut registry = dotwork_paperclip::dotwork_schema_registry();
    for schema_path in agent_cmd::collect_engine_schema_paths(root_dir) {
        if let Ok(raw) = std::fs::read_to_string(&schema_path) {
            let _ = registry.register_json(&raw);
        }
    }
    registry
}

fn format_diagnostic_line(loc: &str, d: &paperclip::Diagnostic) -> String {
    match d.hint {
        Some(ref h) if !h.is_empty() => {
            format!("{loc}:{}:{}: [{}] {} ({h})", d.line, d.col, d.code, d.message)
        }
        _ => format!("{loc}:{}:{}: [{}] {}", d.line, d.col, d.code, d.message),
    }
}

/// Load every workspace `.pc` file once into a single [`paperclip::PcGraph`] ($O(N)$), run
/// schema/type/lint validation once across the whole workspace, and verify per-entry target
/// lowering using zero-reparse subgraphs.
fn check_workspace_paperclip(
    cfg: &DotworkConfig,
    project_root: &Path,
    files: &[PathBuf],
    relative_labels: bool,
) -> (paperclip::PcGraph, Vec<String>, Vec<String>, Vec<String>) {
    let (workspace_graph, load_errors) = paperclip::PcGraph::load_workspace_fs(project_root, files);
    let mut problems = Vec::new();
    let mut warnings = Vec::new();
    let mut checked = Vec::with_capacity(files.len());
    let root_canon = project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf());

    let label_for = |raw_path: &str| -> String {
        if !relative_labels {
            return raw_path.to_string();
        }
        let p = Path::new(raw_path);
        p.strip_prefix(&root_canon)
            .or_else(|_| p.strip_prefix(project_root))
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| raw_path.to_string())
    };

    for (entry, err) in load_errors {
        problems.push(format!("{}: {err}", label_for(&entry)));
    }

    // 1. Validate & lint the entire workspace graph ONCE (zero redundant work on shared imports).
    let reg = load_project_schema_registry(project_root);
    let linters = dotwork_paperclip::dotwork_linter_registry();
    let report = paperclip::validate_graph_with_lint(
        &workspace_graph,
        &reg,
        &linters,
        &cfg.paperclip.lint,
    );
    for d in report.all_diagnostics() {
        let loc = label_for(&d.file);
        let msg = format_diagnostic_line(&loc, &d);
        match d.severity {
            paperclip::DiagnosticSeverity::Error => problems.push(msg),
            paperclip::DiagnosticSeverity::Warning => warnings.push(msg),
            paperclip::DiagnosticSeverity::Info => {}
        }
    }

    // 2. Lower each workspace entry via zero-reparse `subgraph_for` (no disk reads, no re-parsing).
    for f in files {
        let canonical = f.canonicalize().unwrap_or_else(|_| f.to_path_buf());
        let canon_str = canonical.to_string_lossy().into_owned();
        let display = if relative_labels {
            f.strip_prefix(project_root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| f.display().to_string())
        } else {
            f.display().to_string()
        };
        if let Some(sub) = workspace_graph.subgraph_for(&canon_str) {
            if let Ok(doc) = sub.entry_doc() {
                let target = doc.effective_target();
                if target != "any" {
                    let lower_result: Result<(), String> = match target {
                        "dotwork/skin" => dotwork_paperclip::lower_skin(&sub, None)
                            .map(|_| ())
                            .map_err(|e| e.to_string()),
                        "dotwork/brushwork" => dotwork_paperclip::lower_book(&sub, None)
                            .map(|_| ())
                            .map_err(|e| e.to_string()),
                        "swiftui" => paperclip_native::compile_swiftui_with_options(
                            &sub,
                            &paperclip_native::SwiftUiOptions {
                                platform_bindings: paperclip_native::collect_platform_bindings(
                                    &reg, "swiftui",
                                ),
                                ..Default::default()
                            },
                        )
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                        "compose" => paperclip_native::compile_compose_with_options(
                            &sub,
                            &paperclip_native::ComposeOptions {
                                platform_bindings: paperclip_native::collect_platform_bindings(
                                    &reg, "compose",
                                ),
                                ..Default::default()
                            },
                        )
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                        _ => paperclip_html::lower_html_css(&sub)
                            .map(|_| ())
                            .map_err(|e| e.to_string()),
                    };
                    if let Err(e) = lower_result {
                        problems.push(format!("{display}: {e}"));
                    }
                }
            }
        }
        checked.push(display);
    }

    (workspace_graph, checked, problems, warnings)
}

pub(crate) fn check_project_targets(start_dir: &Path, explicit_targets: &[String]) -> Value {
    let cfg = DotworkConfig::load(start_dir);
    let Some(ref cfg_path) = cfg.config_path else {
        return json!({
            "kind": "targets",
            "ok": false,
            "problems": ["No dotwork.toml found in current directory or any parent."],
            "warnings": [],
        });
    };
    let files = match cfg.collect_pc_files() {
        Ok(f) => f,
        Err(e) => {
            return json!({
                "kind": "targets",
                "config": cfg_path.display().to_string(),
                "ok": false,
                "problems": [e],
                "warnings": [],
            });
        }
    };
    let project_root = cfg_path.parent().unwrap_or(start_dir);
    let (workspace_graph, checked, mut problems, mut warnings) =
        check_workspace_paperclip(&cfg, project_root, &files, true);

    let (configured_targets, fallbacks) =
        paperclip::resolve_configured_targets(&cfg.paperclip.targets, explicit_targets);
    let parity =
        paperclip::check_multi_target_parity(&workspace_graph, &configured_targets, &fallbacks);
    let root_canon = project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf());
    for d in &parity.diagnostics {
        let p = Path::new(&d.file);
        let rel = p
            .strip_prefix(&root_canon)
            .or_else(|_| p.strip_prefix(project_root))
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| d.file.clone());
        let line = format_diagnostic_line(&rel, d);
        match d.severity {
            paperclip::DiagnosticSeverity::Error => problems.push(line),
            paperclip::DiagnosticSeverity::Warning => warnings.push(line),
            paperclip::DiagnosticSeverity::Info => {}
        }
    }

    json!({
        "kind": "targets",
        "config": cfg_path.display().to_string(),
        "ok": problems.is_empty() && parity.ok,
        "checkedCount": checked.len(),
        "files": checked,
        "configuredTargets": parity.configured_targets,
        "contracts": parity.contracts,
        "diagnostics": parity.diagnostics,
        "errorCount": parity.error_count,
        "warningCount": parity.warning_count,
        "problems": problems,
        "warnings": warnings,
    })
}

fn check_engine_portability(target: &Path) -> Value {
    let eng_dir = if target.is_dir() {
        target.to_path_buf()
    } else {
        target.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let schema_path = eng_dir.join("schema.json");
    let raw_schema = match std::fs::read_to_string(&schema_path) {
        Ok(s) => s,
        Err(e) => {
            return json!({
                "kind": "engine-portability",
                "ok": false,
                "portable": false,
                "dir": eng_dir.display().to_string(),
                "blockers": [format!("Missing {}: {e}", schema_path.display())],
                "steps": ["Create `schema.json` in the engine directory (see `docs/ENGINE_SPEC.md`)."],
            });
        }
    };
    let schema_val: Value = match serde_json::from_str(&raw_schema) {
        Ok(v) => v,
        Err(e) => {
            return json!({
                "kind": "engine-portability",
                "ok": false,
                "portable": false,
                "dir": eng_dir.display().to_string(),
                "blockers": [format!("Invalid schema.json: {e}")],
                "steps": ["Fix JSON syntax in `schema.json`."],
            });
        }
    };
    let runtime = schema_val
        .get("runtime")
        .and_then(Value::as_str)
        .unwrap_or("web-dom");
    let target_id = schema_val
        .get("id")
        .or_else(|| schema_val.get("target"))
        .and_then(Value::as_str)
        .unwrap_or("custom/unknown");

    if runtime == "portable-gpu" {
        return match dotwork_compiler::shader::compile_portable_gpu_engine_dir(&eng_dir) {
            Ok(_) => json!({
                "kind": "engine-portability",
                "ok": true,
                "portable": true,
                "targetId": target_id,
                "runtime": runtime,
                "backends": ["apple-metal-msl24", "webgpu-wgsl", "webgl2-glsl-es300"],
                "blockers": [],
                "steps": [],
            }),
            Err(diags) => {
                let blockers: Vec<String> = diags.iter().map(|d| d.format_one_line()).collect();
                json!({
                    "kind": "engine-portability",
                    "ok": false,
                    "portable": false,
                    "targetId": target_id,
                    "runtime": runtime,
                    "blockers": blockers,
                    "steps": ["Resolve the portable-gpu WGSL / profile diagnostics above and re-run `dotwork check --portable`."],
                })
            }
        };
    }

    let mut blockers = Vec::new();
    let mut steps = Vec::new();
    blockers.push(format!(
        "`schema.json` declares `runtime: \"{runtime}\"` (native Apple Metal without WebView requires `runtime: \"portable-gpu\"`)."
    ));
    if let Some(surface) = schema_val.get("surface").and_then(Value::as_str) {
        blockers.push(format!(
            "`schema.json` uses browser-only `surface: \"{surface}\"`."
        ));
    }
    if schema_val
        .get("embedModes")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("wrapper")))
    {
        blockers.push(
            "Mixed-media HTML wrapper mode (`embedModes: [\"wrapper\"]`) uses browser DOM layers; on SwiftUI/Compose mount the portable GPU pass behind native views with `ZStack` / `Box`.".to_string(),
        );
    }
    let engine_ts_path = eng_dir.join("engine.ts");
    if let Ok(src) = std::fs::read_to_string(&engine_ts_path) {
        if src.contains("defineShaderEngine") || src.contains("defineWebEngine") {
            blockers.push(
                "`engine.ts` uses `defineShaderEngine` / `defineWebEngine` (WebGL2/DOM); native Metal requires `defineGpuEngine()` with WGSL passes under `passes/*.wgsl`.".to_string(),
            );
        }
        for dom_global in ["window.", "document.", "overlayEl", "underlayEl", "contentEl", "getContext("] {
            if src.contains(dom_global) {
                blockers.push(format!(
                    "`engine.ts` references browser DOM API `{dom_global}` (forbidden in zero-DOM JavaScriptCore `update()`)."
                ));
            }
        }
    }
    steps.push("1. Port GLSL fragment/vertex passes to WGSL under `passes/*.wgsl` (using `@vertex fn vs_main` + `@fragment fn fs_main`).".to_string());
    steps.push("2. Set `\"runtime\": \"portable-gpu\"` in `schema.json` and switch `engine.ts` to zero-DOM `defineGpuEngine()`.".to_string());
    steps.push("3. Re-run `dotwork check --portable <dir>` and verify pixel parity with `dotwork preview <out.dotwork> --diff`.".to_string());

    json!({
        "kind": "engine-portability",
        "ok": false,
        "portable": false,
        "targetId": target_id,
        "runtime": runtime,
        "blockers": blockers,
        "steps": steps,
    })
}

pub(crate) fn check_project_paperclip(start_dir: &Path) -> Value {
    let cfg = DotworkConfig::load(start_dir);
    let Some(ref cfg_path) = cfg.config_path else {
        return json!({
            "kind": "project",
            "ok": false,
            "problems": ["No dotwork.toml found in current directory or any parent."],
            "warnings": [],
        });
    };
    let files = match cfg.collect_pc_files() {
        Ok(f) => f,
        Err(e) => {
            return json!({
                "kind": "project",
                "config": cfg_path.display().to_string(),
                "ok": false,
                "problems": [e],
                "warnings": [],
            });
        }
    };
    let project_root = cfg_path.parent().unwrap_or(start_dir);
    let (_, checked, problems, warnings) =
        check_workspace_paperclip(&cfg, project_root, &files, false);
    json!({
        "kind": "project",
        "config": cfg_path.display().to_string(),
        "ok": problems.is_empty(),
        "checkedCount": checked.len(),
        "files": checked,
        "problems": problems,
        "warnings": warnings,
    })
}

pub(crate) fn check_path_value(path: &Path) -> Value {
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("dotwork") {
        match PackedBundle::read_file(path) {
            Ok(packed) => json!({
                "path": path.display().to_string(),
                "kind": "dotwork",
                "ok": true,
                "skinHash": packed.bundle.skin_hash,
                "problems": [],
                "warnings": [],
            }),
            Err(err) => json!({
                "path": path.display().to_string(),
                "kind": "dotwork",
                "ok": false,
                "problems": [err.to_string()],
                "warnings": [],
            }),
        }
    } else if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("pc") {
        pc_check(path)
    } else {
        match skin_file(path) {
            Some(file) => {
                let mut result = skin_check(&file);
                let look = file.with_file_name(LOOK_FILE);
                if look.is_file() {
                    let look = dotwork_compiler::service::look_check(&look);
                    let ok = result["ok"] == true && look["ok"] == true;
                    result["look"] = look;
                    result["ok"] = Value::Bool(ok);
                }
                result
            }
            None => dotwork_compiler::service::look_check(path),
        }
    }
}

fn run_compile_pc_native(
    input_path: &Path,
    graph: &paperclip::PcGraph,
    swift_out: Option<&Path>,
    kotlin_out: Option<&Path>,
    kotlin_package: Option<&str>,
    print_receipt: bool,
) -> u8 {
    let cfg = DotworkConfig::load(input_path.parent().unwrap_or(Path::new(".")));
    let reg = load_project_schema_registry(&cfg.root_dir);
    let diagnostics = paperclip::validate_graph(graph, &reg);
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|d| matches!(d.severity, paperclip::DiagnosticSeverity::Error))
        .collect();
    if !errors.is_empty() {
        for d in errors {
            eprintln!(
                "Compile failed: {}:{}:{}: [{}] {}",
                d.file, d.line, d.col, d.code, d.message
            );
        }
        return exit::COMMAND_ERROR;
    }

    let mut generated = Map::new();
    let mut emitted_types: Vec<String> = Vec::new();
    let mut emitted_components: Vec<String> = Vec::new();

    if let Some(sw_path) = swift_out {
        let sw_opts = paperclip_native::SwiftUiOptions {
            platform_bindings: paperclip_native::collect_platform_bindings(&reg, "swiftui"),
            ..Default::default()
        };
        match paperclip_native::compile_swiftui_with_options(graph, &sw_opts) {
            Ok(out) => {
                if let Err(e) = write_atomic(sw_path, out.swift.as_bytes()) {
                    eprintln!("Failed to write {}: {e}", sw_path.display());
                    return exit::COMMAND_ERROR;
                }
                emitted_types = out.emitted_types;
                emitted_components = out.emitted_components;
                generated.insert("swift".to_string(), json!(sw_path.display().to_string()));
            }
            Err(e) => {
                eprintln!("SwiftUI compile failed: {e}");
                return exit::COMMAND_ERROR;
            }
        }
    }

    if let Some(kt_path) = kotlin_out {
        let opts = paperclip_native::ComposeOptions {
            package: kotlin_package
                .unwrap_or("paperclip.generated")
                .to_string(),
            platform_bindings: paperclip_native::collect_platform_bindings(&reg, "compose"),
            ..Default::default()
        };
        match paperclip_native::compile_compose_with_options(graph, &opts) {
            Ok(out) => {
                if let Err(e) = write_atomic(kt_path, out.kotlin.as_bytes()) {
                    eprintln!("Failed to write {}: {e}", kt_path.display());
                    return exit::COMMAND_ERROR;
                }
                if emitted_types.is_empty() {
                    emitted_types = out.emitted_types;
                }
                if emitted_components.is_empty() {
                    emitted_components = out.emitted_components;
                }
                generated.insert("kotlin".to_string(), json!(kt_path.display().to_string()));
            }
            Err(e) => {
                eprintln!("Jetpack Compose compile failed: {e}");
                return exit::COMMAND_ERROR;
            }
        }
    }

    if print_receipt {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": true,
                "kind": "paperclip-native",
                "input": input_path.display().to_string(),
                "emittedTypes": emitted_types,
                "emittedComponents": emitted_components,
                "generated": Value::Object(generated),
            }))
            .unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        for (k, v) in &generated {
            if let Some(path) = v.as_str() {
                println!("compiled {} -> {k}: {path}", input_path.display());
            }
        }
    }
    exit::DONE
}

fn pc_check(path: &Path) -> Value {
    match paperclip::PcGraph::load_fs(path) {
        Ok(graph) => {
            let doc = match graph.entry_doc() {
                Ok(d) => d,
                Err(e) => {
                    return json!({
                        "path": path.display().to_string(),
                        "kind": "paperclip",
                        "ok": false,
                        "problems": [e],
                        "warnings": [],
                    });
                }
            };
            let target = doc.target.as_deref().unwrap_or("html");
            let project_cfg = DotworkConfig::load(path);
            let reg = load_project_schema_registry(&project_cfg.root_dir);
            let linters = dotwork_paperclip::dotwork_linter_registry();
            let report = paperclip::validate_graph_with_lint(
                &graph,
                &reg,
                &linters,
                &project_cfg.paperclip.lint,
            );
            let mut problems: Vec<String> = Vec::new();
            let mut warnings: Vec<String> = Vec::new();
            for d in report.all_diagnostics() {
                let msg = match d.hint {
                    Some(ref h) if !h.is_empty() => {
                        format!("{}:{}:{}: [{}] {} ({h})", d.file, d.line, d.col, d.code, d.message)
                    }
                    _ => format!("{}:{}:{}: [{}] {}", d.file, d.line, d.col, d.code, d.message),
                };
                match d.severity {
                    paperclip::DiagnosticSeverity::Error => problems.push(msg),
                    paperclip::DiagnosticSeverity::Warning => warnings.push(msg),
                    paperclip::DiagnosticSeverity::Info => {}
                }
            }
            let lower_result: Result<(), String> = match target {
                "dotwork/skin" => dotwork_paperclip::lower_skin(&graph, None)
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                "dotwork/brushwork" => dotwork_paperclip::lower_book(&graph, None)
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                "swiftui" => paperclip_native::compile_swiftui_with_options(
                    &graph,
                    &paperclip_native::SwiftUiOptions {
                        platform_bindings: paperclip_native::collect_platform_bindings(
                            &reg, "swiftui",
                        ),
                        ..Default::default()
                    },
                )
                .map(|_| ())
                .map_err(|e| e.to_string()),
                "compose" => paperclip_native::compile_compose_with_options(
                    &graph,
                    &paperclip_native::ComposeOptions {
                        platform_bindings: paperclip_native::collect_platform_bindings(
                            &reg, "compose",
                        ),
                        ..Default::default()
                    },
                )
                .map(|_| ())
                .map_err(|e| e.to_string()),
                _ => paperclip_html::lower_html_css(&graph)
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
            };
            if let Err(e) = lower_result {
                problems.push(e);
            }
            json!({
                "path": path.display().to_string(),
                "kind": "paperclip",
                "target": target,
                "ok": problems.is_empty(),
                "components": doc.components.len(),
                "tokens": doc.tokens.len(),
                "problems": problems,
                "warnings": warnings,
            })
        }
        Err(e) => json!({
            "path": path.display().to_string(),
            "kind": "paperclip",
            "ok": false,
            "problems": [e.to_string()],
            "warnings": [],
        }),
    }
}

const LOOK_FILE: &str = "look.json";

/// The `skin.json` a check names: the file itself, or the one in the folder. Anything else is a look.
fn skin_file(path: &Path) -> Option<PathBuf> {
    if path.file_name() == Some(OsStr::new(SKIN_FILE)) {
        return Some(path.to_path_buf());
    }
    let file = path.join(SKIN_FILE);
    file.is_file().then_some(file)
}

fn skin_check(file: &Path) -> Value {
    let folder = file.parent().unwrap_or(Path::new("."));
    let mut fields = Map::new();
    fields.insert(
        "folder".to_string(),
        Value::from(folder.to_string_lossy().into_owned()),
    );
    let finish = |mut fields: Map<String, Value>, problems: Vec<String>, warnings: Vec<String>| {
        fields.insert("ok".to_string(), Value::Bool(problems.is_empty()));
        fields.insert("problems".to_string(), Value::from(problems));
        fields.insert("warnings".to_string(), Value::from(warnings));
        Value::Object(fields)
    };
    let raw = match std::fs::read(file) {
        Err(_) => {
            return finish(
                fields,
                vec![format!("No {SKIN_FILE} in {}", folder.display())],
                Vec::new(),
            )
        }
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => {
                return finish(
                    fields,
                    vec![format!("{SKIN_FILE}: The file isn't UTF-8 text.")],
                    Vec::new(),
                )
            }
        },
    };
    let skin = match Skin::from_json(&raw) {
        Ok(skin) => skin,
        Err(error) => return finish(fields, vec![format!("{SKIN_FILE}: {error}")], Vec::new()),
    };
    fields.insert("name".to_string(), Value::from(skin.name.clone()));
    let Validation {
        mut problems,
        warnings,
    } = skin.validate();
    if problems.is_empty() {
        if let Err(error) = skin.lower() {
            problems.push(format!("{SKIN_FILE}: {error}"));
        }
    }
    finish(fields, problems, warnings)
}

/// Pure, stateless, zero-daemon Paperclip `.pc` -> React TSX + CSS + `.d.ts` compiler
/// designed for production `vite build` / CI bundlers (zero `data-pc-id` dev tags).
fn run_pc_compile_cli(args: &[String]) -> u8 {
    let mut batch_json = false;
    let mut file_path: Option<PathBuf> = None;
    let mut css_import: Option<String> = None;
    let mut token_prefix: Option<String> = None;
    let mut emit_dts = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--batch-json" => batch_json = true,
            "--json" => {}
            "--dts" => emit_dts = true,
            "--css-import" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    css_import = Some(v.clone());
                } else {
                    eprintln!("pc-compile: --css-import requires a value");
                    return exit::USAGE;
                }
            }
            "--token-prefix" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    token_prefix = Some(v.clone());
                } else {
                    eprintln!("pc-compile: --token-prefix requires a value");
                    return exit::USAGE;
                }
            }
            flag if flag.starts_with('-') => {
                eprintln!("pc-compile: unknown flag `{flag}`");
                return exit::USAGE;
            }
            pos => {
                file_path = Some(PathBuf::from(pos));
            }
        }
        i += 1;
    }

    let compile_one = |pc_path: &Path, css_imp: Option<&str>, tok_pfx: Option<&str>, want_dts: bool| -> Value {
        let graph = match paperclip::PcGraph::load_fs(pc_path) {
            Ok(g) => g,
            Err(e) => {
                return json!({
                    "ok": false,
                    "path": pc_path.display().to_string(),
                    "error": format!("Failed to load `.pc` graph: {e}"),
                });
            }
        };
        let opts = paperclip_html::HtmlLowerOptions {
            token_prefix: tok_pfx,
            ..Default::default()
        };
        let lowered = match paperclip_html::lower_html_css_with_options(&graph, &opts) {
            Ok(l) => l,
            Err(e) => {
                return json!({
                    "ok": false,
                    "path": pc_path.display().to_string(),
                    "error": format!("Failed to lower `.pc` to HTML/CSS: {e}"),
                });
            }
        };
        let stem = pc_path
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or("component.pc");
        let resolved_css_import = css_imp
            .map(str::to_string)
            .unwrap_or_else(|| format!("./{stem}.css"));
        let tsx = paperclip_html::emit_react_tsx(&lowered, &resolved_css_import);
        let js = match dotwork_compiler::code_bundler::transpile_tsx_to_esm(
            &format!("{stem}.tsx"),
            &tsx,
        ) {
            Ok(code) => code,
            Err(e) => {
                return json!({
                    "ok": false,
                    "path": pc_path.display().to_string(),
                    "error": format!("Failed to transpile generated TSX to ESM JS: {e}"),
                });
            }
        };
        let mut out = json!({
            "ok": true,
            "path": pc_path.display().to_string(),
            "js": js,
            "tsx": tsx,
            "css": lowered.css,
            "imports": graph.documents.keys().cloned().collect::<Vec<_>>(),
        });
        if want_dts {
            out["dts"] = Value::String(paperclip_html::emit_react_dts(&lowered));
        }
        out
    };

    if batch_json {
        let mut raw = String::new();
        if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut raw) {
            eprintln!("pc-compile --batch-json: failed to read stdin: {e}");
            return exit::COMMAND_ERROR;
        }
        let req: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("pc-compile --batch-json: invalid JSON input: {e}");
                return exit::USAGE;
            }
        };
        let files = req
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let req_tok = req
            .get("tokenPrefix")
            .and_then(Value::as_str)
            .or(token_prefix.as_deref());
        let virtual_css = req
            .get("cssImportMode")
            .and_then(Value::as_str)
            .is_some_and(|m| m == "virtual");
        let want_dts = req.get("dts").and_then(Value::as_bool).unwrap_or(emit_dts);

        let mut results = Map::new();
        let mut all_ok = true;
        for entry in files {
            let Some(p_str) = entry.as_str() else { continue };
            let p = PathBuf::from(p_str);
            let css_imp_owned = if virtual_css {
                Some(format!("{p_str}?dotwork-pc.css"))
            } else {
                None
            };
            let res = compile_one(&p, css_imp_owned.as_deref(), req_tok, want_dts);
            if res.get("ok").and_then(Value::as_bool) != Some(true) {
                all_ok = false;
            }
            results.insert(p_str.to_string(), res);
        }
        println!(
            "{}",
            json!({
                "ok": all_ok,
                "results": results,
            })
        );
        return if all_ok { exit::DONE } else { exit::COMMAND_ERROR };
    }

    let Some(pc_path) = file_path else {
        eprintln!("Usage: dotwork pc-compile <file.pc> [--css-import <path>] [--token-prefix <prefix>] [--dts] [--json] | dotwork pc-compile --batch-json");
        return exit::USAGE;
    };
    let out = compile_one(&pc_path, css_import.as_deref(), token_prefix.as_deref(), emit_dts);
    let ok = out.get("ok").and_then(Value::as_bool) == Some(true);
    println!("{out}");
    if ok { exit::DONE } else { exit::COMMAND_ERROR }
}

