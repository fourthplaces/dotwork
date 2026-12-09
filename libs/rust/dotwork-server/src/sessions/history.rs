//! Live session History Mode, DAG Takes, `$0` Overlap Radar, Element Time Machine,
//! Contextual Blast-Radius Gate, and Isolated Impact Gallery operations on [`SessionStore`].
//!
//! Zero duplicate state: operates directly on `session.workspace.history()` (the single
//! canonical [`crate::history_engine::GraphHistoryStore`]).

use serde_json::{json, Value};

use crate::history_engine::{
    apply_prepared_commit, build_patch_tape, check_take_overlap, evaluate_blast_radius_gate,
    filter_beats_for_element, prepare_composition, splice_element_time_machine_view, BeatKind,
    BeatNote, CommitCompatibility, DraftPick, HtmlCompileCache, RequestedScope, MAIN_REF,
};
use crate::history_targets::build_universal_impact_gallery_json;
use crate::workspace_reactors::WorkspaceChangeReason;
use crate::workspace_store::{WorkspaceReader, WorkspaceTransaction};

use super::helpers::session_engine_registry;
use super::SessionStore;

impl SessionStore {
    /// Full DAG history state: beats, named Takes (`refs`), live beat ID, tree SHA-256, and undo cursor.
    pub fn history_beats(&self, session_id: &str) -> Result<Value, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let h = s.workspace.history();
        Ok(json!({
            "rev": s.rev,
            "liveBeatId": h.live_beat_id(),
            "liveTreeSha256": h.live_tree_sha256(),
            "undoCursor": h.undo_cursor(),
            "canUndo": h.can_undo(),
            "canRedo": h.can_redo(),
            "refs": h.refs(),
            "beats": h.beats(),
            "blobCount": h.blob_count(),
            "treeCount": h.tree_count(),
        }))
    }

    /// Read a historical asset directly from `beat_id`'s immutable `TreeView` (zero live bleed).
    pub fn history_asset_at_beat(
        &self,
        session_id: &str,
        beat_id: &str,
        key: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let h = s.workspace.history();
        let view = h
            .project_beat(beat_id)
            .ok_or_else(|| format!("Unknown beat `{beat_id}`."))?;
        let clean = key.trim_start_matches('/');
        let ws_path = if clean.starts_with("assets/") {
            clean.to_string()
        } else {
            format!("assets/{clean}")
        };
        Ok(view.read_bytes(&ws_path).map(|b| b.to_vec()))
    }

    /// Bundle a `code/*` script strictly from `beat_id`'s immutable `TreeView` (or live `"main"` when `beat_id` is `None`).
    pub fn bundle_code_file_at_beat(
        &self,
        session_id: &str,
        beat_id: Option<&str>,
        rel_path: &str,
        target: crate::code_bundler::BundleTarget,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let code_files = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let h = s.workspace.history();
            let view = match beat_id.map(str::trim).filter(|b| !b.is_empty()) {
                Some(bid) => h
                    .project_beat(bid)
                    .ok_or_else(|| format!("Unknown beat `{bid}`."))?,
                None => h.live_view(),
            };
            view.text_map_under("code/")
        };
        Ok(crate::code_bundler::bundle_code_entry(&code_files, &clean, target))
    }

    /// Bundle a custom `engines/*` module strictly from `beat_id`'s immutable `TreeView` (or live `"main"`).
    pub fn bundle_engine_file_at_beat(
        &self,
        session_id: &str,
        beat_id: Option<&str>,
        rel_path: &str,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let engine_files = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let h = s.workspace.history();
            let view = match beat_id.map(str::trim).filter(|b| !b.is_empty()) {
                Some(bid) => h
                    .project_beat(bid)
                    .ok_or_else(|| format!("Unknown beat `{bid}`."))?,
                None => h.live_view(),
            };
            view.text_map_under("engines/")
        };
        Ok(crate::code_bundler::bundle_code_entry(
            &engine_files,
            &clean,
            crate::code_bundler::BundleTarget::WebEsm,
        ))
    }

    /// Content-addressed blob lookup across ALL historical beats and Takes (zero 404s on deleted assets!).
    pub fn history_blob(&self, session_id: &str, sha256: &str) -> Result<Option<(Vec<u8>, String)>, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let h = s.workspace.history();
        let Some(bytes) = h.blob_store().get(sha256) else {
            return Ok(None);
        };
        // Best-effort media type lookup from live docs or beats
        let media_type = h
            .live_docs()
            .values()
            .find(|d| d.sha256 == sha256)
            .map(|d| d.media_type.clone())
            .unwrap_or_else(|| "application/octet-stream".to_string());
        Ok(Some((bytes.to_vec(), media_type)))
    }

    /// Build a client-local bidirectional [`crate::history_engine::PatchTapeWindow`] (with derived
    /// `changed_virt_ids` spotlights, immutable asset blob URLs, script hashes & `visual_magnitude` timelapse pacing).
    pub fn history_patch_tape(
        &self,
        session_id: &str,
        canvas_path: &str,
        beat_ids: Option<Vec<String>>,
    ) -> Result<Value, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let h = s.workspace.history();
        let ids = beat_ids.unwrap_or_else(|| h.beats().iter().map(|b| b.id.clone()).collect());
        let blob_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/history/blob"),
            None => format!("/api/dotwork/sessions/{session_id}/history/blob"),
        };
        let mut cache = HtmlCompileCache::new().with_blob_base_url(blob_base);
        let tape = build_patch_tape(h, &mut cache, canvas_path, &ids)?;
        serde_json::to_value(&tape).map_err(|e| format!("Serialize patch tape: {e}"))
    }

    /// Filter beats to strictly those where `element_id`'s transitive dependency cone changed.
    pub fn history_element_beats(
        &self,
        session_id: &str,
        file: &str,
        element_id: &str,
    ) -> Result<Value, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let beats = filter_beats_for_element(s.workspace.history(), file, element_id)?;
        serde_json::to_value(&beats).map_err(|e| format!("Serialize element beats: {e}"))
    }

    /// Ephemeral `Fork` Element-Scoped Time Machine preview: splices ONLY `element_id` from `beat_id`
    /// onto live `"main"` (zero mutation!) and returns the exact `HtmlPatch`es + `HtmlCssOutput`.
    pub fn history_element_preview(
        &self,
        session_id: &str,
        beat_id: &str,
        file: &str,
        element_id: &str,
        canvas_path: Option<&str>,
    ) -> Result<Value, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let h = s.workspace.history();
        let canvas = canvas_path.unwrap_or(file);
        let spliced = splice_element_time_machine_view(h, beat_id, file, element_id, true)?;
        let mut cache = HtmlCompileCache::new();
        let head_out = cache.compile_tree(&h.live_view(), h.live_tree_sha256(), canvas)?;
        let next_out = cache.compile_ephemeral(&spliced, canvas)?;
        let patches = paperclip_html::diff_html(&head_out, &next_out);
        Ok(json!({
            "beatId": beat_id,
            "file": file,
            "elementId": element_id,
            "canvasPath": canvas,
            "patches": patches,
            "output": next_out.as_ref(),
        }))
    }

    /// Fork a zero-copy isolated DAG Take (`ref_name`) from `from_beat_id` (defaults to live `"main"`).
    pub fn history_create_take(
        &self,
        session_id: &str,
        ref_name: &str,
        from_beat_id: Option<&str>,
    ) -> Result<Value, String> {
        let (rev, out, takes_payload) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let base_beat = s
                .workspace
                .history_mut()
                .create_take(ref_name, from_beat_id)?;
            let refs = s.workspace.history().refs().clone();
            let active_takes = summarize_active_takes(s.workspace.history());
            let out = json!({
                "refName": ref_name,
                "beatId": base_beat,
                "refs": refs,
            });
            let ev_payload = json!({
                "refs": refs,
                "activeTakes": active_takes,
                "latestRef": ref_name,
            });
            (s.rev, out, ev_payload)
        };
        self.emit(session_id, "takes_updated", rev, takes_payload);
        Ok(out)
    }

    /// Dismiss an ephemeral DAG Take ref (never touches `"main"`).
    pub fn history_delete_take(&self, session_id: &str, ref_name: &str) -> Result<Value, String> {
        let (rev, out, takes_payload) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let deleted = s.workspace.history_mut().delete_take(ref_name)?;
            let refs = s.workspace.history().refs().clone();
            let active_takes = summarize_active_takes(s.workspace.history());
            let out = json!({
                "refName": ref_name,
                "deleted": deleted,
                "refs": refs,
            });
            let ev_payload = json!({
                "refs": refs,
                "activeTakes": active_takes,
            });
            (s.rev, out, ev_payload)
        };
        self.emit(session_id, "takes_updated", rev, takes_payload);
        Ok(out)
    }

    /// Commit an atomic [`WorkspaceTransaction`] strictly onto an isolated DAG Take (`ref_name`) —
    /// NEVER mutating `"main"` or flickering the live human Stage!
    pub fn history_commit_on_take(
        &self,
        session_id: &str,
        ref_name: &str,
        tx: WorkspaceTransaction,
        external_ref: Option<String>,
    ) -> Result<Value, String> {
        if ref_name == MAIN_REF {
            return Err("Use standard workspace/tx or history/apply to mutate `main`.".to_string());
        }
        let label = tx.label.clone();
        let (rev, out, takes_payload) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let kind = if tx.by == "ai" {
                BeatKind::AiTurn
            } else {
                BeatKind::Edit
            };
            let outcome = s.workspace.history_mut().commit_tx_on(
                ref_name,
                tx,
                kind,
                true,
                None,
                Vec::new(),
                external_ref,
            )?;
            let refs = s.workspace.history().refs().clone();
            let active_takes = summarize_active_takes(s.workspace.history());
            let out = json!({
                "refName": ref_name,
                "beatId": outcome.beat_id,
                "treeSha256": outcome.tree_sha256,
                "changedPaths": outcome.changed_paths,
                "mutated": outcome.mutated,
            });
            let ev_payload = json!({
                "refs": refs,
                "activeTakes": active_takes,
                "latestRef": ref_name,
                "latestLabel": label,
            });
            (s.rev, out, ev_payload)
        };
        self.emit(session_id, "takes_updated", rev, takes_payload);
        Ok(out)
    }

    /// `$0` mechanical transitive blast-radius intersection between two parallel Takes!
    pub fn history_check_take_overlap(
        &self,
        session_id: &str,
        ref_a: &str,
        ref_b: &str,
    ) -> Result<Value, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let report = check_take_overlap(s.workspace.history(), ref_a, ref_b)?;
        serde_json::to_value(&report).map_err(|e| format!("Serialize overlap report: {e}"))
    }

    /// Phase 1 of Two-Phase Commit / Multi-Take Composition:
    /// Runs AST 3-way merge + live `SessionReconciler` lock gate + multi-target validation +
    /// contextual `ScopeSurprise` Blast-Radius Gate + optional isolated HTML `ImpactGallery`!
    pub fn history_prepare(
        &self,
        session_id: &str,
        target_ref: Option<&str>,
        picks: &[DraftPick],
        requested_scope: Option<&RequestedScope>,
        include_html_gallery: bool,
    ) -> Result<Value, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let h = s.workspace.history();
        let locked_paths: Vec<_> = s
            .reconciler
            .active_locks()
            .into_iter()
            .map(|l| l.path)
            .collect();
        let tgt = target_ref.unwrap_or(MAIN_REF);
        let prepared = prepare_composition(h, tgt, picks, &locked_paths, None)?;
        let gate_verdict = requested_scope.map(|req| evaluate_blast_radius_gate(h, &prepared, req));

        let gallery_cards: Vec<Value> = if include_html_gallery {
            build_universal_impact_gallery_json(h, &prepared)
        } else {
            Vec::new()
        };

        Ok(json!({
            "beatId": prepared.beat_id,
            "targetRef": prepared.target_ref,
            "mergeParents": prepared.merge_parents,
            "baseRev": prepared.base_rev,
            "compatibility": prepared.compatibility,
            "changedPaths": prepared.changed_paths,
            "affectedFiles": prepared.affected_files,
            "affectedComponents": prepared.affected_components,
            "blastRadius": prepared.blast_radius,
            "compositionConflicts": prepared.composition_conflicts,
            "missingDependencyPaths": prepared.missing_dependency_paths,
            "lockedConflicts": prepared.locked_conflicts,
            "diagnostics": prepared.diagnostics,
            "warnings": prepared.warnings,
            "gateVerdict": gate_verdict,
            "impactGallery": gallery_cards,
        }))
    }

    /// Phase 2 of Two-Phase Commit: atomically land `picks` onto `target_ref` (`"main"` or a Take)
    /// as ONE forward beat (`1× Undo`), running live `WorkspaceReactorRegistry` and broadcasting
    /// incremental patches to all connected Studio clients when `target_ref == "main"`.
    pub fn history_apply(
        &self,
        session_id: &str,
        target_ref: Option<&str>,
        picks: &[DraftPick],
        author: &str,
        label: &str,
        allow_warnings: bool,
    ) -> Result<Value, String> {
        let tgt = target_ref.unwrap_or(MAIN_REF);
        let (rev, outcome_json, events, restored_payload, snap) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let locked_paths: Vec<_> = s
                .reconciler
                .active_locks()
                .into_iter()
                .map(|l| l.path)
                .collect();
            let prepared =
                prepare_composition(s.workspace.history(), tgt, picks, &locked_paths, None)?;
            match prepared.compatibility {
                CommitCompatibility::BlockedByLock => {
                    return Err(format!(
                        "Blocked by active FieldLock(s): {}",
                        prepared.locked_conflicts.join(", ")
                    ));
                }
                CommitCompatibility::HasConflicts => {
                    return Err(format!(
                        "Composition has {} symbol conflict(s): {}",
                        prepared.composition_conflicts.len(),
                        prepared
                            .composition_conflicts
                            .iter()
                            .map(|c| c.reason.as_str())
                            .collect::<Vec<_>>()
                            .join("; ")
                    ));
                }
                CommitCompatibility::NeedsDependencies if !allow_warnings => {
                    return Err(format!(
                        "Missing dependencies: {}",
                        prepared.missing_dependency_paths.join(", ")
                    ));
                }
                CommitCompatibility::HasDiagnostics if !allow_warnings => {
                    return Err(format!(
                        "Candidate has {} validation diagnostic(s).",
                        prepared.diagnostics.len()
                    ));
                }
                _ => {}
            }

            let res = apply_prepared_commit(s.workspace.history_mut(), prepared, author, label)?;
            let mut events = Vec::new();
            let mut restored_payload = None;

            if tgt == MAIN_REF && res.mutated {
                let next_meta = s.workspace.meta().clone();
                s.apply_meta(&next_meta);
                s.rev = res.rev;
                let report = s.run_reactors(
                    &self.reactors,
                    &res.changed_paths,
                    WorkspaceChangeReason::Restore,
                );
                events = report.events;
                restored_payload = Some(json!({
                    "rev": s.rev,
                    "cursor": s.workspace.history_cursor(),
                    "canUndo": s.workspace.can_undo(),
                    "canRedo": s.workspace.can_redo(),
                    "beatId": res.beat_id,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.workspace.history_summaries(),
                }));
            }

            let out = json!({
                "targetRef": tgt,
                "rev": res.rev,
                "beatId": res.beat_id,
                "treeSha256": res.tree_sha256,
                "changedPaths": res.changed_paths,
                "mutated": res.mutated,
            });
            (s.rev, out, events, restored_payload, s.snapshot_json())
        };

        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }

        Ok(json!({
            "outcome": outcome_json,
            "snapshot": snap,
        }))
    }

    pub fn history_bookmark_beat(
        &self,
        session_id: &str,
        beat_id: &str,
        bookmarked: bool,
        note: Option<String>,
    ) -> Result<bool, String> {
        let mut guard = self.sessions.write();
        let s = guard
            .get_mut(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.workspace
            .history_mut()
            .bookmark_beat(beat_id, bookmarked, note))
    }

    pub fn history_add_beat_note(
        &self,
        session_id: &str,
        beat_id: &str,
        note: BeatNote,
    ) -> Result<bool, String> {
        let mut guard = self.sessions.write();
        let s = guard
            .get_mut(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.workspace.history_mut().add_beat_note(beat_id, note))
    }

    /// Universal zero-copy historical beat compiler for ALL target families (`dotwork/brushwork`,
    /// `dotwork/skin`, `custom/*`, `html`, `swiftui`, `compose`) — reads `.pc`, `engines/*`, and
    /// historical Brushwork paintings (`assets/book.json` + `assets/paintings/*.json`) directly
    /// from the beat's immutable `TreeView` with zero disk writes and zero live mutation!
    pub fn history_compile_beat(
        &self,
        session_id: &str,
        beat_id: &str,
        pc_path: Option<&str>,
    ) -> Result<Value, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let h = s.workspace.history();
        let view = h
            .project_beat(beat_id)
            .ok_or_else(|| format!("Unknown beat `{beat_id}`."))?;
        let requested = pc_path
            .map(|p| p.trim_start_matches('/').trim_start_matches("pc/"))
            .filter(|p| !p.is_empty());
        let resolved_rel = if let Some(rel) = requested {
            let ws_live = format!("pc/{rel}");
            let traced = h.trace_path_lineage(h.live_beat_id(), beat_id, &ws_live);
            traced.strip_prefix("pc/").unwrap_or(&traced).to_string()
        } else {
            view.list_pc_rel_paths()
                .into_iter()
                .next()
                .ok_or_else(|| format!("Beat `{beat_id}` has no .pc files."))?
        };
        let graph = paperclip::PcGraph::load(&resolved_rel, &view)?;
        let engine_files = view.text_map_under("engines/");
        let reg = session_engine_registry(&engine_files);
        let diagnostics = paperclip::validate_graph(&graph, &reg.schema_registry());
        let asset_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/assets"),
            None => format!("/api/dotwork/sessions/{session_id}/assets"),
        };
        let blob_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/history/blob"),
            None => format!("/api/dotwork/sessions/{session_id}/history/blob"),
        };
        let mut asset_blob_entries: Vec<(String, String)> = Vec::new();
        for (ws_path, doc) in view.list_prefix("assets/") {
            let rel = ws_path.strip_prefix("assets/").unwrap_or(&ws_path).to_string();
            asset_blob_entries.push((rel, doc.sha256.clone()));
            asset_blob_entries.push((ws_path, doc.sha256.clone()));
        }
        let resolver = paperclip::HttpUrlAssetResolver::new(asset_base, s.project_root.clone())
            .with_blob_hashes(blob_base, asset_blob_entries);
        let compile_ctx = paperclip::engine::EngineCompileContext {
            asset_resolver: Some(&resolver),
            extra_fonts: &s.project_fonts,
            global_styles: &[],
        };
        let mut compiled = reg.compile_with_mounts(&graph, &compile_ctx)?;
        attach_view_companions_and_assets(&mut compiled.payload, &compiled.target_id, &view);
        let script_hashes = crate::history_engine::collect_view_script_hashes(&view);

        // Hydrate historical Brushwork dot-paintings (`assets/book.json` + `assets/paintings/*.json`)
        // strictly from THIS beat's `TreeView` so Brushwork scrubbing reflects historical paintings!
        let mut beat_paintings = serde_json::Map::new();
        if let Some(book_bytes) = view.read_bytes("assets/book.json") {
            if let Ok(book_val) = serde_json::from_slice::<Value>(&book_bytes) {
                if let Some(map) = book_val.get("paintings").and_then(Value::as_object) {
                    for (k, v) in map {
                        beat_paintings.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        for (rel, bytes) in view.bytes_map_under("assets/paintings/") {
            let key = rel
                .trim_start_matches('/')
                .strip_suffix(".json")
                .unwrap_or(&rel)
                .to_string();
            if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                beat_paintings.insert(key, val);
            }
        }
        if !beat_paintings.is_empty() {
            if compiled.target_id == "dotwork/brushwork" {
                if let Some(obj) = compiled.payload.as_object_mut() {
                    let entry = obj
                        .entry("paintings".to_string())
                        .or_insert_with(|| Value::Object(serde_json::Map::new()));
                    if let Some(target_map) = entry.as_object_mut() {
                        for (k, v) in &beat_paintings {
                            target_map.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
            }
            for art in compiled.mounted_artifacts.values_mut() {
                if art.target_id == "dotwork/brushwork" {
                    if let Some(obj) = art.payload.as_object_mut() {
                        let entry = obj
                            .entry("paintings".to_string())
                            .or_insert_with(|| Value::Object(serde_json::Map::new()));
                        if let Some(target_map) = entry.as_object_mut() {
                            for (k, v) in &beat_paintings {
                                target_map.entry(k.clone()).or_insert_with(|| v.clone());
                            }
                        }
                    }
                }
            }
        }

        Ok(json!({
            "beatId": beat_id,
            "path": resolved_rel,
            "targetId": compiled.target_id,
            "capabilities": compiled.capabilities,
            "nodes": compiled.nodes,
            "payload": compiled.payload,
            "mountedArtifacts": compiled.mounted_artifacts,
            "scriptHashes": script_hashes,
            "diagnostics": diagnostics,
        }))
    }

    /// Compact History & Takes briefing embedded into `session_brief` so every connected AI
    /// agent immediately sees active Takes (`ai/*`), bookmarked beats, and user historical comments!
    pub fn history_brief_summary(&self, session_id: &str) -> Option<Value> {
        let guard = self.sessions.read();
        let s = guard.get(session_id)?;
        let h = s.workspace.history();
        let active_takes = summarize_active_takes(h);
        let annotated_beats: Vec<Value> = h
            .beats()
            .iter()
            .filter(|b| b.bookmarked || !b.notes.is_empty())
            .map(|b| {
                json!({
                    "beatId": b.id,
                    "label": b.label,
                    "author": b.author,
                    "bookmarked": b.bookmarked,
                    "bookmarkNote": b.bookmark_note,
                    "notes": b.notes,
                })
            })
            .collect();
        Some(json!({
            "liveBeatId": h.live_beat_id(),
            "beatCount": h.beats().len(),
            "activeTakes": active_takes,
            "annotatedBeats": annotated_beats,
        }))
    }
}

/// Attach virtual `TreeView` companion native controllers (`*.swift` / `*.kt`) and `assets/*`
/// content hashes directly onto a compiled native payload so live streaming and cached snapshot
/// rendering obey the exact same pure `TreeView` projection (zero `std::fs` reads!).
pub(crate) fn attach_view_companions_and_assets(
    payload: &mut Value,
    target_id: &str,
    view: &crate::history_engine::TreeView<'_>,
) {
    let Some(obj) = payload.as_object_mut() else {
        return;
    };
    let companion_ext = match target_id {
        "swiftui" => Some(".swift"),
        "compose" => Some(".kt"),
        _ => None,
    };
    if let Some(ext) = companion_ext {
        let mut companions = serde_json::Map::new();
        for (ws_path, _doc) in view.list_prefix("") {
            if ws_path.ends_with(ext) {
                if let Some(src) = view.read_text(&ws_path) {
                    let name = ws_path
                        .rsplit('/')
                        .next()
                        .unwrap_or(&ws_path)
                        .to_string();
                    companions.insert(name, Value::String(src));
                }
            }
        }
        if !companions.is_empty() {
            obj.insert("companionSources".to_string(), Value::Object(companions));
        }
    }
    let mut asset_blobs = serde_json::Map::new();
    for (ws_path, doc) in view.list_prefix("assets/") {
        let rel = ws_path.strip_prefix("assets/").unwrap_or(&ws_path).to_string();
        asset_blobs.insert(rel, Value::String(doc.sha256.clone()));
    }
    if !asset_blobs.is_empty() {
        obj.insert("assetBlobs".to_string(), Value::Object(asset_blobs));
    }
}

fn summarize_active_takes(h: &crate::history_engine::GraphHistoryStore) -> Vec<Value> {
    h.refs()
        .iter()
        .filter(|(name, _)| name.as_str() != MAIN_REF)
        .map(|(name, bid)| {
            let beat = h.get_beat(bid);
            json!({
                "refName": name,
                "beatId": bid,
                "label": beat.map(|b| b.label.as_str()).unwrap_or(""),
                "author": beat.map(|b| b.author.as_str()).unwrap_or(""),
            })
        })
        .collect()
}
