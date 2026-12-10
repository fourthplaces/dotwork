//! `dotwork import` CLI command and standalone MCP `paperclip_import` handler.
//!
//! Deterministically translates familiar constrained HTML/JSX + Tailwind + CSS (or CSS `:root`
//! variables) into canonical tokenized `.pc` targeting `html`, `swiftui`, or `compose`, and
//! optionally verifies + captures a headless browser visual contact sheet in a single call.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use dotwork_paperclip::{detect_workspace_token_file, verify_pc_workspace, VerifyRequest};
use paperclip::{
    collect_document_frames, next_non_overlapping_frame_origin, parse_document, CanvasFrameRect,
    DiagnosticSeverity, LintConfig, LintPreset, PcFileKind, DEFAULT_FRAME_GAP_PX,
};
use paperclip_html::{
    apply_html_lens_to_pc, import_css_tokens_to_pc, import_html_to_pc, project_pc_to_html_lens,
    ComponentImportEntry, ContractBinding, ImportOptions, ImportTarget, StyleMixinCatalog,
    TokenCatalog,
};
use serde_json::{json, Value};

use crate::agent_cmd::{collect_workspace_pc_and_schemas, execute_verify_local, resolve_project_root_or};
use crate::exit;

const IMPORT_USAGE: &str = "\
Usage: dotwork import [<file.html|file.tsx|file.css|->] [--out <file.pc>] [--name <ComponentName>]
                      [--target html|swiftui|compose] [--tokens <tokens.pc>]
                      [--from auto|html|tailwind|tokens] [--strict] [--verify|--no-verify]
                      [--visual] [--no-a11y] [--json]

Deterministically translates constrained HTML/JSX + Tailwind + CSS into canonical tokenized `.pc`
(or CSS `:root` / `@theme` custom properties into `tokens.pc`).";

pub fn run_import_cli(args: &[String]) -> u8 {
    let mut input_path: Option<String> = None;
    let mut url_source: Option<String> = None;
    let mut batch_manifest: Option<String> = None;
    let mut bundle_mode = false;
    let mut board_out_png: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut component_name: Option<String> = None;
    let mut target_str: Option<String> = None;
    let mut tokens_path: Option<String> = None;
    let mut from_mode = "auto".to_string();
    let mut frame_size: Option<(u32, u32)> = None;
    let mut strict = false;
    let mut verify_flag: Option<bool> = None;
    let mut visual = false;
    let mut auto_a11y = true;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{IMPORT_USAGE}");
                return exit::DONE;
            }
            "--batch" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --batch requires a manifest.json path.");
                    return exit::USAGE;
                }
                batch_manifest = Some(args[i].clone());
            }
            "--bundle" => bundle_mode = true,
            "--board" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --board requires an output PNG path.");
                    return exit::USAGE;
                }
                board_out_png = Some(args[i].clone());
            }
            "--url" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --url requires an http(s):// or file:// URL.");
                    return exit::USAGE;
                }
                url_source = Some(args[i].clone());
            }
            "--frame" => {
                let mut parsed = (440u32, 320u32);
                if let Some(next) = args.get(i + 1) {
                    if let Some((w_s, h_s)) = next.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w_s.parse::<u32>(), h_s.parse::<u32>()) {
                            parsed = (w.max(240), h.max(160));
                            i += 1;
                        }
                    }
                }
                frame_size = Some(parsed);
            }
            "--out" | "-o" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --out requires a file path.");
                    return exit::USAGE;
                }
                out_path = Some(args[i].clone());
            }
            "--name" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --name requires a component name.");
                    return exit::USAGE;
                }
                component_name = Some(args[i].clone());
            }
            "--target" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --target requires html, swiftui, or compose.");
                    return exit::USAGE;
                }
                target_str = Some(args[i].clone());
            }
            "--tokens" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --tokens requires a tokens.pc path.");
                    return exit::USAGE;
                }
                tokens_path = Some(args[i].clone());
            }
            "--from" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --from requires auto, html, tailwind, or tokens.");
                    return exit::USAGE;
                }
                from_mode = args[i].clone();
            }
            "--strict" => strict = true,
            "--verify" => verify_flag = Some(true),
            "--no-verify" => verify_flag = Some(false),
            "--visual" => {
                visual = true;
                verify_flag = Some(true);
            }
            "--no-a11y" => auto_a11y = false,
            "--json" => as_json = true,
            flag if flag.starts_with('-') && flag != "-" => {
                eprintln!("dotwork import: unknown flag `{flag}`.\n{IMPORT_USAGE}");
                return exit::USAGE;
            }
            pos => {
                if input_path.is_none() {
                    input_path = Some(pos.to_string());
                } else {
                    eprintln!("dotwork import: unexpected positional argument `{pos}`.");
                    return exit::USAGE;
                }
            }
        }
        i += 1;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    // Fast Path 1: In-process Rust Batch Gate (`dotwork import --batch manifest.json`).
    if let Some(ref manifest_path) = batch_manifest {
        match execute_batch_manifest_import(&cwd, manifest_path, strict) {
            Ok(val) => {
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                    );
                } else {
                    let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let total = val.get("sliceCount").and_then(Value::as_u64).unwrap_or(0);
                    let passed = val.get("passedCount").and_then(Value::as_u64).unwrap_or(0);
                    let ms = val.get("elapsedMs").and_then(Value::as_u64).unwrap_or(0);
                    println!(
                        "{} Batch imported & verified {passed}/{total} slice(s) in {ms}ms",
                        if ok { "OK" } else { "FAIL" }
                    );
                }
                return if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    exit::DONE
                } else {
                    exit::COMMAND_ERROR
                };
            }
            Err(msg) => {
                if as_json {
                    println!("{}", json!({ "ok": false, "error": msg }));
                } else {
                    eprintln!("dotwork import --batch: {msg}");
                }
                return exit::COMMAND_ERROR;
            }
        }
    }

    let source = if let Some(ref url) = url_source {
        match fetch_dom_via_chrome(url) {
            Ok(dom) => dom,
            Err(e) => {
                eprintln!("dotwork import --url: {e}");
                return exit::COMMAND_ERROR;
            }
        }
    } else {
        match input_path.as_deref() {
            None | Some("-") => {
                let mut buf = String::new();
                if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
                    eprintln!("dotwork import: failed to read stdin: {e}");
                    return exit::COMMAND_ERROR;
                }
                buf
            }
            Some(p) => match fs::read_to_string(p) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("dotwork import: failed to read `{p}`: {e}");
                    return exit::COMMAND_ERROR;
                }
            },
        }
    };

    if bundle_mode {
        match execute_bundle_import(&cwd, &source, target_str.as_deref(), strict, board_out_png.as_deref()) {
            Ok(val) => {
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                    );
                } else {
                    let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let n = val.get("fileCount").and_then(Value::as_u64).unwrap_or(0);
                    let ms = val.get("elapsedMs").and_then(Value::as_u64).unwrap_or(0);
                    println!(
                        "{} Imported & verified {n}-file bundle in {ms}ms",
                        if ok { "OK" } else { "FAIL" }
                    );
                }
                return if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    exit::DONE
                } else {
                    exit::COMMAND_ERROR
                };
            }
            Err(msg) => {
                if as_json {
                    println!("{}", json!({ "ok": false, "error": msg }));
                } else {
                    eprintln!("dotwork import --bundle: {msg}");
                }
                return exit::COMMAND_ERROR;
            }
        }
    }

    if from_mode == "auto" {
        if input_path
            .as_deref()
            .is_some_and(|p| p.ends_with(".css"))
            || (source.contains(":root") && !source.contains('<'))
        {
            from_mode = "tokens".to_string();
        }
    }

    let do_verify = verify_flag.unwrap_or(out_path.is_some());

    match execute_import_local_with_frame(
        &cwd,
        &source,
        &from_mode,
        target_str.as_deref(),
        component_name.as_deref(),
        tokens_path.as_deref(),
        out_path.as_deref(),
        frame_size,
        strict,
        do_verify,
        visual,
        auto_a11y,
    ) {
        Ok((val, _png)) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                );
            } else if let Some(ref out_file) = out_path {
                let comp = val
                    .get("componentName")
                    .and_then(Value::as_str)
                    .unwrap_or("Component");
                let snapped = val
                    .get("snappedTokens")
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0);
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(true);
                println!(
                    "{} Imported `{comp}` -> `{out_file}` ({snapped} token snap(s))",
                    if ok { "OK" } else { "WARN" }
                );
                if let Some(v) = val.get("verification") {
                    let valid = v.get("valid").and_then(Value::as_bool).unwrap_or(false);
                    let errs = v.get("errorCount").and_then(Value::as_u64).unwrap_or(0);
                    let warns = v.get("warningCount").and_then(Value::as_u64).unwrap_or(0);
                    println!(
                        "   verify: {} ({errs} error(s), {warns} warning(s))",
                        if valid { "PASS" } else { "FAIL" }
                    );
                }
                if let Some(vm) = val.get("visualMatrix") {
                    let lp = vm.get("layoutPassed").and_then(Value::as_bool).unwrap_or(false);
                    let cases = vm.get("caseCount").and_then(Value::as_u64).unwrap_or(0);
                    let sheet = vm.get("contactSheetPath").and_then(Value::as_str).unwrap_or("");
                    println!(
                        "   visual: {} ({cases} states) -> {sheet}",
                        if lp { "LAYOUT OK" } else { "LAYOUT DEFECTS" }
                    );
                }
            } else if let Some(pc) = val.get("pcSource").and_then(Value::as_str) {
                print!("{pc}");
            }

            if val.get("ok").and_then(Value::as_bool).unwrap_or(true) {
                exit::DONE
            } else {
                exit::COMMAND_ERROR
            }
        }
        Err(msg) => {
            if as_json {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("dotwork import: {msg}");
            }
            exit::COMMAND_ERROR
        }
    }
}

/// Shared execution for `dotwork import` CLI and standalone MCP `paperclip_import`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_import_local(
    cwd: &Path,
    source: &str,
    from_mode: &str,
    target_str: Option<&str>,
    component_name: Option<&str>,
    explicit_tokens_path: Option<&str>,
    out_path: Option<&str>,
    strict: bool,
    verify: bool,
    visual: bool,
    auto_a11y: bool,
) -> Result<(Value, Option<Vec<u8>>), String> {
    execute_import_local_with_frame(
        cwd,
        source,
        from_mode,
        target_str,
        component_name,
        explicit_tokens_path,
        out_path,
        None,
        strict,
        verify,
        visual,
        auto_a11y,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_import_local_with_frame(
    cwd: &Path,
    source: &str,
    from_mode: &str,
    target_str: Option<&str>,
    component_name: Option<&str>,
    explicit_tokens_path: Option<&str>,
    out_path: Option<&str>,
    frame_size: Option<(u32, u32)>,
    strict: bool,
    verify: bool,
    visual: bool,
    auto_a11y: bool,
) -> Result<(Value, Option<Vec<u8>>), String> {
    let anchor = out_path
        .map(|p| {
            let pb = PathBuf::from(p);
            if pb.is_absolute() { pb } else { cwd.join(pb) }
        })
        .unwrap_or_else(|| cwd.to_path_buf());
    let project_root = resolve_project_root_or(&anchor, cwd);

    // Mode 1: CSS `:root` / `@theme` custom properties -> `tokens.pc`.
    if from_mode.eq_ignore_ascii_case("tokens") {
        let pc_source = import_css_tokens_to_pc(source);
        if let Some(out_rel) = out_path {
            let full = resolve_out_path(cwd, out_rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
            }
            fs::write(&full, &pc_source)
                .map_err(|e| format!("write {}: {e}", full.display()))?;
        }
        let val = json!({
            "ok": true,
            "mode": "tokens",
            "outPath": out_path,
            "pcSource": pc_source,
        });
        return Ok((val, None));
    }

    // Mode 2: HTML / JSX + Tailwind + CSS -> component `.pc`.
    let target = match target_str {
        Some(t) => ImportTarget::parse(t)?,
        None => ImportTarget::Html,
    };

    let (pc_files, _schemas) = collect_workspace_pc_and_schemas(&project_root);
    let token_file_rel = if let Some(tp) = explicit_tokens_path {
        let full = if Path::new(tp).is_absolute() {
            PathBuf::from(tp)
        } else {
            cwd.join(tp)
        };
        let content = fs::read_to_string(&full)
            .map_err(|e| format!("Failed to read tokens file `{tp}`: {e}"))?;
        let rel = full
            .strip_prefix(&project_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| tp.replace('\\', "/"));
        Some((rel, content))
    } else {
        detect_workspace_token_file(&pc_files).map(|(p, c)| (p.to_string(), c.to_string()))
    };

    let (token_catalog, token_import_rel) = if let Some((tok_rel, tok_src)) = token_file_rel {
        let catalog = TokenCatalog::from_tokens_pc(&tok_src);
        let import_rel = out_path
            .map(|out_p| compute_relative_import(&project_root, cwd, out_p, &tok_rel))
            .unwrap_or_else(|| format!("./{tok_rel}"));
        (catalog, Some(import_rel))
    } else {
        (TokenCatalog::default(), None)
    };

    let components = discover_workspace_components(
        &project_root,
        cwd,
        out_path,
        target,
        &pc_files,
    );

    let computed_frame = frame_size.map(|(fw, fh)| {
        let mut existing_frames: Vec<CanvasFrameRect> = Vec::new();
        for (rel, src) in &pc_files {
            if let Ok(doc) = parse_document(src, rel) {
                existing_frames.extend(collect_document_frames(&doc));
            }
        }
        let (x, y) = next_non_overlapping_frame_origin(
            &existing_frames,
            fw as f64,
            fh as f64,
            None,
            DEFAULT_FRAME_GAP_PX,
        );
        (x.round() as i32, y.round() as i32, fw, fh)
    });

    let style_mixins = discover_workspace_style_mixins(&project_root, cwd, out_path, &pc_files);

    let opts = ImportOptions {
        target,
        component_name: component_name.map(str::to_string),
        token_import: token_import_rel,
        token_alias: "t".to_string(),
        tokens: token_catalog,
        components,
        style_mixins,
        contract: None,
        frame: computed_frame,
        strict_tokens: strict,
        auto_a11y,
        auto_dedupe: true,
    };

    let imported = import_html_to_pc(source, &opts);
    let mut final_pc = imported.pc_source.clone();

    if let Some(out_rel) = out_path {
        let full = resolve_out_path(cwd, out_rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        fs::write(&full, &final_pc).map_err(|e| format!("write {}: {e}", full.display()))?;
    }

    let mut verify_val: Option<Value> = None;
    let mut visual_val: Option<Value> = None;
    let mut visual_png: Option<Vec<u8>> = None;
    let mut ok = !imported.has_errors;

    if verify {
        let verify_path = out_path.unwrap_or("__imported__.pc");
        let source_override = if out_path.is_some() {
            None
        } else {
            Some(final_pc.as_str())
        };
        let preset = if strict {
            Some(LintPreset::Strict)
        } else {
            None
        };
        let extra = BTreeMap::new();
        let vres = execute_verify_local(
            cwd,
            Some(verify_path),
            source_override,
            &extra,
            true,               // auto_fix
            out_path.is_some(), // persist auto-fix when written to disk
            preset,
            Vec::new(),
        )?;
        if let Some(ref patched) = vres.fixed_source {
            final_pc = patched.clone();
        }
        if !vres.valid {
            ok = false;
        }
        verify_val = Some(serde_json::to_value(&vres).unwrap_or_else(|_| json!({})));

        if visual && target == ImportTarget::Html && vres.valid {
            let rel_for_visual = out_path.unwrap_or("__imported__.pc");
            let inline_for_visual = if out_path.is_some() {
                None
            } else {
                Some(final_pc.as_str())
            };
            let outcome = crate::visual_matrix::run_visual_matrix_for_file(
                &project_root,
                rel_for_visual,
                inline_for_visual,
                &extra,
                None,
                None,
            )?;
            if !outcome.layout_passed {
                ok = false;
            }
            if let Some(ref png_path) = outcome.contact_sheet_path {
                visual_png = fs::read(png_path).ok();
            }
            visual_val = Some(serde_json::to_value(&outcome).unwrap_or_else(|_| json!({})));
        }
    }

    let mut val = json!({
        "ok": ok,
        "componentName": imported.component_name,
        "target": imported.target,
        "outPath": out_path,
        "props": imported.props,
        "variants": imported.variants,
        "slots": imported.slots,
        "snappedTokens": imported.snapped_tokens,
        "proposedTokens": imported.proposed_tokens,
        "unmappedClasses": imported.unmapped_classes,
        "diagnostics": imported.diagnostics,
        "pcSource": final_pc,
    });
    if let Some(v) = verify_val {
        val["verification"] = v;
    }
    if let Some(vm) = visual_val {
        val["visualMatrix"] = vm;
    }
    Ok((val, visual_png))
}

fn resolve_out_path(cwd: &Path, out_rel: &str) -> PathBuf {
    let p = PathBuf::from(out_rel);
    if p.is_absolute() { p } else { cwd.join(p) }
}

fn compute_relative_import(project_root: &Path, cwd: &Path, out_path: &str, tok_rel: &str) -> String {
    let full_out = resolve_out_path(cwd, out_path);
    let out_rel = full_out
        .strip_prefix(project_root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| out_path.replace('\\', "/"));

    let out_dir_parts: Vec<&str> = out_rel
        .rsplit_once('/')
        .map(|(dir, _)| dir.split('/').filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let tok_parts: Vec<&str> = tok_rel.split('/').filter(|s| !s.is_empty()).collect();

    let mut common = 0usize;
    while common < out_dir_parts.len()
        && common < tok_parts.len().saturating_sub(1)
        && out_dir_parts[common] == tok_parts[common]
    {
        common += 1;
    }

    let ups = out_dir_parts.len().saturating_sub(common);
    let mut rel_parts: Vec<String> = Vec::new();
    if ups == 0 {
        rel_parts.push(".".to_string());
    } else {
        for _ in 0..ups {
            rel_parts.push("..".to_string());
        }
    }
    for part in &tok_parts[common..] {
        rel_parts.push((*part).to_string());
    }
    rel_parts.join("/")
}

fn discover_workspace_components(
    project_root: &Path,
    cwd: &Path,
    out_path: Option<&str>,
    target: ImportTarget,
    pc_files: &BTreeMap<String, String>,
) -> BTreeMap<String, ComponentImportEntry> {
    let mut map = BTreeMap::new();
    let self_rel = out_path.map(|p| {
        let full = resolve_out_path(cwd, p);
        full.strip_prefix(project_root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| p.replace('\\', "/"))
    });
    for (rel, src) in pc_files {
        if self_rel.as_deref() == Some(rel.as_str()) {
            continue;
        }
        let Ok(doc) = parse_document(src, rel) else {
            continue;
        };
        if doc.classify_kind() == PcFileKind::TokenFile {
            continue;
        }
        if doc.effective_target() != target.directive() {
            continue;
        }
        let import_path = out_path
            .map(|out_p| compute_relative_import(project_root, cwd, out_p, rel))
            .unwrap_or_else(|| format!("./{rel}"));
        let stem = Path::new(rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("comp");
        let ns = to_safe_namespace(stem);
        for comp in &doc.components {
            if comp.is_public {
                map.entry(comp.name.clone()).or_insert_with(|| ComponentImportEntry {
                    component_name: comp.name.clone(),
                    namespace: ns.clone(),
                    import_path: import_path.clone(),
                });
            }
        }
    }
    map
}

fn to_safe_namespace(stem: &str) -> String {
    let mut out = String::new();
    let mut cap = false;
    for ch in stem.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !out.is_empty() {
                cap = true;
            }
            continue;
        }
        if out.is_empty() {
            out.push(ch.to_ascii_lowercase());
        } else if cap {
            out.push(ch.to_ascii_uppercase());
            cap = false;
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() || out == "t" {
        "comp".to_string()
    } else {
        out
    }
}

fn fetch_dom_via_chrome(url: &str) -> Result<String, String> {
    let chrome = crate::visual_matrix::discover_chrome_binary()
        .ok_or_else(|| "Chrome/Chromium not found for `dotwork import --url`.".to_string())?;
    let out = Command::new(&chrome)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--virtual-time-budget=2500",
            "--dump-dom",
            url,
        ])
        .output()
        .map_err(|e| format!("launch Chrome: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Chrome --dump-dom failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn discover_workspace_style_mixins(
    project_root: &Path,
    cwd: &Path,
    out_path: Option<&str>,
    pc_files: &BTreeMap<String, String>,
) -> StyleMixinCatalog {
    let mut entries = Vec::new();
    let self_rel = out_path.map(|p| {
        let full = resolve_out_path(cwd, p);
        full.strip_prefix(project_root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| p.replace('\\', "/"))
    });
    for (rel, src) in pc_files {
        if self_rel.as_deref() == Some(rel.as_str()) {
            continue;
        }
        if !rel.ends_with("styles.pc") && !src.contains("public style ") {
            continue;
        }
        let import_path = out_path
            .map(|out_p| compute_relative_import(project_root, cwd, out_p, rel))
            .unwrap_or_else(|| format!("./{rel}"));
        let ns = if rel.ends_with("styles.pc") {
            "s".to_string()
        } else {
            let stem = Path::new(rel)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("s");
            to_safe_namespace(stem)
        };
        let cat = StyleMixinCatalog::from_styles_pc(src, &ns, &import_path);
        entries.extend(cat.entries);
    }
    StyleMixinCatalog { entries }
}

fn kebab_case_name(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// Single in-process Rust Batch Gate (`dotwork import --batch manifest.json`).
/// Loads `tokens.pc`, `styles.pc`, and `contracts.pc` ONCE in memory, translates every
/// `slices-html/<kebab>.tw.html` with native `ContractBinding` + `StyleMixinCatalog` + auto-DRY,
/// writes `pc/slices/<kebab>.pc`, and verifies every slice in-process in ~25-50ms total!
pub(crate) fn execute_batch_manifest_import(
    cwd: &Path,
    manifest_path: &str,
    strict: bool,
) -> Result<Value, String> {
    let t0 = Instant::now();
    let manifest_full = resolve_out_path(cwd, manifest_path);
    let project_root = manifest_full
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| cwd.to_path_buf());
    let raw_manifest = fs::read_to_string(&manifest_full)
        .map_err(|e| format!("Failed to read `{manifest_path}`: {e}"))?;
    let manifest: Value = serde_json::from_str(&raw_manifest)
        .map_err(|e| format!("Invalid manifest JSON `{manifest_path}`: {e}"))?;

    let slices = manifest
        .get("slices")
        .and_then(Value::as_array)
        .ok_or_else(|| "Manifest JSON missing `slices` array.".to_string())?;

    let (mut pc_files, extra_schemas) = collect_workspace_pc_and_schemas(&project_root);
    let token_rel_src = detect_workspace_token_file(&pc_files)
        .map(|(p, c)| (p.to_string(), c.to_string()));
    let token_catalog = token_rel_src
        .as_ref()
        .map(|(_, s)| TokenCatalog::from_tokens_pc(s))
        .unwrap_or_default();

    let contracts_rel = pc_files
        .keys()
        .find(|k| k.ends_with("contracts.pc"))
        .cloned();

    let mut slice_reports = Vec::new();
    let mut passed_count = 0usize;
    let mut failed_count = 0usize;

    // Pass 1: Translate all slices in memory & write to disk.
    let mut pending_verify: Vec<(String, String, String, Vec<String>)> = Vec::new();
    for s in slices {
        let Some(name) = s.get("name").and_then(Value::as_str) else {
            continue;
        };
        let stem = kebab_case_name(name);
        let html_rel = format!("slices-html/{stem}.tw.html");
        let pc_rel = format!("pc/slices/{stem}.pc");
        let html_full = project_root.join(&html_rel);
        let Ok(html_src) = fs::read_to_string(&html_full) else {
            failed_count += 1;
            slice_reports.push(json!({
                "slice": name,
                "ok": false,
                "error": format!("Missing {html_rel}"),
            }));
            continue;
        };

        let tok_import = token_rel_src
            .as_ref()
            .map(|(tok_rel, _)| compute_relative_import(&project_root, &project_root, &pc_rel, tok_rel));

        let style_mixins =
            discover_workspace_style_mixins(&project_root, &project_root, Some(&pc_rel), &pc_files);
        let components = discover_workspace_components(
            &project_root,
            &project_root,
            Some(&pc_rel),
            ImportTarget::Html,
            &pc_files,
        );

        let contract = contracts_rel.as_ref().map(|c_rel| {
            let mut req_props = BTreeMap::new();
            if let Some(arr) = s.get("props").and_then(Value::as_array) {
                for p in arr {
                    if let Some(pn) = p.get("name").and_then(Value::as_str) {
                        let def = p
                            .get("default")
                            .and_then(Value::as_str)
                            .unwrap_or(pn)
                            .to_string();
                        req_props.insert(pn.to_string(), def);
                    }
                }
            }
            let mut variants = BTreeMap::new();
            if let Some(vobj) = s.get("variants").and_then(Value::as_object) {
                for (g, v) in vobj {
                    if let Some(arr) = v.as_array() {
                        let arms: Vec<String> = arr
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect();
                        if !arms.is_empty() {
                            variants.insert(g.clone(), arms);
                        }
                    }
                }
            }
            let contract_name = s
                .get("contractOverride")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{name}Props"));
            ContractBinding {
                import_path: compute_relative_import(&project_root, &project_root, &pc_rel, c_rel),
                namespace: "api".to_string(),
                contract_name,
                required_props: req_props,
                variants,
            }
        });

        let opts = ImportOptions {
            target: ImportTarget::Html,
            component_name: Some(name.to_string()),
            token_import: tok_import,
            token_alias: "t".to_string(),
            tokens: token_catalog.clone(),
            components,
            style_mixins,
            contract,
            frame: None,
            strict_tokens: strict,
            auto_a11y: true,
            auto_dedupe: true,
        };

        let imported = import_html_to_pc(&html_src, &opts);
        let pc_full = project_root.join(&pc_rel);
        if let Some(parent) = pc_full.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&pc_full, &imported.pc_source)
            .map_err(|e| format!("write {}: {e}", pc_full.display()))?;
        pc_files.insert(pc_rel.clone(), imported.pc_source.clone());
        pending_verify.push((
            name.to_string(),
            pc_rel,
            imported.pc_source,
            imported.unmapped_classes,
        ));
    }

    // Pass 2: In-process Rust verification of every slice against the unified workspace graph!
    let lint_cfg = if strict {
        LintConfig::strict()
    } else {
        LintConfig::default()
    };
    for (name, pc_rel, pc_src, unmapped) in pending_verify {
        let vres = verify_pc_workspace(&VerifyRequest {
            path: pc_rel.clone(),
            source: pc_src,
            files: pc_files.clone(),
            extra_schema_jsons: extra_schemas.clone(),
            lint_config: lint_cfg.clone(),
            auto_fix: true,
            variants: Vec::new(),
        });
        if let Some(ref fixed) = vres.fixed_source {
            let _ = fs::write(project_root.join(&pc_rel), fixed);
            pc_files.insert(pc_rel.clone(), fixed.clone());
        }
        let slice_errors: Vec<String> = vres
            .diagnostics
            .iter()
            .filter(|d| d.file == pc_rel && d.severity == DiagnosticSeverity::Error)
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect();
        let slice_warnings = vres
            .diagnostics
            .iter()
            .filter(|d| d.file == pc_rel && d.severity == DiagnosticSeverity::Warning)
            .count();
        let prefer_mixin_count = vres
            .diagnostics
            .iter()
            .filter(|d| d.code == "pc.lint.prefer-mixin" || d.code == "pc.lint.extract-mixin")
            .count();
        let ok = slice_errors.is_empty();
        if ok {
            passed_count += 1;
        } else {
            failed_count += 1;
        }
        slice_reports.push(json!({
            "slice": name,
            "path": pc_rel,
            "ok": ok,
            "errorCount": slice_errors.len(),
            "warningCount": slice_warnings,
            "mixinLintCount": prefer_mixin_count,
            "tokenAdoptionPercent": vres.report_card.as_ref().map(|r| r.token_adoption_percent),
            "unmappedClasses": unmapped,
            "errors": slice_errors,
        }));
    }

    let elapsed_ms = t0.elapsed().as_millis() as u64;
    Ok(json!({
        "ok": failed_count == 0,
        "elapsedMs": elapsed_ms,
        "sliceCount": passed_count + failed_count,
        "passedCount": passed_count,
        "failedCount": failed_count,
        "slices": slice_reports,
    }))
}

/// Single-shot multi-file bundle importer (`dotwork import --bundle app.tw.html`).
/// Parses `<template data-out="pc/..." [data-frame="960x620"]>...</template>` blocks,
/// topologically orders shared components before screens, translates + verifies all files
/// in ONE in-process Rust pass, and optionally renders `dotwork board` at the end!
pub(crate) fn execute_bundle_import(
    cwd: &Path,
    bundle_source: &str,
    target_str: Option<&str>,
    strict: bool,
    board_out_png: Option<&str>,
) -> Result<Value, String> {
    let t0 = Instant::now();
    let target = match target_str {
        Some(t) => ImportTarget::parse(t)?,
        None => ImportTarget::Html,
    };
    let project_root = resolve_project_root_or(cwd, cwd);

    struct BundleItem {
        out_rel: String,
        frame: Option<(u32, u32)>,
        html: String,
        is_screen: bool,
    }

    let mut items = Vec::new();
    let mut rest = bundle_source;
    while let Some(start) = rest.find("<template") {
        let after = &rest[start..];
        let Some(open_end) = after.find('>') else {
            break;
        };
        let open_tag = &after[..open_end];
        let body_start = &after[open_end + 1..];
        let Some(close_idx) = body_start.find("</template>") else {
            break;
        };
        let body = body_start[..close_idx].trim().to_string();
        rest = &body_start[close_idx + 11..];

        let out_rel = extract_html_attr(open_tag, "data-out")
            .or_else(|| extract_html_attr(open_tag, "data-path"));
        let Some(out_rel) = out_rel else {
            continue;
        };
        let frame = extract_html_attr(open_tag, "data-frame").and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        });
        let is_screen = out_rel.contains("/screens/") || out_rel.ends_with("app.pc");
        items.push(BundleItem {
            out_rel,
            frame,
            html: body,
            is_screen,
        });
    }

    if items.is_empty() {
        return Err("No `<template data-out=\"pc/...\">...</template>` blocks found in bundle.".into());
    }

    // Topological order: components/primitives FIRST, then screens/app so PascalCase composition resolves!
    items.sort_by_key(|it| if it.is_screen { 1u8 } else { 0u8 });

    let (mut pc_files, extra_schemas) = collect_workspace_pc_and_schemas(&project_root);
    let token_rel_src = detect_workspace_token_file(&pc_files)
        .map(|(p, c)| (p.to_string(), c.to_string()));
    let token_catalog = token_rel_src
        .as_ref()
        .map(|(_, s)| TokenCatalog::from_tokens_pc(s))
        .unwrap_or_default();

    let mut existing_frames: Vec<CanvasFrameRect> = Vec::new();
    for (rel, src) in &pc_files {
        if let Ok(doc) = parse_document(src, rel) {
            existing_frames.extend(collect_document_frames(&doc));
        }
    }

    let mut file_reports = Vec::new();
    let mut passed_count = 0usize;
    let mut failed_count = 0usize;
    let lint_cfg = if strict {
        LintConfig::strict()
    } else {
        LintConfig::default()
    };

    for item in items {
        let tok_import = token_rel_src.as_ref().map(|(tok_rel, _)| {
            compute_relative_import(&project_root, &project_root, &item.out_rel, tok_rel)
        });
        let style_mixins = discover_workspace_style_mixins(
            &project_root,
            &project_root,
            Some(&item.out_rel),
            &pc_files,
        );
        let components = discover_workspace_components(
            &project_root,
            &project_root,
            Some(&item.out_rel),
            target,
            &pc_files,
        );
        let computed_frame = item.frame.map(|(fw, fh)| {
            let (x, y) = next_non_overlapping_frame_origin(
                &existing_frames,
                fw as f64,
                fh as f64,
                None,
                DEFAULT_FRAME_GAP_PX,
            );
            existing_frames.push(CanvasFrameRect {
                name: item.out_rel.clone(),
                x,
                y,
                width: fw as f64,
                height: fh as f64,
                line: 1,
                col: 1,
            });
            (x.round() as i32, y.round() as i32, fw, fh)
        });

        let opts = ImportOptions {
            target,
            component_name: None,
            token_import: tok_import,
            token_alias: "t".to_string(),
            tokens: token_catalog.clone(),
            components,
            style_mixins,
            contract: None,
            frame: computed_frame,
            strict_tokens: strict,
            auto_a11y: true,
            auto_dedupe: true,
        };

        let imported = import_html_to_pc(&item.html, &opts);
        let out_full = project_root.join(&item.out_rel);
        if let Some(parent) = out_full.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        fs::write(&out_full, &imported.pc_source)
            .map_err(|e| format!("write {}: {e}", out_full.display()))?;
        pc_files.insert(item.out_rel.clone(), imported.pc_source.clone());

        let vres = verify_pc_workspace(&VerifyRequest {
            path: item.out_rel.clone(),
            source: imported.pc_source,
            files: pc_files.clone(),
            extra_schema_jsons: extra_schemas.clone(),
            lint_config: lint_cfg.clone(),
            auto_fix: true,
            variants: Vec::new(),
        });
        if let Some(ref fixed) = vres.fixed_source {
            let _ = fs::write(&out_full, fixed);
            pc_files.insert(item.out_rel.clone(), fixed.clone());
        }
        let errs: Vec<String> = vres
            .diagnostics
            .iter()
            .filter(|d| d.file == item.out_rel && d.severity == DiagnosticSeverity::Error)
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect();
        let warns = vres
            .diagnostics
            .iter()
            .filter(|d| d.file == item.out_rel && d.severity == DiagnosticSeverity::Warning)
            .count();
        let ok = !imported.has_errors && errs.is_empty();
        if ok {
            passed_count += 1;
        } else {
            failed_count += 1;
        }
        file_reports.push(json!({
            "path": item.out_rel,
            "component": imported.component_name,
            "ok": ok,
            "errorCount": errs.len(),
            "warningCount": warns,
            "tokenAdoptionPercent": vres.report_card.as_ref().map(|r| r.token_adoption_percent),
            "unmappedClasses": imported.unmapped_classes,
            "errors": errs,
        }));
    }

    let rust_ms = t0.elapsed().as_millis() as u64;
    let board = if let Some(png_out) = board_out_png {
        Some(crate::board_cmd::execute_board_local(
            &project_root,
            None,
            Some(png_out),
            960,
            None,
            None,
        )?)
    } else {
        None
    };

    let mut out = json!({
        "ok": failed_count == 0 && board.as_ref().and_then(|b| b.get("ok")).and_then(Value::as_bool).unwrap_or(true),
        "elapsedMs": t0.elapsed().as_millis() as u64,
        "rustCompileMs": rust_ms,
        "fileCount": passed_count + failed_count,
        "passedCount": passed_count,
        "failedCount": failed_count,
        "files": file_reports,
    });
    if let Some(b) = board {
        out["board"] = b;
    }
    Ok(out)
}

fn extract_html_attr(tag_header: &str, attr_name: &str) -> Option<String> {
    let needle = format!("{attr_name}=");
    let idx = tag_header.find(&needle)?;
    let after = tag_header[idx + needle.len()..].trim_start();
    let quote = after.chars().next()?;
    if quote == '"' || quote == '\'' {
        let rest = &after[1..];
        let end = rest.find(quote)?;
        Some(rest[..end].to_string())
    } else {
        let end = after
            .find(|c: char| c.is_ascii_whitespace() || c == '>')
            .unwrap_or(after.len());
        Some(after[..end].to_string())
    }
}

// ---------------------------------------------------------------------------
// Bidirectional Lens CLI: `dotwork project` & `dotwork apply`
// ---------------------------------------------------------------------------

const PROJECT_USAGE: &str = "\
Usage: dotwork project <file.pc> [--component <Name>] [--out <lens.tw.html>] [--json]

Forward Lens: projects an existing `.pc` component into editable Constrained HTML + Tailwind
with `data-pc-id` anchors so edits can be projected back via `dotwork apply` without losing
`.pc`-only features (`@frame`, `style extends`, `transition`, `implements`, custom mounts).";

const APPLY_USAGE: &str = "\
Usage: dotwork apply <file.pc> --from <edited.tw.html|-> [--component <Name>] [--tokens <tokens.pc>]
                     [--strict] [--visual] [--dry-run] [--json]

Backward Projection: diffs edited HTML + Tailwind against `<file.pc>` by `data-pc-id`,
projects only the changed nodes/styles/variants/props back onto the `.pc` AST (preserving
untouched `@frame`, mixins, transitions, and opaque engine mounts), and verifies the result.";

pub fn run_project_cli(args: &[String]) -> u8 {
    let mut pc_path: Option<String> = None;
    let mut component: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{PROJECT_USAGE}");
                return exit::DONE;
            }
            "--component" | "-c" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork project: --component requires a component name.");
                    return exit::USAGE;
                }
                component = Some(args[i].clone());
            }
            "--out" | "-o" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork project: --out requires a file path.");
                    return exit::USAGE;
                }
                out_path = Some(args[i].clone());
            }
            "--json" => as_json = true,
            flag if flag.starts_with('-') => {
                eprintln!("dotwork project: unknown flag `{flag}`.\n{PROJECT_USAGE}");
                return exit::USAGE;
            }
            pos => {
                if pc_path.is_none() {
                    pc_path = Some(pos.to_string());
                } else {
                    eprintln!("dotwork project: unexpected positional argument `{pos}`.");
                    return exit::USAGE;
                }
            }
        }
        i += 1;
    }

    let Some(pc_file) = pc_path else {
        eprintln!("dotwork project: missing <file.pc>.\n{PROJECT_USAGE}");
        return exit::USAGE;
    };

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match execute_project_local(&cwd, &pc_file, component.as_deref(), out_path.as_deref()) {
        Ok(val) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                );
            } else if let Some(ref out_file) = out_path {
                let comp = val
                    .get("componentName")
                    .and_then(Value::as_str)
                    .unwrap_or("Component");
                let nodes = val.get("nodeCount").and_then(Value::as_u64).unwrap_or(0);
                println!("OK Projected `{comp}` ({nodes} nodes) -> `{out_file}`");
            } else if let Some(html) = val.get("html").and_then(Value::as_str) {
                print!("{html}");
            }
            exit::DONE
        }
        Err(msg) => {
            if as_json {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("dotwork project: {msg}");
            }
            exit::COMMAND_ERROR
        }
    }
}

pub fn run_apply_cli(args: &[String]) -> u8 {
    let mut pc_path: Option<String> = None;
    let mut from_path: Option<String> = None;
    let mut component: Option<String> = None;
    let mut tokens_path: Option<String> = None;
    let mut strict = false;
    let mut visual = false;
    let mut dry_run = false;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{APPLY_USAGE}");
                return exit::DONE;
            }
            "--from" | "-f" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork apply: --from requires a file path or `-` for stdin.");
                    return exit::USAGE;
                }
                from_path = Some(args[i].clone());
            }
            "--component" | "-c" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork apply: --component requires a component name.");
                    return exit::USAGE;
                }
                component = Some(args[i].clone());
            }
            "--tokens" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork apply: --tokens requires a tokens.pc path.");
                    return exit::USAGE;
                }
                tokens_path = Some(args[i].clone());
            }
            "--strict" => strict = true,
            "--visual" => visual = true,
            "--dry-run" => dry_run = true,
            "--json" => as_json = true,
            flag if flag.starts_with('-') => {
                eprintln!("dotwork apply: unknown flag `{flag}`.\n{APPLY_USAGE}");
                return exit::USAGE;
            }
            pos => {
                if pc_path.is_none() {
                    pc_path = Some(pos.to_string());
                } else {
                    eprintln!("dotwork apply: unexpected positional argument `{pos}`.");
                    return exit::USAGE;
                }
            }
        }
        i += 1;
    }

    let Some(pc_file) = pc_path else {
        eprintln!("dotwork apply: missing <file.pc>.\n{APPLY_USAGE}");
        return exit::USAGE;
    };

    let edited_html = match from_path.as_deref() {
        None | Some("-") => {
            let mut buf = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
                eprintln!("dotwork apply: failed to read stdin: {e}");
                return exit::COMMAND_ERROR;
            }
            buf
        }
        Some(p) => match fs::read_to_string(p) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("dotwork apply: failed to read `{p}`: {e}");
                return exit::COMMAND_ERROR;
            }
        },
    };

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match execute_apply_local(
        &cwd,
        &pc_file,
        &edited_html,
        component.as_deref(),
        tokens_path.as_deref(),
        strict,
        visual,
        dry_run,
    ) {
        Ok((val, _png)) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                );
            } else {
                let comp = val
                    .get("componentName")
                    .and_then(Value::as_str)
                    .unwrap_or("Component");
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let diff = val.get("diff");
                let kept = diff.and_then(|d| d.get("nodesPreserved")).and_then(Value::as_u64).unwrap_or(0);
                let mod_n = diff.and_then(|d| d.get("nodesModified")).and_then(Value::as_u64).unwrap_or(0);
                let add_n = diff.and_then(|d| d.get("nodesAdded")).and_then(Value::as_u64).unwrap_or(0);
                let rem_n = diff.and_then(|d| d.get("nodesRemoved")).and_then(Value::as_u64).unwrap_or(0);
                println!(
                    "{} Projected edits onto `{pc_file}` (`{comp}`): {kept} preserved, {mod_n} modified, {add_n} added, {rem_n} removed",
                    if ok { "OK" } else { "FAIL" }
                );
            }
            if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                exit::DONE
            } else {
                exit::COMMAND_ERROR
            }
        }
        Err(msg) => {
            if as_json {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("dotwork apply: {msg}");
            }
            exit::COMMAND_ERROR
        }
    }
}

pub(crate) fn execute_project_local(
    cwd: &Path,
    pc_path: &str,
    component: Option<&str>,
    out_path: Option<&str>,
) -> Result<Value, String> {
    let full = resolve_out_path(cwd, pc_path);
    let pc_source = fs::read_to_string(&full)
        .map_err(|e| format!("Failed to read `{pc_path}`: {e}"))?;
    let proj = project_pc_to_html_lens(&pc_source, component)?;
    if let Some(out_rel) = out_path {
        let out_full = resolve_out_path(cwd, out_rel);
        if let Some(parent) = out_full.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        fs::write(&out_full, &proj.html)
            .map_err(|e| format!("write {}: {e}", out_full.display()))?;
    }
    Ok(json!({
        "ok": true,
        "path": pc_path,
        "outPath": out_path,
        "componentName": proj.component_name,
        "nodeCount": proj.node_count,
        "opaqueAnchors": proj.opaque_anchors,
        "preservedFeatures": proj.preserved_features,
        "html": proj.html,
    }))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_apply_local(
    cwd: &Path,
    pc_path: &str,
    edited_html: &str,
    component: Option<&str>,
    explicit_tokens_path: Option<&str>,
    strict: bool,
    visual: bool,
    dry_run: bool,
) -> Result<(Value, Option<Vec<u8>>), String> {
    let full_pc = resolve_out_path(cwd, pc_path);
    let original_pc = fs::read_to_string(&full_pc)
        .map_err(|e| format!("Failed to read `{pc_path}`: {e}"))?;
    let project_root = resolve_project_root_or(&full_pc, cwd);

    let (pc_files, _schemas) = collect_workspace_pc_and_schemas(&project_root);
    let token_file_rel = if let Some(tp) = explicit_tokens_path {
        let full = resolve_out_path(cwd, tp);
        let content = fs::read_to_string(&full)
            .map_err(|e| format!("Failed to read tokens file `{tp}`: {e}"))?;
        let rel = full
            .strip_prefix(&project_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| tp.replace('\\', "/"));
        Some((rel, content))
    } else {
        detect_workspace_token_file(&pc_files).map(|(p, c)| (p.to_string(), c.to_string()))
    };

    let (token_catalog, token_import_rel) = if let Some((tok_rel, tok_src)) = token_file_rel {
        let catalog = TokenCatalog::from_tokens_pc(&tok_src);
        let import_rel = compute_relative_import(&project_root, cwd, pc_path, &tok_rel);
        (catalog, Some(import_rel))
    } else {
        (TokenCatalog::default(), None)
    };

    let components = discover_workspace_components(
        &project_root,
        cwd,
        Some(pc_path),
        ImportTarget::Html,
        &pc_files,
    );

    let opts = ImportOptions {
        target: ImportTarget::Html,
        component_name: component.map(str::to_string),
        token_import: token_import_rel,
        token_alias: "t".to_string(),
        tokens: token_catalog,
        components,
        style_mixins: StyleMixinCatalog::default(),
        contract: None,
        frame: None,
        strict_tokens: strict,
        auto_a11y: true,
        auto_dedupe: false,
    };

    let applied = apply_html_lens_to_pc(&original_pc, edited_html, component, &opts)?;
    let mut final_pc = applied.pc_source.clone();

    if !dry_run {
        fs::write(&full_pc, &final_pc).map_err(|e| format!("write {}: {e}", full_pc.display()))?;
    }

    let extra = BTreeMap::new();
    let preset = if strict { Some(LintPreset::Strict) } else { None };
    let vres = execute_verify_local(
        cwd,
        Some(pc_path),
        if dry_run { Some(final_pc.as_str()) } else { None },
        &extra,
        true,
        !dry_run,
        preset,
        Vec::new(),
    )?;
    if let Some(ref patched) = vres.fixed_source {
        final_pc = patched.clone();
    }

    let mut ok = !applied.has_errors && vres.valid;
    let mut visual_val: Option<Value> = None;
    let mut visual_png: Option<Vec<u8>> = None;

    if visual && vres.valid {
        let outcome = crate::visual_matrix::run_visual_matrix_for_file(
            &project_root,
            pc_path,
            if dry_run { Some(final_pc.as_str()) } else { None },
            &extra,
            None,
            None,
        )?;
        if !outcome.layout_passed {
            ok = false;
        }
        if let Some(ref png_path) = outcome.contact_sheet_path {
            visual_png = fs::read(png_path).ok();
        }
        visual_val = Some(serde_json::to_value(&outcome).unwrap_or_else(|_| json!({})));
    }

    let mut val = json!({
        "ok": ok,
        "path": pc_path,
        "dryRun": dry_run,
        "componentName": applied.component_name,
        "diff": applied.diff,
        "snappedTokens": applied.snapped_tokens,
        "unmappedClasses": applied.unmapped_classes,
        "diagnostics": applied.diagnostics,
        "pcSource": final_pc,
        "verification": vres,
    });
    if let Some(vm) = visual_val {
        val["visualMatrix"] = vm;
    }
    Ok((val, visual_png))
}
