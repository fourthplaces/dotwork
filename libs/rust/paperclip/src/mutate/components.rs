use crate::ast::*;

use super::elements::{count_doc_elements, find_element_ref};
use super::ops::MutationOp;
use super::tree::{replace_element_by_id, substitute_instance_slots};

pub(super) fn apply_component_mutation(doc: &mut Document, op: &MutationOp) -> Option<MutationOp> {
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
        MutationOp::SetPropDefaultSubKey {
            component,
            prop,
            path,
            value,
        } => {
            if path.is_empty() {
                return None;
            }
            let p = find_prop_mut(doc, component, prop)?;
            let prev_default = p.default.clone();
            let mut next = prev_default
                .clone()
                .unwrap_or_else(|| Expr::Map(Vec::new()));
            if !set_expr_map_path(&mut next, path, value.clone()) {
                return None;
            }
            p.default = Some(next);
            Some(match prev_default {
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
        MutationOp::CreateComponent {
            name,
            is_public,
            root_tag,
        } => {
            let unique = unique_component_name(doc, &to_pascal_case(name));
            let comp_id = format!("comp:{unique}");
            let root_id = format!("el:{unique}:root");
            let tag = if root_tag.trim().is_empty() {
                "Entity".to_string()
            } else {
                root_tag.trim().to_string()
            };
            doc.components.push(ComponentDecl {
                id: comp_id,
                is_public: *is_public,
                name: unique.clone(),
                implements: None,
                doc: None,
                scripts: Vec::new(),
                props: Vec::new(),
                signals: Vec::new(),
                namespaces: Vec::new(),
                variants: Vec::new(),
                transitions: Vec::new(),
                blends: Vec::new(),
                render: Some(ElementNode {
                    id: root_id,
                    namespace: None,
                    tag,
                    name: None,
                    extends: None,
                    args: Vec::new(),
                    styles: Vec::new(),
                    signals: Vec::new(),
                    overrides: Vec::new(),
                    children: Vec::new(),
                    doc: None,
                    span: Span::default(),
                }),
                span: Span::default(),
            });
            Some(MutationOp::RemoveComponent { name: unique })
        }
        MutationOp::RemoveComponent { name } => {
            let idx = doc
                .components
                .iter()
                .position(|c| c.name == *name || c.id == *name)?;
            let removed = doc.components.remove(idx);
            Some(MutationOp::RestoreComponent {
                component: Box::new(removed),
                index: idx,
            })
        }
        MutationOp::RestoreComponent { component, index } => {
            let name = component.name.clone();
            if let Some(existing_idx) = doc.components.iter().position(|c| c.name == name) {
                let replaced = doc.components.remove(existing_idx);
                let pos = (*index).min(doc.components.len());
                doc.components.insert(pos, (**component).clone());
                Some(MutationOp::RestoreComponent {
                    component: Box::new(replaced),
                    index: existing_idx,
                })
            } else {
                let pos = (*index).min(doc.components.len());
                doc.components.insert(pos, (**component).clone());
                Some(MutationOp::RemoveComponent { name })
            }
        }
        MutationOp::UpsertComponentSource { name, source } => {
            let parsed = crate::parser::parse_document(source, "__upsert__.pc").ok()?;
            let new_comp = parsed
                .components
                .iter()
                .find(|c| c.name == *name)
                .or_else(|| parsed.components.first())?
                .clone();
            let target_name = new_comp.name.clone();
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.name == *name || c.name == target_name)
            {
                let previous = std::mem::replace(&mut doc.components[idx], new_comp);
                Some(MutationOp::RestoreComponent {
                    component: Box::new(previous),
                    index: idx,
                })
            } else {
                doc.components.push(new_comp);
                Some(MutationOp::RemoveComponent { name: target_name })
            }
        }
        MutationOp::ConvertToComponent { element_id, name } => {
            let desired = if name.trim().is_empty() {
                find_element_ref(doc, element_id)
                    .and_then(|e| e.name.clone().or_else(|| Some(e.tag.clone())))
                    .unwrap_or_else(|| "Component".to_string())
            } else {
                name.clone()
            };
            let comp_name = unique_component_name(doc, &to_pascal_case(&desired));
            let instance_id = format!("inst:{comp_name}:{}", count_doc_elements(doc));
            let mut instance = ElementNode {
                id: instance_id.clone(),
                namespace: None,
                tag: comp_name.clone(),
                name: None,
                extends: None,
                args: Vec::new(),
                styles: Vec::new(),
                signals: Vec::new(),
                overrides: Vec::new(),
                children: Vec::new(),
                doc: None,
                span: Span::default(),
            };
            // Preserve the element's alias on the replacement instance if it had one.
            let original = replace_element_by_id(doc, element_id, |el| {
                instance.name = el.name.clone();
                instance.clone()
            })?;
            let mut lifted = original.clone();
            lifted.name = None;
            let comp = ComponentDecl {
                id: format!("comp:{comp_name}"),
                is_public: true,
                name: comp_name.clone(),
                implements: None,
                doc: lifted.doc.take(),
                scripts: Vec::new(),
                props: Vec::new(),
                signals: Vec::new(),
                namespaces: Vec::new(),
                variants: Vec::new(),
                transitions: Vec::new(),
                blends: Vec::new(),
                render: Some(lifted),
                span: Span::default(),
            };
            doc.components.insert(0, comp);
            Some(MutationOp::RevertConvertedComponent {
                instance_id,
                component_name: comp_name,
                original: Box::new(original),
            })
        }
        MutationOp::RevertConvertedComponent {
            instance_id,
            component_name,
            original,
        } => {
            let target_id = original.id.clone();
            let comp_name = component_name.clone();
            replace_element_by_id(doc, instance_id, |_| (**original).clone())?;
            if let Some(idx) = doc.components.iter().position(|c| c.name == comp_name) {
                doc.components.remove(idx);
            }
            Some(MutationOp::ConvertToComponent {
                element_id: target_id,
                name: comp_name,
            })
        }
        MutationOp::DetachInstance { instance_id } => {
            let inst_snapshot = find_element_ref(doc, instance_id)?.clone();
            if inst_snapshot.namespace.is_some() {
                return None;
            }
            let comp = doc
                .components
                .iter()
                .find(|c| c.name == inst_snapshot.tag)?
                .clone();
            let mut expanded = comp.render?.clone();
            let mut used_ids = crate::ast::collect_document_ids(doc);
            let detached_id = format!("detached:{}:{}", inst_snapshot.id, count_doc_elements(doc));
            used_ids.insert(detached_id.clone());
            crate::ast::reid_element_subtree(&mut expanded, "det", &mut used_ids);
            expanded.id = detached_id.clone();
            if inst_snapshot.name.is_some() {
                expanded.name = inst_snapshot.name.clone();
            }
            for (k, v) in &inst_snapshot.args {
                if let Some((_, existing)) = expanded.args.iter_mut().find(|(ek, _)| ek == k) {
                    *existing = v.clone();
                } else {
                    expanded.args.push((k.clone(), v.clone()));
                }
            }
            substitute_instance_slots(&mut expanded, &inst_snapshot.children);
            let old_inst = replace_element_by_id(doc, instance_id, |_| expanded.clone())?;
            Some(MutationOp::RestoreDetachedInstance {
                element_id: detached_id,
                instance: Box::new(old_inst),
            })
        }
        MutationOp::RestoreDetachedInstance {
            element_id,
            instance,
        } => {
            let inst_id = instance.id.clone();
            replace_element_by_id(doc, element_id, |_| (**instance).clone())?;
            Some(MutationOp::DetachInstance {
                instance_id: inst_id,
            })
        }
        MutationOp::EnsureImport { path, namespace } => {
            let clean_ns = sanitize_ident(namespace);
            if path.trim().is_empty() || clean_ns.is_empty() {
                return None;
            }
            if doc
                .imports
                .iter()
                .any(|imp| imp.path == *path || imp.namespace == clean_ns)
            {
                // Already imported: idempotent no-op whose inverse leaves the existing import intact!
                return Some(MutationOp::EnsureImport {
                    path: path.clone(),
                    namespace: clean_ns,
                });
            }
            doc.imports.push(ImportDecl {
                id: format!("imp:{clean_ns}"),
                path: path.clone(),
                namespace: clean_ns.clone(),
                span: Span::default(),
            });
            Some(MutationOp::RemoveImport {
                path: path.clone(),
                namespace: clean_ns,
            })
        }
        MutationOp::RemoveImport { path, namespace } => {
            let idx = doc
                .imports
                .iter()
                .position(|imp| imp.namespace == *namespace || imp.path == *path)?;
            let removed = doc.imports.remove(idx);
            Some(MutationOp::EnsureImport {
                path: removed.path,
                namespace: removed.namespace,
            })
        }
        MutationOp::AddProp {
            component,
            name,
            prop_type,
            default,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            if comp.props.iter().any(|p| p.name == clean) {
                return None;
            }
            comp.props.push(PropDecl {
                id: format!("prop:{}:{clean}", comp.name),
                name: clean.clone(),
                optional: false,
                type_expr: prop_type.as_deref().map(TypeExpr::from_legacy_type_name),
                prop_type: prop_type.clone(),
                default: default.clone(),
                constraints: Vec::new(),
                doc: None,
                span: Span::default(),
            });
            Some(MutationOp::RemoveProp {
                component: comp.name.clone(),
                name: clean,
            })
        }
        MutationOp::RemoveProp { component, name } => {
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            let idx = comp.props.iter().position(|p| p.name == *name)?;
            let removed = comp.props.remove(idx);
            Some(MutationOp::AddProp {
                component: comp.name.clone(),
                name: removed.name,
                prop_type: removed.prop_type,
                default: removed.default,
            })
        }
        MutationOp::AddVariant {
            component,
            name,
            states,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            let exists = comp.variants.iter().any(|v| match &v.kind {
                VariantKind::Boolean { name: n, .. } => *n == clean,
                VariantKind::Exclusive { group, .. } => *group == clean,
            });
            if exists {
                return None;
            }
            let kind = if states.is_empty() {
                VariantKind::Boolean {
                    name: clean.clone(),
                    triggers: Vec::new(),
                }
            } else {
                let clean_states: Vec<String> = states
                    .iter()
                    .map(|s| sanitize_ident(s))
                    .filter(|s| !s.is_empty())
                    .collect();
                if clean_states.is_empty() {
                    return None;
                }
                let initial = clean_states[0].clone();
                VariantKind::Exclusive {
                    group: clean.clone(),
                    states: clean_states,
                    initial,
                    triggers: Vec::new(),
                }
            };
            comp.variants.push(VariantDecl {
                id: format!("var:{}:{clean}", comp.name),
                kind,
                span: Span::default(),
            });
            Some(MutationOp::RemoveVariant {
                component: comp.name.clone(),
                name: clean,
            })
        }
        MutationOp::RemoveVariant { component, name } => {
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            let idx = comp.variants.iter().position(|v| match &v.kind {
                VariantKind::Boolean { name: n, .. } => *n == *name,
                VariantKind::Exclusive { group, .. } => *group == *name,
            })?;
            let removed = comp.variants.remove(idx);
            let states = match removed.kind {
                VariantKind::Boolean { .. } => Vec::new(),
                VariantKind::Exclusive { states, .. } => states,
            };
            Some(MutationOp::AddVariant {
                component: comp.name.clone(),
                name: name.clone(),
                states,
            })
        }
        MutationOp::AddToken {
            name,
            is_public,
            value,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            if doc.tokens.iter().any(|t| t.name == clean) {
                return None;
            }
            doc.tokens.push(TokenDecl {
                id: format!("tok:{clean}"),
                is_public: *is_public,
                name: clean.clone(),
                type_expr: None,
                value: value.clone(),
                doc: None,
                span: Span::default(),
            });
            Some(MutationOp::RemoveToken { name: clean })
        }
        MutationOp::RemoveToken { name } => {
            let idx = doc.tokens.iter().position(|t| t.name == *name)?;
            let removed = doc.tokens.remove(idx);
            Some(MutationOp::AddToken {
                name: removed.name,
                is_public: removed.is_public,
                value: removed.value,
            })
        }
        MutationOp::SetBlendProp {
            component,
            blend_index,
            property,
            value,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            let blend = comp.blends.get_mut(*blend_index)?;
            let existing_idx = blend.props.iter().position(|p| p.name == *property);
            match (existing_idx, value) {
                (Some(i), Some(next_val)) => {
                    let prev = std::mem::replace(&mut blend.props[i].value, next_val.clone());
                    Some(MutationOp::SetBlendProp {
                        component: component.clone(),
                        blend_index: *blend_index,
                        property: property.clone(),
                        value: Some(prev),
                    })
                }
                (Some(i), None) => {
                    let removed = blend.props.remove(i);
                    Some(MutationOp::SetBlendProp {
                        component: component.clone(),
                        blend_index: *blend_index,
                        property: property.clone(),
                        value: Some(removed.value),
                    })
                }
                (None, Some(next_val)) => {
                    blend.props.push(Decl {
                        id: format!("{}:prop:{property}", blend.id),
                        name: property.clone(),
                        value: next_val.clone(),
                        span: Span::default(),
                    });
                    Some(MutationOp::SetBlendProp {
                        component: component.clone(),
                        blend_index: *blend_index,
                        property: property.clone(),
                        value: None,
                    })
                }
                (None, None) => None,
            }
        }
        MutationOp::UpsertBlendStop {
            component,
            blend_index,
            stop_index,
            insert_at,
            at,
            state,
            easing,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            if state != "*" && state != "base" {
                let already_declared = comp.variants.iter().any(|v| match &v.kind {
                    VariantKind::Boolean { name, .. } => name == state,
                    VariantKind::Exclusive { states, .. } => states.iter().any(|s| s == state),
                });
                if !already_declared {
                    comp.variants.push(VariantDecl {
                        id: format!("{}:v:{state}", comp.id),
                        kind: VariantKind::Boolean {
                            name: state.clone(),
                            triggers: Vec::new(),
                        },
                        span: Span::default(),
                    });
                }
            }
            let blend = comp.blends.get_mut(*blend_index)?;
            if let Some(idx) = *stop_index {
                let slot = blend.stops.get_mut(idx)?;
                let prev = slot.clone();
                slot.at = at.clone();
                slot.state = state.clone();
                slot.easing = easing.clone();
                Some(MutationOp::UpsertBlendStop {
                    component: component.clone(),
                    blend_index: *blend_index,
                    stop_index: Some(idx),
                    insert_at: None,
                    at: prev.at,
                    state: prev.state,
                    easing: prev.easing,
                })
            } else {
                let inserted_idx = insert_at
                    .map(|pos| pos.min(blend.stops.len()))
                    .unwrap_or(blend.stops.len());
                blend.stops.insert(
                    inserted_idx,
                    BlendStopDecl {
                        at: at.clone(),
                        state: state.clone(),
                        easing: easing.clone(),
                    },
                );
                Some(MutationOp::RemoveBlendStop {
                    component: component.clone(),
                    blend_index: *blend_index,
                    stop_index: inserted_idx,
                })
            }
        }
        MutationOp::RetimeBlendStop {
            component,
            blend_index,
            stop_index,
            at,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            let blend = comp.blends.get_mut(*blend_index)?;
            let slot = blend.stops.get_mut(*stop_index)?;
            let prev_at = std::mem::replace(&mut slot.at, at.clone());
            Some(MutationOp::RetimeBlendStop {
                component: component.clone(),
                blend_index: *blend_index,
                stop_index: *stop_index,
                at: prev_at,
            })
        }
        MutationOp::RemoveBlendStop {
            component,
            blend_index,
            stop_index,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            let blend = comp.blends.get_mut(*blend_index)?;
            if *stop_index >= blend.stops.len() {
                return None;
            }
            let removed = blend.stops.remove(*stop_index);
            Some(MutationOp::UpsertBlendStop {
                component: component.clone(),
                blend_index: *blend_index,
                stop_index: None,
                insert_at: Some(*stop_index),
                at: removed.at,
                state: removed.state,
                easing: removed.easing,
            })
        }
        _ => unreachable!("non-component op routed to apply_component_mutation"),
    }
}

pub(super) fn set_expr_map_path(target: &mut Expr, path: &[String], value: Expr) -> bool {
    let Some((head, tail)) = path.split_first() else {
        return false;
    };
    let Expr::Map(entries) = target else {
        return false;
    };
    if tail.is_empty() {
        if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == head) {
            *existing = value;
        } else {
            entries.push((head.clone(), value));
        }
        return true;
    }
    if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == head) {
        if !matches!(existing, Expr::Map(_)) {
            *existing = Expr::Map(Vec::new());
        }
        set_expr_map_path(existing, tail, value)
    } else {
        let mut child = Expr::Map(Vec::new());
        if set_expr_map_path(&mut child, tail, value) {
            entries.push((head.clone(), child));
            true
        } else {
            false
        }
    }
}

pub(super) fn find_prop_mut<'a>(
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

/// Patch a nested path in `expr`, returning `Some(Some(prev))` if an existing value was replaced,
/// `Some(None)` if a new key was inserted, or `None` if the path was invalid (e.g. out-of-bounds index).
pub(super) fn patch_expr_path_with_prev(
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

pub(super) fn remove_expr_path(expr: &mut Expr, path: &[String]) -> Option<Expr> {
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

pub(super) fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("Component{out}")
    } else {
        out
    }
}

pub(super) fn sanitize_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else if ch == '-' || ch.is_whitespace() {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("item_{out}")
    } else {
        out
    }
}

pub(super) fn unique_component_name(doc: &Document, base: &str) -> String {
    let mut candidate = base.to_string();
    let mut i = 1usize;
    while doc.components.iter().any(|c| c.name == candidate) {
        i += 1;
        candidate = format!("{base}{i}");
    }
    candidate
}

