#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use paperclip::semantic::normalize_path;
use paperclip::{
    is_external_or_data_url, AssetPolicy, DotworkProjectConfig, FsAssetResolver, PackageFileLoader,
    ParsedDocCache, PcGraph, TargetEmitConfig,
};
use paperclip_html::{
    emit_html_preview, emit_react_dts, emit_react_tsx, lower_html_css_with_options,
    render_fonts_css, HtmlLowerOptions,
};
use paperclip::live::content_hash_hex;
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
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create dir {}: {e}", parent.display()))?;
        }
    }
    fs::write(path, content).map_err(|e| format!("failed to write {path}: {e}"))?;
    Ok((true, true))
}

fn check_or_write_bytes_if_changed(
    path: &Path,
    bytes: &[u8],
    check_only: bool,
) -> Result<(bool, bool), String> {
    let existing = fs::read(path).ok();
    let unchanged = existing.as_deref() == Some(bytes);
    if check_only {
        return Ok((unchanged, !unchanged));
    }
    if unchanged {
        return Ok((true, false));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create dir {}: {e}", parent.display()))?;
        }
    }
    fs::write(path, bytes).map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    Ok((true, true))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CompiledEntryReport {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    tsx_path: String,
    css_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    html_path: Option<String>,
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

fn d_pc_ts_path(path_str: &str) -> Option<String> {
    path_str
        .strip_suffix(".pc")
        .map(|stem| format!("{stem}.d.pc.ts"))
}

fn resolve_global_styles(cfg: &DotworkProjectConfig) -> Vec<String> {
    cfg.paperclip
        .global_styles
        .iter()
        .map(|entry| {
            if is_external_or_data_url(entry) {
                entry.clone()
            } else {
                let p = cfg.resolve_path(entry);
                fs::read_to_string(&p).unwrap_or_else(|_| entry.clone())
            }
        })
        .collect()
}

fn target_wants(target: &TargetEmitConfig, kind: &str) -> bool {
    if target.emit.is_empty() {
        return matches!(kind, "react.tsx" | "css");
    }
    target.emit.iter().any(|e| {
        let base = e.split(':').next().unwrap_or(e.as_str());
        base == kind
            || (kind == "react.tsx" && matches!(base, "react" | "tsx"))
            || (kind == "react.d.ts" && matches!(base, "dts" | "d.ts"))
    })
}

fn output_base_path(cfg: &DotworkProjectConfig, target: &TargetEmitConfig, pc_path: &str) -> String {
    let Some(ref out_dir) = target.out_dir else {
        return pc_path.to_string();
    };
    let out_root = cfg.resolve_path(out_dir);
    let src_p = Path::new(pc_path);
    let rel = src_p
        .strip_prefix(&cfg.root_dir)
        .ok()
        .or_else(|| {
            fs::canonicalize(src_p)
                .ok()
                .and_then(|cp| {
                    fs::canonicalize(&cfg.root_dir)
                        .ok()
                        .and_then(|cr| cp.strip_prefix(&cr).ok().map(Path::to_path_buf))
                })
                .map(|_| Path::new(""))
                .filter(|_| false)
        });
    let rel_buf = if let Some(r) = rel {
        r.to_path_buf()
    } else if let (Ok(cp), Ok(cr)) = (fs::canonicalize(src_p), fs::canonicalize(&cfg.root_dir)) {
        cp.strip_prefix(&cr)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| PathBuf::from(src_p.file_name().unwrap_or_default()))
    } else {
        PathBuf::from(src_p.file_name().unwrap_or_default())
    };
    out_root.join(rel_buf).to_string_lossy().into_owned()
}

fn main() {
    let mut emit_dts = false;
    let mut emit_html = false;
    let mut check_only = false;
    let mut json_output = false;
    let mut atomic_css = false;
    let mut target_filter: Option<String> = None;
    let mut changed_filter: BTreeSet<String> = BTreeSet::new();
    let mut files: Vec<String> = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!(
                    "pc-react {} ({})",
                    env!("CARGO_PKG_VERSION"),
                    option_env!("PAPERCLIP_GIT_SHA").unwrap_or("unknown")
                );
                std::process::exit(0);
            }
            "--dts" => emit_dts = true,
            "--emit-html" => emit_html = true,
            "--check" => check_only = true,
            "--json" => json_output = true,
            "--atomic" => atomic_css = true,
            "--target" => {
                let Some(t) = args.next() else {
                    eprintln!("pc-react: --target requires a target name");
                    std::process::exit(1);
                };
                target_filter = Some(t);
            }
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

    let start_dir = files
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let project_cfg = DotworkProjectConfig::load(&start_dir);

    if files.is_empty() && project_cfg.config_path.is_some() {
        if project_cfg.paperclip.emit_dts {
            emit_dts = true;
        }
        match project_cfg.collect_pc_files() {
            Ok(collected) => {
                for p in collected {
                    files.push(p.to_string_lossy().into_owned());
                }
            }
            Err(e) => {
                eprintln!("pc-react: {e}");
                std::process::exit(1);
            }
        }
    }
    if files.is_empty() {
        eprintln!(
            "Usage: pc-react [--version] [--dts] [--emit-html] [--target <name>] [--check] [--json] [--changed <file.pc>] [--dir <directory>] [<file.pc> ...]"
        );
        std::process::exit(1);
    }

    // Build active emit target list: either configured `[[paperclip.targets]]` or a single default React target.
    let active_targets: Vec<TargetEmitConfig> = if !project_cfg.paperclip.targets.is_empty() {
        let filtered: Vec<TargetEmitConfig> = project_cfg
            .paperclip
            .targets
            .iter()
            .filter(|t| {
                target_filter
                    .as_deref()
                    .is_none_or(|want| t.name.as_deref() == Some(want))
            })
            .cloned()
            .collect();
        if filtered.is_empty() {
            eprintln!(
                "pc-react: no [[paperclip.targets]] matched --target {:?}",
                target_filter
            );
            std::process::exit(1);
        }
        filtered
    } else {
        let mut emit = vec!["react.tsx".to_string(), "css".to_string()];
        if emit_dts {
            emit.push("react.d.ts".to_string());
        }
        if emit_html {
            emit.push("html".to_string());
        }
        vec![TargetEmitConfig {
            name: None,
            emit,
            emit_dts,
            ..TargetEmitConfig::default()
        }]
    };

    let tokens_entry_canon = project_cfg
        .paperclip
        .tokens_entry
        .as_deref()
        .map(|te| canonical_key(&project_cfg.resolve_path(te).to_string_lossy()));
    let global_styles = resolve_global_styles(&project_cfg);

    let loader = PackageFileLoader::from_config(&project_cfg);
    let mut cache = ParsedDocCache::default();
    let mut drifted = Vec::new();
    let mut reports: Vec<CompiledEntryReport> = Vec::new();
    let mut warned_exports = std::collections::BTreeSet::new();

    for target_cfg in &active_targets {
        let want_tsx = target_wants(target_cfg, "react.tsx");
        let want_css = target_wants(target_cfg, "css");
        let want_dts = emit_dts || target_cfg.emit_dts || target_wants(target_cfg, "react.d.ts");
        let want_html = emit_html || target_wants(target_cfg, "html");

        let mut policy: AssetPolicy = target_cfg.effective_asset_policy(&project_cfg.paperclip.assets);
        if want_html && !want_tsx && policy.embed_max_bytes.is_none() {
            policy.embed_max_bytes = Some(-1);
        }
        let resolver = FsAssetResolver::new(&project_cfg.root_dir, policy);
        let lower_opts = HtmlLowerOptions {
            asset_resolver: &resolver,
            extra_fonts: &project_cfg.paperclip.fonts,
            global_styles: &global_styles,
            token_prefix: project_cfg.paperclip.token_prefix.as_deref(),
            emit_imported_tokens: want_html && !want_tsx,
            emit_imported_component_css: want_html && !want_tsx,
            css_mode: if atomic_css {
                paperclip::CssMode::Atomic
            } else {
                project_cfg.paperclip.css_mode
            },
            ..HtmlLowerOptions::default()
        };

        let mut main_css_chunks: Vec<String> = Vec::new();
        let mut wrote_main_fonts = false;

        for path_str in &files {
            let graph = PcGraph::load_cached(path_str, &loader, &mut cache).unwrap_or_else(|e| {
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

            let lowered = lower_html_css_with_options(&graph, &lower_opts).unwrap_or_else(|e| {
                eprintln!("pc-react: failed to lower {path_str}: {e}");
                std::process::exit(1);
            });

            for imp in &lowered.imports {
                if let Some(ref warn) = imp.exports_warning {
                    if warned_exports.insert(warn.clone()) {
                        eprintln!("pc-react: warning: {warn}");
                    }
                }
            }

            // Write any non-inlined emitted assets (fonts, images) to disk cleanly.
            for (asset_rel, bytes) in &lowered.emitted_assets {
                let asset_abs = project_cfg.resolve_path(asset_rel);
                let (ok, _) = check_or_write_bytes_if_changed(&asset_abs, bytes, check_only)
                    .unwrap_or_else(|e| {
                        eprintln!("pc-react: {e}");
                        std::process::exit(1);
                    });
                if !ok {
                    drifted.push(asset_abs.to_string_lossy().into_owned());
                }
            }

            let base_out = output_base_path(&project_cfg, target_cfg, path_str);
            let file_name = Path::new(&base_out)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("component.pc");
            let css_path = format!("{base_out}.css");
            let tsx_path = format!("{base_out}.tsx");
            let css_import = format!("./{file_name}.css");

            // If this file is the configured `tokens_entry`, emit project-level fonts once here
            // (so React apps importing `tokens.pc.css` get all fonts without 23x duplication).
            let is_tokens_entry = tokens_entry_canon
                .as_deref()
                .is_some_and(|te| te == canonical_key(path_str));
            let mut css_content = lowered.css.clone();
            if is_tokens_entry && !lowered.fonts.is_empty() && target_cfg.main_css.is_none() {
                let fonts_css = render_fonts_css(&lowered.fonts);
                if !fonts_css.is_empty() && !css_content.contains(fonts_css.trim()) {
                    css_content = format!("{fonts_css}\n{css_content}");
                }
            }

            if target_cfg.main_css.is_some() {
                if !wrote_main_fonts && !lowered.fonts.is_empty() {
                    let fonts_css = render_fonts_css(&lowered.fonts);
                    if !fonts_css.is_empty() {
                        main_css_chunks.push(fonts_css);
                    }
                    wrote_main_fonts = true;
                }
                if !css_content.trim().is_empty() {
                    main_css_chunks.push(css_content.clone());
                }
            }

            let mut css_changed = false;
            if want_css && target_cfg.main_css.is_none() {
                let (css_ok, changed) =
                    check_or_write_if_changed(&css_path, &css_content, check_only).unwrap_or_else(
                        |e| {
                            eprintln!("pc-react: {e}");
                            std::process::exit(1);
                        },
                    );
                css_changed = changed;
                if !css_ok {
                    drifted.push(css_path.clone());
                }
            }

            let tsx_content = if want_tsx {
                emit_react_tsx(&lowered, &css_import)
            } else {
                String::new()
            };
            let mut tsx_changed = false;
            if want_tsx {
                let (tsx_ok, changed) =
                    check_or_write_if_changed(&tsx_path, &tsx_content, check_only).unwrap_or_else(
                        |e| {
                            eprintln!("pc-react: {e}");
                            std::process::exit(1);
                        },
                    );
                tsx_changed = changed;
                if !tsx_ok {
                    drifted.push(tsx_path.clone());
                }
            }

            if want_dts {
                let dts_path = format!("{base_out}.d.ts");
                let dts_content = emit_react_dts(&lowered);
                let (dts_ok, _) = check_or_write_if_changed(&dts_path, &dts_content, check_only)
                    .unwrap_or_else(|e| {
                        eprintln!("pc-react: {e}");
                        std::process::exit(1);
                    });
                if !dts_ok {
                    drifted.push(dts_path);
                }
                if let Some(arb_path) = d_pc_ts_path(&base_out) {
                    let arb_content = format!("export * from \"./{file_name}.tsx\";\n");
                    let (arb_ok, _) =
                        check_or_write_if_changed(&arb_path, &arb_content, check_only)
                            .unwrap_or_else(|e| {
                                eprintln!("pc-react: {e}");
                                std::process::exit(1);
                            });
                    if !arb_ok {
                        drifted.push(arb_path);
                    }
                }
            }

            let html_path = if want_html {
                let hp = format!("{base_out}.html");
                let title = Path::new(path_str)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("preview");
                let html = emit_html_preview(&lowered, title);
                let (html_ok, _) =
                    check_or_write_if_changed(&hp, &html, check_only).unwrap_or_else(|e| {
                        eprintln!("pc-react: {e}");
                        std::process::exit(1);
                    });
                if !html_ok {
                    drifted.push(hp.clone());
                }
                Some(hp)
            } else {
                None
            };

            let style_hash = content_hash_hex(css_content.as_bytes());
            let structural_fingerprint = content_hash_hex(tsx_content.as_bytes());

            reports.push(CompiledEntryReport {
                file: path_str.clone(),
                target: target_cfg.name.clone(),
                tsx_path: tsx_path.clone(),
                css_path: css_path.clone(),
                html_path: html_path.clone(),
                tsx_changed,
                css_changed,
                style_hash,
                structural_fingerprint,
            });

            if !check_only && !json_output {
                if let Some(ref hp) = html_path {
                    if !want_tsx {
                        println!("compiled {path_str} -> {hp}");
                    } else {
                        println!("compiled {path_str} -> {tsx_path} + {css_path} + {hp}");
                    }
                } else {
                    println!("compiled {path_str} -> {tsx_path} + {css_path}");
                }
            }
        }

        if let Some(ref main_css) = target_cfg.main_css {
            let main_path = project_cfg.resolve_path(main_css);
            let combined = main_css_chunks.join("\n");
            let main_str = main_path.to_string_lossy().into_owned();
            let (ok, _) = check_or_write_if_changed(&main_str, &combined, check_only)
                .unwrap_or_else(|e| {
                    eprintln!("pc-react: {e}");
                    std::process::exit(1);
                });
            if !ok {
                drifted.push(main_str);
            }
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
