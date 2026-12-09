//! Compiler-backed LSP Quick Fixes (`textDocument/codeAction`) for Paperclip (`.pc`) files:
//! - `pc.unused_import` -> `"Prune unused imports"` via `paperclip::apply_graph_op(PruneUnusedImports)`
//! - `pc.hardcoded_token_match` -> `"Replace with `<token_ref>`"` surgical literal replacement
//! - `pc.unnarrowed_member_access` -> `"Add narrowing variant `<variant ... trigger { ... }>`"`

use std::collections::BTreeMap;

use paperclip::{
    apply_graph_op, serialize_document, validate_graph_with_lint, Diagnostic, GraphMutationOp,
};

use crate::protocol::{
    diagnostic_severity, CodeAction, LspDiagnostic, Position, Range, TextEdit, WorkspaceEdit,
};
use crate::text_index::{normalize_path, path_to_uri};
use crate::workspace::Workspace;

/// Compute compiler-backed quick fixes overlapping `request_range` in `doc_path`.
pub fn code_actions(ws: &mut Workspace, doc_path: &str, request_range: Range) -> Vec<CodeAction> {
    let norm = normalize_path(doc_path);
    let Some(open) = ws.open_docs.get(&norm).cloned() else {
        return Vec::new();
    };
    let Ok(graph) = ws.load_graph_strict(&norm) else {
        return Vec::new();
    };
    let report = validate_graph_with_lint(&graph, &ws.registry, &ws.linters, &ws.lint_config);
    let diags = report.all_diagnostics();
    let uri = path_to_uri(&norm);

    let mut actions: Vec<CodeAction> = Vec::new();
    let mut added_prune_unused = false;

    // 1. Emit compiler-backed safe auto-fixes from the unified lint engine (`LintFinding.fix`).
    for finding in &report.lint.findings {
        let Some(ref fix) = finding.fix else {
            continue;
        };
        if !fix.safe || normalize_path(&fix.file) != norm {
            continue;
        }
        let diag_range = open
            .index
            .range_for_1based_line_col(&open.text, finding.diagnostic.line, finding.diagnostic.col);
        if !ranges_overlap_lines(request_range, diag_range) {
            continue;
        }
        let lsp_diag = to_lsp_diag(&finding.diagnostic, diag_range);
        let edit_range = if let Some(ref target) = fix.target_text {
            find_literal_on_line(&open.text, fix.line.saturating_sub(1), target)
        } else if fix.replacement.is_empty() && fix.line > 0 {
            let line0 = (fix.line - 1) as u32;
            Some(Range::new(
                Position {
                    line: line0,
                    character: 0,
                },
                Position {
                    line: line0 + 1,
                    character: 0,
                },
            ))
        } else {
            None
        };
        if let Some(range) = edit_range {
            let mut changes = BTreeMap::new();
            changes.insert(
                uri.clone(),
                vec![TextEdit {
                    range,
                    new_text: fix.replacement.clone(),
                }],
            );
            actions.push(CodeAction {
                title: fix.title.clone(),
                kind: Some("quickfix".to_string()),
                is_preferred: Some(true),
                diagnostics: vec![lsp_diag],
                edit: Some(WorkspaceEdit { changes }),
            });
        }
    }

    for d in diags {
        if normalize_path(&d.file) != norm {
            continue;
        }
        let diag_range = open.index.range_for_1based_line_col(&open.text, d.line, d.col);
        if !ranges_overlap_lines(request_range, diag_range) {
            continue;
        }
        let lsp_diag = to_lsp_diag(&d, diag_range);

        match d.code.as_str() {
            "pc.unused_import" | "pc.lint.unused-import" if !added_prune_unused => {
                let mut staged = graph.clone();
                if apply_graph_op(
                    &mut staged,
                    &GraphMutationOp::PruneUnusedImports { file: norm.clone() },
                )
                .is_ok()
                {
                    if let Some(updated_doc) = staged.documents.get(&norm) {
                        let new_text = serialize_document(updated_doc);
                        if new_text != open.text {
                            added_prune_unused = true;
                            let mut changes = BTreeMap::new();
                            changes.insert(
                                uri.clone(),
                                vec![TextEdit {
                                    range: open.index.full_document_range(&open.text),
                                    new_text,
                                }],
                            );
                            actions.push(CodeAction {
                                title: "Prune unused imports".to_string(),
                                kind: Some("quickfix".to_string()),
                                is_preferred: Some(true),
                                diagnostics: vec![lsp_diag],
                                edit: Some(WorkspaceEdit { changes }),
                            });
                        }
                    }
                }
            }
            "pc.hardcoded_token_match" => {
                if let Some((token_ref, val_key)) = parse_hardcoded_token_hint(d.hint.as_deref()) {
                    if let Some(edit_range) =
                        find_literal_on_line(&open.text, d.line.saturating_sub(1), &val_key)
                    {
                        let mut changes = BTreeMap::new();
                        changes.insert(
                            uri.clone(),
                            vec![TextEdit {
                                range: edit_range,
                                new_text: token_ref.clone(),
                            }],
                        );
                        actions.push(CodeAction {
                            title: format!("Replace `{val_key}` with `{token_ref}`"),
                            kind: Some("quickfix".to_string()),
                            is_preferred: Some(true),
                            diagnostics: vec![lsp_diag],
                            edit: Some(WorkspaceEdit { changes }),
                        });
                    }
                }
            }
            "pc.unnarrowed_member_access" => {
                if let Some(variant_decl) = extract_backticked_variant_decl(d.hint.as_deref()) {
                    if let Some(insert_pos) =
                        find_component_variant_insert_pos(&open.text, d.line.saturating_sub(1))
                    {
                        let mut changes = BTreeMap::new();
                        changes.insert(
                            uri.clone(),
                            vec![TextEdit {
                                range: Range::new(insert_pos, insert_pos),
                                new_text: format!("  {variant_decl}\n"),
                            }],
                        );
                        actions.push(CodeAction {
                            title: format!("Add `{variant_decl}`"),
                            kind: Some("quickfix".to_string()),
                            is_preferred: Some(true),
                            diagnostics: vec![lsp_diag],
                            edit: Some(WorkspaceEdit { changes }),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    actions
}

fn ranges_overlap_lines(a: Range, b: Range) -> bool {
    a.start.line <= b.end.line && b.start.line <= a.end.line
}

fn to_lsp_diag(d: &Diagnostic, range: Range) -> LspDiagnostic {
    let severity = match d.severity {
        paperclip::DiagnosticSeverity::Error => diagnostic_severity::ERROR,
        paperclip::DiagnosticSeverity::Warning => diagnostic_severity::WARNING,
        paperclip::DiagnosticSeverity::Info => diagnostic_severity::INFORMATION,
    };
    let message = match &d.hint {
        Some(hint) if !hint.is_empty() => format!("{} ({hint})", d.message),
        _ => d.message.clone(),
    };
    LspDiagnostic {
        range,
        severity,
        code: Some(d.code.clone()),
        source: "pc-lsp".to_string(),
        message,
    }
}

/// Parse `"Use `<token_ref>` instead of `<val_key>`."` from `pc.hardcoded_token_match`.
fn parse_hardcoded_token_hint(hint: Option<&str>) -> Option<(String, String)> {
    let h = hint?;
    let rest = h.strip_prefix("Use `")?;
    let (tok_ref, after_tok) = rest.split_once("` instead of `")?;
    let val_key = after_tok.strip_suffix("`.")?;
    if tok_ref.is_empty() || val_key.is_empty() {
        return None;
    }
    Some((tok_ref.to_string(), val_key.to_string()))
}

/// Locate `needle` (case-insensitive for hex colors) after `:` on `line_idx` (0-based).
fn find_literal_on_line(text: &str, line_idx: usize, needle: &str) -> Option<Range> {
    let line = text.lines().nth(line_idx)?;
    let search_start = line.find(':').map(|c| c + 1).unwrap_or(0);
    let slice = &line[search_start..];
    let lower_slice = slice.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let rel_byte = lower_slice.find(&lower_needle)?;
    let start_byte = search_start + rel_byte;
    let end_byte = start_byte + needle.len();
    let start_col = line[..start_byte].encode_utf16().count() as u32;
    let end_col = line[..end_byte].encode_utf16().count() as u32;
    Some(Range::new(
        Position {
            line: line_idx as u32,
            character: start_col,
        },
        Position {
            line: line_idx as u32,
            character: end_col,
        },
    ))
}

/// Extract backticked `variant ... trigger { ... }` from a `pc.unnarrowed_member_access` hint.
fn extract_backticked_variant_decl(hint: Option<&str>) -> Option<String> {
    let h = hint?;
    let mut parts = h.split('`');
    while let Some(_) = parts.next() {
        if let Some(code) = parts.next() {
            if code.starts_with("variant ") && code.contains("trigger") {
                return Some(code.to_string());
            }
        }
    }
    None
}

/// Find the line right before `render ` inside the enclosing `component` of `diag_line` (0-based).
fn find_component_variant_insert_pos(text: &str, diag_line: usize) -> Option<Position> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return None;
    }
    let start = diag_line.min(lines.len().saturating_sub(1));
    // Walk upward to find the `render ` line of the enclosing component (or `component ` header).
    let mut render_line: Option<usize> = None;
    for i in (0..=start).rev() {
        let t = lines[i].trim_start();
        if t.starts_with("render ") {
            render_line = Some(i);
            break;
        }
        if t.starts_with("component ") || t.starts_with("public component ") {
            return Some(Position {
                line: (i + 1) as u32,
                character: 0,
            });
        }
    }
    render_line.map(|line| Position {
        line: line as u32,
        character: 0,
    })
}
