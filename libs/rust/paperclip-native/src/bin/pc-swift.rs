//! CLI compiler from Paperclip (`.pc`) to Apple Swift 6 + SwiftUI (`pc-swift`).
//!
//! Usage:
//!   pc-swift [--out <path>] [--check <path>] [--skip-validate] <file.pc>

use std::path::PathBuf;
use std::process::ExitCode;

use paperclip_native::cli::{emit_or_check, load_and_validate};
use paperclip_native::compile_swiftui;

const USAGE: &str = "Usage: pc-swift [--out <path>] [--check <path>] [--skip-validate] <file.pc>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out_path: Option<PathBuf> = None;
    let mut check_path: Option<PathBuf> = None;
    let mut skip_validate = false;
    let mut input: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pc-swift: --out requires a file path");
                    return ExitCode::from(2);
                };
                out_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--check" | "-c" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pc-swift: --check requires a file path");
                    return ExitCode::from(2);
                };
                check_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--skip-validate" => {
                skip_validate = true;
                i += 1;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("pc-swift: unknown flag `{other}`");
                return ExitCode::from(2);
            }
            path => {
                if input.is_some() {
                    eprintln!("pc-swift: unexpected extra positional argument `{path}`");
                    return ExitCode::from(2);
                }
                input = Some(PathBuf::from(path));
                i += 1;
            }
        }
    }

    let Some(entry) = input else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };

    let graph = match load_and_validate("pc-swift", &entry, skip_validate) {
        Ok(g) => g,
        Err(code) => return code,
    };

    let compiled = match compile_swiftui(&graph) {
        Ok(out) => out,
        Err(e) => {
            eprintln!("pc-swift: {e}");
            return ExitCode::from(1);
        }
    };

    let regen_hint = format!(
        "pc-swift --out {} {}",
        check_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<out.swift>".to_string()),
        entry.display()
    );
    emit_or_check(
        "pc-swift",
        &compiled.swift,
        out_path.as_ref(),
        check_path.as_ref(),
        &regen_hint,
    )
}
