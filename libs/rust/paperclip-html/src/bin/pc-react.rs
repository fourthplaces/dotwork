#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use paperclip::semantic::normalize_path;
use paperclip::{FsFileLoader, ParsedDocCache, PcGraph};
use paperclip_html::{emit_react_dts, emit_react_tsx, lower_html_css};
use paperclip_live::content_hash_hex;
use serde::Serialize;

fn collect_pc_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|ent| ent.path()))
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_pc_files(&p, out)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("pc") {
            out.push(p);
        }
    }
    Ok(())
}

/// Write `content` to `path` ONLY when bytes actually differ (preserves file mtime so Vite
/// skips React Fast Refresh / reloads when `.pc.tsx` is byte-identical!).
/// Returns `Ok((matched_or_wrote_ok, actually_changed))`.
fn check_or_write_if_changed(
    path: &str,
    content: &str,
    check_only: bool,
) -> Result<(bool, bool), String> {
    let existing = fs::read_to_string(path).ok();
    let unchanged = existing.as_deref() == Some(content);
    if check_only {
        return Ok((unchanged, !unchanged));
    }
    if unchanged {
        return Ok((true, false));
    }
    fs::write(path, content).map_err(|e| format!("failed to write {path}: {e}"))?;
    Ok((true, true))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CompiledEntryReport {
    file: String,
    tsx_path: String,
    css_path: String,
    tsx_changed: bool,
    css_changed: bool,
    style_hash: String,
    structural_fingerprint: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonReport {
    ok: bool,
    compiled: Vec<CompiledEntryReport>,
}

fn canonical_key(p: &str) -> String {
    let abs = fs::canonicalize(p)
        .map(|pb| pb.to_string_lossy().into_owned())
        .unwrap_or_else(|_| p.to_string());
    normalize_path(&abs)
}

fn main() {
    let mut emit_dts = false;
    let mut check_only = false;
    let mut json_output = false;
    let mut changed_filter: BTreeSet<String> = BTreeSet::new();
    let mut files: Vec<String> = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dts" => emit_dts = true,
            "--check" => check_only = true,
            "--json" => json_output = true,
            "--changed" => {
                let Some(f) = args.next() else {
                    eprintln!("pc-react: --changed requires a .pc file path");
                    std::process::exit(1);
                };
                changed_filter.insert(canonical_key(&f));
            }
            "--dir" => {
                let Some(dir) = args.next() else {
                    eprintln!("pc-react: --dir requires a directory path");
                    std::process::exit(1);
                };
                let mut found = Vec::new();
                if let Err(e) = collect_pc_files(Path::new(&dir), &mut found) {
                    eprintln!("pc-react: {e}");
                    std::process::exit(1);
                }
                for p in found {
                    files.push(p.to_string_lossy().into_owned());
                }
            }
            _ => files.push(arg),
        }
    }
    if files.is_empty() {
        eprintln!(
            "Usage: pc-react [--dts] [--check] [--json] [--changed <file.pc>] [--dir <directory>] [<file.pc> ...]"
        );
        std::process::exit(1);
    }

    let loader = FsFileLoader;
    let mut cache = ParsedDocCache::default();
    let mut drifted = Vec::new();
    let mut reports: Vec<CompiledEntryReport> = Vec::new();

    for path_str in files {
        let graph = PcGraph::load_cached(&path_str, &loader, &mut cache).unwrap_or_else(|e| {
            eprintln!("pc-react: failed to load {path_str}: {e}");
            std::process::exit(1);
        });

        // In incremental `--changed` mode, skip entries that neither equal nor transitively import a changed file.
        if !changed_filter.is_empty() {
            let affected = graph
                .documents
                .keys()
                .any(|doc_path| changed_filter.contains(&canonical_key(doc_path)));
            if !affected {
                continue;
            }
        }

        let lowered = lower_html_css(&graph).unwrap_or_else(|e| {
            eprintln!("pc-react: failed to lower {path_str}: {e}");
            std::process::exit(1);
        });
        let path = Path::new(&path_str);
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("component.pc");
        let css_path = format!("{path_str}.css");
        let tsx_path = format!("{path_str}.tsx");
        let css_import = format!("./{file_name}.css");
        let tsx_content = emit_react_tsx(&lowered, &css_import);

        let (css_ok, css_changed) =
            check_or_write_if_changed(&css_path, &lowered.css, check_only).unwrap_or_else(|e| {
                eprintln!("pc-react: {e}");
                std::process::exit(1);
            });
        if !css_ok {
            drifted.push(css_path.clone());
        }

        let (tsx_ok, tsx_changed) =
            check_or_write_if_changed(&tsx_path, &tsx_content, check_only).unwrap_or_else(|e| {
                eprintln!("pc-react: {e}");
                std::process::exit(1);
            });
        if !tsx_ok {
            drifted.push(tsx_path.clone());
        }

        if emit_dts {
            let dts_path = format!("{path_str}.d.ts");
            let dts_content = emit_react_dts(&lowered);
            let (dts_ok, _) = check_or_write_if_changed(&dts_path, &dts_content, check_only)
                .unwrap_or_else(|e| {
                    eprintln!("pc-react: {e}");
                    std::process::exit(1);
                });
            if !dts_ok {
                drifted.push(dts_path);
            }
        }

        let style_hash = content_hash_hex(lowered.css.as_bytes());
        let structural_fingerprint = content_hash_hex(tsx_content.as_bytes());

        reports.push(CompiledEntryReport {
            file: path_str.clone(),
            tsx_path: tsx_path.clone(),
            css_path: css_path.clone(),
            tsx_changed,
            css_changed,
            style_hash,
            structural_fingerprint,
        });

        if !check_only && !json_output {
            println!("compiled {path_str} -> {tsx_path} + {css_path}");
        }
    }

    if !drifted.is_empty() {
        eprintln!("pc-react: generated files are out of sync with .pc sources:");
        for f in &drifted {
            eprintln!("  - {f}");
        }
        eprintln!("Run `pnpm pc:build` to regenerate.");
        std::process::exit(1);
    }

    if json_output {
        let report = JsonReport {
            ok: true,
            compiled: reports,
        };
        println!(
            "{}",
            serde_json::to_string(&report).unwrap_or_else(|_| "{\"ok\":true,\"compiled\":[]}".into())
        );
    }
}
