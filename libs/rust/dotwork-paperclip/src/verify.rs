//! Universal single-source Paperclip (`.pc`) verification engine shared by:
//! - `dotwork-cli` (`dotwork verify` CLI + standalone `dotwork mcp` `paperclip_verify`)
//! - `dotwork-server` (live `paperclip_verify` MCP + visual capture / Studio staging)
//!
//! Pure and zero-I/O: callers supply the candidate source, workspace `.pc` files, discovered
//! custom engine `engines/*/schema.json` payloads, and resolved [`paperclip::LintConfig`].

use std::collections::{BTreeMap, BTreeSet, HashSet};

use paperclip::{
    apply_safe_fixes, check_multi_target_parity, diagnose_parse_error_hint, evaluate_component,
    host_call_sites_for_document, normalize_llm_pc_draft, parse_document, validate_graph_with_lint,
    DesignSystemReport, Diagnostic, DiagnosticAltitude, DiagnosticSeverity, EvalContext,
    HostCallSite, LintConfig, LintFinding, MemoryFileLoader, NormalizedSlip, PcGraph, TextEdit,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{dotwork_linter_registry, dotwork_schema_registry, lower_book, lower_skin};

fn is_zero(n: &usize) -> bool {
    *n == 0
}

const MAX_EXTERNAL_WARNINGS: usize = 5;

/// Keep all errors and all entry-file warnings while capping noisy warnings from imported
/// dependency files (e.g. a 3,798-line multi-axis `tokens.pc`) so verify responses never blow
/// up an agent's context window.
fn budget_diagnostics_for_agent(
    entry_path: &str,
    diagnostics: Vec<Diagnostic>,
    lint_findings: Vec<LintFinding>,
) -> (Vec<Diagnostic>, Vec<LintFinding>, usize) {
    let mut kept_diags = Vec::new();
    let mut ext_warn_seen = 0usize;
    let mut omitted = 0usize;
    for d in diagnostics {
        let is_external_warn =
            d.severity != DiagnosticSeverity::Error && d.file != entry_path;
        if is_external_warn {
            if ext_warn_seen < MAX_EXTERNAL_WARNINGS {
                ext_warn_seen += 1;
                kept_diags.push(d);
            } else {
                omitted += 1;
            }
        } else {
            kept_diags.push(d);
        }
    }

    let mut kept_findings = Vec::new();
    let mut ext_finding_seen = 0usize;
    for f in lint_findings {
        let is_external_warn = f.diagnostic.severity != DiagnosticSeverity::Error
            && f.diagnostic.file != entry_path;
        if is_external_warn {
            if ext_finding_seen < MAX_EXTERNAL_WARNINGS {
                ext_finding_seen += 1;
                kept_findings.push(f);
            }
        } else {
            kept_findings.push(f);
        }
    }

    kept_diags.sort_by_key(|d| match d.severity {
        DiagnosticSeverity::Error => 0u8,
        DiagnosticSeverity::Warning => 1u8,
        DiagnosticSeverity::Info => 2u8,
    });

    (kept_diags, kept_findings, omitted)
}

/// Sanitize a workspace-relative `.pc` path, rejecting traversal (`..`) and null bytes.
pub fn sanitize_rel_pc_path(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .trim_start_matches("./")
        .to_string();
    if trimmed.is_empty() {
        return Err("Paperclip path cannot be empty.".to_string());
    }
    if trimmed.contains('\0') {
        return Err(format!("Invalid .pc path \"{raw}\": contains null byte."));
    }
    if trimmed.split('/').any(|seg| seg == "..") {
        return Err(format!(
            "Invalid .pc path \"{raw}\": path traversal is not allowed."
        ));
    }
    Ok(trimmed)
}

/// Input to [`verify_pc_workspace`].
#[derive(Debug, Clone)]
pub struct VerifyRequest {
    /// Entry `.pc` path (relative to the virtual workspace root).
    pub path: String,
    /// Candidate `.pc` source text for `path`.
    pub source: String,
    /// Additional workspace `.pc` files (imports *and* downstream callers for cross-file checks).
    pub files: BTreeMap<String, String>,
    /// Optional custom engine schemas discovered under `engines/*/schema.json` (`rel_path -> raw JSON`).
    pub extra_schema_jsons: BTreeMap<String, String>,
    /// Project lint configuration (loaded from `dotwork.toml [paperclip.lint]`).
    pub lint_config: LintConfig,
    /// When `true`, runs deterministic LLM slip normalization + one bounded [`apply_safe_fixes`]
    /// pass on `path` and re-validates.
    pub auto_fix: bool,
    /// Optional component variant names to evaluate statically on the primary component.
    pub variants: Vec<String>,
}

/// Structured single-turn verification verdict returned to CLI, MCP, post-edit hooks, and agents.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResult {
    pub ok: bool,
    pub valid: bool,
    pub stage: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub error_count: usize,
    pub warning_count: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub omitted_warning_count: usize,
    pub auto_fixable_count: usize,
    pub applied_fix_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub normalized_slips: Vec<NormalizedSlip>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_source: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lint_findings: Vec<LintFinding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_card: Option<DesignSystemReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub host_usage: Vec<HostCallSite>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lower: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Value>,
}

/// Run the full universal Paperclip verification pipeline:
/// `schema discovery -> optional LLM slip normalization -> parse (with surgical hints) ->
/// merged workspace graph (entry + callers) -> schema + multi-target lint -> optional bounded
/// safe autoFix -> target lower -> host call-site snippets + Report Card`.
pub fn verify_pc_workspace(req: &VerifyRequest) -> VerifyResult {
    let clean_path = match sanitize_rel_pc_path(&req.path) {
        Ok(p) => p,
        Err(msg) => {
            return VerifyResult {
                ok: false,
                valid: false,
                stage: "parse".to_string(),
                path: req.path.clone(),
                target: None,
                error_count: 1,
                warning_count: 0,
                omitted_warning_count: 0,
                auto_fixable_count: 0,
                applied_fix_count: 0,
                normalized_slips: Vec::new(),
                fixed_source: None,
                diagnostics: vec![Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Syntax,
                    file: req.path.clone(),
                    line: 1,
                    col: 1,
                    code: "pc.invalid_path".to_string(),
                    message: msg,
                    hint: Some("Pass a workspace-relative `.pc` path without `..`.".to_string()),
                    fix: None,
                }],
                lint_findings: Vec::new(),
                report_card: None,
                host_usage: Vec::new(),
                lower: None,
                variants: Vec::new(),
            };
        }
    };

    // 1. Build TargetSchemaRegistry (built-ins + custom workspace `engines/*/schema.json`).
    let mut registry = dotwork_schema_registry();
    let mut schema_diagnostics: Vec<Diagnostic> = Vec::new();
    for (schema_path, raw_json) in &req.extra_schema_jsons {
        if let Err(err) = registry.register_json(raw_json) {
            schema_diagnostics.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                altitude: DiagnosticAltitude::Target,
                file: schema_path.clone(),
                line: 1,
                col: 1,
                code: "pc.invalid_engine_schema".to_string(),
                message: format!("Failed to parse custom engine schema `{schema_path}`: {err}"),
                hint: Some(
                    "Ensure `engines/<name>/schema.json` conforms to Paperclip `TargetSchema` (see `docs/ENGINE_SPEC.md`)."
                        .to_string(),
                ),
                fix: None,
            });
        }
    }
    let linters = dotwork_linter_registry();

    // 2. Optional deterministic LLM slip normalization before parse when `auto_fix` is enabled.
    let mut active_source = req.source.clone();
    let mut normalized_slips: Vec<NormalizedSlip> = Vec::new();
    let mut applied_fix_count = 0usize;
    if req.auto_fix {
        let norm = normalize_llm_pc_draft(&active_source);
        if !norm.slips.is_empty() && norm.text != active_source {
            applied_fix_count += norm.slips.len();
            normalized_slips = norm.slips;
            active_source = norm.text;
        }
    }

    let mut visited_sources: HashSet<String> = HashSet::new();
    visited_sources.insert(active_source.clone());
    let mut fix_passes = 0usize;
    const MAX_FIX_PASSES: usize = 3;

    // 3. Multi-pass fix convergence loop (max 3 passes, guarded by `visited_sources` to prevent
    //    oscillation) applying both safe `LintFix`es and structured `Diagnostic.fix` `TextEdit`s.
    let (parsed_doc, graph, report) = loop {
        let mut loader = MemoryFileLoader::default();
        let mut sibling_paths: Vec<String> = Vec::new();
        for (rel, content) in &req.files {
            if let Ok(clean) = sanitize_rel_pc_path(rel) {
                if clean != clean_path {
                    sibling_paths.push(clean.clone());
                }
                loader = loader.with_file(clean, content.clone());
            }
        }
        loader = loader.with_file(clean_path.clone(), active_source.clone());

        // 3a. Parse syntax with surgical LLM recovery hints.
        let parsed_doc = match parse_document(&active_source, &clean_path) {
            Ok(doc) => doc,
            Err(err) => {
                let hint = diagnose_parse_error_hint(&active_source, &err);
                let mut diags = schema_diagnostics;
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Syntax,
                    file: clean_path.clone(),
                    line: err.span.line,
                    col: err.span.col,
                    code: "pc.syntax_error".to_string(),
                    message: err.message,
                    hint: Some(hint),
                    fix: None,
                });
                return VerifyResult {
                    ok: false,
                    valid: false,
                    stage: "parse".to_string(),
                    path: clean_path,
                    target: None,
                    error_count: 1,
                    warning_count: diags
                        .iter()
                        .filter(|d| d.severity == DiagnosticSeverity::Warning)
                        .count(),
                    omitted_warning_count: 0,
                    auto_fixable_count: 0,
                    applied_fix_count,
                    normalized_slips,
                    fixed_source: if applied_fix_count > 0 {
                        Some(active_source)
                    } else {
                        None
                    },
                    diagnostics: diags,
                    lint_findings: Vec::new(),
                    report_card: None,
                    host_usage: Vec::new(),
                    lower: None,
                    variants: Vec::new(),
                };
            }
        };
        let target = parsed_doc.effective_target().to_string();

        // 3b. Load entry graph + merge workspace siblings that import `clean_path` so edits
        //     breaking downstream callers surface immediately.
        let mut graph = match PcGraph::load(&clean_path, &loader) {
            Ok(g) => g,
            Err(err) => {
                let mut diags = schema_diagnostics;
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Graph,
                    file: clean_path.clone(),
                    line: 1,
                    col: 1,
                    code: "pc.graph_error".to_string(),
                    message: err,
                    hint: Some(
                        "Check relative `import` paths and ensure imported `.pc` files exist in the workspace or `files` map."
                            .to_string(),
                    ),
                    fix: None,
                });
                return VerifyResult {
                    ok: false,
                    valid: false,
                    stage: "graph".to_string(),
                    path: clean_path,
                    target: Some(target),
                    error_count: 1,
                    warning_count: diags
                        .iter()
                        .filter(|d| d.severity == DiagnosticSeverity::Warning)
                        .count(),
                    omitted_warning_count: 0,
                    auto_fixable_count: 0,
                    applied_fix_count,
                    normalized_slips,
                    fixed_source: if applied_fix_count > 0 {
                        Some(active_source)
                    } else {
                        None
                    },
                    diagnostics: diags,
                    lint_findings: Vec::new(),
                    report_card: None,
                    host_usage: Vec::new(),
                    lower: None,
                    variants: Vec::new(),
                };
            }
        };

        for sib in &sibling_paths {
            if graph.documents.contains_key(sib) {
                continue;
            }
            if let Ok(sib_graph) = PcGraph::load(sib, &loader) {
                // Only merge siblings that depend on `clean_path` to keep verification scoped & fast.
                if sib_graph.documents.contains_key(&clean_path) {
                    for (k, v) in sib_graph.documents {
                        graph.documents.entry(k).or_insert(v);
                    }
                    for (k, v) in sib_graph.resolved_imports {
                        graph.resolved_imports.entry(k).or_insert(v);
                    }
                    for (k, v) in sib_graph.resolved_import_targets {
                        graph.resolved_import_targets.entry(k).or_insert(v);
                    }
                }
            }
        }

        // 3c. Full multi-altitude semantic, TargetSchema, and project-configured lint validation.
        let report = validate_graph_with_lint(&graph, &registry, &linters, &req.lint_config);

        // 3d. Multi-pass safe auto-fix (LintFix + Diagnostic.fix) guarded by `visited_sources` + `MAX_FIX_PASSES`.
        if req.auto_fix && fix_passes < MAX_FIX_PASSES {
            fix_passes += 1;
            let (after_lint, lint_count) =
                apply_safe_fixes(&clean_path, &active_source, &report.lint.findings);
            let (after_diag, diag_count) =
                apply_diagnostic_text_edits(&clean_path, &after_lint, &report.compiler_diagnostics);
            let total_applied = lint_count + diag_count;
            if total_applied > 0
                && after_diag != active_source
                && visited_sources.insert(after_diag.clone())
            {
                active_source = after_diag;
                applied_fix_count += total_applied;
                continue;
            }
        }

        break (parsed_doc, graph, report);
    };

    let target = parsed_doc.effective_target().to_string();
    let host_usage = host_call_sites_for_document(&parsed_doc, &clean_path);
    let mut diagnostics = schema_diagnostics;
    diagnostics.extend(report.all_diagnostics());

    // Escalate active overlapping/invalid `@frame` lint findings on the verified file to blocking
    // errors (matching `/channel` draft verification in `dotwork-server`), so AI agents using
    // `dotwork verify` / `dotwork_verify` cannot overlook colliding artboards buried under style
    // warnings while still honoring `pc-allow(no-overlapping-frames)` and `autoFix: true`.
    let mut lint_findings_all = report.lint.findings;
    for d in &mut diagnostics {
        if d.file == clean_path
            && d.severity == DiagnosticSeverity::Warning
            && matches!(
                d.code.as_str(),
                "pc.lint.no-overlapping-frames" | "pc.lint.invalid-frame-bounds"
            )
        {
            d.severity = DiagnosticSeverity::Error;
        }
    }
    for f in &mut lint_findings_all {
        if f.diagnostic.file == clean_path
            && f.diagnostic.severity == DiagnosticSeverity::Warning
            && matches!(
                f.rule_id.as_str(),
                "no-overlapping-frames" | "invalid-frame-bounds"
            )
        {
            f.diagnostic.severity = DiagnosticSeverity::Error;
        }
    }

    // 3e. Multi-target contract parity check when workspace graph spans multiple UI targets.
    let ui_targets: BTreeSet<&str> = graph
        .documents
        .values()
        .filter_map(|d| d.target.as_deref())
        .filter(|t| matches!(*t, "html" | "swiftui" | "compose"))
        .collect();
    if ui_targets.len() >= 2 {
        let parity = check_multi_target_parity(&graph, &[], &BTreeMap::new());
        diagnostics.extend(parity.diagnostics);
    }

    // 3f. Validate `script(src: ...)` declarations cleanly (catch empty/traversal or broken paths).
    for comp in &parsed_doc.components {
        for script in &comp.scripts {
            let src_val = script.args.iter().find_map(|(k, v)| {
                if k == "src" {
                    match v {
                        paperclip::Expr::Str(s) => Some(s.as_str()),
                        _ => None,
                    }
                } else {
                    None
                }
            });
            if let Some(src) = src_val {
                let trimmed = src.trim();
                if trimmed.is_empty() || trimmed.contains("..") {
                    diagnostics.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Graph,
                        file: clean_path.clone(),
                        line: script.span.line,
                        col: script.span.col,
                        code: "pc.missing_script".to_string(),
                        message: format!(
                            "Component `{}` has invalid `script(src: \"{}\")` path.",
                            comp.name, src
                        ),
                        hint: Some("Provide a valid relative script path inside the workspace (e.g. `./button.controller.tsx`).".to_string()),
                        fix: None,
                    });
                }
            }
        }
    }

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Warning)
        .count();
    let (mut diagnostics, lint_findings, omitted_warning_count) =
        budget_diagnostics_for_agent(&clean_path, diagnostics, lint_findings_all);
    let auto_fixable_count = report.lint.summary.safe_fixable_count
        + diagnostics
            .iter()
            .filter(|d| d.file == clean_path && d.fix.is_some())
            .count();
    let fixed_source = if applied_fix_count > 0 {
        Some(active_source)
    } else {
        None
    };

    if error_count > 0 {
        return VerifyResult {
            ok: false,
            valid: false,
            stage: "validate".to_string(),
            path: clean_path,
            target: Some(target),
            error_count,
            warning_count,
            omitted_warning_count,
            auto_fixable_count,
            applied_fix_count,
            normalized_slips,
            fixed_source,
            diagnostics,
            lint_findings,
            report_card: Some(report.lint.summary),
            host_usage,
            lower: None,
            variants: Vec::new(),
        };
    }

    // 4. Real target lowering verification (built-in targets + validated custom engines).
    let lower_res: Result<Value, (String, &'static str)> = match target.as_str() {
        "html" => paperclip_html::lower_html_css(&graph)
            .map(|out| {
                json!({
                    "target": "html",
                    "componentCount": out.components.len(),
                    "frameCount": out.frames.len(),
                    "cssRuleCount": out.rules.len(),
                })
            })
            .map_err(|e| {
                (
                    e,
                    "Fix the HTML/CSS lowering error and re-run `paperclip_verify`.",
                )
            }),
        "dotwork/skin" => lower_skin(&graph, None)
            .map(|skin| {
                json!({
                    "target": "dotwork/skin",
                    "skinId": skin.id,
                })
            })
            .map_err(|e| {
                (
                    e,
                    "Inspect `dotwork://paperclip/spec` for `target dotwork/skin` schema.",
                )
            }),
        "dotwork/brushwork" => lower_book(&graph, None)
            .map(|book| {
                json!({
                    "target": "dotwork/brushwork",
                    "sceneCount": book.scenes.len(),
                })
            })
            .map_err(|e| {
                (
                    e,
                    "Inspect `dotwork://paperclip/spec` for `target dotwork/brushwork` schema.",
                )
            }),
        "swiftui" => paperclip_native::compile_swiftui_with_options(
            &graph,
            &paperclip_native::SwiftUiOptions {
                platform_bindings: paperclip_native::collect_platform_bindings(&registry, "swiftui"),
                ..Default::default()
            },
        )
            .map(|out| {
                json!({
                    "target": "swiftui",
                    "emittedTypes": out.emitted_types,
                    "emittedComponents": out.emitted_components,
                    "swiftBytes": out.swift.len(),
                })
            })
            .map_err(|e| {
                (
                    e,
                    "Inspect `dotwork://paperclip/spec` for `target swiftui` schema.",
                )
            }),
        "compose" => paperclip_native::compile_compose_with_options(
            &graph,
            &paperclip_native::ComposeOptions {
                platform_bindings: paperclip_native::collect_platform_bindings(&registry, "compose"),
                ..Default::default()
            },
        )
            .map(|out| {
                json!({
                    "target": "compose",
                    "emittedTypes": out.emitted_types,
                    "emittedComponents": out.emitted_components,
                    "kotlinBytes": out.kotlin.len(),
                })
            })
            .map_err(|e| {
                (
                    e,
                    "Inspect `dotwork://paperclip/spec` for `target compose` schema.",
                )
            }),
        other => Ok(json!({
            "target": other,
            "registeredSchema": registry.get(other).is_some(),
            "tokenCount": parsed_doc.tokens.len(),
            "componentCount": parsed_doc.components.len(),
            "frameCount": parsed_doc.frames.len(),
        })),
    };

    let lower_summary = match lower_res {
        Ok(v) => v,
        Err((err, hint)) => {
            diagnostics.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Target,
                file: clean_path.clone(),
                line: 1,
                col: 1,
                code: "pc.lower_error".to_string(),
                message: err,
                hint: Some(hint.to_string()),
                fix: None,
            });
            return VerifyResult {
                ok: false,
                valid: false,
                stage: "lower".to_string(),
                path: clean_path,
                target: Some(target),
                error_count: 1,
                warning_count,
                omitted_warning_count,
                auto_fixable_count,
                applied_fix_count,
                normalized_slips,
                fixed_source,
                diagnostics,
                lint_findings,
                report_card: Some(report.lint.summary),
                host_usage,
                lower: None,
                variants: Vec::new(),
            };
        }
    };

    // 5. Optional static variant evaluations on the primary component.
    let mut variant_evals = Vec::new();
    if !req.variants.is_empty() {
        if let Some(primary) = parsed_doc
            .components
            .iter()
            .find(|c| c.is_public)
            .or_else(|| parsed_doc.components.first())
        {
            for v in &req.variants {
                let eval_ctx = EvalContext {
                    active_variants: [v.clone()].into_iter().collect(),
                    ..Default::default()
                };
                if let Ok(ev) =
                    evaluate_component(&graph, Some(&clean_path), &primary.name, &eval_ctx)
                {
                    variant_evals.push(json!({
                        "component": primary.name,
                        "variant": v,
                        "styleCount": ev.styles.len(),
                        "childCount": ev.children.len(),
                    }));
                }
            }
        }
    }

    VerifyResult {
        ok: true,
        valid: true,
        stage: "verified".to_string(),
        path: clean_path,
        target: Some(target),
        error_count: 0,
        warning_count,
        omitted_warning_count,
        auto_fixable_count,
        applied_fix_count,
        normalized_slips,
        fixed_source,
        diagnostics,
        lint_findings,
        report_card: Some(report.lint.summary),
        host_usage,
        lower: Some(lower_summary),
        variants: variant_evals,
    }
}

/// Apply non-overlapping structured [`TextEdit`] patches attached to `Diagnostic.fix` for `entry_path`.
fn apply_diagnostic_text_edits(
    entry_path: &str,
    source: &str,
    diagnostics: &[Diagnostic],
) -> (String, usize) {
    let mut resolved: Vec<(usize, usize, String)> = Vec::new();
    for d in diagnostics {
        if d.file != entry_path {
            continue;
        }
        let Some(ref edit) = d.fix else { continue };
        if let Some((s, e)) = resolve_text_edit_range(source, d.line, edit) {
            if s < e && e <= source.len() && source.is_char_boundary(s) && source.is_char_boundary(e) {
                resolved.push((s, e, edit.replacement.clone()));
            }
        }
    }
    if resolved.is_empty() {
        return (source.to_string(), 0);
    }
    // Sort descending by start_byte and skip overlapping spans cleanly.
    resolved.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = source.to_string();
    let mut last_start = usize::MAX;
    let mut count = 0usize;
    for (s, e, rep) in resolved {
        if e > last_start {
            continue;
        }
        out.replace_range(s..e, &rep);
        last_start = s;
        count += 1;
    }
    (out, count)
}

fn resolve_text_edit_range(source: &str, line: usize, edit: &TextEdit) -> Option<(usize, usize)> {
    let len = source.len();
    if let Some(ref needle) = edit.target_text {
        if needle.is_empty() {
            return None;
        }
        if edit.start_byte < edit.end_byte
            && edit.end_byte <= len
            && source.is_char_boundary(edit.start_byte)
            && source.is_char_boundary(edit.end_byte)
        {
            let slice = &source[edit.start_byte..edit.end_byte];
            if let Some(rel) = slice.find(needle.as_str()) {
                return Some((edit.start_byte + rel, edit.start_byte + rel + needle.len()));
            }
        }
        if line > 0 {
            let mut cur_byte = 0usize;
            for (idx, line_text) in source.split_inclusive('\n').enumerate() {
                if idx + 1 == line {
                    if let Some(rel) = line_text.find(needle.as_str()) {
                        return Some((cur_byte + rel, cur_byte + rel + needle.len()));
                    }
                    break;
                }
                cur_byte += line_text.len();
            }
        }
        return None;
    }
    if edit.start_byte < edit.end_byte && edit.end_byte <= len {
        Some((edit.start_byte, edit.end_byte))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paperclip::LintPreset;

    const TOKENS_PC: &str = "\
public token surface = #141820
public token ink = #f4f6fb
public token accent = #52ffd8
public token space04 = 16px
public token radiusMd = 10px

public variant light
token variant light {
  surface: #ffffff
  ink: #111318
  accent: #0f766e
}
";

    #[test]
    fn verify_normalizes_llm_slips_auto_fixes_and_returns_host_usage() {
        let mut files = BTreeMap::new();
        files.insert("tokens.pc".to_string(), TOKENS_PC.to_string());

        let sloppy_btn = "\
target html
import \"./tokens.pc\" as t

export component SaveButton {
  prop label: string = \"Save\"
  variant hovered trigger { :hover }
  variant focused trigger { :focus-visible }

  render button root {
    style {
      background: t.surface
      color: t.ink
      padding: t.space04
      border-radius: t.radiusMd
      minHeight: 44px
      minWidth: 44px
    }
    style variant hovered { borderColor: t.accent }
    style variant focused { outlineColor: t.accent }
    text label
  }
}
";
        let res = verify_pc_workspace(&VerifyRequest {
            path: "btn.pc".to_string(),
            source: sloppy_btn.to_string(),
            files,
            extra_schema_jsons: BTreeMap::new(),
            lint_config: LintConfig::default(),
            auto_fix: true,
            variants: vec!["hovered".to_string()],
        });

        assert!(res.valid, "expected valid after normalize+autoFix: {:?}", res.diagnostics);
        assert!(res.applied_fix_count >= 3, "expected slips + lint fixes: {}", res.applied_fix_count);
        assert!(!res.normalized_slips.is_empty());
        let fixed = res.fixed_source.as_deref().expect("fixed_source expected");
        assert!(fixed.contains("public component SaveButton"));
        assert!(fixed.contains("type: \"button\""));
        assert_eq!(res.host_usage.len(), 1);
        assert!(res.host_usage[0].usage.contains("<SaveButton label=\"Save\""));
        assert!(res.report_card.is_some());
    }

    #[test]
    fn verify_catches_downstream_caller_breakage_in_workspace() {
        let mut files = BTreeMap::new();
        files.insert("tokens.pc".to_string(), TOKENS_PC.to_string());
        files.insert(
            "dashboard.pc".to_string(),
            "\
target html
import \"./card.pc\" as c
public component Dashboard {
  render div root {
    c.ActionCard(title: \"Ok\") {
      override deletedHeading { style { color: t.ink } }
    }
  }
}
"
            .to_string(),
        );

        let card = "\
target html
import \"./tokens.pc\" as t
public component ActionCard {
  prop title: string = \"Hi\"
  render article root {
    style { background: t.surface; color: t.ink; padding: t.space04 }
    h2 heading { text title }
  }
}
";
        let res = verify_pc_workspace(&VerifyRequest {
            path: "card.pc".to_string(),
            source: card.to_string(),
            files,
            extra_schema_jsons: BTreeMap::new(),
            lint_config: LintConfig::default(),
            auto_fix: false,
            variants: Vec::new(),
        });

        assert!(!res.valid, "expected downstream caller error in dashboard.pc");
        assert!(res.diagnostics.iter().any(|d| d.file == "dashboard.pc"));
    }

    #[test]
    fn verify_runs_swiftui_native_linter_and_custom_engine_schemas() {
        let bad_ios = "\
target swiftui
public component SmallBtn {
  render Button root {
    style { width: 28px; height: 28px }
    Image(systemName: \"plus\")
  }
}
";
        let mut cfg = LintConfig::default();
        cfg.preset = LintPreset::Strict;
        let res = verify_pc_workspace(&VerifyRequest {
            path: "ios.pc".to_string(),
            source: bad_ios.to_string(),
            files: BTreeMap::new(),
            extra_schema_jsons: BTreeMap::new(),
            lint_config: cfg,
            auto_fix: false,
            variants: Vec::new(),
        });
        assert!(!res.valid);
        assert!(res.lint_findings.iter().any(|f| f.rule_id == "native-target-size"));
        assert!(res.lint_findings.iter().any(|f| f.rule_id == "native-a11y-label"));
        // Preserves host_usage even when validation fails on a clean AST.
        assert!(!res.host_usage.is_empty());
        // SwiftUiLinter emits deterministic LintFix for `native-target-size`.
        assert!(res
            .lint_findings
            .iter()
            .any(|f| f.rule_id == "native-target-size" && f.fix.is_some()));
    }

    #[test]
    fn verify_multi_pass_applies_diagnostic_fix_for_misspelled_token() {
        let mut files = BTreeMap::new();
        files.insert(
            "tokens.pc".to_string(),
            "target any\npublic token accent = #6366f1\npublic token surface = #0f172a\n".to_string(),
        );
        let typo_src = "\
target html
import \"./tokens.pc\" as t
public component Pill {
  render div root {
    style { background: t.surfce; color: t.accnt; padding: 12px }
    text \"Hi\"
  }
}
";
        let res = verify_pc_workspace(&VerifyRequest {
            path: "pill.pc".to_string(),
            source: typo_src.to_string(),
            files,
            extra_schema_jsons: BTreeMap::new(),
            lint_config: LintConfig::default(),
            auto_fix: true,
            variants: Vec::new(),
        });
        assert!(res.valid, "multi-pass Diagnostic.fix should heal both token typos: {res:#?}");
        let fixed = res.fixed_source.expect("fixed_source");
        assert!(fixed.contains("t.surface"));
        assert!(fixed.contains("t.accent"));
    }

    #[test]
    fn verify_blocks_overlapping_frames_in_recommended_preset_and_auto_fixes_in_one_pass() {
        let overlapping_src = "\
target html

/** @frame(x: 0, y: 0, width: 840, height: 640) */
public component WinA {
  render div root {
    style { padding: 14px; borderRadius: 12px }
    text \"Window A\"
  }
}

/** @frame(x: 120, y: 40, width: 840, height: 640) */
public component WinB {
  render div root {
    style { padding: 14px; borderRadius: 12px }
    text \"Window B\"
  }
}
";
        let failed = verify_pc_workspace(&VerifyRequest {
            path: "boards.pc".to_string(),
            source: overlapping_src.to_string(),
            files: BTreeMap::new(),
            extra_schema_jsons: BTreeMap::new(),
            lint_config: LintConfig::default(),
            auto_fix: false,
            variants: Vec::new(),
        });
        assert!(!failed.valid, "overlapping @frames must fail verify even in Recommended preset");
        assert_eq!(failed.error_count, 1, "expected 1 blocking overlap error: {failed:#?}");
        assert_eq!(
            failed.diagnostics[0].code,
            "pc.lint.no-overlapping-frames",
            "overlap error must sort ahead of style warnings: {:?}",
            failed.diagnostics
        );
        assert_eq!(failed.diagnostics[0].severity, DiagnosticSeverity::Error);

        let healed = verify_pc_workspace(&VerifyRequest {
            path: "boards.pc".to_string(),
            source: overlapping_src.to_string(),
            files: BTreeMap::new(),
            extra_schema_jsons: BTreeMap::new(),
            lint_config: LintConfig::default(),
            auto_fix: true,
            variants: Vec::new(),
        });
        assert!(healed.valid, "autoFix must separate overlapping frames cleanly: {healed:#?}");
        assert_eq!(healed.error_count, 0);
        assert!(healed.applied_fix_count >= 1);
    }
}
