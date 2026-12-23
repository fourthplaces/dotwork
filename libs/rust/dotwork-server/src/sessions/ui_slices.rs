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

use std::collections::{BTreeMap, HashSet};

use dotwork_paperclip::slice::{
    compile_ui_slice, compile_ui_slice_streaming, merge_doc_imports, merge_ui_foundation,
    sanitize_component_name, UiFoundationSpec, UiImportSpec, UiSliceSpec,
};
use serde::{Deserialize, Serialize};

use super::*;

pub(crate) const FRAME_GUTTER_PX: f64 = 48.0;

pub(crate) fn extract_frames_from_doc(doc: &paperclip::Document) -> Vec<[f64; 4]> {
    let mut frames = Vec::new();
    for comp in &doc.components {
        let Some(ann) = comp.doc.as_ref().and_then(|d| d.annotation("frame")) else {
            continue;
        };
        let get = |k: &str, default: f64| -> f64 {
            ann.args
                .iter()
                .find(|a| a.name.as_deref() == Some(k))
                .and_then(|a| a.value.as_f64())
                .unwrap_or(default)
        };
        frames.push([
            get("x", 40.0),
            get("y", 40.0),
            get("width", 400.0).max(120.0),
            get("height", 300.0).max(80.0),
        ]);
    }
    frames
}

pub(crate) fn collect_existing_frames(target_src: Option<&str>, target_file: &str) -> Vec<[f64; 4]> {
    let Some(src) = target_src else {
        return Vec::new();
    };
    let Ok(doc) = paperclip::parse_document(src, target_file) else {
        return Vec::new();
    };
    extract_frames_from_doc(&doc)
}

pub(crate) fn frames_overlap_with_gutter(a: [f64; 4], b: [f64; 4], gutter: f64) -> bool {
    a[0] < b[0] + b[2] + gutter
        && a[0] + a[2] + gutter > b[0]
        && a[1] < b[1] + b[3] + gutter
        && a[1] + a[3] + gutter > b[1]
}

/// Deterministically guarantee ZERO overlapping artboards on the canvas (shared identically by
/// MCP `dotwork_upsert_ui_slices`, Studio Chat, and Shotgun workers), even when multiple parallel
/// agents pick `[40, 40, w, h]`, non-finite coordinates, or collide with existing components.
pub(crate) fn place_non_overlapping_frame(
    desired: [f64; 4],
    occupied: &mut Vec<[f64; 4]>,
) -> [f64; 4] {
    let safe_coord = |v: f64, fallback: f64| -> f64 {
        if v.is_finite() {
            v.clamp(-10_000.0, 100_000.0).round()
        } else {
            fallback
        }
    };
    let w = if desired[2].is_finite() {
        desired[2].clamp(120.0, 4096.0).round()
    } else {
        400.0
    };
    let h = if desired[3].is_finite() {
        desired[3].clamp(80.0, 4096.0).round()
    } else {
        300.0
    };
    let mut candidate = [safe_coord(desired[0], 40.0), safe_coord(desired[1], 40.0), w, h];

    if occupied
        .iter()
        .any(|&occ| frames_overlap_with_gutter(candidate, occ, FRAME_GUTTER_PX))
    {
        let mut cursor_x = occupied
            .iter()
            .filter(|occ| {
                candidate[1] < occ[1] + occ[3] + FRAME_GUTTER_PX
                    && candidate[1] + h + FRAME_GUTTER_PX > occ[1]
            })
            .map(|occ| occ[0] + occ[2] + FRAME_GUTTER_PX)
            .fold(40.0_f64, f64::max)
            .round();
        let mut cursor_y = candidate[1].max(40.0).round();
        for _ in 0..32 {
            candidate = [cursor_x, cursor_y, w, h];
            if !occupied
                .iter()
                .any(|&occ| frames_overlap_with_gutter(candidate, occ, FRAME_GUTTER_PX))
            {
                break;
            }
            if cursor_x + w > 1800.0 {
                cursor_x = 40.0;
                cursor_y = occupied
                    .iter()
                    .map(|occ| occ[1] + occ[3] + FRAME_GUTTER_PX)
                    .fold(cursor_y + h + FRAME_GUTTER_PX, f64::max)
                    .round();
            } else {
                cursor_x += w + FRAME_GUTTER_PX;
            }
        }
        if occupied
            .iter()
            .any(|&occ| frames_overlap_with_gutter(candidate, occ, FRAME_GUTTER_PX))
        {
            let max_bottom = occupied
                .iter()
                .map(|occ| occ[1] + occ[3] + FRAME_GUTTER_PX)
                .fold(40.0_f64, f64::max)
                .round();
            candidate = [40.0, max_bottom, w, h];
        }
    }

    occupied.push(candidate);
    candidate
}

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<[f64; 4]>,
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
        let guard = self.read_session(session_id)?;
        let s = &*guard;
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
        let file = s.normalize_pc_rel(
            req_file
                .or_else(|| active_entry.map(|e| e.path.as_str()))
                .unwrap_or("app.pc"),
        );
        let default_tokens = if pc_files.contains_key("tokens.pc") {
            "tokens.pc"
        } else if pc_files.contains_key("theme.pc") {
            "theme.pc"
        } else {
            "tokens.pc"
        };
        let tokens_file = s.normalize_pc_rel(req_tokens_file.unwrap_or(default_tokens));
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
            let guard = self.read_session(session_id)?;
            let s = &*guard;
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
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (s.workspace.text_map_under("pc/"), req.base_rev.unwrap_or(s.rev))
        };

        let existing_doc = workspace_files
            .get(&target_file)
            .and_then(|src| paperclip::parse_document(src, &target_file).ok());
        let existing_target_imports: Vec<(String, String)> = existing_doc
            .as_ref()
            .map(|doc| {
                doc.imports
                    .iter()
                    .map(|i| (i.namespace.clone(), i.path.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut existing_component_names: HashSet<String> = existing_doc
            .as_ref()
            .map(|doc| doc.components.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default();
        let mut occupied_frames: Vec<[f64; 4]> = existing_doc
            .as_ref()
            .map(extract_frames_from_doc)
            .unwrap_or_default();

        let mut results = Vec::with_capacity(req.slices.len());
        let mut committed_components = Vec::new();
        let mut last_rev = start_rev;

        for (slice_idx, mut slice) in req.slices.into_iter().enumerate() {
            if slice.target.trim().is_empty() {
                slice.target = target_kw.clone();
            }
            let norm_name = sanitize_component_name(&slice.name, slice_idx);
            let is_new_component = !existing_component_names.contains(&norm_name);
            if is_new_component {
                if let Some(desired_frame) = slice.frame {
                    slice.frame = Some(place_non_overlapping_frame(
                        desired_frame,
                        &mut occupied_frames,
                    ));
                }
            }
            let committed_frame = slice.frame;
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
                        frame: committed_frame,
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
                    self.try_read_session(session_id)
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
                        existing_component_names.insert(comp_name.clone());
                        committed_components.push(comp_name.clone());
                        results.push(UiSliceCommitResult {
                            name: comp_name,
                            status: "committed".to_string(),
                            warning_count,
                            frame: committed_frame,
                            error: None,
                        });
                    }
                    other => results.push(UiSliceCommitResult {
                        name: comp_name,
                        status: "failed".to_string(),
                        warning_count,
                        frame: committed_frame,
                        error: Some(format!("reconciler rejected slice: {other:?}")),
                    }),
                },
                Err(e) => results.push(UiSliceCommitResult {
                    name: comp_name,
                    status: "failed".to_string(),
                    warning_count,
                    frame: committed_frame,
                    error: Some(e),
                }),
            }
        }

        let final_rev = self
            .try_read_session(session_id)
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
        let clean_owned = self.normalize_session_pc_rel(session_id, rel_path);
        let clean = clean_owned.as_str();
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }

        let workspace_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.workspace.text_map_under("pc/")
        };

        let Some(slice_doc) =
            compile_ui_slice_streaming(spec, tokens_file, clean, &workspace_files)
        else {
            return Ok(false);
        };

        let comp_name = sanitize_component_name(&spec.name, 0);
        let target = slice_doc.effective_target().to_string();

        const PREVIEW_OVERLAY_MIN_INTERVAL_MS: u64 = 33;
        let (rev, should_emit, emit_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let now = now_epoch_ms();
            let first_live_frame = s.live_html_cache.is_none();
            s.evict_expired_streams(now);
            // M30 (`P1-03`): Reject reusing an active whole-file stream ID for component-slice
            // streaming, and key slices by `(actor_id, stream_id, path, component_name)` so
            // parallel slices never clobber each other or whole-file previews.
            let slot_key = (actor.id.clone(), stream_id.to_string());
            if s.committing_stream_slots.contains(&slot_key) {
                return Err(format!(
                    "Stream `{stream_id}` currently has a commit in flight and cannot be reused for component-slice streaming."
                ));
            }
            let whole_key = super::StreamBufferKey::WholeFile {
                actor_id: actor.id.clone(),
                stream_id: stream_id.to_string(),
            };
            if s.streaming_pc_buffers.contains_key(&whole_key) {
                return Err(format!(
                    "Stream `{stream_id}` is already active as a whole-file preview and cannot be reused for component-slice streaming."
                ));
            }
            {
                s.prune_idle_stream_slots(now);
                let g = s.stream_slot_gens.entry(slot_key).or_insert(0);
                *g = g.saturating_add(1);
            }
            let buf_key = super::StreamBufferKey::Slice {
                actor_id: actor.id.clone(),
                stream_id: stream_id.to_string(),
                path: clean.to_string(),
                component_name: comp_name.clone(),
            };
            let is_new_stream = !s.streaming_pc_buffers.contains_key(&buf_key);
            s.streaming_pc_buffers.insert(
                buf_key,
                StreamPcBuffer {
                    stream_id: stream_id.to_string(),
                    path: clean.to_string(),
                    component_name: Some(comp_name.clone()),
                    actor_id: actor.id,
                    base_rev: None,
                    content: String::new(),
                    parsed: Some(slice_doc),
                    updated_at_ms: now,
                    generation: super::next_stream_buffer_generation(),
                },
            );

            // Coalesce N parallel workers streaming into the same `.pc` file onto one shared
            // 30fps projection cadence (always projecting immediately for a new stream's first
            // ghost artboard so `t = 0ms` stays instantaneous!).
            let last_emit = s
                .last_streaming_overlay_emit_ms
                .get(clean)
                .copied()
                .unwrap_or(0);
            let due = is_new_stream
                || first_live_frame
                || now.saturating_sub(last_emit) >= PREVIEW_OVERLAY_MIN_INTERVAL_MS;
            if !due {
                (s.rev, false, Value::Null)
            } else {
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
                if should_emit {
                    s.last_streaming_overlay_emit_ms
                        .insert(clean.to_string(), now);
                }
                (s.rev, should_emit, payload)
            }
        };

        if should_emit {
            self.emit_ephemeral(session_id, "pc_updated", rev, emit_payload);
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

    /// Reserve a non-overlapping canvas artboard slot and emit an ephemeral `agent_frame_started`
    /// preloader event so Studio renders an honest architectural Artboard Preloader at exact
    /// world coordinates while an agent synthesizes a new screen.
    #[allow(clippy::too_many_arguments)]
    pub fn reserve_agent_frame(
        &self,
        session_id: &str,
        name: &str,
        req_file: Option<&str>,
        requested_frame: Option<[f64; 4]>,
        agent_id: &str,
        connection_id: Option<&str>,
        agent_name: &str,
        model: Option<&str>,
        label: Option<&str>,
    ) -> Result<(String, [f64; 4]), String> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err("reserve_agent_frame requires a non-empty component `name`.".to_string());
        }
        let (_target, file, _tokens_file, rev, pc_files) =
            self.resolve_ui_slice_targets(session_id, None, req_file, None)?;
        let mut occupied = collect_existing_frames(pc_files.get(&file).map(String::as_str), &file);
        let desired = requested_frame.unwrap_or([40.0, 40.0, 400.0, 680.0]);
        let placed = place_non_overlapping_frame(desired, &mut occupied);
        let status_label = label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Generating {clean_name}…"));

        self.set_agent_focus_connection(
            session_id,
            agent_id,
            connection_id,
            agent_name,
            Some(file.clone()),
            Some(clean_name.to_string()),
            Some(clean_name.to_string()),
            ParticipantActivity {
                status: ActivityStatus::Editing,
                label: Some(status_label.clone()),
                target_scope: Some(clean_name.to_string()),
            },
            Some(45_000),
        );

        self.emit_ephemeral(
            session_id,
            "agent_frame_started",
            rev,
            json!({
                "id": clean_name,
                "name": clean_name,
                "file": file,
                "frame": placed,
                "agentName": agent_name,
                "model": model,
                "label": status_label,
            }),
        );
        Ok((file, placed))
    }

    /// Settle a previously reserved Artboard Preloader once its real `.pc` component commits,
    /// allowing Studio to cross-fade cleanly from preloader into the live artboard.
    pub fn settle_agent_frame(
        &self,
        session_id: &str,
        name: &str,
        file: &str,
        frame: Option<[f64; 4]>,
        agent_name: &str,
    ) {
        let rev = self
            .try_read_session(session_id)
            .map(|s| s.rev)
            .unwrap_or(0);
        self.emit_ephemeral(
            session_id,
            "agent_frame_settled",
            rev,
            json!({
                "id": name,
                "name": name,
                "file": file,
                "frame": frame,
                "agentName": agent_name,
            }),
        );
    }
}
