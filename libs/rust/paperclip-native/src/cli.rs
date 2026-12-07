//! Shared CLI helpers for `pc-swift` and `pc-compose`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use paperclip::schema::TargetSchemaRegistry;
use paperclip::{validate_graph, DiagnosticSeverity, PcGraph};

use crate::{compose_schema, swiftui_schema};

/// Target schema registry preloaded with first-party native target schemas (`swiftui`, `compose`).
pub fn native_target_registry() -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::default();
    reg.register(swiftui_schema());
    reg.register(compose_schema());
    reg
}

/// Load a `.pc` graph from disk and optionally run full semantic + type validation.
pub fn load_and_validate(tool: &str, entry: &Path, skip_validate: bool) -> Result<PcGraph, ExitCode> {
    let graph = match PcGraph::load_fs(entry) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{tool}: {e}");
            return Err(ExitCode::from(1));
        }
    };

    if !skip_validate {
        let reg = native_target_registry();
        let diagnostics = validate_graph(&graph, &reg);
        let mut has_errors = false;
        for d in diagnostics {
            if matches!(d.severity, DiagnosticSeverity::Error) {
                has_errors = true;
                eprintln!(
                    "{tool}: {}:{}:{}: error [{}]: {}",
                    d.file, d.line, d.col, d.code, d.message
                );
                if let Some(hint) = &d.hint {
                    eprintln!("  hint: {hint}");
                }
            }
        }
        if has_errors {
            return Err(ExitCode::from(1));
        }
    }

    Ok(graph)
}

/// Emit compiled source to `--check`, `--out`, or stdout.
pub fn emit_or_check(
    tool: &str,
    rendered: &str,
    out_path: Option<&PathBuf>,
    check_path: Option<&PathBuf>,
    regen_hint: &str,
) -> ExitCode {
    if let Some(target) = check_path {
        let existing = match fs::read_to_string(target) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{tool}: failed to read {}: {e}", target.display());
                return ExitCode::from(1);
            }
        };
        if existing != rendered {
            eprintln!(
                "{tool}: {} is out of date. Regenerate with `{regen_hint}`.",
                target.display()
            );
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }

    if let Some(dest) = out_path {
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(e) = fs::create_dir_all(parent) {
                    eprintln!(
                        "{tool}: failed to create directory {}: {e}",
                        parent.display()
                    );
                    return ExitCode::from(1);
                }
            }
        }
        if let Err(e) = fs::write(dest, rendered) {
            eprintln!("{tool}: failed to write {}: {e}", dest.display());
            return ExitCode::from(1);
        }
    } else {
        print!("{rendered}");
    }

    ExitCode::SUCCESS
}
