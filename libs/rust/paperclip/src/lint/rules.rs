//! Target-agnostic Paperclip core lint rules:
//! - Altitude 1: Token discipline (`no-magic-*`, near-match hints, semantic category checks,
//!   duplicate/colliding tokens, off-scale bloat, incomplete theme variants, static WCAG AA contrast)
//! - Altitude 4: Organizational rules (`tokens-only-in`, `mixins-only-in`, `layer-import-violation`, `naming-convention`)
//! - Altitude 5: Component state & dead-code cleanliness (`contradictory-variant-combo`,
//!   `unstyled-variant-arm`, `duplicate-decl`, `redundant-variant-decl`, `empty-style-block`,
//!   `legacy-var-syntax`, `docco-invalid-bounds`, `invalid-frame-bounds`, `no-overlapping-frames`,
//!   `unused-*`, `shadowed-token`)

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::ast::*;
use crate::lint::color::{is_structural_color_keyword, parse_color_expr};
use crate::lint::config::{matches_any_glob, RuleCategory};
use crate::lint::index::{
    canonical_expr_str, canonical_prop_key, extract_px, DesignTokenKind, ResolvedStyleView,
};
use crate::lint::report::{DiagnosticSpan, LintFix};
use crate::lint::{LintContext, RawLintFinding};
use crate::semantic::PcGraph;
use crate::serialize::{format_expr, format_number};

#[derive(Debug, Default)]
pub struct TokenMetrics {
    pub total_color_usages: usize,
    pub tokenized_color_usages: usize,
    pub unique_raw_colors: BTreeSet<String>,
    pub total_spacing_usages: usize,
    pub tokenized_spacing_usages: usize,
    pub unique_raw_spacings: BTreeSet<String>,
    pub total_radius_usages: usize,
    pub tokenized_radius_usages: usize,
    pub unique_raw_radii: BTreeSet<String>,
    pub theme_coverage: BTreeMap<String, (usize, usize)>,
}

pub fn run_core_rules(
    ctx: &LintContext<'_>,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    run_token_file_and_architecture_rules(ctx, out, metrics);
    run_style_and_component_rules(ctx, out, metrics);
    run_canvas_frame_rules(ctx, out);
    run_global_style_audit(ctx, out);
    run_dead_code_rules(ctx, out);
}

fn run_global_style_audit(ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>) {
    fn audit_style(
        ctx: &LintContext<'_>,
        file: &str,
        st: &StyleBlock,
        on_regular_element: Option<&str>,
        out: &mut Vec<RawLintFinding>,
    ) {
        if let Some(ref gt) = st.global_target {
            let allowlist = &ctx.config.global_style_allowed_in;
            if !allowlist.is_empty() && !matches_any_glob(allowlist, file) {
                out.push(RawLintFinding {
                    rule_id: "style-global-escape",
                    category: RuleCategory::Architecture,
                    file: file.to_string(),
                    line: st.span.line,
                    col: st.span.col,
                    message: format!(
                        "`style global \"{gt}\"` is outside the project's allowed paths (`{}`).",
                        allowlist.join(", ")
                    ),
                    hint: Some(
                        "Move third-party/prose global style escapes into an allowed file or remove `style global`.".to_string(),
                    ),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            } else if let Some(tag) = on_regular_element {
                out.push(RawLintFinding {
                    rule_id: "style-global-escape",
                    category: RuleCategory::Architecture,
                    file: file.to_string(),
                    line: st.span.line,
                    col: st.span.col,
                    message: format!(
                        "`style global \"{gt}\"` on element `<{tag}>` pierces Paperclip encapsulation."
                    ),
                    hint: Some(
                        "Prefer styling Paperclip elements directly, or place `style global` inside a `slot` (for unowned slotted content) or an exported `public style` (for third-party widgets).".to_string(),
                    ),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
        for nested in &st.nested_styles {
            audit_style(ctx, file, nested, on_regular_element, out);
        }
    }

    fn walk_el(ctx: &LintContext<'_>, file: &str, el: &ElementNode, out: &mut Vec<RawLintFinding>) {
        for st in &el.styles {
            audit_style(ctx, file, st, Some(el.tag.as_str()), out);
        }
        for ov in &el.overrides {
            for st in &ov.styles {
                audit_style(ctx, file, st, Some(el.tag.as_str()), out);
            }
        }
        for ch in &el.children {
            match ch {
                ChildNode::Element(cel) => walk_el(ctx, file, cel, out),
                ChildNode::Slot { styles, children, .. } => {
                    for st in styles {
                        audit_style(ctx, file, st, None, out);
                    }
                    for nested in children {
                        if let ChildNode::Element(nel) = nested {
                            walk_el(ctx, file, nel, out);
                        }
                    }
                }
                ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(nel) = nested {
                            walk_el(ctx, file, nel, out);
                        }
                    }
                }
                ChildNode::Text { styles, .. } => {
                    for st in styles {
                        audit_style(ctx, file, st, Some("text"), out);
                    }
                }
            }
        }
    }

    fn walk_ns(ctx: &LintContext<'_>, file: &str, ns: &NamespaceDecl, out: &mut Vec<RawLintFinding>) {
        for st in &ns.styles {
            audit_style(ctx, file, st, None, out);
        }
        for sub in &ns.namespaces {
            walk_ns(ctx, file, sub, out);
        }
    }

    for (file, doc) in &ctx.graph.documents {
        for st in &doc.styles {
            audit_style(ctx, file, st, None, out);
        }
        for ns in &doc.namespaces {
            walk_ns(ctx, file, ns, out);
        }
        for comp in &doc.components {
            if let Some(ref render) = comp.render {
                walk_el(ctx, file, render, out);
            }
        }
        for frame in &doc.frames {
            walk_el(ctx, file, frame, out);
        }
    }
}

// ── Altitude 1 & 4: Token file integrity, theme completeness, placement, layers ──

fn run_token_file_and_architecture_rules(
    ctx: &LintContext<'_>,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    let graph = ctx.graph;
    let tokens = ctx.tokens;
    let cfg = ctx.config;

    // 1. Placement rules (`tokens-only-in`, `mixins-only-in`), `naming-convention`, `shadowed-token`, `layer-import-violation`.
    for (file, doc) in &graph.documents {
        // Layer import walls.
        if !cfg.layers.is_empty() {
            if let Some(src_layer) = cfg.layers.iter().find(|l| matches_any_glob(&l.paths, file)) {
                for imp in &doc.imports {
                    if let Some((target_file, _)) = graph.resolve_import_doc(file, &imp.namespace) {
                        if let Some(dst_layer) = cfg
                            .layers
                            .iter()
                            .find(|l| matches_any_glob(&l.paths, &target_file))
                        {
                            if src_layer.name != dst_layer.name
                                && !src_layer.can_import.contains(&dst_layer.name)
                            {
                                out.push(RawLintFinding {
                                    rule_id: "layer-import-violation",
                                    category: RuleCategory::Architecture,
                                    file: file.clone(),
                                    line: imp.span.line,
                                    col: imp.span.col,
                                    message: format!(
                                        "Layer `{}` cannot import `{}` (layer `{}`).",
                                        src_layer.name, target_file, dst_layer.name
                                    ),
                                    hint: Some(if src_layer.can_import.is_empty() {
                                        format!("Layer `{}` is a leaf layer and cannot import other layers.", src_layer.name)
                                    } else {
                                        format!(
                                            "Layer `{}` may only import layers: {}.",
                                            src_layer.name,
                                            src_layer.can_import.join(", ")
                                        )
                                    }),
                                    related: Vec::new(),
                                    fix: None,
                                    fix_context: Some(json!({
                                        "sourceLayer": src_layer.name,
                                        "targetLayer": dst_layer.name,
                                        "allowedLayers": src_layer.can_import,
                                    })),
                                });
                            }
                        }
                    }
                }
            }
        }

        // `tokens-only-in`: enforce token placement when workspace has a token home.
        if !tokens.token_homes.is_empty() && !doc.tokens.is_empty() {
            let allowed = tokens.token_homes.iter().any(|h| h == file)
                || matches_any_glob(&tokens.token_homes, file);
            if !allowed {
                let homes_display = tokens.token_homes.join(", ");
                for tok in &doc.tokens {
                    out.push(RawLintFinding {
                        rule_id: "tokens-only-in",
                        category: RuleCategory::Architecture,
                        file: file.clone(),
                        line: tok.span.line,
                        col: tok.span.col,
                        message: format!(
                            "Token `{}` declared in `{file}`; tokens must live in `{homes_display}`.",
                            tok.name
                        ),
                        hint: Some(format!(
                            "Move `public token {} = {}` to `{}` and reference it via import.",
                            tok.name,
                            format_expr(&tok.value),
                            tokens.token_homes[0]
                        )),
                        related: Vec::new(),
                        fix: None,
                        fix_context: Some(json!({
                            "tokenName": tok.name,
                            "tokenHomes": tokens.token_homes,
                            "requiredVariants": tokens.theme_variants,
                        })),
                    });
                }
            }
        }

        // `mixins-only-in` when configured.
        if !cfg.mixins_only_in.is_empty() && !matches_any_glob(&cfg.mixins_only_in, file) {
            for st in &doc.styles {
                if st.is_public {
                    let name = st.name.as_deref().unwrap_or("<anonymous>");
                    out.push(RawLintFinding {
                        rule_id: "mixins-only-in",
                        category: RuleCategory::Architecture,
                        file: file.clone(),
                        line: st.span.line,
                        col: st.span.col,
                        message: format!(
                            "Public style mixin `{name}` declared in `{file}`; public mixins must live in `{}`.",
                            cfg.mixins_only_in.join(", ")
                        ),
                        hint: Some(format!(
                            "Move `public style {name}` to `{}` and import it here.",
                            cfg.mixins_only_in[0]
                        )),
                        related: Vec::new(),
                        fix: None,
                        fix_context: Some(json!({
                            "mixinName": name,
                            "mixinHomes": cfg.mixins_only_in,
                        })),
                    });
                }
            }
        }

        // `shadowed-token`: local token sharing name with an imported public token.
        let mut imported_names: BTreeMap<String, String> = BTreeMap::new();
        for imp in &doc.imports {
            if let Some((_, imp_doc)) = graph.resolve_import_doc(file, &imp.namespace) {
                for itok in &imp_doc.tokens {
                    if itok.is_public {
                        imported_names
                            .entry(itok.name.clone())
                            .or_insert_with(|| format!("{}.{}", imp.namespace, itok.name));
                    }
                }
            }
        }
        for tok in &doc.tokens {
            if let Some(imp_ref) = imported_names.get(&tok.name) {
                out.push(RawLintFinding {
                    rule_id: "shadowed-token",
                    category: RuleCategory::DeadCode,
                    file: file.clone(),
                    line: tok.span.line,
                    col: tok.span.col,
                    message: format!(
                        "Local token `{}` shadows imported token `{imp_ref}`.",
                        tok.name
                    ),
                    hint: Some(format!("Reuse `{imp_ref}` or give the local token a distinct name.")),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }

        // `naming-convention`: PascalCase components, camelCase tokens/mixins.
        for comp in &doc.components {
            if !comp.name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                out.push(RawLintFinding {
                    rule_id: "naming-convention",
                    category: RuleCategory::Architecture,
                    file: file.clone(),
                    line: comp.span.line,
                    col: comp.span.col,
                    message: format!("Component `{}` should use PascalCase.", comp.name),
                    hint: Some("Start component names with an uppercase ASCII letter.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
        for tok in &doc.tokens {
            if tok.name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                || tok.name.contains('-')
            {
                out.push(RawLintFinding {
                    rule_id: "naming-convention",
                    category: RuleCategory::Architecture,
                    file: file.clone(),
                    line: tok.span.line,
                    col: tok.span.col,
                    message: format!("Token `{}` should use camelCase.", tok.name),
                    hint: Some("Start token names with a lowercase letter and avoid hyphens.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
        for st in &doc.styles {
            if let Some(ref name) = st.name {
                if name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                    out.push(RawLintFinding {
                        rule_id: "naming-convention",
                        category: RuleCategory::Architecture,
                        file: file.clone(),
                        line: st.span.line,
                        col: st.span.col,
                        message: format!("Style mixin `{name}` should use camelCase."),
                        hint: Some("Start style mixin names with a lowercase letter.".to_string()),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
    }

    // 2. `duplicate-token` & `near-duplicate-token` & `off-scale-token` inside each token file.
    let de_threshold = cfg.color_distance_threshold as f64;
    let mut by_file: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (idx, t) in tokens.tokens.iter().enumerate() {
        by_file.entry(t.file.as_str()).or_default().push(idx);
    }

    for indices in by_file.values() {
        for a_pos in 0..indices.len() {
            let a = &tokens.tokens[indices[a_pos]];
            // `off-scale-token`: explicit spacing scale check.
            if !cfg.spacing_scale.is_empty() && a.kind == DesignTokenKind::Spacing && !a.is_alias {
                if let Some(px) = a.px_value {
                    if px > 1.0
                        && !cfg
                            .spacing_scale
                            .iter()
                            .any(|&s| ((s as f64) - px).abs() < 0.05)
                    {
                        out.push(RawLintFinding {
                            rule_id: "off-scale-token",
                            category: RuleCategory::Tokens,
                            file: a.file.clone(),
                            line: a.span.line,
                            col: a.span.col,
                            message: format!(
                                "Spacing token `{}` ({}px) is outside configured spacing scale {:?}.",
                                a.name,
                                format_number(px),
                                cfg.spacing_scale
                            ),
                            hint: Some("Snap to the project's spacing scale or update `spacing_scale` in `dotwork.toml`.".to_string()),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
            }

            if a.is_alias {
                continue;
            }
            for b_pos in (a_pos + 1)..indices.len() {
                let b = &tokens.tokens[indices[b_pos]];
                if b.is_alias || a.kind != b.kind {
                    continue;
                }
                // Respect intentional variant divergence!
                if a.variant_values != b.variant_values {
                    continue;
                }
                if a.canonical_value == b.canonical_value
                    && !matches!(a.kind, DesignTokenKind::Other)
                {
                    out.push(RawLintFinding {
                        rule_id: "duplicate-token",
                        category: RuleCategory::Tokens,
                        file: b.file.clone(),
                        line: b.span.line,
                        col: b.span.col,
                        message: format!(
                            "Token `{}` duplicates `{}` with identical value `{}` across all variants.",
                            b.name, a.name, b.canonical_value
                        ),
                        hint: Some(format!(
                            "Reuse `{}` directly or make `{}` an explicit semantic alias (`token {} = {}`).",
                            a.name, b.name, b.name, a.name
                        )),
                        related: vec![DiagnosticSpan {
                            file: a.file.clone(),
                            line: a.span.line,
                            col: a.span.col,
                            label: format!("first declared as `{}`", a.name),
                        }],
                        fix: None,
                        fix_context: Some(json!({
                            "existingToken": a.name,
                            "duplicateToken": b.name,
                            "value": b.canonical_value,
                        })),
                    });
                } else if a.kind == DesignTokenKind::Color {
                    if let (Some(ca), Some(cb)) = (a.rgba, b.rgba) {
                        let de = ca.delta_e(cb);
                        if de > 0.01 && de <= de_threshold {
                            out.push(RawLintFinding {
                                rule_id: "near-duplicate-token",
                                category: RuleCategory::Tokens,
                                file: b.file.clone(),
                                line: b.span.line,
                                col: b.span.col,
                                message: format!(
                                    "Color token `{}` (`{}`) is perceptually almost identical to `{}` (`{}`, ΔE {:.1}).",
                                    b.name, b.canonical_value, a.name, a.canonical_value, de
                                ),
                                hint: Some(format!(
                                    "Consolidate onto `{}` or alias it if they represent the same color role.",
                                    a.name
                                )),
                                related: vec![DiagnosticSpan {
                                    file: a.file.clone(),
                                    line: a.span.line,
                                    col: a.span.col,
                                    label: format!("similar token `{}`", a.name),
                                }],
                                fix: None,
                                fix_context: None,
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. `incomplete-theme-variant` + `missing-variant-intersection`:
    //    Check color theme coverage (excluding auto-updating derived `color-mix`/`tint` tokens)
    //    and flag cross-axis token conflicts missing an explicit `a + b` intersection.
    let is_derived_color_expr = |expr: &Expr| -> bool {
        match expr {
            Expr::FunctionCall { name, .. } => matches!(
                name.to_ascii_lowercase().as_str(),
                "color-mix" | "tint" | "darken" | "mix" | "lerp"
            ),
            Expr::Reference(_) | Expr::Var(_) => true,
            _ => false,
        }
    };
    for (file, doc) in &graph.documents {
        if doc.token_variants.is_empty() || doc.tokens.is_empty() {
            continue;
        }
        let color_tokens: Vec<&TokenDecl> = doc
            .tokens
            .iter()
            .filter(|t| {
                if is_derived_color_expr(&t.value) {
                    return false;
                }
                if let Some(&ti) = tokens.by_key.get(&(file.clone(), t.name.clone())) {
                    tokens.tokens[ti].kind == DesignTokenKind::Color
                } else {
                    false
                }
            })
            .collect();
        if color_tokens.is_empty() {
            continue;
        }

        // Index single-axis and 2-axis `token variant` overrides in this document.
        let mut single_axis_overrides: BTreeMap<(String, String), (BTreeSet<String>, Span)> =
            BTreeMap::new();
        let mut pair_axis_overrides: BTreeMap<((String, String), (String, String)), BTreeSet<String>> =
            BTreeMap::new();
        let mut legacy_boolean_blocks: Vec<(String, &TokenVariantBlock)> = Vec::new();

        for tv in &doc.token_variants {
            for combo in &tv.variant_combos {
                if combo.len() == 1 {
                    if let Some((_, _, dv, Some(st))) =
                        graph.resolve_doc_variant_state(file, &combo[0])
                    {
                        let entry = single_axis_overrides
                            .entry((dv.name.clone(), st))
                            .or_insert_with(|| (BTreeSet::new(), tv.span));
                        for ov in &tv.overrides {
                            entry.0.insert(ov.target.display());
                        }
                    } else if let Some(vname) = combo.first().map(RefPath::display) {
                        legacy_boolean_blocks.push((vname, tv));
                    }
                } else if combo.len() == 2 {
                    if let (
                        Some((_, _, dv_a, Some(st_a))),
                        Some((_, _, dv_b, Some(st_b))),
                    ) = (
                        graph.resolve_doc_variant_state(file, &combo[0]),
                        graph.resolve_doc_variant_state(file, &combo[1]),
                    ) {
                        let mut k1 = (dv_a.name.clone(), st_a);
                        let mut k2 = (dv_b.name.clone(), st_b);
                        if k1 > k2 {
                            std::mem::swap(&mut k1, &mut k2);
                        }
                        let set = pair_axis_overrides.entry((k1, k2)).or_default();
                        for ov in &tv.overrides {
                            set.insert(ov.target.display());
                        }
                    }
                }
            }
        }

        // 3a. Exclusive axis coverage audit (majority-sibling for multi-state axes, full palette for 2-state polarity).
        for dv in &doc.variants {
            if !dv.is_exclusive() {
                continue;
            }
            let default_st = dv.default_state().unwrap_or("");
            let non_default: Vec<&String> = dv
                .states
                .iter()
                .filter(|s| s.as_str() != default_st)
                .collect();
            if non_default.is_empty() {
                continue;
            }
            if non_default.len() == 1 {
                // 2-state axis (e.g. `scheme = light | dark`): audit against all primitive color tokens
                // if the non-default state overrides >= 2 primitive colors.
                let st = non_default[0];
                if let Some((overridden, tv_span)) =
                    single_axis_overrides.get(&(dv.name.clone(), st.clone()))
                {
                    let covered_colors = color_tokens
                        .iter()
                        .filter(|t| overridden.contains(&t.name))
                        .count();
                    if covered_colors >= 2 {
                        let vlabel = format!("{}.{st}", dv.name);
                        metrics
                            .theme_coverage
                            .insert(vlabel.clone(), (covered_colors, color_tokens.len()));
                        for tok in &color_tokens {
                            if !overridden.contains(&tok.name) {
                                out.push(RawLintFinding {
                                    rule_id: "incomplete-theme-variant",
                                    category: RuleCategory::Tokens,
                                    file: file.clone(),
                                    line: tok.span.line,
                                    col: tok.span.col,
                                    message: format!(
                                        "Color token `{}` has no override in `token variant {vlabel}` ({covered_colors}/{} covered).",
                                        tok.name,
                                        color_tokens.len()
                                    ),
                                    hint: Some(format!(
                                        "Add `{}: <{vlabel}-color>` inside `token variant {vlabel} {{ ... }}`.",
                                        tok.name
                                    )),
                                    related: vec![DiagnosticSpan {
                                        file: file.clone(),
                                        line: tv_span.line,
                                        col: tv_span.col,
                                        label: format!("`token variant {vlabel}` block"),
                                    }],
                                    fix: None,
                                    fix_context: Some(json!({
                                        "tokenName": tok.name,
                                        "missingVariant": vlabel,
                                        "variantBlockLine": tv_span.line,
                                    })),
                                });
                            }
                        }
                    }
                }
            } else {
                // Multi-state axis (>= 2 non-default states, e.g. `page`, `accent`):
                // Compute primitive color tokens overridden by >= 50% of active non-default siblings.
                let active_states: Vec<(&String, &BTreeSet<String>, Span)> = non_default
                    .iter()
                    .filter_map(|st| {
                        single_axis_overrides
                            .get(&(dv.name.clone(), (*st).clone()))
                            .map(|(set, sp)| (*st, set, *sp))
                    })
                    .collect();
                if active_states.len() >= 2 {
                    let majority = active_states.len().div_ceil(2);
                    let mut token_counts: BTreeMap<&str, usize> = BTreeMap::new();
                    for (_, set, _) in &active_states {
                        for tok in &color_tokens {
                            if set.contains(&tok.name) {
                                *token_counts.entry(tok.name.as_str()).or_insert(0) += 1;
                            }
                        }
                    }
                    let expected_tokens: Vec<&TokenDecl> = color_tokens
                        .iter()
                        .copied()
                        .filter(|t| token_counts.get(t.name.as_str()).copied().unwrap_or(0) >= majority)
                        .collect();
                    for (st, overridden, tv_span) in &active_states {
                        let vlabel = format!("{}.{st}", dv.name);
                        let covered = expected_tokens
                            .iter()
                            .filter(|t| overridden.contains(&t.name))
                            .count();
                        metrics
                            .theme_coverage
                            .insert(vlabel.clone(), (covered, expected_tokens.len()));
                        for tok in &expected_tokens {
                            if !overridden.contains(&tok.name) {
                                out.push(RawLintFinding {
                                    rule_id: "incomplete-theme-variant",
                                    category: RuleCategory::Tokens,
                                    file: file.clone(),
                                    line: tv_span.line,
                                    col: tv_span.col,
                                    message: format!(
                                        "Color token `{}` is overridden in sibling `{}.*` states but missing in `token variant {vlabel}`.",
                                        tok.name, dv.name
                                    ),
                                    hint: Some(format!(
                                        "Add `{}: <{vlabel}-color>` inside `token variant {vlabel} {{ ... }}`.",
                                        tok.name
                                    )),
                                    related: vec![DiagnosticSpan {
                                        file: file.clone(),
                                        line: tok.span.line,
                                        col: tok.span.col,
                                        label: format!("base token `{}`", tok.name),
                                    }],
                                    fix: None,
                                    fix_context: Some(json!({
                                        "tokenName": tok.name,
                                        "missingVariant": vlabel,
                                        "variantBlockLine": tv_span.line,
                                    })),
                                });
                            }
                        }
                    }
                }
            }
        }

        // 3b. `missing-variant-intersection`: if two distinct exclusive axes both override the
        //     same primitive token `tok`, warn when their `a + b` intersection block is missing!
        let single_keys: Vec<(&(String, String), &(BTreeSet<String>, Span))> =
            single_axis_overrides.iter().collect();
        for i in 0..single_keys.len() {
            for j in (i + 1)..single_keys.len() {
                let ((ax_a, st_a), (ov_a, sp_a)) = single_keys[i];
                let ((ax_b, st_b), (ov_b, sp_b)) = single_keys[j];
                if ax_a == ax_b {
                    continue;
                }
                let mut k1 = (ax_a.clone(), st_a.clone());
                let mut k2 = (ax_b.clone(), st_b.clone());
                if k1 > k2 {
                    std::mem::swap(&mut k1, &mut k2);
                }
                let pair_ov = pair_axis_overrides.get(&(k1, k2));
                for tok in ov_a.intersection(ov_b) {
                    if pair_ov.is_some_and(|p| p.contains(tok)) {
                        continue;
                    }
                    out.push(RawLintFinding {
                        rule_id: "missing-variant-intersection",
                        category: RuleCategory::Tokens,
                        file: file.clone(),
                        line: sp_b.line,
                        col: sp_b.col,
                        message: format!(
                            "Both `{ax_a}.{st_a}` and `{ax_b}.{st_b}` override `{tok}` without a `token variant {ax_a}.{st_a} + {ax_b}.{st_b}` intersection."
                        ),
                        hint: Some(format!(
                            "Add `token variant {ax_a}.{st_a} + {ax_b}.{st_b} {{ {tok}: ... }}` to resolve the cross-axis overlap deterministically."
                        )),
                        related: vec![DiagnosticSpan {
                            file: file.clone(),
                            line: sp_a.line,
                            col: sp_a.col,
                            label: format!("conflicting override in `{ax_a}.{st_a}`"),
                        }],
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }

        // 3c. Legacy flat boolean theme variants (preserved for 100% backwards compatibility).
        for (vname, tv) in legacy_boolean_blocks {
            let overridden: BTreeSet<String> =
                tv.overrides.iter().map(|o| o.target.display()).collect();
            let covered_colors = color_tokens
                .iter()
                .filter(|t| overridden.contains(&t.name))
                .count();
            if covered_colors < 2 {
                continue;
            }
            let vname_lower = vname
                .rsplit('.')
                .next()
                .unwrap_or(&vname)
                .to_ascii_lowercase();
            let is_full_polarity_theme = matches!(
                vname_lower.as_str(),
                "dark" | "light" | "dim" | "amoled" | "highcontrast" | "high_contrast" | "high-contrast"
            );
            if !is_full_polarity_theme && covered_colors * 2 < color_tokens.len() {
                continue;
            }
            metrics
                .theme_coverage
                .insert(vname.to_string(), (covered_colors, color_tokens.len()));
            for tok in &color_tokens {
                if !overridden.contains(&tok.name) {
                    out.push(RawLintFinding {
                        rule_id: "incomplete-theme-variant",
                        category: RuleCategory::Tokens,
                        file: file.clone(),
                        line: tok.span.line,
                        col: tok.span.col,
                        message: format!(
                            "Color token `{}` has no override in `token variant {vname}` ({covered_colors}/{} covered).",
                            tok.name,
                            color_tokens.len()
                        ),
                        hint: Some(format!(
                            "Add `{}: <{vname}-color>` inside `token variant {vname} {{ ... }}`.",
                            tok.name
                        )),
                        related: vec![DiagnosticSpan {
                            file: file.clone(),
                            line: tv.span.line,
                            col: tv.span.col,
                            label: format!("`token variant {vname}` block"),
                        }],
                        fix: None,
                        fix_context: Some(json!({
                            "tokenName": tok.name,
                            "missingVariant": vname,
                            "variantBlockLine": tv.span.line,
                        })),
                    });
                }
            }
        }
    }
}

// ── Altitude 1 & 5: Styles, Magic Values, Static WCAG Contrast, Component State ──

fn run_style_and_component_rules(
    ctx: &LintContext<'_>,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    let graph = ctx.graph;

    for (file, doc) in &graph.documents {
        let is_token_file = matches!(doc.classify_kind(), PcFileKind::TokenFile);

        // Top-level mixins
        for st in &doc.styles {
            check_style_block(ctx, file, st, None, out, metrics);
        }

        // Components
        for comp in &doc.components {
            check_component_state(ctx, file, comp, out);
            if let Some(ref render) = comp.render {
                check_element_recursive(ctx, file, Some(comp), render, None, out, metrics);
            }
        }

        // Top-level frames (skip token files)
        if !is_token_file {
            for frame in &doc.frames {
                check_element_recursive(ctx, file, None, frame, None, out, metrics);
            }
        }
    }
}

fn check_component_state(
    ctx: &LintContext<'_>,
    file: &str,
    comp: &ComponentDecl,
    out: &mut Vec<RawLintFinding>,
) {
    // 1. Docco `@min` / `@max` bounds & default checks on props.
    for (_, prop) in comp.all_props() {
        if let Some(ref doc) = prop.doc {
            let min = doc.number_annotation("min");
            let max = doc.number_annotation("max");
            if let (Some(lo), Some(hi)) = (min, max) {
                if lo >= hi {
                    out.push(RawLintFinding {
                        rule_id: "docco-invalid-bounds",
                        category: RuleCategory::State,
                        file: file.to_string(),
                        line: prop.span.line,
                        col: prop.span.col,
                        message: format!(
                            "Prop `{}` has invalid docco range: `@min({lo})` >= `@max({hi})`.",
                            prop.name
                        ),
                        hint: Some("Ensure `@min` is strictly less than `@max`.".to_string()),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                } else if let Some(def) = prop.default.as_ref().and_then(Expr::as_f64) {
                    if def < lo || def > hi {
                        out.push(RawLintFinding {
                            rule_id: "docco-invalid-bounds",
                            category: RuleCategory::State,
                            file: file.to_string(),
                            line: prop.span.line,
                            col: prop.span.col,
                            message: format!(
                                "Prop `{}` default `{def}` falls outside docco range `[{lo}, {hi}]`.",
                                prop.name
                            ),
                            hint: Some(format!("Adjust default or `@min`/`@max` on `{}`.", prop.name)),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
            }
            if doc.string_annotation("control").as_deref() == Some("slider")
                && (min.is_none() || max.is_none())
                && doc.range_annotation("range").is_none()
            {
                out.push(RawLintFinding {
                    rule_id: "docco-invalid-bounds",
                    category: RuleCategory::State,
                    file: file.to_string(),
                    line: prop.span.line,
                    col: prop.span.col,
                    message: format!(
                        "Slider prop `{}` is missing `@min`/`@max` (or `@range`) bounds.",
                        prop.name
                    ),
                    hint: Some("Add `@min(...)` and `@max(...)` so Studio's Inspector renders a bounded slider.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }

    // 2. Collect exclusive variant groups (`state -> group_name`) and all referenced variant names.
    let mut exclusive_state_to_group: BTreeMap<String, String> = BTreeMap::new();
    for v in &comp.variants {
        if let VariantKind::Exclusive { group, states, .. } = &v.kind {
            for st in states {
                exclusive_state_to_group.insert(st.clone(), group.clone());
            }
        }
    }

    let mut used_variants: BTreeSet<String> = BTreeSet::new();
    for tr in &comp.transitions {
        used_variants.insert(tr.from.clone());
        used_variants.insert(tr.to.clone());
        for s in &tr.stops {
            used_variants.insert(s.state.clone());
        }
    }
    for bl in &comp.blends {
        for s in &bl.stops {
            used_variants.insert(s.state.clone());
        }
    }
    if let Some(ref render) = comp.render {
        collect_variant_refs_in_el(
            render,
            file,
            &exclusive_state_to_group,
            &mut used_variants,
            out,
        );
    }

    // 3. Check `unstyled-variant-arm` and `unused-variant`.
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                if !used_variants.contains(name) {
                    out.push(RawLintFinding {
                        rule_id: "unused-variant",
                        category: RuleCategory::DeadCode,
                        file: file.to_string(),
                        line: v.span.line,
                        col: v.span.col,
                        message: format!(
                            "Variant `{name}` on `{}` is never referenced in any `style variant`, `transition`, or `blend`.",
                            comp.name
                        ),
                        hint: Some(format!("Style `style variant {name} {{ ... }}` or remove unused variant `{name}`.")),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
            VariantKind::Exclusive {
                group,
                states,
                initial,
                ..
            } => {
                for st in states {
                    if st == initial {
                        continue; // Default arm uses base style.
                    }
                    if !used_variants.contains(st)
                        && !used_variants.contains(&format!("{group}.{st}"))
                    {
                        out.push(RawLintFinding {
                            rule_id: "unstyled-variant-arm",
                            category: RuleCategory::State,
                            file: file.to_string(),
                            line: v.span.line,
                            col: v.span.col,
                            message: format!(
                                "Exclusive variant arm `{st}` of `{group}` on `{}` is never styled or transitioned.",
                                comp.name
                            ),
                            hint: Some(format!("Add `style variant {st} {{ ... }}` or remove unused state `{st}` from `{group}`.")),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
            }
        }
    }

    let _ = ctx;
}

fn collect_variant_refs_in_el(
    el: &ElementNode,
    file: &str,
    exclusive_map: &BTreeMap<String, String>,
    used: &mut BTreeSet<String>,
    out: &mut Vec<RawLintFinding>,
) {
    for st in &el.styles {
        for combo in &st.variant_combos {
            let mut seen_groups: BTreeMap<&str, &str> = BTreeMap::new();
            for name in combo {
                used.insert(name.clone());
                if let Some(group) = exclusive_map.get(name) {
                    if let Some(prev_state) = seen_groups.insert(group.as_str(), name.as_str()) {
                        if prev_state != name.as_str() {
                            out.push(RawLintFinding {
                                rule_id: "contradictory-variant-combo",
                                category: RuleCategory::State,
                                file: file.to_string(),
                                line: st.span.line,
                                col: st.span.col,
                                message: format!(
                                    "Impossible variant combination `{prev_state} + {name}`: both belong to mutually exclusive variant `{group}`."
                                ),
                                hint: Some(format!(
                                    "Use `,` (OR) instead of `+` (AND), e.g. `style variant {prev_state}, {name}`."
                                )),
                                related: Vec::new(),
                                fix: None,
                                fix_context: None,
                            });
                        }
                    }
                }
            }
        }
    }
    for ov in &el.overrides {
        for v in &ov.variants {
            used.insert(v.clone());
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => {
                collect_variant_refs_in_el(cel, file, exclusive_map, used, out);
            }
            ChildNode::Slot { styles, children, .. } => {
                for st in styles {
                    for combo in &st.variant_combos {
                        let mut seen_groups: BTreeMap<&str, &str> = BTreeMap::new();
                        for name in combo {
                            used.insert(name.clone());
                            if let Some(group) = exclusive_map.get(name) {
                                if let Some(prev_state) =
                                    seen_groups.insert(group.as_str(), name.as_str())
                                {
                                    if prev_state != name.as_str() {
                                        out.push(RawLintFinding {
                                            rule_id: "contradictory-variant-combo",
                                            category: RuleCategory::State,
                                            file: file.to_string(),
                                            line: st.span.line,
                                            col: st.span.col,
                                            message: format!(
                                                "Impossible variant combination `{prev_state} + {name}`: both belong to mutually exclusive variant `{group}`."
                                            ),
                                            hint: Some(format!(
                                                "Use `,` (OR) instead of `+` (AND), e.g. `style variant {prev_state}, {name}`."
                                            )),
                                            related: Vec::new(),
                                            fix: None,
                                            fix_context: None,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_variant_refs_in_el(nel, file, exclusive_map, used, out);
                    }
                }
            }
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_variant_refs_in_el(nel, file, exclusive_map, used, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn check_element_recursive(
    ctx: &LintContext<'_>,
    file: &str,
    comp: Option<&ComponentDecl>,
    el: &ElementNode,
    inherited_bg: Option<(&str, &Expr)>,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    let base_view = ResolvedStyleView::from_element_base(ctx.graph, file, el);

    // Build set of blend/transition states so empty pose markers aren't flagged by `empty-style-block`.
    let mut motion_states: BTreeSet<&str> = BTreeSet::new();
    if let Some(c) = comp {
        for tr in &c.transitions {
            motion_states.insert(tr.from.as_str());
            motion_states.insert(tr.to.as_str());
            for s in &tr.stops {
                motion_states.insert(s.state.as_str());
            }
        }
        for bl in &c.blends {
            for s in &bl.stops {
                motion_states.insert(s.state.as_str());
            }
        }
    }

    for st in &el.styles {
        let is_motion_marker = st
            .variant_combos
            .iter()
            .any(|c| c.iter().any(|s| motion_states.contains(s.as_str())));
        check_style_block(
            ctx,
            file,
            st,
            if st.is_base() { None } else { Some(&base_view) },
            out,
            metrics,
        );
        if st.declarations.is_empty()
            && st.extends.is_empty()
            && st.nested_styles.is_empty()
            && !is_motion_marker
        {
            out.push(RawLintFinding {
                rule_id: "empty-style-block",
                category: RuleCategory::State,
                file: file.to_string(),
                line: st.span.line,
                col: st.span.col,
                message: "Empty `style` block has no declarations and extends no mixins.".to_string(),
                hint: Some("Remove the empty `style` block or add declarations.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // Static WCAG AA contrast check across base AND declared theme variants!
    if ctx.config.check_wcag_contrast {
        check_static_wcag_contrast(ctx, file, &base_view, inherited_bg, out);
    }

    // Propagate opaque/known background down to children for inherited contrast checks.
    let next_bg = base_view
        .get("background")
        .or_else(|| base_view.get("background-color"))
        .map(|(owner, _, expr, _, _)| (owner.as_str(), expr))
        .or(inherited_bg);

    for ov in &el.overrides {
        for st in &ov.styles {
            check_style_block(ctx, file, st, None, out, metrics);
        }
    }

    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => {
                check_element_recursive(ctx, file, comp, cel, next_bg, out, metrics);
            }
            ChildNode::Text { styles, .. } => {
                for st in styles {
                    check_style_block(ctx, file, st, None, out, metrics);
                }
            }
            ChildNode::Slot {
                name: slot_name,
                styles,
                children,
                ..
            } => {
                for st in styles {
                    check_style_block(ctx, file, st, None, out, metrics);
                    if st.declarations.is_empty() && st.extends.is_empty() {
                        out.push(RawLintFinding {
                            rule_id: "empty-style-block",
                            category: RuleCategory::State,
                            file: file.to_string(),
                            line: st.span.line,
                            col: st.span.col,
                            message: "Empty `style` block has no declarations and extends no mixins.".to_string(),
                            hint: Some("Remove the empty `style` block or add declarations.".to_string()),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                    // Ambient `slot { style { ... } }` carries inherited/environment properties
                    // (typography, color, accentColor). Box/layout properties belong on the slot's
                    // enclosing element (or an explicit `style global "<target>"`).
                    if st.global_target.is_none() {
                        for decl in &st.declarations {
                            let canon = canonical_prop_key(&decl.name);
                            if is_non_ambient_slot_prop(&canon) {
                                out.push(RawLintFinding {
                                    rule_id: "slot-non-ambient-style",
                                    category: RuleCategory::Architecture,
                                    file: file.to_string(),
                                    line: decl.span.line,
                                    col: decl.span.col,
                                    message: format!(
                                        "Box/layout property `{}` inside ambient `slot {slot_name} {{ style {{ ... }} }}` is not inherited across platforms.",
                                        decl.name
                                    ),
                                    hint: Some(format!(
                                        "Move `{}` to the element enclosing `slot {slot_name}` (slots are insertion boundaries, not layout boxes; keep ambient typography/color inside `slot {{ style }}`).",
                                        decl.name
                                    )),
                                    related: Vec::new(),
                                    fix: None,
                                    fix_context: None,
                                });
                            }
                        }
                    }
                }
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        check_element_recursive(ctx, file, comp, nel, next_bg, out, metrics);
                    }
                }
            }
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        check_element_recursive(ctx, file, comp, nel, next_bg, out, metrics);
                    }
                }
            }
        }
    }
}

fn check_static_wcag_contrast(
    ctx: &LintContext<'_>,
    file: &str,
    base_view: &ResolvedStyleView,
    inherited_bg: Option<(&str, &Expr)>,
    out: &mut Vec<RawLintFinding>,
) {
    let Some((fg_owner, _, fg_expr, fg_span, _)) = base_view.get("color") else {
        return;
    };
    let bg_pair = base_view
        .get("background")
        .or_else(|| base_view.get("background-color"))
        .map(|(o, _, e, _, _)| (o.as_str(), e))
        .or(inherited_bg);
    let Some((bg_owner, bg_expr)) = bg_pair else {
        return;
    };

    // Determine large-text threshold (WCAG AA: 3.0 for >= 18px or >= 14px bold, else 4.5).
    let font_px = base_view
        .get("font-size")
        .and_then(|(o, _, e, _, _)| extract_px(&ctx.graph.resolve_expr(o, e)))
        .or_else(|| {
            base_view.get("font").and_then(|(o, _, e, _, _)| {
                if let Expr::Map(entries) = e {
                    entries
                        .iter()
                        .find(|(k, _)| k == "size")
                        .and_then(|(_, v)| extract_px(&ctx.graph.resolve_expr(o, v)))
                } else {
                    None
                }
            })
        });
    let min_ratio = if font_px.is_some_and(|px| px >= 18.0) {
        3.0
    } else {
        4.5
    };

    let mut variants_to_check: Vec<Option<&str>> = vec![None];
    for v in &ctx.tokens.theme_variants {
        variants_to_check.push(Some(v.as_str()));
    }

    for var_opt in variants_to_check {
        let Some(fg) = ctx
            .tokens
            .resolve_color_in_variant(ctx.graph, fg_owner, fg_expr, var_opt)
        else {
            continue;
        };
        let Some(bg) = ctx
            .tokens
            .resolve_color_in_variant(ctx.graph, bg_owner, bg_expr, var_opt)
        else {
            continue;
        };
        // Only assert statically when background is effectively opaque so compositing is exact.
        if !bg.is_opaque() {
            continue;
        }
        let ratio = fg.contrast_ratio_over(bg);
        if ratio < min_ratio {
            let mode = var_opt.unwrap_or("base");
            out.push(RawLintFinding {
                rule_id: "wcag-contrast",
                category: RuleCategory::Tokens,
                file: file.to_string(),
                line: fg_span.line,
                col: fg_span.col,
                message: format!(
                    "Low text contrast in `{mode}` theme: `{}` ({}) on `{}` ({}) has WCAG ratio {:.2}:1 (< {:.1}:1 AA).",
                    format_expr(fg_expr),
                    fg.canonical_key(),
                    format_expr(bg_expr),
                    bg.canonical_key(),
                    ratio,
                    min_ratio
                ),
                hint: Some(format!(
                    "Choose a higher-contrast foreground or surface token for `{mode}` theme (target >= {:.1}:1).",
                    min_ratio
                )),
                related: Vec::new(),
                fix: None,
                fix_context: Some(json!({
                    "themeVariant": mode,
                    "fg": fg.canonical_key(),
                    "bg": bg.canonical_key(),
                    "contrastRatio": (ratio * 100.0).round() / 100.0,
                    "requiredRatio": min_ratio,
                })),
            });
        }
    }
}

fn check_style_block(
    ctx: &LintContext<'_>,
    file: &str,
    style: &StyleBlock,
    base_for_variant: Option<&ResolvedStyleView>,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    let mut seen_props: BTreeMap<String, Span> = BTreeMap::new();

    for decl in &style.declarations {
        let canon_prop = canonical_prop_key(&decl.name);

        // 1. `duplicate-decl` within the same style block.
        if let Some(prev_span) = seen_props.insert(canon_prop.clone(), decl.span) {
            out.push(RawLintFinding {
                rule_id: "duplicate-decl",
                category: RuleCategory::State,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!(
                    "Duplicate property `{}` in the same `style` block (shadows line {}).",
                    decl.name, prev_span.line
                ),
                hint: Some(format!("Remove the earlier `{}` declaration on line {}.", decl.name, prev_span.line)),
                related: vec![DiagnosticSpan {
                    file: file.to_string(),
                    line: prev_span.line,
                    col: prev_span.col,
                    label: "shadowed declaration".to_string(),
                }],
                fix: None,
                fix_context: None,
            });
        }

        // 2. `redundant-variant-decl` when a variant re-declares the exact base value.
        if let Some(base) = base_for_variant {
            if style.pseudo.is_none() && style.variant_combos.len() == 1 && style.variant_combos[0].len() == 1 {
                if let Some((base_owner, _, base_expr, _, _)) = base.get(&canon_prop) {
                    let v_val = canonical_expr_str(&ctx.graph.resolve_expr(file, &decl.value));
                    let b_val = canonical_expr_str(&ctx.graph.resolve_expr(base_owner, base_expr));
                    if v_val == b_val {
                        out.push(RawLintFinding {
                            rule_id: "redundant-variant-decl",
                            category: RuleCategory::State,
                            file: file.to_string(),
                            line: decl.span.line,
                            col: decl.span.col,
                            message: format!(
                                "Variant declaration `{}: {}` repeats the exact base style value.",
                                decl.name, v_val
                            ),
                            hint: Some(format!("Remove redundant `{}` from this `style variant` block.", decl.name)),
                            related: Vec::new(),
                            fix: None,
                            fix_context: None,
                        });
                    }
                }
            }
        }

        // 3. `legacy-var-syntax` check anywhere inside the value expression.
        check_legacy_var_expr(file, decl, &decl.value, out);

        // 4. Token discipline + semantic token category checks.
        check_decl_token_discipline(ctx, file, &canon_prop, decl, out, metrics);
    }

    // 5. Lint nested state/pseudo/global blocks inside named styles identically to element styles.
    for nested in &style.nested_styles {
        check_style_block(ctx, file, nested, base_for_variant, out, metrics);
        if nested.declarations.is_empty() && nested.extends.is_empty() {
            out.push(RawLintFinding {
                rule_id: "empty-style-block",
                category: RuleCategory::State,
                file: file.to_string(),
                line: nested.span.line,
                col: nested.span.col,
                message: "Empty `style` block has no declarations and extends no mixins.".to_string(),
                hint: Some("Remove the empty `style` block or add declarations.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }
}

fn is_non_ambient_slot_prop(canon_prop: &str) -> bool {
    matches!(
        canon_prop,
        "display"
            | "position"
            | "width"
            | "min-width"
            | "max-width"
            | "height"
            | "min-height"
            | "max-height"
            | "gap"
            | "row-gap"
            | "column-gap"
            | "top"
            | "right"
            | "bottom"
            | "left"
            | "z-index"
            | "box-shadow"
            | "transform"
            | "opacity"
            | "align-items"
            | "justify-content"
            | "justify-items"
            | "align-content"
            | "place-items"
            | "place-content"
    ) || canon_prop.starts_with("padding")
        || canon_prop.starts_with("margin")
        || canon_prop.starts_with("background")
        || canon_prop.starts_with("border")
        || canon_prop.starts_with("flex")
        || canon_prop.starts_with("grid")
        || canon_prop.starts_with("inset")
        || canon_prop.starts_with("overflow")
}

fn check_legacy_var_expr(
    file: &str,
    decl: &Decl,
    expr: &Expr,
    out: &mut Vec<RawLintFinding>,
) {
    match expr {
        Expr::Var(path) => {
            let ref_str = path.display();
            let old = format!("var({ref_str})");
            out.push(RawLintFinding {
                rule_id: "legacy-var-syntax",
                category: RuleCategory::State,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("Legacy token syntax `{old}` — prefer bare `{ref_str}`."),
                hint: Some(format!("Replace `{old}` with `{ref_str}`.")),
                related: Vec::new(),
                fix: Some(LintFix {
                    title: format!("Replace `{old}` with `{ref_str}`"),
                    file: file.to_string(),
                    start: 0,
                    end: 0,
                    line: decl.span.line,
                    col: decl.span.col,
                    target_text: Some(old),
                    replacement: ref_str,
                    safe: true,
                }),
                fix_context: None,
            });
        }
        Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => {
            for x in xs {
                check_legacy_var_expr(file, decl, x, out);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                check_legacy_var_expr(file, decl, v, out);
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                check_legacy_var_expr(file, decl, &a.value, out);
            }
        }
        _ => {}
    }
}

fn check_decl_token_discipline(
    ctx: &LintContext<'_>,
    file: &str,
    canon_prop: &str,
    decl: &Decl,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    // Check property -> token namespace binding (`token-category-mismatch`).
    check_token_semantic_match(ctx, file, canon_prop, decl, &decl.value, out);

    // Handle structured compound maps (`padding: { x, y }`, `border: { width, style, color }`,
    // `shadow: { x, y, blur, color }`, `font: { size, weight, family }`).
    match (canon_prop, &decl.value) {
        ("padding" | "margin" | "inset", Expr::Map(entries)) => {
            for (_, v) in entries {
                inspect_spacing_expr(ctx, file, &decl.name, decl.span, v, out, metrics);
            }
            return;
        }
        ("border" | "border-top" | "border-right" | "border-bottom" | "border-left" | "outline", Expr::Map(entries)) => {
            for (k, v) in entries {
                match k.as_str() {
                    "color" => inspect_color_expr(ctx, file, &decl.name, decl.span, v, out, metrics),
                    "width" => inspect_border_width_expr(ctx, file, &decl.name, decl.span, v, out),
                    _ => {}
                }
            }
            return;
        }
        ("box-shadow", Expr::Map(entries)) => {
            // Check nested color inside shadow map + magic shadow check.
            for (k, v) in entries {
                if k == "color" {
                    inspect_color_expr(ctx, file, &decl.name, decl.span, v, out, metrics);
                }
            }
            out.push(RawLintFinding {
                rule_id: "no-magic-shadow",
                category: RuleCategory::Tokens,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!("Inline shadow in `{}` should use an elevation token or mixin.", decl.name),
                hint: Some("Extract this shadow into a reusable elevation token or `public style` mixin.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
            return;
        }
        ("font", Expr::Map(entries)) => {
            for (k, v) in entries {
                match k.as_str() {
                    "size" => inspect_typography_expr(ctx, file, "font.size", DesignTokenKind::FontSize, decl.span, v, out),
                    "family" => inspect_typography_expr(ctx, file, "font.family", DesignTokenKind::FontFamily, decl.span, v, out),
                    _ => {}
                }
            }
            return;
        }
        _ => {}
    }

    match canon_prop {
        "color"
        | "background"
        | "background-color"
        | "border-color"
        | "border-top-color"
        | "border-right-color"
        | "border-bottom-color"
        | "border-left-color"
        | "outline-color"
        | "fill"
        | "stroke"
        | "accent-color"
        | "caret-color" => {
            inspect_color_expr(ctx, file, &decl.name, decl.span, &decl.value, out, metrics);
        }
        "gap"
        | "row-gap"
        | "column-gap"
        | "padding"
        | "padding-top"
        | "padding-right"
        | "padding-bottom"
        | "padding-left"
        | "padding-inline"
        | "padding-block"
        | "margin"
        | "margin-top"
        | "margin-right"
        | "margin-bottom"
        | "margin-left"
        | "margin-inline"
        | "margin-block" => {
            inspect_spacing_expr(ctx, file, &decl.name, decl.span, &decl.value, out, metrics);
        }
        "border-radius"
        | "border-top-left-radius"
        | "border-top-right-radius"
        | "border-bottom-left-radius"
        | "border-bottom-right-radius" => {
            inspect_radius_expr(ctx, file, &decl.name, decl.span, &decl.value, out, metrics);
        }
        "font-size" => {
            inspect_typography_expr(ctx, file, &decl.name, DesignTokenKind::FontSize, decl.span, &decl.value, out);
        }
        "font-family" => {
            inspect_typography_expr(ctx, file, &decl.name, DesignTokenKind::FontFamily, decl.span, &decl.value, out);
        }
        "z-index" => {
            if let Expr::Number(n) = decl.value {
                let zi = n.round() as i64;
                if zi.abs() > 1 {
                    let (token_home, alias) = ctx.tokens.token_home_import_alias(ctx.graph, file);
                    out.push(RawLintFinding {
                        rule_id: "no-magic-z-index",
                        category: RuleCategory::Tokens,
                        file: file.to_string(),
                        line: decl.span.line,
                        col: decl.span.col,
                        message: format!("Magic `zIndex: {zi}` — use a semantic layer token instead."),
                        hint: Some(match (&token_home, &alias) {
                            (Some(home), Some(al)) => format!(
                                "Define a layer token (e.g. `zPopover = {zi}`) in `{home}` and reference `{al}.zPopover`."
                            ),
                            (Some(home), None) => format!(
                                "Define a layer token in `{home}` and import it here."
                            ),
                            _ => "Define semantic z-index tokens (`zDropdown`, `zPopover`, `zModal`) instead of arbitrary integers.".to_string(),
                        }),
                        related: Vec::new(),
                        fix: None,
                        fix_context: Some(json!({
                            "tokenHome": token_home,
                            "importAlias": alias,
                            "value": zi,
                        })),
                    });
                }
            }
        }
        "border-width" | "border-top-width" | "border-right-width" | "border-bottom-width"
        | "border-left-width" | "outline-width" => {
            inspect_border_width_expr(ctx, file, &decl.name, decl.span, &decl.value, out);
        }
        "opacity" => {
            if let Expr::Number(n) = decl.value {
                if n > 0.0 && n < 1.0 {
                    out.push(RawLintFinding {
                        rule_id: "no-magic-opacity",
                        category: RuleCategory::Tokens,
                        file: file.to_string(),
                        line: decl.span.line,
                        col: decl.span.col,
                        message: format!("Magic `opacity: {}` — use a token for fractional opacity.", format_number(n)),
                        hint: Some("Use an opacity token (exempts `0` and `1`).".to_string()),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
        "transition" | "transition-duration" => {
            if !matches!(decl.value, Expr::Reference(_) | Expr::Var(_)) {
                let raw = format_expr(&decl.value);
                if raw != "none" && raw != "0s" && raw != "0ms" {
                    out.push(RawLintFinding {
                        rule_id: "no-magic-motion",
                        category: RuleCategory::Tokens,
                        file: file.to_string(),
                        line: decl.span.line,
                        col: decl.span.col,
                        message: format!("Inline transition `{raw}` — prefer a shared motion token or `public transition` preset."),
                        hint: Some("Extract reusable timing/easing into a motion token or `public transition`.".to_string()),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
        "box-shadow" => {
            if !matches!(decl.value, Expr::Reference(_) | Expr::Var(_))
                && decl.value.as_str_like() != Some("none")
            {
                out.push(RawLintFinding {
                    rule_id: "no-magic-shadow",
                    category: RuleCategory::Tokens,
                    file: file.to_string(),
                    line: decl.span.line,
                    col: decl.span.col,
                    message: format!("Inline `{}` value should use an elevation token or mixin.", decl.name),
                    hint: Some("Extract shadow into a reusable elevation token or mixin.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
        _ => {}
    }
}

fn check_token_semantic_match(
    ctx: &LintContext<'_>,
    file: &str,
    canon_prop: &str,
    decl: &Decl,
    expr: &Expr,
    out: &mut Vec<RawLintFinding>,
) {
    let (Expr::Reference(path) | Expr::Var(path)) = expr else {
        return;
    };
    let Some((owner_file, tok)) = ctx.graph.resolve_token(file, path) else {
        return;
    };
    // 1. Project-configured property -> token prefix rules (`property_tokens`).
    if let Some(allowed_prefixes) = ctx.config.property_tokens.get(canon_prop) {
        let lower_name = tok.name.to_ascii_lowercase();
        let ok = allowed_prefixes
            .iter()
            .any(|p| lower_name.starts_with(&p.to_ascii_lowercase()));
        if !ok {
            out.push(RawLintFinding {
                rule_id: "token-category-mismatch",
                category: RuleCategory::Tokens,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!(
                    "Token `{}` is not an allowed token prefix for `{}` (expected one of: {}).",
                    path.display(),
                    decl.name,
                    allowed_prefixes.join(", ")
                ),
                hint: Some(format!("Choose a token matching `{}`.", allowed_prefixes.join("` / `"))),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
            return;
        }
    }

    // 2. Built-in unambiguous semantic category mismatch (e.g. spacing token on radius or font-size).
    let Some(&ti) = ctx.tokens.by_key.get(&(owner_file, tok.name.clone())) else {
        return;
    };
    let tok_kind = ctx.tokens.tokens[ti].kind;
    let expected = match canon_prop {
        "border-radius" => Some(DesignTokenKind::Radius),
        "font-size" => Some(DesignTokenKind::FontSize),
        "color" | "background" | "background-color" | "border-color" => Some(DesignTokenKind::Color),
        "gap" | "row-gap" | "column-gap" | "padding" | "margin" => Some(DesignTokenKind::Spacing),
        _ => None,
    };
    if let Some(exp) = expected {
        let mismatch = match (exp, tok_kind) {
            (DesignTokenKind::Radius, DesignTokenKind::Spacing | DesignTokenKind::FontSize | DesignTokenKind::Color) => true,
            (DesignTokenKind::FontSize, DesignTokenKind::Spacing | DesignTokenKind::Radius | DesignTokenKind::Color) => true,
            (DesignTokenKind::Spacing, DesignTokenKind::Radius | DesignTokenKind::FontSize | DesignTokenKind::Color) => true,
            (DesignTokenKind::Color, DesignTokenKind::Spacing | DesignTokenKind::Radius | DesignTokenKind::FontSize) => true,
            _ => false,
        };
        if mismatch {
            out.push(RawLintFinding {
                rule_id: "token-category-mismatch",
                category: RuleCategory::Tokens,
                file: file.to_string(),
                line: decl.span.line,
                col: decl.span.col,
                message: format!(
                    "Semantic token mismatch: `{}` is a `{}` token used on `{}` (expected `{}`).",
                    path.display(),
                    tok_kind.as_str(),
                    decl.name,
                    exp.as_str()
                ),
                hint: Some(format!("Use a `{}` token for `{}`.", exp.as_str(), decl.name)),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }
}

fn inspect_color_expr(
    ctx: &LintContext<'_>,
    file: &str,
    prop_name: &str,
    span: Span,
    expr: &Expr,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    match expr {
        Expr::Reference(_) | Expr::Var(_) => {
            metrics.total_color_usages += 1;
            metrics.tokenized_color_usages += 1;
        }
        Expr::Keyword(k) if is_structural_color_keyword(k) => {}
        Expr::Spaced(items) | Expr::List(items) | Expr::Comma(items) => {
            for item in items {
                inspect_color_expr(ctx, file, prop_name, span, item, out, metrics);
            }
        }
        Expr::FunctionCall { name, args }
            if !matches!(name.to_ascii_lowercase().as_str(), "rgb" | "rgba" | "hsl" | "hsla") =>
        {
            // Inspect color arguments inside `linear-gradient(...)`, `tint(...)`, `darken(...)`, etc.
            for a in args {
                inspect_color_expr(ctx, file, prop_name, span, &a.value, out, metrics);
            }
        }
        _ => {
            let Some(rgba) = parse_color_expr(expr) else {
                return;
            };
            metrics.total_color_usages += 1;
            let raw_text = format_expr(expr);
            let canon_key = rgba.canonical_key();
            metrics.unique_raw_colors.insert(canon_key.clone());

            let (token_home, alias) = ctx.tokens.token_home_import_alias(ctx.graph, file);
            if let Some(exact_ref) =
                ctx.tokens
                    .find_exact_visible(ctx.graph, file, DesignTokenKind::Color, &canon_key)
            {
                out.push(RawLintFinding {
                    rule_id: "no-magic-color",
                    category: RuleCategory::Tokens,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "Magic color `{prop_name}: {raw_text}` matches existing token `{exact_ref}`."
                    ),
                    hint: Some(format!("Replace `{raw_text}` with `{exact_ref}`.")),
                    related: Vec::new(),
                    fix: Some(LintFix {
                        title: format!("Replace `{raw_text}` with `{exact_ref}`"),
                        file: file.to_string(),
                        start: 0,
                        end: 0,
                        line: span.line,
                        col: span.col,
                        target_text: Some(raw_text),
                        replacement: exact_ref.clone(),
                        safe: true,
                    }),
                    fix_context: Some(json!({
                        "exactMatch": exact_ref,
                        "tokenHome": token_home,
                        "importAlias": alias,
                    })),
                });
            } else {
                let max_de = (ctx.config.color_distance_threshold as f64).max(12.0);
                let nearest = ctx.tokens.find_nearest_colors(ctx.graph, file, rgba, max_de, 3);
                let hint = if let Some((best_ref, best_val, de)) = nearest.first() {
                    format!(
                        "Near-match: `{best_ref}` ({best_val}, ΔE {:.1}). Reuse `{best_ref}`, or add a semantic token in `{}`{}",
                        de,
                        token_home.as_deref().unwrap_or("tokens.pc"),
                        if ctx.tokens.theme_variants.is_empty() {
                            ".".to_string()
                        } else {
                            format!(" (including variant(s): {}).", ctx.tokens.theme_variants.join(", "))
                        }
                    )
                } else {
                    format!(
                        "Promote `{raw_text}` to a semantic color token in `{}`{} and reference it here.",
                        token_home.as_deref().unwrap_or("tokens.pc"),
                        if ctx.tokens.theme_variants.is_empty() {
                            String::new()
                        } else {
                            format!(" (with variant overrides for: {})", ctx.tokens.theme_variants.join(", "))
                        }
                    )
                };
                out.push(RawLintFinding {
                    rule_id: "no-magic-color",
                    category: RuleCategory::Tokens,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!("Magic color literal `{raw_text}` in `{prop_name}` — use a design token."),
                    hint: Some(hint),
                    related: Vec::new(),
                    fix: None,
                    fix_context: Some(json!({
                        "rawValue": raw_text,
                        "canonical": canon_key,
                        "tokenHome": token_home,
                        "importAlias": alias,
                        "requiredVariants": ctx.tokens.theme_variants,
                        "nearestTokens": nearest.iter().map(|(r, v, de)| json!({
                            "ref": r,
                            "value": v,
                            "deltaE": (de * 10.0).round() / 10.0,
                        })).collect::<Vec<_>>(),
                    })),
                });
            }
        }
    }
}

fn inspect_spacing_expr(
    ctx: &LintContext<'_>,
    file: &str,
    prop_name: &str,
    span: Span,
    expr: &Expr,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    match expr {
        Expr::Reference(_) | Expr::Var(_) => {
            metrics.total_spacing_usages += 1;
            metrics.tokenized_spacing_usages += 1;
        }
        Expr::Spaced(items) | Expr::List(items) => {
            for item in items {
                inspect_spacing_expr(ctx, file, prop_name, span, item, out, metrics);
            }
        }
        Expr::Measurement { value, unit } if unit.eq_ignore_ascii_case("px") => {
            // Exempt structural 0px and ±1px hairlines/optical nudges.
            if value.abs() <= 1.0 {
                return;
            }
            metrics.total_spacing_usages += 1;
            let raw_text = format!("{}px", format_number(*value));
            metrics.unique_raw_spacings.insert(raw_text.clone());

            let abs_px = value.abs();
            let abs_key = format!("{}px", format_number(abs_px));
            let (token_home, alias) = ctx.tokens.token_home_import_alias(ctx.graph, file);

            if *value > 0.0 {
                if let Some(exact_ref) = ctx.tokens.find_exact_visible(
                    ctx.graph,
                    file,
                    DesignTokenKind::Spacing,
                    &abs_key,
                ) {
                    out.push(RawLintFinding {
                        rule_id: "no-magic-spacing",
                        category: RuleCategory::Tokens,
                        file: file.to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "Magic spacing `{prop_name}: {raw_text}` matches existing token `{exact_ref}`."
                        ),
                        hint: Some(format!("Replace `{raw_text}` with `{exact_ref}`.")),
                        related: Vec::new(),
                        fix: Some(LintFix {
                            title: format!("Replace `{raw_text}` with `{exact_ref}`"),
                            file: file.to_string(),
                            start: 0,
                            end: 0,
                            line: span.line,
                            col: span.col,
                            target_text: Some(raw_text),
                            replacement: exact_ref.clone(),
                            safe: true,
                        }),
                        fix_context: Some(json!({
                            "exactMatch": exact_ref,
                            "tokenHome": token_home,
                            "importAlias": alias,
                        })),
                    });
                    return;
                }
            }

            let nearest = ctx
                .tokens
                .find_nearest_px(ctx.graph, file, DesignTokenKind::Spacing, abs_px, 2);
            let hint = if !nearest.is_empty() {
                let choices: Vec<String> = nearest
                    .iter()
                    .map(|(r, px, _)| format!("`{r}` ({}px)", format_number(*px)))
                    .collect();
                format!(
                    "Snap `{raw_text}` to nearest spacing token ({}) or add a scale token in `{}`.",
                    choices.join(" / "),
                    token_home.as_deref().unwrap_or("tokens.pc")
                )
            } else {
                format!(
                    "Use a spacing token from `{}` instead of magic `{raw_text}`.",
                    token_home.as_deref().unwrap_or("tokens.pc")
                )
            };
            out.push(RawLintFinding {
                rule_id: "no-magic-spacing",
                category: RuleCategory::Tokens,
                file: file.to_string(),
                line: span.line,
                col: span.col,
                message: format!("Magic spacing literal `{raw_text}` in `{prop_name}` — use a spacing token."),
                hint: Some(hint),
                related: Vec::new(),
                fix: None,
                fix_context: Some(json!({
                    "rawValue": raw_text,
                    "tokenHome": token_home,
                    "importAlias": alias,
                    "nearestTokens": nearest.iter().map(|(r, px, _)| json!({"ref": r, "px": px})).collect::<Vec<_>>(),
                })),
            });
        }
        _ => {}
    }
}

fn inspect_radius_expr(
    ctx: &LintContext<'_>,
    file: &str,
    prop_name: &str,
    span: Span,
    expr: &Expr,
    out: &mut Vec<RawLintFinding>,
    metrics: &mut TokenMetrics,
) {
    match expr {
        Expr::Reference(_) | Expr::Var(_) => {
            metrics.total_radius_usages += 1;
            metrics.tokenized_radius_usages += 1;
        }
        Expr::Measurement { value, unit } if unit.eq_ignore_ascii_case("px") => {
            if *value <= 0.0 {
                return;
            }
            metrics.total_radius_usages += 1;
            let raw_text = format!("{}px", format_number(*value));
            metrics.unique_raw_radii.insert(raw_text.clone());

            let (token_home, alias) = ctx.tokens.token_home_import_alias(ctx.graph, file);
            if let Some(exact_ref) =
                ctx.tokens
                    .find_exact_visible(ctx.graph, file, DesignTokenKind::Radius, &raw_text)
            {
                out.push(RawLintFinding {
                    rule_id: "no-magic-radius",
                    category: RuleCategory::Tokens,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "Magic radius `{prop_name}: {raw_text}` matches existing token `{exact_ref}`."
                    ),
                    hint: Some(format!("Replace `{raw_text}` with `{exact_ref}`.")),
                    related: Vec::new(),
                    fix: Some(LintFix {
                        title: format!("Replace `{raw_text}` with `{exact_ref}`"),
                        file: file.to_string(),
                        start: 0,
                        end: 0,
                        line: span.line,
                        col: span.col,
                        target_text: Some(raw_text),
                        replacement: exact_ref.clone(),
                        safe: true,
                    }),
                    fix_context: Some(json!({ "exactMatch": exact_ref })),
                });
            } else {
                let nearest = ctx
                    .tokens
                    .find_nearest_px(ctx.graph, file, DesignTokenKind::Radius, *value, 2);
                let hint = if !nearest.is_empty() {
                    let choices: Vec<String> = nearest
                        .iter()
                        .map(|(r, px, _)| format!("`{r}` ({}px)", format_number(*px)))
                        .collect();
                    format!("Snap `{raw_text}` to nearest radius token ({}).", choices.join(" / "))
                } else {
                    format!(
                        "Use a radius token from `{}` instead of `{raw_text}`.",
                        token_home.as_deref().unwrap_or("tokens.pc")
                    )
                };
                out.push(RawLintFinding {
                    rule_id: "no-magic-radius",
                    category: RuleCategory::Tokens,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!("Magic border-radius `{raw_text}` in `{prop_name}` — use a radius token."),
                    hint: Some(hint),
                    related: Vec::new(),
                    fix: None,
                    fix_context: Some(json!({
                        "rawValue": raw_text,
                        "tokenHome": token_home,
                        "importAlias": alias,
                        "nearestTokens": nearest.iter().map(|(r, px, _)| json!({"ref": r, "px": px})).collect::<Vec<_>>(),
                    })),
                });
            }
        }
        _ => {}
    }
}

fn inspect_typography_expr(
    ctx: &LintContext<'_>,
    file: &str,
    prop_name: &str,
    kind: DesignTokenKind,
    span: Span,
    expr: &Expr,
    out: &mut Vec<RawLintFinding>,
) {
    if matches!(expr, Expr::Reference(_) | Expr::Var(_)) {
        return;
    }
    if matches!(expr.as_str_like(), Some("inherit" | "normal" | "initial")) {
        return;
    }
    if kind == DesignTokenKind::FontSize {
        if let Some(px) = extract_px(expr) {
            let raw_text = format_expr(expr);
            let exact = ctx
                .tokens
                .find_exact_visible(ctx.graph, file, DesignTokenKind::FontSize, &raw_text);
            if let Some(exact_ref) = exact {
                out.push(RawLintFinding {
                    rule_id: "no-magic-typography",
                    category: RuleCategory::Tokens,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "Magic font size `{prop_name}: {raw_text}` matches existing token `{exact_ref}`."
                    ),
                    hint: Some(format!("Replace `{raw_text}` with `{exact_ref}`.")),
                    related: Vec::new(),
                    fix: Some(LintFix {
                        title: format!("Replace `{raw_text}` with `{exact_ref}`"),
                        file: file.to_string(),
                        start: 0,
                        end: 0,
                        line: span.line,
                        col: span.col,
                        target_text: Some(raw_text),
                        replacement: exact_ref,
                        safe: true,
                    }),
                    fix_context: None,
                });
            } else {
                let nearest = ctx
                    .tokens
                    .find_nearest_px(ctx.graph, file, DesignTokenKind::FontSize, px, 2);
                if !nearest.is_empty() || ctx.tokens.token_homes.iter().any(|_| true) {
                    let hint = if !nearest.is_empty() {
                        let choices: Vec<String> = nearest
                            .iter()
                            .map(|(r, p, _)| format!("`{r}` ({}px)", format_number(*p)))
                            .collect();
                        format!("Use nearest typography token ({}).", choices.join(" / "))
                    } else {
                        format!("Promote `{raw_text}` to a typography token.")
                    };
                    out.push(RawLintFinding {
                        rule_id: "no-magic-typography",
                        category: RuleCategory::Tokens,
                        file: file.to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!("Magic font size `{raw_text}` in `{prop_name}` — use a typography token."),
                        hint: Some(hint),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }
    } else if kind == DesignTokenKind::FontFamily {
        let has_font_tokens = ctx
            .tokens
            .visible_tokens(ctx.graph, file)
            .iter()
            .any(|(_, t)| t.kind == DesignTokenKind::FontFamily);
        if has_font_tokens {
            let raw = format_expr(expr);
            out.push(RawLintFinding {
                rule_id: "no-magic-typography",
                category: RuleCategory::Tokens,
                file: file.to_string(),
                line: span.line,
                col: span.col,
                message: format!("Hardcoded font family `{raw}` in `{prop_name}` — reuse a font family token."),
                hint: Some("Reference a font token from your token file instead of duplicating font stacks.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }
}

fn inspect_border_width_expr(
    _ctx: &LintContext<'_>,
    file: &str,
    prop_name: &str,
    span: Span,
    expr: &Expr,
    out: &mut Vec<RawLintFinding>,
) {
    if let Expr::Measurement { value, unit } = expr {
        if unit.eq_ignore_ascii_case("px") && *value > 1.0 {
            let raw = format!("{}px", format_number(*value));
            out.push(RawLintFinding {
                rule_id: "no-magic-border-width",
                category: RuleCategory::Tokens,
                file: file.to_string(),
                line: span.line,
                col: span.col,
                message: format!("Magic border width `{raw}` in `{prop_name}` (only `0` and `1px` hairlines are exempt)."),
                hint: Some("Use a border-width token for non-hairline strokes.".to_string()),
                related: Vec::new(),
                fix: None,
                fix_context: None,
            });
        }
    }
}

// ── Altitude 7: Graph Dead Code ──────────────────────────────────────────────

fn run_dead_code_rules(ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>) {
    let graph = ctx.graph;
    let check_pub = ctx.config.check_unused_public;

    let mut used_tokens: BTreeSet<(String, String)> = BTreeSet::new();
    let mut used_mixins: BTreeSet<(String, String)> = BTreeSet::new();
    let mut used_components: BTreeSet<(String, String)> = BTreeSet::new();
    let mut used_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (file, doc) in &graph.documents {
        let file_imports = used_imports.entry(file.clone()).or_default();
        for tok in &doc.tokens {
            collect_expr_usage(graph, file, &tok.value, &mut used_tokens, file_imports);
        }
        for tv in &doc.token_variants {
            for combo in &tv.variant_combos {
                for r in combo {
                    if r.segments.len() > 1 {
                        file_imports.insert(r.segments[0].clone());
                    }
                }
            }
            for ov in &tv.overrides {
                collect_expr_usage(graph, file, &ov.value, &mut used_tokens, file_imports);
            }
        }
        for st in &doc.styles {
            collect_style_usage(graph, file, st, &mut used_tokens, &mut used_mixins, file_imports);
        }
        for comp in &doc.components {
            for prop in &comp.props {
                if let Some(ref d) = prop.default {
                    collect_expr_usage(graph, file, d, &mut used_tokens, file_imports);
                }
            }
            for v in &comp.variants {
                let triggers = match &v.kind {
                    VariantKind::Boolean { triggers, .. }
                    | VariantKind::Exclusive { triggers, .. } => triggers,
                };
                for combo in triggers {
                    for atom in combo {
                        if let TriggerAtom::Reference(r) = atom {
                            if r.segments.len() > 1 {
                                file_imports.insert(r.segments[0].clone());
                            }
                        }
                    }
                }
            }
            for tr in &comp.transitions {
                if let Some(ref ext) = tr.extends {
                    if ext.segments.len() > 1 {
                        file_imports.insert(ext.segments[0].clone());
                    }
                }
            }
            if let Some(ref render) = comp.render {
                collect_el_usage(
                    graph,
                    file,
                    render,
                    &mut used_tokens,
                    &mut used_mixins,
                    &mut used_components,
                    file_imports,
                );
            }
        }
        for frame in &doc.frames {
            collect_el_usage(
                graph,
                file,
                frame,
                &mut used_tokens,
                &mut used_mixins,
                &mut used_components,
                file_imports,
            );
        }
    }

    for (file, doc) in &graph.documents {
        let file_used_imports = used_imports.get(file);
        for imp in &doc.imports {
            let is_used = file_used_imports.is_some_and(|s| s.contains(&imp.namespace));
            if !is_used {
                out.push(RawLintFinding {
                    rule_id: "unused-import",
                    category: RuleCategory::DeadCode,
                    file: file.clone(),
                    line: imp.span.line,
                    col: imp.span.col,
                    message: format!("Unused import `{}` (\"{}\").", imp.namespace, imp.path),
                    hint: Some(format!("Remove unused import `{}`.", imp.namespace)),
                    related: Vec::new(),
                    fix: Some(LintFix {
                        title: format!("Remove unused import `{}`", imp.namespace),
                        file: file.clone(),
                        start: 0,
                        end: 0,
                        line: imp.span.line,
                        col: imp.span.col,
                        target_text: None,
                        replacement: String::new(),
                        safe: true,
                    }),
                    fix_context: None,
                });
            }
        }

        for tok in &doc.tokens {
            if (!tok.is_public || check_pub)
                && !used_tokens.contains(&(file.clone(), tok.name.clone()))
            {
                out.push(RawLintFinding {
                    rule_id: "unused-token",
                    category: RuleCategory::DeadCode,
                    file: file.clone(),
                    line: tok.span.line,
                    col: tok.span.col,
                    message: format!("Unused token `{}`.", tok.name),
                    hint: Some("Remove it, reference it, or mark it `public` if exported.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }

        for st in &doc.styles {
            if let Some(ref name) = st.name {
                if (!st.is_public || check_pub)
                    && !used_mixins.contains(&(file.clone(), name.clone()))
                {
                    out.push(RawLintFinding {
                        rule_id: "unused-mixin",
                        category: RuleCategory::DeadCode,
                        file: file.clone(),
                        line: st.span.line,
                        col: st.span.col,
                        message: format!("Unused style mixin `{name}`."),
                        hint: Some("Remove it, extend it with `style extends`, or mark it `public`.".to_string()),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
        }

        for comp in &doc.components {
            if (!comp.is_public || check_pub)
                && !used_components.contains(&(file.clone(), comp.name.clone()))
            {
                out.push(RawLintFinding {
                    rule_id: "unused-component",
                    category: RuleCategory::DeadCode,
                    file: file.clone(),
                    line: comp.span.line,
                    col: comp.span.col,
                    message: format!("Unused component `{}`.", comp.name),
                    hint: Some("Remove it, instantiate it, or mark it `public`.".to_string()),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
        }
    }
}

fn collect_expr_usage(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    used_tokens: &mut BTreeSet<(String, String)>,
    used_imports: &mut BTreeSet<String>,
) {
    match expr {
        Expr::Reference(path) | Expr::Var(path) => {
            if path.segments.len() > 1 {
                used_imports.insert(path.segments[0].clone());
            }
            if let Some((owner, tok)) = graph.resolve_token(file, path) {
                used_tokens.insert((owner, tok.name.clone()));
            }
        }
        Expr::Keyword(k) => {
            let rp = RefPath {
                segments: vec![k.clone()],
            };
            if let Some((owner, tok)) = graph.resolve_token(file, &rp) {
                used_tokens.insert((owner, tok.name.clone()));
            }
        }
        Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => {
            for x in xs {
                collect_expr_usage(graph, file, x, used_tokens, used_imports);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_expr_usage(graph, file, v, used_tokens, used_imports);
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                collect_expr_usage(graph, file, &a.value, used_tokens, used_imports);
            }
        }
        _ => {}
    }
}

fn collect_style_usage(
    graph: &PcGraph,
    file: &str,
    style: &StyleBlock,
    used_tokens: &mut BTreeSet<(String, String)>,
    used_mixins: &mut BTreeSet<(String, String)>,
    used_imports: &mut BTreeSet<String>,
) {
    for ext in &style.extends {
        if ext.segments.len() > 1 {
            used_imports.insert(ext.segments[0].clone());
        }
        if let Some((owner, mx)) = graph.resolve_style_mixin(file, ext) {
            if let Some(ref name) = mx.name {
                used_mixins.insert((owner, name.clone()));
            }
        }
    }
    for combo in &style.variant_combos {
        for v in combo {
            if let Some((ns, _)) = v.split_once('.') {
                used_imports.insert(ns.to_string());
            }
        }
    }
    for d in &style.declarations {
        collect_expr_usage(graph, file, &d.value, used_tokens, used_imports);
    }
    for nested in &style.nested_styles {
        collect_style_usage(graph, file, nested, used_tokens, used_mixins, used_imports);
    }
}

fn collect_el_usage(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    used_tokens: &mut BTreeSet<(String, String)>,
    used_mixins: &mut BTreeSet<(String, String)>,
    used_components: &mut BTreeSet<(String, String)>,
    used_imports: &mut BTreeSet<String>,
) {
    if let Some(ref ns) = el.namespace {
        used_imports.insert(ns.clone());
    }
    if let Some((owner, comp)) = graph.resolve_component(file, el.namespace.as_deref(), &el.tag) {
        used_components.insert((owner, comp.name.clone()));
    }
    for (_, v) in &el.args {
        collect_expr_usage(graph, file, v, used_tokens, used_imports);
    }
    for st in &el.styles {
        collect_style_usage(graph, file, st, used_tokens, used_mixins, used_imports);
    }
    for ov in &el.overrides {
        for (_, v) in &ov.attrs {
            collect_expr_usage(graph, file, v, used_tokens, used_imports);
        }
        for st in &ov.styles {
            collect_style_usage(graph, file, st, used_tokens, used_mixins, used_imports);
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_el_usage(
                graph,
                file,
                cel,
                used_tokens,
                used_mixins,
                used_components,
                used_imports,
            ),
            ChildNode::Text { value, styles, .. } => {
                collect_expr_usage(graph, file, value, used_tokens, used_imports);
                for st in styles {
                    collect_style_usage(graph, file, st, used_tokens, used_mixins, used_imports);
                }
            }
            ChildNode::Slot { styles, children, .. } => {
                for st in styles {
                    collect_style_usage(graph, file, st, used_tokens, used_mixins, used_imports);
                }
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_el_usage(
                            graph,
                            file,
                            nel,
                            used_tokens,
                            used_mixins,
                            used_components,
                            used_imports,
                        );
                    }
                }
            }
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_el_usage(
                            graph,
                            file,
                            nel,
                            used_tokens,
                            used_mixins,
                            used_components,
                            used_imports,
                        );
                    }
                }
            }
        }
    }
}

/// Default horizontal/vertical spacing (px) between artboard frames when suggesting
/// non-overlapping canvas coordinates (matches `html-host` auto-layout).
pub const DEFAULT_FRAME_GAP_PX: f64 = 48.0;

const FRAME_OVERLAP_EPS: f64 = 1e-6;

/// Extracted `@frame(x, y, width, height)` artboard bounds on a `.pc` document canvas.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasFrameRect {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// 1-based line of the component/render/frame declaration owning `@frame(...)`.
    pub line: usize,
    /// 1-based column of the component/render/frame declaration owning `@frame(...)`.
    pub col: usize,
}

impl CanvasFrameRect {
    #[inline]
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    #[inline]
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
}

fn frame_overlap_rect(a: &CanvasFrameRect, b: &CanvasFrameRect) -> Option<(f64, f64, f64, f64)> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    let w = x1 - x0;
    let h = y1 - y0;
    if w > FRAME_OVERLAP_EPS && h > FRAME_OVERLAP_EPS {
        Some((x0, y0, w, h))
    } else {
        None
    }
}

fn rect_overlaps_any(obstacles: &[CanvasFrameRect], x: f64, y: f64, width: f64, height: f64) -> bool {
    let probe = CanvasFrameRect {
        name: String::new(),
        x,
        y,
        width,
        height,
        line: 0,
        col: 0,
    };
    obstacles
        .iter()
        .any(|o| frame_overlap_rect(&probe, o).is_some())
}

fn clean_coord(v: f64) -> f64 {
    let rounded = (v * 100.0).round() / 100.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

/// Infer the existing horizontal spacing rhythm between adjacent non-overlapping artboards on
/// the same canvas row, falling back to [`DEFAULT_FRAME_GAP_PX`] (`48px`).
pub fn infer_canvas_frame_gap(existing: &[CanvasFrameRect]) -> f64 {
    let mut min_gap: Option<f64> = None;
    for a in existing {
        for b in existing {
            if std::ptr::eq(a, b) {
                continue;
            }
            // Same vertical band (horizontally adjacent artboards on a row)
            let v_overlap = a.bottom().min(b.bottom()) - a.y.max(b.y);
            if v_overlap <= FRAME_OVERLAP_EPS {
                continue;
            }
            let gap = b.x - a.right();
            if (16.0..=120.0).contains(&gap) {
                min_gap = Some(match min_gap {
                    Some(cur) => cur.min(gap),
                    None => gap,
                });
            }
        }
    }
    clean_coord(min_gap.unwrap_or(DEFAULT_FRAME_GAP_PX))
}

/// Collect all valid `@frame(x, y, width, height)` artboard rectangles declared in `doc`
/// (across both `doc.components` and standalone `doc.frames`) in deterministic document order.
pub fn collect_document_frames(doc: &Document) -> Vec<CanvasFrameRect> {
    let mut out = Vec::new();
    for comp in &doc.components {
        let candidate = comp
            .doc
            .as_ref()
            .and_then(|d| d.annotation("frame").map(|a| (a, comp.span)))
            .or_else(|| {
                comp.render.as_ref().and_then(|r| {
                    r.doc
                        .as_ref()
                        .and_then(|d| d.annotation("frame").map(|a| (a, r.span)))
                })
            });
        if let Some((ann, span)) = candidate {
            if let Some((x, y, width, height)) = ann.frame_bounds() {
                if width > 0.0 && height > 0.0 {
                    out.push(CanvasFrameRect {
                        name: comp.name.clone(),
                        x,
                        y,
                        width,
                        height,
                        line: span.line.max(1),
                        col: span.col.max(1),
                    });
                }
            }
        }
    }
    for (idx, frame) in doc.frames.iter().enumerate() {
        if let Some(ann) = frame.doc.as_ref().and_then(|d| d.annotation("frame")) {
            if let Some((x, y, width, height)) = ann.frame_bounds() {
                if width > 0.0 && height > 0.0 {
                    let name = frame
                        .name
                        .clone()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            if !frame.tag.is_empty() {
                                format!("{}#{}", frame.tag, idx + 1)
                            } else {
                                format!("frame#{}", idx + 1)
                            }
                        });
                    out.push(CanvasFrameRect {
                        name,
                        x,
                        y,
                        width,
                        height,
                        line: frame.span.line.max(1),
                        col: frame.span.col.max(1),
                    });
                }
            }
        }
    }
    out
}

/// Compute a size-independent `(x, y)` origin strictly to the right of every existing artboard
/// on the canvas (`(maxRight + gap, minY)`), guaranteed never to collide with any existing frame
/// regardless of the newly appended artboard's width or height.
pub fn next_canvas_append_origin(existing: &[CanvasFrameRect], gap: f64) -> (f64, f64) {
    let gap = if gap.is_finite() && gap >= 0.0 {
        gap
    } else {
        DEFAULT_FRAME_GAP_PX
    };
    if existing.is_empty() {
        return (40.0, 40.0);
    }
    let min_y = existing
        .iter()
        .map(|f| f.y)
        .fold(f64::INFINITY, f64::min);
    let max_right = existing
        .iter()
        .map(CanvasFrameRect::right)
        .fold(f64::NEG_INFINITY, f64::max);
    (clean_coord(max_right + gap), clean_coord(min_y))
}

/// Compute a guaranteed non-overlapping `(x, y)` origin for a new or relocated artboard frame of
/// size `(width, height)` given existing `obstacles` on the same canvas.
///
/// Strategy:
/// 1. If `obstacles` is empty, start cleanly at `(40, preferred_y.unwrap_or(40))`.
/// 2. Prefer placing immediately to the right of all frames intersecting the vertical band of
///    `preferred_y` (or the canvas's top row `min_y`) with `gap` spacing.
/// 3. Verify zero AABB intersection against every obstacle; fall back to strictly right of the
///    entire canvas bounding box `(canvas_max_right + gap, min_y)`.
pub fn next_non_overlapping_frame_origin(
    obstacles: &[CanvasFrameRect],
    width: f64,
    height: f64,
    preferred_y: Option<f64>,
    gap: f64,
) -> (f64, f64) {
    let gap = if gap.is_finite() && gap >= 0.0 {
        gap
    } else {
        DEFAULT_FRAME_GAP_PX
    };
    let w = if width.is_finite() && width > 0.0 {
        width
    } else {
        360.0
    };
    let h = if height.is_finite() && height > 0.0 {
        height
    } else {
        360.0
    };

    if obstacles.is_empty() {
        return (40.0, clean_coord(preferred_y.unwrap_or(40.0)));
    }

    let min_y = obstacles
        .iter()
        .map(|f| f.y)
        .fold(f64::INFINITY, f64::min);
    let min_x = obstacles
        .iter()
        .map(|f| f.x)
        .fold(f64::INFINITY, f64::min);
    let canvas_max_right = obstacles
        .iter()
        .map(CanvasFrameRect::right)
        .fold(f64::NEG_INFINITY, f64::max);

    let row_y = clean_coord(preferred_y.unwrap_or(min_y));
    let mut row_max_right = f64::NEG_INFINITY;
    for f in obstacles {
        let v_overlap = f.bottom().min(row_y + h) - f.y.max(row_y);
        if v_overlap > FRAME_OVERLAP_EPS {
            row_max_right = row_max_right.max(f.right());
        }
    }

    let cand_x = if row_max_right.is_finite() {
        clean_coord(row_max_right + gap)
    } else {
        clean_coord(min_x)
    };
    if !rect_overlaps_any(obstacles, cand_x, row_y, w, h) {
        return (cand_x, row_y);
    }

    let fallback_x = clean_coord(canvas_max_right + gap);
    let fallback_y = clean_coord(min_y);
    (fallback_x, fallback_y)
}

fn validate_frame_annotation(
    file: &str,
    owner_name: &str,
    ann: &DocAnnotation,
    span: Span,
    out: &mut Vec<RawLintFinding>,
) -> Option<CanvasFrameRect> {
    let line = span.line.max(1);
    let col = span.col.max(1);

    if let Some((x, y, width, opt_height)) = ann.frame_spec() {
        let bad_w = width <= 0.0;
        let bad_h = opt_height.is_some_and(|h| h <= 0.0);
        if bad_w || bad_h {
            let h_val = opt_height.unwrap_or(0.0);
            let bad_dim = if bad_w && bad_h {
                format!("width `{}` and height `{}`", format_number(width), format_number(h_val))
            } else if bad_w {
                format!("width `{}`", format_number(width))
            } else {
                format!("height `{}`", format_number(h_val))
            };
            out.push(RawLintFinding {
                rule_id: "invalid-frame-bounds",
                category: RuleCategory::State,
                file: file.to_string(),
                line,
                col,
                message: format!(
                    "Canvas frame `{owner_name}` has non-positive `@frame` dimension: {bad_dim}."
                ),
                hint: Some(
                    "Set positive `width` (and positive `height` or `height: auto`) in `@frame(x: ..., y: ..., width: ..., height: ...)`."
                        .to_string(),
                ),
                related: Vec::new(),
                fix: None,
                fix_context: Some(json!({
                    "frameName": owner_name,
                    "x": x,
                    "y": y,
                    "width": width,
                    "height": opt_height,
                })),
            });
            return None;
        }
        // Auto-height frames are valid; skip static overlap math when height is dynamic.
        let height = opt_height?;
        return Some(CanvasFrameRect {
            name: owner_name.to_string(),
            x,
            y,
            width,
            height,
            line,
            col,
        });
    }

    out.push(RawLintFinding {
        rule_id: "invalid-frame-bounds",
        category: RuleCategory::State,
        file: file.to_string(),
        line,
        col,
        message: format!(
            "Canvas frame `{owner_name}` has malformed `@frame(...)`: expected finite numeric `x`, `y`, `width`, and `height`."
        ),
        hint: Some(
            "Use `@frame(x: 40, y: 40, width: 393, height: 852)` with four finite numbers."
                .to_string(),
        ),
        related: Vec::new(),
        fix: None,
        fix_context: Some(json!({ "frameName": owner_name })),
    });
    None
}

fn format_frame_annotation(x: f64, y: f64, width: f64, height: f64) -> String {
    format!(
        "@frame(x: {}, y: {}, width: {}, height: {})",
        format_number(x),
        format_number(y),
        format_number(width),
        format_number(height),
    )
}

fn format_rect_compact(r: &CanvasFrameRect) -> String {
    format!(
        "({}, {}, {}×{})",
        format_number(r.x),
        format_number(r.y),
        format_number(r.width),
        format_number(r.height),
    )
}

fn run_canvas_frame_rules(ctx: &LintContext<'_>, out: &mut Vec<RawLintFinding>) {
    for (file, doc) in &ctx.graph.documents {
        // 1. Extract & validate every explicit `@frame(...)` in this document.
        let mut valid_frames: Vec<CanvasFrameRect> = Vec::new();

        for comp in &doc.components {
            let candidate = comp
                .doc
                .as_ref()
                .and_then(|d| d.annotation("frame").map(|a| (a, comp.span)))
                .or_else(|| {
                    comp.render.as_ref().and_then(|r| {
                        r.doc
                            .as_ref()
                            .and_then(|d| d.annotation("frame").map(|a| (a, r.span)))
                    })
                });
            if let Some((ann, span)) = candidate {
                if let Some(rect) = validate_frame_annotation(file, &comp.name, ann, span, out) {
                    valid_frames.push(rect);
                }
            }
        }

        for (idx, frame) in doc.frames.iter().enumerate() {
            if let Some(ann) = frame.doc.as_ref().and_then(|d| d.annotation("frame")) {
                let name = frame
                    .name
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        if !frame.tag.is_empty() {
                            format!("{}#{}", frame.tag, idx + 1)
                        } else {
                            format!("frame#{}", idx + 1)
                        }
                    });
                if let Some(rect) = validate_frame_annotation(file, &name, ann, frame.span, out) {
                    valid_frames.push(rect);
                }
            }
        }

        if valid_frames.len() < 2 {
            continue;
        }

        // 2. Pairwise AABB overlap detection + globally collision-free single-pass placement.
        //
        // Separation of concerns:
        // - Collision detection ALWAYS checks `curr` against actual earlier frames (`valid_frames[0..i]`),
        //   so every reported rect, overlap area, and related span reflects the real source file with
        //   zero phantom collisions against virtual/relocated slots (including when an earlier frame is
        //   suppressed via `// pc-allow(no-overlapping-frames)`).
        // - Slot suggestion passes BOTH all other real frames AND `reserved` earlier suggestions as
        //   obstacles so applying all fixes in one pass produces a globally disjoint layout.
        let gap = infer_canvas_frame_gap(&valid_frames);
        let mut reserved: Vec<CanvasFrameRect> = Vec::new();

        for i in 0..valid_frames.len() {
            let curr = &valid_frames[i];
            let mut collisions: Vec<(&CanvasFrameRect, (f64, f64, f64, f64))> = Vec::new();
            for prev in &valid_frames[..i] {
                if let Some(ov) = frame_overlap_rect(curr, prev) {
                    collisions.push((prev, ov));
                }
            }

            if collisions.is_empty() {
                continue;
            }

            // Pick primary collider by largest overlap area (tie-break by document order).
            let (primary, primary_ov) = collisions
                .iter()
                .copied()
                .max_by(|a, b| {
                    let area_a = a.1.2 * a.1.3;
                    let area_b = b.1.2 * b.1.3;
                    area_a
                        .partial_cmp(&area_b)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap();

            // Global obstacle set: every other real frame + every previously reserved suggestion.
            let mut obstacles: Vec<CanvasFrameRect> =
                Vec::with_capacity(valid_frames.len() - 1 + reserved.len());
            obstacles.extend(valid_frames[..i].iter().cloned());
            obstacles.extend(valid_frames[i + 1..].iter().cloned());
            obstacles.extend(reserved.iter().cloned());

            let (sx, sy) = next_non_overlapping_frame_origin(
                &obstacles,
                curr.width,
                curr.height,
                Some(curr.y),
                gap,
            );
            let suggested_ann = format_frame_annotation(sx, sy, curr.width, curr.height);

            let ov_w = clean_coord(primary_ov.2);
            let ov_h = clean_coord(primary_ov.3);
            let message = if collisions.len() == 1 {
                format!(
                    "Canvas frame `{}` {} overlaps `{}` {} by {}×{}px.",
                    curr.name,
                    format_rect_compact(curr),
                    primary.name,
                    format_rect_compact(primary),
                    format_number(ov_w),
                    format_number(ov_h),
                )
            } else {
                format!(
                    "Canvas frame `{}` {} overlaps `{}` (by {}×{}px) and {} other frame(s).",
                    curr.name,
                    format_rect_compact(curr),
                    primary.name,
                    format_number(ov_w),
                    format_number(ov_h),
                    collisions.len() - 1,
                )
            };

            let related: Vec<DiagnosticSpan> = collisions
                .iter()
                .map(|(other, _)| DiagnosticSpan {
                    file: file.clone(),
                    line: other.line,
                    col: other.col,
                    label: format!(
                        "overlaps with `{}` {}",
                        other.name,
                        format_rect_compact(other)
                    ),
                })
                .collect();

            let collides_with_json: Vec<serde_json::Value> = collisions
                .iter()
                .map(|(other, (ox, oy, ow, oh))| {
                    json!({
                        "name": other.name,
                        "line": other.line,
                        "rect": { "x": other.x, "y": other.y, "width": other.width, "height": other.height },
                        "overlap": { "x": clean_coord(*ox), "y": clean_coord(*oy), "width": clean_coord(*ow), "height": clean_coord(*oh) },
                    })
                })
                .collect();

            out.push(RawLintFinding {
                rule_id: "no-overlapping-frames",
                category: RuleCategory::State,
                file: file.clone(),
                line: curr.line,
                col: curr.col,
                message,
                hint: Some(format!(
                    "Move `{}` to a clear spot on the canvas: `{suggested_ann}`.",
                    curr.name
                )),
                related,
                fix: Some(LintFix {
                    title: format!(
                        "Move `@frame` of `{}` to ({}, {}) to clear overlap",
                        curr.name,
                        format_number(sx),
                        format_number(sy),
                    ),
                    file: file.clone(),
                    start: 0,
                    end: 0,
                    line: curr.line,
                    col: curr.col,
                    target_text: Some("@frame(...)".to_string()),
                    replacement: suggested_ann.clone(),
                    safe: true,
                }),
                fix_context: Some(json!({
                    "frameName": curr.name,
                    "rect": { "x": curr.x, "y": curr.y, "width": curr.width, "height": curr.height },
                    "collidesWith": collides_with_json,
                    "overlap": {
                        "x": clean_coord(primary_ov.0),
                        "y": clean_coord(primary_ov.1),
                        "width": ov_w,
                        "height": ov_h,
                        "area": clean_coord(ov_w * ov_h),
                    },
                    "suggestedFrame": {
                        "x": sx,
                        "y": sy,
                        "width": curr.width,
                        "height": curr.height,
                        "annotation": suggested_ann,
                    },
                })),
            });

            // Reserve suggested slot so subsequent overlapping frames fan out without colliding.
            let mut slot = curr.clone();
            slot.x = sx;
            slot.y = sy;
            reserved.push(slot);
        }
    }
}
