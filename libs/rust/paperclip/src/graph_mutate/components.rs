use crate::ast::*;
use crate::semantic::{normalize_path, PcGraph};

use super::ast_rewrite::{
    collect_component_instances, component_has_variant_symbol, delete_slot_in_el, has_named_node,
    has_slot_name, inline_internal_prop_default, prune_internal_variant_refs,
    rename_named_node_in_el, rename_slot_in_el, rewrite_component_instances_in_doc,
    rewrite_internal_prop_refs, rewrite_internal_variant_refs, rewrite_override_paths_in_doc,
    visit_instances_of, visit_instances_of_mut,
};
use super::detach::{delete_component_inner, detach_component_instances, move_component_inner};
use super::{
    err, err_with_impact, is_valid_component_name, is_valid_ident, AnchorRewrite, DeletePolicy,
    ExternalApiImpact, GraphMutationError, GraphMutationOp, ImpactReport, ImpactSite,
};

pub(super) fn apply_component_op(
    before: &PcGraph,
    staged: &mut PcGraph,
    op: &GraphMutationOp,
    impact: &mut ImpactReport,
    external_api: &mut Vec<ExternalApiImpact>,
    anchors: &mut Vec<AnchorRewrite>,
) -> Result<(), GraphMutationError> {
    match op {
        GraphMutationOp::RenameComponent {
            file,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_component_name(new_name) {
                return Err(err(
                    "pc.invalid_component_name",
                    format!("Component name `{new_name}` must be PascalCase"),
                ));
            }
            if old_name == new_name {
                return Ok(());
            }
            let is_public = {
                let doc = staged
                    .documents
                    .get(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter()
                    .find(|c| c.name == *old_name)
                    .ok_or_else(|| {
                        err("pc.component_not_found", format!("Component `{old_name}` not found in `{f}`"))
                    })?;
                if doc.components.iter().any(|c| c.name == *new_name) {
                    return Err(err(
                        "pc.name_collision",
                        format!("Component `{new_name}` already exists in `{f}`"),
                    ));
                }
                comp.is_public
            };

            // 1. Update declaration in defining file
            if let Some(doc) = staged.doc_mut(&f) {
                if let Some(comp) = doc.components.iter_mut().find(|c| c.name == *old_name) {
                    comp.name = new_name.clone();
                }
            }
            // 2. Rewrite every instance across the entire graph resolving to `(f, old_name)`
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_component_instances_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    old_name,
                    new_name,
                    impact,
                );
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f.clone(),
                    symbol_kind: "component".to_string(),
                    old_name: old_name.clone(),
                    new_name: Some(new_name.clone()),
                });
            }
            anchors.push(AnchorRewrite {
                old_file: f.clone(),
                new_file: f,
                old_component: Some(old_name.clone()),
                new_component: Some(new_name.clone()),
            });
            Ok(())
        }

        GraphMutationOp::DeleteComponent { file, name, policy } => {
            let f = normalize_path(file);
            delete_component_inner(before, staged, &f, name, *policy, impact, external_api)
        }

        GraphMutationOp::MoveComponent {
            from_file,
            to_file,
            name,
        } => move_component_inner(before, staged, from_file, to_file, name, impact, external_api, anchors),

        GraphMutationOp::SetComponentVisibility {
            file,
            name,
            is_public,
            policy,
        } => {
            let f = normalize_path(file);
            let doc = staged
                .documents
                .get(&f)
                .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
            let comp = doc
                .components
                .iter()
                .find(|c| c.name == *name)
                .ok_or_else(|| {
                    err("pc.component_not_found", format!("Component `{name}` not found in `{f}`"))
                })?;
            if comp.is_public == *is_public {
                return Ok(());
            }
            if !*is_public {
                let ext_usages = collect_component_instances(before, &f, name, true);
                for u in &ext_usages {
                    impact.sites.push(u.clone());
                }
                if !ext_usages.is_empty() && *policy == DeletePolicy::RefuseIfUsed {
                    return Err(err_with_impact(
                        "pc.component_in_use_externally",
                        format!(
                            "Cannot make `{name}` private: {} external usage(s) exist",
                            ext_usages.len()
                        ),
                        impact.clone(),
                    ));
                }
                if !ext_usages.is_empty() && *policy == DeletePolicy::DetachAndInline {
                    detach_component_instances(before, staged, &f, name, true, impact);
                }
                external_api.push(ExternalApiImpact {
                    file: f.clone(),
                    symbol_kind: "component".to_string(),
                    old_name: name.clone(),
                    new_name: None,
                });
            }
            if let Some(doc) = staged.doc_mut(&f) {
                if let Some(c) = doc.components.iter_mut().find(|c| c.name == *name) {
                    c.is_public = *is_public;
                }
            }
            Ok(())
        }

        GraphMutationOp::RenameProp {
            file,
            component,
            namespace,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid prop name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            let is_public = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| {
                        err("pc.component_not_found", format!("Component `{component}` not found"))
                    })?;
                if let Some(ref ns_name) = namespace {
                    let ns = comp
                        .namespaces
                        .iter_mut()
                        .find(|n| n.name == *ns_name)
                        .ok_or_else(|| {
                            err("pc.prop_namespace_not_found", format!("Prop namespace `{ns_name}` not found"))
                        })?;
                    if ns.props.iter().any(|p| p.name == *new_name) {
                        return Err(err("pc.name_collision", format!("Prop `{ns_name}.{new_name}` already exists")));
                    }
                    let prop = ns
                        .props
                        .iter_mut()
                        .find(|p| p.name == *old_name)
                        .ok_or_else(|| {
                            err("pc.prop_not_found", format!("Prop `{ns_name}.{old_name}` not found"))
                        })?;
                    prop.name = new_name.clone();
                } else {
                    if comp.props.iter().any(|p| p.name == *new_name) {
                        return Err(err("pc.name_collision", format!("Prop `{new_name}` already exists")));
                    }
                    let prop = comp
                        .props
                        .iter_mut()
                        .find(|p| p.name == *old_name)
                        .ok_or_else(|| err("pc.prop_not_found", format!("Prop `{old_name}` not found")))?;
                    prop.name = new_name.clone();
                }
                let old_qual = namespace
                    .as_ref()
                    .map(|ns| format!("{ns}.{old_name}"))
                    .unwrap_or_else(|| old_name.clone());
                let new_qual = namespace
                    .as_ref()
                    .map(|ns| format!("{ns}.{new_name}"))
                    .unwrap_or_else(|| new_name.clone());
                rewrite_internal_prop_refs(comp, old_name, new_name, &old_qual, &new_qual);
                comp.is_public
            };

            let old_qual = namespace
                .as_ref()
                .map(|ns| format!("{ns}.{old_name}"))
                .unwrap_or_else(|| old_name.clone());
            let new_qual = namespace
                .as_ref()
                .map(|ns| format!("{ns}.{new_name}"))
                .unwrap_or_else(|| new_name.clone());

            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                visit_instances_of_mut(before, &cur_file, doc, &f, component, &mut |el, owner_comp| {
                    for (k, _) in &mut el.args {
                        if k == &old_qual || (namespace.is_none() && k == old_name) {
                            *k = new_qual.clone();
                            impact.sites.push(ImpactSite {
                                file: cur_file.clone(),
                                component: owner_comp.map(str::to_string),
                                node_id: el.id.clone(),
                                kind: "propArg".to_string(),
                                detail: format!("Renamed arg `{old_qual}` -> `{new_qual}`"),
                            });
                        }
                    }
                });
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "prop".to_string(),
                    old_name: format!("{component}.{old_qual}"),
                    new_name: Some(format!("{component}.{new_qual}")),
                });
            }
            Ok(())
        }

        GraphMutationOp::DeleteProp {
            file,
            component,
            namespace,
            name,
            policy,
        } => {
            let f = normalize_path(file);
            let qual = namespace
                .as_ref()
                .map(|ns| format!("{ns}.{name}"))
                .unwrap_or_else(|| name.clone());
            // Check caller usages
            let mut caller_sites = Vec::new();
            for (cur_file, doc) in &before.documents {
                visit_instances_of(before, cur_file, doc, &f, component, &mut |el, owner| {
                    if el.args.iter().any(|(k, _)| k == &qual || (namespace.is_none() && k == name)) {
                        caller_sites.push(ImpactSite {
                            file: cur_file.clone(),
                            component: owner.map(str::to_string),
                            node_id: el.id.clone(),
                            kind: "propArg".to_string(),
                            detail: format!("Passes prop `{qual}`"),
                        });
                    }
                });
            }
            impact.sites.extend(caller_sites.clone());
            if !caller_sites.is_empty() && *policy == DeletePolicy::RefuseIfUsed {
                return Err(err_with_impact(
                    "pc.prop_in_use",
                    format!("Prop `{component}.{qual}` is passed by {} caller(s)", caller_sites.len()),
                    impact.clone(),
                ));
            }
            let (default_val, is_public) = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| {
                        err("pc.component_not_found", format!("Component `{component}` not found"))
                    })?;
                let removed = if let Some(ref ns_name) = namespace {
                    let ns = comp
                        .namespaces
                        .iter_mut()
                        .find(|n| n.name == *ns_name)
                        .ok_or_else(|| err("pc.prop_namespace_not_found", format!("Namespace `{ns_name}` not found")))?;
                    let idx = ns
                        .props
                        .iter()
                        .position(|p| p.name == *name)
                        .ok_or_else(|| err("pc.prop_not_found", format!("Prop `{qual}` not found")))?;
                    ns.props.remove(idx)
                } else {
                    let idx = comp
                        .props
                        .iter()
                        .position(|p| p.name == *name)
                        .ok_or_else(|| err("pc.prop_not_found", format!("Prop `{name}` not found")))?;
                    comp.props.remove(idx)
                };
                if *policy == DeletePolicy::DetachAndInline {
                    if let Some(ref def) = removed.default {
                        inline_internal_prop_default(comp, name, &qual, def);
                    }
                }
                (removed.default, comp.is_public)
            };
            let _ = default_val;
            if matches!(policy, DeletePolicy::DetachAndInline | DeletePolicy::CascadeDelete) {
                let all_files: Vec<String> = staged.documents.keys().cloned().collect();
                for cur_file in all_files {
                    let doc = staged.doc_mut(&cur_file).expect("exists");
                    visit_instances_of_mut(before, &cur_file, doc, &f, component, &mut |el, _| {
                        el.args.retain(|(k, _)| k != &qual && !(namespace.is_none() && k == name));
                    });
                }
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "prop".to_string(),
                    old_name: format!("{component}.{qual}"),
                    new_name: None,
                });
            }
            Ok(())
        }

        GraphMutationOp::RenamePropNamespace {
            file,
            component,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid namespace `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            let prop_names: Vec<String> = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| err("pc.component_not_found", format!("Component `{component}` not found")))?;
                if comp.namespaces.iter().any(|n| n.name == *new_name) {
                    return Err(err("pc.name_collision", format!("Prop namespace `{new_name}` already exists")));
                }
                let ns = comp
                    .namespaces
                    .iter_mut()
                    .find(|n| n.name == *old_name)
                    .ok_or_else(|| err("pc.prop_namespace_not_found", format!("Prop namespace `{old_name}` not found")))?;
                ns.name = new_name.clone();
                let names: Vec<String> = ns.props.iter().map(|p| p.name.clone()).collect();
                for p in &names {
                    let old_q = format!("{old_name}.{p}");
                    let new_q = format!("{new_name}.{p}");
                    rewrite_internal_prop_refs(comp, &old_q, &new_q, &old_q, &new_q);
                }
                names
            };
            let old_prefix = format!("{old_name}.");
            let new_prefix = format!("{new_name}.");
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                visit_instances_of_mut(before, &cur_file, doc, &f, component, &mut |el, owner| {
                    for (k, _) in &mut el.args {
                        if let Some(rest) = k.strip_prefix(&old_prefix) {
                            if prop_names.iter().any(|p| p == rest) {
                                *k = format!("{new_prefix}{rest}");
                                impact.sites.push(ImpactSite {
                                    file: cur_file.clone(),
                                    component: owner.map(str::to_string),
                                    node_id: el.id.clone(),
                                    kind: "propArg".to_string(),
                                    detail: format!("Updated prop namespace `{old_name}` -> `{new_name}`"),
                                });
                            }
                        }
                    }
                });
            }
            Ok(())
        }

        GraphMutationOp::RenameSlot {
            file,
            component,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid slot name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            let is_public = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| err("pc.component_not_found", format!("Component `{component}` not found")))?;
                let Some(ref mut root) = comp.render else {
                    return Err(err("pc.slot_not_found", format!("Component `{component}` has no render tree")));
                };
                if has_slot_name(root, new_name) {
                    return Err(err("pc.name_collision", format!("Slot `{new_name}` already exists in `{component}`")));
                }
                if !rename_slot_in_el(root, old_name, new_name) {
                    return Err(err("pc.slot_not_found", format!("Slot `{old_name}` not found in `{component}`")));
                }
                comp.is_public
            };

            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                visit_instances_of_mut(before, &cur_file, doc, &f, component, &mut |el, owner| {
                    let mut touched = false;
                    // Rename explicit `insert <old_name>` blocks
                    for ch in &mut el.children {
                        if let ChildNode::Insert { name, .. } = ch {
                            if name == old_name {
                                *name = new_name.clone();
                                touched = true;
                            }
                        }
                    }
                    // Legacy `set_id.rs` invariant: renaming implicit `children` slot wraps direct
                    // non-Insert children of every caller instance into `insert <new_name> { ... }`!
                    if old_name == "children" {
                        let has_direct = el
                            .children
                            .iter()
                            .any(|c| !matches!(c, ChildNode::Insert { .. }));
                        if has_direct {
                            let mut kept = Vec::new();
                            let mut direct = Vec::new();
                            for ch in std::mem::take(&mut el.children) {
                                if matches!(ch, ChildNode::Insert { .. }) {
                                    kept.push(ch);
                                } else {
                                    direct.push(ch);
                                }
                            }
                            kept.push(ChildNode::Insert {
                                id: format!("ins:{}:{new_name}", el.id),
                                name: new_name.clone(),
                                children: direct,
                                span: Span::default(),
                            });
                            el.children = kept;
                            touched = true;
                        }
                    }
                    if touched {
                        impact.sites.push(ImpactSite {
                            file: cur_file.clone(),
                            component: owner.map(str::to_string),
                            node_id: el.id.clone(),
                            kind: "slotInsert".to_string(),
                            detail: format!("Renamed slot `{old_name}` -> `{new_name}`"),
                        });
                    }
                });
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "slot".to_string(),
                    old_name: format!("{component}.{old_name}"),
                    new_name: Some(format!("{component}.{new_name}")),
                });
            }
            Ok(())
        }

        GraphMutationOp::DeleteSlot {
            file,
            component,
            name,
            policy,
        } => {
            let f = normalize_path(file);
            let mut sites = Vec::new();
            for (cur_file, doc) in &before.documents {
                visit_instances_of(before, cur_file, doc, &f, component, &mut |el, owner| {
                    let has_insert = el.children.iter().any(|c| {
                        matches!(c, ChildNode::Insert { name: n, .. } if n == name)
                            || (name == "children" && !matches!(c, ChildNode::Insert { .. }))
                    });
                    if has_insert {
                        sites.push(ImpactSite {
                            file: cur_file.clone(),
                            component: owner.map(str::to_string),
                            node_id: el.id.clone(),
                            kind: "slotInsert".to_string(),
                            detail: format!("Populates slot `{name}`"),
                        });
                    }
                });
            }
            impact.sites.extend(sites.clone());
            if !sites.is_empty() && *policy == DeletePolicy::RefuseIfUsed {
                return Err(err_with_impact(
                    "pc.slot_in_use",
                    format!("Slot `{component}.{name}` is populated by {} instance(s)", sites.len()),
                    impact.clone(),
                ));
            }
            let is_public = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| err("pc.component_not_found", format!("Component `{component}` not found")))?;
                let Some(ref mut root) = comp.render else {
                    return Err(err("pc.slot_not_found", format!("Component `{component}` has no render tree")));
                };
                if !delete_slot_in_el(root, name) {
                    return Err(err("pc.slot_not_found", format!("Slot `{name}` not found in `{component}`")));
                }
                comp.is_public
            };
            if *policy == DeletePolicy::CascadeDelete {
                let all_files: Vec<String> = staged.documents.keys().cloned().collect();
                for cur_file in all_files {
                    let doc = staged.doc_mut(&cur_file).expect("exists");
                    visit_instances_of_mut(before, &cur_file, doc, &f, component, &mut |el, _| {
                        el.children.retain(|c| {
                            let is_matching_insert =
                                matches!(c, ChildNode::Insert { name: n, .. } if n == name);
                            let is_implicit_children =
                                name == "children" && !matches!(c, ChildNode::Insert { .. });
                            !is_matching_insert && !is_implicit_children
                        });
                    });
                }
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "slot".to_string(),
                    old_name: format!("{component}.{name}"),
                    new_name: None,
                });
            }
            Ok(())
        }

        GraphMutationOp::RenameNamedElement {
            file,
            component,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid element name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            let is_public = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| err("pc.component_not_found", format!("Component `{component}` not found")))?;
                let Some(ref mut root) = comp.render else {
                    return Err(err("pc.node_not_found", format!("Component `{component}` has no render tree")));
                };
                if has_named_node(root, new_name) {
                    return Err(err("pc.name_collision", format!("Element `{new_name}` already exists in `{component}`")));
                }
                if !rename_named_node_in_el(root, old_name, new_name) {
                    return Err(err("pc.node_not_found", format!("Named element `{old_name}` not found in `{component}`")));
                }
                comp.is_public
            };

            // Walk EVERY file and resolve multi-hop `override a.b.c` chains step-by-step so ONLY
            // segments resolving to `(f, component, old_name)` are rewritten!
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_override_paths_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    component,
                    old_name,
                    new_name,
                    impact,
                );
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "namedElement".to_string(),
                    old_name: format!("{component}.{old_name}"),
                    new_name: Some(format!("{component}.{new_name}")),
                });
            }
            Ok(())
        }

        GraphMutationOp::RenameVariant {
            file,
            component,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid variant name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            let (is_group, group_name_opt, is_public) = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| err("pc.component_not_found", format!("Component `{component}` not found")))?;
                if component_has_variant_symbol(comp, new_name) {
                    return Err(err("pc.name_collision", format!("Variant `{new_name}` already exists in `{component}`")));
                }
                let mut found = None;
                for v in &mut comp.variants {
                    match &mut v.kind {
                        VariantKind::Boolean { name, .. } if name == old_name => {
                            *name = new_name.clone();
                            found = Some((false, None));
                            break;
                        }
                        VariantKind::Exclusive { group, states, initial, .. } => {
                            if group == old_name {
                                *group = new_name.clone();
                                found = Some((true, None));
                                break;
                            }
                            if let Some(st) = states.iter_mut().find(|s| *s == old_name) {
                                *st = new_name.clone();
                                if initial == old_name {
                                    *initial = new_name.clone();
                                }
                                found = Some((false, Some(group.clone())));
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let (is_group, grp) = found.ok_or_else(|| {
                    err("pc.variant_not_found", format!("Variant `{old_name}` not found in `{component}`"))
                })?;
                if !is_group {
                    rewrite_internal_variant_refs(comp, old_name, new_name);
                }
                (is_group, grp, comp.is_public)
            };

            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                visit_instances_of_mut(before, &cur_file, doc, &f, component, &mut |el, owner| {
                    let mut touched = false;
                    for (k, v) in &mut el.args {
                        if k == old_name {
                            *k = new_name.clone();
                            touched = true;
                        } else if !is_group {
                            if let Some(ref grp) = group_name_opt {
                                if k == grp {
                                    match v {
                                        Expr::Str(s) | Expr::Keyword(s) if s == old_name => {
                                            *s = new_name.clone();
                                            touched = true;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    for ov in &mut el.overrides {
                        if ov.path.is_empty() {
                            for vn in &mut ov.variants {
                                if vn == old_name {
                                    *vn = new_name.clone();
                                    touched = true;
                                }
                            }
                        }
                    }
                    if touched {
                        impact.sites.push(ImpactSite {
                            file: cur_file.clone(),
                            component: owner.map(str::to_string),
                            node_id: el.id.clone(),
                            kind: "variantArg".to_string(),
                            detail: format!("Renamed variant `{old_name}` -> `{new_name}`"),
                        });
                    }
                });
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "variant".to_string(),
                    old_name: format!("{component}.{old_name}"),
                    new_name: Some(format!("{component}.{new_name}")),
                });
            }
            Ok(())
        }

        GraphMutationOp::DeleteVariant {
            file,
            component,
            name,
            policy,
        } => {
            let f = normalize_path(file);
            let mut caller_sites = Vec::new();
            for (cur_file, doc) in &before.documents {
                visit_instances_of(before, cur_file, doc, &f, component, &mut |el, owner| {
                    if el.args.iter().any(|(k, v)| {
                        k == name || matches!(v, Expr::Str(s) | Expr::Keyword(s) if s == name)
                    }) {
                        caller_sites.push(ImpactSite {
                            file: cur_file.clone(),
                            component: owner.map(str::to_string),
                            node_id: el.id.clone(),
                            kind: "variantArg".to_string(),
                            detail: format!("Uses variant `{name}`"),
                        });
                    }
                });
            }
            impact.sites.extend(caller_sites.clone());
            if !caller_sites.is_empty() && *policy == DeletePolicy::RefuseIfUsed {
                return Err(err_with_impact(
                    "pc.variant_in_use",
                    format!("Variant `{component}.{name}` is used by {} caller(s)", caller_sites.len()),
                    impact.clone(),
                ));
            }
            let is_public = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let comp = doc
                    .components
                    .iter_mut()
                    .find(|c| c.name == *component)
                    .ok_or_else(|| err("pc.component_not_found", format!("Component `{component}` not found")))?;
                let mut removed = false;
                let mut idx_to_remove = None;
                for (i, v) in comp.variants.iter_mut().enumerate() {
                    match &mut v.kind {
                        VariantKind::Boolean { name: vn, .. } if vn == name => {
                            idx_to_remove = Some(i);
                            removed = true;
                            break;
                        }
                        VariantKind::Exclusive { group, states, initial, .. } => {
                            if group == name {
                                idx_to_remove = Some(i);
                                removed = true;
                                break;
                            }
                            if let Some(pos) = states.iter().position(|s| s == name) {
                                if states.len() <= 1 {
                                    idx_to_remove = Some(i);
                                } else {
                                    states.remove(pos);
                                    if initial == name {
                                        *initial = states[0].clone();
                                    }
                                }
                                removed = true;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if !removed {
                    return Err(err("pc.variant_not_found", format!("Variant `{name}` not found in `{component}`")));
                }
                if let Some(i) = idx_to_remove {
                    comp.variants.remove(i);
                }
                if matches!(policy, DeletePolicy::DetachAndInline | DeletePolicy::CascadeDelete) {
                    prune_internal_variant_refs(comp, name);
                }
                comp.is_public
            };
            if matches!(policy, DeletePolicy::DetachAndInline | DeletePolicy::CascadeDelete) {
                let all_files: Vec<String> = staged.documents.keys().cloned().collect();
                for cur_file in all_files {
                    let doc = staged.doc_mut(&cur_file).expect("exists");
                    visit_instances_of_mut(before, &cur_file, doc, &f, component, &mut |el, _| {
                        el.args.retain(|(k, v)| {
                            k != name && !matches!(v, Expr::Str(s) | Expr::Keyword(s) if s == name)
                        });
                    });
                }
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "variant".to_string(),
                    old_name: format!("{component}.{name}"),
                    new_name: None,
                });
            }
            Ok(())
        }

        _ => unreachable!("non-component op routed to apply_component_op"),
    }
}
