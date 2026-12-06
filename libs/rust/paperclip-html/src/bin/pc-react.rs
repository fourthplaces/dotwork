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

/// Lightweight discovery of `[paperclip]` `dirs`, `entries`, and `emit_dts` from the nearest
/// `dotwork.toml` when `pc-react` is invoked with no explicit file or `--dir` arguments.
fn discover_from_project_config() -> Option<(PathBuf, Vec<String>, Vec<String>, bool)> {
    let mut dir = env::current_dir().ok()?;
    let config_path = loop {
        let candidate = dir.join("dotwork.toml");
        if candidate.is_file() {
            break candidate;
        }
        if !dir.pop() {
            return None;
        }
    };
    let root = config_path.parent()?.to_path_buf();
    let text = fs::read_to_string(&config_path).ok()?;

    let mut in_paperclip = false;
    let mut dirs = Vec::new();
    let mut entries = Vec::new();
    let mut emit_dts = false;
    let lines: Vec<&str> = text.lines().collect();
    let mut idx = 0;

    while idx < lines.len() {
        let cleaned = strip_toml_comment(lines[idx]).trim();
        if cleaned.is_empty() {
            idx += 1;
            continue;
        }
        if cleaned.starts_with('[') && cleaned.ends_with(']') && !cleaned.starts_with("[[") {
            let section = cleaned[1..cleaned.len() - 1].trim();
            in_paperclip = section == "paperclip";
            idx += 1;
            continue;
        }
        if in_paperclip {
            if let Some((k, v)) = cleaned.split_once('=') {
                let key = k.trim();
                let mut val = v.trim().to_string();
                if val.starts_with('[') {
                    while !val.contains(']') && idx + 1 < lines.len() {
                        idx += 1;
                        let part = strip_toml_comment(lines[idx]).trim();
                        if !part.is_empty() {
                            val.push(' ');
                            val.push_str(part);
                        }
                    }
                    let items = parse_toml_string_array(&val);
                    match key {
                        "dirs" => dirs = items,
                        "entries" => entries = items,
                        _ => {}
                    }
                } else if key == "emit_dts" {
                    emit_dts = val == "true";
                }
            }
        }
        idx += 1;
    }

    Some((root, dirs, entries, emit_dts))
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_toml_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or("");
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    for ch in inner.chars() {
        match in_quote {
            Some('"') => {
                if escaped {
                    cur.push(ch);
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    out.push(std::mem::take(&mut cur));
                    in_quote = None;
                } else {
                    cur.push(ch);
                }
            }
            Some('\'') => {
                if ch == '\'' {
                    out.push(std::mem::take(&mut cur));
                    in_quote = None;
                } else {
                    cur.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    in_quote = Some(ch);
                }
            }
            _ => {}
        }
    }
    out
}

fn d_pc_ts_path(path_str: &str) -> Option<String> {
    path_str
        .strip_suffix(".pc")
        .map(|stem| format!("{stem}.d.pc.ts"))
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
        if let Some((root, dirs, entries, cfg_emit_dts)) = discover_from_project_config() {
            if cfg_emit_dts {
                emit_dts = true;
            }
            for dir in dirs {
                let resolved = root.join(&dir);
                let mut found = Vec::new();
                if let Err(e) = collect_pc_files(&resolved, &mut found) {
                    eprintln!("pc-react: {e}");
                    std::process::exit(1);
                }
                for p in found {
                    files.push(p.to_string_lossy().into_owned());
                }
            }
            for entry in entries {
                let resolved = root.join(&entry);
                files.push(resolved.to_string_lossy().into_owned());
            }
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
            // Also emit `<stem>.d.pc.ts` for TypeScript 5+ `allowArbitraryExtensions`
            // so `import { Foo } from "./Foo.pc"` gets exact strongly-typed exports.
            if let Some(arb_path) = d_pc_ts_path(&path_str) {
                let arb_content = format!("export * from \"./{file_name}.tsx\";\n");
                let (arb_ok, _) = check_or_write_if_changed(&arb_path, &arb_content, check_only)
                    .unwrap_or_else(|e| {
                        eprintln!("pc-react: {e}");
                        std::process::exit(1);
                    });
                if !arb_ok {
                    drifted.push(arb_path);
                }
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
