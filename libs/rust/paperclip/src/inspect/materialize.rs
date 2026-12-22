use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use crate::ast::*;
use crate::eval::{
    apply_style_block_with_provenance, build_prop_bindings, EvaluatedValue, PropBinding,
};
use crate::expand::{collect_declared_slots, resolve_instance_component};
use crate::schema::{validate_graph, Diagnostic, TargetSchema, TargetSchemaRegistry};
use crate::semantic::PcGraph;

#[allow(unused_imports)]
use super::{
    eval_node::*, inheritance::*, search::*, styles::*, InspectedNode, InspectedSlotInfo, ScopeCtx,
};

/// Evaluated inspection snapshot for a named top-level `style` / `public style` block,
/// including its 1-level nested `style variant ...`, `style "::..."`, and `style global "..."` states.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedStyleMixin {
    pub id: String,
    pub name: String,
    pub is_public: bool,
    pub source_file: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extends: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<String, EvaluatedValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pseudo_styles: BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub global_styles: BTreeMap<String, BTreeMap<String, EvaluatedValue>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nested_variants: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_tokens: BTreeMap<String, Value>,
}

/// Inspect a top-level named `style` / `public style` block under `active_variants`.
pub fn inspect_style_mixin(
    graph: &PcGraph,
    file: &str,
    mixin_name: &str,
    active_variants: &BTreeSet<String>,
) -> Option<InspectedStyleMixin> {
    let doc = graph.documents.get(file)?;
    let st = doc
        .styles
        .iter()
        .find(|s| s.name.as_deref() == Some(mixin_name))?;
    let bindings = BTreeMap::new();
    let mut resolved_tokens = BTreeMap::new();
    let mut styles = BTreeMap::new();
    let mut pseudo_styles = BTreeMap::new();
    let mut global_styles = BTreeMap::new();

    apply_style_block_with_provenance(
        graph,
        file,
        st,
        None,
        active_variants,
        &bindings,
        &mut styles,
        &mut resolved_tokens,
        &mut BTreeSet::new(),
    );
    eval_element_styles(
        graph,
        file,
        &st.nested_styles,
        active_variants,
        &bindings,
        &mut styles,
        &mut resolved_tokens,
    );
    eval_pseudo_styles(
        graph,
        file,
        &st.nested_styles,
        active_variants,
        &bindings,
        &mut pseudo_styles,
        &mut resolved_tokens,
    );
    eval_global_styles(
        graph,
        file,
        &st.nested_styles,
        active_variants,
        &bindings,
        &mut global_styles,
        &mut resolved_tokens,
    );

    let mut nested_variants = Vec::new();
    for ns in &st.nested_styles {
        if ns.pseudo.is_none() && ns.global_target.is_none() {
            for combo in &ns.variant_combos {
                if !nested_variants.contains(combo) {
                    nested_variants.push(combo.clone());
                }
            }
        }
    }

    Some(InspectedStyleMixin {
        id: st.id.clone(),
        name: mixin_name.to_string(),
        is_public: st.is_public,
        source_file: file.to_string(),
        extends: st.extends.iter().map(|p| p.display()).collect(),
        styles,
        pseudo_styles,
        global_styles,
        nested_variants,
        resolved_tokens,
    })
}

/// Collect exact 1-based source line numbers belonging directly to a node (its own tag/text span
/// plus its own `style {}` blocks and declarations — never child elements) for precise diagnostic scoping.
pub(super) fn collect_element_lines(span: &Span, styles: &[StyleBlock]) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    if span.line > 0 {
        lines.insert(span.line);
    }
    for st in styles {
        if st.span.line > 0 {
            lines.insert(st.span.line);
        }
        for d in &st.declarations {
            if d.span.line > 0 {
                lines.insert(d.span.line);
            }
        }
    }
    lines
}

/// Build a permissive fallback registry for every target present in `graph` so graph-level
/// rules (unresolved tokens, unknown slots/overrides/components/variants) run even when no
/// external target schema adapter is supplied.
pub(super) fn build_permissive_registry(graph: &PcGraph) -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::new();
    for doc in graph.documents.values() {
        if let Some(ref target) = doc.target {
            if reg.get(target).is_none() {
                reg.register(TargetSchema {
                    id: target.clone(),
                    label: target.clone(),
                    description: String::new(),
                    allow_unknown_elements: true,
                    supports_child_mounts: true,
                    elements: Vec::new(),
                    triggers: Vec::new(),
                    reserved_props: Vec::new(),
                    ..Default::default()
                });
            }
        }
    }
    reg
}

/// Collect graph validation diagnostics scoped strictly to `file` and `lines`.
pub(super) fn collect_node_diagnostics(
    graph: &PcGraph,
    file: &str,
    lines: &BTreeSet<usize>,
    registry: Option<&TargetSchemaRegistry>,
    precomputed: Option<&[Diagnostic]>,
) -> Vec<Diagnostic> {
    if lines.is_empty() {
        return Vec::new();
    }
    if let Some(diags) = precomputed {
        return diags
            .iter()
            .filter(|d| d.file == file && lines.contains(&d.line))
            .cloned()
            .collect();
    }
    match registry {
        Some(reg) => validate_graph(graph, reg)
            .into_iter()
            .filter(|d| d.file == file && lines.contains(&d.line))
            .collect(),
        None => graph
            .cached_permissive_diagnostics(|g| {
                let fallback = build_permissive_registry(g);
                validate_graph(g, &fallback)
            })
            .iter()
            .filter(|d| d.file == file && lines.contains(&d.line))
            .cloned()
            .collect(),
    }
}

/// Materialize a declared slot's fallback children for Copy-on-Write insertion (`OverrideSlot`)
/// into `caller_file` on `inst_el`:
/// - Substitutes component prop references (`prop` defaults and `inst_el.args`) so no unbound
///   component-local prop identifiers leak into the caller document,
/// - Rewrites cross-file `var(...)` token references to the caller's import alias when imported,
///   or inlines the resolved literal value when the token's file isn't imported by `caller_file`,
/// - Rewrites cross-file component tags & `style extends` mixins to caller-visible namespaces
///   (flattening unreachable cross-file mixins into explicit declarations),
/// - Clears AST `id`s and spans so the parser/mutator stamps clean canonical caller-file IDs.
pub fn materialize_slot_fallback(
    graph: &PcGraph,
    caller_file: &str,
    inst_el: &ElementNode,
    def_file: &str,
    def_comp: &ComponentDecl,
    slot_name: &str,
) -> Result<Vec<ChildNode>, String> {
    let declared = collect_declared_slots(def_comp);
    let slot_decl = declared
        .into_iter()
        .find(|s| s.name == slot_name)
        .ok_or_else(|| format!("component `{}` has no slot `{slot_name}`", def_comp.name))?;

    let mut inst_args = BTreeMap::new();
    for (k, v) in &inst_el.args {
        inst_args.insert(k.clone(), v.clone());
    }
    let bindings = build_prop_bindings(def_comp, &inst_args);

    Ok(slot_decl
        .fallback_children
        .iter()
        .map(|ch| materialize_child(graph, caller_file, def_file, ch, &bindings))
        .collect())
}

pub(super) fn find_caller_import_alias(graph: &PcGraph, caller_file: &str, target_file: &str) -> Option<String> {
    let caller_doc = graph.documents.get(caller_file)?;
    for imp in &caller_doc.imports {
        if let Some((resolved_file, _)) = graph.resolve_import_doc(caller_file, &imp.namespace) {
            if resolved_file == target_file {
                return Some(imp.namespace.clone());
            }
        }
    }
    None
}

pub(super) fn substitute_props_only(
    expr: &Expr,
    bindings: &BTreeMap<String, PropBinding>,
    depth: usize,
) -> Expr {
    if depth > 16 {
        return expr.clone();
    }
    match expr {
        Expr::Reference(path) => {
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                substitute_props_only(&pb.expr, bindings, depth + 1)
            } else {
                expr.clone()
            }
        }
        Expr::Var(path) => {
            // Only substitute if it matches a component prop binding; preserve token `var(...)` intact!
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                substitute_props_only(&pb.expr, bindings, depth + 1)
            } else {
                expr.clone()
            }
        }
        Expr::Keyword(word) => {
            let key = word.strip_prefix('$').unwrap_or(word);
            if let Some(pb) = bindings.get(key) {
                substitute_props_only(&pb.expr, bindings, depth + 1)
            } else {
                expr.clone()
            }
        }
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: substitute_props_only(&a.value, bindings, depth + 1),
                })
                .collect(),
        },
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| substitute_props_only(i, bindings, depth + 1))
                .collect(),
        ),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), substitute_props_only(v, bindings, depth + 1)))
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| substitute_props_only(i, bindings, depth + 1))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| substitute_props_only(i, bindings, depth + 1))
                .collect(),
        ),
        Expr::Range { min, max } => Expr::Range {
            min: Box::new(substitute_props_only(min, bindings, depth + 1)),
            max: Box::new(substitute_props_only(max, bindings, depth + 1)),
        },
        _ => expr.clone(),
    }
}

pub(super) fn materialize_expr(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    expr: &Expr,
    bindings: &BTreeMap<String, PropBinding>,
) -> Expr {
    let substituted = substitute_props_only(expr, bindings, 0);
    if caller_file == def_file {
        return substituted;
    }
    rewrite_expr_for_caller(graph, caller_file, def_file, &substituted)
}

pub(super) fn rewrite_expr_for_caller(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    expr: &Expr,
) -> Expr {
    match expr {
        Expr::Var(path) => {
            if let Some((owner_file, tok)) = graph.resolve_token(def_file, path) {
                if owner_file == caller_file {
                    // Strip leading import alias if `def_file` referenced `caller_file` via import
                    let local_segs = if path.segments.len() >= 2
                        && graph
                            .resolve_import_doc(def_file, &path.segments[0])
                            .is_some_and(|(f, _)| f == caller_file)
                    {
                        path.segments[1..].to_vec()
                    } else {
                        path.segments.clone()
                    };
                    return Expr::Var(RefPath {
                        segments: local_segs,
                    });
                }
                if let Some(caller_ns) = find_caller_import_alias(graph, caller_file, &owner_file) {
                    let inner_segs = if path.segments.len() >= 2
                        && graph
                            .resolve_import_doc(def_file, &path.segments[0])
                            .is_some_and(|(f, _)| f == owner_file)
                    {
                        path.segments[1..].to_vec()
                    } else {
                        path.segments.clone()
                    };
                    let mut out_segs = Vec::with_capacity(inner_segs.len() + 1);
                    out_segs.push(caller_ns);
                    out_segs.extend(inner_segs);
                    return Expr::Var(RefPath { segments: out_segs });
                }
                // Token owner file isn't imported by caller: inline its resolved value so we never emit a broken ref.
                return graph.resolve_expr(&owner_file, &tok.value);
            }
            expr.clone()
        }
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: rewrite_expr_for_caller(graph, caller_file, def_file, &a.value),
                })
                .collect(),
        },
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| rewrite_expr_for_caller(graph, caller_file, def_file, i))
                .collect(),
        ),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        rewrite_expr_for_caller(graph, caller_file, def_file, v),
                    )
                })
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| rewrite_expr_for_caller(graph, caller_file, def_file, i))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| rewrite_expr_for_caller(graph, caller_file, def_file, i))
                .collect(),
        ),
        Expr::Range { min, max } => Expr::Range {
            min: Box::new(rewrite_expr_for_caller(graph, caller_file, def_file, min)),
            max: Box::new(rewrite_expr_for_caller(graph, caller_file, def_file, max)),
        },
        _ => expr.clone(),
    }
}

pub(super) fn materialize_style_block(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    st: &StyleBlock,
    bindings: &BTreeMap<String, PropBinding>,
) -> StyleBlock {
    let mut extends = Vec::new();
    let mut flattened_decls: Vec<Decl> = Vec::new();

    for ext in &st.extends {
        if caller_file == def_file {
            extends.push(ext.clone());
            continue;
        }
        if let Some((owner_file, mixin_block)) = graph.resolve_style_mixin(def_file, ext) {
            if owner_file == caller_file {
                let segs = if ext.segments.len() >= 2
                    && graph
                        .resolve_import_doc(def_file, &ext.segments[0])
                        .is_some_and(|(f, _)| f == caller_file)
                {
                    ext.segments[1..].to_vec()
                } else {
                    ext.segments.clone()
                };
                extends.push(RefPath { segments: segs });
            } else if let Some(caller_ns) =
                find_caller_import_alias(graph, caller_file, &owner_file)
            {
                let inner = if ext.segments.len() >= 2
                    && graph
                        .resolve_import_doc(def_file, &ext.segments[0])
                        .is_some_and(|(f, _)| f == owner_file)
                {
                    ext.segments[1..].to_vec()
                } else {
                    ext.segments.clone()
                };
                let mut segs = Vec::with_capacity(inner.len() + 1);
                segs.push(caller_ns);
                segs.extend(inner);
                extends.push(RefPath { segments: segs });
            } else {
                // Mixin owner isn't imported by caller: inline its declarations directly!
                for d in &mixin_block.declarations {
                    flattened_decls.push(Decl {
                        id: String::new(),
                        name: d.name.clone(),
                        value: materialize_expr(graph, caller_file, &owner_file, &d.value, bindings),
                        span: Span::default(),
                    });
                }
            }
        }
    }

    let mut declarations = flattened_decls;
    for d in &st.declarations {
        declarations.push(Decl {
            id: String::new(),
            name: d.name.clone(),
            value: materialize_expr(graph, caller_file, def_file, &d.value, bindings),
            span: Span::default(),
        });
    }

    StyleBlock {
        id: String::new(),
        is_public: false,
        name: st.name.clone(),
        variant_combos: st.variant_combos.clone(),
        pseudo: st.pseudo.clone(),
        global_target: st.global_target.clone(),
        extends,
        declarations,
        nested_styles: st
            .nested_styles
            .iter()
            .map(|n| materialize_style_block(graph, caller_file, def_file, n, bindings))
            .collect(),
        span: Span::default(),
    }
}

pub(super) fn materialize_element(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    el: &ElementNode,
    bindings: &BTreeMap<String, PropBinding>,
) -> ElementNode {
    let mut namespace = el.namespace.clone();
    let mut tag = el.tag.clone();
    if caller_file != def_file {
        if let Some((comp_file, comp_decl)) = resolve_instance_component(graph, def_file, el) {
            if comp_file == caller_file {
                namespace = None;
                tag = comp_decl.name.clone();
            } else if let Some(caller_ns) = find_caller_import_alias(graph, caller_file, &comp_file)
            {
                namespace = Some(caller_ns);
                tag = comp_decl.name.clone();
            }
        }
    }

    ElementNode {
        id: String::new(),
        namespace,
        tag,
        name: el.name.clone(),
        extends: el.extends.clone(),
        args: el
            .args
            .iter()
            .map(|(k, v)| (k.clone(), materialize_expr(graph, caller_file, def_file, v, bindings)))
            .collect(),
        styles: el
            .styles
            .iter()
            .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
            .collect(),
        signals: el.signals.clone(),
        overrides: el
            .overrides
            .iter()
            .map(|ov| OverrideNode {
                id: String::new(),
                path: ov.path.clone(),
                attrs: ov
                    .attrs
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            materialize_expr(graph, caller_file, def_file, v, bindings),
                        )
                    })
                    .collect(),
                styles: ov
                    .styles
                    .iter()
                    .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
                    .collect(),
                variants: ov.variants.clone(),
                text: ov
                    .text
                    .as_ref()
                    .map(|t| materialize_expr(graph, caller_file, def_file, t, bindings)),
                span: Span::default(),
            })
            .collect(),
        children: el
            .children
            .iter()
            .map(|ch| materialize_child(graph, caller_file, def_file, ch, bindings))
            .collect(),
        doc: None,
        span: Span::default(),
    }
}

pub(super) fn materialize_child(
    graph: &PcGraph,
    caller_file: &str,
    def_file: &str,
    child: &ChildNode,
    bindings: &BTreeMap<String, PropBinding>,
) -> ChildNode {
    match child {
        ChildNode::Element(el) => {
            ChildNode::Element(materialize_element(graph, caller_file, def_file, el, bindings))
        }
        ChildNode::Text {
            name,
            value,
            styles,
            ..
        } => ChildNode::Text {
            id: String::new(),
            name: name.clone(),
            value: materialize_expr(graph, caller_file, def_file, value, bindings),
            styles: styles
                .iter()
                .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
                .collect(),
            span: Span::default(),
        },
        ChildNode::Slot {
            name,
            styles,
            children,
            ..
        } => ChildNode::Slot {
            id: String::new(),
            name: name.clone(),
            styles: styles
                .iter()
                .map(|st| materialize_style_block(graph, caller_file, def_file, st, bindings))
                .collect(),
            children: children
                .iter()
                .map(|ch| materialize_child(graph, caller_file, def_file, ch, bindings))
                .collect(),
            span: Span::default(),
        },
        ChildNode::Insert { name, children, .. } => ChildNode::Insert {
            id: String::new(),
            name: name.clone(),
            children: children
                .iter()
                .map(|ch| materialize_child(graph, caller_file, def_file, ch, bindings))
                .collect(),
            span: Span::default(),
        },
    }
}

