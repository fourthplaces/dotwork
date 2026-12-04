//! `layerthing` (alias `dotwork`): the command line over the Rust editor core.
//!
//! Phase 1 answers what needs no running app and no renderer: `commands [--json]` from the unified
//! catalog and `check <look folder>` from dotwork-schema. `call` (the Unix socket client and app
//! launch), `render` (wgpu), `export` (dotwork-export) and `mcp` (stdio JSON-RPC) are Phase 3 and
//! say so with the usage exit code. Exit codes are the Swift CLI's: 0 done, 1 the command failed (or
//! check found problems), 2 usage, 3 the app isn't running, 4 no answer in time, 5 connection broken.
//! stdout carries only results; everything else goes to stderr.

#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dotwork_schema::skin::SKIN_FILE;
use dotwork_studio::catalog;
use serde_json::{Map, Value};

const USAGE: &str = "\
layerthing: drive a running LayerThing from the command line or from Claude.

  layerthing commands [--json]           List the commands (--json: the full catalog with params)
  layerthing call <command> ['<json>']   Run one command and print its result as JSON
  layerthing check <look folder>         Check a look folder without the app
  layerthing render <look folder> --out <file.png> [--size WxH] [--dials '<json>'] [--state <id>] [--time <s>]
                                         Draw a Metal look to a PNG without the app
  layerthing export <look folder> --output metal|web --to <folder> [render options]
                                         Write the look out so it runs without LayerThing
  layerthing mcp                         Serve MCP on stdin and stdout, one tool per command

Exit codes: 0 done, 1 the app answered with an error (or check found problems), 2 usage,
3 LayerThing isn't running and couldn't be started, 4 no answer in time, 5 connection refused or broken.";

mod exit {
    pub const DONE: u8 = 0;
    pub const COMMAND_ERROR: u8 = 1;
    pub const USAGE: u8 = 2;
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let rest = arguments.get(1..).unwrap_or(&[]);
    let code = match arguments.first().map(String::as_str) {
        Some("commands") => list_commands(rest),
        Some("check") => check(rest),
        Some(name @ ("call" | "render" | "export" | "mcp")) => {
            eprintln!("layerthing {name} isn't in this build yet: it arrives with the Phase 3 CLI.");
            exit::USAGE
        }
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
            eprintln!("Usage: layerthing commands [--json]");
            exit::USAGE
        }
    }
}

fn check(arguments: &[String]) -> u8 {
    let [folder] = arguments else {
        eprintln!("Usage: layerthing check <look or skin folder>");
        return exit::USAGE;
    };
    let path = Path::new(folder);
    let result = match skin_file(path) {
        Some(file) => {
            let mut result = skin_check(&file);
            // A folder that is also a LayerThing look keeps its look check: the app reads look.json.
            let look = file.with_file_name(LOOK_FILE);
            if look.is_file() {
                let look = dotwork_schema::look_check(&look);
                let ok = result["ok"] == true && look["ok"] == true;
                result["look"] = look;
                result["ok"] = Value::Bool(ok);
            }
            result
        }
        None => dotwork_schema::look_check(path),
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

const LOOK_FILE: &str = "look.json";

/// The `skin.json` a check names: the file itself, or the one in the folder. Anything else is a look.
fn skin_file(path: &Path) -> Option<PathBuf> {
    if path.file_name() == Some(OsStr::new(SKIN_FILE)) {
        return Some(path.to_path_buf());
    }
    let file = path.join(SKIN_FILE);
    file.is_file().then_some(file)
}

/// `check` of a `dotwork.skin/v1` folder: `{ folder, name?, ok, problems, warnings }`. Problems are
/// what keeps the skin from reading strictly, from running as written, or from lowering to the
/// package a `.dotwork` carries; warnings come from dotwork-schema's `skin_warnings_json` and don't
/// fail the check.
fn skin_check(file: &Path) -> Value {
    let folder = file.parent().unwrap_or(Path::new("."));
    let mut fields = Map::new();
    fields.insert("folder".to_string(), Value::from(folder.to_string_lossy().into_owned()));
    let finish = |mut fields: Map<String, Value>, problems: Vec<String>, warnings: Vec<String>| {
        fields.insert("ok".to_string(), Value::Bool(problems.is_empty()));
        fields.insert("problems".to_string(), Value::from(problems));
        fields.insert("warnings".to_string(), Value::from(warnings));
        Value::Object(fields)
    };
    let raw = match std::fs::read(file) {
        Err(_) => return finish(fields, vec![format!("No {SKIN_FILE} in {}", folder.display())], Vec::new()),
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => return finish(fields, vec![format!("{SKIN_FILE}: The file isn't UTF-8 text.")], Vec::new()),
        },
    };
    let skin = match dotwork_schema::skin::Skin::from_json(&raw) {
        Ok(skin) => skin,
        Err(error) => return finish(fields, vec![format!("{SKIN_FILE}: {error}")], Vec::new()),
    };
    fields.insert("name".to_string(), Value::from(skin.name.clone()));
    let mut problems = skin.validate().problems;
    let warnings = match dotwork_schema::skin_warnings_json(&raw) {
        Ok(warnings) => warnings,
        Err(error) => {
            problems.push(format!("{SKIN_FILE}: {error}"));
            Vec::new()
        }
    };
    if problems.is_empty() {
        if let Err(error) = dotwork_schema::bundle_skin_from_json(&raw) {
            problems.push(format!("{SKIN_FILE}: {error}"));
        }
    }
    finish(fields, problems, warnings)
}
