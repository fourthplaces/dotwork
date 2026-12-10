//! `pc-gpui` CLI — compile Paperclip (`.pc`) files to GPUI 0.3 Rust (`RenderOnce`) modules.
//!
//! Usage:
//!   pc-gpui <input.pc> --out <output.rs> [--tokens-type super::tokens::Tokens]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;

use paperclip::semantic::PcGraph;
use paperclip_gpui::{compile_gpui_with_options, GpuiOptions};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!("Usage: pc-gpui <input.pc> --out <output.rs> [--tokens-type <rust::path>]");
        process::exit(if args.is_empty() { 2 } else { 0 });
    }

    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut options = GpuiOptions::default();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                i += 1;
                output = args.get(i).map(PathBuf::from);
            }
            "--tokens-type" => {
                i += 1;
                if let Some(t) = args.get(i) {
                    options.tokens_type = t.clone();
                }
            }
            "--tokens-struct" => {
                i += 1;
                if let Some(s) = args.get(i) {
                    options.emit_tokens_struct = s.clone();
                }
            }
            arg if !arg.starts_with('-') && input.is_none() => {
                input = Some(PathBuf::from(arg));
            }
            other => {
                eprintln!("pc-gpui: unknown argument: {other}");
                process::exit(2);
            }
        }
        i += 1;
    }

    let Some(in_path) = input else {
        eprintln!("pc-gpui: missing <input.pc>");
        process::exit(2);
    };

    let graph = match PcGraph::load_fs(&in_path) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("pc-gpui: failed to load {}: {e}", in_path.display());
            process::exit(1);
        }
    };

    let compiled = match compile_gpui_with_options(&graph, &options) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("pc-gpui: compile failed for {}: {e}", in_path.display());
            process::exit(1);
        }
    };

    if let Some(out_path) = output {
        if let Some(parent) = out_path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("pc-gpui: failed to create {}: {e}", parent.display());
                process::exit(1);
            }
        }
        if let Err(e) = fs::write(&out_path, &compiled.rust) {
            eprintln!("pc-gpui: failed to write {}: {e}", out_path.display());
            process::exit(1);
        }
        eprintln!(
            "pc-gpui: {} -> {} ({} tokens, {} components, {} svgs)",
            in_path.display(),
            out_path.display(),
            compiled.emitted_tokens.len(),
            compiled.emitted_components.len(),
            compiled.embedded_svg_count
        );
    } else {
        print!("{}", compiled.rust);
    }
}
