use crate::ast::*;
use crate::semantic::{normalize_path, PcGraph};

use super::ast_rewrite::{
    get_ns_children_mut, get_ns_doc_variants_mut, get_ns_styles_mut, get_ns_tokens_mut,
    get_ns_transitions_mut, get_ns_triggers_mut, join_ns,
};
use super::ref_rewrite::{
    collect_mixin_usages, collect_token_usages, get_ns_types, get_ns_types_mut,
    inline_mixin_in_doc, inline_token_in_doc, rewrite_doc_variant_refs_in_doc,
    rewrite_mixin_refs_in_doc, rewrite_namespace_refs_in_doc, rewrite_token_refs_in_doc,
    rewrite_transition_refs_in_doc, rewrite_trigger_refs_in_doc, rewrite_type_refs_in_doc,
};
use super::{
    err, err_with_impact, is_valid_ident, AnchorRewrite, DeletePolicy, ExternalApiImpact,
    GraphMutationError, GraphMutationOp, ImpactReport,
};

pub(super) fn apply_symbol_op(
    before: &PcGraph,
    staged: &mut PcGraph,
    op: &GraphMutationOp,
    impact: &mut ImpactReport,
    external_api: &mut Vec<ExternalApiImpact>,
    _anchors: &mut Vec<AnchorRewrite>,
) -> Result<(), GraphMutationError> {
    match op {
        GraphMutationOp::RenameDocVariant {
            file,
            namespace_path,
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
            {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let variants = get_ns_doc_variants_mut(doc, namespace_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Namespace path not found"))?;
                if variants.iter().any(|v| v.name == *new_name) {
                    return Err(err("pc.name_collision", format!("Doc variant `{new_name}` already exists")));
                }
                let dv = variants
                    .iter_mut()
                    .find(|v| v.name == *old_name)
                    .ok_or_else(|| err("pc.variant_not_found", format!("Doc variant `{old_name}` not found")))?;
                dv.name = new_name.clone();
            }
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_doc_variant_refs_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    namespace_path,
                    old_name,
                    new_name,
                    impact,
                );
            }
            Ok(())
        }

        GraphMutationOp::RenameTrigger {
            file,
            namespace_path,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid trigger name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let triggers = get_ns_triggers_mut(doc, namespace_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Namespace path not found"))?;
                if triggers.iter().any(|t| t.name == *new_name) {
                    return Err(err("pc.name_collision", format!("Trigger `{new_name}` already exists")));
                }
                let tr = triggers
                    .iter_mut()
                    .find(|t| t.name == *old_name)
                    .ok_or_else(|| err("pc.trigger_not_found", format!("Trigger `{old_name}` not found")))?;
                tr.name = new_name.clone();
            }
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_trigger_refs_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    namespace_path,
                    old_name,
                    new_name,
                    impact,
                );
            }
            Ok(())
        }

        GraphMutationOp::RenameNamedTransition {
            file,
            namespace_path,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid transition name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let transitions = get_ns_transitions_mut(doc, namespace_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Namespace path not found"))?;
                if transitions.iter().any(|t| t.name == *new_name) {
                    return Err(err("pc.name_collision", format!("Transition `{new_name}` already exists")));
                }
                let tr = transitions
                    .iter_mut()
                    .find(|t| t.name == *old_name)
                    .ok_or_else(|| err("pc.transition_not_found", format!("Transition `{old_name}` not found")))?;
                tr.name = new_name.clone();
            }
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_transition_refs_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    namespace_path,
                    old_name,
                    new_name,
                    impact,
                );
            }
            Ok(())
        }

        GraphMutationOp::RenameToken {
            file,
            namespace_path,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid token name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            let is_public = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let tokens = get_ns_tokens_mut(doc, namespace_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Namespace path not found"))?;
                if tokens.iter().any(|t| t.name == *new_name) {
                    return Err(err("pc.name_collision", format!("Token `{new_name}` already exists")));
                }
                let tok = tokens
                    .iter_mut()
                    .find(|t| t.name == *old_name)
                    .ok_or_else(|| err("pc.token_not_found", format!("Token `{old_name}` not found")))?;
                tok.name = new_name.clone();
                tok.is_public
            };
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_token_refs_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    namespace_path,
                    old_name,
                    new_name,
                    impact,
                );
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "token".to_string(),
                    old_name: join_ns(namespace_path, old_name),
                    new_name: Some(join_ns(namespace_path, new_name)),
                });
            }
            Ok(())
        }

        GraphMutationOp::DeleteToken {
            file,
            namespace_path,
            name,
            policy,
        } => {
            let f = normalize_path(file);
            delete_token_inner(staged, &f, namespace_path, name, *policy, impact)
        }

        GraphMutationOp::RenameNamespace {
            file,
            parent_path,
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
            {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                if parent_path.is_empty() && doc.imports.iter().any(|i| i.namespace == *new_name) {
                    return Err(err(
                        "pc.name_collision",
                        format!("Namespace `{new_name}` collides with an import alias in `{f}`"),
                    ));
                }
                let nss = get_ns_children_mut(doc, parent_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Parent namespace not found"))?;
                if nss.iter().any(|n| n.name == *new_name) {
                    return Err(err("pc.name_collision", format!("Namespace `{new_name}` already exists")));
                }
                let ns = nss
                    .iter_mut()
                    .find(|n| n.name == *old_name)
                    .ok_or_else(|| err("pc.namespace_not_found", format!("Namespace `{old_name}` not found")))?;
                ns.name = new_name.clone();
            }
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_namespace_refs_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    parent_path,
                    old_name,
                    new_name,
                    impact,
                );
            }
            Ok(())
        }

        GraphMutationOp::RenameMixin {
            file,
            namespace_path,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid mixin name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let styles = get_ns_styles_mut(doc, namespace_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Namespace path not found"))?;
                if styles.iter().any(|s| s.name.as_deref() == Some(new_name.as_str())) {
                    return Err(err("pc.name_collision", format!("Mixin `{new_name}` already exists")));
                }
                let st = styles
                    .iter_mut()
                    .find(|s| s.name.as_deref() == Some(old_name.as_str()))
                    .ok_or_else(|| err("pc.mixin_not_found", format!("Mixin `{old_name}` not found")))?;
                st.name = Some(new_name.clone());
            }
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_mixin_refs_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    namespace_path,
                    old_name,
                    new_name,
                    impact,
                );
            }
            Ok(())
        }

        GraphMutationOp::DeleteMixin {
            file,
            namespace_path,
            name,
            policy,
        } => {
            let f = normalize_path(file);
            delete_mixin_inner(staged, &f, namespace_path, name, *policy, impact)
        }

        GraphMutationOp::RenameType {
            file,
            namespace_path,
            old_name,
            new_name,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_name) {
                return Err(err("pc.invalid_ident", format!("Invalid type name `{new_name}`")));
            }
            if old_name == new_name {
                return Ok(());
            }
            let is_public = {
                let doc = staged
                    .doc_mut(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let types = get_ns_types_mut(doc, namespace_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Namespace path not found"))?;
                if types.iter().any(|t| t.name == *new_name) {
                    return Err(err(
                        "pc.name_collision",
                        format!("Type `{new_name}` already exists"),
                    ));
                }
                let td = types
                    .iter_mut()
                    .find(|t| t.name == *old_name)
                    .ok_or_else(|| err("pc.type_not_found", format!("Type `{old_name}` not found")))?;
                td.name = new_name.clone();
                td.is_public
            };
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in all_files {
                let doc = staged.doc_mut(&cur_file).expect("exists");
                rewrite_type_refs_in_doc(
                    before,
                    &cur_file,
                    doc,
                    &f,
                    namespace_path,
                    old_name,
                    Some(new_name),
                    None,
                    impact,
                );
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "type".to_string(),
                    old_name: join_ns(namespace_path, old_name),
                    new_name: Some(join_ns(namespace_path, new_name)),
                });
            }
            Ok(())
        }

        GraphMutationOp::DeleteType {
            file,
            namespace_path,
            name,
            policy,
        } => {
            let f = normalize_path(file);
            let (removed_ty, is_public) = {
                let doc = staged
                    .documents
                    .get(&f)
                    .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
                let types = get_ns_types(doc, namespace_path)
                    .ok_or_else(|| err("pc.namespace_not_found", "Namespace path not found"))?;
                let td = types
                    .iter()
                    .find(|t| t.name == *name)
                    .ok_or_else(|| err("pc.type_not_found", format!("Type `{name}` not found")))?;
                (td.ty.clone(), td.is_public)
            };

            let mut ref_sites = Vec::new();
            let all_files: Vec<String> = staged.documents.keys().cloned().collect();
            for cur_file in &all_files {
                let mut probe_doc = (**staged.documents.get(cur_file).expect("exists")).clone();
                let mut probe_impact = ImpactReport::default();
                rewrite_type_refs_in_doc(
                    before,
                    cur_file,
                    &mut probe_doc,
                    &f,
                    namespace_path,
                    name,
                    None,
                    None,
                    &mut probe_impact,
                );
                ref_sites.extend(probe_impact.sites);
            }
            impact.sites.extend(ref_sites.clone());
            if !ref_sites.is_empty() && *policy == DeletePolicy::RefuseIfUsed {
                return Err(err_with_impact(
                    "pc.type_in_use",
                    format!("Type `{name}` is referenced {} time(s)", ref_sites.len()),
                    impact.clone(),
                ));
            }
            if *policy == DeletePolicy::DetachAndInline {
                for cur_file in &all_files {
                    let doc = staged.doc_mut(cur_file).expect("exists");
                    let mut dummy_impact = ImpactReport::default();
                    rewrite_type_refs_in_doc(
                        before,
                        cur_file,
                        doc,
                        &f,
                        namespace_path,
                        name,
                        None,
                        Some(&removed_ty),
                        &mut dummy_impact,
                    );
                }
            }
            if let Some(doc) = staged.doc_mut(&f) {
                if let Some(types) = get_ns_types_mut(doc, namespace_path) {
                    types.retain(|t| t.name != *name);
                }
            }
            if is_public {
                external_api.push(ExternalApiImpact {
                    file: f,
                    symbol_kind: "type".to_string(),
                    old_name: join_ns(namespace_path, name),
                    new_name: None,
                });
            }
            Ok(())
        }
        _ => unreachable!("non-symbol op routed to apply_symbol_op"),
    }
}

pub(super) fn delete_token_inner(
    staged: &mut PcGraph,
    file: &str,
    ns_path: &[String],
    name: &str,
    policy: DeletePolicy,
    impact: &mut ImpactReport,
) -> Result<(), GraphMutationError> {
    let snap = staged.clone();
    // Resolve token value before deleting
    let resolved_value = {
        let mut full = ns_path.to_vec();
        full.push(name.to_string());
        let tok_ref = RefPath { segments: full };
        let Some((_, tok)) = snap.resolve_token(file, &tok_ref) else {
            return Err(err(
                "pc.token_not_found",
                format!("Token `{}` not found in `{file}`", join_ns(ns_path, name)),
            ));
        };
        snap.resolve_expr(file, &tok.value)
    };

    let usages = collect_token_usages(&snap, file, ns_path, name);
    impact.sites.extend(usages.clone());
    if !usages.is_empty() && policy == DeletePolicy::RefuseIfUsed {
        return Err(err_with_impact(
            "pc.token_in_use",
            format!("Token `{}` is referenced {} time(s)", join_ns(ns_path, name), usages.len()),
            impact.clone(),
        ));
    }

    if matches!(policy, DeletePolicy::DetachAndInline | DeletePolicy::CascadeDelete) {
        let all_files: Vec<String> = staged.documents.keys().cloned().collect();
        for cur_file in all_files {
            let doc = staged.doc_mut(&cur_file).expect("exists");
            inline_token_in_doc(&snap, &cur_file, doc, file, ns_path, name, &resolved_value);
        }
    }

    let doc = staged.doc_mut(file).expect("exists");
    let tokens = get_ns_tokens_mut(doc, ns_path).expect("checked");
    tokens.retain(|t| t.name != name);
    Ok(())
}

pub(super) fn delete_mixin_inner(
    staged: &mut PcGraph,
    file: &str,
    ns_path: &[String],
    name: &str,
    policy: DeletePolicy,
    impact: &mut ImpactReport,
) -> Result<(), GraphMutationError> {
    let snap = staged.clone();
    let mixin = {
        let mut full = ns_path.to_vec();
        full.push(name.to_string());
        let path = RefPath { segments: full };
        let Some((_, st)) = snap.resolve_style_mixin(file, &path) else {
            return Err(err(
                "pc.mixin_not_found",
                format!("Mixin `{}` not found in `{file}`", join_ns(ns_path, name)),
            ));
        };
        st.clone()
    };

    let usages = collect_mixin_usages(&snap, file, ns_path, name);
    impact.sites.extend(usages.clone());
    if !usages.is_empty() && policy == DeletePolicy::RefuseIfUsed {
        return Err(err_with_impact(
            "pc.mixin_in_use",
            format!("Mixin `{}` is extended {} time(s)", join_ns(ns_path, name), usages.len()),
            impact.clone(),
        ));
    }

    if matches!(policy, DeletePolicy::DetachAndInline | DeletePolicy::CascadeDelete) {
        let all_files: Vec<String> = staged.documents.keys().cloned().collect();
        for cur_file in all_files {
            let doc = staged.doc_mut(&cur_file).expect("exists");
            inline_mixin_in_doc(
                &snap,
                &cur_file,
                doc,
                file,
                ns_path,
                name,
                &mixin,
                policy == DeletePolicy::DetachAndInline,
            );
        }
    }

    let doc = staged.doc_mut(file).expect("exists");
    let styles = get_ns_styles_mut(doc, ns_path).expect("checked");
    styles.retain(|s| s.name.as_deref() != Some(name));
    Ok(())
}

// ═════════════════════════════════════════════════════════════════════════════
// Resolution, Traversal & Rewrite Helpers
// ═════════════════════════════════════════════════════════════════════════════

