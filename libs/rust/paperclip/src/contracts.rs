//! Pure, target-agnostic Multi-Target Contract Drift Gate (`check_multi_target_parity`).
//!
//! Built directly on Paperclip's single canonical primitives — [`PcGraph::check_contract_coverage`],
//! [`is_cross_paradigm_fallback`], and [`Diagnostic`] (with real AST `line`/`col` spans for CLI,
//! MCP, Studio, and LSP):
//!
//! 1. **Fallback chain hygiene:** rejects circular target fallbacks and cross-paradigm fallback
//!    chains (`swiftui` ↔ `html`, `compose` ↔ `html`, `swiftui` ↔ `compose`).
//! 2. **Import-resolved cross-target contract coverage & sibling parity:** uses
//!    [`PcGraph::check_contract_coverage`] for exact `(contract_file, contract_name)` coverage and
//!    flags cross-target sibling `variant` state-matrix and prop-type drift. (Single-component
//!    conformance against its `implements` contract is owned by [`crate::validate_graph`] so
//!    errors are never double-reported.)
//! 3. **Portable expression completeness (all scopes including namespaces & token variants):**
//!    audits `icon(...)` (`sf:`, `material:`, web keys), `select(...)`, and `prefer(...)`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::{
    ChildNode, ComponentDecl, Document, ElementNode, Expr, NamespaceDecl, OverrideNode, Span,
    StyleBlock, TokenVariantBlock, VariantKind,
};
use crate::config::TargetEmitConfig;
use crate::schema::{Diagnostic, DiagnosticAltitude, DiagnosticSeverity};
use crate::semantic::{
    is_cross_paradigm_fallback, ContractCoverageEntry, ContractTargetStatus, PcGraph,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetParityReport {
    pub ok: bool,
    pub configured_targets: Vec<String>,
    pub contracts: Vec<ContractCoverageEntry>,
    pub diagnostics: Vec<Diagnostic>,
    pub error_count: usize,
    pub warning_count: usize,
}

/// Normalize a `[[paperclip.targets]]` config entry or CLI target name into a canonical
/// Paperclip target identifier (`"html"`, `"swiftui"`, `"compose"`, or preserved sub-target
/// such as `"mobile-web"`).
pub fn normalize_target_id(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "web" | "react" | "react.tsx" | "html" | "dom" => "html".to_string(),
        "ios" | "macos" | "apple" | "swift" | "swiftui" => "swiftui".to_string(),
        "android" | "kotlin" | "compose" | "jetpack-compose" => "compose".to_string(),
        other => other.to_string(),
    }
}

/// Extract canonical configured target identifiers + declared fallback chains from
/// `[[paperclip.targets]]` (or explicit CLI target names).
pub fn resolve_configured_targets(
    target_configs: &[TargetEmitConfig],
    explicit_targets: &[String],
) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let mut ordered = Vec::new();
    let mut seen = BTreeSet::new();
    let mut fallbacks: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for raw in explicit_targets {
        let norm = normalize_target_id(raw);
        if !norm.is_empty() && seen.insert(norm.clone()) {
            ordered.push(norm);
        }
    }

    for tc in target_configs {
        let inferred = tc
            .name
            .as_deref()
            .map(normalize_target_id)
            .or_else(|| {
                tc.emit.iter().find_map(|e| {
                    let low = e.to_ascii_lowercase();
                    if low.contains("swift") {
                        Some("swiftui".to_string())
                    } else if low.contains("compose") || low.contains("kotlin") {
                        Some("compose".to_string())
                    } else if low.contains("react") || low.contains("html") || low.contains("css") {
                        Some("html".to_string())
                    } else {
                        None
                    }
                })
            });
        let Some(tid) = inferred else { continue };
        if tid == "tokens" || tid == "preview" {
            continue;
        }
        if explicit_targets.is_empty() && seen.insert(tid.clone()) {
            ordered.push(tid.clone());
        }
        if !tc.fallback.is_empty() {
            let chain: Vec<String> = tc.fallback.iter().map(|f| normalize_target_id(f)).collect();
            fallbacks.insert(tid, chain);
        }
    }

    (ordered, fallbacks)
}

fn graph_diag(
    severity: DiagnosticSeverity,
    file: impl Into<String>,
    span: Span,
    code: &'static str,
    message: String,
    hint: Option<String>,
) -> Diagnostic {
    Diagnostic {
        severity,
        altitude: DiagnosticAltitude::Graph,
        file: file.into(),
        line: span.line.max(1),
        col: span.col.max(1),
        code: code.to_string(),
        message,
        hint,
        fix: None,
    }
}

/// Check cross-target contract coverage, sibling variant/prop parity, semantic `icon(...)` keys,
/// `select(...)`/`prefer(...)` fallback chains, and `[[paperclip.targets]]` fallback hygiene
/// directly over a single-pass workspace [`PcGraph`].
pub fn check_multi_target_parity(
    graph: &PcGraph,
    configured_targets: &[String],
    target_fallbacks: &BTreeMap<String, Vec<String>>,
) -> TargetParityReport {
    let mut diagnostics = Vec::new();

    // Canonicalize configured targets while preserving order; infer from graph if omitted.
    let mut targets = Vec::new();
    let mut seen_t = BTreeSet::new();
    for raw in configured_targets {
        let norm = normalize_target_id(raw);
        if !norm.is_empty() && seen_t.insert(norm.clone()) {
            targets.push(norm);
        }
    }
    if targets.is_empty() {
        for doc in graph.documents.values() {
            if let Some(ref t) = doc.target {
                let norm = normalize_target_id(t);
                if matches!(norm.as_str(), "html" | "swiftui" | "compose")
                    && seen_t.insert(norm.clone())
                {
                    targets.push(norm);
                }
            }
        }
    }

    // Canonicalize fallback keys/values once.
    let mut norm_fallbacks: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (tgt, chain) in target_fallbacks {
        let key = normalize_target_id(tgt);
        let vals: Vec<String> = chain.iter().map(|f| normalize_target_id(f)).collect();
        norm_fallbacks.insert(key, vals);
    }

    // 1. Validate fallback chains (no cycles, no cross-paradigm fallbacks: html <-> native OR swiftui <-> compose).
    let mut reported_forbidden: BTreeSet<(String, String)> = BTreeSet::new();
    for (tgt, chain) in &norm_fallbacks {
        let mut visited = BTreeSet::new();
        visited.insert(tgt.clone());
        let mut stack = chain.clone();
        while let Some(next) = stack.pop() {
            if is_cross_paradigm_fallback(tgt, &next) {
                if reported_forbidden.insert((tgt.clone(), next.clone())) {
                    diagnostics.push(graph_diag(
                        DiagnosticSeverity::Error,
                        "dotwork.toml",
                        Span::default(),
                        "pc.target.invalid_fallback_chain",
                        format!(
                            "Target `{tgt}` cannot declare cross-paradigm fallback `{next}` (zero silent cross-paradigm translation)."
                        ),
                        Some(format!(
                            "Remove `{next}` from `[[paperclip.targets]]` fallback for `{tgt}` and implement the contract natively."
                        )),
                    ));
                }
                continue;
            }
            if !visited.insert(next.clone()) {
                diagnostics.push(graph_diag(
                    DiagnosticSeverity::Error,
                    "dotwork.toml",
                    Span::default(),
                    "pc.target.circular_fallback",
                    format!(
                        "Circular fallback chain detected for target `{tgt}` involving `{next}`."
                    ),
                    Some("Break the cycle in `[[paperclip.targets]]` `fallback`.".into()),
                ));
                continue;
            }
            if let Some(sub) = norm_fallbacks.get(&next) {
                for s in sub {
                    stack.push(s.clone());
                }
            }
        }
    }

    // 2. Delegate exact import-resolved contract coverage to `PcGraph::check_contract_coverage`.
    let mut coverage_query: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for tgt in &targets {
        coverage_query.insert(
            tgt.clone(),
            norm_fallbacks.get(tgt).cloned().unwrap_or_default(),
        );
    }
    let contracts = graph.check_contract_coverage(&coverage_query);

    for entry in &contracts {
        let contract_span = graph
            .documents
            .get(&entry.contract_file)
            .and_then(|d| d.types.iter().find(|td| td.name == entry.contract_name))
            .map(|td| td.span)
            .unwrap_or_default();

        let mut direct_impls: Vec<(&str, &str, &ComponentDecl)> = Vec::new();
        for tgt in &targets {
            match entry.targets.get(tgt) {
                Some(ContractTargetStatus::Implemented { file, component }) => {
                    if let Some(comp) = graph
                        .documents
                        .get(file)
                        .and_then(|d| d.components.iter().find(|c| c.name == *component))
                    {
                        direct_impls.push((tgt.as_str(), file.as_str(), comp));
                    }
                }
                Some(ContractTargetStatus::InheritedFallback { .. }) => {}
                Some(ContractTargetStatus::ForbiddenFallback { attempted_fallback }) => {
                    if reported_forbidden.insert((tgt.clone(), attempted_fallback.clone())) {
                        diagnostics.push(graph_diag(
                            DiagnosticSeverity::Error,
                            &entry.contract_file,
                            contract_span,
                            "pc.target.invalid_fallback_chain",
                            format!(
                                "Target `{tgt}` cannot fall back across paradigms to `{attempted_fallback}` for contract `{}`.",
                                entry.contract_name
                            ),
                            Some(format!(
                                "Implement `{}` natively for target `{tgt}`.",
                                entry.contract_name
                            )),
                        ));
                    }
                }
                Some(ContractTargetStatus::Missing) | None => {
                    diagnostics.push(graph_diag(
                        DiagnosticSeverity::Error,
                        &entry.contract_file,
                        contract_span,
                        "pc.target.missing_implementation",
                        format!(
                            "Contract `{}` has no component implementation for configured target `{tgt}`.",
                            entry.contract_name
                        ),
                        Some(format!(
                            "Add a `target {tgt}` component with `implements <ns>.{}`.",
                            entry.contract_name
                        )),
                    ));
                }
            }
        }

        // 2a. Cross-target sibling parity (variant state matrix + shared prop types).
        //     Single-component vs contract checking is handled once by `validate_graph`.
        if let Some((ref_tgt, _, ref_comp)) = direct_impls.first() {
            let ref_variants = canonical_variant_signature(ref_comp);
            let ref_props = canonical_prop_types(ref_comp);
            for (other_tgt, other_file, other_comp) in direct_impls.iter().skip(1) {
                audit_sibling_variants(
                    &entry.contract_name,
                    ref_tgt,
                    ref_comp,
                    &ref_variants,
                    other_tgt,
                    other_file,
                    other_comp,
                    &mut diagnostics,
                );
                audit_sibling_prop_types(
                    &entry.contract_name,
                    ref_tgt,
                    ref_comp,
                    &ref_props,
                    other_tgt,
                    other_file,
                    other_comp,
                    &mut diagnostics,
                );
            }
        }
    }

    // 3. Walk ALL expressions (tokens, token_variants, namespaces, styles, components, frames)
    //    for semantic `icon(...)`, `select(...)`, and `prefer(...)` completeness.
    let target_set: BTreeSet<&str> = targets.iter().map(String::as_str).collect();
    for (file, doc) in &graph.documents {
        let doc_target = normalize_target_id(doc.effective_target());
        let required_for_file: Vec<String> = if doc.target.is_none() || doc_target == "any" {
            targets.clone()
        } else if target_set.contains(doc_target.as_str()) {
            vec![doc_target]
        } else {
            Vec::new()
        };
        if required_for_file.is_empty() {
            continue;
        }
        walk_document_exprs(doc, &mut |symbol, span, expr| {
            audit_portable_expr(file, symbol, span, expr, &required_for_file, &mut diagnostics);
        });
    }

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Warning)
        .count();

    TargetParityReport {
        ok: error_count == 0,
        configured_targets: targets,
        contracts,
        diagnostics,
        error_count,
        warning_count,
    }
}

fn canonical_prop_types(comp: &ComponentDecl) -> BTreeMap<String, (String, Span)> {
    comp.all_props()
        .into_iter()
        .filter_map(|(_, p)| {
            let ty = p.effective_type_expr()?;
            Some((p.name.clone(), (ty.format_inline(), p.span)))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn audit_sibling_prop_types(
    contract_name: &str,
    ref_tgt: &str,
    ref_comp: &ComponentDecl,
    ref_props: &BTreeMap<String, (String, Span)>,
    other_tgt: &str,
    other_file: &str,
    other_comp: &ComponentDecl,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let other_props = canonical_prop_types(other_comp);
    for (pname, (other_ty, other_span)) in &other_props {
        if let Some((ref_ty, _)) = ref_props.get(pname) {
            if other_ty != ref_ty {
                diagnostics.push(graph_diag(
                    DiagnosticSeverity::Error,
                    other_file,
                    *other_span,
                    "pc.target.prop_drift",
                    format!(
                        "Prop `{pname}` on `{}` (target `{other_tgt}`: `{other_ty}`) disagrees with `{}` (target `{ref_tgt}`: `{ref_ty}`) for contract `{contract_name}`.",
                        other_comp.name, ref_comp.name
                    ),
                    Some(format!(
                        "Use the same type for `prop {pname}` across `{ref_tgt}` and `{other_tgt}`."
                    )),
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn audit_sibling_variants(
    contract_name: &str,
    ref_tgt: &str,
    ref_comp: &ComponentDecl,
    ref_variants: &BTreeMap<String, (Vec<String>, Span)>,
    other_tgt: &str,
    other_file: &str,
    other_comp: &ComponentDecl,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let other_variants = canonical_variant_signature(other_comp);
    for (vkey, (ref_states, _)) in ref_variants {
        match other_variants.get(vkey) {
            None => diagnostics.push(graph_diag(
                DiagnosticSeverity::Error,
                other_file,
                other_comp.span,
                "pc.target.variant_drift",
                format!(
                    "`{}` (target `{other_tgt}`) is missing variant `{vkey}` declared by `{}` (target `{ref_tgt}`) for contract `{contract_name}`.",
                    other_comp.name, ref_comp.name
                ),
                Some(format!(
                    "Add `variant {vkey}` to `{}` so all targets share the same state matrix.",
                    other_comp.name
                )),
            )),
            Some((other_states, other_span)) if other_states != ref_states => {
                diagnostics.push(graph_diag(
                    DiagnosticSeverity::Error,
                    other_file,
                    *other_span,
                    "pc.target.variant_drift",
                    format!(
                        "Variant `{vkey}` drifted on `{}` (target `{other_tgt}`: {:?}) vs `{}` (target `{ref_tgt}`: {:?}).",
                        other_comp.name, other_states, ref_comp.name, ref_states
                    ),
                    Some(format!(
                        "Align `variant {vkey}` arms across `{ref_tgt}` and `{other_tgt}`."
                    )),
                ));
            }
            _ => {}
        }
    }
    for (vkey, (_, other_span)) in &other_variants {
        if !ref_variants.contains_key(vkey) {
            diagnostics.push(graph_diag(
                DiagnosticSeverity::Error,
                other_file,
                *other_span,
                "pc.target.variant_drift",
                format!(
                    "`{}` (target `{other_tgt}`) declares extra variant `{vkey}` not present on `{}` (target `{ref_tgt}`) for contract `{contract_name}`.",
                    other_comp.name, ref_comp.name
                ),
                Some(format!(
                    "Add `variant {vkey}` to `{}` (target `{ref_tgt}`) or remove the platform-only variant.",
                    ref_comp.name
                )),
            ));
        }
    }
}

fn canonical_variant_signature(comp: &ComponentDecl) -> BTreeMap<String, (Vec<String>, Span)> {
    let mut out = BTreeMap::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, triggers } => {
                if !triggers.is_empty() {
                    continue;
                }
                out.insert(name.clone(), (vec!["bool".to_string()], v.span));
            }
            VariantKind::Exclusive { group, states, .. } => {
                let mut sorted = states.clone();
                sorted.sort();
                out.insert(group.clone(), (sorted, v.span));
            }
        }
    }
    out
}

fn audit_portable_expr(
    file: &str,
    symbol: &str,
    span: Span,
    expr: &Expr,
    required_targets: &[String],
    diagnostics: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::FunctionCall { name, args } => {
            if name.eq_ignore_ascii_case("icon") {
                let has_arg = |keys: &[&str]| {
                    args.iter().any(|a| {
                        a.name
                            .as_deref()
                            .is_some_and(|n| keys.iter().any(|k| n.eq_ignore_ascii_case(k)))
                            && a.value
                                .as_str_like()
                                .is_some_and(|s| !s.trim().is_empty())
                    })
                };
                for tgt in required_targets {
                    match tgt.as_str() {
                        "swiftui" if !has_arg(&["sf", "ios", "symbol"]) => {
                            diagnostics.push(graph_diag(
                                DiagnosticSeverity::Error,
                                file,
                                span,
                                "pc.target.missing_sf_icon",
                                format!(
                                    "`icon(...)` in `{symbol}` is missing an Apple SF Symbol key (`sf: \"...\"`) required by target `swiftui`."
                                ),
                                Some("Add `sf: \"<sf.symbol.name>\"` to `icon(...)`.".into()),
                            ));
                        }
                        "compose" if !has_arg(&["material", "android"]) => {
                            diagnostics.push(graph_diag(
                                DiagnosticSeverity::Error,
                                file,
                                span,
                                "pc.target.missing_material_icon",
                                format!(
                                    "`icon(...)` in `{symbol}` is missing a Material Symbols key (`material: \"...\"`) required by target `compose`."
                                ),
                                Some(
                                    "Add `material: \"<material_symbol_name>\"` to `icon(...)`."
                                        .into(),
                                ),
                            ));
                        }
                        "html" if !has_arg(&["web", "svg", "lucide", "sf", "material"]) => {
                            diagnostics.push(graph_diag(
                                DiagnosticSeverity::Warning,
                                file,
                                span,
                                "pc.target.missing_web_icon",
                                format!("`icon(...)` in `{symbol}` has no web/fallback icon key."),
                                Some("Add `lucide:` or `svg:` to `icon(...)`.".into()),
                            ));
                        }
                        _ => {}
                    }
                }
            } else if name.eq_ignore_ascii_case("select") {
                let keys: BTreeSet<String> = args
                    .iter()
                    .filter_map(|a| a.name.as_deref().map(|n| n.to_ascii_lowercase()))
                    .collect();
                let has_default = keys.contains("default") || keys.contains("fallback");
                if !has_default {
                    for tgt in required_targets {
                        let covered = match tgt.as_str() {
                            "html" => ["html", "web", "react"].iter().any(|k| keys.contains(*k)),
                            "swiftui" => ["swiftui", "ios", "macos", "apple", "native"]
                                .iter()
                                .any(|k| keys.contains(*k)),
                            "compose" => ["compose", "android", "kotlin", "native"]
                                .iter()
                                .any(|k| keys.contains(*k)),
                            other => keys.contains(other),
                        };
                        if !covered {
                            diagnostics.push(graph_diag(
                                DiagnosticSeverity::Error,
                                file,
                                span,
                                "pc.target.missing_select_branch",
                                format!(
                                    "`select(...)` in `{symbol}` has no branch for target `{tgt}` and no `default:` fallback."
                                ),
                                Some(format!(
                                    "Add `{tgt}: ...` or `default: ...` to `select(...)`."
                                )),
                            ));
                        }
                    }
                }
            } else if name.eq_ignore_ascii_case("prefer") {
                let has_fallback = args
                    .iter()
                    .any(|a| a.name.as_deref() == Some("fallback"));
                if !has_fallback && args.len() < 2 {
                    diagnostics.push(graph_diag(
                        DiagnosticSeverity::Warning,
                        file,
                        span,
                        "pc.target.missing_prefer_fallback",
                        format!(
                            "`prefer(...)` in `{symbol}` has no `fallback:` argument for platforms without the preferred capability."
                        ),
                        Some("Use `prefer(<value>, fallback: <safe_value>)`.".into()),
                    ));
                }
            }

            for arg in args {
                audit_portable_expr(file, symbol, span, &arg.value, required_targets, diagnostics);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                audit_portable_expr(file, symbol, span, item, required_targets, diagnostics);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                audit_portable_expr(file, symbol, span, v, required_targets, diagnostics);
            }
        }
        Expr::Range { min, max } => {
            audit_portable_expr(file, symbol, span, min, required_targets, diagnostics);
            audit_portable_expr(file, symbol, span, max, required_targets, diagnostics);
        }
        _ => {}
    }
}

fn walk_document_exprs(doc: &Document, visit: &mut impl FnMut(&str, Span, &Expr)) {
    for tok in &doc.tokens {
        visit(&tok.name, tok.span, &tok.value);
    }
    walk_token_variants("", &doc.token_variants, visit);
    walk_namespaces("", &doc.namespaces, visit);
    for sb in &doc.styles {
        let sym = sb.name.as_deref().unwrap_or("style");
        walk_style_block_exprs(sym, sb, visit);
    }
    for comp in &doc.components {
        for (_, prop) in comp.all_props() {
            if let Some(ref def) = prop.default {
                let sym = format!("{}.{}", comp.name, prop.name);
                visit(&sym, prop.span, def);
            }
        }
        if let Some(ref root) = comp.render {
            walk_element_exprs(&comp.name, root, visit);
        }
    }
    for frame in &doc.frames {
        let sym = frame.name.as_deref().unwrap_or(&frame.tag);
        walk_element_exprs(sym, frame, visit);
    }
}

fn walk_token_variants(
    prefix: &str,
    blocks: &[TokenVariantBlock],
    visit: &mut impl FnMut(&str, Span, &Expr),
) {
    for tv in blocks {
        for ov in &tv.overrides {
            let sym = if prefix.is_empty() {
                ov.target.display()
            } else {
                format!("{prefix}.{}", ov.target.display())
            };
            visit(&sym, ov.span, &ov.value);
        }
    }
}

fn walk_namespaces(
    prefix: &str,
    namespaces: &[NamespaceDecl],
    visit: &mut impl FnMut(&str, Span, &Expr),
) {
    for ns in namespaces {
        let next = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        for tok in &ns.tokens {
            let sym = format!("{next}.{}", tok.name);
            visit(&sym, tok.span, &tok.value);
        }
        walk_token_variants(&next, &ns.token_variants, visit);
        for sb in &ns.styles {
            let sym = sb
                .name
                .as_deref()
                .map(|n| format!("{next}.{n}"))
                .unwrap_or_else(|| next.clone());
            walk_style_block_exprs(&sym, sb, visit);
        }
        walk_namespaces(&next, &ns.namespaces, visit);
    }
}

fn walk_style_block_exprs(sym: &str, sb: &StyleBlock, visit: &mut impl FnMut(&str, Span, &Expr)) {
    for d in &sb.declarations {
        visit(sym, d.span, &d.value);
    }
    for nested in &sb.nested_styles {
        walk_style_block_exprs(sym, nested, visit);
    }
}

fn walk_override_exprs(sym: &str, ov: &OverrideNode, visit: &mut impl FnMut(&str, Span, &Expr)) {
    for (_, val) in &ov.attrs {
        visit(sym, ov.span, val);
    }
    for sb in &ov.styles {
        walk_style_block_exprs(sym, sb, visit);
    }
}

fn walk_element_exprs(sym: &str, el: &ElementNode, visit: &mut impl FnMut(&str, Span, &Expr)) {
    for (_, val) in &el.args {
        visit(sym, el.span, val);
    }
    for sb in &el.styles {
        walk_style_block_exprs(sym, sb, visit);
    }
    for ov in &el.overrides {
        walk_override_exprs(sym, ov, visit);
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) => walk_element_exprs(sym, c, visit),
            ChildNode::Text {
                value,
                styles,
                span,
                ..
            } => {
                visit(sym, *span, value);
                for sb in styles {
                    walk_style_block_exprs(sym, sb, visit);
                }
            }
            ChildNode::Slot { styles, children, .. } => {
                for sb in styles {
                    walk_style_block_exprs(sym, sb, visit);
                }
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        walk_element_exprs(sym, c, visit);
                    }
                }
            }
            ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        walk_element_exprs(sym, c, visit);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    fn workspace_graph(files: &[(&str, &str)]) -> PcGraph {
        let mut loader = MemoryFileLoader::default();
        let mut entries = Vec::new();
        for (path, src) in files {
            loader = loader.with_file(*path, *src);
            entries.push((*path).to_string());
        }
        let (graph, errors) = PcGraph::load_workspace_with(&entries, &loader);
        assert!(errors.is_empty(), "unexpected load errors: {errors:?}");
        graph
    }

    #[test]
    fn detects_missing_target_impl_variant_drift_missing_icons_and_cross_paradigm_fallbacks() {
        let graph = workspace_graph(&[
            (
                "contracts.pc",
                r#"
public type ActionButtonProps = {
  label: string
  disabled?: boolean
}
"#,
            ),
            (
                "web/button.pc",
                r#"
target html
import "../contracts.pc" as api
public component ActionButton implements api.ActionButtonProps {
  prop label: string = "Go"
  variant size = sm | md | lg
  render button root(type: "button") { text label }
}
"#,
            ),
            (
                "ios/button.pc",
                r#"
target swiftui
import "../contracts.pc" as api
public component ActionButton implements api.ActionButtonProps {
  prop label: string = "Go"
  variant size = sm | md
  render Button root { Text { text label } }
}
"#,
            ),
            (
                "tokens.pc",
                r#"
public token launchIcon = icon(sf: "bolt.fill")
public token corner = select(html: 8px, swiftui: 10px)
"#,
            ),
        ]);

        let mut fallbacks = BTreeMap::new();
        fallbacks.insert("compose".to_string(), vec!["html".to_string()]);
        fallbacks.insert("swiftui".to_string(), vec!["compose".to_string()]);
        let report = check_multi_target_parity(
            &graph,
            &["html".into(), "swiftui".into(), "compose".into()],
            &fallbacks,
        );

        assert!(!report.ok);
        let codes: BTreeSet<&str> = report.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains("pc.target.invalid_fallback_chain"), "{codes:?}");
        assert!(codes.contains("pc.target.variant_drift"), "{codes:?}");
        assert!(codes.contains("pc.target.missing_material_icon"), "{codes:?}");
        assert!(codes.contains("pc.target.missing_select_branch"), "{codes:?}");

        // Verify real AST line numbers are populated on canonical Diagnostics (for LSP & Studio!)
        let variant_diag = report
            .diagnostics
            .iter()
            .find(|d| d.code == "pc.target.variant_drift")
            .unwrap();
        assert_eq!(variant_diag.file, "ios/button.pc");
        assert!(variant_diag.line >= 5, "expected real line number: {variant_diag:?}");
        let icon_diag = report
            .diagnostics
            .iter()
            .find(|d| d.code == "pc.target.missing_material_icon")
            .unwrap();
        assert_eq!(icon_diag.file, "tokens.pc");
        assert_eq!(icon_diag.line, 2);

        // Verify BOTH compose -> html AND swiftui -> compose cross-paradigm fallbacks were caught!
        let invalid_msgs: Vec<&str> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "pc.target.invalid_fallback_chain")
            .map(|d| d.message.as_str())
            .collect();
        assert!(
            invalid_msgs.iter().any(|m| m.contains("`compose`") && m.contains("`html`")),
            "{invalid_msgs:?}"
        );
        assert!(
            invalid_msgs.iter().any(|m| m.contains("`swiftui`") && m.contains("`compose`")),
            "{invalid_msgs:?}"
        );
    }

    #[test]
    fn detects_sibling_prop_drift_and_nested_namespace_token_variant_portable_exprs() {
        let graph = workspace_graph(&[
            (
                "contracts.pc",
                r#"
public type CounterProps = {
  count: int
}
"#,
            ),
            (
                "web/counter.pc",
                r#"
target html
import "../contracts.pc" as api
public component Counter implements api.CounterProps {
  prop count: int = 0
  prop badge: string = "new"
  render span root { text "ok" }
}
"#,
            ),
            (
                "ios/counter.pc",
                r#"
target swiftui
import "../contracts.pc" as api
public component Counter implements api.CounterProps {
  prop count: int = 0
  prop badge: int = 1
  render Text root { text "ok" }
}
"#,
            ),
            (
                "tokens.pc",
                r#"
public namespace icons {
  public token spark = icon(sf: "sparkles")
}
token variant dark {
  icons.spark = icon(material: "star")
}
"#,
            ),
        ]);

        let report = check_multi_target_parity(
            &graph,
            &["html".into(), "swiftui".into(), "compose".into()],
            &BTreeMap::new(),
        );
        assert!(!report.ok);
        let badge_drift = report
            .diagnostics
            .iter()
            .find(|d| d.code == "pc.target.prop_drift" && d.message.contains("`badge`"))
            .expect("expected sibling prop type drift on `badge`");
        assert_eq!(badge_drift.file, "ios/counter.pc");
        assert!(badge_drift.line >= 5, "expected real prop span: {badge_drift:?}");

        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == "pc.target.missing_material_icon"
                    && d.message.contains("`icons.spark`")
                    && d.line == 3
            }),
            "expected missing material icon inside namespace at line 3, got: {:#?}",
            report.diagnostics
        );
        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == "pc.target.missing_sf_icon"
                    && d.message.contains("`icons.spark`")
                    && d.line == 6
            }),
            "expected missing sf icon inside token variant at line 6, got: {:#?}",
            report.diagnostics
        );
    }

    #[test]
    fn passes_cleanly_when_all_targets_implement_contract_icons_and_select_fallbacks() {
        let graph = workspace_graph(&[
            ("contracts.pc", "public type ChipProps = {\n  label: string\n}\n"),
            (
                "tokens.pc",
                r#"
public token starIcon = icon(sf: "star.fill", material: "star", lucide: "star")
public token radius = select(html: 8px, swiftui: 12px, default: 10px)
"#,
            ),
            (
                "web/chip.pc",
                r#"
target html
import "../contracts.pc" as api
public component Chip implements api.ChipProps {
  prop label: string = "New"
  variant tone = neutral | accent
  render span root { text label }
}
"#,
            ),
            (
                "ios/chip.pc",
                r#"
target swiftui
import "../contracts.pc" as api
public component Chip implements api.ChipProps {
  prop label: string = "New"
  variant tone = neutral | accent
  render Text root { text label }
}
"#,
            ),
            (
                "android/chip.pc",
                r#"
target compose
import "../contracts.pc" as api
public component Chip implements api.ChipProps {
  prop label: string = "New"
  variant tone = neutral | accent
  render Text root { text label }
}
"#,
            ),
        ]);

        let report = check_multi_target_parity(
            &graph,
            &["html".into(), "swiftui".into(), "compose".into()],
            &BTreeMap::new(),
        );
        assert!(report.ok, "unexpected diagnostics: {:#?}", report.diagnostics);
        assert_eq!(report.contracts.len(), 1);
        assert_eq!(report.contracts[0].contract_name, "ChipProps");
        assert!(report.contracts[0]
            .targets
            .values()
            .all(|s| matches!(s, ContractTargetStatus::Implemented { .. })));
    }
}
