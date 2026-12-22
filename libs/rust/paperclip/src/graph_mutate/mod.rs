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


mod ast_rewrite;
mod components;
mod detach;
mod files;
mod ref_rewrite;
mod symbols;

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
        GraphMutationOp::RenameFile { .. }
        | GraphMutationOp::DeleteFile { .. }
        | GraphMutationOp::RenameImportAlias { .. }
        | GraphMutationOp::PruneUnusedImports { .. } => {
            files::apply_file_op(before, staged, op, impact, external_api, anchors)
        }
        GraphMutationOp::RenameComponent { .. }
        | GraphMutationOp::DeleteComponent { .. }
        | GraphMutationOp::MoveComponent { .. }
        | GraphMutationOp::SetComponentVisibility { .. }
        | GraphMutationOp::RenameProp { .. }
        | GraphMutationOp::DeleteProp { .. }
        | GraphMutationOp::RenamePropNamespace { .. }
        | GraphMutationOp::RenameSlot { .. }
        | GraphMutationOp::DeleteSlot { .. }
        | GraphMutationOp::RenameNamedElement { .. }
        | GraphMutationOp::RenameVariant { .. }
        | GraphMutationOp::DeleteVariant { .. } => {
            components::apply_component_op(before, staged, op, impact, external_api, anchors)
        }
        GraphMutationOp::RenameDocVariant { .. }
        | GraphMutationOp::RenameTrigger { .. }
        | GraphMutationOp::RenameNamedTransition { .. }
        | GraphMutationOp::RenameToken { .. }
        | GraphMutationOp::DeleteToken { .. }
        | GraphMutationOp::RenameNamespace { .. }
        | GraphMutationOp::RenameMixin { .. }
        | GraphMutationOp::DeleteMixin { .. }
        | GraphMutationOp::RenameType { .. }
        | GraphMutationOp::DeleteType { .. } => {
            symbols::apply_symbol_op(before, staged, op, impact, external_api, anchors)
        }
    }
}
