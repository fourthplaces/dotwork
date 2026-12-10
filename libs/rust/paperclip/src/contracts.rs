//! Pure, target-agnostic Multi-Target Contract Drift Gate (`check_multi_target_parity`).
//!
//! Built directly on [`PcGraph::check_contract_coverage`] and [`is_cross_paradigm_fallback`]
//! with zero duplicated resolution logic and zero renderer dependencies:
//!
//! 1. **Fallback chain hygiene:** rejects circular target fallbacks and cross-paradigm fallback
//!    chains (`swiftui` ↔ `html`, `compose` ↔ `html`, `swiftui` ↔ `compose`).
//! 2. **Import-resolved contract coverage & signature parity:** uses [`PcGraph::check_contract_coverage`]
//!    for exact `(contract_file, contract_name)` coverage, verifies required/typed contract props
//!    and sibling prop-type parity, and flags cross-target `variant` state-matrix drift.
//! 3. **Portable expression completeness (all scopes including namespaces & token variants):**
//!    audits `icon(...)` (`sf:`, `material:`, web keys), `select(...)`, and `prefer(...)`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::{
    ChildNode, ComponentDecl, Document, ElementNode, Expr, NamespaceDecl, OverrideNode,
    PrimitiveType, StyleBlock, TokenVariantBlock, TypeExpr, VariantKind,
};
use crate::config::TargetEmitConfig;
use crate::semantic::{
    is_cross_paradigm_fallback, ContractCoverageEntry, ContractTargetStatus, PcGraph,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetParitySeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetParityFinding {
    pub severity: TargetParitySeverity,
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetParityReport {
    pub ok: bool,
    pub configured_targets: Vec<String>,
    pub contracts: Vec<ContractCoverageEntry>,
    pub findings: Vec<TargetParityFinding>,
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

/// Check multi-target contract coverage, prop/variant parity, semantic `icon(...)` keys,
/// `select(...)`/`prefer(...)` fallback chains, and `[[paperclip.targets]]` fallback hygiene
/// directly over a single-pass workspace [`PcGraph`].
pub fn check_multi_target_parity(
    graph: &PcGraph,
    configured_targets: &[String],
    target_fallbacks: &BTreeMap<String, Vec<String>>,
) -> TargetParityReport {
    let mut findings = Vec::new();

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
                    findings.push(TargetParityFinding {
                        severity: TargetParitySeverity::Error,
                        code: "pc.target.invalid_fallback_chain".into(),
                        target: Some(tgt.clone()),
                        file: None,
                        symbol: None,
                        message: format!(
                            "Target `{tgt}` cannot declare cross-paradigm fallback `{next}` (zero silent cross-paradigm translation)."
                        ),
                        hint: Some(format!(
                            "Remove `{next}` from `[[paperclip.targets]]` fallback for `{tgt}` and implement the contract natively."
                        )),
                    });
                }
                continue;
            }
            if !visited.insert(next.clone()) {
                findings.push(TargetParityFinding {
                    severity: TargetParitySeverity::Error,
                    code: "pc.target.circular_fallback".into(),
                    target: Some(tgt.clone()),
                    file: None,
                    symbol: None,
                    message: format!(
                        "Circular fallback chain detected for target `{tgt}` involving `{next}`."
                    ),
                    hint: Some("Break the cycle in `[[paperclip.targets]]` `fallback`.".into()),
                });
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
                        findings.push(TargetParityFinding {
                            severity: TargetParitySeverity::Error,
                            code: "pc.target.invalid_fallback_chain".into(),
                            target: Some(tgt.clone()),
                            file: Some(entry.contract_file.clone()),
                            symbol: Some(entry.contract_name.clone()),
                            message: format!(
                                "Target `{tgt}` cannot fall back across paradigms to `{attempted_fallback}` for contract `{}`.",
                                entry.contract_name
                            ),
                            hint: Some(format!(
                                "Implement `{}` natively for target `{tgt}`.",
                                entry.contract_name
                            )),
                        });
                    }
                }
                Some(ContractTargetStatus::Missing) | None => {
                    findings.push(TargetParityFinding {
                        severity: TargetParitySeverity::Error,
                        code: "pc.target.missing_implementation".into(),
                        target: Some(tgt.clone()),
                        file: Some(entry.contract_file.clone()),
                        symbol: Some(entry.contract_name.clone()),
                        message: format!(
                            "Contract `{}` has no component implementation for configured target `{tgt}`.",
                            entry.contract_name
                        ),
                        hint: Some(format!(
                            "Add a `target {tgt}` component with `implements <ns>.{}`.",
                            entry.contract_name
                        )),
                    });
                }
            }
        }

        // 2a. Check each direct implementation's props against the contract's `TypeField`s
        //     (missing required field, optionality mismatch, or type drift).
        if let Some(TypeExpr::Record { fields }) = graph
            .documents
            .get(&entry.contract_file)
            .and_then(|d| d.types.iter().find(|td| td.name == entry.contract_name))
            .map(|td| &td.ty)
        {
            for (tgt, file, comp) in &direct_impls {
                audit_component_against_contract(
                    tgt,
                    file,
                    comp,
                    &entry.contract_name,
                    fields,
                    &mut findings,
                );
            }
        }

        // 2b. Cross-target sibling parity (variant state matrix + shared prop types).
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
                    &mut findings,
                );
                audit_sibling_prop_types(
                    &entry.contract_name,
                    ref_tgt,
                    ref_comp,
                    &ref_props,
                    other_tgt,
                    other_file,
                    other_comp,
                    &mut findings,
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
        walk_document_exprs(doc, &mut |symbol, expr| {
            audit_portable_expr(file, symbol, expr, &required_for_file, &mut findings);
        });
    }

    let error_count = findings
        .iter()
        .filter(|f| f.severity == TargetParitySeverity::Error)
        .count();
    let warning_count = findings
        .iter()
        .filter(|f| f.severity == TargetParitySeverity::Warning)
        .count();

    TargetParityReport {
        ok: error_count == 0,
        configured_targets: targets,
        contracts,
        findings,
        error_count,
        warning_count,
    }
}

fn audit_component_against_contract(
    tgt: &str,
    file: &str,
    comp: &ComponentDecl,
    contract_name: &str,
    fields: &[crate::ast::TypeField],
    findings: &mut Vec<TargetParityFinding>,
) {
    let comp_props: BTreeMap<&str, &crate::ast::PropDecl> = comp
        .all_props()
        .into_iter()
        .map(|(_, p)| (p.name.as_str(), p))
        .collect();
    let comp_variant_names: BTreeSet<&str> = comp
        .variants
        .iter()
        .map(|v| match &v.kind {
            VariantKind::Boolean { name, .. } => name.as_str(),
            VariantKind::Exclusive { group, .. } => group.as_str(),
        })
        .collect();

    for field in fields {
        let (inner_ty, is_opt) = match &field.ty {
            TypeExpr::Optional { inner } => (inner.as_ref(), true),
            other => (other, field.optional),
        };
        if matches!(
            inner_ty,
            TypeExpr::Primitive {
                primitive: PrimitiveType::Slot
            }
        ) {
            continue;
        }
        if comp_variant_names.contains(field.name.as_str()) {
            continue;
        }
        match comp_props.get(field.name.as_str()) {
            None => {
                if !is_opt {
                    findings.push(TargetParityFinding {
                        severity: TargetParitySeverity::Error,
                        code: "pc.target.prop_drift".into(),
                        target: Some(tgt.to_string()),
                        file: Some(file.to_string()),
                        symbol: Some(format!("{}.{}", comp.name, field.name)),
                        message: format!(
                            "`{}` (target `{tgt}`) implements `{contract_name}` but is missing required field `{}: {}`.",
                            comp.name,
                            field.name,
                            inner_ty.format_inline()
                        ),
                        hint: Some(format!(
                            "Declare `prop {}: {}` (or matching `variant {}`) on `{}`.",
                            field.name,
                            inner_ty.format_inline(),
                            field.name,
                            comp.name
                        )),
                    });
                }
            }
            Some(actual) => {
                let actual_ty = actual.effective_type_expr();
                let actual_inner = actual_ty.as_ref().map(|t| match t {
                    TypeExpr::Optional { inner } => inner.as_ref(),
                    other => other,
                });
                let type_ok = actual_inner.is_none_or(|a| a == inner_ty);
                let opt_ok = if is_opt {
                    actual.optional || actual.default.is_some()
                } else {
                    !actual.optional
                };
                if !type_ok || !opt_ok {
                    let got_s = actual_inner
                        .map(|t| t.format_inline())
                        .unwrap_or_else(|| "untyped".into());
                    findings.push(TargetParityFinding {
                        severity: TargetParitySeverity::Error,
                        code: "pc.target.prop_drift".into(),
                        target: Some(tgt.to_string()),
                        file: Some(file.to_string()),
                        symbol: Some(format!("{}.{}", comp.name, field.name)),
                        message: format!(
                            "Prop `{}` on `{}` (target `{tgt}`) drifted from `{contract_name}`: expected `{}{}`, got `{}{}`.",
                            field.name,
                            comp.name,
                            inner_ty.format_inline(),
                            if is_opt { "?" } else { "" },
                            got_s,
                            if actual.optional { "?" } else { "" }
                        ),
                        hint: Some(format!(
                            "Align `prop {}` on `{}` with `{contract_name}`.",
                            field.name, comp.name
                        )),
                    });
                }
            }
        }
    }
}

fn canonical_prop_types(comp: &ComponentDecl) -> BTreeMap<String, String> {
    comp.all_props()
        .into_iter()
        .filter_map(|(_, p)| {
            let ty = p.effective_type_expr()?;
            Some((p.name.clone(), ty.format_inline()))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn audit_sibling_prop_types(
    contract_name: &str,
    ref_tgt: &str,
    ref_comp: &ComponentDecl,
    ref_props: &BTreeMap<String, String>,
    other_tgt: &str,
    other_file: &str,
    other_comp: &ComponentDecl,
    findings: &mut Vec<TargetParityFinding>,
) {
    let other_props = canonical_prop_types(other_comp);
    for (pname, other_ty) in &other_props {
        if let Some(ref_ty) = ref_props.get(pname) {
            if other_ty != ref_ty {
                findings.push(TargetParityFinding {
                    severity: TargetParitySeverity::Error,
                    code: "pc.target.prop_drift".into(),
                    target: Some(other_tgt.to_string()),
                    file: Some(other_file.to_string()),
                    symbol: Some(format!("{}.{pname}", other_comp.name)),
                    message: format!(
                        "Prop `{pname}` on `{}` (target `{other_tgt}`: `{other_ty}`) disagrees with `{}` (target `{ref_tgt}`: `{ref_ty}`) for contract `{contract_name}`.",
                        other_comp.name, ref_comp.name
                    ),
                    hint: Some(format!(
                        "Use the same type for `prop {pname}` across `{ref_tgt}` and `{other_tgt}`."
                    )),
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn audit_sibling_variants(
    contract_name: &str,
    ref_tgt: &str,
    ref_comp: &ComponentDecl,
    ref_variants: &BTreeMap<String, Vec<String>>,
    other_tgt: &str,
    other_file: &str,
    other_comp: &ComponentDecl,
    findings: &mut Vec<TargetParityFinding>,
) {
    let other_variants = canonical_variant_signature(other_comp);
    for (vkey, ref_states) in ref_variants {
        match other_variants.get(vkey) {
            None => findings.push(TargetParityFinding {
                severity: TargetParitySeverity::Error,
                code: "pc.target.variant_drift".into(),
                target: Some(other_tgt.to_string()),
                file: Some(other_file.to_string()),
                symbol: Some(format!("{}.{vkey}", other_comp.name)),
                message: format!(
                    "`{}` (target `{other_tgt}`) is missing variant `{vkey}` declared by `{}` (target `{ref_tgt}`) for contract `{contract_name}`.",
                    other_comp.name, ref_comp.name
                ),
                hint: Some(format!(
                    "Add `variant {vkey}` to `{}` so all targets share the same state matrix.",
                    other_comp.name
                )),
            }),
            Some(other_states) if other_states != ref_states => {
                findings.push(TargetParityFinding {
                    severity: TargetParitySeverity::Error,
                    code: "pc.target.variant_drift".into(),
                    target: Some(other_tgt.to_string()),
                    file: Some(other_file.to_string()),
                    symbol: Some(format!("{}.{vkey}", other_comp.name)),
                    message: format!(
                        "Variant `{vkey}` drifted on `{}` (target `{other_tgt}`: {:?}) vs `{}` (target `{ref_tgt}`: {:?}).",
                        other_comp.name, other_states, ref_comp.name, ref_states
                    ),
                    hint: Some(format!(
                        "Align `variant {vkey}` arms across `{ref_tgt}` and `{other_tgt}`."
                    )),
                });
            }
            _ => {}
        }
    }
    for vkey in other_variants.keys() {
        if !ref_variants.contains_key(vkey) {
            findings.push(TargetParityFinding {
                severity: TargetParitySeverity::Error,
                code: "pc.target.variant_drift".into(),
                target: Some(ref_tgt.to_string()),
                file: Some(other_file.to_string()),
                symbol: Some(format!("{}.{vkey}", other_comp.name)),
                message: format!(
                    "`{}` (target `{other_tgt}`) declares extra variant `{vkey}` not present on `{}` (target `{ref_tgt}`) for contract `{contract_name}`.",
                    other_comp.name, ref_comp.name
                ),
                hint: Some(format!(
                    "Add `variant {vkey}` to `{}` (target `{ref_tgt}`) or remove the platform-only variant.",
                    ref_comp.name
                )),
            });
        }
    }
}

fn canonical_variant_signature(comp: &ComponentDecl) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, triggers } => {
                if !triggers.is_empty() {
                    continue;
                }
                out.insert(name.clone(), vec!["bool".to_string()]);
            }
            VariantKind::Exclusive { group, states, .. } => {
                let mut sorted = states.clone();
                sorted.sort();
                out.insert(group.clone(), sorted);
            }
        }
    }
    out
}

fn audit_portable_expr(
    file: &str,
    symbol: &str,
    expr: &Expr,
    required_targets: &[String],
    findings: &mut Vec<TargetParityFinding>,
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
                            findings.push(TargetParityFinding {
                                severity: TargetParitySeverity::Error,
                                code: "pc.target.missing_sf_icon".into(),
                                target: Some("swiftui".into()),
                                file: Some(file.to_string()),
                                symbol: Some(symbol.to_string()),
                                message: format!(
                                    "`icon(...)` in `{symbol}` is missing an Apple SF Symbol key (`sf: \"...\"`) required by target `swiftui`."
                                ),
                                hint: Some("Add `sf: \"<sf.symbol.name>\"` to `icon(...)`.".into()),
                            });
                        }
                        "compose" if !has_arg(&["material", "android"]) => {
                            findings.push(TargetParityFinding {
                                severity: TargetParitySeverity::Error,
                                code: "pc.target.missing_material_icon".into(),
                                target: Some("compose".into()),
                                file: Some(file.to_string()),
                                symbol: Some(symbol.to_string()),
                                message: format!(
                                    "`icon(...)` in `{symbol}` is missing a Material Symbols key (`material: \"...\"`) required by target `compose`."
                                ),
                                hint: Some(
                                    "Add `material: \"<material_symbol_name>\"` to `icon(...)`."
                                        .into(),
                                ),
                            });
                        }
                        "html" if !has_arg(&["web", "svg", "lucide", "sf", "material"]) => {
                            findings.push(TargetParityFinding {
                                severity: TargetParitySeverity::Warning,
                                code: "pc.target.missing_web_icon".into(),
                                target: Some("html".into()),
                                file: Some(file.to_string()),
                                symbol: Some(symbol.to_string()),
                                message: format!(
                                    "`icon(...)` in `{symbol}` has no web/fallback icon key."
                                ),
                                hint: Some("Add `lucide:` or `svg:` to `icon(...)`.".into()),
                            });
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
                            findings.push(TargetParityFinding {
                                severity: TargetParitySeverity::Error,
                                code: "pc.target.missing_select_branch".into(),
                                target: Some(tgt.clone()),
                                file: Some(file.to_string()),
                                symbol: Some(symbol.to_string()),
                                message: format!(
                                    "`select(...)` in `{symbol}` has no branch for target `{tgt}` and no `default:` fallback."
                                ),
                                hint: Some(format!(
                                    "Add `{tgt}: ...` or `default: ...` to `select(...)`."
                                )),
                            });
                        }
                    }
                }
            } else if name.eq_ignore_ascii_case("prefer") {
                let has_fallback = args
                    .iter()
                    .any(|a| a.name.as_deref() == Some("fallback"));
                if !has_fallback && args.len() < 2 {
                    findings.push(TargetParityFinding {
                        severity: TargetParitySeverity::Warning,
                        code: "pc.target.missing_prefer_fallback".into(),
                        target: None,
                        file: Some(file.to_string()),
                        symbol: Some(symbol.to_string()),
                        message: format!(
                            "`prefer(...)` in `{symbol}` has no `fallback:` argument for platforms without the preferred capability."
                        ),
                        hint: Some("Use `prefer(<value>, fallback: <safe_value>)`.".into()),
                    });
                }
            }

            for arg in args {
                audit_portable_expr(file, symbol, &arg.value, required_targets, findings);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                audit_portable_expr(file, symbol, item, required_targets, findings);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                audit_portable_expr(file, symbol, v, required_targets, findings);
            }
        }
        Expr::Range { min, max } => {
            audit_portable_expr(file, symbol, min, required_targets, findings);
            audit_portable_expr(file, symbol, max, required_targets, findings);
        }
        _ => {}
    }
}

fn walk_document_exprs(doc: &Document, visit: &mut impl FnMut(&str, &Expr)) {
    for tok in &doc.tokens {
        visit(&tok.name, &tok.value);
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
                visit(&sym, def);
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
    visit: &mut impl FnMut(&str, &Expr),
) {
    for tv in blocks {
        for ov in &tv.overrides {
            let sym = if prefix.is_empty() {
                ov.target.display()
            } else {
                format!("{prefix}.{}", ov.target.display())
            };
            visit(&sym, &ov.value);
        }
    }
}

fn walk_namespaces(
    prefix: &str,
    namespaces: &[NamespaceDecl],
    visit: &mut impl FnMut(&str, &Expr),
) {
    for ns in namespaces {
        let next = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        for tok in &ns.tokens {
            let sym = format!("{next}.{}", tok.name);
            visit(&sym, &tok.value);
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

fn walk_style_block_exprs(sym: &str, sb: &StyleBlock, visit: &mut impl FnMut(&str, &Expr)) {
    for d in &sb.declarations {
        visit(sym, &d.value);
    }
    for nested in &sb.nested_styles {
        walk_style_block_exprs(sym, nested, visit);
    }
}

fn walk_override_exprs(sym: &str, ov: &OverrideNode, visit: &mut impl FnMut(&str, &Expr)) {
    for (_, val) in &ov.attrs {
        visit(sym, val);
    }
    for sb in &ov.styles {
        walk_style_block_exprs(sym, sb, visit);
    }
}

fn walk_element_exprs(sym: &str, el: &ElementNode, visit: &mut impl FnMut(&str, &Expr)) {
    for (_, val) in &el.args {
        visit(sym, val);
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
            ChildNode::Text { value, styles, .. } => {
                visit(sym, value);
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
        let codes: BTreeSet<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert!(codes.contains("pc.target.invalid_fallback_chain"), "{codes:?}");
        assert!(codes.contains("pc.target.variant_drift"), "{codes:?}");
        assert!(codes.contains("pc.target.missing_material_icon"), "{codes:?}");
        assert!(codes.contains("pc.target.missing_select_branch"), "{codes:?}");
        // Verify BOTH compose -> html AND swiftui -> compose cross-paradigm fallbacks were caught!
        let invalid_targets: BTreeSet<&str> = report
            .findings
            .iter()
            .filter(|f| f.code == "pc.target.invalid_fallback_chain")
            .filter_map(|f| f.target.as_deref())
            .collect();
        assert!(invalid_targets.contains("compose"), "{invalid_targets:?}");
        assert!(invalid_targets.contains("swiftui"), "{invalid_targets:?}");
    }

    #[test]
    fn detects_prop_type_drift_and_nested_namespace_token_variant_portable_exprs() {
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
  prop count: string = "0"
  prop badge: int = 1
  render Text root { text count }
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
        let prop_drifts: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.code == "pc.target.prop_drift")
            .collect();
        // Catches BOTH contract prop type drift (`count: string` vs `int`) AND sibling prop drift (`badge: int` vs `string`)!
        assert!(
            prop_drifts.iter().any(|f| f.message.contains("`count`")),
            "expected contract prop type drift on `count`, got: {prop_drifts:#?}"
        );
        assert!(
            prop_drifts.iter().any(|f| f.message.contains("`badge`")),
            "expected sibling prop type drift on `badge`, got: {prop_drifts:#?}"
        );
        // Catches `icon(...)` inside `namespace icons` (missing `material:`) AND inside `token variant dark` (missing `sf:`)!
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "pc.target.missing_material_icon"
                    && f.symbol.as_deref() == Some("icons.spark")),
            "expected missing material icon inside namespace, got: {:#?}",
            report.findings
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "pc.target.missing_sf_icon"
                    && f.symbol.as_deref() == Some("icons.spark")),
            "expected missing sf icon inside token variant, got: {:#?}",
            report.findings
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
        assert!(report.ok, "unexpected findings: {:#?}", report.findings);
        assert_eq!(report.contracts.len(), 1);
        assert_eq!(report.contracts[0].contract_name, "ChipProps");
        assert!(report
            .contracts[0]
            .targets
            .values()
            .all(|s| matches!(s, ContractTargetStatus::Implemented { .. })));
    }
}
