#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use paperclip::semantic::normalize_path;
use paperclip::{
    is_external_or_data_url, AssetPolicy, DotworkProjectConfig, FsAssetResolver, PackageFileLoader,
    ParsedDocCache, PcGraph,
};
use paperclip_html::{
    emit_dom_js, emit_dom_ts, lower_html_css_with_options, render_fonts_css, render_output_css,
    DomCodegenOptions, HtmlLowerOptions,
};

fn usage() {
    eprintln!(
        "pc-dom — Compile Paperclip (.pc) directly to zero-React Direct-DOM ES modules\n\
         \n\
         Usage:\n\
         \x20 pc-dom [--dir <dir>] [--changed <file.pc>] [--check] [--json] [--no-css] [--standalone-css] [--out-dir <dir>] [--js] [--runtime <specifier>] [--token-prefix <prefix>] [<file.pc> ...]\n\
         \n\
         Outputs:\n\
         \x20 <stem>.pc.dom.ts (or .pc.dom.mjs with --js)\n\
         \x20 <stem>.pc.css (unless --no-css)\n"
    );
}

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

fn check_or_write_if_changed(
    path: &Path,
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
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create dir {}: {e}", parent.display()))?;
        }
    }
    fs::write(path, content).map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    Ok((true, true))
}

fn canonical_key(p: &Path) -> String {
    let abs = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    normalize_path(&abs.to_string_lossy())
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

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        usage();
        std::process::exit(0);
    }

    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut changed_files: Vec<PathBuf> = Vec::new();
    let mut out_dir: Option<PathBuf> = None;
    let mut emit_js = false;
    let mut check_only = false;
    let mut json_out = false;
    let mut emit_css = true;
    let mut standalone_css_override: Option<bool> = None;
    let mut runtime = "@dotwork/pc-dom".to_string();
    let mut token_prefix_override: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                i += 1;
                let Some(dir) = args.get(i) else {
                    eprintln!("pc-dom: --dir requires a directory path");
                    std::process::exit(2);
                };
                if let Err(e) = collect_pc_files(Path::new(dir), &mut inputs) {
                    eprintln!("pc-dom: {e}");
                    std::process::exit(1);
                }
            }
            "--changed" => {
                i += 1;
                let Some(f) = args.get(i) else {
                    eprintln!("pc-dom: --changed requires a file path");
                    std::process::exit(2);
                };
                changed_files.push(PathBuf::from(f));
            }
            "--check" => check_only = true,
            "--json" => json_out = true,
            "--no-css" => emit_css = false,
            "--standalone-css" => standalone_css_override = Some(true),
            "--out-dir" | "-o" => {
                i += 1;
                out_dir = args.get(i).map(PathBuf::from);
            }
            "--js" | "--mjs" => {
                emit_js = true;
            }
            "--runtime" => {
                i += 1;
                if let Some(r) = args.get(i) {
                    runtime = r.clone();
                }
            }
            "--token-prefix" => {
                i += 1;
                token_prefix_override = args.get(i).cloned();
            }
            a if a.starts_with('-') => {
                eprintln!("unknown flag: {a}");
                std::process::exit(2);
            }
            path => inputs.push(PathBuf::from(path)),
        }
        i += 1;
    }

    let start_dir = inputs
        .first()
        .cloned()
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let project_cfg = DotworkProjectConfig::load(&start_dir);

    if inputs.is_empty() && project_cfg.config_path.is_some() {
        match project_cfg.collect_pc_files() {
            Ok(collected) => inputs = collected,
            Err(e) => {
                eprintln!("pc-dom: {e}");
                std::process::exit(1);
            }
        }
    }

    if inputs.is_empty() {
        usage();
        std::process::exit(2);
    }

    let token_prefix = token_prefix_override
        .or_else(|| project_cfg.paperclip.token_prefix.clone());
    let global_styles = resolve_global_styles(&project_cfg);
    let tokens_entry_canon = project_cfg
        .paperclip
        .tokens_entry
        .as_deref()
        .map(|te| canonical_key(&project_cfg.resolve_path(te)));
    let standalone_css = standalone_css_override.unwrap_or(emit_js);

    let loader = PackageFileLoader::from_config(&project_cfg);
    let mut cache = ParsedDocCache::default();
    let mut drifted: Vec<String> = Vec::new();
    let mut compiled_json: Vec<String> = Vec::new();

    let changed_keys: std::collections::HashSet<String> = changed_files
        .iter()
        .map(|p| canonical_key(p))
        .collect();

    for input in inputs {
        let input_str = input.to_string_lossy().into_owned();
        let abs = fs::canonicalize(&input).unwrap_or_else(|_| input.clone());
        let graph = match PcGraph::load_cached(&input_str, &loader, &mut cache) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("pc-dom error loading {}: {e}", input.display());
                std::process::exit(1);
            }
        };
        if !changed_keys.is_empty() {
            let affected = graph.documents.keys().any(|k| {
                changed_keys.contains(&canonical_key(Path::new(k)))
                    || changed_keys.contains(&normalize_path(k))
            });
            if !affected {
                continue;
            }
        }
        let parent_dir = input.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let resolver_root = if project_cfg.config_path.is_some() {
            project_cfg.root_dir.as_path()
        } else {
            parent_dir
        };
        let resolver = FsAssetResolver::new(resolver_root, AssetPolicy::default());
        let lower_opts = HtmlLowerOptions {
            asset_resolver: &resolver,
            extra_fonts: &project_cfg.paperclip.fonts,
            global_styles: &global_styles,
            token_prefix: token_prefix.as_deref(),
            emit_imported_tokens: standalone_css,
            emit_imported_component_css: standalone_css,
            css_mode: project_cfg.paperclip.css_mode,
            ..Default::default()
        };
        let lowered = match lower_html_css_with_options(&graph, &lower_opts) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("pc-dom error lowering {}: {e}", input.display());
                std::process::exit(1);
            }
        };

        let is_tokens_entry = tokens_entry_canon
            .as_deref()
            .is_some_and(|te| te == canonical_key(&abs));
        let mut css = if standalone_css {
            render_output_css(&lowered)
        } else {
            lowered.css.clone()
        };
        if !standalone_css && is_tokens_entry && !lowered.fonts.is_empty() {
            let fonts_css = render_fonts_css(&lowered.fonts);
            if !fonts_css.is_empty() && !css.contains(fonts_css.trim()) {
                css = format!("{fonts_css}\n{css}");
            }
        }

        let stem = input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("module");
        let target_dir = out_dir.as_deref().unwrap_or(parent_dir);

        let css_name = format!("{stem}.pc.css");
        let code_ext = if emit_js { ".pc.dom.mjs" } else { ".pc.dom.ts" };
        let code_name = format!("{stem}{code_ext}");

        let dom_opts = DomCodegenOptions {
            css_import_path: if emit_js { None } else { Some(format!("./{css_name}")) },
            runtime_import: runtime.clone(),
            emit_types: !emit_js,
            import_ext: code_ext.to_string(),
        };
        let code = if emit_js {
            emit_dom_js(&lowered, &dom_opts)
        } else {
            emit_dom_ts(&lowered, &dom_opts)
        };

        let css_path = target_dir.join(&css_name);
        let code_path = target_dir.join(&code_name);

        let mut css_changed = false;
        if emit_css {
            let (css_ok, changed_css) = check_or_write_if_changed(&css_path, &css, check_only)
                .unwrap_or_else(|e| {
                    eprintln!("pc-dom: {e}");
                    std::process::exit(1);
                });
            css_changed = changed_css;
            if !css_ok {
                drifted.push(css_path.to_string_lossy().into_owned());
            }
        }

        let (code_ok, changed) = check_or_write_if_changed(&code_path, &code, check_only)
            .unwrap_or_else(|e| {
                eprintln!("pc-dom: {e}");
                std::process::exit(1);
            });
        if !code_ok {
            drifted.push(code_path.to_string_lossy().into_owned());
        } else if !check_only {
            if json_out {
                let escaped_file = abs
                    .to_string_lossy()
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"");
                let style_hash = paperclip::live::content_hash_hex(css.as_bytes());
                compiled_json.push(format!(
                    r#"{{"file":"{escaped_file}","domChanged":{changed},"cssChanged":{css_changed},"styleHash":"{style_hash}"}}"#
                ));
            } else if changed {
                println!("compiled {} -> {}", input.display(), code_path.display());
            }
        }
    }

    if !drifted.is_empty() {
        eprintln!("pc-dom: generated files are out of sync with .pc sources:");
        for f in &drifted {
            eprintln!("  - {f}");
        }
        eprintln!("Run `pnpm pc:dom` to regenerate.");
        std::process::exit(1);
    }

    if json_out && !check_only {
        println!(r#"{{"compiled":[{}]}}"#, compiled_json.join(","));
    }
}
