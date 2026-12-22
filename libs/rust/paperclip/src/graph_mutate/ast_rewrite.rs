use crate::ast::*;
use crate::semantic::PcGraph;

use super::{ImpactReport, ImpactSite};

pub(super) fn join_ns(ns: &[String], name: &str) -> String {
    if ns.is_empty() {
        name.to_string()
    } else {
        format!("{}.{name}", ns.join("."))
    }
}

pub(super) fn resolves_to_component(
    graph: &PcGraph,
    cur_file: &str,
    el: &ElementNode,
    target_file: &str,
    target_name: &str,
) -> bool {
    if el.tag != target_name {
        return false;
    }
    match graph.resolve_component(cur_file, el.namespace.as_deref(), &el.tag) {
        Some((resolved_file, comp)) => resolved_file == target_file && comp.name == target_name,
        None => false,
    }
}

pub(super) fn collect_file_importers(graph: &PcGraph, target_file: &str) -> Vec<ImpactSite> {
    let mut out = Vec::new();
    for (cur_file, doc) in &graph.documents {
        if cur_file == target_file {
            continue;
        }
        for imp in &doc.imports {
            let resolved = graph.resolve_import_path(cur_file, imp);
            if resolved == target_file {
                out.push(ImpactSite {
                    file: cur_file.clone(),
                    component: None,
                    node_id: imp.id.clone(),
                    kind: "import".to_string(),
                    detail: format!("Imports `{}` as `{}`", imp.path, imp.namespace),
                });
            }
        }
    }
    out
}

pub(super) fn collect_component_instances(
    graph: &PcGraph,
    target_file: &str,
    target_name: &str,
    external_only: bool,
) -> Vec<ImpactSite> {
    let mut out = Vec::new();
    for (cur_file, doc) in &graph.documents {
        if external_only && cur_file == target_file {
            continue;
        }
        visit_instances_of(graph, cur_file, doc, target_file, target_name, &mut |el, owner| {
            out.push(ImpactSite {
                file: cur_file.clone(),
                component: owner.map(str::to_string),
                node_id: el.id.clone(),
                kind: "instance".to_string(),
                detail: format!("Instance of `{target_name}`"),
            });
        });
    }
    out
}

pub(super) fn visit_instances_of<'a>(
    graph: &PcGraph,
    cur_file: &str,
    doc: &'a Document,
    target_file: &str,
    target_name: &str,
    f: &mut impl FnMut(&'a ElementNode, Option<&str>),
) {
    fn walk<'a>(
        graph: &PcGraph,
        cur_file: &str,
        el: &'a ElementNode,
        target_file: &str,
        target_name: &str,
        owner: Option<&str>,
        f: &mut impl FnMut(&'a ElementNode, Option<&str>),
    ) {
        if resolves_to_component(graph, cur_file, el, target_file, target_name) {
            f(el, owner);
        }
        for ch in &el.children {
            match ch {
                ChildNode::Element(c) => walk(graph, cur_file, c, target_file, target_name, owner, f),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(graph, cur_file, c, target_file, target_name, owner, f);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            walk(graph, cur_file, root, target_file, target_name, Some(&comp.name), f);
        }
    }
    for frame in &doc.frames {
        walk(graph, cur_file, frame, target_file, target_name, None, f);
    }
}

pub(super) fn visit_instances_of_mut(
    graph: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_name: &str,
    f: &mut impl FnMut(&mut ElementNode, Option<&str>),
) {
    fn walk(
        graph: &PcGraph,
        cur_file: &str,
        el: &mut ElementNode,
        target_file: &str,
        target_name: &str,
        owner: Option<&str>,
        f: &mut impl FnMut(&mut ElementNode, Option<&str>),
    ) {
        if resolves_to_component(graph, cur_file, el, target_file, target_name) {
            f(el, owner);
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => walk(graph, cur_file, c, target_file, target_name, owner, f),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(graph, cur_file, c, target_file, target_name, owner, f);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    for comp in &mut doc.components {
        let cname = comp.name.clone();
        if let Some(ref mut root) = comp.render {
            walk(graph, cur_file, root, target_file, target_name, Some(&cname), f);
        }
    }
    for frame in &mut doc.frames {
        walk(graph, cur_file, frame, target_file, target_name, None, f);
    }
}

pub(super) fn rewrite_component_instances_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    visit_instances_of_mut(before, cur_file, doc, target_file, old_name, &mut |el, owner| {
        el.tag = new_name.to_string();
        impact.sites.push(ImpactSite {
            file: cur_file.to_string(),
            component: owner.map(str::to_string),
            node_id: el.id.clone(),
            kind: "instance".to_string(),
            detail: format!("Renamed instance `{old_name}` -> `{new_name}`"),
        });
    });
}

pub(super) fn rewrite_internal_prop_refs(
    comp: &mut ComponentDecl,
    old_bare: &str,
    new_bare: &str,
    old_qual: &str,
    new_qual: &str,
) {
    fn rw_expr(e: &mut Expr, ob: &str, nb: &str, oq: &str, nq: &str) {
        match e {
            Expr::Keyword(k) => {
                if k == oq {
                    *k = nq.to_string();
                } else if k == ob {
                    *k = nb.to_string();
                }
            }
            Expr::Var(r) | Expr::Reference(r) => {
                let d = r.display();
                if d == oq {
                    r.segments = nq.split('.').map(str::to_string).collect();
                } else if d == ob {
                    r.segments = nb.split('.').map(str::to_string).collect();
                }
            }
            Expr::FunctionCall { args, .. } => {
                for a in args {
                    rw_expr(&mut a.value, ob, nb, oq, nq);
                }
            }
            Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => {
                for x in xs {
                    rw_expr(x, ob, nb, oq, nq);
                }
            }
            Expr::Map(entries) => {
                for (_, v) in entries {
                    rw_expr(v, ob, nb, oq, nq);
                }
            }
            Expr::Range { min, max } => {
                rw_expr(min, ob, nb, oq, nq);
                rw_expr(max, ob, nb, oq, nq);
            }
            _ => {}
        }
    }
    fn rw_el(el: &mut ElementNode, ob: &str, nb: &str, oq: &str, nq: &str) {
        for (_, v) in &mut el.args {
            rw_expr(v, ob, nb, oq, nq);
        }
        for st in &mut el.styles {
            for d in &mut st.declarations {
                rw_expr(&mut d.value, ob, nb, oq, nq);
            }
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => rw_el(c, ob, nb, oq, nq),
                ChildNode::Text { value, styles, .. } => {
                    rw_expr(value, ob, nb, oq, nq);
                    for st in styles {
                        for d in &mut st.declarations {
                            rw_expr(&mut d.value, ob, nb, oq, nq);
                        }
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            rw_el(c, ob, nb, oq, nq);
                        } else if let ChildNode::Text { value, .. } = sc {
                            rw_expr(value, ob, nb, oq, nq);
                        }
                    }
                }
            }
        }
    }
    if let Some(ref mut root) = comp.render {
        rw_el(root, old_bare, new_bare, old_qual, new_qual);
    }
}

pub(super) fn inline_internal_prop_default(comp: &mut ComponentDecl, bare: &str, qual: &str, def: &Expr) {
    fn inl(e: &mut Expr, bare: &str, qual: &str, def: &Expr) {
        match e {
            Expr::Keyword(k) if k == qual || k == bare => *e = def.clone(),
            Expr::Var(r) | Expr::Reference(r) if r.display() == qual || r.display() == bare => {
                *e = def.clone();
            }
            Expr::FunctionCall { args, .. } => {
                for a in args {
                    inl(&mut a.value, bare, qual, def);
                }
            }
            Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => {
                for x in xs {
                    inl(x, bare, qual, def);
                }
            }
            Expr::Map(entries) => {
                for (_, v) in entries {
                    inl(v, bare, qual, def);
                }
            }
            Expr::Range { min, max } => {
                inl(min, bare, qual, def);
                inl(max, bare, qual, def);
            }
            _ => {}
        }
    }
    fn walk(el: &mut ElementNode, bare: &str, qual: &str, def: &Expr) {
        for (_, v) in &mut el.args {
            inl(v, bare, qual, def);
        }
        for st in &mut el.styles {
            for d in &mut st.declarations {
                inl(&mut d.value, bare, qual, def);
            }
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => walk(c, bare, qual, def),
                ChildNode::Text { value, .. } => inl(value, bare, qual, def),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(c, bare, qual, def);
                        } else if let ChildNode::Text { value, .. } = sc {
                            inl(value, bare, qual, def);
                        }
                    }
                }
            }
        }
    }
    if let Some(ref mut root) = comp.render {
        walk(root, bare, qual, def);
    }
}

pub(super) fn has_slot_name(el: &ElementNode, target: &str) -> bool {
    for ch in &el.children {
        match ch {
            ChildNode::Slot { name, children, .. } => {
                if name == target {
                    return true;
                }
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        if has_slot_name(c, target) {
                            return true;
                        }
                    }
                }
            }
            ChildNode::Element(c) => {
                if has_slot_name(c, target) {
                    return true;
                }
            }
            ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        if has_slot_name(c, target) {
                            return true;
                        }
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    false
}

pub(super) fn rename_slot_in_el(el: &mut ElementNode, old: &str, new: &str) -> bool {
    let mut found = false;
    for ch in &mut el.children {
        match ch {
            ChildNode::Slot { name, children, .. } => {
                if name == old {
                    *name = new.to_string();
                    found = true;
                }
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        found |= rename_slot_in_el(c, old, new);
                    }
                }
            }
            ChildNode::Element(c) => {
                found |= rename_slot_in_el(c, old, new);
            }
            ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        found |= rename_slot_in_el(c, old, new);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    found
}

pub(super) fn delete_slot_in_el(el: &mut ElementNode, target: &str) -> bool {
    let before_len = el.children.len();
    el.children
        .retain(|c| !matches!(c, ChildNode::Slot { name, .. } if name == target));
    let mut found = el.children.len() < before_len;
    for ch in &mut el.children {
        match ch {
            ChildNode::Element(c) => found |= delete_slot_in_el(c, target),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        found |= delete_slot_in_el(c, target);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    found
}

pub(super) fn has_named_node(el: &ElementNode, target: &str) -> bool {
    if el.name.as_deref() == Some(target) {
        return true;
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) => {
                if has_named_node(c, target) {
                    return true;
                }
            }
            ChildNode::Text { name, .. } if name.as_deref() == Some(target) => return true,
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        if has_named_node(c, target) {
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

pub(super) fn rename_named_node_in_el(el: &mut ElementNode, old: &str, new: &str) -> bool {
    let mut found = false;
    if el.name.as_deref() == Some(old) {
        el.name = Some(new.to_string());
        found = true;
    }
    for ch in &mut el.children {
        match ch {
            ChildNode::Element(c) => found |= rename_named_node_in_el(c, old, new),
            ChildNode::Text { name, .. } if name.as_deref() == Some(old) => {
                *name = Some(new.to_string());
                found = true;
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        found |= rename_named_node_in_el(c, old, new);
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// Find a named descendant element inside `root` by its `name` alias.
pub(super) fn find_named_element<'a>(root: &'a ElementNode, alias: &str) -> Option<&'a ElementNode> {
    if root.name.as_deref() == Some(alias) {
        return Some(root);
    }
    for ch in &root.children {
        match ch {
            ChildNode::Element(c) => {
                if let Some(hit) = find_named_element(c, alias) {
                    return Some(hit);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        if let Some(hit) = find_named_element(c, alias) {
                            return Some(hit);
                        }
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    None
}

/// Resolve every multi-hop `OverrideNode.path` across `doc` and rewrite ONLY segments that resolve
/// directly to `(target_file, target_comp, old_name)`!
#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_override_paths_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_comp: &str,
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    #[allow(clippy::too_many_arguments)]
    fn walk(
        before: &PcGraph,
        cur_file: &str,
        el: &mut ElementNode,
        owner: Option<&str>,
        target_file: &str,
        target_comp: &str,
        old_name: &str,
        new_name: &str,
        impact: &mut ImpactReport,
    ) {
        if !el.overrides.is_empty() {
            if let Some((start_file, start_comp)) =
                before.resolve_component(cur_file, el.namespace.as_deref(), &el.tag)
            {
                for ov in &mut el.overrides {
                    let mut step_file = start_file.clone();
                    let mut step_comp = start_comp;
                    for seg in &mut ov.path {
                        if step_file == target_file && step_comp.name == target_comp && seg == old_name {
                            *seg = new_name.to_string();
                            impact.sites.push(ImpactSite {
                                file: cur_file.to_string(),
                                component: owner.map(str::to_string),
                                node_id: ov.id.clone(),
                                kind: "overridePath".to_string(),
                                detail: format!("Updated override path segment `{old_name}` -> `{new_name}`"),
                            });
                            break;
                        }
                        // Descend to the next component hop if this named element is itself an instance
                        let Some(ref root) = step_comp.render else {
                            break;
                        };
                        let Some(named_el) = find_named_element(root, seg) else {
                            break;
                        };
                        if let Some((next_file, next_comp)) = before.resolve_component(
                            &step_file,
                            named_el.namespace.as_deref(),
                            &named_el.tag,
                        ) {
                            step_file = next_file;
                            step_comp = next_comp;
                        } else {
                            break;
                        }
                    }
                }
            }
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => walk(
                    before, cur_file, c, owner, target_file, target_comp, old_name, new_name, impact,
                ),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(
                                before, cur_file, c, owner, target_file, target_comp, old_name, new_name, impact,
                            );
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    for comp in &mut doc.components {
        let cname = comp.name.clone();
        if let Some(ref mut root) = comp.render {
            walk(before, cur_file, root, Some(&cname), target_file, target_comp, old_name, new_name, impact);
        }
    }
    for frame in &mut doc.frames {
        walk(before, cur_file, frame, None, target_file, target_comp, old_name, new_name, impact);
    }
}

pub(super) fn component_has_variant_symbol(comp: &ComponentDecl, name: &str) -> bool {
    comp.variants.iter().any(|v| match &v.kind {
        VariantKind::Boolean { name: n, .. } => n == name,
        VariantKind::Exclusive { group, states, .. } => {
            group == name || states.iter().any(|s| s == name)
        }
    })
}

pub(super) fn rewrite_internal_variant_refs(comp: &mut ComponentDecl, old: &str, new: &str) {
    fn rw_styles(styles: &mut [StyleBlock], old: &str, new: &str) {
        for st in styles {
            for combo in &mut st.variant_combos {
                for atom in combo {
                    if atom == old {
                        *atom = new.to_string();
                    }
                }
            }
        }
    }
    fn rw_el(el: &mut ElementNode, old: &str, new: &str) {
        rw_styles(&mut el.styles, old, new);
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => rw_el(c, old, new),
                ChildNode::Text { styles, .. } => rw_styles(styles, old, new),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            rw_el(c, old, new);
                        }
                    }
                }
            }
        }
    }
    for tr in &mut comp.transitions {
        if tr.from == old {
            tr.from = new.to_string();
        }
        if tr.to == old {
            tr.to = new.to_string();
        }
        for stop in &mut tr.stops {
            if stop.state == old {
                stop.state = new.to_string();
            }
        }
    }
    for bl in &mut comp.blends {
        for prop in &mut bl.props {
            if prop.name == "when" && prop.value.as_str_like() == Some(old) {
                prop.value = Expr::Reference(RefPath {
                    segments: vec![new.to_string()],
                });
            }
        }
        for stop in &mut bl.stops {
            if stop.state == old {
                stop.state = new.to_string();
            }
        }
    }
    if let Some(ref mut root) = comp.render {
        rw_el(root, old, new);
    }
}

pub(super) fn prune_internal_variant_refs(comp: &mut ComponentDecl, target: &str) {
    fn prune_styles(styles: &mut Vec<StyleBlock>, target: &str) {
        for st in styles.iter_mut() {
            if !st.variant_combos.is_empty() {
                st.variant_combos.retain(|combo| !combo.iter().any(|a| a == target));
            }
        }
        styles.retain(|st| !st.variant_combos.is_empty() || st.is_base());
    }
    fn walk(el: &mut ElementNode, target: &str) {
        prune_styles(&mut el.styles, target);
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => walk(c, target),
                ChildNode::Text { styles, .. } => prune_styles(styles, target),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk(c, target);
                        }
                    }
                }
            }
        }
    }
    comp.transitions.retain(|t| t.from != target && t.to != target);
    for tr in &mut comp.transitions {
        tr.stops.retain(|s| s.state != target);
    }
    for bl in &mut comp.blends {
        bl.props
            .retain(|p| !(p.name == "when" && p.value.as_str_like() == Some(target)));
        bl.stops.retain(|s| s.state != target);
    }
    if let Some(ref mut root) = comp.render {
        walk(root, target);
    }
}

// ── Namespace lookup helpers ─────────────────────────────────────────────────

pub(super) fn get_ns_mut<'a>(doc: &'a mut Document, path: &[String]) -> Option<&'a mut NamespaceDecl> {
    let (first, rest) = path.split_first()?;
    let mut cur = doc.namespaces.iter_mut().find(|n| n.name == *first)?;
    for seg in rest {
        cur = cur.namespaces.iter_mut().find(|n| n.name == *seg)?;
    }
    Some(cur)
}

pub(super) fn get_ns_tokens_mut<'a>(doc: &'a mut Document, path: &[String]) -> Option<&'a mut Vec<TokenDecl>> {
    if path.is_empty() {
        Some(&mut doc.tokens)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.tokens)
    }
}

pub(super) fn get_ns_styles_mut<'a>(doc: &'a mut Document, path: &[String]) -> Option<&'a mut Vec<StyleBlock>> {
    if path.is_empty() {
        Some(&mut doc.styles)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.styles)
    }
}

pub(super) fn get_ns_doc_variants_mut<'a>(
    doc: &'a mut Document,
    path: &[String],
) -> Option<&'a mut Vec<DocVariantDecl>> {
    if path.is_empty() {
        Some(&mut doc.variants)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.variants)
    }
}

pub(super) fn get_ns_triggers_mut<'a>(
    doc: &'a mut Document,
    path: &[String],
) -> Option<&'a mut Vec<TriggerDecl>> {
    if path.is_empty() {
        Some(&mut doc.triggers)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.triggers)
    }
}

pub(super) fn get_ns_transitions_mut<'a>(
    doc: &'a mut Document,
    path: &[String],
) -> Option<&'a mut Vec<NamedTransitionDecl>> {
    if path.is_empty() {
        Some(&mut doc.transitions)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.transitions)
    }
}

pub(super) fn get_ns_children_mut<'a>(
    doc: &'a mut Document,
    parent_path: &[String],
) -> Option<&'a mut Vec<NamespaceDecl>> {
    if parent_path.is_empty() {
        Some(&mut doc.namespaces)
    } else {
        get_ns_mut(doc, parent_path).map(|n| &mut n.namespaces)
    }
}

// ── Generic Document Expression / RefPath visitors ───────────────────────────

pub(super) fn visit_all_exprs_mut(doc: &mut Document, f: &mut impl FnMut(&mut Expr)) {
    fn walk_expr(e: &mut Expr, f: &mut impl FnMut(&mut Expr)) {
        f(e);
        match e {
            Expr::FunctionCall { args, .. } => {
                for a in args {
                    walk_expr(&mut a.value, f);
                }
            }
            Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => {
                for x in xs {
                    walk_expr(x, f);
                }
            }
            Expr::Map(entries) => {
                for (_, v) in entries {
                    walk_expr(v, f);
                }
            }
            Expr::Range { min, max } => {
                walk_expr(min, f);
                walk_expr(max, f);
            }
            _ => {}
        }
    }
    fn walk_style(st: &mut StyleBlock, f: &mut impl FnMut(&mut Expr)) {
        for d in &mut st.declarations {
            walk_expr(&mut d.value, f);
        }
    }
    fn walk_ns(ns: &mut NamespaceDecl, f: &mut impl FnMut(&mut Expr)) {
        for t in &mut ns.tokens {
            walk_expr(&mut t.value, f);
        }
        for tv in &mut ns.token_variants {
            for ov in &mut tv.overrides {
                walk_expr(&mut ov.value, f);
            }
        }
        for st in &mut ns.styles {
            walk_style(st, f);
        }
        for tr in &mut ns.transitions {
            for d in &mut tr.props {
                walk_expr(&mut d.value, f);
            }
        }
        for c in &mut ns.namespaces {
            walk_ns(c, f);
        }
    }
    fn walk_el(el: &mut ElementNode, f: &mut impl FnMut(&mut Expr)) {
        for (_, v) in &mut el.args {
            walk_expr(v, f);
        }
        for st in &mut el.styles {
            walk_style(st, f);
        }
        for ov in &mut el.overrides {
            for st in &mut ov.styles {
                walk_style(st, f);
            }
            for (_, v) in &mut ov.attrs {
                walk_expr(v, f);
            }
            if let Some(ref mut txt) = ov.text {
                walk_expr(txt, f);
            }
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => walk_el(c, f),
                ChildNode::Text { value, styles, .. } => {
                    walk_expr(value, f);
                    for st in styles {
                        walk_style(st, f);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk_el(c, f);
                        } else if let ChildNode::Text { value, styles, .. } = sc {
                            walk_expr(value, f);
                            for st in styles {
                                walk_style(st, f);
                            }
                        }
                    }
                }
            }
        }
    }

    for t in &mut doc.tokens {
        walk_expr(&mut t.value, f);
    }
    for tv in &mut doc.token_variants {
        for ov in &mut tv.overrides {
            walk_expr(&mut ov.value, f);
        }
    }
    for st in &mut doc.styles {
        walk_style(st, f);
    }
    for tr in &mut doc.transitions {
        for d in &mut tr.props {
            walk_expr(&mut d.value, f);
        }
    }
    for ns in &mut doc.namespaces {
        walk_ns(ns, f);
    }
    for comp in &mut doc.components {
        for p in &mut comp.props {
            if let Some(ref mut d) = p.default {
                walk_expr(d, f);
            }
        }
        for pns in &mut comp.namespaces {
            for p in &mut pns.props {
                if let Some(ref mut d) = p.default {
                    walk_expr(d, f);
                }
            }
        }
        for tr in &mut comp.transitions {
            for d in &mut tr.props {
                walk_expr(&mut d.value, f);
            }
        }
        if let Some(ref mut root) = comp.render {
            walk_el(root, f);
        }
    }
    for frame in &mut doc.frames {
        walk_el(frame, f);
    }
}

pub(super) fn visit_all_styles_mut(doc: &mut Document, f: &mut impl FnMut(&mut StyleBlock)) {
    fn walk_ns(ns: &mut NamespaceDecl, f: &mut impl FnMut(&mut StyleBlock)) {
        for st in &mut ns.styles {
            f(st);
        }
        for c in &mut ns.namespaces {
            walk_ns(c, f);
        }
    }
    fn walk_el(el: &mut ElementNode, f: &mut impl FnMut(&mut StyleBlock)) {
        for st in &mut el.styles {
            f(st);
        }
        for ov in &mut el.overrides {
            for st in &mut ov.styles {
                f(st);
            }
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => walk_el(c, f),
                ChildNode::Text { styles, .. } => {
                    for st in styles {
                        f(st);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            walk_el(c, f);
                        }
                    }
                }
            }
        }
    }
    for st in &mut doc.styles {
        f(st);
    }
    for ns in &mut doc.namespaces {
        walk_ns(ns, f);
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            walk_el(root, f);
        }
    }
    for frame in &mut doc.frames {
        walk_el(frame, f);
    }
}

