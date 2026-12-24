//! Pressure-tested, engine-agnostic multi-file Draft Staging & Off-Screen Verification:
//! - `list_channel_staging`: filters `private: true` drafts cleanly by principal ownership.
//! - `upsert_channel_draft`: enforces rate limits, private draft ownership, upfront path firewalls,
//!   and stamps `base_rev` without touching any other participant's concurrent drafts.
//! - `verify_channel_draft`: read-only off-screen dry-run validating `.pc` syntax + custom
//!   `engines/*/schema.json` target schemas, `codeWrites`, `assetWrites` blobs, and stale conflicts
//!   with ZERO live workspace mutation.
//! - `apply_channel_draft`: lowers the entire draft (`patch` + `pcOps` + `codeWrites` + `assetWrites`)
//!   into canonical `StateOp`s and executes through the ONE `SessionReconciler` kernel — guaranteeing
//!   all-or-nothing rollback on error, stale-base conflict protection, multi-agent private draft
//!   isolation, per-actor `txGroupId` Undo/Redo (`history.revertGroup`), and server-minted `Revision` cards.

use super::*;
use crate::observe::{StagingSet, VariationProposal};
use crate::reconciler::{DesignFieldOp, StateOp};
use crate::sessions::channel_ops::reconcile::sanitize_workspace_write_path;

/// Collect the complete canonical touched workspace paths (`.pc`, `code/*`, and `assets/*`)
/// plus live `.pc` incarnation snapshots for a staged proposal's `attest` basis (`C9 P2-02`).
fn collect_staged_proposal_touched_paths(
    proposal: &VariationProposal,
) -> Result<Vec<dotwork_workspace_core::WorkspacePath>, String> {
    let mut touched_paths = Vec::new();
    for rel in proposal.staged_pc_target_incarnations.keys() {
        let pc_rel = dotwork_workspace_core::PcRelPath::from_canonical(rel)
            .map_err(|e| format!("Invalid staged .pc path `{rel}`: {e}"))?;
        touched_paths.push(pc_rel.to_workspace_path());
    }
    for rel in proposal.code_writes.keys() {
        let clean = sanitize_workspace_write_path(rel, true)?;
        let ws = if clean.starts_with("code/") {
            clean
        } else {
            format!("code/{clean}")
        };
        touched_paths.push(
            dotwork_workspace_core::WorkspacePath::parse(&ws)
                .map_err(|e| format!("Invalid staged code path `{rel}`: {e}"))?,
        );
    }
    for rel in proposal.asset_writes.keys() {
        let clean = sanitize_workspace_write_path(rel, false)?;
        touched_paths.push(
            dotwork_workspace_core::WorkspacePath::parse(&clean)
                .map_err(|e| format!("Invalid staged asset path `{rel}`: {e}"))?,
        );
    }
    Ok(touched_paths)
}

/// Build an unforgeable `dotwork-workspace-core` (`attest`) staged-draft receipt bound to the
/// proposal's `base_rev`, ALL canonical touched paths (`.pc`, `code/*`, `assets/*`), and
/// captured `.pc` `IncarnationId`s at admission time (`C9 P2-02`: fail-closed, never optional).
pub(in crate::sessions) fn build_staged_proposal_attest_receipt(
    workspace_id: &str,
    proposal: &VariationProposal,
) -> Result<dotwork_workspace_core::SerializedReceipt, String> {
    let touched_paths = collect_staged_proposal_touched_paths(proposal)?;
    let mut pc_incarnations = BTreeMap::new();
    for (rel, inc) in &proposal.staged_pc_target_incarnations {
        let pc_rel = dotwork_workspace_core::PcRelPath::from_canonical(rel)
            .map_err(|e| format!("Invalid staged .pc path `{rel}`: {e}"))?;
        pc_incarnations.insert(pc_rel, inc.map(dotwork_workspace_core::IncarnationId));
    }
    let basis = dotwork_workspace_core::StagedDraftBasis::new(
        workspace_id,
        &proposal.id,
        proposal.base_rev.unwrap_or(0),
        touched_paths,
        pc_incarnations,
    )
    .map_err(|e| format!("Failed to construct staged draft basis: {e}"))?;
    dotwork_workspace_core::issue_staged_draft_receipt(&basis)
        .map_err(|e| format!("Failed to issue staged draft attest receipt: {e}"))
}

/// Build the live `dotwork-workspace-core::StagedDraftBasis` under the write lock to verify the
/// proposal's `attest` receipt against LIVE `.pc` incarnations and touched paths!
pub(in crate::sessions) fn build_live_staged_proposal_basis(
    workspace_id: &str,
    s: &Session,
    proposal: &VariationProposal,
    base_rev: u64,
) -> Result<dotwork_workspace_core::StagedDraftBasis, String> {
    let touched_paths = collect_staged_proposal_touched_paths(proposal)?;
    let mut pc_incarnations = BTreeMap::new();
    for rel in proposal.staged_pc_target_incarnations.keys() {
        let pc_rel = dotwork_workspace_core::PcRelPath::from_canonical(rel)
            .map_err(|e| format!("Invalid staged .pc path `{rel}`: {e}"))?;
        pc_incarnations.insert(pc_rel, s.pc_current_incarnation(rel));
    }
    dotwork_workspace_core::StagedDraftBasis::new(
        workspace_id,
        &proposal.id,
        base_rev,
        touched_paths,
        pc_incarnations,
    )
    .map_err(|e| format!("Failed to construct live staged draft basis: {e}"))
}

/// Lower a [`VariationProposal`] into canonical, algebraically invertible [`StateOp`]s
/// after strictly validating every path and `BlobStore` reference upfront (zero partial mutation!).
/// Canonical staged-proposal installation shared by `/channel` upsert, legacy `variations.upsert`,
/// bulk `variations.propose`, and `synthesize_from_sources` (`C7 P1-08`):
/// validates `base_rev`, canonicalizes `.pc` paths ONCE, captures target existence + `IncarnationId`,
/// stamps a monotonic `staged_seq`, and mints an `attest` receipt so every proposal in `s.staging`
/// carries a non-null server-owned identity fence.
pub(crate) fn install_staged_proposal_into_session(
    workspace_id: &str,
    s: &mut super::Session,
    mut proposal: VariationProposal,
) -> Result<VariationProposal, String> {
    if let Some(br) = proposal.base_rev {
        dotwork_workspace_core::validate_base_rev(Some(br), s.rev)?;
    }
    if proposal.base_rev.is_none() {
        proposal.base_rev = Some(s.rev);
    }
    let mut normalized_pc_ops = Vec::with_capacity(proposal.pc_ops.len());
    let mut target_existed: BTreeMap<String, bool> = BTreeMap::new();
    let mut target_incarnations: BTreeMap<String, Option<u64>> = BTreeMap::new();
    for sop in &proposal.pc_ops {
        match sop {
            StateOp::Pc { path, op } => {
                let rel = if proposal.pc_paths_normalized {
                    path.clone()
                } else {
                    s.normalize_pc_rel(path)
                };
                if rel.is_empty() || rel.contains("..") || rel.contains('\\') {
                    return Err(format!("Invalid .pc path \"{path}\"."));
                }
                target_existed
                    .entry(rel.clone())
                    .or_insert_with(|| s.workspace.read_text(&format!("pc/{rel}")).is_some());
                target_incarnations
                    .entry(rel.clone())
                    .or_insert_with(|| s.pc_current_incarnation(&rel).map(|id| id.0));
                normalized_pc_ops.push(StateOp::Pc {
                    path: rel,
                    op: op.clone(),
                });
            }
            StateOp::PcReplace { path, content } => {
                let rel = if proposal.pc_paths_normalized {
                    path.clone()
                } else {
                    s.normalize_pc_rel(path)
                };
                if rel.is_empty() || rel.contains("..") || rel.contains('\\') {
                    return Err(format!("Invalid .pc path \"{path}\"."));
                }
                target_existed
                    .entry(rel.clone())
                    .or_insert_with(|| s.workspace.read_text(&format!("pc/{rel}")).is_some());
                target_incarnations
                    .entry(rel.clone())
                    .or_insert_with(|| s.pc_current_incarnation(&rel).map(|id| id.0));
                normalized_pc_ops.push(StateOp::PcReplace {
                    path: rel,
                    content: content.clone(),
                });
            }
            StateOp::PcRemove { path } => {
                let rel = if proposal.pc_paths_normalized {
                    path.clone()
                } else {
                    s.normalize_pc_rel(path)
                };
                if rel.is_empty() || rel.contains("..") || rel.contains('\\') {
                    return Err(format!("Invalid .pc path \"{path}\"."));
                }
                target_existed
                    .entry(rel.clone())
                    .or_insert_with(|| s.workspace.read_text(&format!("pc/{rel}")).is_some());
                target_incarnations
                    .entry(rel.clone())
                    .or_insert_with(|| s.pc_current_incarnation(&rel).map(|id| id.0));
                normalized_pc_ops.push(StateOp::PcRemove { path: rel });
            }
            other => normalized_pc_ops.push(other.clone()),
        }
    }
    proposal.pc_ops = normalized_pc_ops;
    proposal.pc_paths_normalized = true;
    proposal.staged_pc_target_existed = target_existed;
    proposal.staged_pc_target_incarnations = target_incarnations;

    let receipt = build_staged_proposal_attest_receipt(workspace_id, &proposal)?;
    s.staging.next_staged_seq = s.staging.next_staged_seq.saturating_add(1);
    let seq = s.staging.next_staged_seq;
    s.staging.staged_seqs.insert(proposal.id.clone(), seq);
    s.staging.staged_receipts.insert(proposal.id.clone(), receipt);

    if let Some(existing) = s.staging.proposals.iter_mut().find(|p| p.id == proposal.id) {
        *existing = proposal.clone();
    } else {
        s.staging.proposals.push(proposal.clone());
    }
    Ok(proposal)
}

pub(crate) fn lower_variation_to_state_ops(
    store: &SessionStore,
    workspace_id: &str,
    s: &Session,
    proposal: &VariationProposal,
) -> Result<(Vec<StateOp>, Vec<String>), String> {
    let mut ops = Vec::new();
    let mut touched = Vec::new();

    // 1. Design patch ops (respecting locked params)
    let (patch, _) = enforce_locks(&proposal.patch, &s.focus.locked_params);
    let design_id = s.active_design_id.clone();
    if !design_id.is_empty() {
        for (k, v) in &patch.set_params {
            ops.push(StateOp::Design {
                design_id: design_id.clone(),
                op: DesignFieldOp::SetParam {
                    key: k.clone(),
                    value: v.clone(),
                },
            });
            touched.push(format!("design/{design_id}/param/{k}"));
        }
        for (k, hex) in &patch.set_roles {
            ops.push(StateOp::Design {
                design_id: design_id.clone(),
                op: DesignFieldOp::SetRole {
                    key: k.clone(),
                    hex: hex.clone(),
                },
            });
            touched.push(format!("design/{design_id}/role/{k}"));
        }
        if let Some(ref sc) = patch.set_scene {
            ops.push(StateOp::Design {
                design_id: design_id.clone(),
                op: DesignFieldOp::SetScene { scene: sc.clone() },
            });
            touched.push(format!("design/{design_id}/scene"));
        }
        if let Some(ref cue) = patch.fire_cue {
            ops.push(StateOp::Design {
                design_id: design_id.clone(),
                op: DesignFieldOp::SetTrigger {
                    trigger: cue.clone(),
                },
            });
            touched.push(format!("design/{design_id}/trigger"));
        }
    }

    // 2. Paperclip AST / full-file ops — M35 (`P0-02`): When `proposal.pc_paths_normalized` is
    //    true (all staged drafts admitted via `upsert_channel_draft`), reuse the exact canonical
    //    target paths bound at staging admission WITHOUT re-running `s.normalize_pc_rel` so a
    //    concurrent deletion can NEVER silently redirect a verified proposal onto another file!
    let resolve_rel = |raw: &str| -> Result<String, String> {
        let rel = if proposal.pc_paths_normalized {
            raw.to_string()
        } else {
            s.normalize_pc_rel(raw)
        };
        if rel.is_empty() || rel.contains("..") || rel.contains('\\') {
            return Err(format!("Invalid .pc path \"{raw}\"."));
        }
        Ok(rel)
    };
    for sop in &proposal.pc_ops {
        match sop {
            StateOp::Pc { path, op } => {
                let rel = resolve_rel(path)?;
                touched.push(format!("pc/{rel}"));
                ops.push(StateOp::Pc {
                    path: rel,
                    op: op.clone(),
                });
            }
            StateOp::PcReplace { path, content } => {
                let rel = resolve_rel(path)?;
                touched.push(format!("pc/{rel}"));
                ops.push(StateOp::PcReplace {
                    path: rel,
                    content: content.clone(),
                });
            }
            StateOp::PcRemove { path } => {
                let rel = resolve_rel(path)?;
                touched.push(format!("pc/{rel}"));
                ops.push(StateOp::PcRemove { path: rel });
            }
            other => {
                ops.push(other.clone());
            }
        }
    }

    // 3. Code file writes (`code/...`)
    for (raw_code_path, content) in &proposal.code_writes {
        let rel = crate::code_bundler::normalize_code_path(raw_code_path)?;
        let full = format!("code/{rel}");
        touched.push(full.clone());
        ops.push(StateOp::WorkspaceText {
            path: full,
            content: content.clone(),
        });
    }

    // 4. Binary/asset writes referencing workspace-scoped BlobStore (`pc/` and `code/` strictly forbidden!)
    for (raw_asset_path, sha256) in &proposal.asset_writes {
        let clean = sanitize_workspace_write_path(raw_asset_path, false)?;
        if store
            .blobs
            .get_with_dir(workspace_id, sha256, s.source_path.as_deref())
            .is_none()
        {
            return Err(format!(
                "Draft asset blob \"{sha256}\" for \"{clean}\" not found in workspace."
            ));
        }
        touched.push(clean.clone());
        ops.push(StateOp::WorkspaceBlob {
            path: clean,
            sha256: sha256.clone(),
        });
    }

    Ok((ops, touched))
}

/// M35 (`P0-02`, `P1-02`): Detect whether any canonical `.pc` target bound at staging admission
/// was concurrently deleted, created, OR deleted-and-recreated (`IncarnationId` changed!) before
/// verify/apply so a verified proposal NEVER silently recreates or overwrites across incarnations.
pub(super) fn detect_staged_target_existence_drift_maps(
    s: &Session,
    expected_existed: &BTreeMap<String, bool>,
    expected_incarnations: &BTreeMap<String, Option<u64>>,
) -> Vec<crate::reconciler::FieldConflict> {
    let mut conflicts = Vec::new();
    for (rel, existed_at_staging) in expected_existed {
        let full = format!("pc/{rel}");
        let exists_now = s.workspace.read_text(&full).is_some();
        if exists_now != *existed_at_staging {
            conflicts.push(crate::reconciler::FieldConflict {
                path: full.clone(),
                detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                    conflicting_rev: s.rev,
                    by_actor: "workspace".to_string(),
                    conflicting_path: format!(
                        "{full} ({})",
                        if *existed_at_staging {
                            "verified target was removed before apply"
                        } else {
                            "target was created concurrently after staging"
                        }
                    ),
                },
            });
            continue;
        }
        if let Some(expected_inc) = expected_incarnations.get(rel) {
            let live_inc = s.pc_current_incarnation(rel).map(|id| id.0);
            if *expected_inc != live_inc {
                conflicts.push(crate::reconciler::FieldConflict {
                    path: full.clone(),
                    detail: crate::reconciler::ConflictReason::ConcurrentWrite {
                        conflicting_rev: s.rev,
                        by_actor: "workspace".to_string(),
                        conflicting_path: format!(
                            "{full} (target incarnation changed from {:?} to {:?} after staging)",
                            expected_inc, live_inc
                        ),
                    },
                });
            }
        }
    }
    conflicts
}

pub(in crate::sessions) fn detect_staged_target_existence_drift(
    s: &Session,
    proposal: &VariationProposal,
) -> Vec<crate::reconciler::FieldConflict> {
    detect_staged_target_existence_drift_maps(
        s,
        &proposal.staged_pc_target_existed,
        &proposal.staged_pc_target_incarnations,
    )
}

/// Collect compiler + lint diagnostics from a `ValidationReport` for AI off-screen verification.
///
/// Escalates overlapping/invalid `@frame` bounds on `touched_file` to blocking errors so both the
/// built-in Studio agent (`dry_run_verify_pc_text`) and `/channel` agents (`verify_channel_draft`)
/// automatically separate colliding artboards before publishing live — while keeping them as
/// non-blocking warnings for human WIP edits in CLI/LSP `Recommended` mode.
fn push_ai_validation_diagnostics(
    report: paperclip::ValidationReport,
    touched_file: &str,
    out: &mut Vec<Value>,
) {
    for d in report.compiler_diagnostics {
        if matches!(d.severity, paperclip::DiagnosticSeverity::Error) {
            out.push(json!({
                "severity": "error",
                "file": d.file,
                "code": d.code,
                "message": d.message,
                "hint": d.hint,
                "line": d.line,
                "col": d.col,
            }));
        }
    }
    for f in report.lint.findings {
        let d = f.diagnostic;
        let is_ai_blocking_frame_lint =
            f.rule_id == "no-overlapping-frames" || f.rule_id == "invalid-frame-bounds";
        let effective_severity = if is_ai_blocking_frame_lint
            && d.file == touched_file
            && matches!(
                d.severity,
                paperclip::DiagnosticSeverity::Warning | paperclip::DiagnosticSeverity::Error
            ) {
            paperclip::DiagnosticSeverity::Error
        } else {
            d.severity
        };
        if matches!(
            effective_severity,
            paperclip::DiagnosticSeverity::Error | paperclip::DiagnosticSeverity::Warning
        ) {
            out.push(json!({
                "severity": effective_severity,
                "file": d.file,
                "code": d.code,
                "ruleId": f.rule_id,
                "message": d.message,
                "hint": d.hint,
                "related": f.related,
                "fixContext": f.fix_context,
                "line": d.line,
                "col": d.col,
            }));
        }
    }
}

impl SessionStore {
    /// List visible staged variations for a channel session:
    /// - Always includes public (`private == false`) proposals.
    /// - Includes the caller's OWN `private: true` drafts.
    /// - Only includes OTHER participants' `private: true` drafts when `include_private == true`
    ///   and the caller has `ChannelPolicy::Owner`.
    pub fn list_channel_staging(
        &self,
        workspace_id: &str,
        session_id: &str,
        include_private: bool,
    ) -> Result<StagingSet, String> {
        let guard = self.read_session(workspace_id)?;
        let s = &*guard;
        let sess = s
            .roster_session(session_id)
            .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
        let is_owner = sess.principal.policy == ChannelPolicy::Owner;
        let proposals: Vec<VariationProposal> = s
            .staging
            .proposals
            .iter()
            .filter(|p| {
                !p.private
                    || p.origin == sess.principal.id
                    || (include_private && is_owner)
            })
            .cloned()
            .collect();
        let previewing_id = s
            .staging
            .previewing_id
            .clone()
            .filter(|id| proposals.iter().any(|p| p.id == *id));
        Ok(StagingSet {
            proposals,
            previewing_id,
            ..Default::default()
        })
    }

    /// Public-only staging projection safe for room-wide `"staging_updated"` broadcasts
    /// (NEVER includes ANY participant's `private: true` drafts — kills C6 audit P0-01!).
    pub fn list_public_channel_staging(&self, workspace_id: &str) -> Result<StagingSet, String> {
        let guard = self.read_session(workspace_id)?;
        let s = &*guard;
        let proposals: Vec<VariationProposal> = s
            .staging
            .proposals
            .iter()
            .filter(|p| !p.private)
            .cloned()
            .collect();
        let previewing_id = s
            .staging
            .previewing_id
            .clone()
            .filter(|id| proposals.iter().any(|p| p.id == *id));
        Ok(StagingSet {
            proposals,
            previewing_id,
            ..Default::default()
        })
    }

    /// Stage or refine a single draft/variation in place without disturbing other participants' drafts.
    pub fn upsert_channel_draft(
        &self,
        workspace_id: &str,
        session_id: &str,
        mut proposal: VariationProposal,
    ) -> Result<(u64, VariationProposal), String> {
        let now_ms = now_epoch_ms();
        let (principal_id, policy, expected_incarnation) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
            (sess.principal.id.clone(), sess.principal.policy, s.incarnation)
        };
        self.rate_limiter
            .lock()
            .check_and_record(&principal_id, RateBucketKind::DocMutate, now_ms)?;

        // Upfront path firewall on assetWrites & codeWrites before touching staging state!
        for raw_asset_path in proposal.asset_writes.keys() {
            sanitize_workspace_write_path(raw_asset_path, false)?;
        }
        for raw_code_path in proposal.code_writes.keys() {
            crate::code_bundler::normalize_code_path(raw_code_path)?;
        }

        let (rev, stored, emit_public) = {
            let mut guard =
                self.write_session_for_incarnation(workspace_id, Some(expected_incarnation))?;
            let s = &mut *guard;
            let live_sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(live_sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
            if live_sess.principal.id != principal_id || live_sess.principal.policy != policy {
                return Err(format!(
                    "Channel session \"{session_id}\" identity changed before staging upsert."
                ));
            }
            if proposal.id.trim().is_empty() {
                proposal.id = format!("draft-{now_ms}-{}", s.staging.proposals.len() + 1);
            }
            let was_public = s
                .staging
                .proposals
                .iter()
                .find(|p| p.id == proposal.id)
                .map(|existing| !existing.private)
                .unwrap_or(false);
            if let Some(existing) = s.staging.proposals.iter().find(|p| p.id == proposal.id) {
                if existing.private
                    && existing.origin != principal_id
                    && policy != ChannelPolicy::Owner
                {
                    return Err(format!(
                        "Permission denied: private draft \"{}\" belongs to another participant.",
                        proposal.id
                    ));
                }
                if proposal.base_rev.is_none() {
                    proposal.base_rev = existing.base_rev;
                }
            }
            proposal.origin = principal_id;
            proposal.status = "pending".to_string();
            let (filtered, _) = enforce_locks(&proposal.patch, &s.focus.locked_params);
            proposal.patch = filtered;
            let stored = install_staged_proposal_into_session(workspace_id, s, proposal)?;
            // Gate G11: Emit replacement public snapshot both when storing a public draft AND
            // when a previously public proposal transitions to private (so public viewers remove
            // ONLY the privatized proposal without globally discarding sibling public proposals!).
            let emit_public = !stored.private || was_public;
            (s.rev, stored, emit_public)
        };

        if emit_public {
            let public_staging = self.list_public_channel_staging(workspace_id)?;
            self.emit(
                workspace_id,
                "staging_updated",
                rev,
                json!({ "staging": public_staging }),
            );
        }
        Ok((rev, stored))
    }

    /// Read-only off-screen dry-run validator for a candidate `.pc` file against the workspace's
    /// live `EngineRegistry` (built-ins + custom `engines/*/schema.json`). Shared by both `/channel`
    /// agents and Dotwork's built-in Vision Designer so neither path can bypass schema checks.
    pub fn dry_run_verify_pc_text(
        &self,
        workspace_id: &str,
        pc_path: &str,
        pc_content: &str,
    ) -> Result<Value, String> {
        let trimmed = pc_path.trim();
        if trimmed.is_empty() {
            return Err("pc_path must not be empty.".to_string());
        }
        self.dry_run_verify_pc_batch(
            workspace_id,
            &[(trimmed.to_string(), pc_content.to_string())],
        )
    }

    /// Atomic multi-file off-screen dry-run validator: overlays ALL candidate `.pc` files into
    /// a single in-memory `MemoryFileLoader` before graph/schema validation, so cross-file edits
    /// (such as creating `icon_lottie.pc` and importing `./icon_lottie.pc` from `app.pc` in one
    /// Fast Lane turn) validate together cleanly without false unresolved-import errors.
    pub fn dry_run_verify_pc_batch(
        &self,
        workspace_id: &str,
        staged_files: &[(String, String)],
    ) -> Result<Value, String> {
        if staged_files.is_empty() {
            return Err("staged_files must not be empty.".to_string());
        }
        let guard = self.read_session(workspace_id)?;
        let s = &*guard;
        let engine_files = s.workspace.text_map_under("engines/");
        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();

        let mut diagnostics: Vec<Value> = Vec::new();
        let mut pc_sources = s.workspace.text_map_under("pc/");
        let mut parsed_paths: Vec<String> = Vec::new();

        for (raw_path, pc_content) in staged_files {
            // C7 (`P2-05`): Preserve nested `pc/` prefixes via session canonical normalization!
            let clean = s.normalize_pc_rel(raw_path);
            let clean = clean.as_str();
            if clean.is_empty() || clean.contains("..") || clean.contains('\\') {
                return Err("pc_path must not be empty.".to_string());
            }
            let existing_target = pc_sources
                .get(clean)
                .and_then(|existing_src| paperclip::parse_document(existing_src, clean).ok())
                .and_then(|existing_doc| existing_doc.target);
            match paperclip::parse_document(pc_content, clean) {
                Ok(doc) => {
                    if let Some(ref expected_target) = existing_target {
                        if doc.target.as_deref() != Some(expected_target.as_str()) {
                            diagnostics.push(json!({
                                "severity": "error",
                                "file": clean,
                                "code": "pc.missing_target",
                                "message": format!(
                                    "Line 1 of `{clean}` must start with `target {expected_target}` (found `{}`).",
                                    doc.target.as_deref().unwrap_or("none/html")
                                ),
                                "line": 1,
                                "col": 1,
                            }));
                        }
                    }
                    pc_sources.insert(clean.to_string(), paperclip::serialize_document(&doc));
                    parsed_paths.push(clean.to_string());
                }
                Err(err) => {
                    diagnostics.push(json!({
                        "severity": "error",
                        "file": clean,
                        "message": format!("Parse error: {err}"),
                    }));
                }
            }
        }

        if !parsed_paths.is_empty() {
            let mut loader = paperclip::MemoryFileLoader::default();
            for (rel, src) in &pc_sources {
                loader = loader.with_file(rel.clone(), src.clone());
            }
            let linters = dotwork_paperclip::dotwork_linter_registry();
            let lint_cfg = s
                .project_root
                .as_deref()
                .map(|r| paperclip::DotworkProjectConfig::load(r).paperclip.lint)
                .unwrap_or_default();
            for clean in &parsed_paths {
                match paperclip::PcGraph::load(clean, &loader) {
                    Ok(graph) => {
                        let report =
                            paperclip::validate_graph_with_lint(&graph, &schemas, &linters, &lint_cfg);
                        push_ai_validation_diagnostics(report, clean, &mut diagnostics);
                    }
                    Err(err) => {
                        diagnostics.push(json!({
                            "severity": "error",
                            "file": clean,
                            "message": err,
                        }));
                    }
                }
            }
        }

        let ok = !diagnostics
            .iter()
            .any(|d| d.get("severity").and_then(Value::as_str) == Some("error"));
        let first_path = staged_files
            .first()
            .map(|(p, _)| p.trim().trim_start_matches('/').trim_start_matches("pc/"))
            .unwrap_or_default();
        Ok(json!({
            "ok": ok,
            "path": first_path,
            "paths": parsed_paths,
            "diagnostics": diagnostics,
            "nextStep": if ok {
                "Draft passed off-screen validation! Call `project_write_pc` with this exact `path` and `content` to publish live."
            } else {
                "Fix the diagnostics above and re-run `verify_pc_draft`."
            },
        }))
    }

    /// Off-screen read-only dry-run verifying a staged draft's `.pc` AST & custom `engines/*/schema.json`
    /// target schemas, `codeWrites`, `assetWrites` blobs, and stale-base conflicts without mutating the live canvas.
    pub fn verify_channel_draft(
        &self,
        workspace_id: &str,
        session_id: &str,
        variation_id: &str,
    ) -> Result<Value, String> {
        let now_ms = now_epoch_ms();
        let guard = self.read_session(workspace_id)?;
        let s = &*guard;
        let sess = s
            .roster_session(session_id)
            .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
        let proposal = s
            .staging
            .find(variation_id)
            .ok_or_else(|| format!("Unknown staged variation \"{variation_id}\"."))?;
        if proposal.private
            && proposal.origin != sess.principal.id
            && sess.principal.policy != ChannelPolicy::Owner
        {
            return Err(format!(
                "Permission denied: private draft \"{variation_id}\" belongs to another participant."
            ));
        }

        let mut diagnostics: Vec<Value> = Vec::new();
        let (ops, touched) = match lower_variation_to_state_ops(self, workspace_id, s, proposal) {
            Ok(v) => v,
            Err(err) => {
                diagnostics.push(json!({ "severity": "error", "message": err }));
                return Ok(json!({
                    "ok": false,
                    "variationId": variation_id,
                    "baseRev": proposal.base_rev,
                    "currentRev": s.rev,
                    "touchedPaths": [],
                    "diagnostics": diagnostics,
                    "staleConflicts": [],
                }));
            }
        };

        // 1. Build the exact same EngineRegistry + TargetSchemaRegistry used by live Studio
        //    (built-ins + ALL custom `engines/*/schema.json` files in this workspace!).
        let engine_files = s.workspace.text_map_under("engines/");
        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();

        // 2. Dry-run every canonical `.pc` op from `ops` into an isolated in-memory document map
        //    and validate with `PcGraph`! (M34 `P1-05`: reuses the exact canonical `ops` vector!)
        let mut pc_sources = s.workspace.text_map_under("pc/");
        let mut staged_docs: BTreeMap<String, paperclip::Document> = BTreeMap::new();
        for op in &ops {
            match op {
                StateOp::Pc { path, op: pc_op } => {
                    let clean = path.as_str();
                    let doc = match staged_docs.entry(clean.to_string()) {
                        std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::btree_map::Entry::Vacant(e) => {
                            let Some(src) = pc_sources.get(clean) else {
                                diagnostics.push(json!({
                                    "severity": "error",
                                    "file": clean,
                                    "message": format!("Paperclip file \"pc/{clean}\" not found."),
                                }));
                                continue;
                            };
                            match paperclip::parse_document(src, clean) {
                                Ok(d) => e.insert(d),
                                Err(err) => {
                                    diagnostics.push(json!({
                                        "severity": "error",
                                        "file": clean,
                                        "message": format!("Parse error: {err}"),
                                    }));
                                    continue;
                                }
                            }
                        }
                    };
                    if !paperclip::apply_mutation(doc, pc_op) {
                        diagnostics.push(json!({
                            "severity": "error",
                            "file": clean,
                            "message": "AST mutation failed on target node.",
                        }));
                    }
                }
                StateOp::PcReplace { path, content } => {
                    let clean = path.as_str();
                    match paperclip::parse_document(content, clean) {
                        Ok(d) => {
                            staged_docs.insert(clean.to_string(), d);
                        }
                        Err(err) => {
                            diagnostics.push(json!({
                                "severity": "error",
                                "file": clean,
                                "message": format!("Parse error: {err}"),
                            }));
                        }
                    }
                }
                StateOp::PcRemove { path } => {
                    let clean = path.as_str();
                    staged_docs.remove(clean);
                    pc_sources.remove(clean);
                }
                _ => {}
            }
        }
        for (clean, doc) in &staged_docs {
            pc_sources.insert(clean.clone(), paperclip::serialize_document(doc));
        }

        // Validate every modified `.pc` document via `paperclip::PcGraph::load` + `validate_graph`.
        let mut loader = paperclip::MemoryFileLoader::default();
        for (rel, src) in &pc_sources {
            loader = loader.with_file(rel.clone(), src.clone());
        }
        let linters = dotwork_paperclip::dotwork_linter_registry();
        let lint_cfg = s
            .project_root
            .as_deref()
            .map(|r| paperclip::DotworkProjectConfig::load(r).paperclip.lint)
            .unwrap_or_default();
        for clean in staged_docs.keys() {
            match paperclip::PcGraph::load(clean, &loader) {
                Ok(graph) => {
                    let report =
                        paperclip::validate_graph_with_lint(&graph, &schemas, &linters, &lint_cfg);
                    push_ai_validation_diagnostics(report, clean, &mut diagnostics);
                }
                Err(err) => {
                    diagnostics.push(json!({
                        "severity": "error",
                        "file": clean,
                        "message": err,
                    }));
                }
            }
        }

        // 3. Dry-run stale-base, induced-metadata, & target-existence check via a cloned reconciler.
        let actor = actor_from_session(&sess);
        let mut reconciler_clone = s.reconciler.clone();
        let induced_meta_paths = s.compute_induced_meta_field_paths(&ops, true);
        let mut stale_conflicts = match reconciler_clone.prepare_batch_for_session_with_extra_paths(
            &actor,
            Some(session_id),
            &proposal.label,
            proposal.base_rev,
            s.rev,
            &ops,
            &induced_meta_paths,
            ConflictPolicy::RejectOnConflict,
            now_ms,
        ) {
            ReconcileDecision::Blocked { conflicts } => conflicts,
            _ => Vec::new(),
        };
        stale_conflicts.extend(detect_staged_target_existence_drift(s, proposal));

        let has_errors = diagnostics
            .iter()
            .any(|d| d.get("severity").and_then(Value::as_str) == Some("error"));
        let ok = !has_errors && stale_conflicts.is_empty();
        Ok(json!({
            "ok": ok,
            "variationId": variation_id,
            "baseRev": proposal.base_rev,
            "currentRev": s.rev,
            "touchedPaths": touched,
            "diagnostics": diagnostics,
            "staleConflicts": stale_conflicts,
        }))
    }

    /// Atomically publish a staged draft/variation through the ONE `SessionReconciler` kernel:
    /// - Enforces private draft ownership & DocMutate policy
    /// - Validates ALL ops, paths, and blobs BEFORE mutating anything (zero partial mutation on error!)
    /// - Rejects stale-base conflicts unless `force == true` (never silently clobbers concurrent human edits!)
    /// - Mints a single `txGroupId` Undo group & optional server-authored `Revision` card on `thread_id`
    /// - Preserves every OTHER participant's concurrent private drafts!
    #[allow(clippy::too_many_arguments)]
    pub fn apply_channel_draft(
        &self,
        workspace_id: &str,
        session_id: &str,
        variation_id: &str,
        thread_id_override: Option<String>,
        tx_group_id_override: Option<String>,
        force: bool,
    ) -> Result<ChannelBatchOutcome, String> {
        let now_ms = now_epoch_ms();
        let (
            proposal,
            ops,
            effective_base_rev,
            effective_thread,
            effective_tx_group,
            is_private,
            expected_seq,
            public_snapshot_seqs,
            attest_receipt,
        ) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
            let proposal = s
                .staging
                .find(variation_id)
                .cloned()
                .ok_or_else(|| format!("Unknown staged variation \"{variation_id}\"."))?;
            if proposal.private
                && proposal.origin != sess.principal.id
                && sess.principal.policy != ChannelPolicy::Owner
            {
                return Err(format!(
                    "Permission denied: private draft \"{variation_id}\" belongs to another participant."
                ));
            }
            if !force {
                let target_drift = detect_staged_target_existence_drift(s, &proposal);
                if !target_drift.is_empty() {
                    return Ok(ChannelBatchOutcome::Rejected {
                        epoch: s.epoch,
                        rev: s.rev,
                        conflicts: target_drift,
                    });
                }
            }
            let (ops, _) = lower_variation_to_state_ops(self, workspace_id, s, &proposal)?;
            if ops.is_empty() {
                return Err(format!(
                    "Staged variation \"{variation_id}\" contains no applicable operations."
                ));
            }
            let base_rev = if force { None } else { proposal.base_rev };
            let thread = thread_id_override.or_else(|| proposal.thread_id.clone());
            let tx_group = tx_group_id_override
                .or_else(|| proposal.tx_group_id.clone())
                .unwrap_or_else(|| format!("draft-{variation_id}-{now_ms}"));
            let is_private = proposal.private;
            let expected_seq = s.staging.staged_seqs.get(variation_id).copied();
            let public_snapshot_seqs: std::collections::BTreeMap<String, Option<u64>> =
                if is_private {
                    std::collections::BTreeMap::new()
                } else {
                    s.staging
                        .proposals
                        .iter()
                        .filter(|p| !p.private)
                        .map(|p| (p.id.clone(), s.staging.staged_seqs.get(&p.id).copied()))
                        .collect()
                };
            let attest_receipt = s.staging.staged_receipts.get(variation_id).cloned();
            (
                proposal,
                ops,
                base_rev,
                thread,
                tx_group,
                is_private,
                expected_seq,
                public_snapshot_seqs,
                attest_receipt,
            )
        };

        let label = if proposal.label.trim().is_empty() {
            format!("Apply draft {variation_id}")
        } else {
            format!("Apply: {}", proposal.label.trim())
        };

        // Route through the ONE canonical reconciler kernel passing BOTH staged proposal identity
        // (`expected_seq`, `public_snapshot_seqs`, `attest_receipt`) AND staged target existence +
        // incarnation maps into the SINGLE write lock — killing C4 audit P0-02 & C6 audit P0-05!
        let apply_guard = super::reconcile::StagedProposalApplyGuard {
            variation_id,
            expected_seq,
            is_private,
            public_snapshot_seqs,
            force,
            expected_pc_existed: &proposal.staged_pc_target_existed,
            expected_pc_incarnations: &proposal.staged_pc_target_incarnations,
            attest_receipt,
            proposal_base_rev: proposal.base_rev.unwrap_or(0),
            proposal_for_basis: &proposal,
        };
        let outcome = self.reconcile_channel_batch_with_epoch_inner(
            workspace_id,
            session_id,
            &label,
            None,
            effective_base_rev,
            ops,
            Some(effective_tx_group),
            effective_thread,
            true,
            Some(apply_guard),
        )?;

        if let ChannelBatchOutcome::Committed { rev, .. } = &outcome {
            if let Ok(staging) = self.list_public_channel_staging(workspace_id) {
                self.emit(
                    workspace_id,
                    "staging_updated",
                    *rev,
                    json!({ "staging": staging }),
                );
            }
        }

        Ok(outcome)
    }

    /// Discard only the caller's own draft(s) (or all public proposals when `variation_id` is `None`),
    /// never wiping another participant's concurrent private drafts!
    pub fn discard_channel_drafts(
        &self,
        workspace_id: &str,
        session_id: &str,
        variation_id: Option<&str>,
    ) -> Result<(u64, usize), String> {
        let (principal_id, policy, expected_incarnation) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
            (sess.principal.id.clone(), sess.principal.policy, s.incarnation)
        };
        let (rev, removed) = {
            let mut guard =
                self.write_session_for_incarnation(workspace_id, Some(expected_incarnation))?;
            let s = &mut *guard;
            let live_sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            authorize_command(live_sess.principal.policy, WorkspaceCommandKind::DocMutate)?;
            if live_sess.principal.id != principal_id || live_sess.principal.policy != policy {
                return Err(format!(
                    "Channel session \"{session_id}\" identity changed before staging discard."
                ));
            }
            let before = s.staging.proposals.len();
            if let Some(vid) = variation_id {
                if let Some(existing) = s.staging.proposals.iter().find(|p| p.id == vid) {
                    if existing.private
                        && existing.origin != principal_id
                        && policy != ChannelPolicy::Owner
                    {
                        return Err(format!(
                            "Permission denied: private draft \"{vid}\" belongs to another participant."
                        ));
                    }
                }
                s.staging.proposals.retain(|p| p.id != vid);
                s.staging.staged_seqs.remove(vid);
                s.staging.staged_receipts.remove(vid);
            } else {
                s.staging
                    .proposals
                    .retain(|p| p.private && p.origin != principal_id);
                let live_ids: std::collections::BTreeSet<String> =
                    s.staging.proposals.iter().map(|p| p.id.clone()).collect();
                s.staging.staged_seqs.retain(|k, _| live_ids.contains(k));
                s.staging.staged_receipts.retain(|k, _| live_ids.contains(k));
            }
            if !s
                .staging
                .proposals
                .iter()
                .any(|p| Some(p.id.as_str()) == s.staging.previewing_id.as_deref())
            {
                s.staging.previewing_id = None;
            }
            (s.rev, before.saturating_sub(s.staging.proposals.len()))
        };
        if removed > 0 {
            if let Ok(staging) = self.list_public_channel_staging(workspace_id) {
                self.emit(
                    workspace_id,
                    "staging_updated",
                    rev,
                    json!({ "staging": staging }),
                );
            }
        }
        Ok((rev, removed))
    }
}
