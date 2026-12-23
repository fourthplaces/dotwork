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

use dotwork_paperclip::detect_workspace_token_file;
use paperclip::{
    collect_document_frames, next_non_overlapping_frame_origin, parse_document, CanvasFrameRect,
    LintPreset, PcFileKind, DEFAULT_FRAME_GAP_PX,
};
use paperclip_html::{
    import_css_tokens_to_pc, import_html_to_pc, ComponentImportEntry, ContractBinding,
    ImportOptions, ImportTarget, StyleMixinCatalog, TokenCatalog,
};
use serde_json::{json, Value};

use crate::agent_cmd::{collect_workspace_pc_and_schemas, execute_verify_local, resolve_project_root_or};
use crate::exit;

mod batch;
mod lens;

pub(crate) use batch::{execute_batch_manifest_import, execute_bundle_import};
pub use lens::{run_apply_cli, run_project_cli};
pub(crate) use lens::{
    execute_apply_local, execute_project_local, prepare_lens_three_way_local,
};

const IMPORT_USAGE: &str = "\
Usage: dotwork import [<file.html|file.tsx|file.css|->] [--out <file.pc>] [--name <ComponentName>]
                      [--target html|swiftui|compose] [--tokens <tokens.pc>]
                      [--implements <api.Props>] [--contracts <contracts.pc>]
                      [--variants <group=a|b,group2=x|y>]
                      [--from auto|html|tailwind|tokens] [--strict] [--verify|--no-verify]
                      [--visual] [--no-a11y] [--json]

Deterministically translates constrained HTML/JSX + Tailwind + CSS into canonical tokenized `.pc`
(or CSS `:root` / `@theme` custom properties into `tokens.pc`).";

fn parse_variants_flag(raw: &str) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((group, arms_str)) = trimmed.split_once('=') {
            let g = group.trim().to_string();
            let arms: Vec<String> = arms_str
                .split('|')
                .map(|a| a.trim().to_string())
                .filter(|a| !a.is_empty())
                .collect();
            if !g.is_empty() {
                map.insert(g, arms);
            }
        } else {
            map.insert(trimmed.to_string(), Vec::new());
        }
    }
    map
}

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
    let mut implements_ref: Option<String> = None;
    let mut contracts_path: Option<String> = None;
    let mut variant_arms: BTreeMap<String, Vec<String>> = BTreeMap::new();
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
            "--implements" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --implements requires a contract ref (e.g. api.InvoiceRowProps).");
                    return exit::USAGE;
                }
                implements_ref = Some(args[i].clone());
            }
            "--contracts" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --contracts requires a contracts.pc path.");
                    return exit::USAGE;
                }
                contracts_path = Some(args[i].clone());
            }
            "--variants" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork import: --variants requires `group=a|b,group2=x|y`.");
                    return exit::USAGE;
                }
                for (k, v) in parse_variants_flag(&args[i]) {
                    variant_arms.insert(k, v);
                }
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

    match execute_import_local_ext(
        &cwd,
        &source,
        &from_mode,
        target_str.as_deref(),
        component_name.as_deref(),
        tokens_path.as_deref(),
        implements_ref.as_deref(),
        contracts_path.as_deref(),
        variant_arms,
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
    execute_import_local_ext(
        cwd,
        source,
        from_mode,
        target_str,
        component_name,
        explicit_tokens_path,
        None,
        None,
        BTreeMap::new(),
        out_path,
        None,
        strict,
        verify,
        visual,
        auto_a11y,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_import_local_ext(
    cwd: &Path,
    source: &str,
    from_mode: &str,
    target_str: Option<&str>,
    component_name: Option<&str>,
    explicit_tokens_path: Option<&str>,
    implements_ref: Option<&str>,
    explicit_contracts_path: Option<&str>,
    variant_arms: BTreeMap<String, Vec<String>>,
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

    let contract_binding = if implements_ref.is_some() || !variant_arms.is_empty() {
        let (ns, cname) = implements_ref
            .and_then(|r| r.split_once('.'))
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap_or_else(|| {
                (
                    "api".to_string(),
                    implements_ref.unwrap_or_default().to_string(),
                )
            });
        let c_rel = explicit_contracts_path
            .map(|p| p.replace('\\', "/"))
            .or_else(|| {
                pc_files
                    .keys()
                    .find(|k| k.ends_with("contracts.pc"))
                    .cloned()
            });
        let import_path = c_rel
            .as_deref()
            .map(|r| {
                out_path
                    .map(|out_p| compute_relative_import(&project_root, cwd, out_p, r))
                    .unwrap_or_else(|| format!("./{r}"))
            })
            .unwrap_or_default();
        Some(ContractBinding {
            import_path,
            namespace: ns,
            contract_name: cname,
            required_props: BTreeMap::new(),
            variants: variant_arms,
        })
    } else {
        None
    };

    let opts = ImportOptions {
        target,
        component_name: component_name.map(str::to_string),
        token_import: token_import_rel,
        token_alias: "t".to_string(),
        tokens: token_catalog,
        components,
        style_mixins,
        contract: contract_binding,
        frame: computed_frame,
        strict_tokens: strict,
        auto_a11y,
        auto_dedupe: true,
        ..ImportOptions::default()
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

pub(super) fn resolve_out_path(cwd: &Path, out_rel: &str) -> PathBuf {
    let p = PathBuf::from(out_rel);
    if p.is_absolute() { p } else { cwd.join(p) }
}

pub(super) fn compute_relative_import(project_root: &Path, cwd: &Path, out_path: &str, tok_rel: &str) -> String {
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

pub(super) fn discover_workspace_components(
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

pub(super) fn discover_workspace_style_mixins(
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

