//! CLI compiler from Paperclip (`.pc`) to Apple Swift 6 + SwiftUI (`pc-swift`).
//!
//! Usage:
//!   pc-swift [--out <path>] [--check <path>] [--typecheck] [--skip-validate] <file.pc>

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use paperclip_native::cli::{emit_or_check, load_and_validate};
use paperclip_native::compile_swiftui;

const USAGE: &str =
    "Usage: pc-swift [--out <path>] [--check <path>] [--typecheck] [--skip-validate] <file.pc>";

fn run_swift6_typecheck(swift_source: &str, entry_label: &str) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err(
            "pc-swift --typecheck requires macOS with the Apple Swift 6 / Xcode CLT toolchain"
                .to_string(),
        );
    }
    let sdk_out = Command::new("xcrun")
        .args(["--show-sdk-path"])
        .output()
        .map_err(|e| format!("failed to run `xcrun --show-sdk-path`: {e}"))?;
    if !sdk_out.status.success() {
        return Err(format!(
            "`xcrun --show-sdk-path` failed: {}",
            String::from_utf8_lossy(&sdk_out.stderr).trim()
        ));
    }
    let sdk = String::from_utf8_lossy(&sdk_out.stdout).trim().to_string();
    let tmp_dir = std::env::temp_dir().join(format!("pc-swift-typecheck-{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("create temp dir {}: {e}", tmp_dir.display()))?;
    let tmp_file = tmp_dir.join("Generated.swift");
    std::fs::write(&tmp_file, swift_source)
        .map_err(|e| format!("write {}: {e}", tmp_file.display()))?;

    let tc = Command::new("swiftc")
        .args([
            "-typecheck",
            "-swift-version",
            "6",
            "-sdk",
            &sdk,
            tmp_file.to_str().unwrap_or("Generated.swift"),
        ])
        .output();
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let out = tc.map_err(|e| format!("failed to execute `swiftc`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Swift 6 typecheck failed for {entry_label}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out_path: Option<PathBuf> = None;
    let mut check_path: Option<PathBuf> = None;
    let mut typecheck = false;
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
            "--typecheck" => {
                typecheck = true;
                i += 1;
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

    if typecheck {
        if let Err(err) = run_swift6_typecheck(&compiled.swift, &entry.display().to_string()) {
            eprintln!("pc-swift: {err}");
            return ExitCode::from(1);
        }
        if out_path.is_none() && check_path.is_none() {
            println!("pc-swift: Swift 6 typecheck passed for {}", entry.display());
            return ExitCode::SUCCESS;
        }
    }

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
