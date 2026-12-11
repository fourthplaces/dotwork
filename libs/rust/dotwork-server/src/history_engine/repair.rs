//! Bounded Stage-3 AI Post-Cleanup (in-memory on `CandidateTree` only, max 2 passes,
//! strict lock-first & file-scope guardrails, offline-safe fallback).

use std::collections::{BTreeMap, BTreeSet};

use paperclip::graft::{GraftWarning};
use paperclip::semantic::normalize_path;
use paperclip::{validate_graph, Diagnostic, DiagnosticSeverity};

use crate::reconciler::FieldPath;
use crate::workspace_store::{
    default_retention_for_path, guess_media_type, normalize_doc_path, DocOp, WorkspaceReader,
};

use super::compose::{find_locked_path_conflicts, CommitCompatibility, CommitScope, PreparedCommit};
use super::store::{build_schema_registry_for_view, load_workspace_pc_graph, GraphHistoryStore};

/// Request handed to a pluggable Stage-3 bounded AI post-cleanup provider when mechanical
/// `prepare_commit` surfaces compiler diagnostics.
#[derive(Debug, Clone)]
pub struct CommitRepairRequest {
    pub beat_id: String,
    pub allowed_paths: BTreeSet<String>,
    pub locked_paths: Vec<FieldPath>,
    pub diagnostics: Vec<Diagnostic>,
    pub candidate_files: BTreeMap<String, String>,
    pub pass_index: usize,
}

/// Patch proposed by a [`CommitRepairProvider`] against `CandidateTree` ONLY (never live disk).
#[derive(Debug, Clone)]
pub struct CommitRepairProposal {
    pub file_updates: BTreeMap<String, String>,
    pub summary: String,
}

/// Pluggable bounded Stage-3 AI repair provider (in-memory sandboxed, max 2 passes).
pub trait CommitRepairProvider {
    fn propose_repair(&mut self, req: &CommitRepairRequest) -> Result<CommitRepairProposal, String>;
}

pub const MAX_AUTO_REPAIR_PASSES: usize = 2;

pub(super) fn run_bounded_auto_repair(
    store: &GraphHistoryStore,
    scope: &CommitScope,
    prepared: &mut PreparedCommit,
    locked_paths: &[FieldPath],
    provider: &mut dyn CommitRepairProvider,
) -> Result<(), String> {
    // Strictly bound AI write scope to files already in `prepared.changed_paths` OR named in diagnostics!
    let mut allowed_paths: BTreeSet<String> = prepared.changed_paths.iter().cloned().collect();
    for d in &prepared.diagnostics {
        let ws = if d.file.starts_with("pc/") {
            d.file.clone()
        } else {
            format!("pc/{}", normalize_path(&d.file))
        };
        allowed_paths.insert(ws);
    }

    // Materialize current candidate text files in memory
    let mut candidate_files: BTreeMap<String, String> = BTreeMap::new();
    for p in &allowed_paths {
        if let Some(t) = store.live_view().read_text(p) {
            candidate_files.insert(p.clone(), t);
        }
    }
    for op in &prepared.candidate_ops {
        if let DocOp::PutText { path, content, .. } = op {
            candidate_files.insert(path.clone(), content.clone());
        }
    }

    let entry_rel = match scope {
        CommitScope::View { path, .. } => normalize_path(path.strip_prefix("pc/").unwrap_or(path)),
        CommitScope::Element { file, .. } => normalize_path(file.strip_prefix("pc/").unwrap_or(file)),
        CommitScope::FullGraph => return Ok(()),
    };

    for pass in 0..MAX_AUTO_REPAIR_PASSES {
        let req = CommitRepairRequest {
            beat_id: prepared.beat_id.clone(),
            allowed_paths: allowed_paths.clone(),
            locked_paths: locked_paths.to_vec(),
            diagnostics: prepared.diagnostics.clone(),
            candidate_files: candidate_files.clone(),
            pass_index: pass,
        };
        let proposal = match provider.propose_repair(&req) {
            Ok(p) => p,
            Err(err) => {
                // Offline / provider error: degrade cleanly, keeping mechanical diagnostics!
                prepared.warnings.push(GraftWarning {
                    code: "repair.provider_unavailable".to_string(),
                    message: format!("Auto-repair skipped: {err}"),
                });
                break;
            }
        };

        // Mechanical guardrail #1: Reject any patch touching a locked `FieldPath`!
        let touched: Vec<String> = proposal.file_updates.keys().cloned().collect();
        let lock_hits = find_locked_path_conflicts(&touched, locked_paths);
        if !lock_hits.is_empty() {
            prepared.locked_conflicts = lock_hits;
            prepared.warnings.push(GraftWarning {
                code: "repair.lock_violation_rejected".to_string(),
                message: "Rejected auto-repair edit colliding with a locked path.".to_string(),
            });
            return Ok(());
        }
        // Mechanical guardrail #2: Reject any out-of-scope file write!
        for path in proposal.file_updates.keys() {
            let norm = normalize_doc_path(path)?;
            if !allowed_paths.contains(&norm) {
                prepared.warnings.push(GraftWarning {
                    code: "repair.scope_violation_rejected".to_string(),
                    message: format!(
                        "Rejected auto-repair edit to out-of-scope file `{norm}`."
                    ),
                });
                return Ok(());
            }
        }

        // Apply proposal in memory to `candidate_files` & re-verify via Paperclip!
        for (path, content) in proposal.file_updates {
            let norm = normalize_doc_path(&path)?;
            candidate_files.insert(norm.clone(), content.clone());
            if let Some(existing) = prepared.candidate_ops.iter_mut().find(|op| {
                matches!(op, DocOp::PutText { path: p, .. } if p == &norm)
            }) {
                if let DocOp::PutText { content: c, .. } = existing {
                    *c = content;
                }
            } else {
                prepared.candidate_ops.push(DocOp::PutText {
                    path: norm.clone(),
                    content,
                    media_type: Some(guess_media_type(&norm)),
                    retention: Some(default_retention_for_path(&norm)),
                });
                if !prepared.changed_paths.contains(&norm) {
                    prepared.changed_paths.push(norm);
                }
            }
        }

        let mut tentative = store.live_view();
        for (p, text) in &candidate_files {
            tentative = tentative.with_text_overlay(p, text)?;
        }
        let schemas = build_schema_registry_for_view(&tentative);
        let (next_diags, has_errors) = match load_workspace_pc_graph(&tentative, &entry_rel) {
            Ok(g) => {
                let d = validate_graph(&g, &schemas);
                let e = d.iter().any(|x| x.severity == DiagnosticSeverity::Error);
                (d, e)
            }
            Err(err) => (
                vec![Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: paperclip::DiagnosticAltitude::default(),
                    file: entry_rel.clone(),
                    line: 1,
                    col: 1,
                    code: "repair.parse_error".to_string(),
                    message: err,
                    hint: None,
                    fix: None,
                }],
                true,
            ),
        };

        prepared.diagnostics = next_diags;
        prepared.repair_passes_used = pass + 1;
        prepared.repaired_by_ai = true;
        prepared.repair_summary = Some(proposal.summary);

        if !has_errors {
            prepared.compatibility = CommitCompatibility::Clean;
            break;
        }
    }
    Ok(())
}

