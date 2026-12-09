//! Selective-only cross-graph reconciliation (inlines ONLY diverged/deleted tokens, mixins & children).

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;
use crate::graph_mutate::compute_relative_import;
use crate::semantic::PcGraph;
use crate::serialize::serialize_document;

use super::lineage::collect_element_dependency_cone;
use super::GraftWarning;

// ═════════════════════════════════════════════════════════════════════════════
// 3. Recursive Expansion & Selective Inlining Helpers
// ═════════════════════════════════════════════════════════════════════════════

#[allow(clippy::too_many_arguments)]
pub(super) fn detach_and_reconcile_element(
    head: &PcGraph,
    past: &PcGraph,
    dest_file: &str,
    past_file: &str,
    past_instance: &ElementNode,
    head_instance_override: Option<&ElementNode>,
    needed_imports: &mut BTreeMap<String, String>,
    warnings: &mut Vec<GraftWarning>,
    depth: usize,
) -> ElementNode {
    if depth > 12 {
        return past_instance.clone();
    }

    if let Some((comp_file, comp)) =
        past.resolve_component(past_file, past_instance.namespace.as_deref(), &past_instance.tag)
    {
        if let Some(ref comp_root) = comp.render {
            // Build effective prop bindings: component defaults -> past_instance args -> head_instance args (when preserving HEAD props)
            let mut prop_env: BTreeMap<String, Expr> = BTreeMap::new();
            for (ns, p) in comp.all_props() {
                if let Some(ref def) = p.default {
                    let key = match ns {
                        Some(n) => format!("{n}.{}", p.name),
                        None => p.name.clone(),
                    };
                    prop_env.insert(key, past.resolve_expr(&comp_file, def));
                }
            }
            for (k, v) in &past_instance.args {
                prop_env.insert(k.clone(), past.resolve_expr(past_file, v));
            }
            if let Some(h_inst) = head_instance_override {
                for (k, v) in &h_inst.args {
                    prop_env.insert(k.clone(), head.resolve_expr(dest_file, v));
                }
            }

            // Warn if the component declares programmatic variants that cannot live on a detached primitive
            let has_programmatic_variants = comp.variants.iter().any(|v| match &v.kind {
                VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => {
                    triggers.is_empty()
                }
            });
            if has_programmatic_variants {
                warnings.push(GraftWarning {
                    code: "graft.detach_programmatic_variants".to_string(),
                    message: format!(
                        "Component `{}` uses programmatic variants; Detach folds base styles only (use Fork to preserve all variants).",
                        comp.name
                    ),
                });
            }

            // Gather slot inserts (prefer HEAD's current slot children when preserving HEAD props)
            let slot_source = head_instance_override.unwrap_or(past_instance);
            let inserts = collect_slot_inserts(slot_source);

            // Reconcile component root against HEAD with prop substitution + selective inlining
            let mut out = reconcile_subtree_for_host(
                head,
                past,
                dest_file,
                &comp_file,
                comp_root,
                &prop_env,
                needed_imports,
                warnings,
                false,
                depth + 1,
            );

            // Preserve instance-level styles from `past_instance` (reconciled for HEAD)
            for sb in &past_instance.styles {
                if let Some(reconciled_sb) = reconcile_style_block(
                    head,
                    past,
                    dest_file,
                    past_file,
                    sb,
                    &prop_env,
                    needed_imports,
                    false,
                ) {
                    out.styles.push(reconciled_sb);
                }
            }

            // Apply BOTH root-level (`path.is_empty()`) AND nested (`override a.b { ... }`) overrides
            // from `past_instance` onto the expanded concrete subtree.
            for ov in &past_instance.overrides {
                apply_override_to_detached_tree(
                    &mut out,
                    &ov.path,
                    ov,
                    head,
                    past,
                    dest_file,
                    past_file,
                    &prop_env,
                    needed_imports,
                );
            }
            // When preserving HEAD content/props, carry over HEAD's text overrides (e.g.
            // `override btnText { text "Start Free Trial" }`) so live copy isn't clobbered.
            if let Some(h_inst) = head_instance_override {
                for ov in &h_inst.overrides {
                    if let Some(ref txt) = ov.text {
                        let resolved_txt = head.resolve_expr(dest_file, txt);
                        apply_text_override_at_path(&mut out, &ov.path, resolved_txt);
                    }
                }
            }

            // Substitute `slot` placeholders with caller `insert` children
            substitute_slots_in_children(&mut out.children, &inserts);
            return out;
        }
    }

    // Primitive element: reconcile styles, args, and children directly
    reconcile_subtree_for_host(
        head,
        past,
        dest_file,
        past_file,
        past_instance,
        &BTreeMap::new(),
        needed_imports,
        warnings,
        false,
        depth + 1,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn reconcile_subtree_for_host(
    head: &PcGraph,
    past: &PcGraph,
    dest_file: &str,
    past_file: &str,
    el: &ElementNode,
    prop_env: &BTreeMap<String, Expr>,
    needed_imports: &mut BTreeMap<String, String>,
    warnings: &mut Vec<GraftWarning>,
    keep_variant_styles: bool,
    depth: usize,
) -> ElementNode {
    // Check if this nested element is itself a component instance in `past`
    if depth > 0 {
        if let Some((past_comp_file, past_comp)) =
            past.resolve_component(past_file, el.namespace.as_deref(), &el.tag)
        {
            // Can we keep this nested component reference cleanly in `HEAD`?
            let unchanged_in_head = head
                .documents
                .get(&past_comp_file)
                .and_then(|d| d.components.iter().find(|c| c.name == past_comp.name))
                .is_some_and(|head_comp| {
                    (past_comp_file == dest_file || head_comp.is_public)
                        && components_semantically_identical(head, past, &past_comp_file, head_comp, past_comp)
                });

            if unchanged_in_head {
                let mut kept = el.clone();
                kept.namespace = if past_comp_file == dest_file {
                    None
                } else {
                    Some(resolve_or_alloc_alias(head, dest_file, &past_comp_file, needed_imports))
                };
                kept.args = kept
                    .args
                    .into_iter()
                    .map(|(k, v)| {
                        (
                            k,
                            reconcile_expr(head, past, dest_file, past_file, &v, prop_env, needed_imports),
                        )
                    })
                    .collect();
                kept.styles = kept
                    .styles
                    .into_iter()
                    .filter_map(|sb| {
                        reconcile_style_block(
                            head,
                            past,
                            dest_file,
                            past_file,
                            &sb,
                            prop_env,
                            needed_imports,
                            keep_variant_styles,
                        )
                    })
                    .collect();
                kept.children = reconcile_children(
                    head,
                    past,
                    dest_file,
                    past_file,
                    &kept.children,
                    prop_env,
                    needed_imports,
                    warnings,
                    keep_variant_styles,
                    depth + 1,
                );
                return kept;
            } else {
                // Diverged or deleted nested component -> recursively detach & inline!
                return detach_and_reconcile_element(
                    head,
                    past,
                    dest_file,
                    past_file,
                    el,
                    None,
                    needed_imports,
                    warnings,
                    depth + 1,
                );
            }
        }
    }

    let mut out = el.clone();
    out.args = out
        .args
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                reconcile_expr(head, past, dest_file, past_file, &v, prop_env, needed_imports),
            )
        })
        .collect();
    out.styles = out
        .styles
        .into_iter()
        .filter_map(|sb| {
            reconcile_style_block(
                head,
                past,
                dest_file,
                past_file,
                &sb,
                prop_env,
                needed_imports,
                keep_variant_styles,
            )
        })
        .collect();
    out.children = reconcile_children(
        head,
        past,
        dest_file,
        past_file,
        &out.children,
        prop_env,
        needed_imports,
        warnings,
        keep_variant_styles,
        depth + 1,
    );
    out
}

#[allow(clippy::too_many_arguments)]
fn reconcile_children(
    head: &PcGraph,
    past: &PcGraph,
    dest_file: &str,
    past_file: &str,
    children: &[ChildNode],
    prop_env: &BTreeMap<String, Expr>,
    needed_imports: &mut BTreeMap<String, String>,
    warnings: &mut Vec<GraftWarning>,
    keep_variant_styles: bool,
    depth: usize,
) -> Vec<ChildNode> {
    children
        .iter()
        .map(|ch| match ch {
            ChildNode::Element(el) => ChildNode::Element(reconcile_subtree_for_host(
                head,
                past,
                dest_file,
                past_file,
                el,
                prop_env,
                needed_imports,
                warnings,
                keep_variant_styles,
                depth,
            )),
            ChildNode::Text {
                id,
                name,
                value,
                styles,
                span,
            } => ChildNode::Text {
                id: id.clone(),
                name: name.clone(),
                value: reconcile_expr(head, past, dest_file, past_file, value, prop_env, needed_imports),
                styles: styles
                    .iter()
                    .filter_map(|sb| {
                        reconcile_style_block(
                            head,
                            past,
                            dest_file,
                            past_file,
                            sb,
                            prop_env,
                            needed_imports,
                            keep_variant_styles,
                        )
                    })
                    .collect(),
                span: *span,
            },
            ChildNode::Slot {
                id,
                name,
                styles,
                children,
                span,
            } => ChildNode::Slot {
                id: id.clone(),
                name: name.clone(),
                styles: styles
                    .iter()
                    .filter_map(|sb| {
                        reconcile_style_block(
                            head,
                            past,
                            dest_file,
                            past_file,
                            sb,
                            prop_env,
                            needed_imports,
                            keep_variant_styles,
                        )
                    })
                    .collect(),
                children: reconcile_children(
                    head,
                    past,
                    dest_file,
                    past_file,
                    children,
                    prop_env,
                    needed_imports,
                    warnings,
                    keep_variant_styles,
                    depth,
                ),
                span: *span,
            },
            ChildNode::Insert {
                id,
                name,
                children,
                span,
            } => ChildNode::Insert {
                id: id.clone(),
                name: name.clone(),
                children: reconcile_children(
                    head,
                    past,
                    dest_file,
                    past_file,
                    children,
                    prop_env,
                    needed_imports,
                    warnings,
                    keep_variant_styles,
                    depth,
                ),
                span: *span,
            },
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn reconcile_style_block(
    head: &PcGraph,
    past: &PcGraph,
    dest_file: &str,
    past_file: &str,
    sb: &StyleBlock,
    prop_env: &BTreeMap<String, Expr>,
    needed_imports: &mut BTreeMap<String, String>,
    keep_variant_styles: bool,
) -> Option<StyleBlock> {
    if !keep_variant_styles && !sb.variant_combos.is_empty() {
        return None;
    }

    let mut out = sb.clone();
    let mut kept_extends = Vec::new();
    let mut inlined_decls: Vec<Decl> = Vec::new();

    for ext in &sb.extends {
        if let Some((m_file, past_mixin)) = past.resolve_style_mixin(past_file, ext) {
            let past_flat = flatten_mixin_decls(past, &m_file, past_mixin, 0);
            // Check if the exact same mixin exists in HEAD with identical resolved declarations
            let mixin_segs = strip_import_prefix_if_imported(past, past_file, ext, &m_file);
            let same_in_head = head
                .documents
                .get(&m_file)
                .and_then(|_| {
                    let probe_path = RefPath {
                        segments: mixin_segs.clone(),
                    };
                    // Resolve inside m_file directly
                    head.resolve_style_mixin(&m_file, &probe_path)
                })
                .is_some_and(|(_, head_mixin)| {
                    (m_file == dest_file || head_mixin.is_public)
                        && flatten_mixin_decls(head, &m_file, head_mixin, 0) == past_flat
                });

            if same_in_head {
                let rewritten = rewrite_ref_for_dest(head, dest_file, &m_file, &mixin_segs, needed_imports);
                kept_extends.push(rewritten);
            } else {
                // Diverged or deleted mixin -> inline its resolved declarations!
                for (k, v) in past_flat {
                    let rec_val = reconcile_expr(head, past, dest_file, &m_file, &v, prop_env, needed_imports);
                    inlined_decls.push(Decl {
                        id: format!("inlined:{k}"),
                        name: k,
                        value: rec_val,
                        span: Span::default(),
                    });
                }
            }
        }
    }

    let mut final_decls = inlined_decls;
    for decl in &sb.declarations {
        let val = reconcile_expr(head, past, dest_file, past_file, &decl.value, prop_env, needed_imports);
        if let Some(existing) = final_decls.iter_mut().find(|d| d.name == decl.name) {
            existing.value = val;
        } else {
            let mut d = decl.clone();
            d.value = val;
            final_decls.push(d);
        }
    }

    out.extends = kept_extends;
    out.declarations = final_decls;
    Some(out)
}

pub(super) fn reconcile_expr(
    head: &PcGraph,
    past: &PcGraph,
    dest_file: &str,
    past_file: &str,
    expr: &Expr,
    prop_env: &BTreeMap<String, Expr>,
    needed_imports: &mut BTreeMap<String, String>,
) -> Expr {
    match expr {
        Expr::Keyword(name) => {
            if let Some(bound) = prop_env.get(name) {
                return bound.clone();
            }
            expr.clone()
        }
        Expr::Reference(path) => {
            let key = path.display();
            if let Some(bound) = prop_env.get(&key) {
                return bound.clone();
            }
            // Could also be a token reference
            reconcile_token_expr(head, past, dest_file, past_file, path, false, needed_imports)
                .unwrap_or_else(|| expr.clone())
        }
        Expr::Var(path) => {
            reconcile_token_expr(head, past, dest_file, past_file, path, true, needed_imports)
                .unwrap_or_else(|| expr.clone())
        }
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: reconcile_expr(head, past, dest_file, past_file, &a.value, prop_env, needed_imports),
                })
                .collect(),
        },
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| reconcile_expr(head, past, dest_file, past_file, i, prop_env, needed_imports))
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| reconcile_expr(head, past, dest_file, past_file, i, prop_env, needed_imports))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| reconcile_expr(head, past, dest_file, past_file, i, prop_env, needed_imports))
                .collect(),
        ),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        reconcile_expr(head, past, dest_file, past_file, v, prop_env, needed_imports),
                    )
                })
                .collect(),
        ),
        Expr::Range { min, max } => Expr::Range {
            min: Box::new(reconcile_expr(head, past, dest_file, past_file, min, prop_env, needed_imports)),
            max: Box::new(reconcile_expr(head, past, dest_file, past_file, max, prop_env, needed_imports)),
        },
        other => other.clone(),
    }
}

/// Selective token reconciliation:
/// - If the token exists in `HEAD` at the same file with the EXACT same resolved value,
///   keep the clean `var(...)` reference (rewriting its import alias for `dest_file`).
/// - Otherwise (token diverged or deleted in `HEAD`), inline `past`'s exact resolved value!
fn reconcile_token_expr(
    head: &PcGraph,
    past: &PcGraph,
    dest_file: &str,
    past_file: &str,
    path: &RefPath,
    is_var: bool,
    needed_imports: &mut BTreeMap<String, String>,
) -> Option<Expr> {
    let (t_file, past_tok) = past.resolve_token(past_file, path)?;
    let past_resolved = past.resolve_expr(&t_file, &past_tok.value);
    let local_segs = strip_import_prefix_if_imported(past, past_file, path, &t_file);
    let probe = RefPath {
        segments: local_segs.clone(),
    };

    let unchanged_in_head = head
        .resolve_token(&t_file, &probe)
        .is_some_and(|(_, head_tok)| {
            (t_file == dest_file || head_tok.is_public)
                && head.resolve_expr(&t_file, &head_tok.value) == past_resolved
        });

    if unchanged_in_head {
        let rewritten = rewrite_ref_for_dest(head, dest_file, &t_file, &local_segs, needed_imports);
        Some(if is_var {
            Expr::Var(rewritten)
        } else {
            Expr::Reference(rewritten)
        })
    } else {
        Some(past_resolved)
    }
}

fn flatten_mixin_decls(
    graph: &PcGraph,
    file: &str,
    mixin: &StyleBlock,
    depth: usize,
) -> Vec<(String, Expr)> {
    if depth > 12 {
        return Vec::new();
    }
    let mut out: Vec<(String, Expr)> = Vec::new();
    for ext in &mixin.extends {
        if let Some((mf, parent)) = graph.resolve_style_mixin(file, ext) {
            for (k, v) in flatten_mixin_decls(graph, &mf, parent, depth + 1) {
                if let Some(slot) = out.iter_mut().find(|(ek, _)| ek == &k) {
                    slot.1 = v;
                } else {
                    out.push((k, v));
                }
            }
        }
    }
    for d in &mixin.declarations {
        let resolved = graph.resolve_expr(file, &d.value);
        if let Some(slot) = out.iter_mut().find(|(ek, _)| ek == &d.name) {
            slot.1 = resolved;
        } else {
            out.push((d.name.clone(), resolved));
        }
    }
    out
}

fn components_semantically_identical(
    head: &PcGraph,
    past: &PcGraph,
    file: &str,
    a: &ComponentDecl,
    b: &ComponentDecl,
) -> bool {
    let mut doc_a = Document::default();
    doc_a.components.push(a.clone());
    let mut doc_b = Document::default();
    doc_b.components.push(b.clone());
    if serialize_document(&doc_a) != serialize_document(&doc_b) {
        return false;
    }
    // Also verify the component's cone hashes match across head & past
    if let (Some(ra), Some(rb)) = (&a.render, &b.render) {
        let ca = collect_element_dependency_cone(head, file, &ra.id);
        let cb = collect_element_dependency_cone(past, file, &rb.id);
        return ca.map(|c| c.cone_hash) == cb.map(|c| c.cone_hash);
    }
    true
}

fn strip_import_prefix_if_imported(
    graph: &PcGraph,
    from_file: &str,
    path: &RefPath,
    target_file: &str,
) -> Vec<String> {
    if path.segments.len() >= 2 {
        if let Some((imp_file, _)) = graph.resolve_import_doc(from_file, &path.segments[0]) {
            if imp_file == target_file {
                return path.segments[1..].to_vec();
            }
        }
    }
    path.segments.clone()
}

fn resolve_or_alloc_alias(
    head: &PcGraph,
    dest_file: &str,
    target_file: &str,
    needed_imports: &mut BTreeMap<String, String>,
) -> String {
    if let Some(existing) = needed_imports.get(target_file) {
        return existing.clone();
    }
    if let Some(doc) = head.documents.get(dest_file) {
        for imp in &doc.imports {
            if head.resolve_import_path(dest_file, imp) == target_file {
                return imp.namespace.clone();
            }
        }
    }
    let stem = std::path::Path::new(target_file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imp")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect::<String>();
    let base = if stem.is_empty() || stem.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("imp_{stem}")
    } else {
        stem
    };
    let used: BTreeSet<String> = head
        .documents
        .get(dest_file)
        .map(|d| d.imports.iter().map(|i| i.namespace.clone()).collect())
        .unwrap_or_default();
    let mut candidate = base.clone();
    let mut n = 2usize;
    while used.contains(&candidate) || needed_imports.values().any(|v| v == &candidate) {
        candidate = format!("{base}{n}");
        n += 1;
    }
    needed_imports.insert(target_file.to_string(), candidate.clone());
    candidate
}

fn rewrite_ref_for_dest(
    head: &PcGraph,
    dest_file: &str,
    target_file: &str,
    local_segs: &[String],
    needed_imports: &mut BTreeMap<String, String>,
) -> RefPath {
    if target_file == dest_file {
        RefPath {
            segments: local_segs.to_vec(),
        }
    } else {
        let alias = resolve_or_alloc_alias(head, dest_file, target_file, needed_imports);
        let mut segs = Vec::with_capacity(local_segs.len() + 1);
        segs.push(alias);
        segs.extend_from_slice(local_segs);
        RefPath { segments: segs }
    }
}

pub(super) fn ensure_import_alias(doc: &mut Document, from_file: &str, target_file: &str, alias: &str) {
    if from_file == target_file {
        return;
    }
    if doc.imports.iter().any(|i| i.namespace == alias) {
        return;
    }
    let rel = compute_relative_import(from_file, target_file);
    doc.imports.push(ImportDecl {
        id: format!("imp:{alias}"),
        path: rel,
        namespace: alias.to_string(),
        span: Span::default(),
    });
}

pub(super) fn unique_component_name(doc: &Document, base: &str) -> String {
    if !doc.components.iter().any(|c| c.name == base) {
        return base.to_string();
    }
    let mut n = 2usize;
    loop {
        let cand = format!("{base}{n}");
        if !doc.components.iter().any(|c| c.name == cand) {
            return cand;
        }
        n += 1;
    }
}

fn apply_override_to_detached_tree(
    root: &mut ElementNode,
    path: &[String],
    ov: &OverrideNode,
    head: &PcGraph,
    past: &PcGraph,
    dest_file: &str,
    past_file: &str,
    prop_env: &BTreeMap<String, Expr>,
    needed_imports: &mut BTreeMap<String, String>,
) {
    let Some(target) = find_named_descendant_mut(root, path) else {
        return;
    };
    for sb in &ov.styles {
        if let Some(reconciled_sb) = reconcile_style_block(
            head,
            past,
            dest_file,
            past_file,
            sb,
            prop_env,
            needed_imports,
            false,
        ) {
            target.styles.push(reconciled_sb);
        }
    }
    for (k, v) in &ov.attrs {
        let rec_v = reconcile_expr(head, past, dest_file, past_file, v, prop_env, needed_imports);
        if let Some(existing) = target.args.iter_mut().find(|(ek, _)| ek == k) {
            existing.1 = rec_v;
        } else {
            target.args.push((k.clone(), rec_v));
        }
    }
    if let Some(ref txt) = ov.text {
        let resolved_txt = reconcile_expr(head, past, dest_file, past_file, txt, prop_env, needed_imports);
        target.children = vec![ChildNode::Text {
            id: format!("{}:txt", target.id),
            name: None,
            value: resolved_txt,
            styles: Vec::new(),
            span: Span::default(),
        }];
    }
}

fn apply_text_override_at_path(root: &mut ElementNode, path: &[String], value: Expr) {
    if let Some(target) = find_named_descendant_mut(root, path) {
        target.children = vec![ChildNode::Text {
            id: format!("{}:txt", target.id),
            name: None,
            value,
            styles: Vec::new(),
            span: Span::default(),
        }];
    }
}

fn find_named_descendant_mut<'a>(
    cur: &'a mut ElementNode,
    path: &[String],
) -> Option<&'a mut ElementNode> {
    if path.is_empty() {
        return Some(cur);
    }
    let head_seg = &path[0];
    let rest = &path[1..];
    if cur.name.as_deref() == Some(head_seg.as_str()) {
        if rest.is_empty() {
            return Some(cur);
        }
        return find_named_descendant_mut(cur, rest);
    }
    for ch in &mut cur.children {
        if let ChildNode::Element(el) = ch {
            if el.name.as_deref() == Some(head_seg.as_str()) {
                return find_named_descendant_mut(el, rest);
            }
            if let Some(found) = find_named_descendant_mut(el, path) {
                return Some(found);
            }
        }
    }
    None
}

fn collect_slot_inserts(instance: &ElementNode) -> BTreeMap<String, Vec<ChildNode>> {
    let mut inserts: BTreeMap<String, Vec<ChildNode>> = BTreeMap::new();
    let mut default_children: Vec<ChildNode> = Vec::new();
    for ch in &instance.children {
        match ch {
            ChildNode::Insert { name, children, .. } => {
                inserts.insert(name.clone(), children.clone());
            }
            other => default_children.push(other.clone()),
        }
    }
    if !default_children.is_empty() && !inserts.contains_key("children") {
        inserts.insert("children".to_string(), default_children);
    }
    inserts
}

pub(super) fn substitute_slots_in_children(
    children: &mut Vec<ChildNode>,
    inserts: &BTreeMap<String, Vec<ChildNode>>,
) {
    let prev = std::mem::take(children);
    for ch in prev {
        match ch {
            ChildNode::Slot {
                name,
                children: fallback,
                ..
            } => {
                if let Some(inserted) = inserts.get(&name) {
                    children.extend(inserted.clone());
                } else {
                    children.extend(fallback);
                }
            }
            ChildNode::Element(mut el) => {
                substitute_slots_in_children(&mut el.children, inserts);
                children.push(ChildNode::Element(el));
            }
            ChildNode::Insert {
                id,
                name,
                children: mut inner,
                span,
            } => {
                substitute_slots_in_children(&mut inner, inserts);
                children.push(ChildNode::Insert {
                    id,
                    name,
                    children: inner,
                    span,
                });
            }
            other => children.push(other),
        }
    }
}

