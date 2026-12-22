use std::collections::{BTreeMap, BTreeSet};

use crate::ast::*;
use crate::resolver::is_bare_specifier;
use crate::semantic::{normalize_path, PcGraph};

use super::ast_rewrite::{
    collect_component_instances, resolves_to_component, visit_instances_of, visit_instances_of_mut,
};
use super::ref_rewrite::{
    collect_used_aliases_in_component, collect_used_aliases_in_element, rewrite_alias_in_component,
    rewrite_doc_leading_alias, strip_alias_in_component,
};
use super::{
    ensure_import_for, ensure_import_for_with_spec, err, err_with_impact, AnchorRewrite,
    DeletePolicy, ExternalApiImpact, GraphMutationError, ImpactReport, ImpactSite,
};

// ═════════════════════════════════════════════════════════════════════════════
// Component delete / detach / move helpers
// ═════════════════════════════════════════════════════════════════════════════

pub(super) fn delete_component_inner(
    before: &PcGraph,
    staged: &mut PcGraph,
    file: &str,
    name: &str,
    policy: DeletePolicy,
    impact: &mut ImpactReport,
    external_api: &mut Vec<ExternalApiImpact>,
) -> Result<(), GraphMutationError> {
    let is_public = {
        let doc = staged
            .documents
            .get(file)
            .ok_or_else(|| err("pc.file_not_found", format!("File `{file}` not found")))?;
        let comp = doc
            .components
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| err("pc.component_not_found", format!("Component `{name}` not found in `{file}`")))?;
        comp.is_public
    };
    let usages = collect_component_instances(staged, file, name, false);
    impact.sites.extend(usages.clone());
    if !usages.is_empty() && policy == DeletePolicy::RefuseIfUsed {
        return Err(err_with_impact(
            "pc.component_in_use",
            format!("Component `{name}` is instantiated {} time(s)", usages.len()),
            impact.clone(),
        ));
    }
    match policy {
        DeletePolicy::DetachAndInline => {
            let snap = staged.clone();
            detach_component_instances(&snap, staged, file, name, false, impact);
        }
        DeletePolicy::CascadeDelete => {
            let snap = staged.clone();
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                remove_instances_in_doc(&snap, &cur_file, doc, file, name);
            }
        }
        DeletePolicy::LeaveBrokenRef | DeletePolicy::RefuseIfUsed => {}
    }
    let _ = before;
    if let Some(doc) = staged.doc_mut(file) {
        doc.components.retain(|c| c.name != name);
    }
    if is_public {
        external_api.push(ExternalApiImpact {
            file: file.to_string(),
            symbol_kind: "component".to_string(),
            old_name: name.to_string(),
            new_name: None,
        });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn move_component_inner(
    before: &PcGraph,
    staged: &mut PcGraph,
    from_file: &str,
    to_file: &str,
    name: &str,
    impact: &mut ImpactReport,
    external_api: &mut Vec<ExternalApiImpact>,
    anchors: &mut Vec<AnchorRewrite>,
) -> Result<(), GraphMutationError> {
    let from = normalize_path(from_file);
    let to = normalize_path(to_file);
    if to.is_empty() || to.contains("..") || !to.ends_with(".pc") {
        return Err(err("pc.invalid_path", format!("Invalid target `.pc` path `{to_file}`")));
    }
    if from == to {
        return Ok(());
    }
    let mut comp = {
        let from_doc = staged
            .documents
            .get(&from)
            .ok_or_else(|| err("pc.file_not_found", format!("Source file `{from}` not found")))?;
        from_doc
            .components
            .iter()
            .find(|c| c.name == name)
            .cloned()
            .ok_or_else(|| err("pc.component_not_found", format!("Component `{name}` not found in `{from}`")))?
    };

    if let Some(to_doc) = staged.documents.get(&to) {
        if to_doc.components.iter().any(|c| c.name == name) {
            return Err(err(
                "pc.name_collision",
                format!("Component `{name}` already exists in `{to}`"),
            ));
        }
    }

    // Ensure target document exists (inherit target pragma from source file if creating new)
    let from_target = staged
        .documents
        .get(&from)
        .and_then(|d| d.target.clone());
    let from_imports = staged
        .documents
        .get(&from)
        .map(|d| d.imports.clone())
        .unwrap_or_default();

    // Check if any caller outside `to` exists -> ensure moved component is `public`
    let has_external_caller = collect_component_instances(before, &from, name, false)
        .iter()
        .any(|s| s.file != to);
    if has_external_caller {
        comp.is_public = true;
    }

    // Lift any imported aliases used inside `comp` into `to` and rewrite aliases inside `comp`
    let used_aliases = collect_used_aliases_in_component(&comp);
    let to_doc = std::sync::Arc::make_mut(
        staged.documents.entry(to.clone()).or_insert_with(|| {
            std::sync::Arc::new(Document {
                id: format!("doc:{to}"),
                target: from_target,
                ..Document::default()
            })
        }),
    );
    let mut alias_remaps: Vec<(String, String)> = Vec::new();
    for imp in &from_imports {
        if !used_aliases.contains(&imp.namespace) {
            continue;
        }
        let resolved = before.resolve_import_path(&from, imp);
        if resolved == to {
            // Now local to `to`! Strip alias inside `comp`
            alias_remaps.push((imp.namespace.clone(), String::new()));
        } else {
            let bare = is_bare_specifier(&imp.path).then_some(imp.path.as_str());
            let new_alias =
                ensure_import_for_with_spec(to_doc, &to, &resolved, bare, Some(before));
            if new_alias != imp.namespace {
                alias_remaps.push((imp.namespace.clone(), new_alias));
            }
        }
    }
    for (old_a, new_a) in alias_remaps {
        if new_a.is_empty() {
            strip_alias_in_component(&mut comp, &old_a);
        } else {
            rewrite_alias_in_component(&mut comp, &old_a, &new_a);
        }
    }

    // Remove from `from`, insert into `to`
    if let Some(from_doc) = staged.doc_mut(&from) {
        from_doc.components.retain(|c| c.name != name);
    }
    staged.doc_mut(&to).expect("inserted").components.push(comp);

    // Update every caller across ALL files (including `from` and `to`)
    let all_files: Vec<String> = staged.documents.keys().cloned().collect();
    for cur_file in all_files {
        let mut needed_import = false;
        {
            let doc = staged.documents.get(&cur_file).expect("exists");
            visit_instances_of(before, &cur_file, doc, &from, name, &mut |_, _| {
                needed_import = true;
            });
        }
        if !needed_import {
            continue;
        }
        let doc = staged.doc_mut(&cur_file).expect("exists");
        let new_ns = if cur_file == to {
            None
        } else {
            Some(ensure_import_for(doc, &cur_file, &to))
        };
        visit_instances_of_mut(before, &cur_file, doc, &from, name, &mut |el, owner| {
            el.namespace = new_ns.clone();
            impact.sites.push(ImpactSite {
                file: cur_file.clone(),
                component: owner.map(str::to_string),
                node_id: el.id.clone(),
                kind: "instance".to_string(),
                detail: format!("Re-pointed `{name}` instance to `{to}`"),
            });
        });
    }

    external_api.push(ExternalApiImpact {
        file: from.clone(),
        symbol_kind: "component".to_string(),
        old_name: name.to_string(),
        new_name: Some(format!("{to}::{name}")),
    });
    anchors.push(AnchorRewrite {
        old_file: from,
        new_file: to,
        old_component: Some(name.to_string()),
        new_component: Some(name.to_string()),
    });
    Ok(())
}

pub(super) fn detach_component_instances(
    snap: &PcGraph,
    staged: &mut PcGraph,
    target_file: &str,
    target_name: &str,
    external_only: bool,
    impact: &mut ImpactReport,
) {
    let Some(target_comp) = snap
        .documents
        .get(target_file)
        .and_then(|d| d.components.iter().find(|c| c.name == target_name))
    else {
        return;
    };
    let Some(ref target_root) = target_comp.render else {
        return;
    };
    let target_imports = snap
        .documents
        .get(target_file)
        .map(|d| d.imports.clone())
        .unwrap_or_default();

    let all_files: Vec<String> = staged.documents.keys().cloned().collect();
    for cur_file in all_files {
        if external_only && cur_file == target_file {
            continue;
        }
        let doc = staged.doc_mut(&cur_file).expect("exists");
        let mut needed_aliases: BTreeSet<String> = BTreeSet::new();
        let mut detached_any = false;

        // Precompute alias remapping from `target_file`'s imports into `cur_file`'s imports
        // so detached subtrees use `cur_file`'s actual import aliases (or strip when local)!
        let mut remap_plan: Vec<(String, Option<String>)> = Vec::new();
        if cur_file != target_file {
            for imp in &target_imports {
                let resolved = snap.resolve_import_path(target_file, imp);
                if resolved == cur_file {
                    remap_plan.push((imp.namespace.clone(), None));
                } else {
                    let existing_alias = doc.imports.iter().find_map(|ci| {
                        let cres = snap.resolve_import_path(&cur_file, ci);
                        (cres == resolved).then(|| ci.namespace.clone())
                    });
                    if let Some(a) = existing_alias {
                        if a != imp.namespace {
                            remap_plan.push((imp.namespace.clone(), Some(a)));
                        }
                    }
                }
            }
        }

        for comp in &mut doc.components {
            if cur_file == target_file && comp.name == target_name {
                continue;
            }
            if let Some(ref mut root) = comp.render {
                if detach_in_element(
                    snap,
                    &cur_file,
                    root,
                    target_file,
                    target_name,
                    target_root,
                    &remap_plan,
                    &mut needed_aliases,
                    impact,
                    Some(&comp.name),
                ) {
                    detached_any = true;
                }
            }
        }
        for frame in &mut doc.frames {
            if detach_in_element(
                snap,
                &cur_file,
                frame,
                target_file,
                target_name,
                target_root,
                &remap_plan,
                &mut needed_aliases,
                impact,
                None,
            ) {
                detached_any = true;
            }
        }
        if detached_any && cur_file != target_file {
            for imp in &target_imports {
                if needed_aliases.contains(&imp.namespace) {
                    let resolved = snap.resolve_import_path(target_file, imp);
                    if resolved != cur_file {
                        let bare = is_bare_specifier(&imp.path).then_some(imp.path.as_str());
                        let new_alias = ensure_import_for_with_spec(
                            doc,
                            &cur_file,
                            &resolved,
                            bare,
                            Some(snap),
                        );
                        if new_alias != imp.namespace {
                            let mut dummy_imp = ImpactReport::default();
                            rewrite_doc_leading_alias(doc, &imp.namespace, &new_alias, &cur_file, &mut dummy_imp);
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn detach_in_element(
    snap: &PcGraph,
    cur_file: &str,
    el: &mut ElementNode,
    target_file: &str,
    target_name: &str,
    target_root: &ElementNode,
    remap_plan: &[(String, Option<String>)],
    needed_aliases: &mut BTreeSet<String>,
    impact: &mut ImpactReport,
    owner_comp: Option<&str>,
) -> bool {
    let mut changed = false;
    // Recurse into children first (bottom-up so nested instances detach cleanly too)
    for ch in &mut el.children {
        match ch {
            ChildNode::Element(child_el) => {
                if detach_in_element(
                    snap,
                    cur_file,
                    child_el,
                    target_file,
                    target_name,
                    target_root,
                    remap_plan,
                    needed_aliases,
                    impact,
                    owner_comp,
                ) {
                    changed = true;
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(child_el) = sc {
                        if detach_in_element(
                            snap,
                            cur_file,
                            child_el,
                            target_file,
                            target_name,
                            target_root,
                            remap_plan,
                            needed_aliases,
                            impact,
                            owner_comp,
                        ) {
                            changed = true;
                        }
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    if resolves_to_component(snap, cur_file, el, target_file, target_name) {
        let mut expanded = expand_detached_element(el, target_root);
        // Apply alias remappings for imports already present under a different alias (or local)
        let mut dummy_comp = ComponentDecl {
            id: String::new(),
            is_public: false,
            name: String::new(),
            implements: None,
            doc: None,
            scripts: Vec::new(),
            props: Vec::new(),
            signals: Vec::new(),
            namespaces: Vec::new(),
            variants: Vec::new(),
            transitions: Vec::new(),
            blends: Vec::new(),
            render: Some(expanded),
            span: Span::default(),
        };
        for (old_a, new_a_opt) in remap_plan {
            match new_a_opt {
                Some(new_a) => rewrite_alias_in_component(&mut dummy_comp, old_a, new_a),
                None => strip_alias_in_component(&mut dummy_comp, old_a),
            }
        }
        expanded = dummy_comp.render.expect("present");
        collect_used_aliases_in_element(&expanded, needed_aliases);
        impact.sites.push(ImpactSite {
            file: cur_file.to_string(),
            component: owner_comp.map(str::to_string),
            node_id: el.id.clone(),
            kind: "detachedInstance".to_string(),
            detail: format!("Detached `{target_name}` instance into `<{}>`", expanded.tag),
        });
        *el = expanded;
        changed = true;
    }
    changed
}

pub(super) fn collect_all_tokens_and_mixins(
    doc: &Document,
    tokens: &mut Vec<(Vec<String>, String)>,
    mixins: &mut Vec<(Vec<String>, String)>,
) {
    fn walk_ns(
        ns: &NamespaceDecl,
        prefix: &[String],
        tokens: &mut Vec<(Vec<String>, String)>,
        mixins: &mut Vec<(Vec<String>, String)>,
    ) {
        let mut cur = prefix.to_vec();
        cur.push(ns.name.clone());
        for t in &ns.tokens {
            tokens.push((cur.clone(), t.name.clone()));
        }
        for s in &ns.styles {
            if let Some(ref n) = s.name {
                mixins.push((cur.clone(), n.clone()));
            }
        }
        for child in &ns.namespaces {
            walk_ns(child, &cur, tokens, mixins);
        }
    }
    for t in &doc.tokens {
        tokens.push((Vec::new(), t.name.clone()));
    }
    for s in &doc.styles {
        if let Some(ref n) = s.name {
            mixins.push((Vec::new(), n.clone()));
        }
    }
    for ns in &doc.namespaces {
        walk_ns(ns, &[], tokens, mixins);
    }
}

pub(super) fn expand_detached_element(instance: &ElementNode, target_root: &ElementNode) -> ElementNode {
    // Collect caller slot inserts + default children
    let mut inserts: BTreeMap<String, Vec<ChildNode>> = BTreeMap::new();
    let mut default_children: Vec<ChildNode> = Vec::new();
    for ch in &instance.children {
        match ch {
            ChildNode::Insert { name, children, .. } => {
                inserts.insert(name.clone(), children.clone());
            }
            other => default_children.push(other.clone()),
        }
    }
    if !default_children.is_empty() && !inserts.contains_key("children") {
        inserts.insert("children".to_string(), default_children);
    }

    let mut out = target_root.clone();
    out.id = instance.id.clone();
    if instance.name.is_some() {
        out.name = instance.name.clone();
    }
    // Preserve instance-level styles & docco annotations (e.g. `@frame`)
    out.styles.extend(instance.styles.clone());
    if instance.doc.is_some() {
        out.doc = instance.doc.clone();
    }
    // Apply root overrides (`path.is_empty()`) directly onto detached root
    for ov in &instance.overrides {
        if ov.path.is_empty() {
            out.styles.extend(ov.styles.clone());
            for (k, v) in &ov.attrs {
                if let Some(existing) = out.args.iter_mut().find(|(ek, _)| ek == k) {
                    existing.1 = v.clone();
                } else {
                    out.args.push((k.clone(), v.clone()));
                }
            }
            if let Some(ref txt) = ov.text {
                out.children = vec![ChildNode::Text {
                    id: format!("{}:txt", out.id),
                    name: None,
                    value: txt.clone(),
                    styles: Vec::new(),
                    span: Span::default(),
                }];
            }
        }
    }
    // Substitute `slot` placeholders with caller `insert` children (or keep fallback)
    substitute_slots_in_children(&mut out.children, &inserts);
    out
}

pub(super) fn substitute_slots_in_children(
    children: &mut Vec<ChildNode>,
    inserts: &BTreeMap<String, Vec<ChildNode>>,
) {
    let prev = std::mem::take(children);
    for ch in prev {
        match ch {
            ChildNode::Slot {
                name,
                children: fallback,
                ..
            } => {
                if let Some(inserted) = inserts.get(&name) {
                    children.extend(inserted.clone());
                } else {
                    children.extend(fallback);
                }
            }
            ChildNode::Element(mut el) => {
                substitute_slots_in_children(&mut el.children, inserts);
                children.push(ChildNode::Element(el));
            }
            ChildNode::Insert {
                id,
                name,
                children: mut inner,
                span,
            } => {
                substitute_slots_in_children(&mut inner, inserts);
                children.push(ChildNode::Insert {
                    id,
                    name,
                    children: inner,
                    span,
                });
            }
            other => children.push(other),
        }
    }
}

pub(super) fn remove_instances_in_doc(
    snap: &PcGraph,
    cur_file: &str,
    doc: &mut Document,
    target_file: &str,
    target_name: &str,
) {
    doc.frames
        .retain(|f| !resolves_to_component(snap, cur_file, f, target_file, target_name));
    for frame in &mut doc.frames {
        remove_instances_in_children(snap, cur_file, &mut frame.children, target_file, target_name);
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            remove_instances_in_children(snap, cur_file, &mut root.children, target_file, target_name);
        }
    }
}

pub(super) fn remove_instances_in_children(
    snap: &PcGraph,
    cur_file: &str,
    children: &mut Vec<ChildNode>,
    target_file: &str,
    target_name: &str,
) {
    children.retain(|c| match c {
        ChildNode::Element(el) => !resolves_to_component(snap, cur_file, el, target_file, target_name),
        _ => true,
    });
    for ch in children {
        match ch {
            ChildNode::Element(el) => {
                remove_instances_in_children(snap, cur_file, &mut el.children, target_file, target_name);
            }
            ChildNode::Slot { children: sc, .. } | ChildNode::Insert { children: sc, .. } => {
                remove_instances_in_children(snap, cur_file, sc, target_file, target_name);
            }
            ChildNode::Text { .. } => {}
        }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Token & Mixin Delete / Inline Helpers
// ═════════════════════════════════════════════════════════════════════════════

