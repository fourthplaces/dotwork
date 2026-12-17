//! Unified multi-target Paperclip project builder (`dotwork build`).
//!
//! Reads `[[paperclip.targets]]` from `dotwork.toml` (or `.dotproj/project.json`) and compiles
//! every configured target in a single cached AST pass:
//! - Web: `react.tsx`, `css`, `react.d.ts`, `html`
//! - Native: `swiftui` (Swift 6 + SwiftUI), `compose` (Jetpack Compose / Kotlin with `package`)
//! - Design Tokens: `tokens:json`, `tokens:css`, `tokens:scss`, `tokens:ts`, `tokens:swift`
//!
//! Only writes files whose contents changed (preserving mtimes for Vite/Xcode/Gradle), and
//! supports `--check` for zero-drift CI gates and `--target <name>` filtering.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use dotwork_compiler::code_bundler::transpile_tsx_to_esm;
use dotwork_paperclip::dotwork_mount_codegen_for_graph_with_schemas;
use paperclip::lower::to_pascal_case;
use paperclip::{
    export_a2ui_catalog_json, export_tokens, is_external_or_data_url, validate_graph,
    validate_package_exports, A2uiCatalogOptions, CssMode, DiagnosticSeverity, DotworkProjectConfig,
    FsAssetResolver, PackageFileLoader, ParsedDocCache, PcGraph, TargetEmitConfig,
    TargetRuntimeKind, TokenExportFormat,
};
use paperclip_html::{
    emit_html_preview, emit_react_dts, emit_react_dts_with_import_ext, emit_react_tsx_with_options,
    lower_html_css_with_options, render_fonts_css, HtmlLowerOptions, ReactCodegenOptions,
};
use paperclip_native::{
    collect_platform_bindings, compile_compose_with_options, compile_swiftui_with_options,
    swift_paperclip_runtime, ComposeOptions, SwiftUiOptions,
};
use serde_json::{json, Value};

use crate::exit;

const BUILD_USAGE: &str = "\
Usage: dotwork build [--package] [--lib] [--a2ui [<catalog.json>]] [--a2ui-allow <A,B>] [--a2ui-hide-prop <p1,p2>] [--out <dir>] [--target <name>] [--check] [--watch] [--json] [<dir-or-dotwork.toml-or-file.pc>]";

#[derive(Default)]
struct BuildCliOpts {
    target_filter: Option<String>,
    package_mode: bool,
    lib_mode: bool,
    lib_out_dir: Option<String>,
    a2ui_out: Option<Option<String>>,
    a2ui_allow: Vec<String>,
    a2ui_hide_props: Vec<String>,
    check_only: bool,
    watch_mode: bool,
    watch_interval_ms: u64,
    max_builds: Option<usize>,
    json_output: bool,
    explicit_path: Option<PathBuf>,
}

pub(crate) fn run_build_cli(arguments: &[String]) -> u8 {
    let mut opts = BuildCliOpts {
        watch_interval_ms: 250,
        ..BuildCliOpts::default()
    };

    let mut i = 0;
    while i < arguments.len() {
        match arguments[i].as_str() {
            "--package" | "-p" => opts.package_mode = true,
            "--lib" => opts.lib_mode = true,
            "--out" | "-o" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork build: --out requires an output directory.");
                    return exit::USAGE;
                };
                opts.lib_out_dir = Some(val.clone());
            }
            "--a2ui" => {
                if let Some(next) = arguments.get(i + 1) {
                    if !next.starts_with('-') && next.ends_with(".json") {
                        i += 1;
                        opts.a2ui_out = Some(Some(next.clone()));
                    } else {
                        opts.a2ui_out = Some(None);
                    }
                } else {
                    opts.a2ui_out = Some(None);
                }
            }
            "--a2ui-allow" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork build: --a2ui-allow requires a comma-separated component list.");
                    return exit::USAGE;
                };
                opts.a2ui_allow.extend(
                    val.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                );
            }
            "--a2ui-hide-prop" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork build: --a2ui-hide-prop requires a comma-separated prop list.");
                    return exit::USAGE;
                };
                opts.a2ui_hide_props.extend(
                    val.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                );
            }
            "--target" | "-t" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork build: --target requires a target name.");
                    return exit::USAGE;
                };
                opts.target_filter = Some(val.clone());
            }
            "--check" | "-c" => opts.check_only = true,
            "--watch" | "-w" => opts.watch_mode = true,
            "--watch-interval-ms" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork build: --watch-interval-ms requires a millisecond value.");
                    return exit::USAGE;
                };
                match val.parse::<u64>() {
                    Ok(ms) if ms >= 25 => opts.watch_interval_ms = ms,
                    _ => {
                        eprintln!("dotwork build: invalid --watch-interval-ms `{val}` (must be >= 25).");
                        return exit::USAGE;
                    }
                }
            }
            "--max-builds" => {
                i += 1;
                let Some(val) = arguments.get(i) else {
                    eprintln!("dotwork build: --max-builds requires a positive integer.");
                    return exit::USAGE;
                };
                match val.parse::<usize>() {
                    Ok(n) if n >= 1 => opts.max_builds = Some(n),
                    _ => {
                        eprintln!("dotwork build: invalid --max-builds `{val}`.");
                        return exit::USAGE;
                    }
                }
            }
            "--json" => opts.json_output = true,
            "-h" | "--help" => {
                println!("{BUILD_USAGE}");
                return exit::DONE;
            }
            flag if flag.starts_with('-') => {
                eprintln!("dotwork build: unknown flag `{flag}`.\n{BUILD_USAGE}");
                return exit::USAGE;
            }
            path => {
                if opts.explicit_path.is_some() {
                    eprintln!("dotwork build: unexpected extra argument `{path}`.");
                    return exit::USAGE;
                }
                opts.explicit_path = Some(PathBuf::from(path));
            }
        }
        i += 1;
    }

    let mut cache = ParsedDocCache::default();
    if !opts.watch_mode {
        return run_build_once(&opts, false, &mut cache);
    }

    // T33 incremental watch loop: preserves `ParsedDocCache` across passes, watches all
    // configured `.pc` inputs + `dotwork.toml`, emits NDJSON lines under `--json`, and recovers
    // cleanly after validation/syntax errors without exiting.
    let mut builds_done = 0usize;
    let mut last_sigs = snapshot_watch_sigs(opts.explicit_path.as_ref());
    let _ = run_build_once(&opts, true, &mut cache);
    builds_done += 1;
    if opts.max_builds.is_some_and(|m| builds_done >= m) {
        return exit::DONE;
    }

    let interval = Duration::from_millis(opts.watch_interval_ms);
    loop {
        std::thread::sleep(interval);
        let next_sigs = snapshot_watch_sigs(opts.explicit_path.as_ref());
        if next_sigs == last_sigs {
            continue;
        }
        last_sigs = next_sigs;
        let _ = run_build_once(&opts, true, &mut cache);
        builds_done += 1;
        if opts.max_builds.is_some_and(|m| builds_done >= m) {
            return exit::DONE;
        }
    }
}

fn file_sig(path: &Path) -> Option<(u64, u128)> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((meta.len(), mtime))
}

fn snapshot_watch_sigs(explicit_path: Option<&PathBuf>) -> BTreeMap<PathBuf, (u64, u128)> {
    let start_dir = explicit_path
        .cloned()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let cfg = DotworkProjectConfig::load(&start_dir);
    let mut sigs = BTreeMap::new();
    if let Some(ref cfg_path) = cfg.config_path {
        if let Some(sig) = file_sig(cfg_path) {
            sigs.insert(cfg_path.clone(), sig);
        }
    }
    let files: Vec<PathBuf> = match explicit_path {
        Some(p) if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("pc") => {
            vec![p.clone()]
        }
        _ => cfg.collect_pc_files().unwrap_or_default(),
    };
    for p in files {
        if let Some(sig) = file_sig(&p) {
            sigs.insert(p, sig);
        }
    }
    sigs
}

fn run_build_once(
    opts: &BuildCliOpts,
    ndjson_line: bool,
    cache: &mut ParsedDocCache,
) -> u8 {
    let explicit_path = opts.explicit_path.as_ref();
    let target_filter = opts.target_filter.as_deref();
    let package_mode = opts.package_mode;
    let lib_mode = opts.lib_mode;
    let check_only = opts.check_only;
    let json_output = opts.json_output;
    let start_dir = explicit_path
        .cloned()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let project_cfg = DotworkProjectConfig::load(&start_dir);
    let pkg_loader = PackageFileLoader::from_config(&project_cfg);

    let files: Vec<PathBuf> = match explicit_path {
        Some(p) if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("pc") => {
            vec![p.clone()]
        }
        _ if package_mode => {
            if let Some(ref meta) = pkg_loader.self_package {
                PackageFileLoader::list_package_pc_files(meta)
                    .into_iter()
                    .map(|(abs, _)| abs)
                    .collect()
            } else {
                match project_cfg.collect_pc_files() {
                    Ok(collected) => collected,
                    Err(e) => {
                        eprintln!("dotwork build --package: {e}");
                        return exit::COMMAND_ERROR;
                    }
                }
            }
        }
        _ => match project_cfg.collect_pc_files() {
            Ok(collected) => collected,
            Err(e) => {
                eprintln!("dotwork build: {e}");
                return exit::COMMAND_ERROR;
            }
        },
    };

    if files.is_empty() {
        eprintln!(
            "dotwork build: no `.pc` files found (configure `[paperclip] dirs`/`entries` in dotwork.toml or pass a `.pc` path)."
        );
        return exit::COMMAND_ERROR;
    }

    let package_out_dir_rel: Option<String> = if package_mode {
        Some(
            pkg_loader
                .self_package
                .as_ref()
                .and_then(|m| m.out_dir.as_deref())
                .map(|s| s.trim().trim_matches('/').to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "dist/pc".to_string()),
        )
    } else {
        None
    };

    let lib_root_rel = opts
        .lib_out_dir
        .clone()
        .unwrap_or_else(|| "dist/lib".to_string());
    let project_slug = project_cfg
        .root_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("PaperclipKit")
        .to_string();
    let swift_module_name = format!("{}Kit", to_pascal_case(&project_slug));

    let active_targets: Vec<TargetEmitConfig> = if lib_mode {
        let mut t = vec![
            TargetEmitConfig {
                name: Some("lib-web".to_string()),
                emit: vec![
                    "react.js".to_string(),
                    "react.d.ts".to_string(),
                    "css".to_string(),
                ],
                out_dir: Some(format!("{lib_root_rel}/web")),
                main_css: Some(format!("{lib_root_rel}/web/styles.css")),
                emit_dts: true,
                ..TargetEmitConfig::default()
            },
            TargetEmitConfig {
                name: Some("lib-apple".to_string()),
                emit: vec!["swiftui".to_string()],
                out_dir: Some(format!("{lib_root_rel}/apple/Sources/{swift_module_name}")),
                ..TargetEmitConfig::default()
            },
        ];
        if let Some(filter) = target_filter {
            t.retain(|cfg| cfg.name.as_deref() == Some(filter));
        }
        t
    } else if opts.a2ui_out.is_some() && !package_mode && target_filter.is_none() {
        Vec::new()
    } else if package_mode {
        vec![TargetEmitConfig {
            name: Some("package".to_string()),
            emit: vec![
                "react.js".to_string(),
                "react.d.ts".to_string(),
                "css".to_string(),
            ],
            out_dir: package_out_dir_rel.clone(),
            emit_dts: true,
            ..TargetEmitConfig::default()
        }]
    } else if !project_cfg.paperclip.targets.is_empty() {
        let filtered: Vec<TargetEmitConfig> = project_cfg
            .paperclip
            .targets
            .iter()
            .filter(|t| target_filter.is_none_or(|want| t.name.as_deref() == Some(want)))
            .cloned()
            .collect();
        if filtered.is_empty() {
            eprintln!(
                "dotwork build: no [[paperclip.targets]] matched --target {:?}",
                target_filter
            );
            return exit::COMMAND_ERROR;
        }
        filtered
    } else {
        let mut emit = vec!["react.tsx".to_string(), "css".to_string()];
        if project_cfg.paperclip.emit_dts {
            emit.push("react.d.ts".to_string());
        }
        vec![TargetEmitConfig {
            name: Some("react".to_string()),
            emit,
            emit_dts: project_cfg.paperclip.emit_dts,
            ..TargetEmitConfig::default()
        }]
    };

    // Load & validate every `.pc` graph once via the shared AST cache (including project-local
    // `engines/*/schema.json` custom engine schemas).
    let registry = crate::load_project_schema_registry(&project_cfg.root_dir);
    let global_styles = resolve_global_styles(&project_cfg);
    let mut graphs: Vec<(PathBuf, PcGraph)> = Vec::with_capacity(files.len());
    let mut validation_errors: Vec<String> = Vec::new();

    for path in &files {
        let path_str = path.to_string_lossy().into_owned();
        match PcGraph::load_cached(&path_str, &pkg_loader, cache) {
            Ok(graph) => {
                for d in validate_graph(&graph, &registry) {
                    if matches!(d.severity, DiagnosticSeverity::Error) {
                        validation_errors.push(format!(
                            "{}:{}:{}: [{}] {}",
                            d.file, d.line, d.col, d.code, d.message
                        ));
                    }
                }
                graphs.push((path.clone(), graph));
            }
            Err(e) => {
                validation_errors.push(format!("{path_str}: {e}"));
            }
        }
    }

    if !validation_errors.is_empty() {
        if json_output {
            let payload = json!({
                "ok": false,
                "stage": "validate",
                "errors": validation_errors,
            });
            let encoded = if ndjson_line {
                serde_json::to_string(&payload)
            } else {
                serde_json::to_string_pretty(&payload)
            };
            println!("{}", encoded.unwrap_or_else(|_| "{}".to_string()));
        } else {
            for err in &validation_errors {
                eprintln!("dotwork build: {err}");
            }
        }
        return exit::COMMAND_ERROR;
    }

    let tokens_entry_canon = project_cfg
        .paperclip
        .tokens_entry
        .as_deref()
        .map(|rel| canonical_key(&project_cfg.resolve_path(rel)));

    let mut emitted_reports: Vec<Value> = Vec::new();
    let mut drifted: Vec<String> = Vec::new();
    let mut compile_errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut seen_warnings: BTreeSet<String> = BTreeSet::new();

    // Load self `package.json#exports` for publisher validation in `--package` mode.
    let self_pkg_exports: Option<(String, Value)> = if package_mode {
        if let Some(ref meta) = pkg_loader.self_package {
            meta.exports
                .as_ref()
                .map(|exp| (meta.name.clone(), exp.clone()))
        } else {
            let pkg_json_path = project_cfg.root_dir.join("package.json");
            fs::read_to_string(&pkg_json_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .and_then(|val| {
                    let exp = val.get("exports")?.clone();
                    let name = val
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("package")
                        .to_string();
                    Some((name, exp))
                })
        }
    } else {
        None
    };

    let package_pc_dir: Option<PathBuf> = if package_mode {
        Some(
            pkg_loader
                .self_package
                .as_ref()
                .map(|m| m.pc_dir.clone())
                .unwrap_or_else(|| {
                    let candidate = project_cfg.root_dir.join("pc");
                    if candidate.is_dir() {
                        candidate
                    } else {
                        project_cfg.root_dir.clone()
                    }
                }),
        )
    } else {
        None
    };

    let has_explicit_swiftui_files = graphs
        .iter()
        .any(|(_, g)| g.entry_doc().ok().and_then(|d| d.target.as_deref()) == Some("swiftui"));
    let has_explicit_compose_files = graphs
        .iter()
        .any(|(_, g)| g.entry_doc().ok().and_then(|d| d.target.as_deref()) == Some("compose"));

    for target_cfg in &active_targets {
        let target_name = target_cfg
            .name
            .clone()
            .unwrap_or_else(|| target_cfg.emit.join("+"));
        let want_tsx = target_wants(target_cfg, "react.tsx");
        let want_js = target_wants(target_cfg, "react.js");
        let want_css = target_wants(target_cfg, "css");
        let want_dts = target_cfg.emit_dts || target_wants(target_cfg, "react.d.ts");
        let want_html = target_wants(target_cfg, "html");
        let want_swiftui = target_wants(target_cfg, "swiftui");
        let want_compose = target_wants(target_cfg, "compose");
        let token_formats = target_token_formats(target_cfg);

        let needs_web_lower = want_tsx || want_js || want_css || want_dts || want_html;
        let effective_assets = target_cfg.effective_asset_policy(&project_cfg.paperclip.assets);
        let mut main_css_chunks: Vec<String> = Vec::new();
        let mut wrote_main_fonts = false;
        let mut exported_token_files: BTreeSet<String> = BTreeSet::new();
        let mut lib_web_exports: Vec<String> = Vec::new();
        let mut lib_apple_has_swift = false;
        let mut lib_apple_has_resources = false;
        let mut emitted_apple_resources: BTreeSet<PathBuf> = BTreeSet::new();

        for (pc_path, graph) in &graphs {
            let path_str = pc_path.to_string_lossy().into_owned();
            let entry_doc = match graph.entry_doc() {
                Ok(d) => d,
                Err(e) => {
                    compile_errors.push(format!("{path_str}: {e}"));
                    continue;
                }
            };
            let entry_target = entry_doc.effective_target();
            let is_tokens_entry = tokens_entry_canon
                .as_deref()
                .is_some_and(|te| te == canonical_key(pc_path));

            // 1. Design Token Exports (`tokens:json`, `tokens:css`, `tokens:scss`, `tokens:ts`, `tokens:swift`)
            if !token_formats.is_empty() {
                let should_export_tokens = if tokens_entry_canon.is_some() {
                    is_tokens_entry
                } else {
                    !entry_doc.tokens.is_empty()
                        || entry_doc.namespaces.iter().any(|ns| !ns.tokens.is_empty())
                };
                if should_export_tokens && exported_token_files.insert(path_str.clone()) {
                    for (fmt_label, fmt) in &token_formats {
                        match export_tokens(graph, *fmt) {
                            Ok(rendered) => {
                                let out_path = token_output_path(
                                    &project_cfg,
                                    target_cfg,
                                    pc_path,
                                    fmt_label,
                                );
                                record_artifact(
                                    &out_path,
                                    &rendered,
                                    &target_name,
                                    &format!("tokens:{fmt_label}"),
                                    check_only,
                                    &mut emitted_reports,
                                    &mut drifted,
                                    &mut compile_errors,
                                );
                            }
                            Err(e) => compile_errors.push(format!("{path_str} (tokens:{fmt_label}): {e}")),
                        }
                    }
                }
            }

            // Skip non-UI GPU/engine/adapter targets (built-in or `engines/*` custom) for UI codegen
            if let Some(schema) = registry.get(entry_target) {
                if matches!(
                    schema.runtime,
                    TargetRuntimeKind::PortableGpu | TargetRuntimeKind::PlatformAdapter
                ) {
                    continue;
                }
            }

            // 2. Web / React / CSS / HTML lowering (strict target routing: only `html` or `any`)
            if needs_web_lower && matches!(entry_target, "html" | "any") {
                let base_out = if let Some(ref pc_dir) = package_pc_dir {
                    package_output_base_path(&project_cfg, target_cfg, pc_dir, pc_path)
                } else {
                    output_base_path(&project_cfg, target_cfg, pc_path)
                };
                let file_name = Path::new(&base_out)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("component.pc");
                let asset_resolver =
                    FsAssetResolver::new(&project_cfg.root_dir, effective_assets.clone());
                let effective_token_prefix = if package_mode {
                    pkg_loader
                        .self_package
                        .as_ref()
                        .and_then(|m| m.token_prefix.as_deref())
                        .or(project_cfg.paperclip.token_prefix.as_deref())
                } else {
                    project_cfg.paperclip.token_prefix.as_deref()
                };
                let mut html_target_chain = vec![target_name.clone()];
                html_target_chain.extend(target_cfg.fallback.iter().cloned());
                let effective_css_mode = if lib_mode {
                    CssMode::Atomic
                } else {
                    project_cfg.paperclip.css_mode
                };
                let lower_opts = HtmlLowerOptions {
                    asset_resolver: &asset_resolver,
                    extra_fonts: &project_cfg.paperclip.fonts,
                    global_styles: &global_styles,
                    token_prefix: effective_token_prefix,
                    emit_imported_tokens: (want_html && !want_tsx && !want_js)
                        || (lib_mode && is_tokens_entry),
                    emit_imported_component_css: want_html && !want_tsx && !want_js,
                    css_mode: effective_css_mode,
                    target_chain: &html_target_chain,
                    preview_mode: false,
                };
                match lower_html_css_with_options(graph, &lower_opts) {
                    Ok(lowered) => {
                        for imp in &lowered.imports {
                            if let Some(ref warn) = imp.exports_warning {
                                if seen_warnings.insert(warn.clone()) {
                                    warnings.push(warn.clone());
                                }
                            }
                        }
                        for (asset_rel, bytes) in &lowered.emitted_assets {
                            let asset_abs = project_cfg.resolve_path(asset_rel);
                            record_bytes_artifact(
                                &asset_abs,
                                bytes,
                                &target_name,
                                "asset",
                                check_only,
                                &mut emitted_reports,
                                &mut drifted,
                                &mut compile_errors,
                            );
                        }
                        let mut css_content = lowered.css.clone();
                        if is_tokens_entry
                            && !lowered.fonts.is_empty()
                            && target_cfg.main_css.is_none()
                        {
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
                        } else if want_css {
                            record_artifact(
                                &PathBuf::from(format!("{base_out}.css")),
                                &css_content,
                                &target_name,
                                "css",
                                check_only,
                                &mut emitted_reports,
                                &mut drifted,
                                &mut compile_errors,
                            );
                        }
                        if want_tsx {
                            let css_import = format!("./{file_name}.css");
                            let react_opts = ReactCodegenOptions {
                                mount: dotwork_mount_codegen_for_graph_with_schemas(
                                    graph, &registry,
                                ),
                                ..ReactCodegenOptions::default()
                            };
                            let tsx = emit_react_tsx_with_options(&lowered, &css_import, &react_opts);
                            record_artifact(
                                &PathBuf::from(format!("{base_out}.tsx")),
                                &tsx,
                                &target_name,
                                "react.tsx",
                                check_only,
                                &mut emitted_reports,
                                &mut drifted,
                                &mut compile_errors,
                            );
                        }
                        if want_js {
                            let css_import = if target_cfg.main_css.is_some() {
                                String::new()
                            } else {
                                format!("./{file_name}.css")
                            };
                            let react_opts = ReactCodegenOptions {
                                mount: dotwork_mount_codegen_for_graph_with_schemas(
                                    graph, &registry,
                                ),
                                relative_pc_import_ext: Some(".js".to_string()),
                                ..ReactCodegenOptions::default()
                            };
                            let mut tsx =
                                emit_react_tsx_with_options(&lowered, &css_import, &react_opts);
                            if css_import.is_empty() {
                                tsx = tsx
                                    .lines()
                                    .filter(|l| l.trim() != "import \"\";" && l.trim() != "import '';")
                                    .collect::<Vec<_>>()
                                    .join("\n");
                            }
                            let virtual_tsx_name = format!("{file_name}.tsx");
                            match transpile_tsx_to_esm(&virtual_tsx_name, &tsx) {
                                Ok(js) => {
                                    let js_path = PathBuf::from(format!("{base_out}.js"));
                                    if lib_mode && !entry_doc.components.is_empty() {
                                        let web_root = project_cfg
                                            .resolve_path(target_cfg.out_dir.as_deref().unwrap_or("dist/lib/web"));
                                        if let Ok(rel) = js_path.strip_prefix(&web_root) {
                                            lib_web_exports
                                                .push(format!("./{}", rel.to_string_lossy().replace('\\', "/")));
                                        }
                                    }
                                    record_artifact(
                                        &js_path,
                                        &js,
                                        &target_name,
                                        "react.js",
                                        check_only,
                                        &mut emitted_reports,
                                        &mut drifted,
                                        &mut compile_errors,
                                    );
                                }
                                Err(e) => compile_errors.push(format!("{path_str} (react.js): {e}")),
                            }
                        }
                        if want_dts {
                            let dts = if want_js {
                                emit_react_dts_with_import_ext(&lowered, Some(".js"))
                            } else {
                                emit_react_dts(&lowered)
                            };
                            record_artifact(
                                &PathBuf::from(format!("{base_out}.d.ts")),
                                &dts,
                                &target_name,
                                "react.d.ts",
                                check_only,
                                &mut emitted_reports,
                                &mut drifted,
                                &mut compile_errors,
                            );
                        }
                        if let (Some((ref pkg_name, ref exports_val)), Some(ref out_rel)) =
                            (&self_pkg_exports, &package_out_dir_rel)
                        {
                            let out_root = project_cfg.resolve_path(out_rel);
                            let rel_emitted = Path::new(&base_out)
                                .strip_prefix(&out_root)
                                .map(|p| p.to_string_lossy().replace('\\', "/"))
                                .unwrap_or_else(|_| file_name.to_string());
                            let js_subpath = format!("./{out_rel}/{rel_emitted}.js");
                            let css_subpath = format!("./{out_rel}/{rel_emitted}.css");
                            for sub in [&js_subpath, &css_subpath] {
                                if let Some(warn) =
                                    validate_package_exports(exports_val, pkg_name, sub)
                                {
                                    if seen_warnings.insert(warn.clone()) {
                                        warnings.push(warn);
                                    }
                                }
                            }
                        }
                        if want_html {
                            let title = pc_path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("preview");
                            let html = emit_html_preview(&lowered, title);
                            record_artifact(
                                &PathBuf::from(format!("{base_out}.html")),
                                &html,
                                &target_name,
                                "html",
                                check_only,
                                &mut emitted_reports,
                                &mut drifted,
                                &mut compile_errors,
                            );
                        }
                    }
                    Err(e) => compile_errors.push(format!("{path_str} (web): {e}")),
                }
            }

            // Skip pure token-only files for SwiftUI / Compose component emitters when no components or types exist
            let has_code_decls = !entry_doc.components.is_empty()
                || !entry_doc.types.is_empty()
                || entry_doc.namespaces.iter().any(|ns| !ns.types.is_empty());

            // 3. Apple SwiftUI (Swift 6)
            // When the project defines explicit `target swiftui` specializations, do not let
            // explicit `target html` files compile over them unless `"html"` is listed in `fallback`.
            let explicit_html = entry_doc.target.as_deref() == Some("html");
            let allows_html_fallback =
                !lib_mode && target_cfg.fallback.iter().any(|f| f == "html");
            let swift_target_ok = if lib_mode {
                has_explicit_swiftui_files && matches!(entry_target, "swiftui" | "any")
            } else if explicit_html && has_explicit_swiftui_files {
                allows_html_fallback
            } else {
                matches!(entry_target, "swiftui" | "any" | "html")
            };
            let has_swift_decls = has_code_decls
                || (lib_mode
                    && (!entry_doc.tokens.is_empty()
                        || entry_doc.namespaces.iter().any(|ns| !ns.tokens.is_empty())));
            if want_swiftui && has_swift_decls && swift_target_ok {
                let mut swift_target_chain = vec![target_name.clone()];
                swift_target_chain.extend(target_cfg.fallback.iter().cloned());
                let swift_opts = SwiftUiOptions {
                    target_chain: swift_target_chain,
                    strict_native: lib_mode,
                    emit_runtime_shim: !lib_mode,
                    emit_imported_decls: !lib_mode,
                    platform_bindings: collect_platform_bindings(&registry, "swiftui"),
                    ..Default::default()
                };
                match compile_swiftui_with_options(graph, &swift_opts) {
                    Ok(out) => {
                        lib_apple_has_swift = true;
                        let out_path =
                            native_output_path(&project_cfg, target_cfg, pc_path, "swift");
                        record_artifact(
                            &out_path,
                            &out.swift,
                            &target_name,
                            "swiftui",
                            check_only,
                            &mut emitted_reports,
                            &mut drifted,
                            &mut compile_errors,
                        );
                        // Emit Apple runtime assets for mounted cross-target child `.pc` docs:
                        // - `dotwork/brushwork` & `dotwork/skin` -> `.dotwork` bundle (Metal MSL)
                        // - `custom/lottie` -> baked Bodymovin `.json`
                        let res_dir = if lib_mode && target_name == "lib-apple" {
                            project_cfg
                                .resolve_path(&format!("{lib_root_rel}/apple"))
                                .join("Sources")
                                .join(&swift_module_name)
                                .join("Resources")
                        } else {
                            out_path
                                .parent()
                                .unwrap_or(&project_cfg.root_dir)
                                .join("Resources")
                        };
                        let emitted_any = emit_swiftui_mounted_resources(
                            graph,
                            &project_cfg.root_dir,
                            &res_dir,
                            &target_name,
                            check_only,
                            &mut emitted_apple_resources,
                            &mut emitted_reports,
                            &mut drifted,
                            &mut compile_errors,
                        );
                        if emitted_any {
                            lib_apple_has_resources = true;
                        }
                    }
                    Err(e) => compile_errors.push(format!("{path_str} (swiftui): {e}")),
                }
            }

            // 4. Android Jetpack Compose (Kotlin)
            let compose_target_ok = if lib_mode {
                entry_target == "compose"
            } else if explicit_html && has_explicit_compose_files {
                allows_html_fallback
            } else {
                matches!(entry_target, "compose" | "any" | "html")
            };
            if want_compose && has_code_decls && compose_target_ok {
                let mut compose_target_chain = vec![target_name.clone()];
                compose_target_chain.extend(target_cfg.fallback.iter().cloned());
                let opts = ComposeOptions {
                    package: target_cfg
                        .package
                        .clone()
                        .unwrap_or_else(|| "paperclip.generated".to_string()),
                    target_chain: compose_target_chain,
                    strict_native: lib_mode,
                    platform_bindings: collect_platform_bindings(&registry, "compose"),
                    ..Default::default()
                };
                match compile_compose_with_options(graph, &opts) {
                    Ok(out) => {
                        let out_path = native_output_path(&project_cfg, target_cfg, pc_path, "kt");
                        record_artifact(
                            &out_path,
                            &out.kotlin,
                            &target_name,
                            "compose",
                            check_only,
                            &mut emitted_reports,
                            &mut drifted,
                            &mut compile_errors,
                        );
                    }
                    Err(e) => compile_errors.push(format!("{path_str} (compose): {e}")),
                }
            }
        }

        if let Some(ref main_css) = target_cfg.main_css {
            let main_path = project_cfg.resolve_path(main_css);
            let combined = main_css_chunks.join("\n");
            record_artifact(
                &main_path,
                &combined,
                &target_name,
                "main_css",
                check_only,
                &mut emitted_reports,
                &mut drifted,
                &mut compile_errors,
            );
        }

        // Zero-bundler-config Web package manifest & barrel (`index.js` + `index.d.ts` + `package.json`)
        if lib_mode && target_name == "lib-web" {
            let web_dir = project_cfg.resolve_path(&format!("{lib_root_rel}/web"));
            lib_web_exports.sort();
            lib_web_exports.dedup();
            let barrel_js = if lib_web_exports.is_empty() {
                "export {};\n".to_string()
            } else {
                lib_web_exports
                    .iter()
                    .map(|rel| format!("export * from '{rel}';"))
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n"
            };
            record_artifact(
                &web_dir.join("index.js"),
                &barrel_js,
                &target_name,
                "lib_barrel_js",
                check_only,
                &mut emitted_reports,
                &mut drifted,
                &mut compile_errors,
            );
            record_artifact(
                &web_dir.join("index.d.ts"),
                &barrel_js,
                &target_name,
                "lib_barrel_dts",
                check_only,
                &mut emitted_reports,
                &mut drifted,
                &mut compile_errors,
            );
            let pkg_json = serde_json::to_string_pretty(&json!({
                "name": project_slug,
                "version": "0.1.0",
                "type": "module",
                "sideEffects": ["./styles.css"],
                "exports": {
                    ".": {
                        "types": "./index.d.ts",
                        "import": "./index.js"
                    },
                    "./styles.css": "./styles.css"
                },
                "peerDependencies": {
                    "react": ">=18.0.0"
                }
            }))
            .unwrap_or_default()
                + "\n";
            record_artifact(
                &web_dir.join("package.json"),
                &pkg_json,
                &target_name,
                "lib_package_json",
                check_only,
                &mut emitted_reports,
                &mut drifted,
                &mut compile_errors,
            );
        }

        // Apple SwiftPM package manifest (`Package.swift` + shared `PaperclipRuntime.swift` for Swift 6 + SwiftUI)
        if lib_mode && target_name == "lib-apple" && lib_apple_has_swift {
            let apple_dir = project_cfg.resolve_path(&format!("{lib_root_rel}/apple"));
            let runtime_path = apple_dir
                .join("Sources")
                .join(&swift_module_name)
                .join("PaperclipRuntime.swift");
            record_artifact(
                &runtime_path,
                &swift_paperclip_runtime(),
                &target_name,
                "swiftui_runtime",
                check_only,
                &mut emitted_reports,
                &mut drifted,
                &mut compile_errors,
            );
            let resources_clause = if lib_apple_has_resources {
                ", resources: [.process(\"Resources\")]"
            } else {
                ""
            };
            let package_swift = format!(
                "// swift-tools-version: 6.0\n\
// Generated by `dotwork build --lib`. Zero WebView — native SwiftUI 6 + reactive @Environment ThemeValues.\n\
import PackageDescription\n\n\
let package = Package(\n\
    name: \"{swift_module_name}\",\n\
    platforms: [.iOS(.v17), .macOS(.v14)],\n\
    products: [\n\
        .library(name: \"{swift_module_name}\", targets: [\"{swift_module_name}\"]),\n\
    ],\n\
    targets: [\n\
        .target(name: \"{swift_module_name}\", path: \"Sources/{swift_module_name}\"{resources_clause}),\n\
    ]\n\
)\n"
            );
            record_artifact(
                &apple_dir.join("Package.swift"),
                &package_swift,
                &target_name,
                "swiftpm_manifest",
                check_only,
                &mut emitted_reports,
                &mut drifted,
                &mut compile_errors,
            );
        }
    }

    // 5. A2UI v1.0 `catalog.json` export (`--a2ui` or automatically emitted in `--lib` mode)
    if lib_mode || opts.a2ui_out.is_some() {
        let a2ui_path = match &opts.a2ui_out {
            Some(Some(custom)) => project_cfg.resolve_path(custom),
            Some(None) if lib_mode => project_cfg.resolve_path(&format!("{lib_root_rel}/a2ui/catalog.json")),
            Some(None) => project_cfg.resolve_path("dist/a2ui/catalog.json"),
            None => project_cfg.resolve_path(&format!("{lib_root_rel}/a2ui/catalog.json")),
        };
        let graph_refs: Vec<&PcGraph> = graphs.iter().map(|(_, g)| g).collect();
        let a2ui_opts = A2uiCatalogOptions {
            catalog_id: format!("dotwork/{project_slug}"),
            title: to_pascal_case(&project_slug),
            description: format!(
                "A2UI v1.0 multi-target component catalog generated from `{project_slug}` Paperclip contracts."
            ),
            base_dir: Some(project_cfg.root_dir.to_string_lossy().to_string()),
            allowlist: opts.a2ui_allow.clone(),
            global_hidden_props: opts.a2ui_hide_props.clone(),
            ..Default::default()
        };
        match export_a2ui_catalog_json(&graph_refs, &a2ui_opts) {
            Ok(catalog_json) => {
                record_artifact(
                    &a2ui_path,
                    &(catalog_json + "\n"),
                    "a2ui",
                    "a2ui_catalog",
                    check_only,
                    &mut emitted_reports,
                    &mut drifted,
                    &mut compile_errors,
                );
            }
            Err(e) => compile_errors.push(format!("a2ui catalog: {e}")),
        }
    }

    let ok = compile_errors.is_empty() && drifted.is_empty();

    if json_output {
        let payload = json!({
            "ok": ok,
            "config": project_cfg.config_path.as_ref().map(|p| p.display().to_string()),
            "packageMode": package_mode,
            "outDir": package_out_dir_rel,
            "checkOnly": check_only,
            "inputCount": graphs.len(),
            "targetCount": active_targets.len(),
            "cacheHits": cache.parse_hits(),
            "cacheMisses": cache.parse_misses(),
            "files": emitted_reports,
            "drifted": drifted,
            "warnings": warnings,
            "errors": compile_errors,
        });
        let encoded = if ndjson_line {
            serde_json::to_string(&payload)
        } else {
            serde_json::to_string_pretty(&payload)
        };
        println!("{}", encoded.unwrap_or_else(|_| "{}".to_string()));
    } else {
        for warn in &warnings {
            eprintln!("dotwork build: warning: {warn}");
        }
        for err in &compile_errors {
            eprintln!("dotwork build: {err}");
        }
        if !drifted.is_empty() {
            eprintln!("dotwork build: generated files are out of sync with `.pc` sources:");
            for d in &drifted {
                eprintln!("  - {d}");
            }
        } else if compile_errors.is_empty() {
            let changed_count = emitted_reports
                .iter()
                .filter(|r| r["changed"].as_bool().unwrap_or(false))
                .count();
            if check_only {
                println!(
                    "dotwork build --check: {} artifact(s) up to date across {} target(s).",
                    emitted_reports.len(),
                    active_targets.len()
                );
            } else {
                println!(
                    "dotwork build: {} artifact(s) ({} updated) across {} target(s).",
                    emitted_reports.len(),
                    changed_count,
                    active_targets.len()
                );
            }
        }
    }

    if ok {
        exit::DONE
    } else {
        exit::COMMAND_ERROR
    }
}

#[allow(clippy::too_many_arguments)]
fn record_artifact(
    out_path: &Path,
    content: &str,
    target_name: &str,
    kind: &str,
    check_only: bool,
    reports: &mut Vec<Value>,
    drifted: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    let existing = fs::read_to_string(out_path).ok();
    let unchanged = existing.as_deref() == Some(content);
    let path_str = out_path.display().to_string();

    if check_only {
        if !unchanged {
            drifted.push(path_str.clone());
        }
        reports.push(json!({
            "path": path_str,
            "target": target_name,
            "kind": kind,
            "changed": false,
            "drifted": !unchanged,
            "bytes": content.len(),
        }));
        return;
    }

    if !unchanged {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(e) = fs::create_dir_all(parent) {
                    errors.push(format!("create_dir_all {}: {e}", parent.display()));
                    return;
                }
            }
        }
        if let Err(e) = fs::write(out_path, content) {
            errors.push(format!("write {}: {e}", out_path.display()));
            return;
        }
    }

    reports.push(json!({
        "path": path_str,
        "target": target_name,
        "kind": kind,
        "changed": !unchanged,
        "drifted": false,
        "bytes": content.len(),
    }));
}

fn target_wants(target: &TargetEmitConfig, kind: &str) -> bool {
    if target.emit.is_empty() {
        return matches!(kind, "react.tsx" | "css");
    }
    target.emit.iter().any(|e| {
        let base = e.split(':').next().unwrap_or(e.as_str()).to_ascii_lowercase();
        match kind {
            "react.tsx" => matches!(base.as_str(), "react.tsx" | "react" | "tsx"),
            "react.js" => matches!(base.as_str(), "react.js" | "js" | "esm"),
            "react.d.ts" => matches!(base.as_str(), "react.d.ts" | "dts" | "d.ts"),
            "swiftui" => matches!(base.as_str(), "swiftui" | "swift"),
            "compose" => matches!(base.as_str(), "compose" | "kotlin" | "kt"),
            other => base == other,
        }
    })
}

fn target_token_formats(target: &TargetEmitConfig) -> Vec<(String, TokenExportFormat)> {
    let mut out = Vec::new();
    for entry in &target.emit {
        if entry == "tokens" {
            out.push(("json".to_string(), TokenExportFormat::DtcgJson));
        } else if let Some(rest) = entry.strip_prefix("tokens:") {
            if let Some(fmt) = TokenExportFormat::parse(rest) {
                out.push((rest.to_ascii_lowercase(), fmt));
            }
        }
    }
    out
}

fn canonical_key(p: &Path) -> String {
    fs::canonicalize(p)
        .unwrap_or_else(|_| p.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn package_output_base_path(
    cfg: &DotworkProjectConfig,
    target: &TargetEmitConfig,
    pc_dir: &Path,
    pc_path: &Path,
) -> String {
    let out_dir = target.out_dir.as_deref().unwrap_or("dist/pc");
    let out_root = cfg.resolve_path(out_dir);
    let rel = pc_path
        .strip_prefix(pc_dir)
        .map(Path::to_path_buf)
        .or_else(|_| {
            let cp = fs::canonicalize(pc_path)?;
            let cd = fs::canonicalize(pc_dir)?;
            Ok::<PathBuf, std::io::Error>(
                cp.strip_prefix(&cd)
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|_| PathBuf::from(pc_path.file_name().unwrap_or_default())),
            )
        })
        .unwrap_or_else(|_| PathBuf::from(pc_path.file_name().unwrap_or_default()));
    out_root.join(rel).to_string_lossy().into_owned()
}

fn output_base_path(
    cfg: &DotworkProjectConfig,
    target: &TargetEmitConfig,
    pc_path: &Path,
) -> String {
    let Some(ref out_dir) = target.out_dir else {
        return pc_path.to_string_lossy().into_owned();
    };
    let out_root = cfg.resolve_path(out_dir);
    let rel = pc_path
        .strip_prefix(&cfg.root_dir)
        .map(Path::to_path_buf)
        .or_else(|_| {
            let cp = fs::canonicalize(pc_path)?;
            let cr = fs::canonicalize(&cfg.root_dir)?;
            Ok::<PathBuf, std::io::Error>(
                cp.strip_prefix(&cr)
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|_| PathBuf::from(pc_path.file_name().unwrap_or_default())),
            )
        })
        .unwrap_or_else(|_| PathBuf::from(pc_path.file_name().unwrap_or_default()));
    out_root.join(rel).to_string_lossy().into_owned()
}

fn native_output_path(
    cfg: &DotworkProjectConfig,
    target: &TargetEmitConfig,
    pc_path: &Path,
    ext: &str,
) -> PathBuf {
    let stem = pc_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Generated");
    let pascal = to_pascal_case(stem);
    let filename = format!("{pascal}.{ext}");
    if let Some(ref out_dir) = target.out_dir {
        cfg.resolve_path(out_dir).join(filename)
    } else {
        pc_path.with_file_name(filename)
    }
}

fn token_output_path(
    cfg: &DotworkProjectConfig,
    target: &TargetEmitConfig,
    pc_path: &Path,
    fmt_label: &str,
) -> PathBuf {
    let stem = pc_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("tokens");
    let filename = match fmt_label {
        "swift" => format!("{}Tokens.swift", to_pascal_case(stem)),
        other => format!("{stem}.tokens.{other}"),
    };
    if let Some(ref out_dir) = target.out_dir {
        cfg.resolve_path(out_dir).join(filename)
    } else {
        pc_path.with_file_name(filename)
    }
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

#[allow(clippy::too_many_arguments)]
fn emit_swiftui_mounted_resources(
    graph: &PcGraph,
    project_root: &Path,
    resources_dir: &Path,
    target_name: &str,
    check_only: bool,
    emitted_paths: &mut BTreeSet<PathBuf>,
    emitted_reports: &mut Vec<Value>,
    drifted: &mut Vec<String>,
    compile_errors: &mut Vec<String>,
) -> bool {
    use dotwork_compiler::export::{
        bundle_for_book, bundle_from_skin_source_with_remix, BuildOptions, Container, ExportError,
        Remix, Runners,
    };
    use dotwork_runtime::schema::skin::SKIN_FILE;
    use dotwork_runtime::schema::Platform;

    let mut emitted_any = false;
    let mut cached_paintings: Option<serde_json::Map<String, Value>> = None;
    for (file, doc) in &graph.documents {
        if file == &graph.entry {
            continue;
        }
        let child_target = doc.effective_target();
        if matches!(child_target, "any" | "html" | "swiftui" | "compose") {
            continue;
        }
        let stem = Path::new(file)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("asset");
        let child_graph = PcGraph {
            entry: file.clone(),
            documents: graph.documents.clone(),
            resolved_imports: graph.resolved_imports.clone(),
            resolved_import_targets: graph.resolved_import_targets.clone(),
            file_packages: graph.file_packages.clone(),
            file_module_ids: graph.file_module_ids.clone(),
        };

        match child_target {
            "custom/lottie" => {
                let out_path = resources_dir.join(format!("{stem}.json"));
                if !emitted_paths.insert(out_path.clone()) {
                    emitted_any = true;
                    continue;
                }
                let bake_opts = dotwork_paperclip::LottieBakeOptions {
                    asset_stem: Some(stem),
                    base_dir: Some(project_root),
                    ..Default::default()
                };
                match dotwork_paperclip::bake_lottie_json(&child_graph, &bake_opts) {
                    Ok(baked) => {
                        record_artifact(
                            &out_path,
                            &(baked.json_string + "\n"),
                            target_name,
                            "lottie_json",
                            check_only,
                            emitted_reports,
                            drifted,
                            compile_errors,
                        );
                        emitted_any = true;
                    }
                    Err(e) => compile_errors.push(format!("{file} (lottie json): {e}")),
                }
            }
            "dotwork/brushwork" => {
                let out_path = resources_dir.join(format!("{stem}.dotwork"));
                if !emitted_paths.insert(out_path.clone()) {
                    emitted_any = true;
                    continue;
                }
                let paintings = cached_paintings.get_or_insert_with(|| {
                    dotwork_paperclip::load_brushwork_paintings(Some(project_root), None)
                });
                let lowered = if paintings.is_empty() {
                    dotwork_paperclip::lower_book(&child_graph, None)
                } else {
                    dotwork_paperclip::lower_book_with_paintings(&child_graph, None, paintings)
                };
                match lowered {
                    Ok(book) => {
                        let build_opts = BuildOptions {
                            platforms: vec![Platform::Ios],
                            ..BuildOptions::default()
                        };
                        match bundle_for_book(&book, stem, &build_opts)
                            .and_then(|packed| packed.to_bytes(Container::Zip))
                        {
                            Ok(bytes) => {
                                record_bytes_artifact(
                                    &out_path,
                                    &bytes,
                                    target_name,
                                    "dotwork_apple_bundle",
                                    check_only,
                                    emitted_reports,
                                    drifted,
                                    compile_errors,
                                );
                                emitted_any = true;
                            }
                            Err(e) => {
                                compile_errors.push(format!("{file} (apple dotwork): {e}"));
                            }
                        }
                    }
                    Err(e) => compile_errors.push(format!("{file} (brushwork lower): {e}")),
                }
            }
            "dotwork/skin" => {
                let out_path = resources_dir.join(format!("{stem}.dotwork"));
                if !emitted_paths.insert(out_path.clone()) {
                    emitted_any = true;
                    continue;
                }
                match dotwork_paperclip::lower_skin(&child_graph, None) {
                    Ok(skin) => {
                        let base_dir = Path::new(file)
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty() && p.is_dir())
                            .unwrap_or(project_root);
                        let (virtual_skin, remapped) =
                            dotwork_paperclip::prepare_virtual_skin_entries(base_dir, &skin);
                        let skin_json = match serde_json::to_vec(&virtual_skin) {
                            Ok(v) => v,
                            Err(e) => {
                                compile_errors.push(format!("{file} (skin serialize): {e}"));
                                continue;
                            }
                        };
                        let virtual_skin_path = base_dir.join(SKIN_FILE);
                        let read = |path: &Path| {
                            if path == virtual_skin_path {
                                Ok(skin_json.clone())
                            } else {
                                let target_path =
                                    remapped.get(path).map(PathBuf::as_path).unwrap_or(path);
                                fs::read(target_path).map_err(|e| ExportError::Io {
                                    path: target_path.to_path_buf(),
                                    message: e.to_string(),
                                })
                            }
                        };
                        let build_opts = BuildOptions {
                            platforms: vec![Platform::Ios],
                            ..BuildOptions::default()
                        };
                        let remix = Remix {
                            platforms: Some(vec![Platform::Ios]),
                            ..Remix::default()
                        };
                        match bundle_from_skin_source_with_remix(
                            base_dir,
                            &read,
                            None,
                            &build_opts,
                            &remix,
                            Runners::new(),
                        )
                        .and_then(|(packed, _)| packed.to_bytes(Container::Auto))
                        {
                            Ok(bytes) => {
                                record_bytes_artifact(
                                    &out_path,
                                    &bytes,
                                    target_name,
                                    "dotwork_apple_bundle",
                                    check_only,
                                    emitted_reports,
                                    drifted,
                                    compile_errors,
                                );
                                emitted_any = true;
                            }
                            Err(e) => {
                                compile_errors.push(format!("{file} (apple skin bundle): {e}"));
                            }
                        }
                    }
                    Err(e) => compile_errors.push(format!("{file} (skin lower): {e}")),
                }
            }
            other => {
                let out_path = resources_dir.join(format!("{stem}.dotwork"));
                match dotwork_paperclip::compile_portable_gpu_pc_bundle(
                    &child_graph,
                    other,
                    None,
                    Some(project_root),
                    None,
                ) {
                    Ok(Some(bytes)) => {
                        if !emitted_paths.insert(out_path.clone()) {
                            emitted_any = true;
                            continue;
                        }
                        record_bytes_artifact(
                            &out_path,
                            &bytes,
                            target_name,
                            "dotwork_apple_bundle",
                            check_only,
                            emitted_reports,
                            drifted,
                            compile_errors,
                        );
                        emitted_any = true;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        compile_errors.push(format!("{file} (portable-gpu apple bundle): {e}"));
                    }
                }
            }
        }
    }
    emitted_any
}

#[allow(clippy::too_many_arguments)]
fn record_bytes_artifact(
    path: &Path,
    bytes: &[u8],
    target_name: &str,
    kind: &str,
    check_only: bool,
    emitted_reports: &mut Vec<Value>,
    drifted: &mut Vec<String>,
    compile_errors: &mut Vec<String>,
) {
    let existing = fs::read(path).ok();
    let unchanged = existing.as_deref() == Some(bytes);
    if check_only {
        if !unchanged {
            drifted.push(path.display().to_string());
        }
        emitted_reports.push(json!({
            "target": target_name,
            "kind": kind,
            "path": path.display().to_string(),
            "changed": !unchanged,
        }));
        return;
    }
    if !unchanged {
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                compile_errors.push(format!("create_dir_all {}: {e}", parent.display()));
                return;
            }
        }
        if let Err(e) = fs::write(path, bytes) {
            compile_errors.push(format!("write {}: {e}", path.display()));
            return;
        }
    }
    emitted_reports.push(json!({
        "target": target_name,
        "kind": kind,
        "path": path.display().to_string(),
        "changed": !unchanged,
    }));
}
