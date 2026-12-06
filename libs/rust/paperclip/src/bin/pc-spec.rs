//! Thin CLI generator for the compact Paperclip v2 (`.pc`) language card (`pc-spec`).
//!
//! Usage:
//!   pc-spec [--out <path>] [--check <path>]

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use paperclip::render_language_card;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out_path: Option<PathBuf> = None;
    let mut check_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pc-spec: --out requires a file path");
                    return ExitCode::from(2);
                };
                out_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--check" | "-c" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("pc-spec: --check requires a file path");
                    return ExitCode::from(2);
                };
                check_path = Some(PathBuf::from(val));
                i += 2;
            }
            "-h" | "--help" => {
                println!("Usage: pc-spec [--out <path>] [--check <path>]");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("pc-spec: unknown argument `{other}`");
                return ExitCode::from(2);
            }
        }
    }

    let rendered = render_language_card();

    if let Some(target) = check_path {
        let existing = match fs::read_to_string(&target) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("pc-spec: failed to read {}: {e}", target.display());
                return ExitCode::from(1);
            }
        };
        if existing != rendered {
            eprintln!(
                "pc-spec: {} is out of date. Regenerate with `pc-spec --out {}`.",
                target.display(),
                target.display()
            );
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }

    if let Some(dest) = out_path {
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        if let Err(e) = fs::write(&dest, rendered) {
            eprintln!("pc-spec: failed to write {}: {e}", dest.display());
            return ExitCode::from(1);
        }
    } else {
        print!("{rendered}");
    }

    ExitCode::SUCCESS
}
