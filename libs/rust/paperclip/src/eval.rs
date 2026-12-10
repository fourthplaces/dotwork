//! Target-agnostic static AST evaluator & provenance engine (`paperclip::eval`).
//!
//! Evaluates any Paperclip component or AST node under a given [`EvalContext`]
//! (active variant combinations, call-site instance arguments, and nested `override`
//! chains) into an [`EvaluatedNode`] with full [`PropertyOrigin`] provenance:
//! - Base style declarations vs. `style extends` mixins,
//! - Active DNF variant styles (`style variant dark + hover`) ordered by combo specificity,
//! - Component `prop` defaults vs. call-site `instance_args`,
//! - Nested `override path.to.node { ... }` layers,
//! - Recursive `var(...)` token resolution (preserving `token_ref` for Designer badges),
//! - Lightweight pure numeric expression evaluation (`calc(...)`, `clamp`, `lerp`, `min`, `max`, `round`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::*;
use crate::semantic::PcGraph;

/// Provenance explaining where an evaluated property value originated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PropertyOrigin {
    BaseStyle { style_id: String },
    InheritedComponentStyle { component: String, style_id: String },
    Mixin { mixin_path: String },
    VariantStyle { combo: Vec<String>, style_id: String },
    ElementArg { arg_name: String },
    InstanceArg { arg_name: String },
    Override { path: Vec<String>, override_id: String },
    PropDefault { prop_name: String },
}

/// One computed property value together with its full origin, token binding, and prop binding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluatedValue {
    pub value: Value,
    pub origin: PropertyOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_ref: Option<String>,
}

/// Evaluation inputs supplied by a Designer, host, or call-site instantiation.
#[derive(Debug, Clone, Default)]
pub struct EvalContext {
    pub active_variants: BTreeSet<String>,
    pub instance_args: BTreeMap<String, Expr>,
    pub overrides: Vec<OverrideNode>,
}

/// Evaluated render tree node carrying computed styles, args, text, provenance, and resolved tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluatedNode {
    pub source_id: String,
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, EvaluatedValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<String, EvaluatedValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<EvaluatedValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_variants: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resolved_tokens: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<EvaluatedNode>,
}

#[derive(Debug, Clone)]
pub(crate) struct PropBinding {
    pub(crate) expr: Expr,
    pub(crate) from_instance: bool,
    pub(crate) prop_name: String,
}

/// Evaluate a named component in `file` (or `graph.entry` if `file` is `None`).
pub fn evaluate_component(
    graph: &PcGraph,
    file: Option<&str>,
    component_name: &str,
    ctx: &EvalContext,
) -> Result<EvaluatedNode, String> {
    let target_file = file.unwrap_or(&graph.entry);
    let doc = graph
        .documents
        .get(target_file)
        .ok_or_else(|| format!("document `{target_file}` not found in PcGraph"))?;
    let comp = doc
        .components
        .iter()
        .find(|c| c.name == component_name)
        .ok_or_else(|| format!("component `{component_name}` not found in `{target_file}`"))?;
    let root = comp
        .render
        .as_ref()
        .ok_or_else(|| format!("component `{component_name}` has no render tree"))?;

    let bindings = build_prop_bindings(comp, &ctx.instance_args);
    let mut effective_variants = ctx.active_variants.clone();
    apply_derived_variants_from_bindings(graph, target_file, comp, &bindings, &mut effective_variants);
    let active_vec: Vec<String> = effective_variants.iter().cloned().collect();
    let mut resolved_tokens = BTreeMap::new();

    let mut evaluated = eval_element(
        graph,
        target_file,
        root,
        &effective_variants,
        &bindings,
        &ctx.overrides,
        &[],
        &mut resolved_tokens,
        0,
    );
    evaluated.active_variants = active_vec;
    evaluated.resolved_tokens = resolved_tokens;
    Ok(evaluated)
}

/// Evaluate a specific AST node by its `source_id` anywhere in `graph.entry` under `ctx`.
pub fn evaluate_node_by_id(
    graph: &PcGraph,
    source_id: &str,
    ctx: &EvalContext,
) -> Result<EvaluatedNode, String> {
    let doc = graph.entry_doc()?;
    for comp in &doc.components {
        if comp.render.is_none() {
            continue;
        }
        let tree = evaluate_component(graph, Some(&graph.entry), &comp.name, ctx)?;
        if let Some(found) = find_evaluated_node(&tree, source_id) {
            let mut copy = found.clone();
            copy.active_variants = tree.active_variants;
            copy.resolved_tokens = tree.resolved_tokens;
            return Ok(copy);
        }
    }
    for frame in &doc.frames {
        let mut resolved_tokens = BTreeMap::new();
        let tree = eval_element(
            graph,
            &graph.entry,
            frame,
            &ctx.active_variants,
            &BTreeMap::new(),
            &ctx.overrides,
            &[],
            &mut resolved_tokens,
            0,
        );
        if let Some(found) = find_evaluated_node(&tree, source_id) {
            let mut copy = found.clone();
            copy.active_variants = ctx.active_variants.iter().cloned().collect();
            copy.resolved_tokens = resolved_tokens;
            return Ok(copy);
        }
    }
    Err(format!("source node `{source_id}` not found in `{}`", graph.entry))
}

fn find_evaluated_node<'a>(node: &'a EvaluatedNode, source_id: &str) -> Option<&'a EvaluatedNode> {
    if node.source_id == source_id {
        return Some(node);
    }
    for child in &node.children {
        if let Some(found) = find_evaluated_node(child, source_id) {
            return Some(found);
        }
    }
    None
}

pub(crate) fn build_prop_bindings(
    comp: &ComponentDecl,
    instance_args: &BTreeMap<String, Expr>,
) -> BTreeMap<String, PropBinding> {
    let mut bindings = BTreeMap::new();
    for (ns, p) in comp.all_props() {
        let qid = match ns {
            Some(ns_name) => format!("{ns_name}.{}", p.name),
            None => p.name.clone(),
        };
        if let Some(arg_expr) = instance_args.get(&qid).or_else(|| instance_args.get(&p.name)) {
            let b = PropBinding {
                expr: arg_expr.clone(),
                from_instance: true,
                prop_name: qid.clone(),
            };
            bindings.insert(qid.clone(), b.clone());
            bindings.entry(p.name.clone()).or_insert(b);
        } else if let Some(ref def) = p.default {
            let b = PropBinding {
                expr: def.clone(),
                from_instance: false,
                prop_name: qid.clone(),
            };
            bindings.insert(qid.clone(), b.clone());
            bindings.entry(p.name.clone()).or_insert(b);
        }
    }
    bindings
}

/// True when `ov_path` targets the element at `cur_path`, matching Paperclip's canonical
/// `resolve_override_path` and `paperclip-html` semantics: `ov_path` must be non-empty, its
/// final segment must equal `cur_path`'s final segment, and its preceding segments must appear
/// in order within `cur_path` (so `root.body.heading`, `body.heading`, and `heading` all match).
pub(crate) fn override_path_matches(ov_path: &[String], cur_path: &[String]) -> bool {
    if ov_path.is_empty() || cur_path.is_empty() || ov_path.len() > cur_path.len() {
        return false;
    }
    if ov_path.last() != cur_path.last() {
        return false;
    }
    let mut oi = 0usize;
    for seg in &cur_path[..cur_path.len() - 1] {
        if oi < ov_path.len() - 1 && seg == &ov_path[oi] {
            oi += 1;
        }
    }
    oi == ov_path.len() - 1
}

#[allow(clippy::too_many_arguments)]
fn eval_element(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    overrides: &[OverrideNode],
    name_path: &[String],
    resolved_tokens: &mut BTreeMap<String, Value>,
    depth: usize,
) -> EvaluatedNode {
    let mut cur_path = name_path.to_vec();
    if let Some(ref n) = el.name {
        cur_path.push(n.clone());
    }

    // 1. Evaluate element args
    let mut args = BTreeMap::new();
    for (k, raw) in &el.args {
        let (val, tok_ref, prop_ref, from_inst) =
            eval_expr_with_meta(graph, file, raw, bindings, resolved_tokens);
        let origin = if from_inst {
            PropertyOrigin::InstanceArg {
                arg_name: prop_ref.clone().unwrap_or_else(|| k.clone()),
            }
        } else if let Some(ref pname) = prop_ref {
            PropertyOrigin::PropDefault {
                prop_name: pname.clone(),
            }
        } else {
            PropertyOrigin::ElementArg {
                arg_name: k.clone(),
            }
        };
        args.insert(
            k.clone(),
            EvaluatedValue {
                value: val,
                origin,
                token_ref: tok_ref,
                prop_ref,
            },
        );
    }

    // 2. Evaluate styles in deterministic specificity order:
    //    base styles (0) -> matching single-variant styles (1) -> matching multi-variant combos (2+)
    let mut styles = BTreeMap::new();
    let mut matched_styles: Vec<(usize, Option<Vec<String>>, &StyleBlock)> = Vec::new();
    for st in &el.styles {
        if st.pseudo.is_some() {
            continue;
        }
        if st.variant_combos.is_empty() {
            matched_styles.push((0, None, st));
        } else if let Some(best_combo) = best_matching_combo(&st.variant_combos, active_variants) {
            matched_styles.push((best_combo.len(), Some(best_combo), st));
        }
    }
    matched_styles.sort_by_key(|(spec, _, _)| *spec);

    for (_spec, combo, st) in matched_styles {
        apply_style_block_with_provenance(
            graph,
            file,
            st,
            combo.as_deref(),
            active_variants,
            bindings,
            &mut styles,
            resolved_tokens,
            &mut BTreeSet::new(),
        );
    }

    // 3. Apply any matching external `override` nodes targeting this element's named path
    let mut text_override: Option<EvaluatedValue> = None;
    let mut override_variants: Vec<String> = Vec::new();
    for ov in overrides {
        if override_path_matches(&ov.path, &cur_path) {
            for vname in &ov.variants {
                if !override_variants.contains(vname) {
                    override_variants.push(vname.clone());
                }
            }
            for (k, raw) in &ov.attrs {
                let (val, tok_ref, prop_ref, _) =
                    eval_expr_with_meta(graph, file, raw, bindings, resolved_tokens);
                args.insert(
                    k.clone(),
                    EvaluatedValue {
                        value: val,
                        origin: PropertyOrigin::Override {
                            path: ov.path.clone(),
                            override_id: ov.id.clone(),
                        },
                        token_ref: tok_ref,
                        prop_ref,
                    },
                );
            }
            for st in &ov.styles {
                if st.variant_combos.is_empty()
                    || best_matching_combo(&st.variant_combos, active_variants).is_some()
                {
                    for decl in &st.declarations {
                        let (val, tok_ref, prop_ref, _) =
                            eval_expr_with_meta(graph, file, &decl.value, bindings, resolved_tokens);
                        styles.insert(
                            decl.name.clone(),
                            EvaluatedValue {
                                value: val,
                                origin: PropertyOrigin::Override {
                                    path: ov.path.clone(),
                                    override_id: ov.id.clone(),
                                },
                                token_ref: tok_ref,
                                prop_ref,
                            },
                        );
                    }
                }
            }
            if let Some(ref txt) = ov.text {
                let (val, tok_ref, prop_ref, _) =
                    eval_expr_with_meta(graph, file, txt, bindings, resolved_tokens);
                text_override = Some(EvaluatedValue {
                    value: val,
                    origin: PropertyOrigin::Override {
                        path: ov.path.clone(),
                        override_id: ov.id.clone(),
                    },
                    token_ref: tok_ref,
                    prop_ref,
                });
            }
        }
    }

    // 4. Evaluate children (or instantiate referenced component when nesting depth allows)
    let mut children = Vec::new();
    if depth < 8 {
        if let Some((target_file, target_comp)) =
            graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            if let Some(ref target_root) = target_comp.render {
                let mut child_args = BTreeMap::new();
                for (k, v) in &el.args {
                    let subst = substitute_expr(graph, file, v, bindings, 0);
                    child_args.insert(k.clone(), subst);
                }
                let child_bindings = build_prop_bindings(target_comp, &child_args);
                let mut child_active_variants = active_variants.clone();
                for vname in &override_variants {
                    child_active_variants.insert(vname.clone());
                }
                // Combine own overrides with any nested overrides forwarded from callers
                // (caller overrides come last so outer call sites win over inner defaults).
                let mut combined_overrides = el.overrides.clone();
                for ov in overrides {
                    if let Some(tail) = crate::overrides::strip_prefix_for_part(&ov.path, &cur_path) {
                        if !tail.is_empty() {
                            combined_overrides.push(OverrideNode {
                                id: ov.id.clone(),
                                path: tail,
                                styles: ov.styles.clone(),
                                attrs: ov.attrs.clone(),
                                variants: ov.variants.clone(),
                                text: ov.text.clone(),
                                span: ov.span,
                            });
                        }
                    }
                }
                let child_node = eval_element(
                    graph,
                    &target_file,
                    target_root,
                    &child_active_variants,
                    &child_bindings,
                    &combined_overrides,
                    &[],
                    resolved_tokens,
                    depth + 1,
                );
                children.push(child_node);
            }
        }
    }

    for child in &el.children {
        match child {
            ChildNode::Element(ce) => {
                children.push(eval_element(
                    graph,
                    file,
                    ce,
                    active_variants,
                    bindings,
                    overrides,
                    &cur_path,
                    resolved_tokens,
                    depth + 1,
                ));
            }
            ChildNode::Text {
                id,
                name,
                value,
                styles: tstyles,
                ..
            } => {
                let (val, tok_ref, prop_ref, from_inst) =
                    eval_expr_with_meta(graph, file, value, bindings, resolved_tokens);
                let origin = if from_inst {
                    PropertyOrigin::InstanceArg {
                        arg_name: prop_ref.clone().unwrap_or_else(|| "text".to_string()),
                    }
                } else if let Some(ref pname) = prop_ref {
                    PropertyOrigin::PropDefault {
                        prop_name: pname.clone(),
                    }
                } else {
                    PropertyOrigin::ElementArg {
                        arg_name: "text".to_string(),
                    }
                };
                let mut text_styles = BTreeMap::new();
                for st in tstyles {
                    if st.variant_combos.is_empty() {
                        apply_style_block_with_provenance(
                            graph,
                            file,
                            st,
                            None,
                            active_variants,
                            bindings,
                            &mut text_styles,
                            resolved_tokens,
                            &mut BTreeSet::new(),
                        );
                    } else if let Some(combo) = best_matching_combo(&st.variant_combos, active_variants) {
                        apply_style_block_with_provenance(
                            graph,
                            file,
                            st,
                            Some(&combo),
                            active_variants,
                            bindings,
                            &mut text_styles,
                            resolved_tokens,
                            &mut BTreeSet::new(),
                        );
                    }
                }
                children.push(EvaluatedNode {
                    source_id: id.clone(),
                    tag: "text".to_string(),
                    name: name.clone(),
                    args: BTreeMap::new(),
                    styles: text_styles,
                    text: Some(EvaluatedValue {
                        value: val,
                        origin,
                        token_ref: tok_ref,
                        prop_ref,
                    }),
                    active_variants: Vec::new(),
                    resolved_tokens: BTreeMap::new(),
                    children: Vec::new(),
                });
            }
            ChildNode::Slot { children: sc, .. } | ChildNode::Insert { children: sc, .. } => {
                for sub in sc {
                    if let ChildNode::Element(ce) = sub {
                        children.push(eval_element(
                            graph,
                            file,
                            ce,
                            active_variants,
                            bindings,
                            overrides,
                            &cur_path,
                            resolved_tokens,
                            depth + 1,
                        ));
                    }
                }
            }
        }
    }

    EvaluatedNode {
        source_id: el.id.clone(),
        tag: el.tag.clone(),
        name: el.name.clone(),
        args,
        styles,
        text: text_override,
        active_variants: Vec::new(),
        resolved_tokens: BTreeMap::new(),
        children,
    }
}

pub(crate) fn best_matching_combo(
    combos: &[Vec<String>],
    active_variants: &BTreeSet<String>,
) -> Option<Vec<String>> {
    combos
        .iter()
        .filter(|combo| !combo.is_empty() && combo.iter().all(|v| active_variants.contains(v)))
        .max_by_key(|combo| combo.len())
        .cloned()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_style_block_with_provenance(
    graph: &PcGraph,
    file: &str,
    style: &StyleBlock,
    variant_combo: Option<&[String]>,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    out: &mut BTreeMap<String, EvaluatedValue>,
    resolved_tokens: &mut BTreeMap<String, Value>,
    visited_mixins: &mut BTreeSet<String>,
) {
    for ext in &style.extends {
        let key = format!("{file}::{}", ext.display());
        if !visited_mixins.insert(key) {
            continue;
        }
        if let Some((target_file, mixin)) = graph.resolve_style_mixin(file, ext) {
            apply_mixin_with_provenance(
                graph,
                &target_file,
                &ext.display(),
                mixin,
                active_variants,
                bindings,
                out,
                resolved_tokens,
                visited_mixins,
            );
        }
    }
    for decl in &style.declarations {
        let (val, tok_ref, prop_ref, _) = eval_expr_with_meta_in_variants(
            graph,
            file,
            &decl.value,
            active_variants,
            bindings,
            resolved_tokens,
        );
        let origin = match variant_combo {
            Some(combo) => PropertyOrigin::VariantStyle {
                combo: combo.to_vec(),
                style_id: style.id.clone(),
            },
            None => PropertyOrigin::BaseStyle {
                style_id: style.id.clone(),
            },
        };
        out.insert(
            decl.name.clone(),
            EvaluatedValue {
                value: val,
                origin,
                token_ref: tok_ref,
                prop_ref,
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_mixin_with_provenance(
    graph: &PcGraph,
    file: &str,
    mixin_path: &str,
    mixin: &StyleBlock,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    out: &mut BTreeMap<String, EvaluatedValue>,
    resolved_tokens: &mut BTreeMap<String, Value>,
    visited_mixins: &mut BTreeSet<String>,
) {
    for ext in &mixin.extends {
        let key = format!("{file}::{}", ext.display());
        if !visited_mixins.insert(key) {
            continue;
        }
        if let Some((target_file, parent)) = graph.resolve_style_mixin(file, ext) {
            apply_mixin_with_provenance(
                graph,
                &target_file,
                &ext.display(),
                parent,
                active_variants,
                bindings,
                out,
                resolved_tokens,
                visited_mixins,
            );
        }
    }
    for decl in &mixin.declarations {
        let (val, tok_ref, prop_ref, _) = eval_expr_with_meta_in_variants(
            graph,
            file,
            &decl.value,
            active_variants,
            bindings,
            resolved_tokens,
        );
        out.insert(
            decl.name.clone(),
            EvaluatedValue {
                value: val,
                origin: PropertyOrigin::Mixin {
                    mixin_path: mixin_path.to_string(),
                },
                token_ref: tok_ref,
                prop_ref,
            },
        );
    }
}

/// Evaluate an [`Expr`] (resolving tokens, prop bindings, and lightweight math functions)
/// and return `(value, optional_token_ref, optional_prop_ref, prop_from_instance)`.
pub(crate) fn eval_expr_with_meta(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    bindings: &BTreeMap<String, PropBinding>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) -> (Value, Option<String>, Option<String>, bool) {
    eval_expr_with_meta_in_variants(
        graph,
        file,
        expr,
        &BTreeSet::new(),
        bindings,
        resolved_tokens,
    )
}

pub(crate) fn eval_expr_with_meta_in_variants(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    resolved_tokens: &mut BTreeMap<String, Value>,
) -> (Value, Option<String>, Option<String>, bool) {
    let mut token_ref: Option<String> = None;
    let mut prop_ref: Option<String> = None;
    let mut from_instance = false;

    // Record direct prop or token reference before substitution
    match expr {
        Expr::Var(path) => {
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                prop_ref = Some(pb.prop_name.clone());
                from_instance = pb.from_instance;
                if let Expr::Var(inner_tok) = &pb.expr {
                    token_ref = Some(inner_tok.display());
                }
            } else {
                token_ref = Some(key);
            }
        }
        Expr::Reference(path) => {
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                prop_ref = Some(pb.prop_name.clone());
                from_instance = pb.from_instance;
                if let Expr::Var(inner_tok) = &pb.expr {
                    token_ref = Some(inner_tok.display());
                }
            } else if graph.resolve_token(file, path).is_some() {
                token_ref = Some(key);
            }
        }
        Expr::Keyword(word) => {
            let key = word.strip_prefix('$').unwrap_or(word);
            if let Some(pb) = bindings.get(key) {
                prop_ref = Some(pb.prop_name.clone());
                from_instance = pb.from_instance;
                if let Expr::Var(inner_tok) = &pb.expr {
                    token_ref = Some(inner_tok.display());
                }
            }
        }
        _ => {}
    }

    let subst = substitute_expr_with_variants(graph, file, expr, active_variants, bindings, 0);
    let target = graph
        .documents
        .get(file)
        .map(|d| d.effective_target())
        .unwrap_or("any");
    let selected = if target != "any" {
        resolve_select_expr(&subst, &[target])
    } else {
        subst
    };
    let evaluated = eval_math_expr(&selected);
    let json_val = expr_to_json_value(&evaluated);

    if let Some(ref tpath) = token_ref {
        resolved_tokens.insert(tpath.clone(), json_val.clone());
    }

    (json_val, token_ref, prop_ref, from_instance)
}

/// Look up a nested field path (e.g. `["width"]` or `["inner", "color"]`) inside an [`Expr::Map`].
pub fn resolve_expr_member_path(expr: &Expr, path: &[String]) -> Option<Expr> {
    let mut cur = expr;
    for seg in path {
        match cur {
            Expr::Map(entries) => {
                cur = entries.iter().find(|(k, _)| k == seg).map(|(_, v)| v)?;
            }
            _ => return None,
        }
    }
    Some(cur.clone())
}

fn expr_plain_cmp_str(expr: &Expr) -> String {
    match expr {
        Expr::Str(s) | Expr::Keyword(s) | Expr::HexColor(s) | Expr::Raw(s) => s.clone(),
        other => crate::serialize::format_expr(other),
    }
}

/// Evaluate a variant's DNF prop trigger combos (`layout.display == "flex"`, `border`) against
/// resolved component prop expressions. Single source of truth shared by `eval`, `inspect`, and
/// every target lowerer (`paperclip-html`, etc.).
pub fn eval_prop_triggers(
    graph: &PcGraph,
    file: &str,
    triggers: &[Vec<TriggerAtom>],
    prop_exprs: &BTreeMap<String, Expr>,
) -> bool {
    triggers.iter().any(|combo| {
        !combo.is_empty()
            && combo.iter().all(|atom| match atom {
                TriggerAtom::Compare { left, op, right } => {
                    let Some(head) = left.segments.first() else {
                        return false;
                    };
                    let Some(base_expr) = prop_exprs.get(head) else {
                        return false;
                    };
                    let lhs = if left.segments.len() == 1 {
                        base_expr.clone()
                    } else if let Some(val) =
                        resolve_expr_member_path(base_expr, &left.segments[1..])
                    {
                        val
                    } else {
                        return false;
                    };
                    let lhs = graph.resolve_expr(file, &lhs);
                    let rhs = graph.resolve_expr(file, right);
                    match op.as_str() {
                        "==" => expr_plain_cmp_str(&lhs) == expr_plain_cmp_str(&rhs),
                        "!=" => expr_plain_cmp_str(&lhs) != expr_plain_cmp_str(&rhs),
                        ">" => lhs.as_f64().zip(rhs.as_f64()).is_some_and(|(a, b)| a > b),
                        ">=" => lhs.as_f64().zip(rhs.as_f64()).is_some_and(|(a, b)| a >= b),
                        "<" => lhs.as_f64().zip(rhs.as_f64()).is_some_and(|(a, b)| a < b),
                        "<=" => lhs.as_f64().zip(rhs.as_f64()).is_some_and(|(a, b)| a <= b),
                        _ => false,
                    }
                }
                TriggerAtom::Reference(path) => {
                    let Some(head) = path.segments.first() else {
                        return false;
                    };
                    let Some(base_expr) = prop_exprs.get(head) else {
                        return false;
                    };
                    let val = if path.segments.len() == 1 {
                        base_expr.clone()
                    } else if let Some(v) =
                        resolve_expr_member_path(base_expr, &path.segments[1..])
                    {
                        v
                    } else {
                        return false;
                    };
                    let val = graph.resolve_expr(file, &val);
                    !matches!(val, Expr::Bool(false))
                        && !matches!(&val, Expr::Keyword(k) if k == "null" || k == "none")
                }
                _ => false,
            })
    })
}

/// Compute the set of active prop-derived boolean variants on `comp` for `prop_exprs`.
pub fn eval_derived_variants(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    prop_exprs: &BTreeMap<String, Expr>,
) -> BTreeSet<String> {
    let mut active = BTreeSet::new();
    for v in &comp.variants {
        if crate::typecheck::is_prop_derived_variant(comp, v) {
            if let VariantKind::Boolean { name, triggers } = &v.kind {
                if eval_prop_triggers(graph, file, triggers, prop_exprs) {
                    active.insert(name.clone());
                }
            }
        }
    }
    active
}

pub(crate) fn apply_derived_variants_from_bindings(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    bindings: &BTreeMap<String, PropBinding>,
    active_variants: &mut BTreeSet<String>,
) {
    let prop_exprs: BTreeMap<String, Expr> = bindings
        .iter()
        .map(|(k, pb)| (k.clone(), graph.resolve_expr(file, &pb.expr)))
        .collect();
    for v in &comp.variants {
        if crate::typecheck::is_prop_derived_variant(comp, v) {
            if let VariantKind::Boolean { name, triggers } = &v.kind {
                if eval_prop_triggers(graph, file, triggers, &prop_exprs) {
                    active_variants.insert(name.clone());
                } else {
                    active_variants.remove(name);
                }
            }
        }
    }
}

pub(crate) fn substitute_expr(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    bindings: &BTreeMap<String, PropBinding>,
    depth: usize,
) -> Expr {
    substitute_expr_with_variants(graph, file, expr, &BTreeSet::new(), bindings, depth)
}

pub(crate) fn substitute_expr_with_variants(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    active_variants: &BTreeSet<String>,
    bindings: &BTreeMap<String, PropBinding>,
    depth: usize,
) -> Expr {
    if depth > 16 {
        return expr.clone();
    }
    match expr {
        Expr::Var(path) => {
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                return substitute_expr_with_variants(
                    graph,
                    file,
                    &pb.expr,
                    active_variants,
                    bindings,
                    depth + 1,
                );
            }
            if path.segments.len() >= 2 {
                if let Some(pb) = bindings.get(&path.segments[0]) {
                    let base = substitute_expr_with_variants(
                        graph,
                        file,
                        &pb.expr,
                        active_variants,
                        bindings,
                        depth + 1,
                    );
                    if let Some(field_val) = resolve_expr_member_path(&base, &path.segments[1..]) {
                        return substitute_expr_with_variants(
                            graph,
                            file,
                            &field_val,
                            active_variants,
                            bindings,
                            depth + 1,
                        );
                    }
                }
            }
            if let Some((tok_file, tok_val)) =
                graph.resolve_token_value_for_variants(file, path, active_variants)
            {
                return substitute_expr_with_variants(
                    graph,
                    &tok_file,
                    &tok_val,
                    active_variants,
                    bindings,
                    depth + 1,
                );
            }
            expr.clone()
        }
        Expr::Reference(path) => {
            let key = path.display();
            if let Some(pb) = bindings.get(&key) {
                return substitute_expr_with_variants(
                    graph,
                    file,
                    &pb.expr,
                    active_variants,
                    bindings,
                    depth + 1,
                );
            }
            if path.segments.len() >= 2 {
                if let Some(pb) = bindings.get(&path.segments[0]) {
                    let base = substitute_expr_with_variants(
                        graph,
                        file,
                        &pb.expr,
                        active_variants,
                        bindings,
                        depth + 1,
                    );
                    if let Some(field_val) = resolve_expr_member_path(&base, &path.segments[1..]) {
                        return substitute_expr_with_variants(
                            graph,
                            file,
                            &field_val,
                            active_variants,
                            bindings,
                            depth + 1,
                        );
                    }
                }
            }
            if let Some((tok_file, tok_val)) =
                graph.resolve_token_value_for_variants(file, path, active_variants)
            {
                return substitute_expr_with_variants(
                    graph,
                    &tok_file,
                    &tok_val,
                    active_variants,
                    bindings,
                    depth + 1,
                );
            }
            expr.clone()
        }
        Expr::Keyword(word) => {
            let key = word.strip_prefix('$').unwrap_or(word);
            if let Some(pb) = bindings.get(key) {
                return substitute_expr_with_variants(
                    graph,
                    file,
                    &pb.expr,
                    active_variants,
                    bindings,
                    depth + 1,
                );
            }
            let path = RefPath::single(key);
            if let Some((tok_file, tok_val)) =
                graph.resolve_token_value_for_variants(file, &path, active_variants)
            {
                return substitute_expr_with_variants(
                    graph,
                    &tok_file,
                    &tok_val,
                    active_variants,
                    bindings,
                    depth + 1,
                );
            }
            expr.clone()
        }
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: substitute_expr_with_variants(
                        graph,
                        file,
                        &a.value,
                        active_variants,
                        bindings,
                        depth + 1,
                    ),
                })
                .collect(),
        },
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| {
                    substitute_expr_with_variants(graph, file, i, active_variants, bindings, depth + 1)
                })
                .collect(),
        ),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        substitute_expr_with_variants(
                            graph,
                            file,
                            v,
                            active_variants,
                            bindings,
                            depth + 1,
                        ),
                    )
                })
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|i| {
                    substitute_expr_with_variants(graph, file, i, active_variants, bindings, depth + 1)
                })
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|i| {
                    substitute_expr_with_variants(graph, file, i, active_variants, bindings, depth + 1)
                })
                .collect(),
        ),
        Expr::Range { min, max } => Expr::Range {
            min: Box::new(substitute_expr(graph, file, min, bindings, depth + 1)),
            max: Box::new(substitute_expr(graph, file, max, bindings, depth + 1)),
        },
        other => other.clone(),
    }
}

/// Evaluate a single [`Expr`] with optional component prop bindings, resolving tokens,
/// prop references, and pure math/color functions (`calc`, `clamp`, `lerp`, `mix`, `shade`,
/// `tint`, `darken`).
pub fn eval_expr_with_props(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    props: &BTreeMap<String, Expr>,
) -> Expr {
    let bindings: BTreeMap<String, PropBinding> = props
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                PropBinding {
                    expr: v.clone(),
                    from_instance: true,
                    prop_name: k.clone(),
                },
            )
        })
        .collect();
    let subst = substitute_expr(graph, file, expr, &bindings, 0);
    let target = graph
        .documents
        .get(file)
        .map(|d| d.effective_target())
        .unwrap_or("any");
    let selected = if target != "any" {
        resolve_select_expr(&subst, &[target])
    } else {
        subst
    };
    eval_math_expr(&selected)
}

/// Expand a hex color (`#rgb` or `#rrggbb`) into a 5-stop shaded pigment ramp
/// (deep shadow → mid shadow → base → warm highlight → bright glow).
pub fn shaded_palette_hex(hex: &str) -> Option<Vec<String>> {
    let rgb = parse_hex_rgb(hex)?;
    Some(vec![
        rgb_to_hex(mix_rgb(rgb, (0.0, 0.0, 0.0), 0.55)),
        rgb_to_hex(mix_rgb(rgb, (0.0, 0.0, 0.0), 0.25)),
        rgb_to_hex(rgb),
        rgb_to_hex(mix_rgb(rgb, (255.0, 255.0, 255.0), 0.28)),
        rgb_to_hex(mix_rgb(rgb, (255.0, 255.0, 255.0), 0.58)),
    ])
}

fn parse_hex_rgb(raw: &str) -> Option<(f64, f64, f64)> {
    let s = raw.trim().strip_prefix('#')?;
    if !s.is_ascii() {
        return None;
    }
    if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some((f64::from(r), f64::from(g), f64::from(b)))
    } else if s.len() >= 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some((f64::from(r), f64::from(g), f64::from(b)))
    } else {
        None
    }
}

fn mix_rgb(a: (f64, f64, f64), b: (f64, f64, f64), t: f64) -> (f64, f64, f64) {
    let k = t.clamp(0.0, 1.0);
    (
        a.0 + (b.0 - a.0) * k,
        a.1 + (b.1 - a.1) * k,
        a.2 + (b.2 - a.2) * k,
    )
}

fn srgb_channel_to_linear(c: f64) -> f64 {
    let v = (c / 255.0).clamp(0.0, 1.0);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_channel(v: f64) -> f64 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).clamp(0.0, 255.0)
}

fn rgb_to_oklab(rgb: (f64, f64, f64)) -> (f64, f64, f64) {
    let r = srgb_channel_to_linear(rgb.0);
    let g = srgb_channel_to_linear(rgb.1);
    let b = srgb_channel_to_linear(rgb.2);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    (
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    )
}

fn oklab_to_rgb(lab: (f64, f64, f64)) -> (f64, f64, f64) {
    let (l_val, a, b) = lab;
    let l_ = l_val + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l_val - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l_val - 0.0894841775 * a - 1.2914855480 * b;
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let bl = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;
    (
        linear_to_srgb_channel(r),
        linear_to_srgb_channel(g),
        linear_to_srgb_channel(bl),
    )
}

fn oklch_to_rgb(l: f64, c: f64, h_deg: f64) -> (f64, f64, f64) {
    let rad = h_deg.to_radians();
    oklab_to_rgb((l, c * rad.cos(), c * rad.sin()))
}

fn parse_color_mix_stop(expr: &Expr) -> Option<((f64, f64, f64), Option<f64>)> {
    if let Some(rgb) = expr_as_hex_color(expr).and_then(parse_hex_rgb) {
        return Some((rgb, None));
    }
    if let Expr::List(items) | Expr::Spaced(items) = expr {
        let mut color = None;
        let mut pct = None;
        for item in items {
            if color.is_none() {
                if let Some(rgb) = expr_as_hex_color(item).and_then(parse_hex_rgb) {
                    color = Some(rgb);
                    continue;
                }
            }
            if pct.is_none() {
                if let Expr::Measurement { value, unit } = item {
                    if unit == "%" {
                        pct = Some(*value);
                    }
                } else if let Some(n) = item.as_f64() {
                    pct = Some(n);
                }
            }
        }
        return color.map(|c| (c, pct));
    }
    if let Expr::Raw(raw) = expr {
        let mut color = None;
        let mut pct = None;
        for tok in raw.split_whitespace() {
            if color.is_none() && tok.starts_with('#') {
                color = parse_hex_rgb(tok);
            } else if pct.is_none() {
                if let Some(n) = tok.strip_suffix('%').and_then(|s| s.parse::<f64>().ok()) {
                    pct = Some(n);
                }
            }
        }
        return color.map(|c| (c, pct));
    }
    None
}

fn eval_color_mix(args: &[Expr]) -> Option<String> {
    if args.len() != 3 {
        return None;
    }
    let space_str = match &args[0] {
        Expr::Keyword(s) | Expr::Str(s) | Expr::Raw(s) => s.to_ascii_lowercase(),
        Expr::List(items) | Expr::Spaced(items) => items
            .iter()
            .filter_map(|e| e.as_str_like())
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase(),
        _ => return None,
    };
    let (ca, pa) = parse_color_mix_stop(&args[1])?;
    let (cb, pb) = parse_color_mix_stop(&args[2])?;
    let (w1, w2) = match (pa, pb) {
        (Some(p1), Some(p2)) => {
            let sum = p1 + p2;
            if sum <= 1e-9 {
                return None;
            }
            (p1 / sum, p2 / sum)
        }
        (Some(p1), None) => {
            let f1 = (p1 / 100.0).clamp(0.0, 1.0);
            (f1, 1.0 - f1)
        }
        (None, Some(p2)) => {
            let f2 = (p2 / 100.0).clamp(0.0, 1.0);
            (1.0 - f2, f2)
        }
        (None, None) => (0.5, 0.5),
    };
    let out = if space_str.contains("oklab") {
        let la = rgb_to_oklab(ca);
        let lb = rgb_to_oklab(cb);
        oklab_to_rgb((
            la.0 * w1 + lb.0 * w2,
            la.1 * w1 + lb.1 * w2,
            la.2 * w1 + lb.2 * w2,
        ))
    } else if space_str.contains("oklch") {
        let la = rgb_to_oklab(ca);
        let lb = rgb_to_oklab(cb);
        let c1 = (la.1 * la.1 + la.2 * la.2).sqrt();
        let c2 = (lb.1 * lb.1 + lb.2 * lb.2).sqrt();
        let h1 = la.2.atan2(la.1).to_degrees().rem_euclid(360.0);
        let h2 = lb.2.atan2(lb.1).to_degrees().rem_euclid(360.0);
        let h = if c1 < 1e-6 {
            h2
        } else if c2 < 1e-6 {
            h1
        } else {
            let mut dh = h2 - h1;
            if dh > 180.0 {
                dh -= 360.0;
            } else if dh < -180.0 {
                dh += 360.0;
            }
            (h1 + dh * w2).rem_euclid(360.0)
        };
        oklch_to_rgb(la.0 * w1 + lb.0 * w2, c1 * w1 + c2 * w2, h)
    } else if space_str.contains("srgb-linear") {
        let r = srgb_channel_to_linear(ca.0) * w1 + srgb_channel_to_linear(cb.0) * w2;
        let g = srgb_channel_to_linear(ca.1) * w1 + srgb_channel_to_linear(cb.1) * w2;
        let b = srgb_channel_to_linear(ca.2) * w1 + srgb_channel_to_linear(cb.2) * w2;
        (
            linear_to_srgb_channel(r),
            linear_to_srgb_channel(g),
            linear_to_srgb_channel(b),
        )
    } else {
        mix_rgb(ca, cb, w2)
    };
    Some(rgb_to_hex(out))
}

fn eval_oklch(args: &[Expr]) -> Option<String> {
    let flat: Vec<&Expr> = if args.len() == 1 {
        if let Expr::List(items) | Expr::Spaced(items) = &args[0] {
            items.iter().collect()
        } else {
            return None;
        }
    } else {
        args.iter().collect()
    };
    if flat.len() < 3 {
        return None;
    }
    let l = match flat[0] {
        Expr::Measurement { value, unit } if unit == "%" => value / 100.0,
        e => e.as_f64()?,
    };
    let c = flat[1].as_f64()?;
    let h = flat[2].as_f64()?;
    Some(rgb_to_hex(oklch_to_rgb(l, c, h)))
}

fn rgb_to_hex(c: (f64, f64, f64)) -> String {
    let r = c.0.round().clamp(0.0, 255.0) as u8;
    let g = c.1.round().clamp(0.0, 255.0) as u8;
    let b = c.2.round().clamp(0.0, 255.0) as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn expr_as_hex_color(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::HexColor(h) => Some(h.as_str()),
        Expr::Str(s) if s.trim().starts_with('#') => Some(s.trim()),
        _ => None,
    }
}

/// Evaluate target-keyed `select(<target>: ..., fallback: ...)` expressions by walking
/// `target_chain` (e.g. `["macos", "swiftui"]` or `["mobile-web", "html"]`) in priority order,
/// falling back to the `fallback:` (or `default:`) argument if no target in the chain matches.
pub fn resolve_select_expr(expr: &Expr, target_chain: &[&str]) -> Expr {
    match expr {
        Expr::FunctionCall { name, args } if name.eq_ignore_ascii_case("select") => {
            for target in target_chain {
                if let Some(arg) = args.iter().find(|a| {
                    a.name
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(target))
                }) {
                    return resolve_select_expr(&arg.value, target_chain);
                }
            }
            if let Some(fb) = args.iter().find(|a| {
                matches!(
                    a.name.as_deref().map(|s| s.to_ascii_lowercase()).as_deref(),
                    Some("fallback" | "default")
                )
            }) {
                return resolve_select_expr(&fb.value, target_chain);
            }
            if let Some(first) = args.first() {
                return resolve_select_expr(&first.value, target_chain);
            }
            expr.clone()
        }
        Expr::FunctionCall { name, args } => Expr::FunctionCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| CallArg {
                    name: a.name.clone(),
                    value: resolve_select_expr(&a.value, target_chain),
                })
                .collect(),
        },
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|e| resolve_select_expr(e, target_chain))
                .collect(),
        ),
        Expr::Spaced(items) => Expr::Spaced(
            items
                .iter()
                .map(|e| resolve_select_expr(e, target_chain))
                .collect(),
        ),
        Expr::Comma(items) => Expr::Comma(
            items
                .iter()
                .map(|e| resolve_select_expr(e, target_chain))
                .collect(),
        ),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), resolve_select_expr(v, target_chain)))
                .collect(),
        ),
        _ => expr.clone(),
    }
}

/// Extract the explicit `fallback:` (or last) scalar from `prefer(preferred, fallback: fb)` for
/// targets that cannot evaluate a preferred unit/expression natively.
pub fn resolve_prefer_fallback(expr: &Expr) -> Expr {
    match expr {
        Expr::FunctionCall { name, args } if name.eq_ignore_ascii_case("prefer") => {
            if let Some(fb) = args
                .iter()
                .find(|a| a.name.as_deref() == Some("fallback"))
            {
                return resolve_prefer_fallback(&fb.value);
            }
            if let Some(last) = args.last() {
                return resolve_prefer_fallback(&last.value);
            }
            expr.clone()
        }
        _ => expr.clone(),
    }
}

/// Built-in pure math and color helper functions evaluated statically by [`eval_math_expr`].
pub const BUILTIN_EVAL_FUNCTIONS: &[(&str, &str)] = &[
    ("clamp(v, lo, hi)", "Clamp numeric value or measurement"),
    ("lerp(a, b, t)", "Linear interpolate numbers or hex colors"),
    ("mix(a, b, t)", "Alias of lerp for colors or numbers"),
    ("min(a, b, ...)", "Minimum numeric value"),
    ("max(a, b, ...)", "Maximum numeric value"),
    ("round(v)", "Round numeric value"),
    ("calc(expr)", "Inline arithmetic expression"),
    ("shade(hex)", "Generate 5-step tonal palette from hex color"),
    ("tint(hex, amt)", "Mix hex color toward #ffffff"),
    ("darken(hex, amt)", "Mix hex color toward #000000"),
];

/// Evaluate pure math and color functions (`clamp`, `lerp`, `mix`, `min`, `max`, `round`, `calc`,
/// `shade`, `tint`, `darken`) on already-resolved [`Expr`] trees. Leaves other expressions untouched.
pub fn eval_math_expr(expr: &Expr) -> Expr {
    match expr {
        Expr::FunctionCall { name, args } => {
            let eval_args: Vec<Expr> = args.iter().map(|a| eval_math_expr(&a.value)).collect();
            let lname = name.to_ascii_lowercase();
            match lname.as_str() {
                "clamp" if eval_args.len() == 3 => {
                    if let (Some(v), Some(lo), Some(hi)) = (
                        eval_args[0].as_f64(),
                        eval_args[1].as_f64(),
                        eval_args[2].as_f64(),
                    ) {
                        if v.is_finite() && lo.is_finite() && hi.is_finite() {
                            let out = v.clamp(lo.min(hi), lo.max(hi));
                            return make_num_with_unit(out, eval_args[0].unit());
                        }
                    }
                }
                "lerp" | "mix" if eval_args.len() == 3 => {
                    if let (Some(ca), Some(cb), Some(t)) = (
                        expr_as_hex_color(&eval_args[0]).and_then(parse_hex_rgb),
                        expr_as_hex_color(&eval_args[1]).and_then(parse_hex_rgb),
                        eval_args[2].as_f64(),
                    ) {
                        return Expr::HexColor(rgb_to_hex(mix_rgb(ca, cb, t)));
                    }
                    if let (Some(a), Some(b), Some(t)) = (
                        eval_args[0].as_f64(),
                        eval_args[1].as_f64(),
                        eval_args[2].as_f64(),
                    ) {
                        let out = a + (b - a) * t;
                        return make_num_with_unit(out, eval_args[0].unit().or_else(|| eval_args[1].unit()));
                    }
                }
                "shade" if eval_args.len() == 1 => {
                    if let Some(ramp) = expr_as_hex_color(&eval_args[0]).and_then(shaded_palette_hex) {
                        return Expr::List(ramp.into_iter().map(Expr::HexColor).collect());
                    }
                }
                "tint" if eval_args.len() == 2 => {
                    if let (Some(rgb), Some(amount)) = (
                        expr_as_hex_color(&eval_args[0]).and_then(parse_hex_rgb),
                        eval_args[1].as_f64(),
                    ) {
                        return Expr::HexColor(rgb_to_hex(mix_rgb(rgb, (255.0, 255.0, 255.0), amount)));
                    }
                }
                "darken" if eval_args.len() == 2 => {
                    if let (Some(rgb), Some(amount)) = (
                        expr_as_hex_color(&eval_args[0]).and_then(parse_hex_rgb),
                        eval_args[1].as_f64(),
                    ) {
                        return Expr::HexColor(rgb_to_hex(mix_rgb(rgb, (0.0, 0.0, 0.0), amount)));
                    }
                }
                "color-mix" if eval_args.len() == 3 => {
                    if let Some(hex) = eval_color_mix(&eval_args) {
                        return Expr::HexColor(hex);
                    }
                }
                "oklch" => {
                    if let Some(hex) = eval_oklch(&eval_args) {
                        return Expr::HexColor(hex);
                    }
                }
                "min" if !eval_args.is_empty() => {
                    let nums: Option<Vec<f64>> = eval_args.iter().map(Expr::as_f64).collect();
                    if let Some(ns) = nums {
                        let m = ns.into_iter().fold(f64::INFINITY, f64::min);
                        return make_num_with_unit(m, eval_args[0].unit());
                    }
                }
                "max" if !eval_args.is_empty() => {
                    let nums: Option<Vec<f64>> = eval_args.iter().map(Expr::as_f64).collect();
                    if let Some(ns) = nums {
                        let m = ns.into_iter().fold(f64::NEG_INFINITY, f64::max);
                        return make_num_with_unit(m, eval_args[0].unit());
                    }
                }
                "round" if eval_args.len() == 1 => {
                    if let Some(v) = eval_args[0].as_f64() {
                        return make_num_with_unit(v.round(), eval_args[0].unit());
                    }
                }
                "calc" if eval_args.len() == 1 => {
                    if let Some(res) = eval_calc_arg(&eval_args[0]) {
                        return res;
                    }
                }
                _ => {}
            }
            Expr::FunctionCall {
                name: name.clone(),
                args: args
                    .iter()
                    .zip(eval_args)
                    .map(|(orig, val)| CallArg {
                        name: orig.name.clone(),
                        value: val,
                    })
                    .collect(),
            }
        }
        Expr::List(items) => Expr::List(items.iter().map(eval_math_expr).collect()),
        Expr::Map(entries) => Expr::Map(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), eval_math_expr(v)))
                .collect(),
        ),
        Expr::Raw(raw) if raw.trim_start().starts_with("calc(") && raw.trim_end().ends_with(')') => {
            let trimmed = raw.trim();
            let inner = &trimmed[5..trimmed.len() - 1];
            if let Some((val, unit)) = eval_simple_arith_str(inner) {
                return make_num_with_unit(val, unit.as_deref());
            }
            expr.clone()
        }
        other => other.clone(),
    }
}

fn make_num_with_unit(value: f64, unit: Option<&str>) -> Expr {
    match unit {
        Some(u) if !u.is_empty() => Expr::Measurement {
            value,
            unit: u.to_string(),
        },
        _ => Expr::Number(value),
    }
}

fn eval_calc_arg(arg: &Expr) -> Option<Expr> {
    match arg {
        Expr::Spaced(items) => {
            let parts: Vec<String> = items
                .iter()
                .map(|e| match e {
                    Expr::Number(n) => n.to_string(),
                    Expr::Measurement { value, unit } => format!("{value}{unit}"),
                    Expr::Keyword(k) | Expr::Str(k) | Expr::Raw(k) => k.clone(),
                    _ => String::new(),
                })
                .collect();
            let joined = parts.join(" ");
            let (val, unit) = eval_simple_arith_str(&joined)?;
            Some(make_num_with_unit(val, unit.as_deref()))
        }
        Expr::Str(s) | Expr::Raw(s) => {
            let (val, unit) = eval_simple_arith_str(s)?;
            Some(make_num_with_unit(val, unit.as_deref()))
        }
        Expr::Number(_) | Expr::Measurement { .. } => Some(arg.clone()),
        _ => None,
    }
}

/// Pure, safe recursive-descent arithmetic evaluator for `a + b * c` with optional uniform CSS units.
fn eval_simple_arith_str(input: &str) -> Option<(f64, Option<String>)> {
    #[derive(Debug, Clone)]
    enum Tok {
        Num(f64, Option<String>),
        Op(char),
        LParen,
        RParen,
    }

    let mut toks = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if matches!(ch, '+' | '*' | '/') {
            toks.push(Tok::Op(ch));
            i += 1;
            continue;
        }
        if ch == '-' {
            let is_unary = toks.is_empty()
                || matches!(toks.last(), Some(Tok::Op(_)) | Some(Tok::LParen));
            if !is_unary {
                toks.push(Tok::Op('-'));
                i += 1;
                continue;
            }
        }
        if ch == '(' {
            toks.push(Tok::LParen);
            i += 1;
            continue;
        }
        if ch == ')' {
            toks.push(Tok::RParen);
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' || ch == '-' {
            let start = i;
            if ch == '-' {
                i += 1;
            }
            while i < bytes.len() && ((bytes[i] as char).is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num: f64 = input[start..i].parse().ok()?;
            let ustart = i;
            while i < bytes.len()
                && ((bytes[i] as char).is_ascii_alphabetic() || bytes[i] == b'%')
            {
                i += 1;
            }
            let unit = if i > ustart {
                Some(input[ustart..i].to_string())
            } else {
                None
            };
            toks.push(Tok::Num(num, unit));
            continue;
        }
        return None;
    }

    struct Parser<'a> {
        toks: &'a [Tok],
        pos: usize,
        depth: usize,
    }

    const MAX_ARITH_DEPTH: usize = 64;

    impl<'a> Parser<'a> {
        fn parse_add(&mut self) -> Option<(f64, Option<String>)> {
            if self.depth > MAX_ARITH_DEPTH {
                return None;
            }
            let (mut acc, mut unit) = self.parse_mul()?;
            while let Some(Tok::Op(op @ ('+' | '-'))) = self.toks.get(self.pos) {
                let op = *op;
                self.pos += 1;
                let (rhs, runit) = self.parse_mul()?;
                // Reject incompatible units (e.g. `100% - 16px` stays symbolic!)
                if let (Some(u1), Some(u2)) = (&unit, &runit) {
                    if u1 != u2 {
                        return None;
                    }
                }
                if unit.is_none() {
                    unit = runit;
                }
                if op == '+' {
                    acc += rhs;
                } else {
                    acc -= rhs;
                }
                if !acc.is_finite() {
                    return None;
                }
            }
            Some((acc, unit))
        }

        fn parse_mul(&mut self) -> Option<(f64, Option<String>)> {
            if self.depth > MAX_ARITH_DEPTH {
                return None;
            }
            let (mut acc, mut unit) = self.parse_primary()?;
            while let Some(Tok::Op(op @ ('*' | '/'))) = self.toks.get(self.pos) {
                let op = *op;
                self.pos += 1;
                let (rhs, runit) = self.parse_primary()?;
                if op == '*' {
                    acc *= rhs;
                    if unit.is_none() {
                        unit = runit;
                    }
                } else {
                    if rhs.abs() < 1e-12 {
                        return None;
                    }
                    acc /= rhs;
                    if unit == runit {
                        unit = None;
                    }
                }
                if !acc.is_finite() {
                    return None;
                }
            }
            Some((acc, unit))
        }

        fn parse_primary(&mut self) -> Option<(f64, Option<String>)> {
            match self.toks.get(self.pos)? {
                Tok::Num(n, u) => {
                    if !n.is_finite() {
                        return None;
                    }
                    self.pos += 1;
                    Some((*n, u.clone()))
                }
                Tok::LParen => {
                    if self.depth >= MAX_ARITH_DEPTH {
                        return None;
                    }
                    self.pos += 1;
                    self.depth += 1;
                    let inner = self.parse_add();
                    self.depth -= 1;
                    let inner = inner?;
                    if !matches!(self.toks.get(self.pos), Some(Tok::RParen)) {
                        return None;
                    }
                    self.pos += 1;
                    Some(inner)
                }
                _ => None,
            }
        }
    }

    let mut p = Parser {
        toks: &toks,
        pos: 0,
        depth: 0,
    };
    let result = p.parse_add()?;
    if p.pos != toks.len() || !result.0.is_finite() {
        return None;
    }
    Some(result)
}

#[cfg(test)]
mod hardening_tests {
    use super::*;

    #[test]
    fn non_ascii_hex_deep_calc_and_nan_clamp_do_not_panic() {
        assert_eq!(parse_hex_rgb("#éa"), None);
        assert_eq!(parse_hex_rgb("#ééé"), None);
        assert_eq!(crate::lower::parse_hex_rgba("#🎉🎉"), (0.0, 0.0, 0.0, 1.0));

        // Deeply nested calc expression returns None instead of overflowing stack
        let deep = format!("{}1{}", "(".repeat(200), ")".repeat(200));
        assert_eq!(eval_simple_arith_str(&deep), None);

        // Overflowing arithmetic returns None instead of NaN/Inf
        assert_eq!(eval_simple_arith_str("1e308 * 10 - 1e308 * 10"), None);

        // clamp() with NaN bounds must never panic
        let nan_clamp = Expr::FunctionCall {
            name: "clamp".to_string(),
            args: vec![
                crate::ast::CallArg { name: None, value: Expr::Number(1.0) },
                crate::ast::CallArg { name: None, value: Expr::Number(f64::NAN) },
                crate::ast::CallArg { name: None, value: Expr::Number(f64::NAN) },
            ],
        };
        let _ = eval_math_expr(&nan_clamp);

        // Deeply nested `.pc` document returns clean ParseError instead of stack overflow
        let nested_pc = format!(
            "target html\npublic component Deep {{\n  render {}\n}}",
            "div { ".repeat(200) + &"}".repeat(200)
        );
        assert!(crate::parser::parse_document(&nested_pc, "deep.pc").is_err());
    }
}
