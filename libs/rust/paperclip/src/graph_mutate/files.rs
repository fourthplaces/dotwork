use crate::resolver::is_bare_specifier;
use crate::semantic::{normalize_path, PcGraph};

use super::ast_rewrite::collect_file_importers;
use super::detach::{collect_all_tokens_and_mixins, delete_component_inner};
use super::ref_rewrite::{
    collect_used_import_aliases, rewrite_doc_leading_alias,
};
use super::symbols::{delete_mixin_inner, delete_token_inner};
use super::{
    compute_relative_import, err, err_with_impact, is_valid_ident, AnchorRewrite, DeletePolicy,
    ExternalApiImpact, GraphMutationError, GraphMutationOp, ImpactReport, ImpactSite,
};

pub(super) fn apply_file_op(
    before: &PcGraph,
    staged: &mut PcGraph,
    op: &GraphMutationOp,
    impact: &mut ImpactReport,
    external_api: &mut Vec<ExternalApiImpact>,
    anchors: &mut Vec<AnchorRewrite>,
) -> Result<(), GraphMutationError> {
    match op {
        GraphMutationOp::RenameFile { from_file, to_file } => {
            let from = normalize_path(from_file);
            let to = normalize_path(to_file);
            if to.is_empty() || to.contains("..") || !to.ends_with(".pc") {
                return Err(err("pc.invalid_path", format!("Invalid target `.pc` path `{to_file}`")));
            }
            if from == to {
                return Ok(());
            }
            if !staged.documents.contains_key(&from) {
                return Err(err("pc.file_not_found", format!("Source file `{from}` not found")));
            }
            if staged.documents.contains_key(&to) {
                return Err(err("pc.file_exists", format!("Target file `{to}` already exists")));
            }
            let mut moved_doc = std::sync::Arc::unwrap_or_clone(
                staged.documents.remove(&from).expect("checked"),
            );
            // Recompute outgoing relative imports inside the moved file itself; preserve bare
            // package specifiers (e.g. `@mothership/kit/buttons`) intact!
            for imp in &mut moved_doc.imports {
                if is_bare_specifier(&imp.path) {
                    let resolved = before.resolve_import_path(&from, imp);
                    staged
                        .resolved_imports
                        .insert((to.clone(), imp.namespace.clone()), resolved);
                    if let Some(target_info) = before
                        .resolved_import_targets
                        .get(&(from.clone(), imp.namespace.clone()))
                    {
                        staged
                            .resolved_import_targets
                            .insert((to.clone(), imp.namespace.clone()), target_info.clone());
                    }
                    continue;
                }
                let resolved = before.resolve_import_path(&from, imp);
                let target = if resolved == from { &to } else { &resolved };
                imp.path = compute_relative_import(&to, target);
                staged
                    .resolved_imports
                    .insert((to.clone(), imp.namespace.clone()), target.clone());
            }
            // Recompute incoming relative imports in all other files
            let other_paths: Vec<String> = staged.documents.keys().cloned().collect();
            for other in other_paths {
                let mut updated_ns = Vec::new();
                {
                    let doc = staged.doc_mut(&other).expect("exists");
                    for imp in &mut doc.imports {
                        if is_bare_specifier(&imp.path) {
                            continue;
                        }
                        let resolved = before.resolve_import_path(&other, imp);
                        if resolved == from {
                            imp.path = compute_relative_import(&other, &to);
                            updated_ns.push(imp.namespace.clone());
                            impact.sites.push(ImpactSite {
                                file: other.clone(),
                                component: None,
                                node_id: imp.id.clone(),
                                kind: "import".to_string(),
                                detail: format!("Updated import `{}` -> `{}`", imp.namespace, imp.path),
                            });
                        }
                    }
                }
                for ns in updated_ns {
                    staged
                        .resolved_imports
                        .insert((other.clone(), ns), to.clone());
                }
            }
            staged
                .documents
                .insert(to.clone(), std::sync::Arc::new(moved_doc));
            if staged.entry == from {
                staged.entry = to.clone();
            }
            anchors.push(AnchorRewrite {
                old_file: from,
                new_file: to,
                old_component: None,
                new_component: None,
            });
            Ok(())
        }

        GraphMutationOp::DeleteFile { file, policy } => {
            let target = normalize_path(file);
            if !staged.documents.contains_key(&target) {
                return Err(err("pc.file_not_found", format!("File `{target}` not found")));
            }
            if staged.documents.len() <= 1 {
                return Err(err(
                    "pc.last_file",
                    format!("Cannot delete `{target}`: workspace must keep at least one file"),
                ));
            }
            let importers = collect_file_importers(before, &target);
            for site in &importers {
                impact.sites.push(site.clone());
            }
            if !importers.is_empty() && *policy == DeletePolicy::RefuseIfUsed {
                return Err(err_with_impact(
                    "pc.file_in_use",
                    format!("File `{target}` is imported by {} location(s)", importers.len()),
                    impact.clone(),
                ));
            }
            match policy {
                DeletePolicy::DetachAndInline => {
                    // First detach all components, then inline all tokens & mixins (including nested namespaces!)
                    let target_doc = staged.documents.get(&target).expect("exists").clone();
                    for comp in &target_doc.components {
                        let _ = delete_component_inner(
                            before,
                            staged,
                            &target,
                            &comp.name,
                            DeletePolicy::DetachAndInline,
                            impact,
                            external_api,
                        );
                    }
                    let mut ns_tokens: Vec<(Vec<String>, String)> = Vec::new();
                    let mut ns_mixins: Vec<(Vec<String>, String)> = Vec::new();
                    collect_all_tokens_and_mixins(&target_doc, &mut ns_tokens, &mut ns_mixins);
                    for (ns_path, tok_name) in ns_tokens {
                        let _ = delete_token_inner(
                            staged,
                            &target,
                            &ns_path,
                            &tok_name,
                            DeletePolicy::DetachAndInline,
                            impact,
                        );
                    }
                    for (ns_path, mix_name) in ns_mixins {
                        let _ = delete_mixin_inner(
                            staged,
                            &target,
                            &ns_path,
                            &mix_name,
                            DeletePolicy::DetachAndInline,
                            impact,
                        );
                    }
                    // Strip imports pointing to `target`
                    let other_paths: Vec<String> = staged.documents.keys().cloned().collect();
                    for other in other_paths {
                        if other == target {
                            continue;
                        }
                        if let Some(doc) = staged.doc_mut(&other) {
                            doc.imports.retain(|imp| before.resolve_import_path(&other, imp) != target);
                        }
                    }
                    staged.documents.remove(&target);
                }
                DeletePolicy::CascadeDelete => {
                    let target_doc = staged.documents.get(&target).expect("exists").clone();
                    for comp in &target_doc.components {
                        let _ = delete_component_inner(
                            before,
                            staged,
                            &target,
                            &comp.name,
                            DeletePolicy::CascadeDelete,
                            impact,
                            external_api,
                        );
                    }
                    let other_paths: Vec<String> = staged.documents.keys().cloned().collect();
                    for other in other_paths {
                        if other == target {
                            continue;
                        }
                        if let Some(doc) = staged.doc_mut(&other) {
                            doc.imports.retain(|imp| before.resolve_import_path(&other, imp) != target);
                        }
                    }
                    staged.documents.remove(&target);
                }
                DeletePolicy::LeaveBrokenRef | DeletePolicy::RefuseIfUsed => {
                    staged.documents.remove(&target);
                }
            }
            if staged.entry == target {
                if let Some(next_entry) = staged.documents.keys().next().cloned() {
                    staged.entry = next_entry;
                }
            }
            Ok(())
        }

        GraphMutationOp::RenameImportAlias {
            file,
            old_alias,
            new_alias,
        } => {
            let f = normalize_path(file);
            if !is_valid_ident(new_alias) {
                return Err(err("pc.invalid_ident", format!("Invalid import alias `{new_alias}`")));
            }
            let doc = staged
                .doc_mut(&f)
                .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
            if old_alias == new_alias {
                return Ok(());
            }
            if !doc.imports.iter().any(|i| i.namespace == *old_alias) {
                return Err(err(
                    "pc.import_not_found",
                    format!("Import alias `{old_alias}` not found in `{f}`"),
                ));
            }
            if doc.imports.iter().any(|i| i.namespace == *new_alias)
                || doc.namespaces.iter().any(|n| n.name == *new_alias)
            {
                return Err(err(
                    "pc.name_collision",
                    format!("Alias `{new_alias}` already exists in `{f}`"),
                ));
            }
            for imp in &mut doc.imports {
                if imp.namespace == *old_alias {
                    imp.namespace = new_alias.clone();
                }
            }
            rewrite_doc_leading_alias(doc, old_alias, new_alias, &f, impact);
            Ok(())
        }

        GraphMutationOp::PruneUnusedImports { file } => {
            let f = normalize_path(file);
            let doc = staged
                .doc_mut(&f)
                .ok_or_else(|| err("pc.file_not_found", format!("File `{f}` not found")))?;
            let used = collect_used_import_aliases(doc);
            doc.imports.retain(|imp| {
                let keep = used.contains(&imp.namespace);
                if !keep {
                    impact.sites.push(ImpactSite {
                        file: f.clone(),
                        component: None,
                        node_id: imp.id.clone(),
                        kind: "import".to_string(),
                        detail: format!("Pruned unused import `{}`", imp.namespace),
                    });
                }
                keep
            });
            Ok(())
        }

        _ => unreachable!("non-file op routed to apply_file_op"),
    }
}
