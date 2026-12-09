//! Live parse & multi-file semantic diagnostics for Paperclip (`.pc`) documents.

use paperclip::{validate_graph_with_lint, DiagnosticSeverity};

use crate::protocol::{diagnostic_severity, LspDiagnostic, Range};
use crate::text_index::normalize_path;
use crate::workspace::Workspace;

/// Compute LSP diagnostics for a single open document path (covering syntax errors, broken
/// imports, and all multi-file `paperclip::validate_graph` altitudes).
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
            let diags = report.all_diagnostics();
            for d in diags {
                if normalize_path(&d.file) != norm {
                    continue;
                }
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

    out
}
