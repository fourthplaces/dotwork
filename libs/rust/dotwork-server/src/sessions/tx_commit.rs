//! Single authoritative `StateOp` staging, commit, disk-flush, and reactor pipeline.
//!
//! All workspace mutation entry points (`reconcile_batch_core`, `reconcile_channel_batch_with_epoch`,
//! `reconcile_channel_undo_or_redo`) converge here so staging, inverse generation, `pc_entries`
//! synchronization, `WorkspaceTransaction` commit, monotonic `s.rev = commit.rev`, echo-suppression
//! hashing, disk persistence, reactors, and room anchor reconciliation stay 100% identical.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::channel::BlobStore;
use crate::dotproj::PcEntrypoint;
use crate::reconciler::{Actor, StateOp};
use crate::workspace_reactors::{ReactorReport, WorkspaceChangeReason, WorkspaceReactorRegistry};
use crate::workspace_store::{
    DocOp, RetentionPolicy, WorkspaceReader, WorkspaceTransaction,
};

use super::channel_ops::{
    collect_doc_source_ids, dedupe_element_names, record_studio_pc_hashes,
    sanitize_workspace_write_path,
};
use super::coordination::apply_design_op_with_inverse;
use super::{Session, SessionDesign};

#[derive(Debug, Clone, Copy)]
pub(super) struct StateOpCommitOptions {
    pub allow_workspace_ops: bool,
    pub strict_design_ops: bool,
    pub require_existing_pc_on_remove: bool,
    pub validate_pc_replace_syntax: bool,
    pub dedupe_element_names: bool,
    pub reattach_room_anchors: bool,
    /// M31 (`P0-04`): True when callers already normalized `StateOp::PcReplace`/`PcRemove` paths
    /// via typed [`PcRelPath`] so `commit_validated_state_ops` NEVER strips `pc/` a second time!
    pub pc_paths_normalized: bool,
}

pub(super) struct CommittedStateOps {
    pub rev: u64,
    pub epoch: u64,
    pub forward_applied: Vec<StateOp>,
    pub inverse_stack: Vec<StateOp>,
    pub changed_files: Vec<String>,
    pub pc_touched: bool,
    pub combined_remap: BTreeMap<String, String>,
    pub reactor_report: ReactorReport,
    pub anchors_changed: bool,
    /// M35 (`P1-04`): Effective metadata [`FieldPath`]s mutated by this commit (including induced
    /// `pc_entries` / `activePcEntry` and post-reactor metadata changes) for reconciler history.
    pub induced_meta_paths: Vec<crate::reconciler::FieldPath>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn commit_validated_state_ops(
    s: &mut Session,
    workspace_id: &str,
    blobs: &BlobStore,
    reactors: &WorkspaceReactorRegistry,
    allowed_roots: &[PathBuf],
    actor: &Actor,
    caller_session_id: Option<&str>,
    label: &str,
    validated_ops: Vec<StateOp>,
    now_ms: u64,
    opts: StateOpCommitOptions,
) -> Result<CommittedStateOps, String> {
    let pre_commit_meta = s.workspace.meta().clone();
    // Stage mutations per file so validation errors remain 100% atomic.
    let mut staged_pc: BTreeMap<String, paperclip::Document> = BTreeMap::new();
    // Store parsed Document alongside raw source so PcReplace never double-parses!
    let mut staged_pc_raw: BTreeMap<String, (String, Option<paperclip::Document>)> =
        BTreeMap::new();
    let mut staged_pc_removed: Vec<String> = Vec::new();
    // C6 audit (`P0-07`): Track EVERY `.pc` path deleted during this batch even if a subsequent
    // `PcReplace` in the SAME batch recreates it so `pc_incarnations` ALWAYS records the deletion
    // tombstone and bumps `IncarnationId`!
    let mut pc_incarnation_breaks: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    let mut staged_ws_text: BTreeMap<String, String> = BTreeMap::new();
    let mut staged_ws_blob: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
    let mut staged_ws_removed: Vec<String> = Vec::new();
    // Lazily clone `s.designs` ONLY if a Design op is actually present in the batch.
    let mut staged_designs: Option<Vec<SessionDesign>> = None;
    let mut forward_applied: Vec<StateOp> = Vec::with_capacity(validated_ops.len());
    let mut inverse_stack: Vec<StateOp> = Vec::with_capacity(validated_ops.len());

    for op in validated_ops {
        match op {
            StateOp::Pc { path, op: pc_op } => {
                // M33 (`P0-01`): Honor `pc_paths_normalized` in EVERY `StateOp::Pc*` branch so
                // canonical Undo/Redo/Revert AST mutations on staged nested `pc/pc/<file>.pc`
                // NEVER re-run client-input normalization and redirect to root `pc/<file>.pc`!
                let clean = if opts.pc_paths_normalized {
                    path.clone()
                } else {
                    s.normalize_pc_rel(&path)
                };
                if clean.is_empty() || clean.contains("..") {
                    return Err(format!("Invalid .pc path \"{path}\"."));
                }
                let doc = match staged_pc.entry(clean.clone()) {
                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::btree_map::Entry::Vacant(e) => {
                        let parsed = if let Some((raw, pre_parsed)) = staged_pc_raw.remove(&clean) {
                            match pre_parsed {
                                Some(d) => d,
                                None => paperclip::parse_document(&raw, &clean)
                                    .map_err(|err| err.to_string())?,
                            }
                        } else {
                            let full = format!("pc/{clean}");
                            let src = s.workspace.read_text(&full).ok_or_else(|| {
                                format!("Paperclip file \"{full}\" not found in session.")
                            })?;
                            paperclip::parse_document(&src, &clean)
                                .map_err(|err| err.to_string())?
                        };
                        e.insert(parsed)
                    }
                };
                let inv_pc = paperclip::apply_mutation_with_inverse(doc, &pc_op).ok_or_else(
                    || {
                        format!(
                            "Mutation op did not match any node in \"pc/{clean}\": {pc_op:?}"
                        )
                    },
                )?;
                forward_applied.push(StateOp::Pc {
                    path: clean.clone(),
                    op: pc_op,
                });
                inverse_stack.push(StateOp::Pc {
                    path: clean,
                    op: inv_pc,
                });
            }
            StateOp::PcReplace { path, content } => {
                let clean = if opts.pc_paths_normalized {
                    path.clone()
                } else {
                    s.normalize_pc_rel(&path)
                };
                if clean.is_empty() || clean.contains("..") {
                    return Err(format!("Invalid .pc path \"{path}\"."));
                }
                let parsed = if opts.validate_pc_replace_syntax {
                    Some(
                        paperclip::parse_document(&content, &clean)
                            .map_err(|err| err.to_string())?,
                    )
                } else {
                    paperclip::parse_document(&content, &clean).ok()
                };
                let full = format!("pc/{clean}");
                let prev = staged_pc
                    .remove(&clean)
                    .map(|d| paperclip::serialize_document(&d))
                    .or_else(|| staged_pc_raw.get(&clean).map(|(raw, _)| raw.clone()))
                    .or_else(|| s.workspace.read_text(&full));
                staged_pc_removed.retain(|p| p != &clean);
                staged_pc_raw.insert(clean.clone(), (content.clone(), parsed));
                forward_applied.push(StateOp::PcReplace {
                    path: clean.clone(),
                    content,
                });
                match prev {
                    Some(old_text) => inverse_stack.push(StateOp::PcReplace {
                        path: clean,
                        content: old_text,
                    }),
                    None => inverse_stack.push(StateOp::PcRemove { path: clean }),
                }
            }
            StateOp::PcRemove { path } => {
                let clean = if opts.pc_paths_normalized {
                    path.clone()
                } else {
                    s.normalize_pc_rel(&path)
                };
                if clean.is_empty() || clean.contains("..") {
                    return Err(format!("Invalid .pc path \"{path}\"."));
                }
                let full = format!("pc/{clean}");
                let prev = staged_pc
                    .remove(&clean)
                    .map(|d| paperclip::serialize_document(&d))
                    .or_else(|| staged_pc_raw.remove(&clean).map(|(raw, _)| raw))
                    .or_else(|| s.workspace.read_text(&full));
                if opts.require_existing_pc_on_remove && prev.is_none() {
                    return Err(format!("Paperclip file \"{full}\" not found to remove."));
                }
                staged_pc_removed.push(clean.clone());
                pc_incarnation_breaks.insert(clean.clone());
                forward_applied.push(StateOp::PcRemove {
                    path: clean.clone(),
                });
                if let Some(old_text) = prev {
                    inverse_stack.push(StateOp::PcReplace {
                        path: clean,
                        content: old_text,
                    });
                }
            }
            StateOp::Design { design_id, op: dop } => {
                let designs = staged_designs.get_or_insert_with(|| s.designs.clone());
                let target_id = if design_id.trim().is_empty() {
                    s.active_design_id.clone()
                } else {
                    design_id
                };
                let idx = designs
                    .iter()
                    .position(|d| d.id == target_id)
                    .or((!designs.is_empty()).then_some(0))
                    .ok_or_else(|| format!("Design \"{target_id}\" not found in session."))?;
                let d = &mut designs[idx];
                let actual_id = d.id.clone();
                let inv_d = apply_design_op_with_inverse(d, &dop);
                if opts.strict_design_ops && inv_d.is_none() {
                    return Err(format!("Design op failed: {dop:?}"));
                }
                forward_applied.push(StateOp::Design {
                    design_id: actual_id.clone(),
                    op: dop,
                });
                if let Some(inv) = inv_d {
                    inverse_stack.push(StateOp::Design {
                        design_id: actual_id,
                        op: inv,
                    });
                }
            }
            StateOp::WorkspaceText { path, content } => {
                if !opts.allow_workspace_ops {
                    return Err(
                        "WorkspaceText/Blob/Remove ops are supported via channel reconciler batches."
                            .to_string(),
                    );
                }
                let clean = sanitize_workspace_write_path(&path, true)?;
                let prev = staged_ws_text
                    .get(&clean)
                    .cloned()
                    .or_else(|| s.workspace.read_text(&clean));
                staged_ws_removed.retain(|p| p != &clean);
                staged_ws_blob.remove(&clean);
                staged_ws_text.insert(clean.clone(), content.clone());
                forward_applied.push(StateOp::WorkspaceText {
                    path: clean.clone(),
                    content,
                });
                match prev {
                    Some(old) => inverse_stack.push(StateOp::WorkspaceText {
                        path: clean,
                        content: old,
                    }),
                    None => inverse_stack.push(StateOp::WorkspaceRemove { path: clean }),
                }
            }
            StateOp::WorkspaceBlob { path, sha256 } => {
                if !opts.allow_workspace_ops {
                    return Err(
                        "WorkspaceText/Blob/Remove ops are supported via channel reconciler batches."
                            .to_string(),
                    );
                }
                let clean = sanitize_workspace_write_path(&path, false)?;
                let (mime, bytes) = blobs
                    .get_with_dir(workspace_id, &sha256, s.source_path.as_deref())
                    .ok_or_else(|| {
                        format!(
                            "Workspace blob \"{sha256}\" for \"{clean}\" not found in workspace."
                        )
                    })?;
                let prev_blob = staged_ws_blob.get(&clean).cloned().or_else(|| {
                    s.workspace.read_bytes(&clean).map(|b| {
                        let prev_mime = s
                            .workspace
                            .doc_ref(&clean)
                            .map(|r| r.media_type.clone())
                            .unwrap_or_else(|| "application/octet-stream".to_string());
                        (prev_mime, b.to_vec())
                    })
                });
                staged_ws_removed.retain(|p| p != &clean);
                staged_ws_text.remove(&clean);
                staged_ws_blob.insert(clean.clone(), (mime, bytes));
                forward_applied.push(StateOp::WorkspaceBlob {
                    path: clean.clone(),
                    sha256,
                });
                match prev_blob {
                    Some((prev_mime, prev_bytes)) => {
                        let prev_ref = blobs.put_in_dir(
                            workspace_id,
                            &prev_bytes,
                            &clean,
                            Some(&prev_mime),
                            s.source_path.as_deref(),
                        )?;
                        inverse_stack.push(StateOp::WorkspaceBlob {
                            path: clean,
                            sha256: prev_ref.sha256,
                        });
                    }
                    None => inverse_stack.push(StateOp::WorkspaceRemove { path: clean }),
                }
            }
            StateOp::WorkspaceRemove { path } => {
                if !opts.allow_workspace_ops {
                    return Err(
                        "WorkspaceText/Blob/Remove ops are supported via channel reconciler batches."
                            .to_string(),
                    );
                }
                let clean = sanitize_workspace_write_path(&path, true)?;
                let prev_text = staged_ws_text
                    .remove(&clean)
                    .or_else(|| s.workspace.read_text(&clean));
                let prev_blob = if prev_text.is_none() {
                    staged_ws_blob.remove(&clean).or_else(|| {
                        s.workspace.read_bytes(&clean).map(|b| {
                            let prev_mime = s
                                .workspace
                                .doc_ref(&clean)
                                .map(|r| r.media_type.clone())
                                .unwrap_or_else(|| "application/octet-stream".to_string());
                            (prev_mime, b.to_vec())
                        })
                    })
                } else {
                    None
                };
                staged_ws_removed.push(clean.clone());
                forward_applied.push(StateOp::WorkspaceRemove {
                    path: clean.clone(),
                });
                if let Some(old_text) = prev_text {
                    inverse_stack.push(StateOp::WorkspaceText {
                        path: clean,
                        content: old_text,
                    });
                } else if let Some((prev_mime, prev_bytes)) = prev_blob {
                    let prev_ref = blobs.put_in_dir(
                        workspace_id,
                        &prev_bytes,
                        &clean,
                        Some(&prev_mime),
                        s.source_path.as_deref(),
                    )?;
                    inverse_stack.push(StateOp::WorkspaceBlob {
                        path: clean,
                        sha256: prev_ref.sha256,
                    });
                }
            }
        }
    }

    inverse_stack.reverse();
    let pc_touched =
        !staged_pc.is_empty() || !staged_pc_raw.is_empty() || !staged_pc_removed.is_empty();

    // Stage all in-memory session mutations (`designs`, `pc_entries`, remaps, anchor reattaches)
    // until AFTER `s.workspace.commit(tx)?` succeeds so a failed transaction leaves zero partial state.
    let mut staged_pc_entries: Option<Vec<PcEntrypoint>> = if pc_touched {
        Some(s.pc_entries.clone())
    } else {
        None
    };
    let mut staged_remaps: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut staged_anchor_reattaches: Vec<(
        String,
        std::collections::HashSet<String>,
        BTreeMap<String, String>,
    )> = Vec::new();

    let mut tx = WorkspaceTransaction::new(actor.id.clone(), actor.history_by(), label);
    tx.style_id = s.last_style_id.clone();

    let mut changed_files: Vec<String> = Vec::new();
    let mut changed_full_paths: Vec<String> = Vec::new();
    let mut committed_pc_hashes: Vec<(String, String)> = Vec::new();
    let mut written_pc_files: Vec<(String, String)> = Vec::new();
    let mut touched_pc_paths: Vec<String> = Vec::new();
    let mut combined_remap: BTreeMap<String, String> = BTreeMap::new();

    let is_external_fs = actor.id == "tool:fs-watch" || actor.id == "p:filesystem";

    let upsert_pc_entry = |pc_entries: &mut Vec<PcEntrypoint>, clean: &str, target: String| {
        if let Some(existing) = pc_entries.iter_mut().find(|e| e.path == clean) {
            existing.target = target;
        } else {
            let stem = Path::new(clean)
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or("main")
                .to_string();
            pc_entries.push(PcEntrypoint {
                id: stem.clone(),
                path: clean.to_string(),
                target,
                label: stem,
                active: false,
            });
        }
    };

    for (clean, mut doc) in staged_pc {
        let remap = if opts.dedupe_element_names {
            dedupe_element_names(&mut doc)
        } else {
            BTreeMap::new()
        };
        if !remap.is_empty() {
            staged_remaps.push((clean.clone(), remap.clone()));
            combined_remap.extend(remap.clone());
        }
        if opts.reattach_room_anchors {
            let present_ids = collect_doc_source_ids(&doc);
            staged_anchor_reattaches.push((clean.clone(), present_ids, remap));
        }
        if let Some(entries) = staged_pc_entries.as_mut() {
            upsert_pc_entry(entries, &clean, doc.effective_target().to_string());
        }
        let serialized = paperclip::serialize_document(&doc);
        let full = format!("pc/{clean}");
        touched_pc_paths.push(clean.clone());
        if !is_external_fs {
            committed_pc_hashes.push((
                clean.clone(),
                crate::dotproj::sha256_hex(serialized.as_bytes()),
            ));
            written_pc_files.push((clean.clone(), serialized.clone()));
        }
        tx.ops.push(DocOp::PutText {
            path: full.clone(),
            content: serialized,
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        if !changed_files.contains(&clean) {
            changed_files.push(clean);
        }
        if !changed_full_paths.contains(&full) {
            changed_full_paths.push(full);
        }
    }

    for (clean, (raw, parsed_opt)) in staged_pc_raw {
        if let Some(doc) = parsed_opt {
            if let Some(entries) = staged_pc_entries.as_mut() {
                upsert_pc_entry(entries, &clean, doc.effective_target().to_string());
            }
            if opts.reattach_room_anchors {
                let present_ids = collect_doc_source_ids(&doc);
                staged_anchor_reattaches.push((clean.clone(), present_ids, BTreeMap::new()));
            }
        }
        let full = format!("pc/{clean}");
        touched_pc_paths.push(clean.clone());
        if !is_external_fs {
            committed_pc_hashes.push((
                clean.clone(),
                crate::dotproj::sha256_hex(raw.as_bytes()),
            ));
            written_pc_files.push((clean.clone(), raw.clone()));
        }
        tx.ops.push(DocOp::PutText {
            path: full.clone(),
            content: raw,
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        if !changed_files.contains(&clean) {
            changed_files.push(clean);
        }
        if !changed_full_paths.contains(&full) {
            changed_full_paths.push(full);
        }
    }

    for clean in &staged_pc_removed {
        let full = format!("pc/{clean}");
        if let Some(entries) = staged_pc_entries.as_mut() {
            entries.retain(|e| e.path != *clean);
        }
        touched_pc_paths.push(clean.clone());
        tx.ops.push(DocOp::Delete { path: full.clone() });
        if !changed_files.contains(clean) {
            changed_files.push(clean.clone());
        }
        if !changed_full_paths.contains(&full) {
            changed_full_paths.push(full);
        }
    }

    for (clean, content) in staged_ws_text {
        let media_type = if clean.ends_with(".js") || clean.ends_with(".ts") {
            Some("text/javascript".to_string())
        } else if clean.ends_with(".json") {
            Some("application/json".to_string())
        } else {
            Some("text/plain".to_string())
        };
        tx.ops.push(DocOp::PutText {
            path: clean.clone(),
            content,
            media_type,
            retention: Some(RetentionPolicy::Versioned),
        });
        if !changed_files.contains(&clean) {
            changed_files.push(clean.clone());
        }
        if !changed_full_paths.contains(&clean) {
            changed_full_paths.push(clean);
        }
    }

    for (clean, (mime, bytes)) in staged_ws_blob {
        tx.ops.push(DocOp::PutBlob {
            path: clean.clone(),
            bytes,
            media_type: Some(mime),
            retention: Some(RetentionPolicy::Versioned),
        });
        if !changed_files.contains(&clean) {
            changed_files.push(clean.clone());
        }
        if !changed_full_paths.contains(&clean) {
            changed_full_paths.push(clean);
        }
    }

    for clean in &staged_ws_removed {
        tx.ops.push(DocOp::Delete {
            path: clean.clone(),
        });
        if !changed_files.contains(clean) {
            changed_files.push(clean.clone());
        }
        if !changed_full_paths.contains(clean) {
            changed_full_paths.push(clean.clone());
        }
    }

    // P0-1: Route reconciled `.pc` commits through the SAME OS-locked, freshness-verified,
    // prior-checked publication path as Keep and `/tx` so an uningested IDE disk edit can NEVER
    // be silently overwritten by a Studio mutation!
    let will_flush_pc = !is_external_fs
        && !s.is_archive_session()
        && (!written_pc_files.is_empty() || !staged_pc_removed.is_empty());
    let held_persist_lock = if will_flush_pc {
        if let Some(root) = s.draft_persist_anchor().map(std::path::Path::to_path_buf) {
            let dir = super::live_draft::live_draft_persist_dir(&root);
            Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
        } else {
            None
        }
    } else {
        None
    };
    let verified_prior_fps: Option<std::collections::BTreeMap<std::path::PathBuf, String>> =
        if will_flush_pc {
            let pc_ws_paths: Vec<String> = touched_pc_paths
                .iter()
                .map(|clean| format!("pc/{clean}"))
                .collect();
            let pre_fps: std::collections::BTreeMap<String, String> = pc_ws_paths
                .iter()
                .filter_map(|p| s.observed_pc_disk_fp(p).map(|fp| (p.clone(), fp)))
                .collect();
            Some(super::live_draft::verify_disk_matches_snapshot_fps(
                s,
                &pc_ws_paths,
                &pre_fps,
            )?)
        } else {
            None
        };

    // Single authoritative workspace commit & monotonic revision sync (`s.rev == workspace.rev()`).
    // If `s.workspace.commit(tx)` fails, none of `s.designs`, `s.pc_entries`, `s.roster`,
    // `s.reconciler`, or `s.room` have been mutated.
    let candidate_meta = s.capture_meta_with(
        staged_designs.as_deref(),
        staged_pc_entries.as_deref(),
    );
    // M35 (`P1-04`, `P1-05`): Authorize BOTH the staged metadata delta AND any reactor-inferred
    // engine change (e.g. Brushwork `.dwpt` write inferring `engine = "particle"`) against active
    // locks & leases BEFORE committing so no reconciled operation can bypass `design/meta/*` locks!
    if !is_external_fs {
        let mut actual_meta_fps: Vec<crate::reconciler::FieldPath> =
            crate::history_engine::compose::collect_meta_changed_field_paths(
                &pre_commit_meta,
                &candidate_meta,
            )
            .into_iter()
            .map(|p| crate::reconciler::FieldPath::parse(&p))
            .collect();
        let touches_brushwork = changed_full_paths
            .iter()
            .any(|p| p.starts_with("brushwork/") || p.ends_with(".dwpt"))
            || written_pc_files.iter().any(|(_, src)| {
                src.lines().any(|line| {
                    let t = line.trim();
                    t == "target brushwork"
                        || t == "target dotwork/brushwork"
                        || t.starts_with("target brushwork ")
                        || t.starts_with("target dotwork/brushwork ")
                })
            });
        if touches_brushwork && candidate_meta.engine.as_deref() != Some("particle") {
            let eng_fp = crate::reconciler::FieldPath::parse("design/meta/engine");
            if !actual_meta_fps.contains(&eng_fp) {
                actual_meta_fps.push(eng_fp);
            }
        }
        if !actual_meta_fps.is_empty() {
            if let Err(conflicts) = s.reconciler.check_locks_and_leases_for_paths(
                actor,
                caller_session_id,
                &actual_meta_fps,
                now_ms,
            ) {
                let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
                return Err(format!(
                    "Blocked by lock or lease on induced metadata path(s): {}",
                    paths.join(", ")
                ));
            }
        }
    }
    tx.next_meta = Some(candidate_meta);
    let prev_undo = s.workspace.history().undo_snapshot();
    let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
    s.workspace.history_mut().begin_deferred_compaction();
    let commit = match s.workspace.commit(tx) {
        Ok(c) => c,
        Err(err) => {
            s.maybe_auto_compact_and_prune();
            return Err(err);
        }
    };
    let prev_designs_all = s.designs.clone();
    let prev_pc_entries_all = s.pc_entries.clone();
    let prev_html_cache = s.html_cache.clone();
    if let Some(next) = staged_designs {
        s.designs = next;
    }
    if let Some(next) = staged_pc_entries {
        s.pc_entries = next;
    }
    let prev_engine = s.engine.clone();
    let prev_rev = s.rev;
    s.rev = commit.rev;
    let rev = s.rev;
    let epoch = s.epoch;

    // C6 audit (`P0-02`, `P0-03`): Run reactors and authorize ALL reactor-induced metadata
    // (`inferred_engine`, `skin_param_updates`, `pc_entries`) BEFORE writing ANY file to host
    // disk, remapping IDs, or recording incarnation snapshots! If any reactor-induced path is
    // blocked by a lock/lease, roll back the entire in-memory commit cleanly (zero disk writes,
    // zero history/design/engine/rev divergence!).
    let mut reactor_report = if changed_full_paths.is_empty() {
        ReactorReport::default()
    } else {
        s.run_reactors(reactors, &changed_full_paths, WorkspaceChangeReason::Commit)
    };
    if !is_external_fs {
        let post_reactor_fps: Vec<crate::reconciler::FieldPath> =
            crate::history_engine::compose::collect_meta_changed_field_paths(
                &pre_commit_meta,
                s.workspace.meta(),
            )
            .into_iter()
            .map(|p| crate::reconciler::FieldPath::parse(&p))
            .collect();
        if !post_reactor_fps.is_empty() {
            if let Err(conflicts) = s.reconciler.check_locks_and_leases_for_paths(
                actor,
                caller_session_id,
                &post_reactor_fps,
                now_ms,
            ) {
                let _ = s
                    .workspace
                    .history_mut()
                    .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                s.designs = prev_designs_all;
                s.pc_entries = prev_pc_entries_all;
                s.html_cache = prev_html_cache;
                s.engine = prev_engine;
                s.rev = prev_rev;
                let restored_meta = s.workspace.meta().clone();
                s.apply_meta(&restored_meta);
                s.maybe_auto_compact_and_prune();
                let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
                return Err(format!(
                    "Blocked by lock or lease on reactor-induced metadata path(s): {}",
                    paths.join(", ")
                ));
            }
        }
    }

    // Flush committed `.pc` edits back to disk ONLY AFTER authorization + reactors pass; a failed
    // disk write rolls back the entire commit cleanly instead of reporting false success.
    let mut durability_warning: Option<String> = None;
    if is_external_fs {
        for clean in &touched_pc_paths {
            s.recent_studio_pc_hashes.remove(clean);
        }
    } else if !written_pc_files.is_empty() || !staged_pc_removed.is_empty() {
        match s.persist_pc_changes_to_disk_checked(
            &written_pc_files,
            &staged_pc_removed,
            allowed_roots,
            verified_prior_fps.as_ref(),
            &pre_mutation_tree_sha,
            held_persist_lock.as_ref(),
        ) {
            Ok((_, warn)) => {
                durability_warning = warn;
            }
            Err(err) => {
                let _ = s
                    .workspace
                    .history_mut()
                    .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                s.designs = prev_designs_all;
                s.pc_entries = prev_pc_entries_all;
                s.html_cache = prev_html_cache;
                s.engine = prev_engine;
                s.rev = prev_rev;
                let next_meta = s.workspace.meta().clone();
                s.apply_meta(&next_meta);
                return Err(format!("Failed to persist committed .pc files to disk: {err}"));
            }
        }
        record_studio_pc_hashes(s, committed_pc_hashes, &staged_pc_removed);
    }
    s.maybe_auto_compact_and_prune();

    for (clean, remap) in &staged_remaps {
        s.roster.get_mut().apply_id_remap(clean, remap);
        s.reconciler.remap_paths_for_file(clean, remap);
    }
    for (clean, present_ids, remap) in &staged_anchor_reattaches {
        s.room
            .reattach_or_remap_anchors(clean, present_ids, remap, now_ms);
    }

    // C6 audit (`P0-07`): Record single-batch delete+recreate incarnation breaks BEFORE
    // snapshotting final post-commit `.pc` sources!
    for broken in &pc_incarnation_breaks {
        s.record_pc_rev_absence(broken, s.rev);
    }
    s.snapshot_pc_files_at_current_rev(&touched_pc_paths);

    if let Some(warn) = durability_warning {
        reactor_report.events.push(crate::workspace_reactors::ReactorEvent {
            event_type: "durability_warning".to_string(),
            payload: serde_json::json!({ "warning": warn, "source": "reconcile_commit" }),
        });
    }

    let anchors_changed = if !changed_full_paths.is_empty() {
        s.reconcile_room_anchors()
    } else {
        false
    };
    if anchors_changed {
        if let Some(ref sp) = s.source_path {
            let _ = s.room.persist_to_dotproj_dir(sp);
        }
    }

    let induced_meta_paths: Vec<crate::reconciler::FieldPath> =
        crate::history_engine::compose::collect_meta_changed_field_paths(
            &pre_commit_meta,
            s.workspace.meta(),
        )
        .into_iter()
        .map(|p| crate::reconciler::FieldPath::parse(&p))
        .collect();

    Ok(CommittedStateOps {
        rev,
        epoch,
        forward_applied,
        inverse_stack,
        changed_files,
        pc_touched,
        combined_remap,
        reactor_report,
        anchors_changed,
        induced_meta_paths,
    })
}
