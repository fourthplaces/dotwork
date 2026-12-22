use crate::ast::*;

use super::elements::find_element_ref;
use super::ops::MovePosition;
use super::styles::element_matches_segment;

pub(super) fn replace_element_by_id<F>(
    doc: &mut Document,
    target_id: &str,
    mut make_replacement: F,
) -> Option<ElementNode>
where
    F: FnMut(&ElementNode) -> ElementNode,
{
    fn walk_children<F>(
        children: &mut [ChildNode],
        target_id: &str,
        make_replacement: &mut F,
    ) -> Option<ElementNode>
    where
        F: FnMut(&ElementNode) -> ElementNode,
    {
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    if element_matches_segment(el, target_id) {
                        let repl = make_replacement(el);
                        return Some(std::mem::replace(el, repl));
                    }
                    if let Some(found) = walk_children(&mut el.children, target_id, make_replacement)
                    {
                        return Some(found);
                    }
                }
                ChildNode::Slot {
                    children: nested, ..
                }
                | ChildNode::Insert {
                    children: nested, ..
                } => {
                    if let Some(found) = walk_children(nested, target_id, make_replacement) {
                        return Some(found);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if element_matches_segment(root, target_id) {
                let repl = make_replacement(root);
                return Some(std::mem::replace(root, repl));
            }
            if let Some(found) = walk_children(&mut root.children, target_id, &mut make_replacement)
            {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if element_matches_segment(frame, target_id) {
            let repl = make_replacement(frame);
            return Some(std::mem::replace(frame, repl));
        }
        if let Some(found) = walk_children(&mut frame.children, target_id, &mut make_replacement) {
            return Some(found);
        }
    }
    None
}

pub(super) fn substitute_instance_slots(el: &mut ElementNode, instance_children: &[ChildNode]) {
    let mut inserts: std::collections::HashMap<String, Vec<ChildNode>> =
        std::collections::HashMap::new();
    let mut direct_children: Vec<ChildNode> = Vec::new();
    for ch in instance_children {
        match ch {
            ChildNode::Insert { name, children, .. } => {
                inserts.entry(name.clone()).or_default().extend(children.clone());
            }
            other => direct_children.push(other.clone()),
        }
    }
    if !direct_children.is_empty() {
        inserts
            .entry("children".to_string())
            .or_default()
            .extend(direct_children);
    }

    fn walk(el: &mut ElementNode, inserts: &std::collections::HashMap<String, Vec<ChildNode>>) {
        let mut next_children = Vec::with_capacity(el.children.len());
        for child in std::mem::take(&mut el.children) {
            match child {
                ChildNode::Slot { name, children, .. } => {
                    if let Some(provided) = inserts.get(&name) {
                        next_children.extend(provided.clone());
                    } else {
                        next_children.extend(children);
                    }
                }
                ChildNode::Element(mut ce) => {
                    walk(&mut ce, inserts);
                    next_children.push(ChildNode::Element(ce));
                }
                other => next_children.push(other),
            }
        }
        el.children = next_children;
    }

    walk(el, &inserts);
}

pub(super) fn collect_slot_names_in_element(el: &ElementNode, out: &mut Vec<String>) {
    for child in &el.children {
        match child {
            ChildNode::Slot { name, children, .. } => {
                out.push(name.clone());
                for nested in children {
                    if let ChildNode::Element(ce) = nested {
                        collect_slot_names_in_element(ce, out);
                    }
                }
            }
            ChildNode::Element(ce) => collect_slot_names_in_element(ce, out),
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(ce) = nested {
                        collect_slot_names_in_element(ce, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

pub(super) fn element_in_tree(el: &ElementNode, id: &str) -> bool {
    if element_matches_segment(el, id) {
        return true;
    }
    el.children.iter().any(|c| child_contains_id(c, id))
}

pub(super) fn unique_slot_name_for_element(doc: &Document, element_id: &str, base: &str) -> String {
    let mut existing = Vec::new();
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if element_in_tree(root, element_id) {
                collect_slot_names_in_element(root, &mut existing);
                break;
            }
        }
    }
    let mut candidate = base.to_string();
    let mut i = 1usize;
    while existing.iter().any(|s| s == &candidate) {
        i += 1;
        candidate = format!("{base}{i}");
    }
    candidate
}

pub(super) fn wrap_element_in_slot(
    doc: &mut Document,
    element_id: &str,
    slot_id: &str,
    slot_name: &str,
) -> bool {
    fn walk(children: &mut [ChildNode], element_id: &str, slot_id: &str, slot_name: &str) -> bool {
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    if element_matches_segment(el, element_id) {
                        let inner = el.clone();
                        *child = ChildNode::Slot {
                            id: slot_id.to_string(),
                            name: slot_name.to_string(),
                            styles: Vec::new(),
                            children: vec![ChildNode::Element(inner)],
                            span: Span::default(),
                        };
                        return true;
                    }
                    if walk(&mut el.children, element_id, slot_id, slot_name) {
                        return true;
                    }
                }
                ChildNode::Slot {
                    children: nested, ..
                }
                | ChildNode::Insert {
                    children: nested, ..
                } => {
                    if walk(nested, element_id, slot_id, slot_name) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if walk(&mut root.children, element_id, slot_id, slot_name) {
                return true;
            }
        }
    }
    for frame in &mut doc.frames {
        if walk(&mut frame.children, element_id, slot_id, slot_name) {
            return true;
        }
    }
    false
}

pub(super) struct UnwrappedSlotInfo {
    pub(super) slot_name: String,
    pub(super) first_element_id: Option<String>,
    pub(super) original_node: ChildNode,
}

pub(super) fn unwrap_or_remove_slot(
    doc: &mut Document,
    slot_id: &str,
) -> Option<(String, usize, UnwrappedSlotInfo)> {
    fn walk(
        parent_id: &str,
        children: &mut Vec<ChildNode>,
        slot_id: &str,
    ) -> Option<(String, usize, UnwrappedSlotInfo)> {
        if let Some(idx) = children.iter().position(|c| match c {
            ChildNode::Slot { id, name, .. } => id == slot_id || name == slot_id,
            _ => false,
        }) {
            let original_node = children.remove(idx);
            let ChildNode::Slot {
                name,
                children: slot_children,
                ..
            } = original_node.clone()
            else {
                return None;
            };
            let first_element_id = slot_children.first().and_then(|c| match c {
                ChildNode::Element(e) => Some(e.id.clone()),
                _ => None,
            });
            for (offset, ch) in slot_children.into_iter().enumerate() {
                children.insert(idx + offset, ch);
            }
            return Some((
                parent_id.to_string(),
                idx,
                UnwrappedSlotInfo {
                    slot_name: name,
                    first_element_id,
                    original_node,
                },
            ));
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    let pid = el.id.clone();
                    if let Some(res) = walk(&pid, &mut el.children, slot_id) {
                        return Some(res);
                    }
                }
                ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
                    let pid = id.clone();
                    if let Some(res) = walk(&pid, children, slot_id) {
                        return Some(res);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            let pid = root.id.clone();
            if let Some(res) = walk(&pid, &mut root.children, slot_id) {
                return Some(res);
            }
        }
    }
    for frame in &mut doc.frames {
        let pid = frame.id.clone();
        if let Some(res) = walk(&pid, &mut frame.children, slot_id) {
            return Some(res);
        }
    }
    None
}

pub(super) fn resolve_container_element_id(doc: &Document, id: &str) -> Option<String> {
    if let Some(comp) = doc.components.iter().find(|c| c.id == id || c.name == id) {
        return comp.render.as_ref().map(|r| r.id.clone());
    }
    find_element_ref(doc, id).map(|e| e.id.clone())
}

pub(super) fn insert_child_into_instance_slot(
    inst: &mut ElementNode,
    slot_name: &str,
    index: Option<usize>,
    child: ChildNode,
) {
    if let Some(ChildNode::Insert { children, .. }) = inst
        .children
        .iter_mut()
        .find(|c| matches!(c, ChildNode::Insert { name, .. } if name == slot_name))
    {
        let pos = index.unwrap_or(children.len()).min(children.len());
        children.insert(pos, child);
        return;
    }
    if slot_name == "children" {
        let pos = index.unwrap_or(inst.children.len()).min(inst.children.len());
        inst.children.insert(pos, child);
        return;
    }
    inst.children.push(ChildNode::Insert {
        id: format!("insert:{}:{slot_name}", inst.id),
        name: slot_name.to_string(),
        children: vec![child],
        span: Span::default(),
    });
}

pub(super) fn remove_child_from_instance_slot(
    inst: &mut ElementNode,
    slot_name: &str,
    child_id: &str,
) -> Option<(usize, ChildNode)> {
    if let Some(insert_idx) = inst
        .children
        .iter()
        .position(|c| matches!(c, ChildNode::Insert { name, .. } if name == slot_name))
    {
        if let ChildNode::Insert { children, .. } = &mut inst.children[insert_idx] {
            let idx = children
                .iter()
                .position(|c| child_node_matches(c, child_id))?;
            let removed = children.remove(idx);
            if children.is_empty() {
                inst.children.remove(insert_idx);
            }
            return Some((idx, removed));
        }
    }
    if slot_name == "children" {
        let idx = inst
            .children
            .iter()
            .position(|c| child_node_matches(c, child_id))?;
        let removed = inst.children.remove(idx);
        return Some((idx, removed));
    }
    None
}

pub(super) fn child_node_id(node: &ChildNode) -> &str {
    match node {
        ChildNode::Element(el) => &el.id,
        ChildNode::Text { id, .. }
        | ChildNode::Slot { id, .. }
        | ChildNode::Insert { id, .. } => id,
    }
}

pub(super) fn child_node_matches(node: &ChildNode, id: &str) -> bool {
    match node {
        ChildNode::Element(el) => element_matches_segment(el, id),
        ChildNode::Text {
            id: tid, name, ..
        } => tid == id || name.as_deref() == Some(id),
        ChildNode::Slot {
            id: sid, name, ..
        }
        | ChildNode::Insert {
            id: sid, name, ..
        } => sid == id || name == id,
    }
}

pub(super) fn child_contains_id(node: &ChildNode, target_id: &str) -> bool {
    if child_node_matches(node, target_id) {
        return true;
    }
    match node {
        ChildNode::Element(el) => el.children.iter().any(|c| child_contains_id(c, target_id)),
        ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
            children.iter().any(|c| child_contains_id(c, target_id))
        }
        ChildNode::Text { .. } => false,
    }
}

pub(super) fn node_contains_id(doc: &Document, ancestor_id: &str, descendant_id: &str) -> bool {
    fn walk(children: &[ChildNode], ancestor_id: &str, descendant_id: &str) -> bool {
        for ch in children {
            if child_node_matches(ch, ancestor_id) {
                return child_contains_id(ch, descendant_id);
            }
            match ch {
                ChildNode::Element(el) => {
                    if walk(&el.children, ancestor_id, descendant_id) {
                        return true;
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    if walk(children, ancestor_id, descendant_id) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if element_matches_segment(root, ancestor_id) {
                return element_in_tree(root, descendant_id);
            }
            if walk(&root.children, ancestor_id, descendant_id) {
                return true;
            }
        }
    }
    for frame in &doc.frames {
        if element_matches_segment(frame, ancestor_id) {
            return element_in_tree(frame, descendant_id);
        }
        if walk(&frame.children, ancestor_id, descendant_id) {
            return true;
        }
    }
    false
}

/// Resolve virtual instance slot targets (`"{instance_id}.{slot_id}"` or `"slot:{instance_id}:{slot_name}"`).
pub(super) fn resolve_virtual_slot_target(doc: &Document, target_id: &str) -> Option<(String, String)> {
    if let Some(rest) = target_id.strip_prefix("slot:") {
        let (inst_id, slot_name) = rest.split_once(':')?;
        return Some((inst_id.to_string(), slot_name.to_string()));
    }
    let (inst_id, slot_part) = target_id.split_once('.')?;
    if let Some(slot_name) = slot_part.strip_prefix("insert:") {
        return Some((inst_id.to_string(), slot_name.to_string()));
    }
    // Look up the slot_id across document components to resolve its slot name.
    fn find_slot_name_by_id(el: &ElementNode, slot_id: &str) -> Option<String> {
        for ch in &el.children {
            match ch {
                ChildNode::Slot {
                    id, name, children, ..
                } => {
                    if id == slot_id {
                        return Some(name.clone());
                    }
                    for nested in children {
                        if let ChildNode::Element(ce) = nested {
                            if let Some(found) = find_slot_name_by_id(ce, slot_id) {
                                return Some(found);
                            }
                        }
                    }
                }
                ChildNode::Element(ce) => {
                    if let Some(found) = find_slot_name_by_id(ce, slot_id) {
                        return Some(found);
                    }
                }
                ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(ce) = nested {
                            if let Some(found) = find_slot_name_by_id(ce, slot_id) {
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
            if let Some(slot_name) = find_slot_name_by_id(root, slot_part) {
                return Some((inst_id.to_string(), slot_name));
            }
        }
    }
    None
}

pub(super) fn take_child_node_by_id(doc: &mut Document, node_id: &str) -> Option<(String, usize, ChildNode)> {
    fn walk(
        parent_id: &str,
        children: &mut Vec<ChildNode>,
        node_id: &str,
    ) -> Option<(String, usize, ChildNode)> {
        if let Some(idx) = children.iter().position(|c| child_node_matches(c, node_id)) {
            let removed = children.remove(idx);
            return Some((parent_id.to_string(), idx, removed));
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    let pid = el.id.clone();
                    if let Some(found) = walk(&pid, &mut el.children, node_id) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
                    let pid = id.clone();
                    if let Some(found) = walk(&pid, children, node_id) {
                        return Some(found);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            let pid = root.id.clone();
            if let Some(found) = walk(&pid, &mut root.children, node_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        let pid = frame.id.clone();
        if let Some(found) = walk(&pid, &mut frame.children, node_id) {
            return Some(found);
        }
    }
    None
}

pub(super) fn restore_child_node_at(
    doc: &mut Document,
    parent_id: &str,
    index: usize,
    node: ChildNode,
) -> bool {
    fn walk(
        current_id: &str,
        children: &mut Vec<ChildNode>,
        parent_id: &str,
        index: usize,
        node: &mut Option<ChildNode>,
    ) -> bool {
        if current_id == parent_id {
            if let Some(item) = node.take() {
                let pos = index.min(children.len());
                children.insert(pos, item);
                return true;
            }
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    let pid = el.id.clone();
                    if walk(&pid, &mut el.children, parent_id, index, node) {
                        return true;
                    }
                }
                ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
                    let pid = id.clone();
                    if walk(&pid, children, parent_id, index, node) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }

    let mut slot = Some(node);
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            let pid = root.id.clone();
            if walk(&pid, &mut root.children, parent_id, index, &mut slot) {
                return true;
            }
        }
    }
    for frame in &mut doc.frames {
        let pid = frame.id.clone();
        if walk(&pid, &mut frame.children, parent_id, index, &mut slot) {
            return true;
        }
    }
    false
}

pub(super) fn place_child_node(
    doc: &mut Document,
    target_id: &str,
    position: MovePosition,
    node: ChildNode,
) -> bool {
    // Dropping Inside a top-level Component drops into its render root!
    if position == MovePosition::Inside {
        if let Some(comp) = doc
            .components
            .iter_mut()
            .find(|c| c.id == target_id || c.name == target_id)
        {
            if let Some(ref mut root) = comp.render {
                root.children.push(node);
                return true;
            }
        }
    }

    fn walk(
        children: &mut Vec<ChildNode>,
        target_id: &str,
        position: MovePosition,
        node: &mut Option<ChildNode>,
    ) -> bool {
        if let Some(idx) = children
            .iter()
            .position(|c| child_node_matches(c, target_id))
        {
            match position {
                MovePosition::Before => {
                    if let Some(item) = node.take() {
                        children.insert(idx, item);
                        return true;
                    }
                }
                MovePosition::After => {
                    if let Some(item) = node.take() {
                        children.insert(idx + 1, item);
                        return true;
                    }
                }
                MovePosition::Inside => match &mut children[idx] {
                    ChildNode::Element(el) => {
                        if let Some(item) = node.take() {
                            el.children.push(item);
                            return true;
                        }
                    }
                    ChildNode::Slot { children: inner, .. }
                    | ChildNode::Insert { children: inner, .. } => {
                        if let Some(item) = node.take() {
                            inner.push(item);
                            return true;
                        }
                    }
                    ChildNode::Text { .. } => return false,
                },
            }
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    if walk(&mut el.children, target_id, position, node) {
                        return true;
                    }
                }
                ChildNode::Slot { children: inner, .. }
                | ChildNode::Insert { children: inner, .. } => {
                    if walk(inner, target_id, position, node) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }

    let mut slot = Some(node);
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if position == MovePosition::Inside && element_matches_segment(root, target_id) {
                if let Some(item) = slot.take() {
                    root.children.push(item);
                    return true;
                }
            }
            if walk(&mut root.children, target_id, position, &mut slot) {
                return true;
            }
        }
    }
    for frame in &mut doc.frames {
        if position == MovePosition::Inside && element_matches_segment(frame, target_id) {
            if let Some(item) = slot.take() {
                frame.children.push(item);
                return true;
            }
        }
        if walk(&mut frame.children, target_id, position, &mut slot) {
            return true;
        }
    }
    false
}

pub(super) fn rewrite_instance_tags(doc: &mut Document, old_name: &str, new_name: &str) {
    fn walk_el(el: &mut ElementNode, old_name: &str, new_name: &str) {
        if el.namespace.is_none() && el.tag == old_name {
            el.tag = new_name.to_string();
        }
        for child in &mut el.children {
            match child {
                ChildNode::Element(ce) => walk_el(ce, old_name, new_name),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(ce) = nested {
                            walk_el(ce, old_name, new_name);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            walk_el(root, old_name, new_name);
        }
    }
    for frame in &mut doc.frames {
        walk_el(frame, old_name, new_name);
    }
}

pub(super) fn rename_slot_or_insert(
    doc: &mut Document,
    node_id: &str,
    next_name: &str,
) -> Option<(String, String)> {
    fn walk(children: &mut [ChildNode], node_id: &str, next_name: &str) -> Option<(String, String)> {
        for ch in children.iter_mut() {
            match ch {
                ChildNode::Slot {
                    id, name, children, ..
                }
                | ChildNode::Insert {
                    id, name, children, ..
                } => {
                    if id == node_id {
                        let old = std::mem::replace(name, next_name.to_string());
                        return Some((id.clone(), old));
                    }
                    if let Some(res) = walk(children, node_id, next_name) {
                        return Some(res);
                    }
                }
                ChildNode::Element(el) => {
                    if let Some(res) = walk(&mut el.children, node_id, next_name) {
                        return Some(res);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if let Some(res) = walk(&mut root.children, node_id, next_name) {
                return Some(res);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(res) = walk(&mut frame.children, node_id, next_name) {
            return Some(res);
        }
    }
    None
}

pub(super) fn collect_used_element_keys(children: &[ChildNode], out: &mut std::collections::BTreeSet<String>) {
    for ch in children {
        match ch {
            ChildNode::Element(el) => {
                if let Some(ref n) = el.name {
                    out.insert(n.clone());
                }
                if let Some((_, Expr::Str(id_str))) = el.args.iter().find(|(k, _)| k == "id") {
                    out.insert(id_str.clone());
                }
                collect_used_element_keys(&el.children, out);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                collect_used_element_keys(children, out);
            }
            ChildNode::Text { .. } => {}
        }
    }
}

pub(super) fn next_unique_copy_key(base: &str, used: &mut std::collections::BTreeSet<String>) -> String {
    let mut cand = format!("{base}Copy");
    let mut n = 2usize;
    while used.contains(&cand) {
        cand = format!("{base}Copy{n}");
        n += 1;
    }
    used.insert(cand.clone());
    cand
}

pub(super) fn disambiguate_duplicated_element(
    el: &mut ElementNode,
    used: &mut std::collections::BTreeSet<String>,
) {
    if let Some(ref existing_name) = el.name {
        el.name = Some(next_unique_copy_key(existing_name, used));
    }
    if let Some((_, Expr::Str(ref mut id_str))) = el.args.iter_mut().find(|(k, _)| k == "id") {
        *id_str = next_unique_copy_key(id_str, used);
    }
    for ch in &mut el.children {
        match ch {
            ChildNode::Element(sub) => disambiguate_duplicated_element(sub, used),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sub in children {
                    if let ChildNode::Element(sub_el) = sub {
                        disambiguate_duplicated_element(sub_el, used);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

pub(super) fn duplicate_child_in_list(
    children: &mut Vec<ChildNode>,
    target_id: &str,
    scope_used_keys: &mut std::collections::BTreeSet<String>,
    used_ast_ids: &mut std::collections::HashSet<String>,
) -> Option<String> {
    if let Some(idx) = children.iter().position(|ch| child_node_id(ch) == target_id) {
        let mut cloned = children[idx].clone();
        // Give duplicated elements (and their nested descendants + explicit `id:` args)
        // distinct names/ids across the enclosing component/frame so override paths and
        // scene-local hold keys never collide.
        if let ChildNode::Element(ref mut el) = cloned {
            disambiguate_duplicated_element(el, scope_used_keys);
        }
        crate::ast::reid_child_subtree(&mut cloned, "dup", used_ast_ids);
        let new_id = child_node_id(&cloned).to_string();
        children.insert(idx + 1, cloned);
        return Some(new_id);
    }
    for ch in children.iter_mut() {
        let nested = match ch {
            ChildNode::Element(el) => &mut el.children,
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => children,
            ChildNode::Text { .. } => continue,
        };
        if let Some(new_id) =
            duplicate_child_in_list(nested, target_id, scope_used_keys, used_ast_ids)
        {
            return Some(new_id);
        }
    }
    None
}

pub(super) fn duplicate_child_node_in_doc(doc: &mut Document, target_id: &str) -> Option<String> {
    let mut used_ast_ids = crate::ast::collect_document_ids(doc);
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            let mut scope_used_keys = std::collections::BTreeSet::new();
            if let Some(ref n) = root.name {
                scope_used_keys.insert(n.clone());
            }
            collect_used_element_keys(&root.children, &mut scope_used_keys);
            if let Some(new_id) = duplicate_child_in_list(
                &mut root.children,
                target_id,
                &mut scope_used_keys,
                &mut used_ast_ids,
            ) {
                return Some(new_id);
            }
        }
    }
    for frame in &mut doc.frames {
        let mut scope_used_keys = std::collections::BTreeSet::new();
        collect_used_element_keys(&frame.children, &mut scope_used_keys);
        if let Some(new_id) = duplicate_child_in_list(
            &mut frame.children,
            target_id,
            &mut scope_used_keys,
            &mut used_ast_ids,
        ) {
            return Some(new_id);
        }
    }
    None
}

