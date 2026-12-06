//! Canonical Paperclip `.pc` formatter (`pc-fmt`, issue #14).
//!
//! Usage:
//!   pc-fmt [--check] [--stdout] <file_or_dir>...

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn collect_pc_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("pc") {
            out.push(path.to_path_buf());
        }
        return Ok(());
    }
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .map_err(|e| format!("failed to read dir {}: {e}", path.display()))?
            .filter_map(|r| r.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for entry in entries {
            let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            collect_pc_files(&entry, out)?;
        }
        return Ok(());
    }
    Err(format!("path not found: {}", path.display()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut check_only = false;
    let mut to_stdout = false;
    let mut inputs: Vec<PathBuf> = Vec::new();

    for arg in &args {
        match arg.as_str() {
            "--check" => check_only = true,
            "--stdout" => to_stdout = true,
            "-h" | "--help" => {
                println!("Usage: pc-fmt [--check] [--stdout] <file_or_dir>...");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("pc-fmt: unknown flag `{other}`");
                return ExitCode::from(2);
            }
            path => inputs.push(PathBuf::from(path)),
        }
    }

    if inputs.is_empty() {
        eprintln!("Usage: pc-fmt [--check] [--stdout] <file_or_dir>...");
        return ExitCode::from(2);
    }

    let mut files = Vec::new();
    for input in &inputs {
        if let Err(err) = collect_pc_files(input, &mut files) {
            eprintln!("pc-fmt: {err}");
            return ExitCode::from(1);
        }
    }
    files.sort();
    files.dedup();

    let mut unformatted = 0usize;
    let mut formatted_count = 0usize;

    for file in &files {
        let raw = match fs::read_to_string(file) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("pc-fmt: failed to read {}: {e}", file.display());
                return ExitCode::from(1);
            }
        };
        let path_str = file.to_string_lossy();
        let formatted = match paperclip::format_source(&raw, &path_str) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("pc-fmt: {e}");
                return ExitCode::from(1);
            }
        };
        if to_stdout {
            print!("{formatted}");
            continue;
        }
        if raw != formatted {
            if check_only {
                eprintln!("needs format: {}", file.display());
                unformatted += 1;
            } else {
                if let Err(e) = fs::write(file, formatted) {
                    eprintln!("pc-fmt: failed to write {}: {e}", file.display());
                    return ExitCode::from(1);
                }
                println!("formatted {}", file.display());
                formatted_count += 1;
            }
        }
    }

    if check_only {
        if unformatted > 0 {
            eprintln!("pc-fmt: {unformatted} file(s) need formatting");
            return ExitCode::from(1);
        }
        println!("pc-fmt: {} file(s) cleanly formatted", files.len());
    } else if !to_stdout {
        println!(
            "pc-fmt: checked {} file(s), formatted {}",
            files.len(),
            formatted_count
        );
    }
    ExitCode::SUCCESS
}
