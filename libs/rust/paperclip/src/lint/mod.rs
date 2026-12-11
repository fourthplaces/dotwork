//! Standalone, target-agnostic Paperclip static analyzer & multi-altitude linter.
//!
//! Target-specific rule packs (such as `paperclip-html`'s `HtmlLinter`) register via the
//! [`TargetLinter`] trait so `paperclip` core remains 100% target-agnostic.

pub mod color;
pub mod config;
pub mod index;
pub mod overlap;
pub mod report;
pub mod rules;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::Value;

pub use color::{
    apca_min_lc, evaluate_readability, is_structural_color_keyword, parse_color_expr,
    parse_color_str, parse_hex_color, solve_minimal_lightness, solve_scrim_opacity, ContrastPolicy,
    ReadabilityVerdict, Rgba,
};
pub use config::{
    glob_match, lookup_rule_meta, matches_any_glob, normalize_rule_id, AiStandardsConfig,
    LayerRule, LintConfig, LintLevel, LintPreset, PathLintOverride, RuleCategory, RuleMeta,
    ALL_RULES,
};
pub use index::{
    canonical_expr_str, canonical_prop_key, classify_design_token, extract_px, DesignTokenKind,
    IndexedDesignToken, ResolvedStyleView, TokenMatrixIndex,
};
pub use report::{
    apply_safe_fixes, find_preceding_frame_annotation_span, make_lint_diagnostic, ActiveAllowance,
    DesignSystemReport, DiagnosticSpan, LintFinding, LintFix, LintReport, ValidationReport,
};
pub use rules::{
    collect_document_frames, infer_canvas_frame_gap, next_canvas_append_origin,
    next_non_overlapping_frame_origin, CanvasFrameRect, DEFAULT_FRAME_GAP_PX,
};

use crate::ast::LintAllowDirective;
use crate::schema::{
    validate_graph, Diagnostic, DiagnosticAltitude, DiagnosticSeverity, TargetSchemaRegistry,
};
use crate::semantic::PcGraph;

/// Raw un-filtered finding emitted by core or target-specific lint passes before preset severity,
/// path overrides, read-only package filtering, and `// pc-allow(...)` evaluation are applied.
#[derive(Debug, Clone)]
pub struct RawLintFinding {
    pub rule_id: &'static str,
    pub category: RuleCategory,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub hint: Option<String>,
    pub related: Vec<DiagnosticSpan>,
    pub fix: Option<LintFix>,
    pub fix_context: Option<Value>,
}

/// Shared read-only analysis context handed to core rules and every registered [`TargetLinter`].
pub struct LintContext<'a> {
    pub graph: &'a PcGraph,
    pub config: &'a LintConfig,
    pub tokens: &'a TokenMatrixIndex,
}

/// Pluggable target-specific linter implemented by target crates (e.g. `paperclip-html::HtmlLinter`).
pub trait TargetLinter: Send + Sync {
    /// Target ID handled by this linter (e.g. `"html"`, `"swiftui"`, `"compose"`).
    fn target_id(&self) -> &str;
    /// Run target-specific lint rules across matching documents in `ctx.graph`.
    fn lint(&self, ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>);
}

/// Registry of pluggable [`TargetLinter`] implementations.
#[derive(Default, Clone)]
pub struct LinterRegistry {
    linters: BTreeMap<String, Arc<dyn TargetLinter>>,
}

impl LinterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<L: TargetLinter + 'static>(&mut self, linter: L) {
        self.linters
            .insert(linter.target_id().to_string(), Arc::new(linter));
    }

    pub fn get(&self, target_id: &str) -> Option<&Arc<dyn TargetLinter>> {
        self.linters.get(target_id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<dyn TargetLinter>> {
        self.linters.values()
    }
}

/// Run the standalone multi-altitude Paperclip linter across `graph` with `linters` and `config`.
pub fn lint_graph(
    graph: &PcGraph,
    linters: &LinterRegistry,
    config: &LintConfig,
) -> LintReport {
    let tokens = TokenMatrixIndex::build(graph, config);
    let ctx = LintContext {
        graph,
        config,
        tokens: &tokens,
    };

    let mut raw: Vec<RawLintFinding> = Vec::new();
    let mut metrics = rules::TokenMetrics::default();
    let mut overlap_stats = overlap::OverlapStats::default();

    // 1. Core target-agnostic rules + overlap/reuse analysis.
    if config.preset != LintPreset::Off || !config.rules.is_empty() || !config.overrides.is_empty()
    {
        rules::run_core_rules(&ctx, &mut raw, &mut metrics);
        overlap::run_overlap_analysis(&ctx, &mut raw, &mut overlap_stats);

        // 2. Run each registered TargetLinter whose target appears in the graph.
        let present_targets: BTreeSet<&str> = graph
            .documents
            .values()
            .map(|d| d.effective_target())
            .collect();
        for linter in linters.iter() {
            if present_targets.contains(linter.target_id()) {
                linter.lint(&ctx, &mut raw);
            }
        }
    }

    // 3. Index `// pc-allow(...)` directives per file and validate malformed / blanket directives.
    let mut allows_by_file: BTreeMap<String, Vec<(LintAllowDirective, bool)>> = BTreeMap::new();
    let mut findings: Vec<LintFinding> = Vec::new();
    let mut active_allowances: Vec<ActiveAllowance> = Vec::new();

    for (file, doc) in &graph.documents {
        if is_read_only_package_file(graph, file) {
            continue;
        }
        let entry = allows_by_file.entry(file.clone()).or_default();
        for dir in &doc.lint_allows {
            let malformed = dir.rules.is_empty()
                || dir.reason.trim().is_empty()
                || dir.rules.iter().any(|r| r == "*" || r.eq_ignore_ascii_case("all"));
            if malformed {
                let lvl = config.effective_level("invalid-allow", file);
                if lvl != LintLevel::Off {
                    findings.push(LintFinding {
                        diagnostic: make_lint_diagnostic(
                            level_to_severity(lvl),
                            file.clone(),
                            dir.line,
                            dir.span.col.max(1),
                            "invalid-allow",
                            format!(
                                "Invalid lint allowance `{}`: specify exact rule name(s) and a non-empty reason.",
                                dir.raw.as_deref().unwrap_or("pc-allow")
                            ),
                            Some(
                                "Use `// pc-allow(<rule-id>): <why>` (e.g. `// pc-allow(no-magic-spacing): optical icon alignment`)."
                                    .to_string(),
                            ),
                        ),
                        rule_id: "invalid-allow".to_string(),
                        category: RuleCategory::DeadCode,
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            } else {
                entry.push((dir.clone(), false));
            }
        }
    }

    // 4. Filter raw findings by read-only package guard, effective config level, and `// pc-allow(...)`.
    for rf in raw {
        if is_read_only_package_file(graph, &rf.file) {
            continue;
        }
        let lvl = config.effective_level(rf.rule_id, &rf.file);
        if lvl == LintLevel::Off {
            continue;
        }

        // Check whether a valid `// pc-allow(<rule>): <reason>` applies to this line or enclosing block.
        let mut suppressed = false;
        let mut locked_violation: Option<(usize, String)> = None;
        if let Some(directives) = allows_by_file.get_mut(&rf.file) {
            for (dir, used) in directives.iter_mut() {
                if allow_applies_to_line(graph, &rf.file, dir, rf.line)
                    && dir
                        .rules
                        .iter()
                        .any(|r| normalize_rule_id(r) == rf.rule_id)
                {
                    if config.is_locked(rf.rule_id) {
                        locked_violation = Some((dir.line, rf.rule_id.to_string()));
                        *used = true;
                        break;
                    }
                    *used = true;
                    suppressed = true;
                    active_allowances.push(ActiveAllowance {
                        file: rf.file.clone(),
                        line: dir.line,
                        rule: rf.rule_id.to_string(),
                        reason: dir.reason.clone(),
                    });
                    break;
                }
            }
        }
        if let Some((allow_line, rule)) = locked_violation {
            findings.push(LintFinding {
                diagnostic: make_lint_diagnostic(
                    DiagnosticSeverity::Error,
                    rf.file.clone(),
                    allow_line,
                    1,
                    "invalid-allow",
                    format!(
                        "Rule `{rule}` is locked in project config and cannot be suppressed with `// pc-allow`."
                    ),
                    Some(format!("Fix the `{rule}` violation instead of suppressing it.")),
                ),
                rule_id: "invalid-allow".to_string(),
                category: RuleCategory::Architecture,
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
        if suppressed {
            continue;
        }

        findings.push(LintFinding {
            diagnostic: make_lint_diagnostic(
                level_to_severity(lvl),
                rf.file,
                rf.line,
                rf.col,
                rf.rule_id,
                rf.message,
                rf.hint,
            ),
            rule_id: rf.rule_id.to_string(),
            category: rf.category,
            related: rf.related,
            fix: rf.fix,
            fix_context: rf.fix_context,
        });
    }

    // 5. Flag stale / unnecessary `// pc-allow(...)` directives.
    for (file, directives) in allows_by_file {
        let lvl = config.effective_level("unnecessary-allow", &file);
        if lvl == LintLevel::Off {
            continue;
        }
        for (dir, used) in directives {
            if !used {
                findings.push(LintFinding {
                    diagnostic: make_lint_diagnostic(
                        level_to_severity(lvl),
                        file.clone(),
                        dir.line,
                        dir.span.col.max(1),
                        "unnecessary-allow",
                        format!(
                            "Unnecessary `{}` — none of the allowed rule(s) triggered here.",
                            dir.format_comment()
                        ),
                        Some("Remove this stale `// pc-allow(...)` comment.".to_string()),
                    ),
                    rule_id: "unnecessary-allow".to_string(),
                    category: RuleCategory::DeadCode,
                    related: Vec::new(),
                    fix: Some(LintFix {
                        title: "Remove stale `// pc-allow` comment".to_string(),
                        file: file.clone(),
                        start: 0,
                        end: 0,
                        line: dir.line,
                        col: 1,
                        target_text: None,
                        replacement: String::new(),
                        safe: true,
                    }),
                    fix_context: None,
                });
            }
        }
    }

    // 6. Deterministic sort.
    findings.sort_by(|a, b| {
        a.diagnostic
            .file
            .cmp(&b.diagnostic.file)
            .then_with(|| a.diagnostic.line.cmp(&b.diagnostic.line))
            .then_with(|| a.diagnostic.col.cmp(&b.diagnostic.col))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| a.diagnostic.message.cmp(&b.diagnostic.message))
    });

    // 7. Assemble Design System Report Card.
    let files_analyzed = graph
        .documents
        .keys()
        .filter(|f| !is_read_only_package_file(graph, f))
        .count();
    let components_analyzed = graph
        .documents
        .iter()
        .filter(|(f, _)| !is_read_only_package_file(graph, f))
        .map(|(_, d)| d.components.len())
        .sum();
    let total_vals =
        metrics.total_color_usages + metrics.total_spacing_usages + metrics.total_radius_usages;
    let tok_vals = metrics.tokenized_color_usages
        + metrics.tokenized_spacing_usages
        + metrics.tokenized_radius_usages;
    let adoption = if total_vals == 0 {
        100.0
    } else {
        ((tok_vals as f64 / total_vals as f64) * 1000.0).round() / 10.0
    };

    let error_count = findings
        .iter()
        .filter(|f| f.diagnostic.severity == DiagnosticSeverity::Error)
        .count();
    let warning_count = findings
        .iter()
        .filter(|f| f.diagnostic.severity == DiagnosticSeverity::Warning)
        .count();
    let info_count = findings
        .iter()
        .filter(|f| f.diagnostic.severity == DiagnosticSeverity::Info)
        .count();
    let safe_fixable_count = findings
        .iter()
        .filter(|f| f.fix.as_ref().is_some_and(|fx| fx.safe))
        .count();

    LintReport {
        summary: DesignSystemReport {
            files_analyzed,
            components_analyzed,
            total_color_usages: metrics.total_color_usages,
            tokenized_color_usages: metrics.tokenized_color_usages,
            unique_raw_colors: metrics.unique_raw_colors.into_iter().collect(),
            total_spacing_usages: metrics.total_spacing_usages,
            tokenized_spacing_usages: metrics.tokenized_spacing_usages,
            unique_raw_spacings: metrics.unique_raw_spacings.into_iter().collect(),
            total_radius_usages: metrics.total_radius_usages,
            tokenized_radius_usages: metrics.tokenized_radius_usages,
            unique_raw_radii: metrics.unique_raw_radii.into_iter().collect(),
            token_adoption_percent: adoption,
            theme_coverage: metrics.theme_coverage,
            mixin_reuse_opportunities: overlap_stats.mixin_reuse_opportunities,
            overlap_clusters: overlap_stats.overlap_clusters,
            near_duplicate_components: overlap_stats.near_duplicate_components,
            active_allowances: active_allowances.len(),
            safe_fixable_count,
            error_count,
            warning_count,
            info_count,
        },
        findings,
        allowances: active_allowances,
    }
}

/// Combined compiler validation (`Syntax`/`Target`/`Graph`/`Component`/`Style`) + configurable
/// multi-altitude [`lint_graph`]. Deduplicates legacy hardcoded lint diagnostics from `validate_graph`
/// so consumers never receive duplicate `unused_import`/`unused_token`/`hardcoded_token_match` entries.
pub fn validate_graph_with_lint(
    graph: &PcGraph,
    schemas: &TargetSchemaRegistry,
    linters: &LinterRegistry,
    config: &LintConfig,
) -> ValidationReport {
    let compiler_diagnostics: Vec<Diagnostic> = validate_graph(graph, schemas)
        .into_iter()
        .filter(|d| d.altitude != DiagnosticAltitude::Lint)
        .collect();
    let lint = lint_graph(graph, linters, config);
    ValidationReport {
        compiler_diagnostics,
        lint,
    }
}

fn level_to_severity(lvl: LintLevel) -> DiagnosticSeverity {
    match lvl {
        LintLevel::Error => DiagnosticSeverity::Error,
        LintLevel::Warn => DiagnosticSeverity::Warning,
        LintLevel::Off => DiagnosticSeverity::Info,
    }
}

fn is_read_only_package_file(graph: &PcGraph, file: &str) -> bool {
    graph.is_read_only_file(file)
}

/// Check if `dir` (`// pc-allow(...)`) applies to a diagnostic at `diag_line` (either exact target
/// line, or if bound to a enclosing `StyleBlock` / `ElementNode` / `ComponentDecl` spanning `diag_line`).
fn allow_applies_to_line(
    graph: &PcGraph,
    file: &str,
    dir: &LintAllowDirective,
    diag_line: usize,
) -> bool {
    if dir.target_line == diag_line || dir.line == diag_line {
        return true;
    }
    let Some(doc) = graph.documents.get(file) else {
        return false;
    };
    let Some(ref target_id) = dir.target_id else {
        return false;
    };
    // Check if the directive is attached to an enclosing component/element/style block covering `diag_line`.
    for comp in &doc.components {
        if &comp.id == target_id && span_contains_line(comp.span, diag_line, comp.render.as_ref()) {
            return true;
        }
        if let Some(ref render) = comp.render {
            if element_id_covers_line(render, target_id, diag_line) {
                return true;
            }
        }
    }
    for st in &doc.styles {
        if &st.id == target_id && style_covers_line(st, diag_line) {
            return true;
        }
    }
    for frame in &doc.frames {
        if element_id_covers_line(frame, target_id, diag_line) {
            return true;
        }
    }
    false
}

fn span_contains_line(span: crate::ast::Span, line: usize, render: Option<&crate::ast::ElementNode>) -> bool {
    if line < span.line {
        return false;
    }
    let max_line = render.map(max_element_line).unwrap_or(span.line);
    line <= max_line + 1
}

fn style_covers_line(st: &crate::ast::StyleBlock, line: usize) -> bool {
    if line < st.span.line {
        return false;
    }
    let max_line = st
        .declarations
        .iter()
        .map(|d| d.span.line)
        .max()
        .unwrap_or(st.span.line);
    line <= max_line + 1
}

fn max_element_line(el: &crate::ast::ElementNode) -> usize {
    let mut m = el.span.line;
    for st in &el.styles {
        m = m.max(st.span.line);
        for d in &st.declarations {
            m = m.max(d.span.line);
        }
    }
    for ov in &el.overrides {
        m = m.max(ov.span.line);
        for st in &ov.styles {
            for d in &st.declarations {
                m = m.max(d.span.line);
            }
        }
    }
    for ch in &el.children {
        match ch {
            crate::ast::ChildNode::Element(cel) => m = m.max(max_element_line(cel)),
            crate::ast::ChildNode::Slot { children, span, .. }
            | crate::ast::ChildNode::Insert { children, span, .. } => {
                m = m.max(span.line);
                for n in children {
                    if let crate::ast::ChildNode::Element(nel) = n {
                        m = m.max(max_element_line(nel));
                    }
                }
            }
            crate::ast::ChildNode::Text { span, .. } => m = m.max(span.line),
        }
    }
    m
}

fn element_id_covers_line(el: &crate::ast::ElementNode, target_id: &str, line: usize) -> bool {
    if el.id == target_id && line >= el.span.line && line <= max_element_line(el) + 1 {
        return true;
    }
    for st in &el.styles {
        if st.id == target_id && style_covers_line(st, line) {
            return true;
        }
    }
    for ch in &el.children {
        match ch {
            crate::ast::ChildNode::Element(cel) => {
                if element_id_covers_line(cel, target_id, line) {
                    return true;
                }
            }
            crate::ast::ChildNode::Slot { children, .. }
            | crate::ast::ChildNode::Insert { children, .. } => {
                for n in children {
                    if let crate::ast::ChildNode::Element(nel) = n {
                        if element_id_covers_line(nel, target_id, line) {
                            return true;
                        }
                    }
                }
            }
            crate::ast::ChildNode::Text { .. } => {}
        }
    }
    false
}
