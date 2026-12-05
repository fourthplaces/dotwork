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

fn upsert_doc_annotation(doc: &mut Option<DocComment>, ann: DocAnnotation) {
    let comment = doc.get_or_insert_with(DocComment::default);
    if let Some(existing) = comment.annotations.iter_mut().find(|a| a.name == ann.name) {
        *existing = ann;
    } else {
        comment.annotations.push(ann);
    }
}

fn find_element_mut<'a>(doc: &'a mut Document, id: &str) -> Option<&'a mut ElementNode> {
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

fn find_in_element_mut<'a>(el: &'a mut ElementNode, id: &str) -> Option<&'a mut ElementNode> {
    if el.id == id || el.name.as_deref() == Some(id) {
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
