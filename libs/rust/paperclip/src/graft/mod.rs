//! Target-agnostic cross-graph Time Machine & algebraic Graft engine for [`PcGraph`].
//!
//! Pure, deterministic, zero-I/O operations for:
//! - Tracking element identity across historical revisions (`find_element_across_graphs`),
//! - Computing an element's exact transitive dependency cone & fingerprint
//!   (`collect_element_dependency_cone`) for Element-Scoped Time Machine beat filtering,
//! - Mechanically grafting a historical element or component onto a diverged `HEAD` graph via
//!   three zero-AI strategies:
//!   1. `GraftStrategy::Detach` — expand & selectively inline ONLY diverged/deleted tokens,
//!      mixins, and nested components into one isolated subtree (zero upstream spidering!),
//!   2. `GraftStrategy::Fork` — extract the historical component as a reusable sibling component
//!      in the host file and rebind ONLY the target instance (preserves programmatic variants!),
//!   3. `GraftStrategy::Upstream` — update the upstream component/tokens and report every
//!      affected file/component in the spidering blast radius.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::semantic::{normalize_path, PcGraph};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementLocation {
    pub file: String,
    pub element_id: String,
    pub component_name: Option<String>,
    pub matched_by: ElementMatchKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ElementMatchKind {
    ExactId,
    ComponentAndName,
    ComponentAndPath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementDependencyCone {
    pub file: String,
    pub element_id: String,
    pub files: BTreeSet<String>,
    pub components: BTreeSet<(String, String)>,
    pub tokens: BTreeSet<(String, String)>,
    pub mixins: BTreeSet<(String, String)>,
    /// Deterministic fingerprint of this element + its entire resolved dependency cone.
    /// Two beats have identical `cone_hash` iff this element's visual/semantic inputs did not change.
    pub cone_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum GraftStrategy {
    /// Expand & selectively inline ONLY tokens/mixins/children that diverged from `HEAD`,
    /// grafting strictly onto the target instance with zero upstream spidering.
    Detach {
        #[serde(default = "default_true")]
        preserve_head_props: bool,
    },
    /// Extract the historical component as a sibling component in `head_file` and rebind
    /// strictly the target instance — zero spidering while keeping variants & reusability.
    Fork {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        component_name: Option<String>,
    },
    /// Update the upstream component in `HEAD`.
    /// - `include_shared_tokens: false` updates only the component (inlining diverged tokens so
    ///   unrelated consumers of `tokens.pc` are unaffected).
    /// - `include_shared_tokens: true` ALSO restores diverged shared tokens that this component
    ///   relied on, reporting the full multi-hop spidering blast radius across all consumers!
    Upstream {
        #[serde(default)]
        include_shared_tokens: bool,
    },
}

/// One UI / component in the static-analysis spidering blast radius of a graft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlastRadiusEntry {
    pub file: String,
    pub component_name: String,
    /// `0` = directly modified component/file, `1` = direct consumer, `2+` = transitive screen.
    pub hop_depth: usize,
    /// Exact AST `sourceId`s inside this component affected by the upstream change (for spotlighting).
    pub affected_instance_ids: Vec<String>,
    /// Human-readable reasons why this component is impacted (e.g. `"uses component ActionButton"`).
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModifiedSymbol {
    Component(String, String),
    Token(String, String),
    StyleMixin(String, String),
    Trigger(String, String),
    Transition(String, String),
    Font(String, String),
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraftWarning {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct GraftOutcome {
    pub graph: PcGraph,
    /// Canonical paths of `.pc` files actually modified in `graph`.
    pub changed_files: Vec<String>,
    /// Every file in `HEAD` visually affected by the graft (1 file for Detach/Fork; N files for Upstream).
    pub affected_files: Vec<String>,
    /// Every `(file, component_name)` in `HEAD` visually affected by the graft.
    pub affected_components: Vec<(String, String)>,
    /// Full transitive static-analysis blast radius with hop depth and exact affected instance IDs.
    pub blast_radius: Vec<BlastRadiusEntry>,
    /// Non-fatal mechanical notes (e.g. programmatic variants dropped on Detach, or forked name chosen).
    pub warnings: Vec<GraftWarning>,
    /// If `Fork` was used, the newly created component name.
    pub forked_component_name: Option<String>,
}


mod blast_radius;
mod lineage;
mod merge;
mod reconcile;

pub use blast_radius::{analyze_blast_radius, diff_graphs, GraphDiffReport};
pub use lineage::{collect_element_dependency_cone, find_element_across_graphs};
pub use merge::{merge_component_3way, merge_pc_documents, DocumentMergeConflict, DocumentMergeResult};

use lineage::{find_element_with_context, replace_element_in_doc};
use reconcile::{
    detach_and_reconcile_element, ensure_import_alias, reconcile_subtree_for_host,
    unique_component_name,
};

// ═════════════════════════════════════════════════════════════════════════════
// 2. Mechanical Graft Strategies (Detach / Fork / Upstream)
// ═════════════════════════════════════════════════════════════════════════════

/// Mechanically graft a historical element/component from `past` onto `head`.
/// Pure function: never mutates `head` or `past` in place.
pub fn graft_element_from_history(
    head: &PcGraph,
    past: &PcGraph,
    head_file: &str,
    head_element_id: &str,
    past_file: &str,
    past_element_id: &str,
    strategy: &GraftStrategy,
) -> Result<GraftOutcome, String> {
    let head_norm = normalize_path(head_file);
    let past_norm = normalize_path(past_file);

    match strategy {
        GraftStrategy::Detach {
            preserve_head_props,
        } => graft_detach(
            head,
            past,
            &head_norm,
            head_element_id,
            &past_norm,
            past_element_id,
            *preserve_head_props,
        ),
        GraftStrategy::Fork { component_name } => graft_fork(
            head,
            past,
            &head_norm,
            head_element_id,
            &past_norm,
            past_element_id,
            component_name.as_deref(),
        ),
        GraftStrategy::Upstream {
            include_shared_tokens,
        } => graft_upstream(
            head,
            past,
            &head_norm,
            head_element_id,
            &past_norm,
            past_element_id,
            *include_shared_tokens,
        ),
    }
}

/// Strategy B — Detach: expand & selectively inline ONLY diverged/deleted tokens, mixins, and
/// nested components from `past` into a single isolated subtree replacing ONLY `head_element_id`.
fn graft_detach(
    head: &PcGraph,
    past: &PcGraph,
    head_file: &str,
    head_element_id: &str,
    past_file: &str,
    past_element_id: &str,
    preserve_head_props: bool,
) -> Result<GraftOutcome, String> {
    let head_doc = head
        .documents
        .get(head_file)
        .ok_or_else(|| format!("HEAD missing file `{head_file}`"))?;
    let (head_comp_name, head_el) = find_element_with_context(head_doc, head_element_id)
        .ok_or_else(|| format!("HEAD missing element `{head_element_id}` in `{head_file}`"))?;

    let past_doc = past
        .documents
        .get(past_file)
        .ok_or_else(|| format!("Past graph missing file `{past_file}`"))?;
    let (_, past_el) = find_element_with_context(past_doc, past_element_id)
        .ok_or_else(|| format!("Past graph missing element `{past_element_id}` in `{past_file}`"))?;

    let mut next_graph = head.clone();
    let mut warnings = Vec::new();
    let mut needed_imports: BTreeMap<String, String> = BTreeMap::new(); // target_file -> alias

    // Expand the past element (preserving HEAD's instance props/slots when requested)
    let mut expanded = detach_and_reconcile_element(
        &next_graph,
        past,
        head_file,
        past_file,
        past_el,
        if preserve_head_props {
            Some(head_el)
        } else {
            None
        },
        &mut needed_imports,
        &mut warnings,
        0,
    );
    expanded.id = head_el.id.clone();
    if head_el.name.is_some() {
        expanded.name = head_el.name.clone();
    }
    if head_el.doc.is_some() {
        expanded.doc = head_el.doc.clone();
    }

    // Ensure any preserved cross-file imports exist on `head_file`
    {
        let dest_doc = next_graph
            .documents
            .get_mut(head_file)
            .ok_or_else(|| format!("HEAD missing file `{head_file}`"))?;
        for (target_file, alias) in &needed_imports {
            ensure_import_alias(dest_doc, head_file, target_file, alias);
        }
        if !replace_element_in_doc(dest_doc, head_element_id, expanded) {
            return Err(format!(
                "Failed to splice detached element `{head_element_id}` into `{head_file}`"
            ));
        }
    }
    for (target_file, alias) in needed_imports {
        next_graph
            .resolved_imports
            .insert((head_file.to_string(), alias), target_file);
    }

    let affected_components = head_comp_name
        .clone()
        .map(|c| vec![(head_file.to_string(), c)])
        .unwrap_or_default();
    let blast_radius = head_comp_name
        .map(|c| {
            vec![BlastRadiusEntry {
                file: head_file.to_string(),
                component_name: c,
                hop_depth: 0,
                affected_instance_ids: vec![head_element_id.to_string()],
                reasons: vec!["detached isolated instance".to_string()],
            }]
        })
        .unwrap_or_default();

    Ok(GraftOutcome {
        graph: next_graph,
        changed_files: vec![head_file.to_string()],
        affected_files: vec![head_file.to_string()],
        affected_components,
        blast_radius,
        warnings,
        forked_component_name: None,
    })
}

/// Strategy C — Fork: extract the historical component from `past` as a new sibling component in
/// `head_file` (selectively inlining diverged tokens/mixins) and rebind ONLY `head_element_id`.
fn graft_fork(
    head: &PcGraph,
    past: &PcGraph,
    head_file: &str,
    head_element_id: &str,
    past_file: &str,
    past_element_id: &str,
    requested_name: Option<&str>,
) -> Result<GraftOutcome, String> {
    let head_doc = head
        .documents
        .get(head_file)
        .ok_or_else(|| format!("HEAD missing file `{head_file}`"))?;
    let (head_comp_name, head_el) = find_element_with_context(head_doc, head_element_id)
        .ok_or_else(|| format!("HEAD missing element `{head_element_id}` in `{head_file}`"))?;

    let past_doc = past
        .documents
        .get(past_file)
        .ok_or_else(|| format!("Past graph missing file `{past_file}`"))?;
    let (_, past_el) = find_element_with_context(past_doc, past_element_id)
        .ok_or_else(|| format!("Past graph missing element `{past_element_id}` in `{past_file}`"))?;

    let Some((past_comp_file, past_comp)) =
        past.resolve_component(past_file, past_el.namespace.as_deref(), &past_el.tag)
    else {
        // Primitive element (not a component instance): fall back cleanly to Detach!
        return graft_detach(
            head,
            past,
            head_file,
            head_element_id,
            past_file,
            past_element_id,
            true,
        );
    };

    let mut next_graph = head.clone();
    let mut warnings = Vec::new();
    let mut needed_imports: BTreeMap<String, String> = BTreeMap::new();

    // Pick a collision-free name in `head_file`
    let base_name = requested_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}Restored", past_comp.name));
    let fork_name = unique_component_name(head_doc, &base_name);

    let mut forked_comp = past_comp.clone();
    forked_comp.name = fork_name.clone();
    forked_comp.is_public = false;
    forked_comp.id = format!("fork:{}", fork_name);

    // Reconcile the forked component's render tree against `HEAD` (selective token/mixin/child inlining)
    if let Some(ref root) = past_comp.render {
        let reconciled_root = reconcile_subtree_for_host(
            &next_graph,
            past,
            head_file,
            &past_comp_file,
            root,
            &BTreeMap::new(),
            &mut needed_imports,
            &mut warnings,
            true, // keep component variants inside forked component!
            0,
        );
        forked_comp.render = Some(reconciled_root);
    }

    // Rebind ONLY the target instance to the new local forked component, preserving compatible HEAD args/children
    let mut rebound = head_el.clone();
    rebound.namespace = None;
    rebound.tag = fork_name.clone();
    let valid_props: BTreeSet<String> = forked_comp
        .all_props()
        .into_iter()
        .map(|(_, p)| p.name.clone())
        .collect();
    let mut dropped_props = Vec::new();
    rebound.args.retain(|(k, _)| {
        let keep = valid_props.contains(k) || k == "class" || k == "id" || k.starts_with("data-");
        if !keep {
            dropped_props.push(k.clone());
        }
        keep
    });
    if !dropped_props.is_empty() {
        warnings.push(GraftWarning {
            code: "graft.fork_dropped_props".to_string(),
            message: format!(
                "Forked `{fork_name}` did not declare prop(s): {} (dropped on rebound instance).",
                dropped_props.join(", ")
            ),
        });
    }

    {
        let dest_doc = next_graph
            .documents
            .get_mut(head_file)
            .ok_or_else(|| format!("HEAD missing file `{head_file}`"))?;
        for (target_file, alias) in &needed_imports {
            ensure_import_alias(dest_doc, head_file, target_file, alias);
        }
        dest_doc.components.push(forked_comp);
        if !replace_element_in_doc(dest_doc, head_element_id, rebound) {
            return Err(format!(
                "Failed to rebind forked instance `{head_element_id}` in `{head_file}`"
            ));
        }
    }
    for (target_file, alias) in needed_imports {
        next_graph
            .resolved_imports
            .insert((head_file.to_string(), alias), target_file);
    }

    let affected_components = head_comp_name
        .clone()
        .map(|c| vec![(head_file.to_string(), c)])
        .unwrap_or_default();
    let blast_radius = head_comp_name
        .map(|c| {
            vec![BlastRadiusEntry {
                file: head_file.to_string(),
                component_name: c,
                hop_depth: 0,
                affected_instance_ids: vec![head_element_id.to_string()],
                reasons: vec![format!("rebound instance to forked `{fork_name}`")],
            }]
        })
        .unwrap_or_default();

    Ok(GraftOutcome {
        graph: next_graph,
        changed_files: vec![head_file.to_string()],
        affected_files: vec![head_file.to_string()],
        affected_components,
        blast_radius,
        warnings,
        forked_component_name: Some(fork_name),
    })
}

/// Strategy A — Upstream: restore the upstream component (and optionally diverged shared tokens)
/// into `HEAD` and run full transitive N-hop static blast-radius analysis across all files/UIs!
fn graft_upstream(
    head: &PcGraph,
    past: &PcGraph,
    head_file: &str,
    head_element_id: &str,
    past_file: &str,
    past_element_id: &str,
    include_shared_tokens: bool,
) -> Result<GraftOutcome, String> {
    let head_doc = head
        .documents
        .get(head_file)
        .ok_or_else(|| format!("HEAD missing file `{head_file}`"))?;
    let (_, head_el) = find_element_with_context(head_doc, head_element_id)
        .ok_or_else(|| format!("HEAD missing element `{head_element_id}` in `{head_file}`"))?;

    let past_doc = past
        .documents
        .get(past_file)
        .ok_or_else(|| format!("Past graph missing file `{past_file}`"))?;
    let (_, past_el) = find_element_with_context(past_doc, past_element_id)
        .ok_or_else(|| format!("Past graph missing element `{past_element_id}` in `{past_file}`"))?;

    let Some((past_comp_file, past_comp)) =
        past.resolve_component(past_file, past_el.namespace.as_deref(), &past_el.tag)
    else {
        return graft_detach(
            head,
            past,
            head_file,
            head_element_id,
            past_file,
            past_element_id,
            true,
        );
    };

    let (target_comp_file, target_comp_name) = head
        .resolve_component(head_file, head_el.namespace.as_deref(), &head_el.tag)
        .map(|(f, c)| (f, c.name.clone()))
        .unwrap_or_else(|| (past_comp_file.clone(), past_comp.name.clone()));

    let mut next_graph = head.clone();
    let mut warnings = Vec::new();
    let mut changed_files_set = BTreeSet::new();
    let mut seed_symbols: Vec<ModifiedSymbol> = vec![ModifiedSymbol::Component(
        target_comp_file.clone(),
        target_comp_name.clone(),
    )];

    // Optionally restore diverged shared tokens from `past` into `next_graph` FIRST so
    // `reconcile_subtree_for_host` keeps clean `var(...)` references instead of inlining them!
    if include_shared_tokens {
        if let Some(cone) = collect_element_dependency_cone(past, past_file, past_element_id) {
            for (tok_file, tok_name) in cone.tokens {
                if let Some(past_tok) = past
                    .documents
                    .get(&tok_file)
                    .and_then(|d| d.tokens.iter().find(|t| t.name == tok_name))
                {
                    if let Some(head_tok_doc) = next_graph.documents.get_mut(&tok_file) {
                        let changed = match head_tok_doc
                            .tokens
                            .iter_mut()
                            .find(|t| t.name == tok_name)
                        {
                            Some(existing) if existing.value != past_tok.value => {
                                existing.value = past_tok.value.clone();
                                true
                            }
                            Some(_) => false,
                            None => {
                                head_tok_doc.tokens.push(past_tok.clone());
                                true
                            }
                        };
                        if changed {
                            changed_files_set.insert(tok_file.clone());
                            seed_symbols.push(ModifiedSymbol::Token(tok_file, tok_name));
                        }
                    }
                }
            }
        }
    }

    let mut needed_imports: BTreeMap<String, String> = BTreeMap::new();
    let mut updated_comp = past_comp.clone();
    updated_comp.name = target_comp_name.clone();
    if let Some(ref root) = past_comp.render {
        let reconciled = reconcile_subtree_for_host(
            &next_graph,
            past,
            &target_comp_file,
            &past_comp_file,
            root,
            &BTreeMap::new(),
            &mut needed_imports,
            &mut warnings,
            true,
            0,
        );
        updated_comp.render = Some(reconciled);
    }

    if let Some(dest_doc) = next_graph.documents.get_mut(&target_comp_file) {
        for (imp_file, alias) in &needed_imports {
            ensure_import_alias(dest_doc, &target_comp_file, imp_file, alias);
        }
        if let Some(slot) = dest_doc
            .components
            .iter_mut()
            .find(|c| c.name == target_comp_name)
        {
            *slot = updated_comp;
        } else {
            dest_doc.components.push(updated_comp);
        }
    } else if let Some(past_owner) = past.documents.get(&past_comp_file) {
        next_graph
            .documents
            .insert(target_comp_file.clone(), past_owner.clone());
    }
    changed_files_set.insert(target_comp_file.clone());
    for (imp_file, alias) in needed_imports {
        next_graph
            .resolved_imports
            .insert((target_comp_file.clone(), alias), imp_file);
    }

    // Run full transitive N-hop static blast-radius analysis across the entire workspace graph!
    let blast_radius = analyze_blast_radius(&next_graph, &seed_symbols);
    let mut affected_files_set = BTreeSet::new();
    let mut affected_comps_set = BTreeSet::new();
    for entry in &blast_radius {
        affected_files_set.insert(entry.file.clone());
        affected_comps_set.insert((entry.file.clone(), entry.component_name.clone()));
    }

    Ok(GraftOutcome {
        graph: next_graph,
        changed_files: changed_files_set.into_iter().collect(),
        affected_files: affected_files_set.into_iter().collect(),
        affected_components: affected_comps_set.into_iter().collect(),
        blast_radius,
        warnings,
        forked_component_name: None,
    })
}


