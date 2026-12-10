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
    compile_ui_slice, compile_ui_slice_streaming, merge_doc_imports, merge_ui_foundation,
    sanitize_component_name, UiFoundationSpec, UiImportSpec, UiSliceSpec,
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
        let is_token_entry = |e: &PcEntrypoint| {
            e.target.eq_ignore_ascii_case("any")
                || e.path.ends_with("tokens.pc")
                || e.path.ends_with("theme.pc")
        };
        let active_entry = s
            .pc_entries
            .iter()
            .find(|e| e.active && !is_token_entry(e))
            .or_else(|| s.pc_entries.iter().find(|e| !is_token_entry(e)))
            .or_else(|| s.pc_entries.iter().find(|e| e.active))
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

        let (foundation_updated, mut imports_updated) = self.apply_ui_foundation(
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

        let existing_target_imports: Vec<(String, String)> = workspace_files
            .get(&target_file)
            .and_then(|src| paperclip::parse_document(src, &target_file).ok())
            .map(|doc| {
                doc.imports
                    .into_iter()
                    .map(|i| (i.namespace, i.path))
                    .collect()
            })
            .unwrap_or_default();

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
            // Commit any newly discovered slice imports atomically via field-scoped `EnsureImport`
            // (`pc/<file>/import/<ns>`) in the EXACT SAME batch as `UpsertComponentSource` —
            // zero whole-file write, so sibling parallel workers NEVER conflict!
            let mut batch_ops = Vec::with_capacity(compiled.required_imports.len() + 1);
            for imp in &compiled.required_imports {
                let already = existing_target_imports
                    .iter()
                    .any(|(ns, p)| ns == &imp.alias || p == &imp.path);
                if !already {
                    batch_ops.push(StateOp::Pc {
                        path: target_file.clone(),
                        op: paperclip::MutationOp::EnsureImport {
                            path: imp.path.clone(),
                            namespace: imp.alias.clone(),
                        },
                    });
                    imports_updated = true;
                }
            }
            batch_ops.push(StateOp::Pc {
                path: target_file.clone(),
                op: compiled.op.clone(),
            });
            let mut commit = self.reconcile_batch(
                session_id,
                actor.clone(),
                &format!("Upsert slice {comp_name}"),
                Some(effective_base_rev),
                batch_ops,
                ConflictPolicy::RejectOnConflict,
            );
            // If 2+ parallel workers concurrently added the EXACT SAME idempotent `EnsureImport`
            // (e.g. both `HeroCard` and `MiniCard` mounting `<HeroLottie />` at `base_rev = w_rev`),
            // the reconciler rejects the duplicate `pc/<file>/import/<ns>` write. Re-check live
            // imports, drop already-satisfied `EnsureImport` ops, and retry `UpsertComponentSource`
            // cleanly — preserving full conflict protection on the component itself!
            let only_import_conflicts = matches!(
                &commit,
                Ok(outcome)
                    if matches!(
                        &outcome.status,
                        ReconcileStatus::Blocked { conflicts }
                            if !conflicts.is_empty()
                                && conflicts.iter().all(|c| c.path.as_str().contains("/import/"))
                    )
            );
            if only_import_conflicts {
                let live_imports: Vec<(String, String)> = {
                    let guard = self.sessions.read();
                    guard
                        .get(session_id)
                        .and_then(|s| s.workspace.text_map_under("pc/").get(&target_file).cloned())
                        .and_then(|src| paperclip::parse_document(&src, &target_file).ok())
                        .map(|doc| {
                            doc.imports
                                .into_iter()
                                .map(|i| (i.namespace, i.path))
                                .collect()
                        })
                        .unwrap_or_default()
                };
                let mut retry_ops = Vec::with_capacity(compiled.required_imports.len() + 1);
                for imp in &compiled.required_imports {
                    if !live_imports
                        .iter()
                        .any(|(ns, p)| ns == &imp.alias || p == &imp.path)
                    {
                        retry_ops.push(StateOp::Pc {
                            path: target_file.clone(),
                            op: paperclip::MutationOp::EnsureImport {
                                path: imp.path.clone(),
                                namespace: imp.alias.clone(),
                            },
                        });
                    }
                }
                retry_ops.push(StateOp::Pc {
                    path: target_file.clone(),
                    op: compiled.op,
                });
                commit = self.reconcile_batch(
                    session_id,
                    actor.clone(),
                    &format!("Upsert slice {comp_name}"),
                    Some(effective_base_rev),
                    retry_ops,
                    ConflictPolicy::RejectOnConflict,
                );
            }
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

    /// Ephemeral component-scoped live preview for intra-slice streaming.
    ///
    /// Keyed by `(stream_id, path, component_name)` in `Session::streaming_pc_buffers` so N
    /// parallel workers streaming into the SAME `.pc` file compose deterministically onto the
    /// latest committed AST without overwriting each other, clobbering human edits, or polluting
    /// committed `html_cache`.
    #[allow(clippy::too_many_arguments)]
    pub fn stream_ui_slice_preview(
        &self,
        session_id: &str,
        rel_path: &str,
        tokens_file: Option<&str>,
        spec: &UiSliceSpec,
        actor: Actor,
        stream_id: &str,
    ) -> Result<bool, String> {
        let clean = rel_path.trim_start_matches('/').trim_start_matches("pc/");
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }

        let workspace_files = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            s.workspace.text_map_under("pc/")
        };

        let Some(slice_doc) =
            compile_ui_slice_streaming(spec, tokens_file, clean, &workspace_files)
        else {
            return Ok(false);
        };

        let comp_name = sanitize_component_name(&spec.name, 0);
        let target = slice_doc.effective_target().to_string();

        let (rev, should_emit, emit_payload) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let now = now_epoch_ms();
            let first_live_frame = s.live_html_cache.is_none();
            s.evict_expired_streams(now);
            s.streaming_pc_buffers.insert(
                stream_id.to_string(),
                StreamPcBuffer {
                    stream_id: stream_id.to_string(),
                    path: clean.to_string(),
                    component_name: Some(comp_name.clone()),
                    actor_id: actor.id,
                    base_rev: None,
                    content: String::new(),
                    parsed: Some(slice_doc),
                    updated_at_ms: now,
                },
            );

            let (patch_count, hot_reloaded, _, payload) = self.render_streaming_overlay_locked(
                s,
                clean,
                &target,
                true,
                true,
                now,
                Some(stream_id),
                Some(&comp_name),
            );
            let should_emit = hot_reloaded && (patch_count > 0 || first_live_frame);
            (s.rev, should_emit, payload)
        };

        if should_emit {
            self.emit(session_id, "pc_updated", rev, emit_payload);
        }
        Ok(should_emit)
    }

    /// Abort a single component-scoped streaming preview without disturbing sibling active streams.
    pub fn abort_ui_slice_preview(
        &self,
        session_id: &str,
        rel_path: &str,
        actor: Actor,
        stream_id: &str,
    ) {
        let _ = self.stream_pc_chunk_with_options(
            session_id,
            rel_path,
            "abort",
            "",
            actor,
            Some(stream_id),
            None,
            false,
        );
    }
}
