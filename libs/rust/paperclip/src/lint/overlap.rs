//! Style & Component Fingerprinter:
//! - `prefer-mixin`: detects style blocks duplicating an existing public style mixin
//! - `redundant-mixin-override`: detects declarations re-stating an inherited mixin value
//! - `extract-mixin`: detects repeated visual style clusters across components
//! - `duplicate-component`: detects near-duplicate components ("why are my buttons different?")
//! - `repeated-trigger`: detects repeated inline media/container/ancestor triggers
//! - `override-abuse`: detects callers repeatedly overriding internal styles or deep paths

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::ast::*;
use crate::lint::config::RuleCategory;
use crate::lint::index::{canonical_expr_str, canonical_prop_key, ResolvedStyleView};
use crate::lint::report::DiagnosticSpan;
use crate::lint::{LintContext, RawLintFinding};
use crate::semantic::PcGraph;

/// Ubiquitous trivial flex-alignment boilerplate properties that shouldn't alone trigger
/// "repeated style cluster" spam unless paired with distinctive visual properties.
fn is_trivial_layout_prop(kebab: &str) -> bool {
    matches!(
        kebab,
        "display"
            | "flex-direction"
            | "align-items"
            | "justify-content"
            | "flex-shrink"
            | "flex-grow"
            | "flex"
            | "box-sizing"
    )
}

#[derive(Debug, Clone)]
struct StyleEntry {
    file: String,
    target: String,
    owner_label: String,
    span: Span,
    /// Canonical prop -> canonical resolved value string (for own declarations only).
    own_props: BTreeMap<String, String>,
    extended_mixins: BTreeSet<(String, String)>,
}

#[derive(Debug, Clone)]
struct MixinEntry {
    file: String,
    name: String,
    target: String,
    is_public: bool,
    props: BTreeMap<String, String>,
    span: Span,
}

#[derive(Debug, Clone)]
struct ComponentFingerprint {
    file: String,
    name: String,
    target: String,
    root_tag: String,
    slot_count: usize,
    child_tags: Vec<String>,
    root_styles: BTreeMap<String, String>,
    span: Span,
}

pub fn run_overlap_analysis(
    ctx: &LintContext<'_>,
    out: &mut Vec<RawLintFinding>,
    stats: &mut OverlapStats,
) {
    let graph = ctx.graph;
    let min_props = ctx.config.overlap_min_props.max(2);
    let min_ratio = (ctx.config.overlap_min_percent as f64 / 100.0).clamp(0.5, 1.0);

    // 1. Collect all public/local style mixins.
    let mut mixins: Vec<MixinEntry> = Vec::new();
    for (file, doc) in &graph.documents {
        let target = doc.effective_target().to_string();
        for st in &doc.styles {
            let Some(ref name) = st.name else {
                continue;
            };
            let view = ResolvedStyleView::from_style_block(graph, file, st);
            let props = normalize_view_map(graph, &view);
            if props.len() >= 3 {
                mixins.push(MixinEntry {
                    file: file.clone(),
                    name: name.clone(),
                    target: target.clone(),
                    is_public: st.is_public,
                    props,
                    span: st.span,
                });
            }
        }
    }

    // 2. Collect all element base style blocks + check `redundant-mixin-override` and `override-abuse`.
    let mut style_entries: Vec<StyleEntry> = Vec::new();
    let mut comp_fps: Vec<ComponentFingerprint> = Vec::new();
    let mut trigger_sites: BTreeMap<String, Vec<(String, Span)>> = BTreeMap::new();
    let mut override_sites_by_component: BTreeMap<(String, String), Vec<(String, String, Span)>> =
        BTreeMap::new();

    for (file, doc) in &graph.documents {
        let target = doc.effective_target().to_string();
        for comp in &doc.components {
            // Track repeated complex triggers (`@media`, `@container`, `.dark &`).
            for v in &comp.variants {
                let triggers = match &v.kind {
                    VariantKind::Boolean { triggers, .. }
                    | VariantKind::Exclusive { triggers, .. } => triggers,
                };
                for combo in triggers {
                    for atom in combo {
                        if let TriggerAtom::Str(s) = atom {
                            if s.starts_with('@') || s.contains('&') {
                                trigger_sites
                                    .entry(s.clone())
                                    .or_default()
                                    .push((file.clone(), v.span));
                            }
                        }
                    }
                }
            }

            if let Some(ref render) = comp.render {
                let root_view = ResolvedStyleView::from_element_base(graph, file, render);
                let root_styles = normalize_view_map(graph, &root_view);
                if root_styles.len() >= min_props && render.namespace.is_none() {
                    let (slot_count, child_tags) = summarize_children(render);
                    comp_fps.push(ComponentFingerprint {
                        file: file.clone(),
                        name: comp.name.clone(),
                        target: target.clone(),
                        root_tag: render.tag.clone(),
                        slot_count,
                        child_tags,
                        root_styles,
                        span: comp.span,
                    });
                }

                collect_element_entries(
                    graph,
                    file,
                    &target,
                    &comp.name,
                    render,
                    &mut style_entries,
                    &mut override_sites_by_component,
                    out,
                );
            }
        }
    }

    // 3. `prefer-mixin`: check if any element's own base style duplicates an existing mixin.
    for entry in &style_entries {
        if entry.own_props.len() < 3 {
            continue;
        }
        let mut best: Option<(&MixinEntry, usize, Vec<String>, Vec<String>)> = None;
        for mx in &mixins {
            if mx.target != entry.target {
                continue;
            }
            if mx.file != entry.file && !mx.is_public {
                continue;
            }
            if entry.extended_mixins.contains(&(mx.file.clone(), mx.name.clone())) {
                continue;
            }
            let shared: Vec<String> = mx
                .props
                .iter()
                .filter(|(k, v)| entry.own_props.get(*k) == Some(*v))
                .map(|(k, _)| k.clone())
                .collect();
            let ratio = shared.len() as f64 / mx.props.len() as f64;
            let has_visual = shared.iter().any(|k| !is_trivial_layout_prop(k));
            if shared.len() >= 3 && ratio >= min_ratio && (has_visual || shared.len() == mx.props.len()) {
                let diff: Vec<String> = mx
                    .props
                    .keys()
                    .filter(|k| !shared.contains(k))
                    .cloned()
                    .collect();
                let replace = match &best {
                    None => true,
                    Some((_, best_n, _, _)) => shared.len() > *best_n,
                };
                if replace {
                    best = Some((mx, shared.len(), shared, diff));
                }
            }
        }

        if let Some((mx, shared_count, shared_keys, diff_keys)) = best {
            stats.mixin_reuse_opportunities += 1;
            let mixin_ref = format_mixin_ref(graph, &entry.file, &mx.file, &mx.name);
            out.push(RawLintFinding {
                rule_id: "prefer-mixin",
                category: RuleCategory::Reuse,
                file: entry.file.clone(),
                line: entry.span.line,
                col: entry.span.col,
                message: format!(
                    "`{}` duplicates {}/{} declarations of existing style mixin `{mixin_ref}`.",
                    entry.owner_label,
                    shared_count,
                    mx.props.len()
                ),
                hint: Some(format!(
                    "Use `style extends {mixin_ref}` and remove the duplicated declarations ({}).",
                    shared_keys.join(", ")
                )),
                related: vec![DiagnosticSpan {
                    file: mx.file.clone(),
                    line: mx.span.line,
                    col: mx.span.col,
                    label: format!("existing mixin `{}`", mx.name),
                }],
                fix: None,
                fix_context: Some(json!({
                    "candidateMixin": mixin_ref,
                    "mixinFile": mx.file,
                    "sharedDecls": shared_keys,
                    "diffDecls": diff_keys,
                })),
            });
        }
    }

    // 4. `extract-mixin`: find repeated visual style clusters across distinct components.
    let mut reported_cluster_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    for i in 0..style_entries.len() {
        let a = &style_entries[i];
        if a.own_props.len() < min_props {
            continue;
        }
        let mut best_match: Option<(usize, Vec<String>)> = None;
        for j in (i + 1)..style_entries.len() {
            let b = &style_entries[j];
            if a.target != b.target || a.owner_label == b.owner_label || b.own_props.len() < min_props
            {
                continue;
            }
            let shared: Vec<String> = a
                .own_props
                .iter()
                .filter(|(k, v)| b.own_props.get(*k) == Some(*v))
                .map(|(k, _)| k.clone())
                .collect();
            let non_trivial = shared.iter().filter(|k| !is_trivial_layout_prop(k)).count();
            let denom = a.own_props.len().min(b.own_props.len()) as f64;
            let ratio = shared.len() as f64 / denom;
            if shared.len() >= min_props && non_trivial >= 2 && ratio >= min_ratio {
                let replace = match &best_match {
                    None => true,
                    Some((_, prev)) => shared.len() > prev.len(),
                };
                if replace {
                    best_match = Some((j, shared));
                }
            }
        }
        if let Some((j, shared)) = best_match {
            let b = &style_entries[j];
            let pair_key = (
                format!("{}:{}", a.file, a.owner_label),
                format!("{}:{}", b.file, b.owner_label),
            );
            if reported_cluster_pairs.insert(pair_key) {
                stats.overlap_clusters += 1;
                out.push(RawLintFinding {
                    rule_id: "extract-mixin",
                    category: RuleCategory::Reuse,
                    file: a.file.clone(),
                    line: a.span.line,
                    col: a.span.col,
                    message: format!(
                        "`{}` shares {} identical style declarations with `{}`.",
                        a.owner_label,
                        shared.len(),
                        b.owner_label
                    ),
                    hint: Some(format!(
                        "Extract shared declarations ({}) into a reusable `public style` mixin and extend it in both places.",
                        shared.join(", ")
                    )),
                    related: vec![DiagnosticSpan {
                        file: b.file.clone(),
                        line: b.span.line,
                        col: b.span.col,
                        label: format!("overlapping style in `{}`", b.owner_label),
                    }],
                    fix: None,
                    fix_context: Some(json!({
                        "peerFile": b.file,
                        "peerOwner": b.owner_label,
                        "sharedDecls": shared,
                    })),
                });
            }
        }
    }

    // 5. `duplicate-component`: "why are my buttons different?" near-duplicate component detector.
    // Cluster duplicates under their earliest canonical component so N identical components emit
    // O(N) findings instead of O(N^2) all-pairs warnings (prevents multi-MB blowups on 100+ artboards).
    let mut matched_as_dup: BTreeSet<usize> = BTreeSet::new();
    for i in 0..comp_fps.len() {
        if matched_as_dup.contains(&i) {
            continue;
        }
        let a = &comp_fps[i];
        for j in (i + 1)..comp_fps.len() {
            if matched_as_dup.contains(&j) {
                continue;
            }
            let b = &comp_fps[j];
            if a.target != b.target || a.root_tag != b.root_tag {
                continue;
            }
            let union_keys: BTreeSet<&String> =
                a.root_styles.keys().chain(b.root_styles.keys()).collect();
            if union_keys.len() < min_props {
                continue;
            }
            let mut same = Vec::new();
            let mut drifted = Vec::new();
            for k in &union_keys {
                match (a.root_styles.get(*k), b.root_styles.get(*k)) {
                    (Some(va), Some(vb)) if va == vb => same.push((*k).clone()),
                    (Some(va), Some(vb)) => drifted.push(format!("{k}: `{va}` vs `{vb}`")),
                    _ => {}
                }
            }
            let non_trivial_same = same.iter().filter(|k| !is_trivial_layout_prop(k)).count();
            let similarity = same.len() as f64 / union_keys.len() as f64;
            let same_shape = a.slot_count == b.slot_count && a.child_tags == b.child_tags;
            let threshold = if same_shape { min_ratio } else { (min_ratio + 0.08).min(0.95) };
            if same.len() >= min_props && non_trivial_same >= 2 && similarity >= threshold {
                matched_as_dup.insert(j);
                stats.near_duplicate_components += 1;
                let pct = (similarity * 100.0).round() as usize;
                let drift_note = if drifted.is_empty() {
                    "identical root styles".to_string()
                } else {
                    format!("drifted on {}", drifted.join(", "))
                };
                out.push(RawLintFinding {
                    rule_id: "duplicate-component",
                    category: RuleCategory::Reuse,
                    file: a.file.clone(),
                    line: a.span.line,
                    col: a.span.col,
                    message: format!(
                        "Component `{}` and `{}` share `<{}>` root with {pct}% style overlap ({drift_note}).",
                        a.name, b.name, a.root_tag
                    ),
                    hint: Some(format!(
                        "Unify `{}` and `{}` into a single component with variants, or share a common `public style` mixin.",
                        a.name, b.name
                    )),
                    related: vec![DiagnosticSpan {
                        file: b.file.clone(),
                        line: b.span.line,
                        col: b.span.col,
                        label: format!("similar component `{}`", b.name),
                    }],
                    fix: None,
                    fix_context: Some(json!({
                        "componentA": a.name,
                        "componentB": b.name,
                        "peerFile": b.file,
                        "similarityPercent": pct,
                        "driftedProps": drifted,
                    })),
                });
            }
        }
    }

    // 6. `repeated-trigger`: repeated complex `@media` / `@container` / ancestor queries.
    for (query, sites) in trigger_sites {
        if sites.len() >= 3 {
            let first = &sites[0];
            out.push(RawLintFinding {
                rule_id: "repeated-trigger",
                category: RuleCategory::Reuse,
                file: first.0.clone(),
                line: first.1.line,
                col: first.1.col,
                message: format!(
                    "Trigger query `\"{query}\"` is repeated {} times across the workspace.",
                    sites.len()
                ),
                hint: Some(
                    "Extract this query into a reusable `public trigger` so breakpoints stay consistent.".to_string(),
                ),
                related: sites
                    .iter()
                    .skip(1)
                    .take(3)
                    .map(|(f, sp)| DiagnosticSpan {
                        file: f.clone(),
                        line: sp.line,
                        col: sp.col,
                        label: "duplicate trigger query".to_string(),
                    })
                    .collect(),
                fix: None,
                fix_context: None,
            });
        }
    }

    // 7. `override-abuse`: callers repeatedly overriding styles on the same component.
    for ((owner_file, comp_name), sites) in override_sites_by_component {
        if sites.len() >= 3 {
            let first = &sites[0];
            out.push(RawLintFinding {
                rule_id: "override-abuse",
                category: RuleCategory::Reuse,
                file: first.0.clone(),
                line: first.2.line,
                col: first.2.col,
                message: format!(
                    "Component `{comp_name}` has style `override`s at {} separate call sites.",
                    sites.len()
                ),
                hint: Some(format!(
                    "Promote the repeated customization into a first-class `variant` or `prop` on `{comp_name}` ({owner_file})."
                )),
                related: sites
                    .iter()
                    .skip(1)
                    .take(3)
                    .map(|(f, path, sp)| DiagnosticSpan {
                        file: f.clone(),
                        line: sp.line,
                        col: sp.col,
                        label: format!("override `{path}`"),
                    })
                    .collect(),
                fix: None,
                fix_context: None,
            });
        }
    }
}

#[derive(Debug, Default)]
pub struct OverlapStats {
    pub mixin_reuse_opportunities: usize,
    pub overlap_clusters: usize,
    pub near_duplicate_components: usize,
}

#[allow(clippy::too_many_arguments)]
fn collect_element_entries(
    graph: &PcGraph,
    file: &str,
    target: &str,
    comp_name: &str,
    el: &ElementNode,
    entries: &mut Vec<StyleEntry>,
    override_sites: &mut BTreeMap<(String, String), Vec<(String, String, Span)>>,
    out: &mut Vec<RawLintFinding>,
) {
    let label = match &el.name {
        Some(n) => format!("{comp_name}.{n}"),
        None => format!("{comp_name}.<{}>", el.tag),
    };

    // Check `redundant-mixin-override` and collect own vs merged base declarations.
    let mut own_props = BTreeMap::new();
    let mut extended_mixins = BTreeSet::new();
    let mut base_span = el.span;

    for st in &el.styles {
        if !st.is_base() {
            continue;
        }
        base_span = st.span;
        let mut mixin_view = ResolvedStyleView::default();
        for ext in &st.extends {
            if let Some((owner_file, mx)) = graph.resolve_style_mixin(file, ext) {
                extended_mixins.insert((owner_file.clone(), mx.name.clone().unwrap_or_default()));
                let mv = ResolvedStyleView::from_style_block(graph, &owner_file, mx);
                for (k, v) in mv.decls {
                    mixin_view.decls.insert(k, v);
                }
            }
        }
        for d in &st.declarations {
            let key = canonical_prop_key(&d.name);
            let resolved_own = canonical_expr_str(&graph.resolve_expr(file, &d.value));
            if let Some((mx_file, _, mx_expr, _, _)) = mixin_view.get(&key) {
                let resolved_mx = canonical_expr_str(&graph.resolve_expr(mx_file, mx_expr));
                if resolved_own == resolved_mx {
                    out.push(RawLintFinding {
                        rule_id: "redundant-mixin-override",
                        category: RuleCategory::Reuse,
                        file: file.to_string(),
                        line: d.span.line,
                        col: d.span.col,
                        message: format!(
                            "`{}: {}` repeats the exact value already inherited from extended mixin.",
                            d.name, resolved_own
                        ),
                        hint: Some(format!("Remove redundant `{}` declaration.", d.name)),
                        related: Vec::new(),
                        fix: None,
                        fix_context: None,
                    });
                }
            }
            own_props.insert(key, resolved_own);
        }
    }

    if !own_props.is_empty() {
        entries.push(StyleEntry {
            file: file.to_string(),
            target: target.to_string(),
            owner_label: label,
            span: base_span,
            own_props,
            extended_mixins,
        });
    }

    // Track `override` abuse (deep override paths + repeated caller overrides).
    if let Some((owner_file, comp)) =
        graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
    {
        for ov in &el.overrides {
            if ov.path.len() >= 3 {
                out.push(RawLintFinding {
                    rule_id: "override-abuse",
                    category: RuleCategory::Reuse,
                    file: file.to_string(),
                    line: ov.span.line,
                    col: ov.span.col,
                    message: format!(
                        "Deep override path `override {}` couples caller to internal structure of `{}`.",
                        ov.path.join("."),
                        comp.name
                    ),
                    hint: Some(format!(
                        "Expose a clean `prop`, `variant`, or `slot` on `{}` instead of reaching {} levels deep.",
                        comp.name,
                        ov.path.len()
                    )),
                    related: Vec::new(),
                    fix: None,
                    fix_context: None,
                });
            }
            if !ov.styles.is_empty() {
                override_sites
                    .entry((owner_file.clone(), comp.name.clone()))
                    .or_default()
                    .push((file.to_string(), ov.path.join("."), ov.span));
            }
        }
    }

    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_element_entries(
                graph,
                file,
                target,
                comp_name,
                cel,
                entries,
                override_sites,
                out,
            ),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_element_entries(
                            graph,
                            file,
                            target,
                            comp_name,
                            nel,
                            entries,
                            override_sites,
                            out,
                        );
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn normalize_view_map(graph: &PcGraph, view: &ResolvedStyleView) -> BTreeMap<String, String> {
    view.decls
        .iter()
        .map(|(k, (owner, _, expr, _, _))| (k.clone(), canonical_expr_str(&graph.resolve_expr(owner, expr))))
        .collect()
}

fn summarize_children(el: &ElementNode) -> (usize, Vec<String>) {
    let mut slots = 0usize;
    let mut tags = Vec::new();
    for ch in &el.children {
        match ch {
            ChildNode::Slot { .. } => slots += 1,
            ChildNode::Element(cel) => tags.push(cel.tag.clone()),
            ChildNode::Text { .. } => tags.push("#text".to_string()),
            ChildNode::Insert { .. } => {}
        }
    }
    (slots, tags)
}

fn format_mixin_ref(graph: &PcGraph, from_file: &str, mixin_file: &str, mixin_name: &str) -> String {
    if from_file == mixin_file {
        return mixin_name.to_string();
    }
    if let Some(doc) = graph.documents.get(from_file) {
        for imp in &doc.imports {
            if let Some((target, _)) = graph.resolve_import_doc(from_file, &imp.namespace) {
                if target == mixin_file {
                    return format!("{}.{}", imp.namespace, mixin_name);
                }
            }
        }
    }
    format!("{mixin_file}::{mixin_name}")
}
