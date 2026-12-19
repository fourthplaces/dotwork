//! Cross-file Paperclip (`PcGraph`) AST refactoring engine.
//!
//! Operates atomically over an entire multi-file [`PcGraph`] so renaming, moving, or deleting
//! any file, import alias, component, prop, slot, named override target, variant, doc variant,
//! trigger, transition, token, namespace, or style mixin cleanly updates every referencing `.pc`
//! document across the project — with exact multi-file algebraic [`GraphInverse`] undo and zero
//! partial mutations on error.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::resolver::is_bare_specifier;
use crate::semantic::{normalize_path, resolve_relative_path, PcGraph};

/// Deletion / visibility-narrowing policy when cross-file or same-file usages exist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeletePolicy {
    /// Refuse the operation with a structured [`ImpactReport`] if any usages exist.
    #[default]
    RefuseIfUsed,
    /// Bake/inline the deleted symbol into every caller so visuals & styles do not break
    /// (detach component instances with slots/overrides applied, inline resolved token values,
    /// inline style mixin declarations, strip unused caller props/variants).
    DetachAndInline,
    /// Delete only the definition, leaving caller references intact so validation surfaces
    /// unresolved-symbol diagnostics + quick-fixes without destroying caller UI.
    LeaveBrokenRef,
    /// Delete the definition AND every referencing instance/insert/arg (explicit confirmation).
    CascadeDelete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactSite {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    pub node_id: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactReport {
    pub sites: Vec<ImpactSite>,
}

impl ImpactReport {
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    pub fn len(&self) -> usize {
        self.sites.len()
    }
}

/// Public `.pc` interface change that affects external `.tsx` / `.css` consumers outside `PcGraph`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalApiImpact {
    pub file: String,
    pub symbol_kind: String,
    pub old_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_name: Option<String>,
}

/// Room / discussion anchor rewrite emitted alongside a graph mutation so comment pins survive
/// file moves and component renames instead of being orphaned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorRewrite {
    pub old_file: String,
    pub new_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_component: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_component: Option<String>,
}

/// Exact multi-file inverse delta restoring every touched/added/removed document and `entry`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphInverse {
    pub prev_entry: String,
    /// Previous serialized source (or `None` if file did not exist before the op) for every file
    /// touched, added, or removed.
    pub prev_files: BTreeMap<String, Option<Document>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphMutationOutcome {
    pub changed_files: Vec<String>,
    pub added_files: Vec<String>,
    pub removed_files: Vec<String>,
    pub impact: ImpactReport,
    pub external_api_impacts: Vec<ExternalApiImpact>,
    pub anchor_rewrites: Vec<AnchorRewrite>,
    pub inverse: GraphInverse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphMutationError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact: Option<ImpactReport>,
}

impl std::fmt::Display for GraphMutationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for GraphMutationError {}

fn err(code: &str, message: impl Into<String>) -> GraphMutationError {
    GraphMutationError {
        code: code.to_string(),
        message: message.into(),
        impact: None,
    }
}

fn err_with_impact(code: &str, message: impl Into<String>, impact: ImpactReport) -> GraphMutationError {
    GraphMutationError {
        code: code.to_string(),
        message: message.into(),
        impact: Some(impact),
    }
}

/// Complete cross-file graph refactoring operations across all `.pc` symbol kinds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum GraphMutationOp {
    // ── Category A: Files & Imports ────────────────────────────────────────
    RenameFile {
        #[serde(alias = "fromFile")]
        from_file: String,
        #[serde(alias = "toFile")]
        to_file: String,
    },
    DeleteFile {
        file: String,
        #[serde(default)]
        policy: DeletePolicy,
    },
    RenameImportAlias {
        file: String,
        #[serde(alias = "oldAlias")]
        old_alias: String,
        #[serde(alias = "newAlias")]
        new_alias: String,
    },
    PruneUnusedImports {
        file: String,
    },

    // ── Category B: Components ─────────────────────────────────────────────
    RenameComponent {
        file: String,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    DeleteComponent {
        file: String,
        name: String,
        #[serde(default)]
        policy: DeletePolicy,
    },
    MoveComponent {
        #[serde(alias = "fromFile")]
        from_file: String,
        #[serde(alias = "toFile")]
        to_file: String,
        name: String,
    },
    SetComponentVisibility {
        file: String,
        name: String,
        #[serde(alias = "isPublic")]
        is_public: bool,
        #[serde(default)]
        policy: DeletePolicy,
    },

    // ── Category C: Props & Prop Namespaces ────────────────────────────────
    RenameProp {
        file: String,
        component: String,
        #[serde(default)]
        namespace: Option<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    DeleteProp {
        file: String,
        component: String,
        #[serde(default)]
        namespace: Option<String>,
        name: String,
        #[serde(default)]
        policy: DeletePolicy,
    },
    RenamePropNamespace {
        file: String,
        component: String,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },

    // ── Category D: Slots & Inserts ────────────────────────────────────────
    RenameSlot {
        file: String,
        component: String,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    DeleteSlot {
        file: String,
        component: String,
        name: String,
        #[serde(default)]
        policy: DeletePolicy,
    },

    // ── Category E: Named Elements & Multi-Hop Overrides ───────────────────
    RenameNamedElement {
        file: String,
        component: String,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },

    // ── Category F: Variants, Doc Variants, Triggers & Transitions ─────────
    RenameVariant {
        file: String,
        component: String,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    DeleteVariant {
        file: String,
        component: String,
        name: String,
        #[serde(default)]
        policy: DeletePolicy,
    },
    RenameDocVariant {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    RenameTrigger {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    RenameNamedTransition {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },

    // ── Category G: Tokens, Namespaces & Style Mixins ──────────────────────
    RenameToken {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    DeleteToken {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        name: String,
        #[serde(default)]
        policy: DeletePolicy,
    },
    RenameNamespace {
        file: String,
        #[serde(default, alias = "parentPath")]
        parent_path: Vec<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    RenameMixin {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    DeleteMixin {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        name: String,
        #[serde(default)]
        policy: DeletePolicy,
    },
    /// Rename a local or `public type` declaration and rewrite all `TypeExpr::Named` references
    /// across the multi-file graph.
    RenameType {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        #[serde(alias = "oldName")]
        old_name: String,
        #[serde(alias = "newName")]
        new_name: String,
    },
    /// Delete a local or `public type` declaration with policy (`RefuseIfUsed`, `DetachAndInline`,
    /// `LeaveBrokenRef`).
    DeleteType {
        file: String,
        #[serde(default, alias = "namespacePath")]
        namespace_path: Vec<String>,
        name: String,
        #[serde(default)]
        policy: DeletePolicy,
    },
}

impl GraphMutationOp {
    /// Target file primarily owning the symbol being refactored.
    pub fn primary_file(&self) -> String {
        match self {
            GraphMutationOp::RenameFile { from_file, .. } => normalize_path(from_file),
            GraphMutationOp::MoveComponent { from_file, .. } => normalize_path(from_file),
            GraphMutationOp::DeleteFile { file, .. }
            | GraphMutationOp::RenameImportAlias { file, .. }
            | GraphMutationOp::PruneUnusedImports { file }
            | GraphMutationOp::RenameComponent { file, .. }
            | GraphMutationOp::DeleteComponent { file, .. }
            | GraphMutationOp::SetComponentVisibility { file, .. }
            | GraphMutationOp::RenameProp { file, .. }
            | GraphMutationOp::DeleteProp { file, .. }
            | GraphMutationOp::RenamePropNamespace { file, .. }
            | GraphMutationOp::RenameSlot { file, .. }
            | GraphMutationOp::DeleteSlot { file, .. }
            | GraphMutationOp::RenameNamedElement { file, .. }
            | GraphMutationOp::RenameVariant { file, .. }
            | GraphMutationOp::DeleteVariant { file, .. }
            | GraphMutationOp::RenameDocVariant { file, .. }
            | GraphMutationOp::RenameTrigger { file, .. }
            | GraphMutationOp::RenameNamedTransition { file, .. }
            | GraphMutationOp::RenameToken { file, .. }
            | GraphMutationOp::DeleteToken { file, .. }
            | GraphMutationOp::RenameNamespace { file, .. }
            | GraphMutationOp::RenameMixin { file, .. }
            | GraphMutationOp::DeleteMixin { file, .. }
            | GraphMutationOp::RenameType { file, .. }
            | GraphMutationOp::DeleteType { file, .. } => normalize_path(file),
        }
    }
}

/// Apply an exact [`GraphInverse`] back onto `graph`, returning the inverse to redo.
pub fn apply_graph_inverse(graph: &mut PcGraph, inverse: &GraphInverse) -> GraphInverse {
    let mut redo_files = BTreeMap::new();
    let redo_entry = graph.entry.clone();
    for (path, prev_opt) in &inverse.prev_files {
        let current = graph.documents.get(path).map(|d| (**d).clone());
        redo_files.insert(path.clone(), current);
        match prev_opt {
            Some(doc) => {
                graph
                    .documents
                    .insert(path.clone(), std::sync::Arc::new(doc.clone()));
            }
            None => {
                graph.documents.remove(path);
            }
        }
    }
    graph.entry = inverse.prev_entry.clone();
    graph.invalidate_derived();
    GraphInverse {
        prev_entry: redo_entry,
        prev_files: redo_files,
    }
}

/// Apply a [`GraphMutationOp`] atomically to `graph`.
///
/// Executes on a cloned staging copy of `graph` and validates acyclicity before swapping back,
/// guaranteeing **all-or-nothing atomicity**: any error leaves `graph` 100% untouched.
pub fn apply_graph_op(
    graph: &mut PcGraph,
    op: &GraphMutationOp,
) -> Result<GraphMutationOutcome, GraphMutationError> {
    let before = graph.clone();
    let mut staged = graph.clone();
    let mut impact = ImpactReport::default();
    let mut external_api_impacts = Vec::new();
    let mut anchor_rewrites = Vec::new();

    apply_graph_op_inner(
        &before,
        &mut staged,
        op,
        &mut impact,
        &mut external_api_impacts,
        &mut anchor_rewrites,
    )?;

    // Invariant: No graph mutation may ever introduce an import cycle.
    check_acyclic(&staged)?;

    // Compute exact minimal diff between `before` and `staged` for `GraphInverse` + outcomes.
    let mut all_paths: BTreeSet<String> = BTreeSet::new();
    all_paths.extend(before.documents.keys().cloned());
    all_paths.extend(staged.documents.keys().cloned());

    let mut changed_files = Vec::new();
    let mut added_files = Vec::new();
    let mut removed_files = Vec::new();
    let mut prev_files: BTreeMap<String, Option<Document>> = BTreeMap::new();

    for path in all_paths {
        match (before.documents.get(&path), staged.documents.get(&path)) {
            (Some(b), Some(s)) if !std::sync::Arc::ptr_eq(b, s) && b != s => {
                if before.is_read_only_file(&path) {
                    let pkg = before
                        .file_packages
                        .get(&path)
                        .map(|p| p.name.as_str())
                        .unwrap_or("external package");
                    return Err(err(
                        "pc.readonly_package",
                        format!("Cannot modify `{path}`: belongs to read-only package `{pkg}`."),
                    ));
                }
                changed_files.push(path.clone());
                prev_files.insert(path, Some((**b).clone()));
            }
            (None, Some(_)) => {
                added_files.push(path.clone());
                prev_files.insert(path, None);
            }
            (Some(b), None) => {
                if before.is_read_only_file(&path) {
                    let pkg = before
                        .file_packages
                        .get(&path)
                        .map(|p| p.name.as_str())
                        .unwrap_or("external package");
                    return Err(err(
                        "pc.readonly_package",
                        format!("Cannot delete or move `{path}`: belongs to read-only package `{pkg}`."),
                    ));
                }
                removed_files.push(path.clone());
                prev_files.insert(path, Some((**b).clone()));
            }
            _ => {}
        }
    }

    let inverse = GraphInverse {
        prev_entry: before.entry,
        prev_files,
    };

    *graph = staged;

    Ok(GraphMutationOutcome {
        changed_files,
        added_files,
        removed_files,
        impact,
        external_api_impacts,
        anchor_rewrites,
        inverse,
    })
}

/// Compute the cleanest relative import path from `from_file` to `to_file` (e.g. `./tokens.pc`,
/// `../shared/tokens.pc`).
pub fn compute_relative_import(from_file: &str, to_file: &str) -> String {
    let from_norm = normalize_path(from_file);
    let to_norm = normalize_path(to_file);
    let from_parts: Vec<&str> = from_norm
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let to_parts: Vec<&str> = to_norm
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let from_dir = if from_parts.len() > 1 {
        &from_parts[..from_parts.len() - 1]
    } else {
        &[][..]
    };
    let mut common = 0usize;
    while common < from_dir.len()
        && common + 1 < to_parts.len()
        && from_dir[common] == to_parts[common]
    {
        common += 1;
    }
    let ups = from_dir.len() - common;
    let mut segs: Vec<String> = Vec::new();
    if ups == 0 {
        segs.push(".".to_string());
    } else {
        for _ in 0..ups {
            segs.push("..".to_string());
        }
    }
    for part in &to_parts[common..] {
        segs.push((*part).to_string());
    }
    segs.join("/")
}

/// Verify that `graph.documents` contains no import cycles.
pub fn check_acyclic(graph: &PcGraph) -> Result<(), GraphMutationError> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Color {
        White,
        Gray,
        Black,
    }
    let mut colors: BTreeMap<String, Color> = graph
        .documents
        .keys()
        .map(|k| (k.clone(), Color::White))
        .collect();

    fn dfs(
        node: &str,
        graph: &PcGraph,
        colors: &mut BTreeMap<String, Color>,
        stack: &mut Vec<String>,
    ) -> Result<(), GraphMutationError> {
        colors.insert(node.to_string(), Color::Gray);
        stack.push(node.to_string());
        if let Some(doc) = graph.documents.get(node) {
            for imp in &doc.imports {
                let target = graph.resolve_import_path(node, imp);
                if !graph.documents.contains_key(&target) {
                    continue;
                }
                match colors.get(&target).copied().unwrap_or(Color::White) {
                    Color::Gray => {
                        let start_idx = stack.iter().position(|s| s == &target).unwrap_or(0);
                        let mut cycle: Vec<String> = stack[start_idx..].to_vec();
                        cycle.push(target);
                        return Err(err(
                            "pc.circular_import",
                            format!("Operation would introduce a circular import: {}", cycle.join(" -> ")),
                        ));
                    }
                    Color::White => dfs(&target, graph, colors, stack)?,
                    Color::Black => {}
                }
            }
        }
        stack.pop();
        colors.insert(node.to_string(), Color::Black);
        Ok(())
    }

    let keys: Vec<String> = graph.documents.keys().cloned().collect();
    let mut stack = Vec::new();
    for k in keys {
        if colors.get(&k).copied() == Some(Color::White) {
            dfs(&k, graph, &mut colors, &mut stack)?;
        }
    }
    Ok(())
}

fn is_valid_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_valid_component_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase() && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn sanitize_alias_stem(file_path: &str) -> String {
    let stem = file_path
        .rsplit('/')
        .next()
        .unwrap_or("mod")
        .strip_suffix(".pc")
        .unwrap_or(file_path);
    let mut out = String::new();
    for (i, ch) in stem.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' {
            out.push('_');
        }
    }
    if out.is_empty() {
        "imported".to_string()
    } else {
        out
    }
}

fn ensure_import_for(doc: &mut Document, from_file: &str, target_file: &str) -> String {
    ensure_import_for_with_spec(doc, from_file, target_file, None, None)
}

fn ensure_import_for_with_spec(
    doc: &mut Document,
    from_file: &str,
    target_file: &str,
    bare_spec: Option<&str>,
    graph: Option<&PcGraph>,
) -> String {
    let target_norm = normalize_path(target_file);
    for imp in &doc.imports {
        let resolved = graph
            .map(|g| g.resolve_import_path(from_file, imp))
            .unwrap_or_else(|| normalize_path(&resolve_relative_path(from_file, &imp.path)));
        if resolved == target_norm {
            return imp.namespace.clone();
        }
    }
    let used: BTreeSet<String> = doc
        .imports
        .iter()
        .map(|i| i.namespace.clone())
        .chain(doc.namespaces.iter().map(|n| n.name.clone()))
        .collect();
    let base = sanitize_alias_stem(&target_norm);
    let mut candidate = base.clone();
    let mut idx = 2usize;
    while used.contains(&candidate) {
        candidate = format!("{base}_{idx}");
        idx += 1;
    }
    let import_path = bare_spec
        .filter(|s| is_bare_specifier(s))
        .map(str::to_string)
        .unwrap_or_else(|| compute_relative_import(from_file, &target_norm));
    doc.imports.push(ImportDecl {
        id: format!("imp:{candidate}"),
        path: import_path,
        namespace: candidate.clone(),
        span: Span::default(),
    });
    candidate
}

fn apply_graph_op_inner(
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
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Component delete / detach / move helpers
// ═════════════════════════════════════════════════════════════════════════════

fn delete_component_inner(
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
fn move_component_inner(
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

fn detach_component_instances(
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
fn detach_in_element(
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

fn collect_all_tokens_and_mixins(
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

fn expand_detached_element(instance: &ElementNode, target_root: &ElementNode) -> ElementNode {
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

fn substitute_slots_in_children(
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

fn remove_instances_in_doc(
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

fn remove_instances_in_children(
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

fn delete_token_inner(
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

fn delete_mixin_inner(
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

fn join_ns(ns: &[String], name: &str) -> String {
    if ns.is_empty() {
        name.to_string()
    } else {
        format!("{}.{name}", ns.join("."))
    }
}

fn resolves_to_component(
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

fn collect_file_importers(graph: &PcGraph, target_file: &str) -> Vec<ImpactSite> {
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

fn collect_component_instances(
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

fn visit_instances_of<'a>(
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

fn visit_instances_of_mut(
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

fn rewrite_component_instances_in_doc(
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

fn rewrite_internal_prop_refs(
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

fn inline_internal_prop_default(comp: &mut ComponentDecl, bare: &str, qual: &str, def: &Expr) {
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

fn has_slot_name(el: &ElementNode, target: &str) -> bool {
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

fn rename_slot_in_el(el: &mut ElementNode, old: &str, new: &str) -> bool {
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

fn delete_slot_in_el(el: &mut ElementNode, target: &str) -> bool {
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

fn has_named_node(el: &ElementNode, target: &str) -> bool {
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

fn rename_named_node_in_el(el: &mut ElementNode, old: &str, new: &str) -> bool {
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
fn find_named_element<'a>(root: &'a ElementNode, alias: &str) -> Option<&'a ElementNode> {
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
fn rewrite_override_paths_in_doc(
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

fn component_has_variant_symbol(comp: &ComponentDecl, name: &str) -> bool {
    comp.variants.iter().any(|v| match &v.kind {
        VariantKind::Boolean { name: n, .. } => n == name,
        VariantKind::Exclusive { group, states, .. } => {
            group == name || states.iter().any(|s| s == name)
        }
    })
}

fn rewrite_internal_variant_refs(comp: &mut ComponentDecl, old: &str, new: &str) {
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

fn prune_internal_variant_refs(comp: &mut ComponentDecl, target: &str) {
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

fn get_ns_mut<'a>(doc: &'a mut Document, path: &[String]) -> Option<&'a mut NamespaceDecl> {
    let (first, rest) = path.split_first()?;
    let mut cur = doc.namespaces.iter_mut().find(|n| n.name == *first)?;
    for seg in rest {
        cur = cur.namespaces.iter_mut().find(|n| n.name == *seg)?;
    }
    Some(cur)
}

fn get_ns_tokens_mut<'a>(doc: &'a mut Document, path: &[String]) -> Option<&'a mut Vec<TokenDecl>> {
    if path.is_empty() {
        Some(&mut doc.tokens)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.tokens)
    }
}

fn get_ns_styles_mut<'a>(doc: &'a mut Document, path: &[String]) -> Option<&'a mut Vec<StyleBlock>> {
    if path.is_empty() {
        Some(&mut doc.styles)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.styles)
    }
}

fn get_ns_doc_variants_mut<'a>(
    doc: &'a mut Document,
    path: &[String],
) -> Option<&'a mut Vec<DocVariantDecl>> {
    if path.is_empty() {
        Some(&mut doc.variants)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.variants)
    }
}

fn get_ns_triggers_mut<'a>(
    doc: &'a mut Document,
    path: &[String],
) -> Option<&'a mut Vec<TriggerDecl>> {
    if path.is_empty() {
        Some(&mut doc.triggers)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.triggers)
    }
}

fn get_ns_transitions_mut<'a>(
    doc: &'a mut Document,
    path: &[String],
) -> Option<&'a mut Vec<NamedTransitionDecl>> {
    if path.is_empty() {
        Some(&mut doc.transitions)
    } else {
        get_ns_mut(doc, path).map(|n| &mut n.transitions)
    }
}

fn get_ns_children_mut<'a>(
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

fn visit_all_exprs_mut(doc: &mut Document, f: &mut impl FnMut(&mut Expr)) {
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

fn visit_all_styles_mut(doc: &mut Document, f: &mut impl FnMut(&mut StyleBlock)) {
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

fn token_ref_matches(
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
fn rewrite_token_refs_in_doc(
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

fn collect_token_usages(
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

fn inline_token_in_doc(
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

fn mixin_ref_matches(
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
fn rewrite_mixin_refs_in_doc(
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

fn collect_mixin_usages(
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
fn inline_mixin_in_doc(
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
fn rewrite_doc_variant_refs_in_doc(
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
fn rewrite_trigger_refs_in_doc(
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
fn rewrite_transition_refs_in_doc(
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
fn rewrite_namespace_refs_in_doc(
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

fn rewrite_doc_leading_alias(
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

fn collect_used_import_aliases(doc: &Document) -> BTreeSet<String> {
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

fn collect_used_aliases_in_component(comp: &ComponentDecl) -> BTreeSet<String> {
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

fn collect_used_aliases_in_element(el: &ElementNode, out: &mut BTreeSet<String>) {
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

fn rewrite_alias_in_component(comp: &mut ComponentDecl, old_a: &str, new_a: &str) {
    let mut dummy = Document {
        components: vec![comp.clone()],
        ..Document::default()
    };
    let mut imp = ImpactReport::default();
    rewrite_doc_leading_alias(&mut dummy, old_a, new_a, "", &mut imp);
    *comp = dummy.components.remove(0);
}

fn strip_alias_in_component(comp: &mut ComponentDecl, alias: &str) {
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

fn get_ns_types<'a>(doc: &'a Document, ns_path: &[String]) -> Option<&'a Vec<TypeDecl>> {
    if ns_path.is_empty() {
        return Some(&doc.types);
    }
    let mut cur = doc.namespaces.iter().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter().find(|n| n.name == *seg)?;
    }
    Some(&cur.types)
}

fn get_ns_types_mut<'a>(doc: &'a mut Document, ns_path: &[String]) -> Option<&'a mut Vec<TypeDecl>> {
    if ns_path.is_empty() {
        return Some(&mut doc.types);
    }
    let mut cur = doc.namespaces.iter_mut().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter_mut().find(|n| n.name == *seg)?;
    }
    Some(&mut cur.types)
}

fn walk_type_expr_mut(ty: &mut TypeExpr, f: &mut impl FnMut(&mut TypeExpr)) {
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

fn visit_ns_types_mut(ns: &mut NamespaceDecl, f: &mut impl FnMut(&mut TypeExpr)) {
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

fn visit_all_type_exprs_mut(doc: &mut Document, f: &mut impl FnMut(&mut TypeExpr)) {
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
fn rewrite_type_refs_in_doc(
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
