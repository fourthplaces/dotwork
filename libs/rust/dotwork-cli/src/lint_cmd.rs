//! `dotwork lint`: Standalone multi-altitude Paperclip static analyzer & Design System Report Card CLI.
//!
//! Usage:
//!   dotwork lint [<file.pc | dir>] [--strict | --relaxed] [--fix] [--report] [--json] [--rules]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dotwork_paperclip::{dotwork_linter_registry, dotwork_schema_registry_for_dir};
use paperclip::{
    apply_safe_fixes, validate_graph_with_lint, DiagnosticSeverity, DotworkProjectConfig,
    LintPreset, PackageFileLoader, PcGraph, ALL_RULES,
};
use serde_json::json;

use crate::exit;

pub fn run_lint_cli(args: &[String]) -> u8 {
    let mut target: Option<PathBuf> = None;
    let mut strict = false;
    let mut relaxed = false;
    let mut apply_fix = false;
    let mut report_only = false;
    let mut json_output = false;
    let mut list_rules = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork lint [<file.pc | dir>] [--strict | --relaxed] [--fix] [--report] [--json] [--rules]"
                );
                return exit::DONE;
            }
            "--strict" => strict = true,
            "--relaxed" => relaxed = true,
            "--fix" => apply_fix = true,
            "--report" => report_only = true,
            "--json" => json_output = true,
            "--rules" => list_rules = true,
            other if !other.starts_with('-') && target.is_none() => {
                target = Some(PathBuf::from(other));
            }
            other => {
                eprintln!("dotwork lint: unknown argument `{other}`");
                return exit::USAGE;
            }
        }
    }

    if list_rules {
        if json_output {
            let rows: Vec<_> = ALL_RULES
                .iter()
                .map(|r| {
                    json!({
                        "id": r.id,
                        "category": r.category.as_str(),
                        "relaxed": r.relaxed.as_str(),
                        "recommended": r.recommended.as_str(),
                        "strict": r.strict.as_str(),
                        "description": r.description,
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".to_string())
            );
        } else {
            println!("Paperclip lint rules ({} total):", ALL_RULES.len());
            for r in ALL_RULES {
                println!(
                    "  {:<32} [{:<12}] relaxed={:<5} recommended={:<5} strict={:<5} — {}",
                    r.id,
                    r.category.as_str(),
                    r.relaxed.as_str(),
                    r.recommended.as_str(),
                    r.strict.as_str(),
                    r.description
                );
            }
        }
        return exit::DONE;
    }

    let anchor = target
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let mut cfg = DotworkProjectConfig::load(&anchor);
    if strict {
        cfg.paperclip.lint.preset = LintPreset::Strict;
    } else if relaxed {
        cfg.paperclip.lint.preset = LintPreset::Relaxed;
    }

    // Collect target `.pc` files.
    let files: Vec<PathBuf> = if let Some(ref t) = target {
        if t.is_file() {
            vec![t.clone()]
        } else if t.is_dir() {
            collect_pc_files_in_dir(t)
        } else {
            eprintln!("dotwork lint: path not found: {}", t.display());
            return exit::COMMAND_ERROR;
        }
    } else {
        match cfg.collect_pc_files() {
            Ok(f) if !f.is_empty() => f,
            _ => collect_pc_files_in_dir(&anchor),
        }
    };

    if files.is_empty() {
        eprintln!("dotwork lint: no `.pc` files found.");
        return exit::COMMAND_ERROR;
    }

    // Build a single merged workspace `PcGraph` across all `.pc` files so cross-file overlap,
    // near-duplicate component detection, duplicate tokens, and unused symbols work holistically!
    let pkg_loader = PackageFileLoader::for_path(&anchor);
    let mut merged: Option<PcGraph> = None;
    let mut load_errors: Vec<String> = Vec::new();

    for file in &files {
        let path_str = file.to_string_lossy().into_owned();
        match PcGraph::load(&path_str, &pkg_loader) {
            Ok(g) => match merged.as_mut() {
                None => merged = Some(g),
                Some(acc) => {
                    for (k, v) in g.documents {
                        acc.documents.entry(k).or_insert(v);
                    }
                    for (k, v) in g.resolved_imports {
                        acc.resolved_imports.entry(k).or_insert(v);
                    }
                    for (k, v) in g.resolved_import_targets {
                        acc.resolved_import_targets.entry(k).or_insert(v);
                    }
                    for (k, v) in g.file_packages {
                        acc.file_packages.entry(k).or_insert(v);
                    }
                    for (k, v) in g.file_module_ids {
                        acc.file_module_ids.entry(k).or_insert(v);
                    }
                }
            },
            Err(e) => load_errors.push(format!("{path_str}: {e}")),
        }
    }

    let Some(graph) = merged else {
        for err in &load_errors {
            eprintln!("dotwork lint: {err}");
        }
        return exit::COMMAND_ERROR;
    };

    let schemas = dotwork_schema_registry_for_dir(&anchor);
    let linters = dotwork_linter_registry();
    let report = validate_graph_with_lint(&graph, &schemas, &linters, &cfg.paperclip.lint);

    // Optional safe deterministic `--fix` pass.
    let mut total_fixed = 0usize;
    let mut fixed_files: BTreeMap<String, usize> = BTreeMap::new();
    if apply_fix {
        let mut by_file: BTreeMap<String, Vec<paperclip::LintFinding>> = BTreeMap::new();
        for f in &report.lint.findings {
            if f.fix.as_ref().is_some_and(|fx| fx.safe) {
                by_file
                    .entry(f.fix.as_ref().unwrap().file.clone())
                    .or_default()
                    .push(f.clone());
            }
        }
        for (file, file_findings) in by_file {
            if let Ok(src) = std::fs::read_to_string(&file) {
                let (updated, count) = apply_safe_fixes(&file, &src, &file_findings);
                if count > 0 && updated != src && std::fs::write(&file, &updated).is_ok() {
                    total_fixed += count;
                    fixed_files.insert(file, count);
                }
            }
        }
    }

    let ok = load_errors.is_empty() && !report.has_errors();
    if json_output {
        let payload = json!({
            "ok": ok,
            "loadErrors": load_errors,
            "compilerDiagnostics": report.compiler_diagnostics,
            "lint": report.lint,
            "fixedCount": total_fixed,
            "fixedFiles": fixed_files,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        for err in &load_errors {
            eprintln!("error [pc.load] {err}");
        }
        if !report_only {
            for d in &report.compiler_diagnostics {
                let sev = match d.severity {
                    DiagnosticSeverity::Error => "error",
                    DiagnosticSeverity::Warning => "warn",
                    DiagnosticSeverity::Info => "info",
                };
                println!("{}:{}:{} [{sev}] [{}] {}", d.file, d.line, d.col, d.code, d.message);
                if let Some(ref hint) = d.hint {
                    println!("  hint: {hint}");
                }
            }
            for f in &report.lint.findings {
                let d = &f.diagnostic;
                let sev = match d.severity {
                    DiagnosticSeverity::Error => "error",
                    DiagnosticSeverity::Warning => "warn",
                    DiagnosticSeverity::Info => "info",
                };
                println!(
                    "{}:{}:{} [{sev}] [{}] {}",
                    d.file, d.line, d.col, f.rule_id, d.message
                );
                if let Some(ref hint) = d.hint {
                    println!("  hint: {hint}");
                }
                for rel in &f.related {
                    println!("  related: {}:{}:{} — {}", rel.file, rel.line, rel.col, rel.label);
                }
            }
        }
        if total_fixed > 0 {
            println!("Applied {total_fixed} safe auto-fix(es) across {} file(s).", fixed_files.len());
        }
        print!("{}", report.lint.format_report_card());
    }

    if ok {
        exit::DONE
    } else {
        exit::COMMAND_ERROR
    }
}

fn collect_pc_files_in_dir(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_recursive(dir, &mut out);
    out.sort();
    out
}

fn collect_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, "node_modules" | "target" | ".git" | "dist") {
                continue;
            }
            collect_recursive(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("pc") {
            out.push(p);
        }
    }
}
