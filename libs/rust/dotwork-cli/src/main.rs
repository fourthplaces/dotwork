//! `layerthing` (alias `dotwork`): the command line over the Rust editor core.
//!
//! Phase 1 answers what needs no running app and no renderer: `commands [--json]` from the unified
//! catalog and `check <look folder>` from dotwork-schema. `call` (the Unix socket client and app
//! launch), `render` (wgpu), `export` (dotwork-export) and `mcp` (stdio JSON-RPC) are Phase 3 and
//! say so with the usage exit code. Exit codes are the Swift CLI's: 0 done, 1 the command failed (or
//! check found problems), 2 usage, 3 the app isn't running, 4 no answer in time, 5 connection broken.
//! stdout carries only results; everything else goes to stderr.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use dotwork_studio::catalog;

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
        eprintln!("Usage: layerthing check <look folder>");
        return exit::USAGE;
    };
    let result = dotwork_schema::look_check(Path::new(folder));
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
