use std::collections::BTreeSet;

use crate::ast::*;
use crate::semantic::PcGraph;

use super::ast_rewrite::{join_ns, visit_all_exprs_mut, visit_all_styles_mut};
use super::{ImpactReport, ImpactSite};

pub(super) fn token_ref_matches(
    graph: &PcGraph,
    cur_file: &str,
    path: &RefPath,
    target_file: &str,
    target_ns: &[String],
    target_name: &str,
) -> bool {
    let Some((owner_file, tok)) = graph.resolve_token(cur_file, path) else {
        return false;
    };
    if owner_file != target_file || tok.name != target_name {
        return false;
    }
    // Verify namespace path tail matches `target_ns + [target_name]`
    let expected_len = target_ns.len() + 1;
    let segs = &path.segments;
    if segs.len() < expected_len {
        return false;
    }
    let tail = &segs[segs.len() - expected_len..];
    tail[..target_ns.len()] == *target_ns && tail[target_ns.len()] == target_name
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_token_refs_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_ns: &[String],
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    visit_all_exprs_mut(doc, &mut |expr| {
        if let Expr::Var(path) | Expr::Reference(path) = expr {
            if token_ref_matches(before, cur_file, path, target_file, target_ns, old_name) {
                if let Some(last) = path.segments.last_mut() {
                    *last = new_name.to_string();
                }
                impact.sites.push(ImpactSite {
                    file: cur_file.to_string(),
                    component: None,
                    node_id: path.display(),
                    kind: "tokenRef".to_string(),
                    detail: format!("Renamed token `{old_name}` -> `{new_name}`"),
                });
            }
        } else if let Expr::Raw(raw) = expr {
            let rewritten = crate::raw_expr::rewrite_raw_var_refs(raw, 0, &mut |target, fb| {
                let mut path = crate::raw_expr::parse_raw_ref_path(target)?;
                if !token_ref_matches(before, cur_file, &path, target_file, target_ns, old_name) {
                    return None;
                }
                if let Some(last) = path.segments.last_mut() {
                    *last = new_name.to_string();
                }
                let updated = path.display();
                impact.sites.push(ImpactSite {
                    file: cur_file.to_string(),
                    component: None,
                    node_id: updated.clone(),
                    kind: "tokenRef".to_string(),
                    detail: format!("Renamed token `{old_name}` -> `{new_name}`"),
                });
                Some(match fb {
                    Some(f) => format!("var({updated}, {f})"),
                    None => format!("var({updated})"),
                })
            });
            if rewritten != *raw {
                *raw = rewritten;
            }
        }
    });
    fn walk_tv(
        before: &PcGraph,
        cur_file: &str,
        tvs: &mut [TokenVariantBlock],
        target_file: &str,
        target_ns: &[String],
        old_name: &str,
        new_name: &str,
        impact: &mut ImpactReport,
    ) {
        for tv in tvs {
            for ov in &mut tv.overrides {
                if token_ref_matches(before, cur_file, &ov.target, target_file, target_ns, old_name) {
                    if let Some(last) = ov.target.segments.last_mut() {
                        *last = new_name.to_string();
                    }
                    impact.sites.push(ImpactSite {
                        file: cur_file.to_string(),
                        component: None,
                        node_id: ov.id.clone(),
                        kind: "tokenVariantOverride".to_string(),
                        detail: format!("Renamed token variant target `{old_name}` -> `{new_name}`"),
                    });
                }
            }
        }
    }
    walk_tv(
        before, cur_file, &mut doc.token_variants, target_file, target_ns, old_name, new_name, impact,
    );
    fn walk_ns_tv(
        before: &PcGraph,
        cur_file: &str,
        nss: &mut [NamespaceDecl],
        target_file: &str,
        target_ns: &[String],
        old_name: &str,
        new_name: &str,
        impact: &mut ImpactReport,
    ) {
        for ns in nss {
            walk_tv(before, cur_file, &mut ns.token_variants, target_file, target_ns, old_name, new_name, impact);
            walk_ns_tv(before, cur_file, &mut ns.namespaces, target_file, target_ns, old_name, new_name, impact);
        }
    }
    walk_ns_tv(
        before, cur_file, &mut doc.namespaces, target_file, target_ns, old_name, new_name, impact,
    );
}

pub(super) fn collect_token_usages(
    graph: &PcGraph,
    target_file: &str,
    target_ns: &[String],
    name: &str,
) -> Vec<ImpactSite> {
    let mut sites = Vec::new();
    for (cur_file, doc) in &graph.documents {
        let mut cloned = (**doc).clone();
        visit_all_exprs_mut(&mut cloned, &mut |expr| {
            if let Expr::Var(path) | Expr::Reference(path) = expr {
                if token_ref_matches(graph, cur_file, path, target_file, target_ns, name) {
                    sites.push(ImpactSite {
                        file: cur_file.clone(),
                        component: None,
                        node_id: path.display(),
                        kind: "tokenRef".to_string(),
                        detail: format!("References token `{}`", join_ns(target_ns, name)),
                    });
                }
            } else if let Expr::Raw(raw) = expr {
                crate::raw_expr::visit_raw_var_refs(raw, &mut |target| {
                    if let Some(path) = crate::raw_expr::parse_raw_ref_path(target) {
                        if token_ref_matches(graph, cur_file, &path, target_file, target_ns, name) {
                            sites.push(ImpactSite {
                                file: cur_file.clone(),
                                component: None,
                                node_id: path.display(),
                                kind: "tokenRef".to_string(),
                                detail: format!("References token `{}`", join_ns(target_ns, name)),
                            });
                        }
                    }
                });
            }
        });
    }
    sites
}

pub(super) fn inline_token_in_doc(
    snap: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_ns: &[String],
    name: &str,
    resolved_value: &Expr,
) {
    visit_all_exprs_mut(doc, &mut |expr| {
        if let Expr::Var(path) | Expr::Reference(path) = expr {
            if token_ref_matches(snap, cur_file, path, target_file, target_ns, name) {
                *expr = resolved_value.clone();
            }
        } else if let Expr::Raw(raw) = expr {
            let replacement = crate::serialize::format_expr(resolved_value);
            let rewritten = crate::raw_expr::rewrite_raw_var_refs(raw, 0, &mut |target, _| {
                let path = crate::raw_expr::parse_raw_ref_path(target)?;
                if token_ref_matches(snap, cur_file, &path, target_file, target_ns, name) {
                    Some(replacement.clone())
                } else {
                    None
                }
            });
            if rewritten != *raw {
                *raw = rewritten;
            }
        }
    });
    for tv in &mut doc.token_variants {
        tv.overrides
            .retain(|ov| !token_ref_matches(snap, cur_file, &ov.target, target_file, target_ns, name));
    }
}

pub(super) fn mixin_ref_matches(
    graph: &PcGraph,
    cur_file: &str,
    path: &RefPath,
    target_file: &str,
    target_ns: &[String],
    target_name: &str,
) -> bool {
    let Some((owner_file, st)) = graph.resolve_style_mixin(cur_file, path) else {
        return false;
    };
    if owner_file != target_file || st.name.as_deref() != Some(target_name) {
        return false;
    }
    let expected_len = target_ns.len() + 1;
    let segs = &path.segments;
    if segs.len() < expected_len {
        return false;
    }
    let tail = &segs[segs.len() - expected_len..];
    tail[..target_ns.len()] == *target_ns && tail[target_ns.len()] == target_name
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_mixin_refs_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_ns: &[String],
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    visit_all_styles_mut(doc, &mut |st| {
        for ext in &mut st.extends {
            if mixin_ref_matches(before, cur_file, ext, target_file, target_ns, old_name) {
                if let Some(last) = ext.segments.last_mut() {
                    *last = new_name.to_string();
                }
                impact.sites.push(ImpactSite {
                    file: cur_file.to_string(),
                    component: None,
                    node_id: st.id.clone(),
                    kind: "mixinExtends".to_string(),
                    detail: format!("Renamed mixin `{old_name}` -> `{new_name}`"),
                });
            }
        }
    });
}

pub(super) fn collect_mixin_usages(
    graph: &PcGraph,
    target_file: &str,
    target_ns: &[String],
    name: &str,
) -> Vec<ImpactSite> {
    let mut sites = Vec::new();
    for (cur_file, doc) in &graph.documents {
        let mut cloned = (**doc).clone();
        visit_all_styles_mut(&mut cloned, &mut |st| {
            if st
                .extends
                .iter()
                .any(|ext| mixin_ref_matches(graph, cur_file, ext, target_file, target_ns, name))
            {
                sites.push(ImpactSite {
                    file: cur_file.clone(),
                    component: None,
                    node_id: st.id.clone(),
                    kind: "mixinExtends".to_string(),
                    detail: format!("Extends mixin `{}`", join_ns(target_ns, name)),
                });
            }
        });
    }
    sites
}

#[allow(clippy::too_many_arguments)]
pub(super) fn inline_mixin_in_doc(
    snap: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_ns: &[String],
    name: &str,
    mixin: &StyleBlock,
    inline_decls: bool,
) {
    visit_all_styles_mut(doc, &mut |st| {
        let had = st
            .extends
            .iter()
            .any(|ext| mixin_ref_matches(snap, cur_file, ext, target_file, target_ns, name));
        if !had {
            return;
        }
        st.extends
            .retain(|ext| !mixin_ref_matches(snap, cur_file, ext, target_file, target_ns, name));
        if inline_decls {
            // Prepend mixin decls only when not already overridden locally in `st`
            let existing: BTreeSet<String> = st.declarations.iter().map(|d| d.name.clone()).collect();
            let mut merged: Vec<Decl> = mixin
                .declarations
                .iter()
                .filter(|d| !existing.contains(&d.name))
                .cloned()
                .collect();
            merged.extend(std::mem::take(&mut st.declarations));
            st.declarations = merged;
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_doc_variant_refs_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_ns: &[String],
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    let matches_dv = |path: &RefPath| -> bool {
        let Some((owner_file, dv)) = before.resolve_doc_variant(cur_file, path) else {
            return false;
        };
        if owner_file != target_file || dv.name != old_name {
            return false;
        }
        let expected_len = target_ns.len() + 1;
        path.segments.len() >= expected_len
            && path.segments[path.segments.len() - expected_len..path.segments.len() - 1]
                == *target_ns
    };
    for tv in &mut doc.token_variants {
        for combo in &mut tv.variant_combos {
            for vp in combo {
                if matches_dv(vp) {
                    if let Some(last) = vp.segments.last_mut() {
                        *last = new_name.to_string();
                    }
                    impact.sites.push(ImpactSite {
                        file: cur_file.to_string(),
                        component: None,
                        node_id: tv.id.clone(),
                        kind: "docVariantRef".to_string(),
                        detail: format!("Renamed doc variant `{old_name}` -> `{new_name}`"),
                    });
                }
            }
        }
    }
    visit_all_styles_mut(doc, &mut |st| {
        for combo in &mut st.variant_combos {
            for atom in combo {
                let rp = RefPath {
                    segments: atom.split('.').map(str::to_string).collect(),
                };
                if matches_dv(&rp) {
                    let mut segs = rp.segments;
                    if let Some(last) = segs.last_mut() {
                        *last = new_name.to_string();
                    }
                    *atom = segs.join(".");
                    impact.sites.push(ImpactSite {
                        file: cur_file.to_string(),
                        component: None,
                        node_id: st.id.clone(),
                        kind: "styleVariantRef".to_string(),
                        detail: format!("Renamed doc variant `{old_name}` -> `{new_name}`"),
                    });
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_trigger_refs_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_ns: &[String],
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    let matches_tr = |path: &RefPath| -> bool {
        let Some((owner_file, tr)) = before.resolve_trigger(cur_file, path) else {
            return false;
        };
        if owner_file != target_file || tr.name != old_name {
            return false;
        }
        let expected_len = target_ns.len() + 1;
        path.segments.len() >= expected_len
            && path.segments[path.segments.len() - expected_len..path.segments.len() - 1]
                == *target_ns
    };
    let mut rw_combos = |combos: &mut [Vec<TriggerAtom>], node_id: &str| {
        for combo in combos {
            for atom in combo {
                if let TriggerAtom::Reference(rp) = atom {
                    if matches_tr(rp) {
                        if let Some(last) = rp.segments.last_mut() {
                            *last = new_name.to_string();
                        }
                        impact.sites.push(ImpactSite {
                            file: cur_file.to_string(),
                            component: None,
                            node_id: node_id.to_string(),
                            kind: "triggerRef".to_string(),
                            detail: format!("Renamed trigger `{old_name}` -> `{new_name}`"),
                        });
                    }
                }
            }
        }
    };
    for dv in &mut doc.variants {
        let id = dv.id.clone();
        rw_combos(&mut dv.triggers, &id);
    }
    for tr in &mut doc.triggers {
        let id = tr.id.clone();
        rw_combos(&mut tr.combos, &id);
    }
    for comp in &mut doc.components {
        for v in &mut comp.variants {
            let id = v.id.clone();
            match &mut v.kind {
                VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => {
                    rw_combos(triggers, &id);
                }
            }
        }
    }
    for comp in &mut doc.components {
        for tr in &mut comp.transitions {
            if let Some(ref mut on_trig) = tr.on_trigger {
                let rp = RefPath {
                    segments: on_trig.split('.').map(str::to_string).collect(),
                };
                if matches_tr(&rp) {
                    let mut segs = rp.segments;
                    if let Some(last) = segs.last_mut() {
                        *last = new_name.to_string();
                    }
                    *on_trig = segs.join(".");
                    impact.sites.push(ImpactSite {
                        file: cur_file.to_string(),
                        component: Some(comp.name.clone()),
                        node_id: tr.id.clone(),
                        kind: "transitionTrigger".to_string(),
                        detail: format!("Renamed trigger `{old_name}` -> `{new_name}`"),
                    });
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_transition_refs_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_ns: &[String],
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    visit_all_exprs_mut(doc, &mut |expr| {
        if let Expr::Reference(rp) | Expr::Var(rp) = expr {
            if let Some((owner_file, tr)) = before.resolve_transition(cur_file, rp) {
                let expected_len = target_ns.len() + 1;
                if owner_file == target_file
                    && tr.name == old_name
                    && rp.segments.len() >= expected_len
                    && rp.segments[rp.segments.len() - expected_len..rp.segments.len() - 1]
                        == *target_ns
                {
                    if let Some(last) = rp.segments.last_mut() {
                        *last = new_name.to_string();
                    }
                    impact.sites.push(ImpactSite {
                        file: cur_file.to_string(),
                        component: None,
                        node_id: rp.display(),
                        kind: "transitionRef".to_string(),
                        detail: format!("Renamed transition `{old_name}` -> `{new_name}`"),
                    });
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_namespace_refs_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    parent_path: &[String],
    old_name: &str,
    new_name: &str,
    impact: &mut ImpactReport,
) {
    let rw_path = |rp: &mut RefPath, resolved_owner: Option<String>| -> bool {
        if resolved_owner.as_deref() != Some(target_file) {
            return false;
        }
        // If `cur_file != target_file`, segs[0] is the import alias; otherwise segs[0..] starts at root
        let offset = if cur_file == target_file { 0 } else { 1 };
        let idx = offset + parent_path.len();
        if rp.segments.len() > idx + 1
            && rp.segments[offset..idx] == *parent_path
            && rp.segments[idx] == old_name
        {
            rp.segments[idx] = new_name.to_string();
            return true;
        }
        false
    };

    visit_all_exprs_mut(doc, &mut |expr| {
        if let Expr::Var(rp) | Expr::Reference(rp) = expr {
            let owner = before
                .resolve_token(cur_file, rp)
                .map(|(f, _)| f)
                .or_else(|| before.resolve_transition(cur_file, rp).map(|(f, _)| f));
            if rw_path(rp, owner) {
                impact.sites.push(ImpactSite {
                    file: cur_file.to_string(),
                    component: None,
                    node_id: rp.display(),
                    kind: "namespaceRef".to_string(),
                    detail: format!("Renamed namespace `{old_name}` -> `{new_name}`"),
                });
            }
        }
    });
    visit_all_styles_mut(doc, &mut |st| {
        for ext in &mut st.extends {
            let owner = before.resolve_style_mixin(cur_file, ext).map(|(f, _)| f);
            if rw_path(ext, owner) {
                impact.sites.push(ImpactSite {
                    file: cur_file.to_string(),
                    component: None,
                    node_id: st.id.clone(),
                    kind: "namespaceRef".to_string(),
                    detail: format!("Renamed namespace `{old_name}` -> `{new_name}`"),
                });
            }
        }
    });
    for tv in &mut doc.token_variants {
        for ov in &mut tv.overrides {
            let owner = before.resolve_token(cur_file, &ov.target).map(|(f, _)| f);
            if rw_path(&mut ov.target, owner) {
                impact.sites.push(ImpactSite {
                    file: cur_file.to_string(),
                    component: None,
                    node_id: ov.id.clone(),
                    kind: "namespaceRef".to_string(),
                    detail: format!("Renamed namespace `{old_name}` -> `{new_name}`"),
                });
            }
        }
    }
}

pub(super) fn rewrite_doc_leading_alias(
    doc: &mut Document,
    old_alias: &str,
    new_alias: &str,
    cur_file: &str,
    impact: &mut ImpactReport,
) {
    fn rw_el(el: &mut ElementNode, old_a: &str, new_a: &str, cur_file: &str, impact: &mut ImpactReport) {
        if el.namespace.as_deref() == Some(old_a) {
            el.namespace = Some(new_a.to_string());
            impact.sites.push(ImpactSite {
                file: cur_file.to_string(),
                component: None,
                node_id: el.id.clone(),
                kind: "importAlias".to_string(),
                detail: format!("Updated alias `{old_a}` -> `{new_a}`"),
            });
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => rw_el(c, old_a, new_a, cur_file, impact),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            rw_el(c, old_a, new_a, cur_file, impact);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            rw_el(root, old_alias, new_alias, cur_file, impact);
        }
    }
    for frame in &mut doc.frames {
        rw_el(frame, old_alias, new_alias, cur_file, impact);
    }
    visit_all_exprs_mut(doc, &mut |expr| {
        if let Expr::Var(rp) | Expr::Reference(rp) = expr {
            if rp.segments.len() >= 2 && rp.segments[0] == old_alias {
                rp.segments[0] = new_alias.to_string();
            }
        }
    });
    visit_all_styles_mut(doc, &mut |st| {
        for ext in &mut st.extends {
            if ext.segments.len() >= 2 && ext.segments[0] == old_alias {
                ext.segments[0] = new_alias.to_string();
            }
        }
        for combo in &mut st.variant_combos {
            for atom in combo {
                if let Some(rest) = atom.strip_prefix(&format!("{old_alias}.")) {
                    *atom = format!("{new_alias}.{rest}");
                }
            }
        }
    });
    for tv in &mut doc.token_variants {
        for combo in &mut tv.variant_combos {
            for vp in combo {
                if vp.segments.len() >= 2 && vp.segments[0] == old_alias {
                    vp.segments[0] = new_alias.to_string();
                }
            }
        }
        for ov in &mut tv.overrides {
            if ov.target.segments.len() >= 2 && ov.target.segments[0] == old_alias {
                ov.target.segments[0] = new_alias.to_string();
            }
        }
    }
    visit_all_type_exprs_mut(doc, &mut |te| {
        if let TypeExpr::Named { path } = te {
            if path.segments.len() >= 2 && path.segments[0] == old_alias {
                path.segments[0] = new_alias.to_string();
                impact.sites.push(ImpactSite {
                    file: cur_file.to_string(),
                    component: None,
                    node_id: path.display(),
                    kind: "typeRef".to_string(),
                    detail: format!("Updated type alias `{old_alias}` -> `{new_alias}`"),
                });
            }
        }
    });
}

pub(super) fn collect_used_import_aliases(doc: &Document) -> BTreeSet<String> {
    let import_set: BTreeSet<String> = doc.imports.iter().map(|i| i.namespace.clone()).collect();
    let mut used = BTreeSet::new();
    let mut cloned = doc.clone();
    visit_all_exprs_mut(&mut cloned, &mut |expr| {
        if let Expr::Var(rp) | Expr::Reference(rp) = expr {
            if rp.segments.len() >= 2 && import_set.contains(&rp.segments[0]) {
                used.insert(rp.segments[0].clone());
            }
        } else if let Expr::Raw(raw) = expr {
            crate::raw_expr::visit_raw_var_refs(raw, &mut |target| {
                if let Some(rp) = crate::raw_expr::parse_raw_ref_path(target) {
                    if rp.segments.len() >= 2 && import_set.contains(&rp.segments[0]) {
                        used.insert(rp.segments[0].clone());
                    }
                }
            });
        }
    });
    visit_all_type_exprs_mut(&mut cloned, &mut |te| {
        if let TypeExpr::Named { path } = te {
            if path.segments.len() >= 2 && import_set.contains(&path.segments[0]) {
                used.insert(path.segments[0].clone());
            }
        }
    });
    visit_all_styles_mut(&mut cloned, &mut |st| {
        for ext in &st.extends {
            if ext.segments.len() >= 2 && import_set.contains(&ext.segments[0]) {
                used.insert(ext.segments[0].clone());
            }
        }
        for combo in &st.variant_combos {
            for atom in combo {
                if let Some((head, _)) = atom.split_once('.') {
                    if import_set.contains(head) {
                        used.insert(head.to_string());
                    }
                }
            }
        }
    });
    for tv in &doc.token_variants {
        for combo in &tv.variant_combos {
            for vp in combo {
                if vp.segments.len() >= 2 && import_set.contains(&vp.segments[0]) {
                    used.insert(vp.segments[0].clone());
                }
            }
        }
        for ov in &tv.overrides {
            if ov.target.segments.len() >= 2 && import_set.contains(&ov.target.segments[0]) {
                used.insert(ov.target.segments[0].clone());
            }
        }
    }
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            collect_used_aliases_in_element(root, &mut used);
        }
    }
    for frame in &doc.frames {
        collect_used_aliases_in_element(frame, &mut used);
    }
    used.retain(|a| import_set.contains(a));
    used
}

pub(super) fn collect_used_aliases_in_component(comp: &ComponentDecl) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for (_, p) in comp.all_props() {
        if let Some(ref te) = p.type_expr {
            let mut te_clone = te.clone();
            walk_type_expr_mut(&mut te_clone, &mut |t| {
                if let TypeExpr::Named { path } = t {
                    if path.segments.len() >= 2 {
                        used.insert(path.segments[0].clone());
                    }
                }
            });
        }
    }
    if let Some(ref root) = comp.render {
        collect_used_aliases_in_element(root, &mut used);
    }
    used
}

pub(super) fn collect_used_aliases_in_element(el: &ElementNode, out: &mut BTreeSet<String>) {
    if let Some(ref ns) = el.namespace {
        out.insert(ns.clone());
    }
    fn walk_e(e: &Expr, out: &mut BTreeSet<String>) {
        match e {
            Expr::Var(rp) | Expr::Reference(rp) if rp.segments.len() >= 2 => {
                out.insert(rp.segments[0].clone());
            }
            Expr::FunctionCall { args, .. } => {
                for a in args {
                    walk_e(&a.value, out);
                }
            }
            Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => {
                for x in xs {
                    walk_e(x, out);
                }
            }
            Expr::Map(entries) => {
                for (_, v) in entries {
                    walk_e(v, out);
                }
            }
            Expr::Range { min, max } => {
                walk_e(min, out);
                walk_e(max, out);
            }
            _ => {}
        }
    }
    for (_, v) in &el.args {
        walk_e(v, out);
    }
    for st in &el.styles {
        for ext in &st.extends {
            if ext.segments.len() >= 2 {
                out.insert(ext.segments[0].clone());
            }
        }
        for d in &st.declarations {
            walk_e(&d.value, out);
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) => collect_used_aliases_in_element(c, out),
            ChildNode::Text { value, styles, .. } => {
                walk_e(value, out);
                for st in styles {
                    for d in &st.declarations {
                        walk_e(&d.value, out);
                    }
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        collect_used_aliases_in_element(c, out);
                    }
                }
            }
        }
    }
}

pub(super) fn rewrite_alias_in_component(comp: &mut ComponentDecl, old_a: &str, new_a: &str) {
    let mut dummy = Document {
        components: vec![comp.clone()],
        ..Document::default()
    };
    let mut imp = ImpactReport::default();
    rewrite_doc_leading_alias(&mut dummy, old_a, new_a, "", &mut imp);
    *comp = dummy.components.remove(0);
}

pub(super) fn strip_alias_in_component(comp: &mut ComponentDecl, alias: &str) {
    fn strip_el(el: &mut ElementNode, alias: &str) {
        if el.namespace.as_deref() == Some(alias) {
            el.namespace = None;
        }
        for ch in &mut el.children {
            match ch {
                ChildNode::Element(c) => strip_el(c, alias),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for sc in children {
                        if let ChildNode::Element(c) = sc {
                            strip_el(c, alias);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    let mut dummy = Document {
        components: vec![comp.clone()],
        ..Document::default()
    };
    visit_all_exprs_mut(&mut dummy, &mut |expr| {
        if let Expr::Var(rp) | Expr::Reference(rp) = expr {
            if rp.segments.len() >= 2 && rp.segments[0] == alias {
                rp.segments.remove(0);
            }
        }
    });
    visit_all_styles_mut(&mut dummy, &mut |st| {
        for ext in &mut st.extends {
            if ext.segments.len() >= 2 && ext.segments[0] == alias {
                ext.segments.remove(0);
            }
        }
    });
    visit_all_type_exprs_mut(&mut dummy, &mut |te| {
        if let TypeExpr::Named { path } = te {
            if path.segments.len() >= 2 && path.segments[0] == alias {
                path.segments.remove(0);
            }
        }
    });
    if let Some(ref mut root) = dummy.components[0].render {
        strip_el(root, alias);
    }
    *comp = dummy.components.remove(0);
}

pub(super) fn get_ns_types<'a>(doc: &'a Document, ns_path: &[String]) -> Option<&'a Vec<TypeDecl>> {
    if ns_path.is_empty() {
        return Some(&doc.types);
    }
    let mut cur = doc.namespaces.iter().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter().find(|n| n.name == *seg)?;
    }
    Some(&cur.types)
}

pub(super) fn get_ns_types_mut<'a>(doc: &'a mut Document, ns_path: &[String]) -> Option<&'a mut Vec<TypeDecl>> {
    if ns_path.is_empty() {
        return Some(&mut doc.types);
    }
    let mut cur = doc.namespaces.iter_mut().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter_mut().find(|n| n.name == *seg)?;
    }
    Some(&mut cur.types)
}

pub(super) fn walk_type_expr_mut(ty: &mut TypeExpr, f: &mut impl FnMut(&mut TypeExpr)) {
    f(ty);
    match ty {
        TypeExpr::Record { fields } => {
            for field in fields {
                walk_type_expr_mut(&mut field.ty, f);
            }
        }
        TypeExpr::Array { element } => walk_type_expr_mut(element, f),
        TypeExpr::Tuple { elements } => {
            for el in elements {
                walk_type_expr_mut(el, f);
            }
        }
        TypeExpr::Union { variants } => {
            for v in variants {
                walk_type_expr_mut(v, f);
            }
        }
        TypeExpr::Optional { inner } => walk_type_expr_mut(inner, f),
        TypeExpr::Primitive { .. } | TypeExpr::Literal { .. } | TypeExpr::Named { .. } => {}
    }
}

pub(super) fn visit_ns_types_mut(ns: &mut NamespaceDecl, f: &mut impl FnMut(&mut TypeExpr)) {
    for td in &mut ns.types {
        walk_type_expr_mut(&mut td.ty, f);
    }
    for tok in &mut ns.tokens {
        if let Some(ref mut te) = tok.type_expr {
            walk_type_expr_mut(te, f);
        }
    }
    for child in &mut ns.namespaces {
        visit_ns_types_mut(child, f);
    }
}

pub(super) fn visit_all_type_exprs_mut(doc: &mut Document, f: &mut impl FnMut(&mut TypeExpr)) {
    for td in &mut doc.types {
        walk_type_expr_mut(&mut td.ty, f);
    }
    for tok in &mut doc.tokens {
        if let Some(ref mut te) = tok.type_expr {
            walk_type_expr_mut(te, f);
        }
    }
    for ns in &mut doc.namespaces {
        visit_ns_types_mut(ns, f);
    }
    for comp in &mut doc.components {
        for p in &mut comp.props {
            if let Some(ref mut te) = p.type_expr {
                walk_type_expr_mut(te, f);
                p.prop_type = Some(te.format_inline());
            }
        }
        for pns in &mut comp.namespaces {
            for p in &mut pns.props {
                if let Some(ref mut te) = p.type_expr {
                    walk_type_expr_mut(te, f);
                    p.prop_type = Some(te.format_inline());
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_type_refs_in_doc(
    before: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    ns_path: &[String],
    old_name: &str,
    new_name: Option<&str>,
    inline_replacement: Option<&TypeExpr>,
    impact: &mut ImpactReport,
) {
    let target_qname = join_ns(ns_path, old_name);
    visit_all_type_exprs_mut(doc, &mut |te| {
        let matches_target = if let TypeExpr::Named { path } = te {
            before
                .resolve_type_canonical(cur_file, path)
                .is_some_and(|(owner, qname, _)| owner == target_file && qname == target_qname)
        } else {
            false
        };
        if !matches_target {
            return;
        }
        let old_disp = te.format_inline();
        if let Some(nn) = new_name {
            if let TypeExpr::Named { path } = te {
                if let Some(last) = path.segments.last_mut() {
                    *last = nn.to_string();
                }
            }
            impact.sites.push(ImpactSite {
                file: cur_file.to_string(),
                component: None,
                node_id: old_disp.clone(),
                kind: "typeRef".to_string(),
                detail: format!("Renamed type ref `{old_disp}` -> `{}`", te.format_inline()),
            });
        } else if let Some(repl) = inline_replacement {
            *te = repl.clone();
            impact.sites.push(ImpactSite {
                file: cur_file.to_string(),
                component: None,
                node_id: old_disp.clone(),
                kind: "typeRef".to_string(),
                detail: format!("Inlined deleted type `{old_disp}`"),
            });
        } else {
            impact.sites.push(ImpactSite {
                file: cur_file.to_string(),
                component: None,
                node_id: old_disp.clone(),
                kind: "typeRef".to_string(),
                detail: format!("References type `{old_disp}`"),
            });
        }
    });
}
