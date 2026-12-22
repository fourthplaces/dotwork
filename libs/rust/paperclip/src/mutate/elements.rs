use crate::ast::*;

use super::components::{
    patch_expr_path_with_prev, remove_expr_path, sanitize_ident, to_pascal_case,
};
use super::ops::MutationOp;
use super::styles::element_matches_segment;
use super::tree::{
    child_node_id, duplicate_child_node_in_doc, insert_child_into_instance_slot, node_contains_id,
    place_child_node, remove_child_from_instance_slot, rename_slot_or_insert,
    resolve_container_element_id, resolve_virtual_slot_target, restore_child_node_at,
    rewrite_instance_tags, take_child_node_by_id, unique_slot_name_for_element,
    unwrap_or_remove_slot, wrap_element_in_slot,
};

pub(super) fn apply_element_mutation(doc: &mut Document, op: &MutationOp) -> Option<MutationOp> {
    match op {
        MutationOp::SetElementTag { element_id, tag } => {
            let next_tag = tag.trim();
            if next_tag.is_empty()
                || !next_tag
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            {
                return None;
            }
            let el = find_element_mut(doc, element_id)?;
            if el.tag == next_tag {
                return Some(MutationOp::SetElementTag {
                    element_id: element_id.clone(),
                    tag: el.tag.clone(),
                });
            }
            let prev_tag = std::mem::replace(&mut el.tag, next_tag.to_string());
            Some(MutationOp::SetElementTag {
                element_id: element_id.clone(),
                tag: prev_tag,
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
        MutationOp::ConvertToSlot { element_id, name } => {
            let raw_name = if name.trim().is_empty() {
                "children".to_string()
            } else {
                sanitize_ident(name)
            };
            let unique_name = unique_slot_name_for_element(doc, element_id, &raw_name);
            let slot_id = format!("slot:{unique_name}:{}", count_doc_elements(doc));
            let wrapped = wrap_element_in_slot(doc, element_id, &slot_id, &unique_name);
            if !wrapped {
                return None;
            }
            Some(MutationOp::UnwrapSlot { slot_id })
        }
        MutationOp::UnwrapSlot { slot_id } => {
            let (parent_id, idx, removed_slot) = unwrap_or_remove_slot(doc, slot_id)?;
            if let Some(first_el_id) = removed_slot.first_element_id {
                Some(MutationOp::ConvertToSlot {
                    element_id: first_el_id,
                    name: removed_slot.slot_name,
                })
            } else {
                Some(MutationOp::RestoreChildNode {
                    parent_id,
                    index: idx,
                    node: Box::new(removed_slot.original_node),
                })
            }
        }
        MutationOp::AddSlot {
            parent_id,
            name,
            index,
        } => {
            let raw_name = if name.trim().is_empty() {
                "children".to_string()
            } else {
                sanitize_ident(name)
            };
            let target_el_id = resolve_container_element_id(doc, parent_id)?;
            let unique_name = unique_slot_name_for_element(doc, &target_el_id, &raw_name);
            let slot_id = format!("slot:{unique_name}:{}", count_doc_elements(doc));
            let parent = find_element_mut(doc, &target_el_id)?;
            let pos = index.unwrap_or(parent.children.len()).min(parent.children.len());
            parent.children.insert(
                pos,
                ChildNode::Slot {
                    id: slot_id.clone(),
                    name: unique_name,
                    styles: Vec::new(),
                    children: Vec::new(),
                    span: Span::default(),
                },
            );
            Some(MutationOp::RemoveSlot {
                parent_id: target_el_id,
                slot_id,
            })
        }
        MutationOp::RemoveSlot { parent_id, slot_id } => {
            let target_el_id = resolve_container_element_id(doc, parent_id)?;
            let parent = find_element_mut(doc, &target_el_id)?;
            let idx = parent.children.iter().position(|c| match c {
                ChildNode::Slot { id, name, .. } => id == slot_id || name == slot_id,
                _ => false,
            })?;
            let removed = parent.children.remove(idx);
            Some(MutationOp::RestoreChildNode {
                parent_id: target_el_id,
                index: idx,
                node: Box::new(removed),
            })
        }
        MutationOp::InsertIntoSlot {
            instance_id,
            slot_name,
            index,
            element,
        } => {
            let mut new_el = (**element).clone();
            if new_el.id.trim().is_empty() {
                new_el.id = format!("el:{}:{}", new_el.tag, count_doc_elements(doc));
            }
            let child_id = new_el.id.clone();
            let inst = find_element_mut(doc, instance_id)?;
            insert_child_into_instance_slot(inst, slot_name, *index, ChildNode::Element(new_el));
            Some(MutationOp::RemoveFromSlot {
                instance_id: instance_id.clone(),
                slot_name: slot_name.clone(),
                child_id,
            })
        }
        MutationOp::OverrideSlot {
            instance_id,
            slot_name,
            children,
        } => {
            let insert_id = format!(
                "ins:{instance_id}:{slot_name}:{}",
                count_doc_elements(doc)
            );
            let inst = find_element_mut(doc, instance_id)?;
            if inst
                .children
                .iter()
                .any(|c| matches!(c, ChildNode::Insert { name, .. } if name == slot_name))
            {
                return None;
            }
            inst.children.push(ChildNode::Insert {
                id: insert_id.clone(),
                name: slot_name.clone(),
                children: children.clone(),
                span: Span::default(),
            });
            Some(MutationOp::DeleteNode { node_id: insert_id })
        }
        MutationOp::RemoveFromSlot {
            instance_id,
            slot_name,
            child_id,
        } => {
            let inst = find_element_mut(doc, instance_id)?;
            let (idx, removed) = remove_child_from_instance_slot(inst, slot_name, child_id)?;
            let ChildNode::Element(el) = removed else {
                return None;
            };
            Some(MutationOp::InsertIntoSlot {
                instance_id: instance_id.clone(),
                slot_name: slot_name.clone(),
                index: Some(idx),
                element: Box::new(el),
            })
        }
        MutationOp::MoveNode {
            node_id,
            target_id,
            position,
        } => {
            if node_id == target_id {
                return None;
            }
            // Reject moving a node into its own descendant (cycle guard).
            let raw_target_base = target_id.split('.').next().unwrap_or(target_id);
            if node_contains_id(doc, node_id, raw_target_base) {
                return None;
            }
            // Resolve virtual instance slot target `{instance_id}.{slot_id}` or `slot:{instance_id}:{slot_name}`.
            let slot_target = resolve_virtual_slot_target(doc, target_id);
            let (orig_parent_id, orig_index, moved_node) = take_child_node_by_id(doc, node_id)?;
            let inserted = if let Some((inst_id, slot_name)) = slot_target {
                if let Some(inst) = find_element_mut(doc, &inst_id) {
                    insert_child_into_instance_slot(inst, &slot_name, None, moved_node.clone());
                    true
                } else {
                    false
                }
            } else {
                place_child_node(doc, target_id, *position, moved_node.clone())
            };
            if !inserted {
                // Roll back cleanly if target wasn't valid.
                let _ = restore_child_node_at(doc, &orig_parent_id, orig_index, moved_node);
                return None;
            }
            Some(MutationOp::RestoreChildNode {
                parent_id: orig_parent_id,
                index: orig_index,
                node: Box::new(moved_node),
            })
        }
        MutationOp::RestoreChildNode {
            parent_id,
            index,
            node,
        } => {
            let nid = child_node_id(node).to_string();
            // If the node is already elsewhere in the tree (e.g. undoing MoveNode), remove it first.
            let _ = take_child_node_by_id(doc, &nid);
            if !restore_child_node_at(doc, parent_id, *index, (**node).clone()) {
                return None;
            }
            Some(MutationOp::DeleteNode { node_id: nid })
        }
        MutationOp::RenameNode { node_id, name } => {
            let trimmed = name.trim();
            // 1. Component rename (updates same-file instance references too!)
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.id == *node_id || c.name == *node_id)
            {
                if trimmed.is_empty() {
                    return None;
                }
                let old_name = doc.components[idx].name.clone();
                let next_name = to_pascal_case(trimmed);
                if next_name == old_name {
                    return None;
                }
                if doc.components.iter().any(|c| c.name == next_name) {
                    return None;
                }
                doc.components[idx].name = next_name.clone();
                rewrite_instance_tags(doc, &old_name, &next_name);
                return Some(MutationOp::RenameNode {
                    node_id: doc.components[idx].id.clone(),
                    name: old_name,
                });
            }
            // 2. Element alias rename (empty name clears back to `None` so undo is exact!)
            if let Some(el) = find_element_mut(doc, node_id) {
                let old = el.name.clone().unwrap_or_default();
                let next = if trimmed.is_empty() {
                    None
                } else {
                    Some(sanitize_ident(trimmed))
                };
                if el.name == next {
                    return None;
                }
                el.name = next;
                return Some(MutationOp::RenameNode {
                    node_id: el.id.clone(),
                    name: old,
                });
            }
            if trimmed.is_empty() {
                return None;
            }
            // 3. Slot / Insert rename
            if let Some((actual_id, old_name)) = rename_slot_or_insert(doc, node_id, &sanitize_ident(trimmed)) {
                return Some(MutationOp::RenameNode {
                    node_id: actual_id,
                    name: old_name,
                });
            }
            None
        }
        MutationOp::DeleteNode { node_id } => {
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.id == *node_id || c.name == *node_id)
            {
                let removed = doc.components.remove(idx);
                return Some(MutationOp::RestoreComponent {
                    component: Box::new(removed),
                    index: idx,
                });
            }
            if let Some((parent_id, index, removed)) = take_child_node_by_id(doc, node_id) {
                return Some(MutationOp::RestoreChildNode {
                    parent_id,
                    index,
                    node: Box::new(removed),
                });
            }
            None
        }
        MutationOp::DuplicateNode { node_id } => {
            // 1. Top-level Component duplicate
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.id == *node_id || c.name == *node_id)
            {
                let mut cloned = doc.components[idx].clone();
                let mut copy_name = format!("{}Copy", cloned.name);
                let mut n = 2usize;
                while doc.components.iter().any(|c| c.name == copy_name) {
                    copy_name = format!("{}Copy{n}", cloned.name);
                    n += 1;
                }
                let mut used_ids = crate::ast::collect_document_ids(doc);
                let mut new_comp_id = format!("dup:{}:comp", copy_name);
                let mut id_n = 2usize;
                while !used_ids.insert(new_comp_id.clone()) {
                    new_comp_id = format!("dup:{}:comp_{id_n}", copy_name);
                    id_n += 1;
                }
                cloned.id = new_comp_id.clone();
                cloned.name = copy_name;
                cloned.span = Span::default();
                // Strip any `@id(...)` doc annotation from the duplicate so two components
                // never claim the same explicit id.
                if let Some(ref mut doc_comment) = cloned.doc {
                    doc_comment.annotations.retain(|a| a.name != "id");
                }
                if let Some(ref mut render) = cloned.render {
                    crate::ast::reid_element_subtree(render, "dup", &mut used_ids);
                }
                doc.components.insert(idx + 1, cloned);
                return Some(MutationOp::DeleteNode {
                    node_id: new_comp_id,
                });
            }
            // 2. Child node duplicate inside its parent right after itself
            let new_id = duplicate_child_node_in_doc(doc, node_id)?;
            Some(MutationOp::DeleteNode { node_id: new_id })
        }
        _ => unreachable!("non-element op routed to apply_element_mutation"),
    }
}

pub(super) fn find_text_value_mut<'a>(doc: &'a mut Document, text_id: &str) -> Option<&'a mut Expr> {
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

pub(super) fn find_text_in_element_mut<'a>(el: &'a mut ElementNode, text_id: &str) -> Option<&'a mut Expr> {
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

pub(super) fn count_doc_elements(doc: &Document) -> usize {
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

pub(super) fn make_frame_annotation(x: f64, y: f64, width: f64, height: f64) -> DocAnnotation {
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

pub(super) fn extract_frame_bounds(ann: &DocAnnotation) -> Option<(f64, f64, f64, f64)> {
    ann.frame_bounds()
}

pub(super) fn find_frame_doc_slot_mut<'a>(
    doc: &'a mut Document,
    target_id: &str,
) -> Option<&'a mut Option<DocComment>> {
    if let Some(idx) = doc.components.iter().position(|c| {
        c.id == target_id
            || c.name == target_id
            || c.render.as_ref().is_some_and(|r| r.id == target_id)
    }) {
        return Some(&mut doc.components[idx].doc);
    }
    find_element_mut(doc, target_id).map(|el| &mut el.doc)
}

pub(super) fn upsert_doc_annotation(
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

pub(super) fn find_element_mut<'a>(doc: &'a mut Document, id: &str) -> Option<&'a mut ElementNode> {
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

pub(super) fn find_scoped_in_element_mut<'a>(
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

pub(super) fn find_in_element_mut<'a>(el: &'a mut ElementNode, id: &str) -> Option<&'a mut ElementNode> {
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

pub(super) fn find_element_ref<'a>(doc: &'a Document, id: &str) -> Option<&'a ElementNode> {
    fn walk<'a>(el: &'a ElementNode, id: &str) -> Option<&'a ElementNode> {
        if element_matches_segment(el, id) {
            return Some(el);
        }
        for child in &el.children {
            match child {
                ChildNode::Element(c) => {
                    if let Some(found) = walk(c, id) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(c) = nested {
                            if let Some(found) = walk(c, id) {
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
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(found) = walk(root, id) {
                return Some(found);
            }
        }
    }
    for frame in &doc.frames {
        if let Some(found) = walk(frame, id) {
            return Some(found);
        }
    }
    None
}

