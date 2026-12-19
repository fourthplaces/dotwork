//! `dotwork mount <file.pcm>` — Standalone Paperclip Mount compiler CLI.
//!
//! Compiles a `.pcm` file against `ui.manifest.v1` and `machine.manifest.v1` JSON manifests,
//! emitting BOTH:
//! - Target mount code (`<stem>.mount.tsx` for `--target react` or `<stem>.mount.dom.ts` for `--target dom`)
//! - Canonical `<Component>.<target>.binding.evidence.v1.json` with SHA-256 provenance over `.pcm`
//!   and every supplied manifest for Air Rail (`rail check --binding ... --require-binding-evidence`).

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use paperclip_mount::{
    compile_pcm_verified_with_runtime, render_binding_evidence_json, ManifestSource, TargetKind,
};

use crate::exit;

const MOUNT_USAGE: &str = "\
Usage:
  dotwork mount <file.pcm> [--ui <ui.manifest.v1.json>]* [--machine <machine.manifest.v1.json>]* [--target react|dom] [--dom-runtime-import <spec>] [--out <dir>]

Options:
  --ui <path>                  Path to a ui.manifest.v1 JSON file (repeatable)
  --machine <path>             Path to a machine.manifest.v1 JSON file (repeatable)
  --target <kind>              Output target: react (default) | dom
  --dom-runtime-import <spec>  Import shared DOM runtime helpers from <spec> (for --target dom)
  --out <dir>                  Output directory for generated mounts & binding.evidence.v1 JSON (default: .)
";

/// Stages all output files to temporary sibling paths first, backs up any existing destination
/// files before replacing them, and commits atomically per file. If any step fails, restores
/// every backed-up destination file and removes newly created/staged files so existing outputs
/// are never left inconsistent or deleted!
fn commit_files_batch(files: &[(PathBuf, String)]) -> Result<(), String> {
    let pid = std::process::id();
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(files.len());
    for (idx, (dest, content)) in files.iter().enumerate() {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create dir '{}': {e}", parent.display()))?;
        }
        let tmp = dest.with_extension(format!("tmp.{pid}.{idx}"));
        let bak = dest.with_extension(format!("bak.{pid}.{idx}"));
        let mut f = match fs::File::create(&tmp) {
            Ok(f) => f,
            Err(e) => {
                for (t, _, _) in &staged {
                    let _ = fs::remove_file(t);
                }
                return Err(format!("failed to create '{}': {e}", tmp.display()));
            }
        };
        if let Err(e) = f.write_all(content.as_bytes()).and_then(|_| f.sync_all()) {
            let _ = fs::remove_file(&tmp);
            for (t, _, _) in &staged {
                let _ = fs::remove_file(t);
            }
            return Err(format!("failed to write '{}': {e}", dest.display()));
        }
        staged.push((tmp, dest.clone(), bak));
    }

    // Move existing destinations to recoverable backups, then commit staged files.
    let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut committed: Vec<(PathBuf, bool)> = Vec::new();
    let rollback = |staged: &[(PathBuf, PathBuf, PathBuf)],
                    committed: &[(PathBuf, bool)],
                    backups: &[(PathBuf, PathBuf)]|
     -> Vec<String> {
        let mut errs = Vec::new();
        for (dest, had_backup) in committed {
            if !*had_backup {
                if let Err(e) = fs::remove_file(dest) {
                    errs.push(format!("rollback remove '{}': {e}", dest.display()));
                }
            }
        }
        for (bak, dest) in backups.iter().rev() {
            if let Err(e) = fs::rename(bak, dest) {
                errs.push(format!(
                    "rollback restore '{}' -> '{}': {e}",
                    bak.display(),
                    dest.display()
                ));
            }
        }
        for (tmp, _, _) in staged {
            let _ = fs::remove_file(tmp);
        }
        errs
    };

    for (tmp, dest, bak) in &staged {
        let had_backup = if dest.exists() {
            if let Err(e) = fs::rename(dest, bak) {
                let rb = rollback(&staged, &committed, &backups);
                let extra = if rb.is_empty() {
                    String::new()
                } else {
                    format!(" (rollback errors: {})", rb.join("; "))
                };
                return Err(format!(
                    "failed to back up '{}': {e}{extra}",
                    dest.display()
                ));
            }
            backups.push((bak.clone(), dest.clone()));
            true
        } else {
            false
        };
        if let Err(e) = fs::rename(tmp, dest) {
            let rb = rollback(&staged, &committed, &backups);
            let extra = if rb.is_empty() {
                String::new()
            } else {
                format!(" (rollback errors: {})", rb.join("; "))
            };
            return Err(format!("failed to commit '{}': {e}{extra}", dest.display()));
        }
        committed.push((dest.clone(), had_backup));
    }

    for (bak, _) in &backups {
        let _ = fs::remove_file(bak);
    }
    Ok(())
}

pub fn run_mount_cli(args: &[String]) -> u8 {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{MOUNT_USAGE}");
        return exit::DONE;
    }

    let mut pcm_path: Option<PathBuf> = None;
    let mut ui_paths: Vec<PathBuf> = Vec::new();
    let mut machine_paths: Vec<PathBuf> = Vec::new();
    let mut target = TargetKind::React;
    let mut dom_runtime_import: Option<String> = None;
    let mut out_dir = PathBuf::from(".");

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--ui" => {
                let Some(p) = args.get(i + 1) else {
                    eprintln!("dotwork mount: --ui requires a path");
                    return exit::USAGE;
                };
                ui_paths.push(PathBuf::from(p));
                i += 2;
            }
            "--machine" => {
                let Some(p) = args.get(i + 1) else {
                    eprintln!("dotwork mount: --machine requires a path");
                    return exit::USAGE;
                };
                machine_paths.push(PathBuf::from(p));
                i += 2;
            }
            "--target" => {
                let Some(t) = args.get(i + 1) else {
                    eprintln!("dotwork mount: --target requires 'react' or 'dom'");
                    return exit::USAGE;
                };
                target = match t.as_str() {
                    "react" => TargetKind::React,
                    "dom" => TargetKind::Dom,
                    other => {
                        eprintln!(
                            "dotwork mount: unsupported target '{other}' (expected 'react' or 'dom')"
                        );
                        return exit::USAGE;
                    }
                };
                i += 2;
            }
            "--dom-runtime-import" => {
                let Some(spec) = args.get(i + 1) else {
                    eprintln!("dotwork mount: --dom-runtime-import requires a module specifier");
                    return exit::USAGE;
                };
                dom_runtime_import = Some(spec.clone());
                i += 2;
            }
            "--out" => {
                let Some(d) = args.get(i + 1) else {
                    eprintln!("dotwork mount: --out requires a directory");
                    return exit::USAGE;
                };
                out_dir = PathBuf::from(d);
                i += 2;
            }
            other if other.starts_with("--") => {
                eprintln!("dotwork mount: unknown flag '{other}'");
                return exit::USAGE;
            }
            other => {
                if pcm_path.is_some() {
                    eprintln!("dotwork mount: unexpected extra positional argument '{other}'");
                    return exit::USAGE;
                }
                pcm_path = Some(PathBuf::from(other));
                i += 1;
            }
        }
    }

    let Some(pcm_path) = pcm_path else {
        eprintln!("dotwork mount: missing <file.pcm>\n{MOUNT_USAGE}");
        return exit::USAGE;
    };

    let pcm_bytes = match fs::read(&pcm_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!(
                "dotwork mount: failed to read '{}': {e}",
                pcm_path.display()
            );
            return exit::USAGE;
        }
    };
    let pcm_src = match String::from_utf8(pcm_bytes) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "dotwork mount: '{}' is not valid UTF-8: {e}",
                pcm_path.display()
            );
            return exit::USAGE;
        }
    };

    let mut ui_sources: Vec<ManifestSource> = Vec::with_capacity(ui_paths.len());
    for p in &ui_paths {
        let bytes = match fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("dotwork mount: failed to read --ui '{}': {e}", p.display());
                return exit::USAGE;
            }
        };
        ui_sources.push(ManifestSource::new(p.to_string_lossy().into_owned(), bytes));
    }

    let mut machine_sources: Vec<ManifestSource> = Vec::with_capacity(machine_paths.len());
    for p in &machine_paths {
        let bytes = match fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                eprintln!(
                    "dotwork mount: failed to read --machine '{}': {e}",
                    p.display()
                );
                return exit::USAGE;
            }
        };
        machine_sources.push(ManifestSource::new(p.to_string_lossy().into_owned(), bytes));
    }

    let mut compiled = match compile_pcm_verified_with_runtime(
        &pcm_src,
        &pcm_path.to_string_lossy(),
        &ui_sources,
        &machine_sources,
        target,
        dom_runtime_import.as_deref(),
    ) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("dotwork mount: {e}");
            return exit::COMMAND_ERROR;
        }
    };

    let stem = pcm_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("mounts");
    let ext = match target {
        TargetKind::React => "mount.tsx",
        TargetKind::Dom => "mount.dom.ts",
    };
    let code_dest = out_dir.join(format!("{stem}.{ext}"));
    compiled.record_output_provenance(code_dest.to_string_lossy().into_owned());
    let mut batch: Vec<(PathBuf, String)> = Vec::with_capacity(1 + compiled.evidences.len());
    batch.push((code_dest.clone(), compiled.code));

    for ev in &compiled.evidences {
        let ev_json = match render_binding_evidence_json(ev) {
            Ok(j) => j,
            Err(e) => {
                eprintln!("dotwork mount: {e}");
                return exit::COMMAND_ERROR;
            }
        };
        let ev_dest = out_dir.join(format!(
            "{}.{}.binding.evidence.v1.json",
            ev.component,
            target.as_str()
        ));
        batch.push((ev_dest, ev_json));
    }

    if let Err(e) = commit_files_batch(&batch) {
        eprintln!("dotwork mount: {e}");
        return exit::COMMAND_ERROR;
    }

    println!(
        "dotwork mount: emitted '{}' and {} binding.evidence.v1 file(s) to '{}'",
        code_dest.display(),
        compiled.evidences.len(),
        out_dir.display()
    );
    exit::DONE
}
