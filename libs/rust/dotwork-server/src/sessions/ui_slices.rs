//! Pure zero-LLM live UI Slice Committer (`Layer 2` of Dotwork's parallel authoring architecture).
//!
//! Applies [`dotwork_paperclip::slice`] (`merge_ui_foundation`, `merge_doc_imports`,
//! `compile_ui_slice`) onto a live [`SessionStore`] through [`SessionReconciler`]:
//! - Accepts foundation-only, single-slice, or atomic multi-slice batches in **native `.pc`**
//!   (universal across `html`, `swiftui`, `compose`, `dotwork/brushwork`, `dotwork/skin`,
//!   `custom/*`, and mixed-media wrappers) OR optional foreign `html` dialect.
//! - Zero LLM awareness, zero HTML-compiler types, zero NDJSON awareness.
//! - Shared identically by external agents (Claude Code / Antigravity via `dotwork_upsert_ui_slices`),
//!   built-in Studio Designer, and [`super::shotgun`].

use std::collections::BTreeMap;

use dotwork_paperclip::slice::{
    compile_ui_slice, merge_doc_imports, merge_ui_foundation, UiFoundationSpec, UiImportSpec,
    UiSliceSpec,
};
use serde::{Deserialize, Serialize};

use super::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertUiSlicesRequest {
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub tokens_file: Option<String>,
    #[serde(default)]
    pub foundation: Option<UiFoundationSpec>,
    #[serde(default)]
    pub slices: Vec<UiSliceSpec>,
    #[serde(default)]
    pub base_rev: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSliceCommitResult {
    pub name: String,
    pub status: String,
    pub warning_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertUiSlicesOutcome {
    pub file: String,
    pub tokens_file: String,
    pub target: String,
    pub foundation_updated: bool,
    pub imports_updated: bool,
    pub slices: Vec<UiSliceCommitResult>,
    pub committed_components: Vec<String>,
    pub rev: u64,
}

impl SessionStore {
    /// Resolve `(target, file, tokens_file, start_rev, pc_files)` for a live session.
    pub(super) fn resolve_ui_slice_targets(
        &self,
        session_id: &str,
        req_target: Option<&str>,
        req_file: Option<&str>,
        req_tokens_file: Option<&str>,
    ) -> Result<(String, String, String, u64, BTreeMap<String, String>), String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let pc_files = s.workspace.text_map_under("pc/");
        let active_entry = s
            .pc_entries
            .iter()
            .find(|e| e.active)
            .or_else(|| s.pc_entries.first());
        let target = req_target
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .or_else(|| active_entry.map(|e| e.target.clone()))
            .unwrap_or_else(|| "html".to_string());
        let file = req_file
            .map(str::to_string)
            .or_else(|| active_entry.map(|e| e.path.clone()))
            .unwrap_or_else(|| "app.pc".to_string())
            .trim_start_matches('/')
            .trim_start_matches("pc/")
            .to_string();
        let tokens_file = req_tokens_file
            .map(str::to_string)
            .unwrap_or_else(|| {
                if pc_files.contains_key("tokens.pc") {
                    "tokens.pc".to_string()
                } else if pc_files.contains_key("theme.pc") {
                    "theme.pc".to_string()
                } else {
                    "tokens.pc".to_string()
                }
            })
            .trim_start_matches('/')
            .trim_start_matches("pc/")
            .to_string();
        Ok((target, file, tokens_file, s.rev, pc_files))
    }

    /// Non-destructively merge shared tokens/dark overrides (defaulting new token files to
    /// `target any`) and ensure `target_file` exists with all required cross-target `imports`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_ui_foundation(
        &self,
        session_id: &str,
        target_file: &str,
        tokens_file: &str,
        target_kw: &str,
        foundation: Option<&UiFoundationSpec>,
        extra_imports: &[UiImportSpec],
        actor: Actor,
    ) -> Result<(bool, bool), String> {
        let pc_files = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.workspace.text_map_under("pc/")
        };

        let mut foundation_updated = false;
        let mut has_tokens_file = pc_files.contains_key(tokens_file);
        if let Some(f) = foundation {
            if let Some(merged_tok) =
                merge_ui_foundation(pc_files.get(tokens_file).map(String::as_str), tokens_file, f)?
            {
                self.write_pc_file_reconciled(
                    session_id,
                    tokens_file,
                    &merged_tok,
                    actor.clone(),
                    None,
                    ConflictPolicy::LastWriteWins,
                )?;
                foundation_updated = true;
                has_tokens_file = true;
            }
        }

        let mut desired_imports: Vec<UiImportSpec> = Vec::new();
        if has_tokens_file && tokens_file != target_file && !pc_files.contains_key(target_file) {
            desired_imports.push(UiImportSpec {
                path: format!("./{tokens_file}"),
                alias: "t".to_string(),
            });
        }
        if let Some(f) = foundation {
            desired_imports.extend(f.imports.iter().cloned());
        }
        desired_imports.extend(extra_imports.iter().cloned());

        let mut imports_updated = false;
        if let Some(merged_target) = merge_doc_imports(
            pc_files.get(target_file).map(String::as_str),
            target_file,
            target_kw,
            &desired_imports,
        )? {
            self.write_pc_file_reconciled(
                session_id,
                target_file,
                &merged_target,
                actor,
                None,
                ConflictPolicy::LastWriteWins,
            )?;
            imports_updated = true;
        }

        Ok((foundation_updated, imports_updated))
    }

    /// Pure zero-LLM commit of foundation (tokens/dark overrides/imports) and/or 1..N UI slices
    /// into a live Studio session via disjoint `MutationOp::UpsertComponentSource` ops.
    pub fn upsert_ui_slices(
        &self,
        session_id: &str,
        req: UpsertUiSlicesRequest,
        actor: Actor,
    ) -> Result<UpsertUiSlicesOutcome, String> {
        let (target_kw, target_file, tokens_file, start_rev, _) = self.resolve_ui_slice_targets(
            session_id,
            req.target.as_deref(),
            req.file.as_deref(),
            req.tokens_file.as_deref(),
        )?;

        let all_slice_imports: Vec<UiImportSpec> = req
            .slices
            .iter()
            .flat_map(|s| s.imports.iter().cloned())
            .collect();

        let (foundation_updated, imports_updated) = self.apply_ui_foundation(
            session_id,
            &target_file,
            &tokens_file,
            &target_kw,
            req.foundation.as_ref(),
            &all_slice_imports,
            actor.clone(),
        )?;

        // Refresh live workspace snapshot after foundation/imports so slices snap against new tokens.
        let (workspace_files, effective_base_rev) = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (s.workspace.text_map_under("pc/"), req.base_rev.unwrap_or(s.rev))
        };

        let mut results = Vec::with_capacity(req.slices.len());
        let mut committed_components = Vec::new();
        let mut last_rev = start_rev;

        for mut slice in req.slices {
            if slice.target.trim().is_empty() {
                slice.target = target_kw.clone();
            }
            let compiled = match compile_ui_slice(
                &slice,
                Some(&tokens_file),
                &target_file,
                &workspace_files,
            ) {
                Ok(c) => c,
                Err(e) => {
                    results.push(UiSliceCommitResult {
                        name: slice.name,
                        status: "failed".to_string(),
                        warning_count: 0,
                        error: Some(e),
                    });
                    continue;
                }
            };

            let warning_count = compiled.warnings.len();
            let comp_name = compiled.name.clone();
            let commit = self.reconcile_batch(
                session_id,
                actor.clone(),
                &format!("Upsert slice {comp_name}"),
                Some(effective_base_rev),
                vec![StateOp::Pc {
                    path: target_file.clone(),
                    op: compiled.op,
                }],
                ConflictPolicy::RejectOnConflict,
            );
            match commit {
                Ok(outcome) => match outcome.status {
                    ReconcileStatus::Committed { .. } => {
                        last_rev = outcome.rev;
                        committed_components.push(comp_name.clone());
                        results.push(UiSliceCommitResult {
                            name: comp_name,
                            status: "committed".to_string(),
                            warning_count,
                            error: None,
                        });
                    }
                    other => results.push(UiSliceCommitResult {
                        name: comp_name,
                        status: "failed".to_string(),
                        warning_count,
                        error: Some(format!("reconciler rejected slice: {other:?}")),
                    }),
                },
                Err(e) => results.push(UiSliceCommitResult {
                    name: comp_name,
                    status: "failed".to_string(),
                    warning_count,
                    error: Some(e),
                }),
            }
        }

        let final_rev = self
            .sessions
            .read()
            .get(session_id)
            .map(|s| s.rev)
            .unwrap_or(last_rev);

        Ok(UpsertUiSlicesOutcome {
            file: target_file,
            tokens_file,
            target: target_kw,
            foundation_updated,
            imports_updated,
            slices: results,
            committed_components,
            rev: final_rev,
        })
    }
}
