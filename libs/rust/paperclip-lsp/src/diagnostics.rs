//! Live parse, multi-file semantic, and multi-target parity diagnostics for Paperclip (`.pc`) documents.

use std::path::Path;

use paperclip::{
    check_multi_target_parity, validate_graph_with_lint, Diagnostic, DiagnosticSeverity, PcGraph,
};

use crate::protocol::{diagnostic_severity, LspDiagnostic, Range};
use crate::text_index::normalize_path;
use crate::workspace::{OpenDocument, OverlayFileLoader, Workspace};

fn push_paperclip_diagnostic(open: &OpenDocument, d: Diagnostic, out: &mut Vec<LspDiagnostic>) {
    let severity = match d.severity {
        DiagnosticSeverity::Error => diagnostic_severity::ERROR,
        DiagnosticSeverity::Warning => diagnostic_severity::WARNING,
        DiagnosticSeverity::Info => diagnostic_severity::INFORMATION,
    };
    let message = match d.hint {
        Some(hint) if !hint.is_empty() => format!("{} ({hint})", d.message),
        _ => d.message,
    };
    let range = open.index.range_for_1based_line_col(&open.text, d.line, d.col);
    out.push(LspDiagnostic {
        range,
        severity,
        code: Some(d.code),
        source: "pc-lsp".to_string(),
        message,
    });
}

/// Compute LSP diagnostics for a single open document path (covering syntax errors, broken
/// imports, all multi-file `paperclip::validate_graph_with_lint` altitudes, and live
/// multi-target contract/icon/`select` parity when multiple `[[paperclip.targets]]` are configured).
pub fn compute_diagnostics(ws: &mut Workspace, doc_path: &str) -> Vec<LspDiagnostic> {
    let norm = normalize_path(doc_path);
    let Some(open) = ws.open_docs.get(&norm).cloned() else {
        return Vec::new();
    };

    // 1. Strict syntax check on the active document
    let parsed_doc = match ws.parse_strict(&norm, &open.text) {
        Ok(doc) => doc,
        Err(err) => {
            let range = open.index.range_for_span(&open.text, err.span);
            return vec![LspDiagnostic {
                range,
                severity: diagnostic_severity::ERROR,
                code: Some("pc.syntax_error".to_string()),
                source: "pc-lsp".to_string(),
                message: err.message,
            }];
        }
    };

    // 2. Multi-file graph loading (check each import explicitly so errors land on the exact `import` span)
    let mut out = Vec::new();
    match ws.load_graph_strict(&norm) {
        Ok(graph) => {
            let report =
                validate_graph_with_lint(&graph, &ws.registry, &ws.linters, &ws.lint_config);
            for d in report.all_diagnostics() {
                if normalize_path(&d.file) == norm {
                    push_paperclip_diagnostic(&open, d, &mut out);
                }
            }
        }
        Err(err_msg) => {
            // Locate which import caused the graph load failure, if any.
            let mut attributed = false;
            for imp in &parsed_doc.imports {
                let target = ws.resolve_import_path(&norm, &imp.path);
                if ws.read_source(&target).is_err()
                    || err_msg.contains(&target)
                    || err_msg.contains(&imp.path)
                {
                    let range = open.index.range_for_span(&open.text, imp.span);
                    out.push(LspDiagnostic {
                        range,
                        severity: diagnostic_severity::ERROR,
                        code: Some("pc.import_error".to_string()),
                        source: "pc-lsp".to_string(),
                        message: format!(
                            "Failed to load import `{}` (\"{}\"): {}",
                            imp.namespace, imp.path, err_msg
                        ),
                    });
                    attributed = true;
                }
            }
            if !attributed {
                out.push(LspDiagnostic {
                    range: Range::point(0, 0),
                    severity: diagnostic_severity::ERROR,
                    code: Some("pc.graph_error".to_string()),
                    source: "pc-lsp".to_string(),
                    message: err_msg,
                });
            }
        }
    }

    // 3. Live multi-target contract/variant/icon/select parity squiggles (only when multiple
    //    `[[paperclip.targets]]` or explicit fallbacks are configured, honoring unsaved overlays).
    let (configured_targets, fallbacks) = ws.configured_target_parity(&norm);
    if configured_targets.len() >= 2 || !fallbacks.is_empty() {
        let entries = ws.discover_workspace_pc_files(&norm);
        let anchor = ws
            .workspace_roots
            .first()
            .cloned()
            .unwrap_or_else(|| Path::new(&norm).to_path_buf());
        let loader = OverlayFileLoader::new(&ws.open_docs, &anchor);
        let (ws_graph, _) = PcGraph::load_workspace_cached(&entries, &loader, &mut ws.cache);
        let parity = check_multi_target_parity(&ws_graph, &configured_targets, &fallbacks);
        for d in parity.diagnostics {
            if normalize_path(&d.file) == norm {
                push_paperclip_diagnostic(&open, d, &mut out);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_index::path_to_uri;

    #[test]
    fn live_lsp_surfaces_multi_target_parity_squiggles_and_updates_on_unsaved_overlays() {
        let tmp = std::env::temp_dir().join(format!(
            "pc-lsp-target-parity-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(tmp.join("pc/web")).unwrap();
        std::fs::create_dir_all(tmp.join("pc/ios")).unwrap();

        std::fs::write(
            tmp.join("dotwork.toml"),
            r#"
[paperclip]
dirs = ["pc"]

[[paperclip.targets]]
name = "html"
emit = ["react.tsx", "css"]

[[paperclip.targets]]
name = "swiftui"
emit = ["swiftui"]

[[paperclip.targets]]
name = "compose"
emit = ["compose"]
"#,
        )
        .unwrap();

        let contracts_path = tmp.join("pc/contracts.pc");
        let tokens_path = tmp.join("pc/tokens.pc");
        let web_path = tmp.join("pc/web/pill.pc");
        let ios_path = tmp.join("pc/ios/pill.pc");

        let contracts_src = "public type PillProps = {\n  label: string\n}\n";
        let tokens_bad = "public token star = icon(sf: \"star.fill\")\n";
        let web_src = "target html\nimport \"../contracts.pc\" as api\npublic component Pill implements api.PillProps {\n  prop label: string = \"New\"\n  variant size = sm | md | lg\n  render span root { text label }\n}\n";
        let ios_bad = "target swiftui\nimport \"../contracts.pc\" as api\npublic component Pill implements api.PillProps {\n  prop label: string = \"New\"\n  variant size = sm | md\n  render Text root { text label }\n}\n";

        std::fs::write(&contracts_path, contracts_src).unwrap();
        std::fs::write(&tokens_path, tokens_bad).unwrap();
        std::fs::write(&web_path, web_src).unwrap();
        std::fs::write(&ios_path, ios_bad).unwrap();

        let mut ws = Workspace::new();
        ws.add_root(tmp.clone());

        // 1. `tokens.pc` gets an immediate red squiggle on line 0 for missing `material:` key
        let tok_norm = ws.open(
            path_to_uri(&tokens_path.to_string_lossy()),
            1,
            tokens_bad.to_string(),
        );
        let tok_diags = compute_diagnostics(&mut ws, &tok_norm);
        assert!(
            tok_diags
                .iter()
                .any(|d| d.code.as_deref() == Some("pc.target.missing_material_icon")
                    && d.range.start.line == 0),
            "expected missing_material_icon squiggle at line 0, got: {tok_diags:#?}"
        );

        // 2. `ios/pill.pc` gets an immediate red squiggle on the drifted `variant size` line
        let ios_norm = ws.open(
            path_to_uri(&ios_path.to_string_lossy()),
            1,
            ios_bad.to_string(),
        );
        let ios_diags = compute_diagnostics(&mut ws, &ios_norm);
        assert!(
            ios_diags
                .iter()
                .any(|d| d.code.as_deref() == Some("pc.target.variant_drift")
                    && d.range.start.line == 4),
            "expected variant_drift squiggle on line 4 (0-based), got: {ios_diags:#?}"
        );

        // 3. `contracts.pc` gets a squiggle for missing `compose` implementation
        let c_norm = ws.open(
            path_to_uri(&contracts_path.to_string_lossy()),
            1,
            contracts_src.to_string(),
        );
        let c_diags = compute_diagnostics(&mut ws, &c_norm);
        assert!(
            c_diags
                .iter()
                .any(|d| d.code.as_deref() == Some("pc.target.missing_implementation")
                    && d.message.contains("`compose`")),
            "expected missing compose implementation squiggle, got: {c_diags:#?}"
        );

        // 4. Unsaved in-memory overlay fixes immediately clear the squiggles without touching disk!
        ws.open(
            path_to_uri(&tokens_path.to_string_lossy()),
            2,
            "public token star = icon(sf: \"star.fill\", material: \"star\", lucide: \"star\")\n"
                .to_string(),
        );
        let tok_diags_fixed = compute_diagnostics(&mut ws, &tok_norm);
        assert!(
            tok_diags_fixed
                .iter()
                .all(|d| d.code.as_deref() != Some("pc.target.missing_material_icon")),
            "expected missing_material_icon cleared by overlay, got: {tok_diags_fixed:#?}"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
