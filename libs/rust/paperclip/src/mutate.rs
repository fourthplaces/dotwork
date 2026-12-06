//! Granular, target-agnostic, algebraically invertible AST mutations keyed by canonical
//! hierarchical field paths so collaborative human/AI sessions, MCP tools, and Designer UI edits
//! reconcile cleanly, auto-merge disjoint paths, and support per-actor Undo without clobbering
//! peer work.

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
    /// Clear a component's `prop` default value (exact inverse of inserting a new default).
    ClearPropDefault { component: String, prop: String },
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
    /// Remove a nested key inside a composite style declaration (exact inverse of inserting a sub-key).
    RemoveElementStyleSubKey {
        element_id: String,
        #[serde(default)]
        variant_combo: Vec<String>,
        property: String,
        path: Vec<String>,
    },
    /// Set or insert a named argument on an element (`at`, `size`, `depth`, `kind`, `move`, etc.),
    /// optionally patching a nested sub-path inside a composite arg (e.g. `turn.angle`, `curve.loops`).
    SetElementArg {
        element_id: String,
        arg: String,
        #[serde(default, alias = "argPath", alias = "arg_path")]
        path: Vec<String>,
        value: Expr,
    },
    /// Remove a named argument (or nested sub-key within it) from an element.
    RemoveElementArg {
        element_id: String,
        arg: String,
        #[serde(default, alias = "argPath", alias = "arg_path")]
        path: Vec<String>,
    },
    /// Remove a declaration inside an element's base or variant `style` block.
    RemoveElementStyleDecl {
        element_id: String,
        #[serde(default)]
        variant_combo: Vec<String>,
        property: String,
    },
    /// Update a top-level or namespaced `token` value.
    SetToken { name: String, value: Expr },
    /// Update `@frame(x, y, width, height)` docco metadata on a component or standalone frame.
    SetFrameBounds {
        target_id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    /// Remove `@frame(...)` docco metadata (exact inverse of inserting frame bounds).
    RemoveFrameBounds { target_id: String },
    /// Update a `ChildNode::Text` node's value (by `text_id` or `name`).
    SetTextValue { text_id: String, value: Expr },
    /// Insert a child `ElementNode` into `parent_id` (optionally at `index`, else appended).
    /// Returns exact inverse `RemoveChildElement`.
    InsertChildElement {
        parent_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
        element: Box<ElementNode>,
    },
    /// Remove a direct child `ElementNode` (by `child_id` or alias) from `parent_id`.
    /// Returns exact inverse `InsertChildElement` with its original index.
    RemoveChildElement { parent_id: String, child_id: String },
}

impl MutationOp {
    /// Canonical hierarchical address segments within a `.pc` document.
    /// Two ops commute cleanly whenever neither address is a prefix of the other.
    pub fn address_segments(&self) -> Vec<String> {
        let combo_key = |combo: &[String]| -> String {
            if combo.is_empty() {
                "_base".to_string()
            } else {
                let mut sorted = combo.to_vec();
                sorted.sort();
                sorted.join("+")
            }
        };
        match self {
            MutationOp::SetPropDefault { component, prop, .. }
            | MutationOp::ClearPropDefault { component, prop } => {
                let mut segs = vec!["prop".to_string(), component.clone()];
                segs.extend(prop.split('.').map(str::to_string));
                segs
            }
            MutationOp::SetToken { name, .. } => {
                let mut segs = vec!["token".to_string()];
                segs.extend(name.split('.').map(str::to_string));
                segs
            }
            MutationOp::SetElementStyleDecl {
                element_id,
                variant_combo,
                property,
                ..
            }
            | MutationOp::RemoveElementStyleDecl {
                element_id,
                variant_combo,
                property,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("style".to_string());
                segs.push(combo_key(variant_combo));
                segs.push(property.clone());
                segs
            }
            MutationOp::SetElementStyleSubKey {
                element_id,
                variant_combo,
                property,
                path,
                ..
            }
            | MutationOp::RemoveElementStyleSubKey {
                element_id,
                variant_combo,
                property,
                path,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("style".to_string());
                segs.push(combo_key(variant_combo));
                segs.push(property.clone());
                segs.extend(path.iter().cloned());
                segs
            }
            MutationOp::SetElementArg {
                element_id,
                arg,
                path,
                ..
            }
            | MutationOp::RemoveElementArg {
                element_id,
                arg,
                path,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("arg".to_string());
                segs.push(arg.clone());
                segs.extend(path.iter().cloned());
                segs
            }
            MutationOp::SetFrameBounds { target_id, .. }
            | MutationOp::RemoveFrameBounds { target_id } => {
                let mut segs = vec!["frame".to_string()];
                segs.extend(target_id.split('/').map(str::to_string));
                segs
            }
            MutationOp::SetTextValue { text_id, .. } => {
                let mut segs = vec!["text".to_string()];
                segs.extend(text_id.split('/').map(str::to_string));
                segs
            }
            MutationOp::InsertChildElement {
                parent_id, element, ..
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(parent_id.split('/').map(str::to_string));
                segs.push("children".to_string());
                if !element.id.is_empty() {
                    segs.push(element.id.clone());
                } else if let Some(ref name) = element.name {
                    segs.push(name.clone());
                }
                segs
            }
            MutationOp::RemoveChildElement {
                parent_id,
                child_id,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(parent_id.split('/').map(str::to_string));
                segs.push("children".to_string());
                segs.push(child_id.clone());
                segs
            }
        }
    }
}

/// Apply a single mutation to a [`Document`]. Returns `true` if a node was updated.
pub fn apply_mutation(doc: &mut Document, op: &MutationOp) -> bool {
    apply_mutation_with_inverse(doc, op).is_some()
}

/// Apply a single mutation to a [`Document`] and return its exact inverse [`MutationOp`].
/// Applying the returned inverse restores the exact prior AST state.
pub fn apply_mutation_with_inverse(doc: &mut Document, op: &MutationOp) -> Option<MutationOp> {
    match op {
        MutationOp::SetPropDefault {
            component,
            prop,
            value,
        } => {
            let p = find_prop_mut(doc, component, prop)?;
            let prev = p.default.replace(value.clone());
            Some(match prev {
                Some(old) => MutationOp::SetPropDefault {
                    component: component.clone(),
                    prop: prop.clone(),
                    value: old,
                },
                None => MutationOp::ClearPropDefault {
                    component: component.clone(),
                    prop: prop.clone(),
                },
            })
        }
        MutationOp::ClearPropDefault { component, prop } => {
            let p = find_prop_mut(doc, component, prop)?;
            let prev = p.default.take()?;
            Some(MutationOp::SetPropDefault {
                component: component.clone(),
                prop: prop.clone(),
                value: prev,
            })
        }
        MutationOp::SetToken { name, value } => {
            if let Some((ns_name, tok_name)) = name.split_once('.') {
                if let Some(ns) = doc.namespaces.iter_mut().find(|n| n.name == ns_name) {
                    if let Some(tok) = ns.tokens.iter_mut().find(|t| t.name == tok_name) {
                        let old = std::mem::replace(&mut tok.value, value.clone());
                        return Some(MutationOp::SetToken {
                            name: name.clone(),
                            value: old,
                        });
                    }
                }
            }
            if let Some(tok) = doc.tokens.iter_mut().find(|t| t.name == *name) {
                let old = std::mem::replace(&mut tok.value, value.clone());
                return Some(MutationOp::SetToken {
                    name: name.clone(),
                    value: old,
                });
            }
            None
        }
        MutationOp::SetElementStyleDecl {
            element_id,
            variant_combo,
            property,
            value,
        } => {
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
            if let Some(style) = el
                .styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos)
            {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: old,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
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
            Some(MutationOp::RemoveElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::SetElementStyleSubKey {
            element_id,
            variant_combo,
            property,
            path,
            value,
        } => {
            if path.is_empty() {
                return apply_mutation_with_inverse(
                    doc,
                    &MutationOp::SetElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: value.clone(),
                    },
                );
            }
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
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
                return match patch_expr_path_with_prev(&mut decl.value, path, value)? {
                    Some(old) => Some(MutationOp::SetElementStyleSubKey {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        path: path.clone(),
                        value: old,
                    }),
                    None => Some(MutationOp::RemoveElementStyleSubKey {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        path: path.clone(),
                    }),
                };
            }
            let mut root = Expr::Map(Vec::new());
            patch_expr_path_with_prev(&mut root, path, value)?;
            style.declarations.push(Decl {
                id: format!("{}:decl:{property}", style.id),
                name: property.clone(),
                value: root,
                span: Span::default(),
            });
            Some(MutationOp::RemoveElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::RemoveElementStyleSubKey {
            element_id,
            variant_combo,
            property,
            path,
        } => {
            if path.is_empty() {
                return apply_mutation_with_inverse(
                    doc,
                    &MutationOp::RemoveElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                    },
                );
            }
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
            let style = el
                .styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos)?;
            let decl = style.declarations.iter_mut().find(|d| d.name == *property)?;
            let removed = remove_expr_path(&mut decl.value, path)?;
            Some(MutationOp::SetElementStyleSubKey {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                path: path.clone(),
                value: removed,
            })
        }
        MutationOp::SetElementArg {
            element_id,
            arg,
            path,
            value,
        } => {
            let el = find_element_mut(doc, element_id)?;
            if path.is_empty() {
                if let Some((_, existing)) = el.args.iter_mut().find(|(k, _)| k == arg) {
                    let old = std::mem::replace(existing, value.clone());
                    return Some(MutationOp::SetElementArg {
                        element_id: element_id.clone(),
                        arg: arg.clone(),
                        path: Vec::new(),
                        value: old,
                    });
                }
                el.args.push((arg.clone(), value.clone()));
                return Some(MutationOp::RemoveElementArg {
                    element_id: element_id.clone(),
                    arg: arg.clone(),
                    path: Vec::new(),
                });
            }
            if let Some((_, existing)) = el.args.iter_mut().find(|(k, _)| k == arg) {
                return match patch_expr_path_with_prev(existing, path, value)? {
                    Some(old) => Some(MutationOp::SetElementArg {
                        element_id: element_id.clone(),
                        arg: arg.clone(),
                        path: path.clone(),
                        value: old,
                    }),
                    None => Some(MutationOp::RemoveElementArg {
                        element_id: element_id.clone(),
                        arg: arg.clone(),
                        path: path.clone(),
                    }),
                };
            }
            let mut root = Expr::Map(Vec::new());
            patch_expr_path_with_prev(&mut root, path, value)?;
            el.args.push((arg.clone(), root));
            Some(MutationOp::RemoveElementArg {
                element_id: element_id.clone(),
                arg: arg.clone(),
                path: Vec::new(),
            })
        }
        MutationOp::RemoveElementArg {
            element_id,
            arg,
            path,
        } => {
            let el = find_element_mut(doc, element_id)?;
            if path.is_empty() {
                let idx = el.args.iter().position(|(k, _)| k == arg)?;
                let (_, removed) = el.args.remove(idx);
                return Some(MutationOp::SetElementArg {
                    element_id: element_id.clone(),
                    arg: arg.clone(),
                    path: Vec::new(),
                    value: removed,
                });
            }
            let (_, existing) = el.args.iter_mut().find(|(k, _)| k == arg)?;
            let removed = remove_expr_path(existing, path)?;
            Some(MutationOp::SetElementArg {
                element_id: element_id.clone(),
                arg: arg.clone(),
                path: path.clone(),
                value: removed,
            })
        }
        MutationOp::RemoveElementStyleDecl {
            element_id,
            variant_combo,
            property,
        } => {
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
            let style = el
                .styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos)?;
            let idx = style.declarations.iter().position(|d| d.name == *property)?;
            let removed = style.declarations.remove(idx);
            Some(MutationOp::SetElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                value: removed.value,
            })
        }
        MutationOp::SetFrameBounds {
            target_id,
            x,
            y,
            width,
            height,
        } => {
            let ann = make_frame_annotation(*x, *y, *width, *height);
            let doc_slot = find_frame_doc_slot_mut(doc, target_id)?;
            let prev = upsert_doc_annotation(doc_slot, ann);
            Some(match prev.and_then(|a| extract_frame_bounds(&a)) {
                Some((ox, oy, ow, oh)) => MutationOp::SetFrameBounds {
                    target_id: target_id.clone(),
                    x: ox,
                    y: oy,
                    width: ow,
                    height: oh,
                },
                None => MutationOp::RemoveFrameBounds {
                    target_id: target_id.clone(),
                },
            })
        }
        MutationOp::RemoveFrameBounds { target_id } => {
            let doc_slot = find_frame_doc_slot_mut(doc, target_id)?;
            let comment = doc_slot.as_mut()?;
            let idx = comment.annotations.iter().position(|a| a.name == "frame")?;
            let removed = comment.annotations.remove(idx);
            let (ox, oy, ow, oh) = extract_frame_bounds(&removed)?;
            Some(MutationOp::SetFrameBounds {
                target_id: target_id.clone(),
                x: ox,
                y: oy,
                width: ow,
                height: oh,
            })
        }
        MutationOp::SetTextValue { text_id, value } => {
            let slot = find_text_value_mut(doc, text_id)?;
            let old = std::mem::replace(slot, value.clone());
            Some(MutationOp::SetTextValue {
                text_id: text_id.clone(),
                value: old,
            })
        }
        MutationOp::InsertChildElement {
            parent_id,
            index,
            element,
        } => {
            let mut new_el = (**element).clone();
            if new_el.id.trim().is_empty() {
                let base_tag = new_el
                    .name
                    .as_deref()
                    .unwrap_or(new_el.tag.as_str())
                    .to_ascii_lowercase();
                new_el.id = format!("ins-{base_tag}-{}", count_doc_elements(doc) + 1);
            }
            let child_id = new_el.id.clone();
            let parent = find_element_mut(doc, parent_id)?;
            let pos = index.unwrap_or(parent.children.len()).min(parent.children.len());
            parent.children.insert(pos, ChildNode::Element(new_el));
            Some(MutationOp::RemoveChildElement {
                parent_id: parent_id.clone(),
                child_id,
            })
        }
        MutationOp::RemoveChildElement {
            parent_id,
            child_id,
        } => {
            let parent = find_element_mut(doc, parent_id)?;
            let idx = parent.children.iter().position(|c| match c {
                ChildNode::Element(ce) => element_matches_segment(ce, child_id),
                _ => false,
            })?;
            let removed = parent.children.remove(idx);
            let ChildNode::Element(removed_el) = removed else {
                return None;
            };
            Some(MutationOp::InsertChildElement {
                parent_id: parent_id.clone(),
                index: Some(idx),
                element: Box::new(removed_el),
            })
        }
    }
}

fn find_text_value_mut<'a>(doc: &'a mut Document, text_id: &str) -> Option<&'a mut Expr> {
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if let Some(found) = find_text_in_element_mut(root, text_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = find_text_in_element_mut(frame, text_id) {
            return Some(found);
        }
    }
    None
}

fn find_text_in_element_mut<'a>(el: &'a mut ElementNode, text_id: &str) -> Option<&'a mut Expr> {
    for child in &mut el.children {
        match child {
            ChildNode::Text { id, name, value, .. } => {
                if id == text_id || name.as_deref() == Some(text_id) {
                    return Some(value);
                }
            }
            ChildNode::Element(ce) => {
                if let Some(found) = find_text_in_element_mut(ce, text_id) {
                    return Some(found);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    match nested {
                        ChildNode::Text { id, name, value, .. }
                            if id == text_id || name.as_deref() == Some(text_id) =>
                        {
                            return Some(value);
                        }
                        ChildNode::Element(ce) => {
                            if let Some(found) = find_text_in_element_mut(ce, text_id) {
                                return Some(found);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    None
}

fn count_doc_elements(doc: &Document) -> usize {
    fn count_el(el: &ElementNode) -> usize {
        1 + el
            .children
            .iter()
            .map(|c| match c {
                ChildNode::Element(ce) => count_el(ce),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => children
                    .iter()
                    .map(|nc| match nc {
                        ChildNode::Element(ce) => count_el(ce),
                        _ => 0,
                    })
                    .sum(),
                ChildNode::Text { .. } => 0,
            })
            .sum::<usize>()
    }
    doc.components
        .iter()
        .filter_map(|c| c.render.as_ref())
        .map(count_el)
        .sum::<usize>()
        + doc.frames.iter().map(count_el).sum::<usize>()
}

fn combos_for(variant_combo: &[String]) -> Vec<Vec<String>> {
    if variant_combo.is_empty() {
        Vec::new()
    } else {
        vec![variant_combo.to_vec()]
    }
}

fn find_prop_mut<'a>(
    doc: &'a mut Document,
    component: &str,
    prop: &str,
) -> Option<&'a mut PropDecl> {
    let comp = doc.components.iter_mut().find(|c| c.name == component)?;
    if let Some((ns_name, prop_name)) = prop.split_once('.') {
        if let Some(ns_idx) = comp.namespaces.iter().position(|n| n.name == ns_name) {
            if let Some(p_idx) = comp.namespaces[ns_idx]
                .props
                .iter()
                .position(|p| p.name == prop_name)
            {
                return Some(&mut comp.namespaces[ns_idx].props[p_idx]);
            }
        }
    }
    if let Some(p_idx) = comp.props.iter().position(|p| p.name == prop) {
        return Some(&mut comp.props[p_idx]);
    }
    for ns in &mut comp.namespaces {
        if let Some(p) = ns.props.iter_mut().find(|p| p.name == prop) {
            return Some(p);
        }
    }
    None
}

fn make_frame_annotation(x: f64, y: f64, width: f64, height: f64) -> DocAnnotation {
    DocAnnotation {
        name: "frame".to_string(),
        args: vec![
            CallArg {
                name: Some("x".to_string()),
                value: Expr::Number(x),
            },
            CallArg {
                name: Some("y".to_string()),
                value: Expr::Number(y),
            },
            CallArg {
                name: Some("width".to_string()),
                value: Expr::Number(width),
            },
            CallArg {
                name: Some("height".to_string()),
                value: Expr::Number(height),
            },
        ],
    }
}

fn extract_frame_bounds(ann: &DocAnnotation) -> Option<(f64, f64, f64, f64)> {
    let mut x = None;
    let mut y = None;
    let mut w = None;
    let mut h = None;
    for (idx, arg) in ann.args.iter().enumerate() {
        let val = arg.value.as_f64()?;
        match arg.name.as_deref() {
            Some("x") => x = Some(val),
            Some("y") => y = Some(val),
            Some("width") => w = Some(val),
            Some("height") => h = Some(val),
            None => match idx {
                0 => x = Some(val),
                1 => y = Some(val),
                2 => w = Some(val),
                3 => h = Some(val),
                _ => {}
            },
            _ => {}
        }
    }
    Some((x?, y?, w?, h?))
}

fn find_frame_doc_slot_mut<'a>(
    doc: &'a mut Document,
    target_id: &str,
) -> Option<&'a mut Option<DocComment>> {
    if let Some(idx) = doc
        .components
        .iter()
        .position(|c| c.id == target_id || c.name == target_id)
    {
        return Some(&mut doc.components[idx].doc);
    }
    find_element_mut(doc, target_id).map(|el| &mut el.doc)
}

/// Patch a nested path in `expr`, returning `Some(Some(prev))` if an existing value was replaced,
/// `Some(None)` if a new key was inserted, or `None` if the path was invalid (e.g. out-of-bounds index).
fn patch_expr_path_with_prev(
    expr: &mut Expr,
    path: &[String],
    value: &Expr,
) -> Option<Option<Expr>> {
    let Some((head, tail)) = path.split_first() else {
        let prev = std::mem::replace(expr, value.clone());
        return Some(Some(prev));
    };
    if let Ok(idx) = head.parse::<usize>() {
        if let Expr::List(items) = expr {
            if idx < items.len() {
                return patch_expr_path_with_prev(&mut items[idx], tail, value);
            }
        }
        return None;
    }
    if !matches!(expr, Expr::Map(_)) {
        *expr = Expr::Map(Vec::new());
    }
    if let Expr::Map(entries) = expr {
        if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == head) {
            return patch_expr_path_with_prev(existing, tail, value);
        }
        let mut next = if tail.is_empty() {
            value.clone()
        } else {
            Expr::Map(Vec::new())
        };
        if !tail.is_empty() {
            patch_expr_path_with_prev(&mut next, tail, value)?;
        }
        entries.push((head.clone(), next));
        return Some(None);
    }
    None
}

fn remove_expr_path(expr: &mut Expr, path: &[String]) -> Option<Expr> {
    let (head, tail) = path.split_first()?;
    if let Ok(idx) = head.parse::<usize>() {
        if let Expr::List(items) = expr {
            if idx < items.len() {
                if tail.is_empty() {
                    return Some(items.remove(idx));
                }
                return remove_expr_path(&mut items[idx], tail);
            }
        }
        return None;
    }
    if let Expr::Map(entries) = expr {
        if tail.is_empty() {
            let pos = entries.iter().position(|(k, _)| k == head)?;
            return Some(entries.remove(pos).1);
        }
        let (_, child) = entries.iter_mut().find(|(k, _)| k == head)?;
        return remove_expr_path(child, tail);
    }
    None
}

fn upsert_doc_annotation(
    doc: &mut Option<DocComment>,
    ann: DocAnnotation,
) -> Option<DocAnnotation> {
    let comment = doc.get_or_insert_with(DocComment::default);
    if let Some(existing) = comment.annotations.iter_mut().find(|a| a.name == ann.name) {
        Some(std::mem::replace(existing, ann))
    } else {
        comment.annotations.push(ann);
        None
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
