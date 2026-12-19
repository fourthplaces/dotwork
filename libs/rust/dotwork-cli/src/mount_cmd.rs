//! `dotwork mount <file.pcm>` — Standalone Paperclip Mount compiler CLI.
//!
//! Compiles a `.pcm` file against `ui.manifest.v1` and `machine.manifest.v1` JSON manifests,
//! emitting BOTH:
//! - Target mount code (`<stem>.mount.tsx` for `--target react` or `<stem>.mount.dom.ts` for `--target dom`)
//! - Canonical `<Component>.<target>.binding.evidence.v1.json` with SHA-256 provenance over `.pcm`
//!   and every supplied manifest for Air Rail (`rail check --binding ... --require-binding-evidence`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use paperclip_mount::{
    compile_pcm_verified_with_loader, render_binding_evidence_json, ImportLoadError,
    ManifestSource, PcmSource, TargetKind,
};

use crate::exit;

const MOUNT_USAGE: &str = "\
Usage:
  dotwork mount <file.pcm> [--ui <ui.manifest.v1.json>]* [--machine <machine.manifest.v1.json>]* [--target react|dom] [--dom-runtime-import <spec>] [--workspace-root <dir>] [--out <dir>]

Options:
  --ui <path>                  Path to a ui.manifest.v1 JSON file (repeatable)
  --machine <path>             Path to a machine.manifest.v1 JSON file (repeatable)
  --target <kind>              Output target: react (default) | dom
  --dom-runtime-import <spec>  Import shared DOM runtime helpers from <spec> (for --target dom)
  --workspace-root <dir>       Workspace root boundary for relative .pcm imports (default: cwd or root .pcm parent)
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

fn path_to_posix_rel(rel: &Path) -> Result<String, String> {
    let mut segs = Vec::new();
    for comp in rel.components() {
        match comp {
            std::path::Component::Normal(os) => {
                let s = os
                    .to_str()
                    .ok_or_else(|| format!("non-UTF-8 path segment in '{}'", rel.display()))?;
                segs.push(s);
            }
            std::path::Component::CurDir => {}
            _ => {
                return Err(format!(
                    "unexpected non-relative component in '{}'",
                    rel.display()
                ));
            }
        }
    }
    if segs.is_empty() {
        return Err(format!("empty relative path '{}'", rel.display()));
    }
    Ok(segs.join("/"))
}

fn load_pcm_import_confined(
    target_rel: &str,
    canon_ws_root: &Path,
    use_abs_provenance: bool,
) -> Result<PcmSource, ImportLoadError> {
    let candidate = canon_ws_root.join(target_rel);
    let canon_target = fs::canonicalize(&candidate).map_err(|e| {
        ImportLoadError::NotFound(format!("failed to resolve import '{target_rel}': {e}"))
    })?;
    if !canon_target.starts_with(canon_ws_root) {
        return Err(ImportLoadError::Escape(format!(
            "import '{target_rel}' escapes workspace root '{}' via symlink ('{}')",
            canon_ws_root.display(),
            canon_target.display()
        )));
    }
    if !canon_target.is_file() {
        return Err(ImportLoadError::NotFound(format!(
            "import '{target_rel}' is not a regular file"
        )));
    }
    let bytes = fs::read(&canon_target).map_err(|e| {
        ImportLoadError::NotFound(format!("failed to read import '{target_rel}': {e}"))
    })?;
    let src = String::from_utf8(bytes).map_err(|e| {
        ImportLoadError::NotFound(format!("import '{target_rel}' is not valid UTF-8: {e}"))
    })?;
    let canon_id = canon_target.to_string_lossy().into_owned();
    let prov_path = if use_abs_provenance {
        canon_id.clone()
    } else {
        target_rel.to_string()
    };
    Ok(PcmSource::with_provenance_and_canonical(
        target_rel, prov_path, canon_id, src,
    ))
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
    let mut workspace_root_arg: Option<PathBuf> = None;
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
            "--workspace-root" => {
                let Some(d) = args.get(i + 1) else {
                    eprintln!("dotwork mount: --workspace-root requires a directory");
                    return exit::USAGE;
                };
                workspace_root_arg = Some(PathBuf::from(d));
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

    let canon_root_pcm = match fs::canonicalize(&pcm_path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!(
                "dotwork mount: failed to canonicalize '{}': {e}",
                pcm_path.display()
            );
            return exit::COMMAND_ERROR;
        }
    };
    let canon_ws_root = if let Some(ref ws_dir) = workspace_root_arg {
        match fs::canonicalize(ws_dir) {
            Ok(p) => p,
            Err(e) => {
                eprintln!(
                    "dotwork mount: failed to resolve --workspace-root '{}': {e}",
                    ws_dir.display()
                );
                return exit::USAGE;
            }
        }
    } else {
        let cwd_canon = std::env::current_dir().and_then(fs::canonicalize).ok();
        if let Some(cwd) = cwd_canon.filter(|c| canon_root_pcm.starts_with(c)) {
            cwd
        } else {
            match canon_root_pcm.parent() {
                Some(parent) => parent.to_path_buf(),
                None => {
                    eprintln!(
                        "dotwork mount: cannot determine workspace root for '{}'",
                        pcm_path.display()
                    );
                    return exit::COMMAND_ERROR;
                }
            }
        }
    };
    if !canon_root_pcm.starts_with(&canon_ws_root) {
        eprintln!(
            "dotwork mount: [PCM-IMPORT-ESCAPE] root .pcm '{}' is outside workspace root '{}'",
            canon_root_pcm.display(),
            canon_ws_root.display()
        );
        return exit::COMMAND_ERROR;
    }
    let root_rel = match canon_root_pcm
        .strip_prefix(&canon_ws_root)
        .map_err(|e| e.to_string())
        .and_then(path_to_posix_rel)
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("dotwork mount: failed to normalize root .pcm path: {e}");
            return exit::COMMAND_ERROR;
        }
    };
    let root_source = PcmSource::with_provenance_and_canonical(
        root_rel,
        pcm_path.to_string_lossy().into_owned(),
        canon_root_pcm.to_string_lossy().into_owned(),
        pcm_src,
    );
    let use_abs_provenance = pcm_path.is_absolute();
    let mut compiled = match compile_pcm_verified_with_loader(
        &root_source,
        |target_rel| load_pcm_import_confined(target_rel, &canon_ws_root, use_abs_provenance),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cli_multifile_submount_emits_provenance_and_blocks_symlink_and_parent_escapes() {
        let base = std::env::temp_dir().join(format!(
            "dotwork_mount_cli_multifile_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let ws = base.join("ws");
        let outside = base.join("outside");
        let out_dir = base.join("out");
        fs::create_dir_all(ws.join("mounts/zen")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(&out_dir).unwrap();

        let ui_path = ws.join("ui.manifest.v1.json");
        let mach_path = ws.join("shell.manifest.v1.json");
        fs::write(
            &ui_path,
            serde_json::to_vec_pretty(&json!({
                "schema": "ui.manifest.v1",
                "components": {
                    "ZenWindow": {
                        "ports": {
                            "title": { "kind": "prop" },
                            "chatSlot": { "kind": "slot" }
                        }
                    },
                    "ZenChatColumn": {
                        "ports": {
                            "isWorking": { "kind": "variant" },
                            "sendClicked": { "kind": "signal", "params": {}, "required": true }
                        }
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            &mach_path,
            serde_json::to_vec_pretty(&json!({
                "schema": "machine.manifest.v1",
                "context": "zenShell",
                "machines": { "shell": {} },
                "views": { "ui": { "fields": { "title": "string", "isWorking": "bool" } } },
                "in_facts": [{ "name": "composerSubmitted", "fields": {}, "privileged": false }]
            }))
            .unwrap(),
        )
        .unwrap();

        let root_pcm = ws.join("mounts/zen.pcm");
        let chat_pcm = ws.join("mounts/zen/chat.pcm");
        fs::write(
            &root_pcm,
            "import \"./zen/chat.pcm\" as ChatPanel\n\
             mount ZenWindow to zenShell.shell {\n\
               bind zenShell.ui.*\n\
               mount ChatPanel at chatSlot\n\
             }\n",
        )
        .unwrap();
        fs::write(
            &chat_pcm,
            "submount ChatPanel: ZenChatColumn {\n\
               bind zenShell.ui.*\n\
               on sendClicked -> zenShell.composerSubmitted\n\
             }\n",
        )
        .unwrap();

        // 1. Valid multi-file compile succeeds and hashes BOTH root and imported fragment!
        let rc = run_mount_cli(&[
            root_pcm.to_string_lossy().into_owned(),
            "--ui".into(),
            ui_path.to_string_lossy().into_owned(),
            "--machine".into(),
            mach_path.to_string_lossy().into_owned(),
            "--target".into(),
            "dom".into(),
            "--workspace-root".into(),
            ws.to_string_lossy().into_owned(),
            "--out".into(),
            out_dir.to_string_lossy().into_owned(),
        ]);
        assert_eq!(rc, exit::DONE);
        let ev_text = fs::read_to_string(out_dir.join("ZenWindow.dom.binding.evidence.v1.json"))
            .expect("evidence written");
        let ev: serde_json::Value = serde_json::from_str(&ev_text).unwrap();
        assert!(
            ev["source"]
                .as_str()
                .map(|s| s.ends_with("mounts/zen.pcm"))
                .unwrap_or(false),
            "expected owning `source` ending in mounts/zen.pcm: {ev_text}"
        );
        let inputs = ev["provenance"]["inputs"].as_array().unwrap();
        let has_chat_import = inputs.iter().any(|inp| {
            inp["path"]
                .as_str()
                .map(|p| p.ends_with("mounts/zen/chat.pcm"))
                .unwrap_or(false)
                && inp.get("role").is_none()
                && inp["sha256"]
                    .as_str()
                    .map(|s| s.starts_with("sha256:"))
                    .unwrap_or(false)
        });
        assert!(has_chat_import, "missing imported chat.pcm provenance: {ev_text}");

        // 2. `..` traversal escaping workspace root -> rejected!
        let escape_pcm = ws.join("mounts/escape.pcm");
        fs::write(outside.join("secret.pcm"), "submount Secret: ZenChatColumn { bind zenShell.ui.* }\n")
            .unwrap();
        fs::write(
            &escape_pcm,
            "import \"../../outside/secret.pcm\" as Secret\n\
             mount ZenWindow to zenShell.shell { mount Secret at chatSlot }\n",
        )
        .unwrap();
        let rc_escape = run_mount_cli(&[
            escape_pcm.to_string_lossy().into_owned(),
            "--ui".into(),
            ui_path.to_string_lossy().into_owned(),
            "--machine".into(),
            mach_path.to_string_lossy().into_owned(),
            "--target".into(),
            "dom".into(),
            "--workspace-root".into(),
            ws.to_string_lossy().into_owned(),
            "--out".into(),
            out_dir.to_string_lossy().into_owned(),
        ]);
        assert_ne!(rc_escape, exit::DONE, ".. escape must fail");

        // 3. Symlink escape pointing outside workspace root -> rejected!
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let sym_file = ws.join("mounts/zen/evil_sym.pcm");
            symlink(outside.join("secret.pcm"), &sym_file).unwrap();
            let sym_root = ws.join("mounts/sym_root.pcm");
            fs::write(
                &sym_root,
                "import \"./zen/evil_sym.pcm\" as Secret\n\
                 mount ZenWindow to zenShell.shell { mount Secret at chatSlot }\n",
            )
            .unwrap();
            let rc_sym = run_mount_cli(&[
                sym_root.to_string_lossy().into_owned(),
                "--ui".into(),
                ui_path.to_string_lossy().into_owned(),
                "--machine".into(),
                mach_path.to_string_lossy().into_owned(),
                "--target".into(),
                "dom".into(),
                "--workspace-root".into(),
                ws.to_string_lossy().into_owned(),
                "--out".into(),
                out_dir.to_string_lossy().into_owned(),
            ]);
            assert_ne!(rc_sym, exit::DONE, "symlink file escape must fail");

            let sym_dir = ws.join("mounts/zen/evil_dir");
            symlink(&outside, &sym_dir).unwrap();
            let sym_dir_root = ws.join("mounts/sym_dir_root.pcm");
            fs::write(
                &sym_dir_root,
                "import \"./zen/evil_dir/secret.pcm\" as Secret\n\
                 mount ZenWindow to zenShell.shell { mount Secret at chatSlot }\n",
            )
            .unwrap();
            let rc_sym_dir = run_mount_cli(&[
                sym_dir_root.to_string_lossy().into_owned(),
                "--ui".into(),
                ui_path.to_string_lossy().into_owned(),
                "--machine".into(),
                mach_path.to_string_lossy().into_owned(),
                "--target".into(),
                "dom".into(),
                "--workspace-root".into(),
                ws.to_string_lossy().into_owned(),
                "--out".into(),
                out_dir.to_string_lossy().into_owned(),
            ]);
            assert_ne!(rc_sym_dir, exit::DONE, "symlink directory escape must fail");

            // Symlink-aliased cycle inside workspace root -> rejected!
            let cyc_a = ws.join("mounts/zen/cyc_a.pcm");
            let cyc_link = ws.join("mounts/zen/cyc_alias.pcm");
            symlink(&cyc_a, &cyc_link).unwrap();
            fs::write(
                &cyc_a,
                "import \"./cyc_alias.pcm\" as Alias\n\
                 mount ZenWindow to zenShell.shell { mount Alias at chatSlot }\n",
            )
            .unwrap();
            let rc_cyc = run_mount_cli(&[
                cyc_a.to_string_lossy().into_owned(),
                "--ui".into(),
                ui_path.to_string_lossy().into_owned(),
                "--machine".into(),
                mach_path.to_string_lossy().into_owned(),
                "--target".into(),
                "dom".into(),
                "--workspace-root".into(),
                ws.to_string_lossy().into_owned(),
                "--out".into(),
                out_dir.to_string_lossy().into_owned(),
            ]);
            assert_ne!(rc_cyc, exit::DONE, "symlink-aliased cycle must fail");

            // Same-workspace symlink alias pointing to already-imported chat.pcm deduplicates
            // canonical provenance path (no duplicate `provenance.inputs` entries)!
            let chat_alias = ws.join("mounts/zen/chat_alias.pcm");
            symlink(&chat_pcm, &chat_alias).unwrap();
            let dedup_root = ws.join("mounts/dedup_root.pcm");
            fs::write(
                &dedup_root,
                "import \"./zen/chat.pcm\" as ChatPanel\n\
                 import \"./zen/chat_alias.pcm\" as ChatPanelAlias\n\
                 mount ZenWindow to zenShell.shell {\n\
                   bind zenShell.ui.*\n\
                   mount ChatPanel at chatSlot\n\
                 }\n",
            )
            .unwrap();
            let dedup_out = base.join("out_dedup");
            fs::create_dir_all(&dedup_out).unwrap();
            let rc_dedup = run_mount_cli(&[
                dedup_root.to_string_lossy().into_owned(),
                "--ui".into(),
                ui_path.to_string_lossy().into_owned(),
                "--machine".into(),
                mach_path.to_string_lossy().into_owned(),
                "--target".into(),
                "dom".into(),
                "--workspace-root".into(),
                ws.to_string_lossy().into_owned(),
                "--out".into(),
                dedup_out.to_string_lossy().into_owned(),
            ]);
            assert_eq!(rc_dedup, exit::DONE, "same-workspace symlink alias should compile");
            let dedup_ev_text =
                fs::read_to_string(dedup_out.join("ZenWindow.dom.binding.evidence.v1.json"))
                    .unwrap();
            let dedup_ev: serde_json::Value = serde_json::from_str(&dedup_ev_text).unwrap();
            let chat_entries: Vec<&serde_json::Value> = dedup_ev["provenance"]["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|inp| {
                    inp["path"]
                        .as_str()
                        .map(|p| p.ends_with("mounts/zen/chat.pcm"))
                        .unwrap_or(false)
                })
                .collect();
            assert_eq!(
                chat_entries.len(),
                1,
                "duplicate canonical provenance entry for symlinked fragment:\n{dedup_ev_text}"
            );
        }

        let _ = fs::remove_dir_all(&base);
    }
}
