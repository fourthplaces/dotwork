//! Granular, target-agnostic AST mutations keyed by `(source_id | name, property)` so
//! collaborative sessions, MCP tools, and Designer UI edits patch `.pc` cleanly without
//! clobbering unrelated declarations.

use serde::{Deserialize, Serialize};

use crate::ast::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum MutationOp {
    /// Update a component's `prop` default value (by component name + prop name).
    SetPropDefault {
        component: String,
        prop: String,
        value: Expr,
    },
    /// Set or insert a declaration inside an element's base or variant `style` block.
    SetElementStyleDecl {
        element_id: String,
        #[serde(default)]
        variant_combo: Vec<String>,
        property: String,
        value: Expr,
    },
    /// Patch a nested field inside a composite style declaration (e.g. `border.width`,
    /// `padding.x`, `shadow.1.blur`, `turn.angle`) without replacing sibling fields.
    SetElementStyleSubKey {
        element_id: String,
        #[serde(default)]
        variant_combo: Vec<String>,
        property: String,
        /// Path segments into nested [`Expr::Map`] keys or numeric [`Expr::List`] indices.
        path: Vec<String>,
        value: Expr,
    },
    /// Set or insert a named argument on an element (`at`, `size`, `depth`, `kind`, `move`, etc.),
    /// optionally patching a nested sub-path inside a composite arg (e.g. `turn.angle`, `curve.loops`).
    SetElementArg {
        element_id: String,
        arg: String,
        #[serde(default)]
        path: Vec<String>,
        value: Expr,
    },
    /// Remove a declaration inside an element's base or variant `style` block.
    RemoveElementStyleDecl {
        element_id: String,
        #[serde(default)]
        variant_combo: Vec<String>,
        property: String,
    },
    /// Update a top-level `token` value.
    SetToken { name: String, value: Expr },
    /// Update `@frame(x, y, width, height)` docco metadata on a component or standalone frame.
    SetFrameBounds {
        target_id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

/// Apply a single mutation to a [`Document`]. Returns `true` if a node was updated.
pub fn apply_mutation(doc: &mut Document, op: &MutationOp) -> bool {
    match op {
        MutationOp::SetPropDefault {
            component,
            prop,
            value,
        } => {
            if let Some(comp) = doc.components.iter_mut().find(|c| c.name == *component) {
                if let Some((ns_name, prop_name)) = prop.split_once('.') {
                    if let Some(ns) = comp.namespaces.iter_mut().find(|n| n.name == ns_name) {
                        if let Some(p) = ns.props.iter_mut().find(|p| p.name == prop_name) {
                            p.default = Some(value.clone());
                            return true;
                        }
                    }
                }
                if let Some(p) = comp.props.iter_mut().find(|p| p.name == *prop) {
                    p.default = Some(value.clone());
                    return true;
                }
                for ns in &mut comp.namespaces {
                    if let Some(p) = ns.props.iter_mut().find(|p| p.name == *prop) {
                        p.default = Some(value.clone());
                        return true;
                    }
                }
            }
            false
        }
        MutationOp::SetToken { name, value } => {
            if let Some((ns_name, tok_name)) = name.split_once('.') {
                if let Some(ns) = doc.namespaces.iter_mut().find(|n| n.name == ns_name) {
                    if let Some(tok) = ns.tokens.iter_mut().find(|t| t.name == tok_name) {
                        tok.value = value.clone();
                        return true;
                    }
                }
            }
            if let Some(tok) = doc.tokens.iter_mut().find(|t| t.name == *name) {
                tok.value = value.clone();
                return true;
            }
            false
        }
        MutationOp::SetElementStyleDecl {
            element_id,
            variant_combo,
            property,
            value,
        } => {
            let target_combos: Vec<Vec<String>> = if variant_combo.is_empty() {
                Vec::new()
            } else {
                vec![variant_combo.clone()]
            };
            if let Some(el) = find_element_mut(doc, element_id) {
                if let Some(style) = el
                    .styles
                    .iter_mut()
                    .find(|s| s.variant_combos == target_combos)
                {
                    if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property)
                    {
                        decl.value = value.clone();
                    } else {
                        style.declarations.push(Decl {
                            id: format!("{}:decl:{property}", style.id),
                            name: property.clone(),
                            value: value.clone(),
                            span: Span::default(),
                        });
                    }
                } else {
                    el.styles.push(StyleBlock {
                        id: format!("{}:style:{}", el.id, el.styles.len()),
                        is_public: false,
                        name: None,
                        variant_combos: target_combos,
                        extends: Vec::new(),
                        declarations: vec![Decl {
                            id: format!("{}:decl:{property}", el.id),
                            name: property.clone(),
                            value: value.clone(),
                            span: Span::default(),
                        }],
                        span: Span::default(),
                    });
                }
                return true;
            }
            false
        }
        MutationOp::SetElementStyleSubKey {
            element_id,
            variant_combo,
            property,
            path,
            value,
        } => {
            if path.is_empty() {
                return apply_mutation(
                    doc,
                    &MutationOp::SetElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: value.clone(),
                    },
                );
            }
            let target_combos: Vec<Vec<String>> = if variant_combo.is_empty() {
                Vec::new()
            } else {
                vec![variant_combo.clone()]
            };
            if let Some(el) = find_element_mut(doc, element_id) {
                let style = if let Some(existing) = el
                    .styles
                    .iter_mut()
                    .find(|s| s.variant_combos == target_combos)
                {
                    existing
                } else {
                    el.styles.push(StyleBlock {
                        id: format!("{}:style:{}", el.id, el.styles.len()),
                        is_public: false,
                        name: None,
                        variant_combos: target_combos,
                        extends: Vec::new(),
                        declarations: Vec::new(),
                        span: Span::default(),
                    });
                    el.styles.last_mut().unwrap()
                };
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    return patch_expr_path(&mut decl.value, path, value);
                } else {
                    let mut root = Expr::Map(Vec::new());
                    if patch_expr_path(&mut root, path, value) {
                        style.declarations.push(Decl {
                            id: format!("{}:decl:{property}", style.id),
                            name: property.clone(),
                            value: root,
                            span: Span::default(),
                        });
                        return true;
                    }
                }
            }
            false
        }
        MutationOp::SetElementArg {
            element_id,
            arg,
            path,
            value,
        } => {
            if let Some(el) = find_element_mut(doc, element_id) {
                if path.is_empty() {
                    if let Some((_, existing)) = el.args.iter_mut().find(|(k, _)| k == arg) {
                        *existing = value.clone();
                    } else {
                        el.args.push((arg.clone(), value.clone()));
                    }
                    return true;
                }
                if let Some((_, existing)) = el.args.iter_mut().find(|(k, _)| k == arg) {
                    return patch_expr_path(existing, path, value);
                }
                let mut root = Expr::Map(Vec::new());
                if patch_expr_path(&mut root, path, value) {
                    el.args.push((arg.clone(), root));
                    return true;
                }
            }
            false
        }
        MutationOp::RemoveElementStyleDecl {
            element_id,
            variant_combo,
            property,
        } => {
            let target_combos: Vec<Vec<String>> = if variant_combo.is_empty() {
                Vec::new()
            } else {
                vec![variant_combo.clone()]
            };
            if let Some(el) = find_element_mut(doc, element_id) {
                if let Some(style) = el
                    .styles
                    .iter_mut()
                    .find(|s| s.variant_combos == target_combos)
                {
                    let before = style.declarations.len();
                    style.declarations.retain(|d| d.name != *property);
                    return style.declarations.len() != before;
                }
            }
            false
        }
        MutationOp::SetFrameBounds {
            target_id,
            x,
            y,
            width,
            height,
        } => {
            let ann = DocAnnotation {
                name: "frame".to_string(),
                args: vec![
                    CallArg {
                        name: Some("x".to_string()),
                        value: Expr::Number(*x),
                    },
                    CallArg {
                        name: Some("y".to_string()),
                        value: Expr::Number(*y),
                    },
                    CallArg {
                        name: Some("width".to_string()),
                        value: Expr::Number(*width),
                    },
                    CallArg {
                        name: Some("height".to_string()),
                        value: Expr::Number(*height),
                    },
                ],
            };
            if let Some(comp) = doc
                .components
                .iter_mut()
                .find(|c| c.id == *target_id || c.name == *target_id)
            {
                upsert_doc_annotation(&mut comp.doc, ann);
                return true;
            }
            if let Some(el) = find_element_mut(doc, target_id) {
                upsert_doc_annotation(&mut el.doc, ann);
                return true;
            }
            false
        }
    }
}

fn patch_expr_path(expr: &mut Expr, path: &[String], value: &Expr) -> bool {
    let Some((head, tail)) = path.split_first() else {
        *expr = value.clone();
        return true;
    };
    if let Ok(idx) = head.parse::<usize>() {
        if let Expr::List(items) = expr {
            if idx < items.len() {
                return patch_expr_path(&mut items[idx], tail, value);
            }
        }
        return false;
    }
    if !matches!(expr, Expr::Map(_)) {
        *expr = Expr::Map(Vec::new());
    }
    if let Expr::Map(entries) = expr {
        if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == head) {
            return patch_expr_path(existing, tail, value);
        }
        let mut next = if tail.is_empty() {
            value.clone()
        } else {
            Expr::Map(Vec::new())
        };
        let ok = if tail.is_empty() {
            true
        } else {
            patch_expr_path(&mut next, tail, value)
        };
        if ok {
            entries.push((head.clone(), next));
        }
        return ok;
    }
    false
}

fn upsert_doc_annotation(doc: &mut Option<DocComment>, ann: DocAnnotation) {
    let comment = doc.get_or_insert_with(DocComment::default);
    if let Some(existing) = comment.annotations.iter_mut().find(|a| a.name == ann.name) {
        *existing = ann;
    } else {
        comment.annotations.push(ann);
    }
}

fn element_matches_segment(el: &ElementNode, seg: &str) -> bool {
    if el.id == seg || el.name.as_deref() == Some(seg) || (el.name.is_none() && el.tag == seg) {
        return true;
    }
    if let Some(ref doc) = el.doc {
        if let Some(ann) = doc.annotations.iter().find(|a| a.name == "id") {
            if let Some(first) = ann.args.first() {
                if let Expr::Str(s) = &first.value {
                    if s == seg {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn find_element_mut<'a>(doc: &'a mut Document, id: &str) -> Option<&'a mut ElementNode> {
    if let Some((scope, rest)) = id.split_once('/') {
        for comp in &mut doc.components {
            if comp.name == scope {
                if let Some(ref mut render) = comp.render {
                    if let Some(found) = find_scoped_in_element_mut(render, rest) {
                        return Some(found);
                    }
                }
            } else if let Some(ref mut render) = comp.render {
                if let Some(scoped_root) = find_in_element_mut(render, scope) {
                    if let Some(found) = find_scoped_in_element_mut(scoped_root, rest) {
                        return Some(found);
                    }
                }
            }
        }
        for frame in &mut doc.frames {
            if element_matches_segment(frame, scope) {
                if let Some(found) = find_scoped_in_element_mut(frame, rest) {
                    return Some(found);
                }
            } else if let Some(scoped_root) = find_in_element_mut(frame, scope) {
                if let Some(found) = find_scoped_in_element_mut(scoped_root, rest) {
                    return Some(found);
                }
            }
        }
        return None;
    }
    for comp in &mut doc.components {
        if let Some(ref mut render) = comp.render {
            if let Some(found) = find_in_element_mut(render, id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = find_in_element_mut(frame, id) {
            return Some(found);
        }
    }
    None
}

fn find_scoped_in_element_mut<'a>(
    el: &'a mut ElementNode,
    path: &str,
) -> Option<&'a mut ElementNode> {
    if let Some((head, tail)) = path.split_once('/') {
        if let Some(next) = find_in_element_mut(el, head) {
            return find_scoped_in_element_mut(next, tail);
        }
        return None;
    }
    find_in_element_mut(el, path)
}

fn find_in_element_mut<'a>(el: &'a mut ElementNode, id: &str) -> Option<&'a mut ElementNode> {
    if element_matches_segment(el, id) {
        return Some(el);
    }
    for child in &mut el.children {
        match child {
            ChildNode::Element(c) => {
                if let Some(found) = find_in_element_mut(c, id) {
                    return Some(found);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(c) = nested {
                        if let Some(found) = find_in_element_mut(c, id) {
                            return Some(found);
                        }
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    None
}
