//! Bidirectional HTML+Tailwind Lens CLI (`dotwork project` / `dotwork apply`) & MCP helpers.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use dotwork_paperclip::detect_workspace_token_file;
use paperclip::LintPreset;
use paperclip_html::{
    apply_html_lens_to_pc, project_pc_to_html_lens, ImportOptions, ImportTarget,
    StyleMixinCatalog, TokenCatalog,
};
use serde_json::{json, Value};

use crate::agent_cmd::{collect_workspace_pc_and_schemas, execute_verify_local, resolve_project_root_or};
use crate::exit;

use super::{compute_relative_import, discover_workspace_components, resolve_out_path};

const PROJECT_USAGE: &str = "\
Usage: dotwork project <file.pc> [--component <Name>] [--out <lens.tw.html>] [--json]

Forward Lens: projects an existing `.pc` component into editable Constrained HTML + Tailwind
with `data-pc-id` anchors so edits can be projected back via `dotwork apply` without losing
`.pc`-only features (`@frame`, `style extends`, `transition`, `implements`, custom mounts).";

const APPLY_USAGE: &str = "\
Usage: dotwork apply <file.pc> --from <edited.tw.html|-> [--component <Name>] [--tokens <tokens.pc>]
                     [--strict] [--visual] [--dry-run] [--json]

Backward Lens: diffs edited Constrained HTML + Tailwind against the existing `.pc` file,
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
