//! Pure commit algebra, unified `EffectiveTakeIntent`, 3-way metadata merge, and stale `.pc`
//! 3-way AST merge resolution.
//!
//! Key invariants guaranteed purely at the domain level (zero I/O):
//! 1. **One `EffectiveTakeIntent` helper** shared across Manifest, Prepare, Confirm, and Keep —
//!    including Takes forked from conflicted ancestor Takes — so Prepare, Confirm, and Keep can
//!    NEVER disagree on the effective tree, metadata, or pending deletes!
//! 2. **Strict incarnation-bounded stale `.pc` AST merge** (`resolve_stale_pc_replace`) refuses
//!    to 3-way merge across any intervening deletion or delete-and-recreate boundary.
//! 3. **Typed `CommitIntent` & `WorkspaceEffect`** separate pure domain decisions from SQLite
//!    WAL persistence and host-disk publication in `dotwork-workspace-store`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::history::{
    collect_meta_changed_field_paths, CommitOutcome, DesignMetaState, DocRef, HistoryError,
    HistoryGraph, PcEntrypoint, ProjectMetaState, MAIN_REF,
};
use crate::paths::{PcRelPath, WorkspacePath};
use crate::provenance::{sha256_hex, ConflictProvenance, HostDiskState, MetaConflict};
use crate::reconciler::{Actor, ConflictPolicy, ConflictReason, FieldConflict, Reconciler};

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CommitError {
    #[error("history error: {0}")]
    History(#[from] HistoryError),
    #[error("missing LCA between `{main_ref}` and `{take_ref}`")]
    MissingLca { main_ref: String, take_ref: String },
    #[error("stale base revision {base_rev} (current rev {current_rev}) with conflicts")]
    StaleConflict {
        base_rev: u64,
        current_rev: u64,
        conflicts: Vec<FieldConflict>,
    },
    #[error("take `{ref_name}` has {count} unresolved metadata conflict(s)")]
    UnresolvedMetaConflicts { ref_name: String, count: usize },
}

/// Pure 3-way merge of [`ProjectMetaState`] (`lca`, `head`, `take`).
///
/// - `prefer_take_on_conflict == false`: strict composition (keeps `head` on conflict and reports
///   every collision as a [`MetaConflict`]).
/// - `prefer_take_on_conflict == true`: Take hydration / effective intent projection (keeps all
///   unrelated `head` changes AND non-conflicting Take changes, taking the Take's authored value
///   ONLY for the exact conflicting keys while still returning the full conflict list!).
pub fn three_way_merge_project_meta(
    lca: &ProjectMetaState,
    head: &ProjectMetaState,
    take: &ProjectMetaState,
    beat_id: &str,
    lca_id: &str,
    prefer_take_on_conflict: bool,
) -> (ProjectMetaState, Vec<MetaConflict>) {
    let mut merged = head.clone();
    let mut conflicts: Vec<MetaConflict> = Vec::new();
    let mut push_conflict = |path: String| {
        conflicts.push(MetaConflict {
            reason: format!(
                "3-way metadata conflict on `{path}`: both `main` and beat `{beat_id}` modified it since LCA `{lca_id}`."
            ),
            path,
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

    // Three-way merge `pc_entries` by stable `entry.path` with collection-wide active entry
    // selection merged as ONE independent scalar so concurrent activations NEVER yield two active entries!
    if take.pc_entries != lca.pc_entries {
        if head.pc_entries == lca.pc_entries || head.pc_entries == take.pc_entries {
            merged.pc_entries = take.pc_entries.clone();
        } else {
            let strip_active = |e: &PcEntrypoint| {
                let mut c = e.clone();
                c.active = false;
                c
            };
            let lca_active = lca
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| e.path.as_str());
            let head_active = head
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| e.path.as_str());
            let take_active = take
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| e.path.as_str());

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

            let lca_by_path: BTreeMap<&str, PcEntrypoint> = lca
                .pc_entries
                .iter()
                .map(|e| (e.path.as_str(), strip_active(e)))
                .collect();
            let head_by_path: BTreeMap<&str, PcEntrypoint> = head
                .pc_entries
                .iter()
                .map(|e| (e.path.as_str(), strip_active(e)))
                .collect();
            let take_by_path: BTreeMap<&str, PcEntrypoint> = take
                .pc_entries
                .iter()
                .map(|e| (e.path.as_str(), strip_active(e)))
                .collect();

            let mut all_paths: BTreeSet<&str> = BTreeSet::new();
            all_paths.extend(lca_by_path.keys().copied());
            all_paths.extend(head_by_path.keys().copied());
            all_paths.extend(take_by_path.keys().copied());

            let mut merged_entries: Vec<PcEntrypoint> = Vec::new();
            for p in all_paths {
                let le = lca_by_path.get(p);
                let he = head_by_path.get(p);
                let te = take_by_path.get(p);
                let chosen = if te == le {
                    he.cloned()
                } else if he == le || he == te {
                    te.cloned()
                } else {
                    push_conflict(format!("design/meta/pcEntries/{p}"));
                    if prefer_take_on_conflict {
                        te.cloned()
                    } else {
                        he.cloned()
                    }
                };
                if let Some(mut entry) = chosen {
                    entry.active = merged_active.as_deref() == Some(entry.path.as_str());
                    merged_entries.push(entry);
                }
            }
            // C6 (`P1-06`): Parity with server `compose.rs`: if one branch explicitly activated
            // a `.pc` entry that the other branch deleted, flag `design/meta/activePcEntry`!
            if let Some(ref active_path) = merged_active {
                let active_present = merged_entries.iter().any(|e| e.path == *active_path);
                if !active_present {
                    let head_explicitly_selected_deleted = head_active == Some(active_path.as_str())
                        && head_active != lca_active
                        && !take_by_path.contains_key(active_path.as_str());
                    let take_explicitly_selected_deleted = take_active == Some(active_path.as_str())
                        && take_active != lca_active
                        && !head_by_path.contains_key(active_path.as_str());
                    if head_explicitly_selected_deleted || take_explicitly_selected_deleted {
                        push_conflict("design/meta/activePcEntry".to_string());
                    }
                    if let Some(first) = merged_entries.first_mut() {
                        first.active = true;
                    }
                }
            }
            merged.pc_entries = merged_entries;
        }
    }

    // Three-way merge `design_states` per design ID and per key.
    let mut design_ids: BTreeSet<&str> = BTreeSet::new();
    design_ids.extend(lca.design_states.keys().map(String::as_str));
    design_ids.extend(head.design_states.keys().map(String::as_str));
    design_ids.extend(take.design_states.keys().map(String::as_str));

    let empty_ds = DesignMetaState::default();
    for did in design_ids {
        let lca_has = lca.design_states.contains_key(did);
        let head_has = head.design_states.contains_key(did);
        let take_has = take.design_states.contains_key(did);
        let lds = lca.design_states.get(did).unwrap_or(&empty_ds);
        let hds = head.design_states.get(did).unwrap_or(&empty_ds);
        let tds = take.design_states.get(did).unwrap_or(&empty_ds);
        let mut out_ds = hds.clone();

        if tds.scene != lds.scene {
            if hds.scene == lds.scene || hds.scene == tds.scene {
                out_ds.scene = tds.scene.clone();
            } else {
                push_conflict(format!("design/meta/designs/{did}/scene"));
                if prefer_take_on_conflict {
                    out_ds.scene = tds.scene.clone();
                }
            }
        }
        if tds.active_trigger != lds.active_trigger {
            if hds.active_trigger == lds.active_trigger || hds.active_trigger == tds.active_trigger
            {
                out_ds.active_trigger = tds.active_trigger.clone();
            } else {
                push_conflict(format!("design/meta/designs/{did}/activeTrigger"));
                if prefer_take_on_conflict {
                    out_ds.active_trigger = tds.active_trigger.clone();
                }
            }
        }

        let mut param_keys: BTreeSet<&str> = BTreeSet::new();
        param_keys.extend(lds.params.keys().map(String::as_str));
        param_keys.extend(hds.params.keys().map(String::as_str));
        param_keys.extend(tds.params.keys().map(String::as_str));
        for k in param_keys {
            let lv = lds.params.get(k);
            let hv = hds.params.get(k);
            let tv = tds.params.get(k);
            if tv != lv {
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
                    push_conflict(format!("design/meta/designs/{did}/params/{k}"));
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
        }

        let mut role_keys: BTreeSet<&str> = BTreeSet::new();
        role_keys.extend(lds.roles.keys().map(String::as_str));
        role_keys.extend(hds.roles.keys().map(String::as_str));
        role_keys.extend(tds.roles.keys().map(String::as_str));
        for k in role_keys {
            let lv = lds.roles.get(k);
            let hv = hds.roles.get(k);
            let tv = tds.roles.get(k);
            if tv != lv {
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
                    push_conflict(format!("design/meta/designs/{did}/roles/{k}"));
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
        }

        // C6 (`P1-06`): Preserve intentionally empty `design_states` membership via explicit
        // 3-way presence logic instead of dropping any entry whose fields equal `empty_ds`!
        let keep_member = match (lca_has, head_has, take_has) {
            (_, true, true) => true,
            (_, false, false) => false,
            (false, true, false) | (false, false, true) => true,
            (true, true, false) => {
                if hds == lds {
                    false
                } else {
                    push_conflict(format!("design/meta/designs/{did}"));
                    !prefer_take_on_conflict
                }
            }
            (true, false, true) => {
                if tds == lds {
                    false
                } else {
                    push_conflict(format!("design/meta/designs/{did}"));
                    prefer_take_on_conflict
                }
            }
        };
        if keep_member {
            merged.design_states.insert(did.to_string(), out_ds);
        } else {
            merged.design_states.remove(did);
        }
    }

    conflicts.sort();
    conflicts.dedup();
    (merged, conflicts)
}

/// Unified effective intent of a Take relative to `main`, shared identically by:
/// - Manifest projection
/// - `prepare_keep`
/// - `confirm_metadata`
/// - `keep_take`
///
/// Guarantees that a Take forked from a conflicted ancestor Take computes the EXACT same
/// effective files, pending deletes, effective metadata, and review SHA-256 everywhere!
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveTakeIntent {
    pub ref_name: String,
    pub draft_beat_id: String,
    pub main_beat_id: String,
    pub lca_beat_id: String,
    pub effective_tree: BTreeMap<WorkspacePath, DocRef>,
    pub effective_meta: ProjectMetaState,
    pub changed_files: BTreeSet<WorkspacePath>,
    pub pending_deletes: BTreeSet<WorkspacePath>,
    pub changed_meta_paths: Vec<String>,
    pub unresolved_meta_conflicts: Vec<MetaConflict>,
    pub effective_review_sha256: String,
    pub main_tree_sha256: String,
}

impl EffectiveTakeIntent {
    /// Compute the single canonical effective Take intent for `ref_name` against `main`.
    pub fn compute(graph: &HistoryGraph, ref_name: &str) -> Result<Self, CommitError> {
        let draft_beat_id = graph
            .resolve_ref(ref_name)
            .ok_or_else(|| HistoryError::UnknownRef(ref_name.to_string()))?
            .to_string();
        let main_beat_id = graph
            .resolve_ref(MAIN_REF)
            .ok_or_else(|| HistoryError::UnknownRef(MAIN_REF.to_string()))?
            .to_string();
        let lca_beat_id =
            graph
                .lca_beat(&main_beat_id, &draft_beat_id)
                .ok_or_else(|| CommitError::MissingLca {
                    main_ref: MAIN_REF.to_string(),
                    take_ref: ref_name.to_string(),
                })?;

        let lca_tree = graph
            .tree_for_beat(&lca_beat_id)
            .ok_or_else(|| HistoryError::UnknownBeat(lca_beat_id.clone()))?;
        let main_tree = graph
            .tree_for_beat(&main_beat_id)
            .ok_or_else(|| HistoryError::UnknownBeat(main_beat_id.clone()))?;
        let draft_tree = graph
            .tree_for_beat(&draft_beat_id)
            .ok_or_else(|| HistoryError::UnknownBeat(draft_beat_id.clone()))?;

        // 1. Compute effective file tree (3-way over LCA, main, draft; Take wins on modified files
        //    relative to LCA, main additions untouched by Take are preserved).
        let mut effective_tree = main_tree.docs.clone();
        let mut changed_files = BTreeSet::new();
        let mut pending_deletes = BTreeSet::new();

        let mut all_paths: BTreeSet<&WorkspacePath> = BTreeSet::new();
        all_paths.extend(lca_tree.docs.keys());
        all_paths.extend(main_tree.docs.keys());
        all_paths.extend(draft_tree.docs.keys());

        for p in all_paths {
            let lca_ref = lca_tree.docs.get(p);
            let main_ref = main_tree.docs.get(p);
            let draft_ref = draft_tree.docs.get(p);
            if draft_ref != lca_ref {
                // Take explicitly touched this path since LCA.
                match draft_ref {
                    Some(dr) => {
                        effective_tree.insert(p.clone(), dr.clone());
                        if main_ref != Some(dr) {
                            changed_files.insert(p.clone());
                        }
                    }
                    None => {
                        effective_tree.remove(p);
                        if main_ref.is_some() {
                            pending_deletes.insert(p.clone());
                        }
                    }
                }
            }
        }

        // 2. Compute effective metadata AND unresolved conflicts using beat-owned ConflictProvenance.
        //    When a `ResolvedTombstone` records the `acknowledged_main_meta` snapshot that the
        //    reviewer explicitly confirmed against, re-anchor the 3-way comparison on that
        //    acknowledged snapshot so re-preparing Keep NEVER recreates the resolved conflict
        //    unless `main` advances further!
        let provenance = graph.resolve_conflict_provenance(&draft_beat_id);
        let (merged_meta, unresolved_meta_conflicts) = match provenance {
            ConflictProvenance::ResolvedTombstone {
                acknowledged_main_meta: Some(ack_main),
            } => three_way_merge_project_meta(
                &ack_main,
                &main_tree.meta,
                &draft_tree.meta,
                &draft_beat_id,
                &lca_beat_id,
                true,
            ),
            ConflictProvenance::ResolvedTombstone {
                acknowledged_main_meta: None,
            } => three_way_merge_project_meta(
                &lca_tree.meta,
                &main_tree.meta,
                &draft_tree.meta,
                &draft_beat_id,
                &lca_beat_id,
                true,
            ),
            ConflictProvenance::Unresolved { mut conflicts } => {
                let (merged, live_conflicts) = three_way_merge_project_meta(
                    &lca_tree.meta,
                    &main_tree.meta,
                    &draft_tree.meta,
                    &draft_beat_id,
                    &lca_beat_id,
                    true,
                );
                conflicts.extend(live_conflicts);
                conflicts.sort();
                conflicts.dedup();
                (merged, conflicts)
            }
            ConflictProvenance::Inherited => three_way_merge_project_meta(
                &lca_tree.meta,
                &main_tree.meta,
                &draft_tree.meta,
                &draft_beat_id,
                &lca_beat_id,
                true,
            ),
        };

        let changed_meta_paths = collect_meta_changed_field_paths(&main_tree.meta, &merged_meta);
        let effective_review_sha256 = compute_tree_and_meta_sha256(&effective_tree, &merged_meta);
        let main_tree_sha256 = compute_tree_and_meta_sha256(&main_tree.docs, &main_tree.meta);

        Ok(Self {
            ref_name: ref_name.to_string(),
            draft_beat_id,
            main_beat_id,
            lca_beat_id,
            effective_tree,
            effective_meta: merged_meta,
            changed_files,
            pending_deletes,
            changed_meta_paths,
            unresolved_meta_conflicts,
            effective_review_sha256,
            main_tree_sha256,
        })
    }
}

/// Deterministic canonical SHA-256 over a `(tree, meta)` snapshot.
pub fn compute_tree_and_meta_sha256(
    tree: &BTreeMap<WorkspacePath, DocRef>,
    meta: &ProjectMetaState,
) -> String {
    let mut buf = String::new();
    for (p, r) in tree {
        buf.push_str(p.as_str());
        buf.push(':');
        buf.push_str(&r.sha256);
        buf.push('\n');
    }
    buf.push_str("--meta--\n");
    if let Ok(meta_json) = serde_json::to_string(meta) {
        buf.push_str(&meta_json);
    }
    sha256_hex(buf.as_bytes())
}

/// Result of attempting a pure stale `.pc` 3-way AST merge against [`Reconciler`]'s
/// incarnation history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StalePcReplaceOutcome {
    /// Clean 3-way AST merge succeeded (or head matched base).
    Merged { content: String, merged_any: bool },
    /// Rejected because an intervening deletion/recreation occurred between `base_rev` and
    /// `current_rev`, or the file was deleted, or AST merge had symbol-level conflicts under
    /// `RejectOnConflict`.
    Rejected {
        reason: String,
        conflicts: Vec<FieldConflict>,
    },
}

/// Pure, incarnation-bounded 3-way `.pc` AST merge for a stale `PcReplace`.
///
/// Enforces the hard invariant: if `path` had ANY deletion/absence between `base_rev` and
/// `current_rev` (`reconciler.pc_incarnations().had_absence_between(...)`), 3-way merge is
/// **immediately rejected** even if the AST edits are syntactically disjoint!
pub fn resolve_stale_pc_replace(
    reconciler: &Reconciler,
    path: &PcRelPath,
    base_rev: u64,
    current_rev: u64,
    head_source: Option<&str>,
    incoming_source: &str,
    policy: ConflictPolicy,
) -> StalePcReplaceOutcome {
    if reconciler
        .incarnations()
        .had_absence_between(path, base_rev, current_rev)
    {
        let ws_path = path.to_workspace_path();
        return StalePcReplaceOutcome::Rejected {
            reason: format!(
                "`{}` was deleted or recreated between rev {base_rev} and rev {current_rev}; refusing cross-incarnation 3-way merge",
                ws_path.as_str()
            ),
            conflicts: vec![FieldConflict {
                path: ws_path.as_str().to_string(),
                detail: ConflictReason::ConcurrentWrite {
                    conflicting_rev: current_rev,
                    by_actor: "workspace".to_string(),
                    conflicting_path: ws_path.into_string(),
                },
            }],
        };
    }

    let base_entry = reconciler.incarnations().source_at_rev(path, base_rev);
    let current_inc = reconciler.incarnations().current_incarnation(path);
    let (Some((base_inc, bs)), Some(hs)) = (base_entry, head_source) else {
        let ws_path = path.to_workspace_path();
        return StalePcReplaceOutcome::Rejected {
            reason: format!(
                "missing base or head snapshot for `{}` at rev {base_rev}",
                ws_path.as_str()
            ),
            conflicts: vec![FieldConflict {
                path: ws_path.as_str().to_string(),
                detail: ConflictReason::ConcurrentWrite {
                    conflicting_rev: current_rev,
                    by_actor: "workspace".to_string(),
                    conflicting_path: ws_path.into_string(),
                },
            }],
        };
    };
    if current_inc != Some(base_inc) {
        let ws_path = path.to_workspace_path();
        return StalePcReplaceOutcome::Rejected {
            reason: format!(
                "`{}` changed incarnation between rev {base_rev} ({:?}) and rev {current_rev} ({:?})",
                ws_path.as_str(),
                base_inc,
                current_inc
            ),
            conflicts: vec![FieldConflict {
                path: ws_path.as_str().to_string(),
                detail: ConflictReason::ConcurrentWrite {
                    conflicting_rev: current_rev,
                    by_actor: "workspace".to_string(),
                    conflicting_path: ws_path.into_string(),
                },
            }],
        };
    }

    if bs == hs {
        return StalePcReplaceOutcome::Merged {
            content: incoming_source.to_string(),
            merged_any: false,
        };
    }

    let (Ok(bd), Ok(hd), Ok(inc)) = (
        paperclip::parse_document(bs, path.as_str()),
        paperclip::parse_document(hs, path.as_str()),
        paperclip::parse_document(incoming_source, path.as_str()),
    ) else {
        let ws_path = path.to_workspace_path();
        return StalePcReplaceOutcome::Rejected {
            reason: format!("failed to parse `{}` for 3-way AST merge", ws_path.as_str()),
            conflicts: vec![FieldConflict {
                path: ws_path.as_str().to_string(),
                detail: ConflictReason::ConcurrentWrite {
                    conflicting_rev: current_rev,
                    by_actor: "workspace".to_string(),
                    conflicting_path: ws_path.into_string(),
                },
            }],
        };
    };

    let mres = paperclip::graft::merge_pc_documents(&bd, &hd, &inc);
    if mres.conflicts.is_empty() || policy == ConflictPolicy::LastWriteWins {
        let merged_text = paperclip::serialize_document(&mres.merged);
        StalePcReplaceOutcome::Merged {
            content: merged_text,
            merged_any: true,
        }
    } else {
        let conflicts = mres
            .conflicts
            .into_iter()
            .map(|c| {
                let sym_path = format!("pc/{}/{}", path.as_str(), c.symbol_name);
                FieldConflict {
                    path: sym_path.clone(),
                    detail: ConflictReason::ConcurrentWrite {
                        conflicting_rev: current_rev,
                        by_actor: "studio".to_string(),
                        conflicting_path: sym_path,
                    },
                }
            })
            .collect();
        StalePcReplaceOutcome::Rejected {
            reason: format!(
                "3-way AST merge conflict on `pc/{}` between rev {base_rev} and rev {current_rev}",
                path.as_str()
            ),
            conflicts,
        }
    }
}

/// A single atomic file mutation inside a [`CommitIntent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FileMutation {
    PutText {
        path: WorkspacePath,
        content: String,
        media_type: String,
        publish_to_host: bool,
    },
    PutBlob {
        path: WorkspacePath,
        bytes: Vec<u8>,
        media_type: String,
        publish_to_host: bool,
    },
    Delete {
        path: WorkspacePath,
        delete_from_host: bool,
    },
}

/// Typed mutation intents accepted by the single `WorkspaceCommitKernel::execute(...)`
/// entry point in `dotwork-workspace-store`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CommitIntent {
    /// Direct workspace mutation batch (reconciler, Studio UI, MCP, or `/tx`).
    MutateBatch {
        target_ref: String,
        actor: Actor,
        session_id: Option<String>,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
        label: String,
        files: Vec<FileMutation>,
        meta: Option<ProjectMetaState>,
        extra_touched_paths: Vec<String>,
    },
    /// Keep a Take onto `main` after verifying its [`crate::receipts::PreparedKeepBasis`] receipt.
    KeepTake {
        ref_name: String,
        actor: Actor,
        session_id: Option<String>,
        expected_beat_id: String,
        expected_review_sha256: String,
    },
    /// Confirm/resolve hydrated metadata conflicts on a Take beat, writing a durable
    /// `ConflictProvenance::ResolvedTombstone`.
    ConfirmTakeMetadata {
        ref_name: String,
        actor: Actor,
        expected_beat_id: String,
        expected_review_sha256: String,
        resolved_meta: ProjectMetaState,
        resolved_paths: Vec<String>,
    },
    /// Navigate (`undo` / `redo` / `restore`) on a target ref.
    Navigate {
        target_ref: String,
        actor: Actor,
        action: NavigateAction,
    },
    /// Ingest external host-disk changes detected by the file watcher.
    ExternalDiskIngest {
        actor: Actor,
        files: Vec<FileMutation>,
        label: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NavigateAction {
    Undo,
    Redo,
    Restore { beat_id: String },
}

/// Out-of-kernel host side effects emitted by a committed beat and executed durably by
/// `HostDiskPublisher` (`shared/rust/durable` `sqlite`) in `dotwork-workspace-store`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceEffect {
    WriteHostFile {
        workspace_path: WorkspacePath,
        canonical_dst: String,
        bytes: Vec<u8>,
        sha256: String,
    },
    RemoveHostFile {
        workspace_path: WorkspacePath,
        canonical_dst: String,
    },
    RecordHostDiskProvenance {
        beat_id: String,
        path: WorkspacePath,
        state: HostDiskState,
    },
    EmitWorkspaceEvent {
        rev: u64,
        ref_name: String,
        outcome: CommitOutcome,
    },
}
