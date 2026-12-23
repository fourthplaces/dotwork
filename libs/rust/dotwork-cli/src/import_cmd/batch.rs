//! In-process Rust Batch Gate (`--batch manifest.json`) and Multi-File Bundle Importer (`--bundle`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use dotwork_paperclip::{detect_workspace_token_file, verify_pc_workspace, VerifyRequest};
use paperclip::{
    collect_document_frames, next_non_overlapping_frame_origin, parse_document, CanvasFrameRect,
    DiagnosticSeverity, LintConfig, DEFAULT_FRAME_GAP_PX,
};
use paperclip_html::{
    import_html_to_pc, ContractBinding, ImportOptions, ImportTarget, TokenCatalog,
};
use serde_json::{json, Value};

use crate::agent_cmd::{collect_workspace_pc_and_schemas, resolve_project_root_or};

use super::{
    compute_relative_import, discover_workspace_components, discover_workspace_style_mixins,
    resolve_out_path,
};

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
            ..ImportOptions::default()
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
            ..ImportOptions::default()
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

