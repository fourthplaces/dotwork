//! Pure, target-agnostic Multi-Target Contract Drift Gate (`check_multi_target_parity`).
//!
//! Validates a Paperclip workspace across all configured `[[paperclip.targets]]` (Web `html`,
//! iOS `swiftui`, Android `compose`, or custom targets) with zero renderer dependencies:
//!
//! 1. **Fallback chain hygiene:** rejects circular target fallbacks and illegal HTML-to-native
//!    fallback chains (`swiftui`/`compose` falling back to `html`).
//! 2. **`implements <ContractProps>` completeness & signature parity:** verifies every declared
//!    contract has an implementation for every configured target (respecting valid fallback
//!    chains), checks required contract fields, and flags cross-target `variant` group/state drift.
//! 3. **Semantic `icon(...)` completeness:** verifies `sf:` for `swiftui`, `material:` for
//!    `compose`, and warns on missing web icon keys for `html`.
//! 4. **Portable `select(...)` & `prefer(...)` fallback chains:** verifies every configured target
//!    is covered by an explicit branch or `default:` fallback.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::{
    ChildNode, ComponentDecl, Document, ElementNode, Expr, OverrideNode, StyleBlock, TypeExpr,
    VariantKind,
};
use crate::config::TargetEmitConfig;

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
pub struct ContractTargetImpl {
    pub target: String,
    pub file: String,
    pub component: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_fallback: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetContractCoverage {
    pub contract: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defined_in: Option<String>,
    pub implementations: Vec<ContractTargetImpl>,
    pub missing_targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetParityReport {
    pub ok: bool,
    pub configured_targets: Vec<String>,
    pub contracts: Vec<TargetContractCoverage>,
    pub findings: Vec<TargetParityFinding>,
    pub error_count: usize,
    pub warning_count: usize,
}

/// Normalize a `[[paperclip.targets]]` config entry or CLI target name into a canonical
/// Paperclip target identifier (`"html"`, `"swiftui"`, `"compose"`, etc.).
pub fn normalize_target_id(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "web" | "react" | "react.tsx" | "html" | "dom" => "html".to_string(),
        "ios" | "macos" | "apple" | "swift" | "swiftui" => "swiftui".to_string(),
        "android" | "kotlin" | "compose" | "jetpack-compose" => "compose".to_string(),
        other => other.to_string(),
    }
}

/// Extract canonical configured target identifiers + declared fallback chains from
/// `[[paperclip.targets]]` (or infer from explicit target names).
pub fn resolve_configured_targets(
    target_configs: &[TargetEmitConfig],
    explicit_targets: &[String],
) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let mut ordered = Vec::new();
    let mut seen = BTreeSet::new();
    let mut fallbacks: BTreeMap<String, Vec<String>> = BTreeMap::new();

    if !explicit_targets.is_empty() {
        for raw in explicit_targets {
            let norm = normalize_target_id(raw);
            if !norm.is_empty() && seen.insert(norm.clone()) {
                ordered.push(norm);
            }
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
        // Skip tokens-only emit targets (they don't implement components).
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

fn is_native_ui_target(t: &str) -> bool {
    matches!(t, "swiftui" | "compose")
}

/// Check multi-target contract coverage, prop/variant parity, semantic `icon(...)` keys,
/// `select(...)`/`prefer(...)` fallback chains, and `[[paperclip.targets]]` fallback validity.
pub fn check_multi_target_parity(
    documents: &BTreeMap<String, Document>,
    configured_targets: &[String],
    target_fallbacks: &BTreeMap<String, Vec<String>>,
) -> TargetParityReport {
    let mut findings = Vec::new();

    // Canonicalize configured targets while preserving order.
    let mut targets = Vec::new();
    let mut seen_t = BTreeSet::new();
    for raw in configured_targets {
        let norm = normalize_target_id(raw);
        if !norm.is_empty() && seen_t.insert(norm.clone()) {
            targets.push(norm);
        }
    }
    // If no explicit targets were configured, infer from the workspace's document targets.
    if targets.is_empty() {
        for doc in documents.values() {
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

    // 1. Validate target fallback chains (no cycles, no native -> html silent translation).
    for (tgt, chain) in target_fallbacks {
        let mut visited = BTreeSet::new();
        visited.insert(tgt.clone());
        let mut stack = chain.clone();
        while let Some(next) = stack.pop() {
            if is_native_ui_target(tgt) && next == "html" {
                findings.push(TargetParityFinding {
                    severity: TargetParitySeverity::Error,
                    code: "pc.target.invalid_fallback_chain".into(),
                    target: Some(tgt.clone()),
                    file: None,
                    symbol: None,
                    message: format!(
                        "Native target `{tgt}` cannot declare `fallback = [\"html\"]` (zero silent HTML-to-native translation)."
                    ),
                    hint: Some(format!(
                        "Remove `\"html\"` from `[[paperclip.targets]]` fallback for `{tgt}` and implement the contract natively."
                    )),
                });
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
            if let Some(sub) = target_fallbacks.get(&next) {
                for s in sub {
                    stack.push(s.clone());
                }
            }
        }
    }

    // 2. Collect contract definitions (`public type *Props = { ... }`) & implementing components.
    //    Contract key = leaf type name (e.g. "ButtonProps").
    struct ContractDef<'a> {
        file: String,
        fields: Vec<(String, bool, String)>, // (name, optional, formatted type)
        _doc: &'a Document,
    }
    let mut contract_defs: BTreeMap<String, ContractDef<'_>> = BTreeMap::new();
    for (file, doc) in documents {
        let is_contract_file = file.ends_with("contracts.pc")
            || file.contains("/contracts/")
            || doc.components.is_empty();
        for td in &doc.types {
            if !td.is_public {
                continue;
            }
            if let TypeExpr::Record { fields } = &td.ty {
                if is_contract_file || td.name.ends_with("Props") {
                    let f_list = fields
                        .iter()
                        .map(|f| (f.name.clone(), f.optional, f.ty.format_inline()))
                        .collect();
                    contract_defs.entry(td.name.clone()).or_insert(ContractDef {
                        file: file.clone(),
                        fields: f_list,
                        _doc: doc,
                    });
                }
            }
        }
    }

    // Map contract_name -> target_id -> (file, &ComponentDecl)
    let mut impls_by_contract: BTreeMap<String, BTreeMap<String, (String, &ComponentDecl)>> =
        BTreeMap::new();
    let mut all_contracts: BTreeSet<String> = BTreeSet::new();

    for (file, doc) in documents {
        let doc_target = normalize_target_id(doc.effective_target());
        for comp in &doc.components {
            if let Some(ref imp) = comp.implements {
                let contract_name = imp
                    .segments
                    .last()
                    .cloned()
                    .unwrap_or_else(|| imp.display());
                all_contracts.insert(contract_name.clone());
                impls_by_contract
                    .entry(contract_name)
                    .or_default()
                    .insert(doc_target.clone(), (file.clone(), comp));
            }
        }
    }
    // Include any explicit `contracts.pc` `*Props` types even if 0 targets implemented them yet.
    for (cname, cdef) in &contract_defs {
        if cdef.file.ends_with("contracts.pc") || cdef.file.contains("/contracts/") {
            all_contracts.insert(cname.clone());
        }
    }

    let mut coverage_entries = Vec::new();
    for contract_name in &all_contracts {
        let target_map = impls_by_contract.get(contract_name);
        let mut implementations = Vec::new();
        let mut missing_targets = Vec::new();

        for tgt in &targets {
            if let Some((file, comp)) = target_map.and_then(|m| m.get(tgt)) {
                implementations.push(ContractTargetImpl {
                    target: tgt.clone(),
                    file: file.clone(),
                    component: comp.name.clone(),
                    via_fallback: None,
                });
            } else if let Some((file, comp)) = target_map.and_then(|m| m.get("any")) {
                implementations.push(ContractTargetImpl {
                    target: tgt.clone(),
                    file: file.clone(),
                    component: comp.name.clone(),
                    via_fallback: Some("any".into()),
                });
            } else {
                // Check valid fallback chain for `tgt`.
                let fb_match = target_fallbacks.get(tgt).and_then(|chain| {
                    chain.iter().find_map(|fb| {
                        if is_native_ui_target(tgt) && fb == "html" {
                            return None;
                        }
                        target_map
                            .and_then(|m| m.get(fb))
                            .map(|(f, c)| (fb.clone(), f.clone(), c.name.clone()))
                    })
                });
                if let Some((fb, file, comp_name)) = fb_match {
                    implementations.push(ContractTargetImpl {
                        target: tgt.clone(),
                        file,
                        component: comp_name,
                        via_fallback: Some(fb),
                    });
                } else {
                    missing_targets.push(tgt.clone());
                    findings.push(TargetParityFinding {
                        severity: TargetParitySeverity::Error,
                        code: "pc.target.missing_implementation".into(),
                        target: Some(tgt.clone()),
                        file: contract_defs.get(contract_name).map(|d| d.file.clone()),
                        symbol: Some(contract_name.clone()),
                        message: format!(
                            "Contract `{contract_name}` has no component implementation for configured target `{tgt}`."
                        ),
                        hint: Some(format!(
                            "Add a `target {tgt}` component with `implements <ns>.{contract_name}`."
                        )),
                    });
                }
            }
        }

        // Verify prop completeness against contract definition & variant parity across targets.
        if let Some(tmap) = target_map {
            if let Some(cdef) = contract_defs.get(contract_name) {
                for (tgt, (file, comp)) in tmap {
                    let comp_props: BTreeMap<String, Option<String>> = comp
                        .all_props()
                        .into_iter()
                        .map(|(_, p)| {
                            let ty_s = p
                                .type_expr
                                .as_ref()
                                .map(|te| te.format_inline())
                                .or_else(|| p.prop_type.clone());
                            (p.name.clone(), ty_s)
                        })
                        .collect();
                    let comp_variant_names: BTreeSet<String> = comp
                        .variants
                        .iter()
                        .map(|v| match &v.kind {
                            VariantKind::Boolean { name, .. } => name.clone(),
                            VariantKind::Exclusive { group, .. } => group.clone(),
                        })
                        .collect();

                    for (field_name, is_opt, expected_ty) in &cdef.fields {
                        let has_as_prop = comp_props.contains_key(field_name);
                        let has_as_variant = comp_variant_names.contains(field_name);
                        if !has_as_prop && !has_as_variant && !*is_opt {
                            findings.push(TargetParityFinding {
                                severity: TargetParitySeverity::Error,
                                code: "pc.target.prop_drift".into(),
                                target: Some(tgt.clone()),
                                file: Some(file.clone()),
                                symbol: Some(format!("{}.{field_name}", comp.name)),
                                message: format!(
                                    "`{}` (target `{tgt}`) implements `{contract_name}` but is missing required field `{field_name}: {expected_ty}`.",
                                    comp.name
                                ),
                                hint: Some(format!(
                                    "Declare `prop {field_name}: {expected_ty}` (or matching `variant {field_name}`) on `{}`.",
                                    comp.name
                                )),
                            });
                        }
                    }
                }
            }

            // Cross-target variant parity check (compare all implementations against the first).
            let mut impl_iter = tmap.iter();
            if let Some((ref_tgt, (_, ref_comp))) = impl_iter.next() {
                let ref_variants = canonical_variant_signature(ref_comp);
                for (other_tgt, (other_file, other_comp)) in impl_iter {
                    let other_variants = canonical_variant_signature(other_comp);
                    for (vkey, ref_states) in &ref_variants {
                        match other_variants.get(vkey) {
                            None => {
                                findings.push(TargetParityFinding {
                                    severity: TargetParitySeverity::Error,
                                    code: "pc.target.variant_drift".into(),
                                    target: Some(other_tgt.clone()),
                                    file: Some(other_file.clone()),
                                    symbol: Some(format!("{}.{vkey}", other_comp.name)),
                                    message: format!(
                                        "`{}` (target `{other_tgt}`) is missing variant `{vkey}` declared by `{}` (target `{ref_tgt}`) for contract `{contract_name}`.",
                                        other_comp.name, ref_comp.name
                                    ),
                                    hint: Some(format!(
                                        "Add `variant {vkey}` to `{}` so all targets share the same state matrix.",
                                        other_comp.name
                                    )),
                                });
                            }
                            Some(other_states) if other_states != ref_states => {
                                findings.push(TargetParityFinding {
                                    severity: TargetParitySeverity::Error,
                                    code: "pc.target.variant_drift".into(),
                                    target: Some(other_tgt.clone()),
                                    file: Some(other_file.clone()),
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
                                target: Some(ref_tgt.clone()),
                                file: Some(other_file.clone()),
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
            }
        }

        coverage_entries.push(TargetContractCoverage {
            contract: contract_name.clone(),
            defined_in: contract_defs.get(contract_name).map(|d| d.file.clone()),
            implementations,
            missing_targets,
        });
    }

    // 3. Walk all expressions for semantic `icon(...)`, `select(...)`, and `prefer(...)` parity.
    let target_set: BTreeSet<&str> = targets.iter().map(String::as_str).collect();
    for (file, doc) in documents {
        let doc_target = normalize_target_id(doc.effective_target());
        // If a file is target-specialized (e.g. `target swiftui`), only require keys for that
        // file's own target; if shared (`tokens.pc` / `any` / no target), require ALL configured targets!
        let required_for_file: Vec<String> = if doc.target.is_none() || doc_target == "any" {
            targets.clone()
        } else if target_set.contains(doc_target.as_str()) {
            vec![doc_target.clone()]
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
        contracts: coverage_entries,
        findings,
        error_count,
        warning_count,
    }
}

fn canonical_variant_signature(comp: &ComponentDecl) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, triggers } => {
                // Skip platform-specific trigger-only states (e.g. hover/press pseudo triggers)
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
                        let aliases: &[&str] = match tgt.as_str() {
                            "html" => &["html", "web", "react"],
                            "swiftui" => &["swiftui", "ios", "macos", "apple", "native"],
                            "compose" => &["compose", "android", "kotlin", "native"],
                            other => {
                                if !keys.contains(other) {
                                    findings.push(TargetParityFinding {
                                        severity: TargetParitySeverity::Error,
                                        code: "pc.target.missing_select_branch".into(),
                                        target: Some(other.to_string()),
                                        file: Some(file.to_string()),
                                        symbol: Some(symbol.to_string()),
                                        message: format!(
                                            "`select(...)` in `{symbol}` does not cover target `{other}` and has no `default:` fallback."
                                        ),
                                        hint: Some(format!(
                                            "Add `{other}: ...` or `default: ...` to `select(...)`."
                                        )),
                                    });
                                }
                                continue;
                            }
                        };
                        if !aliases.iter().any(|a| keys.contains(*a)) {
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
    use crate::parser::parse_document;

    #[test]
    fn detects_missing_target_impl_variant_drift_missing_icons_and_invalid_fallbacks() {
        let mut docs = BTreeMap::new();
        docs.insert(
            "contracts.pc".into(),
            parse_document(
                r#"
public type ActionButtonProps = {
  label: string
  disabled?: boolean
}
"#,
                "contracts.pc",
            )
            .unwrap(),
        );
        docs.insert(
            "web/button.pc".into(),
            parse_document(
                r#"
target html
import "../contracts.pc" as api
public component ActionButton implements api.ActionButtonProps {
  prop label: string = "Go"
  variant size = sm | md | lg
  render button root(type: "button") { text label }
}
"#,
                "web/button.pc",
            )
            .unwrap(),
        );
        docs.insert(
            "ios/button.pc".into(),
            parse_document(
                r#"
target swiftui
import "../contracts.pc" as api
public component ActionButton implements api.ActionButtonProps {
  prop label: string = "Go"
  variant size = sm | md
  render Button root { Text { text label } }
}
"#,
                "ios/button.pc",
            )
            .unwrap(),
        );
        docs.insert(
            "tokens.pc".into(),
            parse_document(
                r#"
public token launchIcon = icon(sf: "bolt.fill")
public token corner = select(html: 8px, swiftui: 10px)
"#,
                "tokens.pc",
            )
            .unwrap(),
        );

        let mut fallbacks = BTreeMap::new();
        fallbacks.insert("compose".to_string(), vec!["html".to_string()]);
        let report = check_multi_target_parity(
            &docs,
            &["html".into(), "swiftui".into(), "compose".into()],
            &fallbacks,
        );

        assert!(!report.ok);
        let codes: BTreeSet<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert!(codes.contains("pc.target.invalid_fallback_chain"), "{codes:?}");
        assert!(codes.contains("pc.target.missing_implementation"), "{codes:?}");
        assert!(codes.contains("pc.target.variant_drift"), "{codes:?}");
        assert!(codes.contains("pc.target.missing_material_icon"), "{codes:?}");
        assert!(codes.contains("pc.target.missing_select_branch"), "{codes:?}");
    }

    #[test]
    fn passes_cleanly_when_all_targets_implement_contract_icons_and_select_fallbacks() {
        let mut docs = BTreeMap::new();
        docs.insert(
            "contracts.pc".into(),
            parse_document(
                "public type ChipProps = {\n  label: string\n}\n",
                "contracts.pc",
            )
            .unwrap(),
        );
        docs.insert(
            "tokens.pc".into(),
            parse_document(
                r#"
public token starIcon = icon(sf: "star.fill", material: "star", lucide: "star")
public token radius = select(html: 8px, swiftui: 12px, default: 10px)
"#,
                "tokens.pc",
            )
            .unwrap(),
        );
        for (file, target, body) in [
            (
                "web/chip.pc",
                "html",
                "render span root { text label }",
            ),
            (
                "ios/chip.pc",
                "swiftui",
                "render Text root { text label }",
            ),
            (
                "android/chip.pc",
                "compose",
                "render Text root { text label }",
            ),
        ] {
            docs.insert(
                file.into(),
                parse_document(
                    &format!(
                        "target {target}\nimport \"../contracts.pc\" as api\npublic component Chip implements api.ChipProps {{\n  prop label: string = \"New\"\n  variant tone = neutral | accent\n  {body}\n}}\n"
                    ),
                    file,
                )
                .unwrap(),
            );
        }

        let report = check_multi_target_parity(
            &docs,
            &["html".into(), "swiftui".into(), "compose".into()],
            &BTreeMap::new(),
        );
        assert!(report.ok, "unexpected findings: {:?}", report.findings);
        assert_eq!(report.error_count, 0);
        assert_eq!(report.warning_count, 0);
        assert_eq!(report.contracts.len(), 1);
        assert!(report.contracts[0].missing_targets.is_empty());
    }
}
