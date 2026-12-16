//! Developer ergonomics CLI subcommands:
//! - `dotwork new app <name> [--target swiftui|compose|html] [--dir <root>] [--json]`
//! - `dotwork new ios|android|web <name> [--dir <root>] [--json]`
//! - `dotwork new engine <name> [--dir <root>] [--label <Label>] [--json]`
//! - `dotwork init [<dir>] [--json]`
//! - `dotwork dev [--target <name>] [--json] [<dir>]`

use std::fs;
use std::path::{Path, PathBuf};

use dotwork_paperclip::scaffold::{
    find_app_starter, plan_custom_engine_scaffold, scaffold_app_files, CustomEngineScaffoldSpec,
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
    let plan = plan_custom_engine_scaffold(&CustomEngineScaffoldSpec {
        name: &opts.name,
        label: opts.label.as_deref(),
        description: None,
        surface: opts.surface.as_deref(),
        wrapper: opts.wrapper,
        bleed: opts.bleed,
    })?;
    let root = opts
        .dir
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let engine_dir = root.join("engines").join(&plan.slug);
    fs::create_dir_all(&engine_dir)
        .map_err(|e| format!("failed to create {}: {e}", engine_dir.display()))?;

    let mut files = vec![
        (engine_dir.join("schema.json"), plan.schema_json),
        (engine_dir.join("engine.ts"), plan.engine_ts),
        (engine_dir.join("scene.pc"), plan.scene_pc),
        (engine_dir.join("ENGINE_SPEC.md"), ENGINE_SPEC_MD.to_string()),
    ];
    if let Some(wrapper_pc) = plan.wrapper_pc {
        files.push((engine_dir.join("wrapper.pc"), wrapper_pc));
    }

    for (path, content) in &files {
        fs::write(path, content)
            .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    }

    let paths: Vec<String> = files.iter().map(|(p, _)| p.display().to_string()).collect();
    Ok(json!({
        "ok": true,
        "targetId": plan.target_id,
        "slug": plan.slug,
        "surface": plan.surface,
        "wrapper": plan.wrapper,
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
