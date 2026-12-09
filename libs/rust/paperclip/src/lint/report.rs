//! Rich lint findings, multi-span diagnostics, safe auto-fixes, and Design System Report Card.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::lint::config::RuleCategory;
use crate::schema::{Diagnostic, DiagnosticAltitude, DiagnosticSeverity};

/// Secondary labeled span for multi-span diagnostics (e.g., ancestor `overflow: hidden`
/// breaking child `position: sticky`, or both near-duplicate button components).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticSpan {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub label: String,
}

/// Deterministic, zero-ambiguity safe text replacement for `--fix` and LSP `codeAction`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LintFix {
    pub title: String,
    pub file: String,
    /// Byte offsets into the file when available (`0..0` when line-based).
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
    /// Exact literal substring to replace on `line` when `start == 0 && end == 0`, or full span replacement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_text: Option<String>,
    pub replacement: String,
    /// True only when the rewrite preserves visual behavior 100% (safe for `--fix`).
    pub safe: bool,
}

/// Rich lint finding carrying multi-span labels, safe auto-fix, and single-turn AI fix context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LintFinding {
    #[serde(flatten)]
    pub diagnostic: Diagnostic,
    pub rule_id: String,
    pub category: RuleCategory,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<DiagnosticSpan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<LintFix>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix_context: Option<Value>,
}

impl LintFinding {
    /// Convert into a plain [`Diagnostic`] (appending related span context into `hint` when present).
    pub fn to_diagnostic(&self) -> Diagnostic {
        let mut d = self.diagnostic.clone();
        if !self.related.is_empty() {
            let rel_summary = self
                .related
                .iter()
                .map(|r| format!("{}:{}:{} ({})", r.file, r.line, r.col, r.label))
                .collect::<Vec<_>>()
                .join("; ");
            d.hint = Some(match d.hint {
                Some(h) if !h.is_empty() => format!("{h} [related: {rel_summary}]"),
                _ => format!("Related: {rel_summary}"),
            });
        }
        d
    }
}

/// Audited active `// pc-allow(<rule>): <reason>` suppression that matched at least one finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAllowance {
    pub file: String,
    pub line: usize,
    pub rule: String,
    pub reason: String,
}

/// Quantitative Design System Report Card (Project-Wallace-style workspace X-ray).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystemReport {
    pub files_analyzed: usize,
    pub components_analyzed: usize,
    pub total_color_usages: usize,
    pub tokenized_color_usages: usize,
    pub unique_raw_colors: Vec<String>,
    pub total_spacing_usages: usize,
    pub tokenized_spacing_usages: usize,
    pub unique_raw_spacings: Vec<String>,
    pub total_radius_usages: usize,
    pub tokenized_radius_usages: usize,
    pub unique_raw_radii: Vec<String>,
    /// Overall percentage (0.0..=100.0) of design-system values backed by tokens.
    pub token_adoption_percent: f64,
    /// Per-theme-variant color coverage: `variant -> (covered, total)`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub theme_coverage: BTreeMap<String, (usize, usize)>,
    pub mixin_reuse_opportunities: usize,
    pub overlap_clusters: usize,
    pub near_duplicate_components: usize,
    pub active_allowances: usize,
    pub safe_fixable_count: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
}

/// Full output of Paperclip's standalone lint engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LintReport {
    pub findings: Vec<LintFinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowances: Vec<ActiveAllowance>,
    pub summary: DesignSystemReport,
}

impl LintReport {
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.diagnostic.severity == DiagnosticSeverity::Error)
    }

    pub fn to_diagnostics(&self) -> Vec<Diagnostic> {
        self.findings.iter().map(LintFinding::to_diagnostic).collect()
    }

    /// Format a concise, human-scannable Design System Report Card for CLI/CI.
    pub fn format_report_card(&self) -> String {
        let s = &self.summary;
        let mut out = String::new();
        out.push_str(&format!(
            "Paperclip Design System Report ({} files, {} components)\n",
            s.files_analyzed, s.components_analyzed
        ));
        out.push_str(&format!(
            "  Health:      {} error(s), {} warning(s), {} info(s) · {} justified pc-allow(s)\n",
            s.error_count, s.warning_count, s.info_count, s.active_allowances
        ));
        out.push_str(&format!(
            "  Tokens:      {:.1}% tokenized (colors {}/{}, spacing {}/{}, radii {}/{})\n",
            s.token_adoption_percent,
            s.tokenized_color_usages,
            s.total_color_usages,
            s.tokenized_spacing_usages,
            s.total_spacing_usages,
            s.tokenized_radius_usages,
            s.total_radius_usages,
        ));
        if !s.unique_raw_colors.is_empty() {
            let preview: Vec<&str> = s.unique_raw_colors.iter().take(6).map(String::as_str).collect();
            out.push_str(&format!(
                "  Raw colors:  {} unique ({}{})\n",
                s.unique_raw_colors.len(),
                preview.join(", "),
                if s.unique_raw_colors.len() > 6 { ", ..." } else { "" }
            ));
        }
        if !s.unique_raw_spacings.is_empty() {
            let preview: Vec<&str> = s.unique_raw_spacings.iter().take(6).map(String::as_str).collect();
            out.push_str(&format!(
                "  Raw spacing: {} unique ({}{})\n",
                s.unique_raw_spacings.len(),
                preview.join(", "),
                if s.unique_raw_spacings.len() > 6 { ", ..." } else { "" }
            ));
        }
        if !s.theme_coverage.is_empty() {
            let parts: Vec<String> = s
                .theme_coverage
                .iter()
                .map(|(v, (cov, tot))| format!("{v}: {cov}/{tot}"))
                .collect();
            out.push_str(&format!("  Themes:      {}\n", parts.join(", ")));
        }
        if s.mixin_reuse_opportunities > 0
            || s.overlap_clusters > 0
            || s.near_duplicate_components > 0
        {
            out.push_str(&format!(
                "  DRY/Overlap: {} mixin opportunity(ies), {} repeated style cluster(s), {} near-duplicate component pair(s)\n",
                s.mixin_reuse_opportunities, s.overlap_clusters, s.near_duplicate_components
            ));
        }
        if s.safe_fixable_count > 0 {
            out.push_str(&format!(
                "  Auto-fix:    {} safe mechanical fix(es) available (`--fix`)\n",
                s.safe_fixable_count
            ));
        }
        out
    }
}

/// Combined compiler validation (`Syntax`/`Target`/`Graph`/`Component`/`Style`) + configurable `LintReport`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    /// Core compiler diagnostics (syntax, target, graph, component, style — non-suppressible).
    pub compiler_diagnostics: Vec<Diagnostic>,
    /// Configurable static-analysis & design-system lint report.
    pub lint: LintReport,
}

impl ValidationReport {
    pub fn all_diagnostics(&self) -> Vec<Diagnostic> {
        let mut out = self.compiler_diagnostics.clone();
        out.extend(self.lint.to_diagnostics());
        out
    }

    pub fn has_errors(&self) -> bool {
        self.compiler_diagnostics
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error)
            || self.lint.has_errors()
    }

    pub fn error_count(&self) -> usize {
        self.compiler_diagnostics
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error)
            .count()
            + self.lint.summary.error_count
    }

    pub fn warning_count(&self) -> usize {
        self.compiler_diagnostics
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Warning)
            .count()
            + self.lint.summary.warning_count
    }
}

/// Apply all **safe** deterministic fixes for a single file's source text, returning the updated
/// source and number of applied fixes. Non-overlapping edits are applied bottom-to-top.
pub fn apply_safe_fixes(file: &str, source: &str, findings: &[LintFinding]) -> (String, usize) {
    let mut byte_edits: Vec<(usize, usize, String)> = Vec::new();
    let mut line_edits: Vec<(usize, Option<String>, String)> = Vec::new();

    for f in findings {
        let Some(ref fix) = f.fix else {
            continue;
        };
        if !fix.safe || fix.file != file {
            continue;
        }
        if fix.end > fix.start && fix.end <= source.len() {
            byte_edits.push((fix.start, fix.end, fix.replacement.clone()));
        } else if fix.line > 0 {
            line_edits.push((fix.line, fix.target_text.clone(), fix.replacement.clone()));
        }
    }

    let mut out = source.to_string();
    let mut applied = 0usize;

    // 1. Apply exact byte-span edits from end to start (skipping overlaps).
    if !byte_edits.is_empty() {
        byte_edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        let mut last_start = usize::MAX;
        for (start, end, repl) in byte_edits {
            if end <= last_start && out.is_char_boundary(start) && out.is_char_boundary(end) {
                out.replace_range(start..end, &repl);
                last_start = start;
                applied += 1;
            }
        }
    }

    // 2. Apply line-scoped literal edits (skipping if byte edits already changed offsets).
    if !line_edits.is_empty() && applied == 0 {
        let mut lines: Vec<String> = out.split('\n').map(String::from).collect();
        // Sort bottom-to-top so line deletions keep earlier line numbers intact.
        line_edits.sort_by(|a, b| b.0.cmp(&a.0));
        let mut touched_lines = std::collections::BTreeSet::new();
        for (line_1based, target_text, repl) in line_edits {
            let idx = line_1based.saturating_sub(1);
            if idx >= lines.len() || !touched_lines.insert(idx) {
                continue;
            }
            if let Some(target) = target_text {
                if let Some(pos) = lines[idx].find(&target) {
                    let mut updated = lines[idx].clone();
                    updated.replace_range(pos..pos + target.len(), &repl);
                    lines[idx] = updated;
                    applied += 1;
                }
            } else if repl.is_empty() {
                lines.remove(idx);
                applied += 1;
            }
        }
        out = lines.join("\n");
    }

    (out, applied)
}

/// Helper for constructing a lint [`Diagnostic`].
pub fn make_lint_diagnostic(
    severity: DiagnosticSeverity,
    file: impl Into<String>,
    line: usize,
    col: usize,
    rule_id: &str,
    message: impl Into<String>,
    hint: Option<String>,
) -> Diagnostic {
    Diagnostic {
        severity,
        altitude: DiagnosticAltitude::Lint,
        file: file.into(),
        line,
        col,
        code: format!("pc.lint.{rule_id}"),
        message: message.into(),
        hint,
    }
}
