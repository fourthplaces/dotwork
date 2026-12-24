//! Two-Phase Commit, Multi-Take AST-Merged Composition (`prepare_composition`),
//! `$0` Parallel Take Overlap Radar (`check_take_overlap`), Opt-In Contextual Blast-Radius Gate,
//! and Bounded Stage-3 AI Post-Cleanup.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use paperclip::graft::{
    diff_graphs, find_element_across_graphs, graft_element_from_history, merge_pc_documents,
    BlastRadiusEntry, GraftStrategy, GraftWarning,
};
use paperclip::semantic::normalize_path;
use paperclip::{validate_graph, Diagnostic, DiagnosticSeverity};
use serde::{Deserialize, Serialize};

use crate::reconciler::FieldPath;
use crate::workspace_store::{
    normalize_doc_path, DocKind, DocOp,
    ProjectMetaState, RetentionPolicy, WorkspaceReader, WorkspaceTransaction,
};

use super::store::{
    build_schema_registry_for_view, load_workspace_pc_graph, BeatKind, GraphHistoryStore,
    HistoryCommitOutcome, TreeSnapshot, TreeView, MAIN_REF,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CommitScope {
    /// Restore entire project graph from `beat_id` as a new forward beat.
    FullGraph,
    /// Project a single view/file from `beat_id` onto `Committed` (with lineage + compatibility check).
    View {
        path: String,
        #[serde(default)]
        include_dependencies: bool,
    },
    /// Element-scoped commit with 3 deterministic zero-AI strategies (Detach / Fork / Upstream).
    Element {
        file: String,
        element_id: String,
        strategy: GraftStrategy,
    },
}

/// One pick inside a composable multi-beat / multi-Take [`prepare_composition`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftPick {
    pub beat_id: String,
    pub scope: CommitScope,
    /// Optional explicit Take ref provenance (`P1-10`) used to disambiguate pending disk deletions
    /// when multiple Take refs share the same `beat_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
}

/// Structured conflict reported when two picks inside [`prepare_composition`] overwrite
/// the same file/symbol instead of silently clobbering each other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositionConflict {
    pub pick_a_index: usize,
    pub pick_b_index: usize,
    pub path: String,
    pub reason: String,
}

/// Zero-cost (`$0`) static blast-radius intersection between two parallel DAG Takes
/// (powers Mothership-style parallel agent handshakes ONLY when visual cones actually intersect!).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeOverlapReport {
    pub ref_a: String,
    pub ref_b: String,
    pub lca_beat_id: Option<String>,
    pub overlapping_files: Vec<String>,
    pub overlapping_components: Vec<(String, String)>,
    pub overlapping_blast_radius: Vec<(String, String)>,
    pub disjoint: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommitCompatibility {
    Clean,
    NeedsDependencies,
    BlockedByLock,
    HasConflicts,
    HasDiagnostics,
}

#[derive(Debug, Clone)]
pub struct PreparedCommit {
    pub beat_id: String,
    pub target_ref: String,
    /// Exact target tree SHA-256 captured at preparation time so `apply_prepared_commit`
    /// fails closed if a non-`main` target ref (or `main` via switch/undo) drifted (`P0-04`).
    pub target_tree_sha256: String,
    /// Exact target `ProjectMetaState` captured at preparation time so `apply_prepared_commit`
    /// detects intervening metadata-only commits on `main` even when no doc ops overlapped (`P0-04`).
    pub base_meta: Option<ProjectMetaState>,
    /// M31/M32 (`P0-01`, `P1-01`): Exact target-tree per-path `DocRef` preimage (`kind`, `sha256`,
    /// `media_type`, `bytes_len`, `retention`) for every document path touched by `candidate_ops` /
    /// `changed_paths`, so `apply_prepared_commit` detects intervening Undo/Redo/Restore, branch
    /// switches, same-byte metadata changes, and compacted-history drift directly against `live_docs`!
    pub base_doc_preimages: BTreeMap<String, Option<crate::workspace_store::DocRef>>,
    pub merge_parents: Vec<String>,
    pub base_rev: u64,
    pub compatibility: CommitCompatibility,
    pub candidate_ops: Vec<DocOp>,
    pub candidate_meta: Option<ProjectMetaState>,
    pub changed_paths: Vec<String>,
    pub affected_files: Vec<String>,
    pub affected_components: Vec<(String, String)>,
    pub blast_radius: Vec<BlastRadiusEntry>,
    pub composition_conflicts: Vec<CompositionConflict>,
    pub missing_dependency_paths: Vec<String>,
    pub locked_conflicts: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub warnings: Vec<GraftWarning>,
    pub repaired_by_ai: bool,
    pub repair_passes_used: usize,
    pub repair_summary: Option<String>,
}


use super::repair::{run_bounded_auto_repair, CommitRepairProvider};

pub fn prepare_commit(
    store: &GraphHistoryStore,
    beat_id: &str,
    scope: &CommitScope,
) -> Result<PreparedCommit, String> {
    prepare_commit_with_pipeline(store, beat_id, scope, &[], None)
}

/// Full 4-stage Prepare Commit pipeline:
/// 1. Mechanical Graft (zero AI, ~1ms) + non-`.pc` asset/shader dependency closure,
/// 2. Full Verification Gate (all Dotwork target schemas + `reconciler::FieldLock` checks),
/// 3. Optional Bounded Auto-Repair (max 2 passes, strict file write-scope & lock enforcement),
/// 4. Ready-to-preview `PreparedCommit` (zero disk writes until `apply_prepared_commit`).
pub fn prepare_commit_with_pipeline(
    store: &GraphHistoryStore,
    beat_id: &str,
    scope: &CommitScope,
    locked_paths: &[FieldPath],
    mut repair_provider: Option<&mut dyn CommitRepairProvider>,
) -> Result<PreparedCommit, String> {
    let mut prepared = prepare_commit_mechanical(store, beat_id, scope)?;

    // Stage 2B — Enforce `reconciler::FieldLock`s mechanically on BOTH changed document paths AND
    // changed design metadata (`candidate_meta` — P1.3) before allowing commit or AI repair!
    let mut lock_check_paths = prepared.changed_paths.clone();
    if let Some(ref next_meta) = prepared.candidate_meta {
        if let Some(head_tree) = store.get_tree(store.live_tree_sha256()) {
            lock_check_paths.extend(collect_meta_changed_field_paths(&head_tree.meta, next_meta));
        }
    }
    let lock_hits = find_locked_path_conflicts(&lock_check_paths, locked_paths);
    if !lock_hits.is_empty() {
        prepared.locked_conflicts = lock_hits;
        prepared.compatibility = CommitCompatibility::BlockedByLock;
        return Ok(prepared);
    }

    // Stage 3 — Bounded Automatic AI Post-Cleanup (ONLY when diagnostics fire & provider present!)
    if prepared.compatibility == CommitCompatibility::HasDiagnostics {
        if let Some(provider) = repair_provider.as_deref_mut() {
            run_bounded_auto_repair(store, scope, &mut prepared, locked_paths, provider)?;
        }
    }

    Ok(prepared)
}

/// P1.3 + M27 (`P1-10`): Compute all changed project & design metadata `FieldPath` strings
/// (`design/meta/*`, `design/meta/pcEntries/{path}`, `design/{id}/param/{k}`,
/// `design/{id}/role/{k}`, `design/{id}/scene`, `design/{id}/trigger`) between two
/// [`ProjectMetaState`] snapshots so Undo/Redo/Restore, `history_apply`, AND `apply_workspace_transaction`
/// enforce metadata `FieldLock`s uniformly!
pub(crate) fn collect_meta_changed_field_paths(
    before: &crate::workspace_store::ProjectMetaState,
    after: &crate::workspace_store::ProjectMetaState,
) -> Vec<String> {
    let mut out = Vec::new();
    if before.engine != after.engine {
        out.push("design/meta/engine".to_string());
    }
    if before.render_module_id != after.render_module_id {
        out.push("design/meta/renderModuleId".to_string());
    }
    if before.active_design_id != after.active_design_id {
        out.push("design/meta/activeDesignId".to_string());
    }
    if before.last_style_id != after.last_style_id {
        out.push("design/meta/lastStyleId".to_string());
    }
    if before.pc_entries != after.pc_entries {
        // M33 (`P1-03`): Emit `design/meta/activePcEntry` whenever the active entrypoint path
        // changes, matching `three_way_merge_project_meta_inner` so lock checking and explicit
        // conflict resolution share ONE canonical addressing scheme!
        let before_active = before
            .pc_entries
            .iter()
            .find(|e| e.active)
            .map(|e| e.path.as_str());
        let after_active = after
            .pc_entries
            .iter()
            .find(|e| e.active)
            .map(|e| e.path.as_str());
        if before_active != after_active {
            out.push("design/meta/activePcEntry".to_string());
        }
        let b_map: BTreeMap<&str, &crate::dotproj::PcEntrypoint> = before
            .pc_entries
            .iter()
            .map(|e| (e.path.as_str(), e))
            .collect();
        let a_map: BTreeMap<&str, &crate::dotproj::PcEntrypoint> = after
            .pc_entries
            .iter()
            .map(|e| (e.path.as_str(), e))
            .collect();
        let mut all_paths: BTreeSet<&str> = BTreeSet::new();
        for p in b_map.keys().chain(a_map.keys()) {
            all_paths.insert(*p);
        }
        for p in all_paths {
            if b_map.get(p) != a_map.get(p) {
                out.push(format!("design/meta/pcEntries/{p}"));
            }
        }
    }
    let mut all_ids: BTreeSet<&str> = BTreeSet::new();
    for id in before.design_states.keys().chain(after.design_states.keys()) {
        all_ids.insert(id.as_str());
    }
    let empty_design = crate::workspace_store::DesignMetaState::default();
    for id in all_ids {
        // M33 (`P1-03`): Emit whole-design `design/{id}` whenever a design entry is added or
        // removed so explicit resolution clears whole-design merge conflicts (`design/{id}`)!
        if before.design_states.contains_key(id) != after.design_states.contains_key(id) {
            out.push(format!("design/{id}"));
        }
        let b = before.design_states.get(id).unwrap_or(&empty_design);
        let a = after.design_states.get(id).unwrap_or(&empty_design);
        let mut param_keys: BTreeSet<&str> = BTreeSet::new();
        for k in b.params.keys().chain(a.params.keys()) {
            param_keys.insert(k.as_str());
        }
        for k in param_keys {
            if b.params.get(k) != a.params.get(k) {
                out.push(format!("design/{id}/param/{k}"));
            }
        }
        let mut role_keys: BTreeSet<&str> = BTreeSet::new();
        for k in b.roles.keys().chain(a.roles.keys()) {
            role_keys.insert(k.as_str());
        }
        for k in role_keys {
            if b.roles.get(k) != a.roles.get(k) {
                out.push(format!("design/{id}/role/{k}"));
            }
        }
        if b.scene != a.scene {
            out.push(format!("design/{id}/scene"));
        }
        if b.active_trigger != a.active_trigger {
            out.push(format!("design/{id}/trigger"));
        }
    }
    out
}

/// M35 (`P0-01`, `P1-01`): Project ONLY the fields actually authored in `parent_effective ->
/// child_effective` onto `base_authored` (keeping `base_authored` for every field untouched by the
/// commit, and adopting `child_effective` for every field explicitly mutated by the commit) so a
/// new commit authored after a peer-synced checkpoint never absorbs peer-only changes into its
/// immutable authored navigation metadata!
pub(crate) fn project_authored_meta_delta(
    base_authored: &ProjectMetaState,
    parent_effective: &ProjectMetaState,
    child_effective: &ProjectMetaState,
) -> ProjectMetaState {
    three_way_merge_project_meta_inner(
        parent_effective,
        base_authored,
        child_effective,
        "authored",
        "parent",
        true,
    )
    .0
}

/// Clean-break (`P0-01`): Reverse or replay an authored metadata transition `(authored_from ->
/// authored_to)` onto `current_head` while PRESERVING any field where `current_head` diverged
/// from `authored_from` due to an absorbed peer edit (`prefer_take_on_conflict: false`).
/// - When `current_head == authored_from` on a field (no peer moved it after this beat), the
///   authored transition applies cleanly (`M1 -> M2` undoes to `M1`, `M1 -> M0` undoes to `M1`).
/// - When `current_head != authored_from` AND `authored_to != authored_from` (a peer moved that
///   field AFTER this beat and an intervening Undo absorbed the peer's value), `current_head`
///   (the peer's value) is preserved instead of silently clobbered!
pub(crate) fn project_authored_meta_delta_preserving_peer(
    current_head: &ProjectMetaState,
    authored_from: &ProjectMetaState,
    authored_to: &ProjectMetaState,
) -> ProjectMetaState {
    three_way_merge_project_meta_inner(
        authored_from,
        current_head,
        authored_to,
        "authored-nav",
        "nav-base",
        false,
    )
    .0
}

/// P1.5 + M26 (`P0-6`, `P0-7`): Three-way merge `ProjectMetaState` (`lca`, `head`, `take`) across
/// top-level scalar fields, `pc_entries` (keyed by stable `path`), and per-design `params`,
/// `roles`, `scene`, and `active_trigger`.
/// - When `prefer_take_on_conflict == false` (strict composition): reports every genuine 3-way
///   collision as a [`CompositionConflict`] while keeping `head` for conflicting keys.
/// - When `prefer_take_on_conflict == true` (Take hydration / scoped residual preservation): keeps
///   ALL unrelated `head` (`main`) changes AND non-conflicting Take changes, taking the Take's
///   authored value ONLY for the exact conflicting keys (never reverting unrelated `main` fields!).
fn three_way_merge_project_meta_inner(
    lca: &ProjectMetaState,
    head: &ProjectMetaState,
    take: &ProjectMetaState,
    beat_id: &str,
    lca_id: &str,
    prefer_take_on_conflict: bool,
) -> (ProjectMetaState, Vec<CompositionConflict>) {
    let mut merged = head.clone();
    let mut conflicts: Vec<CompositionConflict> = Vec::new();
    let mut push_conflict = |path: String| {
        conflicts.push(CompositionConflict {
            pick_a_index: 0,
            pick_b_index: 0,
            path: path.clone(),
            reason: format!(
                "3-way metadata conflict on `{path}`: both `main` and beat `{beat_id}` modified it since LCA `{lca_id}`."
            ),
        });
    };

    macro_rules! merge_scalar {
        ($field:ident, $label:expr) => {
            if take.$field != lca.$field {
                if head.$field == lca.$field || head.$field == take.$field {
                    merged.$field = take.$field.clone();
                } else {
                    push_conflict($label.to_string());
                    if prefer_take_on_conflict {
                        merged.$field = take.$field.clone();
                    }
                }
            }
        };
    }
    merge_scalar!(engine, "design/meta/engine");
    merge_scalar!(render_module_id, "design/meta/renderModuleId");
    merge_scalar!(active_design_id, "design/meta/activeDesignId");
    merge_scalar!(last_style_id, "design/meta/lastStyleId");

    // M26 (`P0-7`) + M27 (`P2-3`): Three-way merge `pc_entries` by stable `entry.path` with the
    // collection-wide active entry selection merged as ONE independent scalar so concurrent
    // activations on `main` and Take NEVER produce two `active: true` entries!
    if take.pc_entries != lca.pc_entries {
        if head.pc_entries == lca.pc_entries || head.pc_entries == take.pc_entries {
            merged.pc_entries = take.pc_entries.clone();
        } else {
            let strip_active = |e: &crate::dotproj::PcEntrypoint| {
                let mut c = e.clone();
                c.active = false;
                c
            };
            let lca_active = lca.pc_entries.iter().find(|e| e.active).map(|e| e.path.as_str());
            let head_active = head.pc_entries.iter().find(|e| e.active).map(|e| e.path.as_str());
            let take_active = take.pc_entries.iter().find(|e| e.active).map(|e| e.path.as_str());
            let merged_active: Option<String> = if take_active == lca_active {
                head_active.map(str::to_string)
            } else if head_active == lca_active || head_active == take_active {
                take_active.map(str::to_string)
            } else {
                push_conflict("design/meta/activePcEntry".to_string());
                if prefer_take_on_conflict {
                    take_active.map(str::to_string)
                } else {
                    head_active.map(str::to_string)
                }
            };

            let lca_by_path: BTreeMap<&str, crate::dotproj::PcEntrypoint> = lca
                .pc_entries
                .iter()
                .map(|e| (e.path.as_str(), strip_active(e)))
                .collect();
            let head_by_path: BTreeMap<&str, crate::dotproj::PcEntrypoint> = head
                .pc_entries
                .iter()
                .map(|e| (e.path.as_str(), strip_active(e)))
                .collect();
            let take_by_path: BTreeMap<&str, crate::dotproj::PcEntrypoint> = take
                .pc_entries
                .iter()
                .map(|e| (e.path.as_str(), strip_active(e)))
                .collect();
            let mut ordered_paths: Vec<&str> = Vec::new();
            let mut seen_paths: BTreeSet<&str> = BTreeSet::new();
            for e in &head.pc_entries {
                if seen_paths.insert(e.path.as_str()) {
                    ordered_paths.push(e.path.as_str());
                }
            }
            for e in &take.pc_entries {
                if seen_paths.insert(e.path.as_str()) {
                    ordered_paths.push(e.path.as_str());
                }
            }
            for e in &lca.pc_entries {
                if seen_paths.insert(e.path.as_str()) {
                    ordered_paths.push(e.path.as_str());
                }
            }
            let mut merged_entries: Vec<crate::dotproj::PcEntrypoint> = Vec::new();
            for p in ordered_paths {
                let le = lca_by_path.get(p);
                let he = head_by_path.get(p);
                let te = take_by_path.get(p);
                if te == le {
                    if let Some(e) = he {
                        merged_entries.push(e.clone());
                    }
                } else if he == le || he == te {
                    if let Some(e) = te {
                        merged_entries.push(e.clone());
                    }
                } else {
                    push_conflict(format!("design/meta/pcEntries/{p}"));
                    let chosen = if prefer_take_on_conflict { te } else { he };
                    if let Some(e) = chosen {
                        merged_entries.push(e.clone());
                    }
                }
            }
            // Enforce single active entry invariant across `merged_entries`.
            // M28 (`P1-13`): If one side explicitly selected an entry that the other side removed,
            // surface a composition conflict on `design/meta/activePcEntry` instead of silently
            // activating an unrelated remaining entry! Automatic fallback is reserved for the
            // unambiguous case where neither side changed active selection (`merged_active == lca_active`).
            let mut active_set = false;
            if let Some(ref want_path) = merged_active {
                for e in &mut merged_entries {
                    if !active_set && e.path == *want_path {
                        e.active = true;
                        active_set = true;
                    } else {
                        e.active = false;
                    }
                }
                if !active_set {
                    let explicitly_selected_deleted =
                        head_active == Some(want_path.as_str()) && head_active != lca_active
                            || take_active == Some(want_path.as_str()) && take_active != lca_active;
                    if explicitly_selected_deleted {
                        push_conflict("design/meta/activePcEntry".to_string());
                    } else if let Some(first) = merged_entries.first_mut() {
                        first.active = true;
                    }
                }
            }
            merged.pc_entries = merged_entries;
        }
    }

    let mut all_design_ids: BTreeSet<&str> = BTreeSet::new();
    for k in lca.design_states.keys() {
        all_design_ids.insert(k.as_str());
    }
    for k in head.design_states.keys() {
        all_design_ids.insert(k.as_str());
    }
    for k in take.design_states.keys() {
        all_design_ids.insert(k.as_str());
    }
    for design_id in all_design_ids {
        let l_ds = lca.design_states.get(design_id);
        let h_ds = head.design_states.get(design_id);
        let t_ds = take.design_states.get(design_id);
        if t_ds == l_ds {
            continue;
        }
        if h_ds == l_ds || h_ds == t_ds {
            match t_ds {
                Some(ds) => {
                    merged.design_states.insert(design_id.to_string(), ds.clone());
                }
                None => {
                    merged.design_states.remove(design_id);
                }
            }
            continue;
        }
        let (Some(h_ds), Some(t_ds)) = (h_ds, t_ds) else {
            push_conflict(format!("design/{design_id}"));
            if prefer_take_on_conflict {
                match t_ds {
                    Some(ds) => {
                        merged.design_states.insert(design_id.to_string(), ds.clone());
                    }
                    None => {
                        merged.design_states.remove(design_id);
                    }
                }
            }
            continue;
        };
        let empty = crate::workspace_store::DesignMetaState::default();
        let l_ref = l_ds.unwrap_or(&empty);
        let mut out_ds = h_ds.clone();

        // Params
        let mut param_keys: BTreeSet<&str> = BTreeSet::new();
        for k in l_ref.params.keys() {
            param_keys.insert(k.as_str());
        }
        for k in h_ds.params.keys() {
            param_keys.insert(k.as_str());
        }
        for k in t_ds.params.keys() {
            param_keys.insert(k.as_str());
        }
        for k in param_keys {
            let lv = l_ref.params.get(k);
            let hv = h_ds.params.get(k);
            let tv = t_ds.params.get(k);
            if tv == lv {
                continue;
            }
            if hv == lv || hv == tv {
                match tv {
                    Some(v) => {
                        out_ds.params.insert(k.to_string(), v.clone());
                    }
                    None => {
                        out_ds.params.remove(k);
                    }
                }
            } else {
                push_conflict(format!("design/{design_id}/param/{k}"));
                if prefer_take_on_conflict {
                    match tv {
                        Some(v) => {
                            out_ds.params.insert(k.to_string(), v.clone());
                        }
                        None => {
                            out_ds.params.remove(k);
                        }
                    }
                }
            }
        }

        // Roles
        let mut role_keys: BTreeSet<&str> = BTreeSet::new();
        for k in l_ref.roles.keys() {
            role_keys.insert(k.as_str());
        }
        for k in h_ds.roles.keys() {
            role_keys.insert(k.as_str());
        }
        for k in t_ds.roles.keys() {
            role_keys.insert(k.as_str());
        }
        for k in role_keys {
            let lv = l_ref.roles.get(k);
            let hv = h_ds.roles.get(k);
            let tv = t_ds.roles.get(k);
            if tv == lv {
                continue;
            }
            if hv == lv || hv == tv {
                match tv {
                    Some(v) => {
                        out_ds.roles.insert(k.to_string(), v.clone());
                    }
                    None => {
                        out_ds.roles.remove(k);
                    }
                }
            } else {
                push_conflict(format!("design/{design_id}/role/{k}"));
                if prefer_take_on_conflict {
                    match tv {
                        Some(v) => {
                            out_ds.roles.insert(k.to_string(), v.clone());
                        }
                        None => {
                            out_ds.roles.remove(k);
                        }
                    }
                }
            }
        }

        // Scene & active_trigger
        if t_ds.scene != l_ref.scene {
            if h_ds.scene == l_ref.scene || h_ds.scene == t_ds.scene {
                out_ds.scene = t_ds.scene.clone();
            } else {
                push_conflict(format!("design/{design_id}/scene"));
                if prefer_take_on_conflict {
                    out_ds.scene = t_ds.scene.clone();
                }
            }
        }
        if t_ds.active_trigger != l_ref.active_trigger {
            if h_ds.active_trigger == l_ref.active_trigger
                || h_ds.active_trigger == t_ds.active_trigger
            {
                out_ds.active_trigger = t_ds.active_trigger.clone();
            } else {
                push_conflict(format!("design/{design_id}/trigger"));
                if prefer_take_on_conflict {
                    out_ds.active_trigger = t_ds.active_trigger.clone();
                }
            }
        }

        merged.design_states.insert(design_id.to_string(), out_ds);
    }

    // Phase 2 UID-based 3-way catalog merge for `DesignMembership::Explicit`:
    // matches design members by immutable `uid` (eliminating rename/reorder/same-ID ambiguity),
    // preserves disjoint additions/updates/deletions, and flags `design/member/<uid>` conflicts!
    {
        use dotwork_workspace_core::{DesignMemberRef, DesignMembership};
        if !lca.design_membership.is_legacy()
            || !head.design_membership.is_legacy()
            || !take.design_membership.is_legacy()
        {
            fn to_map<'a>(m: &'a DesignMembership) -> BTreeMap<&'a str, &'a DesignMemberRef> {
                let mut out = BTreeMap::new();
                if let DesignMembership::Explicit { members } = m {
                    for item in members {
                        out.insert(item.uid.as_str(), item);
                    }
                }
                out
            }
            let l_map = to_map(&lca.design_membership);
            let h_map = to_map(&head.design_membership);
            let t_map = to_map(&take.design_membership);

            // Deterministic ordering: start from head's member order, then append take-added UIDs.
            let mut ordered_uids: Vec<String> = Vec::new();
            let mut seen_uids: BTreeSet<&str> = BTreeSet::new();
            if let DesignMembership::Explicit { members } = &head.design_membership {
                for item in members {
                    if seen_uids.insert(item.uid.as_str()) {
                        ordered_uids.push(item.uid.clone());
                    }
                }
            }
            if let DesignMembership::Explicit { members } = &take.design_membership {
                for item in members {
                    if seen_uids.insert(item.uid.as_str()) {
                        ordered_uids.push(item.uid.clone());
                    }
                }
            }

            let mut merged_members: Vec<DesignMemberRef> = Vec::new();
            for uid in ordered_uids {
                let lv = l_map.get(uid.as_str()).copied();
                let hv = h_map.get(uid.as_str()).copied();
                let tv = t_map.get(uid.as_str()).copied();
                if tv == lv {
                    if let Some(h_item) = hv {
                        merged_members.push(h_item.clone());
                    }
                } else if hv == lv || hv == tv {
                    if let Some(t_item) = tv {
                        merged_members.push(t_item.clone());
                    }
                } else {
                    push_conflict(format!("design/member/{uid}"));
                    let chosen = if prefer_take_on_conflict { tv } else { hv };
                    if let Some(item) = chosen {
                        merged_members.push(item.clone());
                    }
                }
            }
            merged.design_membership = DesignMembership::Explicit {
                members: merged_members,
            };
        }
    }

    (merged, conflicts)
}

pub fn three_way_merge_project_meta(
    lca: &ProjectMetaState,
    head: &ProjectMetaState,
    take: &ProjectMetaState,
    beat_id: &str,
    lca_id: &str,
) -> (ProjectMetaState, Vec<CompositionConflict>) {
    three_way_merge_project_meta_inner(lca, head, take, beat_id, lca_id, false)
}

/// Per-key conflict-preserving 3-way metadata merge (`P0-6`): keeps all unrelated `main` (`head`)
/// edits alongside non-conflicting Take edits, overriding ONLY the specific conflicting keys with
/// the Take's authored value so Take hydration and scoped residual reconstruction never revert
/// unrelated `main` metadata.
pub(crate) fn three_way_merge_project_meta_preserving_take_conflicts(
    lca: &ProjectMetaState,
    head: &ProjectMetaState,
    take: &ProjectMetaState,
    beat_id: &str,
    lca_id: &str,
) -> ProjectMetaState {
    three_way_merge_project_meta_inner(lca, head, take, beat_id, lca_id, true).0
}

/// M28 (`P0-10`): Same per-key conflict-preserving 3-way metadata merge, returning BOTH the
/// merged metadata snapshot AND any unresolved [`CompositionConflict`] records so restart
/// hydration never silently drops metadata conflicts!
pub(crate) fn three_way_merge_project_meta_preserving_take_conflicts_with_report(
    lca: &ProjectMetaState,
    head: &ProjectMetaState,
    take: &ProjectMetaState,
    beat_id: &str,
    lca_id: &str,
) -> (ProjectMetaState, Vec<CompositionConflict>) {
    three_way_merge_project_meta_inner(lca, head, take, beat_id, lca_id, true)
}

pub(crate) fn find_locked_path_conflicts(
    changed_ws_paths: &[String],
    locks: &[FieldPath],
) -> Vec<String> {
    if locks.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for ws_path in changed_ws_paths {
        // P1.4: Check BOTH canonical reconciler addressing (`pc/<nested>.pc`, `file/<path>`) AND
        // raw slash-parsed paths so locks acquired via reconciler ops OR raw API paths ALWAYS match!
        let canonical_fp = FieldPath::from_workspace_path(ws_path);
        let raw_fp = FieldPath::parse(ws_path);
        if locks
            .iter()
            .any(|lock| lock.conflicts_with(&canonical_fp) || lock.conflicts_with(&raw_fp))
        {
            hits.push(ws_path.clone());
        }
    }
    hits
}

/// Scan `.pc` text for referenced non-`.pc` assets (`assets/*`, `shaders/*`, `code/*`) that
/// existed in `past_tree` but were deleted in `head_tree`, failing closed on unreadable/corrupt
/// blobs (`get_checked` — P1.1) so scoped restoration never silently omits broken dependencies!
fn collect_missing_non_pc_assets(
    store: &GraphHistoryStore,
    past_tree: &TreeSnapshot,
    head_tree: &TreeSnapshot,
    pc_text: &str,
) -> Result<Vec<(String, DocOp)>, String> {
    let mut out = Vec::new();
    for (path, past_doc) in &past_tree.docs {
        if !(path.starts_with("assets/")
            || path.starts_with("shaders/")
            || path.starts_with("code/"))
        {
            continue;
        }
        if head_tree.docs.contains_key(path) {
            continue;
        }
        let file_name = Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(path);
        if pc_text.contains(path) || pc_text.contains(file_name) {
            let bytes = store.blob_store().get_checked(&past_doc.sha256).map_err(|e| {
                format!("Composition integrity error for referenced asset `{path}`: {e}")
            })?;
            let op = if past_doc.kind == DocKind::Text {
                let text = String::from_utf8(bytes.to_vec()).map_err(|e| {
                    format!("Composition non-UTF-8 text error for referenced asset `{path}`: {e}")
                })?;
                DocOp::PutText {
                    path: path.clone(),
                    content: text,
                    media_type: Some(past_doc.media_type.clone()),
                    retention: Some(past_doc.retention),
                }
            } else {
                DocOp::PutBlob {
                    path: path.clone(),
                    bytes: bytes.to_vec(),
                    media_type: Some(past_doc.media_type.clone()),
                    retention: Some(past_doc.retention),
                }
            };
            out.push((path.clone(), op));
        }
    }
    Ok(out)
}

fn prepare_commit_mechanical(
    store: &GraphHistoryStore,
    beat_id: &str,
    scope: &CommitScope,
) -> Result<PreparedCommit, String> {
    let past_beat = store
        .get_beat(beat_id)
        .ok_or_else(|| format!("Unknown beat `{beat_id}`"))?;
    let past_tree = store
        .get_tree(&past_beat.tree_sha256)
        .ok_or_else(|| format!("Missing tree for beat `{beat_id}`"))?;
    let head_tree = store
        .get_tree(store.live_tree_sha256())
        .ok_or_else(|| "Missing live HEAD tree".to_string())?;

    match scope {
        CommitScope::FullGraph => {
            let mut ops = Vec::new();
            let mut changed = BTreeSet::new();
            let mut conflicts = Vec::new();

            // When `main` and the candidate Take diverged since their lowest common ancestor
            // (`lca != head && lca != beat_id`), perform a true 3-way merge against the fork
            // ancestor so unrelated concurrent edits/additions/deletions on `main` are preserved
            // instead of silently reverted. Direct rollbacks (`lca == beat_id`) and fast-forwards
            // (`lca == head`) keep exact full-tree replacement semantics.
            let lca_info = store
                .lca_beat(store.live_beat_id(), beat_id)
                .filter(|lca| lca != store.live_beat_id() && lca != beat_id)
                .and_then(|lca| {
                    let b = store.get_beat(&lca)?;
                    let t = store.get_tree(&b.tree_sha256)?;
                    Some((lca, t))
                });

            let candidate_meta = if let Some((lca_id, lca_tree)) = lca_info {
                let mut all_paths: BTreeSet<&str> = BTreeSet::new();
                for p in lca_tree.docs.keys() {
                    all_paths.insert(p.as_str());
                }
                for p in head_tree.docs.keys() {
                    all_paths.insert(p.as_str());
                }
                for p in past_tree.docs.keys() {
                    all_paths.insert(p.as_str());
                }

                for path in all_paths {
                    let base_doc = lca_tree.docs.get(path);
                    let head_doc = head_tree.docs.get(path);
                    let take_doc = past_tree.docs.get(path);
                    // P0.7: Protect existing `ImmutableSource` documents on `base`/`head`, while
                    // ALLOWING brand-new `ImmutableSource` additions staged on the Take (when
                    // absent from `base` and `head`) to publish cleanly instead of being silently
                    // dropped when the Take is retired!
                    if base_doc.map(|d| d.retention) == Some(RetentionPolicy::ImmutableSource)
                        || head_doc.map(|d| d.retention) == Some(RetentionPolicy::ImmutableSource)
                    {
                        continue;
                    }
                    if take_doc.map(|d| d.retention) == Some(RetentionPolicy::ImmutableSource)
                        && (base_doc.is_some() || head_doc.is_some())
                    {
                        if head_doc != take_doc {
                            conflicts.push(CompositionConflict {
                                pick_a_index: 0,
                                pick_b_index: 0,
                                path: path.to_string(),
                                reason: format!(
                                    "Cannot publish ImmutableSource `{path}` over an existing document on `main`."
                                ),
                            });
                        }
                        continue;
                    }
                    // Take did not touch this path since LCA -> preserve `main` as-is.
                    if take_doc == base_doc {
                        continue;
                    }
                    // Both made identical changes -> no-op.
                    if head_doc == take_doc {
                        continue;
                    }
                    // Only the Take changed this path since LCA -> apply Take's version or delete.
                    if head_doc == base_doc {
                        if let Some(doc) = take_doc {
                            // P0.4: Strictly read required Take blob — NEVER silently omit a
                            // document when its resident or spilled blob is missing/corrupt!
                            let bytes = store.blob_store().get_checked(&doc.sha256).map_err(|e| {
                                format!("Composition integrity error for `{path}`: {e}")
                            })?;
                            if doc.kind == DocKind::Text {
                                let text = String::from_utf8(bytes.to_vec()).map_err(|e| {
                                    format!("Composition non-UTF-8 text error for `{path}`: {e}")
                                })?;
                                ops.push(DocOp::PutText {
                                    path: path.to_string(),
                                    content: text,
                                    media_type: Some(doc.media_type.clone()),
                                    retention: Some(doc.retention),
                                });
                                changed.insert(path.to_string());
                            } else {
                                ops.push(DocOp::PutBlob {
                                    path: path.to_string(),
                                    bytes: bytes.to_vec(),
                                    media_type: Some(doc.media_type.clone()),
                                    retention: Some(doc.retention),
                                });
                                changed.insert(path.to_string());
                            }
                        } else {
                            ops.push(DocOp::Delete {
                                path: path.to_string(),
                            });
                            changed.insert(path.to_string());
                        }
                        continue;
                    }

                    // True 3-way collision (`base != head && base != take && head != take`).
                    // Attempt algebraic 3-way AST merge for `.pc` text files before flagging conflict.
                    if let (Some(rel), Some(b_doc), Some(h_doc), Some(t_doc)) =
                        (path.strip_prefix("pc/"), base_doc, head_doc, take_doc)
                    {
                        if b_doc.kind == DocKind::Text
                            && h_doc.kind == DocKind::Text
                            && t_doc.kind == DocKind::Text
                        {
                            let base_bytes =
                                store.blob_store().get_checked(&b_doc.sha256).map_err(|e| {
                                    format!("Composition integrity error for LCA `{path}`: {e}")
                                })?;
                            let head_bytes =
                                store.blob_store().get_checked(&h_doc.sha256).map_err(|e| {
                                    format!("Composition integrity error for HEAD `{path}`: {e}")
                                })?;
                            let take_bytes =
                                store.blob_store().get_checked(&t_doc.sha256).map_err(|e| {
                                    format!("Composition integrity error for Take `{path}`: {e}")
                                })?;
                            let bs = String::from_utf8(base_bytes.to_vec()).map_err(|e| {
                                format!("Composition non-UTF-8 text error for LCA `{path}`: {e}")
                            })?;
                            let hs = String::from_utf8(head_bytes.to_vec()).map_err(|e| {
                                format!("Composition non-UTF-8 text error for HEAD `{path}`: {e}")
                            })?;
                            let ts = String::from_utf8(take_bytes.to_vec()).map_err(|e| {
                                format!("Composition non-UTF-8 text error for Take `{path}`: {e}")
                            })?;
                            if let (Ok(bd), Ok(hd), Ok(td)) = (
                                paperclip::parse_document(&bs, rel),
                                paperclip::parse_document(&hs, rel),
                                paperclip::parse_document(&ts, rel),
                            ) {
                                let mres = merge_pc_documents(&bd, &hd, &td);
                                let merged_text =
                                    paperclip::serialize::serialize_document(&mres.merged);
                                for c in mres.conflicts {
                                    conflicts.push(CompositionConflict {
                                        pick_a_index: 0,
                                        pick_b_index: 0,
                                        path: path.to_string(),
                                        reason: format!(
                                            "3-way .pc conflict on `{path}` vs LCA `{lca_id}`: {}",
                                            c.reason
                                        ),
                                    });
                                }
                                ops.push(DocOp::PutText {
                                    path: path.to_string(),
                                    content: merged_text,
                                    media_type: Some(t_doc.media_type.clone()),
                                    retention: Some(t_doc.retention),
                                });
                                changed.insert(path.to_string());
                                continue;
                            }
                        }
                    }

                    // M30 (`P1-12`): Report binary 3-way conflicts directly inside the shared
                    // mechanical preparation pipeline so `prepare_commit(FullGraph)` and
                    // `prepare_composition(FullGraph)` agree identically!
                    let is_both_blob = matches!(
                        (head_doc.map(|d| d.kind), take_doc.map(|d| d.kind)),
                        (Some(DocKind::Blob), Some(DocKind::Blob))
                    );
                    conflicts.push(CompositionConflict {
                        pick_a_index: 0,
                        pick_b_index: 0,
                        path: path.to_string(),
                        reason: if is_both_blob {
                            format!(
                                "3-way binary conflict on `{path}`: both `main` and beat `{beat_id}` modified this binary asset since LCA `{lca_id}`."
                            )
                        } else {
                            format!(
                                "3-way conflict on `{path}`: both `main` and beat `{beat_id}` modified or deleted it since LCA `{lca_id}`."
                            )
                        },
                    });
                }
                let (merged_meta, meta_conflicts) = three_way_merge_project_meta(
                    &lca_tree.meta,
                    &head_tree.meta,
                    &past_tree.meta,
                    beat_id,
                    &lca_id,
                );
                conflicts.extend(meta_conflicts);
                Some(merged_meta)
            } else {
                for (path, past_doc) in &past_tree.docs {
                    let head_doc = head_tree.docs.get(path);
                    if head_doc.map(|d| d.retention) == Some(RetentionPolicy::ImmutableSource) {
                        continue;
                    }
                    // P0.7: Allow brand-new `ImmutableSource` additions staged on the Take (when
                    // absent from `head_tree`) to publish; flag conflict if overwriting an
                    // existing differing doc on `head_tree`!
                    if past_doc.retention == RetentionPolicy::ImmutableSource {
                        if let Some(h) = head_doc {
                            if h != past_doc {
                                conflicts.push(CompositionConflict {
                                    pick_a_index: 0,
                                    pick_b_index: 0,
                                    path: path.clone(),
                                    reason: format!(
                                        "Cannot publish ImmutableSource `{path}` over an existing document on `main`."
                                    ),
                                });
                            }
                            continue;
                        }
                    }
                    if head_doc != Some(past_doc) {
                        // P0.4: Strictly read required blob — fail closed on missing/corrupt spill!
                        let bytes =
                            store.blob_store().get_checked(&past_doc.sha256).map_err(|e| {
                                format!("Composition integrity error for `{path}`: {e}")
                            })?;
                        if past_doc.kind == DocKind::Text {
                            let text = String::from_utf8(bytes.to_vec()).map_err(|e| {
                                format!("Composition non-UTF-8 text error for `{path}`: {e}")
                            })?;
                            ops.push(DocOp::PutText {
                                path: path.clone(),
                                content: text,
                                media_type: Some(past_doc.media_type.clone()),
                                retention: Some(past_doc.retention),
                            });
                        } else {
                            ops.push(DocOp::PutBlob {
                                path: path.clone(),
                                bytes: bytes.to_vec(),
                                media_type: Some(past_doc.media_type.clone()),
                                retention: Some(past_doc.retention),
                            });
                        }
                        changed.insert(path.clone());
                    }
                }
                for (path, head_doc) in &head_tree.docs {
                    if head_doc.retention == RetentionPolicy::ImmutableSource {
                        continue;
                    }
                    if !past_tree.docs.contains_key(path) {
                        ops.push(DocOp::Delete { path: path.clone() });
                        changed.insert(path.clone());
                    }
                }
                Some(past_tree.meta.clone())
            };

            let changed_paths: Vec<String> = changed.into_iter().collect();
            let (affected_components, blast_radius) = compute_ops_blast_radius(store, &ops);
            let mut diagnostics = Vec::new();
            if let Some(past_view) = store.project_beat(beat_id) {
                validate_cross_boundary_scripts(&past_view, &mut diagnostics);
            }
            let has_errors = diagnostics
                .iter()
                .any(|d| d.severity == DiagnosticSeverity::Error);
            let compatibility = if !conflicts.is_empty() {
                CommitCompatibility::HasConflicts
            } else if has_errors {
                CommitCompatibility::HasDiagnostics
            } else {
                CommitCompatibility::Clean
            };
            let base_doc_preimages = capture_doc_preimages(&head_tree, &ops, &changed_paths);
            Ok(PreparedCommit {
                beat_id: beat_id.to_string(),
                target_ref: MAIN_REF.to_string(),
                target_tree_sha256: store.live_tree_sha256().to_string(),
                base_meta: Some(head_tree.meta.clone()),
                base_doc_preimages,
                merge_parents: vec![beat_id.to_string()],
                base_rev: store.rev(),
                compatibility,
                candidate_ops: ops,
                candidate_meta,
                affected_files: changed_paths.clone(),
                changed_paths,
                affected_components,
                blast_radius,
                composition_conflicts: conflicts,
                missing_dependency_paths: Vec::new(),
                locked_conflicts: Vec::new(),
                diagnostics,
                warnings: Vec::new(),
                repaired_by_ai: false,
                repair_passes_used: 0,
                repair_summary: None,
            })
        }
        CommitScope::View {
            path,
            include_dependencies,
        } => {
            let head_view = store.live_view();
            let past_view = store.project_beat(beat_id).unwrap();
            let (_norm_rel, norm_ws) = resolve_scope_pc_paths(&head_view, &past_view, path)?;
            // Follow Move lineage in BOTH directions: find where `path` lived at `beat_id`
            let past_ws = store.trace_path_lineage(store.live_beat_id(), beat_id, &norm_ws);
            let past_doc = past_tree
                .docs
                .get(&past_ws)
                .ok_or_else(|| format!("View `{past_ws}` did not exist in beat `{beat_id}`"))?;
            let past_bytes = store.blob_store().get_checked(&past_doc.sha256).map_err(|e| {
                format!("Composition integrity error for view `{past_ws}`: {e}")
            })?;
            let past_text = String::from_utf8(past_bytes.to_vec())
                .map_err(|e| format!("Composition non-UTF-8 text error for view `{past_ws}`: {e}"))?;

            // Compute transitive outgoing `.pc` dependencies ONLY (never unrelated sibling `.pc`
            // files!) + referenced deleted non-`.pc` assets/shaders (`P1-14`).
            let past_rel = past_ws.strip_prefix("pc/").unwrap_or(&past_ws);
            let mut missing_deps = Vec::new();
            let mut dep_cache = paperclip::ParsedDocCache::new();
            if let Ok(past_graph) =
                paperclip::PcGraph::load_cached(&normalize_path(past_rel), &past_view, &mut dep_cache)
            {
                for dep_rel in past_graph.documents.keys() {
                    let dep_ws = format!("pc/{dep_rel}");
                    if dep_ws == past_ws {
                        continue;
                    }
                    if !head_tree.docs.contains_key(&dep_ws) {
                        missing_deps.push(dep_ws);
                    }
                }
            }
            let missing_assets =
                collect_missing_non_pc_assets(store, &past_tree, &head_tree, &past_text)?;
            for (asset_p, _) in &missing_assets {
                if !missing_deps.contains(asset_p) {
                    missing_deps.push(asset_p.clone());
                }
            }

            // Build tentative merged TreeView to run real multi-target Paperclip validation
            let mut tentative_view = store.live_view().with_text_overlay(&norm_ws, &past_text)?;
            let mut ops = vec![DocOp::PutText {
                path: norm_ws.clone(),
                content: past_text,
                media_type: Some(past_doc.media_type.clone()),
                retention: Some(past_doc.retention),
            }];
            let mut changed_paths = vec![norm_ws.clone()];

            // M31 (`P1-01`): Track ONLY dependencies that remain UNRESOLVED after staging so
            // `include_dependencies: true` clears staged dependencies instead of falsely blocking
            // `prepare_composition` with `CommitCompatibility::NeedsDependencies`!
            let mut unresolved_missing_deps: Vec<String> = Vec::new();
            if *include_dependencies {
                for dep_ws in &missing_deps {
                    if let Some(dep_doc) = past_tree.docs.get(dep_ws) {
                        let bytes =
                            store.blob_store().get_checked(&dep_doc.sha256).map_err(|e| {
                                format!(
                                    "Composition integrity error for dependency `{dep_ws}`: {e}"
                                )
                            })?;
                        if dep_doc.kind == DocKind::Text {
                            let dep_text = String::from_utf8(bytes.to_vec()).map_err(|e| {
                                format!(
                                    "Composition non-UTF-8 text error for dependency `{dep_ws}`: {e}"
                                )
                            })?;
                            tentative_view =
                                tentative_view.with_text_overlay(dep_ws, &dep_text)?;
                            ops.push(DocOp::PutText {
                                path: dep_ws.clone(),
                                content: dep_text,
                                media_type: Some(dep_doc.media_type.clone()),
                                retention: Some(dep_doc.retention),
                            });
                            changed_paths.push(dep_ws.clone());
                        } else {
                            ops.push(DocOp::PutBlob {
                                path: dep_ws.clone(),
                                bytes: bytes.to_vec(),
                                media_type: Some(dep_doc.media_type.clone()),
                                retention: Some(dep_doc.retention),
                            });
                            changed_paths.push(dep_ws.clone());
                        }
                    } else {
                        unresolved_missing_deps.push(dep_ws.clone());
                    }
                }
            } else {
                unresolved_missing_deps = missing_deps;
            }

            let schemas = build_schema_registry_for_view(&tentative_view);
            let target_rel = norm_ws.strip_prefix("pc/").unwrap_or(&norm_ws);
            let mut diagnostics = Vec::new();
            let has_errors = match load_workspace_pc_graph(&tentative_view, target_rel) {
                Ok(g) => {
                    let diags = validate_graph(&g, &schemas);
                    let err_flag = diags
                        .iter()
                        .any(|d| d.severity == DiagnosticSeverity::Error);
                    diagnostics = diags;
                    err_flag
                }
                Err(err) => {
                    diagnostics.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: target_rel.to_string(),
                        line: 1,
                        col: 1,
                        code: "history.unresolved_dependency".to_string(),
                        message: err,
                        hint: None,
                        fix: None,
                    });
                    true
                }
            };

            let compatibility = if !unresolved_missing_deps.is_empty() {
                CommitCompatibility::NeedsDependencies
            } else if has_errors {
                CommitCompatibility::HasDiagnostics
            } else {
                CommitCompatibility::Clean
            };

            let (affected_components, blast_radius) = compute_ops_blast_radius(store, &ops);
            let base_doc_preimages = capture_doc_preimages(&head_tree, &ops, &changed_paths);
            Ok(PreparedCommit {
                beat_id: beat_id.to_string(),
                target_ref: MAIN_REF.to_string(),
                target_tree_sha256: store.live_tree_sha256().to_string(),
                base_meta: Some(head_tree.meta.clone()),
                base_doc_preimages,
                // M29 (`P1-12`): Scoped `View` grafts leave other files in the source Take
                // unmerged and MUST NOT record whole-Take DAG merge ancestry!
                merge_parents: Vec::new(),
                base_rev: store.rev(),
                compatibility,
                candidate_ops: ops,
                candidate_meta: None,
                affected_files: changed_paths.clone(),
                changed_paths,
                affected_components,
                blast_radius,
                composition_conflicts: Vec::new(),
                missing_dependency_paths: unresolved_missing_deps,
                locked_conflicts: Vec::new(),
                diagnostics,
                warnings: Vec::new(),
                repaired_by_ai: false,
                repair_passes_used: 0,
                repair_summary: None,
            })
        }
        CommitScope::Element {
            file,
            element_id,
            strategy,
        } => {
            let head_view = store.live_view();
            let past_view = store.project_beat(beat_id).unwrap();
            // M31 (`P1-05`): Use the exact same canonical scope PC path resolver as `CommitScope::View`!
            let (head_rel, head_ws) = resolve_scope_pc_paths(&head_view, &past_view, file)?;
            let head_graph = load_workspace_pc_graph(&head_view, &head_rel)?;

            let past_ws = store.trace_path_lineage(store.live_beat_id(), beat_id, &head_ws);
            let past_rel = past_ws.strip_prefix("pc/").unwrap_or(&past_ws).to_string();
            let past_graph = load_workspace_pc_graph(&past_view, &past_rel)?;

            let loc = find_element_across_graphs(
                &head_graph,
                &past_graph,
                &head_rel,
                element_id,
                Some(&past_rel),
            )
            .ok_or_else(|| format!("Element `{element_id}` not found in beat `{beat_id}`"))?;

            let outcome = graft_element_from_history(
                &head_graph,
                &past_graph,
                &head_rel,
                element_id,
                &loc.file,
                &loc.element_id,
                strategy,
            )?;

            let mut tentative_view = store.live_view();
            let mut ops = Vec::new();
            let mut changed_ws = Vec::new();
            for rel in &outcome.changed_files {
                if let Some(doc) = outcome.graph.documents.get(rel) {
                    let serialized = paperclip::serialize::serialize_document(doc);
                    // Also restore any deleted non-`.pc` asset/shader referenced by the grafted subtree!
                    for (asset_p, asset_op) in
                        collect_missing_non_pc_assets(store, &past_tree, &head_tree, &serialized)?
                    {
                        if !changed_ws.contains(&asset_p) {
                            ops.push(asset_op);
                            changed_ws.push(asset_p);
                        }
                    }
                    // Keys in `outcome.graph.documents` are always PC-relative; unconditionally
                    // namespace under `pc/` so multi-dir `pc/ui/card.pc` maps to `pc/pc/ui/card.pc`!
                    let ws_path = format!("pc/{rel}");
                    tentative_view = tentative_view.with_text_overlay(&ws_path, &serialized)?;
                    ops.push(DocOp::PutText {
                        path: ws_path.clone(),
                        content: serialized,
                        media_type: Some("text/x-paperclip".to_string()),
                        retention: Some(RetentionPolicy::Versioned),
                    });
                    changed_ws.push(ws_path);
                }
            }

            // Re-parse and validate against ALL Dotwork target schemas (HTML, SwiftUI, Compose, Skin, Brushwork, Custom)!
            let schemas = build_schema_registry_for_view(&tentative_view);
            let mut diagnostics = Vec::new();
            let has_errors = match load_workspace_pc_graph(&tentative_view, &head_rel) {
                Ok(validated_graph) => {
                    diagnostics = validate_graph(&validated_graph, &schemas);
                    validate_cross_boundary_scripts(&tentative_view, &mut diagnostics);
                    diagnostics
                        .iter()
                        .any(|d| d.severity == DiagnosticSeverity::Error)
                }
                Err(err) => {
                    diagnostics.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: head_rel,
                        line: 1,
                        col: 1,
                        code: "history.graft_parse_error".to_string(),
                        message: err,
                        hint: None,
                        fix: None,
                    });
                    true
                }
            };

            let base_doc_preimages = capture_doc_preimages(&head_tree, &ops, &changed_ws);
            Ok(PreparedCommit {
                beat_id: beat_id.to_string(),
                target_ref: MAIN_REF.to_string(),
                target_tree_sha256: store.live_tree_sha256().to_string(),
                base_meta: Some(head_tree.meta.clone()),
                base_doc_preimages,
                // M29 (`P1-12`): Scoped `Element` grafts leave sibling elements/files in the
                // source Take unmerged and MUST NOT record whole-Take DAG merge ancestry!
                merge_parents: Vec::new(),
                base_rev: store.rev(),
                compatibility: if has_errors {
                    CommitCompatibility::HasDiagnostics
                } else {
                    CommitCompatibility::Clean
                },
                candidate_ops: ops,
                candidate_meta: None,
                changed_paths: changed_ws,
                affected_files: outcome.affected_files,
                affected_components: outcome.affected_components,
                blast_radius: outcome.blast_radius,
                composition_conflicts: Vec::new(),
                missing_dependency_paths: Vec::new(),
                locked_conflicts: Vec::new(),
                diagnostics,
                warnings: outcome.warnings,
                repaired_by_ai: false,
                repair_passes_used: 0,
                repair_summary: None,
            })
        }
    }
}

/// Cross-boundary `.pc` ↔ `code/*` script coupling validator on a candidate `TreeView`.
/// Ensures every `script(src: ..., target: "web" | "behavior")` referenced by `.pc` files exists
/// and bundles cleanly via `oxc` inside the candidate `TreeView` before allowing `Apply`.
fn validate_cross_boundary_scripts(view: &TreeView<'_>, diagnostics: &mut Vec<Diagnostic>) {
    let code_files = view.text_map_under("code/");
    for rel in view.list_pc_rel_paths() {
        let ws_path = format!("pc/{rel}");
        let Some(src) = view.read_text(&ws_path) else {
            if view.effective_doc_ref(&ws_path).is_some() {
                diagnostics.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: paperclip::DiagnosticAltitude::default(),
                    file: rel.clone(),
                    line: 1,
                    col: 1,
                    code: "history.pc_non_utf8".to_string(),
                    message: format!(
                        "Paperclip document `{ws_path}` contains invalid UTF-8 bytes and cannot be published."
                    ),
                    hint: Some("Replace with valid UTF-8 `.pc` text or remove the file explicitly.".to_string()),
                    fix: None,
                });
            }
            continue;
        };
        let Ok(doc) = paperclip::parse_document(&src, &rel) else {
            continue;
        };
        for comp in &doc.components {
            for sdecl in &comp.scripts {
                let mut src_val = None;
                let mut target_val = None;
                for (k, v) in &sdecl.args {
                    if let Some(text) = v.as_str_like() {
                        if k == "src" {
                            src_val = Some(text.to_string());
                        } else if k == "target" {
                            target_val = Some(text.to_string());
                        }
                    }
                }
                let Some(raw_src) = src_val else { continue };
                let target = target_val.as_deref().unwrap_or("web");
                if target != "web" && target != "behavior" {
                    continue;
                }
                let normalized = raw_src
                    .trim_start_matches("../")
                    .trim_start_matches("./")
                    .trim_start_matches('/')
                    .trim_start_matches("code/");
                if !code_files.contains_key(normalized) {
                    diagnostics.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: rel.clone(),
                        line: 1,
                        col: 1,
                        code: "history.script_coupling_missing".to_string(),
                        message: format!(
                            "Component `{}` references script `{raw_src}`, which is missing from candidate `TreeView` (`code/{normalized}`).",
                            comp.name
                        ),
                        hint: Some("Include the coupled script file from the source beat or reconcile with AI.".to_string()),
                        fix: None,
                    });
                    continue;
                }
                let bundle_target = if target == "behavior" {
                    crate::code_bundler::BundleTarget::PortableBehavior
                } else {
                    crate::code_bundler::BundleTarget::WebEsm
                };
                let bundled =
                    crate::code_bundler::bundle_code_entry(&code_files, normalized, bundle_target);
                if !bundled.ok {
                    let detail = bundled
                        .diagnostics
                        .first()
                        .map(|d| d.message.clone())
                        .unwrap_or_else(|| "script failed to bundle".to_string());
                    diagnostics.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: format!("code/{normalized}"),
                        line: 1,
                        col: 1,
                        code: "history.script_coupling_error".to_string(),
                        message: format!(
                            "Coupled script `code/{normalized}` referenced by `{}` failed to bundle: {detail}",
                            comp.name
                        ),
                        hint: Some("Include the matching script revision or fix the syntax/import error.".to_string()),
                        fix: None,
                    });
                }
            }
        }
    }
}

/// Detect true 3-way binary asset conflicts (`lca != head && lca != candidate && head != candidate`)
/// when a parallel Take modifies a binary asset (image, font, etc.) that `target_ref` ALSO modified
/// independently since their lowest common ancestor — scoped strictly to `scope` (`P1-12`)!
fn detect_binary_3way_conflicts(
    store: &GraphHistoryStore,
    target_beat_id: &str,
    pick_beat_id: &str,
    scope: &CommitScope,
    pick_index: usize,
    conflicts: &mut Vec<CompositionConflict>,
) {
    let scope_filter: Option<(String, String)> = match scope {
        CommitScope::FullGraph => None,
        CommitScope::View { path, .. } => {
            let clean = path.trim().trim_start_matches('/');
            let alt = if clean.starts_with("pc/") {
                clean.to_string()
            } else {
                format!("pc/{clean}")
            };
            Some((clean.to_string(), alt))
        }
        CommitScope::Element { .. } => {
            // Element grafts only touch `.pc` AST nodes, not unrelated whole-Take binary blobs.
            return;
        }
    };
    let Some(lca_id) = store.lca_beat(target_beat_id, pick_beat_id) else {
        return;
    };
    if lca_id == target_beat_id || lca_id == pick_beat_id {
        // Fast-forward or direct ancestor rollback — not a diverged 3-way binary conflict.
        return;
    }
    let (Some(lca_beat), Some(head_beat), Some(pick_beat)) = (
        store.get_beat(&lca_id),
        store.get_beat(target_beat_id),
        store.get_beat(pick_beat_id),
    ) else {
        return;
    };
    let (Some(lca_tree), Some(head_tree), Some(pick_tree)) = (
        store.get_tree(&lca_beat.tree_sha256),
        store.get_tree(&head_beat.tree_sha256),
        store.get_tree(&pick_beat.tree_sha256),
    ) else {
        return;
    };
    let mut all_paths: BTreeSet<&str> = BTreeSet::new();
    for (p, d) in &head_tree.docs {
        if d.kind == DocKind::Blob {
            all_paths.insert(p.as_str());
        }
    }
    for (p, d) in &pick_tree.docs {
        if d.kind == DocKind::Blob {
            all_paths.insert(p.as_str());
        }
    }
    for p in all_paths {
        if let Some((ref clean, ref alt)) = scope_filter {
            if p != clean && p != alt {
                continue;
            }
        }
        let base_sha = lca_tree.docs.get(p).map(|d| d.sha256.as_str());
        let head_sha = head_tree.docs.get(p).map(|d| d.sha256.as_str());
        let pick_sha = pick_tree.docs.get(p).map(|d| d.sha256.as_str());
        if base_sha != head_sha && base_sha != pick_sha && head_sha != pick_sha {
            fn short(opt: Option<&str>) -> String {
                match opt {
                    Some(s) => s.chars().take(8).collect(),
                    None => "absent".to_string(),
                }
            }
            conflicts.push(CompositionConflict {
                pick_a_index: 0,
                pick_b_index: pick_index,
                path: p.to_string(),
                reason: format!(
                    "Binary asset 3-way conflict on `{p}`: live ({}) and beat `{pick_beat_id}` ({}) both modified it since LCA `{lca_id}` ({}). Choose Keep Live or Use Take.",
                    short(head_sha),
                    short(pick_sha),
                    short(base_sha),
                ),
            });
        }
    }
}

/// Compute exact multi-hop transitive [`BlastRadiusEntry`] list for any set of file-level
fn load_optional_workspace_pc_graph(view: &TreeView<'_>) -> paperclip::PcGraph {
    let rels = view.list_pc_rel_paths();
    if let Some(first_rel) = rels.first() {
        if let Ok(g) = load_workspace_pc_graph(view, first_rel) {
            return g;
        }
    }
    paperclip::PcGraph::default()
}

/// Apply `candidate_ops` onto a virtual in-memory candidate graph (`cand_view`) and run
/// [`diff_graphs`] against `HEAD` (`head_view`) — extracting EVERY changed component, token
/// (including namespaces & `token variant` overrides), `style` mixin, `trigger`, `transition`,
/// and `font`, plus transitive N-hop callers across BOTH `head` AND `cand`!
fn compute_ops_blast_radius(
    store: &GraphHistoryStore,
    candidate_ops: &[DocOp],
) -> (Vec<(String, String)>, Vec<BlastRadiusEntry>) {
    let head_view = store.live_view();
    let head_graph = load_optional_workspace_pc_graph(&head_view);
    let mut cand_graph = head_graph.clone();

    for op in candidate_ops {
        match op {
            DocOp::PutText { path, content, .. } => {
                if let Some(rel_raw) = path.strip_prefix("pc/") {
                    let rel = normalize_path(rel_raw);
                    if let Ok(doc) = paperclip::parse_document(content, &rel) {
                        cand_graph.documents.insert(rel, std::sync::Arc::new(doc));
                    }
                }
            }
            DocOp::Delete { path } => {
                if let Some(rel_raw) = path.strip_prefix("pc/") {
                    let rel = normalize_path(rel_raw);
                    cand_graph.documents.remove(&rel);
                }
            }
            DocOp::Move { from, to } => {
                if let Some(from_raw) = from.strip_prefix("pc/") {
                    let from_rel = normalize_path(from_raw);
                    if let Some(doc) = cand_graph.documents.remove(&from_rel) {
                        if let Some(to_raw) = to.strip_prefix("pc/") {
                            cand_graph.documents.insert(normalize_path(to_raw), doc);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let report = diff_graphs(&head_graph, &cand_graph);
    let affected_components = report
        .blast_radius
        .iter()
        .map(|b| (b.file.clone(), b.component_name.clone()))
        .collect();
    (affected_components, report.blast_radius)
}

/// Zero-cost (`$0`) static blast-radius overlap check between any two parallel DAG Takes
/// (e.g. `ai/hero` vs `ai/mobile`). Returns `disjoint: true` when their touched files AND
/// transitive visual blast radii do not intersect — or lists the exact overlapping files,
/// directly edited components, and shared downstream screens so agents know when to handshake!
pub fn check_take_overlap(
    store: &GraphHistoryStore,
    ref_a: &str,
    ref_b: &str,
) -> Result<TakeOverlapReport, String> {
    let beat_a = store
        .resolve_ref(ref_a)
        .ok_or_else(|| format!("Unknown Take ref `{ref_a}`"))?;
    let beat_b = store
        .resolve_ref(ref_b)
        .ok_or_else(|| format!("Unknown Take ref `{ref_b}`"))?;
    let lca_id = store.lca_beat(beat_a, beat_b);
    let base_id = lca_id
        .as_deref()
        .unwrap_or_else(|| store.beats().first().map(|b| b.id.as_str()).unwrap_or(beat_a));

    let (files_a, br_a) = diff_beat_blast_radius(store, base_id, beat_a)?;
    let (files_b, br_b) = diff_beat_blast_radius(store, base_id, beat_b)?;

    let overlapping_files: Vec<String> = files_a.intersection(&files_b).cloned().collect();
    let direct_a: BTreeSet<(String, String)> = br_a
        .iter()
        .filter(|e| e.hop_depth == 0)
        .map(|e| (e.file.clone(), e.component_name.clone()))
        .collect();
    let direct_b: BTreeSet<(String, String)> = br_b
        .iter()
        .filter(|e| e.hop_depth == 0)
        .map(|e| (e.file.clone(), e.component_name.clone()))
        .collect();
    let overlapping_components: Vec<(String, String)> =
        direct_a.intersection(&direct_b).cloned().collect();

    let all_a: BTreeSet<(String, String)> = br_a
        .iter()
        .map(|e| (e.file.clone(), e.component_name.clone()))
        .collect();
    let all_b: BTreeSet<(String, String)> = br_b
        .iter()
        .map(|e| (e.file.clone(), e.component_name.clone()))
        .collect();
    let overlapping_blast_radius: Vec<(String, String)> =
        all_a.intersection(&all_b).cloned().collect();

    let disjoint = overlapping_files.is_empty()
        && overlapping_components.is_empty()
        && overlapping_blast_radius.is_empty();

    Ok(TakeOverlapReport {
        ref_a: ref_a.to_string(),
        ref_b: ref_b.to_string(),
        lca_beat_id: lca_id,
        overlapping_files,
        overlapping_components,
        overlapping_blast_radius,
        disjoint,
    })
}

fn diff_beat_blast_radius(
    store: &GraphHistoryStore,
    base_beat_id: &str,
    tip_beat_id: &str,
) -> Result<(BTreeSet<String>, Vec<BlastRadiusEntry>), String> {
    let base_tree = store
        .get_beat(base_beat_id)
        .and_then(|b| store.get_tree(&b.tree_sha256))
        .ok_or_else(|| format!("Missing tree for base beat `{base_beat_id}`"))?;
    let tip_tree = store
        .get_beat(tip_beat_id)
        .and_then(|b| store.get_tree(&b.tree_sha256))
        .ok_or_else(|| format!("Missing tree for tip beat `{tip_beat_id}`"))?;

    let changed_files: BTreeSet<String> = base_tree.diff_paths(&tip_tree).into_iter().collect();
    let base_view = store
        .project_beat(base_beat_id)
        .ok_or_else(|| format!("Missing view for base beat `{base_beat_id}`"))?;
    let tip_view = store
        .project_beat(tip_beat_id)
        .ok_or_else(|| format!("Missing view for tip beat `{tip_beat_id}`"))?;
    let base_graph = load_optional_workspace_pc_graph(&base_view);
    let tip_graph = load_optional_workspace_pc_graph(&tip_view);
    let report = diff_graphs(&base_graph, &tip_graph);
    Ok((changed_files, report.blast_radius))
}

/// Pure multi-beat / multi-Take composition: folds `picks` sequentially onto `target_ref`
/// (`"main"` or any Take!) in memory, detects exact cross-pick [`CompositionConflict`]s instead
/// of silently clobbering, runs Stage-2 lock + multi-target validation + unified transitive
/// [`BlastRadiusEntry`] analysis, and optionally runs bounded Stage-3 AI cleanup!
pub fn prepare_composition(
    store: &GraphHistoryStore,
    target_ref: &str,
    picks: &[DraftPick],
    locked_paths: &[FieldPath],
    repair_provider: Option<&mut dyn CommitRepairProvider>,
) -> Result<PreparedCommit, String> {
    if picks.is_empty() {
        return Err("Cannot prepare_composition from empty picks".to_string());
    }
    let target_beat_id = store
        .resolve_ref(target_ref)
        .ok_or_else(|| format!("Unknown target ref `{target_ref}`"))?
        .to_string();

    // Clone an isolated in-memory scratch store anchored at `target_ref` (Arc-backed, zero disk I/O!)
    let mut scratch = store.clone();
    scratch
        .switch_live_to_existing_beat(&target_beat_id)
        .ok_or_else(|| format!("Missing beat `{target_beat_id}` for `{target_ref}`"))?;
    let base_tree = scratch
        .get_tree(scratch.live_tree_sha256())
        .ok_or_else(|| "Missing base tree".to_string())?;

    let mut path_owners: BTreeMap<String, usize> = BTreeMap::new();
    let mut conflicts: Vec<CompositionConflict> = Vec::new();
    let mut merge_parents: Vec<String> = Vec::new();
    let mut warnings: Vec<GraftWarning> = Vec::new();
    let mut missing_deps: Vec<String> = Vec::new();
    let mut locked_conflicts: Vec<String> = Vec::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut final_meta: Option<ProjectMetaState> = None;

    for (idx, pick) in picks.iter().enumerate() {
        // M28 (`P0-09`): Record full DAG merge ancestry ONLY when the complete Take delta is
        // integrated (`CommitScope::FullGraph`). Scoped grafts (`View` / `Element`) leave other
        // files in the Take unmerged and MUST NOT mark the entire Take as an ancestor of target!
        if matches!(pick.scope, CommitScope::FullGraph) && !merge_parents.contains(&pick.beat_id) {
            merge_parents.push(pick.beat_id.clone());
        }
        detect_binary_3way_conflicts(
            store,
            &target_beat_id,
            &pick.beat_id,
            &pick.scope,
            idx,
            &mut conflicts,
        );
        let mut step =
            prepare_commit_with_pipeline(&scratch, &pick.beat_id, &pick.scope, locked_paths, None)?;
        let mut merged_ops: Vec<DocOp> = Vec::with_capacity(step.candidate_ops.len());
        for op in step.candidate_ops.drain(..) {
            match op {
                DocOp::PutText {
                    path,
                    content,
                    media_type,
                    retention,
                } => {
                    if let Some(&prev_idx) = path_owners.get(&path) {
                        // Try algebraic AST 3-way merge when two parallel Takes edit the SAME `.pc` file!
                        let mut ast_merged = None;
                        if let Some(rel) = path.strip_prefix("pc/") {
                            let base_src = base_tree
                                .docs
                                .get(&path)
                                .and_then(|d| store.blob_store().get(&d.sha256))
                                .and_then(|b| String::from_utf8(b.to_vec()).ok());
                            let left_src = scratch.live_view().read_text(&path);
                            if let (Some(bs), Some(ls)) = (base_src, left_src) {
                                if let (Ok(bd), Ok(ld), Ok(rd)) = (
                                    paperclip::parse_document(&bs, rel),
                                    paperclip::parse_document(&ls, rel),
                                    paperclip::parse_document(&content, rel),
                                ) {
                                    let mres = merge_pc_documents(&bd, &ld, &rd);
                                    if mres.conflicts.is_empty() {
                                        ast_merged = Some(paperclip::serialize::serialize_document(
                                            &mres.merged,
                                        ));
                                    } else {
                                        for c in mres.conflicts {
                                            conflicts.push(CompositionConflict {
                                                pick_a_index: prev_idx,
                                                pick_b_index: idx,
                                                path: path.clone(),
                                                reason: c.reason,
                                            });
                                        }
                                        // Keep merged non-conflicting parts while flagging conflict
                                        ast_merged = Some(paperclip::serialize::serialize_document(
                                            &mres.merged,
                                        ));
                                    }
                                }
                            }
                        }
                        if let Some(merged_text) = ast_merged {
                            merged_ops.push(DocOp::PutText {
                                path,
                                content: merged_text,
                                media_type,
                                retention,
                            });
                        } else {
                            conflicts.push(CompositionConflict {
                                pick_a_index: prev_idx,
                                pick_b_index: idx,
                                path: path.clone(),
                                reason: format!(
                                    "Pick #{idx} (beat `{}`) overwrites `{path}` already modified by Pick #{prev_idx}",
                                    pick.beat_id
                                ),
                            });
                            merged_ops.push(DocOp::PutText {
                                path,
                                content,
                                media_type,
                                retention,
                            });
                        }
                    } else {
                        path_owners.insert(path.clone(), idx);
                        merged_ops.push(DocOp::PutText {
                            path,
                            content,
                            media_type,
                            retention,
                        });
                    }
                }
                other => {
                    let touched = match &other {
                        DocOp::PutBlob { path, .. }
                        | DocOp::Delete { path }
                        | DocOp::PatchText { path, .. } => Some(path.clone()),
                        DocOp::Move { to, .. } => Some(to.clone()),
                        DocOp::PutText { .. } => None,
                    };
                    if let Some(p) = touched {
                        if let Some(&prev_idx) = path_owners.get(&p) {
                            conflicts.push(CompositionConflict {
                                pick_a_index: prev_idx,
                                pick_b_index: idx,
                                path: p.clone(),
                                reason: format!(
                                    "Pick #{idx} (beat `{}`) collides with Pick #{prev_idx} on `{p}`",
                                    pick.beat_id
                                ),
                            });
                        } else {
                            path_owners.insert(p, idx);
                        }
                    }
                    merged_ops.push(other);
                }
            }
        }
        for mut c in step.composition_conflicts {
            if c.pick_a_index == 0 && c.pick_b_index == 0 {
                c.pick_a_index = idx;
                c.pick_b_index = idx;
            }
            if !conflicts
                .iter()
                .any(|existing| existing.path == c.path && existing.pick_b_index == c.pick_b_index)
            {
                conflicts.push(c);
            }
        }
        for w in step.warnings {
            warnings.push(w);
        }
        for m in step.missing_dependency_paths {
            if !missing_deps.contains(&m) {
                missing_deps.push(m);
            }
        }
        for l in step.locked_conflicts {
            if !locked_conflicts.contains(&l) {
                locked_conflicts.push(l);
            }
        }
        if step.candidate_meta.is_some() {
            final_meta = step.candidate_meta.clone();
        }
        diagnostics = step.diagnostics;

        // Apply merged step ops onto scratch so subsequent picks compose cleanly on top!
        // P1-6: NEVER silently ignore a failed scratch transaction (e.g. retention/invariant
        // violation) and return a partial subset candidate!
        if !merged_ops.is_empty() || step.candidate_meta.is_some() {
            let mut tx = WorkspaceTransaction::new("compose", "system", "Compose pick");
            tx.ops = merged_ops;
            tx.next_meta = step.candidate_meta;
            scratch
                .commit_tx(tx, BeatKind::Edit, true, None)
                .map_err(|err| format!("Composition step failed: {err}"))?;
        }
    }

    // Build minimal canonical net diff `target_ref -> scratch`
    let final_tree = scratch
        .get_tree(scratch.live_tree_sha256())
        .ok_or_else(|| "Missing composed final tree".to_string())?;
    let mut net_ops = Vec::new();
    let mut changed_paths = BTreeSet::new();
    for (p, doc) in &final_tree.docs {
        let base_doc = base_tree.docs.get(p);
        if base_doc.map(|d| d.retention) == Some(RetentionPolicy::ImmutableSource) {
            continue;
        }
        // P0.7: Allow brand-new `ImmutableSource` additions to flow into net_ops when absent on
        // `base_tree`, while skipping already-existing immutable docs!
        if doc.retention == RetentionPolicy::ImmutableSource && base_doc.is_some() {
            continue;
        }
        if base_doc != Some(doc) {
            let bytes = scratch.blob_store().get_checked(&doc.sha256).map_err(|e| {
                format!("Composition integrity error for `{p}`: {e}")
            })?;
            if doc.kind == DocKind::Text {
                let text = String::from_utf8(bytes.to_vec())
                    .map_err(|e| format!("Composition text decode failed for `{p}`: {e}"))?;
                net_ops.push(DocOp::PutText {
                    path: p.clone(),
                    content: text,
                    media_type: Some(doc.media_type.clone()),
                    retention: Some(doc.retention),
                });
            } else {
                net_ops.push(DocOp::PutBlob {
                    path: p.clone(),
                    bytes: bytes.to_vec(),
                    media_type: Some(doc.media_type.clone()),
                    retention: Some(doc.retention),
                });
            }
            changed_paths.insert(p.clone());
        }
    }
    for (p, doc) in &base_tree.docs {
        if doc.retention == RetentionPolicy::ImmutableSource {
            continue;
        }
        if !final_tree.docs.contains_key(p) {
            net_ops.push(DocOp::Delete { path: p.clone() });
            changed_paths.insert(p.clone());
        }
    }

    let changed_vec: Vec<String> = changed_paths.into_iter().collect();
    // P1.3: Enforce FieldLock checks across BOTH final document diffs AND final `candidate_meta`
    // changes (design params, roles, scene, trigger) against `base_tree.meta`!
    {
        let mut final_lock_check = changed_vec.clone();
        if let Some(ref next_meta) = final_meta {
            final_lock_check.extend(collect_meta_changed_field_paths(&base_tree.meta, next_meta));
        }
        for hit in find_locked_path_conflicts(&final_lock_check, locked_paths) {
            if !locked_conflicts.contains(&hit) {
                locked_conflicts.push(hit);
            }
        }
    }
    // Anchor blast-radius computation at `target_ref`!
    let mut base_scratch = store.clone();
    let _ = base_scratch.switch_live_to_existing_beat(&target_beat_id);
    let (affected_components, blast_radius) = compute_ops_blast_radius(&base_scratch, &net_ops);
    let affected_files: Vec<String> = {
        let mut s: BTreeSet<String> = changed_vec.iter().cloned().collect();
        for br in &blast_radius {
            s.insert(format!("pc/{}", br.file));
        }
        s.into_iter().collect()
    };

    // M33 (`P1-06`): Re-validate EVERY affected `.pc` entry graph against the FINAL composed
    // `scratch.live_view()` (not just per-step snapshots or path existence!), so a later pick that
    // supplies a dependency path WITHOUT the required exported component is caught and NEVER
    // reported as `CommitCompatibility::Clean`!
    {
        let final_view = scratch.live_view();
        let affected_pc_rels: Vec<String> = affected_files
            .iter()
            .filter_map(|ws_p| ws_p.strip_prefix("pc/").map(str::to_string))
            .filter(|rel| final_view.effective_doc_ref(&format!("pc/{rel}")).is_some())
            .collect();
        if !affected_pc_rels.is_empty() {
            diagnostics.clear();
            let final_schemas = build_schema_registry_for_view(&final_view);
            let mut seen_diag_keys: BTreeSet<(String, usize, usize, String, String)> =
                BTreeSet::new();
            for rel in &affected_pc_rels {
                match load_workspace_pc_graph(&final_view, rel) {
                    Ok(g) => {
                        for d in validate_graph(&g, &final_schemas) {
                            let key = (
                                d.file.clone(),
                                d.line,
                                d.col,
                                d.code.clone(),
                                d.message.clone(),
                            );
                            if seen_diag_keys.insert(key) {
                                diagnostics.push(d);
                            }
                        }
                    }
                    Err(err) => {
                        let key = (
                            rel.clone(),
                            1,
                            1,
                            "history.unresolved_dependency".to_string(),
                            err.clone(),
                        );
                        if seen_diag_keys.insert(key) {
                            diagnostics.push(Diagnostic {
                                severity: DiagnosticSeverity::Error,
                                altitude: paperclip::DiagnosticAltitude::default(),
                                file: rel.clone(),
                                line: 1,
                                col: 1,
                                code: "history.unresolved_dependency".to_string(),
                                message: err,
                                hint: None,
                                fix: None,
                            });
                        }
                    }
                }
            }
        }
        // Cross-boundary `.pc` ↔ `code/*` script coupling gate on the composed candidate `TreeView`!
        validate_cross_boundary_scripts(&final_view, &mut diagnostics);
    }

    // M32 (`P2-01`): Reconcile accumulated `missing_deps` against the FINAL composed tree so a
    // later pick explicitly supplying a dependency needed by an earlier View pick resolves cleanly!
    missing_deps.retain(|dep| !scratch.live_docs().contains_key(dep));

    let has_errors = diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error);
    let compatibility = if !locked_conflicts.is_empty() {
        CommitCompatibility::BlockedByLock
    } else if !conflicts.is_empty() {
        CommitCompatibility::HasConflicts
    } else if !missing_deps.is_empty() {
        CommitCompatibility::NeedsDependencies
    } else if has_errors {
        CommitCompatibility::HasDiagnostics
    } else {
        CommitCompatibility::Clean
    };

    let target_tree_sha256 = if target_ref == MAIN_REF {
        store.live_tree_sha256().to_string()
    } else {
        store
            .get_beat(&target_beat_id)
            .map(|b| b.tree_sha256.clone())
            .unwrap_or_else(|| base_tree.compute_hash())
    };
    let base_doc_preimages = capture_doc_preimages(&base_tree, &net_ops, &changed_vec);
    let mut prepared = PreparedCommit {
        beat_id: merge_parents
            .last()
            .cloned()
            .unwrap_or_else(|| target_beat_id.clone()),
        target_ref: target_ref.to_string(),
        target_tree_sha256,
        base_meta: Some(base_tree.meta.clone()),
        base_doc_preimages,
        merge_parents,
        base_rev: store.rev(),
        compatibility,
        candidate_ops: net_ops,
        candidate_meta: final_meta,
        changed_paths: changed_vec,
        affected_files,
        affected_components,
        blast_radius,
        composition_conflicts: conflicts,
        missing_dependency_paths: missing_deps,
        locked_conflicts,
        diagnostics,
        warnings,
        repaired_by_ai: false,
        repair_passes_used: 0,
        repair_summary: None,
    };

    if prepared.compatibility == CommitCompatibility::HasDiagnostics {
        if let Some(provider) = repair_provider {
            run_bounded_auto_repair(
                &base_scratch,
                &CommitScope::FullGraph,
                &mut prepared,
                locked_paths,
                provider,
            )?;
        }
    }

    Ok(prepared)
}

/// Contextual scope requested by the user (explicitly from UI selection/workshop OR inferred
/// by an AI agent from a comment like *"make this button pop"* vs *"rebrand accent blue"*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RequestedScope {
    /// User pinned/selected a single instance inside `(file, component_name)`.
    InstanceOnly {
        file: String,
        component_name: String,
    },
    /// User intentionally targeted a shared component `(file, component_name)`.
    Component {
        file: String,
        component_name: String,
    },
    /// User intentionally requested a system-wide / token / theme change.
    SystemWide,
}

/// Deterministic `$0` Blast-Radius Gate verdict — fires strictly on **Scope Surprise**
/// (never cry-wolf on intentional global rebrands!), surfacing exact hop depth, cross-target
/// impact, touched shared tokens, and one-click `Upstream / Fork / Detach` resolutions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BlastRadiusGateVerdict {
    AutoPass {
        affected_components: usize,
        summary: String,
    },
    RequireReview {
        surprise_reason: String,
        affected_components: usize,
        max_hop_depth: usize,
        cross_target_files: Vec<String>,
        touched_shared_tokens: Vec<String>,
        recommended_resolutions: Vec<String>,
    },
}

/// Evaluate whether a [`PreparedCommit`] surprises the user's [`RequestedScope`].
pub fn evaluate_blast_radius_gate(
    store: &GraphHistoryStore,
    prepared: &PreparedCommit,
    requested: &RequestedScope,
) -> BlastRadiusGateVerdict {
    let affected_components = prepared.blast_radius.len();
    let max_hop_depth = prepared
        .blast_radius
        .iter()
        .map(|b| b.hop_depth)
        .max()
        .unwrap_or(0);

    // Detect touched shared token declarations & cross-target impact (`html` -> `swiftui`/`skin`/etc.)
    let base_view = store
        .project_ref(&prepared.target_ref)
        .unwrap_or_else(|| store.live_view());
    let mut touched_shared_tokens: Vec<String> = Vec::new();
    let mut targets_seen: BTreeSet<String> = BTreeSet::new();
    let mut cross_target_files: Vec<String> = Vec::new();

    for op in &prepared.candidate_ops {
        if let DocOp::PutText { path, content, .. } = op {
            if let Some(rel) = path.strip_prefix("pc/") {
                let norm = normalize_path(rel);
                if let (Some(old_src), Ok(new_doc)) = (
                    base_view.read_text(path),
                    paperclip::parse_document(content, &norm),
                ) {
                    if let Ok(old_doc) = paperclip::parse_document(&old_src, &norm) {
                        let old_toks: BTreeMap<&str, &paperclip::ast::TokenDecl> =
                            old_doc.tokens.iter().map(|t| (t.name.as_str(), t)).collect();
                        for t in &new_doc.tokens {
                            if t.is_public
                                && old_toks.get(t.name.as_str()).map(|o| &o.value) != Some(&t.value)
                            {
                                touched_shared_tokens.push(format!("{norm}::{}", t.name));
                            }
                        }
                    }
                }
            }
        }
    }

    for entry in &prepared.blast_radius {
        let ws = format!("pc/{}", entry.file);
        if let Some(src) = base_view.read_text(&ws) {
            if let Ok(doc) = paperclip::parse_document(&src, &entry.file) {
                let t = doc.effective_target().to_string();
                targets_seen.insert(t);
            }
        }
    }
    if targets_seen.len() > 1 {
        for entry in &prepared.blast_radius {
            if !cross_target_files.contains(&entry.file) {
                cross_target_files.push(entry.file.clone());
            }
        }
    }

    match requested {
        RequestedScope::SystemWide => BlastRadiusGateVerdict::AutoPass {
            affected_components,
            summary: format!(
                "Expected system-wide update across {affected_components} component(s) (max hop {max_hop_depth})"
            ),
        },
        RequestedScope::InstanceOnly {
            file,
            component_name,
        } => {
            let norm_req = normalize_path(file.strip_prefix("pc/").unwrap_or(file));
            let spilled_outside = prepared
                .blast_radius
                .iter()
                .any(|b| b.file != norm_req || b.component_name != *component_name);
            if !spilled_outside && touched_shared_tokens.is_empty() {
                BlastRadiusGateVerdict::AutoPass {
                    affected_components,
                    summary: format!(
                        "Localized to `{norm_req}::{component_name}` (zero upstream spidering)"
                    ),
                }
            } else {
                let mut reason = format!(
                    "Requested InstanceOnly on `{norm_req}::{component_name}`, but edit impacts {affected_components} component(s) across {max_hop_depth} hop(s)"
                );
                if !touched_shared_tokens.is_empty() {
                    reason.push_str(&format!(
                        " via shared token(s) [{}]",
                        touched_shared_tokens.join(", ")
                    ));
                }
                if targets_seen.len() > 1 {
                    let ts: Vec<&str> = targets_seen.iter().map(String::as_str).collect();
                    reason.push_str(&format!(" spanning targets [{}]", ts.join(", ")));
                }
                BlastRadiusGateVerdict::RequireReview {
                    surprise_reason: reason,
                    affected_components,
                    max_hop_depth,
                    cross_target_files,
                    touched_shared_tokens,
                    recommended_resolutions: vec![
                        "Detach Instance (localize strictly here)".to_string(),
                        "Fork Component (new variant-preserving copy)".to_string(),
                        "Apply Upstream (update all affected screens)".to_string(),
                    ],
                }
            }
        }
        RequestedScope::Component {
            file,
            component_name,
        } => {
            let norm_req = normalize_path(file.strip_prefix("pc/").unwrap_or(file));
            // Editing the requested component + its natural callers is expected,
            // UNLESS the edit ALSO mutated shared tokens or unrelated hop-0 components!
            let unrelated_hop0 = prepared.blast_radius.iter().any(|b| {
                b.hop_depth == 0 && (b.file != norm_req || b.component_name != *component_name)
            });
            if touched_shared_tokens.is_empty() && !unrelated_hop0 {
                BlastRadiusGateVerdict::AutoPass {
                    affected_components,
                    summary: format!(
                        "Expected component update to `{norm_req}::{component_name}` ({affected_components} consumer(s))"
                    ),
                }
            } else {
                let reason = format!(
                    "Requested Component `{norm_req}::{component_name}`, but edit also modified shared token(s) [{}] or sibling component(s), impacting {affected_components} UI(s)",
                    touched_shared_tokens.join(", ")
                );
                BlastRadiusGateVerdict::RequireReview {
                    surprise_reason: reason,
                    affected_components,
                    max_hop_depth,
                    cross_target_files,
                    touched_shared_tokens,
                    recommended_resolutions: vec![
                        "Apply Upstream (component only, keep tokens)".to_string(),
                        "Apply Upstream (include shared tokens)".to_string(),
                        "Fork Component".to_string(),
                    ],
                }
            }
        }
    }
}

/// Build a pure in-memory [`TreeView`] representing `target_ref + prepared.candidate_ops`
/// (zero disk writes, zero mutation to Live!) so the Impact Gallery and `UniversalMux` can render
/// every affected component Before (`target_ref`) vs After (`Candidate`) through any adapter.
pub fn build_candidate_view<'a>(
    store: &'a GraphHistoryStore,
    prepared: &PreparedCommit,
) -> Result<TreeView<'a>, String> {
    let mut view = store
        .project_ref(&prepared.target_ref)
        .unwrap_or_else(|| store.live_view());
    for op in &prepared.candidate_ops {
        match op {
            DocOp::PutText { path, content, .. } => {
                view = view.with_text_overlay(path, content)?;
            }
            DocOp::PutBlob { path, bytes, .. } => {
                view = view.with_blob_overlay(path, bytes)?;
            }
            DocOp::Delete { path } => {
                view = view.with_delete_overlay(path)?;
            }
            DocOp::Move { from, to } => {
                if let Some(bytes) = view.read_bytes(from) {
                    view = view.with_delete_overlay(from)?;
                    view = view.with_blob_overlay(to, &bytes)?;
                }
            }
            DocOp::PatchText {
                path,
                start_byte,
                end_byte,
                replacement,
            } => {
                if let Some(cur) = view.read_text(path) {
                    if *start_byte <= *end_byte && *end_byte <= cur.len() {
                        let mut next = String::with_capacity(cur.len() + replacement.len());
                        next.push_str(&cur[..*start_byte]);
                        next.push_str(replacement);
                        next.push_str(&cur[*end_byte..]);
                        view = view.with_text_overlay(path, &next)?;
                    }
                }
            }
        }
    }
    Ok(view)
}

/// Phase 2 of Two-Phase Commit: Apply a [`PreparedCommit`] as ONE atomic forward beat (`1× Undo`)
/// onto `prepared.target_ref` (`"main"` or any DAG Take), recording exact `merge_parents`.
///
/// Enforces compatibility (`P1-13`) and target freshness (`P0-04`) directly at the public history
/// mutation boundary:
/// - Rejects `HasConflicts`, `BlockedByLock`, `NeedsDependencies`, and (by default) `HasDiagnostics`.
/// - Rejects any non-`main` target ref whose `tree_sha256` drifted since preparation.
/// - On `main`, supports commutative path-level merge across disjoint document commits while
///   failing closed on overlapping document edits OR any intervening metadata mutation when
///   `prepared.candidate_meta.is_some()`.
pub fn apply_prepared_commit(
    store: &mut GraphHistoryStore,
    prepared: PreparedCommit,
    author: &str,
    label: &str,
) -> Result<HistoryCommitOutcome, String> {
    apply_prepared_commit_with_policy(store, prepared, author, label, false)
}

/// Policy-parameterized variant of [`apply_prepared_commit`] allowing callers with an explicit
/// `allow_diagnostics` override to proceed on `CommitCompatibility::HasDiagnostics` while still
/// unconditionally rejecting conflicts, active lock/lease blocks, missing dependencies, and
/// stale target revisions (`P0-04`, `P1-13`).
pub fn apply_prepared_commit_with_policy(
    store: &mut GraphHistoryStore,
    prepared: PreparedCommit,
    author: &str,
    label: &str,
    allow_diagnostics: bool,
) -> Result<HistoryCommitOutcome, String> {
    match prepared.compatibility {
        CommitCompatibility::Clean => {}
        CommitCompatibility::HasDiagnostics if allow_diagnostics => {}
        CommitCompatibility::HasDiagnostics => {
            return Err(format!(
                "Cannot apply prepared commit for `{}`: candidate has {} diagnostic error(s).",
                prepared.target_ref,
                prepared.diagnostics.len()
            ));
        }
        CommitCompatibility::HasConflicts => {
            return Err(format!(
                "Cannot apply prepared commit for `{}`: candidate has {} unresolved conflict(s).",
                prepared.target_ref,
                prepared.composition_conflicts.len()
            ));
        }
        CommitCompatibility::BlockedByLock => {
            return Err(format!(
                "Cannot apply prepared commit for `{}`: candidate is blocked by active lock/lease ({}).",
                prepared.target_ref,
                prepared.locked_conflicts.join(", ")
            ));
        }
        CommitCompatibility::NeedsDependencies => {
            return Err(format!(
                "Cannot apply prepared commit for `{}`: candidate is missing required dependencies ({}).",
                prepared.target_ref,
                prepared.missing_dependency_paths.join(", ")
            ));
        }
    }

    if prepared.target_ref != MAIN_REF {
        let current_target_tree = store
            .resolve_ref(&prepared.target_ref)
            .and_then(|bid| store.get_beat(bid))
            .map(|b| b.tree_sha256.as_str());
        if !prepared.target_tree_sha256.is_empty()
            && current_target_tree != Some(prepared.target_tree_sha256.as_str())
        {
            return Err(format!(
                "Conflict: target ref `{}` changed after prepare (expected tree `{}`, found `{}`). Re-run prepare.",
                prepared.target_ref,
                &prepared.target_tree_sha256[..prepared.target_tree_sha256.len().min(12)],
                current_target_tree
                    .map(|s| &s[..s.len().min(12)])
                    .unwrap_or("none")
            ));
        }
    } else if store.rev() != prepared.base_rev
        || (!prepared.target_tree_sha256.is_empty()
            && store.live_tree_sha256() != prepared.target_tree_sha256)
    {
        // M30 (`P0-04`): Reject if `candidate_meta` would overwrite an intervening metadata change
        // on `main` (including metadata-only commits with empty document `ops`!).
        if prepared.candidate_meta.is_some() {
            if let Some(ref bm) = prepared.base_meta {
                if store.live_meta() != bm {
                    return Err(format!(
                        "Conflict: project metadata on `main` changed after prepare_commit (base_rev={}, current_rev={}). Re-run prepare_commit.",
                        prepared.base_rev,
                        store.rev()
                    ));
                }
            }
        }
        // M31 (`P0-01`): Compare every candidate path's exact prepared preimage directly against
        // the current live tree! Unlike beat chronology (`beat.rev > base_rev`), direct preimage
        // verification catches intervening Undo, Redo, Restore, branch switches, and compacted
        // histories without losing freshness when no newer beat was appended.
        let mut target_paths: BTreeSet<&str> =
            prepared.changed_paths.iter().map(String::as_str).collect();
        for op in &prepared.candidate_ops {
            match op {
                DocOp::PutText { path, .. }
                | DocOp::PatchText { path, .. }
                | DocOp::PutBlob { path, .. }
                | DocOp::Delete { path } => {
                    target_paths.insert(path.as_str());
                }
                DocOp::Move { from, to } => {
                    target_paths.insert(from.as_str());
                    target_paths.insert(to.as_str());
                }
            }
        }
        for p in &target_paths {
            let current_doc = store.live_docs().get(*p);
            match prepared.base_doc_preimages.get(*p) {
                Some(expected_doc) => {
                    if current_doc != expected_doc.as_ref() {
                        return Err(format!(
                            "Conflict: `{p}` changed on `main` after prepare_commit (base_rev={}, current_rev={}). Re-run prepare_commit.",
                            prepared.base_rev,
                            store.rev()
                        ));
                    }
                }
                None => {
                    return Err(format!(
                        "Conflict: `{p}` has no recorded preimage while `main` drifted after prepare_commit (base_rev={}, current_rev={}). Re-run prepare_commit.",
                        prepared.base_rev,
                        store.rev()
                    ));
                }
            }
        }
        // Belt-and-suspenders: also catch intervening forward A->B->A beats on overlapping paths.
        for beat in store.beats().iter().filter(|b| b.rev > prepared.base_rev) {
            if prepared.candidate_meta.is_some() && beat.meta_before != beat.meta_after {
                return Err(format!(
                    "Conflict: project metadata was modified in beat `{}` after prepare_commit (base_rev={}, current_rev={}). Re-run prepare_commit.",
                    beat.id,
                    prepared.base_rev,
                    store.rev()
                ));
            }
            for op in &beat.ops {
                for p in op.touched_paths() {
                    if target_paths.contains(p) {
                        return Err(format!(
                            "Conflict: `{p}` was modified in beat `{}` after prepare_commit (base_rev={}, current_rev={}). Re-run prepare_commit.",
                            beat.id,
                            prepared.base_rev,
                            store.rev()
                        ));
                    }
                }
            }
        }
    }

    let mut tx = WorkspaceTransaction::new(author, "user", label);
    tx.ops = prepared.candidate_ops;
    tx.next_meta = prepared.candidate_meta;
    let render_ok = !prepared
        .diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error);
    store.commit_tx_on(
        &prepared.target_ref,
        tx,
        BeatKind::Restore,
        render_ok,
        None,
        prepared.merge_parents,
        None,
    )
}

/// M31/M32 (`P0-01`, `P1-01`): Capture exact per-path `DocRef` preimages (including `kind`,
/// `sha256`, `media_type`, `bytes_len`, and `retention`) from `base_tree` for every document path
/// touched by `ops` or `changed_paths`.
fn capture_doc_preimages(
    base_tree: &TreeSnapshot,
    ops: &[DocOp],
    changed_paths: &[String],
) -> BTreeMap<String, Option<crate::workspace_store::DocRef>> {
    let mut preimages = BTreeMap::new();
    for p in changed_paths {
        preimages
            .entry(p.clone())
            .or_insert_with(|| base_tree.docs.get(p).cloned());
    }
    for op in ops {
        match op {
            DocOp::PutText { path, .. }
            | DocOp::PatchText { path, .. }
            | DocOp::PutBlob { path, .. }
            | DocOp::Delete { path } => {
                preimages
                    .entry(path.clone())
                    .or_insert_with(|| base_tree.docs.get(path).cloned());
            }
            DocOp::Move { from, to } => {
                preimages
                    .entry(from.clone())
                    .or_insert_with(|| base_tree.docs.get(from).cloned());
                preimages
                    .entry(to.clone())
                    .or_insert_with(|| base_tree.docs.get(to).cloned());
            }
        }
    }
    preimages
}

/// M31 (`P1-05`): Single canonical PC path resolver shared by `CommitScope::View` and
/// `CommitScope::Element`. Preserves physical `pc/` subdirectories (e.g. `pc/ui/card.pc` stored
/// at workspace path `pc/pc/ui/card.pc`) whenever `pc/<raw_norm>` exists in either `head_view` or
/// `past_view`, stripping a legacy `pc/` namespace prefix only when `pc/<raw_norm>` does not exist
/// in either view.
fn resolve_scope_pc_paths(
    head_view: &TreeView<'_>,
    past_view: &TreeView<'_>,
    raw: &str,
) -> Result<(String, String), String> {
    let raw_norm = normalize_path(raw);
    let direct_ws = format!("pc/{raw_norm}");
    if head_view.effective_doc_ref(&direct_ws).is_some()
        || past_view.effective_doc_ref(&direct_ws).is_some()
    {
        return Ok((raw_norm, normalize_doc_path(&direct_ws)?));
    }
    if let Some(stripped) = raw_norm.strip_prefix("pc/") {
        let stripped_rel = normalize_path(stripped);
        let stripped_ws = normalize_doc_path(&format!("pc/{stripped_rel}"))?;
        return Ok((stripped_rel, stripped_ws));
    }
    Ok((raw_norm, normalize_doc_path(&direct_ws)?))
}

