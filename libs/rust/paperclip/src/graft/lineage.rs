//! Cross-graph element lineage matching (3-tier) & transitive dependency cone fingerprinting.

use std::collections::BTreeSet;

use crate::ast::*;
use crate::live::content_hash_hex;
use crate::semantic::{normalize_path, PcGraph};

use super::{ElementDependencyCone, ElementLocation, ElementMatchKind};

// ═════════════════════════════════════════════════════════════════════════════
// 1. Cross-Graph Element Matching & Dependency Cone
// ═════════════════════════════════════════════════════════════════════════════

/// Locate an element from `head` inside `past` using 3-tier mechanical lineage matching:
/// 1. Exact `element.id` match in `past_file` (or `head_file`),
/// 2. Same enclosing component name + element `name`,
/// 3. Same enclosing component name + child-index path + tag.
pub fn find_element_across_graphs(
    head: &PcGraph,
    past: &PcGraph,
    head_file: &str,
    head_element_id: &str,
    past_file_hint: Option<&str>,
) -> Option<ElementLocation> {
    let head_norm = normalize_path(head_file);
    let past_norm = normalize_path(past_file_hint.unwrap_or(head_file));
    let past_doc = past.documents.get(&past_norm)?;

    // Tier 1: Exact AST element ID match
    if let Some((comp_name, _)) = find_element_with_context(past_doc, head_element_id) {
        return Some(ElementLocation {
            file: past_norm,
            element_id: head_element_id.to_string(),
            component_name: comp_name,
            matched_by: ElementMatchKind::ExactId,
        });
    }

    // Gather structural signature from `head`
    let head_doc = head.documents.get(&head_norm)?;
    let (head_comp, head_el, head_path) = find_element_with_path(head_doc, head_element_id)?;

    // Tier 2: Same component + explicit element `name`
    if let Some(ref el_name) = head_el.name {
        if let Some(found) = find_element_by_comp_and_name(past_doc, head_comp.as_deref(), el_name)
        {
            return Some(ElementLocation {
                file: past_norm,
                element_id: found.id.clone(),
                component_name: head_comp,
                matched_by: ElementMatchKind::ComponentAndName,
            });
        }
    }

    // Tier 3: Same component + structural child-index path + matching tag
    if let Some(found) =
        find_element_by_comp_and_path(past_doc, head_comp.as_deref(), &head_path, &head_el.tag)
    {
        return Some(ElementLocation {
            file: past_norm,
            element_id: found.id.clone(),
            component_name: head_comp,
            matched_by: ElementMatchKind::ComponentAndPath,
        });
    }

    None
}

/// Compute the complete transitive dependency cone and deterministic content hash for a single
/// element inside `graph`. Used to filter a multi-hundred-beat history down to ONLY the beats
/// where this specific element's visual/semantic inputs changed.
pub fn collect_element_dependency_cone(
    graph: &PcGraph,
    file: &str,
    element_id: &str,
) -> Option<ElementDependencyCone> {
    let norm = normalize_path(file);
    let doc = graph.documents.get(&norm)?;
    let (_, el) = find_element_with_context(doc, element_id)?;

    let mut cone = ElementDependencyCone {
        file: norm.clone(),
        element_id: element_id.to_string(),
        files: BTreeSet::new(),
        components: BTreeSet::new(),
        tokens: BTreeSet::new(),
        mixins: BTreeSet::new(),
        cone_hash: String::new(),
    };
    cone.files.insert(norm.clone());

    let mut visited_comps = BTreeSet::new();
    let mut visited_mixins = BTreeSet::new();
    let mut visited_tokens = BTreeSet::new();
    let mut hash_buf = String::new();

    // Hash the element itself (serialized canonically via serde_json without spans)
    append_element_fingerprint(el, &mut hash_buf);
    collect_element_deps(
        graph,
        &norm,
        el,
        &mut cone,
        &mut visited_comps,
        &mut visited_mixins,
        &mut visited_tokens,
        &mut hash_buf,
    );

    cone.cone_hash = content_hash_hex(hash_buf.as_bytes());
    Some(cone)
}

#[allow(clippy::too_many_arguments)]
fn collect_element_deps(
    graph: &PcGraph,
    cur_file: &str,
    el: &ElementNode,
    cone: &mut ElementDependencyCone,
    visited_comps: &mut BTreeSet<(String, String)>,
    visited_mixins: &mut BTreeSet<(String, String)>,
    visited_tokens: &mut BTreeSet<(String, String)>,
    hash_buf: &mut String,
) {
    // 1. Args
    for (_, expr) in &el.args {
        collect_expr_deps(graph, cur_file, expr, cone, visited_tokens, hash_buf);
    }
    // 2. Styles
    for sb in &el.styles {
        collect_style_block_deps(
            graph,
            cur_file,
            sb,
            cone,
            visited_mixins,
            visited_tokens,
            hash_buf,
        );
    }
    // 3. Overrides
    for ov in &el.overrides {
        for sb in &ov.styles {
            collect_style_block_deps(
                graph,
                cur_file,
                sb,
                cone,
                visited_mixins,
                visited_tokens,
                hash_buf,
            );
        }
        for (_, expr) in &ov.attrs {
            collect_expr_deps(graph, cur_file, expr, cone, visited_tokens, hash_buf);
        }
        if let Some(ref txt) = ov.text {
            collect_expr_deps(graph, cur_file, txt, cone, visited_tokens, hash_buf);
        }
    }
    // 4. Component definition if this element instantiates a component
    if let Some((comp_file, comp)) =
        graph.resolve_component(cur_file, el.namespace.as_deref(), &el.tag)
    {
        let key = (comp_file.clone(), comp.name.clone());
        cone.files.insert(comp_file.clone());
        cone.components.insert(key.clone());
        if visited_comps.insert(key) {
            hash_buf.push_str(&format!("\nCOMP:{}:{}:", comp_file, comp.name));
            for p in &comp.props {
                hash_buf.push_str(&format!("P:{}={:?};", p.name, p.default));
            }
            for v in &comp.variants {
                hash_buf.push_str(&format!("V:{:?};", v.kind));
            }
            if let Some(ref root) = comp.render {
                append_element_fingerprint(root, hash_buf);
                collect_element_deps(
                    graph,
                    &comp_file,
                    root,
                    cone,
                    visited_comps,
                    visited_mixins,
                    visited_tokens,
                    hash_buf,
                );
            }
        }
    }
    // 5. Children
    collect_children_deps(
        graph,
        cur_file,
        &el.children,
        cone,
        visited_comps,
        visited_mixins,
        visited_tokens,
        hash_buf,
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_children_deps(
    graph: &PcGraph,
    cur_file: &str,
    children: &[ChildNode],
    cone: &mut ElementDependencyCone,
    visited_comps: &mut BTreeSet<(String, String)>,
    visited_mixins: &mut BTreeSet<(String, String)>,
    visited_tokens: &mut BTreeSet<(String, String)>,
    hash_buf: &mut String,
) {
    for ch in children {
        match ch {
            ChildNode::Element(child_el) => {
                collect_element_deps(
                    graph,
                    cur_file,
                    child_el,
                    cone,
                    visited_comps,
                    visited_mixins,
                    visited_tokens,
                    hash_buf,
                );
            }
            ChildNode::Text { value, styles, .. } => {
                collect_expr_deps(graph, cur_file, value, cone, visited_tokens, hash_buf);
                for sb in styles {
                    collect_style_block_deps(
                        graph,
                        cur_file,
                        sb,
                        cone,
                        visited_mixins,
                        visited_tokens,
                        hash_buf,
                    );
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                collect_children_deps(
                    graph,
                    cur_file,
                    children,
                    cone,
                    visited_comps,
                    visited_mixins,
                    visited_tokens,
                    hash_buf,
                );
            }
        }
    }
}

fn collect_style_block_deps(
    graph: &PcGraph,
    cur_file: &str,
    sb: &StyleBlock,
    cone: &mut ElementDependencyCone,
    visited_mixins: &mut BTreeSet<(String, String)>,
    visited_tokens: &mut BTreeSet<(String, String)>,
    hash_buf: &mut String,
) {
    for ext in &sb.extends {
        if let Some((m_file, mixin)) = graph.resolve_style_mixin(cur_file, ext) {
            let m_name = mixin.name.clone().unwrap_or_else(|| ext.display());
            let key = (m_file.clone(), m_name);
            cone.files.insert(m_file.clone());
            cone.mixins.insert(key.clone());
            if visited_mixins.insert(key) {
                hash_buf.push_str(&format!("\nMIXIN:{}:{:?}:", m_file, mixin.name));
                for d in &mixin.declarations {
                    hash_buf.push_str(&format!("{}={:?};", d.name, d.value));
                }
                collect_style_block_deps(
                    graph,
                    &m_file,
                    mixin,
                    cone,
                    visited_mixins,
                    visited_tokens,
                    hash_buf,
                );
            }
        }
    }
    for decl in &sb.declarations {
        collect_expr_deps(graph, cur_file, &decl.value, cone, visited_tokens, hash_buf);
    }
}

fn collect_expr_deps(
    graph: &PcGraph,
    cur_file: &str,
    expr: &Expr,
    cone: &mut ElementDependencyCone,
    visited_tokens: &mut BTreeSet<(String, String)>,
    hash_buf: &mut String,
) {
    match expr {
        Expr::Var(path) | Expr::Reference(path) => {
            if let Some((t_file, tok)) = graph.resolve_token(cur_file, path) {
                let key = (t_file.clone(), tok.name.clone());
                cone.files.insert(t_file.clone());
                cone.tokens.insert(key.clone());
                if visited_tokens.insert(key) {
                    let resolved = graph.resolve_expr(&t_file, &tok.value);
                    hash_buf.push_str(&format!("\nTOK:{}:{}={:?};", t_file, tok.name, resolved));
                    collect_expr_deps(graph, &t_file, &tok.value, cone, visited_tokens, hash_buf);
                }
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                collect_expr_deps(graph, cur_file, &a.value, cone, visited_tokens, hash_buf);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                collect_expr_deps(graph, cur_file, item, cone, visited_tokens, hash_buf);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_expr_deps(graph, cur_file, v, cone, visited_tokens, hash_buf);
            }
        }
        Expr::Range { min, max } => {
            collect_expr_deps(graph, cur_file, min, cone, visited_tokens, hash_buf);
            collect_expr_deps(graph, cur_file, max, cone, visited_tokens, hash_buf);
        }
        _ => {}
    }
}

fn append_element_fingerprint(el: &ElementNode, buf: &mut String) {
    buf.push_str(&format!(
        "EL:{:?}:{}:{:?}:",
        el.namespace, el.tag, el.name
    ));
    for (k, v) in &el.args {
        buf.push_str(&format!("A:{k}={v:?};"));
    }
    for sb in &el.styles {
        buf.push_str(&format!(
            "S:{:?}:{:?}:{:?}:",
            sb.variant_combos, sb.pseudo, sb.extends
        ));
        for d in &sb.declarations {
            buf.push_str(&format!("{}={:?};", d.name, d.value));
        }
    }
    for ov in &el.overrides {
        buf.push_str(&format!("OV:{:?}:{:?}:{:?}:", ov.path, ov.attrs, ov.text));
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) => append_element_fingerprint(c, buf),
            ChildNode::Text { value, .. } => buf.push_str(&format!("TXT:{value:?};")),
            ChildNode::Slot { name, children, .. } => {
                buf.push_str(&format!("SLOT:{name}["));
                for c in children {
                    if let ChildNode::Element(e) = c {
                        append_element_fingerprint(e, buf);
                    }
                }
                buf.push(']');
            }
            ChildNode::Insert { name, children, .. } => {
                buf.push_str(&format!("INS:{name}["));
                for c in children {
                    if let ChildNode::Element(e) = c {
                        append_element_fingerprint(e, buf);
                    }
                }
                buf.push(']');
            }
        }
    }
}


// ═════════════════════════════════════════════════════════════════════════════
// 4. AST Element Lookup & Splice Helpers
// ═════════════════════════════════════════════════════════════════════════════

pub(super) fn find_element_with_context<'a>(
    doc: &'a Document,
    id: &str,
) -> Option<(Option<String>, &'a ElementNode)> {
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(found) = find_el_in_tree(root, id) {
                return Some((Some(comp.name.clone()), found));
            }
        }
    }
    for root in &doc.frames {
        if let Some(found) = find_el_in_tree(root, id) {
            return Some((None, found));
        }
    }
    None
}

pub(super) fn find_el_in_tree<'a>(el: &'a ElementNode, id: &str) -> Option<&'a ElementNode> {
    if el.id == id {
        return Some(el);
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) => {
                if let Some(f) = find_el_in_tree(c, id) {
                    return Some(f);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for inner in children {
                    if let ChildNode::Element(c) = inner {
                        if let Some(f) = find_el_in_tree(c, id) {
                            return Some(f);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn find_element_with_path<'a>(
    doc: &'a Document,
    id: &str,
) -> Option<(Option<String>, &'a ElementNode, Vec<usize>)> {
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            let mut path = Vec::new();
            if let Some(found) = find_el_with_path(root, id, &mut path) {
                return Some((Some(comp.name.clone()), found, path));
            }
        }
    }
    for (idx, root) in doc.frames.iter().enumerate() {
        let mut path = vec![idx];
        if let Some(found) = find_el_with_path(root, id, &mut path) {
            return Some((None, found, path));
        }
    }
    None
}

fn find_el_with_path<'a>(
    el: &'a ElementNode,
    id: &str,
    path: &mut Vec<usize>,
) -> Option<&'a ElementNode> {
    if el.id == id {
        return Some(el);
    }
    for (idx, ch) in el.children.iter().enumerate() {
        if let ChildNode::Element(c) = ch {
            path.push(idx);
            if let Some(f) = find_el_with_path(c, id, path) {
                return Some(f);
            }
            path.pop();
        }
    }
    None
}

fn find_element_by_comp_and_name<'a>(
    doc: &'a Document,
    comp_name: Option<&str>,
    el_name: &str,
) -> Option<&'a ElementNode> {
    match comp_name {
        Some(cn) => {
            let comp = doc.components.iter().find(|c| c.name == cn)?;
            find_el_by_name(comp.render.as_ref()?, el_name)
        }
        None => doc.frames.iter().find_map(|r| find_el_by_name(r, el_name)),
    }
}

fn find_el_by_name<'a>(el: &'a ElementNode, name: &str) -> Option<&'a ElementNode> {
    if el.name.as_deref() == Some(name) {
        return Some(el);
    }
    for ch in &el.children {
        if let ChildNode::Element(c) = ch {
            if let Some(f) = find_el_by_name(c, name) {
                return Some(f);
            }
        }
    }
    None
}

fn find_element_by_comp_and_path<'a>(
    doc: &'a Document,
    comp_name: Option<&str>,
    path: &[usize],
    expected_tag: &str,
) -> Option<&'a ElementNode> {
    let mut cur = match comp_name {
        Some(cn) => doc.components.iter().find(|c| c.name == cn)?.render.as_ref()?,
        None => doc.frames.get(*path.first()?)?,
    };
    let steps = if comp_name.is_some() { path } else { &path[1..] };
    for &idx in steps {
        match cur.children.get(idx) {
            Some(ChildNode::Element(next)) => cur = next,
            _ => return None,
        }
    }
    (cur.tag == expected_tag).then_some(cur)
}

pub(super) fn replace_element_in_doc(doc: &mut Document, target_id: &str, replacement: ElementNode) -> bool {
    let mut slot = Some(replacement);
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if replace_el_in_tree(root, target_id, &mut slot) {
                return true;
            }
        }
    }
    for root in &mut doc.frames {
        if replace_el_in_tree(root, target_id, &mut slot) {
            return true;
        }
    }
    false
}

fn replace_el_in_tree(
    el: &mut ElementNode,
    target_id: &str,
    replacement: &mut Option<ElementNode>,
) -> bool {
    if el.id == target_id {
        if let Some(next) = replacement.take() {
            *el = next;
            return true;
        }
    }
    for ch in &mut el.children {
        match ch {
            ChildNode::Element(c) => {
                if replace_el_in_tree(c, target_id, replacement) {
                    return true;
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for inner in children {
                    if let ChildNode::Element(c) = inner {
                        if replace_el_in_tree(c, target_id, replacement) {
                            return true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    false
}

