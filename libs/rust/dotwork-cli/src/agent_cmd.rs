//! Agentic UI CLI commands & shared workspace helpers:
//! - `dotwork verify [<file.pc>] [--fix] [--strict|--relaxed] [--variants a,b] [--json]`
//! - `dotwork add <primitive...> [--target html|swiftui|compose|all] [--dir <dir>] [--list] [--dry-run] [--overwrite] [--json]`
//! - `dotwork agent sync [<dir>] [--no-hook] [--json]` (also invoked by `dotwork init --agent`)

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use dotwork_paperclip::{
    detect_workspace_token_file, kit_primitives, merge_agents_md, merge_claude_settings_hook,
    merge_mcp_json, plan_kit_install, render_claude_skill_md, render_cursor_rule_mdc,
    sanitize_rel_pc_path, synthesize_agent_briefing, verify_pc_workspace, AgentContextRequest,
    KitInstallRequest, KitTarget, VerifyRequest, VerifyResult,
};
use paperclip::{DotworkProjectConfig, LintPreset};
use serde_json::{json, Value};

use crate::exit;

const MAX_WORKSPACE_WALK_DEPTH: usize = 12;
const MAX_WORKSPACE_WALK_DIRS: usize = 4_000;
const MAX_WORKSPACE_WALK_PC_FILES: usize = 512;

/// Refuse to recursively crawl filesystem roots, OS system directories, or `$HOME` itself
/// (unless `$HOME` directly houses a Dotwork project), so an MCP host launched with `cwd = /`
/// can never hang walking the entire disk.
pub(crate) fn is_refused_walk_root(root: &Path) -> bool {
    let canon = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if canon.parent().is_none() {
        return true;
    }
    let has_direct_project =
        canon.join("dotwork.toml").is_file() || canon.join("project.json").is_file();
    if has_direct_project {
        return false;
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let home_canon = fs::canonicalize(&home).unwrap_or(home);
        if canon == home_canon {
            return true;
        }
    }
    let s = canon.to_string_lossy();
    matches!(
        s.as_ref(),
        "/System"
            | "/Library"
            | "/Applications"
            | "/Volumes"
            | "/Users"
            | "/private"
            | "/private/var"
            | "/private/tmp"
            | "/usr"
            | "/var"
            | "/etc"
            | "/dev"
            | "/proc"
            | "/sys"
            | "/tmp"
            | "/bin"
            | "/sbin"
            | "/opt"
    )
}

struct WalkBudget {
    visited_dirs: usize,
    collected_pc: usize,
}

fn walk_workspace_files(
    root: &Path,
    dir: &Path,
    depth: usize,
    budget: &mut WalkBudget,
    mut pc_out: Option<&mut BTreeMap<String, String>>,
    schema_paths: &mut Vec<PathBuf>,
) {
    if depth > MAX_WORKSPACE_WALK_DEPTH || budget.visited_dirs >= MAX_WORKSPACE_WALK_DIRS {
        return;
    }
    budget.visited_dirs += 1;
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut dir_has_engine_or_pc = false;
    let mut candidate_schema: Option<PathBuf> = None;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        if ft.is_dir() {
            if matches!(
                name_s.as_ref(),
                "node_modules" | "target" | ".git" | "dist" | ".build" | ".next" | ".turbo"
            ) || name_s.starts_with('.')
            {
                continue;
            }
            subdirs.push(path);
        } else if ft.is_file() && path.extension().and_then(|e| e.to_str()) == Some("pc") {
            dir_has_engine_or_pc = true;
            if let Some(out) = pc_out.as_deref_mut() {
                if budget.collected_pc < MAX_WORKSPACE_WALK_PC_FILES {
                    if let (Ok(rel), Ok(content)) =
                        (path.strip_prefix(root), fs::read_to_string(&path))
                    {
                        out.insert(rel.to_string_lossy().replace('\\', "/"), content);
                        budget.collected_pc += 1;
                    }
                }
            }
        } else if ft.is_file()
            && matches!(
                name_s.as_ref(),
                "engine.ts" | "engine.tsx" | "engine.js" | "engine.mjs"
            )
        {
            dir_has_engine_or_pc = true;
        } else if ft.is_file() && name_s.as_ref() == "schema.json" {
            candidate_schema = Some(path);
        }
    }
    if dir_has_engine_or_pc {
        if let Some(schema_path) = candidate_schema {
            schema_paths.push(schema_path);
        }
    }
    subdirs.sort();
    for sub in subdirs {
        if budget.visited_dirs >= MAX_WORKSPACE_WALK_DIRS {
            break;
        }
        walk_workspace_files(
            root,
            &sub,
            depth + 1,
            budget,
            pc_out.as_deref_mut(),
            schema_paths,
        );
    }
}

fn collect_engines_dir_schemas(root: &Path, schema_paths: &mut Vec<PathBuf>) {
    if is_refused_walk_root(root) {
        return;
    }
    let engines_dir = root.join("engines");
    if let Ok(entries) = fs::read_dir(&engines_dir) {
        for entry in entries.flatten() {
            let schema_path = entry.path().join("schema.json");
            if schema_path.is_file() {
                schema_paths.push(schema_path);
            }
        }
    }
}

/// Canonical recursive custom-engine `schema.json` discovery under `root`
/// (both `engines/*/schema.json` and sibling `schema.json` next to any engine's `engine.ts` or `.pc` files).
pub(crate) fn collect_engine_schema_paths(root: &Path) -> Vec<PathBuf> {
    if is_refused_walk_root(root) {
        return Vec::new();
    }
    let mut schema_paths = Vec::new();
    let mut budget = WalkBudget {
        visited_dirs: 0,
        collected_pc: 0,
    };
    walk_workspace_files(root, root, 0, &mut budget, None, &mut schema_paths);
    collect_engines_dir_schemas(root, &mut schema_paths);
    schema_paths.sort();
    schema_paths.dedup();
    schema_paths
}

/// Recursively collect workspace `.pc` files and custom engine `schema.json` manifests under `root`
/// (both `engines/*/schema.json` and sibling `schema.json` next to any custom engine's `engine.ts` or `.pc` files).
pub(crate) fn collect_workspace_pc_and_schemas(
    root: &Path,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    if is_refused_walk_root(root) {
        return (BTreeMap::new(), BTreeMap::new());
    }
    let mut pc_files = BTreeMap::new();
    let mut schema_paths = Vec::new();
    let mut budget = WalkBudget {
        visited_dirs: 0,
        collected_pc: 0,
    };
    walk_workspace_files(
        root,
        root,
        0,
        &mut budget,
        Some(&mut pc_files),
        &mut schema_paths,
    );
    collect_engines_dir_schemas(root, &mut schema_paths);
    schema_paths.sort();
    schema_paths.dedup();

    let mut schemas = BTreeMap::new();
    for schema_path in schema_paths {
        if let (Ok(rel), Ok(raw)) =
            (schema_path.strip_prefix(root), fs::read_to_string(&schema_path))
        {
            schemas.insert(rel.to_string_lossy().replace('\\', "/"), raw);
        }
    }

    (pc_files, schemas)
}

/// Resolve the project root for a target file or directory (preferring the nearest `dotwork.toml`,
/// otherwise falling back to `fallback` when no `dotwork.toml` exists).
pub(crate) fn resolve_project_root_or(anchor: &Path, fallback: &Path) -> PathBuf {
    let start = if anchor.is_file() {
        anchor.parent().unwrap_or(anchor)
    } else {
        anchor
    };
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join("dotwork.toml").is_file() {
            return dir.to_path_buf();
        }
        cur = dir.parent();
    }
    fallback.to_path_buf()
}

pub(crate) fn resolve_project_root(anchor: &Path) -> PathBuf {
    let fallback = if anchor.is_file() {
        anchor.parent().unwrap_or(anchor)
    } else {
        anchor
    };
    resolve_project_root_or(anchor, fallback)
}

/// Shared local verification execution used by `dotwork verify` CLI and standalone `dotwork mcp`.
pub(crate) fn execute_verify_local(
    cwd: &Path,
    rel_or_abs_path: Option<&str>,
    inline_source: Option<&str>,
    extra_files: &BTreeMap<String, String>,
    auto_fix: bool,
    write_fixes_to_disk: bool,
    preset_override: Option<LintPreset>,
    variants: Vec<String>,
) -> Result<VerifyResult, String> {
    // Resolve target path and project root safely inside workspace.
    let (root, rel_path, disk_target_path) = if let Some(raw_p) = rel_or_abs_path {
        let p = PathBuf::from(raw_p);
        if p.is_absolute() {
            let root = resolve_project_root(&p);
            let rel = p
                .strip_prefix(&root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| {
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "main.pc".to_string())
                });
            (root, rel, Some(p))
        } else {
            let clean = sanitize_rel_pc_path(raw_p)?;
            let candidate = cwd.join(&clean);
            let root = resolve_project_root_or(if candidate.exists() { &candidate } else { cwd }, cwd);
            let rel = candidate
                .strip_prefix(&root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or(clean);
            (root, rel, Some(candidate))
        }
    } else {
        let root = resolve_project_root(cwd);
        let (pc_files, _) = collect_workspace_pc_and_schemas(&root);
        let default_rel = pc_files
            .keys()
            .find(|k| !k.ends_with("tokens.pc"))
            .or_else(|| pc_files.keys().next())
            .cloned()
            .unwrap_or_else(|| "main.pc".to_string());
        let disk_p = root.join(&default_rel);
        (root, default_rel, Some(disk_p))
    };

    let (mut files, extra_schema_jsons) = collect_workspace_pc_and_schemas(&root);
    for (k, v) in extra_files {
        if let Ok(clean) = sanitize_rel_pc_path(k) {
            files.insert(clean, v.clone());
        }
    }

    let source = if let Some(src) = inline_source {
        src.to_string()
    } else if let Some(existing) = files.get(&rel_path) {
        existing.clone()
    } else if let Some(ref p) = disk_target_path {
        fs::read_to_string(p).map_err(|e| format!("Failed to read {}: {e}", p.display()))?
    } else {
        return Err(format!("Could not find `.pc` source for `{rel_path}`."));
    };

    let mut cfg = DotworkProjectConfig::load(&root);
    if let Some(p) = preset_override {
        cfg.paperclip.lint.preset = p;
    }

    let res = verify_pc_workspace(&VerifyRequest {
        path: rel_path.clone(),
        source,
        files,
        extra_schema_jsons,
        lint_config: cfg.paperclip.lint,
        auto_fix,
        variants,
    });

    if write_fixes_to_disk {
        if let (Some(ref fixed), Some(ref disk_p)) = (&res.fixed_source, &disk_target_path) {
            if disk_p.is_file() {
                fs::write(disk_p, fixed)
                    .map_err(|e| format!("Failed to write auto-fixed {}: {e}", disk_p.display()))?;
            }
        }
    }

    Ok(res)
}

pub(crate) fn run_verify_cli(args: &[String]) -> u8 {
    let mut path_arg: Option<String> = None;
    let mut auto_fix = false;
    let mut visual = false;
    let mut visual_out: Option<PathBuf> = None;
    let mut json_output = false;
    let mut preset_override: Option<LintPreset> = None;
    let mut variants: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork verify [<file.pc>] [--fix] [--visual] [--out <sheet.png>] [--strict|--relaxed] [--variants a,b] [--json]"
                );
                return exit::DONE;
            }
            "--fix" => auto_fix = true,
            "--visual" => visual = true,
            "--out" | "-o" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    visual_out = Some(PathBuf::from(v));
                    visual = true;
                }
            }
            "--json" => json_output = true,
            "--strict" => preset_override = Some(LintPreset::Strict),
            "--relaxed" => preset_override = Some(LintPreset::Relaxed),
            "--variants" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    variants.extend(
                        v.split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string),
                    );
                }
            }
            other if !other.starts_with('-') && path_arg.is_none() => {
                path_arg = Some(other.to_string());
            }
            other => {
                eprintln!("dotwork verify: unknown argument `{other}`");
                return exit::USAGE;
            }
        }
        i += 1;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let res = match execute_verify_local(
        &cwd,
        path_arg.as_deref(),
        None,
        &BTreeMap::new(),
        auto_fix,
        auto_fix,
        preset_override,
        variants,
    ) {
        Ok(r) => r,
        Err(msg) => {
            if json_output {
                println!("{}", json!({ "ok": false, "valid": false, "error": msg }));
            } else {
                eprintln!("dotwork verify: {msg}");
            }
            return exit::COMMAND_ERROR;
        }
    };

    let mut visual_error: Option<String> = None;
    let visual_outcome = if visual && res.valid {
        let anchor = path_arg
            .as_deref()
            .map(|p| {
                let pb = PathBuf::from(p);
                if pb.is_absolute() { pb } else { cwd.join(pb) }
            })
            .unwrap_or_else(|| cwd.clone());
        let fallback_root = if anchor.is_file() {
            anchor.parent().unwrap_or(&cwd)
        } else {
            anchor.as_path()
        };
        let root = resolve_project_root_or(&anchor, fallback_root);
        match crate::visual_matrix::run_visual_matrix_for_file(
            &root,
            &res.path,
            None,
            &BTreeMap::new(),
            visual_out.as_deref(),
            None,
        ) {
            Ok(vm) => Some(vm),
            Err(msg) => {
                if !json_output {
                    eprintln!("dotwork verify --visual error: {msg}");
                }
                visual_error = Some(msg);
                None
            }
        }
    } else {
        None
    };

    let layout_ok = visual_error.is_none()
        && visual_outcome
            .as_ref()
            .map(|v| v.layout_passed)
            .unwrap_or(true);
    let overall_ok = res.valid && layout_ok;

    if json_output {
        let mut val = serde_json::to_value(&res).unwrap_or_else(|_| json!({}));
        if let Some(obj) = val.as_object_mut() {
            if let Some(ref err_msg) = visual_error {
                obj.insert("visualError".to_string(), json!(err_msg));
                obj.insert("ok".to_string(), json!(false));
            } else if let Some(ref vm) = visual_outcome {
                obj.insert(
                    "visualMatrix".to_string(),
                    serde_json::to_value(vm).unwrap_or(Value::Null),
                );
                if !layout_ok {
                    obj.insert("ok".to_string(), json!(false));
                }
            }
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!(
            "dotwork verify `{}` [{}]: {} ({} error(s), {} warning(s), {} auto-fixed)",
            res.path,
            res.target.as_deref().unwrap_or("unknown"),
            if overall_ok { "VALID" } else { "FAILED" },
            res.error_count,
            res.warning_count,
            res.applied_fix_count
        );
        for d in &res.diagnostics {
            println!("  {}:{}:{}: [{}] {}", d.file, d.line, d.col, d.code, d.message);
            if let Some(ref hint) = d.hint {
                println!("    hint: {hint}");
            }
        }
        if res.omitted_warning_count > 0 {
            println!(
                "  ... (+{} external dependency warning(s) omitted; run `dotwork lint` on that file to view all)",
                res.omitted_warning_count
            );
        }
        if let Some(ref rc) = res.report_card {
            println!(
                "  Tokens: {:.1}% tokenized ({} files, {} components)",
                rc.token_adoption_percent, rc.files_analyzed, rc.components_analyzed
            );
        }
        if let Some(ref vm) = visual_outcome {
            if let Some(ref sheet) = vm.contact_sheet_path {
                let layout_summary = vm
                    .layout_report
                    .as_ref()
                    .map(|r| format!("{}/{} tiles layout-clean", r.passed_count, r.tile_count))
                    .unwrap_or_else(|| "rendered".to_string());
                println!(
                    "  Visual ({}): {} -> {}",
                    vm.backend, layout_summary, sheet
                );
                if let Some(ref lr) = vm.layout_report {
                    for tile in &lr.tiles {
                        if !tile.passed {
                            println!(
                                "    ! {} — overflow={} (+{}px) clipped={:?} smallTargets={}",
                                tile.label,
                                tile.horizontal_overflow,
                                tile.overflow_px,
                                tile.clipped_nodes,
                                serde_json::to_string(&tile.small_touch_targets).unwrap_or_default()
                            );
                        }
                    }
                }
            } else if let Some(ref note) = vm.note {
                println!("  Visual: {note}");
            }
        }
        for site in &res.host_usage {
            println!("  Host ({}): {}  |  {}", site.target, site.import_hint, site.usage);
        }
    }

    if overall_ok {
        exit::DONE
    } else {
        exit::COMMAND_ERROR
    }
}

/// Shared kit installer used by `dotwork add` CLI and MCP `dotwork_kit_add`.
pub(crate) fn execute_kit_add_local(
    cwd: &Path,
    primitives: Vec<String>,
    target_arg: Option<&str>,
    dir_arg: Option<&str>,
    dry_run: bool,
    overwrite: bool,
) -> Result<Value, String> {
    let (root, resolved_rel_dir) = if let Some(d) = dir_arg {
        let p = Path::new(d);
        if p.is_absolute() {
            if p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(format!("Refusing path traversal in --dir `{d}`."));
            }
            let r = resolve_project_root(p);
            let rel = p
                .strip_prefix(&r)
                .ok()
                .map(|sub| sub.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty());
            (r, rel)
        } else {
            (resolve_project_root(cwd), Some(sanitize_rel_pc_path(d)?))
        }
    } else {
        (resolve_project_root(cwd), None)
    };
    let (pc_files, _) = collect_workspace_pc_and_schemas(&root);
    let existing_token_file = detect_workspace_token_file(&pc_files);

    // Infer targets from `dotwork.toml` when `--target` is omitted so native/multi-target repos work automatically.
    let targets = if let Some(raw_t) = target_arg {
        KitTarget::parse_list(raw_t)?
    } else {
        let cfg = DotworkProjectConfig::load(&root);
        let mut inferred = Vec::new();
        for t in &cfg.paperclip.targets {
            if let Some(ref name) = t.name {
                if let Ok(parsed) = KitTarget::parse_list(name) {
                    for kt in parsed {
                        if !inferred.contains(&kt) {
                            inferred.push(kt);
                        }
                    }
                }
            }
        }
        if inferred.is_empty() {
            vec![KitTarget::Html]
        } else {
            inferred
        }
    };

    let out_dir = if let Some(d) = resolved_rel_dir {
        sanitize_rel_pc_path(&d)?
    } else if root.join("pc").is_dir() || existing_token_file.as_ref().is_some_and(|(p, _)| p.starts_with("pc/")) {
        "pc/primitives".to_string()
    } else {
        "primitives".to_string()
    };

    let plan = plan_kit_install(&KitInstallRequest {
        primitives,
        targets,
        out_dir,
        existing_token_file,
    })?;

    let mut written: Vec<String> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();

    if !dry_run {
        if let Some(ref tok_content) = plan.token_file_content {
            let tok_dest = root.join(&plan.token_file_path);
            if let Some(parent) = tok_dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
            }
            fs::write(&tok_dest, tok_content)
                .map_err(|e| format!("Failed to write {}: {e}", tok_dest.display()))?;
            written.push(plan.token_file_path.clone());
        }
        for f in &plan.files {
            let dest = root.join(&f.path);
            if dest.exists() && !overwrite {
                skipped.push(f.path.clone());
                continue;
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
            }
            fs::write(&dest, &f.content)
                .map_err(|e| format!("Failed to write {}: {e}", dest.display()))?;
            written.push(f.path.clone());
        }
    }

    // Auto-refresh `.dotwork/AGENT.md` when the repo already has agent context wired so agents
    // immediately see newly installed primitives, targets, and appended tokens without hunting.
    let mut synced_agent_doc = false;
    if !dry_run && root.join(".dotwork/AGENT.md").is_file() {
        let briefing = build_agent_briefing_for_root(&root);
        if fs::write(root.join(".dotwork/AGENT.md"), &briefing.markdown).is_ok() {
            synced_agent_doc = true;
        }
    }

    let component_names: Vec<String> = plan
        .primitives
        .iter()
        .filter_map(|id| dotwork_paperclip::find_kit_primitive(id).map(|p| p.component_name.to_string()))
        .collect();

    Ok(json!({
        "ok": true,
        "dryRun": dry_run,
        "root": root.display().to_string(),
        "primitives": plan.primitives,
        "components": component_names,
        "targets": plan.targets,
        "tokenFile": plan.token_file_path,
        "createdTokenFile": plan.created_token_file,
        "appendedTokens": plan.appended_tokens,
        "tokenBinding": plan.token_binding,
        "written": written,
        "skipped": skipped,
        "syncedAgentDoc": synced_agent_doc,
        "plannedFiles": plan.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>(),
    }))
}

pub(crate) fn run_add_cli(args: &[String]) -> u8 {
    let mut primitives: Vec<String> = Vec::new();
    let mut target_arg: Option<String> = None;
    let mut dir_arg: Option<String> = None;
    let mut list_only = false;
    let mut dry_run = false;
    let mut overwrite = false;
    let mut json_output = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork add <primitive...> [--target html,swiftui,compose|all] [--dir <dir>] [--list] [--dry-run] [--overwrite] [--json]"
                );
                return exit::DONE;
            }
            "--list" => list_only = true,
            "--dry-run" => dry_run = true,
            "--overwrite" => overwrite = true,
            "--json" => json_output = true,
            "--target" | "-t" => {
                i += 1;
                target_arg = args.get(i).cloned();
            }
            "--dir" | "-d" => {
                i += 1;
                dir_arg = args.get(i).cloned();
            }
            other if other.starts_with('-') => {
                eprintln!("dotwork add: unknown flag `{other}`");
                return exit::USAGE;
            }
            pos => primitives.push(pos.to_string()),
        }
        i += 1;
    }

    if list_only || primitives.is_empty() {
        let items = kit_primitives();
        if json_output {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "primitives": items }))
                    .unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            println!("Available Paperclip starter primitives ({} total):", items.len());
            for p in items {
                println!(
                    "  {:<10} {:<12} [{}] — {}",
                    p.id,
                    p.component_name,
                    p.targets.join(","),
                    p.description
                );
            }
            println!("\nInstall with: dotwork add button dialog input [--target html|swiftui|compose|all]");
        }
        return exit::DONE;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match execute_kit_add_local(
        &cwd,
        primitives,
        target_arg.as_deref(),
        dir_arg.as_deref(),
        dry_run,
        overwrite,
    ) {
        Ok(val) => {
            if json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                let written = val["written"].as_array().cloned().unwrap_or_default();
                let skipped = val["skipped"].as_array().map(|a| a.len()).unwrap_or(0);
                let components: Vec<&str> = val["components"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let appended: Vec<&str> = val["appendedTokens"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                println!(
                    "dotwork add: {} file(s) {}, {} skipped (tokens: `{}`{}; components: {}).",
                    if dry_run {
                        val["plannedFiles"].as_array().map(|a| a.len()).unwrap_or(0)
                    } else {
                        written.len()
                    },
                    if dry_run { "planned" } else { "written" },
                    skipped,
                    val["tokenFile"].as_str().unwrap_or("tokens.pc"),
                    if appended.is_empty() {
                        String::new()
                    } else {
                        format!(", +{} tokens appended", appended.len())
                    },
                    components.join(", ")
                );
                for f in &written {
                    if let Some(p) = f.as_str() {
                        println!("  + {p}");
                    }
                }
                if val["syncedAgentDoc"].as_bool().unwrap_or(false) {
                    println!("  ↻ refreshed `.dotwork/AGENT.md`");
                }
                if skipped > 0 {
                    println!("  Pass --overwrite to replace existing customized primitives.");
                }
            }
            exit::DONE
        }
        Err(msg) => {
            if json_output {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("dotwork add: {msg}");
            }
            exit::COMMAND_ERROR
        }
    }
}

/// Synthesize live workspace agent context (used by `dotwork agent sync`, `dotwork init --agent`, and MCP).
pub(crate) fn build_agent_briefing_for_root(root: &Path) -> dotwork_paperclip::AgentBriefing {
    let (files, extra_schema_jsons) = collect_workspace_pc_and_schemas(root);
    let cfg = DotworkProjectConfig::load(root);
    let configured_targets: Vec<String> = cfg
        .paperclip
        .targets
        .iter()
        .filter_map(|t| t.name.clone())
        .collect();
    let project_name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty());

    synthesize_agent_briefing(&AgentContextRequest {
        project_name,
        files,
        extra_schema_jsons,
        configured_targets,
        lint_config: cfg.paperclip.lint,
    })
}

/// Write `.dotwork/AGENT.md` and non-destructively wire Claude/Cursor/AGENTS.md/.mcp.json + 15ms hook.
pub(crate) fn sync_agent_files(root: &Path, include_hook: bool) -> Result<Value, String> {
    let briefing = build_agent_briefing_for_root(root);
    let mut updated: Vec<String> = Vec::new();

    let write_if_changed = |rel: &str, content: &str, updated: &mut Vec<String>| -> Result<(), String> {
        let dest = root.join(rel);
        if let Ok(existing) = fs::read_to_string(&dest) {
            if existing == content {
                return Ok(());
            }
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
        }
        fs::write(&dest, content)
            .map_err(|e| format!("Failed to write {}: {e}", dest.display()))?;
        updated.push(rel.to_string());
        Ok(())
    };

    // 1. Canonical briefing handbook.
    write_if_changed(".dotwork/AGENT.md", &briefing.markdown, &mut updated)?;

    // 2. Thin pointers for Claude Code & Cursor.
    write_if_changed(
        ".claude/skills/paperclip/SKILL.md",
        &render_claude_skill_md(),
        &mut updated,
    )?;
    write_if_changed(
        ".cursor/rules/paperclip.mdc",
        &render_cursor_rule_mdc(),
        &mut updated,
    )?;

    // 3. Fenced non-destructive block in AGENTS.md.
    let existing_agents = fs::read_to_string(root.join("AGENTS.md")).ok();
    let merged_agents = merge_agents_md(existing_agents.as_deref());
    write_if_changed("AGENTS.md", &merged_agents, &mut updated)?;

    // 4. Non-destructive `.mcp.json` & `.cursor/mcp.json` server merge.
    let existing_mcp = fs::read_to_string(root.join(".mcp.json")).ok();
    let merged_mcp = merge_mcp_json(existing_mcp.as_deref())?;
    write_if_changed(".mcp.json", &merged_mcp, &mut updated)?;

    let existing_cursor_mcp = fs::read_to_string(root.join(".cursor/mcp.json")).ok();
    let merged_cursor_mcp = merge_mcp_json(existing_cursor_mcp.as_deref())?;
    write_if_changed(".cursor/mcp.json", &merged_cursor_mcp, &mut updated)?;

    // 5. Optional non-destructive 15ms PostToolUse `.pc` verify hook in `.claude/settings.json`.
    if include_hook {
        let existing_settings = fs::read_to_string(root.join(".claude/settings.json")).ok();
        let merged_settings = merge_claude_settings_hook(existing_settings.as_deref())?;
        write_if_changed(".claude/settings.json", &merged_settings, &mut updated)?;
    }

    Ok(json!({
        "ok": true,
        "root": root.display().to_string(),
        "updated": updated,
        "hookInstalled": include_hook,
        "summary": briefing.summary,
    }))
}

pub(crate) fn run_agent_cli(args: &[String]) -> u8 {
    let mut subcmd = "sync";
    let mut dir: Option<PathBuf> = None;
    let mut include_hook = true;
    let mut json_output = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("Usage: dotwork agent sync [<dir>] [--no-hook] [--json]");
                return exit::DONE;
            }
            "sync" => subcmd = "sync",
            "--no-hook" => include_hook = false,
            "--json" => json_output = true,
            other if !other.starts_with('-') && dir.is_none() => {
                dir = Some(PathBuf::from(other));
            }
            other => {
                eprintln!("dotwork agent: unknown argument `{other}`");
                return exit::USAGE;
            }
        }
    }

    let _ = subcmd;
    let root = dir.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    match sync_agent_files(&root, include_hook) {
        Ok(val) => {
            if json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                let updated = val["updated"].as_array().map(|a| a.len()).unwrap_or(0);
                println!(
                    "Synced Paperclip agent context in {} ({updated} file(s) updated; canonical handbook: `.dotwork/AGENT.md`).",
                    root.display()
                );
            }
            exit::DONE
        }
        Err(msg) => {
            if json_output {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("dotwork agent sync: {msg}");
            }
            exit::COMMAND_ERROR
        }
    }
}

/// `dotwork map [<dir>] [--json]` — Emit the <5ms deterministic Zoom-0 Live AST Map.
pub fn run_map_cli(args: &[String]) -> u8 {
    let mut dir: Option<PathBuf> = None;
    let mut json_output = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("Usage: dotwork map [<dir>] [--json]\n\nSynthesizes the deterministic Zoom-0 Live AST Map (tokens, contracts, component graph, usedBy edges, and per-component hashes).");
                return exit::DONE;
            }
            "--json" => json_output = true,
            other if !other.starts_with('-') && dir.is_none() => dir = Some(PathBuf::from(other)),
            other => {
                eprintln!("dotwork map: unknown argument `{other}`");
                return exit::USAGE;
            }
        }
    }
    let cwd = dir.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let root = resolve_project_root(&cwd);
    let (files, _) = collect_workspace_pc_and_schemas(&root);
    let map = dotwork_paperclip::synthesize_live_ast_map(&files);
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&map).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        print!("{}", map.compact_text);
    }
    exit::DONE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_cmd::{generate_bridge_mcp_session_id, handle_rpc, McpBridgeConfig};
    use std::sync::{Arc, Mutex};

    #[test]
    fn end_to_end_agent_sync_kit_add_verify_and_standalone_mcp() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();

        // 1. Install starter primitives in a fresh repo (`button`, `dialog`).
        let added = execute_kit_add_local(
            root,
            vec!["button".to_string(), "dialog".to_string()],
            Some("html"),
            None,
            false,
            false,
        )
        .expect("kit add");
        assert_eq!(added["ok"], json!(true));
        assert!(root.join("tokens.pc").is_file());
        assert!(root.join("primitives/button.pc").is_file());
        assert!(root.join("primitives/dialog.pc").is_file());
        assert!(root.join("primitives/dialog.controller.tsx").is_file());

        // 2. Sync agent context + hooks non-destructively (twice to prove idempotency).
        let sync1 = sync_agent_files(root, true).expect("sync 1");
        assert_eq!(sync1["ok"], json!(true));
        assert!(root.join(".dotwork/AGENT.md").is_file());
        assert!(root.join(".claude/skills/paperclip/SKILL.md").is_file());
        assert!(root.join(".claude/settings.json").is_file());
        assert!(root.join(".cursor/rules/paperclip.mdc").is_file());
        assert!(root.join(".cursor/mcp.json").is_file());
        assert!(root.join("AGENTS.md").is_file());
        assert!(root.join(".mcp.json").is_file());

        let sync2 = sync_agent_files(root, true).expect("sync 2");
        assert_eq!(sync2["updated"].as_array().unwrap().len(), 0, "second sync must be idempotent");

        // 3. Standalone MCP serves paperclip_verify, dotwork_agent_context, dotwork_kit_list, and spec resource!
        let cfg = McpBridgeConfig {
            remote_url: None,
            bearer_token: None,
            cwd: root.to_path_buf(),
            session_id: None,
            window_id: None,
            mcp_session_id: Arc::new(Mutex::new(generate_bridge_mcp_session_id())),
            profile: Some("coding".to_string()),
        };

        let tools_reply = handle_rpc(
            &cfg,
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
        )
        .unwrap();
        let tool_names: Vec<&str> = tools_reply["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert_eq!(tool_names.len(), 13);
        assert!(tool_names.contains(&"dotwork_verify"));
        assert!(tool_names.contains(&"dotwork_context"));
        assert!(tool_names.contains(&"dotwork_kit"));

        let verify_reply = handle_rpc(
            &cfg,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "dotwork_verify",
                    "arguments": { "path": "primitives/button.pc", "preset": "strict" }
                }
            }),
        )
        .unwrap();
        assert_eq!(verify_reply["result"]["isError"], json!(false));
        let verify_json: Value =
            serde_json::from_str(verify_reply["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(
            verify_json["valid"],
            json!(true),
            "verify_json was: {}",
            serde_json::to_string_pretty(&verify_json).unwrap()
        );
        assert!(verify_json["hostUsage"].as_array().unwrap().len() == 1);
        assert_eq!(verify_json["verificationReceipt"]["valid"], json!(true));

        let spec_reply = handle_rpc(
            &cfg,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "resources/read",
                "params": { "uri": "dotwork://paperclip/spec" }
            }),
        )
        .unwrap();
        let spec_text = spec_reply["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(spec_text.contains("Paperclip v2"));
    }

    #[test]
    fn kit_add_with_absolute_dir_targets_that_project_root_not_cwd() {
        let caller_cwd = tempfile::tempdir().expect("caller cwd");
        let target_proj = tempfile::tempdir().expect("target project");
        fs::write(
            target_proj.path().join("dotwork.toml"),
            "[paperclip]\ndirs = [\"pc\"]\ntokens_entry = \"pc/tokens.pc\"\n",
        )
        .unwrap();
        fs::create_dir_all(target_proj.path().join("pc")).unwrap();
        fs::write(
            target_proj.path().join("pc/tokens.pc"),
            "target any\npublic token accent = #818cf8\n",
        )
        .unwrap();

        let abs_dir = target_proj
            .path()
            .join("pc/primitives")
            .to_string_lossy()
            .into_owned();
        let added = execute_kit_add_local(
            caller_cwd.path(),
            vec!["button".to_string()],
            Some("html"),
            Some(&abs_dir),
            false,
            false,
        )
        .expect("kit add with abs --dir");
        assert_eq!(added["ok"], json!(true));
        assert!(
            target_proj.path().join("pc/primitives/button.pc").is_file(),
            "must write inside target project root"
        );
        assert!(
            fs::read_dir(caller_cwd.path()).unwrap().next().is_none(),
            "must never pollute caller cwd when --dir is absolute"
        );
    }

    #[test]
    fn workspace_walker_refuses_filesystem_root_and_skips_symlink_cycles() {
        assert!(is_refused_walk_root(Path::new("/")));
        let (root_pcs, root_schemas) = collect_workspace_pc_and_schemas(Path::new("/"));
        assert!(root_pcs.is_empty());
        assert!(root_schemas.is_empty());

        let tmp = tempfile::tempdir().expect("temp workspace");
        fs::create_dir_all(tmp.path().join("pc")).unwrap();
        fs::write(
            tmp.path().join("pc/card.pc"),
            "target html\npublic component Card { render div root { text \"Hi\" } }\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(tmp.path(), tmp.path().join("pc/loop"));
        }
        let (pcs, _) = collect_workspace_pc_and_schemas(tmp.path());
        assert_eq!(pcs.len(), 1);
        assert!(pcs.contains_key("pc/card.pc"));
    }
}
