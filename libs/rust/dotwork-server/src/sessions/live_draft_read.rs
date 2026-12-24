//! Read, manifest, source-map, and compile-pc projections for Live Draft Takes (`take/live-bar/*`).
//!
//! Extracted from `sessions/live_draft.rs` to keep draft read/compile projections modular and enforce:
//! - Versioned backward-compatible wire fields (`authorityInstanceId`, `sessionIncarnation`,
//!   `manifestVersion`, `projectionGen`, `refExists`, `capabilities`, compiler-resolved `dependencies`).
//! - Complete 9-tuple [`CompileCacheKey`] caching for `/draft/compile-pc` (Gate B15).
//! - Healthy missing explicit `?ref=<name>` returning `200 OK` with `refExists: false` on
//!   `/draft/live-manifest` (never `404`), while `CorruptStore` preserves its exact error (Gate E4b).
//! - Optional `?strictRef=1` on `/draft/compile-pc` returning `404 RefNotFound` ONLY when requested.
//! - Reader authorization over refs via [`crate::projection::ReaderAuthorizedGraphView`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use paperclip::source_map::{build_workspace_source_map, PcSourceMap};
use paperclip::{parse_document, PcGraph};
use paperclip_html::{
    emit_react_dts, emit_react_tsx_with_options, lower_html_css_with_options, HtmlLowerOptions,
    ReactCodegenOptions,
};
use serde_json::{json, Value};

use crate::history_engine::{TreeView, MAIN_REF};
use crate::workspace_store::WorkspaceReader;

use super::live_draft::{
    collect_effective_take_unresolved_conflicts, compute_review_draft_hash, count_beats_ahead,
    diff_tree_paths, effective_ref_revision_hash, infer_token_prefix_from_view,
    is_publishable_non_pc_path, normalize_ws_path_for_draft, resolve_ws_path_on_disk_checked,
    LIVE_BAR_DEFAULT_REF,
};
use super::SessionStore;

/// Typed error returned by strict draft compile (`?strictRef=1`) so routes distinguish
/// `404 RefNotFound` from `400 Bad Request` cleanly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftCompileError {
    RefNotFound { ref_name: String },
    Other(String),
}

impl DraftCompileError {
    pub fn into_message(self) -> String {
        match self {
            Self::RefNotFound { ref_name } => format!("Draft ref `{ref_name}` not found."),
            Self::Other(msg) => msg,
        }
    }
}

/// Compile a `.pc` file strictly from `view`, returning transpiled JS/TSX/CSS/DTS, components,
/// and compiler-resolved `dependencies: Vec<String>` from `PcGraph::documents` (excluding `clean_pc`).
pub(super) fn compile_pc_from_view(
    view: &TreeView<'_>,
    pc_path: &str,
    css_import_path: Option<&str>,
    emit_dev_provenance: bool,
    token_prefix_override: Option<&str>,
    extra_fonts: &[paperclip::FontConfig],
    global_styles: &[String],
) -> Result<Value, String> {
    let clean_pc = pc_path.trim().trim_start_matches('/').replace('\\', "/");
    if clean_pc.is_empty() || view.read_text(&format!("pc/{clean_pc}")).is_none() {
        return Err(format!(
            "Compile `{clean_pc}` failed: document `pc/{clean_pc}` not found in selected view."
        ));
    }
    let graph = PcGraph::load(&clean_pc, view)
        .map_err(|e| format!("Compile `{clean_pc}` failed: {e}"))?;
    let inferred_prefix = infer_token_prefix_from_view(view);
    let token_prefix = token_prefix_override.or(inferred_prefix.as_deref());
    let lower_opts = HtmlLowerOptions {
        extra_fonts,
        global_styles,
        token_prefix,
        emit_imported_tokens: false,
        emit_imported_component_css: false,
        ..HtmlLowerOptions::default()
    };
    let output = lower_html_css_with_options(&graph, &lower_opts)?;

    let file_name = Path::new(&clean_pc)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&clean_pc);
    let css_import = css_import_path
        .map(str::to_string)
        .unwrap_or_else(|| format!("./{file_name}.css"));

    let react_opts = ReactCodegenOptions {
        dev_provenance_file: emit_dev_provenance.then(|| clean_pc.clone()),
        ..ReactCodegenOptions::default()
    };
    let tsx = emit_react_tsx_with_options(&output, &css_import, &react_opts);
    let js = dotwork_compiler::code_bundler::transpile_tsx_to_esm(
        &format!("{clean_pc}.tsx"),
        &tsx,
    )
    .ok();
    let dts = emit_react_dts(&output);

    let components: Vec<Value> = output
        .components
        .iter()
        .map(|c| {
            let variants: Vec<String> = c
                .variants
                .iter()
                .map(|v| match &v.kind {
                    paperclip::ast::VariantKind::Boolean { name, .. } => name.clone(),
                    paperclip::ast::VariantKind::Exclusive { group, .. } => group.clone(),
                })
                .collect();
            json!({
                "name": c.name,
                "variants": variants,
            })
        })
        .collect();

    // Compiler-resolved transitive `.pc` dependencies (replaces fragile regex import scanning in Vite!).
    let dependencies: Vec<String> = graph
        .documents
        .keys()
        .filter(|dep| dep.as_str() != clean_pc.as_str() && dep.as_str() != graph.entry.as_str())
        .cloned()
        .collect();

    Ok(json!({
        "ok": true,
        "pcPath": clean_pc,
        "js": js,
        "tsx": tsx,
        "css": output.css,
        "dts": dts,
        "components": components,
        "dependencies": dependencies,
        "globalStyles": output.global_styles,
    }))
}

pub(super) fn build_source_map_for_view(view: &TreeView<'_>) -> PcSourceMap {
    let mut parsed_docs: BTreeMap<String, (paperclip::Document, String)> = BTreeMap::new();
    for rel in view.list_pc_rel_paths() {
        let ws_path = format!("pc/{rel}");
        let Some(src) = view.read_text(&ws_path) else {
            continue;
        };
        if let Ok(doc) = parse_document(&src, &rel) {
            parsed_docs.insert(rel, (doc, src));
        }
    }
    build_workspace_source_map(&parsed_docs)
}

impl SessionStore {
    /// Snapshot of the live-bar Draft Take vs. disk `main` (auto-hydrating any saved local draft).
    pub fn live_draft_manifest(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<Value, String> {
        self.live_draft_manifest_for_incarnation(session_id, ref_name, None)
    }

    /// Incarnation-fenced snapshot of the live-bar Draft Take vs. disk `main` (`C6 P1-11`, Contract 5.1):
    /// validates `expected_incarnation` atomically inside the session lock AND embeds `authorityInstanceId`,
    /// `sessionIncarnation`, `manifestVersion`, `projectionGen`, `refExists`, and `capabilities`.
    ///
    /// - When `CasHealth::Corrupt(err)`, fails closed returning the exact stored error (Gate E4b).
    /// - When healthy and an explicit ref is absent (or unauthorized for the public reader), returns
    ///   `Ok` (`200 OK`) with `refExists: false` and `hasDraft: false` (never `404`!).
    pub fn live_draft_manifest_for_incarnation(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        expected_incarnation: Option<u64>,
    ) -> Result<Value, String> {
        let ref_key = ref_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF);
        let caps = self.designer.capabilities();
        let authority_instance_id = self.authority_instance_id().to_string();

        let mut guard = self.write_session_for_incarnation(session_id, expected_incarnation)?;
        let s = &mut *guard;
        let locked_incarnation = s.incarnation;
        self.hydrate_persisted_live_draft_if_present(s, ref_key)?;

        let pub_reader = dotwork_workspace_core::ReaderContext::public(
            authority_instance_id.clone(),
            locked_incarnation,
        );
        let gv = crate::projection::ReaderAuthorizedGraphView::new(
            s.workspace.history(),
            &pub_reader,
        );
        let h = s.workspace.history();
        let main_view = h.live_view();
        let main_beat_id = h.live_beat_id().to_string();
        let main_tree_sha = h.live_tree_sha256().to_string();

        let ref_visible = ref_key == MAIN_REF || gv.is_ref_visible(ref_key);
        let ref_exists = if ref_key == MAIN_REF {
            true
        } else {
            ref_visible && h.resolve_ref(ref_key).is_some()
        };

        let pending_del_vec: Vec<String> = s
            .draft_pending_deletes
            .get(ref_key)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();
        let (has_draft, meta_changed, draft_beat_id, draft_tree_sha, mut changed_paths, unsaved_beats) =
            if ref_visible {
                if let Some(draft_beat) = h.resolve_ref(ref_key).map(str::to_string) {
                    if let Some(draft_view) = h.project_ref(ref_key) {
                        let raw_sha = draft_view.tree_snapshot().compute_hash();
                        let sha = compute_review_draft_hash(&raw_sha, &pending_del_vec);
                        let is_ancestor = h.lca_beat(h.live_beat_id(), &draft_beat).as_deref()
                            == Some(draft_beat.as_str());
                        let mut changes = if is_ancestor {
                            Vec::new()
                        } else {
                            diff_tree_paths(&main_view, &draft_view)
                        };
                        for dp in &pending_del_vec {
                            let already = changes
                                .iter()
                                .any(|v| v.get("path").and_then(Value::as_str) == Some(dp.as_str()));
                            if !already {
                                changes.push(json!({
                                    "path": dp,
                                    "changeKind": "removed",
                                    "sha256": Value::Null,
                                    "mediaType": Value::Null,
                                }));
                            }
                        }
                        // P1-14 + M34 (`P1-04`): Metadata-only Takes (`next_meta` edits without doc
                        // diffs) AND converged Takes with unresolved hydrated conflict provenance MUST
                        // be visible as active drafts (`hasDraft: true`) in the manifest and Live Bar!
                        let meta_changed = !is_ancestor
                            && draft_view.tree_snapshot().meta != main_view.tree_snapshot().meta;
                        let has_unresolved_conflicts =
                            !collect_effective_take_unresolved_conflicts(s, ref_key, &draft_beat)
                                .is_empty();
                        let has_any_draft =
                            !changes.is_empty() || meta_changed || has_unresolved_conflicts;
                        let ahead = if is_ancestor {
                            if has_any_draft { 1 } else { 0 }
                        } else {
                            count_beats_ahead(h, ref_key)
                        };
                        (
                            has_any_draft,
                            meta_changed,
                            Some(draft_beat),
                            Some(sha),
                            changes,
                            ahead,
                        )
                    } else {
                        (false, false, None, None, Vec::new(), 0)
                    }
                } else {
                    (false, false, None, None, Vec::new(), 0)
                }
            } else {
                (false, false, None, None, Vec::new(), 0)
            };

        // M27 (`P1-19`): Attach server-authoritative canonical `diskPath` to every changed path
        // so Vite/LiveOverlayController match host files strictly by server resolution instead of
        // probing multiple physical paths (`projectRoot/code/...`, `projectRoot/...`, etc.).
        for item in &mut changed_paths {
            let Some(ws_path) = item.get("path").and_then(Value::as_str).map(str::to_string) else {
                continue;
            };
            let resolved_disk: Option<PathBuf> = if let Some(rel) = ws_path.strip_prefix("pc/") {
                s.pc_disk_base_dir()
                    .map(|base| SessionStore::canonical_or_absolute(&base.join(rel)))
            } else if is_publishable_non_pc_path(&ws_path) {
                resolve_ws_path_on_disk_checked(s, &ws_path)
                    .ok()
                    .flatten()
                    .map(|p| SessionStore::canonical_or_absolute(&p))
                    .filter(|p| {
                        allowed_roots.is_empty()
                            || allowed_roots
                                .iter()
                                .any(|r| p.starts_with(&SessionStore::canonical_or_absolute(r)))
                    })
            } else {
                None
            };
            if let (Some(obj), Some(dp)) = (item.as_object_mut(), resolved_disk) {
                obj.insert("diskPath".to_string(), json!(dp.display().to_string()));
            }
        }

        let pc_dirs_rel: Vec<String> = s
            .project_root
            .as_ref()
            .map(|root| {
                let canon_root = SessionStore::canonical_or_absolute(root);
                s.pc_allowed_dirs
                    .iter()
                    .filter_map(|d| {
                        let cd = SessionStore::canonical_or_absolute(d);
                        cd.strip_prefix(&canon_root)
                            .ok()
                            .map(|p| p.to_string_lossy().replace('\\', "/"))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let pc_files = main_view.list_pc_rel_paths();
        let open_threads: Vec<Value> = s
            .room
            .threads
            .values()
            .filter(|t| t.id != crate::room::MAIN_THREAD_ID)
            .map(|t| {
                let entries = s.room.messages_for(Some(&t.id));
                json!({
                    "id": t.id,
                    "status": t.status,
                    "anchor": t.anchor,
                    "entryCount": t.entry_count,
                    "messages": entries,
                })
            })
            .collect();

        Ok(json!({
            "authorityInstanceId": authority_instance_id,
            "sessionId": session_id,
            "sessionIncarnation": locked_incarnation,
            "manifestVersion": s.manifest_version,
            "projectionGen": s.projection_gen,
            "refName": ref_key,
            "refExists": ref_exists,
            "capabilities": {
                "liveView": true,
                "legacyEvents": true,
                "foreignTakeLiveView": true,
            },
            "hasDraft": has_draft,
            "metaChanged": meta_changed,
            "unsavedBeats": unsaved_beats,
            "mainBeatId": main_beat_id,
            "mainTreeSha256": main_tree_sha,
            "draftBeatId": draft_beat_id,
            "draftTreeSha256": draft_tree_sha,
            "changedPaths": changed_paths,
            "pcFiles": pc_files,
            "pcKeyMode": if s.pc_key_is_project_relative { "project-relative" } else { "dir-relative" },
            "pcDirs": pc_dirs_rel,
            "threads": open_threads,
            "designerReady": caps.ready,
            "designerProvider": caps.provider,
            "designerModel": caps.model,
            "projectRoot": s.project_root.as_ref().map(|p| p.display().to_string()),
        }))
    }

    pub(super) fn ensure_persisted_drafts_hydrated_for_ref(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<(), String> {
        let target_ref = ref_name
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .unwrap_or(LIVE_BAR_DEFAULT_REF);
        if target_ref == MAIN_REF {
            return Ok(());
        }
        let _ = crate::mutation::ensure_hydrated(self, session_id, Some(target_ref))?;
        Ok(())
    }

    /// Build and return the workspace-wide [`PcSourceMap`] strictly from `TreeView(ref_name)`
    /// (maps every `data-pc-id` to exact `.pc` line/column spans, semantic layer names, AST
    /// parent chains, verbatim expressions, tokens, and workspace-wide reuse counts).
    pub fn live_draft_source_map(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
    ) -> Result<Value, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, ref_name)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let pub_reader = dotwork_workspace_core::ReaderContext::public(
            self.authority_instance_id().to_string(),
            s.incarnation,
        );
        let gv = crate::projection::ReaderAuthorizedGraphView::new(
            s.workspace.history(),
            &pub_reader,
        );
        let h = s.workspace.history();
        let requested_ref = ref_name.map(str::trim).filter(|r| !r.is_empty());
        let (effective_ref, view) = match requested_ref {
            Some(MAIN_REF) => (MAIN_REF.to_string(), h.live_view()),
            Some(other) if gv.is_ref_visible(other) => match h.project_ref(other) {
                Some(v) => (other.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
            Some(_) => (MAIN_REF.to_string(), h.live_view()),
            None if gv.is_ref_visible(LIVE_BAR_DEFAULT_REF) => {
                match h.project_ref(LIVE_BAR_DEFAULT_REF) {
                    Some(v) => (LIVE_BAR_DEFAULT_REF.to_string(), v),
                    None => (MAIN_REF.to_string(), h.live_view()),
                }
            }
            None => (MAIN_REF.to_string(), h.live_view()),
        };
        let tree_sha =
            effective_ref_revision_hash(s, &effective_ref, &view.tree_snapshot().compute_hash());
        let source_map = build_source_map_for_view(&view);
        Ok(json!({
            "authorityInstanceId": self.authority_instance_id(),
            "sessionIncarnation": s.incarnation,
            "projectionGen": s.projection_gen,
            "refName": effective_ref,
            "treeSha256": tree_sha,
            "sourceMap": source_map,
        }))
    }

    /// Compile a single `.pc` file strictly from `TreeView(ref_name)` (defaults to active live
    /// draft if present, or `main` when `ref_name == Some("main")`), with opt-in dev provenance.
    pub fn live_draft_compile_pc(
        &self,
        session_id: &str,
        pc_path: &str,
        ref_name: Option<&str>,
        css_import_path: Option<&str>,
        emit_dev_provenance: bool,
        token_prefix: Option<&str>,
    ) -> Result<Value, String> {
        self.live_draft_compile_pc_with_options(
            session_id,
            pc_path,
            ref_name,
            css_import_path,
            emit_dev_provenance,
            token_prefix,
            false,
        )
        .map_err(DraftCompileError::into_message)
    }

    /// Compile a single `.pc` file strictly from `TreeView(ref_name)` with complete 9-tuple
    /// [`crate::sessions::CompileCacheKey`] caching (Gate B15) and optional `strict_ref` 404 mode
    /// (`?strictRef=1`, Contract 5.1).
    #[allow(clippy::too_many_arguments)]
    pub fn live_draft_compile_pc_with_options(
        &self,
        session_id: &str,
        pc_path: &str,
        ref_name: Option<&str>,
        css_import_path: Option<&str>,
        emit_dev_provenance: bool,
        token_prefix: Option<&str>,
        strict_ref: bool,
    ) -> Result<Value, DraftCompileError> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, ref_name)
            .map_err(DraftCompileError::Other)?;
        let guard = self
            .read_session(session_id)
            .map_err(DraftCompileError::Other)?;
        let s = &*guard;
        let authority_instance_id = self.authority_instance_id();
        let pub_reader = dotwork_workspace_core::ReaderContext::public(
            authority_instance_id.to_string(),
            s.incarnation,
        );
        let gv = crate::projection::ReaderAuthorizedGraphView::new(
            s.workspace.history(),
            &pub_reader,
        );
        let h = s.workspace.history();
        let requested_ref = ref_name.map(str::trim).filter(|r| !r.is_empty());
        let (effective_ref, ref_exists, view) = match requested_ref {
            Some(MAIN_REF) => (MAIN_REF.to_string(), true, h.live_view()),
            Some(other) => {
                if gv.is_ref_visible(other) {
                    match h.project_ref(other) {
                        Some(v) => (other.to_string(), true, v),
                        None if strict_ref => {
                            return Err(DraftCompileError::RefNotFound {
                                ref_name: other.to_string(),
                            });
                        }
                        None => (MAIN_REF.to_string(), false, h.live_view()),
                    }
                } else if strict_ref {
                    return Err(DraftCompileError::RefNotFound {
                        ref_name: other.to_string(),
                    });
                } else {
                    (MAIN_REF.to_string(), false, h.live_view())
                }
            }
            None => {
                if gv.is_ref_visible(LIVE_BAR_DEFAULT_REF) {
                    match h.project_ref(LIVE_BAR_DEFAULT_REF) {
                        Some(v) => (LIVE_BAR_DEFAULT_REF.to_string(), true, v),
                        None => (MAIN_REF.to_string(), false, h.live_view()),
                    }
                } else {
                    (MAIN_REF.to_string(), false, h.live_view())
                }
            }
        };
        let tree_sha =
            effective_ref_revision_hash(s, &effective_ref, &view.tree_snapshot().compute_hash());
        let norm_pc_path = s.normalize_pc_rel(pc_path);

        let cache_key = s.compile_cache_key(
            authority_instance_id,
            &norm_pc_path,
            &effective_ref,
            &tree_sha,
            css_import_path,
            emit_dev_provenance,
            token_prefix,
        );
        if let Some(cached) = s.draft_compile_cache.lock().get(&cache_key).cloned() {
            let mut val = (*cached).clone();
            if let Some(obj) = val.as_object_mut() {
                obj.insert("refExists".to_string(), json!(ref_exists));
            }
            return Ok(val);
        }

        match compile_pc_from_view(
            &view,
            &norm_pc_path,
            css_import_path,
            emit_dev_provenance,
            token_prefix,
            &s.project_fonts,
            &s.project_global_styles,
        ) {
            Ok(mut val) => {
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("authorityInstanceId".to_string(), json!(authority_instance_id));
                    obj.insert("sessionIncarnation".to_string(), json!(s.incarnation));
                    obj.insert("projectionGen".to_string(), json!(s.projection_gen));
                    obj.insert("refName".to_string(), json!(effective_ref));
                    obj.insert("refExists".to_string(), json!(ref_exists));
                    obj.insert("treeSha256".to_string(), json!(tree_sha));
                }
                let mut cache = s.draft_compile_cache.lock();
                if cache.len() >= 256 {
                    cache.clear();
                }
                cache.insert(cache_key, Arc::new(val.clone()));
                Ok(val)
            }
            Err(err) => Ok(json!({
                "ok": false,
                "authorityInstanceId": authority_instance_id,
                "sessionIncarnation": s.incarnation,
                "projectionGen": s.projection_gen,
                "pcPath": norm_pc_path,
                "refName": effective_ref,
                "refExists": ref_exists,
                "treeSha256": tree_sha,
                "error": err,
            })),
        }
    }

    /// Read any overlaid file (`pc/*`, `code/*`, `assets/*`, etc.) directly from `TreeView(ref_name)`.
    pub fn live_draft_read_file(
        &self,
        session_id: &str,
        raw_path: &str,
        ref_name: Option<&str>,
    ) -> Result<Option<(Vec<u8>, String, String)>, String> {
        Ok(self
            .live_draft_read_file_with_revision(session_id, raw_path, ref_name)?
            .map(|(bytes, media_type, sha256, _, _)| (bytes, media_type, sha256)))
    }

    /// M26 (`P1-14`): Read an overlaid file together with the exact `(resolved_ref, effective_tree_sha256)`
    /// snapshot identity so HTTP `/draft/file` clients can detect revision drift fail-closed.
    pub fn live_draft_read_file_with_revision(
        &self,
        session_id: &str,
        raw_path: &str,
        ref_name: Option<&str>,
    ) -> Result<Option<(Vec<u8>, String, String, String, String)>, String> {
        let ws_path = normalize_ws_path_for_draft(raw_path)?;
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, ref_name)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let pub_reader = dotwork_workspace_core::ReaderContext::public(
            self.authority_instance_id().to_string(),
            s.incarnation,
        );
        let gv = crate::projection::ReaderAuthorizedGraphView::new(
            s.workspace.history(),
            &pub_reader,
        );
        let h = s.workspace.history();
        let (resolved_ref, view) = match ref_name.map(str::trim).filter(|r| !r.is_empty()) {
            Some(MAIN_REF) => (MAIN_REF.to_string(), h.live_view()),
            Some(other) if gv.is_ref_visible(other) => match h.project_ref(other) {
                Some(v) => (other.to_string(), v),
                None => (MAIN_REF.to_string(), h.live_view()),
            },
            Some(_) => (MAIN_REF.to_string(), h.live_view()),
            None if gv.is_ref_visible(LIVE_BAR_DEFAULT_REF) => {
                match h.project_ref(LIVE_BAR_DEFAULT_REF) {
                    Some(v) => (LIVE_BAR_DEFAULT_REF.to_string(), v),
                    None => (MAIN_REF.to_string(), h.live_view()),
                }
            }
            None => (MAIN_REF.to_string(), h.live_view()),
        };
        let Some(doc_ref) = view.effective_doc_ref(&ws_path) else {
            return Ok(None);
        };
        let Some(bytes) = view.effective_blob(&doc_ref.sha256) else {
            // M27 (`P1-18`): NEVER downgrade missing/corrupt blob bytes for an existing tree doc
            // into HTTP 404 (`Ok(None)`), which clients could misinterpret as "unoverlaid".
            return Err(format!(
                "Corrupt/missing blob bytes `{}` for `{ws_path}` in ref `{resolved_ref}`.",
                doc_ref.sha256
            ));
        };
        let raw_tree_sha = if resolved_ref == MAIN_REF {
            h.live_tree_sha256().to_string()
        } else {
            h.resolve_ref(&resolved_ref)
                .and_then(|bid| h.get_beat(bid))
                .map(|b| b.tree_sha256.clone())
                .unwrap_or_else(|| h.live_tree_sha256().to_string())
        };
        let effective_tree_sha =
            effective_ref_revision_hash(s, &resolved_ref, &raw_tree_sha);
        Ok(Some((
            bytes.to_vec(),
            doc_ref.media_type.clone(),
            doc_ref.sha256.clone(),
            resolved_ref,
            effective_tree_sha,
        )))
    }
}
