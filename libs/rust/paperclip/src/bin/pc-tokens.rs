//! Thin CLI wrapper around `paperclip::tokens_export` (`pc-tokens`, issue #17).
//!
//! Usage:
//!   pc-tokens --format json|css|scss|ts|swift [--out <path>] <file.pc>

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use paperclip::{export_tokens, PcGraph, TokenExportFormat};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut format = TokenExportFormat::DtcgJson;
    let mut out_path: Option<PathBuf> = None;
    let mut input: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" | "-f" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pc-tokens: --format requires an argument (json|css|scss|ts|swift)");
                    return ExitCode::from(2);
                };
                match TokenExportFormat::parse(val) {
                    Some(fmt) => format = fmt,
                    None => {
                        eprintln!("pc-tokens: unknown format `{val}` (expected json|css|scss|ts|swift)");
                        return ExitCode::from(2);
                    }
                }
                i += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pc-tokens: --out requires a file path");
                    return ExitCode::from(2);
                };
                out_path = Some(PathBuf::from(val));
                i += 2;
            }
            "-h" | "--help" => {
                println!("Usage: pc-tokens --format json|css|scss|ts|swift [--out <path>] <file.pc>");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("pc-tokens: unknown flag `{other}`");
                return ExitCode::from(2);
            }
            path => {
                input = Some(PathBuf::from(path));
                i += 1;
            }
        }
    }

    let Some(entry) = input else {
        eprintln!("Usage: pc-tokens --format json|css|scss|ts|swift [--out <path>] <file.pc>");
        return ExitCode::from(2);
    };

    let graph = match PcGraph::load_fs(&entry) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("pc-tokens: {e}");
            return ExitCode::from(1);
        }
    };
    let rendered = match export_tokens(&graph, format) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("pc-tokens: {e}");
            return ExitCode::from(1);
        }
    };

    if let Some(dest) = out_path {
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        if let Err(e) = fs::write(&dest, rendered) {
            eprintln!("pc-tokens: failed to write {}: {e}", dest.display());
            return ExitCode::from(1);
        }
    } else {
        print!("{rendered}");
    }
    ExitCode::SUCCESS
}
