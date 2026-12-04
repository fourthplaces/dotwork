//! `dotwork`: the command line over the Dotwork Rust core.
//!
//! stdout carries only results; everything else goes to stderr.

#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dotwork_schema::skin::{Skin, Validation, SKIN_FILE};
use dotwork_studio::catalog;
use serde_json::{Map, Value};

const USAGE: &str = "\
dotwork: compile, export, check, and drive Dotwork skins and studio sessions.

  dotwork compile <in> [--targets web,ios,android] [--set k=v] [--role r=#hex] [--slot k=v]
                       [--spices <dir>] --out <file.dotwork> [--swift <Art.swift>]
                       [--types <art.d.ts>] [--kotlin <Art.kt>]
                                         Compile a skin or remix a .dotwork bundle
  dotwork commands [--json]              List the commands (--json: the full catalog with params)
  dotwork check <skin or look folder>    Check a skin or look folder without a studio
  dotwork export <in> --target web --to <folder>
                                         Export a standalone web player folder
  dotwork render <in> --out <file.png>   Render a frame to PNG
  dotwork mcp                            Serve MCP on stdin and stdout, one tool per command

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
        Some("commands") => list_commands(rest),
        Some("check") => check(rest),
        Some(name @ ("compile" | "call" | "render" | "export" | "mcp")) => {
            eprintln!("dotwork {name} is not wired yet.");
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
            eprintln!("Usage: dotwork commands [--json]");
            exit::USAGE
        }
    }
}

fn check(arguments: &[String]) -> u8 {
    let [folder] = arguments else {
        eprintln!("Usage: dotwork check <look or skin folder>");
        return exit::USAGE;
    };
    let path = Path::new(folder);
    let result = match skin_file(path) {
        Some(file) => {
            let mut result = skin_check(&file);
            // A folder that also carries look.json keeps its look check.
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

/// `check` of a `dotwork.skin/v1` folder: `{ folder, name?, ok, problems, warnings }`. The file is
/// read strictly and validated once: the validation's problems keep the skin from running as written
/// and its warnings don't fail the check. Only a skin without problems is lowered to the package a
/// `.dotwork` carries, so each problem is reported once.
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
    let skin = match Skin::from_json(&raw) {
        Ok(skin) => skin,
        Err(error) => return finish(fields, vec![format!("{SKIN_FILE}: {error}")], Vec::new()),
    };
    fields.insert("name".to_string(), Value::from(skin.name.clone()));
    let Validation { mut problems, warnings } = skin.validate();
    if problems.is_empty() {
        if let Err(error) = skin.lower() {
            problems.push(format!("{SKIN_FILE}: {error}"));
        }
    }
    finish(fields, problems, warnings)
}
